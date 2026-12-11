//! `bench`: the headless runner (bench/README.md).
//!
//! ```sh
//! cargo build --release -p stw-bench
//! target/release/bench quick --layer flight-camera     # about 60 s budget, agent inner loop
//! target/release/bench full --layer render-core        # every golden path, every segment
//! target/release/bench idle-detect --runs 10           # bench.idle_detect_rate
//! target/release/bench poses                           # pose hashes only (no GPU)
//! ```
//! Options: `--no-lock` (perf: null, invalid), `--ballast-ms B` (default 3.0), `--fif N`
//! frames in flight (default 6), `--task ID`, `--starve-ms S`.
//! The binary takes the exclusive GPU lock itself; under `tools/gpu-lock <cmd>` it uses
//! the parent's lock. One `stw.scorecard/1` line per run is appended and fsynced to
//! `out/scorecards.jsonl`; per-frame records stream to `out/<run_id>/frames.jsonl`.
//! Exit codes: 0 pass, 1 over budget, 2 invalid run.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use stw_bench::cond::{self, MAX_LOAD, Sampler};
use stw_bench::manifest::{self, PathEntry, hash_hex, pose_hash_of, segment_frames};
use stw_bench::play::{self, Block, FrameRec, FramesWriter, Played, Scene, group_stats, pass_stats};
use stw_bench::standin::SOURCE as TERRAIN_SOURCE;
use stw_bench::stats::{pct, round4};
use stw_flight_camera::interactive::InputScript;
use stw_flight_camera::speed::R_MAX;
use stw_flight_camera::surface::by_name;
use stw_flight_camera::{Band, PathFile, PlanetShape, Sphere, evaluate_path_with};
use stw_render_core::{GpuContext, scene as rc_scene, vis};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GATE_MS: f64 = 10.0;
const BUSY_MIN: f64 = 0.90;
const FULL_RES: (u32, u32) = (1920, 1080);

struct Opts {
    mode: String,
    layer: Option<String>,
    task: Option<String>,
    no_lock: bool,
    ballast_ms: f64,
    fif: usize,
    runs: usize,
    starve_ms: f64,
}

fn parse_args() -> Opts {
    let a: Vec<String> = std::env::args().collect();
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    Opts {
        mode: a.get(1).cloned().unwrap_or_else(|| "help".into()),
        layer: val("--layer"),
        task: val("--task"),
        no_lock: a.iter().any(|x| x == "--no-lock"),
        ballast_ms: val("--ballast-ms").and_then(|s| s.parse().ok()).unwrap_or(3.0),
        fif: val("--fif").and_then(|s| s.parse().ok()).unwrap_or(6),
        runs: val("--runs").and_then(|s| s.parse().ok()).unwrap_or(10),
        starve_ms: val("--starve-ms").and_then(|s| s.parse().ok()).unwrap_or(5.0),
    }
}

fn repo_root() -> PathBuf {
    manifest::bench_dir().join("..")
}

/// Appends one line and fsyncs (rule 11).
fn append_line(path: &Path, v: &Value) {
    let mut f = OpenOptions::new().create(true).append(true).open(path).expect("scorecards.jsonl");
    writeln!(f, "{v}").expect("write scorecard");
    f.sync_all().expect("fsync scorecard");
}

fn depth_hash(buf: &[u64]) -> u64 {
    // Depth bits only: the cluster index in the low word depends on the order in which
    // GPU workgroups claim pool slots, which is not deterministic.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in buf {
        for b in ((v >> 32) as u32).to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// False-colour visibility image: hue from the cluster id, brightness from depth.
fn vis_rgb(buf: &[u64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len() * 3);
    for &v in buf {
        if v == 0 {
            out.extend([12, 14, 20]);
            continue;
        }
        let cluster = (v as u32) >> 7;
        let depth = f32::from_bits((v >> 32) as u32).max(1e-12);
        let lum = ((depth.log10() + 7.0) / 6.0).clamp(0.2, 1.0);
        let hc = cluster.wrapping_mul(0x9e37_79b1) ^ (cluster >> 15);
        for s in [0, 8, 16] {
            out.push(((((hc >> s) & 255) as f32 * 0.55 + 90.0) * lum).min(255.0) as u8);
        }
    }
    out
}

fn write_ppm(path: &Path, rgb: &[u8], w: u32, h: u32) {
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.extend_from_slice(rgb);
    std::fs::write(path, out).expect("write ppm");
}

/// Contact sheet of equally sized images, 3 per row. Returns (rgb, width, height).
fn contact(images: &[Vec<u8>], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let cols = (images.len() as u32).clamp(1, 3);
    let rows = (images.len() as u32).div_ceil(cols);
    let sw = w * cols;
    let mut out = vec![0u8; (sw * h * rows * 3) as usize];
    for (k, img) in images.iter().enumerate() {
        let (cx, cy) = (k as u32 % cols, k as u32 / cols);
        for y in 0..h {
            let src = (y * w * 3) as usize;
            let dst = (((cy * h + y) * sw + cx * w) * 3) as usize;
            out[dst..dst + (w * 3) as usize].copy_from_slice(&img[src..src + (w * 3) as usize]);
        }
    }
    (out, sw, h * rows)
}

/// One measured playback with its conditions verdict.
struct Measured {
    played: Played,
    clock: cond::ClockSummary,
    invalid: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn measure(scene: &mut Scene, gpu: &GpuContext, path: &PathFile, entry: &PathEntry, sampler: &Sampler, blocks: &[Block], starve_ms: f64, out: &mut FramesWriter) -> Measured {
    let warm = segment_frames(path, &entry.warm_segment);
    let played = play::play(scene, gpu, path, sampler, &warm, blocks, starve_ms, out);
    let window_s: f64 = played.windows.iter().map(|w| w.1 - w.0).sum();
    let clock = cond::clock_summary(&sampler.in_windows(&played.windows), window_s);
    let mut invalid = Vec::new();
    if !sampler.running() {
        invalid.push("no_power_sampler".to_string());
    }
    if !played.warm_ok {
        invalid.push("clock_never_warm".into());
    }
    if !clock.clock_ok {
        invalid.push("clock_not_ok".into());
    }
    if played.busy.iter().any(|&b| b < BUSY_MIN) {
        invalid.push("gpu_starved".into());
    }
    let expected: usize = blocks.iter().map(|b| b.frames.len()).sum();
    if played.frames.len() * 100 < expected * 99 {
        invalid.push("timings_dropped".into());
    }
    Measured { played, clock, invalid }
}

fn band_name(b: Band) -> String {
    format!("{b:?}")
}

/// Scorecard `perf.paths.<name>` block.
fn path_perf(entry: &PathEntry, path: &PathFile, m: &Measured) -> Value {
    let all: Vec<&FrameRec> = m.played.frames.iter().collect();
    let mut segs = serde_json::Map::new();
    for s in &path.segments {
        let r: Vec<&FrameRec> = all.iter().copied().filter(|r| r.segment == s.name).collect();
        if !r.is_empty() {
            segs.insert(s.name.clone(), group_stats(&r));
        }
    }
    let mut bands = serde_json::Map::new();
    for b in [Band::B0, Band::B1, Band::B2, Band::B3, Band::B4, Band::B5, Band::B6] {
        let r: Vec<&FrameRec> = all.iter().copied().filter(|r| r.band == b).collect();
        if !r.is_empty() {
            bands.insert(band_name(b), group_stats(&r));
        }
    }
    let mut v = group_stats(&all);
    v["terrain_source"] = json!(TERRAIN_SOURCE);
    v["path_file_hash"] = json!(hash_hex(path.content_hash));
    v["segments"] = Value::Object(segs);
    v["bands"] = Value::Object(bands);
    v["passes_ms"] = pass_stats(&all);
    v["repeats"] = json!(m.played.busy.len());
    v["gpu_busy_frac"] = json!(m.played.busy.iter().map(|b| round4(*b)).collect::<Vec<_>>());
    v["ballast_ms_p50"] = round4(pct(&all.iter().map(|r| r.ballast_ms).collect::<Vec<_>>(), 0.5));
    v["warmup_s"] = round4(m.played.warm_s);
    v["clock"] = m.clock.json.clone();
    v["invalid_reasons"] = json!(m.invalid);
    v["dropped_timings"] = json!(m.played.dropped_timings);
    v["guard_violations"] = json!(m.played.guard_violations);
    let _ = entry;
    v
}

fn metric(value: f64, unit: &str, threshold: f64, pass: bool) -> Value {
    json!({"value": round4(value), "unit": unit, "threshold": threshold, "pass": pass})
}

/// Data-accuracy metrics the bench computes from flight-camera's public API.
fn flight_metrics(entry: &PathEntry, path: &PathFile, phys: &mut serde_json::Map<String, Value>) {
    let terrain = entry.terrain(path);
    let frames = segment_frames(path, "stress");
    let st: Vec<_> = frames.iter().map(|&n| evaluate_path_with(path, n, &terrain)).collect();
    let vod_err = st.iter().map(|s| (s.v_over_d / R_MAX - 1.0).abs()).fold(0.0, f64::max);
    let agl_err = st.iter().map(|s| (s.d_raw_m - 100.0).abs()).fold(0.0, f64::max);
    phys.insert("flight.stress_v_over_d_err".into(), metric(vod_err, "rel", 0.02, vod_err <= 0.02));
    let mut agl = metric(agl_err, "m", 10.0, agl_err <= 10.0);
    agl["note"] = json!(format!("AGL over {TERRAIN_SOURCE}, not real terrain"));
    phys.insert("flight.stress_agl_err_m".into(), agl);
    let script_path = manifest::bench_dir().join("scenes/flight-camera/cliff-dive.input");
    if let Ok(text) = std::fs::read_to_string(&script_path)
        && let Ok(script) = InputScript::parse(&text)
    {
        let planet: Arc<dyn PlanetShape> = Arc::new(Sphere::EARTH);
        if let Some(surface) = by_name(&script.surface, planet.clone()) {
            let states = script.replay(planet, surface.as_ref());
            let max = states.iter().map(|s| s.v_over_d).fold(0.0, f64::max);
            phys.insert("flight.v_over_d_max_interactive".into(), metric(max, "1/s", R_MAX, max <= R_MAX * (1.0 + 1e-12)));
        }
    }
}

/// `render.vis_mismatch_frac` on `bench/scenes/render-core/fixed-clusters` at `scale`.
fn vis_mismatch(gpu: &GpuContext, scale: u32, dir: &Path) -> Value {
    let (w, h) = (FULL_RES.0 / scale, FULL_RES.1 / scale);
    let (set, view_proj) = rc_scene::fixed_clusters(1, 10_000, w, h);
    let mut g = stw_render_core::FrameGraph::new(gpu, 8);
    vis::add_visibility(&mut g, gpu, w, h);
    vis::upload_clusters(&mut g, gpu, &set);
    vis::write_uniforms(&g, gpu, view_proj, w, h, 0);
    g.run_frame(gpu).expect("frame");
    let a = vis::read_vis_buffer(&mut g, gpu);
    let (reference, _) = vis::cpu_reference(&set, view_proj, w, h);
    let c = vis::compare(&a, &reference, w, h);
    write_ppm(&dir.join("fixed-clusters.ppm"), &vis_rgb(&a), w, h);
    let mut m = metric(c.mismatch_frac(), "frac", 0.001, c.mismatch_frac() <= 0.001);
    m["resolution"] = json!([w, h]);
    m["compared_px"] = json!(c.compared);
    m
}

/// Layer physics tests (`layers/<id>/tests/physics.rs`), when the layer has them.
fn layer_physics_tests(layer: &str, phys: &mut serde_json::Map<String, Value>) -> Value {
    let test = repo_root().join("layers").join(layer).join("tests/physics.rs");
    if !test.is_file() {
        return json!("none: layer has no tests/physics.rs");
    }
    let pkg = format!("stw-{layer}");
    let out = std::process::Command::new("cargo")
        .args(["test", "--release", "-q", "-p", &pkg, "--test", "physics", "--", "--nocapture"])
        .current_dir(repo_root())
        .output();
    match out {
        Ok(o) => {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim())
                    && let Some(name) = v.get("metric").and_then(|m| m.as_str())
                {
                    phys.insert(name.to_string(), v.clone());
                }
            }
            json!(if o.status.success() { "pass" } else { "fail" })
        }
        Err(e) => json!(format!("error: {e}")),
    }
}

struct Run {
    run_id: String,
    dir: PathBuf,
    t_start: Instant,
}

fn new_run(tag: &str) -> Run {
    let commit = cond::git_info()["commit"].as_str().unwrap_or("nogit").to_string();
    let run_id = format!("{}-{commit}-{tag}-{}", cond::utc_now(), std::process::id());
    let dir = repo_root().join("out").join(&run_id);
    std::fs::create_dir_all(&dir).expect("out dir");
    Run { run_id, dir, t_start: Instant::now() }
}

fn cmd_poses() -> i32 {
    let m = manifest::load();
    for e in &m.path {
        let path = e.load_path();
        let all: Vec<u64> = (0..manifest::played_frames(&path)).collect();
        let a = hash_hex(pose_hash_of(&path, &all));
        let d = hash_hex(pose_hash_of(&path, &e.determinism_frames));
        let ok = a == e.pose_hash_all && d == e.pose_hash_det;
        println!("{:<24} all {a}  det {d}  {}", e.name, if ok { "matches paths.toml" } else { "DIFFERS from paths.toml" });
    }
    0
}

fn cmd_bench(o: &Opts) -> i32 {
    let quick = o.mode == "quick";
    let layer = o.layer.clone().unwrap_or_else(|| "none".into());
    let lock = cond::acquire_lock(o.no_lock, &format!("{} --layer {layer}", o.mode));
    let run = new_run(&o.mode);
    let load_start = cond::loadavg_1m();
    let (compute0, graphics0) = cond::gpu_processes();
    let sampler = Sampler::start(&run.dir.join("gpu_samples.jsonl"));
    let gpu = GpuContext::headless().expect("reference GPU");
    let man = manifest::load();
    let mut frames_out = FramesWriter::create(&run.dir.join("frames.jsonl"));
    let mut invalid: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if !lock.held() {
        invalid.push("no_gpu_lock".into());
    }
    let (w, h) = FULL_RES;
    let stress = man.path.iter().find(|e| e.quick_segment.is_some()).expect("a path with quick_segment");
    let stress_path = stress.load_path();

    // Determinism (3 frames): pose hash against paths.toml, image depth hash twice.
    let mut stress_scene = Scene::new(&gpu, stress.terrain(&stress_path), w, h, o.ballast_ms, o.fif);
    let det_pose = hash_hex(pose_hash_of(&stress_path, &stress.determinism_frames));
    let mut img_a = Vec::new();
    let mut img_b = Vec::new();
    let mut drawn = Vec::new();
    let mut dropped_clusters = 0;
    let mut full_images = Vec::new();
    for &n in &stress.determinism_frames {
        let (a, d, x) = stress_scene.render_and_read(&gpu, &stress_path, n);
        let (b, _, _) = stress_scene.render_and_read(&gpu, &stress_path, n);
        img_a.push(depth_hash(&a));
        img_b.push(depth_hash(&b));
        drawn.push(d);
        dropped_clusters += x;
        if !quick {
            full_images.push(vis_rgb(&a));
        }
    }
    let fold = |v: &[u64]| v.iter().fold(0u64, |h, x| h.rotate_left(5) ^ x);
    let image_ok = img_a == img_b;
    let pose_ok = det_pose == stress.pose_hash_det;
    let determinism = json!({
        "frames": stress.determinism_frames,
        "pose_hash": det_pose, "pose_expected": stress.pose_hash_det,
        "image_depth_hash": hash_hex(fold(&img_a)), "image_depth_hash_repeat": hash_hex(fold(&img_b)),
        "image_expected": null,
        "clusters_drawn": drawn, "clusters_dropped": dropped_clusters,
        "pass": pose_ok && image_ok,
    });

    // Physics and data-accuracy metrics for the layer.
    let mut phys = serde_json::Map::new();
    let physics_tests = layer_physics_tests(&layer, &mut phys);
    if layer == "flight-camera" {
        flight_metrics(stress, &stress_path, &mut phys);
    }
    if layer == "render-core" {
        phys.insert("render.vis_mismatch_frac".into(), vis_mismatch(&gpu, if quick { 2 } else { 1 }, &run.dir));
    }

    // Images: quick uses 50% resolution (never timed); full uses the full-resolution frames.
    let (iw, ih, mut images) = if quick {
        let mut half = Scene::new(&gpu, stress.terrain(&stress_path), w / 2, h / 2, 0.0, 3);
        let imgs: Vec<Vec<u8>> = stress.determinism_frames.iter().map(|&n| vis_rgb(&half.render_and_read(&gpu, &stress_path, n).0)).collect();
        (w / 2, h / 2, imgs)
    } else {
        (w, h, full_images)
    };

    // Perf (rules 3 to 9), only with the exclusive lock.
    let mut scene = Some(stress_scene);
    let mut perf_paths = serde_json::Map::new();
    let mut all_frames: Vec<FrameRec> = Vec::new();
    let mut busy_all: Vec<f64> = Vec::new();
    let mut clock_json = Value::Null;
    let mut windows_s = 0.0;
    if lock.held() {
        let mut jobs: Vec<(&PathEntry, PathFile, Vec<Block>)> = Vec::new();
        if quick {
            let seg = stress.quick_segment.clone().unwrap();
            let frames = segment_frames(&stress_path, &seg);
            let blocks = (1..=2).map(|r| Block { name: format!("{seg}#{r}"), frames: frames.clone() }).collect();
            jobs.push((stress, stress.load_path(), blocks));
        } else {
            for e in &man.path {
                let p = e.load_path();
                let blocks = p
                    .segments
                    .iter()
                    .filter(|s| s.name != e.warm_segment)
                    .map(|s| Block { name: s.name.clone(), frames: segment_frames(&p, &s.name) })
                    .collect();
                jobs.push((e, p, blocks));
            }
        }
        for (e, p, blocks) in jobs {
            let mut sc = match scene.take() {
                Some(s) if e.name == stress.name => s,
                _ => Scene::new(&gpu, e.terrain(&p), w, h, o.ballast_ms, o.fif),
            };
            let m = measure(&mut sc, &gpu, &p, e, &sampler, &blocks, 0.0, &mut frames_out);
            for r in &m.invalid {
                if !invalid.contains(r) {
                    invalid.push(r.clone());
                }
            }
            windows_s += m.played.windows.iter().map(|w| w.1 - w.0).sum::<f64>();
            busy_all.extend(&m.played.busy);
            clock_json = m.clock.json.clone();
            perf_paths.insert(e.name.clone(), path_perf(e, &p, &m));
            if !quick && e.name != stress.name {
                // Images after timing (blocking readbacks).
                images.extend(e.determinism_frames.iter().map(|&n| vis_rgb(&sc.render_and_read(&gpu, &p, n).0)));
            }
            all_frames.extend(m.played.frames);
        }
    }
    let (sheet, sw, sh) = contact(&images, iw, ih);
    write_ppm(&run.dir.join("contact.ppm"), &sheet, sw, sh);
    let load_end = cond::loadavg_1m();
    let (compute1, graphics1) = cond::gpu_processes();
    let mut other: Vec<String> = compute0.into_iter().chain(compute1).collect();
    other.sort();
    other.dedup();
    if !other.is_empty() {
        invalid.push("other_gpu_compute".into());
    }
    let cpu_valid = load_start <= MAX_LOAD && load_end <= MAX_LOAD;
    if !cpu_valid {
        warnings.push("cpu_loaded".into());
    }
    if !determinism["pass"].as_bool().unwrap_or(false) {
        invalid.push("determinism_failed".into());
    }
    if dropped_clusters > 0 {
        warnings.push("standin_pool_overflow".into());
    }
    let mut gfx: Vec<String> = graphics0.into_iter().chain(graphics1).collect();
    gfx.sort();
    gfx.dedup();

    // Gate check on valid numbers (CPU only when cpu_valid).
    let all: Vec<&FrameRec> = all_frames.iter().collect();
    let gpu_p99 = pct(&all.iter().map(|r| r.gpu_ms).collect::<Vec<_>>(), 0.99);
    let cpu_p99 = pct(&all.iter().map(|r| r.cpu_ms).collect::<Vec<_>>(), 0.99);
    let frame_p99 = pct(&all.iter().map(|r| r.frame_ms()).collect::<Vec<_>>(), 0.99);
    let over_budget = perf_paths.values().any(|p| {
        p["gpu_ms"]["p99"].as_f64().unwrap_or(0.0) > GATE_MS || (cpu_valid && p["cpu_ms"]["p99"].as_f64().unwrap_or(0.0) > GATE_MS)
    });
    let wall_s = run.t_start.elapsed().as_secs_f64();
    let valid = invalid.is_empty();
    let perf = if lock.held() && !perf_paths.is_empty() {
        json!({
            "resolution": [w, h], "render_scale": 1.0,
            "paths": perf_paths,
            "gpu_ms_p99": round4(gpu_p99), "cpu_ms_p99": round4(cpu_p99), "frame_ms_p99": round4(frame_p99),
            "p99_indicative": quick,
        })
    } else {
        Value::Null
    };
    let card = json!({
        "schema": "stw.scorecard/1",
        "run_id": run.run_id,
        "valid_for_gate": valid && !quick,
        "invalid_reasons": invalid,
        "warnings": warnings,
        "git": cond::git_info(),
        "task": {"id": o.task, "layer": layer},
        "bench": {"version": VERSION, "mode": o.mode, "paths_version": man.paths_version, "wall_s": round4(wall_s)},
        "machine": cond::machine_info(&gpu.adapter_info),
        "conditions": {
            "gpu_lock": lock.describe(), "lock_wait_s": round4(lock.wait_s()),
            "clock_mode": "unlocked",
            "clock": clock_json, "measured_window_s": round4(windows_s),
            "gpu_busy_frac": busy_all.iter().map(|b| round4(*b)).collect::<Vec<_>>(),
            "loadavg_1m": {"start": load_start, "end": load_end}, "cpu_valid": cpu_valid, "governor": cond::governor(),
            "other_gpu_compute": other, "desktop": {"in_use": null, "gpu_clients": gfx},
            "warmup": "warm segment until P0 >= 2500 MHz for 1 s", "ballast_ms_target": o.ballast_ms,
            "frames_in_flight": o.fif,
        },
        "perf": perf,
        "physics": phys,
        "physics_tests": physics_tests,
        "determinism": determinism,
        "realism": null,
        "artifacts": {"dir": format!("out/{}/", run.run_id)},
    });
    append_line(&repo_root().join("out/scorecards.jsonl"), &card);
    std::fs::write(run.dir.join("scorecard.json"), serde_json::to_string_pretty(&card).unwrap()).expect("scorecard.json");

    // Terminal summary: at most 20 lines.
    println!("bench {} --layer {layer}  run {}", o.mode, run.run_id);
    println!(
        "conditions: lock {}  clock_ok {}  busy {:?}  load {:.1}->{:.1}{}",
        lock.describe(),
        card["conditions"]["clock"]["clock_ok"],
        busy_all.iter().map(|b| (b * 1000.0).round() / 1000.0).collect::<Vec<_>>(),
        load_start,
        load_end,
        if cpu_valid { "" } else { " (cpu_loaded: CPU numbers excluded)" }
    );
    for (name, p) in card["perf"]["paths"].as_object().into_iter().flatten() {
        println!(
            "{name}: gpu p50/p99 {}/{} ms  cpu p50/p99 {}/{} ms  frame p99 {} ms  ({} frames, {})",
            p["gpu_ms"]["p50"], p["gpu_ms"]["p99"], p["cpu_ms"]["p50"], p["cpu_ms"]["p99"], p["frame_ms"]["p99"], p["frames"], TERRAIN_SOURCE
        );
    }
    for (k, v) in phys.iter() {
        println!("{k}: {} {} (pass {})", v["value"], v["unit"].as_str().unwrap_or(""), v["pass"]);
    }
    println!("determinism: pose {}  image repeat {}  clusters drawn {:?}", if pose_ok { "ok" } else { "DIFFERS" }, if image_ok { "ok" } else { "DIFFERS" }, drawn);
    if quick {
        println!("p99 is indicative in quick mode");
    }
    println!("wall {:.1} s (excl. build and {:.1} s lock wait)  invalid {:?}  warnings {:?}", wall_s, lock.wait_s(), invalid, warnings);
    drop(lock);
    if !valid {
        2
    } else if over_budget {
        1
    } else {
        0
    }
}

/// bench.idle_detect_rate: warm normally, then starve the GPU (CPU sleeps per frame).
fn cmd_idle_detect(o: &Opts) -> i32 {
    let lock = cond::acquire_lock(o.no_lock, "idle-detect");
    if !lock.held() {
        eprintln!("idle-detect needs the exclusive GPU lock");
        return 2;
    }
    let run = new_run("idle-detect");
    let sampler = Sampler::start(&run.dir.join("gpu_samples.jsonl"));
    let gpu = GpuContext::headless().expect("reference GPU");
    let man = manifest::load();
    let e = man.path.iter().find(|e| e.quick_segment.is_some()).unwrap();
    let path = e.load_path();
    let mut scene = Scene::new(&gpu, e.terrain(&path), FULL_RES.0, FULL_RES.1, o.ballast_ms, o.fif);
    let mut out = FramesWriter::create(&run.dir.join("frames.jsonl"));
    // The full stress segment (1,000 frames, as one quick-mode repeat): with 300 frames a
    // single 128 ms scheduler stall on the loaded machine pushed the control run to 0.87.
    let frames: Vec<u64> = segment_frames(&path, "stress");
    let mut rows = Vec::new();
    let mut flagged = 0;
    // Run 0 is the control (no starving); runs 1..=N are starved.
    for r in 0..=o.runs {
        let starve = if r == 0 { 0.0 } else { o.starve_ms };
        let blocks = [Block { name: format!("starve{r}"), frames: frames.clone() }];
        let m = measure(&mut scene, &gpu, &path, e, &sampler, &blocks, starve, &mut out);
        let hit = m.invalid.iter().any(|x| x == "gpu_starved" || x == "clock_not_ok");
        if r > 0 && hit {
            flagged += 1;
        }
        let row = json!({"run": r, "starve_ms": starve, "busy": round4(m.played.busy[0]), "clock": m.clock.json, "invalid": m.invalid, "flagged": hit});
        println!("run {r:2} starve {starve} ms: busy {:.3}  clock_ok {}  flagged {hit}", m.played.busy[0], m.clock.clock_ok);
        rows.push(row);
    }
    let rate = flagged as f64 / o.runs as f64;
    let card = json!({
        "schema": "stw.scorecard/1", "run_id": run.run_id, "valid_for_gate": false,
        "invalid_reasons": [], "git": cond::git_info(),
        "bench": {"version": VERSION, "mode": "idle-detect", "paths_version": man.paths_version},
        "machine": cond::machine_info(&gpu.adapter_info),
        "conditions": {"gpu_lock": lock.describe(), "loadavg_1m": cond::loadavg_1m(), "ballast_ms_target": o.ballast_ms, "frames_in_flight": o.fif},
        "perf": null,
        "physics": {"bench.idle_detect_rate": {"value": rate, "unit": "frac", "threshold": 1.0, "pass": flagged == o.runs, "runs": rows}},
        "artifacts": {"dir": format!("out/{}/", run.run_id)},
    });
    append_line(&repo_root().join("out/scorecards.jsonl"), &card);
    println!("bench.idle_detect_rate = {flagged}/{} (control run flagged: {})", o.runs, rows[0]["flagged"]);
    0
}

fn main() {
    let o = parse_args();
    let code = match o.mode.as_str() {
        "quick" | "full" => cmd_bench(&o),
        "idle-detect" => cmd_idle_detect(&o),
        "poses" => cmd_poses(),
        _ => {
            eprintln!("usage: bench quick|full --layer <id> [--no-lock] [--task ID] | bench idle-detect [--runs N] | bench poses");
            2
        }
    };
    std::process::exit(code);
}
