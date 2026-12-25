//! Avalanche chutes, wavelengths 32 m to 0.5 m (stream 4 x 256): a scoured bed with low flutes down
//! the fall, and on the runout below it short leveed channels and lumps of debris.
//! Sources, lidar windows and numbers: docs/research/landforms/chutes.md.
#![allow(dead_code)]
#[path = "site.rs"]
pub mod site;
use site::*;

const STREAM: u32 = 4 * 256;
/// Levels 17 (flutes and channels up to 110 m long, 25 to 30 m from one to the next) to 22 (2 m).
const TOP: u32 = 17;
const OCTAVES: u32 = 6;
/// Height of flutes and channels at level 17, m.
const FLUTE: f32 = 1.2;
const CHANNEL: f32 = 1.6;
/// Height of the lumps at level 18, m, and the factor per level: on the bed and on the runout.
const BED: [f32; 2] = [0.3, 0.57];
const RUN: [f32; 2] = [3.0, 0.52];

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// A hump: 1 at 0, zero with zero slope at 1.
fn hump(q: f32) -> f32 {
    let t = (1.0 - q).max(0.0);
    t * t
}

/// 1 on the scoured bed, 0 on the runout. Avalanches stop pushing up levees above about 25 degrees.
pub fn bed(s: &Site) -> f32 { smooth(0.27, 0.45, s.slope()) }

/// Height before the mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let m = &s.metric;
    let (li, lj) = (m[0][0].hypot(m[0][1]), m[1][0].hypot(m[1][1]));
    // The smallest width of a level-18 cell: a stamp must not reach past the 3 x 3 cells.
    let width = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs() / li.max(lj);
    let (down, bed) = (s.down(), bed(s));
    let mut h = 0.0;
    for k in 0..OCTAVES {
        let level = TOP + k;
        let size = 0.5f32.powi(k as i32 - 1);
        let w = width * size;
        let lump = |p: [f32; 2]| p[0] * p[1].powi(k as i32 - 1);
        let amp = lump(RUN) + (lump(BED) - lump(RUN)) * bed;
        // Drawn out down the fall at 32 m, round grains at 2 m.
        let fine = 0.25 * (k.max(1) - 1) as f32;
        let (long, wide) = (w * (0.95 - 0.25 * fine), w * (0.45 - 0.17 * bed) * (1.0 - fine) + w * 0.55 * fine);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM);
            let d = s.from_cell(level, ci, cj);
            let (a, b) = ((unit(r[0]) - 0.5) * size, (unit(r[1]) - 0.5) * size);
            let d = [d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]];
            let (u, v) = (d[0] * down[0] + d[1] * down[1], d[1] * down[0] - d[0] * down[1]);
            let high = 0.5 + 0.5 * unit(r[2]);
            if k > 0 {
                let sign = if r[3] & 1 == 0 { 1.0 } else { -1.0 };
                h += amp * sign * high * hump((u / long) * (u / long) + (v / wide) * (v / wide));
            }
            if k < 2 {
                let along = (2.0 * high - 0.9) * size * 0.5 * hump(u * u / (0.81 * w * w));
                // A low rib between two flutes; its section has mean zero.
                let x = v / (0.42 * w);
                h += FLUTE * bed * along * hump(x * x) * (1.0 - 7.0 * x * x);
                // A channel with a levee on either side, winding a little; mean zero again.
                let x = (v / (0.055 * w) + 0.6 * (6.0 * u / w + unit(r[3]) * std::f32::consts::TAU).sin()).abs();
                let e = (x - 1.5) / 0.8;
                h += CHANNEL * (1.0 - bed) * along * (0.625 * hump(e * e) - hump(x * x));
            }
        }
    }
    // Level ground has no fall to run along.
    h * smooth(0.04, 0.14, s.slope())
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let dh = zero_mean(s, |p| raw(p, seed));
    let run = 1.0 - bed(s);
    // Estimates: what stands above the mean on the runout is debris, about a hand wide.
    Relief { dh, loose: run * dh.max(0.0), d50: 0.1 * run }
}
