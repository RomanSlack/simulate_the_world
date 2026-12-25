//! Gambel oak (Quercus gambelii) as clones: outline, height from the edge to the middle, stems,
//! and the days a clone colours and drops its leaves. Numbers, sources and wiring:
//! `docs/research/species/gambel-oak.md`. `std` only, so plain rustc can test it.
//!
//! A clone is a pure function of the level 20 cell (about 9.5 m) that holds its centre and a seed.
//! Lengths that decide something are integers in 2^-8 m: which clones exist, which points and
//! stems lie inside. Heights and distances are floats.

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

/// Oak for the kind table. Stem numbers are for a crown of the 2 m lattice (radius 1.4 m), which
/// stands for several stems of a clone.
pub const GAMBEL_OAK: ShrubKind = ShrubKind {
    name: "Gambel oak",
    height_m: [1.5, 3.1, 5.3],
    width: 0.9,
    foot: 0.40,
    lobes: 11,
    lobe_r: 0.42,
    lobe_flat: 0.8,
    stems: 7,
    stem_r: 0.015,
    spread: 0.7,
    crook: 1.0,
    bark: [0.110, 0.098, 0.076],
    leaf: Leaf::Lobed,
    leaf_m: [0.11, 0.065],
    leaf_up: 0.0,
    lai: 3.5,
    refl: [0.068, 0.097, 0.044],
    trans: [0.059, 0.084, 0.002],
    days: [125.0, 150.0, 275.0, 291.0],
    autumn: [0.120, 0.116, 0.040],
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0; 2],
    clonal: true,
    share: [0.78, 0.25, 0.10, 0.10, 0.02, 0.02],
    elev_m: [1300.0, 1550.0, 2300.0, 2500.0],
    north: -0.3,
};

/// Units per metre of every integer length.
pub const UNIT: i32 = 256;
/// Edge of a level 20 cell (9.5 m).
pub const CELL: i32 = 2432;
/// Cells to look at on every side of a point: no vertex lies farther than 19 m from its centre.
pub const REACH: i32 = 2;
const MAX_R: i64 = 19 * UNIT as i64;
pub const VERTS: usize = 32;

/// Diameters (cm) of the circle of the same area, 16 equal shares.
const DIAM_CM: [i32; 16] = [700, 750, 800, 850, 900, 950, 1000, 1050, 1100, 1150, 1220, 1300, 1400, 1500, 1650, 1800];
/// Tops (cm): 95th percentile of the canopy height in a clone, 16 equal shares.
const TOP_CM: [i32; 16] = [140, 150, 170, 180, 190, 210, 230, 260, 290, 320, 370, 410, 450, 490, 530, 590];
/// Outline waves of 2 to 6 lobes, median share of the mean radius (2^-12).
const WAVE: [i64; 5] = [1229, 573, 492, 348, 266];
/// Half leaf fall against the mean day of all clones, 16 equal shares.
const FALL_DAYS: [i32; 16] = [-12, -9, -6, -3, -1, 0, 0, 1, 1, 2, 3, 4, 4, 5, 5, 6];
/// Brightness of a clone, 2^-8, mean 256.
const TONE: [i32; 16] = [216, 224, 230, 236, 241, 245, 249, 253, 257, 261, 265, 270, 275, 282, 291, 301];

/// Share of the cells with a clone (2^-16) and growth of its diameter (2^-8) that give a cover
/// of 0, 1/8 .. 1 of the ground. Measured by `calibrate`.
const KEEP: [u32; 9] = [0, 7110, 14850, 23600, 33450, 45250, 59800, 65536, 65536];
const GROW: [i64; 9] = [256, 256, 256, 256, 256, 256, 256, 291, 400];

/// Mean canopy surface over the top, inside the rim.
pub const PLATEAU: f32 = 0.74;
/// Canopy from above, all clones together, linear Rec.709.
pub const MEAN_RGB: [f32; 3] = [0.038, 0.046, 0.024];
/// Mean day of year of half leaf fall at 1,725 m, and its shift per km of height.
pub const FALL_DAY: f32 = 290.9;
pub const FALL_DAYS_PER_KM: f32 = -8.1;

/// cos(2 pi n / 64) in 2^-14.
fn cos64(n: i64) -> i64 {
    const Q: [i64; 17] = [16384, 16305, 16069, 15679, 15137, 14449, 13623, 12665, 11585, 10394, 9102, 7723, 6270, 4756, 3196, 1606, 0];
    match n.rem_euclid(64) {
        n @ 0..=16 => Q[n as usize],
        n @ 17..=32 => -Q[32 - n as usize],
        n @ 33..=48 => -Q[n as usize - 32],
        n => Q[64 - n as usize],
    }
}

/// Copy of `stw_procgen_core::noise::pcg3d`; use that one inside the crate.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stem {
    /// From the clone's centre.
    pub x: i32,
    pub y: i32,
    /// Height as a share of the canopy there, 2^-8.
    pub h_q8: i32,
    /// Diameter at breast height over height, 1e-4.
    pub dbh_e4: i32,
    /// Grey, no leaves; the top is missing.
    pub dead: bool,
    pub broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OakClone {
    /// Centre from the corner of its cell.
    pub cx: i32,
    pub cy: i32,
    /// Outline from the centre, counter-clockwise.
    pub v: [[i32; 2]; VERTS],
    pub top_cm: i32,
    /// Brightness (2^-8, mean 256) and hue (0 to 255) of all its leaves.
    pub tone_q8: i32,
    pub hue: u8,
    /// Days before (-) or after the mean clone, for leaf-out and leaf fall.
    pub fall_days: i32,
    /// Of two clones over one point the lower one owns it.
    pub order: u32,
    id: [u32; 3],
}

/// `KEEP` and `GROW` between their entries, for a cover in 1/256.
fn density(cover_q8: u32) -> (u32, i64) {
    let c = cover_q8.min(256);
    let (k, f) = ((c / 32).min(7) as usize, c - 32 * (c / 32).min(7));
    (KEEP[k] + (KEEP[k + 1] - KEEP[k]) * f / 32, GROW[k] + (GROW[k + 1] - GROW[k]) * f as i64 / 32)
}

impl OakClone {
    /// The clone of a level 20 cell; None where the cell has none. `cover_q8`: oak share of the
    /// ground in the 38 m cell around it, 0 to 256.
    pub fn at(face: u32, i: u32, j: u32, seed: [u32; 3], cover_q8: u32) -> Option<OakClone> {
        let (keep, grow) = density(cover_q8);
        let a = pcg3d([i ^ seed[0], j ^ seed[1], face ^ seed[2]]);
        if a[0] >> 16 >= keep {
            return None;
        }
        let b = pcg3d([a[0] ^ seed[2], a[1] ^ seed[0], a[2] ^ seed[1]]);
        let c = pcg3d([b[0] ^ seed[1], b[1] ^ seed[2], b[2] ^ seed[0]]);
        let nib = |x: u32, k: u32| (x >> (4 * k) & 15) as usize;
        let d = DIAM_CM[nib(b[0], 0)] as i64 * UNIT as i64 * grow / (100 * 256);
        // outline: waves of 0.5 to 1.5 times the median, each turned its own way
        let wave = |k: usize| WAVE[k] * (128 + (b[1] >> (5 * k) & 31) as i64 * 256 / 31) / 256;
        let turn = |k: usize| (c[0] >> (6 * k) & 63) as i64;
        let r: [i64; VERTS] = std::array::from_fn(|n| {
            let s: i64 = (0..5).map(|k| wave(k) * cos64((k as i64 + 2) * 2 * n as i64 + turn(k)) / 16384).sum();
            (4096 + s).clamp(1434, 7168)
        });
        // to the wanted area
        let dir = |n: usize, r: i64| [r * cos64(2 * n as i64) / 16384, r * cos64(2 * n as i64 - 16) / 16384];
        let p: [[i64; 2]; VERTS] = std::array::from_fn(|n| dir(n, r[n] * 4));
        let twice: i64 = (0..VERTS).map(|n| (p[n], p[(n + 1) % VERTS])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
        // scale^2 = (pi / 4) d^2 / (twice / 2), in 2^-24
        let scale = (((d * d * 51_472 / 32_768) as u64 * (1 << 24)) / twice as u64 * 1024).isqrt() as i64;
        let v = std::array::from_fn(|n| {
            let r = (r[n] * 4 * scale / (4096 * 32)).min(MAX_R);
            dir(n, r).map(|x| x as i32)
        });
        let area = nib(b[0], 0) as i32;
        let t = nib(b[0], 1) as i32 + if area >= 12 { 1 } else if area < 4 { -1 } else { 0 };
        Some(OakClone {
            cx: (a[1] >> 16) as i32 * CELL >> 16,
            cy: (a[2] >> 16) as i32 * CELL >> 16,
            v,
            top_cm: TOP_CM[t.clamp(0, 15) as usize],
            tone_q8: TONE[nib(b[0], 2)],
            hue: (b[0] >> 24) as u8,
            fall_days: FALL_DAYS[nib(b[0], 3)],
            order: c[1],
            id: c,
        })
    }

    /// Whether a point (from the centre) lies in the clone. Integers only.
    pub fn inside(&self, x: i32, y: i32) -> bool {
        let cr = |a: [i64; 2], b: [i64; 2]| a[0] * b[1] - a[1] * b[0];
        let p = [x as i64, y as i64];
        p == [0, 0]
            || (0..VERTS).any(|n| {
                let (a, b) = (self.v[n].map(i64::from), self.v[(n + 1) % VERTS].map(i64::from));
                cr(a, p) >= 0 && cr(p, b) > 0 && cr([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]) >= 0
            })
    }

    /// Distance to the outline (m), positive inside.
    pub fn margin_m(&self, x: i32, y: i32) -> f32 {
        let m = |v: i32| v as f32 / UNIT as f32;
        let (px, py) = (m(x), m(y));
        let mut best = f32::MAX;
        for n in 0..VERTS {
            let ([ax, ay], [bx, by]) = (self.v[n].map(m), self.v[(n + 1) % VERTS].map(m));
            let (ex, ey) = (bx - ax, by - ay);
            let t = (((px - ax) * ex + (py - ay) * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0);
            best = best.min((px - ax - t * ex).hypot(py - ay - t * ey));
        }
        if self.inside(x, y) { best } else { -best }
    }

    /// Mean canopy surface (m) at a point from the centre, 0 outside.
    pub fn canopy_m(&self, x: i32, y: i32) -> f32 {
        let d = self.margin_m(x, y);
        if d <= 0.0 { 0.0 } else { PLATEAU * self.top_cm as f32 * 0.01 * rim(d) }
    }

    /// Stems per 1,000 m^2 of clone: thick tall stems stand wider apart.
    pub fn stems_per_1000_m2(&self) -> u32 {
        // 3.0 (h / 1.5 m)^-1.46 per m^2 at the 16 tops, times 0.6 to 1.4 by clone
        const N: [u32; 16] = [3320, 3000, 2500, 2300, 2125, 1835, 1610, 1345, 1145, 995, 805, 690, 605, 535, 475, 405];
        let k = TOP_CM.iter().position(|&t| t == self.top_cm).unwrap_or(7);
        N[k] * (154 + (self.id[2] >> 24) * 204 / 255) / 256
    }

    /// The stems: a jittered grid of 0.4 m, thinned by integer hash.
    pub fn stems(&self) -> Vec<Stem> {
        const G: i32 = 102;
        let keep = (self.stems_per_1000_m2() as u64 * (G * G) as u64 * 65_536 / (1000 * (UNIT * UNIT) as u64)) as u32;
        let ext = |k: usize| (self.v.iter().map(|v| v[k]).min().unwrap().div_euclid(G), self.v.iter().map(|v| v[k]).max().unwrap().div_euclid(G));
        let ((x0, x1), (y0, y1)) = (ext(0), ext(1));
        let mut out = Vec::new();
        for gy in y0..=y1 {
            for gx in x0..=x1 {
                let a = pcg3d([gx as u32 ^ self.id[0], gy as u32 ^ self.id[1], self.id[2]]);
                if a[0] >> 16 >= keep {
                    continue;
                }
                let (x, y) = (gx * G + ((a[1] >> 16) as i32 * G >> 16), gy * G + ((a[2] >> 16) as i32 * G >> 16));
                if !self.inside(x, y) {
                    continue;
                }
                let b = pcg3d([a[0] ^ self.id[2], a[1] ^ self.id[0], a[2] ^ self.id[1]]);
                let dead = b[0] & 255 < 41;
                out.push(Stem {
                    x,
                    y,
                    h_q8: 192 + (b[1] >> 25) as i32,
                    dbh_e4: 150 + ((b[2] & 255) + (b[2] >> 8 & 255)) as i32 * 180 / 510,
                    dead,
                    broken: dead && b[0] >> 8 & 1 == 0,
                })
            }
        }
        out
    }

    /// Share of the clone's leaves still on the stems on a day of the year.
    pub fn leaves_left(&self, day: f32, elevation_m: f32) -> f32 {
        let t = day - FALL_DAY - self.fall_days as f32 - FALL_DAYS_PER_KM * (elevation_m - 1725.0) * 0.001;
        1.0 / (1.0 + (t / if t < 0.0 { 4.5 } else { 2.5 }).exp())
    }
}

/// Canopy height over its height deep in the clone, `d` metres inside the outline: a steep leafy
/// edge, level after 2 to 3 m, no dome.
pub fn rim(d: f32) -> f32 {
    1.0 - 0.5 * (-d / 0.8).exp()
}

/// What stands over a point.
#[derive(Clone, Copy, Debug)]
pub struct Oak {
    /// The clone that colours it, and how far inside the oak it is (m).
    pub owner: OakClone,
    pub margin_m: f32,
    pub canopy_m: f32,
}

/// The oak at a point (`x`, `y` from the corner of its cell); `cover` gives a cell's cover_q8.
pub fn oak_at(face: u32, i: u32, j: u32, x: i32, y: i32, seed: [u32; 3], cover: impl Fn(u32, u32) -> u32) -> Option<Oak> {
    let mut hit: Option<Oak> = None;
    for dj in -REACH..=REACH {
        for di in -REACH..=REACH {
            let (ci, cj) = (i.wrapping_add_signed(di), j.wrapping_add_signed(dj));
            let Some(c) = OakClone::at(face, ci, cj, seed, cover(ci, cj)) else { continue };
            let (px, py) = (x - di * CELL - c.cx, y - dj * CELL - c.cy);
            if !c.inside(px, py) {
                continue;
            }
            let (m, h) = (c.margin_m(px, py), c.canopy_m(px, py));
            hit = Some(match hit {
                None => Oak { owner: c, margin_m: m, canopy_m: h },
                Some(o) => Oak { owner: if c.order < o.owner.order { c } else { o.owner }, margin_m: m.max(o.margin_m), canopy_m: h.max(o.canopy_m) },
            });
        }
    }
    hit
}

/// Mean canopy height (m) over the oak-covered ground of a cell, for views that draw no clones.
pub fn far_canopy_m(cover: f32) -> f32 {
    let f = cover.clamp(0.0, 1.0) * 8.0;
    let k = (f as usize).min(7);
    FAR_H[k] + (FAR_H[k + 1] - FAR_H[k]) * (f - k as f32)
}
/// `calibrate`'s means.
const FAR_H: [f32; 9] = [2.07, 2.08, 2.11, 2.14, 2.18, 2.24, 2.30, 2.48, 3.00];

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u32; 3] = [0x4e50_3139, 0x3931_2030, 26];

    fn clones(n: u32) -> Vec<OakClone> {
        (0..n).filter_map(|k| OakClone::at(4, 700_000 + k % 97, 300_000 + k / 97, SEED, 192)).collect()
    }
    fn quant(mut v: Vec<f32>, q: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * q) as usize]
    }
    fn mean(v: impl IntoIterator<Item = f32>) -> f32 {
        let (s, n) = v.into_iter().fold((0.0f64, 0.0f64), |a, x| (a.0 + x as f64, a.1 + 1.0));
        (s / n) as f32
    }
    fn area(c: &OakClone) -> f32 {
        let s: f64 = (0..VERTS).map(|n| (c.v[n], c.v[(n + 1) % VERTS])).map(|(a, b)| a[0] as f64 * b[1] as f64 - a[1] as f64 * b[0] as f64).sum();
        (s * 0.5 / (UNIT * UNIT) as f64) as f32
    }
    /// Cover, and mean height over the covered ground, on a random sample of points.
    fn sample(cover_q8: u32, n: u32) -> (f32, f32) {
        let mut h = Vec::new();
        for k in 0..n {
            let a = pcg3d([k, 77, 5]);
            let p = |x: u32| ((x >> 16) as i32 * CELL) >> 16;
            if let Some(o) = oak_at(4, 700_000 + (a[0] >> 20), 300_000 + (a[0] >> 8 & 4095), p(a[1]), p(a[2]), SEED, |_, _| cover_q8) {
                h.push(o.canopy_m);
            }
        }
        (h.len() as f32 / n as f32, mean(h))
    }

    #[test]
    #[ignore = "prints the numbers for KEEP, GROW and FAR_H"]
    fn calibrate() {
        for k in 1..=8 {
            let (c, h) = sample(32 * k, 100_000);
            println!("cover {:.3} wanted {:.3} height {h:.3}", c, k as f32 / 8.0);
        }
    }

    #[test]
    fn same_address_same_clone() {
        let (a, b) = (clones(3000), clones(3000));
        assert!(a.len() > 1000 && a == b);
        assert_eq!(a[7].stems(), b[7].stems());
        assert_ne!(OakClone::at(4, 1, 1, SEED, 256), OakClone::at(4, 1, 2, SEED, 256));
    }

    #[test]
    fn size_and_shape_as_measured() {
        let c = clones(4000);
        let d: Vec<f32> = c.iter().map(|c| (area(c) * 4.0 / std::f32::consts::PI).sqrt()).collect();
        let (lo, hi, m) = (quant(d.clone(), 0.0), quant(d.clone(), 1.0), mean(d.clone()));
        println!("diameter {lo:.1} to {hi:.1}, mean {m:.1}; area {:.0}", mean(c.iter().map(area)));
        assert!(lo > 6.8 && hi < 18.3 && (10.4..12.8).contains(&m), "{lo} {hi} {m}");
        assert!((95.0..120.0).contains(&mean(c.iter().map(area))));
        // both on 1 m pixels, as the lidar was: long axis over short from second moments, area over hull
        let mut asp = Vec::new();
        let mut sol = Vec::new();
        for c in c.iter().take(1200) {
            let (mut s, mut n) = ([0f64; 5], 0f64);
            let mut p: Vec<[f64; 2]> = Vec::new();
            for k in 0..40 * 40 {
                let (x, y) = ((k % 40 - 20) * UNIT, (k / 40 - 20) * UNIT);
                if c.inside(x, y) {
                    let (x, y) = (x as f64, y as f64);
                    p.extend([[-128.0, -128.0], [128.0, -128.0], [128.0, 128.0], [-128.0, 128.0]].map(|o| [x + o[0], y + o[1]]));
                    for (s, v) in s.iter_mut().zip([x, y, x * x, y * y, x * y]) {
                        *s += v;
                    }
                    n += 1.0;
                }
            }
            let s = s.map(|v| v / n);
            let (a, b, e) = (s[2] - s[0] * s[0], s[3] - s[1] * s[1], s[4] - s[0] * s[1]);
            let r = ((a - b) * (a - b) / 4.0 + e * e).sqrt();
            asp.push((((a + b) / 2.0 + r) / ((a + b) / 2.0 - r)).sqrt() as f32);
            p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            let half = |it: &mut dyn Iterator<Item = [f64; 2]>| {
                let mut h: Vec<[f64; 2]> = Vec::new();
                for q in it {
                    while h.len() > 1 && {
                        let (a, b) = (h[h.len() - 2], h[h.len() - 1]);
                        (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) <= 0.0
                    } {
                        h.pop();
                    }
                    h.push(q);
                }
                h.pop();
                h
            };
            let mut hull = half(&mut p.iter().copied());
            hull.extend(half(&mut p.iter().rev().copied()));
            let ha: f64 = (0..hull.len()).map(|n| (hull[n], hull[(n + 1) % hull.len()])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() * 0.5 / 65536.0;
            sol.push((n / ha) as f32);
        }
        println!("aspect {:.2} {:.2} {:.2}, over hull {:.2} {:.2} {:.2}", quant(asp.clone(), 0.1), quant(asp.clone(), 0.5), quant(asp.clone(), 0.9), quant(sol.clone(), 0.1), quant(sol.clone(), 0.5), quant(sol.clone(), 0.9));
        assert!((1.4..1.8).contains(&quant(asp.clone(), 0.5)) && quant(asp, 0.9) < 2.5);
        assert!((0.78..0.90).contains(&quant(sol, 0.5)));
    }

    #[test]
    fn a_wall_and_a_plateau_not_a_dome() {
        // mean by metre from the edge over the mean from 3 m on, canopy lidar: 0.67 to 0.72, 0.90 to 0.94, 0.97 to 1
        let bin = |k: i32| mean((0..100).map(|i| rim(k as f32 + (i as f32 + 0.5) / 100.0)));
        for (k, lo, hi) in [(0, 0.66, 0.73), (1, 0.89, 0.945), (2, 0.96, 1.0)] {
            assert!((lo..hi).contains(&bin(k)), "metre {k}: {}", bin(k));
        }
        let c = clones(1200);
        for c in &c {
            assert_eq!(c.canopy_m(MAX_R as i32 + 1, 0), 0.0);
            assert!(c.inside(0, 0) && c.canopy_m(0, 0) <= PLATEAU * c.top_cm as f32 * 0.01);
        }
        let top: Vec<f32> = c.iter().map(|c| c.top_cm as f32 * 0.01).collect();
        let q = [0.1, 0.5, 0.9].map(|q| quant(top.clone(), q));
        println!("top {q:?}");
        assert!((1.4..1.8).contains(&q[0]) && (2.4..3.2).contains(&q[1]) && (4.8..5.9).contains(&q[2]));
        assert!((GAMBEL_OAK.height_m[1] - mean(top)).abs() < 0.2);
    }

    #[test]
    fn inside_and_distance_agree() {
        for c in clones(1500).iter().take(1000) {
            for n in 0..VERTS {
                let (a, b) = (c.v[n], c.v[(n + 1) % VERTS]);
                let m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
                assert!(c.inside(m[0] * 9 / 10, m[1] * 9 / 10) && !c.inside(m[0] * 11 / 10, m[1] * 11 / 10));
                assert!(c.margin_m(m[0], m[1]).abs() < 0.03);
            }
        }
    }

    #[test]
    fn cover_and_height_near_equal_far() {
        for k in 1..=7u32 {
            let (want, (c, h)) = (k as f32 / 8.0, sample(32 * k, 120_000));
            assert!((c / want - 1.0).abs() < 0.03, "cover {c} for {want}");
            assert!((h / far_canopy_m(want) - 1.0).abs() < 0.03, "height {h} for {}", far_canopy_m(want));
        }
        assert!(sample(256, 40_000).0 > 0.97);
        assert_eq!(mean(TONE.map(|t| t as f32)), 256.0);
        assert_eq!(FALL_DAYS.iter().sum::<i32>(), 0);
    }

    #[test]
    fn clones_stand_apart_on_open_slopes() {
        // nearest centre at 8% cover: lidar 10 to 65 m (5 to 95%), Chalmers' ten clumps 28 to 107 m
        let mut p = Vec::new();
        for i in 0..200u32 {
            for j in 0..200u32 {
                if let Some(c) = OakClone::at(4, 9000 + i, 9000 + j, SEED, 20) {
                    p.push([(i as i32 * CELL + c.cx) as f32 / 256.0, (j as i32 * CELL + c.cy) as f32 / 256.0]);
                }
            }
        }
        let nn: Vec<f32> = p.iter().map(|a| p.iter().filter(|b| *b != a).map(|b| (a[0] - b[0]).hypot(a[1] - b[1])).fold(f32::MAX, f32::min)).collect();
        println!("{} clones, nearest {:.0} {:.0} {:.0} m", p.len(), quant(nn.clone(), 0.1), quant(nn.clone(), 0.5), quant(nn.clone(), 0.9));
        assert!(p.len() > 1000 && (13.0..40.0).contains(&quant(nn, 0.5)));
    }

    #[test]
    fn stems_as_counted() {
        let c = clones(1500);
        let mut low = Vec::new();
        let (mut all, mut dead, mut broken) = (0usize, 0usize, 0usize);
        for c in c.iter().take(1000) {
            let s = c.stems();
            let n = s.len() as f32 / area(c);
            assert!((0.12..5.5).contains(&n), "{n} stems per m2 at {} cm", c.top_cm);
            if c.top_cm <= 230 {
                low.push(n);
            }
            all += s.len();
            dead += s.iter().filter(|s| s.dead).count();
            broken += s.iter().filter(|s| s.broken).count();
            assert!(s.iter().all(|s| c.inside(s.x, s.y) && (150..=330).contains(&s.dbh_e4) && (192..=320).contains(&s.h_q8)));
        }
        let m = mean(low);
        println!("low clones {m:.2} stems per m2, dead {:.3}, broken of those {:.2}", dead as f32 / all as f32, broken as f32 / dead as f32);
        assert!((1.6..3.5).contains(&m));
        assert!((dead as f32 / all as f32 - 0.16).abs() < 0.01 && (broken as f32 / dead as f32 - 0.5).abs() < 0.03);
    }

    #[test]
    fn leaves_fall_as_in_red_butte_2013() {
        let c = clones(3000);
        for (day, left) in [(261.0, 0.974), (273.0, 0.923), (281.0, 0.813), (291.0, 0.567), (295.0, 0.292), (302.0, 0.008)] {
            let m = mean(c.iter().map(|c| c.leaves_left(day, 1725.0)));
            println!("day {day}: {m:.3} against {left}");
            assert!((m - left).abs() < 0.10, "day {day}: {m} against {left}");
        }
    }
}
