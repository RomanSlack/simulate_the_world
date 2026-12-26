//! `bench`: the headless runner (bench/README.md).
//!
//! ```sh
//! cargo build --release -p stw-bench
//! target/release/bench quick --layer flight-camera     # about 60 s budget, agent inner loop
//! target/release/bench full --layer render-core        # every golden path, every segment
//! target/release/bench idle-detect --runs 10           # bench.idle_detect_rate
//! target/release/bench poses                           # pose hashes only (no GPU)
//! target/release/bench compare A B                     # interleaved A/B with a verdict
//! target/release/bench det [--software]                # determinism hashes only
//! ```
//! Options: `--no-lock` (perf: null, invalid), `--ballast-ms B` (default 3.0), `--fif N`
//! frames in flight (default 6), `--task ID`, `--starve-ms S`, `--inject-ms X` (adds a
//! busy pass that counts in `gpu_ms`: the A/B self-test's fake regression).
//! `compare` options: `--pairs N` (default 20), `--frames F` per block (default 200),
//! `--lead L` unmeasured frames before each block (default 30), `--threshold-pct T`
//! (default 2.0: A/A effects vary 0.8% run to run, see bench/README.md), `--no-fresh`
//! (keep one scene per arm instead of rebuilding it every other block; see
//! bench/README.md for why fresh is the default). An arm is a bench binary path, `self`,
//! or a git revision (built into
//! `$STW_DATA/bench/revs/`), optionally followed by extra arguments in the same quoted
//! string, e.g. `bench compare main "target/release/bench --inject-ms 0.3"`.
//! The binary takes the exclusive GPU lock itself; under `tools/gpu-lock <cmd>` it uses
//! the parent's lock. One `stw.scorecard/1` line per run is appended and fsynced to
//! `out/scorecards.jsonl`; per-frame records stream to `out/<run_id>/frames.jsonl`.
//! Exit codes: 0 pass, 1 over budget or failed physics, 2 invalid run.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use stw_bench::compare::{self as cmp, Series, Verdict};
use stw_bench::cond::{self, MAX_LOAD, Sampler};
use stw_bench::det;
use stw_bench::dive::{self, DiveScene};
use stw_bench::gate;
use stw_bench::manifest::{self, ImagePins, PathEntry, hash_hex, pose_hash_of, segment_frames};
use stw_bench::play::{self, Block, FrameRec, FramesWriter, Played, Scene, group_stats, pass_stats};
use stw_bench::standin::SOURCE as TERRAIN_SOURCE;
use stw_bench::stats::{median, pct, round4};
use stw_flight_camera::interactive::InputScript;
use stw_flight_camera::speed::R_MAX;
use stw_flight_camera::surface::by_name;
use stw_flight_camera::{Band, PathFile, PlanetShape, Sphere, evaluate_path_with};
use stw_render_core::{ContextDesc, GpuContext, scene as rc_scene, vis};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GATE_MS: f64 = 10.0;
const BUSY_MIN: f64 = 0.90;
/// Busy floor for one `bench compare` block (see `cmd_compare`).
const COMPARE_BUSY_MIN: f64 = 0.80;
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
    inject_ms: f64,
    pairs: usize,
    frames: usize,
    lead: usize,
    threshold: f64,
    frames_out: Option<String>,
    software: bool,
    fresh: bool,
    path: Option<String>,
    /// `quick`/`full` on the stand-in scene instead of the Dive engine (bench-0012).
    standin: bool,
    flags: dive::Flags,
    /// `dive::Flags::full_picture` of the path instead of `flags` (needs `--path`).
    full_picture: bool,
    /// (k, n): only the k-th of n equal stretches of the scored frames (needs `--path`), so
    /// that a long path fits several short lock holds.
    part: Option<(usize, usize)>,
    /// Measure also without the exclusive lock; such a run stays invalid.
    indicative: bool,
    /// Also write the scorecard here (complete or not at all).
    card_out: Option<String>,
    gate: gate::Opts,
    pos: Vec<String>,
}

/// Options without a value, and options that take one.
const SWITCHES: [&str; 17] = [
    "--no-lock", "--software", "--no-fresh", "--standin", "--clouds", "--micro", "--trees", "--grass", "--shrubs", "--rock", "--forest", "--taa",
    "--full-picture", "--indicative", "--quick", "--shared", "--list",
];
const VALUED: [&str; 18] = [
    "--layer", "--task", "--ballast-ms", "--fif", "--runs", "--starve-ms", "--inject-ms", "--pairs", "--frames", "--lead", "--threshold-pct",
    "--frames-out", "--path", "--materials", "--part", "--card-out", "--out", "--cap-s",
];

fn number<T: std::str::FromStr>(name: &str, value: Option<String>, default: T) -> Result<T, String> {
    value.map_or(Ok(default), |s| s.parse().map_err(|_| format!("{name} {s:?} is not a number")))
}

/// `k/n`, 1 <= k <= n.
fn parse_part(s: &str) -> Result<(usize, usize), String> {
    let (k, n) = s.split_once('/').and_then(|(k, n)| Some((k.parse().ok()?, n.parse().ok()?))).ok_or_else(|| format!("--part {s:?}: want K/N"))?;
    if k >= 1 && k <= n { Ok((k, n)) } else { Err(format!("--part {s:?}: want 1 <= K <= N")) }
}

/// `a`: the program, the mode, then options and positional arguments. A misspelt option or
/// an unreadable number is an error: the run would silently measure something else.
fn parse_args(a: &[String]) -> Result<Opts, String> {
    // Positional arguments after the mode (compare's A and B), skipping option values.
    let mut pos = Vec::new();
    let mut i = 2;
    while i < a.len() {
        let x = a[i].as_str();
        i += 1;
        if VALUED.contains(&x) {
            if a.get(i).is_none_or(|v| v.starts_with("--")) {
                return Err(format!("{x} needs a value"));
            }
            i += 1;
        } else if x.starts_with("--") {
            if !SWITCHES.contains(&x) {
                return Err(format!("unknown option {x}"));
            }
        } else {
            pos.push(x.to_string());
        }
    }
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let on = |k: &str| a.iter().any(|x| x == k);
    Ok(Opts {
        mode: a.get(1).cloned().unwrap_or_else(|| "help".into()),
        layer: val("--layer"),
        task: val("--task"),
        no_lock: on("--no-lock"),
        ballast_ms: number("--ballast-ms", val("--ballast-ms"), 3.0)?,
        fif: number("--fif", val("--fif"), 6)?,
        runs: number("--runs", val("--runs"), 10)?,
        starve_ms: number("--starve-ms", val("--starve-ms"), 5.0)?,
        inject_ms: number("--inject-ms", val("--inject-ms"), 0.0)?,
        pairs: number("--pairs", val("--pairs"), 20)?,
        frames: number("--frames", val("--frames"), 200)?,
        lead: number("--lead", val("--lead"), 30)?,
        threshold: number("--threshold-pct", val("--threshold-pct"), 2.0)? / 100.0,
        frames_out: val("--frames-out"),
        software: on("--software"),
        fresh: !on("--no-fresh"),
        path: val("--path"),
        standin: on("--standin"),
        flags: dive::Flags {
            clouds: on("--clouds"),
            micro: on("--micro"),
            trees: on("--trees"),
            grass: on("--grass"),
            shrubs: on("--shrubs"),
            rock: on("--rock"),
            forest: on("--forest"),
            materials: match val("--materials").as_deref() {
                None => None,
                Some("analytic") => Some(stw_materials::Mode::Analytic),
                Some("pvt") => Some(stw_materials::Mode::Pvt),
                Some(x) => return Err(format!("--materials analytic|pvt, not {x}")),
            },
            taa: on("--taa"),
            ..Default::default()
        },
        full_picture: on("--full-picture"),
        part: val("--part").map(|s| parse_part(&s)).transpose()?,
        indicative: on("--indicative"),
        card_out: val("--card-out"),
        gate: gate::Opts { quick: on("--quick"), shared: on("--shared"), list: on("--list"), out: val("--out").map(PathBuf::from), cap_s: number("--cap-s", val("--cap-s"), gate::CAP_S)? },
        pos,
    })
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

/// Determinism of one path (bench-0007): every determinism frame rendered twice; pose
/// hash against `paths.toml`, node hash (cross-machine) against `node_hash_det`, image
/// hash (per GPU and driver) against `image-hashes.toml`, and both renders against
/// each other.
struct Det {
    json: Value,
    pass: bool,
    rgb: Vec<Vec<u8>>,
    dropped: u32,
}

fn determinism(gpu: &GpuContext, scene: &mut Scene, e: &PathEntry, path: &PathFile, pins: &ImagePins, want_rgb: bool) -> Det {
    let pose = hash_hex(pose_hash_of(path, &e.determinism_frames));
    let (mut na, mut nb, mut ia, mut ib) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut ja, mut jb) = (Vec::new(), Vec::new());
    let (mut drawn, mut dropped, mut dups, mut bad) = (Vec::new(), 0, 0, 0);
    let mut rgb = Vec::new();
    for &n in &e.determinism_frames {
        let a = scene.render_and_read(gpu, path, n);
        let b = scene.render_and_read(gpu, path, n);
        for (r, nodes, images, idimg) in [(&a, &mut na, &mut ia, &mut ja), (&b, &mut nb, &mut ib, &mut jb)] {
            let (h, d) = det::node_hash(&r.ids, &scene.standin.terrain);
            let (i, j, x) = det::image_hash(&r.vis, &r.ids);
            nodes.push(h);
            images.push(i);
            idimg.push(j);
            dups += d;
            bad += x;
        }
        if let Some(dir) = std::env::var_os("STW_BENCH_DUMP_DIR") {
            // Diagnostics: per pixel (depth bits << 32 | triangle, stable id of the slot),
            // both renders.
            for (tag, r) in [("a", &a), ("b", &b)] {
                let mut bytes = Vec::with_capacity(r.vis.len() * 16);
                for &v in &r.vis {
                    let id = r.ids.get(((v as u32) >> 7) as usize).map_or(u64::MAX, |i| (i.x as u64) ^ ((i.y as u64) << 20) ^ ((i.shift as u64) << 58));
                    let id = if v == 0 { 0 } else { id };
                    bytes.extend_from_slice(&((v >> 32) << 32 | (v & 127)).to_le_bytes());
                    bytes.extend_from_slice(&id.to_le_bytes());
                }
                let _ = std::fs::write(Path::new(&dir).join(format!("{}-{n}-{}{tag}.bin", e.name, std::process::id())), bytes);
            }
        }
        drawn.push(a.drawn);
        dropped += a.dropped;
        if want_rgb {
            rgb.push(vis_rgb(&a.vis));
        }
    }
    let (node, node_rep) = (hash_hex(det::fold(&na)), hash_hex(det::fold(&nb)));
    let (image, image_rep) = (hash_hex(det::fold(&ia)), hash_hex(det::fold(&ib)));
    let info = &gpu.adapter_info;
    let image_expected = pins.get(&e.name, &info.name, &info.driver_info);
    let pose_ok = pose == e.pose_hash_det;
    let node_ok = node == node_rep && e.node_hash_det.as_ref().is_none_or(|x| *x == node);
    let image_ok = image == image_rep && image_expected.is_none_or(|x| x == image);
    let pass = pose_ok && node_ok && image_ok && dups == 0 && bad == 0;
    let json = json!({
        "frames": e.determinism_frames,
        "pose_hash": pose, "pose_expected": e.pose_hash_det,
        "node_hash": node, "node_hash_repeat": node_rep, "node_expected": e.node_hash_det,
        "node_hash_frames": na.iter().map(|h| hash_hex(*h)).collect::<Vec<_>>(),
        "image_hash": image, "image_hash_repeat": image_rep, "image_expected": image_expected,
        "image_id_hash": hash_hex(det::fold(&ja)), "image_id_hash_repeat": hash_hex(det::fold(&jb)),
        "duplicate_nodes": dups, "pixels_bad_slot": bad,
        "clusters_drawn": drawn, "clusters_dropped": dropped,
        "pass": pass,
    });
    Det { json, pass, rgb, dropped }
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
fn measure(scene: &mut dyn play::Player, gpu: &GpuContext, path: &PathFile, warm: &[u64], sampler: &Sampler, blocks: &[Block], starve_ms: f64, out: &mut FramesWriter) -> Measured {
    let played = play::play(scene, gpu, path, sampler, warm, blocks, starve_ms, out);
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
fn path_perf(source: &str, path: &PathFile, m: &Measured) -> Value {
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
            let mut g = group_stats(&r);
            g["passes_ms"] = pass_stats(&r);
            bands.insert(band_name(b), g);
        }
    }
    let mut v = group_stats(&all);
    v["terrain_source"] = json!(source);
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

/// A physics metric over its threshold, or a physics test that failed or did not run, fails
/// the gate (docs/ARCHITECTURE.md: physics is a hard gate).
fn physics_ok(tests: &Value, phys: &serde_json::Map<String, Value>) -> bool {
    let ran = tests.as_str().is_some_and(|t| t == "pass" || t.starts_with("none"));
    ran && phys.values().all(|m| m["pass"] != json!(false))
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
    for e in &dive::load_manifest().path {
        let path = e.load_path();
        let d = hash_hex(pose_hash_of(&path, &e.determinism_frames));
        let segs: Vec<String> = path.segments.iter().map(|s| format!("{} {}", s.name, segment_frames(&path, &s.name).len())).collect();
        let ok = e.pose_hash_det.as_deref() == Some(d.as_str());
        println!("engine {:<26} frames {} ({})  det {d}  {}", e.name, manifest::played_frames(&path), segs.join(", "), if ok { "matches engine.toml" } else { "DIFFERS from engine.toml" });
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

    // Determinism (3 frames per golden path, bench-0007): pose, node and image hashes.
    let pins = ImagePins::load();
    let mut stress_scene = Scene::new(&gpu, stress.terrain(&stress_path), w, h, o.ballast_ms, o.fif);
    let mut det_paths = serde_json::Map::new();
    let mut det_pass = true;
    let mut dropped_clusters = 0;
    let mut full_images = Vec::new();
    for e in &man.path {
        let p = e.load_path();
        let d = if e.name == stress.name {
            determinism(&gpu, &mut stress_scene, e, &p, &pins, !quick)
        } else {
            let mut sc = Scene::new(&gpu, e.terrain(&p), w, h, 0.0, 3);
            determinism(&gpu, &mut sc, e, &p, &pins, false)
        };
        det_pass &= d.pass;
        dropped_clusters += d.dropped;
        if e.name == stress.name {
            full_images = d.rgb;
        }
        det_paths.insert(e.name.clone(), d.json);
    }
    let determinism = json!({"paths": det_paths, "pass": det_pass});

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
        let imgs: Vec<Vec<u8>> = stress.determinism_frames.iter().map(|&n| vis_rgb(&half.render_and_read(&gpu, &stress_path, n).vis)).collect();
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
            let m = measure(&mut sc, &gpu, &p, &segment_frames(&p, &e.warm_segment), &sampler, &blocks, 0.0, &mut frames_out);
            for r in &m.invalid {
                if !invalid.contains(r) {
                    invalid.push(r.clone());
                }
            }
            windows_s += m.played.windows.iter().map(|w| w.1 - w.0).sum::<f64>();
            busy_all.extend(&m.played.busy);
            clock_json = m.clock.json.clone();
            perf_paths.insert(e.name.clone(), path_perf(TERRAIN_SOURCE, &p, &m));
            if !quick && e.name != stress.name {
                // Images after timing (blocking readbacks).
                images.extend(e.determinism_frames.iter().map(|&n| vis_rgb(&sc.render_and_read(&gpu, &p, n).vis)));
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
        "physics": &phys,
        "physics_tests": &physics_tests,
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
    if physics_tests != "pass" {
        println!("physics tests: {}", physics_tests.as_str().unwrap_or("?"));
    }
    for (name, d) in det_paths.iter() {
        let ok = |a: &str, b: &str| if d[a] == d[b] { "ok" } else { "DIFFERS" };
        let pinned = |x: &str, v: &str| match d[x].as_str() {
            None => "unpinned",
            Some(e) if Some(e) == d[v].as_str() => "ok",
            Some(_) => "DIFFERS",
        };
        println!(
            "determinism {name}: pose {}  node {} (repeat {})  image {} (repeat {})  drawn {}",
            ok("pose_hash", "pose_expected"),
            pinned("node_expected", "node_hash"),
            ok("node_hash", "node_hash_repeat"),
            pinned("image_expected", "image_hash"),
            ok("image_hash", "image_hash_repeat"),
            d["clusters_drawn"]
        );
    }
    if quick {
        println!("p99 is indicative in quick mode");
    }
    println!("wall {:.1} s (excl. build and {:.1} s lock wait)  invalid {:?}  warnings {:?}", wall_s, lock.wait_s(), invalid, warnings);
    drop(lock);
    if !valid {
        2
    } else if over_budget || !physics_ok(&physics_tests, &phys) {
        1
    } else {
        0
    }
}

/// Engine timing groups over `recs`: per group p50/p95/p99 over all frames, the worst
/// band's p99, and the group's budget line (the app's HUD table, `group_budget`).
fn group_table(recs: &[&FrameRec]) -> Value {
    let all = pass_stats(recs);
    let mut out = serde_json::Map::new();
    for (name, v) in all.as_object().into_iter().flatten() {
        let mut worst = (String::new(), f64::NAN);
        for b in [Band::B0, Band::B1, Band::B2, Band::B3, Band::B4, Band::B5, Band::B6] {
            let r: Vec<&FrameRec> = recs.iter().copied().filter(|r| r.band == b).collect();
            let x: Vec<f64> = r.iter().filter_map(|r| r.passes.iter().find(|p| p.0 == name).map(|p| p.1)).collect();
            if !x.is_empty() {
                let p = pct(&x, 0.99);
                if worst.1.is_nan() || p > worst.1 {
                    worst = (band_name(b), p);
                }
            }
        }
        let budget = dive::budget_of(name);
        let mut g = v.clone();
        g["worst_band"] = json!({"band": worst.0, "p99": round4(worst.1)});
        g["budget_ms"] = json!(budget.map(|b| b.0));
        g["budget_source"] = json!(budget.map(|b| b.1));
        g["over_budget_p99"] = json!(budget.map(|b| v["p99"].as_f64().unwrap_or(0.0) > b.0));
        out.insert(name.clone(), g);
    }
    Value::Object(out)
}

/// Frames the camera rests at the start of a later part: more than the 480 frames the conifer
/// map keeps showing the earlier place after a jump of more than 700 m.
const PART_REST_FRAMES: usize = 500;

/// Every `STW_*` variable of this run: many are switches of the engine.
fn engine_env() -> Value {
    json!(std::env::vars().filter(|(k, _)| k.starts_with("STW_")).collect::<std::collections::BTreeMap<_, _>>())
}

/// `bench quick|full` on the Dive engine (bench-0012): `apps/stw`'s frame graph on the
/// paths in `bench/paths/engine.toml`, with the measurement rules of the stand-in runs.
fn cmd_bench_engine(o: &Opts) -> i32 {
    let quick = o.mode == "quick";
    let layer = o.layer.clone().unwrap_or_else(|| "none".into());
    let man = dive::load_manifest();
    let selected: Vec<&dive::EnginePath> = man.path.iter().filter(|e| o.path.as_ref().is_none_or(|p| *p == e.name)).collect();
    if selected.is_empty() {
        eprintln!("bench: no engine path named {:?} in bench/paths/engine.toml", o.path);
        return 2;
    }
    if (o.full_picture || o.part.is_some()) && o.path.is_none() {
        eprintln!("bench: --full-picture and --part need --path (they mean another thing on each path)");
        return 2;
    }
    let flags = if o.full_picture { dive::Flags::full_picture(selected[0].profile == "valley-view") } else { o.flags };
    let lock = cond::acquire_lock(o.no_lock, &format!("{} --engine --layer {layer}", o.mode));
    let run = new_run(&format!("{}-engine", o.mode));
    let load_start = cond::loadavg_1m();
    let idle_start = desktop_idle_s();
    let (compute0, graphics0) = cond::gpu_processes();
    let sampler = Sampler::start(&run.dir.join("gpu_samples.jsonl"));
    let gpu = GpuContext::headless().expect("reference GPU");
    let (w, h) = FULL_RES;
    let mut frames_out = FramesWriter::create(&run.dir.join("frames.jsonl"));
    let mut invalid: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if !lock.held() {
        invalid.push("no_gpu_lock".into());
    }
    let t_terrain = Instant::now();
    let terrain = Arc::new(match selected[0].utc.as_deref().filter(|_| flags.valley_view) {
        Some(u) => stw_terrain::Terrain::open_for_day(dive::day_of_year(u).ok()),
        None => stw_terrain::Terrain::open_default(),
    }.expect("terrain pages ($STW_DATA/derived/terrain/v1)"));
    let terrain_load_s = t_terrain.elapsed().as_secs_f64();

    // Physics and data-accuracy metrics for the layer (as in the stand-in runs).
    let mut phys = serde_json::Map::new();
    let physics_tests = layer_physics_tests(&layer, &mut phys);
    if layer == "flight-camera" || layer == "render-core" {
        let sman = manifest::load();
        let stress = sman.path.iter().find(|e| e.quick_segment.is_some()).expect("stand-in stress path");
        if layer == "flight-camera" {
            flight_metrics(stress, &stress.load_path(), &mut phys);
        }
        if layer == "render-core" {
            phys.insert("render.vis_mismatch_frac".into(), vis_mismatch(&gpu, if quick { 2 } else { 1 }, &run.dir));
        }
    }

    let mut det_paths = serde_json::Map::new();
    let mut det_pass = true;
    let mut perf_paths = serde_json::Map::new();
    let mut all_frames: Vec<FrameRec> = Vec::new();
    let mut busy_all: Vec<f64> = Vec::new();
    let mut clock_json = Value::Null;
    let mut windows_s = 0.0;
    let mut setup_s = serde_json::Map::new();
    let mut gates = serde_json::Map::new();
    for e in selected {
        let p = e.load_path();
        let t_setup = Instant::now();
        let mut sc = match DiveScene::new(&gpu, terrain.clone(), flags, e.utc.as_deref(), w, h, o.ballast_ms, o.fif) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("bench: engine for {}: {err}", e.name);
                invalid.push(format!("engine_failed: {err}"));
                break;
            }
        };
        setup_s.insert(e.name.clone(), round4(t_setup.elapsed().as_secs_f64()));

        // Determinism: pose hash (CPU, every machine) and the GPU terrain selection at each
        // determinism pose after holding it, twice (pass 2 after visiting the others).
        // Later parts of a split path hold no poses: part 1 has done it.
        let det_frames: &[u64] = if o.part.is_none_or(|(k, _)| k == 1) { &e.determinism_frames } else { &[] };
        let t_det = Instant::now();
        let pose = hash_hex(pose_hash_of(&p, &e.determinism_frames));
        let pose_ok = e.pose_hash_det.as_ref().is_none_or(|x| *x == pose);
        let mut rows = Vec::new();
        let mut a = Vec::new();
        for pass in 0..2 {
            for &n in det_frames {
                let r = sc.hold_and_select(&gpu, &p, n, e.hold_frames);
                if pass == 0 {
                    a.push(r);
                } else {
                    let k = rows.len();
                    rows.push(json!({"frame": n, "leaves": r.2, "drawn": r.3,
                        "leaf_hash": hash_hex(a[k].0), "leaf_hash_repeat": hash_hex(r.0),
                        "drawn_hash": hash_hex(a[k].1), "drawn_hash_repeat": hash_hex(r.1)}));
                }
            }
        }
        let leaves_repeat = rows.iter().all(|r| r["leaf_hash"] == r["leaf_hash_repeat"]);
        let drawn_repeat = rows.iter().all(|r| r["drawn_hash"] == r["drawn_hash_repeat"]);
        let fold = |k: usize| hash_hex(det::fold(&a.iter().map(|x| if k == 0 { x.0 } else { x.1 }).collect::<Vec<_>>()));
        let pass = pose_ok && leaves_repeat;
        det_pass &= pass;
        det_paths.insert(e.name.clone(), json!({
            "frames": det_frames, "hold_frames": e.hold_frames,
            "pose_hash": pose, "pose_expected": e.pose_hash_det,
            "leaf_hash": fold(0), "drawn_hash": fold(1),
            "leaves_repeat": leaves_repeat, "drawn_repeat": drawn_repeat, "per_frame": rows,
            "gated": "pose hash vs pin, and the desired-leaf hash render to render; drawn hash recorded (depends on residency)",
            "pass": pass, "wall_s": round4(t_det.elapsed().as_secs_f64()),
        }));

        // Perf (rules 3 to 9), only with the exclusive lock (or --indicative).
        // Quick measures the paths with a quick segment, or the one named by --path.
        if !(lock.held() || o.indicative) || (quick && e.quick_segment.is_none() && o.path.is_none()) {
            continue;
        }
        let mut warm = segment_frames(&p, &e.warm_segment);
        let mut blocks: Vec<Block> = if quick {
            for l in &e.lead_segments {
                warm.extend(segment_frames(&p, l));
            }
            match e.quick_segment.clone() {
                Some(seg) => {
                    let frames = segment_frames(&p, &seg);
                    (1..=2).map(|r| Block { name: format!("{seg}#{r}"), frames: frames.clone() }).collect()
                }
                None => p.segments.iter().filter(|s| s.name != e.warm_segment && !e.lead_segments.contains(&s.name)).map(|s| Block { name: s.name.clone(), frames: segment_frames(&p, &s.name) }).collect(),
            }
        } else {
            p.segments.iter().filter(|s| s.name != e.warm_segment).map(|s| Block { name: s.name.clone(), frames: segment_frames(&p, &s.name) }).collect()
        };
        if let Some((k, n)) = o.part {
            let all: Vec<u64> = blocks.into_iter().flat_map(|b| b.frames).collect();
            let frames = all[(k - 1) * all.len() / n..k * all.len() / n].to_vec();
            if k > 1 {
                // The camera rests at the start of the stretch until pages, plants and clocks are there.
                warm = vec![frames[0]; PART_REST_FRAMES];
            }
            blocks = vec![Block { name: format!("part {k}/{n}"), frames }];
        }
        let m = measure(&mut sc, &gpu, &p, &warm, &sampler, &blocks, 0.0, &mut frames_out);
        for r in &m.invalid {
            if !invalid.contains(r) {
                invalid.push(r.clone());
            }
        }
        windows_s += m.played.windows.iter().map(|w| w.1 - w.0).sum::<f64>();
        busy_all.extend(&m.played.busy);
        clock_json = m.clock.json.clone();
        let mut pp = path_perf(dive::SOURCE, &p, &m);
        pp["profile"] = json!(e.profile);
        pp["gate_ms"] = json!(e.gate_ms);
        pp["utc"] = json!(e.utc);
        if let Some(v) = stw_render_core::memory::MemoryReport::new(&gpu.device) {
            pp["vram_mb"] = json!({"allocated": v.allocated >> 20, "reserved": v.reserved >> 20});
        }
        gates.insert(e.name.clone(), json!(e.gate_ms));
        pp["groups"] = group_table(&m.played.frames.iter().collect::<Vec<_>>());
        perf_paths.insert(e.name.clone(), pp);
        all_frames.extend(m.played.frames);
    }
    drop(terrain);
    // After an error passes draw nothing: fast frames, the same empty picture every time.
    let errors = gpu.take_errors();
    for e in errors.iter().take(5) {
        eprintln!("bench: wgpu error: {e}");
    }
    if !errors.is_empty() {
        invalid.push("gpu_errors".into());
    }
    let load_end = cond::loadavg_1m();
    let idle_end = desktop_idle_s();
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
    if !det_pass {
        invalid.push("determinism_failed".into());
    }
    let mut gfx: Vec<String> = graphics0.into_iter().chain(graphics1).collect();
    gfx.sort();
    gfx.dedup();

    let all: Vec<&FrameRec> = all_frames.iter().collect();
    let gpu_p99 = pct(&all.iter().map(|r| r.gpu_ms).collect::<Vec<_>>(), 0.99);
    let cpu_p99 = pct(&all.iter().map(|r| r.cpu_ms).collect::<Vec<_>>(), 0.99);
    let frame_p99 = pct(&all.iter().map(|r| r.frame_ms()).collect::<Vec<_>>(), 0.99);
    // Each path against its own profile's gate (Dive 10 ms, Valley View 41.7 ms).
    let over_budget = perf_paths.values().any(|p| {
        let gate = p["gate_ms"].as_f64().unwrap_or(GATE_MS);
        p["gpu_ms"]["p99"].as_f64().unwrap_or(0.0) > gate || (cpu_valid && p["cpu_ms"]["p99"].as_f64().unwrap_or(0.0) > gate)
    });
    let wall_s = run.t_start.elapsed().as_secs_f64();
    let valid = invalid.is_empty();
    let perf = if !perf_paths.is_empty() {
        json!({
            "resolution": [w, h], "render_scale": 1.0,
            "paths": perf_paths,
            "groups": group_table(&all),
            "gpu_ms_p99": round4(gpu_p99), "cpu_ms_p99": round4(cpu_p99), "frame_ms_p99": round4(frame_p99),
            "p99_indicative": quick || !lock.held(),
        })
    } else {
        Value::Null
    };
    let in_use = idle_start.zip(idle_end).map(|(a, b)| a.min(b) < 60.0 + wall_s);
    // The pod has no .git: whoever starts the run there names the commit.
    let mut git = cond::git_info();
    if git["commit"].is_null() {
        git["commit"] = json!(std::env::var("STW_COMMIT").ok());
    }
    let card = json!({
        "schema": "stw.scorecard/1",
        "run_id": run.run_id,
        "valid_for_gate": valid && !quick && o.part.is_none(),
        "invalid_reasons": invalid,
        "warnings": warnings,
        "git": git,
        "task": {"id": o.task, "layer": layer},
        "bench": {"version": VERSION, "mode": o.mode, "scene": "engine", "paths_version": man.paths_version, "wall_s": round4(wall_s),
                  "terrain_load_s": round4(terrain_load_s), "engine_setup_s": setup_s},
        "engine": flags.json(),
        "full_picture": o.full_picture,
        "part": o.part.map(|(k, n)| format!("{k}/{n}")),
        "env": engine_env(),
        "gates_ms": gates,
        "machine": cond::machine_info(&gpu.adapter_info),
        "conditions": {
            "gpu_lock": lock.describe(), "lock_wait_s": round4(lock.wait_s()),
            "clock_mode": "unlocked",
            "clock": clock_json, "measured_window_s": round4(windows_s),
            "gpu_busy_frac": busy_all.iter().map(|b| round4(*b)).collect::<Vec<_>>(),
            "loadavg_1m": {"start": load_start, "end": load_end}, "cpu_valid": cpu_valid, "governor": cond::governor(),
            "other_gpu_compute": other,
            "desktop": {"in_use": in_use, "idle_s": {"start": idle_start, "end": idle_end}, "gpu_clients": gfx},
            "warmup": "warm segment (plus lead segments in quick) until P0 >= 2500 MHz for 1 s", "ballast_ms_target": o.ballast_ms,
            "frames_in_flight": o.fif,
        },
        "perf": perf,
        "physics": &phys,
        "physics_tests": &physics_tests,
        "determinism": {"paths": det_paths, "pass": det_pass},
        "realism": null,
        "artifacts": {"dir": format!("out/{}/", run.run_id)},
    });
    append_line(&repo_root().join("out/scorecards.jsonl"), &card);
    std::fs::write(run.dir.join("scorecard.json"), serde_json::to_string_pretty(&card).unwrap()).expect("scorecard.json");
    if let Some(f) = &o.card_out {
        gate::write_whole(Path::new(f), &serde_json::to_string_pretty(&card).unwrap()).expect("--card-out");
    }

    // Terminal summary: at most about 20 lines.
    println!("bench {} (engine {}) --layer {layer}  run {}", o.mode, flags.names(), run.run_id);
    println!(
        "conditions: lock {}  clock_ok {}  busy {:?}  load {:.1}->{:.1}{}  desktop in use {:?}",
        lock.describe(),
        card["conditions"]["clock"]["clock_ok"],
        busy_all.iter().map(|b| (b * 1000.0).round() / 1000.0).collect::<Vec<_>>(),
        load_start,
        load_end,
        if cpu_valid { "" } else { " (cpu_loaded: CPU numbers excluded)" },
        in_use
    );
    for (name, p) in card["perf"]["paths"].as_object().into_iter().flatten() {
        println!(
            "{name}: gpu p50/p95/p99 {}/{}/{} ms  cpu p50/p95/p99 {}/{}/{} ms  ({} frames, gate {} ms)",
            p["gpu_ms"]["p50"], p["gpu_ms"]["p95"], p["gpu_ms"]["p99"], p["cpu_ms"]["p50"], p["cpu_ms"]["p95"], p["cpu_ms"]["p99"], p["frames"], p["gate_ms"]
        );
    }
    for (name, g) in card["perf"]["groups"].as_object().into_iter().flatten() {
        if g["budget_ms"].is_number() && g["over_budget_p99"] == json!(true) {
            println!("  over budget: {name} p99 {} ms (worst {} {}) vs {} ms", g["p99"], g["worst_band"]["band"], g["worst_band"]["p99"], g["budget_ms"]);
        }
    }
    for (name, d) in det_paths.iter() {
        println!("determinism {name}: pose {}  leaves repeat {}  drawn repeat {}  ({:.1} s)", if d["pose_expected"].is_null() { "unpinned" } else if d["pose_hash"] == d["pose_expected"] { "ok" } else { "DIFFERS" }, d["leaves_repeat"], d["drawn_repeat"], d["wall_s"].as_f64().unwrap_or(0.0));
    }
    for (k, v) in phys.iter() {
        println!("{k}: {} {} (pass {})", v["value"], v["unit"].as_str().unwrap_or(""), v["pass"]);
    }
    if physics_tests != "pass" {
        println!("physics tests: {}", physics_tests.as_str().unwrap_or("?"));
    }
    println!("wall {:.1} s (excl. build and {:.1} s lock wait; terrain load {:.1} s)  invalid {:?}  warnings {:?}", wall_s, lock.wait_s(), terrain_load_s, invalid, warnings);
    drop(lock);
    if !valid {
        2
    } else if over_budget || !physics_ok(&physics_tests, &phys) {
        1
    } else {
        0
    }
}

/// `bench bake-walk`: writes `bench/paths/valley-walk.path.toml`, the Valley View timing
/// path (docs/goals/valley-view.md, ADR 0019; standpoint as moved by the lead in 900ad34):
/// 3 s standing at 40.701214 N 111.858794 W looking along heading 156 deg (warm), then a
/// 100 m walk along heading 156 at 1.4 m/s with the eye 1.70 m above terrain's surface
/// (`height_at` level 32, the surface the app's camera queries), the view panning
/// +-60 deg about 156 (sine, 24 s period), pitch 2 deg, fov_y 40 deg. Keys every 0.5 s.
fn cmd_bake_walk() -> i32 {
    let terrain = stw_terrain::Terrain::open_default().expect("terrain pages ($STW_DATA/derived/terrain/v1)");
    let (lat0, lon0, h0, pitch, eye, speed, dist): (f64, f64, f64, f64, f64, f64, f64) = (40.701214, -111.858794, 156.0, 2.0, 1.70, 1.4, 100.0);
    // WGS84 radii of curvature at lat0: meridian (north) and prime vertical (east).
    let (a, e2) = (6_378_137.0f64, 6.694_379_990_14e-3);
    let sl = lat0.to_radians().sin();
    let w = 1.0 - e2 * sl * sl;
    let (m, n_east) = (a * (1.0 - e2) / w.powf(1.5), a / w.sqrt() * lat0.to_radians().cos());
    let at = |d: f64| {
        let (north, east) = (d * h0.to_radians().cos(), d * h0.to_radians().sin());
        (lat0 + (north / m).to_degrees(), lon0 + (east / n_east).to_degrees())
    };
    let ground = |lat: f64, lon: f64| terrain.height_at(lat, lon, stw_app::surface::SURFACE_LEVEL).0;
    let key = |t: f64, d: f64, heading: f64| {
        let (lat, lon) = at(d);
        format!(
            "  {{ t = {t:.2}, position = [{lat:.10}, {lon:.10}, {:.4}], heading_deg = {heading:.6}, pitch_deg = {pitch:.1}, roll_deg = 0.0, fov_y_deg = 40.0 }},\n",
            ground(lat, lon) + eye
        )
    };
    let walk_s = dist / speed;
    let mut out = String::new();
    out.push_str("# Generated by `bench bake-walk` (bench/src/main.rs); edit that, not this.\n");
    out.push_str("format = \"stw.path/1\"\nname = \"valley-walk\"\nplanet = \"wgs84\"\n");
    out.push_str(&format!(
        "description = \"Valley View timing path (ADR 0019): 3 s standing at {lat0} N {} W, eye 1.70 m, heading {h0}, pitch {pitch}, fov_y 40 deg (warm), then {dist:.0} m along heading {h0} at {speed} m/s ({walk_s:.1} s) with the eye 1.70 m above terrain height_at level 32, view heading {h0} +- 60 deg (sine, 24 s period). Heights WGS84 ellipsoidal.\"\n\n",
        -lon0
    ));
    out.push_str("[[segment]]\nkind = \"fly\"\nname = \"warm\"\nkey = [\n");
    out.push_str(&key(0.0, 0.0, h0));
    out.push_str(&key(3.0, 0.0, h0));
    out.push_str("]\n\n[[segment]]\nkind = \"fly\"\nname = \"walk\"\nvelocity_break = true\nkey = [\n");
    let n = (walk_s / 0.5).ceil() as usize;
    for k in 0..=n {
        let tw = (k as f64 * 0.5).min(walk_s);
        let heading = h0 + 60.0 * (std::f64::consts::TAU * tw / 24.0).sin();
        out.push_str(&key(3.0 + tw, speed * tw, heading));
    }
    out.push_str("]\n");
    let dest = manifest::bench_dir().join("paths/valley-walk.path.toml");
    std::fs::write(&dest, &out).expect("write valley-walk");
    let p = PathFile::parse(&out).expect("valley-walk parses");
    let ((la, lo), (lb, lob)) = (at(0.0), at(dist));
    println!("{}: {} frames, ground {:.2} to {:.2} m", dest.display(), manifest::played_frames(&p), ground(la, lo), ground(lb, lob));
    0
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
        let m = measure(&mut scene, &gpu, &path, &segment_frames(&path, &e.warm_segment), &sampler, &blocks, starve, &mut out);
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

// ---- determinism only (bench-0007) -------------------------------------------------

/// `bench det [--software] [--path NAME]`: determinism hashes of the golden paths on
/// the reference GPU or on llvmpipe (`--software`), one JSON line per path. No timings,
/// so no exclusive lock (wrap reference-GPU runs in `tools/gpu-lock --shared`).
fn cmd_det(o: &Opts) -> i32 {
    let desc = if o.software { ContextDesc::software() } else { ContextDesc::reference() };
    let gpu = match GpuContext::new(&desc) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("bench det: {e}");
            return 2;
        }
    };
    let man = manifest::load();
    let pins = ImagePins::load();
    let mut all_pass = true;
    for e in man.path.iter().filter(|e| o.path.as_ref().is_none_or(|p| *p == e.name)) {
        let p = e.load_path();
        let t = Instant::now();
        let mut sc = Scene::new(&gpu, e.terrain(&p), FULL_RES.0, FULL_RES.1, 0.0, 3);
        let mut d = determinism(&gpu, &mut sc, e, &p, &pins, false);
        all_pass &= d.pass;
        d.json["path"] = json!(e.name);
        d.json["adapter"] = json!(gpu.adapter_info.name);
        d.json["driver"] = json!(gpu.adapter_info.driver_info);
        d.json["wall_s"] = round4(t.elapsed().as_secs_f64());
        println!("{}", d.json);
    }
    if all_pass { 0 } else { 1 }
}

// ---- A/B comparison (bench-0006) ---------------------------------------------------

/// `bench serve`: child process of `bench compare`. Plays blocks of the stress segment
/// on request, one JSON reply line per command on stdout:
/// `warm N` (N unmeasured frames), `block K F L` (L lead frames, then F measured
/// frames: the first F of the stress segment; a trailing `1` rebuilds the scene after
/// replying), `quit`. Takes no lock: the parent holds it.
fn cmd_serve(o: &Opts) -> i32 {
    use std::io::BufRead;
    let gpu = GpuContext::headless().expect("reference GPU");
    let man = manifest::load();
    let e = man.path.iter().find(|e| e.quick_segment.is_some()).expect("a path with quick_segment");
    let path = e.load_path();
    let new_scene = || Scene::new_with(&gpu, e.terrain(&path), FULL_RES.0, FULL_RES.1, o.ballast_ms, o.fif, o.inject_ms);
    let mut scene = new_scene();
    // Padding allocation that shifts where a rebuilt scene's buffers land in VRAM.
    let mut pad: Option<wgpu::Buffer> = None;
    let seg = segment_frames(&path, e.quick_segment.as_ref().unwrap());
    let mut out = FramesWriter::create(Path::new(o.frames_out.as_deref().unwrap_or("/dev/null")));
    let t0 = Instant::now();
    let now = || t0.elapsed().as_secs_f64();
    let cycle = |start: usize, n: usize| -> Vec<u64> { (0..n).map(|i| seg[(start + i) % seg.len()]).collect() };
    let reply = |v: Value| {
        println!("{v}");
        let _ = std::io::stdout().flush();
    };
    reply(json!({"ready": true, "pid": std::process::id(), "git": cond::git_info(), "inject_ms": o.inject_ms,
                 "ballast_ms": o.ballast_ms, "gpu": gpu.adapter_info.name, "bench_version": VERSION}));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let w: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| w.get(i).and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
        match w.first().copied() {
            Some("warm") => {
                let blocks = [Block { name: "warm".into(), frames: cycle(0, num(1).max(1)) }];
                let p = play::play_blocks_cold(&mut scene, &gpu, &path, &now, &blocks, &mut out);
                reply(json!({"ok": true, "busy": round4(p.busy[0])}));
            }
            Some("block") => {
                let (k, f, l) = (num(1), num(2).clamp(1, seg.len()), num(3));
                let blocks = [
                    Block { name: format!("lead{k}"), frames: cycle(seg.len() - l.min(seg.len()), l.max(1)) },
                    Block { name: format!("block{k}"), frames: cycle(0, f) },
                ];
                let p = play::play_blocks_cold(&mut scene, &gpu, &path, &now, &blocks, &mut out);
                let r: Vec<&FrameRec> = p.frames.iter().filter(|r| r.block == 1).collect();
                let g: Vec<f64> = r.iter().map(|r| r.gpu_ms).collect();
                let c: Vec<f64> = r.iter().map(|r| r.cpu_ms).collect();
                let mut passes = serde_json::Map::new();
                for (name, v) in pass_stats(&r).as_object().into_iter().flatten() {
                    passes.insert(name.clone(), v["p50"].clone());
                }
                reply(json!({
                    "k": k, "frames": r.len(), "expected": f,
                    "gpu_p50": median(&g), "gpu_p99": pct(&g, 0.99), "gpu_mean": g.iter().sum::<f64>() / g.len().max(1) as f64,
                    "cpu_p50": median(&c), "cpu_p99": pct(&c, 0.99),
                    "busy": p.busy[1], "passes": passes,
                }));
                if num(4) == 1 {
                    // Fresh scene: allocate the new one (after a padding buffer of a size
                    // that changes with k) before freeing the old, so it lands elsewhere.
                    let mb = 1 + (k as u64 * 37) % 61;
                    let new_pad = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("bench.serve.pad"),
                        size: mb << 20,
                        usage: wgpu::BufferUsages::STORAGE,
                        mapped_at_creation: false,
                    });
                    let fresh = new_scene();
                    scene = fresh;
                    pad = Some(new_pad);
                }
            }
            Some("quit") | None => break,
            Some(other) => reply(json!({"error": format!("unknown command {other}")})),
        }
    }
    out.flush();
    drop(pad);
    0
}

/// One side of a comparison: how to start it.
struct ArmSpec {
    label: String,
    program: PathBuf,
    args: Vec<String>,
    bench_dir: Option<PathBuf>,
}

fn data_dir() -> PathBuf {
    std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/data/stw"))
}

fn run_ok(c: &mut std::process::Command) -> Result<String, String> {
    let o = c.output().map_err(|e| format!("{c:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!("{c:?} failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Builds the bench at a git revision (cached by commit) and returns its binary and
/// bench directory. Uses its own target dir so it never overwrites the caller's build.
fn build_rev(rev: &str) -> Result<(PathBuf, PathBuf), String> {
    use std::process::Command;
    let root = repo_root();
    let sha = run_ok(Command::new("git").args(["rev-parse", "--verify", &format!("{rev}^{{commit}}")]).current_dir(&root))?;
    let dir = data_dir().join("bench/revs").join(&sha[..12]);
    let (bin, src) = (dir.join("bench"), dir.join("src"));
    if !bin.is_file() {
        eprintln!("bench compare: building {rev} ({}) in {}", &sha[..12], dir.display());
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
        let archive = dir.join("src.tar");
        // git archive scopes the export to the current directory. Older revisions used the repository root.
        let nested = run_ok(Command::new("git").args(["cat-file", "-e", &format!("{sha}:engine/Cargo.toml")]).current_dir(&root));
        let cwd = if nested.is_ok() { root } else { root.join("..") };
        run_ok(Command::new("git").args(["archive", "--format=tar", "-o"]).arg(&archive).arg(&sha).current_dir(cwd))?;
        run_ok(Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(&src))?;
        let _ = std::fs::remove_file(&archive);
        let target = data_dir().join("cargo-target/bench-revs");
        let st = Command::new("cargo")
            .args(["build", "--release", "-p", "stw-bench"])
            .env("CARGO_TARGET_DIR", &target)
            .current_dir(&src)
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err(format!("cargo build of {rev} failed"));
        }
        std::fs::copy(target.join("release/bench"), &bin).map_err(|e| e.to_string())?;
    }
    Ok((bin, src.join("bench")))
}

fn arm_spec(spec: &str) -> Result<ArmSpec, String> {
    let mut toks = spec.split_whitespace();
    let first = toks.next().ok_or("empty arm")?;
    let args: Vec<String> = toks.map(String::from).collect();
    let (program, bench_dir) = if first == "self" {
        (std::env::current_exe().map_err(|e| e.to_string())?, None)
    } else if Path::new(first).is_file() {
        (PathBuf::from(first), None)
    } else {
        let (b, d) = build_rev(first)?;
        (b, Some(d))
    };
    Ok(ArmSpec { label: spec.to_string(), program, args, bench_dir })
}

/// A running `bench serve` child.
struct Arm {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    ready: Value,
}

impl Arm {
    fn start(spec: &ArmSpec, o: &Opts, frames_out: &Path, log: &Path) -> Result<Arm, String> {
        use std::process::{Command, Stdio};
        let mut c = Command::new(&spec.program);
        c.arg("serve").args(["--frames-out"]).arg(frames_out);
        c.args(["--ballast-ms", &o.ballast_ms.to_string(), "--fif", &o.fif.to_string()]);
        c.args(&spec.args);
        if let Some(d) = &spec.bench_dir {
            c.env("STW_BENCH_DIR", d);
        }
        let err = std::fs::File::create(log).map_err(|e| e.to_string())?;
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(err).spawn().map_err(|e| format!("{}: {e}", spec.program.display()))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut arm = Arm { child, stdin, stdout, ready: Value::Null };
        arm.ready = arm.recv()?;
        if arm.ready["ready"] != json!(true) {
            return Err(format!("{} did not start: {}", spec.label, arm.ready));
        }
        Ok(arm)
    }
    fn recv(&mut self) -> Result<Value, String> {
        use std::io::BufRead;
        let mut line = String::new();
        self.stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        if line.is_empty() {
            return Err("arm exited (does it support `bench serve`? see its log)".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("bad reply {line:?}: {e}"))
    }
    fn ask(&mut self, cmd: &str) -> Result<Value, String> {
        writeln!(self.stdin, "{cmd}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        self.recv()
    }
    fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Arm {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "quit");
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

/// GNOME idle time in seconds (Mutter IdleMonitor over D-Bus), for `desktop.in_use`.
fn desktop_idle_s() -> Option<f64> {
    let o = std::process::Command::new("gdbus")
        .args(["call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor", "--object-path", "/org/gnome/Mutter/IdleMonitor/Core",
               "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&o.stdout);
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    // "(uint64 104291,)": strip the "64" of the type name.
    digits.strip_prefix("64").and_then(|d| d.parse::<f64>().ok()).map(|ms| ms / 1000.0)
}

fn cmd_compare(o: &Opts) -> i32 {
    if o.pos.len() != 2 {
        eprintln!("usage: bench compare A B [--pairs N] [--frames F] [--lead L] [--threshold-pct T]");
        return 2;
    }
    let specs: Vec<ArmSpec> = match o.pos.iter().map(|s| arm_spec(s)).collect() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("bench compare: {e}");
            return 2;
        }
    };
    let lock = cond::acquire_lock(o.no_lock, "compare");
    let run = new_run("compare");
    let sampler = Sampler::start(&run.dir.join("gpu_samples.jsonl"));
    let watch = cond::ProcWatch::start(sampler.t0());
    let load_start = cond::loadavg_1m();
    let idle_start = desktop_idle_s();
    let mut arms = Vec::new();
    for (i, s) in specs.iter().enumerate() {
        let tag = ["A", "B"][i];
        match Arm::start(s, o, &run.dir.join(format!("frames-{tag}.jsonl")), &run.dir.join(format!("arm-{tag}.log"))) {
            Ok(a) => {
                watch.exclude(a.pid());
                arms.push(a)
            }
            Err(e) => {
                eprintln!("bench compare: arm {tag} ({}): {e}", s.label);
                return 2;
            }
        }
    }
    let t_measure = Instant::now();
    // Warm both arms alternately until the clocks have been warm for 1 s (rule 3).
    let t_warm = Instant::now();
    let mut rounds = 0;
    while t_warm.elapsed().as_secs_f64() < 2.0 * play::WARM_TIMEOUT_S {
        for a in arms.iter_mut() {
            if let Err(e) = a.ask("warm 100") {
                eprintln!("bench compare: warm: {e}");
                return 2;
            }
        }
        rounds += 1;
        if rounds >= 3 && sampler.warm_for_1s() {
            break;
        }
    }
    let warm_ok = sampler.warm_for_1s();
    // Other GPU compute processes (rule 2) are polled in the background (`ProcWatch`); a
    // pair with a sighting is dropped instead of invalidating the run.
    let mut other: Vec<String> = Vec::new();
    // Interleaved pairs: A B, B A, A B, ... (alternating order cancels order effects).
    // With fresh scenes (default), an arm rebuilds its scene (new GPU allocations at a
    // shifted place) right after a block whose successor is the other arm's, so the
    // rebuild overlaps the other arm's measuring and the GPU never idles.
    let order_of = |k: usize| if k.is_multiple_of(2) { [0usize, 1] } else { [1, 0] };
    let mut rows: Vec<[Value; 2]> = Vec::new();
    let mut pair_ok = Vec::new();
    let mut pairs_with_intruders = 0;
    for k in 0..o.pairs {
        let order = order_of(k);
        let mut row = [Value::Null, Value::Null];
        let t_pair = sampler.now();
        for (j, &i) in order.iter().enumerate() {
            let next = if j == 0 { Some(order[1]) } else if k + 1 < o.pairs { Some(order_of(k + 1)[0]) } else { None };
            let rebuild = o.fresh && next.is_some_and(|n| n != i);
            let t0 = sampler.now();
            let r = match arms[i].ask(&format!("block {k} {} {} {}", o.frames, o.lead, u8::from(rebuild))) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("bench compare: block {k}: {e}");
                    return 2;
                }
            };
            let t1 = sampler.now();
            let clock = cond::clock_summary(&sampler.in_windows(&[(t0, t1)]), t1 - t0);
            let mut r = r;
            r["clock_ok"] = json!(clock.clock_ok);
            r["gr_mhz_p50"] = clock.json["gr_clock_mhz"]["p50"].clone();
            r["t"] = json!([round4(t0), round4(t1)]);
            row[i] = r;
        }
        let seen = watch.seen_in(t_pair, sampler.now());
        let clean = seen.is_empty();
        if !clean {
            pairs_with_intruders += 1;
        }
        for x in seen {
            if !other.contains(&x) {
                other.push(x);
            }
        }
        // Busy >= 0.8 rather than the scorecard's 0.9: the per-block clock check is the
        // direct test, and at load 40 single 500-frame blocks dip to 0.86 at full clock.
        let ok = clean
            && row.iter().all(|r| {
                r["clock_ok"] == json!(true)
                    && r["busy"].as_f64().unwrap_or(0.0) >= COMPARE_BUSY_MIN
                    && r["frames"].as_u64().unwrap_or(0) * 100 >= r["expected"].as_u64().unwrap_or(1) * 99
            });
        row[0]["intruders"] = json!(!clean);
        pair_ok.push(ok);
        rows.push(row);
    }
    let measure_s = t_measure.elapsed().as_secs_f64();
    let ready: Vec<Value> = arms.iter().map(|a| a.ready.clone()).collect();
    drop(arms);
    let load_end = cond::loadavg_1m();
    let idle_end = desktop_idle_s();

    // Statistics over valid pairs.
    let valid: Vec<usize> = (0..rows.len()).filter(|&k| pair_ok[k]).collect();
    let series = |key: &str, sub: Option<&str>| -> (Vec<f64>, Vec<f64>) {
        let get = |r: &Value| match sub {
            Some(p) => r["passes"][p].as_f64().unwrap_or(f64::NAN),
            None => r[key].as_f64().unwrap_or(f64::NAN),
        };
        (valid.iter().map(|&k| get(&rows[k][0])).collect(), valid.iter().map(|&k| get(&rows[k][1])).collect())
    };
    let cpu_valid = load_start <= MAX_LOAD && load_end <= MAX_LOAD;
    let mut metrics = serde_json::Map::new();
    let mut table = Vec::new();
    let mut verdicts: Vec<(String, Verdict, bool)> = Vec::new();
    for (name, key, gated) in [("gpu_ms p50", "gpu_p50", true), ("gpu_ms p99", "gpu_p99", true), ("cpu_ms p50", "cpu_p50", cpu_valid), ("cpu_ms p99", "cpu_p99", cpu_valid)] {
        let (a, b) = series(key, None);
        let out = cmp::analyse(&Series { name, a: &a, b: &b }, o.threshold);
        table.push((name.to_string(), cmp::outcome_json(&out, o.threshold), gated));
        verdicts.push((name.to_string(), out.verdict.clone(), gated));
        metrics.insert(name.to_string(), cmp::outcome_json(&out, o.threshold));
    }
    // Per-pass p50 (report only): the passes both arms have.
    let pass_names: Vec<String> = rows.first().map_or(Vec::new(), |r| {
        r[0]["passes"].as_object().into_iter().flatten().map(|(k, _)| k.clone()).filter(|k| r[1]["passes"].get(k).is_some()).collect()
    });
    let mut pass_rows = Vec::new();
    for p in &pass_names {
        let (a, b) = series("", Some(p));
        let out = cmp::analyse(&Series { name: p, a: &a, b: &b }, o.threshold);
        metrics.insert(format!("pass {p} p50"), cmp::outcome_json(&out, o.threshold));
        pass_rows.push((p.clone(), cmp::outcome_json(&out, o.threshold)));
    }
    pass_rows.sort_by(|x, y| y.1["effect"].as_f64().unwrap_or(0.0).abs().total_cmp(&x.1["effect"].as_f64().unwrap_or(0.0).abs()));

    let mut invalid: Vec<String> = Vec::new();
    if !lock.held() {
        invalid.push("no_gpu_lock".into());
    }
    if !sampler.running() {
        invalid.push("no_power_sampler".into());
    }
    if !warm_ok {
        invalid.push("clock_never_warm".into());
    }
    let mut warnings: Vec<String> = Vec::new();
    if !other.is_empty() {
        warnings.push(format!("other_gpu_compute: {pairs_with_intruders} pairs dropped"));
    }
    if valid.len() < 8 {
        invalid.push(format!("valid_pairs_{}_of_{}", valid.len(), rows.len()));
    }
    let primary = &verdicts[0].1;
    let gated: Vec<&Verdict> = verdicts.iter().filter(|v| v.2).map(|v| &v.1).collect();
    let verdict = if invalid.is_empty() { cmp::overall(primary, &gated) } else { Verdict::Unknown };
    let wall_s = run.t_start.elapsed().as_secs_f64();
    let report = json!({
        "schema": "stw.compare/1",
        "run_id": run.run_id,
        "arms": [{"spec": specs[0].label, "program": specs[0].program, "ready": ready[0]}, {"spec": specs[1].label, "program": specs[1].program, "ready": ready[1]}],
        "design": {"pairs": o.pairs, "frames_per_block": o.frames, "lead_frames": o.lead, "order": "AB,BA alternating", "fresh_scenes": o.fresh, "threshold": o.threshold, "alpha": cmp::ALPHA,
                   "statistic": "per-block median (p99 for the p99 rows); effect = exp(median ln(B/A)) - 1 over pairs; CI = 95% percentile bootstrap over pairs"},
        "conditions": {"gpu_lock": lock.describe(), "lock_wait_s": round4(lock.wait_s()), "clock_mode": "unlocked", "warm_ok": warm_ok,
                       "loadavg_1m": {"start": load_start, "end": load_end}, "cpu_valid": cpu_valid, "other_gpu_compute": other,
                       "desktop": {"idle_s": {"start": idle_start, "end": idle_end}, "in_use": idle_start.zip(idle_end).map(|(a, b)| a.min(b) < 60.0 + wall_s)},
                       "valid_pairs": valid.len(), "pairs_with_intruders": pairs_with_intruders, "governor": cond::governor()},
        "metrics": metrics,
        "verdict": verdict.as_str(),
        "invalid_reasons": invalid,
        "warnings": warnings,
        "pairs": rows,
        "wall_s": round4(wall_s), "measure_s": round4(measure_s),
    });
    append_line(&repo_root().join("out/compares.jsonl"), &report);
    std::fs::write(run.dir.join("compare.json"), serde_json::to_string_pretty(&report).unwrap()).expect("compare.json");

    // Terminal summary: at most 20 lines.
    let pctf = |v: &Value| v.as_f64().map_or("n/a".to_string(), |x| format!("{:+.2}%", x * 100.0));
    println!("bench compare  run {}", run.run_id);
    println!("A: {}\nB: {}", specs[0].label, specs[1].label);
    println!(
        "conditions: lock {}  valid pairs {}/{}  load {:.1}->{:.1}  desktop idle {}  wall {:.0} s",
        lock.describe(),
        valid.len(),
        rows.len(),
        load_start,
        load_end,
        idle_start.zip(idle_end).map_or("unknown".into(), |(a, b)| format!("{:.0} s", a.min(b))),
        wall_s
    );
    println!("{:<26} {:>8} {:>8} {:>8} {:>19} {:>7} {:>7}  verdict", "metric (ms)", "A", "B", "effect", "95% CI", "p MWU", "p WSR");
    let line = |name: &str, m: &Value, note: &str| {
        println!(
            "{:<26} {:>8.4} {:>8.4} {:>8} [{:>8},{:>8}] {:>7.4} {:>7.4}  {}{}",
            name,
            m["median_a"].as_f64().unwrap_or(f64::NAN),
            m["median_b"].as_f64().unwrap_or(f64::NAN),
            pctf(&m["effect"]),
            pctf(&m["ci95"][0]),
            pctf(&m["ci95"][1]),
            m["p_mwu"].as_f64().unwrap_or(f64::NAN),
            m["p_wsr"].as_f64().unwrap_or(f64::NAN),
            m["verdict"].as_str().unwrap_or("?"),
            note
        )
    };
    for (name, m, gated) in &table {
        line(name, m, if *gated { "" } else { " (not gated: cpu_loaded)" });
    }
    for (name, m) in pass_rows.iter().take(4) {
        line(&format!("pass {name}"), m, " (report only)");
    }
    let m0 = &table[0].1;
    println!(
        "noise: paired SD {:.2}%  minimum detectable effect {} (80% power, alpha {}, {} pairs)  threshold {:.1}%",
        m0["sd_log"].as_f64().unwrap_or(f64::NAN) * 100.0,
        pctf(&m0["mde"]),
        cmp::ALPHA,
        valid.len(),
        o.threshold * 100.0
    );
    println!(
        "verdict: {}{}{}",
        verdict.as_str(),
        if invalid.is_empty() { String::new() } else { format!("  invalid {invalid:?}") },
        if warnings.is_empty() { String::new() } else { format!("  warnings {warnings:?}") }
    );
    drop(lock);
    if !invalid.is_empty() {
        2
    } else {
        match verdict {
            Verdict::Worse => 1,
            Verdict::Unknown => 3,
            _ => 0,
        }
    }
}

fn main() {
    stw_app::limit_workers(); // as the live app
    let args: Vec<String> = std::env::args().collect();
    let o = parse_args(&args).unwrap_or_else(|e| {
        eprintln!("bench: {e}");
        std::process::exit(2);
    });
    gate::stop_with_parent();
    let code = match o.mode.as_str() {
        "quick" | "full" if o.standin => cmd_bench(&o),
        "quick" | "full" => cmd_bench_engine(&o),
        "idle-detect" => cmd_idle_detect(&o),
        "poses" => cmd_poses(),
        "bake-walk" => cmd_bake_walk(),
        "det" => cmd_det(&o),
        "serve" => cmd_serve(&o),
        "compare" => cmd_compare(&o),
        "gate" => gate::cmd(&o.gate),
        _ => {
            eprintln!(
                "usage: bench quick|full [--layer <id>] [--path P [--full-picture] [--part K/N]] [--clouds] [--micro] [--trees] [--grass] [--shrubs] [--rock] [--forest] [--materials analytic|pvt] [--taa] [--standin] [--no-lock] [--task ID] | bench idle-detect [--runs N] | bench gate [--list] [--shared --quick] [--out DIR] [--cap-s S] | bench poses | bench det [--software] [--path P] | bench compare A B [--pairs N] [--frames F] [--threshold-pct T]"
            );
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &str) -> Result<Opts, String> {
        parse_args(&args.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn unreadable_options_are_errors() {
        let o = parse("bench compare main --threshold-pct 3 --no-fresh self --frames-out x").unwrap();
        assert_eq!((o.pos, o.threshold, o.fresh), (vec!["main".to_string(), "self".into()], 0.03, false));
        assert!(parse("bench").is_ok());
        for bad in ["bench compare a b --threshold-pct 2%", "bench quick --cloud", "bench quick --layer", "bench quick --layer --clouds"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn failed_physics_fails_the_gate() {
        let m = |pass| serde_json::Map::from_iter([("a.b".to_string(), metric(1.0, "m", 2.0, pass))]);
        assert!(physics_ok(&json!("pass"), &m(true)));
        assert!(physics_ok(&json!("none: layer has no tests/physics.rs"), &Default::default()));
        assert!(!physics_ok(&json!("pass"), &m(false)));
        assert!(!physics_ok(&json!("fail"), &m(true)));
        assert!(!physics_ok(&json!("error: no cargo"), &m(true)));
    }
}
