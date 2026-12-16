//! Spike S8: zoom from 1 m to 10 um above one hero grass blade, down to its
//! epidermal cells and stomata, in real time. See tasks/spikes/s8b-blade-realism.md
//! and README.md. Throwaway code.
//!
//! Usage: s8b-blade-realism <mode> [options]
//!   modes: zoom | handoff | closeups | determinism
//!   --quick            960x540, 240 frames, 2 reps (about a minute)
//!   --frames N         zoom frames (default 1200 = 20 s at 60 fps)
//!   --video            zoom: pipe every frame to ffmpeg and log frame-to-frame change
//!   --reps N           render each frame N times; timings use reps 2..N (keeps clocks up)
//!   --handoff-mm D     camera distance where relief marching takes over (default 40)
//!   --no-relief        never switch to relief (cost baseline)
//!   --microscope       blend to the transmitted-light microscope look below 100 um
//!   --tag NAME         output name suffix
//! Output: ../../out/s8b/

mod layout;

use glam::{DMat4, DVec3};
use std::io::Write;
use std::path::PathBuf;
use wgpu::util::DeviceExt;

const FOV_Y_DEG: f64 = 40.0;
const SEED: u32 = 0x5eed_0008;
const BLADE_TH: f64 = 200e-6; // blade thickness (m), unverified typical value
const SHELL_UM: f64 = 40.0; // relief shell height, = H_MAX in epidermis.wgsl

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 3],
    nrm: [f32; 3],
    tng: [f32; 3],
    uv: [f32; 2],
    face: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    cam: [f32; 4],
    lat: [i32; 4],
    fx: [f32; 4],
    res: [f32; 4],
    ext: [f32; 4], // x SEM look blend
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Draw {
    offset: [f32; 4],
    kind: [u32; 4],
}

fn halton(mut i: u32, b: u32) -> f64 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= b as f64;
        r += f * (i % b) as f64;
        i /= b;
    }
    r
}

fn lowbias32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}
fn hrand(a: u32, b: u32) -> f64 {
    (lowbias32(a ^ lowbias32(b ^ SEED)) >> 8) as f64 / 16_777_216.0
}
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---- blades -------------------------------------------------------------------

/// A blade is a circular-arc ribbon with a rounded V-fold across.
#[derive(Clone, Copy)]
struct Blade {
    base: DVec3,
    az: f64,
    th0: f64,
    th1: f64,
    len: f64,
    width: f64,
    fold: f64,
    id: u32,
}

impl Blade {
    fn axes(&self) -> (DVec3, DVec3, DVec3) {
        let h = DVec3::new(self.az.cos(), self.az.sin(), 0.0);
        let z = DVec3::Z;
        (h, z.cross(h), z)
    }
    fn center(&self, s: f64) -> (DVec3, DVec3, DVec3) {
        let (h, b, z) = self.axes();
        let k = (self.th1 - self.th0) / self.len;
        let th = self.th0 + k * s;
        let c = if k.abs() < 1e-9 {
            self.base + (z * self.th0.cos() + h * self.th0.sin()) * s
        } else {
            self.base + z * ((th.sin() - self.th0.sin()) / k) + h * ((self.th0.cos() - th.cos()) / k)
        };
        let t = z * th.cos() + h * th.sin();
        (c, t, t.cross(b))
    }
    fn half_width(&self, s: f64) -> f64 {
        let base = 0.75 + 0.25 * smoothstep(0.0, 0.03, s);
        let tip = ((self.len - s) / 0.07).clamp(0.0, 1.0).powf(0.7);
        0.5 * self.width * base * tip
    }
    fn point(&self, s: f64, v: f64) -> DVec3 {
        let (_, b, _) = self.axes();
        let (c, _, n) = self.center(s);
        let v0 = 150e-6;
        c + b * (v * self.fold.cos()) + n * (((v * v + v0 * v0).sqrt() - v0) * self.fold.sin())
    }
    /// Position, tangent along s, and adaxial normal.
    fn surf(&self, s: f64, v: f64) -> (DVec3, DVec3, DVec3) {
        let e = 1e-6;
        let p = self.point(s, v);
        let ds = (self.point(s + e, v) - self.point(s - e, v)) / (2.0 * e);
        let dv = (self.point(s, v + e) - self.point(s, v - e)) / (2.0 * e);
        let n = ds.cross(dv).normalize();
        (p, ds.normalize(), n)
    }
}

#[allow(clippy::too_many_arguments)]
fn blade_mesh(
    bl: &Blade,
    ns: usize,
    nv: usize,
    anchor: DVec3,
    uv_anchor: (f64, f64),
    hero: bool,
    verts: &mut Vec<Vertex>,
    idx: &mut Vec<u32>,
) {
    let faces: &[f64] = if hero { &[1.0, -1.0] } else { &[1.0] };
    for &face in faces {
        let base = verts.len() as u32;
        for i in 0..=ns {
            let s = bl.len * i as f64 / ns as f64;
            let hw = bl.half_width(s).max(1e-6);
            for j in 0..=nv {
                let v = -hw + 2.0 * hw * j as f64 / nv as f64;
                let (p, t, n) = bl.surf(s, v);
                let off = if !hero {
                    0.0
                } else if face > 0.0 {
                    0.5 * BLADE_TH
                } else {
                    -0.5 * BLADE_TH
                };
                let q = p + n * off - anchor;
                verts.push(Vertex {
                    pos: q.as_vec3().to_array(),
                    nrm: (n * face).as_vec3().to_array(),
                    tng: t.as_vec3().to_array(),
                    uv: [(s * 1e6 - uv_anchor.0) as f32, (v * 1e6 - uv_anchor.1) as f32],
                    // background blades carry their id (> 0) in the face attribute
                    face: if hero { face as f32 } else { 1.0 + bl.id as f32 },
                });
            }
        }
        let row = (nv + 1) as u32;
        for i in 0..ns as u32 {
            for j in 0..nv as u32 {
                let a = base + i * row + j;
                idx.extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
}

// ---- camera -------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Cam {
    pos: DVec3,
    fwd: DVec3,
    up: DVec3,
    dist: f64,
}

struct Scene {
    hero: Blade,
    anchor: DVec3,
    tn: DVec3,
    tt: DVec3,
    tb: DVec3,
    au: i32,
    av: i32,
    target_uv: (f64, f64),
    sun: DVec3,
}

fn slerp(a: DVec3, b: DVec3, w: f64) -> DVec3 {
    let d = a.dot(b).clamp(-1.0, 1.0);
    let om = d.acos();
    if om < 1e-6 {
        return b;
    }
    ((a * ((1.0 - w) * om).sin() + b * (w * om).sin()) / om.sin()).normalize()
}

/// Logarithmic zoom: distance to the target stoma 1 m -> 10 um.
fn zoom_cam(sc: &Scene, t: f64) -> Cam {
    let dist = 10f64.powf(-5.0 * t);
    let w = smoothstep(0.02, 0.75, t);
    let az = (35.0 - 25.0 * t).to_radians();
    let el = 30f64.to_radians();
    let far = DVec3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin());
    let hp = (far - sc.tn * far.dot(sc.tn)).normalize();
    let tilt = (28.0 - 16.0 * smoothstep(0.6, 1.0, t)).to_radians();
    let near = (sc.tn * tilt.cos() + hp * tilt.sin()).normalize();
    let dir = slerp(far, near, w);
    let up = (DVec3::Z * (1.0 - w) + sc.tb * w).normalize();
    // the last decade drifts from the pore centre onto one guard cell (at 10 um
    // the view is only 7 x 4 um, and the pore itself is a dark slot)
    let look = sc.anchor + (sc.tb * 2.9e-6 + sc.tn * 0.7e-6) * smoothstep(0.78, 1.0, t);
    Cam { pos: look + dir * dist, fwd: -dir, up, dist }
}

/// Camera looking at a surface point (local um offset from the target) from
/// distance d, tilted `tilt` deg from the normal towards azimuth `az` deg in the
/// tangent plane (0 = +u, along the blade towards the tip).
fn local_cam(sc: &Scene, look_um: (f64, f64), d: f64, tilt: f64, az: f64) -> Cam {
    let (s, v) = ((sc.target_uv.0 + look_um.0) * 1e-6, (sc.target_uv.1 + look_um.1) * 1e-6);
    let (p, _, n) = sc.hero.surf(s, v);
    let look = p + n * (0.5 * BLADE_TH);
    let (tilt, az) = (tilt.to_radians(), az.to_radians());
    let h = sc.tt * az.cos() + sc.tb * az.sin();
    let dir = (sc.tn * tilt.cos() + h * tilt.sin()).normalize();
    let up = if tilt.abs() < 1e-3 { sc.tb } else { (sc.tn - dir * sc.tn.dot(dir)).normalize() };
    Cam { pos: look + dir * d, fwd: -dir, up, dist: d }
}

fn view_proj(cam: &Cam, w: u32, h: u32, jit: (f64, f64)) -> DMat4 {
    let near = (cam.dist * 0.03).max(1e-10);
    let proj = DMat4::perspective_infinite_reverse_rh(FOV_Y_DEG.to_radians(), w as f64 / h as f64, near);
    let j = DMat4::from_translation(DVec3::new(2.0 * jit.0 / w as f64, 2.0 * jit.1 / h as f64, 0.0));
    j * proj * DMat4::look_to_rh(DVec3::ZERO, cam.fwd, cam.up)
}

// ---- GPU ----------------------------------------------------------------------

struct Mesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    n: u32,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    w: u32,
    h: u32,
    ts_period: f64,
    out_tex: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    dep_view: wgpu::TextureView,
    zbuf_view: wgpu::TextureView,
    out_view: wgpu::TextureView,
    sky: wgpu::RenderPipeline,
    blade: wgpu::RenderPipeline,
    ground: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    pre: wgpu::RenderPipeline,
    coarse_view: wgpu::TextureView,
    coarse_z_view: wgpu::TextureView,
    coarse_bg: wgpu::BindGroup,
    gbuf: wgpu::Buffer,
    gbg: wgpu::BindGroup,
    post_bg: wgpu::BindGroup,
    // S8b temporal accumulation: ping-pong history, post reads the TAA output
    taa: wgpu::RenderPipeline,
    taa_ub: wgpu::Buffer,
    hist_views: [wgpu::TextureView; 2],
    taa_bgs: [wgpu::BindGroup; 2],  // [i]: reads history i, written into 1 - i
    post_taa_bgs: [wgpu::BindGroup; 2], // [i]: post reading history i
    taa_state: std::cell::RefCell<Option<(DMat4, DVec3)>>, // previous unjittered view-proj, camera position
    taa_frame: std::cell::Cell<u32>,
    draw_bufs: Vec<wgpu::Buffer>,
    draw_bgs: Vec<wgpu::BindGroup>,
    meshes: Vec<Mesh>, // 0 ground, 1 background blades, 2 hero
    qs: wgpu::QuerySet,
    ts_resolve: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    px_read: wgpu::Buffer,
    max_reps: u32,
    adapter_info: wgpu::AdapterInfo,
    // untimed busy work in front of every frame keeps the GPU in P0 (S1b lesson)
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    heat_ub: wgpu::Buffer,
    heat_iters: std::cell::Cell<u32>,
    heat_ms: f64,
}

const HEAT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> b: array<f32>;
@group(0) @binding(1) var<uniform> it: vec4<u32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = b[id.x];
    for (var i = 0u; i < it.x; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    b[id.x] = x;
}
"#;

/// Diagnostic switches (--debug N): 1 no cells, 2 no prickles, 4 no sun shadow, 8 no specular.
static DEBUG_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
thread_local! {
    // TAA neighbourhood clip width in standard deviations (--taa-gamma, default 1.25).
    static TAA_GAMMA: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    // TAA blend weight of the current frame (--taa-alpha, default 0.1).
    static TAA_ALPHA: std::cell::Cell<f32> = const { std::cell::Cell::new(0.1) };
}
/// Optimisation switches (--opt N, default 11 = 1 + 2 + 8; --opt 0 is the S8 path): 1 cell-free sun shadow beyond 0.3-0.6 um/px, 2 tighter march slope
/// bound, 4 normals from the hit cell, 8 shadow samples inside the hit cell reuse it.
static OPT_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

const EPI: &str = include_str!("epidermis.wgsl");

#[derive(Clone, Copy)]
struct Look {
    relief: bool,
    micro: f32,
    dof: f32,
    steps: i32,
    sem: f32,
    halfres: bool, // half-resolution relief prepass
    taa: bool,     // temporal accumulation
    jit: (f64, f64), // subpixel projection offset (px), for supersampled references
    focus_look: bool, // focus on the look point instead of the target stoma
}

impl Gpu {
    fn new(w: u32, h: u32, max_reps: u32) -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            // S16b: S16B_SOFTWARE=1 runs on llvmpipe (no GPU, no lock) when the pod GPU queue is blocked
            force_fallback_adapter: std::env::var_os("S16B_SOFTWARE").is_some(),
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        let adapter_info = adapter.get_info();
        eprintln!("adapter: {} ({:?}, driver {})", adapter_info.name, adapter_info.backend, adapter_info.driver_info);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("s8"),
            required_features: wgpu::Features::TIMESTAMP_QUERY,
            ..Default::default()
        }))
        .expect("device");
        let ts_period = queue.get_timestamp_period() as f64;

        let tex = |fmt, usage, label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let hdr = tex(wgpu::TextureFormat::Rgba16Float, rt, "hdr");
        let dep = tex(wgpu::TextureFormat::R32Float, rt, "depth-lin");
        let zbuf = tex(wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::RENDER_ATTACHMENT, "zbuf");
        let out_tex = tex(
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            "out",
        );
        let hdr_view = hdr.create_view(&Default::default());
        let dep_view = dep.create_view(&Default::default());
        let zbuf_view = zbuf.create_view(&Default::default());
        let out_view = out_tex.create_view(&Default::default());
        let ctex = |fmt, usage, label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w.div_ceil(2), height: h.div_ceil(2), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let coarse_view = ctex(wgpu::TextureFormat::R32Float, rt, "coarse-t").create_view(&Default::default());
        let coarse_z_view =
            ctex(wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::RENDER_ATTACHMENT, "coarse-z").create_view(&Default::default());

        let scene_src = format!("{EPI}\n{}", include_str!("scene.wgsl"));
        let scene = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene"),
            source: wgpu::ShaderSource::Wgsl(scene_src.into()),
        });
        let post_sm = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let ubo = |binding, vis| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let g_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[ubo(0, vf)] });
        let d_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[ubo(0, vf)] });
        let texe = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let p_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[ubo(0, vf), texe(1), texe(2)],
        });
        let c_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[texe(0)] });
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&g_bgl), Some(&d_bgl), Some(&c_bgl)],
            ..Default::default()
        });
        let pre_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&g_bgl), Some(&d_bgl)],
            ..Default::default()
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&p_bgl)],
            ..Default::default()
        });
        let targets = [Some(wgpu::TextureFormat::Rgba16Float.into()), Some(wgpu::TextureFormat::R32Float.into())];
        let vlayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32],
        };
        let vbufs = [Some(vlayout.clone())];
        let mk = |vs: &str, fs: &str, with_vb: bool, depth_write: bool, cmp: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&scene_layout),
                vertex: wgpu::VertexState {
                    module: &scene,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: if with_vb { &vbufs } else { &[] },
                },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(cmp),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &scene,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sky = mk("vs_sky", "fs_sky", false, false, wgpu::CompareFunction::Always);
        let blade = mk("vs", "fs_blade", true, true, wgpu::CompareFunction::Greater);
        let ground = mk("vs", "fs_ground", true, true, wgpu::CompareFunction::Greater);
        let post = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post"),
            layout: Some(&post_layout),
            vertex: wgpu::VertexState {
                module: &post_sm,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_sm,
                entry_point: Some("fs_post"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
            }),
            multiview_mask: None,
            cache: None,
        });

        let taa_sm = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taa"),
            source: wgpu::ShaderSource::Wgsl(include_str!("taa.wgsl").into()),
        });
        let t_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[ubo(0, wgpu::ShaderStages::FRAGMENT), texe(1), texe(2), texe(3)],
        });
        let taa_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&t_bgl)],
            ..Default::default()
        });
        let taa = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("taa"),
            layout: Some(&taa_layout),
            vertex: wgpu::VertexState { module: &taa_sm, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &taa_sm,
                entry_point: Some("fs_taa"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba16Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let taa_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taa"),
            size: 160,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hist_views = [
            tex(wgpu::TextureFormat::Rgba16Float, rt, "hist0").create_view(&Default::default()),
            tex(wgpu::TextureFormat::Rgba16Float, rt, "hist1").create_view(&Default::default()),
        ];
        let mk_taa_bg = |src: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &t_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: taa_ub.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hdr_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dep_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(src) },
                ],
            })
        };
        let taa_bgs = [mk_taa_bg(&hist_views[0]), mk_taa_bg(&hist_views[1])];
        let pre = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pre"),
            layout: Some(&pre_layout),
            vertex: wgpu::VertexState {
                module: &scene,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &vbufs,
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &scene,
                entry_point: Some("fs_pre"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::R32Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let coarse_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &c_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&coarse_view) }],
        });
        let gbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let gbg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &g_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }],
        });
        let post_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hdr_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dep_view) },
            ],
        });
        let mk_post_bg = |src: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &p_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dep_view) },
                ],
            })
        };
        let post_taa_bgs = [mk_post_bg(&hist_views[0]), mk_post_bg(&hist_views[1])];
        let mut draw_bufs = Vec::new();
        let mut draw_bgs = Vec::new();
        for _ in 0..3 {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("draw"),
                size: std::mem::size_of::<Draw>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            draw_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &d_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
            }));
            draw_bufs.push(b);
        }
        let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("ts"),
            ty: wgpu::QueryType::Timestamp,
            count: 4 * max_reps + 2,
        });
        let ts_bytes = 8 * (4 * max_reps as u64 + 2);
        let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: ts_bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: ts_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let px_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (w * 4 * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heat_sm = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("heat"),
            source: wgpu::ShaderSource::Wgsl(HEAT_WGSL.into()),
        });
        let heat = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("heat"),
            layout: None,
            module: &heat_sm,
            entry_point: Some("heat"),
            compilation_options: Default::default(),
            cache: None,
        });
        let heat_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 65536 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let heat_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &heat.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: heat_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: heat_ub.as_entire_binding() },
            ],
        });
        Gpu {
            heat,
            heat_bg,
            heat_ub,
            heat_iters: std::cell::Cell::new(2000),
            heat_ms: 3.0,
            device,
            queue,
            w,
            h,
            ts_period,
            out_tex,
            hdr_view,
            dep_view,
            zbuf_view,
            out_view,
            sky,
            blade,
            ground,
            post,
            pre,
            coarse_view,
            coarse_z_view,
            coarse_bg,
            gbuf,
            gbg,
            post_bg,
            taa,
            taa_ub,
            hist_views,
            taa_bgs,
            post_taa_bgs,
            taa_state: std::cell::RefCell::new(None),
            taa_frame: std::cell::Cell::new(0),
            draw_bufs,
            draw_bgs,
            meshes: Vec::new(),
            qs,
            ts_resolve,
            ts_read,
            px_read,
            max_reps,
            adapter_info,
        }
    }

    fn add_mesh(&mut self, v: &[Vertex], i: &[u32]) {
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(v),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(i),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.meshes.push(Mesh { vb, ib, n: i.len() as u32 });
    }

    /// Render one frame `reps` times; returns per-rep (main ms, post ms) and the
    /// final image if requested.
    fn taa_reset(&self) {
        *self.taa_state.borrow_mut() = None;
    }

    fn render(&self, sc: &Scene, cam: &Cam, look: Look, reps: u32, capture: bool) -> (Vec<(f64, f64)>, Option<Vec<u8>>) {
        let mut look = look;
        let (mut tsrc, mut tdst) = (0usize, 1usize);
        if look.taa {
            // Halton (2, 3) sub-pixel jitter, 8-frame cycle; history ping-pong
            let k = self.taa_frame.get();
            self.taa_frame.set(k + 1);
            look.jit = (halton(k % 8 + 1, 2) - 0.5, halton(k % 8 + 1, 3) - 0.5);
            tsrc = (k % 2) as usize;
            tdst = 1 - tsrc;
            let vp0 = view_proj(cam, self.w, self.h, (0.0, 0.0));
            let prev = *self.taa_state.borrow();
            let (pvp, pc, valid) = match prev {
                Some((m, c)) => (m, c, 1.0f32),
                None => (vp0, cam.pos, 0.0),
            };
            let mut u = [0f32; 40];
            u[0..16].copy_from_slice(&pvp.as_mat4().to_cols_array());
            u[16..32].copy_from_slice(&vp0.inverse().as_mat4().to_cols_array());
            let dlt = (cam.pos - pc).as_vec3();
            u[32..36].copy_from_slice(&[dlt.x, dlt.y, dlt.z, TAA_GAMMA.with(|g| g.get())]);
            u[36..40].copy_from_slice(&[TAA_ALPHA.with(|a| a.get()), valid, look.jit.0 as f32, look.jit.1 as f32]);
            self.queue.write_buffer(&self.taa_ub, 0, bytemuck::cast_slice(&u));
            *self.taa_state.borrow_mut() = Some((vp0, cam.pos));
        }
        let vp = view_proj(cam, self.w, self.h, look.jit);
        let pix = 2.0 * (FOV_Y_DEG.to_radians() * 0.5).tan() / self.h as f64;
        // The relief shell must stay between the camera and the surface: at
        // most H_MAX, at most 85% of the camera's height above the surface.
        let h_cam_um = (cam.pos - sc.anchor).dot(sc.tn) * 1e6;
        let shell = SHELL_UM.min(0.85 * h_cam_um).max(0.0);
        let g = Globals {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            sun: [sc.sun.x as f32, sc.sun.y as f32, sc.sun.z as f32, 2.6],
            cam: [pix as f32, if look.relief { 1.0 } else { 0.0 }, look.micro, 1e9],
            lat: [sc.au, sc.av, SEED as i32, look.steps],
            fx: [look.dof, if look.focus_look { cam.dist } else { (sc.anchor - cam.pos).length() } as f32, 1.25, shell as f32],
            res: [self.w as f32, self.h as f32, 1.0 / self.w as f32, 1.0 / self.h as f32],
            ext: [look.sem, if look.halfres && look.relief { 1.0 } else { 0.0 }, DEBUG_BITS.load(std::sync::atomic::Ordering::Relaxed) as f32, OPT_BITS.load(std::sync::atomic::Ordering::Relaxed) as f32],
        };
        self.queue.write_buffer(&self.gbuf, 0, bytemuck::bytes_of(&g));
        let off = |a: DVec3| {
            let d = (a - cam.pos).as_vec3();
            [d.x, d.y, d.z, 0.0]
        };
        let draws = [
            Draw { offset: off(DVec3::ZERO), kind: [1, 0, 0, 0] },
            Draw { offset: off(DVec3::ZERO), kind: [2, 0, 0, 0] },
            Draw { offset: off(sc.anchor), kind: [3, 0, 0, 0] },
        ];
        for (b, d) in self.draw_bufs.iter().zip(draws.iter()) {
            self.queue.write_buffer(b, 0, bytemuck::bytes_of(d));
        }
        let reps = reps.min(self.max_reps);
        let hq = 4 * self.max_reps;
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters.get(), 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if self.heat_ms > 0.0 {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &self.qs,
                    beginning_of_pass_write_index: Some(hq),
                    end_of_pass_write_index: Some(hq + 1),
                }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        let pre_on = look.halfres && look.relief;
        for r in 0..reps {
            if pre_on {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pre"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.coarse_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r: 1e9, g: 0.0, b: 0.0, a: 0.0 }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.coarse_z_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &self.qs,
                        beginning_of_pass_write_index: Some(4 * r),
                        end_of_pass_write_index: None,
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let m = &self.meshes[2];
                pass.set_pipeline(&self.pre);
                pass.set_bind_group(0, &self.gbg, &[]);
                pass.set_bind_group(1, &self.draw_bgs[2], &[]);
                pass.set_vertex_buffer(0, m.vb.slice(..));
                pass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.n, 0, 0..1);
            }
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main"),
                    color_attachments: &[
                        Some(wgpu::RenderPassColorAttachment {
                            view: &self.hdr_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                        }),
                        Some(wgpu::RenderPassColorAttachment {
                            view: &self.dep_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color { r: 1e6, g: 0.0, b: 0.0, a: 0.0 }),
                                store: wgpu::StoreOp::Store,
                            },
                        }),
                    ],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.zbuf_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &self.qs,
                        beginning_of_pass_write_index: if pre_on { None } else { Some(4 * r) },
                        end_of_pass_write_index: Some(4 * r + 1),
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.gbg, &[]);
                pass.set_bind_group(1, &self.draw_bgs[2], &[]);
                pass.set_bind_group(2, &self.coarse_bg, &[]);
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1);
                // hero first: it covers most of the screen up close, so the
                // early depth test rejects background fragments behind it
                for (mi, pipe) in [(2usize, &self.blade), (1, &self.blade), (0, &self.ground)] {
                    let m = &self.meshes[mi];
                    pass.set_pipeline(pipe);
                    pass.set_bind_group(1, &self.draw_bgs[mi], &[]);
                    pass.set_vertex_buffer(0, m.vb.slice(..));
                    pass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.n, 0, 0..1);
                }
            }
            if look.taa {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("taa"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.hist_views[tdst],
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &self.qs,
                        beginning_of_pass_write_index: Some(4 * r + 2),
                        end_of_pass_write_index: None,
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.taa);
                pass.set_bind_group(0, &self.taa_bgs[tsrc], &[]);
                pass.draw(0..3, 0..1);
            }
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("post"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.out_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &self.qs,
                        beginning_of_pass_write_index: if look.taa { None } else { Some(4 * r + 2) },
                        end_of_pass_write_index: Some(4 * r + 3),
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.post);
                pass.set_bind_group(0, if look.taa { &self.post_taa_bgs[tdst] } else { &self.post_bg }, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        let nq = 4 * self.max_reps + 2;
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.out_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.px_read,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 4), rows_per_image: None },
                },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..8 * nq as u64).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            self.px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let ticks: Vec<u64> = {
            let m = self.ts_read.slice(..8 * nq as u64).get_mapped_range().unwrap();
            bytemuck::cast_slice::<u8, u64>(&m).to_vec()
        };
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        if self.heat_ms > 0.0 {
            // adapt the heater towards heat_ms of GPU time per frame
            let hm = ms(ticks[hq as usize], ticks[hq as usize + 1]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        let times = (0..reps as usize).map(|r| (ms(ticks[4 * r], ticks[4 * r + 1]), ms(ticks[4 * r + 2], ticks[4 * r + 3]))).collect();
        let img = capture.then(|| {
            let d = self.px_read.slice(..).get_mapped_range().unwrap().to_vec();
            self.px_read.unmap();
            d
        });
        (times, img)
    }
}

// ---- scene construction -------------------------------------------------------

fn build_scene(gpu: &mut Gpu) -> Scene {
    // Hero: a flat cool-season bunchgrass blade, 32 cm long, 3 mm wide, arching
    // over to horizontal at the target and drooping towards the tip.
    let hero = Blade {
        base: DVec3::ZERO,
        az: 0.0,
        th0: 15f64.to_radians(),
        th1: 140f64.to_radians(),
        len: 0.32,
        width: 3.0e-3,
        fold: 10f64.to_radians(),
        id: 0,
    };
    let s_t = (90.0 - 15.0) / (140.0 - 15.0) * hero.len; // where the blade is horizontal
    let lay0 = layout::Layout { au: (s_t * 1e6) as i32, seed: SEED };
    let (uc, vc) = lay0.find_stoma(s_t * 1e6, 3);
    let au = uc.floor() as i32;
    let av = vc.floor() as i32;
    let (p, tt, tn) = hero.surf(uc * 1e-6, vc * 1e-6);
    let anchor = p + tn * (0.5 * BLADE_TH);
    let tb = tn.cross(tt);
    let mut el = 42f64.to_radians();
    let mut saz = 115f64.to_radians();
    // S16b: S8_SUN="elev,azim" (deg, azimuth in the blade frame) for the fly-in montage
    if let Ok(v) = std::env::var("S8_SUN") {
        let p: Vec<f64> = v.split(',').map(|x| x.trim().parse().unwrap()).collect();
        (el, saz) = (p[0].to_radians(), p[1].to_radians());
    }
    let sun = DVec3::new(el.cos() * saz.cos(), el.cos() * saz.sin(), el.sin());
    let sc = Scene { hero, anchor, tn, tt, tb, au, av, target_uv: (uc, vc), sun };
    eprintln!(
        "target stoma at u = {uc:.2} um, v = {vc:.2} um; anchor {:?}; normal {:?}",
        anchor, tn
    );

    // ground
    let mut gv = Vec::new();
    let gs = 12.0f32;
    for (x, y) in [(-gs, -gs), (gs, -gs), (gs, gs), (-gs, gs)] {
        gv.push(Vertex { pos: [x, y, 0.0], nrm: [0.0, 0.0, 1.0], tng: [1.0, 0.0, 0.0], uv: [x * 1000.0, y * 1000.0], face: 1.0 });
    }
    gpu.add_mesh(&gv, &[0, 1, 2, 0, 2, 3]);

    // background tufts; keep the line of sight to the target clear
    let path: Vec<(DVec3, f64)> = (0..120)
        .map(|i| {
            let t = i as f64 / 119.0 * 0.62;
            let c = zoom_cam(&sc, t);
            (c.pos, c.dist)
        })
        .collect();
    let blocks = |b: &Blade| {
        for si in 0..=40 {
            let s = b.len * si as f64 / 40.0;
            for vf in [-1.0, 0.0, 1.0] {
                let q = b.point(s, vf * b.half_width(s));
                for (cp, d) in &path {
                    let seg = *cp - sc.anchor;
                    let l = seg.length();
                    let tq = ((q - sc.anchor).dot(seg) / (l * l)).clamp(0.0, 1.0);
                    let dd = (q - (sc.anchor + seg * tq)).length();
                    if dd < 0.035 * l * tq.max(0.1) + 0.004 * (*d).min(1.0) + 0.002 {
                        return true;
                    }
                }
            }
        }
        false
    };
    let (mut bv, mut bi) = (Vec::new(), Vec::new());
    let mut nblades = 0;
    let mut nrej = 0;
    let mut tufts = vec![(DVec3::ZERO, 70usize)];
    for k in 0..26u32 {
        let r = 0.3 + 2.6 * hrand(k, 1).powf(0.7);
        let a = std::f64::consts::TAU * hrand(k, 2);
        tufts.push((DVec3::new(r * a.cos(), r * a.sin(), 0.0), 30 + (hrand(k, 3) * 30.0) as usize));
    }
    for (ti, (c, n)) in tufts.iter().enumerate() {
        for j in 0..*n {
            let id = (ti * 1000 + j + 1) as u32;
            let a = std::f64::consts::TAU * hrand(id, 10);
            let rr = 0.025 * hrand(id, 11).sqrt();
            let b = Blade {
                base: *c + DVec3::new(rr * a.cos(), rr * a.sin(), 0.0),
                az: a + 0.6 * (hrand(id, 12) - 0.5),
                th0: (3.0 + 25.0 * hrand(id, 13)).to_radians(),
                th1: (40.0 + 110.0 * hrand(id, 14)).to_radians(),
                len: 0.14 + 0.22 * hrand(id, 15),
                width: 1.8e-3 + 2.0e-3 * hrand(id, 16),
                fold: 10f64.to_radians(),
                id,
            };
            if ti == 0 && blocks(&b) {
                nrej += 1;
                continue;
            }
            blade_mesh(&b, 48, 4, DVec3::ZERO, (0.0, 0.0), false, &mut bv, &mut bi);
            nblades += 1;
        }
    }
    eprintln!("background: {nblades} blades ({nrej} removed from the line of sight), {} tris", bi.len() / 3);
    gpu.add_mesh(&bv, &bi);

    // hero: 0.2 mm segments along the blade (chord sag 0.02 um), 48 across
    let (mut hv, mut hi) = (Vec::new(), Vec::new());
    blade_mesh(&hero, 1600, 48, anchor, (au as f64, av as f64), true, &mut hv, &mut hi);
    eprintln!("hero: {} verts, {} tris", hv.len(), hi.len() / 3);
    gpu.add_mesh(&hv, &hi);
    sc
}

// ---- image metrics ------------------------------------------------------------

/// Mean absolute difference of 8x8 block means (0..255): what remains of a
/// difference after low-pass filtering. Camera motion moves fine texture (high
/// per-pixel difference, low block difference); a handoff pop changes local
/// brightness or colour (shows up in both).
fn img_diff_lowpass(a: &[u8], b: &[u8], w: usize, h: usize) -> f64 {
    let (bw, bh) = (w / 8, h / 8);
    let mut sad = 0f64;
    for by in 0..bh {
        for bx in 0..bw {
            for c in 0..3 {
                let (mut sa, mut sb) = (0f64, 0f64);
                for y in 0..8 {
                    for x in 0..8 {
                        let i = ((by * 8 + y) * w + bx * 8 + x) * 4 + c;
                        sa += a[i] as f64;
                        sb += b[i] as f64;
                    }
                }
                sad += (sa - sb).abs() / 64.0;
            }
        }
    }
    sad / (3 * bw * bh) as f64
}

/// Mean absolute difference (0..255 per channel), PSNR (dB), and the fraction of
/// pixels whose largest channel difference exceeds 8/255.
fn img_diff(a: &[u8], b: &[u8]) -> (f64, f64, f64) {
    let (mut sad, mut sse, mut big, mut n) = (0f64, 0f64, 0usize, 0usize);
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let mut mx = 0i32;
        for c in 0..3 {
            let d = pa[c] as i32 - pb[c] as i32;
            sad += d.abs() as f64;
            sse += (d * d) as f64;
            mx = mx.max(d.abs());
        }
        if mx > 8 {
            big += 1;
        }
        n += 1;
    }
    let mse = sse / (3 * n) as f64;
    let psnr = if mse > 0.0 { 10.0 * (255.0f64 * 255.0 / mse).log10() } else { 99.0 };
    (sad / (3 * n) as f64, psnr, big as f64 / n as f64)
}

fn save_png(path: &PathBuf, w: u32, h: u32, data: Vec<u8>) {
    image::RgbaImage::from_raw(w, h, data).unwrap().save(path).unwrap();
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3
}

fn warm_min(t: &[(f64, f64)]) -> (f64, f64) {
    let s = if t.len() > 1 { &t[1..] } else { t };
    let m = s.iter().map(|x| x.0).fold(f64::INFINITY, f64::min);
    let p = s.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    (m, p)
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((s.len() - 1) as f64 * p).round() as usize]
}

// ---- modes --------------------------------------------------------------------

struct Opts {
    frames: usize,
    video: bool,
    reps: u32,
    handoff_m: f64,
    relief: bool,
    microscope: bool,
    tag: String,
    steps: i32,
    halfres: bool,
    shimmer_mm: Option<f64>,
    taa: bool,
}

fn look_at(o: &Opts, t: f64, dist: f64) -> Look {
    let micro = if o.microscope { smoothstep(0.78, 0.92, t) as f32 } else { 0.0 };
    // macro-lens depth of field grows with magnification; strong for the microscope look
    let dof = (3.0 * smoothstep(0.25, 0.6, t)) as f32 + 9.0 * micro;
    Look { relief: o.relief && dist < o.handoff_m, micro, dof, steps: o.steps, sem: 0.0, halfres: o.halfres, taa: o.taa, jit: (0.0, 0.0), focus_look: false }
}

fn mode_zoom(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf) {
    let n = o.frames;
    let tag = &o.tag;
    let mut jsonl = std::fs::File::create(out.join(format!("zoom{tag}.jsonl"))).unwrap();
    let mut ffmpeg = o.video.then(|| {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
            .arg(format!("{}x{}", gpu.w, gpu.h))
            .args(["-r", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"])
            .arg(out.join(format!("zoom{tag}.mp4")))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    });
    // half-decade stills for the contact sheet: d = 10^(-k/2) m, k = 0..10
    let stills: Vec<usize> = (0..=10).map(|k| ((k as f64 / 10.0) * (n - 1) as f64).round() as usize).collect();
    let warm = 40;
    let mut prev: Option<Vec<u8>> = None;
    let (mut totals, mut mains) = (Vec::new(), Vec::new());
    for fi in 0..(n + warm) {
        let i = fi.saturating_sub(warm);
        let t = i as f64 / (n - 1) as f64;
        let cam = zoom_cam(sc, t);
        let look = look_at(o, t, cam.dist);
        let logged = fi >= warm;
        let still = logged && stills.contains(&i);
        let capture = logged && (o.video || still);
        let (times, img) = gpu.render(sc, &cam, look, o.reps, capture);
        if !logged {
            continue;
        }
        let (m, p) = warm_min(&times);
        totals.push(m + p);
        mains.push(m);
        let mut rec = serde_json::json!({
            "frame": i, "t": t, "dist_m": cam.dist, "relief": look.relief, "micro": look.micro,
            "main_ms": m, "post_ms": p, "total_ms": m + p,
            "main_ms_rep0": times[0].0, "wall_ms": now_ms(),
        });
        if let Some(img) = img {
            if let Some(pv) = &prev {
                let (mad, psnr, _) = img_diff(pv, &img);
                rec["mad_prev"] = serde_json::json!(mad);
                rec["psnr_prev"] = serde_json::json!(psnr);
            }
            if still {
                let k = stills.iter().position(|&s| s == i).unwrap();
                save_png(&out.join(format!("zoom{tag}_d{k:02}.png")), gpu.w, gpu.h, img.clone());
            }
            if let Some(ff) = ffmpeg.as_mut() {
                ff.stdin.as_mut().unwrap().write_all(&img).unwrap();
            }
            if o.video {
                prev = Some(img);
            }
        }
        writeln!(jsonl, "{rec}").unwrap();
        if i % 100 == 0 {
            eprintln!("frame {i:5} d {:.2e} m  main {m:.3} ms  post {p:.3} ms  relief {}", cam.dist, look.relief);
        }
    }
    if let Some(mut ff) = ffmpeg {
        drop(ff.stdin.take());
        ff.wait().unwrap();
    }
    eprintln!(
        "zoom{tag}: GPU total p50 {:.3} p95 {:.3} p99 {:.3} max {:.3} ms (main p50 {:.3})",
        pct(&totals, 0.5),
        pct(&totals, 0.95),
        pct(&totals, 0.99),
        pct(&totals, 1.0),
        pct(&mains, 0.5)
    );
}

fn mode_handoff(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf) {
    let cands_mm = [100.0, 50.0, 25.0, 12.0, 4.0, 1.0, 0.3];
    let dt = 1.0 / 1199.0; // one frame of the 20 s, 60 fps zoom
    let mut res = Vec::new();
    for d_mm in cands_mm {
        let d: f64 = d_mm * 1e-3;
        let t = -d.log10() / 5.0;
        let mut imgs = Vec::new();
        let mut cost = Vec::new();
        for (tt, relief) in [(t, false), (t, true), (t + dt, false), (t + dt, true)] {
            let cam = zoom_cam(sc, tt);
            let mut look = look_at(o, tt, cam.dist);
            look.relief = relief;
            let (times, img) = gpu.render(sc, &cam, look, o.reps.max(3), true);
            cost.push(warm_min(&times));
            imgs.push(img.unwrap());
        }
        let sw = img_diff(&imgs[0], &imgs[1]);
        let ma = img_diff(&imgs[0], &imgs[2]);
        let mb = img_diff(&imgs[1], &imgs[3]);
        let (ww, hh) = (gpu.w as usize, gpu.h as usize);
        let swl = img_diff_lowpass(&imgs[0], &imgs[1], ww, hh);
        let mal = img_diff_lowpass(&imgs[0], &imgs[2], ww, hh);
        eprintln!(
            "handoff at {d_mm} mm: switch MAD {:.3} (PSNR {:.1} dB, {:.2}% px > 8, lowpass {:.3}) | motion MAD shaded {:.3} (lowpass {:.3}), relief {:.3} | main ms {:.3} -> {:.3}",
            sw.0, sw.1, sw.2 * 100.0, swl, ma.0, mal, mb.0, cost[0].0, cost[1].0
        );
        res.push(serde_json::json!({
            "d_mm": d_mm, "switch_mad": sw.0, "switch_psnr": sw.1, "switch_frac8": sw.2,
            "switch_mad_lowpass": swl, "motion_mad_lowpass_shaded": mal,
            "motion_mad_shaded": ma.0, "motion_psnr_shaded": ma.1, "motion_frac8_shaded": ma.2,
            "motion_mad_relief": mb.0, "motion_frac8_relief": mb.2,
            "main_ms_shaded": cost[0].0, "main_ms_relief": cost[1].0,
        }));
        // diff image, amplified 8x
        let diff: Vec<u8> = imgs[0]
            .chunks_exact(4)
            .zip(imgs[1].chunks_exact(4))
            .flat_map(|(a, b)| {
                let f = |c: usize| ((a[c] as i32 - b[c] as i32).unsigned_abs() * 8).min(255) as u8;
                [f(0), f(1), f(2), 255]
            })
            .collect();
        let tagd = format!("{}", (d_mm * 10.0).round() as i32);
        save_png(&out.join(format!("handoff_{tagd}_shaded.png")), gpu.w, gpu.h, imgs[0].clone());
        save_png(&out.join(format!("handoff_{tagd}_relief.png")), gpu.w, gpu.h, imgs[1].clone());
        save_png(&out.join(format!("handoff_{tagd}_diff8.png")), gpu.w, gpu.h, diff);
    }
    std::fs::write(out.join(format!("handoff{}.json", o.tag)), serde_json::to_string_pretty(&res).unwrap()).unwrap();
}

fn mode_closeups(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf) {
    let lay = layout::Layout { au: sc.au, seed: SEED };
    let (pu, pv) = lay.find_prickle(sc.target_uv.0 - 400.0, 3);
    let pr = (pu - sc.target_uv.0 + 12.0, pv - sc.target_uv.1);
    let sunlit = |dof: f32| Look { relief: true, micro: 0.0, dof, steps: o.steps, sem: 0.0, halfres: o.halfres, taa: o.taa, jit: (0.0, 0.0), focus_look: false };
    let micro = |dof: f32| Look { relief: true, micro: 1.0, dof, steps: o.steps, sem: 0.0, halfres: o.halfres, taa: o.taa, jit: (0.0, 0.0), focus_look: false };
    let shots: Vec<(&str, Cam, Look)> = vec![
        ("ribs-5mm", local_cam(sc, (0.0, -300.0), 5e-3, 50.0, 200.0), sunlit(2.0)),
        ("cells-500um", local_cam(sc, (0.0, -120.0), 500e-6, 45.0, 200.0), sunlit(2.5)),
        ("stoma-sunlit", local_cam(sc, (0.0, 0.0), 70e-6, 40.0, 200.0), sunlit(3.0)),
        ("stoma-microscope", local_cam(sc, (0.0, 0.0), 70e-6, 0.0, 0.0), micro(6.0)),
        ("cells-microscope", local_cam(sc, (0.0, -100.0), 350e-6, 0.0, 0.0), micro(3.0)),
        ("prickle", local_cam(sc, pr, 110e-6, 62.0, 115.0), sunlit(3.0)),
        ("pore-10um", local_cam(sc, (0.0, 0.0), 10e-6, 12.0, 200.0), sunlit(3.0)),
    ];
    for (name, cam, look) in shots {
        let (times, img) = gpu.render(sc, &cam, look, 3, true);
        let (m, p) = warm_min(&times);
        eprintln!("closeup {name}: main {m:.3} ms, post {p:.3} ms");
        save_png(&out.join(format!("closeup_{name}.png")), gpu.w, gpu.h, img.unwrap());
    }
}

fn mode_determinism(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf) {
    let lay = layout::Layout { au: sc.au, seed: SEED };
    let (nx, ny) = (1024u32, 1024u32);
    let step = 0.37f32;
    let r0 = -(nx as f32) * step * 0.5;
    let v0 = sc.av as f32 - (ny as f32) * step * 0.5;
    // GPU
    let src = format!("{EPI}\n{}", include_str!("classify.wgsl"));
    let sm = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("classify"),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &sm,
        entry_point: Some("classify"),
        compilation_options: Default::default(),
        cache: None,
    });
    let mut params = [0u8; 32];
    params[0..16].copy_from_slice(bytemuck::cast_slice(&[sc.au, SEED as i32, nx as i32, ny as i32]));
    params[16..32].copy_from_slice(bytemuck::cast_slice(&[r0, v0, step, 0.0]));
    let pbuf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &params,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let size = (nx * ny * 8) as u64;
    let obuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let rbuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: pbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: obuf.as_entire_binding() },
        ],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut cp = enc.begin_compute_pass(&Default::default());
        cp.set_pipeline(&pipe);
        cp.set_bind_group(0, &bg, &[]);
        cp.dispatch_workgroups(nx / 16, ny / 16, 1);
    }
    enc.copy_buffer_to_buffer(&obuf, 0, &rbuf, 0, size);
    gpu.queue.submit([enc.finish()]);
    rbuf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let g: Vec<u32> = bytemuck::cast_slice(&rbuf.slice(..).get_mapped_range().unwrap()).to_vec();
    let (mut mism, mut kinds) = (0usize, [0usize; 8]);
    let mut stoma_keys = std::collections::HashSet::new();
    for y in 0..ny {
        for x in 0..nx {
            let r = r0 + x as f32 * step;
            let v = v0 + y as f32 * step;
            let c = lay.cell_at(r, v);
            let i = ((y * nx + x) * 2) as usize;
            if g[i] != c.ckey || g[i + 1] != (c.ck | (c.cfile << 4)) {
                mism += 1;
            }
            kinds[c.ck as usize] += 1;
            if c.ck == layout::K_STOMA {
                stoma_keys.insert(c.ckey);
            }
        }
    }
    let n = (nx * ny) as usize;
    // density over a larger area (CPU only): 2 x 2 mm, 1 um steps on the stomata
    let mut keys = std::collections::HashSet::new();
    let mut pr_keys = std::collections::HashSet::new();
    let span = 2000.0f32;
    let mut y = 0.0f32;
    while y < span {
        let mut x = 0.0f32;
        while x < span {
            let c = lay.cell_at(x - span * 0.5, sc.av as f32 - span * 0.5 + y);
            if c.ck == layout::K_STOMA {
                keys.insert((c.cfile, c.ckey));
            }
            if c.ck == 6 {
                pr_keys.insert((c.cfile, c.ckey));
            }
            x += 1.0;
        }
        y += 1.0;
    }
    let area_mm2 = (span as f64 / 1000.0).powi(2);
    // image repeatability: render the same frame twice
    let cam = local_cam(sc, (0.0, 0.0), 70e-6, 40.0, 200.0);
    let look = Look { relief: true, micro: 0.0, dof: 3.0, steps: o.steps, sem: 0.0, halfres: o.halfres, taa: o.taa, jit: (0.0, 0.0), focus_look: false };
    let a = gpu.render(sc, &cam, look, 1, true).1.unwrap();
    let b = gpu.render(sc, &cam, look, 1, true).1.unwrap();
    let hash = a.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3));
    let rep = serde_json::json!({
        "grid": [nx, ny], "step_um": step, "gpu_cpu_mismatches": mism, "mismatch_frac": mism as f64 / n as f64,
        "kind_fractions": kinds.iter().map(|&k| k as f64 / n as f64).collect::<Vec<_>>(),
        "stomata_per_mm2": keys.len() as f64 / area_mm2,
        "prickles_per_mm2": pr_keys.len() as f64 / area_mm2,
        "image_repeat_identical": a == b, "image_fnv64": format!("{hash:016x}"),
    });
    eprintln!("determinism: {rep}");
    std::fs::write(out.join("determinism.json"), serde_json::to_string_pretty(&rep).unwrap()).unwrap();
}


// ---- S8b scoring modes ----------------------------------------------------------

fn luma(img: &[u8]) -> Vec<f32> {
    img.chunks_exact(4).map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).collect()
}

/// Matched-scale top-down renders for comparison with reference micrographs.
/// Job file lines: `name look um_per_px du dv tilt_deg az_deg` (look: sem | lm | sun).
fn mode_micro(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf, jobs: &str) {
    let dir = out.join("micro");
    std::fs::create_dir_all(&dir).unwrap();
    let pix = 2.0 * (FOV_Y_DEG.to_radians() * 0.5).tan() / gpu.h as f64;
    for line in std::fs::read_to_string(jobs).unwrap().lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 7 || f[0].starts_with('#') {
            continue;
        }
        let num = |i: usize| f[i].parse::<f64>().unwrap();
        let (s, du, dv, tilt, az) = (num(2), num(3), num(4), num(5), num(6));
        let d = s * 1e-6 / pix;
        let cam = local_cam(sc, (du, dv), d, tilt, az);
        let mut look = Look { relief: true, micro: 0.0, dof: 0.0, steps: o.steps, sem: 0.0, halfres: o.halfres, taa: false, jit: (0.0, 0.0), focus_look: true };
        match f[1] {
            "sem" => look.sem = 1.0,
            "lm" => {
                look.micro = 1.0;
                look.dof = 3.0;
            }
            _ => look.dof = 1.0,
        }
        let (times, img) = gpu.render(sc, &cam, look, 2, true);
        eprintln!("micro {}: {} {s} um/px, main {:.3} ms", f[0], f[1], warm_min(&times).0);
        save_png(&dir.join(format!("{}.png", f[0])), gpu.w, gpu.h, img.unwrap());
    }
}

/// Temporal shimmer: at each distance on the zoom path, pan the camera sideways
/// by 0.25 px per frame and measure the RMS of the temporal second difference of
/// luminance (0-255), for 1 sample per pixel and for a 16-sample jittered
/// (box-filtered) reference of the same content. Sub-pixel motion of well-filtered
/// content is nearly linear in time (small second difference); aliasing flickers.
fn mode_shimmer(gpu: &Gpu, sc: &Scene, o: &Opts, out: &PathBuf) {
    let dists_mm: Vec<f64> = match &o.shimmer_mm {
        Some(d) => vec![*d],
        None => vec![10.0, 4.0, 1.5, 0.6, 0.25, 0.1],
    };
    let nf = 10;
    let pix = 2.0 * (FOV_Y_DEG.to_radians() * 0.5).tan() / gpu.h as f64;
    let npx = (gpu.w * gpu.h) as usize;
    let mut res = Vec::new();
    for d_mm in dists_mm {
        let d: f64 = d_mm * 1e-3;
        let t = -d.log10() / 5.0;
        let cam0 = zoom_cam(sc, t);
        let right = cam0.fwd.cross(cam0.up).normalize();
        let base = look_at(o, t, cam0.dist);
        let (mut l1, mut lss) = (Vec::new(), Vec::new());
        if base.taa {
            // history warm-up: 16 frames of the same motion before the measured ones
            gpu.taa_reset();
            for fi in -16..0 {
                let mut cam = cam0;
                cam.pos += right * (fi as f64 * 0.25 * pix * cam0.dist);
                gpu.render(sc, &cam, base, 1, false);
            }
        }
        for fi in 0..nf {
            let mut cam = cam0;
            cam.pos += right * (fi as f64 * 0.25 * pix * cam0.dist);
            let img = gpu.render(sc, &cam, base, 1, true).1.unwrap();
            if fi == 0 {
                save_png(&out.join(format!("shimmer{}_{}_frame.png", o.tag, (d_mm * 100.0) as i32)), gpu.w, gpu.h, img.clone());
            }
            l1.push(luma(&img));
            let mut acc = vec![0f32; npx];
            for k in 0..16 {
                let mut lk = base;
                lk.taa = false;
                lk.jit = (((k % 4) as f64 + 0.5) / 4.0 - 0.5, ((k / 4) as f64 + 0.5) / 4.0 - 0.5);
                let im = gpu.render(sc, &cam, lk, 1, true).1.unwrap();
                for (a, l) in acc.iter_mut().zip(luma(&im)) {
                    *a += l / 16.0;
                }
            }
            lss.push(acc);
        }
        let d2 = |l: &Vec<Vec<f32>>| {
            let mut map = vec![0f64; npx];
            for f in 1..nf - 1 {
                for p in 0..npx {
                    let x = (l[f - 1][p] - 2.0 * l[f][p] + l[f + 1][p]) as f64;
                    map[p] += x * x / (nf - 2) as f64;
                }
            }
            let rms = (map.iter().sum::<f64>() / npx as f64).sqrt();
            (rms, map)
        };
        let (r1, map1) = d2(&l1);
        let (rss, _) = d2(&lss);
        // aliasing error of the single-sample frame vs the reference (same pose)
        let err = (l1.iter().zip(&lss).map(|(a, b)| a.iter().zip(b).map(|(x, y)| ((x - y) as f64).powi(2)).sum::<f64>()).sum::<f64>()
            / (npx * nf) as f64)
            .sqrt();
        let mean = l1[0].iter().map(|&x| x as f64).sum::<f64>() / npx as f64;
        eprintln!("shimmer at {d_mm} mm: d2 rms 1spp {r1:.3}, 16spp {rss:.3}, ratio {:.2}; alias rmse {err:.3}; mean luma {mean:.1}", r1 / rss.max(1e-6));
        let m: Vec<u8> = map1.iter().flat_map(|&v| { let g = (v.sqrt() * 8.0).min(255.0) as u8; [g, g, g, 255] }).collect();
        save_png(&out.join(format!("shimmer{}_{}_map.png", o.tag, (d_mm * 100.0) as i32)), gpu.w, gpu.h, m);
        res.push(serde_json::json!({"d_mm": d_mm, "d2_rms_1spp": r1, "d2_rms_16spp": rss, "alias_rmse": err, "mean_luma": mean}));
    }
    std::fs::write(out.join(format!("shimmer{}.json", o.tag)), serde_json::to_string_pretty(&res).unwrap()).unwrap();
}

/// Cell classification grid (GPU, same code as the renderer) for anatomy statistics.
fn mode_anatomy(gpu: &Gpu, sc: &Scene, out: &PathBuf) {
    let (nx, ny) = (4096u32, 2048u32);
    let step = 0.5f32;
    let r0 = -(nx as f32) * step * 0.5;
    let v0 = sc.av as f32 - (ny as f32) * step * 0.5;
    let src = format!("{EPI}\n{}", include_str!("classify.wgsl"));
    let sm = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("classify"), source: wgpu::ShaderSource::Wgsl(src.into()) });
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None, layout: None, module: &sm, entry_point: Some("classify"), compilation_options: Default::default(), cache: None,
    });
    let mut params = [0u8; 32];
    params[0..16].copy_from_slice(bytemuck::cast_slice(&[sc.au, SEED as i32, nx as i32, ny as i32]));
    params[16..32].copy_from_slice(bytemuck::cast_slice(&[r0, v0, step, 0.0]));
    let pbuf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let size = (nx * ny * 8) as u64;
    let obuf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rbuf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: pbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: obuf.as_entire_binding() },
        ],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut cp = enc.begin_compute_pass(&Default::default());
        cp.set_pipeline(&pipe);
        cp.set_bind_group(0, &bg, &[]);
        cp.dispatch_workgroups(nx / 16, ny / 16, 1);
    }
    enc.copy_buffer_to_buffer(&obuf, 0, &rbuf, 0, size);
    gpu.queue.submit([enc.finish()]);
    rbuf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let data = rbuf.slice(..).get_mapped_range().unwrap().to_vec();
    std::fs::write(out.join("anatomy_grid.bin"), &data).unwrap();
    let meta = serde_json::json!({"nx": nx, "ny": ny, "step_um": step, "layout": "row-major [v][u], u32 pairs (ckey, kind | file << 4)"});
    std::fs::write(out.join("anatomy_grid.json"), meta.to_string()).unwrap();
    eprintln!("anatomy grid {nx}x{ny} at {step} um written");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_else(|| "zoom".into());
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let quick = has("--quick");
    let (w, h) = if quick { (960, 540) } else { (1920, 1080) };
    let w: u32 = val("--w").and_then(|s| s.parse().ok()).unwrap_or(w);
    let h: u32 = val("--h").and_then(|s| s.parse().ok()).unwrap_or(h);
    let o = Opts {
        frames: val("--frames").and_then(|s| s.parse().ok()).unwrap_or(if quick { 240 } else { 1200 }),
        video: has("--video"),
        reps: val("--reps").and_then(|s| s.parse().ok()).unwrap_or(if quick { 2 } else { 3 }),
        handoff_m: val("--handoff-mm").and_then(|s| s.parse::<f64>().ok()).unwrap_or(40.0) * 1e-3,
        relief: !has("--no-relief"),
        microscope: has("--microscope"),
        tag: val("--tag").map(|t| format!("-{t}")).unwrap_or_default(),
        steps: val("--steps").and_then(|s| s.parse().ok()).unwrap_or(96),
        halfres: has("--halfres"),
        shimmer_mm: val("--dist-mm").and_then(|s| s.parse().ok()),
        taa: has("--taa"),
    };
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s8b");
    std::fs::create_dir_all(&out).unwrap();
    DEBUG_BITS.store(val("--debug").and_then(|s| s.parse().ok()).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    OPT_BITS.store(val("--opt").and_then(|s| s.parse().ok()).unwrap_or(11), std::sync::atomic::Ordering::Relaxed);
    TAA_GAMMA.with(|g| g.set(val("--taa-gamma").and_then(|s| s.parse().ok()).unwrap_or(0.0)));
    TAA_ALPHA.with(|g| g.set(val("--taa-alpha").and_then(|s| s.parse().ok()).unwrap_or(0.1)));
    let mut gpu = Gpu::new(w, h, 8);
    let sc = build_scene(&mut gpu);
    eprintln!(
        "{mode}: {w}x{h}, load {}",
        std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim()
    );
    match mode.as_str() {
        "zoom" => mode_zoom(&gpu, &sc, &o, &out),
        "handoff" => mode_handoff(&gpu, &sc, &o, &out),
        "closeups" => mode_closeups(&gpu, &sc, &o, &out),
        "determinism" => mode_determinism(&gpu, &sc, &o, &out),
        "micro" => mode_micro(&gpu, &sc, &o, &out, &val("--jobs").expect("--jobs FILE")),
        "shimmer" => mode_shimmer(&gpu, &sc, &o, &out),
        "anatomy" => mode_anatomy(&gpu, &sc, &out),
        "s16b" => {
            // S16b fly-in montage: PNG frames of the zoom path from t0 to t1 (zoom t, distance
            // 10^(-5 t) m), frames --from..--to of --frames, into --dir; skips existing frames
            let n: usize = o.frames.max(2);
            let t0: f64 = val("--t0").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let t1: f64 = val("--t1").and_then(|s| s.parse().ok()).unwrap_or(1.0);
            let dir = PathBuf::from(val("--dir").expect("--dir"));
            std::fs::create_dir_all(&dir).unwrap();
            let from: usize = val("--from").and_then(|s| s.parse().ok()).unwrap_or(0);
            let to: usize = val("--to").and_then(|s| s.parse::<usize>().ok()).unwrap_or(n).min(n);
            let mut ms = Vec::new();
            for i in from..to {
                let path = dir.join(format!("f{i:05}.png"));
                if path.exists() {
                    continue;
                }
                let t = t0 + (t1 - t0) * i as f64 / (n - 1) as f64;
                let cam = zoom_cam(&sc, t);
                let (times, img) = gpu.render(&sc, &cam, look_at(&o, t, cam.dist), 1, true);
                ms.push(times[0].0 + times[0].1);
                save_png(&path, w, h, img.unwrap());
            }
            ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if !ms.is_empty() {
                eprintln!("s16b: {} frames {w}x{h}, GPU ms p50 {:.3} max {:.3} (1 rep, shared GPU: not a timing run)", ms.len(), ms[ms.len() / 2], ms[ms.len() - 1]);
            }
        }
        "at" => {
            // single frame of the zoom path: at <t> [--no-relief ...]
            let t: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
            let cam = zoom_cam(&sc, t);
            let (times, img) = gpu.render(&sc, &cam, look_at(&o, t, cam.dist), 3, true);
            let img = img.unwrap();
            let mean: f64 = img.iter().map(|&x| x as f64).sum::<f64>() / img.len() as f64;
            eprintln!("t {t}: d {:.3e} m, main {:.3} ms, mean byte {mean:.1}", cam.dist, warm_min(&times).0);
            save_png(&out.join(format!("at_{t}{}.png", o.tag)), w, h, img);
        }
        m => panic!("unknown mode {m}"),
    }
    let _ = &gpu.adapter_info;
}
