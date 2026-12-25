//! Gullies and ravines, wavelengths 24 m to 1.5 m (stream 1 x 256). Law, sources and numbers:
//! docs/research/landforms/gullies.md.
#![allow(dead_code)]
#[path = "site.rs"]
pub mod site;
use site::*;

const STREAM: u32 = 256;
/// First level: its cells are about 64 m, its gullies `WAVE` of that apart.
const TOP: u32 = 17;
const OCTAVES: u32 = 5;
/// Gully spacing as a share of the cell.
const WAVE: f32 = 0.6;
/// Reach of a cell's stamp, in cells. The jitter is +-0.25, so 3 x 3 cells hold every stamp.
const REACH: f32 = 1.25;
/// Depth from middle to crest over spacing, on a 45 degree fall.
const DEPTH: f32 = 0.13;
const GAIN: f32 = 0.65;
/// How sharp crest and thalweg are: 0 a sine, 0.6 about a triangle.
const SHARP: f32 = 0.6;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height of the gullies before the mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let mut g = s.grad;
    let (mut h, mut open) = (0.0, 1.0);
    // Water collected per metre of contour: the run of slope above this place.
    let run = s.area / 32.0;
    for k in 0..OCTAVES {
        let level = TOP + k;
        let size = s.metric[0][0].hypot(s.metric[0][1]) * (2.0f32).powi(18 - level as i32);
        let wave = size * WAVE;
        let slope = g[0].hypot(g[1]).max(1e-4);
        let n = [-g[1] / slope, g[0] / slope]; // straight across the fall
        // Half the turn of the fall per metre walked across it: a stamp's gullies bend with the hill.
        let bend = 0.5 * s.curv[1] / slope.max(0.1);
        let (ci, cj) = s.cell(level);
        let (mut c, mut q, mut w, mut a, mut f) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for y in 0..3 {
            for x in 0..3 {
                let (i, j) = ((ci + x).wrapping_sub(1), (cj + y).wrapping_sub(1));
                let r = hash(seed, s.face, level, i, j, STREAM);
                let d = s.from_cell(level, i, j);
                let d = [d[0] + (unit(r[0]) - 0.5) * 0.5 * size, d[1] + (unit(r[1]) - 0.5) * 0.5 * size];
                let t = 1.0 - (d[0] * d[0] + d[1] * d[1]) / (REACH * REACH * size * size);
                if t > 0.0 {
                    let (x, y) = (d[0] * n[0] + d[1] * n[1], d[0] * n[1] - d[1] * n[0]);
                    let turn = (bend * x).clamp(-0.5, 0.5);
                    // Spacing differs from stamp to stamp, or the hill looks combed.
                    let of = (0.75 + 0.5 * unit(r[2] << 16)) / wave;
                    let (sn, cs) = (((x + turn * y) * of + unit(r[2])) * std::f32::consts::TAU).sin_cos();
                    let t = t * t;
                    c += t * cs;
                    q += t * sn;
                    w += t;
                    a += t * unit(r[3]);
                    f += t * of;
                }
            }
        }
        let m = c.hypot(q).max(1e-6);
        let (c, q) = (c / m, q / m);
        // Where stamps disagree a gully ends; where the run above is short it has not begun.
        let agree = smooth(0.0, 0.4, m / w);
        let begun = smooth(1.0, 4.0, run / wave);
        // In a sharp hollow the fall turns within one gully: a rib there would dam it.
        let room = 1.0 - smooth(0.4, 1.2, s.curv[1].abs() * wave / slope);
        let steep = s.slope().min(1.5);
        let patch = 2.0 * smooth(0.2, 0.8, a / w);
        let amp = DEPTH * wave * GAIN.powi(k as i32) * steep * agree * begun * room * patch * open;
        let u = 1.0 / (1.0 - SHARP * c * c);
        let e = (u * (1.0 - SHARP)).sqrt();
        h += amp * c * e;
        let dg = -amp * q * e * u * std::f32::consts::TAU * f / w;
        g = [g[0] + dg * n[0], g[1] + dg * n[1]];
        // Smaller gullies cut the walls, not the crest and not the bed.
        open *= 1.0 - 0.7 * c * c * c * c * agree;
    }
    h
}

/// How much gullies belong here.
pub fn weight(s: &Site) -> f32 {
    smooth(0.25, 0.55, s.slope())
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}
