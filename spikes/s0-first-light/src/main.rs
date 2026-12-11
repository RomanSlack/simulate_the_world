//! Spike S0+S3: first light, per-frame GPU timing, orbit-to-micrometre precision.
//!
//! Throwaway code (see tasks/spikes/s0-first-light-and-precision.md). It answers:
//! can f64 world positions on the CPU plus anchor-relative f32 on the GPU, with
//! reversed-Z infinite projection, carry a camera from 10^7 m to 10^-5 m above
//! a planet with no jitter or z-fighting, measured headlessly?
//!
//! Usage: s0-first-light [--video] [--frames N]
//! Output: ../../out/s0/ (frames.jsonl, summary.json, decade PNGs, contact sheet)

use glam::{DMat4, DVec3, DVec4, Mat4, Vec3, Vec4};
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

const W: u32 = 1920;
const H: u32 = 1080;
const R: f64 = 6_371_000.0; // sphere radius (m); ellipsoid comes later
const FOV_Y: f64 = 60.0 * std::f64::consts::PI / 180.0;
// Approximate summit of Twin Peaks (Broads Fork), Wasatch Range.
const TARGET_LAT: f64 = 40.5958;
const TARGET_LON: f64 = -111.7311;
const GRID: i32 = 40; // cells per level edge
const HOLE: i32 = 4; // central cells covered by the next finer level (factor 10)
const K_MIN: i32 = -6; // finest cell: 1 micrometre
const K_MAX: i32 = 4; // coarsest ring cell: 10 km (ring span 400 km)
const D_START: f64 = 1.0e7;
const D_END: f64 = 1.0e-5;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 3],
    color: [f32; 3],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    offset: [f32; 4],
    params: [f32; 4],
}

/// Local tangent frame at the target on the sphere.
struct Frame {
    anchor: DVec3, // ECEF of target (m)
    e: DVec3,
    n: DVec3,
    u: DVec3,
}

impl Frame {
    fn at(lat_deg: f64, lon_deg: f64) -> Self {
        let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
        let u = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        let e = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        let n = u.cross(e);
        Frame { anchor: u * R, e, n, u }
    }

    /// Exact anchor-relative position of tangent-plane point (x, y) projected
    /// straight down onto the sphere. Computed without subtracting large
    /// numbers, so it is accurate at micrometre scale.
    fn local(&self, x: f64, y: f64) -> DVec3 {
        let r2 = x * x + y * y;
        let drop = -r2 / (R + (R * R - r2).max(0.0).sqrt());
        self.e * x + self.n * y + self.u * drop
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match (i as i32).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Nested rings of cells: level k has cells of 10^k m; its centre 4x4 cells
/// are covered by level k-1. Returns vertices (anchor-relative f32) plus the
/// exact f64 positions for the precision analysis.
fn build_rings(f: &Frame) -> (Vec<Vertex>, Vec<u32>, Vec<(i32, DVec3)>) {
    let (mut verts, mut idx, mut exact) = (Vec::new(), Vec::new(), Vec::new());
    for k in K_MIN..=K_MAX {
        let s = 10f64.powi(k);
        let hue = ((k - K_MIN) as f32 * 0.13).fract();
        for j in 0..GRID {
            for i in 0..GRID {
                let lo = (GRID - HOLE) / 2;
                let in_hole = (lo..lo + HOLE).contains(&i) && (lo..lo + HOLE).contains(&j);
                if in_hole && k != K_MIN {
                    continue;
                }
                let checker = (i + j) % 2 == 0;
                let color = hsv(hue, 0.45, if checker { 0.85 } else { 0.62 });
                let x0 = (i - GRID / 2) as f64 * s;
                let y0 = (j - GRID / 2) as f64 * s;
                let base = verts.len() as u32;
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                    let p = f.local(x0 + dx * s, y0 + dy * s);
                    exact.push((k, p));
                    verts.push(Vertex {
                        pos: p.as_vec3().to_array(),
                        color,
                        uv: [dx as f32, dy as f32],
                    });
                }
                idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
    (verts, idx, exact)
}

/// Whole-planet sphere, 50 m below the rings, positions relative to the planet
/// centre in f32 (0.5 m precision: fine from orbit, hidden up close).
fn build_sphere() -> (Vec<Vertex>, Vec<u32>) {
    let (mut verts, mut idx) = (Vec::new(), Vec::new());
    let (nlat, nlon) = (180, 360);
    let r = R - 50.0;
    let p = |la: i32, lo: i32| {
        let lat = (la as f64 - 90.0).to_radians();
        let lon = (lo as f64 - 180.0).to_radians();
        DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()) * r
    };
    for la in 0..nlat {
        for lo in 0..nlon {
            let checker = (la / 10 + lo / 10) % 2 == 0;
            let color = if checker { [0.20, 0.32, 0.55] } else { [0.16, 0.26, 0.45] };
            let base = verts.len() as u32;
            for (a, b) in [(0, 0), (0, 1), (1, 1), (1, 0)] {
                verts.push(Vertex { pos: p(la + a, lo + b).as_vec3().to_array(), color, uv: [0.5, 0.5] });
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    (verts, idx)
}

struct Cam {
    pos: DVec3,
    view_proj_rot: DMat4, // camera-relative: no translation
    dist: f64,
    height: f64,
}

/// Log-zoom path: distance to target falls from 10^7 m to 10^-5 m while the
/// view tilts from near-vertical to 30 degrees and swings 90 degrees around.
fn camera(f: &Frame, t: f64) -> Cam {
    let dist = D_START * (D_END / D_START).powf(t);
    let elev = (85.0 - 55.0 * t).to_radians();
    let az = (90.0 * t).to_radians();
    let dir = f.u * elev.sin() + (f.e * az.cos() + f.n * az.sin()) * elev.cos();
    let pos = f.anchor + dir * dist;
    // Height above the sphere: computed relative to the anchor to avoid
    // cancellation (|pos| - R loses precision at micrometre heights).
    let rel = dir * dist; // pos - anchor
    let height = (2.0 * R * rel.dot(f.u) + rel.length_squared()) / (pos.length() + R);
    let near = (height * 0.05).max(1e-12);
    let view = DMat4::look_to_rh(DVec3::ZERO, -dir, f.u);
    let proj = DMat4::perspective_infinite_reverse_rh(FOV_Y, W as f64 / H as f64, near);
    Cam { pos, view_proj_rot: proj * view, dist, height }
}

/// Max screen-space error (pixels) of the GPU's f32 path versus exact f64,
/// for vertices of levels relevant at this distance. Also reports the naive
/// approach (absolute ECEF in f32, camera subtracted in f32) for contrast.
fn precision_px(f: &Frame, cam: &Cam, exact: &[(i32, DVec3)]) -> (f64, f64, usize) {
    let vp32: Mat4 = cam.view_proj_rot.as_mat4();
    let off64 = f.anchor - cam.pos;
    let off32: Vec3 = off64.as_vec3();
    let anchor32: Vec3 = f.anchor.as_vec3();
    let cam32: Vec3 = cam.pos.as_vec3();
    let to_px = |c: DVec4| DVec3::new((c.x / c.w) * W as f64 * 0.5, (c.y / c.w) * H as f64 * 0.5, c.w);
    let (mut worst, mut worst_naive, mut n) = (0.0f64, 0.0f64, 0usize);
    for (k, p) in exact {
        let s = 10f64.powi(*k);
        if s < cam.dist * 1e-4 || s > cam.dist * 10.0 {
            continue;
        }
        let ref_c = cam.view_proj_rot * (*p + off64).extend(1.0);
        let r = to_px(ref_c);
        if r.z <= 0.0 || r.x.abs() > W as f64 || r.y.abs() > H as f64 {
            continue;
        }
        let gpu = vp32 * (p.as_vec3() + off32).extend(1.0);
        let naive = vp32 * ((anchor32 + p.as_vec3()) - cam32).extend(1.0);
        let g = to_px(gpu.as_dvec4());
        let nv = to_px(naive.as_dvec4());
        worst = worst.max(((g.x - r.x).powi(2) + (g.y - r.y).powi(2)).sqrt());
        if nv.z > 0.0 {
            worst_naive = worst_naive.max(((nv.x - r.x).powi(2) + (nv.y - r.y).powi(2)).sqrt());
        } else {
            worst_naive = f64::INFINITY;
        }
        n += 1;
    }
    (worst, worst_naive, n)
}

fn uniforms(cam: &Cam, anchor: DVec3, lines: bool) -> Uniforms {
    Uniforms {
        view_proj: cam.view_proj_rot.as_mat4().to_cols_array_2d(),
        offset: Vec4::from(((anchor - cam.pos).as_vec3(), 0.0)).to_array(),
        params: [if lines { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let video = args.iter().any(|a| a == "--video");
    let frames: usize = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1201);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s0");
    std::fs::create_dir_all(&out).unwrap();

    // ---- GPU setup -------------------------------------------------------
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
    .expect("no Vulkan adapter");
    let info = adapter.get_info();
    eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s0"),
        required_features: wgpu::Features::TIMESTAMP_QUERY,
        ..Default::default()
    }))
    .expect("device");
    let ts_period = queue.get_timestamp_period() as f64; // ns per tick

    let color_fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let depth_fmt = wgpu::TextureFormat::Depth32Float;
    let make_tex = |fmt, usage, label| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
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
    let color = make_tex(
        color_fmt,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        "color",
    );
    let depth = make_tex(depth_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT, "depth");
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());

    // ---- Geometry --------------------------------------------------------
    let frame = Frame::at(TARGET_LAT, TARGET_LON);
    let (ring_v, ring_i, exact) = build_rings(&frame);
    let (sph_v, sph_i) = build_sphere();
    eprintln!("rings: {} verts, sphere: {} verts", ring_v.len(), sph_v.len());
    use wgpu::util::DeviceExt;
    let buf = |data: &[u8], usage, label| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: data, usage })
    };
    let ring_vb = buf(bytemuck::cast_slice(&ring_v), wgpu::BufferUsages::VERTEX, "ring vb");
    let ring_ib = buf(bytemuck::cast_slice(&ring_i), wgpu::BufferUsages::INDEX, "ring ib");
    let sph_vb = buf(bytemuck::cast_slice(&sph_v), wgpu::BufferUsages::VERTEX, "sphere vb");
    let sph_ib = buf(bytemuck::cast_slice(&sph_i), wgpu::BufferUsages::INDEX, "sphere ib");
    let ub_usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
    let zero = Uniforms { view_proj: [[0.0; 4]; 4], offset: [0.0; 4], params: [0.0; 4] };
    let ring_ub = buf(bytemuck::bytes_of(&zero), ub_usage, "ring ub");
    let sph_ub = buf(bytemuck::bytes_of(&zero), ub_usage, "sphere ub");

    // ---- Pipeline --------------------------------------------------------
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("s0 shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind = |b: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
        })
    };
    let (ring_bg, sph_bg) = (bind(&ring_ub), bind(&sph_ub));
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&bgl)],
        ..Default::default()
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("s0"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
            })],
        },
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_fmt,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater), // reversed-Z
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(color_fmt.into())],
        }),
        multiview_mask: None,
        cache: None,
    });

    // ---- Timing + readback resources -------------------------------------
    let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("ts"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ts resolve"),
        size: 16,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ts read"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let row_bytes = W * 4; // 7680, already a multiple of 256
    let px_read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pixels"),
        size: (row_bytes * H) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut ffmpeg = video.then(|| {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
            .arg(format!("{W}x{H}"))
            .args(["-r", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"])
            .arg(out.join("dive.mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    });

    let decade_step = (frames - 1) / 12; // frames per factor of 10 in distance
    let mut jsonl = std::fs::File::create(out.join("frames.jsonl")).unwrap();
    let mut gpu_ms = Vec::with_capacity(frames);
    let mut cpu_ms = Vec::with_capacity(frames);
    let mut decades = Vec::new();
    let warmup = 30;

    for fi in 0..(frames + warmup) {
        let measured = fi >= warmup;
        let i = fi.saturating_sub(warmup);
        let t = if measured { i as f64 / (frames - 1) as f64 } else { 0.0 };
        let cam = camera(&frame, t);
        let t0 = Instant::now();
        queue.write_buffer(&ring_ub, 0, bytemuck::bytes_of(&uniforms(&cam, frame.anchor, true)));
        queue.write_buffer(&sph_ub, 0, bytemuck::bytes_of(&uniforms(&cam, DVec3::ZERO, false)));

        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.004, g: 0.004, b: 0.012, a: 1.0 }),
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
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &sph_bg, &[]);
            pass.set_vertex_buffer(0, sph_vb.slice(..));
            pass.set_index_buffer(sph_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..sph_i.len() as u32, 0, 0..1);
            pass.set_bind_group(0, &ring_bg, &[]);
            pass.set_vertex_buffer(0, ring_vb.slice(..));
            pass.set_index_buffer(ring_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..ring_i.len() as u32, 0, 0..1);
        }
        enc.resolve_query_set(&qs, 0..2, &ts_resolve, 0);
        enc.copy_buffer_to_buffer(&ts_resolve, 0, &ts_read, 0, 16);
        let is_decade = measured && i % decade_step == 0;
        let capture = measured && (video || is_decade);
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &color,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &px_read,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row_bytes), rows_per_image: None },
                },
                wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            );
        }
        queue.submit([enc.finish()]);

        // Synchronous readback each frame: simple, and fine for a spike, but it
        // serializes CPU and GPU. GPU time comes from timestamps, so it is
        // unaffected; CPU time here is NOT representative of a pipelined engine.
        ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let ticks: [u64; 2] = bytemuck::pod_read_unaligned(&ts_read.slice(..).get_mapped_range().unwrap()[..16]);
        ts_read.unmap();
        let g_ms = ticks[1].saturating_sub(ticks[0]) as f64 * ts_period / 1e6;
        let c_ms = t0.elapsed().as_secs_f64() * 1e3;

        if capture {
            let data = px_read.slice(..).get_mapped_range().unwrap().to_vec();
            px_read.unmap();
            if let Some(ff) = ffmpeg.as_mut() {
                ff.stdin.as_mut().unwrap().write_all(&data).unwrap();
            }
            if is_decade {
                let d_label = cam.dist.log10().round() as i32;
                let img = image::RgbaImage::from_raw(W, H, data).unwrap();
                let name = format!("decade_{:+03}.png", d_label);
                img.save(out.join(&name)).unwrap();
                let (err, err_naive, n) = precision_px(&frame, &cam, &exact);
                decades.push(serde_json::json!({
                    "frame": i, "dist_m": cam.dist, "height_m": cam.height,
                    "f32_anchor_err_px": err, "f32_naive_err_px": if err_naive.is_finite() { serde_json::json!(err_naive) } else { serde_json::json!("behind-camera") },
                    "samples": n, "png": name,
                }));
                eprintln!("dist 1e{d_label:+} m: anchor-relative err {err:.2e} px, naive f32 err {err_naive:.2e} px ({n} samples)");
            }
        }
        if measured {
            gpu_ms.push(g_ms);
            cpu_ms.push(c_ms);
            writeln!(jsonl, "{}", serde_json::json!({"frame": i, "dist_m": cam.dist, "gpu_ms": g_ms, "cpu_ms": c_ms})).unwrap();
        }
    }
    if let Some(mut ff) = ffmpeg {
        drop(ff.stdin.take());
        ff.wait().unwrap();
    }

    // ---- Summary + contact sheet ----------------------------------------
    let mut g = gpu_ms.clone();
    g.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let summary = serde_json::json!({
        "schema": "stw.spike.s0/1",
        "adapter": info.name, "driver": info.driver_info, "backend": format!("{:?}", info.backend),
        "resolution": [W, H], "frames": frames,
        "gpu_ms": {"p50": percentile(&g, 0.5), "p95": percentile(&g, 0.95), "p99": percentile(&g, 0.99), "max": g[g.len()-1]},
        "cpu_ms_mean_with_sync_readback": cpu_ms.iter().sum::<f64>() / cpu_ms.len() as f64,
        "decades": decades,
    });
    std::fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();

    let (tw, th, cols) = (480u32, 270u32, 4u32);
    let pngs: Vec<_> = summary["decades"].as_array().unwrap().iter().map(|d| d["png"].as_str().unwrap().to_string()).collect();
    let rows = (pngs.len() as u32).div_ceil(cols);
    let mut sheet = image::RgbaImage::new(tw * cols, th * rows);
    for (n, p) in pngs.iter().enumerate() {
        let img = image::open(out.join(p)).unwrap().resize_exact(tw, th, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut sheet, &img.to_rgba8(), ((n as u32 % cols) * tw) as i64, ((n as u32 / cols) * th) as i64);
    }
    sheet.save(out.join("contact_sheet.png")).unwrap();
    eprintln!("GPU ms p50 {:.3} p95 {:.3} p99 {:.3} max {:.3}", percentile(&g, 0.5), percentile(&g, 0.95), percentile(&g, 0.99), g[g.len()-1]);
    eprintln!("wrote {}", out.display());
}
