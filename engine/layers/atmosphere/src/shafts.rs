//! `atmosphere.shafts` and `atmosphere.shafts_composite` (ADR 0132): the air in the shadow of
//! clouds and mountains does not glow. Shaders and method: `shaders/shafts.slang`.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::{DMat4, DVec3};
use rayon::prelude::*;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::sky_pass::{self, COLOR_HDR, VIS_DEPTH};

pub const MARCH_PASS: &str = "atmosphere.shafts";
pub const COMPOSITE_PASS: &str = "atmosphere.shafts_composite";
const LOSS: ResourceId = ResourceId::Shared("atmosphere.shaft_loss");
/// Ground samples per side and their spacing: 102 km around the camera.
const N: usize = 512;
const TEXEL_M: f64 = 200.0;
/// The map follows the camera in steps of this many degrees.
const ANCHOR_DEG: f64 = 0.125;
/// No terrain or cloud shades air seen from above this altitude (m).
const TOP_M: f64 = 14_000.0;
/// Below this altitude the ground is surveyed, so that a descent finds the map ready.
const SURVEY_M: f64 = 2.0 * TOP_M;
/// Frames after which a background survey is applied in deterministic mode.
const APPLY_AFTER_FRAMES: u64 = 60;
/// A camera that moves farther than this in one frame was placed, not flown (m).
const JUMP_M: f64 = 10_000.0;

/// Altitude (m above the ellipsoid) of the generated terrain at a latitude and longitude (deg).
pub type GroundFn = Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>;

/// The cloud textures the march reads, by their published names.
#[derive(Clone, Copy, Debug)]
pub struct CloudInputs {
    pub sun_transmittance: ResourceId,
    pub depth: ResourceId,
    pub radiance: ResourceId,
}

/// Placement of the cloud sun-transmittance map and the layers that made it.
#[derive(Clone, Copy, Debug)]
pub struct CloudShade {
    pub centre: DVec3,
    pub axis_u: DVec3,
    pub axis_v: DVec3,
    pub half_m: f64,
    /// Base (m), top (m) and share of the total opacity, per layer.
    pub layers: [[f32; 3]; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct ShaftFrame {
    pub camera: DVec3,
    pub view_proj: DMat4,
    /// Direction to the light the atmosphere scatters this frame.
    pub sun: DVec3,
    pub clouds: Option<CloudShade>,
    /// 1: physical. 0 turns the pass off.
    pub strength: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Gpu {
    inv_view_proj: [[f32; 4]; 4],
    east: [f32; 4],
    north: [f32; 4],
    up: [f32; 4],
    sun: [f32; 4],
    grid: [f32; 4],
    size: [f32; 4],
    cloud_u: [f32; 4],
    cloud_v: [f32; 4],
    layers: [[f32; 4]; 3],
}

struct Shared {
    uniform: wgpu::Buffer,
    ground: wgpu::Texture,
    shade: wgpu::Texture,
    loss: wgpu::Texture,
    white: wgpu::Texture,
    sampler: wgpu::Sampler,
    size: (u32, u32),
    active: bool,
    /// The light direction in map axes the shade map was built for.
    built: Option<DVec3>,
    rebuild: bool,
}

type Survey = ((f64, f64), Vec<f32>);

/// Decides when the ground under the camera is surveyed, and when a frame may wait for it.
struct Ground {
    height: GroundFn,
    /// Centre of the last survey handed out (degrees).
    at: Option<(f64, f64)>,
    pending: Option<(u64, mpsc::Receiver<Survey>)>,
    last: Option<DVec3>,
    frame: u64,
    deterministic: bool,
}

impl Ground {
    /// The heights to upload this frame, if any. Waits only on the first frame of a run, when it
    /// starts low enough to need them. Deterministic (headless) runs also wait after a jump and
    /// apply a background survey a fixed number of frames after its start, so their pictures do
    /// not depend on the machine.
    fn poll(&mut self, camera: DVec3) -> Option<Vec<f32>> {
        let (lat, lon, h) = ecef_to_geodetic(camera);
        let last = self.last.replace(camera);
        self.frame += 1;
        if h >= SURVEY_M {
            return None;
        }
        let snap = |x: f64| (x.to_degrees() / ANCHOR_DEG).round() * ANCHOR_DEG;
        let want = (snap(lat), snap(lon));
        let placed = last.is_none_or(|l| self.deterministic && l.distance(camera) > JUMP_M);
        if placed && h < TOP_M && self.at != Some(want) {
            self.pending = None;
            self.at = Some(want);
            return Some(survey(&self.height, want).1);
        }
        if self.at != Some(want) && self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            let height = self.height.clone();
            std::thread::spawn(move || tx.send(survey(&height, want)));
            self.pending = Some((self.frame, rx));
        }
        let (since, rx) = self.pending.as_ref()?;
        let done = if !self.deterministic {
            rx.try_recv()
        } else if self.frame >= since + APPLY_AFTER_FRAMES {
            rx.recv().map_err(|_| mpsc::TryRecvError::Disconnected)
        } else {
            return None;
        };
        if let Err(mpsc::TryRecvError::Empty) = done {
            return None;
        }
        // A survey that failed is asked for again.
        self.pending = None;
        let (at, heights) = done.ok()?;
        self.at = Some(at);
        Some(heights)
    }
}

/// Handle kept by the app: feeds the two passes each frame.
pub struct Shafts {
    s: Rc<RefCell<Shared>>,
    ground: Ground,
}

fn axes(lat: f64, lon: f64) -> (DVec3, DVec3, DVec3) {
    let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let east = DVec3::Z.cross(up).normalize();
    (east, up.cross(east), up)
}

fn survey(height: &GroundFn, at: (f64, f64)) -> Survey {
    let start = std::time::Instant::now();
    let (east, north, _) = axes(at.0, at.1);
    let origin = geodetic_to_ecef(at.0.to_radians(), at.1.to_radians(), 0.0);
    let q = |k: usize| (k as f64 + 0.5 - 0.5 * N as f64) * TEXEL_M;
    let h = (0..N * N)
        .into_par_iter()
        .map(|k| {
            let (a, b, _) = ecef_to_geodetic(origin + east * q(k % N) + north * q(k / N));
            height(a.to_degrees(), b.to_degrees()) as f32
        })
        .collect();
    println!("stw: shafts ground survey {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    (at, h)
}

impl Shafts {
    /// Adds the passes. Call after every pass that adds aerial perspective (clouds included).
    pub fn register(gpu: &GpuContext, graph: &mut FrameGraph, height: GroundFn, clouds: Option<CloudInputs>, w: u32, h: u32) -> Self {
        let d = &gpu.device;
        use wgpu::{TextureFormat as F, TextureUsages as U};
        let tex = |label, w, h, format, extra| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: U::TEXTURE_BINDING | extra,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let n = N as u32;
        let shared = Shared {
            uniform: d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(MARCH_PASS),
                size: size_of::<Gpu>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            ground: tex("atmosphere.shaft_ground", n, n, F::Rgba16Float, U::COPY_DST),
            shade: tex("atmosphere.shaft_shade", n, n, F::Rgba16Float, U::STORAGE_BINDING),
            loss: tex(LOSS.name(), w.div_ceil(2), h.div_ceil(2), F::Rgba16Float, U::STORAGE_BINDING),
            white: tex("atmosphere.shaft_white", 1, 1, F::Rgba8Unorm, U::COPY_DST),
            sampler: d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            size: (w, h),
            active: false,
            built: None,
            rebuild: false,
        };
        upload(gpu, &shared.white, &[[255u8; 4]]);
        graph.import_texture(LOSS, shared.loss.clone());
        let s = Rc::new(RefCell::new(shared));

        let (cs, fs) = (wgpu::ShaderStages::COMPUTE, wgpu::ShaderStages::FRAGMENT);
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let sampled = |filterable| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let storage = wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: F::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 };
        let filter = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries });
        let pipe_layout = |label, groups: &[&wgpu::BindGroupLayout]| {
            let groups: Vec<_> = groups.iter().map(|g| Some(*g)).collect();
            d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &groups, immediate_size: 0 })
        };
        let module = gpu.shader_module(MARCH_PASS, sky_pass::spirv::SHAFTS);
        let compute = |pl: &wgpu::PipelineLayout, entry| {
            d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(pl), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };
        let shade_layout = layout("atmosphere.shafts shade", &[entry(0, cs, uniform), entry(1, cs, sampled(true)), entry(2, cs, filter), entry(3, cs, storage)]);
        let march_layout = layout(MARCH_PASS, &[
            entry(0, cs, uniform),
            entry(2, cs, filter),
            entry(4, cs, sampled(true)),
            entry(5, cs, sampled(true)),
            entry(6, cs, sampled(false)),
            entry(7, cs, sampled(false)),
            entry(8, cs, sampled(true)),
            entry(9, cs, storage),
        ]);
        let atmo_layout = sky_pass::consumer_layout(d);
        let over_atmo = atmo_layout.clone();
        let mut reads = sky_pass::CONSUMER_READS.to_vec();
        reads.push(VIS_DEPTH);
        if let Some(c) = clouds {
            reads.extend([c.sun_transmittance, c.depth, c.radiance]);
        }
        graph.add_pass(Box::new(MarchPass {
            shade: compute(&pipe_layout("atmosphere.shafts shade", &[&shade_layout]), "shade_main"),
            march: compute(&pipe_layout(MARCH_PASS, &[&march_layout, &atmo_layout]), "march_main"),
            shade_layout,
            march_layout,
            atmo_layout,
            clouds,
            reads: Box::leak(reads.into_boxed_slice()),
            s: s.clone(),
            bind: None,
        }));

        let over_layout = layout(COMPOSITE_PASS, &[entry(0, fs, uniform), entry(2, fs, filter), entry(6, fs, sampled(false)), entry(8, fs, sampled(true)), entry(10, fs, sampled(false))]);
        let mut over_reads = sky_pass::CONSUMER_READS.to_vec();
        over_reads.extend([LOSS, VIS_DEPTH]);
        over_reads.extend(clouds.map(|c| c.radiance));
        let blend = |src, dst, operation| wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation };
        use wgpu::{BlendFactor::{One, Zero}, BlendOperation::{Add, ReverseSubtract}};
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(COMPOSITE_PASS),
            layout: Some(&pipe_layout(COMPOSITE_PASS, &[&over_layout, &over_atmo])),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("shafts_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("shafts_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: F::Rgba16Float,
                    blend: Some(wgpu::BlendState { color: blend(One, One, ReverseSubtract), alpha: blend(Zero, One, Add) }),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        graph.add_pass(Box::new(OverPass { pipeline, layout: over_layout, atmo_layout: over_atmo, clouds, reads: Box::leak(over_reads.into_boxed_slice()), s: s.clone(), bind: None }));
        for p in [MARCH_PASS, COMPOSITE_PASS] {
            graph.set_timing_group(p, MARCH_PASS);
        }
        Shafts { s, ground: Ground { height, at: None, pending: None, last: None, frame: 0, deterministic: true } }
    }

    /// Off (windowed): a survey is applied as soon as it is ready and no frame but the first waits.
    pub fn set_deterministic(&mut self, on: bool) {
        self.ground.deterministic = on;
    }

    pub fn set_frame(&mut self, gpu: &GpuContext, f: &ShaftFrame) {
        let mut s = self.s.borrow_mut();
        s.active = false;
        if f.strength <= 0.0 {
            return;
        }
        if let Some(heights) = self.ground.poll(f.camera) {
            let texels: Vec<[u16; 4]> = heights.iter().map(|&v| [half(v), 0, 0, 0]).collect();
            upload(gpu, &s.ground, &texels);
            s.built = None;
        }
        let h = ecef_to_geodetic(f.camera).2;
        let Some(at) = self.ground.at else { return };
        let (east, north, up) = axes(at.0, at.1);
        let rel = f.camera - geodetic_to_ecef(at.0.to_radians(), at.1.to_radians(), 0.0);
        // Not yet surveyed here (after a jump): the axes of a far map would be tilted.
        s.active = h < TOP_M && rel.length() < 0.5 * N as f64 * TEXEL_M;
        if !s.active {
            return;
        }
        let v = |d: DVec3, w: f64| [d.x as f32, d.y as f32, d.z as f32, w as f32];
        // 0.02 degrees of sun is the width of a texel seen from 6 km.
        s.rebuild = s.built.is_none_or(|b| b.dot(f.sun) < 0.02f64.to_radians().cos());
        if s.rebuild {
            s.built = Some(f.sun);
        }
        let map = |axis: DVec3, c: &CloudShade| v(axis / (2.0 * c.half_m), (f.camera - c.centre).dot(axis) / (2.0 * c.half_m) + 0.5);
        let g = Gpu {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            east: v(east, rel.dot(east)),
            north: v(north, rel.dot(north)),
            up: v(up, h),
            sun: v(f.sun, f.sun.dot(up)),
            grid: [(0.5 * N as f64 * TEXEL_M) as f32, TEXEL_M as f32, f.strength * (1.0 - ((h - 0.8 * TOP_M) / (0.2 * TOP_M)).clamp(0.0, 1.0)) as f32, f.clouds.is_some() as u32 as f32],
            size: [s.size.0 as f32, s.size.1 as f32, s.size.0.div_ceil(2) as f32, s.size.1.div_ceil(2) as f32],
            cloud_u: f.clouds.as_ref().map_or([0.0; 4], |c| map(c.axis_u, c)),
            cloud_v: f.clouds.as_ref().map_or([0.0; 4], |c| map(c.axis_v, c)),
            layers: f.clouds.map_or([[0.0; 4]; 3], |c| c.layers.map(|l| [l[0], l[1], l[2], 0.0])),
        };
        gpu.queue.write_buffer(&s.uniform, 0, bytemuck::bytes_of(&g));
    }
}

/// IEEE half of a height in metres (positive normals and zero are all it meets on land).
fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 255) as i32 - 112;
    if e <= 0 {
        return sign;
    }
    // Rounding may carry into the exponent, which is the right answer.
    sign | ((((e as u32) << 10 | (b >> 13) & 0x3ff) + ((b >> 12) & 1)) as u16)
}

fn upload<T: bytemuck::Pod>(gpu: &GpuContext, t: &wgpu::Texture, data: &[T]) {
    let s = t.size();
    gpu.queue.write_texture(
        t.as_image_copy(),
        bytemuck::cast_slice(data),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s.width * size_of::<T>() as u32), rows_per_image: Some(s.height) },
        s,
    );
}

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}

fn depth_view(ctx: &PassContext) -> wgpu::TextureView {
    ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

fn bind(gpu: &GpuContext, layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]) -> wgpu::BindGroup {
    let entries: Vec<_> = entries.iter().map(|(binding, r)| wgpu::BindGroupEntry { binding: *binding, resource: r.clone() }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(MARCH_PASS), layout, entries: &entries })
}

struct MarchPass {
    shade: wgpu::ComputePipeline,
    march: wgpu::ComputePipeline,
    shade_layout: wgpu::BindGroupLayout,
    march_layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    clouds: Option<CloudInputs>,
    reads: &'static [ResourceId],
    s: Rc<RefCell<Shared>>,
    bind: Option<(u64, [wgpu::BindGroup; 3])>,
}

impl Pass for MarchPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: MARCH_PASS, kind: PassKind::Compute, reads: self.reads, writes: &[LOSS], max_dispatches: 2 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        use wgpu::BindingResource::{Sampler, TextureView};
        let mut s = self.s.borrow_mut();
        if !s.active {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let white = view(&s.white);
            let shade = view(&s.shade);
            let depth = depth_view(ctx);
            let r = ctx.resources;
            let [a, b, c] = match &self.clouds {
                Some(c) => [r.view(c.sun_transmittance), r.view(c.depth), r.view(c.radiance)],
                None => [&white; 3],
            };
            let own = bind(ctx.gpu, &self.shade_layout, &[(0, s.uniform.as_entire_binding()), (1, TextureView(&view(&s.ground))), (2, Sampler(&s.sampler)), (3, TextureView(&shade))]);
            let march = bind(ctx.gpu, &self.march_layout, &[
                (0, s.uniform.as_entire_binding()),
                (2, Sampler(&s.sampler)),
                (4, TextureView(&shade)),
                (5, TextureView(a)),
                (6, TextureView(&depth)),
                (7, TextureView(b)),
                (8, TextureView(c)),
                (9, TextureView(&view(&s.loss))),
            ]);
            let atmo = sky_pass::consumer_bind_group(ctx.gpu, r, &self.atmo_layout);
            self.bind = Some((ctx.generation, [own, march, atmo]));
        }
        let [own, march, atmo] = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        if std::mem::take(&mut s.rebuild) {
            c.set_pipeline(&self.shade);
            c.set_bind_group(0, own, &[]);
            c.dispatch_workgroups(N as u32 / 8, N as u32 / 8, 1);
        }
        c.set_pipeline(&self.march);
        c.set_bind_group(0, march, &[]);
        c.set_bind_group(1, atmo, &[]);
        c.dispatch_workgroups(s.size.0.div_ceil(16), s.size.1.div_ceil(16), 1);
    }
}

struct OverPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    clouds: Option<CloudInputs>,
    reads: &'static [ResourceId],
    s: Rc<RefCell<Shared>>,
    bind: Option<(u64, [wgpu::BindGroup; 2])>,
}

impl Pass for OverPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: COMPOSITE_PASS,
            kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }),
            reads: self.reads,
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        use wgpu::BindingResource::TextureView;
        let s = self.s.borrow();
        if !s.active {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let white = view(&s.white);
            let cloud = self.clouds.map_or(&white, |c| ctx.resources.view(c.radiance));
            let g = bind(ctx.gpu, &self.layout, &[
                (0, s.uniform.as_entire_binding()),
                (2, wgpu::BindingResource::Sampler(&s.sampler)),
                (6, TextureView(&depth_view(ctx))),
                (8, TextureView(cloud)),
                (10, TextureView(&view(&s.loss))),
            ]);
            let atmo = sky_pass::consumer_bind_group(ctx.gpu, ctx.resources, &self.atmo_layout);
            self.bind = Some((ctx.generation, [g, atmo]));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        let [own, atmo] = &self.bind.as_ref().unwrap().1;
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_hold_heights() {
        for (v, want) in [(0.0, 0x0000), (1.0, 0x3c00), (2048.0, 0x6800), (2050.0, 0x6801), (-86.0, 0xd560), (4095.9, 0x6c00)] {
            assert_eq!(half(v), want, "{v}");
        }
    }

    #[test]
    fn survey_follows_the_ground_and_its_axes() {
        // Ground that rises to the north: rows go north, columns go east.
        let h: GroundFn = Arc::new(|lat, _| (lat - 40.0) * 1000.0);
        let (_, g) = survey(&h, (40.0, -112.0));
        assert!((g[N * N / 2 + N / 2] - 0.9).abs() < 0.2);
        assert!(g[(N - 1) * N] > 400.0 && g[N - 1] < -400.0);
    }

    /// Ground whose survey stands still until `open` is dropped, and the camera over it.
    fn gated() -> (Ground, mpsc::Sender<()>) {
        let (open, gate) = mpsc::channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        let height: GroundFn = Arc::new(move |_, _| {
            let _ = gate.lock().unwrap().recv();
            1500.0
        });
        (Ground { height, at: None, pending: None, last: None, frame: 0, deterministic: false }, open)
    }

    fn over(lat: f64, h: f64) -> DVec3 {
        geodetic_to_ecef(lat.to_radians(), (-112f64).to_radians(), h)
    }

    #[test]
    fn a_descent_never_waits_for_the_ground() {
        // A thread, so that a wait fails the test instead of hanging it.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut g, open) = gated();
            // From 400 km down through 14 km to 2 km while the survey cannot finish.
            for k in 0..200 {
                let t = k as f64 / 199.0;
                assert!(g.poll(over(40.0, 400e3 * (5e-3f64).powf(t))).is_none());
            }
            assert!(g.at.is_none() && g.pending.is_some());
            drop(open);
            let got = (0..5000).find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(2));
                g.poll(over(40.0, 2e3))
            });
            tx.send((got.map(|h| h[0]), g.at)).unwrap();
        });
        let (h, at) = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("a frame of the descent waited");
        assert_eq!((h, at), (Some(1500.0), Some((40.0, -112.0))));
    }

    #[test]
    fn a_run_that_starts_low_has_its_ground_on_the_first_frame() {
        let (mut g, open) = gated();
        drop(open);
        assert!(g.poll(over(40.0, 2e3)).is_some());
        assert!(g.poll(over(40.0, 2e3)).is_none(), "the same ground is not surveyed twice");
    }

    #[test]
    fn headless_runs_apply_the_ground_on_a_fixed_frame() {
        let (mut g, open) = gated();
        drop(open);
        g.deterministic = true;
        assert!(g.poll(over(40.0, 100e3)).is_none());
        let n = (1..).find(|_| g.poll(over(40.0, 20e3)).is_some());
        assert_eq!(n, Some(APPLY_AFTER_FRAMES as i32 + 1));
        // Placed somewhere else: that very frame has its ground.
        assert!(g.poll(over(41.0, 2e3)).is_some());
        assert_eq!(g.at, Some((41.0, -112.0)));
    }
}
