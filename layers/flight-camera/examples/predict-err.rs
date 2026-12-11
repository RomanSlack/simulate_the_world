//! `flight.predict_err_rel` (`flight-camera-0005`): `dive-orbit-to-valley`
//! replayed as interactive input. Every frame's state goes to a
//! `LogRatePredictor` (which never sees the path); its pose for N + 20 is
//! compared with the path's true pose at N + 20, relative to the true distance
//! to the surface at N + 20.
//!
//! Two surfaces: `planet` (height above the sphere, the fixture's default; d
//! ends near 3,450 m) and `stand-in/flat:3453` (the Twin Peaks summit, so d
//! ends at 0.68 m, the case streaming cares about). Also times `predict` and
//! `update` (CPU only).
//!
//! Usage: cargo run --release -p stw-flight-camera --example predict-err [-- PATH_FILE]
//! Output: out/flight-camera/predict-err.csv and predict-err.json, one
//! scorecard line appended to out/scorecards.jsonl (repo root).

use std::hint::black_box;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;
use stw_flight_camera::surface::by_name;
use stw_flight_camera::{CameraMode, CameraPrediction, CameraState, LogRatePredictor, PathFile};

const AHEAD: u32 = 20;

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/dive-orbit-to-valley.path.toml")
    });
    let path = PathFile::parse(&std::fs::read_to_string(&file).expect("path")).expect("parse");
    let out = root.join("out/flight-camera");
    std::fs::create_dir_all(&out).unwrap();
    let mut csv = std::fs::File::create(out.join("predict-err.csv")).unwrap();
    writeln!(csv, "surface,frame,t_s,segment,d_true_m,err_m,err_rel,log_rate").unwrap();
    let mut results = serde_json::Map::new();
    let mut states_flat: Vec<CameraState> = Vec::new();
    for surf in ["planet", "stand-in/flat:3453"] {
        let s = by_name(surf, path.planet().clone()).unwrap();
        let states: Vec<CameraState> = (0..path.frame_count())
            .map(|n| stw_flight_camera::evaluate_path_with(&path, n, s.as_ref()))
            .collect();
        let mut pr = LogRatePredictor::new();
        let (mut worst, mut worst_frame, mut sum, mut cnt) = (0.0f64, 0u64, 0.0, 0u64);
        let mut errs = Vec::new();
        for (n, st) in states.iter().enumerate() {
            pr.update(st);
            let m = n + AHEAD as usize;
            if n == 0 || m >= states.len() {
                continue;
            }
            let p = pr.predict(AHEAD);
            let truth = &states[m];
            let err = (p.position - truth.position).length();
            let rel = err / truth.d_eff_m;
            let seg = match &st.mode {
                CameraMode::Playback { segment, .. } => path.segments[*segment as usize].name.clone(),
                CameraMode::Interactive => String::new(),
            };
            writeln!(
                csv,
                "{surf},{n},{},{seg},{:.6e},{:.6e},{:.6e},{:.6}",
                n as f64 / 100.0,
                truth.d_eff_m,
                err,
                rel,
                pr.log_rate()
            )
            .unwrap();
            if rel > worst {
                worst = rel;
                worst_frame = n as u64;
            }
            sum += rel;
            cnt += 1;
            errs.push(rel);
        }
        errs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p99 = errs[(errs.len() as f64 * 0.99) as usize];
        println!(
            "{surf}: worst {worst:.3e} of d at frame {worst_frame}, p99 {p99:.3e}, mean {:.3e}",
            sum / cnt as f64
        );
        results.insert(
            surf.to_string(),
            serde_json::json!({
                "predict_err_rel_max": worst, "worst_frame": worst_frame,
                "p99": p99, "mean": sum / cnt as f64, "frames": cnt,
                "d_end_m": states.last().unwrap().d_eff_m,
            }),
        );
        if surf != "planet" {
            states_flat = states;
        }
    }

    // Timing: predict(20) and update over the whole Dive, repeated.
    let reps = 200;
    let mut pr = LogRatePredictor::new();
    let mut acc = 0.0;
    let t0 = Instant::now();
    for _ in 0..reps {
        for st in &states_flat {
            pr.update(black_box(st));
        }
    }
    let update_us = t0.elapsed().as_secs_f64() * 1e6 / (reps * states_flat.len()) as f64;
    let t0 = Instant::now();
    for _ in 0..reps {
        for st in &states_flat {
            pr.update(st);
            acc += black_box(pr.predict(black_box(AHEAD))).position.x;
        }
    }
    let both_us = t0.elapsed().as_secs_f64() * 1e6 / (reps * states_flat.len()) as f64;
    let mut pr = LogRatePredictor::new();
    pr.update(&states_flat[1500]);
    pr.update(&states_flat[1501]);
    let calls = 2_000_000u32;
    let t0 = Instant::now();
    for i in 0..calls {
        acc += black_box(pr.predict(black_box(1 + i % 60))).position.y;
    }
    let predict_us = t0.elapsed().as_secs_f64() * 1e6 / calls as f64;
    black_box(acc);
    println!(
        "predict {predict_us:.4} us/call (1..60 frames ahead), update {update_us:.4} us, update+predict(20) {both_us:.4} us"
    );

    let gate = results["stand-in/flat:3453"]["predict_err_rel_max"].as_f64().unwrap();
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "dive-orbit-to-valley (interactive predictor)",
        "layer": "flight-camera",
        "path_file": file.file_name().unwrap().to_string_lossy(),
        "frames_ahead": AHEAD,
        "metrics": {
            "flight.predict_err_rel": gate,
            "by_surface": results,
            "predict_us_per_call": predict_us,
            "update_us_per_call": update_us,
            "update_plus_predict20_us": both_us,
        },
        "target": {"flight.predict_err_rel": 0.01, "predict_us_per_call": 10.0},
        "pass": gate <= 0.01 && predict_us <= 10.0,
    });
    std::fs::write(out.join("predict-err.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .unwrap();
    writeln!(sc, "{summary}").unwrap();
}
