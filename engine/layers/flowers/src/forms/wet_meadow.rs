//! Rocky Mountain iris (IRMI), Lewis and seep monkeyflower (MILE2, MIGU), field horsetail (EQAR)
//! and scouringrush (EQHY): where they stand on wet ground, one plant as ribbons, its year.
//! Sources, and what is only an estimate: docs/research/species/wet-meadow.md.
//! What exists, how many and which comes from integers only (millimetres, hashes); floats
//! shape what exists (rule 3).

use super::spec::*;

/// The engine has no form for these yet. Fern only makes the entries compile: draw [`parts`]
/// instead (see "Wiring" in the table), or a wet bank grows bracken.
pub const STAND_IN: Form = Form::Fern;

const ROD: [f32; 4] = [0.115, 0.165, 0.065, 0.20];
const NONE: [f32; 4] = [0.0; 4];

pub const IRMI: Species = Species {
    code: "IRMI",
    name: "Rocky Mountain iris",
    form: STAND_IN,
    stem_m: 0.45,
    stems: 1,
    leaves: 28,
    leaf_m: [0.33, 0.0077],
    head_m: 0.078,
    parts: 3,
    density: 9.0,
    drift_share: 0.081,
    elev: [1430., 1600., 2750., 2900.],
    habitat: [0.0, 0.0, 1.0, 0.2, 0.0, 0.0],
    bloom: [118., 134., 152., 168.],
    // petals; signal; stem; sepals (the whitish ones with purple veins)
    rgbt: [[0.086, 0.117, 0.061, 0.60], [0.500, 0.470, 0.680, 0.45], [0.660, 0.480, 0.060, 0.2], ROD, [0.560, 0.530, 0.640, 0.45]],
};
pub const IRIS_VEIN: [f32; 3] = [0.160, 0.080, 0.260];

pub const MILE2: Species = Species {
    code: "MILE2",
    name: "Lewis monkeyflower",
    form: STAND_IN,
    stem_m: 0.52,
    stems: 9,
    leaves: 144,
    leaf_m: [0.048, 0.019],
    head_m: 0.035,
    parts: 5,
    density: 4.0,
    drift_share: 0.096,
    elev: [2135., 2300., 3150., 3390.],
    habitat: [0.0, 0.0, 0.5, 0.8, 0.8, 0.2],
    bloom: [150., 162., 179., 198.],
    rgbt: [[0.091, 0.126, 0.039, 0.75], [0.560, 0.085, 0.330, 0.45], [0.700, 0.440, 0.050, 0.2], ROD, [0.62, 0.20, 0.36, 0.45]],
};

pub const MIGU: Species = Species {
    code: "MIGU",
    name: "seep monkeyflower",
    form: STAND_IN,
    stem_m: 0.36,
    stems: 9,
    leaves: 108,
    leaf_m: [0.030, 0.025],
    head_m: 0.020,
    parts: 5,
    density: 8.0,
    drift_share: 0.072,
    elev: [1000., 1100., 2800., 3000.],
    habitat: [0.1, 0.2, 1.0, 0.8, 0.5, 0.0],
    bloom: [138., 158., 194., 214.],
    rgbt: [[0.080, 0.110, 0.040, 0.75], [0.720, 0.470, 0.012, 0.50], [0.350, 0.050, 0.015, 0.2], ROD, [0.720, 0.470, 0.012, 0.50]],
};

/// Green shoots. [`fertile`] gives the pale ones of early spring.
pub const EQAR: Species = Species {
    code: "EQAR",
    name: "field horsetail",
    form: STAND_IN,
    stem_m: 0.30,
    stems: 1,
    leaves: 82,
    leaf_m: [0.066, 0.001],
    head_m: 0.0,
    parts: 0,
    density: 90.0,
    drift_share: 0.123,
    elev: [1300., 1400., 3000., 3200.],
    habitat: [0.0, 0.1, 0.8, 1.0, 0.8, 0.0],
    bloom: [0.; 4],
    rgbt: [[0.095, 0.130, 0.053, 0.50], NONE, NONE, [0.095, 0.130, 0.053, 0.20], [0.09, 0.055, 0.030, 0.1]],
};
pub const FERTILE: [f32; 3] = [0.420, 0.280, 0.180];

pub const EQHY: Species = Species {
    code: "EQHY",
    name: "scouringrush",
    form: STAND_IN,
    stem_m: 0.60,
    stems: 1,
    leaves: 0,
    leaf_m: [0.0, 0.0],
    head_m: 0.0,
    parts: 0,
    density: 120.0,
    drift_share: 0.046,
    elev: [1230., 1350., 2650., 2850.],
    habitat: [0.0, 0.1, 0.5, 0.6, 0.4, 0.0],
    bloom: [0.; 4],
    rgbt: [[0.085, 0.107, 0.046, 0.10], NONE, [0.20, 0.15, 0.08, 0.1], [0.085, 0.107, 0.046, 0.10], [0.050, 0.042, 0.032, 0.0]],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Iris = 0,
    Lewis = 1,
    Seep = 2,
    Horsetail = 3,
    Scouring = 4,
}
use Kind::{Horsetail, Iris, Lewis, Scouring, Seep};
pub const KINDS: [Kind; 5] = [Iris, Lewis, Seep, Horsetail, Scouring];

impl Kind {
    pub fn species(self) -> &'static Species {
        [&IRMI, &MILE2, &MIGU, &EQAR, &EQHY][self as usize]
    }
    fn site(self) -> &'static Site {
        &SITES[self as usize]
    }
}

// ------------------------------------------------------------------ where

/// Millimetres and metres as integers: from, full from, full to, none beyond.
struct Site {
    /// Outside the waterline (mm), and ground above the water (mm).
    away: [i32; 4],
    above: [i32; 4],
    elev: [i32; 4],
    /// Plants per m^2 in a clump at full vigour.
    density: u32,
    /// Clumps: one place per square of this side (mm), taken in so many of 1,000, radius (mm).
    square: i32,
    taken: u32,
    radius: [u32; 2],
}
const SITES: [Site; 5] = [
    Site { away: [500, 2_000, 30_000, 60_000], above: [100, 200, 800, 1_200], elev: [1430, 1600, 2750, 2900], density: 9, square: 4_500, taken: 500, radius: [600, 1_400] },
    Site { away: [-1, 0, 1_200, 2_500], above: [-1, 0, 300, 500], elev: [2135, 2300, 3150, 3390], density: 4, square: 2_500, taken: 600, radius: [300, 800] },
    Site { away: [-1, 0, 700, 1_500], above: [-1, 0, 120, 250], elev: [1000, 1100, 2800, 3000], density: 8, square: 2_500, taken: 600, radius: [250, 700] },
    Site { away: [300, 1_000, 6_000, 12_000], above: [100, 250, 900, 1_500], elev: [1300, 1400, 3000, 3200], density: 90, square: 8_000, taken: 600, radius: [1_000, 3_000] },
    Site { away: [500, 1_200, 4_000, 8_000], above: [200, 400, 1_200, 2_000], elev: [1230, 1350, 2650, 2850], density: 120, square: 7_000, taken: 350, radius: [750, 2_000] },
];

/// 0 to 1,000 between four corners, integers only.
fn trapezoid(x: i32, c: [i32; 4]) -> i64 {
    let (x, c) = (x as i64, c.map(i64::from));
    if x <= c[0] || x >= c[3] {
        0
    } else if x < c[1] {
        1000 * (x - c[0]) / (c[1] - c[0])
    } else if x <= c[2] {
        1000
    } else {
        1000 * (c[3] - x) / (c[3] - c[2])
    }
}

/// How well the ground suits a kind, thousandths. `away_mm`: outside the waterline (`Wet::sd`
/// or `still`, the smaller), `above_mm`: ground above that water, both rounded to integers.
pub fn vigour(k: Kind, away_mm: i32, above_mm: i32, elev_m: i32) -> u32 {
    let s = k.site();
    (trapezoid(away_mm, s.away) * trapezoid(above_mm, s.above) * trapezoid(elev_m, s.elev) / 1_000_000) as u32
}

/// Side of the square that holds at most one plant (mm).
pub const CELL_MM: i32 = 50;

/// Inside a clump of this kind.
pub fn in_clump(k: Kind, x_mm: i32, y_mm: i32, seed: u32) -> bool {
    let s = k.site();
    let (ci, cj) = (x_mm.div_euclid(s.square), y_mm.div_euclid(s.square));
    (-1..=1).any(|dj| {
        (-1..=1).any(|di| {
            let (i, j) = (ci + di, cj + dj);
            let h = pcg4d([i as u32, j as u32, 0x636c + k as u32, seed]);
            if below(h[0], 1000) >= s.taken {
                return false;
            }
            let at = |c: i32, x: u32| c as i64 * s.square as i64 + below(x, s.square as u32) as i64;
            let r = (s.radius[0] + below(h[3], s.radius[1] - s.radius[0] + 1)) as i64;
            let (dx, dy) = (x_mm as i64 - at(i, h[1]), y_mm as i64 - at(j, h[2]));
            dx * dx + dy * dy <= r * r
        })
    })
}

/// The plant rooted in a cell of [`CELL_MM`], if there is one. Its address is
/// `[cell x, cell y, kind]`.
pub fn plant_at(cell: [i32; 2], away_mm: i32, above_mm: i32, elev_m: i32, seed: u32) -> Option<Kind> {
    let draw = below(pcg4d([cell[0] as u32, cell[1] as u32, 0x706c, seed])[0], 1_000_000);
    let mut acc = 0;
    KINDS.into_iter().find(|&k| {
        let v = vigour(k, away_mm, above_mm, elev_m);
        if v > 0 && in_clump(k, cell[0] * CELL_MM + CELL_MM / 2, cell[1] * CELL_MM + CELL_MM / 2, seed) {
            acc += k.site().density * 2_500 * v / 1000; // per million cells of 0.0025 m^2
        }
        draw < acc
    })
}

/// Share of full-vigour ground inside a clump (test `clumps_and_density`).
pub const CLUMP_SHARE: [f32; 5] = [0.0813, 0.0959, 0.0719, 0.1234, 0.0460];

// ------------------------------------------------------------------ hashes

fn h(a: [u32; 3], seed: u32, tag: u32, k: u32) -> [u32; 4] {
    let p = pcg4d([a[0], a[1], a[2], seed]);
    pcg4d([p[0], p[1], p[2] ^ tag, k])
}
/// Whole number in 0..n.
fn below(x: u32, n: u32) -> u32 {
    ((x as u64 * n as u64) >> 32) as u32
}
fn count(r: [u32; 2], x: u32) -> u32 {
    r[0] + below(x, r[1] - r[0] + 1)
}
fn mix(r: [f32; 2], x: u32) -> f32 {
    r[0] + (r[1] - r[0]) * ((x >> 8) as f32 / 16_777_216.0)
}
const GOLDEN: f32 = 2.399_963;

type V3 = [f32; 3];
fn add(a: V3, b: V3, s: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * s)
}
/// Direction from azimuth and angle above the horizon.
fn dir(az: f32, up: f32) -> V3 {
    [up.cos() * az.cos(), up.cos() * az.sin(), up.sin()]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

// ------------------------------------------------------------------ the plant

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Same width all along: stems, branches (round, draw it facing the eye).
    Rod,
    /// Sword leaf: full width to two thirds, then to a point.
    Blade,
    /// Leaf or petal: widest in the middle.
    Oval,
}

/// A ribbon along the curve a, b, c (quadratic Bezier), `half_w` wide to each side along `side`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub a: V3,
    pub b: V3,
    pub c: V3,
    pub side: V3,
    pub half_w: f32,
    pub shape: Shape,
    /// Material slot of the entry.
    pub slot: u32,
}
impl Part {
    pub fn at(&self, t: f32) -> V3 {
        let u = 1.0 - t;
        std::array::from_fn(|i| u * u * self.a[i] + 2.0 * u * t * self.b[i] + t * t * self.c[i])
    }
    /// Half width at `t` along.
    pub fn width(&self, t: f32) -> f32 {
        self.half_w
            * match self.shape {
                Shape::Rod => 1.0,
                Shape::Blade => ((1.0 - t) * 3.0).min(1.0),
                Shape::Oval => (4.0 * t * (1.0 - t)).max(0.0).powf(0.6),
            }
    }
}
fn rod(a: V3, c: V3, half_w: f32, slot: u32) -> Part {
    let d = add(c, a, -1.0);
    let l = d[0].hypot(d[1]);
    let side = if l > 1e-6 { [-d[1] / l, d[0] / l, 0.0] } else { [1.0, 0.0, 0.0] };
    Part { a, b: add(a, d, 0.5), c, side, half_w, shape: Shape::Rod, slot }
}

/// Height of stem `k` (mm), an integer, so that joints can be counted from it.
pub fn stem_mm(k: Kind, addr: [u32; 3], seed: u32, i: u32) -> u32 {
    let r = [[300, 600], [300, 740], [120, 600], [100, 500], [200, 1000]][k as usize];
    count(r, h(addr, seed, 0x7374, i)[0])
}
/// Flowering stems (iris), stems of a clump (monkeyflowers), 1 for a horsetail shoot.
pub fn stems(k: Kind, addr: [u32; 3], seed: u32) -> u32 {
    let r = [[0, 2], [5, 13], [4, 14], [1, 1], [1, 1]][k as usize];
    count(r, h(addr, seed, 0x6e73, 0)[0])
}
/// Flowers and buds of a stem. An iris opens one at a time.
pub fn flowers(k: Kind, addr: [u32; 3], seed: u32, i: u32) -> u32 {
    let r = [[1, 3], [2, 5], [2, 6], [0, 0], [0, 0]][k as usize];
    count(r, h(addr, seed, 0x666c, i)[0])
}
/// Joints of a horsetail or scouringrush shoot.
pub fn joints(k: Kind, addr: [u32; 3], seed: u32) -> u32 {
    let gap = match k {
        Horsetail => [20, 50],
        Scouring => [40, 80],
        _ => return 0,
    };
    stem_mm(k, addr, seed, 0) / count(gap, h(addr, seed, 0x6a74, 0)[0])
}
/// Branches at one joint.
pub fn whorl(addr: [u32; 3], seed: u32) -> u32 {
    count([10, 12], h(addr, seed, 0x7768, 0)[0])
}

/// The whole plant at full size, root at the origin, z up. `bloom` adds its open flowers.
pub fn parts(k: Kind, addr: [u32; 3], seed: u32, bloom: bool) -> Vec<Part> {
    let mut out = vec![];
    match k {
        Iris => iris(addr, seed, bloom, &mut out),
        Lewis | Seep => monkey(k, addr, seed, bloom, &mut out),
        Horsetail | Scouring => jointed(k, addr, seed, &mut out),
    }
    out
}

fn iris(addr: [u32; 3], seed: u32, bloom: bool, out: &mut Vec<Part>) {
    let p = h(addr, seed, 0x666e, 0);
    for f in 0..count([5, 9], p[0]) {
        let x = h(addr, seed, 0x6661, f);
        let r = 0.045 * (f as f32 + 0.3).sqrt();
        let th = f as f32 * GOLDEN;
        let (root, az, n) = ([r * th.cos(), r * th.sin(), 0.0], mix([0.0, std::f32::consts::TAU], x[0]), count([3, 5], x[1]));
        for i in 0..n {
            let y = h(addr, seed, 0x6c66, f * 8 + i);
            // the fan lies in one upright plane, the outer leaves lean out and are shorter
            let q = i as f32 - 0.5 * (n - 1) as f32;
            let lean = q * mix([0.12, 0.22], y[0]);
            let len = mix([0.27, 0.49], y[1]) * (1.0 - 0.14 * q.abs());
            let along = |a: f32| [a.sin() * az.cos(), a.sin() * az.sin(), a.cos()];
            let across = |a: f32| [a.cos() * az.cos(), a.cos() * az.sin(), -a.sin()];
            let a = add(root, across(0.0), q * 0.006);
            let b = add(a, along(lean), len * 0.55);
            // the tip nods out of the plane
            let c = add(add(b, along(lean * 1.9), len * 0.44), [-az.sin(), az.cos(), 0.0], len * mix([-0.24, 0.24], y[3]));
            out.push(Part { a, b, c, side: across(lean), half_w: 0.5 * mix([0.0055, 0.0100], y[2]), shape: Shape::Blade, slot: LEAF });
        }
    }
    for s in 0..stems(Iris, addr, seed) {
        let x = h(addr, seed, 0x6973, s);
        let (az, top) = (mix([0.0, std::f32::consts::TAU], x[0]), stem_mm(Iris, addr, seed, s) as f32 * 0.001);
        let a = [0.05 * az.cos(), 0.05 * az.sin(), 0.0];
        let tip = [a[0] * 1.8, a[1] * 1.8, top];
        out.push(rod(a, tip, 0.002, STEM));
        if bloom {
            let (sepal, petal) = (mix([0.042, 0.058], x[1]), mix([0.040, 0.050], x[2]));
            for i in 0..3 {
                let t = az + i as f32 * std::f32::consts::TAU / 3.0;
                let (o, side) = (dir(t, 0.0), [-t.sin(), t.cos(), 0.0]);
                let reach = sepal * mix([0.75, 0.80], x[3]);
                let c = add(add(tip, o, reach), [0.0, 0.0, 1.0], -0.35 * sepal);
                let b = add(add(tip, o, reach * 0.62), [0.0, 0.0, 1.0], 0.38 * sepal);
                let fall = Part { a: tip, b, c, side, half_w: 0.21 * sepal, shape: Shape::Oval, slot: ACCENT };
                out.push(fall);
                // the yellow signal lies on the base of the fall
                let up = [0.0, 0.0, 0.001];
                out.push(Part { a: add(tip, up, 1.0), b: add(fall.at(0.25), up, 1.0), c: add(fall.at(0.5), up, 1.0), half_w: 0.06 * sepal, slot: CENTRE, ..fall });
                let u = t + std::f32::consts::PI / 3.0;
                let (b, c) = (add(tip, dir(u, 0.9), petal * 0.5), add(tip, dir(u, 1.2), petal));
                out.push(Part { a: tip, b, c, side: [-u.sin(), u.cos(), 0.0], half_w: 0.14 * petal, shape: Shape::Oval, slot: PETAL });
            }
        }
    }
}

fn monkey(k: Kind, addr: [u32; 3], seed: u32, bloom: bool, out: &mut Vec<Part>) {
    let lewis = k == Lewis;
    for s in 0..stems(k, addr, seed) {
        let x = h(addr, seed, 0x6d73, s);
        let az = s as f32 * GOLDEN + mix([-0.4, 0.4], x[0]);
        let top = stem_mm(k, addr, seed, s) as f32 * 0.001;
        let r = 0.022 * (s as f32 + 0.3).sqrt();
        let out_m = r + top * mix([0.05, 0.38], x[1]);
        let stem = Part {
            a: [r * az.cos(), r * az.sin(), 0.0],
            b: [(r + 0.6 * (out_m - r)) * az.cos(), (r + 0.6 * (out_m - r)) * az.sin(), 0.5 * top],
            c: [out_m * az.cos(), out_m * az.sin(), top],
            side: [-az.sin(), az.cos(), 0.0],
            half_w: if lewis { 0.002 } else { 0.0015 },
            shape: Shape::Rod,
            slot: STEM,
        };
        out.push(stem);
        let pairs = count(if lewis { [6, 10] } else { [4, 8] }, x[2]);
        for i in 0..pairs * 2 {
            let y = h(addr, seed, 0x6d6c, s * 32 + i);
            // each pair stands across the one below; upper leaves are smaller
            let v = ((i / 2) as f32 + 0.8) / (pairs as f32 + 0.6);
            let t = az + (i / 2) as f32 * std::f32::consts::FRAC_PI_2 + (i % 2) as f32 * std::f32::consts::PI + mix([-0.25, 0.25], y[0]);
            let len = mix(if lewis { [0.045, 0.075] } else { [0.022, 0.050] }, y[1]) * if lewis { 1.0 - 0.38 * v } else { 1.0 - 0.32 * v };
            let wide = len * mix(if lewis { [0.35, 0.45] } else { [0.70, 0.95] }, y[2]);
            let (base, rise) = (stem.at(v), mix([0.15, 0.65], y[3]));
            // lower leaves of the seep monkeyflower have a stalk
            let base = if lewis { base } else { add(base, dir(t, rise), 0.012 * (1.0 - v)) };
            let (b, c) = (add(base, dir(t, rise), len * 0.5), add(base, dir(t, rise * 0.45), len));
            out.push(Part { a: base, b, c, side: [-t.sin(), t.cos(), 0.0], half_w: 0.5 * wide, shape: Shape::Oval, slot: LEAF });
        }
        if !bloom {
            continue;
        }
        for i in 0..flowers(k, addr, seed, s).div_ceil(2) {
            let f = flower(k, addr, seed, s, i);
            let neck = add(stem.at(0.96 - 0.10 * i as f32), dir(f.az, 0.9), f.stalk_m);
            out.push(rod(stem.at(0.96 - 0.10 * i as f32), neck, 0.0006, STEM));
            let ax = dir(f.az, f.up);
            let mouth = add(neck, ax, f.tube_m);
            out.push(rod(neck, mouth, 0.35 * f.throat_m, ACCENT));
            let (e1, e2) = ([-f.az.sin(), f.az.cos(), 0.0], cross(ax, [-f.az.sin(), f.az.cos(), 0.0]));
            for (n, ang) in [1.05f32, 2.09, 3.30, 4.71, 6.12].into_iter().enumerate() {
                let o = add([e1[0] * ang.cos(), e1[1] * ang.cos(), e1[2] * ang.cos()], e2, ang.sin());
                let q = add([e1[0] * -ang.sin(), e1[1] * -ang.sin(), e1[2] * -ang.sin()], e2, ang.cos());
                let a = add(mouth, o, 0.35 * f.throat_m);
                let c = add(mouth, o, 0.5 * f.throat_m + f.lobe_m);
                let b = add(add(a, c, 1.0).map(|v| 0.5 * v), ax, 0.15 * f.lobe_m);
                out.push(Part { a, b, c, side: q, half_w: f.lobe_m * if lewis { 0.46 } else { 0.50 }, shape: Shape::Oval, slot: PETAL });
                if n == 3 {
                    // yellow ridges (Lewis) or red spots (seep) on the lower lip
                    let l = add(ax, o, 0.0).map(|v| v * 0.0008);
                    out.push(Part { a: add(a, l, 1.0), b: add(b, l, 1.0), c: add(a, c, 1.0).map(|v| 0.5 * v), side: q, half_w: 0.18 * f.lobe_m, shape: Shape::Oval, slot: CENTRE });
                }
            }
        }
    }
}

/// A monkeyflower: whole length tube + lobe, open width two lobes and the throat (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    pub az: f32,
    pub up: f32,
    pub tube_m: f32,
    pub lobe_m: f32,
    pub throat_m: f32,
    pub stalk_m: f32,
}
pub fn flower(k: Kind, addr: [u32; 3], seed: u32, stem: u32, i: u32) -> Flower {
    let (x, y) = (h(addr, seed, 0x6d66, stem * 8 + i), h(addr, seed, 0x6d67, stem * 8 + i));
    let (az, up) = (mix([0.0, std::f32::consts::TAU], x[0]), mix([-0.15, 0.45], x[1]));
    if k == Lewis {
        let lobe_m = mix([0.009, 0.014], x[2]);
        Flower { az, up, tube_m: mix([0.026, 0.032], x[3]), lobe_m, throat_m: 0.012, stalk_m: mix([0.030, 0.070], y[0]) }
    } else {
        let len = mix([0.015, 0.030], x[2]);
        Flower { az, up, tube_m: 0.68 * len, lobe_m: 0.32 * len, throat_m: 0.26 * len, stalk_m: mix([0.015, 0.045], y[0]) }
    }
}

fn jointed(k: Kind, addr: [u32; 3], seed: u32, out: &mut Vec<Part>) {
    let x = h(addr, seed, 0x7368, 0);
    let top = stem_mm(k, addr, seed, 0) as f32 * 0.001;
    let (az, lean) = (mix([0.0, std::f32::consts::TAU], x[0]), mix([0.0, 0.16], x[1]));
    let tip = [top * lean.tan() * az.cos(), top * lean.tan() * az.sin(), top];
    let thick = if k == Horsetail { mix([0.0015, 0.0040], x[2]) } else { mix([0.004, 0.008], x[2]) };
    out.push(rod([0.0; 3], tip, 0.5 * thick, if k == Horsetail { LEAF } else { STEM }));
    let n = joints(k, addr, seed);
    if k == Scouring {
        // a dark band at every joint
        for i in 1..=n {
            let (v, w) = (i as f32 / (n + 1) as f32, 0.004 / top);
            out.push(rod(tip.map(|c| c * v), tip.map(|c| c * (v + w)), 0.53 * thick, ACCENT));
        }
        return;
    }
    let b = whorl(addr, seed);
    let longest = (0.28 * top).clamp(0.075, 0.12);
    // the lowest fifth is bare
    for i in n / 5..n {
        let v = (i + 1) as f32 / (n + 1) as f32;
        let y = h(addr, seed, 0x776c, i);
        for j in 0..b {
            let t = (j as f32 + mix([0.0, 1.0], y[0])) * std::f32::consts::TAU / b as f32;
            let len = longest * (1.0 - 0.58 * v);
            let rise = mix([0.45, 0.75], y[1]) + 0.35 * v;
            let a = tip.map(|c| c * v);
            let (m, c) = (add(a, dir(t, rise - 0.15), 0.5 * len), add(add(a, dir(t, rise - 0.15), 0.5 * len), dir(t, rise + 0.15), 0.5 * len));
            out.push(Part { a, b: m, c, side: [-t.sin(), t.cos(), 0.0], half_w: 0.0005, shape: Shape::Rod, slot: LEAF });
        }
    }
}

/// The pale shoot of April and May that one horsetail shoot in five stands beside: height,
/// thickness and cone length (m). None for the others.
pub fn fertile(addr: [u32; 3], seed: u32) -> Option<[f32; 3]> {
    let x = h(addr, seed, 0x6665, 0);
    (below(x[0], 5) == 0).then(|| [mix([0.08, 0.28], x[1]), mix([0.003, 0.007], x[2]), mix([0.010, 0.032], x[3])])
}

// ------------------------------------------------------------------ the year

const DAY: f32 = 3.3 / 100.0;
fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Share of the flowers open on day `doy` at `elev_m`; 0 for horsetails.
pub fn bloom_on(k: Kind, doy: f32, elev_m: f32) -> f32 {
    let (b, d) = (k.species().bloom, doy - (elev_m - 1500.0) * DAY);
    if b[3] == 0.0 { 0.0 } else { ease(b[0], b[1], d) * (1.0 - ease(b[2], b[3], d)) }
}
/// First and full leaf (days at 1,500 m, spring climbs), half brown and gone (days at 2,400 m,
/// autumn comes down).
pub const GREEN: [[f32; 4]; 4] = [[95., 135., 248., 283.], [105., 145., 262., 288.], [105., 145., 262., 288.], [112., 150., 258., 290.]];
/// Share of full size, and share withered. Scouringrush is evergreen.
pub fn leaves_on(k: Kind, doy: f32, elev_m: f32) -> [f32; 2] {
    if k == Scouring {
        return [1.0, 0.0];
    }
    let g = GREEN[k as usize];
    let (up, down) = (doy - (elev_m - 1500.0) * DAY, doy + (elev_m - 2400.0) * DAY);
    [ease(g[0], g[1], up) * (1.0 - ease(g[3] - 14.0, g[3] + 14.0, down)), ease(g[2] - 22.0, g[2] + 22.0, down)]
}
/// Share of the fertile shoots standing: spores in May, soon withered.
pub fn fertile_on(doy: f32, elev_m: f32) -> f32 {
    let d = doy - (elev_m - 1500.0) * DAY;
    ease(95.0, 112.0, d) * (1.0 - ease(132.0, 150.0, d))
}
pub const WITHERED: [f32; 3] = [0.227, 0.157, 0.096];

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above: green, open flowers (m^2). Measured on the
/// forms (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 2]; 5] = [[0.00563, 0.00200], [0.0507, 0.0057], [0.0346, 0.00202], [0.00266, 0.0], [0.000288, 0.0]];

/// Share of the ground hidden on ground of `vigour` thousandths, clumps and gaps together.
pub fn cover(k: Kind, vigour: u32) -> f32 {
    let (i, s) = (k as usize, k.site());
    CLUMP_SHARE[i] * (1.0 - (-(s.density as f32) * vigour as f32 * 0.001 * (HIDES_M2[i][0] + HIDES_M2[i][1])).exp())
}
/// Mean reflectance from straight above at full size with `bloom` of the flowers open. No shadows.
pub fn mean_reflectance(k: Kind, bloom: f32) -> [f32; 3] {
    let (a, s) = (HIDES_M2[k as usize], &k.species().rgbt);
    let f = a[1] * bloom;
    // sepals are half of an iris from above
    let w = if k == Iris { 0.55 } else { 0.0 };
    std::array::from_fn(|c| {
        let p = s[PETAL as usize][c] * (1.0 - w) + s[ACCENT as usize][c] * w;
        (a[0] * s[LEAF as usize][c] + f * p) / (a[0] + f)
    })
}

#[cfg(test)]
mod tests {
    //! The numbers in here are typed from the table and its sources, never from the constants
    //! above, so that a wrong constant fails.
    use super::*;
    const N: u32 = 1500;
    fn at(q: u32, k: Kind) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, k as u32]
    }
    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }
    fn dist(a: V3, b: V3) -> f32 {
        let d = add(a, b, -1.0);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }
    /// Length along the curve.
    fn length(p: &Part) -> f32 {
        (0..16).map(|i| dist(p.at(i as f32 / 16.0), p.at((i + 1) as f32 / 16.0))).sum()
    }
    /// Every value inside the source's range, and the mean within `tol` of the expected one.
    #[track_caller]
    fn holds(what: &str, v: &[f32], range: [f32; 2], want: f32, tol: f32) {
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        println!("{what}: {lo:.4} to {hi:.4}, mean {:.4} (range {range:?}, mean {want})", mean(v));
        assert!(lo >= range[0] - 1e-4 && hi <= range[1] + 1e-4, "{what}: {lo} to {hi} outside {range:?}");
        assert!((mean(v) / want - 1.0).abs() < tol, "{what}: mean {} is not {want}", mean(v));
    }
    fn all(k: Kind, bloom: bool) -> Vec<Vec<Part>> {
        (0..N).map(|q| parts(k, at(q, k), 1, bloom)).collect()
    }

    /// Heights are read off the ribbons, not off the plan.
    #[test]
    fn heights_hold_to_the_flora() {
        // A Utah Flora 1987: stems 2 to 8, 1.7 to 9.2, 0.5 to 9, (0.5) 1 to 5 (6), 2 to 10 dm
        for (k, range, want) in [(Iris, [0.20, 0.80], 0.45), (Lewis, [0.17, 0.92], 0.52), (Seep, [0.05, 0.90], 0.36), (Horsetail, [0.10, 0.50], 0.30), (Scouring, [0.20, 1.00], 0.60)] {
            let slot = if k == Horsetail { LEAF } else { STEM };
            let tops: Vec<f32> = all(k, false).iter().flat_map(|p| p.iter().filter(|p| p.slot == slot && p.a[2] == 0.0).map(|p| p.c[2]).collect::<Vec<_>>()).collect();
            holds(&format!("{k:?} height"), &tops, range, want, 0.04);
            assert!((k.species().stem_m / want - 1.0).abs() < 0.04, "{k:?} entry height");
        }
        // Flora of the Four Corners: iris stems "barely surpassing the leaves"
        let (mut leaf, mut stem) = (vec![], vec![]);
        for p in all(Iris, false) {
            leaf.push(p.iter().filter(|p| p.slot == LEAF).map(|p| p.c[2]).fold(0.0, f32::max));
            stem.extend(p.iter().filter(|p| p.slot == STEM).map(|p| p.c[2]));
        }
        let r = mean(&stem) / mean(&leaf);
        println!("iris stem over leaves {r:.2}");
        assert!(r > 0.95 && r < 1.25);
    }

    #[test]
    fn leaves_hold_to_the_flora() {
        // length and mean, width and mean (m), width over length
        type Row = (Kind, [f32; 2], f32, [f32; 2], f32);
        let t: [Row; 3] = [
            (Iris, [0.06, 0.55], 0.33, [0.003, 0.010], 0.0077),
            (Lewis, [0.020, 0.075], 0.048, [0.007, 0.034], 0.0192),
            (Seep, [0.014, 0.050], 0.0305, [0.009, 0.048], 0.0252),
        ];
        for (k, len, want, wide, want_w) in t {
            let v = all(k, false);
            let l: Vec<&Part> = v.iter().flatten().filter(|p| p.slot == LEAF).collect();
            holds(&format!("{k:?} leaf length"), &l.iter().map(|p| length(p)).collect::<Vec<_>>(), len, want, 0.05);
            holds(&format!("{k:?} leaf width"), &l.iter().map(|p| 2.0 * p.half_w).collect::<Vec<_>>(), wide, want_w, 0.05);
            let s = k.species();
            let n = l.len() as f32 / N as f32;
            println!("{k:?} leaves {n:.1}");
            assert!((s.leaves as f32 / n - 1.0).abs() < 0.03, "{k:?} entry leaves {n}");
            assert!((s.leaf_m[0] / want - 1.0).abs() < 0.05 && (s.leaf_m[1] / want_w - 1.0).abs() < 0.05, "{k:?} entry leaf");
        }
        // Lewis monkeyflower: leaves stand in pairs, each pair across the one below
        let p = parts(Lewis, at(3, Lewis), 1, false);
        let az: Vec<f32> = p.iter().filter(|p| p.slot == LEAF).take(4).map(|p| (p.c[1] - p.a[1]).atan2(p.c[0] - p.a[0])).collect();
        assert!((az[0] - az[1]).cos() < -0.85 && (az[0] - az[2]).cos().abs() < 0.5, "{az:?}");
    }

    #[test]
    fn flowers_hold_to_the_flora() {
        // open width across the ribbons (m); derived in the table
        for (k, wide, want) in [(Iris, [0.060, 0.096], 0.078), (Lewis, [0.030, 0.040], 0.035), (Seep, [0.013, 0.027], 0.020)] {
            let mut w = vec![];
            for p in all(k, true) {
                let of: Vec<&Part> = p.iter().filter(|p| p.slot == if k == Iris { ACCENT } else { PETAL }).collect();
                for f in of.chunks(if k == Iris { 3 } else { 5 }) {
                    if k == Iris {
                        w.extend(f.iter().map(|p| 2.0 * (p.c[0] - p.a[0]).hypot(p.c[1] - p.a[1])));
                    } else {
                        // the lobes start on the rim of the throat; its centre is their mean start
                        let c = std::array::from_fn(|i| f.iter().map(|p| p.a[i]).sum::<f32>() / 5.0);
                        w.push(f.iter().map(|p| 2.0 * dist(p.c, c)).sum::<f32>() / 5.0);
                    }
                }
            }
            holds(&format!("{k:?} flower width"), &w, wide, want, 0.06);
            assert!((k.species().head_m / want - 1.0).abs() < 0.06, "{k:?} entry head");
        }
        // corolla length: 33 to 46 mm with lobes 9 to 14 (Lewis), 9 to 30 mm (seep); stalk 30 to 85
        for (k, len, want) in [(Lewis, [0.033, 0.046], 0.0405), (Seep, [0.009, 0.030], 0.0225)] {
            let f: Vec<Flower> = (0..N).map(|q| flower(k, at(q, k), 1, 0, 0)).collect();
            holds(&format!("{k:?} corolla"), &f.iter().map(|f| f.tube_m + f.lobe_m).collect::<Vec<_>>(), len, want, 0.03);
            if k == Lewis {
                holds("Lewis lobe", &f.iter().map(|f| f.lobe_m).collect::<Vec<_>>(), [0.009, 0.014], 0.0115, 0.03);
                holds("Lewis stalk", &f.iter().map(|f| f.stalk_m).collect::<Vec<_>>(), [0.030, 0.085], 0.050, 0.04);
            }
        }
        // flowers on a stem: iris 1 to 3; three sepals and three petals on every open one
        let n: Vec<u32> = (0..N).map(|q| flowers(Iris, at(q, Iris), 1, 0)).collect();
        assert!(n.iter().all(|n| (1..=3).contains(n)) && (1..=3).all(|x| n.contains(&x)));
        let p = all(Iris, true);
        let c = |s: u32| p.iter().flatten().filter(|p| p.slot == s).count();
        assert!(c(PETAL) == c(ACCENT) && c(PETAL) == 3 * c(STEM));
    }

    #[test]
    fn horsetails_hold_to_the_flora() {
        let (mut thick, mut gap, mut branch, mut hy, mut hy_gap) = (vec![], vec![], vec![], vec![], vec![]);
        for q in 0..N {
            let (a, b) = (at(q, Horsetail), at(q, Scouring));
            let p = parts(Horsetail, a, 1, true);
            thick.push(2.0 * p[0].half_w);
            branch.extend(p[1..].iter().map(length));
            assert!((10..=12).contains(&whorl(a, 1)) && (p.len() - 1) as u32 % whorl(a, 1) == 0);
            // branches rise, and none leaves the stem below the lowest fifth
            assert!(p[1..].iter().all(|b| b.c[2] > b.a[2] && b.a[2] > 0.1 * p[0].c[2]));
            let n = joints(Horsetail, a, 1) as f32;
            assert!(p[0].c[2] / n >= 0.02 && p[0].c[2] / (n + 1.0) <= 0.05);
            gap.push(p[0].c[2] / (n + 0.5));
            let p = parts(Scouring, b, 1, true);
            hy.push(2.0 * p[0].half_w);
            let n = joints(Scouring, b, 1) as f32;
            assert!(p[0].c[2] / n >= 0.04 && p[0].c[2] / (n + 1.0) <= 0.08);
            hy_gap.push(p[0].c[2] / (n + 0.5));
            assert!(p[1..].iter().all(|p| p.slot == ACCENT), "scouringrush has no branches");
        }
        holds("EQAR thickness", &thick, [0.001, 0.005], 0.00275, 0.03);
        holds("EQAR joint spacing", &gap, [0.017, 0.060], 0.035, 0.06);
        let per = branch.len() as f32 / N as f32;
        println!("EQAR branches per shoot {per:.1}");
        assert!((EQAR.leaves as f32 / per - 1.0).abs() < 0.03, "entry branches {per}");
        holds("EQAR branch", &branch, [0.03, 0.12], 0.066, 0.05);
        holds("EQHY thickness", &hy, [0.004, 0.010], 0.0060, 0.03);
        holds("EQHY joint spacing", &hy_gap, [0.03, 0.11], 0.060, 0.08);
        let f: Vec<[f32; 3]> = (0..N * 4).filter_map(|q| fertile(at(q, Horsetail), 1)).collect();
        let col = |i: usize| f.iter().map(|f| f[i]).collect::<Vec<_>>();
        holds("fertile height", &col(0), [0.06, 0.30], 0.18, 0.04);
        holds("fertile thickness", &col(1), [0.003, 0.008], 0.005, 0.04);
        holds("cone", &col(2), [0.005, 0.035], 0.021, 0.04);
        assert!((f.len() as f32 / (N * 4) as f32 - 0.2).abs() < 0.02);
    }

    /// Bloom against the dated records of the table, and at real heights.
    #[test]
    fn bloom_follows_the_records() {
        for (k, n5, q) in [(Iris, 115., [135., 143., 151.]), (Lewis, 151., [162., 170., 178.]), (Seep, 141., [159., 173., 193.])] {
            let b = |d: f32| bloom_on(k, d, 1500.0);
            assert!(q.iter().all(|&d| b(d) > 0.95), "{k:?} {:?}", q.map(b));
            assert!(b(n5) < 0.2 && b(n5 - 12.0) == 0.0, "{k:?} starts too early");
        }
        // 90 and 95% records: fading at the first, gone 12 days after the second
        for (k, p90, p95) in [(Iris, 155., 167.), (Lewis, 184., 200.), (Seep, 210., 212.)] {
            let b = |d: f32| bloom_on(k, d, 1500.0);
            assert!(b(p90) > 0.05 && b(p90) < 0.98 && b(p95) < 0.15 && b(p95 + 12.0) == 0.0, "{k:?} {} {}", b(p90), b(p95));
        }
        // 28 June at 2,600 m (iris), 29 July at 2,700 m (Lewis), 9 July at 2,000 m (seep): the
        // medians brought back up; a month earlier or later there is little or nothing
        for (k, doy, e) in [(Iris, 179.0, 2600.0), (Lewis, 210.0, 2700.0), (Seep, 190.0, 2000.0)] {
            assert!(bloom_on(k, doy, e) > 0.95 && bloom_on(k, doy - 33.0, e) < 0.05 && bloom_on(k, doy + 45.0, e) < 0.05, "{k:?}");
            // a flower never stands without its leaves
            for d in 0..365 {
                assert!(bloom_on(k, d as f32, e) <= leaves_on(k, d as f32, e)[0] + 0.02, "{k:?} day {d}");
            }
        }
        assert!(KINDS.iter().all(|&k| (k as usize) < 3 || bloom_on(k, 170.0, 1500.0) == 0.0));
    }

    #[test]
    fn green_season() {
        for k in [Iris, Lewis, Seep, Horsetail] {
            assert!(leaves_on(k, 201.0, 2400.0)[0] > 0.99 && leaves_on(k, 201.0, 2400.0)[1] < 0.02, "{k:?} 20 July");
            assert_eq!(leaves_on(k, 20.0, 2000.0)[0], 0.0, "{k:?} January");
            assert_eq!(leaves_on(k, 325.0, 2400.0)[0], 0.0, "{k:?} 21 November");
            assert!(leaves_on(k, 255.0, 2800.0)[1] > leaves_on(k, 255.0, 1600.0)[1]);
        }
        assert_eq!(leaves_on(Scouring, 20.0, 2000.0), [1.0, 0.0]);
        // spores in May (Four Corners, 1,550 m and up), pale shoots gone when the green ones are full
        assert!(fertile_on(130.0, 1550.0) > 0.9 && fertile_on(165.0, 1550.0) == 0.0 && fertile_on(80.0, 1550.0) == 0.0);
    }

    /// Who grows where: elevations measured, distances estimated (table, "Where").
    #[test]
    fn zones() {
        for (k, lo, hi) in [(Iris, 1430, 2900), (Lewis, 2135, 3390), (Seep, 1000, 3000), (Horsetail, 1300, 3200), (Scouring, 1230, 2850)] {
            let best = |e: i32| (0..200).flat_map(|d| (0..20).map(move |a| (d * 100, a * 100))).map(|(d, a)| vigour(k, d, a, e)).max().unwrap();
            assert!(best(lo) == 0 && best(hi) == 0 && best(lo + 60) > 0 && best(hi - 60) > 0, "{k:?} elevation");
            assert_eq!(best((lo + hi) / 2), 1000, "{k:?} mid height");
            let e = k.species().elev;
            assert!(e[0] == lo as f32 && e[3] == hi as f32, "{k:?} entry elevation");
            for v in [-50, 60_000] {
                assert_eq!(vigour(k, v, 200, (lo + hi) / 2), 0, "{k:?} in the water or far away");
            }
        }
        // the monkeyflowers line the water, iris and horsetail stand back
        assert!(vigour(Lewis, 300, 100, 2700) == 1000 && vigour(Lewis, 2500, 100, 2700) == 0);
        assert!(vigour(Seep, 300, 100, 2000) == 1000 && vigour(Seep, 1500, 100, 2000) == 0);
        assert!(vigour(Iris, 300, 300, 2000) == 0 && vigour(Iris, 5_000, 300, 2000) == 1000);
        assert!(vigour(Horsetail, 100, 500, 2000) == 0 && vigour(Horsetail, 3_000, 500, 2000) == 1000);
    }

    #[test]
    fn clumps_and_density() {
        // clump share over a wide field, plants per m2 inside a clump, and an iris clump's width
        let mut off = vec![];
        for (k, dens) in [(Iris, 9.0), (Lewis, 4.0), (Seep, 8.0), (Horsetail, 90.0), (Scouring, 120.0)] {
            let n = 1600;
            let hit = (0..n * n).filter(|q| in_clump(k, (q % n) * 370, (q / n) * 370, 1)).count();
            let share = hit as f32 / (n * n) as f32;
            println!("{k:?} clump share {share:.4}");
            if (share / CLUMP_SHARE[k as usize] - 1.0).abs() > 0.03 {
                off.push(format!("{k:?} share {share}"));
            }
            assert!((k.species().drift_share / share - 1.0).abs() < 0.03, "{k:?} entry share");
            assert_eq!(k.species().density, dens, "{k:?} entry density");
            // spots where only this kind is at full vigour
            let (away, above, e) = match k {
                Iris => (20_000, 500, 2000),
                Lewis => (500, 100, 3100),
                Seep => (200, 60, 1200),
                Horsetail => (6_000, 900, 2950),
                Scouring => (4_000, 1_600, 2000), // half vigour
            };
            let (mut inside, mut plants) = (0, 0);
            for q in 0..600 * 600 {
                let c = [(q % 600) * 13, (q / 600) * 11];
                if in_clump(k, c[0] * 50 + 25, c[1] * 50 + 25, 1) && KINDS.iter().all(|&o| (o as u32) >= k as u32 || vigour(o, away, above, e) == 0) {
                    inside += 1;
                    plants += (plant_at(c, away, above, e, 1) == Some(k)) as i32;
                }
            }
            assert!(plants > 100, "{k:?}: only {plants} plants");
            let per_m2 = plants as f32 * 1000.0 / (inside as f32 * 0.0025 * vigour(k, away, above, e) as f32);
            println!("{k:?} {per_m2:.1} per m2 in {inside} cells");
            let noise = 3.0 / (plants as f32).sqrt();
            assert!((per_m2 / dens - 1.0).abs() < noise.max(0.03), "{k:?} density {per_m2}");
        }
        // COSEWIC 2010: iris clumps about 2 m across. Mean width of a disc is pi/4 of its
        // diameter along a line; count runs along lines.
        let (mut runs, mut cells) = (0, 0);
        for line in 0..400 {
            let mut was = false;
            for x in 0..20_000 {
                let now = in_clump(Iris, x * 50, line * 5_000, 1);
                cells += now as i32;
                runs += (now && !was) as i32;
                was = now;
            }
        }
        // discs met by a line are met in proportion to their width: E[d^2] / E[d] * pi / 4
        let d = cells as f32 * 0.05 / runs as f32 / std::f32::consts::FRAC_PI_4;
        println!("iris clump {d:.2} m");
        assert!((d / 2.11 - 1.0).abs() < 0.08, "{d}");
        assert_eq!(plant_at([5, 5], -500, 0, 2000, 1), None);
        assert!(off.is_empty(), "{off:?}");
    }

    /// Ground hidden from above, by the centres of small squares inside the ribbons.
    fn hidden(k: Kind, q: u32, g: &mut Vec<u8>) -> [f32; 2] {
        let cell = if matches!(k, Horsetail | Scouring) { 0.001f32 } else { 0.004 };
        let half = if matches!(k, Horsetail | Scouring) { 330i32 } else { 200 };
        let n = 2 * half;
        g.resize((n * n) as usize, 0);
        let mut hit = vec![];
        for p in parts(k, at(q, k), 1, true) {
            let v = if matches!(p.slot, PETAL | ACCENT | CENTRE) && k != Scouring { 2 } else { 1 };
            let edge = |i: u32| {
                let (t, c) = (i as f32 / 10.0, p.at(i as f32 / 10.0));
                let w = p.width(t);
                [[c[0] - p.side[0] * w, c[1] - p.side[1] * w], [c[0] + p.side[0] * w, c[1] + p.side[1] * w]]
            };
            for i in 0..10 {
                let (a, b) = (edge(i), edge(i + 1));
                for t in [[a[0], a[1], b[0]], [b[0], a[1], b[1]]] {
                    let e = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
                    let lim = |c: usize| {
                        let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v[c]), m.1.max(v[c])));
                        ((lo / cell).floor() as i32, (hi / cell).ceil() as i32)
                    };
                    let ((x0, x1), (y0, y1)) = (lim(0), lim(1));
                    assert!(x0 >= -half && y0 >= -half && x1 < half && y1 < half, "{k:?} wider than the grid");
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let c = [(x as f32 + 0.5) * cell, (y as f32 + 0.5) * cell];
                            let s = [e(t[0], t[1], c), e(t[1], t[2], c), e(t[2], t[0], c)];
                            if s.iter().all(|&s| s >= 0.0) || s.iter().all(|&s| s <= 0.0) {
                                let m = &mut g[((y + half) * n + x + half) as usize];
                                if *m == 0 {
                                    hit.push(((y + half) * n + x + half) as usize);
                                }
                                *m = (*m).max(v);
                            }
                        }
                    }
                }
            }
        }
        let c = |v: u8| hit.iter().filter(|&&i| g[i] == v).count() as f32 * cell * cell;
        let out = [c(1), c(2)];
        hit.iter().for_each(|&i| g[i] = 0);
        out
    }

    #[test]
    fn far_means_match_the_plants() {
        let mut off = vec![];
        for k in KINDS {
            let mut g = vec![];
            let v: Vec<[f32; 2]> = (0..1000).map(|q| hidden(k, q + 50_000, &mut g)).collect();
            let m: [f32; 2] = std::array::from_fn(|i| v.iter().map(|x| x[i]).sum::<f32>() / v.len() as f32);
            let c = cover(k, 1000);
            println!("{k:?} hides [{:.5}, {:.5}], cover {c:.3}, colour {:?}", m[0], m[1], mean_reflectance(k, 1.0));
            assert!(c > 0.0 && c < 0.3);
            for i in 0..2 {
                if (m[i] - HIDES_M2[k as usize][i]).abs() > 0.03 * m[i] {
                    off.push(format!("{k:?} {i}: {}", m[i]));
                }
            }
        }
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn colours() {
        for k in KINDS {
            let s = &k.species().rgbt;
            let g = s[LEAF as usize];
            assert!(g[1] / g[0] > 1.2 && g[1] / g[0] < 1.6 && g[1] > 0.07 && g[1] < 0.18, "{k:?} leaf");
        }
        let p = |k: Kind| k.species().rgbt[PETAL as usize];
        assert!(p(Iris)[2] > 1.2 * p(Iris)[1] && p(Iris)[1] > 0.4, "pale lilac");
        assert!(p(Lewis)[0] > 4.0 * p(Lewis)[1] && p(Lewis)[2] > 3.0 * p(Lewis)[1], "magenta");
        assert!(p(Seep)[0] > p(Seep)[1] && p(Seep)[1] > 20.0 * p(Seep)[2], "yellow");
    }

    #[test]
    fn same_address_same_plant() {
        let v = [20_000, 300, 2_400];
        for k in KINDS {
            assert_eq!(parts(k, at(9, k), 1, true), parts(k, at(9, k), 1, true));
            assert_ne!(parts(k, at(9, k), 1, true), parts(k, at(10, k), 1, true));
            assert_ne!(parts(k, at(9, k), 1, true), parts(k, at(9, k), 2, true));
        }
        let row = |s| (0..4000).map(|x| plant_at([x, 7], v[0], v[1], v[2], s)).collect::<Vec<_>>();
        assert_eq!(row(1), row(1));
        assert_ne!(row(1), row(2));
        // counts are integers of the hash alone: the same on every machine
        let n = KINDS.map(|k| [stem_mm(k, at(9, k), 1, 0), stems(k, at(9, k), 1), joints(k, at(9, k), 1)]);
        assert_eq!(n, [[302, 0, 0], [481, 7, 0], [133, 5, 0], [457, 1, 9], [344, 1, 7]]);
    }
}
