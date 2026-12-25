//! Gullies and ravines, wavelengths 38 m to 5 m (stream 1 x 256). Law, sources and numbers:
//! docs/research/landforms/gullies.md.
#![allow(clippy::approx_constant, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#![allow(dead_code)]
use super::site;
use site::*;

const STREAM: u32 = 256;
/// First level: its cells are about 64 m wide, its gullies `WAVE` of that apart.
const TOP: u32 = 17;
const OCTAVES: u32 = 4;
/// Gully spacing as a share of the cell.
const WAVE: f32 = 0.6;
/// Reach of a cell's stamp, in widths. The jitter is +-0.25, so 3 x 3 cells hold every stamp.
const REACH: f32 = 1.25;
/// Half the depth over the spacing on an average gullied hillside of 37 degrees.
const DEPTH: f32 = 0.12;
/// What is left of depth over spacing at half the spacing.
const GAIN: f32 = 0.33;
/// How sharp crest and thalweg are: 0 a sine, 0.6 about a triangle.
const SHARP: f32 = 0.6;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How deep gullies are here, about 1 on a dissected 37 degree hillside. Lidar: gully slope (4 m lag) grows
/// from 0.03 where the hill is a plane to 0.24 where it curves by 0.016 per m or more, and then no further;
/// with the fourth root of the run of slope above; and little with the slope itself.
fn strength(s: &Site) -> f32 {
    let bent = smooth(0.0, 0.022, s.curv[1].hypot(s.twist));
    let run = (s.area.max(0.0) / 32.0 / 200.0).clamp(0.1, 16.0).powf(0.25);
    smooth(0.25, 0.5, s.slope()) * (0.5 + 0.7 * s.slope().min(1.5)) * run * bent
}

/// Height of the gullies before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let strength = strength(s);
    if strength <= 0.0 { return 0.0; }
    let down = s.down();
    let mut g = s.grad;
    let (mut h, mut open) = (0.0, 1.0);
    for k in 0..OCTAVES {
        let level = TOP + k;
        let size = s.width(level);
        let wave = size * WAVE;
        let (mut c, mut q, mut w, mut a, mut f) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM);
            let d = s.from_cell(level, ci, cj);
            let d = [d[0] + (unit(r[0]) - 0.5) * 0.5 * size, d[1] + (unit(r[1]) - 0.5) * 0.5 * size];
            let t = 1.0 - (d[0] * d[0] + d[1] * d[1]) / (REACH * REACH * size * size);
            if t <= 0.0 { continue; }
            // The fall a quarter of the way to the stamp's middle (half way made more folds), so that its gullies bend with the hill.
            let (u, v) = (d[0] * down[0] + d[1] * down[1], d[1] * down[0] - d[0] * down[1]);
            let (gu, gv) = (0.25 * (s.curv[0] * u + s.twist * v), 0.25 * (s.curv[1] * v + s.twist * u));
            let m = [g[0] - gu * down[0] + gv * down[1], g[1] - gu * down[1] - gv * down[0]];
            let across = (d[1] * m[0] - d[0] * m[1]) / m[0].hypot(m[1]).max(0.1);
            // Spacing differs from stamp to stamp, or the hill looks combed.
            let of = (0.75 + 0.5 * unit(r[2] << 16)) / wave;
            let (sn, cs) = ((across * of + unit(r[2])) * std::f32::consts::TAU).sin_cos();
            let t = t * t;
            c += t * cs;
            q += t * sn;
            w += t;
            a += t * unit(r[3]);
            f += t * of;
        }
        let m = c.hypot(q).max(1e-6);
        let (c, q, a, f) = (c / m, q / m, a / w, f / w);
        // Where stamps disagree a gully ends.
        let agree = smooth(0.0, 0.4, m / w);
        let slope = g[0].hypot(g[1]).max(0.1);
        // In a sharp hollow the fall turns within one gully: a rib there would dam it.
        let room = 1.0 - smooth(0.5, 1.5, s.curv[1].hypot(s.twist) * wave / slope);
        let own = 0.5 + a; // no two gullies are cut alike
        let amp = DEPTH * wave * GAIN.powi(k as i32) * strength * agree * room * own * open;
        let u = 1.0 / (1.0 - SHARP * c * c);
        let e = (u * (1.0 - SHARP)).sqrt();
        h += amp * c * e;
        // The walls just cut turn the fall for the next, smaller gullies: that is the junction angle.
        let dg = -amp * q * e * u * std::f32::consts::TAU * f;
        g = [g[0] - dg * g[1] / slope, g[1] + dg * g[0] / slope];
        // Smaller gullies cut the walls, not the crest and not the bed, and no wall that is not there.
        open *= (1.0 - 0.7 * c * c * c * c) * agree * own.min(1.0);
    }
    h
}

/// How much gullies belong here.
pub fn weight(s: &Site) -> f32 {
    // On bare quartzite relief follows the joints and not the water (measured by form-ribs).
    let joints = if s.ground == Ground::Quartzite { 0.8 * s.rock.clamp(0.0, 1.0) } else { 0.0 };
    smooth(0.3, 0.6, s.slope()) * (1.0 - 0.6 * smooth(1.1, 1.5, s.slope())) * (1.0 - joints)
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}
