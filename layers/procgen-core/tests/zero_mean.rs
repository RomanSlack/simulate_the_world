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
    let seeds: Vec<OctaveSeed> = (0..6).map(|f| octave_seed(&ls, f, w, 0)).collect();
    let mut rng = Rng::new(0x2e40_0006 ^ seed_salt ^ w as u64);
    let mut sum = 0.0;
    for _ in 0..SAMPLES {
        let face = (rng.next() % 6) as usize;
        let (i, j) = (rng.next() as u32, rng.next() as u32);
        let sub = [rng.f64(), rng.f64()];
        let n = gnoise_ref(i, j, sub, w, seeds[face]).v;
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

#[test]
fn s1_ridged_negative_control_reproduces_0_30() {
    for w in [4, 16, 26] {
        let m = octave_mean(Transform::S1Ridged, w, 0);
        println!("S1 ridged (0.55 - |n|) w={w}: mean {m:+.4}");
        assert!((0.29..=0.32).contains(&m), "S1 control {m}");
    }
}
