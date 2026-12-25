//! Ridge crests from 32 m down to 2 m (stream 11, docs/research/landforms/crests.md).
//!
//! 32 m cell means round a crest off over about 29 m to either side. The real one is two straight flanks
//! that meet in a small round: this file puts that section back, lets the crest line wander, and breaks
//! it into blocks along the joints. All sizes follow from the flank slope, which the coarse curvature
//! gives (lidar: slope = 14.5 m times curvature): steeper flanks have sharper and rougher crests.
#![allow(clippy::approx_constant, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::type_complexity)]
#[cfg_attr(not(test), allow(unused_imports))]
use super::site;
use site::*;

const STREAM: u32 = 11 * 256;
/// How far from the line the coarse surface is bent, m: twice the measured flank slope over curvature.
const WIDE: f32 = 34.0;
/// Bedding strike on the Wasatch front, azimuth 70.1 degrees (scout-fracture): blocks lie along it and,
/// every other level, square to it. (east, north).
const STRIKE: [f32; 2] = [0.940_3, 0.340_4];

/// The coarse crest nearest to a place, from the second-order surface around it.
#[derive(Clone, Copy, Debug)]
pub struct Crest {
    /// Slope of the flanks, rise over run.
    pub slope: f32,
    /// Unit vector (east, north) across the crest; its sign does not matter.
    pub n: [f32; 2],
    /// Distance to the crest line along `n` over [`WIDE`], -1 to 1. At 1 there is no crest here.
    pub t: f32,
}

/// The curvature of the coarse surface falls from k0 on the line to 0 at `WIDE`, so gradient over
/// curvature is not the distance. With u = 1 - |t|: g = k0 WIDE (1 - u u) / 2 and k = k0 u, solved for u.
pub fn crest(s: &Site) -> Crest {
    let (d, [a, c], twist) = (s.down(), s.curv, s.twist);
    let k = ((a - c) * 0.5).hypot(twist) - (a + c) * 0.5;
    if k <= 1e-4 { return Crest { slope: 0.0, n: [1.0, 0.0], t: 1.0 }; }
    let phi = 0.5 * (2.0 * twist).atan2(a - c) + std::f32::consts::FRAC_PI_2;
    let (y, x) = phi.sin_cos();
    let n = [x * d[0] - y * d[1], x * d[1] + y * d[0]];
    let g = -s.slope() * x;
    let q = g.abs() / (k * WIDE);
    let u = 1.0 / (q + (q * q + 1.0).sqrt());
    Crest { slope: g.abs() + 0.5 * k * u * WIDE, n, t: (1.0 - u).copysign(g) }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blocks (sharp steps on rock) or lumps (soil): height and sideways shift, each about 1 rms in all.
/// 4 levels of 9 cells: 36 hashes, 36 exponentials.
fn blocks(s: &Site, seed: [u32; 4], hard: f32) -> (f32, [f32; 2]) {
    let edge = 3.0 + 7.0 * hard;
    let (mut h, mut w) = (0.0, [0.0; 2]);
    for (o, level) in [19u32, 20, 21, 22].into_iter().enumerate() {
        let size = s.width(level);
        let along = if o % 2 == 0 { STRIKE } else { [-STRIKE[1], STRIKE[0]] };
        let (mut sum, mut v) = (0.05, [0.0f32; 3]);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM);
            let p = s.from_cell(level, ci, cj);
            let x = p[0] / size - 0.5 * (unit(r[0]) - 0.5);
            let y = p[1] / size - 0.5 * (unit(r[1]) - 0.5);
            // blocks 1.5 times longer along the joint; nothing reaches past 1.25 cells
            let (l, q) = ((x * along[0] + y * along[1]) / 1.5, x * along[1] - y * along[0]);
            let d2 = l * l + q * q;
            let t = 1.0 - d2 / 0.69;
            if t > 0.0 {
                let g = t * t * (-edge * d2).exp();
                sum += g;
                let u = |b: u32| (b & 0xffff) as f32 / 32_768.0 - 1.0;
                v[0] += g * u(r[2]);
                v[1] += g * u(r[2] >> 16);
                v[2] += g * u(r[3]);
            }
        }
        h += HEIGHT[o] * v[0] / sum;
        w[0] += SHIFT_M[o] * v[1] / sum;
        w[1] += SHIFT_M[o] * v[2] / sum;
    }
    (h, w)
}
/// Per level 19 to 22: metres of height at a flank slope of 1, and metres of sideways shift.
const HEIGHT: [f32; 4] = [1.8, 1.15, 0.6, 0.25];
const SHIFT_M: [f32; 4] = [5.5, 2.5, 1.2, 0.6];

/// Height added, m, before the mean of the level-18 cell is taken out.
pub fn raw_at(s: &Site, c: Crest, seed: [u32; 4]) -> f32 {
    let t = c.t.abs();
    let near = (1.0 - t * t).powi(2);
    if near < 1e-4 || c.slope < 0.03 { return 0.0; }
    let slope = c.slope.min(1.6);
    let hard = 0.5 * (s.rock + smooth(0.4, 0.9, slope));
    let (h, w) = blocks(s, seed, hard);
    let to = c.t * WIDE;
    let e = to + (w[0] * c.n[0] + w[1] * c.n[1]) * near;
    let soft = if s.ground == Ground::Shale { 1.5 } else { 1.0 };
    let r = (soft * ROUND * slope.powf(-1.2)).clamp(0.5, 8.0);
    // Two flanks with a round top of radius `r` come, the bent coarse section goes; equal at WIDE.
    let far = WIDE.hypot(r);
    let lift = far - 2.0 * WIDE / 3.0 + to * to * (1.0 - t / 3.0) / WIDE - e.hypot(r);
    // What the crest gains the flanks give, so little is left for the mean per cell to correct.
    let area = 2.0 * WIDE * (far - 5.0 * WIDE / 12.0) - WIDE * far - r * r * (WIDE / r).asinh();
    slope * (lift - area / (WIDE * 16.0 / 15.0) * near) + h * slope.powf(1.2) * near
}
/// Radius of the crest's round top at a flank slope of 1, m.
const ROUND: f32 = 2.0;

pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, crest(s), seed) }

/// How much this place is a crest.
pub fn weight(s: &Site) -> f32 { weight_at(crest(s)) }
pub fn weight_at(c: Crest) -> f32 { smooth(0.05, 0.2, c.slope) * (1.0 - smooth(0.7, 1.0, c.t.abs())) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `crests_check.py` feeds the coarse surface of real lidar windows through the generator:
    /// records of 10 f32 (x, y, grad e, grad n, along, across, twist, elev, rock, 0) in, weight * raw out.
    #[test]
    fn grid_from_file() {
        let Ok(path) = std::env::var("STW_CRESTS_IN") else { return };
        let b = std::fs::read(&path).unwrap();
        let f: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let t = std::time::Instant::now();
        let out: Vec<u8> = f.chunks_exact(10).flat_map(|v| {
            let mut s = Site::flat(v[0].into(), v[1].into(), [v[2], v[3]], Ground::Quartzite);
            (s.curv, s.twist, s.elev, s.rock) = ([v[4], v[5]], v[6], v[7], v[8]);
            let c = crest(&s);
            (weight_at(c) * raw_at(&s, c, [1, 2, 3, 4])).to_le_bytes()
        }).collect();
        println!("{:.0} ns per call", t.elapsed().as_nanos() as f64 / (f.len() / 10) as f64);
        std::fs::write(path + ".out", out).unwrap();
    }
}
