//! render-core measurements for tasks 0002 to 0004 (until the `bench` runner exists).
//!
//! ```sh
//! cargo build --release -p stw-render-core
//! tools/gpu-lock target/release/rc-bench all [--quick] [--tag NAME]
//! ```
//! Modes: `timer` (coverage and overhead), `record` (CPU record time of 32 passes),
//! `vis` (visibility buffer vs CPU reference, determinism, GPU ms), `all`.
//! Writes `out/render-core/<tag>/results.json` (+ `.ppm` images for the gallery).
//! Every GPU number carries the power-state samples taken while it was measured.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, FrameTimings, GpuContext, ResourceId, cull, register_pass, scene, vis};

// ---- power-state sampler (bench README rule 5, AGENTS.md) ----------------------------

#[derive(Clone)]
struct Sample {
    t: f64,
    pstate: String,
    clock: f64,
}

struct ClockSampler {
    samples: Arc<Mutex<Vec<Sample>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    t0: Instant,
}

impl ClockSampler {
    fn start() -> Self {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let t0 = Instant::now();
        let (s, f) = (samples.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi")
                    .args(["--query-gpu=pstate,clocks.gr", "--format=csv,noheader,nounits"])
                    .output()
                {
                    let text = String::from_utf8_lossy(&o.stdout);
                    let mut it = text.trim().split(", ");
                    if let (Some(p), Some(c)) = (it.next(), it.next().and_then(|c| c.parse().ok())) {
                        s.lock().unwrap().push(Sample { t: t0.elapsed().as_secs_f64(), pstate: p.into(), clock: c });
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        Self { samples, stop, handle: Some(handle), t0 }
    }
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }
    /// True once every sample in the last second is P0 at >= 2,500 MHz (bench rule 3).
    fn warm(&self) -> bool {
        let s = self.samples.lock().unwrap();
        let now = self.now();
        let recent: Vec<&Sample> = s.iter().filter(|x| x.t > now - 1.0).collect();
        recent.len() >= 5 && recent.iter().all(|x| x.pstate == "P0" && x.clock >= 2500.0)
    }
    /// Summary of samples in [t0, t1].
    fn window(&self, t0: f64, t1: f64) -> Value {
        let s = self.samples.lock().unwrap();
        let w: Vec<&Sample> = s.iter().filter(|x| x.t >= t0 && x.t <= t1).collect();
        let ok = w.iter().filter(|x| x.pstate == "P0" && x.clock >= 2500.0).count();
        let mut clocks: Vec<f64> = w.iter().map(|x| x.clock).collect();
        clocks.sort_by(f64::total_cmp);
        json!({
            "samples": w.len(),
            "p0_ge_2500": ok,
            "clock_ok": !w.is_empty() && ok == w.len(),
            "clock_mhz_min": clocks.first(),
            "clock_mhz_p50": clocks.get(clocks.len() / 2),
            "clock_mhz_max": clocks.last(),
        })
    }
}

impl Drop for ClockSampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    if s.is_empty() {
        return f64::NAN;
    }
    // Nearest rank (bench README rule 9).
    let rank = ((p * s.len() as f64).ceil() as usize).clamp(1, s.len());
    s[rank - 1]
}

fn stats(v: &[f64]) -> Value {
    json!({ "n": v.len(), "p1": pct(v, 0.01), "p5": pct(v, 0.05), "p50": pct(v, 0.5), "p95": pct(v, 0.95), "p99": pct(v, 0.99), "min": pct(v, 0.0), "max": pct(v, 1.0) })
}

fn loadavg() -> f64 {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|x| x.parse().ok()))
        .unwrap_or(f64::NAN)
}

/// Frames in flight for every graph in this run (`--fif N`, default 6: keeps the GPU over 90% busy on this loaded machine).
static FIF: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(6);

fn new_graph(gpu: &GpuContext, max_passes: u32) -> FrameGraph {
    let mut g = FrameGraph::new(gpu, max_passes);
    g.max_frames_in_flight = FIF.load(Ordering::Relaxed);
    g
}

/// Runs frames until the clocks are warm (or 10 s), then returns whether they got warm.
fn warm_up(g: &mut FrameGraph, gpu: &GpuContext, clk: &ClockSampler) -> bool {
    let t = Instant::now();
    let mut n = 0;
    while t.elapsed() < Duration::from_secs(10) {
        g.run_frame(gpu).unwrap();
        g.drain_timings();
        n += 1;
        if n > 50 && t.elapsed() > Duration::from_secs(2) && clk.warm() {
            return true;
        }
    }
    false
}

/// Runs `frames` frames, returns their timings (in order) and the wall time.
fn run(g: &mut FrameGraph, gpu: &GpuContext, frames: usize) -> (Vec<FrameTimings>, f64) {
    let t = Instant::now();
    let mut out = Vec::new();
    for _ in 0..frames {
        g.run_frame(gpu).unwrap();
        out.extend(g.drain_timings());
    }
    g.finish(gpu);
    let wall = t.elapsed().as_secs_f64() * 1e3;
    out.extend(g.drain_timings());
    (out, wall)
}

/// Runs frames for at least `secs` seconds.
fn run_for(g: &mut FrameGraph, gpu: &GpuContext, secs: f64) -> (Vec<FrameTimings>, f64) {
    let t = Instant::now();
    let mut out = Vec::new();
    while t.elapsed().as_secs_f64() < secs {
        g.run_frame(gpu).unwrap();
        out.extend(g.drain_timings());
    }
    g.finish(gpu);
    let wall = t.elapsed().as_secs_f64() * 1e3;
    out.extend(g.drain_timings());
    (out, wall)
}

// ---- modes ------------------------------------------------------------------------

const TA: ResourceId = ResourceId::Shared("bench.a");
const TB: ResourceId = ResourceId::Shared("bench.b");
const TC: ResourceId = ResourceId::Shared("bench.c");

fn mode_timer(gpu: &GpuContext, clk: &ClockSampler, quick: bool) -> Value {
    let (count, iterations) = (1u32 << 20, 1024u32);
    let mut g = new_graph(gpu, 8);
    for id in [TA, TB, TC] {
        BusyPass::import_buffer(&mut g, gpu, id, count);
    }
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.p1", TA, &[], &[TA], count, iterations)));
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.p2", TB, &[TA], &[TB], count, iterations)));
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.p3", TC, &[TB], &[TC], count, iterations)));
    let warm = warm_up(&mut g, gpu, clk);
    let (rounds, frames) = if quick { (4, 150) } else { (16, 300) };
    let t0 = clk.now();
    let mut on_total = Vec::new();
    let mut off_total = Vec::new();
    let mut coverage = Vec::new();
    let mut round_medians = Vec::new();
    let mut busy = Vec::new();
    for r in 0..rounds * 2 {
        let on = r % 2 == 0; // A B A B ...
        g.pass_timestamps = on;
        let (t, wall) = run(&mut g, gpu, frames);
        let totals: Vec<f64> = t.iter().skip(5).map(|x| x.gpu_ms_total).collect();
        busy.push(totals.iter().sum::<f64>() / wall);
        round_medians.push(json!({ "timestamps": on, "gpu_ms_p50": pct(&totals, 0.5) }));
        if on {
            coverage.extend(t.iter().skip(5).map(|x| x.timer_coverage()));
            on_total.extend(totals);
        } else {
            off_total.extend(totals);
        }
    }
    let t1 = clk.now();
    let overhead = pct(&on_total, 0.5) / pct(&off_total, 0.5) - 1.0;
    // Ratio of each "on" round to the "off" round right after it (A B pairs).
    let meds: Vec<f64> = round_medians.iter().map(|r| r["gpu_ms_p50"].as_f64().unwrap()).collect();
    let paired: Vec<f64> = meds.chunks(2).map(|p| p[0] / p[1]).collect();
    let last = {
        g.pass_timestamps = true;
        run(&mut g, gpu, 8).0.pop().unwrap()
    };
    json!({
        "workload": { "passes": 3, "elements": count, "iterations": iterations },
        "warm_before_measuring": warm,
        "power": clk.window(t0, t1),
        "gpu_busy_fraction": stats(&busy),
        "timer_coverage": stats(&coverage),
        "gpu_ms_with_pass_timestamps": stats(&on_total),
        "gpu_ms_without_pass_timestamps": stats(&off_total),
        "overhead_frac_p50": overhead,
        "overhead_frac_paired_median": pct(&paired, 0.5) - 1.0,
        "rounds": round_medians,
        "example_frame": { "gpu_ms_total": last.gpu_ms_total, "passes": last.passes.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>() },
        "dropped_timings": g.dropped_timings(),
    })
}

fn mode_record(gpu: &GpuContext, clk: &ClockSampler, quick: bool) -> Value {
    const N: usize = 32;
    static IDS: [ResourceId; N + 1] = {
        let mut ids = [ResourceId::Shared(""); N + 1];
        let names = [
            "r.00", "r.01", "r.02", "r.03", "r.04", "r.05", "r.06", "r.07", "r.08", "r.09", "r.10", "r.11", "r.12",
            "r.13", "r.14", "r.15", "r.16", "r.17", "r.18", "r.19", "r.20", "r.21", "r.22", "r.23", "r.24", "r.25",
            "r.26", "r.27", "r.28", "r.29", "r.30", "r.31", "r.32",
        ];
        let mut i = 0;
        while i <= N {
            ids[i] = ResourceId::Shared(names[i]);
            i += 1;
        }
        ids
    };
    const PASS_NAMES: [&str; N] = [
        "bench.r00", "bench.r01", "bench.r02", "bench.r03", "bench.r04", "bench.r05", "bench.r06", "bench.r07",
        "bench.r08", "bench.r09", "bench.r10", "bench.r11", "bench.r12", "bench.r13", "bench.r14", "bench.r15",
        "bench.r16", "bench.r17", "bench.r18", "bench.r19", "bench.r20", "bench.r21", "bench.r22", "bench.r23",
        "bench.r24", "bench.r25", "bench.r26", "bench.r27", "bench.r28", "bench.r29", "bench.r30", "bench.r31",
    ];
    let mut g = new_graph(gpu, N as u32);
    for id in IDS.iter() {
        BusyPass::import_buffer(&mut g, gpu, *id, 4096);
    }
    // A dependency chain registered in reverse, so the sort has real work to do.
    for i in (0..N).rev() {
        register_pass(
            &mut g,
            Box::new(BusyPass::new(gpu, PASS_NAMES[i], IDS[i + 1], &IDS[i..i + 1], &IDS[i + 1..i + 2], 4096, 64)),
        );
    }
    let warm = warm_up(&mut g, gpu, clk);
    let frames = if quick { 4000 } else { 15000 };
    let load0 = loadavg();
    let t0 = clk.now();
    let mut rec = Vec::new();
    let mut frame = Vec::new();
    let mut gpu_ms = Vec::new();
    for _ in 0..frames {
        let r = g.run_frame(gpu).unwrap();
        rec.push(r.cpu_ms_record);
        for t in g.drain_timings() {
            frame.push(t.cpu_ms_frame);
            gpu_ms.push(t.gpu_ms_total);
        }
    }
    let t1 = clk.now();
    g.finish(gpu);
    let load1 = loadavg();
    json!({
        "passes": N,
        "warm_before_measuring": warm,
        "power": clk.window(t0, t1),
        "loadavg_start_end": [load0, load1],
        "cpu_loaded": load0 > 8.0 || load1 > 8.0,
        "cpu_ms_record": stats(&rec),
        "cpu_ms_frame": stats(&frame),
        "gpu_ms_total": stats(&gpu_ms),
    })
}

fn pass_stats(t: &[FrameTimings]) -> Value {
    let mut m = serde_json::Map::new();
    if let Some(first) = t.first() {
        for (k, (name, _)) in first.passes.iter().enumerate() {
            let v: Vec<f64> = t.iter().map(|x| x.passes[k].1).collect();
            m.insert(name.to_string(), stats(&v));
        }
    }
    let totals: Vec<f64> = t.iter().map(|x| x.gpu_ms_total).collect();
    m.insert("gpu_ms_total".into(), stats(&totals));
    m.insert("timer_coverage".into(), stats(&t.iter().map(|x| x.timer_coverage()).collect::<Vec<_>>()));
    Value::Object(m)
}

/// Writes a false-colour image of a visibility buffer: hue from the cluster id, brightness
/// from depth (reversed Z, log scale), black for empty pixels.
fn write_ppm(path: &Path, buf: &[u64], w: u32, h: u32) {
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for &v in buf {
        if v == 0 {
            out.extend([12, 14, 20]);
            continue;
        }
        let cluster = (v as u32) >> 7;
        let tri = (v as u32) & 127;
        let depth = f32::from_bits((v >> 32) as u32).max(1e-9);
        let lum = ((depth.log10() + 4.5) / 4.0).clamp(0.15, 1.0);
        let hc = cluster.wrapping_mul(0x9e37_79b1) ^ (cluster >> 15);
        let tint = 0.85 + 0.15 * (tri % 2) as f32;
        for s in [0, 8, 16] {
            out.push(((((hc >> s) & 255) as f32 * 0.6 + 100.0) * lum * tint).min(255.0) as u8);
        }
    }
    std::fs::write(path, out).unwrap();
}

fn mode_vis(gpu: &GpuContext, clk: &ClockSampler, quick: bool, dir: &Path) -> Value {
    let (w, h) = (1920u32, 1080u32);
    let secs = if quick { 3.0 } else { 10.0 };
    let mut result = serde_json::Map::new();

    // fixed-clusters: correctness, determinism, timing.
    let (set, view_proj) = scene::fixed_clusters(1, 10_000, w, h);
    let mut g = new_graph(gpu, 8);
    vis::add_visibility(&mut g, gpu, w, h);
    vis::upload_clusters(&mut g, gpu, &set);
    vis::write_uniforms(&g, gpu, view_proj, w, h, 0);
    g.run_frame(gpu).unwrap();
    let a = vis::read_vis_buffer(&mut g, gpu);
    g.run_frame(gpu).unwrap();
    let b = vis::read_vis_buffer(&mut g, gpu);
    let t = Instant::now();
    let (reference, st) = vis::cpu_reference(&set, view_proj, w, h);
    let ref_ms = t.elapsed().as_secs_f64() * 1e3;
    let c = vis::compare(&a, &reference, w, h);
    write_ppm(&dir.join("fixed-clusters-gpu.ppm"), &a, w, h);
    // Visibility frames are short (about 0.5 ms), so the CPU frame loop would starve the
    // GPU (63 to 86% busy without this). An independent ballast pass keeps it busy; the
    // visibility passes keep their own timestamps.
    BusyPass::import_buffer(&mut g, gpu, TA, 1 << 20);
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.ballast", TA, &[], &[TA], 1 << 20, 2048)));
    let warm = warm_up(&mut g, gpu, clk);
    let t0 = clk.now();
    let (timings, wall) = run_for(&mut g, gpu, secs);
    let t1 = clk.now();
    let busy = timings.iter().map(|x| x.gpu_ms_total).sum::<f64>() / wall;
    result.insert(
        "fixed_clusters".into(),
        json!({
            "clusters": set.headers.len(), "triangles": set.triangle_count(),
            "hash_frame_a": format!("{:016x}", vis::hash(&a)), "hash_frame_b": format!("{:016x}", vis::hash(&b)),
            "deterministic": vis::hash(&a) == vis::hash(&b),
            "reference": { "triangles": st.triangles, "clipped": st.clipped, "fragments": st.fragments, "cpu_ms": ref_ms },
            "covered": c.covered, "edge_excluded": c.edge_excluded, "compared": c.compared, "mismatched": c.mismatched,
            "vis_mismatch_frac": c.mismatch_frac(), "max_rel_depth_diff": c.max_rel_depth_diff,
            "warm_before_measuring": warm, "power": clk.window(t0, t1), "gpu_busy_fraction": busy,
            "gpu": pass_stats(&timings[5.min(timings.len())..]),
        }),
    );

    // S1's 4 px stress load: same visibility passes over a terrain grid.
    let (tset, tvp) = scene::terrain_grid(w, h, 4.0, 30_000.0);
    vis::upload_clusters(&mut g, gpu, &tset);
    vis::write_uniforms(&g, gpu, tvp, w, h, 0);
    g.run_frame(gpu).unwrap();
    let tv = vis::read_vis_buffer(&mut g, gpu);
    write_ppm(&dir.join("terrain-4px-gpu.ppm"), &tv, w, h);
    let covered = tv.iter().filter(|&&v| v != 0).count();
    let (tref, tst) = vis::cpu_reference(&tset, tvp, w, h);
    let tc = vis::compare(&tv, &tref, w, h);
    let warm = warm_up(&mut g, gpu, clk);
    let t0 = clk.now();
    let (timings, wall) = run_for(&mut g, gpu, secs);
    let t1 = clk.now();
    let busy = timings.iter().map(|x| x.gpu_ms_total).sum::<f64>() / wall;
    result.insert(
        "terrain_4px".into(),
        json!({
            "clusters": tset.headers.len(), "triangles": tset.triangle_count(), "covered_px": covered,
            "reference_clipped": tst.clipped, "vis_mismatch_frac": tc.mismatch_frac(), "compared": tc.compared, "mismatched": tc.mismatched,
            "warm_before_measuring": warm, "power": clk.window(t0, t1), "gpu_busy_fraction": busy,
            "gpu": pass_stats(&timings[5.min(timings.len())..]),
        }),
    );
    assert!(gpu.take_errors().is_empty());
    Value::Object(result)
}

// ---- culling on the stress path (render-core-0005) -------------------------------------

/// Sets up stress-path frame `f`: candidates, camera-relative anchors, camera and mode.
#[allow(clippy::too_many_arguments)]
fn stress_frame(
    g: &mut FrameGraph,
    gpu: &GpuContext,
    c: &mut cull::Culling,
    pool: &scene::TerrainPool,
    list: &[u32],
    f: u32,
    prev: Option<u32>,
    mode: cull::CullMode,
) {
    let (w, h) = (1920, 1080);
    let cam = scene::stress_camera(f);
    c.set_candidates(g, gpu, list);
    vis::write_anchors(g, gpu, &pool.anchors_rel(cam));
    let delta = prev.map_or(glam::Vec3::ZERO, |p| (cam - scene::stress_camera(p)).as_vec3());
    c.set_camera(g, gpu, scene::stress_view_proj(w, h), delta, mode, f);
}

/// Visibility buffer coloured by cull status of each pixel's cluster: green drawn in the
/// main pass, orange drawn in the post pass (hidden in the previous frame's pyramid).
fn write_status_ppm(path: &Path, buf: &[u64], w: u32, h: u32, status_of: &std::collections::HashMap<u32, u32>) {
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for &v in buf {
        if v == 0 {
            out.extend([150, 180, 215]);
            continue;
        }
        let cluster = (v as u32) >> 7;
        let depth = f32::from_bits((v >> 32) as u32).max(1e-9);
        let lum = ((depth.log10() + 6.0) / 4.0).clamp(0.35, 1.0);
        let tint = 0.9 + 0.1 * ((cluster.wrapping_mul(0x9e37_79b1) >> 28) & 1) as f32;
        let rgb: [f32; 3] = match status_of.get(&cluster) {
            Some(2) => [70.0, 200.0, 90.0],
            Some(3) => [255.0, 150.0, 30.0],
            _ => [255.0, 0.0, 255.0], // must never appear: a culled cluster is visible
        };
        out.extend(rgb.map(|x| (x * lum * tint).min(255.0) as u8));
    }
    std::fs::write(path, out).unwrap();
}

fn mode_cull(gpu: &GpuContext, clk: &ClockSampler, quick: bool, dir: &Path) -> Value {
    use cull::CullMode;
    use std::collections::{BTreeMap, HashMap};
    let (w, h) = (1920u32, 1080u32);
    let history = 8u32;
    let test_frames = [scene::STRESS_FIRST_FRAME, 1800, scene::STRESS_LAST_FRAME];
    let window: Vec<u32> =
        if quick { (1300..1500).collect() } else { (scene::STRESS_FIRST_FRAME..=scene::STRESS_LAST_FRAME).collect() };
    let mut pool = scene::TerrainPool::new(h, 4.0, 30_000.0);
    let t = Instant::now();
    let mut lists: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &f in window.iter().chain(test_frames.iter().flat_map(|&f| (f - history..=f).collect::<Vec<_>>()).collect::<Vec<_>>().iter()) {
        lists.entry(f).or_insert_with(|| pool.candidates(scene::stress_camera(f)));
    }
    let gen_s = t.elapsed().as_secs_f64();
    let max_cand = lists.values().map(|l| l.len()).max().unwrap() as u32;
    let mean_cand = lists.values().map(|l| l.len()).sum::<usize>() as f64 / lists.len() as f64;
    eprintln!(
        "cull: pool {} clusters ({} MB vertices), candidates per frame max {max_cand} mean {mean_cand:.0}, generated in {gen_s:.1} s",
        pool.set.headers.len(),
        (pool.set.vertices.len() * 16) >> 20
    );
    let mut g = new_graph(gpu, 16);
    let mut c = cull::add_culled_visibility(&mut g, gpu, w, h, max_cand);
    vis::upload_clusters(&mut g, gpu, &pool.set);

    // Correctness: culled (with 8 frames of history, and cold) vs brute force.
    let mut correctness = Vec::new();
    for &tf in &test_frames {
        c.reset_history();
        for f in tf - history..=tf {
            stress_frame(&mut g, gpu, &mut c, &pool, &lists[&f], f, (f > tf - history).then(|| f - 1), CullMode::FrustumOcclusion);
            g.run_frame(gpu).unwrap();
        }
        let culled = vis::read_vis_buffer(&mut g, gpu);
        let status = c.read_status(&mut g, gpu);
        let stats = c.read_stats(&mut g, gpu);
        stress_frame(&mut g, gpu, &mut c, &pool, &lists[&tf], tf, None, CullMode::DrawAll);
        g.run_frame(gpu).unwrap();
        let brute = vis::read_vis_buffer(&mut g, gpu);
        let mut other = serde_json::Map::new();
        for (name, mode) in [("cold", CullMode::FrustumOcclusion), ("frustum_only", CullMode::Frustum)] {
            c.reset_history();
            stress_frame(&mut g, gpu, &mut c, &pool, &lists[&tf], tf, None, mode);
            g.run_frame(gpu).unwrap();
            let v = vis::read_vis_buffer(&mut g, gpu);
            let s = c.read_stats(&mut g, gpu);
            let fneg = brute.iter().zip(&v).filter(|(a, b)| a != b).count();
            other.insert(name.into(), json!({ "false_negative_px": fneg, "stats": format!("{s:?}") }));
        }
        let fneg = brute.iter().zip(&culled).filter(|(a, b)| a != b).count();
        let covered = brute.iter().filter(|&&v| v != 0).count();
        eprintln!("cull: frame {tf}: false negatives {fneg} px of {covered} covered; {stats:?}; {other:?}");
        if tf == 1800 {
            let list = &lists[&tf];
            let status_of: HashMap<u32, u32> = list.iter().zip(&status).map(|(&cl, &s)| (cl, s)).collect();
            write_status_ppm(&dir.join("cull-1800-status.ppm"), &brute, w, h, &status_of);
            let mut csv = String::from("x0,z0,size,status\n");
            for (&cl, &s) in list.iter().zip(&status) {
                let (x0, z0, size) = pool.node(cl);
                csv.push_str(&format!("{x0},{z0},{size},{s}\n"));
            }
            let cam = scene::stress_camera(tf);
            csv.push_str(&format!("# camera {} {} {}\n", cam.x, cam.y, cam.z));
            std::fs::write(dir.join("cull-1800-nodes.csv"), csv).unwrap();
        }
        correctness.push(json!({
            "frame": tf, "false_negative_px": fneg, "covered_px": covered, "candidates": stats.candidates,
            "frustum": stats.frustum, "drawn_main": stats.drawn_main, "drawn_post": stats.drawn_post,
            "occluded": stats.occluded, "overflow": stats.overflow, "other": other,
        }));
    }
    assert!(gpu.take_errors().is_empty(), "{:?}", gpu.take_errors());

    // Timing over the stress window, frames in path order, looping. The frame after
    // each wrap jumps back along the path (a camera cut) and is excluded.
    // The CPU side of a stress frame (anchors for the whole 300 k cluster pool, about
    // 5 MB, plus the candidate list) takes several ms on this loaded machine, so the
    // ballast is about 3 ms to keep the GPU busy (bench rule 4).
    BusyPass::import_buffer(&mut g, gpu, TA, 1 << 20);
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.ballast", TA, &[], &[TA], 1 << 20, 6144)));
    let secs = if quick { 3.0 } else { 12.0 };
    let mut timing = serde_json::Map::new();
    for (name, mode, per_pass, secs) in [
        ("culled", CullMode::FrustumOcclusion, false, secs),
        ("culled_per_pass", CullMode::FrustumOcclusion, true, secs / 3.0),
        ("brute_force", CullMode::DrawAll, false, secs / 3.0),
    ] {
        g.timing = if per_pass { stw_render_core::TimingMode::PerPass } else { stw_render_core::TimingMode::Groups };
        c.reset_history();
        let mut excluded = std::collections::HashSet::new();
        let mut k = 0usize;
        let mut step = |g: &mut FrameGraph, c: &mut cull::Culling| {
            let f = window[k % window.len()];
            let prev = (!k.is_multiple_of(window.len())).then(|| f - 1);
            stress_frame(g, gpu, c, &pool, &lists[&f], f, prev, mode);
            let r = g.run_frame(gpu).unwrap();
            if prev.is_none() {
                excluded.insert(r.frame_index);
            }
            k += 1;
        };
        let t = Instant::now();
        let mut n = 0;
        while t.elapsed() < Duration::from_secs(10) {
            step(&mut g, &mut c);
            g.drain_timings();
            n += 1;
            if n > 100 && t.elapsed() > Duration::from_secs(2) && clk.warm() {
                break;
            }
        }
        let warm = clk.warm();
        let t0 = clk.now();
        let t = Instant::now();
        let mut got = Vec::new();
        while t.elapsed().as_secs_f64() < secs {
            step(&mut g, &mut c);
            got.extend(g.drain_timings());
        }
        g.finish(gpu);
        let wall = t.elapsed().as_secs_f64() * 1e3;
        got.extend(g.drain_timings());
        let t1 = clk.now();
        let got: Vec<FrameTimings> = got.into_iter().filter(|x| !excluded.contains(&x.frame_index)).collect();
        let busy = got.iter().map(|x| x.gpu_ms_total).sum::<f64>() / wall;
        let group: Vec<f64> = got
            .iter()
            .map(|x| x.passes.iter().filter(|p| p.0 != "bench.ballast").map(|p| p.1).sum::<f64>())
            .collect();
        eprintln!("cull timing {name}: cull_visbuffer p50 {:.4} p99 {:.4} ms, {} frames", pct(&group, 0.5), pct(&group, 0.99), group.len());
        timing.insert(
            name.into(),
            json!({
                "cull_visbuffer_ms": stats(&group), "frames": got.len(), "warm_before_measuring": warm,
                "power": clk.window(t0, t1), "gpu_busy_fraction": busy, "gpu": pass_stats(&got),
                "dispatches_per_frame": got.first().map(|x| x.dispatches),
            }),
        );
    }
    g.timing = stw_render_core::TimingMode::Groups;
    assert!(gpu.take_errors().is_empty(), "{:?}", gpu.take_errors());
    drop(g);

    // High depth complexity: fixed-clusters (10 k clusters, depth complexity 57), static
    // camera, so the previous frame's pyramid is exact. Shows what Hi-Z buys when there
    // is something to hide.
    let (set, vp) = scene::fixed_clusters(1, 10_000, w, h);
    let n = set.headers.len() as u32;
    let mut g = new_graph(gpu, 16);
    let mut c = cull::add_culled_visibility(&mut g, gpu, w, h, n);
    vis::upload_clusters(&mut g, gpu, &set);
    c.set_candidates(&g, gpu, &(0..n).collect::<Vec<_>>());
    BusyPass::import_buffer(&mut g, gpu, TA, 1 << 20);
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "bench.ballast", TA, &[], &[TA], 1 << 20, 2048)));
    let mut fixed = serde_json::Map::new();
    let mut brute_buf = Vec::new();
    for (name, mode) in [("brute_force", CullMode::DrawAll), ("culled", CullMode::FrustumOcclusion)] {
        c.reset_history();
        for f in 0..3 {
            c.set_camera(&g, gpu, vp, glam::Vec3::ZERO, mode, f);
            g.run_frame(gpu).unwrap();
        }
        let buf = vis::read_vis_buffer(&mut g, gpu);
        let st = c.read_stats(&mut g, gpu);
        if mode == CullMode::DrawAll {
            brute_buf = buf.clone();
        }
        let fneg = brute_buf.iter().zip(&buf).filter(|(a, b)| a != b).count();
        let warm = warm_up(&mut g, gpu, clk);
        let t0 = clk.now();
        let (timings, wall) = run_for(&mut g, gpu, if quick { 2.0 } else { 5.0 });
        let t1 = clk.now();
        let group: Vec<f64> = timings[5.min(timings.len())..]
            .iter()
            .map(|x| x.passes.iter().filter(|p| p.0 != "bench.ballast").map(|p| p.1).sum::<f64>())
            .collect();
        let busy = timings.iter().map(|x| x.gpu_ms_total).sum::<f64>() / wall;
        eprintln!("cull fixed_clusters {name}: {st:?}, false negatives {fneg}, p50 {:.4} p99 {:.4}", pct(&group, 0.5), pct(&group, 0.99));
        fixed.insert(
            name.into(),
            json!({ "false_negative_px": fneg, "stats": format!("{st:?}"), "cull_visbuffer_ms": stats(&group),
                    "warm_before_measuring": warm, "power": clk.window(t0, t1), "gpu_busy_fraction": busy }),
        );
    }
    assert!(gpu.take_errors().is_empty(), "{:?}", gpu.take_errors());
    json!({
        "fixed_clusters": fixed,
        "path": "stress-1000mph-100m stand-in: level 447.04 m/s at 100 m AGL over S1-style procedural terrain, 4 px cells, 30 km, all directions",
        "window_frames": [window[0], window[window.len() - 1]],
        "pool_clusters": pool.set.headers.len(), "candidates_max": max_cand, "candidates_mean": mean_cand,
        "history_frames": history, "correctness": correctness, "timing": timing,
    })
}

// ---- depth ladder (render-core-0007) ---------------------------------------------------

fn mode_ladder(gpu: &GpuContext, quick: bool) -> Value {
    use stw_render_core::ladder::{self, LadderConfig};
    let base = LadderConfig::default();
    let configs = [
        ("near_5pct", base),
        ("near_policy", LadderConfig { near_fraction: None, ..base }),
        ("fault_near_1e-6", LadderConfig { near_fraction: Some(1e-6), ..base }),
        ("fault_conventional_near_5pct", LadderConfig { conventional_depth: true, ..base }),
        ("fault_conventional_near_1e-6", LadderConfig { near_fraction: Some(1e-6), conventional_depth: true, ..base }),
        ("fault_f32_subtraction", LadderConfig { f32_subtraction: true, ..base }),
    ];
    let row = |r: &ladder::DecadeResult| {
        json!({ "exponent": r.exponent, "distance_m": r.distance_m, "near_m": r.near_m, "compared_px": r.compared_px,
                "wrong_order_px": r.wrong_order_px, "missing_px": r.missing_px })
    };
    let mut out = serde_json::Map::new();
    for (name, cfg) in configs {
        let res = ladder::run(gpu, &cfg, 1920, 1080);
        let total: u64 = res.iter().map(|r| r.wrong_order_px).sum();
        let missing: u64 = res.iter().map(|r| r.missing_px).sum();
        eprintln!("ladder {name}: depth_order_errors {total}, missing {missing}");
        out.insert(name.into(), json!({ "depth_order_errors": total, "missing_px": missing, "decades": res.iter().map(row).collect::<Vec<_>>() }));
    }
    // Smallest separation (relative to distance) that resolves with no error, per decade.
    let seps: Vec<f64> = (2..=16).map(|k| 10f64.powf(-(k as f64) / 2.0)).collect();
    let mut sweep = serde_json::Map::new();
    let sweep_cfgs = [
        ("reversed_near_5pct", base),
        ("reversed_near_1e-6", LadderConfig { near_fraction: Some(1e-6), ..base }),
        ("conventional_near_5pct", LadderConfig { conventional_depth: true, ..base }),
        ("conventional_near_1e-6", LadderConfig { near_fraction: Some(1e-6), conventional_depth: true, ..base }),
    ];
    let (sw, sh) = if quick { (240, 135) } else { (480, 270) };
    for (name, cfg) in sweep_cfgs {
        // Separations run from 0.1 down; the floor is the last one before the first failure.
        let mut floor: Vec<Option<f64>> = vec![None; 13];
        let mut alive = [true; 13];
        for &s in &seps {
            let res = ladder::run(gpu, &LadderConfig { separation: s, ..cfg }, sw, sh);
            for (k, r) in res.iter().enumerate() {
                if alive[k] && r.wrong_order_px == 0 && r.missing_px == 0 {
                    floor[k] = Some(s);
                } else {
                    alive[k] = false;
                }
            }
        }
        let exps: Vec<i32> = ladder::DECADES.rev().collect();
        eprintln!("ladder sweep {name}: {:?}", floor);
        sweep.insert(name.into(), json!({ "exponents": exps, "smallest_resolved_separation": floor }));
    }
    out.insert("separation_sweep".into(), json!({ "resolution": [sw, sh], "separations": seps, "configs": sweep }));
    Value::Object(out)
}

// ---- raster path experiment (render-core-0005, open question 10) ------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum ExpKind {
    /// Library path: non-indexed, 384 vertex invocations per cluster.
    NonIndexed,
    /// Same, fragment shader without the atomic (diagnostic).
    NoAtomic,
    /// One instanced indexed draw with a shared 384-index list (heightfield only).
    Inst,
    /// One indexed draw per cluster through multi-draw indirect.
    Mdi,
}

struct ExpClear;
impl stw_render_core::Pass for ExpClear {
    fn desc(&self) -> stw_render_core::PassDesc {
        stw_render_core::PassDesc { name: "exp.clear", kind: stw_render_core::PassKind::Copy, reads: &[], writes: &[vis::VIS_BUFFER], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut stw_render_core::PassContext) {
        let r = ctx.resources;
        ctx.encoder().clear_buffer(r.buffer(vis::VIS_BUFFER), 0, None);
    }
}

struct ExpRaster {
    kind: ExpKind,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    bind: Option<(u64, wgpu::BindGroup)>,
    index: wgpu::Buffer,
    cmds: wgpu::Buffer,
    count: wgpu::Buffer,
    clusters: u32,
}

impl ExpRaster {
    fn new(gpu: &GpuContext, kind: ExpKind, set: &vis::ClusterSet) -> Self {
        use wgpu::util::DeviceExt;
        let main = gpu.shader_module("vis_raster", stw_render_core::spirv::VIS_RASTER);
        let exp = gpu.shader_module("vis_raster_exp", stw_render_core::spirv::VIS_RASTER_EXP);
        let (vm, fm) = match kind {
            ExpKind::NonIndexed => (&main, &main),
            ExpKind::NoAtomic => (&main, &exp),
            _ => (&exp, &exp),
        };
        let (vs, fs) = match kind {
            ExpKind::NonIndexed => ("vs_main", "fs_main"),
            ExpKind::NoAtomic => ("vs_main", "fs_noatomic"),
            ExpKind::Inst => ("vs_indexed_inst", "fs_prim"),
            ExpKind::Mdi => ("vs_indexed_mdi", "fs_prim"),
        };
        let entry = |b, ty| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: if b == 5 { wgpu::ShaderStages::FRAGMENT } else { wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT },
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, ro),
                entry(2, ro),
                entry(3, ro),
                entry(4, ro),
                entry(5, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("exp.raster"),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: vm, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: fm, entry_point: Some(fs), compilation_options: Default::default(), targets: &[] }),
            multiview_mask: None,
            cache: None,
        });
        // Index lists: shared (first cluster's topology) or every cluster's, as u16 local indices.
        let unpack = |t: u32| [(t & 0xff) as u16, ((t >> 8) & 0xff) as u16, ((t >> 16) & 0xff) as u16];
        let idx: Vec<u16> = match kind {
            ExpKind::Inst => {
                let h = set.headers[0];
                set.triangles[h.index_offset as usize..(h.index_offset + h.triangle_count) as usize].iter().flat_map(|&t| unpack(t)).collect()
            }
            _ => set.triangles.iter().flat_map(|&t| unpack(t)).collect(),
        };
        let index = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("exp.index"),
            contents: bytemuck::cast_slice(&idx),
            usage: wgpu::BufferUsages::INDEX,
        });
        let cmds: Vec<[u32; 5]> = set
            .headers
            .iter()
            .enumerate()
            .map(|(c, h)| [h.triangle_count * 3, 1, h.index_offset * 3, h.vertex_offset, c as u32])
            .collect();
        let cmds = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("exp.cmds"),
            contents: bytemuck::cast_slice(&cmds),
            usage: wgpu::BufferUsages::INDIRECT,
        });
        let n = set.headers.len() as u32;
        let count = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("exp.count"),
            contents: bytemuck::cast_slice(&[n]),
            usage: wgpu::BufferUsages::INDIRECT,
        });
        Self { kind, pipeline, bgl, bind: None, index, cmds, count, clusters: n }
    }
}

impl stw_render_core::Pass for ExpRaster {
    fn desc(&self) -> stw_render_core::PassDesc {
        use stw_render_core::{DepthTarget, PassKind, RasterTargets};
        stw_render_core::PassDesc {
            name: "exp.raster",
            kind: PassKind::Raster(RasterTargets { color: &[], depth: Some(DepthTarget { id: vis::VIS_DEPTH, clear: Some(0.0) }) }),
            reads: &[vis::FRAME_UNIFORMS, vis::FRAME_ANCHORS, vis::CLUSTER_HEADERS, vis::CLUSTER_VERTICES, vis::CLUSTER_TRIANGLES, vis::VIS_BUFFER],
            writes: &[vis::VIS_BUFFER],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut stw_render_core::PassContext) {
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let ids = [vis::FRAME_UNIFORMS, vis::FRAME_ANCHORS, vis::CLUSTER_HEADERS, vis::CLUSTER_VERTICES, vis::CLUSTER_TRIANGLES, vis::VIS_BUFFER];
            let entries: Vec<wgpu::BindGroupEntry> =
                ids.iter().enumerate().map(|(i, id)| wgpu::BindGroupEntry { binding: i as u32, resource: r.binding(*id) }).collect();
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.bgl, entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut p = ctx.raster();
        p.set_pipeline(&self.pipeline);
        p.set_bind_group(0, bg, &[]);
        match self.kind {
            ExpKind::NonIndexed | ExpKind::NoAtomic => p.draw(0..vis::MAX_TRIANGLES * 3, 0..self.clusters),
            ExpKind::Inst => {
                p.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
                p.draw_indexed(0..vis::MAX_TRIANGLES * 3, 0, 0..self.clusters);
            }
            ExpKind::Mdi => {
                p.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
                p.multi_draw_indexed_indirect_count(&self.cmds, 0, &self.count, 0, self.clusters);
            }
        }
    }
}

fn mode_rasterexp(clk: &ClockSampler, quick: bool) -> Value {
    let extra = wgpu::Features::PRIMITIVE_INDEX | wgpu::Features::INDIRECT_FIRST_INSTANCE;
    let gpu = GpuContext::new(&stw_render_core::ContextDesc {
        required: stw_render_core::REQUIRED_FEATURES | extra,
        ..stw_render_core::ContextDesc::reference()
    })
    .expect("reference device with PRIMITIVE_INDEX and INDIRECT_FIRST_INSTANCE");
    let (w, h) = (1920u32, 1080u32);
    let secs = if quick { 2.0 } else { 6.0 };
    let mut out = serde_json::Map::new();
    let scenes = [("terrain_4px", scene::terrain_grid(w, h, 4.0, 30_000.0)), ("fixed_clusters", scene::fixed_clusters(1, 10_000, w, h))];
    for (sname, (set, vp)) in scenes {
        let mut reference_hash = None;
        let mut rows = serde_json::Map::new();
        // Two interleaved rounds per variant.
        for round in 0..2 {
            for kind in [ExpKind::NonIndexed, ExpKind::NoAtomic, ExpKind::Inst, ExpKind::Mdi] {
                if kind == ExpKind::Inst && sname != "terrain_4px" {
                    continue;
                }
                let mut g = new_graph(&gpu, 8);
                vis::create_resources(&mut g, &gpu, w, h);
                vis::upload_clusters(&mut g, &gpu, &set);
                vis::write_uniforms(&g, &gpu, vp, w, h, 0);
                register_pass(&mut g, Box::new(ExpClear));
                register_pass(&mut g, Box::new(ExpRaster::new(&gpu, kind, &set)));
                g.run_frame(&gpu).unwrap();
                let buf = vis::read_vis_buffer(&mut g, &gpu);
                let errs = gpu.take_errors();
                assert!(errs.is_empty(), "{kind:?}: {errs:?}");
                let hsh = vis::hash(&buf);
                if kind == ExpKind::NonIndexed {
                    reference_hash = Some(hsh);
                }
                BusyPass::import_buffer(&mut g, &gpu, TA, 1 << 20);
                register_pass(&mut g, Box::new(BusyPass::new(&gpu, "bench.ballast", TA, &[], &[TA], 1 << 20, 2048)));
                let warm = warm_up(&mut g, &gpu, clk);
                let t0 = clk.now();
                let (timings, _) = run_for(&mut g, &gpu, secs);
                let t1 = clk.now();
                let ms: Vec<f64> = timings.iter().skip(5).filter_map(|t| t.passes.iter().find(|p| p.0 == "exp.raster").map(|p| p.1)).collect();
                let row = json!({
                    "raster_ms": stats(&ms), "same_as_nonindexed": Some(hsh) == reference_hash || kind == ExpKind::NoAtomic,
                    "warm": warm, "power": clk.window(t0, t1),
                });
                eprintln!("rasterexp {sname} {kind:?} round {round}: p50 {:.4} {}", pct(&ms, 0.5), row["same_as_nonindexed"]);
                rows.insert(format!("{kind:?}_r{round}"), row);
            }
        }
        rows.insert("clusters".into(), json!(set.headers.len()));
        rows.insert("triangles".into(), json!(set.triangle_count()));
        out.insert(sname.into(), Value::Object(rows));
    }
    assert!(gpu.take_errors().is_empty(), "{:?}", gpu.take_errors());
    Value::Object(out)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_else(|| "all".into());
    let quick = args.iter().any(|a| a == "--quick");
    let tag = args.iter().position(|a| a == "--tag").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "dev".into());
    if let Some(n) = args.iter().position(|a| a == "--fif").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()) {
        FIF.store(n, Ordering::Relaxed);
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/render-core").join(&tag);
    std::fs::create_dir_all(&dir).unwrap();

    let gpu = GpuContext::headless().expect("reference device");
    let clk = ClockSampler::start();
    // Is the gpu-lock owner one of our ancestors?
    let owner: Option<u32> = std::fs::read_to_string("/tmp/stw-gpu.lock.owner")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|p| p.parse().ok()));
    let mut pid = std::process::id();
    let mut lock_held = false;
    while pid > 1 && !lock_held {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        pid = stat.rsplit(')').next().and_then(|r| r.split_whitespace().nth(1)).and_then(|p| p.parse().ok()).unwrap_or(0);
        lock_held = Some(pid) == owner;
    }
    let mut out = json!({
        "tag": tag, "quick": quick,
        "adapter": format!("{} ({})", gpu.adapter_info.name, gpu.adapter_info.driver_info),
        "gpu_lock_parent": lock_held,
        "loadavg_start": loadavg(),
        "clock_mode": "unlocked",
        "max_frames_in_flight": FIF.load(Ordering::Relaxed),
    });
    let run_mode = |m: &str| mode == "all" || mode == m;
    if run_mode("timer") {
        out["timer"] = mode_timer(&gpu, &clk, quick);
        eprintln!("timer: {}", out["timer"]);
    }
    if run_mode("record") {
        out["record"] = mode_record(&gpu, &clk, quick);
        eprintln!("record: {}", out["record"]);
    }
    if run_mode("vis") {
        out["vis"] = mode_vis(&gpu, &clk, quick, &dir);
        eprintln!("vis: {}", out["vis"]);
    }
    if run_mode("cull") {
        out["cull"] = mode_cull(&gpu, &clk, quick, &dir);
        eprintln!("cull: {}", out["cull"]);
    }
    if run_mode("ladder") {
        out["ladder"] = mode_ladder(&gpu, quick);
    }
    if mode == "rasterexp" {
        out["rasterexp"] = mode_rasterexp(&clk, quick);
    }
    out["loadavg_end"] = json!(loadavg());
    let path = dir.join("results.json");
    std::fs::write(&path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    eprintln!("wrote {}", path.display());
}
