//! Moraines from 32 m down to 1 m: recessional ridges, hummocks and kettles, and the stony ground between
//! (lane form-moraines, stream 8). Numbers and sources: docs/research/landforms/moraines.md.
//!
//! The big ridges are in the survey. What is missing there follows three rules measured on lidar:
//! 1. every octave has nearly the same slope (about 3 to 6 parts in 100), 0.72 times as much on the
//!    low, sandy moraines at the canyon mouths as on the blocky ones above 2,250 m;
//! 2. it grows where the coarse ground is curved, by 1.6 at 16 m and by 1.2 at 4 m;
//! 3. ridges run with the coarse form: along the contour where that bends along the fall, down the fall
//!    where it bends across.
//!
//! Cost of `raw`: 48 hashes and 10 square roots (7 of them the same for a whole page).
#[path = "site.rs"]
mod site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 8 * 256;
/// Largest height of one bump, m, at levels 18, 19 and 20 (cells of 32, 16 and 8 m).
const BUMP: [f32; 3] = [2.6, 1.45, 0.6];
/// Height of a half-buried stone or frost mound, m: one per cell of level 21 (4 m).
const MOUND: f32 = 0.32;
/// Height of the ground noise, m, at levels 22 to 24 (cells of 2, 1 and 0.5 m).
const NOISE: [f32; 3] = [0.12, 0.06, 0.03];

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
    let slope = s.slope();
    let bend2 = s.curv[0] * s.curv[0] + s.curv[1] * s.curv[1];
    let bent = ramp(0.0, 0.03, bend2.sqrt());
    let size = (0.72 + 0.28 * ramp(1850.0, 2250.0, s.elev)) * (1.0 - 0.25 * ramp(0.45, 0.65, slope));
    // The fall direction, fading out where it has no meaning: on level ground, and where it turns within 16 m.
    let g2 = slope * slope;
    let w = 1.0 / (g2 + 0.0025 + 256.0 * bend2).sqrt();
    let (wx, wy, flat) = (s.grad[0] * w, s.grad[1] * w, 1.0 - g2 * w * w);
    // 1: the coarse ground bends along the fall, so ridges follow the contour. -1: they run down the fall.
    let t = (s.curv[0] * s.curv[0] - s.curv[1] * s.curv[1]) / (bend2 + 1e-4);
    let m = &s.metric;
    let len2 = |v: [f32; 2]| v[0] * v[0] + v[1] * v[1];
    let width2 = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).powi(2) / len2(m[0]).max(len2(m[1]));

    let mut h = 0.0;
    let mut patch = 1.0;
    for (n, top) in BUMP.into_iter().enumerate() {
        let level = 18 + n as u32;
        let cell = 1.0 / (1u32 << n) as f32;
        let t = if n == 2 { 0.4 * t } else { t };
        // Inverse squares of the half widths along and across the fall, in cells: 0.38 and 1 for a ridge.
        let k = |t: f32| 2.8 + 3.0 * t + 1.2 * t * t;
        let (ku, kv) = (k(t), k(-t));
        let mut sum = 0.0;
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM + n as u32);
            let (a, b) = ((unit(r[0]) - 0.5) * cell, (unit(r[1]) - 0.5) * cell);
            let d = s.from_cell(level, ci, cj);
            let (x, y) = (d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]);
            let (u, v) = (x * wx + y * wy, y * wx - x * wy);
            let q = 1.0 - (2.8 * flat * (x * x + y * y) + ku * u * u + kv * v * v) / (width2 * cell * cell);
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
        let q = 1.0 - (x * x + y * y) * (6.0 - 5.0 * z) * 64.0 / width2;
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
