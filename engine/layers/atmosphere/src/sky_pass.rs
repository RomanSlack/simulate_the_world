//! Passes `atmosphere.sky` (sky-view LUT and `atmosphere.sky_sh9`, every frame) and
//! `atmosphere.composite` (sky pixels written to `color.hdr`), atmosphere-0004 and 0007.
//! Shaders: shaders/sky.slang, shaders/sky_sh9.slang; the functions other layers call are
//! in shaders/atmosphere_frame.slang (bind its set with [`consumer_layout`] and
//! [`consumer_bind_group`]).
//!
//! Per frame the application fills [`SkyFrameInput`] (camera, sun, solar irradiance from
//! `celestial`, `pre_exposure`) in the shared [`SkyState`]. render-core's
//! `frame.uniforms` does not carry the inverse projection or `pre_exposure` yet, so the
//! atmosphere keeps its own per-frame uniform; switch when it does.

use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec3};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::lut_pass::{MIE_PHASE_LUT, MULTISCATTER_LUT, MULTISCATTER_STEPS, SharedLutState, TRANSMITTANCE_LUT, TRANSMITTANCE_STEPS, array_view, lut_sampler};
use crate::params::{AtmosphereGpu, DEFAULT_GROUND_ALBEDO};

pub const SKY_PASS: &str = "atmosphere.sky";
pub const COMPOSITE_PASS: &str = "atmosphere.composite";
/// Provisional budget lines (spec, Budgets): 0.1 ms and 0.25 ms at 1080p.
pub const BUDGET_MS_SKY: f64 = 0.1;
pub const BUDGET_MS_COMPOSITE: f64 = 0.25;

/// Two pairs of layers of `SKY_VIEW_SIZE`, `Rgba16Float`: layer 0 Rayleigh single scattering,
/// multiple scattering and the ground; layer 1 aerosol single scattering without its
/// phase function. Both times solar irradiance and `pre_exposure`.
pub const SKY_VIEW_LUT: ResourceId = ResourceId::Shared("atmosphere.sky_view_lut");
pub const SKY_VIEW_SIZE: [u32; 2] = [192, 108];
/// Samples along each sky-view ray (quadratic spacing). Hillaire 2020 uses about 30.
pub const SKY_VIEW_STEPS: u32 = 32;

/// `atmosphere.sky_sh9`: storage buffer, 9 x `vec4<f32>`, rgb = SH9 coefficients of the
/// sky radiance at the camera over the whole sphere (sky above the horizon, the
/// atmosphere's ground below), W m^-2 sr^-1, real basis in the order
/// `[Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22]` ([`crate::sh9::basis`], the same as
/// lighting-gi's), camera-relative world frame. Written every frame by `atmosphere.sky`.
pub const SKY_SH9: ResourceId = ResourceId::Shared("atmosphere.sky_sh9");
pub const SKY_SH9_BYTES: u64 = 9 * 16;
/// Per-frame uniforms of the atmosphere functions (`AtmosphereGpu`, `SkyFrame`), written
/// by `atmosphere.sky` and bound by consumers through [`consumer_bind_group`].
pub const ATMO_PARAMS: ResourceId = ResourceId::Shared("atmosphere.params");
pub const ATMO_FRAME: ResourceId = ResourceId::Shared("atmosphere.frame");
/// Aerial-perspective froxels (atmosphere-0005): `AP_SIZE`^3 `Rgba16Float` each, over the
/// screen (x, y: screen uv, texel centres at (i + 0.5) / 32) and distance (slice k at
/// `AP_RANGE_M` ((k + 1) / 32)^2). `atmosphere.ap_inscatter` rgb: in-scattered radiance x
/// TOA irradiance x `pre_exposure` (a second block of `AP_SIZE` slices: the aerosol part
/// without its phase); `atmosphere.ap_transmittance` rgb: transmittance from
/// the camera (true extinction, per channel). The spec's single `atmosphere.ap_volume`
/// with a grey transmittance in alpha is split in two: at 20 km over the valley floor the
/// channels' transmittances are 0.54, 0.43 and 0.27, so one grey value is up to 50% wrong.
pub const AP_INSCATTER: ResourceId = ResourceId::Shared("atmosphere.ap_inscatter");
pub const AP_TRANSMITTANCE: ResourceId = ResourceId::Shared("atmosphere.ap_transmittance");
pub const AP_SIZE: u32 = 32;
pub const AP_RANGE_M: f64 = 128_000.0;
/// Per-pixel march: segments of the transmittance from the camera to the surface, and
/// samples of the in-scatter beyond `AP_RANGE_M`, both clipped to the atmosphere shell.
pub const AP_PIXEL_STEPS: u32 = 12;
/// Segments of the per-pixel sky march when the camera is above the modelled atmosphere
/// (atmosphere-0006: `sky_march_scaled` replaces the sky-view LUT there).
pub const ORBIT_SKY_STEPS: u32 = 32;
/// Tables are kept while nothing they depend on moved by a visible amount (`STW_SKY_HOLD=0`:
/// rebuilt every frame). Sun, moon and up: radians per axis; the real sun takes 0.27 s to move
/// this far. A quarter of it with a source below the horizon, where the light changes faster.
/// Steps are measured in tests/hold.rs; one 8-bit level near white is 0.9%.
const HOLD_ANGLE: f64 = 2e-5;
/// Camera height (m); the thinnest layer (aerosol) falls by e in about 1 km.
const HOLD_HEIGHT_M: f64 = 1.0;
/// Source irradiance (relative) and ground albedo (absolute).
const HOLD_LIGHT: f64 = 1e-3;
/// Froxels: turn of the view, in pixels at the screen's centre. More than TAA's sub-pixel turn
/// (up to 1 px in x and y), which would otherwise rebuild them every frame of a still camera.
/// A froxel column is 60 x 34 px at 1080p.
const HOLD_VIEW_PX: f64 = 1.5;
/// Longest segment (km) of the per-pixel transmittance march (`STW_AP_SEGMENT_KM`; 0: always
/// `ap_pixel_steps` segments).
pub const AP_SEGMENT_KM: f32 = 8.0;
/// Workgroups of the sky-view dispatch, each writing 9 SH9 partial sums.
const SKY_VIEW_GROUPS: u32 = SKY_VIEW_SIZE[0].div_ceil(8) * SKY_VIEW_SIZE[1].div_ceil(8);

pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const VIS_DEPTH: ResourceId = ResourceId::Shared("vis.depth");

pub mod spirv {
    pub const SKY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky.spv"));
    pub const SKY_SH9: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky_sh9.spv"));
    pub const CONSUMER_PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/consumer_probe.spv"));
    /// sky-bench's stand-in ground (never used by the engine).
    pub const BENCH_GROUND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bench_ground.spv"));
}

/// What the sky needs to know about the frame. Directions are in the camera-relative
/// world frame of `view_proj` (rotation only, no translation).
/// A new field that changes the light also belongs in `same_sky`, else kept tables miss it.
#[derive(Clone, Copy, Debug)]
pub struct SkyFrameInput {
    /// Camera-relative view-projection (reversed-Z infinite), as in `frame.uniforms`.
    pub view_proj: DMat4,
    /// Unit up at the camera: from the centre of the fitted sphere to the camera.
    pub up: DVec3,
    /// Camera height above the local ground of `AtmosphereParams` (m).
    pub height_m: f64,
    /// Unit direction to the sun.
    pub sun_dir: DVec3,
    /// Top-of-atmosphere solar irradiance per Rec.709 channel (W m^-2), from `celestial`.
    pub solar_irradiance: [f64; 3],
    /// Optional twilight source, ECEF unit vector and TOA irradiance.
    pub twilight: Option<(DVec3, [f64; 3])>,
    /// `color.hdr` = radiance x `pre_exposure`.
    pub pre_exposure: f64,
    /// Regional mean ground albedo under and around the camera, per Rec.709 channel, from
    /// the surface layers (terrain, ocean, water-lakes); weights the albedo layer of the
    /// multiple-scattering LUT and lights below-horizon sky-view texels (ADR 0016).
    /// Changing it costs nothing: the LUTs are not rebuilt.
    pub ground_albedo: [f32; 3],
    pub width: u32,
    pub height: u32,
}

impl Default for SkyFrameInput {
    fn default() -> Self {
        Self {
            view_proj: DMat4::IDENTITY,
            up: DVec3::Z,
            height_m: 1.0,
            sun_dir: DVec3::new(0.5f64.sqrt(), 0.0, 0.5f64.sqrt()),
            solar_irradiance: [1.0; 3],
            twilight: None,
            pre_exposure: 1.0,
            ground_albedo: DEFAULT_GROUND_ALBEDO,
            width: 1920,
            height: 1080,
        }
    }
}

#[derive(Debug)]
pub struct SkyState {
    pub lut: SharedLutState,
    pub frame: SkyFrameInput,
    pub steps: u32,
    /// Compute `atmosphere.sky_sh9` (on by default; off only to time its cost).
    pub sh9: bool,
    /// Segments of the per-pixel aerial-perspective march (see `AP_PIXEL_STEPS`).
    pub ap_pixel_steps: u32,
    /// Segments of the sky march above the atmosphere (see `ORBIT_SKY_STEPS`).
    pub orbit_sky_steps: u32,
    /// Keep the sky-view LUT, SH9 and froxels while their inputs stand still (see `HOLD_ANGLE`).
    pub hold: bool,
    pub ap_segment_km: f32,
    /// This frame's `pre_exposure` over the one in the sky-view LUT and in the froxels.
    gain: [f32; 2],
    /// How often the sky-view LUT with SH9, and the froxels, were built.
    pub sky_builds: u64,
    pub ap_builds: u64,
}

pub type SharedSkyState = Arc<Mutex<SkyState>>;

pub fn shared_sky_state(lut: SharedLutState) -> SharedSkyState {
    Arc::new(Mutex::new(SkyState {
        lut,
        frame: SkyFrameInput::default(),
        steps: SKY_VIEW_STEPS,
        sh9: true,
        ap_pixel_steps: AP_PIXEL_STEPS,
        orbit_sky_steps: ORBIT_SKY_STEPS,
        hold: std::env::var("STW_SKY_HOLD").as_deref() != Ok("0"),
        ap_segment_km: std::env::var("STW_AP_SEGMENT_KM").ok().and_then(|v| v.parse().ok()).unwrap_or(AP_SEGMENT_KM),
        gain: [1.0; 2],
        sky_builds: 0,
        ap_builds: 0,
    }))
}

/// Whether a sky table built for `a` still serves `b`, exposure apart (that is a factor).
fn same_sky(a: &SkyFrameInput, b: &SkyFrameInput) -> bool {
    let low = b.sun_dir.dot(b.up) < 0.0 || b.twilight.is_some_and(|(d, _)| d.dot(b.up) < 0.0);
    let angle = if low { 0.25 * HOLD_ANGLE } else { HOLD_ANGLE };
    let near = |x: DVec3, y: DVec3| (x - y).abs().max_element() <= angle;
    let light = |x: [f64; 3], y: [f64; 3]| (0..3).all(|c| (x[c] - y[c]).abs() <= HOLD_LIGHT * x[c].abs());
    near(a.up, b.up)
        && near(a.sun_dir, b.sun_dir)
        && (a.height_m - b.height_m).abs() <= HOLD_HEIGHT_M
        && light(a.solar_irradiance, b.solar_irradiance)
        && (0..3).all(|c| f64::from((a.ground_albedo[c] - b.ground_albedo[c]).abs()) <= HOLD_LIGHT)
        && match (a.twilight, b.twilight) {
            (None, None) => true,
            (Some((da, ea)), Some((db, eb))) => near(da, db) && light(ea, eb),
            _ => false,
        }
        && (0.5..=2.0).contains(&(b.pre_exposure / a.pre_exposure))
}

/// Whether the view rays at the screen's corners turned by no more than `HOLD_VIEW_PX`.
fn same_view(a: &SkyFrameInput, b: &SkyFrameInput) -> bool {
    let (ia, ib) = (a.view_proj.inverse(), b.view_proj.inverse());
    let ray = |m: &DMat4, x: f64, y: f64| m.project_point3(DVec3::new(x, y, 1.0)).normalize();
    let px = (ray(&ib, 0.0, 2.0 / b.height as f64) - ray(&ib, 0.0, 0.0)).length();
    [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
        .iter()
        .all(|&(x, y)| (ray(&ia, x, y) - ray(&ib, x, y)).length() <= HOLD_VIEW_PX * px)
}

/// GPU layout of `SkyFrame` in shaders/atmosphere_frame.slang.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkyFrameGpu {
    pub inv_view_proj: [[f32; 4]; 4],
    pub up: [f32; 4],
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub sun: [f32; 4],
    pub solar: [f32; 4],
    pub twilight: [[f32; 4]; 4],
    pub albedo: [f32; 4],
    /// x: camera height above the local ground (km), not clamped; y: segments of the
    /// per-pixel aerial-perspective march; z: segments of the sky march above the atmosphere;
    /// w: `pre_exposure` over the sky-view LUT's (`albedo` w: over the froxels').
    pub cam: [f32; 4],
    /// xy: render size; z: sky-view samples; w: 1 = accumulate SH9.
    pub size: [u32; 4],
}

impl SkyFrameGpu {
    pub fn new(f: &SkyFrameInput, top_height_m: f64, st: &SkyState) -> Self {
        let up = f.up.normalize();
        let sun = f.sun_dir.normalize();
        // Horizontal basis with x towards the sun's azimuth (any, if the sun is at the zenith).
        let mut east = sun - up * sun.dot(up);
        if east.length() < 1e-9 {
            east = up.any_orthonormal_vector();
        }
        let east = east.normalize();
        let north = up.cross(east);
        let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        // The sky-view LUT is valid inside the atmosphere (B1 to B6); above it the sky
        // pixels are marched per pixel (atmosphere-0006). Clamp 10 m under the top.
        let h_km = (f.height_m.clamp(0.0, top_height_m - 10.0)) * 1e-3;
        let s = f.pre_exposure;
        // Project the light at infinity. Spare basis lanes carry screen UV
        // for depth testing the direct forward lobe in the composite.
        let clip = f.view_proj * sun.extend(0.0);
        let (u, v) = if clip.w > 1e-6 {
            (0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w)
        } else {
            (-1.0, -1.0)
        };
        let mut twilight = f.twilight.map_or([[0.; 4]; 4], |(dir, e)| {
            let horizontal = (dir - up * up.dot(dir)).try_normalize().unwrap_or(east);
            [v4(dir, dir.dot(up)), v4(DVec3::from_array(e) * s, 1.), v4(horizontal, 0.), v4(up.cross(horizontal), 0.)]
        });
        twilight[2][3] = st.ap_segment_km;
        Self {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            up: v4(up, h_km),
            east: v4(east, u),
            north: v4(north, v),
            sun: v4(sun, sun.dot(up)),
            solar: [(f.solar_irradiance[0] * s) as f32, (f.solar_irradiance[1] * s) as f32, (f.solar_irradiance[2] * s) as f32, s as f32],
            twilight,
            albedo: [f.ground_albedo[0], f.ground_albedo[1], f.ground_albedo[2], st.gain[1]],
            cam: [(f.height_m.max(0.0) * 1e-3) as f32, st.ap_pixel_steps.max(1) as f32, st.orbit_sky_steps.max(2) as f32, st.gain[0]],
            size: [f.width, f.height, st.steps, st.sh9 as u32],
        }
    }
}

/// Creates `atmosphere.sky_view_lut`, `atmosphere.sky_sh9`, the froxel volumes and the two
/// uniform buffers (`atmosphere.params`, `atmosphere.frame`) and imports them.
pub fn import_sky(graph: &mut FrameGraph, gpu: &GpuContext) {
    let buf = |id: ResourceId, size, usage| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(id.name()), size, usage, mapped_at_creation: false })
    };
    let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
    graph.import_buffer(ATMO_PARAMS, buf(ATMO_PARAMS, std::mem::size_of::<AtmosphereGpu>() as u64, uniform));
    graph.import_buffer(ATMO_FRAME, buf(ATMO_FRAME, std::mem::size_of::<SkyFrameGpu>() as u64, uniform));
    let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
    graph.import_buffer(SKY_SH9, buf(SKY_SH9, SKY_SH9_BYTES, storage));
    let tex = |id: ResourceId, size: [u32; 3], dimension| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(id.name()),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
            mip_level_count: 1,
            sample_count: 1,
            dimension,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    graph.import_texture(SKY_VIEW_LUT, tex(SKY_VIEW_LUT, [SKY_VIEW_SIZE[0], SKY_VIEW_SIZE[1], 4], wgpu::TextureDimension::D2));
    // The in-scatter's second block of slices holds the aerosol part without its phase.
    for (id, blocks) in [(AP_INSCATTER, 2), (AP_TRANSMITTANCE, 1)] {
        graph.import_texture(id, tex(id, [AP_SIZE, AP_SIZE, blocks * AP_SIZE], wgpu::TextureDimension::D3));
    }
}

/// Pass `atmosphere.sky`: the sky-view LUT with per-workgroup SH9 sums (one dispatch),
/// their total into `atmosphere.sky_sh9` (one 64-thread workgroup), and the
/// aerial-perspective froxels (one thread per froxel column).
pub struct SkyViewPass {
    state: SharedSkyState,
    pipeline: wgpu::ComputePipeline,
    sh9_pipeline: wgpu::ComputePipeline,
    ap_pipeline: wgpu::ComputePipeline,
    sh_partials: wgpu::Buffer,
    sampler: wgpu::Sampler,
    bind: Option<(u64, [wgpu::BindGroup; 3])>,
    /// (LUT rebuilds, graph generation, sky-view samples, SH9 on) of the last build.
    built: Option<(u64, u64, u32, bool)>,
    /// The frames the sky-view LUT and the froxels were built for.
    held: [SkyFrameInput; 2],
}

/// Pass `atmosphere.composite`: two full-screen triangles over `color.hdr`. The first
/// multiplies geometry pixels by the aerial transmittance (per channel; sky pixels by 0),
/// the second adds the in-scattered light (sky pixels: the sky radiance). Two draws
/// because per-channel transmittance needs either this or dual-source blending, which
/// render-core does not enable.
pub struct CompositePass {
    mul: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const SKY_READS: &[ResourceId] = &[TRANSMITTANCE_LUT, MULTISCATTER_LUT, MIE_PHASE_LUT];
const SKY_WRITES: &[ResourceId] = &[SKY_VIEW_LUT, SKY_SH9, ATMO_PARAMS, ATMO_FRAME, AP_INSCATTER, AP_TRANSMITTANCE];
/// What a pass that binds [`consumer_layout`] reads: declare these so the graph orders it
/// after `atmosphere.sky`.
pub const CONSUMER_READS: &[ResourceId] = &[
    TRANSMITTANCE_LUT,
    MULTISCATTER_LUT,
    SKY_VIEW_LUT,
    MIE_PHASE_LUT,
    ATMO_PARAMS,
    ATMO_FRAME,
    SKY_SH9,
    AP_INSCATTER,
    AP_TRANSMITTANCE,
];
const COMPOSITE_READS: &[ResourceId] = &[
    SKY_VIEW_LUT,
    MIE_PHASE_LUT,
    TRANSMITTANCE_LUT,
    MULTISCATTER_LUT,
    VIS_DEPTH,
    ATMO_PARAMS,
    ATMO_FRAME,
    SKY_SH9,
    AP_INSCATTER,
    AP_TRANSMITTANCE,
];
const COMPOSITE_COLOR: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }];

/// Creates both passes. Register `atmosphere.sky` after `atmosphere.lut`; the graph
/// orders them by their resources.
pub fn sky_passes(gpu: &GpuContext, state: SharedSkyState) -> (SkyViewPass, CompositePass) {
    let module = gpu.shader_module("atmosphere.sky", spirv::SKY);
    let compute = |module: &wgpu::ShaderModule, entry: &str| {
        gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let pipeline = compute(&module, "sky_view_main");
    let sh9_pipeline = compute(&gpu.shader_module("atmosphere.sky_sh9", spirv::SKY_SH9), "sky_sh9_main");
    let ap_pipeline = compute(&module, "ap_volume_main");
    let sh_partials = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("atmosphere.sky.sh_partials"),
        size: SKY_VIEW_GROUPS as u64 * SKY_SH9_BYTES,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    // The composite binds the consumer set plus vis.depth (binding 8), explicitly, so both
    // draws share one bind group.
    let mut entries = consumer_entries();
    entries.push(wgpu::BindGroupLayoutEntry {
        binding: 8,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    });
    let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("atmosphere.composite"), entries: &entries });
    let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmosphere.composite"),
        bind_group_layouts: &[Some(&layout)],
        ..Default::default()
    });
    let raster = |entry: &str, color: wgpu::BlendComponent| {
        gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("composite_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    // Alpha is kept as the scene wrote it.
                    blend: Some(wgpu::BlendState {
                        color,
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let mul = raster(
        "composite_mul_fs",
        wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::Src, operation: wgpu::BlendOperation::Add },
    );
    let add = raster(
        "composite_add_fs",
        wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    );
    (
        SkyViewPass { state, pipeline, sh9_pipeline, ap_pipeline, sh_partials, sampler: lut_sampler(gpu), bind: None, built: None, held: [SkyFrameInput::default(); 2] },
        CompositePass { mul, add, layout, bind: None },
    )
}

impl Pass for SkyViewPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: SKY_PASS, kind: PassKind::Compute, reads: SKY_READS, writes: SKY_WRITES, max_dispatches: 3 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let mut st = self.state.lock().unwrap();
        // `atmosphere.lut` ran before this pass: its count changes with the parameters.
        let (params, recomputes) = { let l = st.lut.lock().unwrap(); (l.params, l.recomputes) };
        let top_h = params.top_altitude_m as f64 - params.ground_altitude_m as f64;
        let sh9 = st.sh9;
        let key = Some((recomputes, ctx.generation, st.steps, sh9));
        let kept = st.hold && self.built == key;
        let keep_sky = kept && same_sky(&self.held[0], &st.frame);
        let keep_ap = kept && same_sky(&self.held[1], &st.frame) && same_view(&self.held[1], &st.frame);
        self.built = key;
        if !keep_sky {
            self.held[0] = st.frame;
            st.sky_builds += 1;
        }
        if !keep_ap {
            self.held[1] = st.frame;
            st.ap_builds += 1;
        }
        st.gain = self.held.map(|h| (st.frame.pre_exposure / h.pre_exposure) as f32);
        let frame = SkyFrameGpu::new(&st.frame, top_h, &st);
        drop(st);
        let q = &ctx.gpu.queue;
        if !kept {
            q.write_buffer(
                ctx.resources.buffer(ATMO_PARAMS),
                0,
                bytemuck::bytes_of(&AtmosphereGpu::new(&params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS)),
            );
        }
        q.write_buffer(ctx.resources.buffer(ATMO_FRAME), 0, bytemuck::bytes_of(&frame));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let out = array_view(res.texture(SKY_VIEW_LUT));
            let ms = array_view(res.texture(MULTISCATTER_LUT));
            let tv = wgpu::BindingResource::TextureView;
            let shared = |binding| -> wgpu::BindGroupEntry {
                match binding {
                    0 => wgpu::BindGroupEntry { binding, resource: res.buffer(ATMO_PARAMS).as_entire_binding() },
                    1 => wgpu::BindGroupEntry { binding, resource: tv(res.view(TRANSMITTANCE_LUT)) },
                    2 => wgpu::BindGroupEntry { binding, resource: tv(&ms) },
                    3 => wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    4 => wgpu::BindGroupEntry { binding, resource: res.buffer(ATMO_FRAME).as_entire_binding() },
                    _ => wgpu::BindGroupEntry { binding, resource: tv(res.view(MIE_PHASE_LUT)) },
                }
            };
            let dev = &ctx.gpu.device;
            let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.sky"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    shared(0),
                    shared(1),
                    shared(2),
                    shared(3),
                    shared(4),
                    wgpu::BindGroupEntry { binding: 5, resource: tv(&out) },
                    shared(7),
                    wgpu::BindGroupEntry { binding: 14, resource: self.sh_partials.as_entire_binding() },
                ],
            });
            let bs = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.sky.sh9"),
                layout: &self.sh9_pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.sh_partials.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: res.buffer(SKY_SH9).as_entire_binding() },
                ],
            });
            let ba = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.sky.ap"),
                layout: &self.ap_pipeline.get_bind_group_layout(0),
                entries: &[
                    shared(0),
                    shared(1),
                    shared(2),
                    shared(3),
                    shared(4),
                    shared(7),
                    wgpu::BindGroupEntry { binding: 15, resource: tv(res.view(AP_INSCATTER)) },
                    wgpu::BindGroupEntry { binding: 16, resource: tv(res.view(AP_TRANSMITTANCE)) },
                ],
            });
            self.bind = Some((ctx.generation, [bg, bs, ba]));
        }
        let [bg, bs, ba] = &self.bind.as_ref().unwrap().1;
        if keep_sky && keep_ap {
            return;
        }
        let mut c = ctx.compute();
        if !keep_sky {
            c.set_pipeline(&self.pipeline);
            c.set_bind_group(0, bg, &[]);
            c.dispatch_workgroups(SKY_VIEW_SIZE[0].div_ceil(8), SKY_VIEW_SIZE[1].div_ceil(8), 1);
            if sh9 {
                c.set_pipeline(&self.sh9_pipeline);
                c.set_bind_group(0, bs, &[]);
                c.dispatch_workgroups(1, 1, 1);
            }
        }
        if !keep_ap {
            c.set_pipeline(&self.ap_pipeline);
            c.set_bind_group(0, ba, &[]);
            c.dispatch_workgroups(AP_SIZE.div_ceil(8), AP_SIZE.div_ceil(8), 1);
        }
    }
}

impl Pass for CompositePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: COMPOSITE_PASS,
            kind: PassKind::Raster(RasterTargets { color: COMPOSITE_COLOR, depth: None }),
            reads: COMPOSITE_READS,
            writes: &[],
            max_dispatches: 2,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let depth = res.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor {
                aspect: wgpu::TextureAspect::DepthOnly,
                ..Default::default()
            });
            let bg = consumer_bind_group_with(ctx.gpu, res, &self.layout, Some(&depth));
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut r = ctx.raster();
        r.set_bind_group(0, bg, &[]);
        r.set_pipeline(&self.mul);
        r.draw(0..3, 0..1);
        r.set_pipeline(&self.add);
        r.draw(0..3, 0..1);
    }
}

// ---------------------------------------------------------------- bench and test helpers

/// A graph with the three atmosphere passes and its own `color.hdr` and `vis.depth` at
/// `w` x `h` (benches, tests and gallery renders; in the engine render-core owns both).
/// `vis.depth` is never written here: wgpu zero-initialises it, and reversed-Z 0 means
/// sky everywhere.
pub fn standalone_graph(gpu: &GpuContext, p: crate::AtmosphereParams, w: u32, h: u32) -> (FrameGraph, SharedSkyState) {
    let mut g = FrameGraph::new(gpu, 8);
    crate::lut_pass::import_luts(&mut g, gpu);
    import_sky(&mut g, gpu);
    let tex = |label: &str, format| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    g.import_texture(COLOR_HDR, tex("color.hdr", wgpu::TextureFormat::Rgba16Float));
    g.import_texture(VIS_DEPTH, tex("vis.depth", wgpu::TextureFormat::Depth32Float));
    let lut = crate::lut_pass::shared_state(p);
    stw_render_core::register_pass(&mut g, Box::new(crate::lut_pass::LutPass::new(gpu, lut.clone())));
    let sky = shared_sky_state(lut);
    let (sv, comp) = sky_passes(gpu, sky.clone());
    stw_render_core::register_pass(&mut g, Box::new(sv));
    stw_render_core::register_pass(&mut g, Box::new(comp));
    (g, sky)
}

/// Evaluates the shader function `sky_radiance(dir)` (the composite's lookup, divided by
/// `pre_exposure`) at `dirs` on the GPU, using the sky-view LUT the graph produced in its
/// last frame and the frame state in `state` (blocks). Radiance in W m^-2 sr^-1.
pub fn probe_sky(gpu: &GpuContext, graph: &FrameGraph, state: &SharedSkyState, dirs: &[[f32; 4]]) -> Vec<[f32; 4]> {
    use wgpu::util::DeviceExt;
    let dev = &gpu.device;
    let module = gpu.shader_module("atmosphere.sky.probe", spirv::SKY);
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("probe_sky_main"),
        layout: None,
        module: &module,
        entry_point: Some("probe_sky_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let st = state.lock().unwrap();
    let params = st.lut.lock().unwrap().params;
    let top_h = params.top_altitude_m as f64 - params.ground_altitude_m as f64;
    let frame = SkyFrameGpu::new(&st.frame, top_h, &st);
    drop(st);
    let init = |contents: &[u8], usage| dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
    let atmo = init(bytemuck::bytes_of(&AtmosphereGpu::new(&params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS)), wgpu::BufferUsages::UNIFORM);
    let fr = init(bytemuck::bytes_of(&frame), wgpu::BufferUsages::UNIFORM);
    let q = init(bytemuck::cast_slice(dirs), wgpu::BufferUsages::STORAGE);
    let size = (dirs.len() * 16) as u64;
    let out = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let res = graph.resources();
    let lut = array_view(res.texture(SKY_VIEW_LUT));
    let ms = array_view(res.texture(MULTISCATTER_LUT));
    let sampler = lut_sampler(gpu);
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: atmo.as_entire_binding() },
            // The LUTs of the march above the atmosphere (sky_march_scaled).
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(res.view(TRANSMITTANCE_LUT)) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&ms) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 4, resource: fr.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&lut) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(res.view(MIE_PHASE_LUT)) },
            wgpu::BindGroupEntry { binding: 9, resource: q.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups((dirs.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    dev.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let v: Vec<[f32; 4]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
    v
}

// ---------------------------------------------------------------- consumer binding

/// The atmosphere's descriptor set for other layers' shaders (shaders/atmosphere_frame.slang,
/// included with `#define ATMOSPHERE_SET n`). Explicit, so a shader may use any subset of
/// the functions. Visible to compute, vertex and fragment stages.
pub fn consumer_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("atmosphere consumer set"), entries: &consumer_entries() })
}

/// The entries of [`consumer_layout`].
pub fn consumer_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let vis = wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX_FRAGMENT;
    let uniform = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    };
    let tex = |binding, filterable, view_dimension| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension,
            multisampled: false,
        },
        count: None,
    };
    use wgpu::TextureViewDimension as D;
    vec![
        uniform(0),
        // Rgba32Float: not filterable (manual bilinear in transmittance_from_lut).
        tex(1, false, D::D2),
        tex(2, true, D::D2Array),
        wgpu::BindGroupLayoutEntry { binding: 3, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        uniform(4),
        tex(6, true, D::D2Array),
        tex(7, true, D::D2),
        wgpu::BindGroupLayoutEntry {
            binding: 11,
            visibility: vis,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        },
        tex(12, true, D::D3),
        tex(13, true, D::D3),
    ]
}

/// The atmosphere's descriptor set for [`consumer_layout`], from the graph's resources.
/// Valid after `atmosphere.sky` has run in the frame; rebuild when the graph's resource
/// generation changes.
pub fn consumer_bind_group(gpu: &GpuContext, res: &stw_render_core::Resources, layout: &wgpu::BindGroupLayout) -> wgpu::BindGroup {
    consumer_bind_group_with(gpu, res, layout, None)
}

/// [`consumer_bind_group`], plus `depth` at binding 8 (the composite's layout).
fn consumer_bind_group_with(gpu: &GpuContext, res: &stw_render_core::Resources, layout: &wgpu::BindGroupLayout, depth: Option<&wgpu::TextureView>) -> wgpu::BindGroup {
    let ms = array_view(res.texture(MULTISCATTER_LUT));
    let sky = array_view(res.texture(SKY_VIEW_LUT));
    let sampler = lut_sampler(gpu);
    let tv = wgpu::BindingResource::TextureView;
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource: res.buffer(ATMO_PARAMS).as_entire_binding() },
        wgpu::BindGroupEntry { binding: 1, resource: tv(res.view(TRANSMITTANCE_LUT)) },
        wgpu::BindGroupEntry { binding: 2, resource: tv(&ms) },
        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
        wgpu::BindGroupEntry { binding: 4, resource: res.buffer(ATMO_FRAME).as_entire_binding() },
        wgpu::BindGroupEntry { binding: 6, resource: tv(&sky) },
        wgpu::BindGroupEntry { binding: 7, resource: tv(res.view(MIE_PHASE_LUT)) },
        wgpu::BindGroupEntry { binding: 11, resource: res.buffer(SKY_SH9).as_entire_binding() },
        wgpu::BindGroupEntry { binding: 12, resource: tv(res.view(AP_INSCATTER)) },
        wgpu::BindGroupEntry { binding: 13, resource: tv(res.view(AP_TRANSMITTANCE)) },
    ];
    if let Some(d) = depth {
        entries.push(wgpu::BindGroupEntry { binding: 8, resource: tv(d) });
    }
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("atmosphere consumer set"), layout, entries: &entries })
}

/// What [`probe_consumer`] evaluates for one query.
#[derive(Clone, Copy, Debug)]
pub enum ConsumerQuery {
    /// `sun_radiance(pos_rel_camera)`, metres.
    SunRadiance([f32; 3]),
    /// `sky_irradiance(n)`.
    SkyIrradiance([f32; 3]),
    /// `sky_radiance(dir)`.
    SkyRadiance([f32; 3]),
    /// `apply_aerial_perspective` at screen uv for the point `pos` (metres): transmittance.
    ApTransmittance { uv: [f32; 2], pos: [f32; 3] },
    /// The same: in-scattered radiance (physical units).
    ApInscatter { uv: [f32; 2], pos: [f32; 3] },
}

fn read_back(gpu: &GpuContext, src: &wgpu::Buffer, size: u64) -> Vec<u8> {
    let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("atmosphere.readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    read.slice(..).get_mapped_range().unwrap().to_vec()
}

/// Calls the published shader functions (shaders/atmosphere_frame.slang) from a kernel
/// that binds the atmosphere as descriptor set 1 through [`consumer_layout`], exactly as
/// another layer would, with the uniforms and LUTs of the graph's last frame (blocks).
/// Returns rgb per query.
pub fn probe_consumer(gpu: &GpuContext, graph: &FrameGraph, queries: &[ConsumerQuery]) -> Vec<[f32; 3]> {
    use wgpu::util::DeviceExt;
    let dev = &gpu.device;
    // Two float4 per query: (xyz, mode), (uv, 0, 0).
    let q: Vec<[f32; 4]> = queries
        .iter()
        .flat_map(|q| match *q {
            ConsumerQuery::SunRadiance(v) => [[v[0], v[1], v[2], 0.0], [0.0; 4]],
            ConsumerQuery::SkyIrradiance(v) => [[v[0], v[1], v[2], 1.0], [0.0; 4]],
            ConsumerQuery::SkyRadiance(v) => [[v[0], v[1], v[2], 2.0], [0.0; 4]],
            ConsumerQuery::ApTransmittance { uv, pos } => [[pos[0], pos[1], pos[2], 3.0], [uv[0], uv[1], 0.0, 0.0]],
            ConsumerQuery::ApInscatter { uv, pos } => [[pos[0], pos[1], pos[2], 4.0], [uv[0], uv[1], 0.0, 0.0]],
        })
        .collect();
    let storage = |read_only, binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let own = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("consumer probe io"),
        entries: &[storage(true, 0), storage(false, 1)],
    });
    let atmo = consumer_layout(dev);
    let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("consumer probe"),
        bind_group_layouts: &[Some(&own), Some(&atmo)],
        ..Default::default()
    });
    let module = gpu.shader_module("atmosphere.consumer_probe", spirv::CONSUMER_PROBE);
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("consumer_probe_main"),
        layout: Some(&layout),
        module: &module,
        entry_point: Some("consumer_probe_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let qb = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&q),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = (queries.len() * 16) as u64;
    let out = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg0 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &own,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: qb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });
    let bg1 = consumer_bind_group(gpu, graph.resources(), &atmo);
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg0, &[]);
        pass.set_bind_group(1, &bg1, &[]);
        pass.dispatch_workgroups((queries.len() as u32).div_ceil(64), 1, 1);
    }
    gpu.queue.submit([enc.finish()]);
    let bytes = read_back(gpu, &out, size);
    let v: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
    v.iter().map(|x| [x[0], x[1], x[2]]).collect()
}

/// `atmosphere.sky_sh9` of the graph's last frame (blocks).
pub fn read_sky_sh9(gpu: &GpuContext, graph: &FrameGraph) -> [[f32; 3]; 9] {
    let bytes = read_back(gpu, graph.resources().buffer(SKY_SH9), SKY_SH9_BYTES);
    let v: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
    std::array::from_fn(|i| [v[i][0], v[i][1], v[i][2]])
}
