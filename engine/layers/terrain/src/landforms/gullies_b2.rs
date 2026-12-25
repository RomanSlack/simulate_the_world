//! Gullies as a hashed tree (rival of `gullies.rs`, stream 45 x 256): one node per cell, and each node's
//! channel runs to the neighbour node that lies down the fall, so channels join by construction.
//! Lost against `gullies.rs` on 2026-12-25 and fails tools/landform-contract: kept for the record, do not wire it.
//! Law, sources and numbers: docs/research/landforms/gullies_b2.md.
#![allow(dead_code)]
#[path = "site.rs"]
pub mod site;
use site::*;

const STREAM: u32 = 45 * 256;
/// First node level: one node about every 16 m. Every further level halves that. Channels 32 m apart would
/// give every level-18 cell a mean of its own, and `zero_mean` turns that into a dome per cell (seen).
const TOP: u32 = 19;
const LEVELS: u32 = 3;
/// Half width of a valley in node cells. Jitter + reach = 1, so the 4 x 4 nodes around a place are enough.
const REACH: f32 = 0.6;
const JITTER: f32 = 0.4;
/// Depth of a channel over the node spacing, first level, at `strength` 1.
const DEPTH: f32 = 0.50;
const GAIN: f32 = 0.45;
/// Greatest depth, share of the drop of the ground over one node spacing.
const STEEPEST: f32 = 0.75;
/// Rounding of the channel bed, share of the reach.
const ROUND: f32 = 0.12;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How deep the gullies are for this slope, run of slope above and hollow (law of `gullies.rs`, fitted there
/// on 34,882 lidar cells of 32 m).
fn strength(s: &Site) -> f32 {
    let steep = ((s.slope() - 0.3) / 0.45).clamp(0.0, 1.6);
    let run = (s.area / 32.0 / 200.0).max(0.1).powf(0.25).min(2.0);
    let cut = (0.6 + 50.0 * s.curv[1].hypot(s.twist)).min(1.9);
    steep * run * cut
}

/// One level of the tree: valley shape 0 to 1 and its slope (east, north, per m).
fn tree(s: &Site, seed: [u32; 4], level: u32, g: [f32; 2]) -> (f32, [f32; 2]) {
    let k = (18.0 - level as f32).exp2();
    let m = [[s.metric[0][0] * k, s.metric[0][1] * k], [s.metric[1][0] * k, s.metric[1][1] * k]];
    let (l0, l1) = (m[0][0].hypot(m[0][1]), m[1][0].hypot(m[1][1]));
    let (ci, cj) = s.cell(level);
    let uv = s.uv(level);
    // First of the 4 x 4 nodes, and the 3 x 3 parent cells whose hashes (one word per node) hold them.
    let b = [ci as i32 - if uv[0] < 0.5 { 2 } else { 1 }, cj as i32 - if uv[1] < 0.5 { 2 } else { 1 }];
    let (p0, p1) = (b[0] >> 1, b[1] >> 1);
    let words: [[u32; 4]; 9] = std::array::from_fn(|q| {
        hash(seed, s.face, level - 1, (p0 + q as i32 % 3) as u32, (p1 + q as i32 / 3) as u32, STREAM)
    });
    let word = |x: i32, y: i32| {
        let (i, j) = (b[0] + x, b[1] + y);
        words[(((j >> 1) - p1) * 3 + (i >> 1) - p0) as usize][((i & 1) | (j & 1) << 1) as usize]
    };
    // Node positions from the place, in m.
    let at: [[f32; 2]; 16] = std::array::from_fn(|q| {
        let (x, y) = (q as i32 % 4, q as i32 / 4);
        let w = word(x, y);
        let j = |v: u32| ((v & 1023) as f32 / 1023.0 - 0.5) * 2.0 * JITTER;
        let (a, c) = ((b[0] + x - ci as i32) as f32 + 0.5 + j(w) - uv[0], (b[1] + y - cj as i32) as f32 + 0.5 + j(w >> 10) - uv[1]);
        [a * m[0][0] + c * m[1][0], a * m[0][1] + c * m[1][1]]
    });
    let d = s.down();
    let reach = REACH * s.width(level);
    let (mut v4, mut dv) = (0.0f32, [0.0f32; 2]);
    for q in 0..16usize {
        let (x, y) = (q as i32 % 4, q as i32 / 4);
        let w = word(x, y);
        let n = at[q];
        // The fall at the node: the place's own, turned by its curvature on the way there.
        let (a, c) = (n[0] * d[0] + n[1] * d[1], n[1] * d[0] - n[0] * d[1]);
        let (ga, gc) = (s.curv[0] * a + s.twist * c, s.curv[1] * c + s.twist * a);
        let f = [-(g[0] + ga * d[0] - gc * d[1]), -(g[1] + ga * d[1] + gc * d[0])];
        // Down the fall in cell axes, in eighths of a turn. A hashed share of the nodes takes the next eighth,
        // so the mean direction is that of the fall (Rho8), and the choice fades over instead of flipping.
        let t = ((f[0] * m[1][0] + f[1] * m[1][1]) / l1).atan2((f[0] * m[0][0] + f[1] * m[0][1]) / l0) / std::f32::consts::FRAC_PI_4;
        let t = t + 8.0 + (w >> 20) as f32 / 4096.0;
        let e = t.floor();
        let turn = smooth(0.0, 0.2, t - e);
        let full = turn.max(1.0 - turn); // the stronger of the two keeps its whole depth
        for (o, share) in [(e as i32 & 7, turn / full), ((e as i32 + 7) & 7, (1.0 - turn) / full)] {
            let (nx, ny) = (x + [1, 1, 0, -1, -1, -1, 0, 1][o as usize], y + [0, 1, 1, 1, 0, -1, -1, -1][o as usize]);
            if share <= 0.0 || !(0..4).contains(&nx) || !(0..4).contains(&ny) { continue; }
            let r = at[(ny * 4 + nx) as usize];
            let l = [r[0] - n[0], r[1] - n[1]];
            let u = (-(n[0] * l[0] + n[1] * l[1]) / (l[0] * l[0] + l[1] * l[1])).clamp(0.0, 1.0);
            let c = [n[0] + u * l[0], n[1] + u * l[1]]; // from the place to the channel
            let dist = c[0].hypot(c[1]) / reach;
            if dist >= 1.0 { continue; }
            let r = (dist * dist + ROUND * ROUND).sqrt();
            let deep = |w: u32| 0.9 + 0.2 * ((w >> 20) as f32 / 4095.0);
            let own = share * (deep(w) * (1.0 - u) + deep(word(nx, ny)) * u);
            let z = own * (1.0 - r).max(0.0);
            // The valley deepens toward the channel: its slope points there.
            let z3 = z * z * z;
            v4 += z3 * z;
            let dz = z3 * own / (r * reach * reach);
            dv = [dv[0] + dz * c[0], dv[1] + dz * c[1]];
        }
    }
    let v = v4.sqrt().sqrt();
    let i = 1.0 / (v * v * v).max(1e-9);
    (v, [dv[0] * i, dv[1] * i])
}

/// Slow random value, 0 to 1, over about 100 m.
fn slow(s: &Site, seed: [u32; 4]) -> f32 {
    let size = s.width(17);
    let (mut a, mut w) = (0.0, 0.0);
    for (i, j) in s.around(17) {
        let d = s.from_cell(17, i, j);
        let t = (1.0 - (d[0] * d[0] + d[1] * d[1]) / (2.25 * size * size)).max(0.0);
        a += t * t * unit(hash(seed, s.face, 17, i, j, STREAM + 1)[0]);
        w += t * t;
    }
    a / w
}

/// Height of the gullies before the mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let mut g = s.grad;
    let (mut h, mut open) = (0.0, 1.0);
    let strength = strength(s);
    if strength <= 0.0 { return 0.0; }
    let size = s.metric[0][0].hypot(s.metric[0][1]) * (18.0 - TOP as f32).exp2();
    // Gullies come in stands, first in hollows. The range is small on purpose: a channel that runs out of its
    // stand ends in the slope (on a plane 0.70 of the channels join without stands, 0.31 with a range of 1 to 19).
    let stand = 0.5 + 1.0 * smooth(0.2, 0.8, slow(s, seed) + 6.0 * (s.curv[1].hypot(s.twist) - 0.008).min(0.03));
    for k in 0..LEVELS {
        let (v, dv) = tree(s, seed, TOP + k, g);
        let size = size * (-(k as f32)).exp2();
        // A gully needs a run of slope above it: near the crest only the small ones have begun.
        let begun = smooth(1.0, 10.0, s.area / 32.0 / size);
        // In a sharp hollow the fall turns within one node cell: valleys from both sides would dam it.
        let room = 1.0 - smooth(0.6, 2.0, s.curv[1] * size / s.slope());
        let amp = DEPTH * size * GAIN.powi(k as i32) * strength * stand * open * begun * room;
        // A bed must keep falling: its depth may change by no more than the ground drops from node to node.
        let amp = amp / (1.0 + amp / (STEEPEST * size * s.slope()));
        h -= amp * (v - 0.4);
        g = [g[0] - amp * dv[0], g[1] - amp * dv[1]];
        // Smaller gullies cut the walls, not the bed of a larger one.
        open *= 1.0 - 0.8 * smooth(0.6, 1.0, v) * begun;
    }
    h
}

/// How much gullies belong here.
pub fn weight(s: &Site) -> f32 {
    smooth(0.3, 0.6, s.slope()) * (1.0 - 0.6 * smooth(1.1, 1.5, s.slope()))
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}
