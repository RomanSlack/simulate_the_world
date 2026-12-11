//! Spike S1b: GPU-driven quadtree selection for the S1 terrain, plus (part 2)
//! a compute rasterizer for tiny triangles. Throwaway code.
//!
//! The CPU only: reads back last frame's list of missing node keys, allocates
//! pool slots (LRU eviction), uploads generation jobs and child-table edits,
//! and writes camera uniforms. Traversal, screen-space error, frustum culling,
//! residency lookup and draw lists all run in compute shaders.
//!
//! Usage: s1b-gpu-selection [--target-px P] [--sw-px S] [--video] [--tag NAME] [--quick]

use glam::{DMat4, DVec3, DVec4};
use rustc_hash::FxHashMap as HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

const W: u32 = 1920;
const H: u32 = 1080;
const FOV_Y: f64 = 60.0 * std::f64::consts::PI / 180.0;
const FINEST_M: f64 = 0.015625;
const MAX_LEVEL: u32 = 20;
const N_OCT: u32 = 23;
const VERTS: u32 = 81;
const POOL_SLOTS: u32 = 262_144;
const CAP: u64 = 262_144; // nodes per ping-pong half (must match select.wgsl)
const MAX_INST: u64 = 262_144;
const REQ_CAP: u64 = 65_536;
const REQ_COUNTER: usize = 32;
const LEVELS: u32 = MAX_LEVEL + 1;
const FRAMES: usize = 1100;
const DT: f64 = 0.01;
const INVALID: u32 = u32::MAX;
const CLOCK_START: usize = 65_536; // start evicting when fewer free slots than this
const CLOCK_WINDOW: u32 = 16_384; // slots examined per frame
const EVICT_AGE: u32 = 30; // frames unused before a node may be evicted
const EVICT_MAX: usize = 1_500; // per frame, above the p99 demand of about 850 new nodes
const MAX_JOBS: usize = 65_535;

type Key = (u32, u32, u32); // level, ix, iy

// ---- CPU height (only for the camera path, as in S1) ------------------------

fn hash(x: u32, y: u32, o: u32) -> u32 {
    let mut h = x.wrapping_mul(0x8da6b343) ^ y.wrapping_mul(0xd8163841) ^ o.wrapping_mul(0xcb1ab31f);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}
fn grad(h: u32, fx: f64, fy: f64) -> f64 {
    match h & 7 {
        0 => fx + fy,
        1 => fx - fy,
        2 => -fx + fy,
        3 => -fx - fy,
        4 => fx * 1.4142,
        5 => -fx * 1.4142,
        6 => fy * 1.4142,
        _ => -fy * 1.4142,
    }
}
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
fn noise(x: u32, y: u32, o: u32) -> f64 {
    let s = 23 - o;
    let (ix, iy) = (x >> s, y >> s);
    let mask = (1u32 << s) - 1;
    let inv = 1.0 / (1u32 << s) as f64;
    let (fx, fy) = ((x & mask) as f64 * inv, (y & mask) as f64 * inv);
    let (ux, uy) = (fade(fx), fade(fy));
    let a = grad(hash(ix, iy, o), fx, fy);
    let b = grad(hash(ix + 1, iy, o), fx - 1.0, fy);
    let c = grad(hash(ix, iy + 1, o), fx, fy - 1.0);
    let d = grad(hash(ix + 1, iy + 1, o), fx - 1.0, fy - 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}
fn amp(o: u32) -> f64 {
    900.0 * (-(o as f64 - 3.0).abs()).exp2()
}
fn height_units(x: u32, y: u32, level: u32) -> f64 {
    let n_oct = (level + 3).min(N_OCT);
    let mut h = 0.0;
    for o in 0..n_oct {
        let mut n = noise(x, y, o);
        if (2..=7).contains(&o) {
            n = 0.55 - n.abs();
        }
        h += amp(o) * n;
    }
    h
}
fn ground(xm: f64, ym: f64) -> f64 {
    let u = |m: f64| (m / FINEST_M).clamp(0.0, (8u32 << 20) as f64 - 1.0) as u32;
    height_units(u(xm), u(ym), MAX_LEVEL)
}

// ---- GPU data ----------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Job {
    level: u32,
    ix: u32,
    iy: u32,
    slot: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    params: [f32; 4],
    inv_view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SelU {
    cam_u: [u32; 4],
    cam_f: [f32; 4],
    params: [f32; 4],
    planes: [[f32; 4]; 5],
    fwd: [f32; 4],
}

struct Cam {
    pos: DVec3,
    vp: DMat4,
    planes: [DVec4; 5],
    alt: f64,
    speed: f64,
    near: f64,
}

fn camera_path() -> Vec<(DVec3, f64, f64, f64)> {
    let mut out = Vec::with_capacity(FRAMES);
    let (mut x, y) = (30_000.0f64, 70_000.0f64);
    for i in 0..FRAMES {
        let (alt, speed, pitch_deg) = if i < 300 {
            let t = i as f64 / 299.0;
            (30_000.0 * (100.0f64 / 30_000.0).powf(t), 447.0, -60.0 + 45.0 * t)
        } else if i < 800 {
            (100.0, 447.0, -15.0)
        } else {
            let t = (i - 800) as f64 / 299.0;
            (100.0 * (2.0f64 / 100.0).powf(t), 447.0 * (0.5f64 / 447.0).powf(t), -15.0 - 15.0 * t)
        };
        x += speed * DT;
        let z = ground(x, y) + alt;
        out.push((DVec3::new(x, y, z), pitch_deg.to_radians(), alt, speed));
    }
    out
}

fn make_cam(pos: DVec3, pitch: f64, alt: f64, speed: f64) -> Cam {
    let fwd = DVec3::new(pitch.cos(), 0.0, pitch.sin());
    let view = DMat4::look_to_rh(DVec3::ZERO, fwd, DVec3::Z);
    let near = (alt * 0.05).clamp(1e-4, 50.0);
    let proj = DMat4::perspective_infinite_reverse_rh(FOV_Y, W as f64 / H as f64, near);
    let vp = proj * view;
    let r = |i: usize| vp.row(i);
    let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2)].map(|p| p / p.truncate().length());
    Cam { pos, vp, planes, alt, speed, near }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if s.is_empty() { 0.0 } else { s[((s.len() as f64 - 1.0) * p).round() as usize] }
}

// ---- CPU residency (the only per-frame CPU work besides uniforms) -------------

struct Pool {
    resident: HashMap<Key, u32>,
    slot_key: Vec<Key>,
    alloc_frame: Vec<u32>,
    free: Vec<u32>,
    child: Vec<u32>, // mirror of the GPU child table
    dirty: Vec<bool>,
    dirty_list: Vec<u32>,
    root: u32,
}

impl Pool {
    fn new() -> Self {
        Pool {
            resident: HashMap::default(),
            slot_key: vec![(u32::MAX, 0, 0); POOL_SLOTS as usize],
            alloc_frame: vec![0; POOL_SLOTS as usize],
            free: (0..POOL_SLOTS).rev().collect(),
            child: vec![INVALID; POOL_SLOTS as usize * 4],
            dirty: vec![false; POOL_SLOTS as usize * 4],
            dirty_list: Vec::new(),
            root: INVALID,
        }
    }
    fn set_child(&mut self, i: usize, v: u32) {
        self.child[i] = v;
        if !self.dirty[i] {
            self.dirty[i] = true;
            self.dirty_list.push(i as u32);
        }
    }
    fn alloc(&mut self, k: Key, frame: u32) -> Option<u32> {
        if self.resident.contains_key(&k) {
            return None;
        }
        let slot = self.free.pop()?;
        let (l, ix, iy) = k;
        self.resident.insert(k, slot);
        self.slot_key[slot as usize] = k;
        self.alloc_frame[slot as usize] = frame;
        for c in 0..4u32 {
            let ck = (l + 1, ix * 2 + (c & 1), iy * 2 + (c >> 1));
            let v = if l < MAX_LEVEL { self.resident.get(&ck).copied().unwrap_or(INVALID) } else { INVALID };
            self.set_child(slot as usize * 4 + c as usize, v);
        }
        if l > 0 {
            if let Some(&ps) = self.resident.get(&(l - 1, ix / 2, iy / 2)) {
                self.set_child(ps as usize * 4 + ((ix & 1) + (iy & 1) * 2) as usize, slot);
            }
        }
        Some(slot)
    }
    fn evict(&mut self, slot: u32) {
        let k = self.slot_key[slot as usize];
        let (l, ix, iy) = k;
        self.resident.remove(&k);
        self.slot_key[slot as usize] = (u32::MAX, 0, 0);
        if l > 0 {
            if let Some(&ps) = self.resident.get(&(l - 1, ix / 2, iy / 2)) {
                self.set_child(ps as usize * 4 + ((ix & 1) + (iy & 1) * 2) as usize, INVALID);
            }
        }
        self.free.push(slot);
    }
    /// CLOCK-style eviction over one window of slots per frame, so the CPU cost is
    /// bounded (a full LRU scan plus sort cost up to 8 ms in the first version).
    /// `window` holds GPU last_used values for slots [start, start + len), one frame old.
    fn evict_window(&mut self, start: u32, window: &[u32], frame: u32) -> usize {
        let mut n = 0;
        for (i, &lu) in window.iter().enumerate() {
            let s = start + i as u32;
            if self.slot_key[s as usize].0 == u32::MAX || s == self.root {
                continue;
            }
            if lu.max(self.alloc_frame[s as usize]) + EVICT_AGE < frame {
                self.evict(s);
                n += 1;
                if n == EVICT_MAX {
                    break;
                }
            }
        }
        n
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let target_px: f64 = arg("--target-px").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let sw_px: f64 = arg("--sw-px").and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let video = args.iter().any(|a| a == "--video");
    let quick = args.iter().any(|a| a == "--quick");
    let debug_ids = args.iter().any(|a| a == "--ids"); // colour software-rasterized clusters by id
    let sel_kernel = arg("--sel").unwrap_or_else(|| "v2".into()); // v1: thread per node, v2: thread per child
    let tag = arg("--tag").unwrap_or_else(|| format!("px{target_px}"));
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s1b").join(&tag);
    std::fs::create_dir_all(&out).unwrap();
    // Passes are repeated to keep GPU clocks up; timings use the warm repeats (>= 2 needed).
    // --reps 1 gives the CPU cost of a real single-pass frame (GPU timings then use the cold pass).
    let reps: u32 = arg("--reps").and_then(|s| s.parse().ok()).unwrap_or(if quick { 2 } else { 4 });
    let (rep_sel, rep_ren) = (reps, reps);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .unwrap();
    let af = adapter.features();
    eprintln!(
        "adapter: {:?}; INT64={} INT64_ATOMIC_MIN_MAX={} INT64_ATOMIC_ALL_OPS={} TEXTURE_INT64_ATOMIC={}",
        adapter.get_info().name,
        af.contains(wgpu::Features::SHADER_INT64),
        af.contains(wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX),
        af.contains(wgpu::Features::SHADER_INT64_ATOMIC_ALL_OPS),
        af.contains(wgpu::Features::TEXTURE_INT64_ATOMIC)
    );
    let mut feats = wgpu::Features::TIMESTAMP_QUERY;
    let sw_feats = wgpu::Features::SHADER_INT64 | wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX;
    if sw_px > 0.0 {
        assert!(af.contains(sw_feats), "adapter lacks SHADER_INT64 + SHADER_INT64_ATOMIC_MIN_MAX");
        feats |= sw_feats;
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s1b"),
        required_features: feats,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let ts_period = queue.get_timestamp_period() as f64;

    use wgpu::BufferUsages as U;
    use wgpu::util::DeviceExt;
    let buf = |size: u64, usage: U, label: &str| {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
    };
    let pool_buf = buf(POOL_SLOTS as u64 * VERTS as u64 * 32, U::STORAGE, "pool");
    let anchor_buf = buf(POOL_SLOTS as u64 * 4, U::STORAGE, "slot_anchor");
    let child_buf = buf(POOL_SLOTS as u64 * 16, U::STORAGE | U::COPY_DST, "child");
    let last_used_buf = buf(POOL_SLOTS as u64 * 4, U::STORAGE | U::COPY_SRC, "last_used");
    let jobs_buf = buf(MAX_JOBS as u64 * 16 + 64 * 16, U::STORAGE | U::COPY_DST, "jobs");
    let upd_buf = buf((POOL_SLOTS as u64 * 4 + 64) * 8, U::STORAGE | U::COPY_DST, "updates");
    let nodes_buf = buf(2 * CAP * 16, U::STORAGE, "nodes");
    let counts_buf = buf(64 * 4, U::STORAGE | U::COPY_SRC, "counts");
    let args_bufs = [buf(24 * 16, U::STORAGE | U::INDIRECT, "args_a"), buf(24 * 16, U::STORAGE | U::INDIRECT, "args_b")];
    let inst_buf = buf(MAX_INST * 32, U::STORAGE, "instances");
    let sw_inst_buf = buf(MAX_INST * 32, U::STORAGE, "sw_instances");
    let draw_args = buf(32, U::STORAGE | U::INDIRECT | U::COPY_SRC, "draw_args");
    let sw_args = buf(16, U::STORAGE | U::INDIRECT | U::COPY_SRC, "sw_args");
    let req_buf = buf(REQ_CAP * 16, U::STORAGE | U::COPY_SRC, "requests");
    // Readbacks: counts (256 B) + draw args (32) + sw args (16) + requests.
    let rb_small = buf(256 + 32 + 16 + 16, U::MAP_READ | U::COPY_DST, "rb_small");
    let rb_req = buf(REQ_CAP * 16, U::MAP_READ | U::COPY_DST, "rb_req");
    let rb_lru = buf(CLOCK_WINDOW as u64 * 4, U::MAP_READ | U::COPY_DST, "rb_lru");
    let frame_ub = buf(std::mem::size_of::<FrameU>() as u64, U::UNIFORM | U::COPY_DST, "frame");
    let sel_ub = buf(256, U::UNIFORM | U::COPY_DST, "sel");
    let align = device.limits().min_uniform_buffer_offset_alignment.max(16) as u64;
    let mut lvl_data = vec![0u8; (align * LEVELS as u64) as usize];
    for l in 0..LEVELS {
        lvl_data[(l as u64 * align) as usize..][..4].copy_from_slice(&l.to_le_bytes());
    }
    let lvl_ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("levels"), contents: &lvl_data, usage: U::UNIFORM });
    // Child table starts all-invalid.
    queue.write_buffer(&child_buf, 0, bytemuck::cast_slice(&vec![INVALID; POOL_SLOTS as usize * 4]));

    let mut indices = Vec::<u32>::new();
    for j in 0..8 {
        for i in 0..8 {
            let a = j * 9 + i;
            indices.extend_from_slice(&[a, a + 1, a + 10, a, a + 10, a + 9]);
        }
    }
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ib"), contents: bytemuck::cast_slice(&indices), usage: U::INDEX });

    let noise_src = include_str!("noise.wgsl");
    let module = |label: &str, src: String| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let m = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
        if pollster::block_on(scope.pop()).is_some() {
            for msg in pollster::block_on(m.get_compilation_info()).messages {
                eprintln!("shader {label}: {} at {:?}", msg.message, msg.location);
            }
            panic!("shader {label} failed");
        }
        m
    };
    let gen_mod = module("generate", format!("{noise_src}\n{}", include_str!("generate.wgsl")));
    let upd_mod = module("updates", include_str!("updates.wgsl").to_string());
    let sel_mod = module("select", format!("{noise_src}\n{}", include_str!("select.wgsl")));
    let ren_mod = module("render", include_str!("render.wgsl").to_string());
    let cpipe = |m: &wgpu::ShaderModule, entry: &str| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: m,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let gen_pipe = cpipe(&gen_mod, "generate");
    let upd_pipe = cpipe(&upd_mod, "apply_updates");
    let reset_pipe = cpipe(&sel_mod, "reset");
    let trav_pipe = cpipe(&sel_mod, if sel_kernel == "v1" { "traverse" } else { "traverse4" });
    let bg = |pipe_layout: wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]| {
        let e: Vec<wgpu::BindGroupEntry> = entries.iter().map(|(b, r)| wgpu::BindGroupEntry { binding: *b, resource: r.clone() }).collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe_layout, entries: &e })
    };
    let gen_bg = bg(gen_pipe.get_bind_group_layout(0), &[
        (0, jobs_buf.as_entire_binding()),
        (1, pool_buf.as_entire_binding()),
        (2, anchor_buf.as_entire_binding()),
    ]);
    let upd_bg = bg(upd_pipe.get_bind_group_layout(0), &[(0, upd_buf.as_entire_binding()), (1, child_buf.as_entire_binding())]);
    let reset_bg = bg(reset_pipe.get_bind_group_layout(0), &[
        (0, sel_ub.as_entire_binding()),
        (2, nodes_buf.as_entire_binding()),
        (3, counts_buf.as_entire_binding()),
        (9, draw_args.as_entire_binding()),
        (11, args_bufs[0].as_entire_binding()),
        (12, args_bufs[1].as_entire_binding()),
        (13, sw_args.as_entire_binding()),
    ]);
    let trav_bgs: Vec<wgpu::BindGroup> = (0..LEVELS)
        .map(|l| {
            bg(trav_pipe.get_bind_group_layout(0), &[
                (0, sel_ub.as_entire_binding()),
                (1, wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &lvl_ub, offset: l as u64 * align, size: wgpu::BufferSize::new(16) })),
                (2, nodes_buf.as_entire_binding()),
                (3, counts_buf.as_entire_binding()),
                (4, args_bufs[((l + 1) % 2) as usize].as_entire_binding()),
                (5, child_buf.as_entire_binding()),
                (6, anchor_buf.as_entire_binding()),
                (7, last_used_buf.as_entire_binding()),
                (8, inst_buf.as_entire_binding()),
                (9, draw_args.as_entire_binding()),
                (10, req_buf.as_entire_binding()),
                (13, sw_args.as_entire_binding()),
                (14, sw_inst_buf.as_entire_binding()),
            ])
        })
        .collect();

    let color_fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let depth_fmt = wgpu::TextureFormat::Depth32Float;
    let ren_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("render"),
        layout: None,
        vertex: wgpu::VertexState { module: &ren_mod, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_fmt,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &ren_mod, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(color_fmt.into())] }),
        multiview_mask: None,
        cache: None,
    });
    let ren_bg = bg(ren_pipe.get_bind_group_layout(0), &[
        (0, frame_ub.as_entire_binding()),
        (1, pool_buf.as_entire_binding()),
        (2, inst_buf.as_entire_binding()),
    ]);

    let tex = |fmt, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let color = tex(color_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let depth = tex(depth_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));

    // Part 2: software raster for tiny triangles into a 64-bit visibility buffer.
    let sw = (sw_px > 0.0).then(|| swr::Sw::new(&device, &frame_ub, &pool_buf, &sw_inst_buf, &sw_args, &depth_view, color_fmt, depth_fmt));

    // Timestamp layout: [gen 2][sel 2*rep_sel][ren 2*rep_ren][sw: (clear, raster, resolve) 6*rep_ren]
    let nq = 2 + 2 * rep_sel + 2 * rep_ren + if sw.is_some() { 6 * rep_ren } else { 0 };
    let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: nq });
    let ts_resolve = buf(8 * nq as u64, U::QUERY_RESOLVE | U::COPY_SRC, "ts_resolve");
    let ts_read = buf(8 * nq as u64, U::MAP_READ | U::COPY_DST, "ts_read");
    let px_read = buf((W * 4 * H) as u64, U::MAP_READ | U::COPY_DST, "px_read");
    let mut ffmpeg = video.then(|| {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{W}x{H}")])
            .args(["-r", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "22"])
            .arg(out.join("flight.mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    });

    let path = camera_path();
    let mut pool = Pool::new();
    let mut log = std::fs::File::create(out.join("frames.jsonl")).unwrap();
    let mut rows = Vec::new();
    let sun = glam::Vec3::new(0.5, -0.3, 0.6).normalize();
    let k_proj = (H as f64 * 0.5) / (FOV_Y * 0.5).tan();

    // Bootstrap: the root is allocated up front and always resident.
    pool.root = pool.alloc((0, 0, 0), 0).unwrap();
    let mut pending: Vec<Key> = Vec::new();
    let mut lru_window: Option<(u32, Vec<u32>)> = None;
    let mut hand = 0u32;

    // Warm-up frames at the first camera position fill the pool (S1 did this in
    // its frame 0 synchronously). They are not logged.
    let warmup = 12usize;
    let total = warmup + FRAMES;
    let mut wall = Instant::now();
    for step in 0..total {
        let fi = step.saturating_sub(warmup);
        let logged = step >= warmup;
        let frame_no = step as u32 + 1;
        let (pos, pitch, alt, speed) = path[fi];
        let cam = make_cam(pos, pitch, alt, speed);

        // ---- CPU: residency from last frame's requests --------------------------
        let t0 = Instant::now();
        let mut evicted = 0;
        if let Some((start, data)) = lru_window.take() {
            evicted = pool.evict_window(start, &data, frame_no);
        }
        let mut jobs: Vec<Job> = Vec::new();
        let mut dropped = 0usize;
        for &k in &pending {
            if jobs.len() >= MAX_JOBS {
                dropped += 1;
                continue;
            }
            match pool.alloc(k, frame_no) {
                Some(slot) => jobs.push(Job { level: k.0, ix: k.1, iy: k.2, slot }),
                None => {
                    if !pool.resident.contains_key(&k) {
                        dropped += 1;
                    }
                }
            }
        }
        if step == 0 {
            jobs.push(Job { level: 0, ix: 0, iy: 0, slot: pool.root });
        }
        let mut upd: Vec<[u32; 2]> = pool.dirty_list.iter().map(|&i| [i, pool.child[i as usize]]).collect();
        for &i in &pool.dirty_list {
            pool.dirty[i as usize] = false;
        }
        pool.dirty_list.clear();
        let n_upd = upd.len();
        while upd.len() % 64 != 0 {
            upd.push([INVALID, 0]);
        }
        let cam_xu = (cam.pos.x / FINEST_M).floor();
        let cam_yu = (cam.pos.y / FINEST_M).floor();
        let selu = SelU {
            cam_u: [cam_xu as u32, cam_yu as u32, pool.root, frame_no],
            cam_f: [(cam.pos.x - cam_xu * FINEST_M) as f32, (cam.pos.y - cam_yu * FINEST_M) as f32, cam.pos.z as f32, k_proj as f32],
            params: [target_px as f32, sw_px as f32, cam.near as f32, 0.0],
            planes: cam.planes.map(|p| p.as_vec4().to_array()),
            fwd: [pitch.cos() as f32, 0.0, pitch.sin() as f32, 0.0],
        };
        let fog = 1.0 / (40_000.0 + 3.0 * alt) as f32;
        let frameu = FrameU {
            view_proj: cam.vp.as_mat4().to_cols_array_2d(),
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [fog, if debug_ids { 1.0 } else { 0.0 }, 0.0, 0.0],
            inv_view_proj: cam.vp.inverse().as_mat4().to_cols_array_2d(),
        };
        let cpu_logic_ms = t0.elapsed().as_secs_f64() * 1e3;
        if !jobs.is_empty() {
            queue.write_buffer(&jobs_buf, 0, bytemuck::cast_slice(&jobs));
        }
        if !upd.is_empty() {
            queue.write_buffer(&upd_buf, 0, bytemuck::cast_slice(&upd));
        }
        queue.write_buffer(&sel_ub, 0, bytemuck::bytes_of(&selu));
        queue.write_buffer(&frame_ub, 0, bytemuck::bytes_of(&frameu));
        let need_lru = pool.free.len() < CLOCK_START;
        let lru_start = hand;
        if need_lru {
            hand = (hand + CLOCK_WINDOW) % POOL_SLOTS;
        }

        let mut enc = device.create_command_encoder(&Default::default());
        if let Some(sw) = &sw {
            enc.clear_buffer(&sw.stats, 0, None);
        }
        let tsw = |b: u32| wgpu::ComputePassTimestampWrites { query_set: &qs, beginning_of_pass_write_index: Some(b), end_of_pass_write_index: Some(b + 1) };
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("generate"), timestamp_writes: Some(tsw(0)) });
            if !upd.is_empty() {
                cp.set_pipeline(&upd_pipe);
                cp.set_bind_group(0, &upd_bg, &[]);
                cp.dispatch_workgroups(upd.len() as u32 / 64, 1, 1);
            }
            if !jobs.is_empty() {
                cp.set_pipeline(&gen_pipe);
                cp.set_bind_group(0, &gen_bg, &[]);
                cp.dispatch_workgroups(jobs.len() as u32, 1, 1);
            }
        }
        for rep in 0..rep_sel {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("select"), timestamp_writes: Some(tsw(2 + 2 * rep)) });
            cp.set_pipeline(&reset_pipe);
            cp.set_bind_group(0, &reset_bg, &[]);
            cp.dispatch_workgroups(1, 1, 1);
            cp.set_pipeline(&trav_pipe);
            for l in 0..LEVELS {
                cp.set_bind_group(0, &trav_bgs[l as usize], &[]);
                cp.dispatch_workgroups_indirect(&args_bufs[(l % 2) as usize], l as u64 * 16);
            }
        }
        let ren_base = 2 + 2 * rep_sel;
        for rep in 0..rep_ren {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("render"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.55, g: 0.68, b: 0.85, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                    query_set: &qs,
                    beginning_of_pass_write_index: Some(ren_base + 2 * rep),
                    end_of_pass_write_index: Some(ren_base + 2 * rep + 1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&ren_pipe);
            rp.set_bind_group(0, &ren_bg, &[]);
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed_indirect(&draw_args, 0);
            drop(rp);
            if let Some(sw) = &sw {
                sw.encode(&mut enc, &qs, ren_base + 2 * rep_ren + 6 * rep, &color_view, &depth_view);
            }
        }
        enc.copy_buffer_to_buffer(&counts_buf, 0, &rb_small, 0, 256);
        enc.copy_buffer_to_buffer(&draw_args, 0, &rb_small, 256, 32);
        enc.copy_buffer_to_buffer(&sw_args, 0, &rb_small, 288, 16);
        if let Some(sw) = &sw {
            enc.copy_buffer_to_buffer(&sw.stats, 0, &rb_small, 304, 16);
        }
        enc.copy_buffer_to_buffer(&req_buf, 0, &rb_req, 0, REQ_CAP * 16);
        if need_lru {
            enc.copy_buffer_to_buffer(&last_used_buf, lru_start as u64 * 4, &rb_lru, 0, CLOCK_WINDOW as u64 * 4);
        }
        enc.resolve_query_set(&qs, 0..nq, &ts_resolve, 0);
        enc.copy_buffer_to_buffer(&ts_resolve, 0, &ts_read, 0, 8 * nq as u64);
        let capture = logged && (video || fi % 100 == 0 || fi == FRAMES - 1);
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &px_read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None } },
                wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            );
        }
        let cmd = enc.finish();
        queue.submit([cmd]);
        let cpu_frame_ms = t0.elapsed().as_secs_f64() * 1e3;

        // ---- harness: synchronous readback (a real engine would pipeline this) ----
        ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        rb_small.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        rb_req.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if need_lru {
            rb_lru.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        if capture {
            px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let t_rb = Instant::now();
        let small: Vec<u32> = bytemuck::cast_slice::<u8, u32>(&rb_small.slice(..).get_mapped_range().unwrap()).to_vec();
        rb_small.unmap();
        let n_req = (small[REQ_COUNTER] as usize).min(REQ_CAP as usize);
        pending.clear();
        {
            let m = rb_req.slice(..).get_mapped_range().unwrap();
            let r: &[[u32; 4]] = bytemuck::cast_slice(&m[..n_req * 16]);
            pending.extend(r.iter().map(|q| (q[0], q[1], q[2])));
        }
        rb_req.unmap();
        if need_lru {
            let data = bytemuck::cast_slice::<u8, u32>(&rb_lru.slice(..).get_mapped_range().unwrap()).to_vec();
            rb_lru.unmap();
            lru_window = Some((lru_start, data));
        }
        let readback_ms = t_rb.elapsed().as_secs_f64() * 1e3;
        let t: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        ts_read.unmap();
        let span = |i: u32| t[i as usize + 1].saturating_sub(t[i as usize]) as f64 * ts_period / 1e6;
        let warm = |base: u32, stride: u32, n: u32, off: u32| ((n > 1) as u32..n).map(|r| span(base + stride * r + off)).fold(f64::INFINITY, f64::min);
        let gen_ms = span(0);
        let sel_first_ms = span(2);
        let sel_warm_ms = warm(2, 2, rep_sel, 0);
        let ren_warm_ms = warm(ren_base, 2, rep_ren, 0);
        let (sw_clear_ms, sw_raster_ms, sw_resolve_ms) = if sw.is_some() {
            let b = ren_base + 2 * rep_ren;
            (warm(b, 6, rep_ren, 0), warm(b, 6, rep_ren, 2), warm(b, 6, rep_ren, 4))
        } else {
            (0.0, 0.0, 0.0)
        };
        if capture {
            let data = px_read.slice(..).get_mapped_range().unwrap().to_vec();
            px_read.unmap();
            if let Some(ff) = ffmpeg.as_mut() {
                ff.stdin.as_mut().unwrap().write_all(&data).unwrap();
            }
            if fi % 100 == 0 || fi == FRAMES - 1 {
                image::RgbaImage::from_raw(W, H, data).unwrap().save(out.join(format!("f{fi:04}.png"))).unwrap();
            }
        }
        let hw_inst = small[64 + 1] as usize;
        let sw_inst = small[72] as usize;
        let sw_big_tris = small[76] as f64 / rep_ren as f64;
        let visited: u32 = (0..LEVELS as usize).map(|l| small[l]).sum();
        if !logged {
            eprintln!("warmup {step}: requests {n_req} jobs {} drawn {}", jobs.len(), hw_inst + sw_inst);
            if step + 1 == warmup {
                wall = Instant::now();
            }
            continue;
        }
        let row = serde_json::json!({
            "frame": fi, "alt_m": cam.alt, "speed_ms": cam.speed, "drawn": hw_inst + sw_inst, "drawn_hw": hw_inst, "drawn_sw": sw_inst, "sw_big_tris_dropped": sw_big_tris,
            "visited": visited, "requests": n_req, "new": jobs.len(), "updates": n_upd, "dropped": dropped, "evicted": evicted,
            "resident": pool.resident.len(), "tris": (hw_inst + sw_inst) * 128,
            "gen_ms": gen_ms, "sel_first_ms": sel_first_ms, "sel_ms": sel_warm_ms, "render_ms": ren_warm_ms,
            "sw_clear_ms": sw_clear_ms, "sw_raster_ms": sw_raster_ms, "sw_resolve_ms": sw_resolve_ms,
            "draw_total_ms": ren_warm_ms + sw_clear_ms + sw_raster_ms + sw_resolve_ms,
            "cpu_logic_ms": cpu_logic_ms, "cpu_frame_ms": cpu_frame_ms, "readback_ms": readback_ms,
        });
        writeln!(log, "{row}").unwrap();
        if fi % 100 == 0 {
            eprintln!(
                "f{fi:04} alt {:>8.1} m drawn {:>6} (sw {:>6}) visited {:>6} new {:>5} gen {:.3} sel {:.3} ren {:.3} sw {:.3}+{:.3}+{:.3} ms cpu {:.3}/{:.3} ms",
                cam.alt, hw_inst + sw_inst, sw_inst, visited, jobs.len(), gen_ms, sel_warm_ms, ren_warm_ms, sw_clear_ms, sw_raster_ms, sw_resolve_ms, cpu_logic_ms, cpu_frame_ms
            );
        }
        rows.push(row);
    }
    let wall_s = wall.elapsed().as_secs_f64();
    if let Some(mut ff) = ffmpeg {
        drop(ff.stdin.take());
        ff.wait().unwrap();
    }

    let seg = |a: usize, b: usize, key: &str| -> Vec<f64> { rows[a..b].iter().map(|r| r[key].as_f64().unwrap()).collect() };
    let stats = |v: Vec<f64>| serde_json::json!({"p50": pct(&v, 0.5), "p95": pct(&v, 0.95), "p99": pct(&v, 0.99), "max": pct(&v, 1.0)});
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut summary = serde_json::json!({"schema": "stw.spike.s1b/1", "sel_kernel": sel_kernel, "target_px": target_px, "sw_px": sw_px, "resolution": [W, H],
        "rep_sel": rep_sel, "rep_ren": rep_ren, "loadavg_end": load.trim(), "wall_s": wall_s});
    for (name, a, b) in [("descent", 0, 300), ("stress_447ms_100m", 300, 800), ("landing", 800, FRAMES), ("all", 0, FRAMES)] {
        let mut o = serde_json::Map::new();
        for key in ["new", "requests", "drawn", "drawn_sw", "visited", "tris", "gen_ms", "sel_ms", "sel_first_ms", "render_ms", "sw_clear_ms", "sw_raster_ms", "sw_resolve_ms", "draw_total_ms", "cpu_logic_ms", "cpu_frame_ms", "readback_ms", "dropped", "evicted"] {
            o.insert(key.into(), stats(seg(a, b, key)));
        }
        summary[name] = o.into();
    }
    std::fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
    eprintln!("{}", serde_json::to_string_pretty(&summary["stress_447ms_100m"]).unwrap());
    eprintln!("wrote {}", out.display());
}

mod swr;
