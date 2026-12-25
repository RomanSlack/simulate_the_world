//! Stones of 0.29 to 1.15 m that lie in soil with no cliff above them: how many, from the soil survey.
//!
//! `talus.rs` puts blocks only where rock can fall from. The survey finds them all over colluvium:
//! 3.3 % of its volume where it is stony, 2.4 % on average (SSURGO, 0.25 to 1 m,
//! docs/research/bands/band-30-10cm.md). On a cut through a mixed body the area share equals the
//! volume share (Delesse). Stones under 0.25 m belong to `cobbles.rs` of band-30-10cm.
//! Not wired: the change to `talus.rs` is described in docs/research/bands/band-1-03.md, section 3.
//!
//! `rustc --edition 2024 -O --test layers/terrain-micro/src/fieldstones.rs`
#![allow(dead_code)]

/// Size classes 4 and 5 of `talus.rs`: smallest b axis, m.
pub const SMALLEST: [f64; 2] = [0.288, 0.576];
/// Ground they cover, at stoniness 1 (`SoilParams::tex[2]`; stony colluvium has 0.62). The split follows
/// the fall of the survey's curve: 7.7 % per octave at 0.14 m, 3.3 % for the two octaves above 0.25 m.
pub const COVER: [f64; 2] = [0.037, 0.0153];
/// Outline over b axis squared: an ellipse with `talus.rs`'s mean long axis, 1.35 b.
const OUTLINE: f64 = 1.061;
/// Mean of (d / smallest)^2 for `talus.rs`'s d = smallest 2^(u^1.35).
const D2: f64 = 1.974;
/// Height above the soil over the b axis: 0.6 b thick, about half sunk. Estimate.
pub const STAND: f64 = 0.30;

/// Chance that a lattice cell of class `4 + c` holds a stone, for `Talus::slot` (times its `gather`, mean 1).
/// `cell_m2`: the cell's area there. The cube's cells differ by a factor of about two in area over the
/// planet (0.51 m wide at a face centre, 0.60 m in Utah at level 24); stones do not.
pub fn chance(c: usize, stony: f64, cell_m2: f64) -> f64 {
    -(1.0 - COVER[c] * stony).ln() * cell_m2 / (OUTLINE * D2 * SMALLEST[c] * SMALLEST[c])
}

/// Factor on the colour of the ground between the stones, so the mean stays the measured colour.
/// `ratio`: stone over ground reflectance.
pub fn between(stony: f64, ratio: f64) -> f64 {
    let c = (COVER[0] + COVER[1]) * stony;
    (1.0 - c * ratio) / (1.0 - c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;
    const N: usize = 256;
    const DX: f64 = 0.09375;
    /// Lattice cells in Utah, m (levels 24 and 23).
    const CELL: [f64; 2] = [0.597, 1.194];

    fn mix(mut x: u32) -> u32 {
        x ^= x >> 16; x = x.wrapping_mul(0x7feb_352d); x ^= x >> 15; x = x.wrapping_mul(0x846c_a68b); x ^ (x >> 16)
    }
    fn u(i: i64, j: i64, s: u32) -> f64 { f64::from(mix(s ^ mix(i as u32 ^ mix(j as u32 ^ 0x9E37_79B9)))) / 4_294_967_296.0 }

    /// The stones: height above the soil, m.
    fn stones(x: f64, y: f64, stony: f64, seed: u32) -> f64 {
        let mut h = 0f64;
        for (c, (small, cell)) in SMALLEST.into_iter().zip(CELL).enumerate() {
            let (ci, cj) = ((x / cell).floor() as i64, (y / cell).floor() as i64);
            for k in 0..25 {
                let (i, j) = (ci + k % 5 - 2, cj + k / 5 - 2);
                let r = |s: u32| u(i, j, seed ^ mix(s + 16 * c as u32));
                if r(1) >= chance(c, stony, cell * cell) { continue; }
                let d = small * 2f64.powf(r(2).powf(1.35));
                let (px, py) = (x - (i as f64 + 0.08 + 0.84 * r(3)) * cell, y - (j as f64 + 0.08 + 0.84 * r(4)) * cell);
                let (s, co) = (TAU * r(5)).sin_cos();
                let q = ((px * co + py * s) / (0.675 * d)).powi(2) + ((py * co - px * s) / (0.5 * d)).powi(2);
                if q < 1.0 { h = h.max(STAND * d * (0.6 + 0.8 * r(6)) * (1.0 - q * q).sqrt()); }
            }
        }
        h
    }
    /// The noise of terrain's `height.rs` below 1.2 m, at a slope (rise over run).
    fn noise(x: f64, y: f64, slope: f64, seed: u32) -> f64 {
        [1.194, 0.597, 0.2985, 0.149].iter().enumerate().map(|(o, &l)| {
            let (fx, fy) = (x / l, y / l);
            let (i, j) = (fx.floor(), fy.floor());
            let (a, b) = (fx - i, fy - j);
            let f = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
            let g = |p: i64, q: i64| {
                let (s, c) = (TAU / 16.0 * (16.0 * u(i as i64 + p, j as i64 + q, seed ^ mix(900 + o as u32))).floor()).sin_cos();
                c * (a - p as f64) + s * (b - q as f64)
            };
            let l0 = |p: f64, q: f64, t: f64| p + (q - p) * t;
            let v = std::f64::consts::SQRT_2 * l0(l0(g(0, 0), g(1, 0), f(a)), l0(g(0, 1), g(1, 1), f(a)), f(b));
            (slope / 0.7).clamp(0.1, 1.0) * 0.047 * (l / 1.41f64).powf(1.07) / 0.305 * v
        }).sum()
    }
    fn fft(a: &mut [(f64, f64)]) {
        let n = a.len();
        if n == 1 { return; }
        let (mut e, mut o): (Vec<_>, Vec<_>) = (a.iter().step_by(2).copied().collect(), a.iter().skip(1).step_by(2).copied().collect());
        fft(&mut e);
        fft(&mut o);
        for k in 0..n / 2 {
            let (s, c) = (-TAU * k as f64 / n as f64).sin_cos();
            let t = (c * o[k].0 - s * o[k].1, c * o[k].1 + s * o[k].0);
            a[k] = (e[k].0 + t.0, e[k].1 + t.1);
            a[k + n / 2] = (e[k].0 - t.0, e[k].1 - t.1);
        }
    }
    /// RMS height (mm) at wavelengths 0.25 to 0.5, 0.5 to 1 and 1 to 2 m (Hann window, 2D, as research 05).
    fn octaves(h: &[f64]) -> [f64; 3] {
        let w: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (TAU * i as f64 / N as f64).cos()).collect();
        let m = h.iter().sum::<f64>() / h.len() as f64;
        let mut a: Vec<(f64, f64)> = (0..N * N).map(|c| ((h[c] - m) * w[c % N] * w[c / N], 0.0)).collect();
        for _ in 0..2 {
            for r in a.chunks_mut(N) { fft(r); }
            a = (0..N * N).map(|c| a[c % N * N + c / N]).collect();
        }
        let f = |k: usize| (if k > N / 2 { k as f64 - N as f64 } else { k as f64 }) / (N as f64 * DX);
        let mut p = [0.0; 3];
        for (c, z) in a.iter().enumerate() {
            let l = 1.0 / f(c % N).hypot(f(c / N)).max(1e-9);
            for (k, q) in p.iter_mut().enumerate() {
                let lo = 0.25 * (1 << k) as f64;
                if l >= lo && l < 2.0 * lo { *q += z.0 * z.0 + z.1 * z.1; }
            }
        }
        // mean of the squared window: (3/8)^2
        p.map(|v| 1000.0 * (v / (N as f64).powi(4) / 0.140_625).sqrt())
    }
    /// Octaves (mean power of 8 places), cover and mean height of the stones.
    fn see(f: impl Fn(f64, f64, u32) -> f64 + Sync) -> ([f64; 3], f64, f64) {
        let r: Vec<_> = std::thread::scope(|s| {
            let j: Vec<_> = (0..2).map(|t| { let f = &f; s.spawn(move || (0..4).map(|k| {
                let seed = mix(77 + 4 * t + k);
                let h: Vec<f64> = (0..N * N).map(|c| f((c % N) as f64 * DX + 500.0, (c / N) as f64 * DX + 900.0, seed)).collect();
                (octaves(&h), h.iter().filter(|v| **v > 0.0).count() as f64 / h.len() as f64, h.iter().sum::<f64>() / h.len() as f64)
            }).collect::<Vec<_>>()) }).collect();
            j.into_iter().flat_map(|j| j.join().unwrap()).collect()
        });
        let n = r.len() as f64;
        (std::array::from_fn(|k| (r.iter().map(|q| q.0[k].powi(2)).sum::<f64>() / n).sqrt()), r.iter().map(|q| q.1).sum::<f64>() / n, r.iter().map(|q| q.2).sum::<f64>() / n)
    }

    /// The survey writes volumes in steps of 5 % of the soil, so a fifth either way is as good as it knows.
    #[test]
    fn cover_is_the_surveys() {
        for (stony, want) in [(0.62, 0.033), (0.45, 0.024)] {
            let (_, c, mean) = see(|x, y, s| stones(x, y, stony, s));
            println!("stony {stony}: cover {:.2} %, mean height {:.1} mm", 100.0 * c, 1000.0 * mean);
            assert!((c / want - 1.0).abs() < 0.2, "{c} against {want}");
            assert!(mean < 0.005); // under half the lidar's own noise
        }
    }

    /// Foothill lidar, 1 to 2 m, carried down with that class's spectrum (research 05, beta 3.61): 18.2,
    /// 10.4 and 5.9 mm. Margin 3 dB, the amplitude tolerance of research 05, fixed before the first run.
    #[test]
    fn stones_and_noise_do_not_fill_the_band_twice() {
        let slope = 0.40;
        let noise_only = see(|x, y, s| noise(x, y, slope, s)).0;
        let stones_only = see(|x, y, s| stones(x, y, 0.45, s)).0;
        let both = see(|x, y, s| noise(x, y, slope, s) + stones(x, y, 0.45, s)).0;
        println!("mm at 0.25-0.5, 0.5-1, 1-2 m: noise {noise_only:.1?} stones {stones_only:.1?} both {both:.1?}");
        for (got, want) in both.iter().zip([5.9, 10.4]) {
            assert!((20.0 * (got / want).log10()).abs() < 3.0, "{got:.1} against {want}");
        }
    }

    /// Quartzite stones (0.180) on colluvium (0.090): the mean stays within 3 % at every distance.
    #[test]
    fn mean_colour_stays() {
        let mean = |k: f64| { let c = (COVER[0] + COVER[1]) * 0.62; c * 0.180 + (1.0 - c) * 0.090 * k };
        println!("mean colour with stones: {:.4} plain, {:.4} balanced", mean(1.0) / 0.090, mean(between(0.62, 2.0)) / 0.090);
        assert!((mean(between(0.62, 2.0)) / 0.090 - 1.0).abs() < 0.003 && mean(1.0) / 0.090 > 1.03);
    }

    /// The numbers copied above must still be terrain's.
    #[test]
    fn terrain_constants_are_current() {
        let t = include_str!("../../terrain/src/height.rs");
        for s in ["A0: f64 = 0.047;", "LAMBDA0: f64 = 1.41;", "BETA_H: f64 = 1.07;", "SLOPE_REF: f64 = 0.7;", "GNOISE_RMS: f64 = 0.305;"] { assert!(t.contains(s), "{s}"); }
    }
}
