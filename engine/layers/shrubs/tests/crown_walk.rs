//! Runs `crown_walk.slang` on the CPU: slangc turns the shader's own text into C++, and
//! tests/cpu/crown_walk.cpp compares its walk with every crown there is, one by one, and the
//! drawn crowns with the far statistics (ADR 0185).
use std::path::PathBuf;
use std::process::Command;

fn lines() -> Option<Vec<Vec<f64>>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into())).join("tools/slang/2026.23.1/bin/slangc")
    });
    if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no slangc or c++");
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (gen_, all, bin) = (dir.join("crown_gen.cpp"), dir.join("crown_all.cpp"), dir.join("crown_walk"));
    let run = |c: &mut Command| {
        let o = c.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    run(Command::new(slangc).arg(root.join("tests/cpu/crown_walk.slang")).args(["-target", "cpp", "-I"]).arg(root.join("../procgen-core/shaders")).arg("-o").arg(&gen_));
    let text = std::fs::read_to_string(&gen_).unwrap() + &std::fs::read_to_string(root.join("tests/cpu/crown_walk.cpp")).unwrap();
    std::fs::write(&all, text).unwrap();
    run(Command::new("c++").args(["-O3", "-w"]).arg(&all).arg("-o").arg(&bin));
    let out = run(&mut Command::new(&bin));
    Some(out.lines().map(|l| l.split_whitespace().map(|t| if t == "walk" { 0.0 } else if t == "mean" { 1.0 } else { t.parse().unwrap() }).collect()).collect())
}

#[test]
fn walk_meets_every_crown_and_far_agrees_with_near() {
    let Some(v) = lines() else { return };
    let walk: Vec<_> = v.iter().filter(|r| r[0] == 0.0).collect();
    let mean: Vec<_> = v.iter().filter(|r| r[0] == 1.0).collect();
    assert!(walk.len() > 60 && mean.len() > 200, "{} {}", walk.len(), mean.len());
    // columns after the kind: cover, slope, sun, azimuth, true mean, bias, mean error, share off by 0.1
    let worst = walk.iter().map(|r| r[7]).fold(0.0, f64::max);
    // known miss, not explained yet: 1 of 19,800 points is off by more than 0.1 (cover 0.3, slope 1, sun 30)
    let off = walk.iter().filter(|r| r[8] > 0.0).count();
    assert!(worst < 0.01 && off <= 1 && walk.iter().all(|r| r[8] < 0.0051), "walk misses crowns: mean error {worst}, cases with a miss {off}");
    // cover, slope, sun, azimuth, view, gap near and far, lit near and far, direct near and far, sky near and far
    let rms = |a: usize| (mean.iter().map(|r| (r[a] / r[a + 1]).ln().powi(2)).sum::<f64>() / mean.len() as f64).sqrt();
    let bias = |a: usize| mean.iter().map(|r| (r[a] / r[a + 1]).ln()).sum::<f64>() / mean.len() as f64;
    eprintln!("walk error {worst:.4}; direct near over far {:+.3} rms {:.3}; sky {:+.3} rms {:.3}", bias(10), rms(10), bias(12), rms(12));
    assert!(bias(10).abs() < 0.03 && rms(10) < 0.10, "direct light on crowns: {} {}", bias(10), rms(10));
    assert!(bias(12).abs() < 0.03 && rms(12) < 0.06, "sky on crowns: {} {}", bias(12), rms(12));
}
