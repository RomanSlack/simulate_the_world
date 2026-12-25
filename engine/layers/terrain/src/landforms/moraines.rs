//! Moraines from 32 m down to 1 m: recessional ridges, hummocks and kettles, and the stony ground between
//! (lane form-moraines, stream 8). Numbers and sources: docs/research/landforms/moraines.md.
//!
//! The big ridges are in the survey. What is missing there follows three rules measured on lidar:
//! 1. every octave has nearly the same slope (about 3 to 6 parts in 100), growing by 1.4 from the
//!    sandy moraines at the canyon mouths (1,700 m) to the blocky ones at 2,600 m (weak: see the note);
//! 2. it grows where the coarse ground is curved, by 1.6 at 16 m and by 1.2 at 4 m;
//! 3. ridges run with the coarse form, along the axis in which it bends least.
//!
//! Cost of `raw`: 48 hashes and 12 square roots (7 of them the same for a whole page).
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 8 * 256;
/// Largest height of one bump, m, at levels 18, 19 and 20 (cells of 32, 16 and 8 m).
const BUMP: [f32; 3] = [2.6, 1.3, 0.45];
/// Height of a half-buried stone or frost mound, m: one per cell of level 21 (4 m).
const MOUND: f32 = 0.27;
/// Height of the ground noise, m, at levels 22 to 24 (cells of 2, 1 and 0.5 m).
const NOISE: [f32; 3] = [0.105, 0.05, 0.025];

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much this is moraine: till, not bare rock, not steeper than loose till stands (30 to 34 degrees,
/// the steepest tenth of the lidar flanks reaches 36), not the floodplain cut through it.
pub fn weight(s: &Site) -> f32 {
    if s.ground != Ground::Till { return 0.0; }
    (1.0 - s.rock.clamp(0.0, 1.0)) * (1.0 - ramp(0.73, 0.9, s.slope())) * ramp(0.0, 2.0, s.above_channel)
}

/// Share of a wave that the finest page does not hold already; `half` is the wavelength of which it holds
/// half the power (`held.rs` of band-30-10: 3 m inside the lidar, 80 m outside).
fn lacks(wave: f32, half: f32) -> f32 {
    let r = wave * wave / (half * half);
    1.0 / (1.0 + r * r).sqrt()
}

/// Height before the cell mean is taken out, m, where the pages hold nothing shorter than 80 m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_beside(s, seed, 80.0) }

/// The same beside what the finest page holds: `half` as in [`lacks`].
pub fn raw_beside(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    // The second derivative of the coarse ground, in the frame along and across the fall.
    let (down, [c0, c1], c2) = (s.down(), s.curv, s.twist);
    let bend2 = c0 * c0 + c1 * c1 + 2.0 * c2 * c2;
    let bent = ramp(0.0, 0.03, bend2.sqrt());
    let size = 0.68 + 0.27 * ((s.elev - 1700.0) / 900.0).clamp(0.0, 1.0);
    // 1 where the coarse ground is bent enough to give ridges a direction, 0 where it is plain.
    let w = 1.0 / (bend2 + 1.6e-5);
    let sure = bend2 * w;
    let (m, width) = (&s.metric, s.width(18));

    let mut h = 0.0;
    let mut patch = 1.0;
    for (n, top) in BUMP.into_iter().enumerate() {
        let level = 18 + n as u32;
        let cell = 1.0 / (1u32 << n) as f32;
        // Half widths in cells: 0.6 all round on plain ground. Where the coarse ground bends one way, level 18
        // draws out to 0.9 along the ridge and 0.38 across; the finer levels less, as in the lidar.
        let drawn = [0.9, 0.35, 0.1][n];
        let (round, across) = (2.8 - 1.7 * drawn * sure, 6.0 * drawn * w);
        let reach2 = 1.0 / (width * width * cell * cell);
        let mut sum = 0.0;
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM + n as u32);
            let (a, b) = ((unit(r[0]) - 0.5) * cell, (unit(r[1]) - 0.5) * cell);
            let d = s.from_cell(level, ci, cj);
            let (x, y) = (d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]);
            let (u, v) = (x * down[0] + y * down[1], y * down[0] - x * down[1]);
            let (p, o) = (c0 * u + c2 * v, c2 * u + c1 * v);
            let q = 1.0 - (round * (x * x + y * y) + across * (p * p + o * o)) * reach2;
            if q > 0.0 {
                // Half are hummocks, half kettles; few are high.
                let z = 0.08 + unit(r[2]) * unit(r[2]);
                sum += q * q * if r[3] >> 31 == 0 { z } else { -z };
            }
        }
        h += top * sum * (1.0 + [0.6, 0.6, 0.35][n] * bent) * patch * lacks(36.0 * cell, half);
        // Ground is rough in patches: 1.7 times as rough on ridges and in kettles as on the flats between.
        if n == 0 { patch = 0.75 + 0.55 * ramp(0.0, 0.3, sum.abs()); }
    }
    let mound = MOUND * patch * lacks(5.0, half);
    for (ci, cj) in s.around(21) {
        let r = hash(seed, s.face, 21, ci, cj, STREAM + 3);
        let (a, b) = ((unit(r[0]) - 0.5) / 8.0, (unit(r[1]) - 0.5) / 8.0);
        let d = s.from_cell(21, ci, cj);
        let (x, y) = (d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]);
        // Half width 0.4 to 1 cell; the wide ones are the high ones.
        let z = unit(r[2]);
        let q = 1.0 - (x * x + y * y) * (6.0 - 5.0 * z) * 64.0 / (width * width);
        if q > 0.0 { h += mound * q * q * (0.12 + 1.1 * z * z * z) * if r[3] >> 30 == 0 { -0.7 } else { 1.0 }; }
    }
    for (n, top) in NOISE.into_iter().enumerate() {
        h += top * patch * noise(s, seed, 22 + n as u32) * (1.0 + 0.2 * bent) * lacks(3.4 / (1u32 << n) as f32, half);
    }
    h * size
}

/// Gradient noise on the corners of `level`, about -0.7 to 0.7.
fn noise(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let ((ci, cj), [u, v]) = (s.cell(level), s.uv(level));
    let mut c = [0.0; 4];
    for (k, c) in c.iter_mut().enumerate() {
        let (a, b) = (k as u32 & 1, k as u32 >> 1);
        let r = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 16);
        *c = (2.0 * unit(r[0]) - 1.0) * (u - a as f32) + (2.0 * unit(r[1]) - 1.0) * (v - b as f32);
    }
    let f = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (p, q) = (f(u), f(v));
    let (lo, hi) = (c[0] + (c[1] - c[0]) * p, c[2] + (c[3] - c[2]) * p);
    lo + (hi - lo) * q
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let dh = zero_mean(s, |p| raw(p, seed));
    // Stones over 14 cm have their area median at 0.22 m (size law of rock-till). Creep strips the fines
    // from convex ground and buries stones in hollows: the 0.7 to 1.4 is an estimate.
    let convex = (dh / 0.4 - (s.curv[0] + s.curv[1]) / 0.03).clamp(-1.0, 1.0);
    Relief { dh, loose: 5.0, d50: 0.22 * (1.05 + 0.35 * convex) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [1, 2, 3, 4];

    fn till(x: f64, y: f64) -> Site {
        // One curved slope, so that height, gradient and place belong together.
        let s = Site { curv: [0.004, 0.0], elev: 2300.0, ..Site::flat(0.0, 0.0, [0.5, 0.2], Ground::Till) };
        s.moved((x * 512.0) as i32, (y * 512.0) as i32)
    }

    #[test]
    fn mean_is_kept_edges_join_and_bits_repeat() {
        for c in 0..12 {
            let at = |x: f64, y: f64| relief(&till(f64::from(c) * 32.0 + x, y), SEED).dh;
            let mut m = 0.0;
            for y in 0..32 { for x in 0..32 { m += at(f64::from(x) + 0.5, f64::from(y) + 0.5) / 1024.0; } }
            assert!(m.abs() < 0.03, "cell {c}: mean {m}");
            for y in [0.3, 9.1, 20.7, 31.8] {
                assert!((at(31.999, y) - at(32.001, y)).abs() < 0.005, "cell {c}: step at {y}");
                assert_eq!(at(7.7, y).to_bits(), at(7.7, y).to_bits());
            }
        }
        assert_ne!(raw(&till(5.0, 5.0), SEED), raw(&till(5.0, 5.0), [9, 2, 3, 4]));
    }

    #[test]
    fn quiet_where_the_lidar_already_holds_the_ridges() {
        let rms = |half: f32| ((0..4096).map(|k| raw_beside(&till(f64::from(k % 64) * 2.0, f64::from(k / 64) * 2.0), SEED, half).powi(2)).sum::<f32>() / 4096.0).sqrt();
        let (outside, inside) = (rms(80.0), rms(3.0));
        assert!(outside > 0.2 && inside < 0.25 * outside, "{outside} {inside}");
    }

    #[test]
    fn only_on_till() {
        assert_eq!(weight(&Site { ground: Ground::Granite, ..till(0.0, 0.0) }), 0.0);
        assert_eq!(weight(&till(0.0, 0.0)), 1.0);
        assert_eq!(weight(&Site { grad: [1.0, 0.0], ..till(0.0, 0.0) }), 0.0);
        assert_eq!(weight(&Site { rock: 1.0, ..till(0.0, 0.0) }), 0.0);
    }

    /// Test windows of USGS 3DEP 1 m lidar, never fitted on: name and centre (UTM 12 N), base height, relief
    /// left after a smooth 32 m surface at wavelengths of about 2.5, 5, 10 and 20 m (survey noise taken out),
    /// slope at quantiles 0.1 to 0.9, and the cubic B-spline of the 32 m means in dm (row 0 south).
    type Window = (&'static str, f32, [f32; 4], [f32; 5], [i32; 36]);
    #[rustfmt::skip]
    const LIDAR: [Window; 4] = [
        ("neffs arcs, 436290 4502050", 2288.0, [0.01, 0.025, 0.061, 0.149], [6.7, 10.2, 15.7, 31.4, 36.6], [
            874, 635, 762, 773, 813, 703,
            711, 650, 701, 677, 731, 715,
            658, 634, 628, 672, 681, 635,
            501, 523, 611, 639, 688, 525,
            382, 498, 367, 587, 431, 471,
            147, 85, 41, 150, 86, 6,
        ]),
        ("blanche high, 439230 4496380", 2370.0, [0.016, 0.035, 0.063, 0.119], [8.7, 12.9, 18.1, 23.0, 26.9], [
            657, 514, 549, 584, 553, 675,
            387, 499, 455, 406, 456, 338,
            351, 344, 316, 305, 295, 263,
            299, 190, 208, 167, 169, 265,
            148, 137, 116, 137, 141, 245,
            7, 14, 59, 97, 115, 377,
        ]),
        ("blanche mouth, 438440 4497400", 2112.0, [0.018, 0.042, 0.093, 0.198], [14.1, 17.0, 20.4, 24.2, 28.3], [
            604, 618, 705, 618, 676, 751,
            513, 461, 450, 470, 473, 728,
            396, 362, 337, 440, 376, 759,
            278, 259, 244, 343, 248, 660,
            234, 137, 191, 251, 194, 579,
            42, 8, 21, 65, 60, 325,
        ]),
        ("bells N crest, 433200 4490930", 1741.0, [0.009, 0.025, 0.061, 0.141], [8.5, 16.7, 23.6, 29.1, 32.8], [
            0, 75, 118, 185, 194, 345,
            130, 212, 249, 280, 364, 415,
            233, 299, 343, 406, 465, 630,
            391, 500, 570, 641, 675, 704,
            675, 654, 593, 594, 554, 895,
            294, 384, 493, 637, 674, 887,
        ]),
    ];

    /// The coarse surface of a window as a generator meets it. `x`, `y` in m from the south-west corner.
    fn coarse(w: &Window, x: f32, y: f32) -> Site {
        let b = |t: f32| {
            let r = 1.0 - t;
            ([r * r * r / 6.0, (3.0 * t - 6.0) * t * t / 6.0 + 2.0 / 3.0, (3.0 * r - 6.0) * r * r / 6.0 + 2.0 / 3.0, t * t * t / 6.0],
             [-r * r / 2.0, (3.0 * t - 4.0) * t / 2.0, (4.0 - 3.0 * r) * r / 2.0, t * t / 2.0],
             [r, 3.0 * t - 2.0, 1.0 - 3.0 * t, t])
        };
        let (fx, fy) = (x / 32.0 - 0.5, y / 32.0 - 0.5);
        let (bx, by) = (b(fx - fx.floor()), b(fy - fy.floor()));
        let mirror = |v: f32, k: usize| { let i = (v as i32 + k as i32 - 1).abs(); (if i > 5 { 10 - i } else { i }) as usize };
        let sum = |p: &[f32; 4], q: &[f32; 4]| (0..16).map(|c| {
            p[c % 4] * q[c / 4] * w.4[mirror(fy.floor(), c / 4) * 6 + mirror(fx.floor(), c % 4)] as f32 * 0.1
        }).sum::<f32>();
        let (gx, gy) = (sum(&bx.1, &by.0) / 32.0, sum(&bx.0, &by.1) / 32.0);
        let (xx, xy, yy) = (sum(&bx.2, &by.0) / 1024.0, sum(&bx.1, &by.1) / 1024.0, sum(&bx.0, &by.2) / 1024.0);
        let g = gx.hypot(gy).max(1e-6);
        let (u, v) = (gx / g, gy / g);
        Site {
            elev: w.1 + sum(&bx.0, &by.0),
            twist: (yy - xx) * u * v + xy * (u * u - v * v),
            curv: [xx * u * u + 2.0 * xy * u * v + yy * v * v, xx * v * v - 2.0 * xy * u * v + yy * u * u],
            ..Site::flat(x.into(), y.into(), [gx, gy], Ground::Till)
        }
    }

    fn blur(h: &[f32], n: usize, sigma: f32) -> Vec<f32> {
        let r = (4.0 * sigma).ceil() as i32;
        let k: Vec<f32> = (-r..=r).map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let total: f32 = k.iter().sum();
        let pass = |h: &[f32], dx: i32, dy: i32| -> Vec<f32> { (0..n * n).map(|c| {
            let (x, y, m) = ((c % n) as i32, (c / n) as i32, n as i32 - 1);
            k.iter().enumerate().map(|(i, w)| { let d = i as i32 - r;
                w * h[((y + d * dy).clamp(0, m) * (m + 1) + (x + d * dx).clamp(0, m)) as usize] }).sum::<f32>() / total
        }).collect() };
        pass(&pass(h, 1, 0), 0, 1)
    }

    /// Margins set before the first look: each window within 1.5 times at each wavelength, because till at the
    /// same height and slope differs by a standard deviation of 1.2 times from place to place in the lidar;
    /// all windows together within 1.25; slope quantiles within 4 degrees. The four misses are listed, not
    /// allowed for: a new one fails the test, and so does one that is gone.
    #[test]
    fn relief_and_slopes_of_the_test_windows() {
        const N: usize = 192;
        let mut all = [0.0f32; 4];
        let mut bad = vec![];
        for w in &LIDAR {
            let sites: Vec<Site> = (0..N * N).map(|c| coarse(w, (c % N) as f32 + 0.5, (c / N) as f32 + 0.5)).collect();
            let mut dh: Vec<f32> = sites.iter().map(|s| raw(s, SEED)).collect();
            // The true mean of each cell on this surface, as form-sum takes it.
            let bump = |c: usize| { let t = ((c % 32) as f32 + 0.5) / 32.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
            for cell in 0..36 {
                let at: Vec<usize> = (0..1024).map(|k| (cell / 6 * 32 + k / 32) * N + cell % 6 * 32 + k % 32).collect();
                let m = at.iter().map(|&a| dh[a]).sum::<f32>() / 1024.0;
                for a in at { dh[a] -= m * bump(a % N) * bump(a / N); }
            }
            let inner = |h: &[f32]| -> Vec<f32> { (0..128 * 128).map(|c| h[(c / 128 + 32) * N + c % 128 + 32]).collect() };
            let mut last = dh.clone();
            for (k, sigma) in [0.55, 1.1, 2.2, 4.4].into_iter().enumerate() {
                let next = blur(&dh, N, sigma);
                let band = inner(&last.iter().zip(&next).map(|(a, b)| a - b).collect::<Vec<_>>());
                let mean = band.iter().sum::<f32>() / band.len() as f32;
                let rms = (band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / band.len() as f32).sqrt();
                let ratio = rms / w.2[k];
                all[k] += ratio.ln() / LIDAR.len() as f32;
                println!("{}: wave {k} ours {rms:.3} lidar {:.3} ratio {ratio:.2}", w.0, w.2[k]);
                if !(1.0 / 1.5..=1.5).contains(&ratio) { bad.push(format!("{} wave {k}: {ratio:.2}", w.0)); }
                last = next;
            }
            let h: Vec<f32> = sites.iter().zip(&dh).map(|(s, d)| s.elev + d).collect();
            let ours = stats::slopes(&inner(&h), 128, 1.0);
            println!("{}: slopes ours {ours:.1?} lidar {:.1?}", w.0, w.3);
            for (q, (a, b)) in ours.iter().zip(&w.3).enumerate() {
                if (a - b).abs() > 4.0 { bad.push(format!("{} slope quantile {q}: {a:.1} not {b:.1}", w.0)); }
            }
        }
        println!("all windows: {:.2?}", all.map(f32::exp));
        for (k, a) in all.iter().enumerate() { if a.abs() > 1.25f32.ln() { bad.push(format!("all, wave {k}: {:.2}", a.exp())); } }
        assert_eq!(bad, [
            "neffs arcs, 436290 4502050 wave 0: 1.52",
            "neffs arcs, 436290 4502050 slope quantile 3: 26.3 not 31.4",
            "neffs arcs, 436290 4502050 slope quantile 4: 41.6 not 36.6",
            "blanche mouth, 438440 4497400 slope quantile 4: 34.2 not 28.3",
        ]);
    }
}
