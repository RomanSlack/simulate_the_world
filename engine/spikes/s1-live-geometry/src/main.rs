//! Spike S1: runtime-generated terrain clusters, generated on the GPU from
//! integer node addresses, selected by screen-space error, cached in a GPU
//! pool, rendered with vertex pulling. Throwaway code.
//!
//! Question: at the Dive's stress case (447 m/s, 100 m above ground), how many
//! clusters change per frame, how long does generating them take, and what
//! does drawing the resident set cost?
//!
//! Usage: s1-live-geometry [--target-px P] [--video] [--tag NAME]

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
const ROOT_M: f64 = 131_072.0;
const VERTS: u32 = 81; // 9 x 9 per cluster
const POOL_SLOTS: u32 = 131_072;
const MAX_INST: u64 = 262_144;
const FRAMES: usize = 1100;
const DT: f64 = 0.01; // 100 FPS simulated time step

type Key = (u32, u32, u32); // level, ix, iy

// ---- CPU mirror of the GPU height function (same integer lattice) --------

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
/// Amplitude of octaves a node at this level does not include.
fn slack(level: u32) -> f64 {
    ((level + 3).min(N_OCT)..N_OCT).map(amp).sum::<f64>()
}

// ---- GPU data ------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Job {
    level: u32,
    ix: u32,
    iy: u32,
    slot: u32,
    anchor_z: f32,
    _p: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Inst {
    offset: [f32; 4],
    info: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    params: [f32; 4],
}

struct Resident {
    slot: u32,
    anchor_z: f64,
    last_used: usize,
}

struct Cam {
    pos: DVec3,
    vp: DMat4, // camera-relative
    planes: [DVec4; 5],
    alt: f64,
    speed: f64,
}

fn node_geom(k: Key) -> (f64, f64, f64) {
    let (l, ix, iy) = k;
    let cell = ROOT_M / 8.0 / (1u64 << l) as f64;
    let half = cell * 4.0;
    ((ix as f64 * 8.0 + 4.0) * cell, (iy as f64 * 8.0 + 4.0) * cell, half)
}

fn node_center_z(k: Key, cache: &mut HashMap<Key, f64>) -> f64 {
    *cache.entry(k).or_insert_with(|| {
        let (l, ix, iy) = k;
        let shift = MAX_LEVEL - l;
        height_units((ix * 8 + 4) << shift, (iy * 8 + 4) << shift, l)
    })
}

/// Screen-space-error quadtree selection with frustum culling. Returns leaves.
fn select(cam: &Cam, target_px: f64, zc: &mut HashMap<Key, f64>, out: &mut Vec<Key>) {
    let k_proj = (H as f64 * 0.5) / (FOV_Y * 0.5).tan();
    let mut stack = vec![(0u32, 0u32, 0u32)];
    while let Some(k) = stack.pop() {
        let (cx, cy, half) = node_geom(k);
        let cz = node_center_z(k, zc);
        let radius = half * std::f64::consts::SQRT_2 + half.min(2000.0) + slack(k.0);
        let rel = DVec3::new(cx, cy, cz) - cam.pos;
        if cam.planes.iter().any(|p| p.truncate().dot(rel) + p.w < -radius) {
            continue;
        }
        let d = (rel.length() - radius).max(0.01);
        let cell = half / 4.0;
        if k.0 < MAX_LEVEL && cell / d * k_proj > target_px {
            let (l, ix, iy) = k;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                stack.push((l + 1, ix * 2 + dx, iy * 2 + dy));
            }
        } else {
            out.push(k);
        }
    }
}

fn camera_path() -> Vec<(DVec3, f64, f64, f64)> {
    // (position, pitch radians, altitude above ground, speed m/s)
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
    // Gribb-Hartmann planes (left, right, bottom, top, near); reversed-Z has no far plane.
    let r = |i: usize| vp.row(i);
    let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2)].map(|p| p / p.truncate().length());
    Cam { pos, vp, planes, alt, speed }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if s.is_empty() { 0.0 } else { s[((s.len() as f64 - 1.0) * p).round() as usize] }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let target_px: f64 = arg("--target-px").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let video = args.iter().any(|a| a == "--video");
    let tag = arg("--tag").unwrap_or_else(|| format!("px{target_px}"));
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s1").join(&tag);
    std::fs::create_dir_all(&out).unwrap();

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
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s1"),
        required_features: wgpu::Features::TIMESTAMP_QUERY,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let ts_period = queue.get_timestamp_period() as f64;

    use wgpu::util::DeviceExt;
    let storage = |size: u64, extra, label| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::STORAGE | extra,
            mapped_at_creation: false,
        })
    };
    let pool = storage(POOL_SLOTS as u64 * VERTS as u64 * 32, wgpu::BufferUsages::empty(), "pool");
    let jobs_buf = storage(65_535 * 32, wgpu::BufferUsages::COPY_DST, "jobs");
    let inst_buf = storage(MAX_INST * 32, wgpu::BufferUsages::COPY_DST, "instances");
    let frame_ub = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("frame"),
        size: std::mem::size_of::<FrameU>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut indices = Vec::<u32>::new();
    for j in 0..8 {
        for i in 0..8 {
            let a = j * 9 + i;
            indices.extend_from_slice(&[a, a + 1, a + 10, a, a + 10, a + 9]);
        }
    }
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ib"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });

    let gen_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("generate"),
        source: wgpu::ShaderSource::Wgsl(include_str!("generate.wgsl").into()),
    });
    let ren_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("render"),
        source: wgpu::ShaderSource::Wgsl(include_str!("render.wgsl").into()),
    });
    let gen_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("generate"),
        layout: None,
        module: &gen_mod,
        entry_point: Some("generate"),
        compilation_options: Default::default(),
        cache: None,
    });
    let gen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &gen_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: jobs_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: pool.as_entire_binding() },
        ],
    });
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
        fragment: Some(wgpu::FragmentState {
            module: &ren_mod,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(color_fmt.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let ren_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &ren_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: pool.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: inst_buf.as_entire_binding() },
        ],
    });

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
    let depth = tex(depth_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));

    const REPEAT: u32 = 6;
    let nq = 2 + 2 * REPEAT;
    let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: nq });
    let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 8 * nq as u64,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 8 * nq as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let px_read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (W * 4 * H) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut ffmpeg = video.then(|| {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{W}x{H}")])
            .args(["-r", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "22"])
            .arg(out.join("flight.mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    });

    // ---- frame loop ------------------------------------------------------
    let path = camera_path();
    let mut resident: HashMap<Key, Resident> = HashMap::default();
    let mut free: Vec<u32> = (0..POOL_SLOTS).rev().collect();
    let mut zc: HashMap<Key, f64> = HashMap::default();
    let mut log = std::fs::File::create(out.join("frames.jsonl")).unwrap();
    let mut rows = Vec::new();
    let mut leaves = Vec::new();
    let sun = glam::Vec3::new(0.5, -0.3, 0.6).normalize();

    for (fi, &(pos, pitch, alt, speed)) in path.iter().enumerate() {
        let cam = make_cam(pos, pitch, alt, speed);
        let t0 = Instant::now();
        leaves.clear();
        if zc.len() > 2_000_000 {
            zc.clear();
        }
        select(&cam, target_px, &mut zc, &mut leaves);
        let select_ms = t0.elapsed().as_secs_f64() * 1e3;

        // Residency: allocate slots for new leaves, evicting least recently used.
        let mut jobs = Vec::new();
        let mut evicted = 0usize;
        let mut dropped = 0usize;
        for &k in &leaves {
            if let Some(r) = resident.get_mut(&k) {
                r.last_used = fi;
                continue;
            }
            if free.is_empty() {
                let mut old: Vec<(usize, Key)> =
                    resident.iter().filter(|(_, r)| r.last_used < fi).map(|(k, r)| (r.last_used, *k)).collect();
                old.sort_unstable();
                for (_, ok) in old.iter().take((POOL_SLOTS / 8) as usize) {
                    free.push(resident.remove(ok).unwrap().slot);
                    evicted += 1;
                }
            }
            if jobs.len() >= 65_535 || free.is_empty() {
                dropped += 1;
                continue;
            }
            let slot = free.pop().unwrap();
            let az = node_center_z(k, &mut zc);
            resident.insert(k, Resident { slot, anchor_z: az, last_used: fi });
            jobs.push(Job { level: k.0, ix: k.1, iy: k.2, slot, anchor_z: az as f32, _p: [0.0; 3] });
        }
        let mut insts = Vec::with_capacity(leaves.len());
        for &k in &leaves {
            if let Some(r) = resident.get(&k) {
                let (cx, cy, _) = node_geom(k);
                let off = (DVec3::new(cx, cy, r.anchor_z) - cam.pos).as_vec3();
                insts.push(Inst { offset: [off.x, off.y, off.z, 0.0], info: [r.anchor_z as f32, f32::from_bits(r.slot), 0.0, 0.0] });
            }
        }
        insts.truncate(MAX_INST as usize);
        let cpu_ms = t0.elapsed().as_secs_f64() * 1e3;

        if !jobs.is_empty() {
            queue.write_buffer(&jobs_buf, 0, bytemuck::cast_slice(&jobs));
        }
        queue.write_buffer(&inst_buf, 0, bytemuck::cast_slice(&insts));
        let fog = 1.0 / (40_000.0 + 3.0 * alt) as f32;
        queue.write_buffer(&frame_ub, 0, bytemuck::bytes_of(&FrameU {
            view_proj: cam.vp.as_mat4().to_cols_array_2d(),
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [fog, 0.0, 0.0, 0.0],
        }));

        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("generate"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &qs,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            if !jobs.is_empty() {
                cp.set_pipeline(&gen_pipe);
                cp.set_bind_group(0, &gen_bg, &[]);
                cp.dispatch_workgroups(jobs.len() as u32, 1, 1);
            }
        }
        for rep in 0..REPEAT {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("render"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.55, g: 0.68, b: 0.85, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                    query_set: &qs,
                    beginning_of_pass_write_index: Some(2 + 2 * rep),
                    end_of_pass_write_index: Some(3 + 2 * rep),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&ren_pipe);
            rp.set_bind_group(0, &ren_bg, &[]);
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..indices.len() as u32, 0, 0..insts.len() as u32);
        }
        enc.resolve_query_set(&qs, 0..nq, &ts_resolve, 0);
        enc.copy_buffer_to_buffer(&ts_resolve, 0, &ts_read, 0, 8 * nq as u64);
        let capture = video || fi % 100 == 0 || fi == FRAMES - 1;
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: &px_read,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None },
                },
                wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            );
        }
        queue.submit([enc.finish()]);
        ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let t: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        ts_read.unmap();
        let gen_ms = t[1].saturating_sub(t[0]) as f64 * ts_period / 1e6;
        // First repeat runs at whatever clock the idle GPU had; later repeats show warm clocks.
        let reps: Vec<f64> = (0..REPEAT as usize).map(|r| t[3 + 2 * r].saturating_sub(t[2 + 2 * r]) as f64 * ts_period / 1e6).collect();
        let ren_ms = reps[0];
        let ren_warm_ms = reps[1..].iter().cloned().fold(f64::INFINITY, f64::min);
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
        let row = serde_json::json!({
            "frame": fi, "alt_m": cam.alt, "speed_ms": cam.speed, "leaves": leaves.len(), "drawn": insts.len(),
            "new": jobs.len(), "dropped": dropped, "evicted": evicted, "resident": resident.len(),
            "tris": insts.len() * 128, "gen_ms": gen_ms, "render_ms": ren_ms, "render_warm_ms": ren_warm_ms, "cpu_select_ms": select_ms, "cpu_total_ms": cpu_ms,
        });
        writeln!(log, "{row}").unwrap();
        if fi % 100 == 0 {
            eprintln!("f{fi:04} alt {:>8.1} m  leaves {:>6} new {:>5} gen {:>6.3} ms render {:>6.3} ms cpu {:>6.2} ms",
                cam.alt, leaves.len(), jobs.len(), gen_ms, ren_ms, cpu_ms);
        }
        rows.push(row);
    }
    if let Some(mut ff) = ffmpeg {
        drop(ff.stdin.take());
        ff.wait().unwrap();
    }

    // ---- summary ---------------------------------------------------------
    let seg = |a: usize, b: usize, key: &str| -> Vec<f64> { rows[a..b].iter().map(|r| r[key].as_f64().unwrap()).collect() };
    let stats = |v: Vec<f64>| serde_json::json!({"p50": pct(&v, 0.5), "p95": pct(&v, 0.95), "p99": pct(&v, 0.99), "max": pct(&v, 1.0)});
    let mut summary = serde_json::json!({"schema": "stw.spike.s1/1", "target_px": target_px, "resolution": [W, H]});
    for (name, a, b) in [("descent", 0, 300), ("stress_447ms_100m", 300, 800), ("landing", 800, FRAMES), ("all", 0, FRAMES)] {
        summary[name] = serde_json::json!({
            "new_clusters": stats(seg(a, b, "new")), "gen_ms": stats(seg(a, b, "gen_ms")),
            "render_ms": stats(seg(a, b, "render_ms")), "render_warm_ms": stats(seg(a, b, "render_warm_ms")), "tris": stats(seg(a, b, "tris")),
            "cpu_total_ms": stats(seg(a, b, "cpu_total_ms")), "dropped": stats(seg(a, b, "dropped")),
        });
    }
    std::fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
    eprintln!("{}", serde_json::to_string_pretty(&summary["stress_447ms_100m"]).unwrap());
    eprintln!("wrote {}", out.display());
}
