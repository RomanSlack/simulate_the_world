//! `render.taau` against a supersampled truth, on a scene made of what it must resolve: near
//! blades 0.15 to 0.7 px wide in front of ground that carries detail near one pixel. The scene is
//! point sampled on the CPU through the same jittered camera the layers draw with, so every
//! number below is the pass alone, with no noise from other layers.
//!
//! Levels are display-like: 255 (L / 0.4)^(1 / 2.2), with L in pre-exposed units (sunlit grass
//! is about 0.3, `PRE_EXPOSURE_TARGET` 0.0625).

use glam::{DMat4, DQuat, DVec2, DVec3, DVec4};
use stw_render_core::taau::{Taau, TaauParams, taa_jitter};
use stw_render_core::{FrameGraph, GpuContext, ResourceId, vis};

const COLOR: ResourceId = ResourceId::Shared("color.hdr");
const W: u32 = 192;
const H: u32 = 96;
/// Pixels per radian of the 1080p, 40 degree view.
const PPR: f64 = 1483.6;
const NEAR: f64 = 0.05;

fn hash(x: i64, y: i64, s: u32) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ s.wrapping_mul(0xc2b2_ae3d);
    for _ in 0..2 {
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    }
    f64::from(h ^ (h >> 15)) / 4_294_967_296.0
}

/// A wall of blades at `near_m` in front of a textured wall at `far_m`, camera looking along -Z.
#[derive(Clone, Copy)]
struct Scene {
    near_m: f64,
    far_m: f64,
    /// Blade luminance.
    blade: f64,
    /// Sideways shift of every blade (px), which no motion vector reports.
    sway: f64,
    /// Light on everything.
    sun: f64,
}

impl Scene {
    /// Luminance and distance along the axis for a ray from `cam` along `d`.
    fn trace(&self, cam: DVec3, d: DVec3) -> (f64, f64) {
        let at = |z: f64| {
            let t = z / -d.z;
            DVec2::new(cam.x + d.x * t, cam.y + d.y * t) * PPR / z // in pixels of that wall
        };
        let q = at(self.near_m);
        let c = (q.x / 5.0).floor() as i64;
        let row = (q.y / 60.0).floor() as i64;
        for k in c - 1..=c + 1 {
            let r = |s| hash(k, row, s);
            let axis = self.sway + (k as f64 + r(1)) * 5.0 + (r(2) - 0.5) * 0.15 * (q.y - (row as f64 + 0.5) * 60.0);
            if (q.x - axis).abs() < 0.5 * (0.15 + 0.55 * r(3)) {
                return (self.sun * self.blade * (0.6 + 0.8 * r(4)), self.near_m);
            }
        }
        let g = at(self.far_m);
        let (x, y) = ((g.x / 1.7).floor() as i64, (g.y / 1.7).floor() as i64);
        (self.sun * (0.02 + 0.06 * hash(x, y, 9)), self.far_m)
    }
}

struct Cam {
    pos: DVec3,
    rot: DQuat,
}

impl Cam {
    fn vp(&self) -> DMat4 {
        let fov = 2.0 * (f64::from(H) * 0.5 / PPR).atan();
        DMat4::perspective_infinite_reverse_rh(fov, f64::from(W) / f64::from(H), NEAR) * DMat4::from_quat(self.rot.inverse())
    }
}

/// View direction of image position `p` (pixels) under `inv` (inverse view-projection).
fn ray(inv: &DMat4, p: DVec2) -> DVec3 {
    let n = DVec4::new(p.x / f64::from(W) * 2.0 - 1.0, 1.0 - p.y / f64::from(H) * 2.0, 1.0, 1.0);
    let q = *inv * n;
    (q.truncate() / q.w).normalize()
}

struct Rig {
    gpu: GpuContext,
    graph: FrameGraph,
    params: wgpu::Buffer,
    depth_src: wgpu::Texture,
    depth: wgpu::RenderPipeline,
    depth_bg: wgpu::BindGroup,
    readback: wgpu::Buffer,
    prev: Option<(DMat4, DVec3, f64)>,
}

impl Rig {
    fn new() -> Self {
        use wgpu::TextureUsages as U;
        let gpu = GpuContext::headless().expect("reference device");
        let mut graph = FrameGraph::new(&gpu, 4);
        let tex = |format, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("test.taau"),
                size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        graph.import_texture(COLOR, tex(wgpu::TextureFormat::Rgba16Float, U::COPY_DST | U::COPY_SRC | U::TEXTURE_BINDING));
        graph.import_texture(vis::VIS_DEPTH, tex(wgpu::TextureFormat::Depth32Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING));
        let depth_src = tex(wgpu::TextureFormat::R32Float, U::COPY_DST | U::TEXTURE_BINDING);
        let m = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("test.depth"),
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var src: texture_2d<f32>;
                 @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                     return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0); }
                 @fragment fn fs(@builtin(position) p: vec4f) -> @builtin(frag_depth) f32 {
                     return textureLoad(src, vec2i(p.xy), 0).x; }"
                    .into(),
            ),
        });
        let depth = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test.depth"),
            layout: None,
            vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[] }),
            multiview_mask: None,
            cache: None,
        });
        let depth_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &depth.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&depth_src.create_view(&Default::default())) }],
        });
        stw_render_core::taau::import_motion(&mut graph, &gpu, W, H);
        let taau = Taau::new(&gpu, COLOR, W, H);
        let params = taau.params.clone();
        graph.add_pass(Box::new(taau));
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.readback"),
            size: u64::from(W * 8 * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { gpu, graph, params, depth_src, depth, depth_bg, readback, prev: None }
    }

    /// One frame: point samples `scene` through the jittered camera, resolves, returns luminance.
    fn frame(&mut self, scene: &Scene, cam: &Cam, frame: u64, pre: f64, tune: [f32; 6]) -> Vec<f32> {
        let (jx, jy) = std::env::var("PHASES").map_or_else(|_| taa_jitter(frame), |n| stw_render_core::taau::halton_jitter(frame % n.parse::<u64>().unwrap() + 1));
        let jit = Cam { pos: cam.pos, rot: cam.rot * DQuat::from_rotation_y(-jx / PPR) * DQuat::from_rotation_x(-jy / PPR) };
        let (vp, vpj) = (cam.vp(), jit.vp());
        let inv = vpj.inverse();
        let (mut col, mut dep) = (Vec::with_capacity((W * H * 4) as usize), Vec::with_capacity((W * H) as usize));
        for y in 0..H {
            for x in 0..W {
                let d = ray(&inv, DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5));
                let (l, z) = scene.trace(cam.pos, d);
                let c = vpj * (d * (z / -d.z)).extend(1.0);
                let l = half((l * pre) as f32);
                col.extend([l, l, l, 0]);
                dep.push((c.z / c.w) as f32);
            }
        }
        let size = wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 };
        let layout = |bytes| wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * bytes), rows_per_image: None };
        self.gpu.queue.write_texture(self.graph.resources().texture(COLOR).as_image_copy(), bytemuck::cast_slice(&col), layout(8), size);
        self.gpu.queue.write_texture(self.depth_src.as_image_copy(), bytemuck::cast_slice(&dep), layout(4), size);
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        {
            let view = self.graph.resources().view(vis::VIS_DEPTH);
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&self.depth);
            p.set_bind_group(0, &self.depth_bg, &[]);
            p.draw(0..3, 0..1);
        }
        self.gpu.queue.submit([enc.finish()]);
        let (vp_prev, pos_prev, pre_prev) = self.prev.unwrap_or((vp, cam.pos, pre));
        let delta = cam.pos - pos_prev;
        let m = |x: DMat4| x.as_mat4().to_cols_array_2d();
        let tp = TaauParams {
            inv_vp: m(vp.inverse()),
            vp: m(vp),
            vp_jit: m(vpj),
            inv_vp_jit: m(inv),
            vp_prev: m(vp_prev),
            delta: [delta.x as f32, delta.y as f32, delta.z as f32, tune[1]],
            params: [tune[0], if self.prev.is_none() { 1.0 } else { 0.0 }, W as f32, H as f32],
            tune: [tune[2], tune[3], 0.0, (pre / pre_prev) as f32],
            rest: [tune[4], tune[5], 0.0, 0.0],
        };
        self.gpu.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&tp));
        self.prev = Some((vp, cam.pos, pre));
        self.graph.run_frame(&self.gpu).unwrap();
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.graph.resources().texture(COLOR).as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &self.readback, layout: layout(8) },
            size,
        );
        self.gpu.queue.submit([enc.finish()]);
        self.readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let out = {
            let d = self.readback.slice(..).get_mapped_range().expect("mapped");
            bytemuck::cast_slice::<u8, u16>(&d).chunks(4).map(|c| (f64::from(unhalf(c[1])) / pre) as f32).collect()
        };
        self.readback.unmap();
        out
    }
}

/// Normal range only, which is all the scene uses.
fn half(v: f32) -> u16 {
    let b = v.to_bits() + 0x1000;
    if v < 6.2e-5 { 0 } else { (((b >> 23) - 112) << 10) as u16 | ((b >> 13) & 0x3ff) as u16 }
}

fn unhalf(h: u16) -> f32 {
    if h & 0x7c00 == 0 { f32::from(h & 0x3ff) * 2f32.powi(-24) } else { f32::from_bits(((u32::from(h) >> 10) + 112) << 23 | (u32::from(h) & 0x3ff) << 13) }
}

fn truth(scene: &Scene, cam: &Cam) -> Vec<f32> {
    const N: u32 = 6;
    let inv = cam.vp().inverse();
    let mut o = vec![0f32; (W * H) as usize];
    std::thread::scope(|t| {
        for (j, rows) in o.chunks_mut((W * H / 6) as usize).enumerate() {
            t.spawn(move || {
                for (i, v) in rows.iter_mut().enumerate() {
                    let i = i as u32 + j as u32 * (W * H / 6);
                    let mut s = 0.0;
                    for k in 0..N * N {
                        let q = DVec2::new(f64::from(k % N) + 0.5, f64::from(k / N) + 0.5) / f64::from(N);
                        s += scene.trace(cam.pos, ray(&inv, q + DVec2::new(f64::from(i % W), f64::from(i / W)))).0;
                    }
                    *v = (s / f64::from(N * N)) as f32;
                }
            });
        }
    });
    o
}

fn level(l: f32) -> f32 {
    255.0 * (l / 0.4).clamp(0.0, 1.0).powf(1.0 / 2.2)
}

/// Scores over the last `n` of `frames` (margin of 24 px left out: the pan brings new edges).
#[derive(Debug)]
struct Score {
    /// Mean |(f_t - f_t-1) - (truth_t - truth_t-1)|, levels: false motion.
    tflick: f32,
    /// Mean |f - truth|, levels.
    mae: f32,
    /// Mean luminance over the truth's: 1 keeps the energy of thin things.
    energy: f32,
    /// Horizontal gradient over the truth's: 1 is as sharp as a box pixel.
    sharp: f32,
}

fn run(scene: &Scene, v_m: f64, tune: [f32; 6], frames: u64, n: u64) -> Score {
    let mut rig = Rig::new();
    let (mut last, mut s) = (None, [0f64; 7]);
    let sway = scene.sway;
    for f in 0..frames {
        let scene = &Scene { sway: sway * (0.21 * f as f64).sin(), ..*scene };
        let cam = Cam { pos: DVec3::new(v_m * f as f64, 0.13 * v_m * f as f64, 0.0), rot: DQuat::IDENTITY };
        let img = rig.frame(scene, &cam, f, 1.0, tune);
        if f + n < frames {
            continue;
        }
        let t = truth(scene, &cam);
        for y in 4..H - 4 {
            for x in 24..W - 24 {
                let i = (y * W + x) as usize;
                let (a, b) = (level(img[i]), level(t[i]));
                s[0] += f64::from((a - b).abs());
                s[1] += f64::from(img[i]);
                s[2] += f64::from(t[i]);
                s[3] += f64::from((level(img[i + 1]) - a).abs());
                s[4] += f64::from((level(t[i + 1]) - b).abs());
                if let Some((p, q)) = &last {
                    let (p, q): (&Vec<f32>, &Vec<f32>) = (p, q);
                    s[5] += f64::from(((a - level(p[i])) - (b - level(q[i]))).abs());
                    s[6] += 1.0;
                }
            }
        }
        last = Some((img, t));
    }
    let k = f64::from((W - 48) * (H - 8)) * n as f64;
    assert!(rig.gpu.take_errors().is_empty());
    Score { tflick: (s[5] / s[6]) as f32, mae: (s[0] / k) as f32, energy: (s[1] / s[2]) as f32, sharp: (s[3] / s[4]) as f32 }
}

const GRASS: Scene = Scene { near_m: 5.0, far_m: 8.0, blade: 0.3, sway: 0.0, sun: 1.0 };
/// With the rest rule (`STW_TAA_REST=3,0.5`; off by default, see `taau::REST`).
const RESTED: [f32; 6] = [0.1, 0.4, 1.0, 24.0, 3.0, 0.5];
/// The app's default: without the rest rule.
const PLAIN: [f32; 6] = [0.1, 0.4, 1.0, 24.0, 0.0, 0.5];

/// Error (levels) against the truth 1, 4, 8, 16 and 32 frames after the light on a still scene
/// halves, then after every blade jumps 2.5 px: what the pass keeps of a picture gone stale.
fn settle(tune: [f32; 6]) -> [f32; 10] {
    let cam = Cam { pos: DVec3::ZERO, rot: DQuat::IDENTITY };
    let mut out = [0.0; 10];
    for (j, after) in [Scene { sun: 0.5, ..GRASS }, Scene { sway: 2.5, ..GRASS }].into_iter().enumerate() {
        let mut rig = Rig::new();
        let t = truth(&after, &cam);
        for f in 0..80u64 {
            let img = rig.frame(if f < 48 { &GRASS } else { &after }, &cam, f, 1.0, tune);
            if let Some(i) = [48, 51, 55, 63, 79].iter().position(|&k| k == f) {
                out[j * 5 + i] = img.iter().zip(&t).map(|(&a, &b)| (level(a) - level(b)).abs()).sum::<f32>() / t.len() as f32;
            }
        }
    }
    out
}

/// Not a gate: prints the table the tuning is read from. `STW_TAA="a,a_fast,gamma,speed,rest_gamma,rest_px;..."`.
#[test]
#[ignore]
fn sweep() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (sweep)\n");
        return;
    }
    let sets = std::env::var("STW_TAA").unwrap_or_else(|_| "0.1,0.4,1,24".into());
    for t in sets.split(';') {
        let v: Vec<f32> = t.split(',').map(|x| x.trim().parse().unwrap()).collect();
        let tune = std::array::from_fn(|i| v.get(i).copied().unwrap_or(RESTED[i]));
        for (name, v_m) in [("still", 0.0), ("drift", 0.0003), ("creep", 0.0012), ("strafe", 0.033)] {
            eprintln!("{t:22} {name:7} {:.3?}", run(&GRASS, v_m, tune, 72, 16));
        }
        eprintln!("{t:22} sway    {:.3?}", run(&Scene { sway: 2.0, ..GRASS }, 0.0, tune, 72, 30));
        eprintln!("{t:22} change  {:.2?}", settle(tune));
        eprintln!("{t:22} glint   {:.3?}", run(&Scene { blade: 4.0, ..GRASS }, 0.0, tune, 72, 16));
    }
}

/// Blades thinner than a pixel, camera still: most frames miss them, and a clip box of the current
/// 3 x 3 alone takes them out of the history (19% of the light, two thirds of the sharpness).
#[test]
fn still_thin_blades_survive_the_clip() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (still_thin_blades_survive_the_clip)\n");
        return;
    }
    let (old, new) = (run(&GRASS, 0.0, PLAIN, 72, 16), run(&GRASS, 0.0, RESTED, 72, 16));
    eprintln!("still: before {old:.3?}\n       now    {new:.3?}");
    assert!(new.energy > 0.94 && new.sharp > 0.6 && new.tflick < 0.7 * old.tflick && new.mae < 0.7 * old.mae);
    // moving, nothing changes
    let (old, new) = (run(&GRASS, 0.033, PLAIN, 40, 8), run(&GRASS, 0.033, RESTED, 40, 8));
    assert!((new.tflick - old.tflick).abs() < 0.05 && (new.mae - old.mae).abs() < 0.05, "{old:?} {new:?}");
    // and a stale picture is still gone after half a second
    let (old, new) = (settle(PLAIN), settle(RESTED));
    eprintln!("settle: before {old:.1?}\n        now    {new:.1?}");
    assert!(new[4] <= old[4] && new[9] <= old[9]);
}

/// The history is stored exposed: when the eye adapts, it must follow, or the picture lags and
/// pulses. The same still scene with the exposure falling 8% a frame (a turn from shade to sun)
/// must give the same scene luminance as with the exposure held.
#[test]
fn history_follows_the_exposure() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (history_follows_the_exposure)\n");
        return;
    }
    let cam = Cam { pos: DVec3::ZERO, rot: DQuat::IDENTITY };
    let mean = |falling: bool| {
        let mut rig = Rig::new();
        let mut last = Vec::new();
        for f in 0..40u64 {
            let pre = if falling { 0.92f64.powi(f.saturating_sub(24) as i32) } else { 1.0 };
            last = rig.frame(&GRASS, &cam, f, pre, RESTED);
        }
        last.iter().map(|&v| f64::from(v)).sum::<f64>() / last.len() as f64
    };
    let ratio = mean(true) / mean(false);
    eprintln!("falling exposure over held: {ratio:.4}");
    assert!((ratio - 1.0).abs() < 0.02, "history lags the exposure: {ratio}");
}
