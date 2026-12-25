//! Loose rock alone (ADR 0112): the real terrain and `terrain_micro.talus`, without the rest of
//! the engine and without its frame noise, so two builds can be compared bit by bit.
//!
//! `talus-bench NAME:LAT,LON,HEADING,PITCH:EYE:FOV [--out DIR] [--count] [--walk STEP_M,FRAMES] [--live]`
//! settles the pose, prints pass times (p50) and `set_frame` times, writes the raw targets and
//! the sun map to DIR, counts what the placed blocks do on screen, then walks forward.
//! `talus-bench --diff A B` compares two such folders. Not the live engine: label images so.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use glam::{DVec3, DVec4, UVec2};
use rayon::prelude::*;
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, ResourceId, TimingMode};
use stw_terrain::gpu::{Budget, COLOR_FORMAT, Look, NORMAL_FORMAT, TerrainGpu};
use stw_terrain::{SelectParams, Terrain};
use stw_terrain_micro::block_shape::mesh;
use stw_terrain_micro::talus::{Block, class_size};
use stw_terrain_micro::{TALUS_SUN, TalusFrameInput, TalusGpu};

const W: u32 = 1920;
const H: u32 = 1080;
const TARGETS: [(&str, ResourceId, u32, u32); 4] = [
    ("color", stw_terrain::gpu::COLOR, W, H),
    ("normal", stw_terrain::gpu::NORMAL, W, H),
    ("depth", stw_terrain::gpu::DEPTH, W, H),
    ("sun", TALUS_SUN, 2048, 2048),
];

fn read(gpu: &GpuContext, g: &FrameGraph, (_, id, w, h): (&str, ResourceId, u32, u32)) -> Vec<u32> {
    let size = w as u64 * h as u64 * 4;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        g.resources().texture(id).as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| ());
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    bytemuck::cast_slice(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec()
}

fn diff(a: &str, b: &str) {
    for (n, _, w, h) in TARGETS {
        let r = |d: &str| std::fs::read(format!("{d}/{n}.raw")).unwrap_or_else(|e| panic!("{d}/{n}.raw: {e}"));
        let (x, y) = (r(a), r(b));
        let (x, y): (&[u32], &[u32]) = (bytemuck::cast_slice(&x), bytemuck::cast_slice(&y));
        let part = |v: u32, k: u32| match n {
            "depth" | "sun" => if k == 0 { f32::from_bits(v) as f64 } else { 0.0 },
            "normal" => (v >> (10 * k) & if k == 3 { 3 } else { 1023 }) as f64,
            _ => (v >> (8 * k) & 255) as f64,
        };
        let (mut px, mut most, mut sum) = (0, 0.0f64, 0.0);
        for (p, q) in x.iter().zip(y).filter(|(p, q)| p != q) {
            px += 1;
            let d = (0..4).map(|k| (part(*p, k) - part(*q, k)).abs()).fold(0.0, f64::max);
            most = most.max(d);
            sum += d;
        }
        println!("{n}: {px} of {} pixels differ, largest {most:.6}, mean over all {:.8}", w * h, sum / (w * h) as f64);
    }
}

/// What becomes of the placed blocks on screen: a software item buffer over the terrain's depth.
fn count(talus: &TalusGpu, ground: &[u32], cam: &CameraState, px_angle: f64) {
    let vp = view_proj_rte_f64(cam);
    let m = vp.transpose();
    let planes = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis].map(|p| p / p.truncate().length());
    let meshes: Vec<Vec<Vec<DVec3>>> = (0..stw_terrain_micro::block_shape::ARCHETYPES)
        .map(|k| (0..4).map(|l| mesh(k, l).iter().map(|v| DVec3::new(v.p[0] as f64, v.p[1] as f64, v.p[2] as f64)).collect()).collect())
        .collect();
    let mut placed = 0usize;
    let (mut small, mut off) = (0usize, 0usize);
    let mut on: Vec<(Block, f64, usize)> = Vec::new();
    for key in talus.resident() {
        for b in talus.field().tile(key).iter() {
            placed += 1;
            let rel = b.centre - cam.pos;
            let px = 2.0 * b.half.y / (rel.length() * px_angle);
            let gone = if 2.0 * b.half.y >= 0.57 { 1.3 } else { 2.5 };
            if planes.iter().any(|p| p.truncate().dot(rel) + p.w < -1.5 * b.half.length()) {
                off += 1;
            } else if px <= gone {
                small += 1;
            } else {
                let t = (px / gone - 1.0).min(1.0);
                let big = 1.4 * class_size(key.0) / (rel.length() * px_angle);
                on.push((*b, t * t * (3.0 - 2.0 * t), if big > 240.0 { 0 } else if big > 45.0 { 1 } else if big > 14.0 { 2 } else { 3 }));
            }
        }
    }
    let pass = |ground: Option<&[u32]>| -> (Vec<u32>, u64, u64) {
        let z: Vec<AtomicU64> = (0..(W * H) as usize).map(|k| AtomicU64::new(ground.map_or(0, |g| (g[k] as u64) << 32))).collect();
        let (frags, tris) = on
            .par_iter()
            .enumerate()
            .map(|(id, (b, s, lod))| {
                let (mut frags, mut tris) = (0u64, 0u64);
                for t in meshes[b.kind as usize][*lod].chunks_exact(3) {
                    let c: [DVec4; 3] = [0, 1, 2].map(|k| vp * (b.centre - cam.pos + b.axes * (t[k] * b.half * *s)).extend(1.0));
                    if t[0] == t[1] || c.iter().any(|c| c.w <= 0.0) {
                        continue;
                    }
                    tris += 1;
                    let p = c.map(|c| ((0.5 + 0.5 * c.x / c.w) * W as f64, (0.5 - 0.5 * c.y / c.w) * H as f64, c.z / c.w));
                    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                    if area >= 0.0 {
                        continue; // faces away
                    }
                    let lo = |f: fn(&(f64, f64, f64)) -> f64| (p.iter().map(f).fold(f64::MAX, f64::min) - 0.5).ceil().max(0.0) as i64;
                    let hi = |f: fn(&(f64, f64, f64)) -> f64, n: u32| (p.iter().map(f).fold(f64::MIN, f64::max) - 0.5).floor().min(n as f64 - 1.0) as i64;
                    for y in lo(|q| q.1)..=hi(|q| q.1, H) {
                        for x in lo(|q| q.0)..=hi(|q| q.0, W) {
                            let (u, v) = (x as f64 + 0.5, y as f64 + 0.5);
                            let e = |a: usize, b: usize| ((p[b].0 - p[a].0) * (v - p[a].1) - (u - p[a].0) * (p[b].1 - p[a].1)) / area;
                            let (w2, w0, w1) = (e(0, 1), e(1, 2), e(2, 0));
                            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                                frags += 1;
                                let d = (w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2) as f32;
                                z[(y * W as i64 + x) as usize].fetch_max((d.to_bits() as u64) << 32 | (id as u64 + 1), Ordering::Relaxed);
                            }
                        }
                    }
                }
                (frags, tris)
            })
            .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let mut seen = vec![0u32; on.len()];
        for v in &z {
            let id = v.load(Ordering::Relaxed) as u32;
            if id > 0 {
                seen[id as usize - 1] += 1;
            }
        }
        (seen, frags, tris)
    };
    let (alone, _, _) = pass(None);
    let (seen, frags, tris) = pass(Some(ground));
    let shown = seen.iter().filter(|&&n| n > 0).count();
    let behind_blocks = alone.iter().filter(|&&n| n == 0).count();
    println!(
        "count: placed {placed}, outside the view {off}, below the size limit {small}, on screen {} ({tris} real triangles), shown {shown}, hidden by other blocks or between pixels {behind_blocks}, hidden by the ground {}, talus pixels {}, front fragments {frags}",
        on.len(),
        on.len() - shown - behind_blocks,
        seen.iter().sum::<u32>(),
    );
    let mut per = [[0usize; 2]; 4];
    for (k, o) in on.iter().enumerate() {
        per[o.2][0] += 1;
        per[o.2][1] += (seen[k] > 0) as usize;
    }
    println!("count: per mesh level (on screen, shown) {per:?}");
}

fn p50(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "--diff" {
        return diff(&args[1], &args[2]);
    }
    let opt = |n: &str| args.iter().position(|a| a == n).map(|k| args.get(k + 1).cloned().unwrap_or_default());
    let part: Vec<&str> = args[0].split(':').collect();
    let p: Vec<f64> = part[1].split(',').chain([part[2], part[3]]).map(|x| x.parse().expect("number")).collect();
    let terrain = Arc::new(Terrain::open_default().expect("terrain"));
    let rock = stw_geology::RockField::open(&stw_geology::RockField::default_dir()).expect("rock field");
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 32);
    let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, W, H, 16_384, 131_072, [0.0; 3]);
    tg.pin_coarse(&gpu, &graph, &terrain.store, 9);
    let t = terrain.clone();
    let mut talus = TalusGpu::new(
        &gpu,
        &mut graph,
        Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, glam::DVec2::ZERO, l)),
        Arc::new(move |f, i, j| rock.share_at(f, i, j)),
        COLOR_FORMAT,
        NORMAL_FORMAT,
    );
    talus.deterministic = opt("--live").is_none();
    let pace = std::time::Duration::from_millis(if talus.deterministic { 0 } else { 10 });
    graph.timing = TimingMode::PerPass;
    graph.compile(&gpu).expect("graph");

    let up = normal_from_geodetic(p[0].to_radians(), p[1].to_radians());
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let (hd, pt) = (p[2].to_radians(), p[3].to_radians());
    let ahead = north * hd.cos() + east * hd.sin();
    let ground = terrain.height_at(p[0], p[1], 32).0;
    let start = geodetic_to_ecef(p[0].to_radians(), p[1].to_radians(), ground + p[4]);
    let tt = Tt::from_utc(2012, 6, 25, 22, 30, 0.0);
    let sun = SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).expect("sun").sun_dir_from(start);
    let px_angle = p[5].to_radians() / H as f64;
    let look = Look { sun, sun_intensity: 1.0, sky: [0.3; 3], ambient: 1.0, haze_sigma0: 0.0, haze_scale_h: 8000.0, clear: [0.0; 3], debug_levels: false };
    let camera = |pos: DVec3| CameraState::look_to(pos, ahead * pt.cos() + up * pt.sin(), up, p[5].to_radians(), UVec2::new(W, H), 0.1);
    let mut frame = |g: &mut FrameGraph, pos: DVec3, blocks: bool| -> (f64, f64) {
        let cam = camera(pos);
        tg.prepare_gpu(&gpu, g, &terrain, &cam, &look, Budget { page_uploads: Some(256), generations: None }, &SelectParams { target_px: 4.0, ..Default::default() });
        let t0 = Instant::now();
        let f = TalusFrameInput { camera: pos, view_proj: view_proj_rte_f64(&cam), px_angle, height_m: p[4], sun_dir: sun, sun_intensity: 1.0, sky: [0.3, 0.3, 0.3, 1.0] };
        if blocks {
            talus.set_frame(&gpu, &f);
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let r = g.run_frame(&gpu).expect("frame");
        tg.end_frame();
        std::thread::sleep(pace);
        let errors = gpu.take_errors();
        assert!(errors.is_empty(), "wgpu errors: {errors:?}");
        (ms, r.cpu_ms_record)
    };
    for _ in 0..80 {
        frame(&mut graph, start, false);
    }
    let bare = read(&gpu, &graph, TARGETS[2]);
    // CPU and GPU times of one stretch of frames
    let mut stretch = |g: &mut FrameGraph, label: &str, at: &dyn Fn(u32) -> DVec3, frames: u32| {
        g.finish(&gpu);
        g.drain_timings();
        let (mut set, mut rec): (Vec<f64>, Vec<f64>) = (0..frames).map(|k| frame(g, at(k), true)).unzip();
        g.finish(&gpu);
        let mut gpu_ms: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
        for t in g.drain_timings() {
            for (n, ms) in t.passes.into_iter().filter(|p| p.0.contains("talus")) {
                gpu_ms.entry(n).or_default().push(ms);
            }
        }
        let long = set.iter().copied().fold(0.0, f64::max);
        print!("{label}: set_frame p50 {:.3} longest {long:.2} ms, record p50 {:.3} ms", p50(&mut set), p50(&mut rec));
        for (n, v) in &mut gpu_ms {
            let (least, worst) = v.iter().fold((f64::MAX, 0.0f64), |a, &x| (a.0.min(x), a.1.max(x)));
            print!(", {n} p50 {:.3} least {least:.3} longest {worst:.3} ms", p50(v));
        }
        println!(" ({}, shared)", gpu.adapter_info.name);
    };
    println!("== {}", part[0]);
    stretch(&mut graph, "first 60 frames", &|_| start, 60);
    stretch(&mut graph, "still, 200 frames", &|_| start, 200);
    if let Some(dir) = opt("--out") {
        let dir = format!("{dir}/{}", part[0]);
        std::fs::create_dir_all(&dir).expect("out folder");
        for t in TARGETS {
            let v = read(&gpu, &graph, t);
            std::fs::write(format!("{dir}/{}.raw", t.0), bytemuck::cast_slice(&v)).expect("write");
            if t.0 == "color" {
                let rgb: Vec<u8> = v.iter().flat_map(|c| [*c as u8, (c >> 8) as u8, (c >> 16) as u8]).collect();
                std::fs::write(format!("{dir}/color.ppm"), [format!("P6\n{W} {H}\n255\n").as_bytes(), &rgb].concat()).expect("write");
            }
        }
    }
    if args.iter().any(|a| a == "--count") {
        count(&talus, &bare, &camera(start), px_angle);
    }
    if let Some(w) = opt("--walk") {
        let v: Vec<f64> = w.split(',').map(|x| x.parse().expect("number")).collect();
        let before = talus.tiles_built();
        stretch(&mut graph, &format!("walk of {} m in {} frames", v[0] * v[1], v[1]), &|k| start + ahead * (v[0] * k as f64), v[1] as u32);
        println!("tiles built on the walk: {} ({:.1} per metre)", talus.tiles_built() - before, (talus.tiles_built() - before) as f64 / (v[0] * v[1]));
    }
}
