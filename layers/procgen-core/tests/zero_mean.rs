//! procgen-core-0006: every octave transform is zero-mean in expectation.
//! Metric `procgen-core/octave_mean_bias`: |mean| / amplitude over 10^6
//! samples per transform at three wavelengths, target <= 0.01. S1's ridged
//! transform (`0.55 - |n|`) is the negative control and must reproduce the
//! spec's measured 0.30 to 0.32.
//!
//! Sampling: uniform finest-unit points over all six faces for one world,
//! layer and stream (one realization of the world, as a generator sees it).
//! Wavelengths 2^4, 2^16 and 2^26 units. At 2^26 there are 64 x 64 lattice
//! cells per face (24,576 in total), enough that the realized mean of one
//! world is close to the expectation; at 2^28 and above a face has at most
//! 16 x 16 cells, and the realized mean of one world scatters by about
//! 0.3 / sqrt(1536) = 0.008 regardless of the transform. That is the
//! per-footprint consistency question `terrain-0006` measures, not a bias.

mod common;
use common::*;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::*;

const SAMPLES: usize = 1_000_000;

pub fn octave_mean(t: Transform, w: u32, seed_salt: u64) -> f64 {
    let ls = LayerSeed::new(GOLDEN_WORLD ^ seed_salt, 11, 1, 3);
    let seed = octave_seed(&ls, w, 0);
    let mut rng = Rng::new(0x2e40_0006 ^ seed_salt ^ w as u64);
    let mut sum = 0.0;
    for _ in 0..SAMPLES {
        let face = (rng.next() % 6) as usize;
        let (i, j) = (rng.next() as u32, rng.next() as u32);
        let sub = [rng.f64(), rng.f64()];
        let n = gnoise_ref(face as u8, i, j, sub, w, seed).v;
        sum += t.apply(n).0;
    }
    sum / SAMPLES as f64
}

#[test]
fn transforms_are_zero_mean() {
    let mut worst = 0f64;
    for t in [
        Transform::Plain,
        Transform::Ridged,
        Transform::Billow,
        Transform::RidgedSquared,
    ] {
        for w in [4, 16, 26] {
            let m = octave_mean(t, w, 0);
            println!("procgen-core/octave_mean_bias {t:?} w={w}: {m:+.5}");
            worst = worst.max(m.abs());
        }
    }
    println!("procgen-core/octave_mean_bias (max over transforms and wavelengths) = {worst:.5}");
    assert!(worst <= 0.01, "{worst}");
}

/// procgen-core-0009: the same for 3D noise at points uniform on a 6,371 km
/// sphere (one world, as a surface generator sees it). At w = 26 (262 km)
/// the sphere holds about 7,400 lattice cells, so the realized mean of one
/// world scatters by about 0.3 / sqrt(7400) = 0.0035.
pub fn octave_mean3(t: Transform, w: u32, seed_salt: u64) -> f64 {
    use stw_procgen_core::noise3::*;
    let ls = LayerSeed::new(GOLDEN_WORLD ^ seed_salt, 11, 1, 3);
    let s = octave_seed3(&ls, w, 0);
    let mut rng = Rng::new(0x3e40_0009 ^ seed_salt ^ w as u64);
    let mut sum = 0.0;
    for _ in 0..SAMPLES {
        let z = 2.0 * rng.f64() - 1.0;
        let phi = std::f64::consts::TAU * rng.f64();
        let r = (1.0 - z * z).sqrt();
        let pm = [r * phi.cos(), r * phi.sin(), z].map(|c| c * 6_371_000.0);
        let (p, sub) = split_metres(pm);
        let n = gnoise3_ref(p.map(lattice_coord), sub, w, &s).v;
        sum += t.apply_e(n, E3_ABS, E3_ONE_MINUS_ABS_SQ).0;
    }
    sum / SAMPLES as f64
}

#[test]
fn transforms_are_zero_mean_3d() {
    let mut worst = 0f64;
    for t in [
        Transform::Plain,
        Transform::Ridged,
        Transform::Billow,
        Transform::RidgedSquared,
    ] {
        for w in [4, 16, 26] {
            let m = octave_mean3(t, w, 0);
            println!("procgen-core/octave_mean_bias noise3 {t:?} w={w}: {m:+.5}");
            worst = worst.max(m.abs());
        }
    }
    println!("procgen-core/octave_mean_bias noise3 (max) = {worst:.5}");
    assert!(worst <= 0.01, "{worst}");
    // Negative control: the 2D expectation constant is wrong for 3D noise by
    // E3|n| - E|n| = -0.0004, too small to fail; S1's 0.55 - |n| must.
    let m = octave_mean3(Transform::S1Ridged, 16, 0);
    println!("noise3 S1 ridged control w=16: {m:+.4}");
    assert!((0.29..=0.32).contains(&m), "{m}");
}

#[test]
fn s1_ridged_negative_control_reproduces_0_30() {
    for w in [4, 16, 26] {
        let m = octave_mean(Transform::S1Ridged, w, 0);
        println!("S1 ridged (0.55 - |n|) w={w}: mean {m:+.4}");
        assert!((0.29..=0.32).contains(&m), "S1 control {m}");
    }
}
