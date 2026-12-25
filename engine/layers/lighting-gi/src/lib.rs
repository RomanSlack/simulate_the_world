//! `stw-lighting-gi`: how light reaches every visible surface.
//!
//! This crate publishes the **light-input contract** (spec `layers/lighting-gi/README.md`,
//! "Outputs"; frame order and ownership in ADR 0011):
//! - GPU resources ([`resources`]): `light.key`, `light.sun_vis`, `light.sky_vis`,
//!   `light.resolved_scale`, `light.env`, `light.reflection`, `light.horizon_pages`;
//! - the Slang module `lighting` (`shaders/lighting.slang`, bind group 1) that material
//!   resolve passes call (`key_light`, `sky_irradiance`, `sky_specular`,
//!   `reflect_radiance`, `resolved_scale`);
//! - [`LightingMode`] and the deterministic sample sequences ([`samples`]).
//!
//! Passes ([`add_lighting`]): `lighting.sun` is real when [`LightingDesc::sun`] is set
//! ([`sun`], lighting-gi-0004: cached cascades, contact shadows, horizon and cloud terms,
//! analytic penumbra); otherwise it is a stub writing visibility 1. The other four are
//! still **stubs**: sky visibility 1 with an open cone, the environment filled from a
//! constant SH9 sky, no water reflection, horizon pages written by `horizon_gpu` callers.

pub mod atomics;
pub mod bounce;
pub mod horizon;
pub mod horizon_gpu;
pub mod samples;
pub mod sun;
pub mod sun_scenes;

use bytemuck::{Pod, Zeroable};
use stw_render_core::vis::{VIS_BUFFER, VIS_DEPTH};
use stw_render_core::{
    ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, Resources,
    TransientDesc,
};

/// SPIR-V modules compiled from `shaders/*.slang` by `build.rs`.
pub mod spirv {
    /// `probe_main`: test-only material stand-in reading every light input (tests only).
    pub const TEST_PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test_probe.spv"));
    /// `cs_horizon`: horizon pages (lighting-gi-0002).
    pub const HORIZON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/horizon.spv"));
    /// `cs_cull`, `vs_clear`, `vs_caster`: the cached sun cascades (lighting-gi-0004).
    pub const SUN_CASCADE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sun_cascade.spv"));
    /// `vs_full`, `fs_sun`: per-pixel sun visibility (lighting-gi-0004).
    pub const SUN_VIS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sun_vis.spv"));
    /// Every compiled module, for the float-atomic guard.
    pub const ALL: &[(&str, &[u8])] =
        &[("test_probe", TEST_PROBE), ("horizon", HORIZON), ("sun_cascade", SUN_CASCADE), ("sun_vis", SUN_VIS)];
}

/// Contract resource names (spec "Outputs"). Formats are part of the contract.
pub mod resources {
    use stw_render_core::ResourceId;
    /// Uniform [`super::KeyLightUniform`]: key body, secondary body, sky SH9 (provisional),
    /// sample seed state, frame index and mode. Written by the CPU before `lighting.sun`.
    pub const LIGHT_KEY: ResourceId = ResourceId::Shared("light.key");
    /// `R16Float`: visibility of the key body's disc, two-sided. Per frame.
    pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
    /// `Rgba8Unorm`: xy bent normal (octahedral), z sky visibility, w specular cone (cos half angle).
    pub const LIGHT_SKY_VIS: ResourceId = ResourceId::Transient("light.sky_vis");
    /// `Rgba16Float` (ADR 0171): rgb irradiance reflected by the surrounding land onto the pixel over
    /// the open-sky irradiance; w 1 while probes exist (else use the estimate from `light.sky_vis`).
    pub const LIGHT_BOUNCE: ResourceId = ResourceId::Transient("light.bounce");
    /// `R16Float`: metres; occluders larger than this are this layer's, smaller the material's.
    pub const LIGHT_RESOLVED_SCALE: ResourceId = ResourceId::Transient("light.resolved_scale");
    /// `Rgba16Float`: radiance reflected by water (water pixels only).
    pub const LIGHT_REFLECTION: ResourceId = ResourceId::Transient("light.reflection");
    /// Cube 6 x 64^2 `Rgba16Float`, 7 mips: GGX-prefiltered sky and cloud radiance.
    /// Shared (persistent) so it can be refreshed over several frames.
    pub const LIGHT_ENV: ResourceId = ResourceId::Shared("light.env");
    /// Storage, 16 x u16 per horizon texel (elevation angle, see [`super::horizon_angle`]).
    pub const LIGHT_HORIZON_PAGES: ResourceId = ResourceId::Shared("light.horizon_pages");
    /// Not contract: lighting's own 64 x 64 blue-noise ranks (u32 each).
    pub const LIGHTING_BLUE_NOISE: ResourceId = ResourceId::Shared("lighting.blue_noise");
    /// `color.hdr` (render-core spec "Shared frame resources"); render-core has no
    /// constant for it yet.
    pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
}

use resources::*;

/// Pass names, equal to their `bench/budgets.toml` keys, with their budgets (GPU ms).
pub const PASS_BUDGETS_MS: &[(&str, f64)] = &[
    ("lighting.horizon", 0.10),
    ("lighting.sun", 0.80),
    ("lighting.sky", 0.30),
    ("lighting.env", 0.05),
    ("lighting.reflect", 0.25),
];

/// How temporal estimators run (spec determinism rule 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightingMode {
    /// Temporal reuse; deterministic after a fixed warm-up from a fixed start.
    Live,
    /// No history: every estimator takes `spp` samples in one frame. Golden images,
    /// determinism hashes and the Mitsuba comparison use this.
    HistoryFree { spp: u32 },
}

/// `light.key` as the shaders see it (`KeyLightUniform` in `shaders/lighting.slang`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct KeyLightUniform {
    pub key_dir_radius: [f32; 4],
    pub key_radiance: [f32; 4],
    pub second_dir_radius: [f32; 4],
    pub second_irradiance: [f32; 4],
    pub sky_sh9: [[f32; 4]; 9],
    pub sample_layer_state: [u32; 4],
    pub frame: [u32; 4],
}

/// One light body as the CPU hands it over (camera-relative frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyLight {
    /// Unit direction towards the body.
    pub dir: [f32; 3],
    /// Angular radius, radians (Sun about 0.00465).
    pub angular_radius: f32,
    /// Radiance (key body) or irradiance (secondary body) per linear Rec.709 channel.
    pub rgb: [f32; 3],
}

/// Per-frame CPU input of the lighting layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightFrame {
    pub key: BodyLight,
    pub key_is_moon: bool,
    /// The other body, when above the horizon.
    pub second: Option<BodyLight>,
    pub frame_index: u32,
}

/// Horizon elevation angle (radians, -pi/2 to pi/2) of a `light.horizon_pages` u16.
pub fn horizon_angle(v: u16) -> f32 {
    v as f32 / 65_535.0 * std::f32::consts::PI - std::f32::consts::FRAC_PI_2
}

/// Real SH9 basis, order `[Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22]`
/// (same as `light_sh9_basis` in Slang).
pub fn sh9_basis(d: [f32; 3]) -> [f32; 9] {
    let [x, y, z] = d;
    [
        0.282095,
        0.488603 * y,
        0.488603 * z,
        0.488603 * x,
        1.092548 * x * y,
        1.092548 * y * z,
        0.315392 * (3.0 * z * z - 1.0),
        1.092548 * x * z,
        0.546274 * (x * x - y * y),
    ]
}

/// Edge length of `light.env` mip 0 and its mip count.
pub const ENV_SIZE: u32 = 64;
pub const ENV_MIPS: u32 = 7;
/// Texels in one `light.horizon_pages` page (64 x 64) and bytes per texel (16 x u16).
pub const HORIZON_PAGE_TEXELS: u64 = 64 * 64;
pub const HORIZON_TEXEL_BYTES: u64 = 32;

/// Unit direction through texel centre (x, y) of cube face `face` at edge `size`
/// (Vulkan face order +X, -X, +Y, -Y, +Z, -Z).
pub fn cube_dir(face: u32, x: u32, y: u32, size: u32) -> [f32; 3] {
    let u = 2.0 * (x as f32 + 0.5) / size as f32 - 1.0;
    let v = 2.0 * (y as f32 + 0.5) / size as f32 - 1.0;
    let d = match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    };
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [d[0] / l, d[1] / l, d[2] / l]
}

/// IEEE binary16 bits of `x`, round to nearest even.
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    let round = |v: u32, rem: u32, halfway: u32| if rem > halfway || (rem == halfway && v & 1 == 1) { v + 1 } else { v };
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        return sign | round(m >> shift, m & ((1 << shift) - 1), 1 << (shift - 1)) as u16;
    }
    // A carry out of the mantissa correctly bumps the exponent (up to infinity).
    sign | round(((e as u32) << 10) | (man >> 13), man & 0x1fff, 0x1000) as u16
}

/// Handle to the lighting layer's resources; passes are owned by the graph.
pub struct Lighting {
    pub width: u32,
    pub height: u32,
    pub mode: LightingMode,
    pub world_seed: u64,
    sky_sh9: [[f32; 3]; 9],
    sampler: wgpu::Sampler,
    sun: Option<sun::SharedSun>,
}

/// Configuration of [`add_lighting`].
#[derive(Clone, Copy, Debug)]
pub struct LightingDesc {
    pub width: u32,
    pub height: u32,
    pub mode: LightingMode,
    pub world_seed: u64,
    /// Horizon pages to allocate (one per resident terrain page).
    pub horizon_pages: u32,
    /// Sky radiance SH9 (rgb) until `atmosphere.sky_sh9` exists.
    pub sky_sh9: [[f32; 3]; 9],
    /// The real `lighting.sun` ([`sun::SunDesc`]); `None` keeps the stub (visibility 1).
    pub sun: Option<sun::SunDesc>,
}

/// A uniform overcast-like sky of radiance `l` (W m^-2 sr^-1): only the DC term.
pub fn constant_sky_sh9(l: [f32; 3]) -> [[f32; 3]; 9] {
    let mut sh = [[0.0; 3]; 9];
    // L(d) = c0 Y00 with Y00 = 0.282095.
    sh[0] = l.map(|v| v / 0.282_095);
    sh
}

/// Creates the contract resources and registers the five lighting passes. Needs
/// render-core's `vis.depth` and `vis.buffer` to exist in the graph before it runs.
pub fn add_lighting(graph: &mut FrameGraph, gpu: &GpuContext, desc: &LightingDesc) -> Lighting {
    let d = &gpu.device;
    let size = wgpu::Extent3d { width: desc.width, height: desc.height, depth_or_array_layers: 1 };
    let usage =
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
    for (id, format) in [
        (LIGHT_SUN_VIS, wgpu::TextureFormat::R16Float),
        (LIGHT_SKY_VIS, wgpu::TextureFormat::Rgba8Unorm),
        (LIGHT_BOUNCE, wgpu::TextureFormat::Rgba16Float),
        (LIGHT_RESOLVED_SCALE, wgpu::TextureFormat::R16Float),
        (LIGHT_REFLECTION, wgpu::TextureFormat::Rgba16Float),
    ] {
        graph.declare_transient(id, TransientDesc::Texture { size, format, usage });
    }
    graph.import_buffer(
        LIGHT_KEY,
        d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light.key"),
            size: std::mem::size_of::<KeyLightUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    graph.import_texture(
        LIGHT_ENV,
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some("light.env"),
            size: wgpu::Extent3d { width: ENV_SIZE, height: ENV_SIZE, depth_or_array_layers: 6 },
            mip_level_count: ENV_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }),
    );
    // Zero-initialized by wgpu: u16 0 is -90 degrees, a fully open horizon.
    graph.import_buffer(
        LIGHT_HORIZON_PAGES,
        d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light.horizon_pages"),
            size: desc.horizon_pages.max(1) as u64 * HORIZON_PAGE_TEXELS * HORIZON_TEXEL_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
    );
    let ranks: Vec<u32> = samples::blue_noise_ranks().iter().map(|&r| r as u32).collect();
    let bn = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lighting.blue_noise"),
        size: (ranks.len() * 4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&bn, 0, bytemuck::cast_slice(&ranks));
    graph.import_buffer(LIGHTING_BLUE_NOISE, bn);

    let mut sun_state = None;
    for pass in stub_passes() {
        if pass.0.name == "lighting.sun"
            && let Some(sd) = &desc.sun
        {
            let (state, passes) = sun::create(graph, gpu, sd, desc.width, desc.height, desc.mode, desc.world_seed);
            for p in passes {
                graph.add_pass(p);
            }
            sun_state = Some(state);
            continue;
        }
        // lighting-gi-0010: `lighting.sun` writes `light.sky_vis` (far-field sky from the
        // horizons); the stub would overwrite it.
        if pass.0.name == "lighting.sky" && desc.sun.is_some_and(|s| s.params.sky_from_horizon) {
            continue;
        }
        graph.add_pass(Box::new(pass));
    }
    let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("light.env sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let mut l = Lighting {
        width: desc.width,
        height: desc.height,
        mode: desc.mode,
        world_seed: desc.world_seed,
        sky_sh9: desc.sky_sh9,
        sampler,
        sun: sun_state,
    };
    l.set_sky_sh9(graph, gpu, desc.sky_sh9);
    l
}

impl Lighting {
    /// Writes `light.key` for the next frame.
    pub fn write_frame(&self, graph: &FrameGraph, gpu: &GpuContext, f: &LightFrame) {
        gpu.queue.write_buffer(graph.resources().buffer(LIGHT_KEY), 0, bytemuck::bytes_of(&self.uniform(f)));
    }

    /// Plans the cached cascades and writes `lighting.sun`'s inputs for the next frame
    /// (call once per frame, before `run_frame`). Panics if the real sun pass is off.
    pub fn write_sun(&self, gpu: &GpuContext, f: &sun::SunFrame) -> sun::CascadePlan {
        self.sun.as_ref().expect("LightingDesc::sun is None").borrow_mut().write_frame(gpu, f)
    }

    /// Gives `lighting.sun` a data page pool for the near-terrain march (lighting-gi-0010);
    /// the march runs while one is set and `SunParams::near_steps` > 0.
    pub fn set_height_pool(&self, pool: sun::HeightPool) {
        let mut s = self.sun.as_ref().expect("LightingDesc::sun is None").borrow_mut();
        s.height_pool = Some(pool);
        s.pool_gen += 1;
    }

    /// Writes some levels of the probes from [`bounce::Clip::solve`] (ADR 0171) into the texture not in
    /// use; [`Lighting::swap_bounce`] shows them and [`sun::SunFrame::bounce`] places them.
    pub fn write_bounce(&self, gpu: &GpuContext, probes: &[bounce::Probe], levels: std::ops::Range<usize>) {
        let n = bounce::N;
        let s = self.sun.as_ref().expect("LightingDesc::sun is None").borrow();
        let mut layer = vec![[0u16; 4]; n * n];
        for l in levels {
            for q in 0..6 {
                for (t, p) in layer.iter_mut().zip(&probes[l * n * n..(l + 1) * n * n]) {
                    *t = p[q].map(f16_bits);
                }
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &s.bounce[1 - s.bounce_front],
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: (l * 6 + q) as u32 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytemuck::cast_slice(&layer),
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n as u32 * 8), rows_per_image: Some(n as u32) },
                    wgpu::Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
                );
            }
        }
    }

    /// Shows the probes written since the last swap.
    pub fn swap_bounce(&self) {
        let mut s = self.sun.as_ref().expect("LightingDesc::sun is None").borrow_mut();
        s.bounce_front = 1 - s.bounce_front;
        s.pool_gen += 1;
    }

    /// Forgets the cached cascades (camera cut; the next Live frame redraws in full).
    pub fn reset_sun_cache(&self) {
        if let Some(s) = &self.sun
            && let Some(p) = s.borrow_mut().planner.as_mut()
        {
            p.reset();
        }
    }

    /// Replaces the cloud transmittance input map (provisional until clouds-0006 publishes
    /// `cloud_sun_transmittance`). Linear filterable float format, values in [0, 1];
    /// placed by [`sun::SunFrame::cloud`].
    pub fn set_cloud_map(&self, graph: &mut FrameGraph, texture: wgpu::Texture) {
        graph.import_texture(sun::CLOUD_TRANSMITTANCE_INPUT, texture);
    }

    /// The `light.key` contents for frame `f`.
    pub fn uniform(&self, f: &LightFrame) -> KeyLightUniform {
        let body = |b: &BodyLight, w: f32| ([b.dir[0], b.dir[1], b.dir[2], b.angular_radius], [b.rgb[0], b.rgb[1], b.rgb[2], w]);
        let (key_dir_radius, key_radiance) = body(&f.key, if f.key_is_moon { 1.0 } else { 0.0 });
        let (second_dir_radius, second_irradiance) = f.second.map_or(([0.0; 4], [0.0; 4]), |b| body(&b, 1.0));
        let (mode, spp) = match self.mode {
            LightingMode::Live => (0, 1),
            LightingMode::HistoryFree { spp } => (1, spp),
        };
        KeyLightUniform {
            key_dir_radius,
            key_radiance,
            second_dir_radius,
            second_irradiance,
            sky_sh9: self.sky_sh9.map(|c| [c[0], c[1], c[2], 0.0]),
            sample_layer_state: samples::layer_seed(self.world_seed).state,
            frame: [f.frame_index, mode, spp, 0],
        }
    }

    /// Replaces the sky SH9 and refills `light.env` (stub: the SH radiance itself in
    /// every mip, no GGX prefilter yet). CPU work, uploaded through the queue; the
    /// `lighting.env` pass records nothing while it is a stub.
    pub fn set_sky_sh9(&mut self, graph: &FrameGraph, gpu: &GpuContext, sh: [[f32; 3]; 9]) {
        self.sky_sh9 = sh;
        let tex = graph.resources().texture(LIGHT_ENV);
        for mip in 0..ENV_MIPS {
            let s = ENV_SIZE >> mip;
            let mut data: Vec<u16> = Vec::with_capacity((s * s * 6 * 4) as usize);
            for face in 0..6 {
                for y in 0..s {
                    for x in 0..s {
                        let b = sh9_basis(cube_dir(face, x, y, s));
                        let mut l = [0f32; 3];
                        for (i, bi) in b.iter().enumerate() {
                            for c in 0..3 {
                                l[c] += bi * sh[i][c];
                            }
                        }
                        data.extend(l.iter().map(|v| f16_bits(v.max(0.0))));
                        data.push(f16_bits(1.0));
                    }
                }
            }
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                bytemuck::cast_slice(&data),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s * 8), rows_per_image: Some(s) },
                wgpu::Extent3d { width: s, height: s, depth_or_array_layers: 6 },
            );
        }
    }

    /// Bind group 1 of a material resolve pipeline that includes `lighting.slang`.
    /// `layout` is the pipeline's group-1 layout. Rebuild when `PassContext::generation`
    /// changes (transients move).
    pub fn bind_group(&self, gpu: &GpuContext, res: &Resources, layout: &wgpu::BindGroupLayout) -> wgpu::BindGroup {
        let env_cube = res.texture(LIGHT_ENV).create_view(&wgpu::TextureViewDescriptor {
            label: Some("light.env cube"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let tv = |id| wgpu::BindingResource::TextureView(res.view(id));
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting inputs"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: res.buffer(LIGHT_KEY).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: tv(LIGHT_SUN_VIS) },
                wgpu::BindGroupEntry { binding: 2, resource: tv(LIGHT_SKY_VIS) },
                wgpu::BindGroupEntry { binding: 3, resource: tv(LIGHT_RESOLVED_SCALE) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&env_cube) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 6, resource: tv(LIGHT_REFLECTION) },
            ],
        })
    }
}

/// A pass whose work is done by its attachments' clear values (raster) or by CPU uploads
/// (copy). It carries the real pass's name, declarations and dispatch budget, so frame
/// order, transient lifetimes and timing groups are already the final ones.
struct StubPass(PassDesc);

impl Pass for StubPass {
    fn desc(&self) -> PassDesc {
        self.0
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

const fn clear(r: f64, g: f64, b: f64, a: f64) -> Option<wgpu::Color> {
    Some(wgpu::Color { r, g, b, a })
}

const SUN_TARGETS: &[ColorTarget] = &[
    ColorTarget { id: LIGHT_SUN_VIS, clear: clear(1.0, 0.0, 0.0, 0.0) },
    ColorTarget { id: LIGHT_RESOLVED_SCALE, clear: clear(0.0, 0.0, 0.0, 0.0) },
];
// Bent normal (0.5, 0.5) is the octahedral centre (unused while visibility is 1),
// visibility 1, cone cos 0 (open hemisphere).
const SKY_TARGETS: &[ColorTarget] = &[ColorTarget { id: LIGHT_SKY_VIS, clear: clear(0.5, 0.5, 1.0, 0.0) }];
const REFLECT_TARGETS: &[ColorTarget] = &[ColorTarget { id: LIGHT_REFLECTION, clear: clear(0.0, 0.0, 0.0, 0.0) }];

/// The pass declarations. Frame order follows from them (ADR 0011):
/// `vis.depth` / `vis.buffer` readers run after render-core's resolve; materials read
/// `light.*`, so they run after; `lighting.reflect` declares `color.hdr` read-write (the
/// render-core v0 workaround, see ADR 0011) so it runs between opaque material resolve
/// (writes `color.hdr`) and `water.surface` (reads `light.reflection`).
fn stub_passes() -> [StubPass; 5] {
    [
        // Reads `terrain.height_pages` once terrain publishes it (lighting-gi-0002).
        StubPass(PassDesc {
            name: "lighting.horizon",
            kind: PassKind::Copy,
            reads: &[],
            writes: &[LIGHT_HORIZON_PAGES],
            max_dispatches: 4,
        }),
        StubPass(PassDesc {
            name: "lighting.sun",
            kind: PassKind::Raster(RasterTargets { color: SUN_TARGETS, depth: None }),
            reads: &[VIS_DEPTH, VIS_BUFFER, LIGHT_HORIZON_PAGES, LIGHTING_BLUE_NOISE],
            writes: &[LIGHT_KEY],
            max_dispatches: 12,
        }),
        StubPass(PassDesc {
            name: "lighting.sky",
            kind: PassKind::Raster(RasterTargets { color: SKY_TARGETS, depth: None }),
            reads: &[VIS_DEPTH, VIS_BUFFER, LIGHT_HORIZON_PAGES, LIGHT_KEY, LIGHTING_BLUE_NOISE],
            writes: &[],
            max_dispatches: 6,
        }),
        StubPass(PassDesc { name: "lighting.env", kind: PassKind::Copy, reads: &[], writes: &[LIGHT_ENV], max_dispatches: 8 }),
        StubPass(PassDesc {
            name: "lighting.reflect",
            kind: PassKind::Raster(RasterTargets { color: REFLECT_TARGETS, depth: None }),
            reads: &[VIS_DEPTH, COLOR_HDR, LIGHT_ENV, LIGHT_HORIZON_PAGES, LIGHT_KEY],
            writes: &[COLOR_HDR],
            max_dispatches: 6,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_conversion_matches_known_values() {
        for (x, h) in [
            (0.0f32, 0x0000u16),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (65_504.0, 0x7bff),
            (65_520.0, 0x7c00),
            (5.960_464_5e-8, 0x0001),
            (6.103_515_6e-5, 0x0400),
            (0.333_333_34, 0x3555),
        ] {
            assert_eq!(f16_bits(x), h, "{x}");
        }
    }

    #[test]
    fn constant_sky_irradiance_is_pi_l() {
        let sh = constant_sky_sh9([2.0, 1.0, 0.5]);
        let b = sh9_basis([0.0, 0.0, 1.0]);
        // Irradiance band 0 factor pi: E = pi c0 Y00 = pi L.
        let e = std::f32::consts::PI * b[0] * sh[0][0];
        assert!((e - std::f32::consts::PI * 2.0).abs() < 1e-5);
    }

    #[test]
    fn cube_dirs_are_unit_and_face_centred() {
        assert_eq!(cube_dir(4, 0, 0, 1), [0.0, 0.0, 1.0]);
        assert_eq!(cube_dir(0, 0, 0, 1), [1.0, 0.0, 0.0]);
        let d = cube_dir(3, 5, 9, 16);
        assert!(((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) - 1.0).abs() < 1e-6 && d[1] < 0.0);
    }

    #[test]
    fn pass_names_match_budget_lines() {
        let names: Vec<&str> = stub_passes().iter().map(|p| p.0.name).collect();
        assert_eq!(names, PASS_BUDGETS_MS.iter().map(|p| p.0).collect::<Vec<_>>());
        let total: f64 = PASS_BUDGETS_MS.iter().map(|p| p.1).sum();
        assert!((total - 1.50).abs() < 1e-9, "M2 spend is 1.50 ms of the 2.0 ms line");
    }
}
