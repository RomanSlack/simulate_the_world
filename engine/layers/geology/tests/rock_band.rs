//! Roughness of the rock face between 3 and 1 cm (docs/research/bands/band-3-1cm.md), with the
//! shader itself on the CPU: slangc turns it into C++ (tests/rock_band_cpu), no GPU needed.
//! Without cargo, from this crate's folder:
//! `CARGO_MANIFEST_DIR=$PWD CARGO_TARGET_TMPDIR=/tmp rustc --edition 2024 -O --test tests/rock_band.rs -o /tmp/t && /tmp/t`

use std::path::{Path, PathBuf};
use std::process::Command;

const N: usize = 160;
/// Samples per cell of N, each way: the grains (rock_grain.slang, 1 to 4 mm) are averaged, not
/// picked at points 2.5 mm apart, where they counted as relief of 1 to 2 cm.
const FINE: usize = 5;
const OLD: u32 = 256; // RF_OFF_CM

fn build() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rock_band");
    std::fs::create_dir_all(&out).unwrap();
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang/2026.23.1/bin/slangc") // as in build.rs
    });
    let cpu = dir.join("tests/rock_band_cpu");
    let run = |c: &mut Command| assert!(c.status().unwrap_or_else(|e| panic!("{c:?}: {e}")).success(), "{c:?}");
    let mut c = Command::new(slangc);
    c.arg(cpu.join("probe.slang")).args(["-target", "cpp", "-entry", "rock_band", "-stage", "compute"]);
    for i in ["shaders", "../materials/shaders/include", "../procgen-core/shaders"] {
        c.arg("-I").arg(dir.join(i));
    }
    run(c.arg("-o").arg(out.join("probe.cpp")));
    run(Command::new("c++").args(["-std=c++17", "-O1", "-w", "-I"]).arg(&out).arg(cpu.join("main.cpp")).arg("-o").arg(out.join("rock")));
    out.join("rock")
}

/// Slope inside the block faces at 1 to 2 cm (both directions; the median, so block edges do not
/// count) and mean luminance, over three walls sampled every 0.5 mm and averaged over 2.5 mm.
fn look(exe: &Path, footprint: f32, bits: u32) -> (f64, f64) {
    let (mut slopes, mut lum) = (vec![], 0.0);
    for at in [["3.1", "-40"], ["120", "7"], ["-55", "210"]] {
        let o = Command::new(exe).args([&footprint.to_string(), "0.0005", &(N * FINE).to_string(), &bits.to_string()]).args(at).output().unwrap();
        let v: Vec<f64> = o.stdout.chunks_exact(4).map(|b| f64::from(f32::from_le_bytes(b.try_into().unwrap()))).collect();
        let m = N * FINE;
        assert_eq!(v.len(), 4 * m * m);
        let at = |x: usize, y: usize, c: usize| (0..FINE * FINE).map(|k| v[4 * ((y * FINE + k / FINE) * m + x * FINE + k % FINE) + c]).sum::<f64>();
        let v: Vec<f64> = (0..4 * N * N).map(|k| at(k / 4 % N, k / 4 / N, k % 4) / (FINE * FINE) as f64).collect();
        lum += v.iter().skip(2).step_by(4).sum::<f64>() / (3 * N * N) as f64;
        for c in 0..2 {
            let mean = |x: usize, y: usize, b: usize| (0..b * b).map(|k| v[4 * ((y + k / b) * N + x + k % b) + c]).sum::<f64>() / (b * b) as f64;
            for y in (0..N).step_by(4) {
                for x in (0..N).step_by(4) {
                    let m = mean(x, y, 4);
                    slopes.extend((0..4).map(|k| (mean(x + k % 2 * 2, y + k / 2 * 2, 2) - m).abs()));
                }
            }
        }
    }
    slopes.sort_by(f64::total_cmp);
    (slopes[slopes.len() / 2] / 0.6745 * 2f64.sqrt(), lum)
}

#[test]
fn faces_keep_their_roughness_on_approach() {
    let exe = build();
    let (near, l_near) = look(&exe, 0.0008, 0);
    let (mid, l_mid) = look(&exe, 0.002, 0);
    let (old_near, l_old) = look(&exe, 0.0008, OLD);
    let (old_mid, _) = look(&exe, 0.002, OLD);
    println!("slope inside faces, 1 to 2 cm: kneeling {near:.3}, 2 m {mid:.3}; before {old_near:.3}, {old_mid:.3}; mean {l_near:.4} {l_mid:.4} {l_old:.4}");
    assert!((near / mid - 1.0).abs() < 0.15, "the relief changes on approach: {near} {mid}");
    assert!(old_near < 0.7 * old_mid, "the old look no longer slides: {old_near} {old_mid}");
    // Slope per octave at this wavelength, both directions, from the joint profiles of Barton and Choubey (1977)
    // as band-10-1mm.md digitised them: rough aplite (for quartzite), gneiss (for limestone), slate, granite.
    // Two profiles of one granite differ by 1.4, so a quarter is the margin; slate is only an upper bound,
    // because the block edges alone give 0.03 (measured slate: 0.02).
    for (k, want) in [0.135, 0.053, 0.05, 0.085].into_iter().enumerate() {
        let got = look(&exe, 0.0008, 2 * k as u32).0;
        println!("lithology {}: {got:.3}, measured {want}", k + 2);
        assert!(got < 1.25 * want && (k == 2 || got > 0.75 * want), "lithology {}: {got}, measured {want}", k + 2);
    }
    for l in [l_near, l_mid] {
        assert!((l / l_old - 1.0).abs() < 0.03, "mean tone moved: {l} {l_old}");
    }
}
