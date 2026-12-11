//! Spike S7: measure the consistency contract (children aggregate to their
//! parent) on the S1/S1b terrain, analytically on the CPU and as popping on the
//! GPU, then fix it (zero-mean ridged octaves, geomorphing). Throwaway code.
//!
//! Usage:
//!   s7-consistency contract [--nodes N] [--quick]
//!   s7-consistency zoom --variant s1|zm|morph|zm-morph [--quick] [--target-px P] [--save F,F,..] [--video]

mod contract;
mod terrain;

use glam::{DMat4, DVec3, DVec4};
use rustc_hash::FxHashMap as HashMap;
use std::io::Write;
use std::path::PathBuf;
use terrain::{FINEST_M, Gen, MAX_LEVEL, ROOT_M, slack};

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s7")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let flag = |name: &str| args.iter().any(|a| a == name);
    std::fs::create_dir_all(out_dir()).unwrap();
    let quick = flag("--quick");
    let t0 = std::time::Instant::now();
    let mu = terrain::measure_mu(if quick { 1_000_000 } else { 4_000_000 });
    eprintln!("mu (E|n|, ensemble) per ridged octave: {:?}  ({:.1} s)", &mu[2..8], t0.elapsed().as_secs_f64());
    match args.get(1).map(String::as_str) {
        Some("contract") => {
            let nodes: usize = arg("--nodes").and_then(|s| s.parse().ok()).unwrap_or(if quick { 500 } else { 10_000 });
            run_contract(mu, nodes, quick);
        }
        Some("zoom") => run_zoom(mu, &args),
        _ => eprintln!("usage: s7-consistency contract|zoom ..."),
    }
}

// ---------------------------------------------------------------- CPU contract

fn run_contract(mu: [f64; 8], nodes: usize, quick: bool) {
    let samples = if quick { 1_000_000 } else { 4_000_000 };
    // Octave statistics (reproduces procgen-core's replica measurement).
    let mut oct = Vec::new();
    for o in 2..=7u32 {
        let (m_ens, sd) = terrain::octave_abs_mean(o, samples, true);
        let (m_root, _) = terrain::octave_abs_mean(o, samples, false);
        let a = terrain::amp(o);
        eprintln!("octave {o}: amp {a:>6.1} m  E|n| ensemble {m_ens:.4} (sd {sd:.3})  root {m_root:.4}  S1 ridged mean {:.4} of amp = {:+.1} m",
            0.55 - m_root, a * (0.55 - m_root));
        oct.push(serde_json::json!({"octave": o, "amp_m": a, "abs_mean_ensemble": m_ens, "abs_sd": sd, "abs_mean_root": m_root,
            "s1_ridged_mean_root": 0.55 - m_root, "s1_ridged_mean_m": a * (0.55 - m_root), "zm_ridged_mean_root": m_ens - m_root}));
    }
    let mut res = serde_json::json!({"schema": "stw.spike.s7.contract/1", "nodes_per_level": nodes, "samples_per_node": 64 * 64,
        "target_px": 4.0, "mu": &mu[2..8], "octaves": oct});
    for (name, zm) in [("s1", false), ("zm", true)] {
        let g = Gen::new(zm, mu);
        eprintln!("== variant {name} (offset {:.2} m)", g.offset);
        eprintln!("lvl  nodes   dh mean m  (sd)      dh px@split  dn agg deg  dn node p95  drough mean  dslope mean  dalb mean   dY mean  dY p95");
        let mut levels = Vec::new();
        for level in 0..MAX_LEVEL {
            let t = std::time::Instant::now();
            let r = contract::measure_level(&g, level, nodes, 4.0);
            let f = |k: &str, s: &str| r[k][s].as_f64().unwrap();
            eprintln!("{level:>3} {:>6} {:>10.3} ({:>8.3}) {:>10.4} {:>10.4} {:>10.4} {:>12.5} {:>12.5} {:>10.5} {:>8.3} {:>7.3}  {:.1}s",
                r["nodes"], f("dh_m", "mean"), f("dh_m", "sd"), f("dh_px_at_split", "mean"), r["dnormal_deg_aggregate"].as_f64().unwrap(),
                f("dnormal_deg_per_node", "p95_abs"), f("drough", "mean"), f("dslope_rms", "mean"), f("dalbedo", "mean"), f("dluma_8bit", "mean"),
                f("dluma_8bit", "p95_abs"), t.elapsed().as_secs_f64());
            levels.push(r);
        }
        res[name] = serde_json::json!({"offset_m": g.offset, "levels": levels});
    }
    let p = out_dir().join(if quick { "contract-quick.json" } else { "contract.json" });
    std::fs::write(&p, serde_json::to_string_pretty(&res).unwrap()).unwrap();
    eprintln!("wrote {}", p.display());
}

// ---------------------------------------------------------------- GPU zoom

const FOV_Y: f64 = 60.0 * std::f64::consts::PI / 180.0;
const VERTS: u32 = 81;
const POOL_SLOTS: u32 = 262_144;
const MAX_INST: u64 = 262_144;
const MORPH_K: f32 = 1.6;

type Key = (u32, u32, u32); // level, ix, iy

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

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GenU {
    mu_lo: [f32; 4],
    mu_hi: [f32; 4],
    offset: f32,
    zero_mean: u32,
    _p: [u32; 2],
}

struct Cam {
    pos: DVec3,
    vp: DMat4,
    planes: [DVec4; 5],
}

fn node_geom(k: Key) -> (f64, f64, f64) {
    let (l, ix, iy) = k;
    let cell = ROOT_M / 8.0 / (1u64 << l) as f64;
    let half = cell * 4.0;
    ((ix as f64 * 8.0 + 4.0) * cell, (iy as f64 * 8.0 + 4.0) * cell, half)
}

fn node_center_z(g: &Gen, k: Key, cache: &mut HashMap<Key, f64>) -> f64 {
    *cache.entry(k).or_insert_with(|| {
        let (l, ix, iy) = k;
        let shift = MAX_LEVEL - l;
        g.height((ix * 8 + 4) << shift, (iy * 8 + 4) << shift, l)
    })
}

/// S1's selection, unchanged: split while the cell projected at the node's
/// nearest bound exceeds the target.
fn select(g: &Gen, cam: &Cam, h: u32, target_px: f64, zc: &mut HashMap<Key, f64>, out: &mut Vec<Key>) {
    let k_proj = (h as f64 * 0.5) / (FOV_Y * 0.5).tan();
    let mut stack = vec![(0u32, 0u32, 0u32)];
    while let Some(k) = stack.pop() {
        let (cx, cy, half) = node_geom(k);
        let cz = node_center_z(g, k, zc);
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

/// Camera paths, identical for every variant. "dive": 160 km to 120 m distance
/// toward a fixed point, tilting from 75 to 20 degrees down (levels 5 to 17 split).
/// "orbit": 5,000 km to 100 km toward the root centre, 80 to 60 degrees down
/// (levels 0 to 5 split; this is where S1's ridged bias lives).
/// Returns (position, pitch, altitude above ground, distance to the look point).
fn zoom_path(frames: usize, which: &str) -> Vec<(DVec3, f64, f64, f64)> {
    let g = Gen::new(false, [0.0; 8]);
    let (lx, ly, d0, d1, p0, p1): (f64, f64, f64, f64, f64, f64) = match which {
        "orbit" => (65_536.0, 65_536.0, 5.0e6, 1.0e5, -80.0, -60.0),
        _ => (70_000.0, 62_000.0, 160_000.0, 120.0, -75.0, -20.0),
    };
    let look = DVec3::new(lx, ly, g.ground(lx, ly));
    (0..frames)
        .map(|i| {
            let t = i as f64 / (frames - 1) as f64;
            let d = d0 * (d1 / d0).powf(t);
            let pitch = (p0 + (p1 - p0) * t).to_radians();
            let fwd = DVec3::new(pitch.cos(), 0.0, pitch.sin());
            let mut pos = look - fwd * d;
            let gz = g.ground(pos.x, pos.y);
            pos.z = pos.z.max(gz + 10.0);
            (pos, pitch, pos.z - gz, d)
        })
        .collect()
}

fn make_cam(pos: DVec3, pitch: f64, alt: f64, w: u32, h: u32) -> Cam {
    let fwd = DVec3::new(pitch.cos(), 0.0, pitch.sin());
    let view = DMat4::look_to_rh(DVec3::ZERO, fwd, DVec3::Z);
    let near = (alt * 0.05).clamp(1e-4, 50.0);
    let proj = DMat4::perspective_infinite_reverse_rh(FOV_Y, w as f64 / h as f64, near);
    let vp = proj * view;
    let r = |i: usize| vp.row(i);
    let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2)].map(|p| p / p.truncate().length());
    Cam { pos, vp, planes }
}

/// One render's readback: sRGB colour, aux (rel.xyz, height factor), level+1 (0 = sky).
struct Img {
    rgba: Vec<u8>,
    aux: Vec<[f32; 4]>,
    lvl: Vec<u32>,
}

fn att(v: &wgpu::TextureView, c: wgpu::Color) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment { view: v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(c), store: wgpu::StoreOp::Store } })
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

/// Image difference statistics between two renders (8-bit sRGB luma Y').
struct Diff {
    mad: f64,         // mean |dY'| over all pixels
    mad_terrain: f64, // mean |dY'| over pixels that are terrain in either image
    frac2: f64,       // fraction of all pixels with |dY'| > 2
    p99: f64,         // p99 of |dY'| over all pixels
    p999: f64,        // p99.9 of |dY'| over all pixels
    max: f64,         // max |dY'|
    changed: usize,   // pixels whose drawn level differs
}

fn diff(a: &Img, b: &Img) -> Diff {
    let n = a.lvl.len();
    let mut hist = [0u32; 256];
    let (mut s, mut c2, mut ch, mut nt) = (0.0f64, 0usize, 0usize, 0usize);
    for i in 0..n {
        let d = (luma(&a.rgba[i * 4..]) - luma(&b.rgba[i * 4..])).abs();
        s += d as f64;
        c2 += (d > 2.0) as usize;
        hist[(d.round() as usize).min(255)] += 1;
        ch += (a.lvl[i] != b.lvl[i]) as usize;
        nt += (a.lvl[i] != 0 || b.lvl[i] != 0) as usize;
    }
    let pq = |q: f64| {
        let mut acc = 0u64;
        for (v, &c) in hist.iter().enumerate() {
            acc += c as u64;
            if acc as f64 >= q * n as f64 {
                return v as f64;
            }
        }
        255.0
    };
    let max = hist.iter().rposition(|&c| c > 0).unwrap_or(0) as f64;
    Diff { mad: s / n as f64, mad_terrain: s / nt.max(1) as f64, frac2: c2 as f64 / n as f64, p99: pq(0.99), p999: pq(0.999), max, changed: ch }
}

fn run_zoom(mu: [f64; 8], args: &[String]) {
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let quick = flag("--quick");
    let variant = arg("--variant").unwrap_or_else(|| "s1".into());
    let (zm, morph) = match variant.as_str() {
        "s1" => (false, false),
        "zm" => (true, false),
        "morph" => (false, true),
        "zm-morph" => (true, true),
        v => panic!("unknown variant {v}"),
    };
    let target_px: f64 = arg("--target-px").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let (w, h, frames) = if quick { (960u32, 540u32, 160usize) } else { (1920, 1080, 480) };
    let frames = if arg("--path").as_deref() == Some("orbit") { frames / 2 } else { frames };
    let frames: usize = arg("--frames").and_then(|s| s.parse().ok()).unwrap_or(frames);
    let save: Vec<usize> = arg("--save").map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let video = flag("--video");
    let which = arg("--path").unwrap_or_else(|| "dive".into());
    let tag = format!("{}-{}{}-px{}", which, variant, if quick { "-quick" } else { "" }, target_px);
    let out = out_dir().join(&tag);
    std::fs::create_dir_all(&out).unwrap();
    let g = Gen::new(zm, mu);
    let k_proj = (h as f64 * 0.5) / (FOV_Y * 0.5).tan();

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
        label: Some("s7"),
        required_features: wgpu::Features::empty(),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();

    use wgpu::util::DeviceExt;
    let storage = |size: u64, extra, label| {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::STORAGE | extra, mapped_at_creation: false })
    };
    let pool = storage(POOL_SLOTS as u64 * VERTS as u64 * 32, wgpu::BufferUsages::empty(), "pool");
    let jobs_buf = storage(65_535 * 32, wgpu::BufferUsages::COPY_DST, "jobs");
    let inst_bufs = ["inst-a", "inst-b", "inst-ref"].map(|l| storage(MAX_INST * 32, wgpu::BufferUsages::COPY_DST, l));
    let frame_ub = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("frame"),
        size: std::mem::size_of::<FrameU>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let m = |o: usize| mu[o] as f32;
    let gen_u = GenU { mu_lo: [0.0, 0.0, m(2), m(3)], mu_hi: [m(4), m(5), m(6), m(7)], offset: g.offset as f32, zero_mean: zm as u32, _p: [0; 2] };
    let gen_ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("gen"),
        contents: bytemuck::bytes_of(&gen_u),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let mut indices = Vec::<u32>::new();
    for j in 0..8 {
        for i in 0..8 {
            let a = j * 9 + i;
            indices.extend_from_slice(&[a, a + 1, a + 10, a, a + 10, a + 9]);
        }
    }
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ib"), contents: bytemuck::cast_slice(&indices), usage: wgpu::BufferUsages::INDEX });
    let gen_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("generate"), source: wgpu::ShaderSource::Wgsl(include_str!("generate.wgsl").into()) });
    let ren_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("render"), source: wgpu::ShaderSource::Wgsl(include_str!("render.wgsl").into()) });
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
            wgpu::BindGroupEntry { binding: 2, resource: gen_ub.as_entire_binding() },
        ],
    });
    let color_fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let aux_fmt = wgpu::TextureFormat::Rgba32Float;
    let lvl_fmt = wgpu::TextureFormat::R32Uint;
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
            targets: &[Some(color_fmt.into()), Some(aux_fmt.into()), Some(lvl_fmt.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let ren_bgs: Vec<wgpu::BindGroup> = inst_bufs
        .iter()
        .map(|ib| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &ren_pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: frame_ub.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: pool.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: ib.as_entire_binding() },
                ],
            })
        })
        .collect();
    let tex = |fmt, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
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
    let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let color = tex(color_fmt, rt);
    let aux = tex(aux_fmt, rt);
    let lvl = tex(lvl_fmt, rt);
    let depth = tex(depth_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let views = [color.create_view(&Default::default()), aux.create_view(&Default::default()), lvl.create_view(&Default::default())];
    let depth_view = depth.create_view(&Default::default());
    let read_buf = |bpp: u32| {
        device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (w * bpp * h) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    };
    let (rd_c, rd_a, rd_l) = (read_buf(4), read_buf(16), read_buf(4));

    let mut ffmpeg = video.then(|| {
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}")])
            .args(["-r", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"])
            .arg(out.join("zoom.mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    });

    // Render one selection (instance list `which`) from the current frame uniforms and read it back.
    let render = |which: usize, n_inst: u32| -> Img {
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("render"),
                color_attachments: &[
                    att(&views[0], wgpu::Color { r: 0.55, g: 0.68, b: 0.85, a: 1.0 }),
                    att(&views[1], wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: -1.0 }),
                    att(&views[2], wgpu::Color::TRANSPARENT),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&ren_pipe);
            rp.set_bind_group(0, &ren_bgs[which], &[]);
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..indices.len() as u32, 0, 0..n_inst);
        }
        for (t, b, bpp) in [(&color, &rd_c, 4), (&aux, &rd_a, 16), (&lvl, &rd_l, 4)] {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: None } },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        queue.submit([enc.finish()]);
        for b in [&rd_c, &rd_a, &rd_l] {
            b.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let rgba = rd_c.slice(..).get_mapped_range().unwrap().to_vec();
        let auxv = bytemuck::cast_slice::<u8, [f32; 4]>(&rd_a.slice(..).get_mapped_range().unwrap()).to_vec();
        let lv = bytemuck::cast_slice::<u8, u32>(&rd_l.slice(..).get_mapped_range().unwrap()).to_vec();
        for b in [&rd_c, &rd_a, &rd_l] {
            b.unmap();
        }
        Img { rgba, aux: auxv, lvl: lv }
    };

    let path = zoom_path(frames, &which);
    struct Res {
        slot: u32,
        anchor_z: f64,
        last_used: usize,
    }
    let mut resident: HashMap<Key, Res> = HashMap::default();
    let mut free: Vec<u32> = (0..POOL_SLOTS).rev().collect();
    let mut zc: HashMap<Key, f64> = HashMap::default();
    let mut log = std::fs::File::create(out.join("frames.jsonl")).unwrap();
    let sun = glam::Vec3::new(0.5, -0.3, 0.6).normalize();
    let mut prev_sel: Vec<Key> = Vec::new();
    let mut prev_img: Option<Img> = None;
    // Per level l (index = level of the new node), accumulated over frames: pixels that went
    // from level l-1 (A) to level l (B): count, sum dY', sum |dY'|, sum pop px.
    let mut per_level = vec![[0.0f64; 4]; 21];
    let mut lod_level = vec![[0.0f64; 3]; 21];
    let mut rows = Vec::new();

    for (fi, &(pos, pitch, alt, dist)) in path.iter().enumerate() {
        let cam = make_cam(pos, pitch, alt, w, h);
        let mut sel = Vec::new();
        if zc.len() > 2_000_000 {
            zc.clear();
        }
        select(&g, &cam, h, target_px, &mut zc, &mut sel);
        // Reference: the same view one level finer everywhere (target / 2), for the
        // screen-space form of the contract (children vs parent, block-averaged).
        let mut sref = Vec::new();
        select(&g, &cam, h, target_px / 2.0, &mut zc, &mut sref);
        if prev_sel.is_empty() {
            prev_sel = sel.clone();
        }
        // Residency for both selections (this frame renders both).
        let mut jobs = Vec::new();
        for &k in sel.iter().chain(prev_sel.iter()).chain(sref.iter()) {
            if let Some(r) = resident.get_mut(&k) {
                r.last_used = fi;
                continue;
            }
            if free.is_empty() {
                let mut old: Vec<(usize, Key)> = resident.iter().filter(|(_, r)| r.last_used < fi).map(|(k, r)| (r.last_used, *k)).collect();
                old.sort_unstable();
                for (_, ok) in old.iter().take((POOL_SLOTS / 8) as usize) {
                    free.push(resident.remove(ok).unwrap().slot);
                }
            }
            assert!(!free.is_empty(), "pool overflow");
            let slot = free.pop().unwrap();
            let az = node_center_z(&g, k, &mut zc);
            resident.insert(k, Res { slot, anchor_z: az, last_used: fi });
            jobs.push(Job { level: k.0, ix: k.1, iy: k.2, slot, anchor_z: az as f32, _p: [0.0; 3] });
        }
        for chunk in jobs.chunks(65_535) {
            queue.write_buffer(&jobs_buf, 0, bytemuck::cast_slice(chunk));
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut cp = enc.begin_compute_pass(&Default::default());
                cp.set_pipeline(&gen_pipe);
                cp.set_bind_group(0, &gen_bg, &[]);
                cp.dispatch_workgroups(chunk.len() as u32, 1, 1);
            }
            queue.submit([enc.finish()]);
        }
        let insts = |s: &[Key]| -> Vec<Inst> {
            s.iter()
                .map(|&k| {
                    let r = &resident[&k];
                    let (cx, cy, half) = node_geom(k);
                    let off = (DVec3::new(cx, cy, r.anchor_z) - cam.pos).as_vec3();
                    Inst { offset: [off.x, off.y, off.z, 0.0], info: [r.anchor_z as f32, f32::from_bits(r.slot), (half / 4.0) as f32, k.0 as f32] }
                })
                .collect()
        };
        let (ia, ib_) = (insts(&prev_sel), insts(&sel));
        assert!((ia.len() as u64) < MAX_INST && (ib_.len() as u64) < MAX_INST);
        queue.write_buffer(&inst_bufs[0], 0, bytemuck::cast_slice(&ia));
        queue.write_buffer(&inst_bufs[1], 0, bytemuck::cast_slice(&ib_));
        let fog = 1.0 / (40_000.0 + 3.0 * alt) as f32;
        queue.write_buffer(&frame_ub, 0, bytemuck::bytes_of(&FrameU {
            view_proj: cam.vp.as_mat4().to_cols_array_2d(),
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [fog, k_proj as f32, target_px as f32, if morph { MORPH_K } else { 0.0 }],
        }));
        let a = render(0, ia.len() as u32); // this camera, last frame's selection
        let b = render(1, ib_.len() as u32); // this camera, this frame's selection (the real frame)
        let ir = insts(&sref);
        assert!((ir.len() as u64) < MAX_INST);
        queue.write_buffer(&inst_bufs[2], 0, bytemuck::cast_slice(&ir));
        queue.write_buffer(&frame_ub, 0, bytemuck::bytes_of(&FrameU {
            view_proj: cam.vp.as_mat4().to_cols_array_2d(),
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [fog, k_proj as f32, (target_px / 2.0) as f32, if morph { MORPH_K } else { 0.0 }],
        }));
        let r = render(2, ir.len() as u32);
        // Block-averaged luma, reference minus frame, over 16 x 16 blocks that are all terrain.
        let (mut lod_s, mut lod_a, mut lod_n) = (0.0f64, 0.0f64, 0usize);
        for by in 0..(h / 16) as usize {
            'blk: for bx in 0..(w / 16) as usize {
                let (mut sb, mut sr) = (0.0f64, 0.0f64);
                for y in by * 16..by * 16 + 16 {
                    for x in bx * 16..bx * 16 + 16 {
                        let i = y * w as usize + x;
                        if b.lvl[i] == 0 || r.lvl[i] == 0 {
                            continue 'blk;
                        }
                        sb += luma(&b.rgba[i * 4..]) as f64;
                        sr += luma(&r.rgba[i * 4..]) as f64;
                    }
                }
                let d = (sr - sb) / 256.0;
                let lc = b.lvl[(by * 16 + 8) * w as usize + bx * 16 + 8] as usize - 1;
                let e = &mut lod_level[lc];
                e[0] += 1.0;
                e[1] += d;
                e[2] += d.abs();
                lod_s += d;
                lod_a += d.abs();
                lod_n += 1;
            }
        }

        let pop = diff(&a, &b);
        let mot = prev_img.as_ref().map(|p| diff(p, &a));
        // Screen-space pop: depth change along the ray -> vertical shift -> pixels.
        let mut px: Vec<f32> = Vec::with_capacity(pop.changed);
        let (mut terrain_px, mut cover) = (0usize, 0usize);
        for i in 0..a.lvl.len() {
            let (la, lb) = (a.lvl[i], b.lvl[i]);
            if la == 0 && lb == 0 {
                continue;
            }
            if la == 0 || lb == 0 {
                cover += 1;
                continue;
            }
            terrain_px += 1;
            if la == lb {
                continue;
            }
            let (pa, pb) = (a.aux[i], b.aux[i]);
            let ra = DVec3::new(pa[0] as f64, pa[1] as f64, pa[2] as f64);
            let rb = DVec3::new(pb[0] as f64, pb[1] as f64, pb[2] as f64);
            let (da, db) = (ra.length(), rb.length());
            let dh = (db - da) * 0.5 * (pa[3] + pb[3]) as f64;
            let rz = ra.z / da;
            let p = (dh.abs() * (1.0 - rz * rz).sqrt() * k_proj / da).min(100.0) as f32;
            px.push(p);
            let dy = luma(&b.rgba[i * 4..]) - luma(&a.rgba[i * 4..]);
            if lb == la + 1 {
                let e = &mut per_level[(lb - 1) as usize];
                e[0] += 1.0;
                e[1] += dy as f64;
                e[2] += dy.abs() as f64;
                e[3] += p as f64;
            }
        }
        px.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let pct_of = |v: &[f32], n: usize, q: f64| -> f64 {
            // percentile over n pixels where the missing (n - v.len()) pixels have zero pop
            let zeros = n.saturating_sub(v.len());
            let idx = ((n as f64 - 1.0) * q).round() as usize;
            if idx < zeros { 0.0 } else { v[(idx - zeros).min(v.len().saturating_sub(1))] as f64 }
        };
        let row = serde_json::json!({
            "frame": fi, "alt_m": alt, "dist_m": dist,
            "nodes": sel.len(), "new": jobs.len(),
            "split_or_merge": sel.iter().filter(|k| !prev_sel.contains(k)).count(),
            "pop_mad": pop.mad, "pop_mad_terrain": pop.mad_terrain, "pop_frac2": pop.frac2, "pop_p99": pop.p99, "pop_p999": pop.p999, "pop_max": pop.max, "pop_changed_px": pop.changed, "pop_cover_px": cover,
            "pop_px_p99": pct_of(&px, terrain_px, 0.99), "pop_px_p999": pct_of(&px, terrain_px, 0.999),
            "pop_px_max": px.last().copied().unwrap_or(0.0), "pop_px_mean_changed": if px.is_empty() { 0.0 } else { px.iter().map(|&x| x as f64).sum::<f64>() / px.len() as f64 },
            "motion_mad": mot.as_ref().map(|d| d.mad), "motion_mad_terrain": mot.as_ref().map(|d| d.mad_terrain), "motion_p999": mot.as_ref().map(|d| d.p999), "motion_frac2": mot.as_ref().map(|d| d.frac2), "motion_p99": mot.as_ref().map(|d| d.p99),
            "terrain_px": terrain_px,
            "lod_blocks": lod_n, "lod_dY_signed": lod_s / lod_n.max(1) as f64, "lod_dY_abs": lod_a / lod_n.max(1) as f64,
        });
        writeln!(log, "{row}").unwrap();
        if fi % 40 == 0 {
            eprintln!("f{fi:04} d {dist:>9.0} alt {alt:>9.1} nodes {:>6} changed {:>7} pop mad {:.4} p99 {} | motion mad {:.3} | pop px p99 {:.3} max {:.2}",
                sel.len(), pop.changed, pop.mad, pop.p99, mot.as_ref().map_or(0.0, |d| d.mad), row["pop_px_p99"].as_f64().unwrap(), row["pop_px_max"].as_f64().unwrap());
        }
        if save.contains(&fi) {
            for (nm, im) in [("a", &a), ("b", &b)] {
                image::RgbaImage::from_raw(w, h, im.rgba.clone()).unwrap().save(out.join(format!("f{fi:04}-{nm}.png"))).unwrap();
            }
            if let Some(p) = prev_img.as_ref() {
                image::RgbaImage::from_raw(w, h, p.rgba.clone()).unwrap().save(out.join(format!("f{fi:04}-prev.png"))).unwrap();
            }
            let lv: Vec<u8> = b.lvl.iter().map(|&l| (l * 12).min(255) as u8).collect();
            image::GrayImage::from_raw(w, h, lv).unwrap().save(out.join(format!("f{fi:04}-level.png"))).unwrap();
        }
        if let Some(ff) = ffmpeg.as_mut() {
            ff.stdin.as_mut().unwrap().write_all(&b.rgba).unwrap();
        }
        rows.push(row);
        prev_img = Some(b);
        prev_sel = sel;
    }
    if let Some(mut ff) = ffmpeg {
        drop(ff.stdin.take());
        ff.wait().unwrap();
    }

    let col = |k: &str| -> Vec<f64> { rows.iter().filter_map(|r| r[k].as_f64()).collect() };
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let pmax = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max);
    let (pm, mm) = (col("pop_mad"), col("motion_mad"));
    let (pmt, mmt) = (col("pop_mad_terrain"), col("motion_mad_terrain"));
    let pctl = |mut v: Vec<f64>, q: f64| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if v.is_empty() { 0.0 } else { v[((v.len() as f64 - 1.0) * q).round() as usize] }
    };
    let lv: Vec<serde_json::Value> = per_level
        .iter()
        .enumerate()
        .filter(|(_, e)| e[0] > 0.0)
        .map(|(l, e)| serde_json::json!({"level": l, "px": e[0], "dY_mean": e[1] / e[0], "dY_abs_mean": e[2] / e[0], "pop_px_mean": e[3] / e[0]}))
        .collect();
    let summary = serde_json::json!({
        "schema": "stw.spike.s7.zoom/1", "variant": variant, "resolution": [w, h], "frames": frames, "target_px": target_px, "morph_k": if morph { MORPH_K } else { 0.0 },
        "pop_mad_mean": mean(&pm), "pop_mad_max": pmax(&pm), "motion_mad_mean": mean(&mm), "pop_over_motion": mean(&pm) / mean(&mm),
        "pop_mad_terrain_mean": mean(&pmt), "pop_mad_terrain_max": pmax(&pmt), "motion_mad_terrain_mean": mean(&mmt), "pop_over_motion_terrain": mean(&pmt) / mean(&mmt),
        "pop_frac2_p99_frames": pctl(col("pop_frac2"), 0.99), "pop_p999_max": pmax(&col("pop_p999")), "pop_max_max": pmax(&col("pop_max")),
        "pop_p999_p99_frames": pctl(col("pop_p999"), 0.99), "motion_p999_mean": mean(&col("motion_p999")),
        "pop_frac2_mean": mean(&col("pop_frac2")), "motion_frac2_mean": mean(&col("motion_frac2")),
        "pop_p99_max": pmax(&col("pop_p99")), "pop_px_p99_max": pmax(&col("pop_px_p99")), "pop_px_p999_max": pmax(&col("pop_px_p999")), "pop_px_max": pmax(&col("pop_px_max")),
        "pop_px_p99_mean": mean(&col("pop_px_p99")),
        "per_level_splits": lv,
        "lod_dY_signed_mean": mean(&col("lod_dY_signed")), "lod_dY_abs_mean": mean(&col("lod_dY_abs")),
        "per_level_lod": lod_level.iter().enumerate().filter(|(_, e)| e[0] > 0.0)
            .map(|(l, e)| serde_json::json!({"level": l, "blocks": e[0], "dY_signed": e[1] / e[0], "dY_abs": e[2] / e[0]})).collect::<Vec<_>>(),
    });
    std::fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
    eprintln!("{}", serde_json::to_string_pretty(&summary).unwrap());
    eprintln!("wrote {} ({:.1} m final altitude, k_proj {:.1}, cell {:.4} m at finest)", out.display(), path.last().unwrap().2, k_proj, FINEST_M);
}
