//! Loose rock as a deposit with a cause (ADR 0187): cliffs release rock, chutes carry it, the
//! slope below keeps it.
//!
//! On the level-21 lattice (cells of about 4.7 m) rock steeper than it can hold releases two
//! fluxes, small stones and blocks. Cells are visited from high to low: each keeps the share its
//! slope can hold and hands the rest to its lower neighbours, by the fourth power of their
//! slopes, so chutes gather the flux and fans spread it. Small stones stop on 35 to 38 degrees,
//! blocks run on to 20 to 30: fines stay high, the largest blocks lie at the foot. A cell also
//! takes over the release it got most of its rock from, so the age of the pile runs down the
//! slope in tongues and fresh streaks cross old ground along the real fall lines.
//!
//! The lidar surface already is the top of the pile, so the ground is not raised.
//! A solve covers [`SPAN`] x [`SPAN`] tiles around a tile corner; a cell blends the four solves
//! around it with weights that reach 0 at their rims, so tile borders do not show.

use crate::talus::{Heights, N, key3, ramp, unit};

/// Tiles per side of one solve.
pub const SPAN: usize = 4;
const W: usize = SPAN * N;

/// The deposit per level-21 cell of a level-15 tile.
pub struct Deposit {
    /// Share of the ground under loose rock.
    pub cover: Vec<f32>,
    /// 0 stones of a hand's size, 1 blocks of metres.
    pub coarse: Vec<f32>,
    /// 0 fell last winter, 1 grown over with lichen.
    pub age: Vec<f32>,
    pub lith: Vec<u8>,
    pub normal: Vec<[f32; 3]>,
    pub peak: f32,
}

/// One solve: what lies on the inner 2 x 2 tiles around a tile corner.
pub struct Solve {
    pub small: Vec<f32>,
    pub big: Vec<f32>,
    pub event: Vec<f32>,
    /// 1 right under a high wall, falling with the way a stone has rolled since.
    pub reach: Vec<f32>,
    pub lith: Vec<u8>,
}

/// Occupancy of the lattice of size class `k` (octave of the b axis). The number of blocks falls
/// with their volume as N(>V) ~ V^-0.92 (scar in the Pyrenees, reviewed by Corominas et al. 2017,
/// doi 10.1007/978-3-319-59469-9_4; deposits there reach 1.2): the ground they take per octave
/// falls by 2^0.76 = 1.7 as the size doubles, up to the largest block the place holds: median b axis about 0.13 m
/// under the wall and 0.35 m at the foot, 5 % of the foot over 1 m (lidar and photos of the
/// Sundial fan, scout-talusfans).
/// Mirrored in deposit.slang.
pub fn occupancy(k: f64, coarse: f64) -> f64 {
    let x = 4.0 + 2.0 * coarse - k;
    (0.13 * 1.7f64.powf(x)).min(0.92) * ramp(-0.9, 0.3, x)
}

/// `t`: the `SPAN` x `SPAN` height tiles, row by row; (gx, gy): lattice address of their first cell.
/// `reach`: metres per cell along i and j, and the cosine of the angle between them.
pub(crate) fn solve(t: &[std::sync::Arc<Heights>], face: u8, gx: i64, gy: i64, (ds, dt, shear): (f64, f64, f64)) -> Solve {
    let at = |x: usize, y: usize| (&*t[(y / N) * SPAN + x / N], (y % N) * N + x % N);
    let mut h = vec![0f64; W * W];
    let mut order: Vec<u32> = Vec::with_capacity(W * W);
    for y in 0..W {
        for x in 0..W {
            let (c, k) = at(x, y);
            h[y * W + x] = c.h[k] as f64;
            order.push((y * W + x) as u32);
        }
    }
    order.sort_unstable_by(|&a, &b| h[b as usize].total_cmp(&h[a as usize]).then(a.cmp(&b)));
    let around = [(1i64, 0i64), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)].map(|(a, b)| {
        let (u, v) = (a as f64 * ds, b as f64 * dt);
        (a, b, (u * u + v * v + 2.0 * u * v * shear).sqrt())
    });
    let (mut fs, mut fb) = (vec![0f32; W * W], vec![0f32; W * W]);
    let mut ev = vec![0.5f32; W * W];
    let mut most = vec![0f32; W * W];
    let mut li = vec![0u8; W * W];
    let mut far = vec![0f32; W * W];
    let (mut ds_, mut db_) = (vec![0f32; W * W], vec![0f32; W * W]);
    for &o in &order {
        let k = o as usize;
        let (x, y) = (k % W, k / W);
        let (c, q) = at(x, y);
        let cos = c.cos[q] as f64;
        let rock = c.rock[q] as f64;
        if rock > 0.05 && cos < 0.77 && c.lith[q] >= 2 {
            // a wall sheds where it is broken: patches of about 40 m, and single joints
            let g = |s: u32| key3(((gx + x as i64) >> s) as u32, ((gy + y as i64) >> s) as u32, 0xd0 | (face as u32) << 8 | s << 12);
            let give = rock.sqrt() * ramp(0.77, 0.58, cos) * (0.25 + 1.5 * unit(g(3)).powi(2)) * (0.5 + unit(g(0)));
            fs[k] += give as f32;
            fb[k] += (0.6 * give) as f32;
            far[k] = (far[k] + 0.09 * give as f32).min(1.0); // a wall some ten cells high feeds a full apron
            if give as f32 > 0.5 * most[k] || li[k] == 0 {
                ev[k] = unit(g(1) ^ 0x77) as f32;
                li[k] = c.lith[q];
            }
        }
        let (a, b) = (fs[k], fb[k]);
        if a + b < 1e-4 && far[k] < 0.02 {
            continue;
        }
        let tan = (1.0 / (cos * cos).max(1e-4) - 1.0).max(0.0).sqrt();
        let (mut keep_s, mut keep_b) = (0.003 + 0.24 * ramp(0.80, 0.55, tan), 0.001 + 0.17 * ramp(0.62, 0.30, tan));
        let mut to = [(0usize, 0.0f64); 8];
        let mut sum = 0.0;
        if x > 0 && y > 0 && x < W - 1 && y < W - 1 {
            for (m, &(u, v, l)) in around.iter().enumerate() {
                let n = ((y as i64 + v) * W as i64 + x as i64 + u) as usize;
                let s = ((h[k] - h[n]) / l).max(0.0);
                // a pile spreads what a chute gathers
                let w = if tan > 0.80 { s * s * s * s } else { s };
                to[m] = (n, w);
                sum += w;
            }
        }
        // what rolls on loses way on gentler ground
        let roll = far[k] * (0.72 + 0.27 * ramp(0.20, 0.55, tan) + 0.01 * ramp(0.70, 0.85, tan)) as f32;
        if sum <= 0.0 {
            (keep_s, keep_b) = (1.0, 1.0);
        }
        ds_[k] = a * keep_s as f32;
        db_[k] = b * keep_b as f32;
        for (n, w) in to {
            if w > 0.0 && sum > 0.0 {
                let p = (w / sum) as f32;
                let (ga, gb) = (a * (1.0 - keep_s as f32) * p, b * (1.0 - keep_b as f32) * p);
                fs[n] += ga;
                fb[n] += gb;
                far[n] = far[n].max(roll);
                if ga + gb > most[n] || li[n] == 0 {
                    most[n] = ga + gb;
                    ev[n] = ev[k];
                    li[n] = li[k];
                }
            }
        }
    }
    let m = 2 * N;
    let o = (W - m) / 2;
    let mut s = Solve { small: vec![0.0; m * m], big: vec![0.0; m * m], event: vec![0.0; m * m], reach: vec![0.0; m * m], lith: vec![0; m * m] };
    for y in 0..m {
        for x in 0..m {
            // the deposit of a cell spills onto its neighbours
            let (mut a, mut b) = (0.0, 0.0);
            for (dy, wy) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                for (dx, wx) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                    let k = (y + o + dy - 1) * W + x + o + dx - 1;
                    a += wx * wy / 16.0 * ds_[k];
                    b += wx * wy / 16.0 * db_[k];
                }
            }
            let k = (y + o) * W + x + o;
            s.reach[y * m + x] = far[k];
            (s.small[y * m + x], s.big[y * m + x], s.event[y * m + x], s.lith[y * m + x]) = (a, b, ev[k], li[k]);
        }
    }
    s
}

/// The deposit of a tile from the four solves around it: `s[0]` at its corner (0, 0), then
/// (1, 0), (0, 1), (1, 1).
pub(crate) fn blend(own: &Heights, s: [&Solve; 4]) -> Deposit {
    let n2 = N * N;
    let mut d = Deposit { cover: Vec::with_capacity(n2), coarse: Vec::with_capacity(n2), age: Vec::with_capacity(n2), lith: Vec::with_capacity(n2), normal: Vec::with_capacity(n2), peak: 0.0 };
    for y in 0..N {
        for x in 0..N {
            let (tx, ty) = ((x as f64 + 0.5) / N as f64, (y as f64 + 0.5) / N as f64);
            let (mut a, mut b, mut e, mut r) = (0.0, 0.0, 0.0, 0.0);
            let mut l = 0;
            for (q, v) in s.iter().enumerate() {
                let (cx, cy) = (q % 2, q / 2);
                let w = if cx == 0 { 1.0 - tx } else { tx } * if cy == 0 { 1.0 - ty } else { ty };
                // the solve at corner (cx, cy) holds this tile in its opposite quarter
                let k = (y + (1 - cy) * N) * 2 * N + x + (1 - cx) * N;
                a += w * v.small[k] as f64;
                b += w * v.big[k] as f64;
                e += w * v.event[k] as f64;
                r += w * v.reach[k] as f64;
                l = l.max(v.lith[k]);
            }
            let k = y * N + x;
            let (f, cos) = (own.rock[k] as f64, own.cos[k] as f64);
            let lith = if own.lith[k] >= 2 { own.lith[k] } else { l };
            // mapped soil and forest: part of the old pile is overgrown
            let bare = ramp(0.0, 0.45, f).max(if own.lith[k] == 1 { 0.55 } else { 0.25 });
            // bare gentle rock without a wall above it: frost-shattered in place
            let field = if own.lith[k] < 2 { 0.0 } else { 0.62 } * ramp(0.25, 0.75, f) * ramp(0.76, 0.84, cos);
            // an apron: ground at the angle loose rock lies at, below a wall that sheds. Fans are
            // convex, so the flux of today runs down their flanks; the whole of them was built so.
            let tan = (1.0 / (cos * cos).max(1e-4) - 1.0).max(0.0).sqrt();
            // Below about 2,500 m plants take it back unless the map shows bare rock.
            let open = ramp(0.0, 0.3, f).max(ramp(2450.0, 2750.0, own.h[k] as f64));
            let apron = 0.95 * open * ramp(0.16, 0.42, r) * ramp(0.24, 0.36, tan);
            let fell = 1.0 - (-1.7 * a - 2.6 * b).exp();
            let busy = 1.0 - (-0.55 * (a + b)).exp();
            let holds = ramp(0.66, 0.76, cos);
            let cover = if lith >= 2 { holds * (fell * (bare + (1.0 - bare) * busy)).max(field).max(apron) } else { 0.0 };
            let coarse = ((2.2 * b / (2.2 * b + a + 0.02)) * ramp(0.0, 0.5, a + b)).max(apron * (0.95 - 0.75 * ramp(0.30, 0.95, r)));
            // quiet margins are old; a fifth of the releases are fresh and stay pale for decades
            let fresh = ramp(0.72, 0.90, e) * ramp(0.10, 0.6, fell.max(apron));
            let age = (0.52 + 0.48 * (1.0 - busy) + 0.30 * (e - 0.4)).clamp(0.0, 1.0) * (1.0 - 0.88 * fresh);
            // the 8 bits the shader reads, so both sides decide alike which stones exist
            let bits = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as f32 / 255.0;
            let (cover, coarse, age) = (bits(cover), bits(coarse), bits(age));
            d.peak = d.peak.max(cover);
            d.cover.push(cover);
            d.coarse.push(coarse);
            d.age.push(age);
            d.lith.push(lith);
            d.normal.push(own.n[k]);
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talus::SMALLEST_M;
    use glam::{DVec2, DVec3, dvec2};

    fn sstep(a: f64, b: f64, x: f64) -> f64 {
        ramp(a, b, x)
    }

    fn own_shade(rise: f64) -> f64 {
        0.20 + 0.033 / rise.max(0.12)
    }

    /// deposit.slang's shading of one pixel of footprint `fp` at (x, y) metres on an even, fully
    /// covered 34 deg slope: the light it returns, as a share of a white plane's sun.
    fn shade(x: f64, y: f64, fp: f64, coarse: f64, sun: DVec3) -> f64 {
        const M: f64 = 0.0023; // metres per finest unit
        let rise = sun.z / sun.truncate().length();
        let sh = sun.truncate().normalize();
        let kb = ((fp.max(1e-4) / SMALLEST_M).log2().floor() as i32).clamp(0, 8);
        let (mut h, mut shadow, mut tilt, mut seen) = (0.0f64, -1e3f64, DVec2::ZERO, 0.0f64);
        for k in (kb..kb + 4).rev().filter(|k| *k <= 8) {
            let r = SMALLEST_M * 2f64.powi(k) / fp;
            let w = sstep(0.8, 1.7, r) * (1.0 - sstep(6.0, 9.0, r));
            let p = occupancy(k as f64, coarse);
            let step = (1u64 << (4 + k)) as f64 * M;
            let (cx, cy) = ((x / step).floor() as i64, (y / step).floor() as i64);
            for c in 0..if w > 0.0 { 9 } else { 0 } {
                let (ci, cj) = (cx + c % 3 - 1, cy + c / 3 - 1);
                let s = key3(ci as u32, cj as u32, k as u32 | 1 << 5);
                if unit(s ^ 0x11) >= p {
                    continue;
                }
                let u = |n: u32| unit(s.wrapping_add(n.wrapping_mul(0x9e37_79b9)));
                let at = dvec2((ci as f64 + 0.08 + 0.84 * unit(s ^ 0x22)) * step - x, (cj as f64 + 0.08 + 0.84 * unit(s ^ 0x33)) * step - y);
                let b = 0.5 * SMALLEST_M * 2f64.powi(k) * 2f64.powf(unit(s ^ 0x44).powf(1.35));
                let a = b / (0.50 + 0.42 * u(3));
                let hz = b * (0.36 + 0.60 * u(4) * u(2).sqrt()) * 1.5 * w;
                let x0 = DVec2::from_angle(std::f64::consts::TAU * u(7));
                let q = -dvec2(at.dot(x0) / a, at.dot(x0.perp()) / b);
                let (c1, c2) = (dvec2(1.0, 0.55 + u(21)).normalize(), dvec2(-1.0, 0.4 + 1.2 * u(22)).normalize());
                let e = [q.x.abs() / 0.92, q.y.abs() / 0.90, q.dot(c1).abs() / 0.92, q.dot(c2).abs() / 0.90];
                let edge = e.iter().copied().fold(0.0, f64::max);
                let lean = 0.55 * (dvec2(u(23), u(24)) - 0.5);
                let top = hz * (1.0 + 0.6 * lean.dot(q));
                if edge < 1.0 && top > h {
                    let axis = |c: DVec2| (x0 * c.x + x0.perp() * c.y) * q.dot(c).signum();
                    let out = axis([DVec2::X, DVec2::Y, c1, c2][(0..4).find(|&m| e[m] == edge).unwrap()]);
                    h = top;
                    seen = w;
                    tilt = w * (-lean.x * x0 - lean.y * x0.perp()).lerp(1.15 * out, sstep(0.70, 0.80, edge));
                }
                let ts = at.dot(sh);
                let rad = a + (b - a) * 0.6;
                let chord = 1.0 - (at - ts * sh).length_squared() / (rad * rad);
                if chord > 0.0 && ts > 0.0 {
                    shadow = shadow.max(hz - (ts - rad * chord.sqrt()).max(0.0) * rise);
                }
            }
        }
        let dark = (own_shade(rise) * (1.0 - seen)).max(0.92 * sstep(0.0, fp.max(0.01), shadow - h));
        let n = tilt.extend(1.0).normalize();
        // geology.rock takes the shadow from the sun and, by 0.38 of it, from the reflectance
        (1.0 - 0.38 * dark) * (n.dot(sun).max(0.0) * (1.0 - dark) + 0.25)
    }

    /// The same slope returns the same light at every distance (rule 4).
    #[test]
    fn near_and_far_mean_agree() {
        for (sun, coarse) in [(DVec3::new(0.5, 0.2, 0.84), 0.3), (DVec3::new(0.5, 0.2, 0.84), 0.9), (DVec3::new(0.75, 0.3, 0.58), 0.6)] {
            let sun = sun.normalize();
            let mean = |fp: f64| (0..6000u32).map(|k| shade(900.0 + 300.0 * unit(k * 2 + 1), 900.0 + 300.0 * unit(k * 2 + 2), fp, coarse, sun)).sum::<f64>() / 6000.0;
            let m: Vec<f64> = [0.02, 0.05, 0.12, 0.3, 0.7, 1.5, 4.0, 12.0].map(mean).to_vec();
            let (lo, hi) = m.iter().fold((9.0f64, 0.0f64), |(a, b), &v| (a.min(v), b.max(v)));
            assert!(hi / lo < 1.06, "sun {sun:.2} coarse {coarse}: {m:.3?}");
        }
    }
}
