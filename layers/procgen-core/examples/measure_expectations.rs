//! Measures the expectations that make the non-linear octave transforms
//! zero-mean (procgen-core-0006): E|n| and E[(1 - |n|)^2] of `gnoise_ref`.
//!
//! Method: N independent samples, each at a uniformly random finest-unit
//! point of a random face, wavelength 2^w with w uniform in 4..=28, and an
//! independent random world seed, layer and stream, so every sample sits in a
//! different lattice cell with an independent gradient set. Prints the mean,
//! the standard error, and the value to commit.
//!
//! `cargo run --release -p stw-procgen-core --example measure_expectations -- [N] [3d]`
//!
//! With `3d`: the same for `gnoise3_ref` (procgen-core-0009) at uniformly
//! random lattice coordinates over the whole i32 range of each axis.

use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::{gnoise_ref, octave_seed};
use stw_procgen_core::noise3::{gnoise3_ref, octave_seed3};

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn main() {
    let n: u64 = std::env::args()
        .nth(1)
        .map(|a| a.parse().unwrap())
        .unwrap_or(100_000_000);
    let three = std::env::args().nth(2).is_some_and(|a| a == "3d");
    let threads = 8u64;
    let per = n / threads;
    let results: Vec<[f64; 6]> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                sc.spawn(move || {
                    let mut r = 0xe0_0006 + t * 0x1_0000_0001;
                    let mut acc = [0f64; 6]; // sum n, n^2, |n|, |n|^2, q, q^2
                    for _ in 0..per {
                        let ls =
                            LayerSeed::new(splitmix(&mut r), (splitmix(&mut r) % 64) as u16, 1, 3);
                        let face = (splitmix(&mut r) % 6) as u8;
                        let w = 4 + (splitmix(&mut r) % 25) as u32;
                        let stream = splitmix(&mut r) as u32;
                        let (i, j) = (splitmix(&mut r) as u32, splitmix(&mut r) as u32);
                        let v = if three {
                            let c = [i, j, splitmix(&mut r) as u32];
                            gnoise3_ref(c, [0.0; 3], w, &octave_seed3(&ls, w, stream)).v
                        } else {
                            gnoise_ref(face, i, j, [0.0, 0.0], w, octave_seed(&ls, w, stream)).v
                        };
                        let q = (1.0 - v.abs()).powi(2);
                        let x = [v, v * v, v.abs(), v * v, q, q * q];
                        for k in 0..6 {
                            acc[k] += x[k];
                        }
                    }
                    acc
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut s = [0f64; 6];
    for r in &results {
        for k in 0..6 {
            s[k] += r[k];
        }
    }
    let m = (per * threads) as f64;
    let stat = |sum: f64, sq: f64| {
        let mean = sum / m;
        (mean, ((sq / m - mean * mean) / m).sqrt())
    };
    let (mn, sen) = stat(s[0], s[1]);
    let (ma, sea) = stat(s[2], s[3]);
    let (mq, seq) = stat(s[4], s[5]);
    println!("samples {m}");
    println!(
        "E[n]          = {mn:.6} +- {sen:.6} (1 s.e.)  rms {:.6}",
        (s[1] / m).sqrt()
    );
    println!("E|n|          = {ma:.6} +- {sea:.6}");
    println!("E[(1-|n|)^2]  = {mq:.6} +- {seq:.6}");
}
