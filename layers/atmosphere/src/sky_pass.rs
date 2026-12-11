//! Passes `atmosphere.sky` (sky-view LUT, every frame) and `atmosphere.composite` (sky
//! pixels written to `color.hdr`), atmosphere-0004. Shader: shaders/sky.slang.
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

/// Two layers of `SKY_VIEW_SIZE`, `Rgba16Float`: layer 0 Rayleigh single scattering,
/// multiple scattering and the ground; layer 1 aerosol single scattering without its
/// phase function. Both times solar irradiance and `pre_exposure`.
pub const SKY_VIEW_LUT: ResourceId = ResourceId::Shared("atmosphere.sky_view_lut");
pub const SKY_VIEW_SIZE: [u32; 2] = [192, 108];
/// Samples along each sky-view ray (quadratic spacing). Hillaire 2020 uses about 30.
pub const SKY_VIEW_STEPS: u32 = 32;

pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const VIS_DEPTH: ResourceId = ResourceId::Shared("vis.depth");

pub mod spirv {
    pub const SKY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky.spv"));
}

/// What the sky needs to know about the frame. Directions are in the camera-relative
/// world frame of `view_proj` (rotation only, no translation).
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
}

pub type SharedSkyState = Arc<Mutex<SkyState>>;

pub fn shared_sky_state(lut: SharedLutState) -> SharedSkyState {
    Arc::new(Mutex::new(SkyState { lut, frame: SkyFrameInput::default(), steps: SKY_VIEW_STEPS }))
}

/// GPU layout of `SkyFrame` in shaders/sky.slang.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkyFrameGpu {
    pub inv_view_proj: [[f32; 4]; 4],
    pub up: [f32; 4],
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub sun: [f32; 4],
    pub solar: [f32; 4],
    pub albedo: [f32; 4],
    pub size: [u32; 4],
}

impl SkyFrameGpu {
    pub fn new(f: &SkyFrameInput, top_height_m: f64, steps: u32) -> Self {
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
        // The sky-view LUT is valid inside the atmosphere (B1 to B6); above it the orbit
        // path of atmosphere-0006 takes over. Clamp 10 m under the top.
        let h_km = (f.height_m.clamp(0.0, top_height_m - 10.0)) * 1e-3;
        let s = f.pre_exposure;
        Self {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            up: v4(up, h_km),
            east: v4(east, 0.0),
            north: v4(north, 0.0),
            sun: v4(sun, sun.dot(up)),
            solar: [(f.solar_irradiance[0] * s) as f32, (f.solar_irradiance[1] * s) as f32, (f.solar_irradiance[2] * s) as f32, s as f32],
            albedo: [f.ground_albedo[0], f.ground_albedo[1], f.ground_albedo[2], 0.0],
            size: [f.width, f.height, steps, 0],
        }
    }
}

/// Creates `atmosphere.sky_view_lut` and imports it.
pub fn import_sky(graph: &mut FrameGraph, gpu: &GpuContext) {
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(SKY_VIEW_LUT.name()),
        size: wgpu::Extent3d { width: SKY_VIEW_SIZE[0], height: SKY_VIEW_SIZE[1], depth_or_array_layers: 2 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    graph.import_texture(SKY_VIEW_LUT, t);
}

/// The two uniform buffers both passes read, written once per frame by `atmosphere.sky`.
struct Uniforms {
    atmo: wgpu::Buffer,
    frame: wgpu::Buffer,
}

impl Uniforms {
    fn new(gpu: &GpuContext) -> Arc<Self> {
        let buf = |label, size| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Arc::new(Self {
            atmo: buf("atmosphere.sky.params", std::mem::size_of::<AtmosphereGpu>() as u64),
            frame: buf("atmosphere.sky.frame", std::mem::size_of::<SkyFrameGpu>() as u64),
        })
    }
}

/// Pass `atmosphere.sky`: one dispatch over the sky-view LUT.
pub struct SkyViewPass {
    state: SharedSkyState,
    uniforms: Arc<Uniforms>,
    pipeline: wgpu::ComputePipeline,
    sampler: wgpu::Sampler,
    bind: Option<(u64, wgpu::BindGroup)>,
}

/// Pass `atmosphere.composite`: one full-screen triangle over `color.hdr`, writing sky
/// pixels (reversed-Z depth 0) and leaving geometry untouched.
pub struct CompositePass {
    uniforms: Arc<Uniforms>,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const SKY_READS: &[ResourceId] = &[TRANSMITTANCE_LUT, MULTISCATTER_LUT];
const SKY_WRITES: &[ResourceId] = &[SKY_VIEW_LUT];
const COMPOSITE_READS: &[ResourceId] = &[SKY_VIEW_LUT, MIE_PHASE_LUT, VIS_DEPTH];
const COMPOSITE_COLOR: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }];

/// Creates both passes, sharing their uniforms. Register `atmosphere.sky` after
/// `atmosphere.lut`; the graph orders them by their resources.
pub fn sky_passes(gpu: &GpuContext, state: SharedSkyState) -> (SkyViewPass, CompositePass) {
    let module = gpu.shader_module("atmosphere.sky", spirv::SKY);
    let uniforms = Uniforms::new(gpu);
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("sky_view_main"),
        layout: None,
        module: &module,
        entry_point: Some("sky_view_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let raster = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("atmosphere.composite"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("composite_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("composite_fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    (
        SkyViewPass { state, uniforms: uniforms.clone(), pipeline, sampler: lut_sampler(gpu), bind: None },
        CompositePass { uniforms, pipeline: raster, sampler: lut_sampler(gpu), bind: None },
    )
}

impl Pass for SkyViewPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: SKY_PASS, kind: PassKind::Compute, reads: SKY_READS, writes: SKY_WRITES, max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let st = self.state.lock().unwrap();
        let params = st.lut.lock().unwrap().params;
        let top_h = params.top_altitude_m as f64 - params.ground_altitude_m as f64;
        let frame = SkyFrameGpu::new(&st.frame, top_h, st.steps);
        drop(st);
        let q = &ctx.gpu.queue;
        q.write_buffer(&self.uniforms.atmo, 0, bytemuck::bytes_of(&AtmosphereGpu::new(&params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS)));
        q.write_buffer(&self.uniforms.frame, 0, bytemuck::bytes_of(&frame));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let out = array_view(ctx.resources.texture(SKY_VIEW_LUT));
            let ms = array_view(ctx.resources.texture(MULTISCATTER_LUT));
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.sky"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.atmo.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(ctx.resources.view(TRANSMITTANCE_LUT)) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&ms) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: self.uniforms.frame.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&out) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(SKY_VIEW_SIZE[0].div_ceil(8), SKY_VIEW_SIZE[1].div_ceil(8), 1);
    }
}

impl Pass for CompositePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: COMPOSITE_PASS,
            kind: PassKind::Raster(RasterTargets { color: COMPOSITE_COLOR, depth: None }),
            reads: COMPOSITE_READS,
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let lut = array_view(ctx.resources.texture(SKY_VIEW_LUT));
            let depth = ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor {
                aspect: wgpu::TextureAspect::DepthOnly,
                ..Default::default()
            });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.composite"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.atmo.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: self.uniforms.frame.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&lut) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(ctx.resources.view(MIE_PHASE_LUT)) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&depth) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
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
    let frame = SkyFrameGpu::new(&st.frame, top_h, st.steps);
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
    let sampler = lut_sampler(gpu);
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: atmo.as_entire_binding() },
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
