//! S1's camera path transplanted to Twin Peaks (terrain-0002: generation time per
//! frame; terrain-0005: data pages paged in at 447 m/s, fallbacks counted).
//!
//! S1's path (spikes/s1-live-geometry, `camera_path`): 1,100 frames at 0.01 s; descent
//! from 30 km to 100 m above ground at 447 m/s (frames 0 to 299), 447 m/s at 100 m
//! above ground (300 to 799, the stress case), landing to 2 m above ground while
//! slowing to 0.5 m/s (800 to 1,099). Here the ground is the real terrain, the
//! heading is azimuth 112 degrees (up Broads Fork from the valley), and the path ends
//! next to the Broads Fork Twin Peaks summit.
//!
//! `terrain-bench [--page-budget N] [--target-px PX] [--quick] [--json OUT]`
//! Run under `tools/gpu-lock` (exclusive) when the GPU timings are reported.

use std::io::BufRead;
use std::time::Instant;

use glam::{DVec3, UVec2};
use stw_core_coords::{CameraState, near_plane};
use stw_planet_shape::{enu_basis, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};
use stw_terrain::gpu::{Budget, FrameStats, TerrainGpu};
use stw_terrain::view::{TWIN_PEAKS, by_name};
use stw_terrain::{SelectParams, Terrain, select};

const FRAMES: usize = 1100;
const DT: f64 = 0.01;
const HEADING_DEG: f64 = 112.0;
/// (frame on the path, CPU select ms, CPU prepare ms, stats)
type Row = (usize, f64, f64, FrameStats);

const BALLAST: ResourceId = ResourceId::Shared("bench.ballast");

struct Pose {
    lat: f64,
    lon: f64,
    alt: f64,
    pitch: f64,
}

fn path(t: &Terrain) -> Vec<Pose> {
    // distance flown at each frame (S1's speeds), then placed so the last frame
    // is 60 m short of the summit along the heading
    let mut xs = Vec::with_capacity(FRAMES);
    let mut x = 0.0;
    let mut spec = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let (alt, speed, pitch) = if i < 300 {
            let u = i as f64 / 299.0;
            (30_000.0 * (100.0f64 / 30_000.0).powf(u), 447.0, -60.0 + 45.0 * u)
        } else if i < 800 {
            (100.0, 447.0, -15.0)
        } else {
            let u = (i - 800) as f64 / 299.0;
            (100.0 * (2.0f64 / 100.0).powf(u), 447.0 * (0.5f64 / 447.0).powf(u), -15.0 - 15.0 * u)
        };
        x += speed * DT;
        xs.push(x);
        spec.push((alt, pitch));
    }
    let total = x + 60.0;
    let (lat0, lon0) = TWIN_PEAKS;
    let (az, m, n) = (HEADING_DEG.to_radians(), 6_363_000.0, 6_387_000.0);
    xs.iter()
        .zip(spec)
        .map(|(&x, (alt, pitch))| {
            let back = total - x; // metres before the summit
            let lat = lat0 - (back * az.cos() / m).to_degrees();
            let lon = lon0 - (back * az.sin() / (n * lat0.to_radians().cos())).to_degrees();
            // a smooth ground (level 20, about 6 m) at 100 m and above; the rendered
            // surface itself (vertex level 32) on landing, so the camera never ends below it
            let ground = if alt >= 100.0 { t.height_at(lat, lon, 20).0 } else { t.height_at(lat, lon, 20).0.max(t.height_at(lat, lon, 32).0) };
            Pose { lat, lon, alt: ground + alt, pitch }
        })
        .collect()
}

fn camera(p: &Pose, agl: f64, w: u32, h: u32) -> CameraState {
    let pos = geodetic_to_ecef(p.lat.to_radians(), p.lon.to_radians(), p.alt);
    let b = enu_basis(normal_from_geodetic(p.lat.to_radians(), p.lon.to_radians()));
    let (az, pi) = (HEADING_DEG.to_radians(), p.pitch.to_radians());
    let dir: DVec3 = b.x_axis * (az.sin() * pi.cos()) + b.y_axis * (az.cos() * pi.cos()) + b.z_axis * pi.sin();
    CameraState::look_to(pos, dir, b.z_axis, 60f64.to_radians(), UVec2::new(w, h), near_plane(agl))
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = v.iter().cloned().filter(|x| x.is_finite()).collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if s.is_empty() { f64::NAN } else { s[((s.len() as f64 - 1.0) * p).round() as usize] }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let budget: Option<u32> = arg("--page-budget").and_then(|s| s.parse().ok());
    let target_px: f64 = arg("--target-px").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let quick = args.iter().any(|a| a == "--quick");
    let ballast_iters: u32 = arg("--ballast").and_then(|s| s.parse().ok()).unwrap_or(40);
    let (w, h) = (1920u32, 1080u32);
    let t = Terrain::open_default().expect("pages");
    let poses = path(&t);
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 8);
    let look = by_name("twin-peaks-5km").unwrap().look();
    let mut tg = TerrainGpu::new(&gpu, &mut graph, w, h, 16_384, 131_072, look.clear);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    // ballast keeps the GPU at full clock (AGENTS.md: idle GPUs lie)
    BusyPass::import_buffer(&mut graph, &gpu, BALLAST, 1 << 20);
    graph.add_pass(Box::new(BusyPass::new(&gpu, "bench.ballast", BALLAST, &[], &[BALLAST], 1 << 20, ballast_iters)));
    // clock samples tagged with their arrival time, to keep only full-clock frames
    let t_start = Instant::now();
    let samples: std::sync::Arc<std::sync::Mutex<Vec<(f64, String)>>> = Default::default();
    let mut smi = std::process::Command::new("stdbuf") // line-buffered, so arrival time = sample time
        .args(["-oL", "nvidia-smi", "--query-gpu=pstate,clocks.gr,utilization.gpu", "--format=csv,noheader,nounits", "-lms", "50"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok();
    if let Some(out) = smi.as_mut().and_then(|c| c.stdout.take()) {
        let sm = samples.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                sm.lock().unwrap().push((t_start.elapsed().as_secs_f64(), line));
            }
        });
    }
    let replay: u32 = arg("--replay").and_then(|s| s.parse().ok()).unwrap_or(4);
    let params = SelectParams { target_px, ..Default::default() };
    let mut sel = Vec::new();
    let step = if quick { 4 } else { 1 };
    let mut submit_t: Vec<f64> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    let mut gpu_ms: std::collections::HashMap<u64, (f64, f64)> = Default::default();
    let mut frame_of: Vec<usize> = Vec::new();
    let mut ballast_ms: Vec<f64> = Vec::new();
    let from: usize = arg("--from").and_then(|s| s.parse().ok()).unwrap_or(0);
    for (fi, p) in poses.iter().enumerate().skip(from).step_by(step) {
        let agl = p.alt - t.height_at(p.lat, p.lon, 32).0;
        let cam = camera(p, agl.max(0.5), w, h);
        let t0 = Instant::now();
        let sst = select(&t, &cam, &params, &mut sel);
        let sel_ms = t0.elapsed().as_secs_f64() * 1e3;
        let t1 = Instant::now();
        let fs = tg.prepare(&gpu, &graph, &t, &cam, &sel, &look, Budget { page_uploads: budget, generations: None });
        let prep_ms = t1.elapsed().as_secs_f64() * 1e3;
        // The CPU selection leaves the GPU idle for tens to hundreds of ms per frame, so
        // the frame is replayed (same jobs, same draw) and only the last replay is
        // timed; frames whose clock samples are not at full clock are dropped below.
        let mut rep = graph.run_frame(&gpu).expect("frame");
        for _ in 1..replay {
            rep = graph.run_frame(&gpu).expect("frame");
        }
        frame_of.push(rep.frame_index as usize);
        submit_t.push(t_start.elapsed().as_secs_f64());
        for ft in graph.drain_timings() {
            let g = ft.passes.iter().find(|p| p.0 == "terrain.generate").map_or(0.0, |p| p.1);
            let d = ft.passes.iter().find(|p| p.0 == "terrain.draw_forward").map_or(0.0, |p| p.1);
            ballast_ms.push(ft.passes.iter().find(|p| p.0 == "bench.ballast").map_or(0.0, |p| p.1));
            gpu_ms.insert(ft.frame_index, (g, d));
        }
        if fi % 50 < step {
            eprintln!("frame {fi}: agl {agl:.0} m, {} clusters, {} generated, {} uploads, select {sel_ms:.0} ms, prepare {prep_ms:.0} ms, wall {:.1} s",
                fs.clusters, fs.generated, fs.page_uploads, t_start.elapsed().as_secs_f64());
            if std::env::var_os("TERRAIN_BENCH_LEVELS").is_some() {
                eprintln!("  levels {:?}", sst.per_level.iter().enumerate().filter(|x| *x.1 > 0).collect::<Vec<_>>());
            }
        }
        rows.push((fi, sel_ms, prep_ms, fs));
    }
    graph.finish(&gpu);
    for ft in graph.drain_timings() {
        let g = ft.passes.iter().find(|p| p.0 == "terrain.generate").map_or(0.0, |p| p.1);
        let d = ft.passes.iter().find(|p| p.0 == "terrain.draw_forward").map_or(0.0, |p| p.1);
        ballast_ms.push(ft.passes.iter().find(|p| p.0 == "bench.ballast").map_or(0.0, |p| p.1));
        gpu_ms.insert(ft.frame_index, (g, d));
    }
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    if let Some(mut c) = smi {
        let _ = c.kill();
        let _ = c.wait();
    }
    let clocks = samples.lock().unwrap().clone();
    let parse = |l: &str| -> Option<(bool, f64)> {
        let mut it = l.split(',');
        let p0 = it.next()?.trim() == "P0";
        Some((p0, it.next()?.trim().parse().ok()?))
    };
    let parsed: Vec<(f64, bool, f64)> = clocks.iter().filter_map(|(t, l)| parse(l).map(|(p, m)| (*t, p, m))).collect();
    let p0 = parsed.iter().filter(|x| x.1).count();
    let mhz: Vec<f64> = parsed.iter().map(|x| x.2).collect();
    let mhz_max = mhz.iter().cloned().fold(0.0, f64::max);
    // a measured frame counts as full clock if the first sample after its submission
    // (within 150 ms) is at >= 90% of the highest clock seen in the run (the 4070 SUPER
    // reports P2 at full clock under compute load, so the P-state is not the test)
    let full: Vec<bool> = submit_t
        .iter()
        .map(|&ts| parsed.iter().find(|x| x.0 >= ts && x.0 <= ts + 0.15).is_some_and(|x| x.2 >= 0.9 * mhz_max))
        .collect();
    let full_of: std::collections::HashMap<usize, bool> = frame_of.iter().cloned().zip(full.iter().cloned()).collect();
    let mut segs = serde_json::Map::new();
    for (name, a, b) in [("descent", 0, 300), ("stress_447ms_100m", 300, 800), ("landing", 800, FRAMES), ("all", 0, FRAMES)] {
        let rs: Vec<_> = rows.iter().zip(&frame_of).filter(|(r, _)| r.0 >= a && r.0 < b).collect();
        let col = |f: &dyn Fn(&Row, u64) -> f64| -> Vec<f64> { rs.iter().map(|(r, fi)| f(r, **fi as u64)).collect() };
        let ok = |fi: u64| full_of.get(&(fi as usize)).copied().unwrap_or(false);
        let gen_ms = col(&|_, fi| if ok(fi) { gpu_ms.get(&fi).map_or(f64::NAN, |x| x.0) } else { f64::NAN });
        let draw = col(&|_, fi| if ok(fi) { gpu_ms.get(&fi).map_or(f64::NAN, |x| x.1) } else { f64::NAN });
        let gen_any = col(&|_, fi| gpu_ms.get(&fi).map_or(f64::NAN, |x| x.0));
        let full_frames = rs.iter().filter(|(_, fi)| ok(**fi as u64)).count();
        let s = |v: Vec<f64>| serde_json::json!({"p50": pct(&v, 0.5), "p99": pct(&v, 0.99), "max": pct(&v, 1.0)});
        segs.insert(
            name.into(),
            serde_json::json!({
                "frames": rs.len(),
                "full_clock_frames": full_frames,
                "gpu_generate_ms": s(gen_ms),
                "gpu_generate_ms_all_clocks": s(gen_any),
                "gpu_draw_forward_ms": s(draw),
                "cpu_select_ms": s(col(&|r, _| r.1)),
                "cpu_prepare_ms": s(col(&|r, _| r.2)),
                "clusters": s(col(&|r, _| r.3.clusters as f64)),
                "generated_per_frame": s(col(&|r, _| r.3.generated as f64)),
                "page_uploads_per_frame": s(col(&|r, _| r.3.page_uploads as f64)),
                "page_fallbacks_total": rs.iter().map(|(r, _)| r.3.page_fallbacks as u64).sum::<u64>(),
                "stale_page_draws_total": rs.iter().map(|(r, _)| r.3.stale_page_draws as u64).sum::<u64>(),
                "holes_total": rs.iter().map(|(r, _)| r.3.holes as u64).sum::<u64>(),
                "frames_with_fallback": rs.iter().filter(|(r, _)| r.3.page_fallbacks + r.3.stale_page_draws > 0).count(),
            }),
        );
    }
    let res = serde_json::json!({
        "bench": "terrain-twin-peaks-s1-path", "target_px": target_px, "page_budget": budget, "quick": quick,
        "heading_deg": HEADING_DEG, "resolution": [w, h],
        "gpu": gpu.adapter_info.name, "replay": replay, "clock_samples": clocks.len(), "p0_samples": p0, "mhz_max": mhz_max,
        "mhz_min": pct(&mhz, 0.0), "mhz_p50": pct(&mhz, 0.5), "ballast_ms_p50": pct(&ballast_ms, 0.5),
        "segments": segs,
    });
    let text = serde_json::to_string_pretty(&res).unwrap();
    if let Some(p) = arg("--json") {
        std::fs::write(p, &text).unwrap();
    }
    println!("{text}");
}
