//! Unit bench for `core-coords-0006`: SimTime phases, `t_rel`, and fixed-step
//! determinism.
//!
//! 1. Phase error: `SimTime::phase` (and `phase_rational`) at 10^5 random
//!    times around 30 days after J2000 and around 18,000 years before it,
//!    periods 0.01 s to 1 tropical year, against the exact rational phase.
//!    Negative control: f64 seconds since J2000 (research 01 section 6), both
//!    computed directly and accumulated by adding 0.01 s per step.
//! 2. `t_rel`: 10^6 steps through the rebase policy; largest value and its f32
//!    spacing.
//! 3. Determinism: `time::determinism` for 10^6 steps from 18,000 years ago
//!    and from J2000 + 30 days: CPU twice in this process, CPU in a second
//!    process, the GPU, and the llvmpipe software adapter.
//!
//! Usage: coords-time [--quick]    (GPU runs must go through tools/gpu-lock --shared)
//!        coords-time --hash START_TICKS STEPS   (prints the CPU hash; used for the second process)
//! Output: out/coords-time/summary.json and a scorecard line.

use std::io::Write;
use std::path::PathBuf;
use stw_core_coords::gpu::time_determinism_gpu;
use stw_core_coords::time::{REBASE_US, US_PER_DAY, US_PER_S, determinism};
use stw_core_coords::{SimTime, TimeAnchor};

struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Circular distance between two phases in cycles.
fn cyc(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(1.0);
    d.min(1.0 - d)
}

/// A period as num / den microseconds.
struct Period {
    name: &'static str,
    num: i64,
    den: i64,
}

const PERIODS: [Period; 8] = [
    Period {
        name: "0.01 s",
        num: 10_000,
        den: 1,
    },
    Period {
        name: "1/3 s (rational)",
        num: 1_000_000,
        den: 3,
    },
    Period {
        name: "1 s",
        num: 1_000_000,
        den: 1,
    },
    Period {
        name: "1 min",
        num: 60_000_000,
        den: 1,
    },
    Period {
        name: "1 h",
        num: 3_600_000_000,
        den: 1,
    },
    Period {
        name: "1 sidereal day (86164.0905 s)",
        num: 86_164_090_500,
        den: 1,
    },
    Period {
        name: "1 synodic month (29.530588853 d, rational)",
        num: 25_514_428_768_992,
        den: 10,
    },
    Period {
        name: "1 tropical year (365.24219 d)",
        num: 31_556_925_216_000,
        den: 1_000,
    },
];

fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--hash") {
        let start: i64 = args[2].parse().unwrap();
        let steps: u32 = args[3].parse().unwrap();
        println!("{}", determinism::run_cpu(SimTime(start), steps));
        return;
    }
    let quick = args.iter().any(|a| a == "--quick");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/coords-time");
    std::fs::create_dir_all(&out).expect("out dir");

    // 1. Phase error.
    let n = if quick { 10_000 } else { 100_000 };
    let year_us = 31_556_925_216i64; // tropical year, whole microseconds
    let eras = [
        ("30 days", 30 * US_PER_DAY),
        ("-18,000 years", -18_000 * year_us),
        ("+18,000 years", 18_000 * year_us),
    ];
    let mut rng = SplitMix(0x0053_5457_3030_3036);
    let mut table = Vec::new();
    let mut worst = 0.0f64;
    for (era, centre) in eras {
        for p in &PERIODS {
            let (mut e_ours, mut e_f64, mut e_acc) = (0.0f64, 0.0f64, 0.0f64);
            for _ in 0..n {
                // Within a day of the era centre, on the 10 ms step grid.
                let t =
                    SimTime(centre + (rng.next() % (US_PER_DAY as u64 / 10_000)) as i64 * 10_000);
                let exact_num = (t.0 as i128 * p.den as i128).rem_euclid(p.num as i128);
                let exact = exact_num as f64 / p.num as f64;
                let ours = if p.den == 1 {
                    t.phase(p.num)
                } else {
                    t.phase_rational(p.num, p.den)
                };
                e_ours = e_ours.max(cyc(ours as f64, exact));
                // Negative control: f64 seconds since J2000.
                let ts = t.0 as f64 * 1e-6;
                let ps = p.num as f64 / p.den as f64 * 1e-6;
                e_f64 = e_f64.max(cyc((ts / ps).rem_euclid(1.0), exact));
            }
            // Accumulated f64 time: t += 0.01 s per step for the whole era
            // span is too long to run at 18,000 years; run it for 30 days.
            if era == "30 days" {
                let steps = 30 * US_PER_DAY / 10_000;
                let mut ts = 0.0f64;
                for _ in 0..steps {
                    ts += 0.01;
                }
                let t = SimTime(steps * 10_000);
                let exact =
                    (t.0 as i128 * p.den as i128).rem_euclid(p.num as i128) as f64 / p.num as f64;
                let ps = p.num as f64 / p.den as f64 * 1e-6;
                e_acc = cyc((ts / ps).rem_euclid(1.0), exact);
            }
            worst = worst.max(e_ours);
            table.push(serde_json::json!({
                "era": era, "period": p.name, "simtime_phase_err_cycles": e_ours,
                "f64_seconds_err_cycles": e_f64,
                "f64_accumulated_err_cycles": if era == "30 days" { serde_json::json!(e_acc) } else { serde_json::Value::Null },
            }));
            eprintln!(
                "{era:>14} {:>44}: SimTime {e_ours:.1e}, f64 s {e_f64:.1e}, f64 accumulated {e_acc:.1e}",
                p.name
            );
        }
    }

    // 2. t_rel through the rebase policy.
    let start = SimTime(-18_000 * year_us);
    let mut anchor = TimeAnchor::new(start);
    let (mut t, mut max_t, mut rebases) = (start, 0.0f32, 0u32);
    for _ in 0..1_000_000 {
        t = t.step(1);
        rebases += anchor.update(t) as u32;
        max_t = max_t.max(anchor.t_rel(t));
    }
    let spacing = f32::from_bits(max_t.to_bits() + 1) - max_t;
    eprintln!(
        "t_rel: max {max_t} s, f32 spacing there {:.3} ms, {rebases} rebases (interval {} s)",
        spacing * 1e3,
        REBASE_US / US_PER_S
    );

    // 3. Determinism.
    let steps = 1_000_000u32;
    let mut det = Vec::new();
    let mut all_equal = true;
    let mut gpu_equal = true;
    for (name, s) in [
        ("-18,000 years", start),
        ("J2000 + 30 days", SimTime::from_days(30)),
    ] {
        let a = determinism::run_cpu(s, steps);
        let b = determinism::run_cpu(s, steps);
        let exe = std::env::current_exe().expect("exe");
        let sub = std::process::Command::new(exe)
            .args(["--hash", &s.0.to_string(), &steps.to_string()])
            .output()
            .expect("second process");
        let c: u32 = String::from_utf8_lossy(&sub.stdout)
            .trim()
            .parse()
            .expect("hash");
        let words = determinism::run_cpu_variant(s, steps, false);
        let fused = determinism::run_cpu_variant(s, steps, true);
        let gpu = time_determinism_gpu(s, steps, false);
        let soft = time_determinism_gpu(s, steps, true);
        let hex = |w: &[u32; 10]| w.iter().map(|v| format!("{v:08x}")).collect::<Vec<_>>();
        let show = |r: &Result<([u32; 10], String, String), String>| match r {
            Ok((w, a, d)) => serde_json::json!({
                "hash": format!("{:08x}", w[0]), "integer_hash": format!("{:08x}", w[1]),
                "identical_to_cpu": *w == words, "integer_identical_to_cpu": w[1] == words[1],
                "equals_cpu_with_fma": *w == fused, "words": hex(w), "adapter": a, "driver": d,
            }),
            Err(e) => serde_json::json!({"error": e}),
        };
        let cpu_eq = a == b && b == c && words[0] == a;
        let soft_eq = soft.as_ref().is_ok_and(|g| g.0 == words);
        let gpu_eq = gpu.as_ref().is_ok_and(|g| g.0 == words);
        all_equal &= cpu_eq && soft_eq;
        gpu_equal &= gpu_eq;
        eprintln!(
            "determinism from {name}: cpu {a:08x} (again {b:08x}, second process {c:08x}); software adapter {}; GPU {}",
            show(&soft),
            show(&gpu)
        );
        det.push(serde_json::json!({
            "start": name, "start_ticks": s.0, "steps": steps, "cpu": format!("{a:08x}"), "cpu_again": format!("{b:08x}"),
            "cpu_second_process": format!("{c:08x}"), "cpu_words": hex(&words), "cpu_with_fma_words": hex(&fused),
            "gpu": show(&gpu), "software_adapter": show(&soft),
        }));
    }

    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "coords-time",
        "layer": "core-coords",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "metrics": {
            "core-coords/time_phase_err": worst,
            "t_rel_max_s": max_t,
            "t_rel_spacing_ms": spacing as f64 * 1e3,
            "replay_hash_identical": all_equal,
            "replay_hash_identical_rtx": gpu_equal,
        },
        "target": {"core-coords/time_phase_err": 1e-6, "t_rel_spacing_ms": 0.24},
        "pass": worst <= 1e-6 && spacing as f64 <= 0.24e-3 && max_t <= 3600.0 && all_equal,
    });
    let report = serde_json::json!({"summary": summary, "phase_table": table, "determinism": det,
        "t_rel": {"rebases": rebases, "rebase_interval_s": REBASE_US / US_PER_S}});
    std::fs::write(
        out.join("summary.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .expect("summary");
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{summary}").expect("append scorecard");
    eprintln!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
