//! Mule's ears (WYAM) and wild common sunflower (HEAN3): table entries, the plant at an
//! address, and its year. Sources: docs/research/species/mules-ear-sunflower.md.
//! Every count and class comes from integer hashes; floats only shape what exists (rule 3).

use super::spec::*;

pub const WYAM: Species = Species {
    code: "WYAM",
    name: "mule's ears",
    form: Form::Composite,
    stem_m: 0.46,
    stems: 3,
    leaves: 9,
    leaf_m: [0.27, 0.083],
    head_m: 0.088,
    parts: 13,
    density: 5.0,
    drift_share: 0.22,
    elev: [1290., 1520., 2550., 2900.],
    habitat: [0.4, 0.5, 0.9, 0.5, 0.0, 0.0],
    bloom: [127., 137., 152., 166.],
    rgbt: [WYAM_LEAF, [0.740, 0.430, 0.010, 0.55], [0.46, 0.24, 0.012, 0.1], [0.115, 0.165, 0.065, 0.20], [0.115, 0.165, 0.065, 0.20]],
};
const WYAM_LEAF: [f32; 4] = [0.085, 0.118, 0.044, 0.75];

/// Natural world (ADR 0004): no roads or fields, so only small patches on creek bars, burns
/// and animal diggings. `stems` counts heads here: in the wild plant they sit on branches of one main stem.
pub const HEAN3: Species = Species {
    code: "HEAN3",
    name: "common sunflower",
    form: Form::Composite,
    stem_m: 1.20,
    stems: 8,
    leaves: 40,
    leaf_m: [0.099, 0.073],
    head_m: 0.080,
    parts: 18,
    density: 1.0,
    drift_share: 0.04,
    elev: [1270., 1280., 1650., 2100.],
    habitat: [0.3, 0.05, 0.0, 0.0, 0.0, 0.0],
    bloom: [198., 224., 274., 300.],
    rgbt: [HEAN3_LEAF, [0.740, 0.488, 0.010, 0.55], [0.050, 0.026, 0.014, 0.05], [0.130, 0.155, 0.075, 0.10], [0.105, 0.135, 0.062, 0.15]],
};
const HEAN3_LEAF: [f32; 4] = [0.098, 0.122, 0.059, 0.40];

/// A withered leaf still standing: measured broadleaf litter (measured-optics.md).
pub const DRY_LEAF: [f32; 3] = [0.227, 0.157, 0.096];

pub const WYAM_EXTRA: Extra = Extra {
    leafy: [85., 125., 190., 250.],
    height_range_m: [0.25, 0.80],
    leaf_range_m: [0.15, 0.40],
    crown_r_m: 0.24,
    open_per_stem: 1,
    stands: &[("Meadow", 4.5, 0.275), ("Aspen", 2.5, 0.16), ("Gambel Oak", 2.5, 0.16), ("Sagebrush", 2.0, 0.13)],
};

pub const HEAN3_EXTRA: Extra = Extra {
    leafy: [130., 190., 285., 330.],
    height_range_m: [0.28, 2.40],
    leaf_range_m: [0.05, 0.24],
    crown_r_m: 0.32,
    open_per_stem: 1,
    stands: &[("Sagebrush", 0.3, 0.035)],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    MulesEar,
    Sunflower,
}
use Which::{MulesEar, Sunflower};

// ------------------------------------------------------------------ hashes

fn h(a: [u32; 3], seed: u32, tag: u32, k: u32) -> [u32; 4] {
    let p = pcg4d([a[0], a[1], a[2], seed]);
    pcg4d([p[0], p[1], p[2] ^ tag, k])
}
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn mix(r: [f32; 2], x: u32) -> f32 {
    r[0] + (r[1] - r[0]) * unit(x)
}
/// Whole number in lo..=hi.
fn count(r: [u32; 2], x: u32) -> u32 {
    r[0] + ((x as u64 * (r[1] - r[0] + 1) as u64) >> 32) as u32
}
const GOLDEN: f32 = 2.399_963;

// ------------------------------------------------------------------ the plant

/// Small, middle and large plants. The class sets how many stems, branches and leaves there
/// are; heads keep nearly one size. A mesh variant per class carries this.
pub const CLASS_PERCENT: [[u32; 3]; 2] = [[30, 45, 25], [35, 45, 20]];

struct Class {
    /// Mule's ears: flowering stems. Sunflower: branches, each ending in a head.
    stems: [u32; 2],
    /// Mule's ears: basal leaves. Sunflower: leaves on the main stem.
    leaves: [u32; 2],
    height: [f32; 2],
    leaf: [f32; 2],
}
const CLASSES: [[Class; 3]; 2] = [
    [
        Class { stems: [0, 1], leaves: [3, 6], height: [0.27, 0.40], leaf: [0.17, 0.25] },
        Class { stems: [2, 4], leaves: [7, 11], height: [0.36, 0.54], leaf: [0.21, 0.31] },
        Class { stems: [5, 7], leaves: [12, 16], height: [0.42, 0.62], leaf: [0.24, 0.36] },
    ],
    [
        Class { stems: [0, 2], leaves: [8, 12], height: [0.32, 0.75], leaf: [0.06, 0.12] },
        Class { stems: [4, 10], leaves: [12, 18], height: [0.75, 1.40], leaf: [0.10, 0.18] },
        Class { stems: [14, 24], leaves: [16, 24], height: [1.20, 2.00], leaf: [0.14, 0.23] },
    ],
];

pub fn class(w: Which, addr: [u32; 3], seed: u32) -> usize {
    let (p, c) = (h(addr, seed, 0x636c, 0)[0] % 100, CLASS_PERCENT[w as usize]);
    usize::from(p >= c[0]) + usize::from(p >= c[0] + c[1])
}

/// Counts of one plant: flowering stems (sunflower: branches), leaves that rise from the root
/// (sunflower: from the main stem).
fn counts(w: Which, addr: [u32; 3], seed: u32) -> [u32; 2] {
    let (c, x) = (&CLASSES[w as usize][class(w, addr, seed)], h(addr, seed, 0x6865, 0));
    [count(c.stems, x[0]), count(c.leaves, x[1])]
}

/// Leaves on a flowering stem or branch `s`.
pub fn stem_leaves(w: Which, addr: [u32; 3], seed: u32, s: u32) -> u32 {
    count(if w == MulesEar { [4, 7] } else { [2, 5] }, h(addr, seed, 0x736c, s)[0])
}

/// Heads on mule's ears stem `s`: the central one, and in four stems of ten 1 to 3 beside it.
pub fn stem_heads(addr: [u32; 3], seed: u32, s: u32) -> u32 {
    [1, 1, 1, 1, 1, 1, 2, 2, 3, 4][(h(addr, seed, 0x7368, s)[0] % 10) as usize]
}

/// Whole plant. `stems` are heads for the sunflower, as in its entry.
pub fn herb(w: Which, addr: [u32; 3], seed: u32) -> Herb {
    let hs = heads(w, addr, seed);
    let ls = leaves(w, addr, seed);
    let top = |z: f32, p: [f32; 3]| z.max(p[2]);
    Herb {
        stems: if w == MulesEar { counts(w, addr, seed)[0] } else { hs.len() as u32 },
        leaves: ls.len() as u32,
        parts: if w == MulesEar { WYAM.parts } else { HEAN3.parts },
        height_m: hs.iter().fold(0.0, |z, k| top(z, k.at)),
        crown_r_m: ls.iter().map(reach).fold(0.0, f32::max),
    }
}

/// A straight axis: a mule's ears flowering stem, or a sunflower's main stem or branch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub base: [f32; 3],
    pub tip: [f32; 3],
}
impl Axis {
    fn at(&self, v: f32) -> [f32; 3] {
        std::array::from_fn(|i| self.base[i] + (self.tip[i] - self.base[i]) * v)
    }
}

/// Mule's ears stem `s`. Sunflower: 0 is the main stem, `s` >= 1 a branch of it.
pub fn axis(w: Which, addr: [u32; 3], seed: u32, s: u32) -> Axis {
    let c = &CLASSES[w as usize][class(w, addr, seed)];
    let x = h(addr, seed, 0x7374, s);
    let ray = |base: [f32; 3], az: f32, lean: f32, len: f32| {
        let (r, z) = (len * lean.sin(), len * lean.cos());
        Axis { base, tip: [base[0] + r * az.cos(), base[1] + r * az.sin(), base[2] + z] }
    };
    let az = s as f32 * GOLDEN + mix([-0.4, 0.4], x[0]);
    if w == MulesEar {
        let lean = mix([0.05, 0.35], x[1]);
        return ray([0.0; 3], az, lean, mix(c.height, x[2]) / lean.cos());
    }
    let y = h(addr, seed, 0x7374, 0);
    let height = mix(c.height, y[2]);
    let main = ray([0.0; 3], mix([0.0, std::f32::consts::TAU], y[0]), mix([0.0, 0.12], y[1]), height);
    if s == 0 {
        return main;
    }
    // branches leave the main stem from a fifth of its height up; lower ones are longer, so
    // the heads fill a rounded top and not one level
    let n = counts(w, addr, seed)[0];
    let v = 0.20 + 0.65 * (s as f32 - 0.5) / n as f32;
    let lean = mix([0.45, 0.85], x[1]);
    ray(main.at(v), az, lean, height * (0.90 - 0.62 * v) * mix([0.75, 1.0], x[2]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub at: [f32; 3],
    /// Unit direction the disc looks to; x east, y north, z up.
    pub face: [f32; 3],
    pub head_m: f32,
    pub parts: u32,
    /// Rays above the plane of the disc (rad).
    pub lift: f32,
    /// Place in the order of opening, 0 first to 1 last.
    pub turn: f32,
}

pub fn heads(w: Which, addr: [u32; 3], seed: u32) -> Vec<Head> {
    let n = counts(w, addr, seed)[0];
    let mut out = Vec::new();
    let unit3 = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|c| c / l)
    };
    match w {
        MulesEar => {
            for s in 0..n {
                let ax = axis(w, addr, seed, s);
                for j in 0..stem_heads(addr, seed, s) {
                    let (x, y) = (h(addr, seed, 0x6864, s * 8 + j), h(addr, seed, 0x6865, s * 8 + j + 1));
                    let az = mix([0.0, std::f32::consts::TAU], x[0]);
                    // side heads sit on short stalks in the upper leaf corners, below the first
                    let (r, dz) = if j == 0 { (0.0, 0.0) } else { (mix([0.035, 0.070], x[1]), mix([0.02, 0.09], x[2])) };
                    let tilt = if j == 0 { mix([0.0, 0.45], x[1]) } else { mix([0.25, 0.80], x[1]) };
                    out.push(Head {
                        at: [ax.tip[0] + r * az.cos(), ax.tip[1] + r * az.sin(), ax.tip[2] - dz],
                        face: [tilt.sin() * az.cos(), tilt.sin() * az.sin(), tilt.cos()],
                        head_m: if j == 0 { mix([0.080, 0.102], x[3]) } else { mix([0.068, 0.090], x[3]) },
                        parts: [8, 9, 10, 11, 11, 12, 12, 13, 13, 13, 13, 14, 15, 16, 18, 21][(y[0] >> 28) as usize],
                        lift: mix([0.35, 0.95], y[1]),
                        turn: if j == 0 { 0.5 * unit(y[2]) } else { 0.4 + 0.6 * unit(y[2]) },
                    });
                }
            }
        }
        Sunflower => {
            for s in 0..=n {
                let (ax, x, y) = (axis(w, addr, seed, s), h(addr, seed, 0x6864, s), h(addr, seed, 0x6865, s + 1));
                // open heads stop following the sun and stay turned to the east
                let az = mix([-0.7, 0.7], x[0]);
                let el = mix([0.10, 0.85], x[1]);
                out.push(Head {
                    at: ax.tip,
                    face: unit3([el.cos() * az.cos(), el.cos() * az.sin(), el.sin()]),
                    head_m: mix([0.062, 0.098], x[2]),
                    parts: count([15, 21], x[3]),
                    lift: mix([-0.12, 0.25], y[1]),
                    // the main stem flowers first, then the branches from the top down
                    turn: if s == 0 { 0.0 } else { (1.0 - (s as f32 - unit(y[2])) / n as f32).clamp(0.0, 1.0) },
                });
            }
        }
    }
    out
}

/// What a head shows when a share `opened` of the plant's heads has opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bloom {
    Bud,
    Open,
    /// Rays gone; mule's ears: green cup, sunflower: dark disc turning straw.
    Past,
}
/// Share of a plant's heads in flower together.
pub const OPEN_SHARE: [f32; 2] = [0.70, 0.45];
pub fn bloom_state(w: Which, turn: f32, opened: f32) -> Bloom {
    if turn > opened {
        Bloom::Bud
    } else if turn < opened - OPEN_SHARE[w as usize] {
        Bloom::Past
    } else {
        Bloom::Open
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    /// Where the leaf stalk starts, relative to the root (m).
    pub base: [f32; 3],
    pub az: f32,
    /// Angle above the ground (rad), and the blade's bend over its length.
    pub rise: f32,
    pub droop: f32,
    pub stalk_m: f32,
    pub len_m: f32,
    pub width_m: f32,
    /// From the root (mule's ears) or on the main stem (sunflower).
    pub main: bool,
}

pub fn leaves(w: Which, addr: [u32; 3], seed: u32) -> Vec<Leaf> {
    let [stems, n] = counts(w, addr, seed);
    let c = &CLASSES[w as usize][class(w, addr, seed)];
    let mut out = Vec::new();
    for k in 0..n {
        let (x, y) = (h(addr, seed, 0x6c66, k), h(addr, seed, 0x6c67, k));
        let az = k as f32 * GOLDEN + mix([-0.3, 0.3], x[1]);
        let len_m = mix(c.leaf, x[0]);
        out.push(match w {
            // nearly upright: mule's ears stand, balsamroot's spread
            MulesEar => Leaf {
                base: [0.015 * az.cos(), 0.015 * az.sin(), 0.0],
                az,
                rise: mix([0.96, 1.40], x[2]),
                droop: mix([0.1, 0.7], x[3]),
                stalk_m: len_m * mix([0.15, 0.35], y[0]),
                len_m,
                width_m: len_m * mix([0.26, 0.36], y[1]),
                main: true,
            },
            Sunflower => {
                let v = (k as f32 + 0.5) / n as f32;
                // largest a third of the way up, small under the first head
                let len_m = (len_m * (1.0 - 0.75 * (v - 0.33).abs())).max(0.05);
                Leaf {
                    base: axis(w, addr, seed, 0).at(0.10 + 0.82 * v),
                    az,
                    rise: mix([0.20, 0.75], x[2]),
                    droop: mix([0.5, 1.2], x[3]),
                    stalk_m: len_m * mix([0.5, 1.0], y[0]),
                    len_m,
                    width_m: (len_m * mix([0.65, 0.85], y[1])).min(0.18),
                    main: true,
                }
            }
        });
    }
    for s in 0..stems {
        let ax = axis(w, addr, seed, if w == MulesEar { s } else { s + 1 });
        let m = stem_leaves(w, addr, seed, s);
        for i in 0..m {
            let (x, y) = (h(addr, seed, 0x6c68, s * 16 + i), h(addr, seed, 0x6c69, s * 16 + i));
            let v = (i as f32 + 0.5) / m as f32;
            let az = s as f32 + i as f32 * GOLDEN + mix([-0.4, 0.4], x[1]);
            out.push(match w {
                // no stalk: the base clasps the stem, and the top leaves stand round the heads
                MulesEar => {
                    let len_m = (0.195 - 0.095 * v) * mix([0.88, 1.05], x[0]);
                    let (rise, droop) = (mix([0.75, 1.25], x[2]), mix([0.1, 0.6], x[3]));
                    Leaf { base: ax.at(0.12 + 0.80 * v), az, rise, droop, stalk_m: 0.0, len_m, width_m: len_m * mix([0.28, 0.38], y[1]), main: false }
                }
                Sunflower => {
                    let len_m = (0.62 * c.leaf[1] * (1.0 - 0.45 * v) * mix([0.8, 1.1], x[0])).max(0.05);
                    let (rise, droop) = (mix([0.20, 0.80], x[2]), mix([0.4, 1.1], x[3]));
                    // the upper third of a branch is the bare stalk of its head
                    Leaf { base: ax.at(0.08 + 0.58 * v), az, rise, droop, stalk_m: len_m * mix([0.5, 0.8], y[0]), len_m, width_m: len_m * mix([0.60, 0.80], y[1]), main: false }
                }
            });
        }
    }
    out
}

fn reach(l: &Leaf) -> f32 {
    let r = l.stalk_m * l.rise.cos() + l.len_m * (l.rise - 0.5 * l.droop).cos();
    ((l.base[0] + r * l.az.cos()).powi(2) + (l.base[1] + r * l.az.sin()).powi(2)).sqrt()
}

/// Half width of a blade over its largest, base 0 to tip 1.
pub fn outline(w: Which, v: f32) -> f32 {
    match w {
        // long ellipse with a point, widest at 0.42 (mesh.rs `oval`)
        MulesEar => (std::f32::consts::PI * v.clamp(0.0, 1.0).powf(0.799)).sin().max(0.0).powf(0.8),
        // broad base, widest at a quarter, drawn out to a point
        Sunflower => (0.55 + 3.6 * v).min(1.0) * (1.0 - ((v - 0.25) / 0.75).clamp(0.0, 1.0).powf(1.35)),
    }
}

// ------------------------------------------------------------------ the year

/// Leaves on day `d` (day of year brought down to 1,500 m, as in `species::bloom`): size as a
/// share of full size, and the withered share, which stands brown until it crumbles.
pub fn leaves_on(w: Which, d: f32) -> [f32; 2] {
    let e = if w == MulesEar { WYAM_EXTRA.leafy } else { HEAN3_EXTRA.leafy };
    let s = |a: f32, b: f32| {
        let t = ((d - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    [s(e[0], e[1]) * (1.0 - s(e[3] - 30.0, e[3])), s(e[2] - 18.0, e[2] + 18.0)]
}

pub fn leaf_colour(w: Which, dry: f32) -> [f32; 3] {
    let g = if w == MulesEar { WYAM_LEAF } else { HEAN3_LEAF };
    std::array::from_fn(|c| g[c] + (DRY_LEAF[c] - g[c]) * dry)
}

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above at full bloom: leaves, rays, discs (m^2).
/// Measured on the forms themselves (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 3]; 2] = [[0.0569, 0.0124, 0.00143], [0.1100, 0.0069, 0.00115]];

/// Share of the ground hidden by plants standing at random at `plants_per_m2`.
pub fn cover(w: Which, plants_per_m2: f32) -> f32 {
    1.0 - (-plants_per_m2 * HIDES_M2[w as usize].iter().sum::<f32>()).exp()
}

/// Mean one-leaf and one-petal reflectance of a plant at full bloom, from straight above,
/// weighted by visible area. No shadows in it.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    weigh(w, HIDES_M2[w as usize])
}
fn weigh(w: Which, a: [f32; 3]) -> [f32; 3] {
    let s = if w == MulesEar { &WYAM } else { &HEAN3 };
    std::array::from_fn(|c| {
        (a[0] * s.rgbt[LEAF as usize][c] + a[1] * s.rgbt[PETAL as usize][c] + a[2] * s.rgbt[CENTRE as usize][c]) / a.iter().sum::<f32>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 3000;
    const BOTH: [(Which, &Species, &Extra); 2] = [(MulesEar, &WYAM, &WYAM_EXTRA), (Sunflower, &HEAN3, &HEAN3_EXTRA)];
    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }

    /// Ground hidden by one plant's leaves, rays and discs, by marking 5 mm squares.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 3] {
        const G: i32 = 720;
        let cell = 0.005f32;
        let mut g = vec![0u8; (G * G) as usize];
        let mut put = |x: f32, y: f32, v: u8| {
            let (i, j) = ((x / cell).floor() as i32 + G / 2, (y / cell).floor() as i32 + G / 2);
            assert!(i >= 0 && j >= 0 && i < G && j < G, "plant wider than the grid");
            let c = &mut g[(j * G + i) as usize];
            *c = (*c).max(v);
        };
        for l in leaves(w, a, 1) {
            let (c, s) = (l.az.cos(), l.az.sin());
            let nv = (l.len_m / 0.004).ceil() as i32;
            let nu = (l.width_m / 0.010).ceil() as i32 + 1;
            let mut r = l.stalk_m * l.rise.cos();
            for i in 0..nv {
                let v = (i as f32 + 0.5) / nv as f32;
                r += l.len_m / nv as f32 * (l.rise - l.droop * v).cos();
                let hw = 0.5 * l.width_m * outline(w, v);
                for j in -nu..=nu {
                    let u = j as f32 / nu as f32 * hw;
                    put(l.base[0] + c * r - s * u, l.base[1] + s * r + c * u, 1);
                }
            }
        }
        let disc = if w == MulesEar { 0.25 } else { 0.30 };
        for q in heads(w, a, 1) {
            if bloom_state(w, q.turn, 0.7) != Bloom::Open {
                continue;
            }
            // seen from above a tilted disc is an ellipse, short along the tilt; raised rays
            // bring its edge in
            let flat = (q.face[0].powi(2) + q.face[1].powi(2)).sqrt().max(1e-6);
            let (c, s) = (q.face[0] / flat, q.face[1] / flat);
            let r = 0.5 * q.head_m * if w == MulesEar { q.lift.cos() } else { 1.0 };
            for i in 0..48 {
                for j in 0..48 {
                    let (u, v) = ((i as f32 + 0.5) / 24.0 - 1.0, (j as f32 + 0.5) / 24.0 - 1.0);
                    let d = (u * u + v * v).sqrt();
                    if d < 0.95 {
                        let (x, y) = (u * r * q.face[2], v * r);
                        put(q.at[0] + c * x - s * y, q.at[1] + s * x + c * y, if d < disc { 3 } else { 2 });
                    }
                }
            }
        }
        [1, 2, 3].map(|v| g.iter().filter(|&&c| c == v).count() as f32 * cell * cell)
    }

    #[test]
    fn far_means_match_the_plants() {
        for (w, _, _) in BOTH {
            let m = 1000;
            let mut a = [0.0f32; 3];
            for q in 0..m {
                let x = hidden(w, at(q + 9000));
                a = std::array::from_fn(|i| a[i] + x[i] / m as f32);
            }
            println!("{w:?} hides {a:?}");
            let want = HIDES_M2[w as usize];
            assert!((a.iter().sum::<f32>() / want.iter().sum::<f32>() - 1.0).abs() < 0.03, "{w:?} area {a:?} {want:?}");
            for c in 0..3 {
                assert!((weigh(w, a)[c] / mean_reflectance(w)[c] - 1.0).abs() < 0.03, "{w:?} colour {c}");
            }
        }
    }

    #[test]
    fn plants_stay_inside_the_table() {
        for (w, s, e) in BOTH {
            let (mut sum, mut nl, mut nh, mut ns) = ([0f32; 10], 0, 0, 0);
            for q in 0..N {
                let p = herb(w, at(q), 1);
                assert!(p.height_m == 0.0 || (e.height_range_m[0] - 0.09..=e.height_range_m[1]).contains(&p.height_m), "{p:?}");
                let hs = heads(w, at(q), 1);
                match w {
                    MulesEar => assert!(p.stems <= 7 && hs.len() <= 28),
                    Sunflower => assert!((1..=38).contains(&hs.len())),
                }
                let ls = leaves(w, at(q), 1);
                let from_root = ls.iter().filter(|l| l.main).count();
                sum[0] += p.stems as f32;
                sum[1] += if w == MulesEar { from_root } else { ls.len() } as f32;
                sum[8] += p.crown_r_m;
                sum[9] += hs.len() as f32;
                for t in &hs {
                    let rays = if w == MulesEar { 8..=25 } else { 15..=21 };
                    assert!((0.060..=0.102).contains(&t.head_m) && rays.contains(&t.parts), "{t:?}");
                    assert!(t.at[2] > 0.10 && (t.face.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() < 1e-4);
                    if w == Sunflower {
                        assert!(t.face[0] > 0.0, "looks east: {t:?}");
                    } else {
                        assert!(t.face[2] > 0.65 && (0.34..=0.96).contains(&t.lift), "looks up: {t:?}");
                    }
                    sum[2] += t.at[2];
                    sum[3] += t.head_m;
                    sum[4] += t.parts as f32;
                    nh += 1;
                }
                for l in &ls {
                    let ratio = l.width_m / l.len_m;
                    match w {
                        MulesEar if l.main => {
                            assert!((e.leaf_range_m[0]..=e.leaf_range_m[1]).contains(&l.len_m) && (0.04..=0.15).contains(&l.width_m), "{l:?}");
                            assert!((0.96..=1.40).contains(&l.rise), "stands up: {l:?}");
                        }
                        MulesEar => assert!((0.08..=0.21).contains(&l.len_m) && l.stalk_m == 0.0, "{l:?}"),
                        Sunflower => {
                            assert!((e.leaf_range_m[0]..=e.leaf_range_m[1]).contains(&l.len_m) && (0.03..=0.18).contains(&l.width_m), "{l:?}");
                            assert!((0.5..=1.0).contains(&(l.stalk_m / l.len_m)) && (0.6..=0.851).contains(&ratio), "{l:?}");
                        }
                    }
                    if w == Sunflower || l.main {
                        sum[5] += l.len_m;
                        sum[6] += l.width_m;
                        nl += 1;
                    }
                }
                ns += 1;
            }
            let near = |what: &str, have: f32, want: f32, tol: f32| {
                println!("{} {what}: {have:.4} (entry {want:.4})", s.code);
                assert!((have / want - 1.0).abs() < tol, "{} {what}: {have} against {want}", s.code);
            };
            let (n, nh, nl) = (ns as f32, nh as f32, nl as f32);
            near("stems", sum[0] / n, s.stems as f32, 0.12);
            near("leaves", sum[1] / n, s.leaves as f32, 0.12);
            near("head height", sum[2] / nh, s.stem_m, 0.08);
            near("head", sum[3] / nh, s.head_m, 0.05);
            near("rays", sum[4] / nh, s.parts as f32, 0.05);
            near("leaf length", sum[5] / nl, s.leaf_m[0], 0.08);
            near("leaf width", sum[6] / nl, s.leaf_m[1], 0.08);
            near("crown radius", sum[8] / n, e.crown_r_m, 0.08);
            let per = sum[9] / n;
            println!("{} heads per plant {per:.2}", s.code);
            // sources: mule's ears mostly 2 to 8; sunflower 1 to 12, 38 without competition
            assert!(if w == MulesEar { (2.0..=8.0).contains(&per) } else { (5.0..=12.0).contains(&per) });
            for &(name, d, c) in e.stands {
                assert!((cover(w, d) - c).abs() < 0.02, "{} {name}: cover {} against {c}", s.code, cover(w, d));
            }
        }
    }

    #[test]
    fn one_address_one_plant() {
        for (w, _, _) in BOTH {
            let mut differ = 0;
            for q in 0..N {
                assert_eq!(leaves(w, at(q), 1), leaves(w, at(q), 1));
                assert_eq!(heads(w, at(q), 1), heads(w, at(q), 1));
                differ += u32::from(herb(w, at(q), 1) != herb(w, at(q), 2));
            }
            assert!(differ > N * 9 / 10);
            for (c, &want) in CLASS_PERCENT[w as usize].iter().enumerate() {
                let share = (0..N).filter(|&q| class(w, at(q), 1) == c).count() as f32 / N as f32 * 100.0;
                assert!((share - want as f32).abs() < 3.0, "{w:?} class {c}: {share}");
            }
        }
    }

    /// Flowering records brought to 1,500 m at 3.3 days per 100 m: median, middle 95 percent.
    #[test]
    fn bloom_sits_on_the_records() {
        for (s, median, span) in [(&WYAM, 144.0, [127., 168.]), (&HEAN3, 249.0, [182., 330.])] {
            let b = s.bloom;
            let mid = 0.25 * (b[0] + b[1] + b[2] + b[3]);
            assert!((mid - median).abs() < 4.0, "{}: {mid} against {median}", s.code);
            assert!(b[0] >= span[0] && b[3] <= span[1], "{} {b:?}", s.code);
        }
    }

    #[test]
    fn heads_open_in_turn_and_leaves_wither_after_bloom() {
        assert_eq!(bloom_state(Sunflower, 0.9, 0.5), Bloom::Bud);
        assert_eq!(bloom_state(Sunflower, 0.3, 0.5), Bloom::Open);
        assert_eq!(bloom_state(Sunflower, 0.0, 0.5), Bloom::Past);
        for (w, s, _) in BOTH {
            assert!(leaves_on(w, s.bloom[1])[0] == 1.0 && leaves_on(w, s.bloom[1])[1] == 0.0, "{w:?} green at bloom");
            assert_eq!(leaf_colour(w, 1.0), DRY_LEAF);
        }
        // mule's ears: brown and standing in late July, gone in September
        assert!(leaves_on(MulesEar, 209.) == [1.0, 1.0] && leaves_on(MulesEar, 251.)[0] == 0.0);
        assert!(leaves_on(Sunflower, 120.)[0] == 0.0);
    }
}
