//! Rock glaciers from 32 m down to 1 m: ridges and furrows, melt hummocks, coarse blocky skin
//! (lane form-rockglaciers, stream 24). Numbers and sources: docs/research/landforms/rockglaciers.md.
//!
//! The tongue and its steep front are in the survey. Missing there is the skin: the blocky layer on
//! creeping ice buckles where the flow is squeezed (Loewenherz et al. 1989, Frehner et al. 2015).
//! The folds are phasor noise: every level-17 cell carries two waves of a drawn direction and phase, the
//! waves are added as complex numbers, and the height is the cosine of the sum's phase. So ridges run
//! on, bend, fork and end, and keep one height. The fall only decides how loud each wave is: a wave
//! turned by the fall itself sheared into scratches where the slope turns.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 24 * 256;
/// Which places carry one is a fact of the planet, so `weight` has no layer seed: its hash uses this.
const PLACE: [u32; 4] = [0x726f_636b, 0x676c_6163, 0x6965_7273, 24];
/// Share of level-15 cells (about 250 m) that hold a rock glacier, if the ground suits. In the high Wasatch
/// tile listed rock glaciers are 3.5% of the ground that suits by height, slope, cliff and aspect.
const SHARE: f32 = 0.04;
/// Crest to crest, m.
const SPACING: f32 = 31.0;
/// Ridge height above the mean, m.
const RIDGE: f32 = 1.7;
/// How much quieter a wave straight down the fall is than one across it, except on convex ground.
const STEER: f32 = 0.65;
/// How far rough and smooth patches differ.
const PATCH: f32 = 0.8;
/// Largest height of one lump, m, at levels 19 and 20 (cells of 16 and 8 m).
const LUMP: [f32; 2] = [1.4, 0.42];
/// Height of the block noise, m, at levels 21 to 23 (cells of 4, 2 and 1 m).
const NOISE: [f32; 3] = [0.28, 0.11, 0.065];

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sine and cosine of a turn given as 0 to 1, by polynomial, the same on every machine.
fn turn(t: f32) -> [f32; 2] {
    let half = |t: f32| {
        let t = t - (t + 0.5).floor();
        let y = 8.0 * t - 16.0 * t * t.abs();
        y * (0.775 + 0.225 * y.abs())
    };
    [half(t), half(t + 0.25)]
}

/// How much this is a rock glacier: loose ground below a cliff, high, shaded, 8 to 30 degrees, and one
/// of the few places that has one.
pub fn weight(s: &Site) -> f32 {
    if !matches!(s.ground, Ground::Till | Ground::Colluvium) { return 0.0; }
    let slope = s.slope();
    let north = s.grad[1] / (slope * slope + 0.01).sqrt();
    let fits = (1.0 - s.rock.clamp(0.0, 1.0)) * ramp(2550.0, 2850.0, s.elev) * ramp(60.0, 140.0, s.cliff_above)
        * ramp(0.08, 0.18, slope) * (1.0 - ramp(0.62, 0.8, slope)) * (0.25 + 0.75 * ramp(-0.7, 0.4, -north));
    if fits <= 0.0 { return 0.0; }
    // One round stamp per chosen cell, 110 to 190 m in radius, cut off before the 3 x 3 cells end.
    let width = s.width(15);
    let mut most = 0.0f32;
    for (ci, cj) in s.around(15) {
        let r = hash(PLACE, s.face, 15, ci, cj, STREAM);
        if r[0] >= (SHARE * 4_294_967_296.0) as u32 { continue; }
        let (a, b) = ((unit(r[1]) - 0.5) * 8.0, (unit(r[2]) - 0.5) * 8.0);
        let d = s.from_cell(15, ci, cj);
        let m = &s.metric;
        let (x, y) = (d[0] - 0.8 * (a * m[0][0] + b * m[1][0]), d[1] - 0.8 * (a * m[0][1] + b * m[1][1]));
        let reach = (0.55 + 0.4 * unit(r[3])) * width;
        most = most.max(1.0 - ramp(0.6, 1.0, x.hypot(y) / reach));
    }
    fits * most
}

/// Height before the cell mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let [ridge, a, b, n0, n1, n2] = parts(s, seed);
    // Rough and smooth patches of some 60 m.
    let patch = 1.0 + PATCH * noise(s, seed, 17);
    let calm = (1.0 - 0.35 * ramp(0.3, 0.7, s.slope())) * patch * patch;
    (RIDGE * ridge + LUMP[0] * a + LUMP[1] * b + NOISE[0] * n0 + NOISE[1] * n1 + NOISE[2] * n2) * calm
}

/// Ridges, lumps and block noise, each of about unit height: 48 hashes (`raw` adds 4), about 10 square roots, 1.6 us on a loaded pod.
fn parts(s: &Site, seed: [u32; 4]) -> [f32; 6] {
    let m = &s.metric;
    // The fall direction, fading out on level ground, where it has no meaning.
    let w = 1.0 / (s.slope().powi(2) + 0.0025).sqrt();
    let (wx, wy) = (-s.grad[0] * w, -s.grad[1] * w);
    // Behind the front the ground is convex and ridges of every direction occur; elsewhere most run
    // down the fall (lidar: 57% within 30 degrees of it, against 19% within 30 degrees of the contour).
    let convex = ramp(0.0, 0.006, -s.curv[0].min(s.curv[1]));
    let width = s.width(17);
    let reach = 1.0 / (1.25 * width).powi(2);
    let (mut re, mut im) = (0.0, 0.0);
    for (ci, cj) in s.around(17) {
        let d = s.from_cell(17, ci, cj);
        for n in 0..2 {
            let r = hash(seed, s.face, 17, ci, cj, STREAM + 1 + n);
            // Jitter 0.2 of a cell, reach 1.25: inside the 3 x 3 cells.
            let (a, b) = ((unit(r[0]) - 0.5) * 0.8, (unit(r[1]) - 0.5) * 0.8);
            let (x, y) = (d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]);
            let q = 1.0 - (x * x + y * y) * reach;
            if q <= 0.0 { continue; }
            let [sn, cs] = turn(unit(r[2]));
            let c = cs * wx + sn * wy;
            let loud = q * q * (1.0 - (1.0 - convex) * STEER * c * c);
            let [i, r] = turn((x * cs + y * sn) / (SPACING * (0.75 + 0.5 * unit(r[3] << 8))) + unit(r[3]));
            re += loud * r;
            im += loud * i;
        }
    }
    let ridge = re / (re * re + im * im + 0.6).sqrt();
    let mut out = [ridge, 0.0, 0.0, 0.0, 0.0, 0.0];
    for n in 0..2 {
        let level = 19 + n as u32;
        let cell = 0.5 / (1u32 << n) as f32;
        let reach = 1.0 / (s.width(level)).powi(2);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM + 3 + n as u32);
            let (a, b) = ((unit(r[0]) - 0.5) * cell, (unit(r[1]) - 0.5) * cell);
            let d = s.from_cell(level, ci, cj);
            let (x, y) = (d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]);
            let q = 1.0 - (x * x + y * y) * reach;
            if q > 0.0 { out[1 + n] += q * q * (2.0 * unit(r[2]) - 1.0); }
        }
    }
    for n in 0..3 { out[3 + n] = noise(s, seed, 21 + n as u32); }
    out
}

/// Gradient noise on the corners of `level`, about -0.7 to 0.7.
fn noise(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let ((ci, cj), [u, v]) = (s.cell(level), s.uv(level));
    let mut c = [0.0; 4];
    for (k, c) in c.iter_mut().enumerate() {
        let (a, b) = (k as u32 & 1, k as u32 >> 1);
        let r = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 8);
        *c = (2.0 * unit(r[0]) - 1.0) * (u - a as f32) + (2.0 * unit(r[1]) - 1.0) * (v - b as f32);
    }
    let f = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (p, q) = (f(u), f(v));
    let (lo, hi) = (c[0] + (c[1] - c[0]) * p, c[2] + (c[3] - c[2]) * p);
    lo + (hi - lo) * q
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let dh = zero_mean(s, |p| raw(p, seed));
    // Blocks of the active layer: 0.5 m, smaller in the furrows where fines and snow gather. Estimate.
    Relief { dh, loose: 3.0, d50: 0.5 * (1.0 + 0.3 * (dh / RIDGE).clamp(-1.0, 1.0)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;

    const SEED: [u32; 4] = [11, 22, 33, 44];
    /// 128 m of lidar (USGS 3DEP 1 m, Utah 2020), centre in UTM 12 N, on a rock glacier that Johnson et
    /// al. (2021) list. `cells`: means over 32 m, 10 x 10 from the south-west, the window is the middle
    /// 4 x 4. `octaves` and `across` are of lidar minus the spline through the cells.
    struct Window { at: [u32; 2], elev: f32, slopes: [f32; 6], octaves: [f32; 5], across: f32, cells: [f32; 100] }
    const FIT: &[Window] = &[
        Window { at: [443297, 4494186], elev: 3187.0, slopes: [9.1, 13.0, 18.1, 24.7, 30.6, 36.4], octaves: [0.111, 0.206, 0.366, 0.574, 0.723], across: -0.30, cells: [3.9, -14.5, -23.5, -26.3, -19.9, -7.8, 9.1, 10.0, 15.9, 34.2, -9.2, -26.0, -32.2, -34.9, -22.6, -6.9, 3.2, 6.9, 19.3, 39.2, -21.9, -35.7, -41.8, -34.4, -24.0, -11.3, -1.2, 5.0, 20.8, 42.2, -37.6, -44.9, -40.5, -32.6, -22.8, -13.7, -7.0, 5.0, 23.0, 44.7, -50.4, -47.0, -37.0, -27.8, -19.2, -12.7, -6.5, 8.1, 27.9, 49.4, -54.3, -43.8, -32.2, -21.1, -17.4, -12.1, -1.4, 17.1, 36.7, 57.4, -55.7, -42.7, -28.6, -19.1, -13.9, -7.2, 6.3, 26.0, 47.0, 70.1, -50.9, -37.7, -24.9, -18.1, -10.5, 2.9, 19.4, 37.4, 57.5, 88.8, -41.2, -30.5, -19.9, -11.9, 1.3, 18.2, 35.8, 53.9, 73.1, 87.7, -34.2, -23.4, -10.8, 1.4, 17.2, 34.9, 57.0, 79.8, 91.8, 70.8] },
        Window { at: [443233, 4494058], elev: 3186.0, slopes: [14.2, 21.1, 27.2, 31.9, 35.8, 43.7], octaves: [0.132, 0.247, 0.443, 0.666, 1.118], across: -0.36, cells: [32.2, 90.0, 67.8, 43.6, 28.9, 22.9, 20.2, 21.4, 26.7, 33.1, 59.9, 74.6, 48.9, 28.3, 14.8, 7.8, 8.4, 11.2, 19.5, 33.0, 72.6, 57.4, 33.5, 13.6, 3.8, 3.1, 4.9, 6.0, 13.5, 27.0, 68.9, 43.8, 19.1, -1.3, -12.3, -13.1, -3.5, 0.2, 11.9, 16.0, 56.7, 30.9, 4.4, -14.0, -23.1, -25.9, -19.4, -7.4, 9.6, 10.4, 41.4, 15.9, -8.8, -25.5, -31.8, -34.4, -22.2, -6.4, 3.6, 7.4, 3.4, -5.0, -21.4, -35.2, -41.3, -33.9, -23.5, -10.9, -0.7, 5.4, -39.0, -31.7, -37.2, -44.4, -40.0, -32.1, -22.3, -13.2, -6.6, 5.5, -57.7, -53.4, -50.0, -46.5, -36.5, -27.4, -18.7, -12.2, -6.1, 8.5, -70.3, -63.8, -53.8, -43.3, -31.7, -20.7, -16.9, -11.6, -0.9, 17.6] },
        Window { at: [443361, 4493994], elev: 3212.0, slopes: [7.4, 14.0, 21.8, 32.8, 37.3, 42.3], octaves: [0.161, 0.304, 0.543, 0.82, 1.138], across: -0.50, cells: [59.4, 42.4, 28.0, 22.1, 23.0, 22.8, 29.6, 33.8, 34.7, 47.4, 30.7, 16.5, 11.0, 7.4, 9.1, 10.8, 21.0, 22.0, 24.1, 40.0, 3.1, -2.9, -5.5, -4.4, 0.9, 7.4, 11.8, 13.3, 17.9, 37.0, -11.0, -17.9, -17.4, -14.6, -6.3, 7.2, 8.3, 7.7, 17.6, 39.5, -22.0, -22.7, -20.9, -19.8, -12.3, 1.2, -2.8, 4.0, 22.1, 44.9, -38.0, -38.9, -29.3, -25.5, -13.9, -9.8, -7.2, 5.3, 27.0, 51.5, -48.9, -51.6, -45.2, -33.2, -16.2, -15.4, -9.4, 8.9, 31.9, 62.6, -57.5, -60.2, -47.9, -32.2, -22.1, -18.4, -6.1, 13.9, 37.5, 63.6, -67.1, -59.7, -49.3, -36.6, -26.5, -20.3, -4.6, 16.9, 41.6, 67.1, -65.8, -57.9, -48.1, -39.0, -32.3, -20.3, -2.4, 19.4, 43.5, 66.8] },
        Window { at: [442413, 4494158], elev: 2993.0, slopes: [8.8, 15.2, 25.6, 33.0, 37.0, 45.4], octaves: [0.151, 0.276, 0.475, 0.74, 1.077], across: -0.14, cells: [81.3, 66.2, 57.6, 47.6, 40.7, 36.7, 32.3, 29.6, 31.0, 37.9, 50.6, 45.8, 43.2, 36.7, 34.5, 28.8, 22.0, 18.8, 14.7, 11.2, 28.7, 25.5, 27.6, 27.7, 25.8, 20.5, 13.3, 13.8, 11.0, 5.3, 9.7, 7.3, 5.1, 6.2, 6.5, 6.8, 4.5, 11.3, 9.7, -1.5, -2.6, -5.5, -11.9, -15.6, -14.4, -8.8, -2.9, -2.5, -3.1, -5.8, -10.6, -13.2, -20.9, -25.8, -22.4, -15.6, -13.2, -8.1, -4.0, -2.7, -19.9, -23.9, -26.9, -26.8, -27.3, -26.0, -18.1, -7.7, -4.8, -4.8, -29.7, -33.2, -26.1, -22.5, -23.0, -24.6, -19.3, -13.2, -6.6, -3.0, -40.0, -37.2, -25.2, -21.9, -21.9, -24.0, -24.6, -20.2, -9.3, 0.2, -49.1, -38.4, -28.5, -23.4, -21.8, -22.1, -21.0, -12.3, -0.3, 6.1] },
        Window { at: [442349, 4494222], elev: 2979.0, slopes: [7.2, 11.8, 18.2, 24.7, 29.6, 36.8], octaves: [0.146, 0.269, 0.453, 0.675, 0.971], across: -0.14, cells: [86.2, 58.3, 42.8, 39.6, 41.6, 41.8, 39.8, 34.6, 27.4, 27.9, 56.5, 37.4, 23.8, 21.3, 19.2, 20.3, 20.6, 20.9, 18.5, 25.4, 45.2, 26.9, 11.5, 8.5, 2.2, -1.5, -0.3, 5.3, 11.2, 11.6, 34.0, 16.4, 3.4, 0.9, -6.8, -11.7, -8.3, -1.5, 0.9, 6.0, 22.4, 5.9, -5.8, -9.8, -12.8, -12.7, -13.2, -11.9, -4.0, 6.4, 10.3, -4.4, -15.6, -19.1, -12.0, -8.4, -9.0, -10.5, -5.2, 0.9, -2.3, -15.5, -25.9, -23.1, -11.1, -7.8, -7.8, -9.9, -10.5, -6.1, -13.7, -27.7, -35.0, -24.3, -14.4, -9.4, -7.7, -8.1, -6.9, 1.7, -29.9, -41.8, -43.9, -33.7, -27.2, -18.2, -18.6, -8.7, 3.0, 11.3, -45.8, -56.2, -52.4, -45.4, -39.1, -31.8, -17.9, -7.4, 4.3, 15.9] },
        Window { at: [442477, 4494094], elev: 3011.0, slopes: [11.2, 16.4, 22.6, 28.7, 33.2, 39.3], octaves: [0.151, 0.282, 0.52, 0.817, 1.363], across: -0.39, cells: [66.3, 52.5, 42.6, 35.3, 32.7, 35.1, 46.6, 63.6, 68.5, 56.2, 53.6, 39.5, 29.8, 24.2, 22.2, 25.9, 36.2, 53.0, 57.4, 52.3, 40.0, 30.0, 23.1, 19.1, 14.7, 12.0, 13.4, 20.3, 29.4, 40.7, 25.6, 19.1, 16.9, 11.2, 4.4, 1.2, -2.9, -6.4, 2.5, 22.5, 10.0, 10.1, 8.2, 2.9, -4.3, -3.8, -6.6, -12.3, -10.1, 6.3, -12.5, -11.4, -11.1, -10.8, -13.2, -6.3, -7.9, -19.1, -13.0, -3.8, -29.5, -33.2, -32.0, -26.4, -20.5, -20.1, -20.7, -23.4, -14.5, -4.8, -38.5, -43.4, -40.0, -33.2, -30.8, -25.7, -21.6, -20.3, -18.9, -8.1, -44.5, -44.4, -44.9, -43.6, -35.7, -25.3, -22.4, -22.4, -18.5, -12.4, -43.7, -40.1, -40.6, -42.2, -36.9, -30.8, -24.2, -20.6, -15.1, -7.6] },
        Window { at: [443856, 4494132], elev: 3071.0, slopes: [9.1, 13.2, 20.5, 28.5, 37.4, 51.7], octaves: [0.12, 0.224, 0.38, 0.624, 0.919], across: 0.23, cells: [76.6, 63.1, 54.8, 48.6, 45.4, 35.6, 17.6, 15.2, 26.0, 34.5, 68.0, 52.3, 42.9, 37.6, 36.4, 29.6, 13.5, 15.2, 20.0, 19.9, 59.7, 42.8, 32.3, 28.7, 29.1, 23.0, 10.0, 11.4, 8.4, -4.7, 50.2, 35.0, 24.4, 22.3, 23.1, 16.9, 5.0, -0.3, -11.1, -25.3, 45.5, 29.1, 18.5, 14.7, 17.0, 9.1, -1.7, -15.5, -31.2, -46.1, 42.5, 26.2, 14.4, 11.3, 9.9, 0.1, -13.2, -35.4, -53.4, -64.8, 40.0, 23.8, 11.2, 6.0, 1.0, -8.0, -25.3, -47.6, -64.6, -77.9, 37.5, 19.5, 4.6, -3.5, -10.9, -21.8, -37.8, -58.0, -74.4, -88.9, 32.9, 14.9, 1.6, -11.4, -21.5, -32.5, -50.9, -70.0, -85.8, -99.2, 26.9, 9.2, -3.7, -17.9, -33.4, -47.6, -63.2, -80.5, -94.8, -108.3] },
        Window { at: [440535, 4493816], elev: 3211.0, slopes: [11.6, 16.5, 22.7, 29.1, 35.5, 45.7], octaves: [0.137, 0.255, 0.453, 0.775, 1.169], across: -0.16, cells: [89.5, 82.9, 73.1, 65.9, 56.9, 54.7, 60.2, 68.9, 65.2, 63.2, 71.5, 51.6, 36.8, 30.4, 27.6, 28.7, 37.7, 48.3, 45.0, 34.9, 59.8, 36.8, 20.9, 13.7, 7.2, 5.3, 9.0, 12.6, 11.7, 0.7, 59.9, 36.9, 17.9, 5.9, -2.5, -6.4, -10.4, -10.7, -19.3, -28.8, 65.1, 41.8, 21.0, 6.7, -2.5, -12.0, -25.3, -29.1, -40.1, -49.3, 67.6, 46.1, 26.3, 8.4, -5.4, -15.5, -29.0, -35.2, -51.1, -65.7, 61.3, 45.6, 26.5, 8.6, -4.4, -16.3, -31.2, -49.5, -66.2, -77.6, 43.4, 33.2, 19.6, 3.5, -13.6, -29.4, -44.0, -64.4, -81.4, -91.7, 25.4, 16.5, 7.0, -11.1, -30.1, -47.2, -59.1, -76.0, -96.0, -106.9, 4.0, -1.9, -6.5, -23.6, -41.0, -56.2, -68.4, -88.3, -112.9, -135.3] },
    ];
    const TEST: &[Window] = &[
        Window { at: [442796, 4493813], elev: 3097.0, slopes: [8.0, 13.9, 21.6, 29.2, 33.9, 42.4], octaves: [0.15, 0.283, 0.503, 0.832, 1.061], across: 0.50, cells: [33.7, 34.8, 31.2, 27.7, 31.6, 37.5, 49.3, 63.8, 74.9, 81.9, 16.4, 18.7, 20.2, 16.5, 19.3, 24.5, 34.8, 46.3, 55.6, 62.9, 2.2, 5.2, 11.1, 9.5, 10.4, 15.6, 20.9, 29.8, 40.6, 50.4, -6.5, -6.1, 2.9, 5.8, 5.5, 6.4, 7.2, 15.6, 30.6, 41.9, -15.6, -14.9, -5.2, -0.9, 0.7, -1.5, -3.2, 2.9, 20.0, 36.1, -22.1, -20.4, -14.7, -7.7, -5.6, -7.2, -13.0, -7.9, 6.4, 23.3, -23.0, -23.1, -26.6, -18.8, -16.0, -18.1, -26.0, -18.9, -6.0, 12.3, -27.3, -30.0, -35.8, -35.0, -33.8, -35.5, -33.6, -25.6, -11.7, 9.8, -32.7, -35.9, -40.9, -44.0, -48.6, -45.2, -38.1, -26.6, -9.0, 12.0, -33.5, -40.5, -43.7, -47.6, -52.2, -48.6, -36.9, -19.6, 2.2, 21.5] },
        Window { at: [442924, 4493813], elev: 3127.0, slopes: [14.0, 23.0, 29.3, 34.1, 37.7, 46.8], octaves: [0.112, 0.205, 0.342, 0.551, 0.821], across: -0.22, cells: [2.0, 7.9, 19.7, 34.2, 45.3, 52.3, 52.5, 47.2, 52.5, 64.1, -10.4, -5.1, 5.2, 16.7, 26.0, 33.3, 35.3, 33.6, 39.9, 51.8, -19.2, -14.0, -8.7, 0.2, 11.0, 20.8, 23.1, 23.9, 33.5, 46.8, -24.1, -23.2, -22.4, -14.0, 1.0, 12.3, 17.6, 23.2, 34.8, 51.5, -28.9, -31.1, -32.8, -26.7, -9.6, 6.5, 15.5, 22.8, 35.9, 55.8, -35.2, -36.8, -42.6, -37.6, -23.3, -6.3, 9.4, 19.3, 33.2, 53.2, -45.6, -47.7, -55.6, -48.5, -35.6, -17.3, 3.3, 15.3, 32.2, 52.7, -63.4, -65.1, -63.2, -55.2, -41.3, -19.8, 1.3, 12.6, 28.7, 49.8, -78.2, -74.8, -67.7, -56.2, -38.6, -17.6, 0.5, 15.7, 33.9, 62.8, -81.8, -78.2, -66.5, -49.2, -27.4, -8.1, 8.7, 26.7, 47.5, 91.9] },
        Window { at: [442860, 4493685], elev: 3168.0, slopes: [23.2, 28.2, 32.1, 34.5, 35.9, 39.3], octaves: [0.083, 0.147, 0.259, 0.446, 0.574], across: -0.13, cells: [120.2, 133.1, 151.6, 169.8, 165.7, 144.2, 128.2, 121.9, 137.8, 147.4, 61.3, 62.5, 64.4, 76.6, 97.2, 96.3, 89.3, 85.0, 86.5, 100.9, 1.0, 2.3, 3.5, 7.5, 23.1, 44.7, 47.5, 53.5, 53.3, 47.7, -23.4, -28.0, -22.9, -16.1, -4.7, 9.5, 23.4, 32.1, 31.9, 25.2, -39.4, -42.9, -39.0, -33.1, -21.3, -6.8, 4.4, 11.3, 11.6, 6.3, -50.4, -54.1, -51.3, -46.1, -35.8, -24.2, -15.0, -7.7, -5.6, -7.4, -59.4, -61.1, -60.2, -55.0, -49.7, -40.8, -30.0, -20.2, -17.9, -17.0, -67.6, -64.8, -65.1, -64.2, -63.4, -54.9, -40.0, -28.7, -23.3, -17.8, -75.8, -71.4, -69.9, -72.1, -73.8, -67.7, -50.6, -34.5, -25.5, -18.2, -85.3, -78.2, -76.2, -77.8, -83.6, -78.5, -64.2, -47.3, -31.5, -21.6] },
        Window { at: [444204, 4494192], elev: 2964.0, slopes: [8.4, 13.2, 20.1, 28.5, 33.7, 39.1], octaves: [0.151, 0.28, 0.506, 0.783, 0.882], across: -0.35, cells: [77.7, 65.6, 57.8, 49.6, 40.1, 35.1, 29.9, 26.0, 32.2, 35.5, 59.9, 50.2, 41.9, 34.7, 26.8, 21.3, 17.6, 20.8, 25.1, 26.5, 45.0, 36.9, 28.8, 22.5, 15.9, 12.7, 8.7, 14.0, 18.4, 20.7, 30.9, 24.8, 18.3, 11.2, 9.0, 5.4, 3.3, 8.3, 15.5, 17.4, 18.5, 11.8, 8.6, 2.3, 1.7, -1.7, -2.9, 3.7, 12.2, 12.0, 9.5, -0.7, -4.3, -6.9, -1.8, -6.8, -6.9, -0.9, 3.6, 0.5, -0.1, -9.7, -15.5, -14.1, -8.3, -9.2, -11.5, -10.1, -7.8, -10.1, -11.4, -18.0, -24.2, -31.8, -28.3, -27.3, -30.7, -28.9, -22.5, -16.4, -20.9, -27.5, -36.7, -45.4, -45.4, -47.9, -49.0, -44.8, -31.4, -23.8, -30.3, -37.1, -46.6, -54.6, -57.6, -62.3, -61.4, -53.9, -43.8, -37.1] },
        Window { at: [444332, 4494128], elev: 2990.0, slopes: [7.9, 12.2, 17.3, 22.7, 27.8, 35.7], octaves: [0.132, 0.239, 0.406, 0.683, 0.587], across: -0.23, cells: [50.0, 39.6, 28.0, 24.7, 34.0, 45.1, 58.2, 76.9, 89.0, 78.6, 31.3, 25.7, 15.6, 9.5, 17.9, 24.7, 34.1, 47.7, 71.5, 89.3, 13.8, 8.8, 3.6, -0.3, 5.8, 9.1, 17.2, 29.0, 43.5, 62.3, 0.5, -5.0, -8.8, -5.5, -1.2, 0.2, 4.4, 13.9, 27.3, 42.6, -10.5, -13.6, -17.6, -12.3, -8.0, -5.6, -3.7, 6.0, 15.6, 28.6, -17.4, -21.0, -23.1, -18.0, -10.8, -8.9, -6.5, 0.7, 7.1, 18.1, -24.6, -28.0, -29.2, -22.6, -14.1, -14.3, -9.5, -5.4, 1.6, 8.6, -28.2, -33.1, -33.2, -27.2, -22.7, -25.8, -17.8, -12.2, -6.1, -0.3, -34.6, -35.5, -37.8, -36.4, -34.1, -36.4, -25.8, -19.3, -14.8, -8.1, -54.6, -53.6, -57.0, -55.2, -48.8, -42.7, -37.9, -34.5, -24.4, -15.7] },
        Window { at: [444204, 4494064], elev: 3012.0, slopes: [18.3, 22.4, 26.1, 29.7, 31.8, 35.0], octaves: [0.077, 0.139, 0.246, 0.414, 0.468], across: -0.90, cells: [111.7, 99.1, 86.1, 73.0, 60.6, 51.0, 47.8, 59.0, 69.5, 69.8, 90.2, 76.7, 64.5, 54.3, 44.6, 32.0, 24.6, 23.8, 33.3, 48.1, 70.5, 55.6, 46.0, 34.3, 28.9, 18.5, 6.9, 3.6, 13.0, 24.1, 47.6, 35.6, 28.3, 17.5, 10.3, 4.7, -5.5, -11.5, -3.2, 3.7, 30.3, 18.2, 10.5, 2.2, -7.3, -12.2, -17.5, -21.3, -15.2, -11.9, 12.6, 2.8, -5.4, -12.7, -20.6, -26.1, -29.8, -26.5, -22.3, -20.9, -2.4, -10.5, -18.6, -24.9, -31.5, -34.7, -38.6, -33.4, -29.0, -26.6, -16.4, -22.6, -29.0, -36.1, -38.4, -42.0, -44.1, -39.1, -31.8, -30.0, -28.8, -35.6, -38.8, -45.1, -45.7, -49.1, -50.2, -43.7, -35.2, -35.4, -37.9, -48.0, -51.6, -54.3, -49.2, -54.1, -54.3, -48.3, -43.8, -46.9] },
    ];

    fn basis(t: f32) -> [f32; 4] {
        [(1.0 - t).powi(3) / 6.0, (3.0 * t.powi(3) - 6.0 * t * t + 4.0) / 6.0,
         (-3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0) / 6.0, t.powi(3) / 6.0]
    }
    fn deriv(t: f32) -> [f32; 4] {
        [-(1.0 - t).powi(2) / 2.0, (3.0 * t * t - 4.0 * t) / 2.0, (-3.0 * t * t + 2.0 * t + 1.0) / 2.0, t * t / 2.0]
    }
    fn second(t: f32) -> [f32; 4] { [1.0 - t, 3.0 * t - 2.0, 1.0 - 3.0 * t, t] }
    /// Height, gradient and second derivatives (xx, xy, yy) of the cubic B-spline over the cells.
    fn spline(c: &[f32; 100], x: f32, y: f32) -> [f32; 6] {
        let (u, v) = (x / 32.0 + 2.5, y / 32.0 + 2.5);
        let (i, j) = (u.floor() as usize, v.floor() as usize);
        let (fx, fy) = ([basis(u.fract()), deriv(u.fract()), second(u.fract())], [basis(v.fract()), deriv(v.fract()), second(v.fract())]);
        let mut o = [0.0; 6];
        for b in 0..4 { for a in 0..4 {
            let h = c[(j + b - 1) * 10 + i + a - 1];
            for (k, (p, q)) in [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)].into_iter().enumerate() {
                o[k] += h * fx[p][a] * fy[q][b] / 32f32.powi((p + q) as i32);
            }
        } }
        o
    }
    /// Coefficients whose spline passes through the cells.
    fn through(m: &[f32; 100]) -> [f32; 100] {
        let mut c = *m;
        for _ in 0..25 {
            let at = |i: i32, j: i32| c[(j.clamp(0, 9) * 10 + i.clamp(0, 9)) as usize];
            let n = std::array::from_fn(|k| {
                let (i, j) = (k as i32 % 10, k as i32 / 10);
                let mut b = 0.0;
                for (dj, q) in [(-1, 1.0), (0, 4.0), (1, 1.0)] { for (di, p) in [(-1, 1.0), (0, 4.0), (1, 1.0)] {
                    b += p * q * at(i + di, j + dj) / 36.0;
                } }
                c[k] + m[k] - b
            });
            c = n;
        }
        c
    }
    /// The place in window `w`; `k` moves it to other addresses, so other draws.
    fn site(w: &Window, k: u32, x: f32, y: f32) -> Site {
        let [h, gx, gy, xx, xy, yy] = spline(&w.cells, x, y);
        let g = gx.hypot(gy) + 1e-6;
        let (dx, dy) = (-gx / g, -gy / g);
        Site {
            elev: w.elev + h, cliff_above: 200.0,
            curv: [xx * dx * dx + 2.0 * xy * dx * dy + yy * dy * dy, xx * dy * dy - 2.0 * xy * dx * dy + yy * dx * dx],
            ..Site::flat(f64::from(x) + f64::from((k + w.at[0] % 997) * 1280), f64::from(y), [gx, gy], Ground::Till)
        }
    }
    const N: usize = 128;
    /// `f` on 1 m, rows run north, with the mean of every 32 m cell taken out once, as form-sum does.
    fn level(w: &Window, k: u32, f: impl Fn(&Site) -> f32) -> Vec<f32> {
        let mut r: Vec<f32> = (0..N * N).map(|p| f(&site(w, k, (p % N) as f32 + 0.5, (p / N) as f32 + 0.5))).collect();
        let k = |t: usize| { let t = (t as f32 + 0.5) / 32.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        for c in 0..16 {
            let at = |p: usize| (c / 4 * 32 + p / 32) * N + c % 4 * 32 + p % 32;
            let m = (0..1024).map(|p| r[at(p)]).sum::<f32>() / 1024.0;
            for p in 0..1024 { r[at(p)] -= m * k(p % 32) * k(p / 32); }
        }
        r
    }
    fn made(w: &Window, k: u32) -> (Vec<f32>, Vec<f32>) {
        let c = through(&w.cells);
        ((0..N * N).map(|p| spline(&c, (p % N) as f32 + 0.5, (p / N) as f32 + 0.5)[0]).collect(), level(w, k, |s| raw(s, SEED)))
    }
    /// Half the log2 of slope power along the fall over that across it. Positive: ridges cross the fall.
    fn across(w: &Window, r: &[f32]) -> f32 {
        let (mut u, mut v) = (0.0, 0.0);
        for y in 2..N - 2 { for x in 2..N - 2 {
            let (a, b) = (r[y * N + x + 2] - r[y * N + x - 2], r[(y + 2) * N + x] - r[(y - 2) * N + x]);
            let d = site(w, 0, x as f32 + 0.5, y as f32 + 0.5).down();
            u += (a * d[0] + b * d[1]).powi(2);
            v += (b * d[0] - a * d[1]).powi(2);
        } }
        0.5 * (u / v).log2()
    }
    /// Per window: ratio of octaves to the lidar, slope quantiles minus the lidar's, `across` minus the lidar's.
    fn against(set: &[Window]) -> ([f32; 5], [f32; 6], f32) {
        let (mut o, mut q, mut c) = ([0.0; 5], [0.0; 6], 0.0);
        // Four draws of each window: one draw alone moves the steepest slopes by a degree or two.
        for (w, draw) in set.iter().flat_map(|w| (0..4).map(move |d| (w, d))) {
            let k = 4.0 * set.len() as f32;
            let (coarse, r) = made(w, draw);
            let h: Vec<f32> = coarse.iter().zip(&r).map(|(a, b)| a + b).collect();
            let (so, sq, sa) = (stats::octaves(&r, N), stats::slopes(&h, N, 1.0), across(w, &r));
            println!("{:?} octaves {:.3?} lidar {:.3?} | slopes {:.1?} lidar {:.1?} | across {sa:.2} lidar {:.2}", w.at, &so[..5], w.octaves, sq, w.slopes, w.across);
            for n in 0..5 { o[n] += (so[n] / w.octaves[n]).ln() / k; }
            for n in 0..6 { q[n] += (sq[n] - w.slopes[n]) / k; }
            c += (sa - w.across) / k;
        }
        println!("octave ratio {:.2?}, slopes {q:+.1?}, across {c:+.2}", o.map(f32::exp));
        (o.map(f32::exp), q, c)
    }

    /// Margins, set before the first run: the lidar windows differ from each other by a factor of 2 per
    /// octave, 5 degrees and 0.4 in `across`; the mean of six must come within 1.3, 3 degrees and 0.3.
    /// The fifth octave (32 to 64 m) belongs to the survey and is only printed.
    #[test]
    fn like_the_test_windows() {
        let (o, q, c) = against(TEST);
        for n in 0..4 { assert!((1.0 / 1.3..1.3).contains(&o[n]), "octave {n}: {}", o[n]); }
        for (n, d) in q.iter().enumerate() { assert!(d.abs() < 3.0, "slope quantile {n}: {d}"); }
        assert!(c.abs() < 0.3, "across {c}");
    }
    #[test]
    #[ignore = "slow: the table the heights were chosen by"]
    fn fit() {
        against(FIT);
        // Power of each part per octave, to choose the heights by.
        for n in 0..6 {
            let mut p = [0.0; 5];
            for w in FIT {
                let r = level(w, 0, |s| parts(s, SEED)[n] * (1.0 - 0.35 * ramp(0.3, 0.7, s.slope())));
                for (a, b) in p.iter_mut().zip(stats::octaves(&r, N)) { *a += b * b / FIT.len() as f32; }
            }
            println!("part {n}: {:.4?}", p.map(f32::sqrt));
        }
        let (s, t) = (site(&TEST[0], 0, 50.0, 50.0), std::time::Instant::now());
        let sum: f32 = (0..100_000).map(|k| raw(&s.moved(k * 64, k * 32), SEED)).sum();
        println!("raw: {:?} per call ({sum:.0})", t.elapsed() / 100_000);
        if let Ok(path) = std::env::var("RG_OUT") {
            let all: Vec<u8> = FIT.iter().chain(TEST).flat_map(|w| made(w, 0).1).flat_map(f32::to_le_bytes).collect();
            std::fs::write(path, all).unwrap();
        }
    }
    #[test]
    fn mean_is_zero_and_edges_join() {
        for (n, w) in TEST.iter().take(2).enumerate() {
            let at = |x: f32, y: f32| relief(&site(w, 0, x, y), SEED).dh;
            let m = (0..256).map(|p| at(33.0 + (p % 16) as f32 * 2.0, 65.0 + (p / 16) as f32 * 2.0)).sum::<f32>() / 256.0;
            assert!(m.abs() < 0.05, "window {n}: mean {m}");
            for k in 0..16 {
                let t = 8.0 * k as f32 + 0.5;
                assert!((at(63.999, t) - at(64.001, t)).abs() < 0.01 && (at(t, 63.999) - at(t, 64.001)).abs() < 0.01);
            }
        }
    }
    #[test]
    fn same_place_same_bits() {
        let s = site(&TEST[0], 0, 41.3, 77.7);
        assert_eq!(relief(&s, SEED), relief(&s, SEED));
        assert_ne!(raw(&s, SEED), raw(&s, [11, 22, 33, 45]));
        for k in 0..100 {
            let [a, b] = turn(k as f32 / 37.0 - 1.0);
            let t = (k as f32 / 37.0 - 1.0) * std::f32::consts::TAU;
            assert!((a - t.sin()).abs() < 2e-3 && (b - t.cos()).abs() < 2e-3);
        }
    }
    #[test]
    fn rare_and_only_where_it_can_be() {
        let good = |k: u32| Site { elev: 3050.0, cliff_above: 200.0, ..Site::flat(f64::from(k % 100) * 87.0, f64::from(k / 100) * 87.0, [-0.1, -0.35], Ground::Colluvium) };
        let mean: f32 = (0..10_000).map(|k| weight(&good(k))).sum::<f32>() / 1e4;
        println!("share of suitable ground: {mean:.3}");
        assert!((0.02..0.06).contains(&mean), "lidar tile: 0.035, here {mean}");
        let s = good((0..10_000).find(|&k| weight(&good(k)) > 0.9).unwrap());
        for bad in [Site { elev: 2500.0, ..s }, Site { ground: Ground::Granite, ..s }, Site { cliff_above: 10.0, ..s },
                    Site { grad: [0.0, -0.9], ..s }, Site { rock: 1.0, ..s }] { assert_eq!(weight(&bad), 0.0); }
    }
}
