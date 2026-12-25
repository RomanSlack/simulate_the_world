//! The tall forbs of wet basin meadows and aspen: cow parsnip (HEMA80), false hellebore
//! (VECA2), fireweed (CHAN9), mountain bluebells (MECI3). Table entries, the plant at an
//! address, its leaves, flowers and year.
//! Sources, and what is only an estimate: docs/research/species/tall-forbs.md.
//! Counts and classes come from integer hashes only; floats shape what exists (rule 3).

use super::spec::*;
use std::f32::consts::{PI, TAU};

const STEM_G: [f32; 4] = [0.115, 0.165, 0.065, 0.20];

/// Corrected: one stem, taller, a thirteenth as common under aspen, not above 3,050 m.
pub const HEMA80: Species = Species {
    code: "HEMA80",
    name: "cow parsnip",
    form: Form::Umbel,
    stem_m: 1.65,
    stems: 1,
    leaves: 6,
    leaf_m: [0.24, 0.17],
    head_m: 0.19,
    parts: 18,
    density: 0.8,
    drift_share: 0.10,
    elev: [1430., 1700., 2800., 3050.],
    habitat: [0.0, 0.10, 0.8, 0.2, 0.2, 0.0],
    bloom: [140., 157., 178., 200.],
    rgbt: [[0.085, 0.118, 0.044, 0.75], [0.68, 0.68, 0.60, 0.40], [0.50, 0.52, 0.34, 0.2], STEM_G, STEM_G],
};

/// New. One plant is a clump of [`Plan::stems`] shoots. `Form::Penstemon` is a stand-in until
/// the mesh is built from [`leaf`] and [`flowers`]: no form of today has its broad leaves.
pub const VECA2: Species = Species {
    code: "VECA2",
    name: "false hellebore",
    form: Form::Penstemon,
    stem_m: 1.88,
    stems: 5,
    leaves: 60,
    leaf_m: [0.23, 0.115],
    head_m: 0.40,
    parts: 60,
    density: 5.6,
    drift_share: 0.05,
    elev: [1830., 2350., 3000., 3115.],
    habitat: [0.0, 0.0, 1.0, 0.025, 0.02, 0.0],
    bloom: [143., 155., 169., 186.],
    rgbt: [[0.111, 0.147, 0.056, 0.75], [0.50, 0.54, 0.34, 0.45], [0.20, 0.27, 0.07, 0.3], STEM_G, [0.50, 0.54, 0.34, 0.45]],
};

/// New. One plant is a few shoots of a clone.
pub const CHAN9: Species = Species {
    code: "CHAN9",
    name: "fireweed",
    form: Form::Penstemon,
    stem_m: 1.21,
    stems: 4,
    leaves: 120,
    leaf_m: [0.100, 0.016],
    head_m: 0.14,
    parts: 24,
    density: 2.5,
    drift_share: 0.08,
    elev: [1525., 1900., 3300., 3620.],
    habitat: [0.0, 0.05, 0.5, 0.2, 0.5, 0.2],
    bloom: [150., 164., 192., 214.],
    rgbt: [[0.095, 0.118, 0.050, 0.65], [0.320, 0.108, 0.320, 0.45], [0.60, 0.50, 0.52, 0.3], [0.150, 0.085, 0.060, 0.20], [0.260, 0.050, 0.100, 0.40]],
};

/// Corrected: two to four weeks earlier, more stems, a paler and less blue flower, fewer plants.
pub const MECI3: Species = Species {
    code: "MECI3",
    name: "mountain bluebells",
    form: Form::Penstemon,
    stem_m: 0.72,
    stems: 12,
    leaves: 132,
    leaf_m: [0.079, 0.030],
    head_m: 0.10,
    parts: 5,
    density: 1.4,
    drift_share: 0.12,
    elev: [1900., 2200., 3500., 4050.],
    habitat: [0.0, 0.0, 0.5, 0.45, 0.5, 0.1],
    bloom: [118., 135., 156., 174.],
    rgbt: [[0.086, 0.117, 0.061, 0.70], [0.130, 0.168, 0.297, 0.45], [0.55, 0.50, 0.45, 0.3], STEM_G, [0.220, 0.170, 0.320, 0.45]],
};

pub const HEMA80_EXTRA: Extra = Extra {
    leafy: [100., 130., 204., 235.],
    height_range_m: [0.80, 2.50],
    leaf_range_m: [0.08, 0.50],
    crown_r_m: 0.463,
    open_per_stem: 2,
    stands: &[("Aspen", 0.0145, 0.0036)],
};
pub const VECA2_EXTRA: Extra = Extra {
    leafy: [104., 132., 192., 222.],
    height_range_m: [1.00, 2.40],
    leaf_range_m: [0.10, 0.30],
    crown_r_m: 0.424,
    open_per_stem: 60,
    stands: &[("Aspen", 0.0077, 0.0017), ("Aspen, wet hollow", 2.7, 0.45), ("Patch in wet meadow", 5.6, 0.71)],
};
pub const CHAN9_EXTRA: Extra = Extra {
    leafy: [110., 144., 214., 242.],
    height_range_m: [0.30, 2.00],
    leaf_range_m: [0.05, 0.20],
    crown_r_m: 0.391,
    open_per_stem: 8,
    stands: &[("Aspen", 0.044, 0.0036)],
};
pub const MECI3_EXTRA: Extra = Extra {
    leafy: [96., 118., 182., 220.],
    height_range_m: [0.10, 1.20],
    leaf_range_m: [0.04, 0.15],
    crown_r_m: 0.410,
    open_per_stem: 5,
    stands: &[("Aspen", 0.076, 0.0104), ("Aspen, wet hollow", 0.85, 0.11)],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Parsnip,
    Hellebore,
    Fireweed,
    Bluebells,
}
use Which::{Bluebells, Fireweed, Hellebore, Parsnip};
pub const ALL: [Which; 4] = [Parsnip, Hellebore, Fireweed, Bluebells];

impl Which {
    pub fn species(self) -> &'static Species {
        [&HEMA80, &VECA2, &CHAN9, &MECI3][self as usize]
    }
    pub fn extra(self) -> &'static Extra {
        [&HEMA80_EXTRA, &VECA2_EXTRA, &CHAN9_EXTRA, &MECI3_EXTRA][self as usize]
    }
    fn plan(self) -> &'static Plan {
        &PLANS[self as usize]
    }
}

/// Natural spans the plant is drawn from (m, rad).
struct Plan {
    stems: [u32; 2],
    /// Leaves on one stem.
    leaves: [u32; 2],
    /// Of four stems so many flower.
    flowering_of_4: u32,
    height: [f32; 2],
    /// Height of a stem without flowers over that of one with flowers.
    sterile: f32,
    /// Radius the stems stand in, and their greatest lean.
    clump: f32,
    lean: [f32; 2],
    /// Length of the flowering top.
    head: [f32; 2],
    leaf: [f32; 2],
    /// Blade width over length.
    aspect: [f32; 2],
    /// Leaf angle above the ground at its base, and how far it bends down to its tip.
    rise: [f32; 2],
    droop: [f32; 2],
    /// Turn from one leaf to the next.
    turn: f32,
}
const GOLDEN: f32 = 2.399_963;
const PLANS: [Plan; 4] = [
    Plan { stems: [1, 1], leaves: [5, 8], flowering_of_4: 3, height: [0.90, 1.90], sterile: 0.55, clump: 0.0, lean: [0.0, 0.12], head: [0.0; 2], leaf: [0.26, 0.42], aspect: [0.95, 1.15], rise: [0.45, 1.05], droop: [0.3, 0.8], turn: GOLDEN },
    Plan { stems: [3, 7], leaves: [9, 15], flowering_of_4: 1, height: [1.40, 2.00], sterile: 0.55, clump: 0.20, lean: [0.0, 0.12], head: [0.25, 0.55], leaf: [0.23, 0.33], aspect: [0.42, 0.60], rise: [0.85, 1.25], droop: [0.5, 1.2], turn: TAU / 3.0 },
    Plan { stems: [2, 6], leaves: [22, 38], flowering_of_4: 3, height: [0.60, 1.60], sterile: 0.80, clump: 0.24, lean: [0.0, 0.15], head: [0.08, 0.20], leaf: [0.09, 0.16], aspect: [0.12, 0.21], rise: [0.25, 0.90], droop: [0.3, 0.9], turn: GOLDEN },
    Plan { stems: [3, 21], leaves: [8, 14], flowering_of_4: 3, height: [0.35, 0.95], sterile: 0.80, clump: 0.12, lean: [0.05, 0.55], head: [0.06, 0.14], leaf: [0.07, 0.13], aspect: [0.32, 0.44], rise: [0.25, 0.95], droop: [0.2, 0.8], turn: GOLDEN },
];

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

// ------------------------------------------------------------------ the plant

pub fn stems(w: Which, addr: [u32; 3], seed: u32) -> u32 {
    count(w.plan().stems, h(addr, seed, 0x6865, 0)[0])
}

pub fn herb(w: Which, addr: [u32; 3], seed: u32) -> Herb {
    let n = stems(w, addr, seed);
    let (mut leaves, mut parts, mut height_m, mut crown_r_m) = (0, 0, 0f32, 0f32);
    for k in 0..n {
        let s = stem(w, addr, seed, k);
        leaves += s.leaves;
        height_m = height_m.max(s.height_m);
        parts = parts.max(flowers(w, addr, seed, k).len() as u32);
        for i in 0..s.leaves {
            let t = leaf(w, addr, seed, k, i).at(1.0);
            crown_r_m = crown_r_m.max(t[0].hypot(t[1]));
        }
    }
    Herb { stems: n, leaves, parts, height_m, crown_r_m }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Foot of the stem relative to the plant (m), azimuth and lean from upright (rad).
    pub foot: [f32; 2],
    pub az: f32,
    pub lean: f32,
    /// Height of the top, flowers included, and length of the flowering top (0: no flowers), m.
    pub height_m: f32,
    pub head_m: f32,
    pub leaves: u32,
    pub flowering: bool,
}
impl Stem {
    /// Point at `v` (0 foot, 1 top) of the stem.
    pub fn at(&self, v: f32) -> [f32; 3] {
        let z = self.height_m * v;
        let r = z * self.lean.tan();
        [self.foot[0] + r * self.az.cos(), self.foot[1] + r * self.az.sin(), z]
    }
}

pub fn stem(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Stem {
    let p = w.plan();
    let (x, y) = (h(addr, seed, 0x7374, k), h(addr, seed, 0x7375, k));
    let n = stems(w, addr, seed);
    let az = k as f32 * GOLDEN + mix([-0.4, 0.4], x[0]);
    let r = p.clump * ((k as f32 + 0.5) / n as f32).sqrt();
    let flowering = x[1] >> 30 < p.flowering_of_4;
    // outer stems of a clump lean out more
    let lean = p.lean[0] + (p.lean[1] - p.lean[0]) * (0.3 + 0.7 * k as f32 / n as f32) * mix([0.5, 1.0], x[2]);
    Stem {
        foot: [r * az.cos(), r * az.sin()],
        az,
        lean,
        height_m: mix(p.height, x[3]) * if flowering { 1.0 } else { p.sterile },
        head_m: if flowering { mix(p.head, y[0]) } else { 0.0 },
        leaves: count(p.leaves, y[1]),
        flowering,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    /// Start of the leaf stalk relative to the plant (m).
    pub base: [f32; 3],
    pub az: f32,
    /// Angle above the ground at the base, and the bend down over the blade (rad).
    pub rise: f32,
    pub droop: f32,
    /// Leaf stalk, blade length and greatest blade width (m).
    pub stalk_m: f32,
    pub len_m: f32,
    pub width_m: f32,
}
impl Leaf {
    /// Point at `v` (0 blade base, 1 tip) of the midrib: a circular arc.
    pub fn at(&self, v: f32) -> [f32; 3] {
        let (a, d) = (self.rise, self.droop.max(1e-3));
        let out = self.stalk_m * a.cos() + self.len_m * (a.sin() - (a - d * v).sin()) / d;
        let up = self.stalk_m * a.sin() + self.len_m * ((a - d * v).cos() - a.cos()) / d;
        [self.base[0] + out * self.az.cos(), self.base[1] + out * self.az.sin(), self.base[2] + up]
    }
}

pub fn leaf(w: Which, addr: [u32; 3], seed: u32, stem_k: u32, i: u32) -> Leaf {
    let p = w.plan();
    let s = stem(w, addr, seed, stem_k);
    let key = stem_k * 64 + i;
    let (x, y) = (h(addr, seed, 0x6c66, key), h(addr, seed, 0x6c67, key));
    // leaves end where the flowers begin
    let q = (i as f32 + 0.5) / s.leaves as f32;
    let top = 1.0 - s.head_m / s.height_m;
    let v = match w {
        Parsnip => 0.02 + 0.70 * q * q,
        Hellebore => (0.05 + 0.92 * q) * top,
        Fireweed => (0.14 + 0.84 * q) * top,
        Bluebells => (0.08 + 0.88 * q) * top,
    };
    // leaves get smaller upward; the lowest of hellebore and fireweed are short as well
    let size = match w {
        Parsnip => 1.0 - 0.55 * q,
        Hellebore => 1.0 - 0.45 * q * q - 0.25 * (1.0 - q).powi(4),
        Fireweed => 1.0 - 0.35 * q * q - 0.35 * (1.0 - q).powi(3),
        Bluebells => 1.0 - 0.42 * q,
    };
    let len_m = mix(p.leaf, x[0]) * size;
    let stalk_m = match w {
        Parsnip => mix([0.18, 0.32], y[0]) * (1.0 - q),
        Bluebells => 0.05 * (1.0 - q) * (1.0 - q),
        _ => 0.0,
    };
    Leaf {
        base: s.at(v),
        az: s.az + i as f32 * p.turn + mix([-0.25, 0.25], x[1]),
        // upper leaves of hellebore stand steeper
        rise: mix(p.rise, x[2]) + if w == Hellebore { 0.2 * q } else { 0.0 },
        droop: mix(p.droop, x[3]),
        stalk_m,
        len_m,
        width_m: len_m * mix(p.aspect, y[1]),
    }
}

/// Half width of a whole blade over its greatest half width, `v` from base to tip. Cow
/// parsnip: use [`parsnip_leaflet`].
pub fn half_width(w: Which, v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    // greatest width at m; blunt at the base for a sheathing leaf
    let (m, base) = match w {
        Hellebore | Parsnip => (0.42, 0.45),
        Fireweed => (0.38, 0.05),
        Bluebells => (0.34, 0.12),
    };
    if v < m {
        base + (1.0 - base) * (0.5 * PI * v / m).sin()
    } else {
        let t = (v - m) / (1.0 - m);
        (0.5 * PI * t).cos().powf(if w == Hellebore { 0.85 } else { 1.15 })
    }
}

/// Height of a hellebore leaf's surface over its smooth shape, share of the blade width, at
/// `u` across (-1..1): folds that run from base to tip. It is what the eye knows the plant by.
pub fn pleat(u: f32) -> f32 {
    0.022 * (u * HELLEBORE_FOLDS as f32 * PI).cos() * (1.0 - u.abs().powi(4))
}
/// Folds on each side of the midrib. Estimate from photos.
pub const HELLEBORE_FOLDS: u32 = 7;

/// A leaflet of a cow parsnip leaf, in the leaf's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    /// Centre of its lobes relative to the blade base, along and across (m); direction (rad).
    pub at: [f32; 2],
    pub dir: f32,
    /// Length from there to the tip (m).
    pub len_m: f32,
}
/// Leaflet 0 at the end, 1 and 2 to the sides.
pub fn parsnip_leaflet(l: &Leaf, i: u32) -> Leaflet {
    let side = [0.0f32, 1.0, -1.0][i as usize];
    let dir = side * 1.15;
    let own = if i == 0 { 0.36 } else { 0.10 } * l.len_m;
    Leaflet { at: [own * dir.cos(), own * dir.sin()], dir, len_m: l.len_m * if i == 0 { 0.64 } else { 0.50 } }
}
/// Radius of a leaflet over its length, `th` from its tip direction (rad): three main lobes cut
/// a third of the way, each lobed again, with coarse teeth.
pub fn parsnip_blade(th: f32) -> f32 {
    let f = th / (TAU * 0.80) + 0.5;
    if !(0.0..1.0).contains(&f) {
        return 0.0;
    }
    let q = f * 3.0;
    let t = (q.fract() * 2.0 - 1.0).abs(); // 0 on a lobe's middle, 1 in the cut
    let lobe = 1.0 - 0.38 * t.powf(2.0);
    let tooth = ((q.fract() * 5.0).fract() * 2.0 - 1.0).abs();
    let low = 1.0 - 0.45 * (2.0 * f - 1.0).abs().powi(2);
    lobe * low * (1.0 - 0.13 * tooth)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    /// Centre relative to the plant (m); the way its mouth points: azimuth, angle over the horizon.
    pub at: [f32; 3],
    pub az: f32,
    pub up: f32,
    /// Width (umbellet, hellebore and fireweed flower) or length of a bell, m.
    pub size_m: f32,
    /// Order of opening, 0 first to 1 last. See [`open`].
    pub order: f32,
}

/// The flowers of one stem at the height of the season; none on a stem that does not flower.
/// Cow parsnip gives umbellets (small round heads), the others single flowers.
pub fn flowers(w: Which, addr: [u32; 3], seed: u32, stem_k: u32) -> Vec<Flower> {
    let s = stem(w, addr, seed, stem_k);
    let mut out = vec![];
    if !s.flowering {
        return out;
    }
    let r = |tag: u32, i: u32| h(addr, seed, tag, stem_k * 1024 + i);
    match w {
        Parsnip => {
            for u in 0..umbels(addr, seed) {
                let m = umbel(addr, seed, u);
                for i in 0..m.rays {
                    let x = r(0x7262, u * 64 + i);
                    // rays fill a shallow dome
                    let q = ((i as f32 + 0.5) / m.rays as f32).sqrt();
                    let (a, tilt) = (i as f32 * GOLDEN + mix([-0.2, 0.2], x[0]), 1.15 * q);
                    let len = m.ray_m * (0.82 + 0.18 * q) * mix([0.94, 1.0], x[1]);
                    let (o, z) = (len * tilt.sin(), len * tilt.cos());
                    out.push(Flower { at: [m.at[0] + o * a.cos(), m.at[1] + o * a.sin(), m.at[2] + z], az: a, up: 0.5 * PI - 0.45 * tilt, size_m: 2.0 * mix([0.010, 0.020], x[2]), order: (0.3 * u as f32 + 0.5 * (1.0 - q)).min(1.0) });
                }
            }
        }
        Hellebore => {
            // side branches below, one spike on top
            let n = count([8, 16], r(0x6272, 0)[0]);
            let v0 = 1.0 - s.head_m / s.height_m;
            for b in 0..=n {
                let x = r(0x6272, 1 + b);
                let q = b as f32 / n as f32;
                let spike = b == n;
                let v = v0 + (1.0 - v0) * if spike { 0.60 } else { 0.60 * q };
                let o = s.at(v);
                let len = s.head_m * if spike { 0.40 } else { 0.42 * (1.0 - 0.6 * q) * mix([0.75, 1.0], x[0]) };
                let (a, el) = (b as f32 * GOLDEN + mix([-0.3, 0.3], x[1]), if spike { 0.5 * PI } else { mix([0.45, 0.95], x[2]) });
                let m = 3 + (len / 0.0125) as u32;
                for i in 0..m {
                    let y = r(0x666c, (b + 1) * 40 + i);
                    let t = len * (i as f32 + 1.0) / m as f32;
                    let az = i as f32 * GOLDEN + a;
                    let c = el.cos() * t;
                    out.push(Flower { at: [o[0] + c * a.cos() + 0.008 * az.cos(), o[1] + c * a.sin() + 0.008 * az.sin(), o[2] + el.sin() * t], az, up: mix([-0.1, 0.8], y[0]), size_m: mix([0.014, 0.022], y[1]), order: (0.7 * q + 0.3 * i as f32 / m as f32).min(1.0) });
                }
            }
        }
        Fireweed => {
            let n = count([15, 40], r(0x6677, 0)[0]);
            let v0 = 1.0 - s.head_m / s.height_m;
            for i in 0..n {
                let x = r(0x6678, i);
                let q = (i as f32 + 0.5) / n as f32;
                let o = s.at(v0 + (1.0 - v0) * q);
                let (a, stalk) = (i as f32 * GOLDEN + mix([-0.3, 0.3], x[0]), 0.018 * (1.0 - 0.6 * q));
                out.push(Flower { at: [o[0] + stalk * a.cos(), o[1] + stalk * a.sin(), o[2]], az: a, up: mix([-0.1, 0.35], x[1]), size_m: mix([0.022, 0.036], x[2]), order: q });
            }
        }
        Bluebells => {
            // one or two cymes that nod: every bell hangs
            for c in 0..count([1, 2], r(0x6379, 0)[0]) {
                let x = r(0x6379, 1 + c);
                let o = s.at(1.0 - 0.10 * c as f32);
                let a = s.az + mix([-0.8, 0.8], x[1]) + c as f32 * PI;
                let n = count([2, 5], x[0]);
                for i in 0..n {
                    let y = r(0x6265, c * 16 + i);
                    let e = a + (i as f32 - 0.5 * (n - 1) as f32) * 0.55;
                    let d = mix([0.018, 0.040], y[0]);
                    out.push(Flower { at: [o[0] + d * e.cos(), o[1] + d * e.sin(), o[2] - mix([0.005, 0.025], y[1])], az: e, up: mix([-1.4, -0.7], y[2]), size_m: mix([0.011, 0.018], y[3]), order: (i as f32 + 0.5) / n as f32 });
                }
            }
        }
    }
    out
}

/// What a flower is at `season` (0 the first opens, 1 the last has faded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Bud,
    Open,
    /// Fireweed: a red pod. The others: green fruit.
    Past,
}
/// Fireweed opens from below: pods under flowers under nodding buds, all on one stem.
pub fn open(w: Which, f: &Flower, season: f32) -> Stage {
    // share of the flowers of a stem that are open at once
    let band = [0.9, 0.6, 0.30, 0.7][w as usize];
    let t = season * (1.0 + band) - f.order;
    if t < 0.0 {
        Stage::Bud
    } else if t < band {
        Stage::Open
    } else {
        Stage::Past
    }
}

/// Umbels of a cow parsnip stem: the main one and up to two smaller at the sides.
pub fn umbels(addr: [u32; 3], seed: u32) -> u32 {
    count([1, 3], h(addr, seed, 0x756d, 0)[0])
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Umbel {
    /// Where the rays start, relative to the plant (m).
    pub at: [f32; 3],
    pub rays: u32,
    /// Longest ray (m).
    pub ray_m: f32,
}
pub fn umbel(addr: [u32; 3], seed: u32, u: u32) -> Umbel {
    let s = stem(Parsnip, addr, seed, 0);
    let x = h(addr, seed, 0x756d, 1 + u);
    let main = u == 0;
    let ray_m = mix(if main { [0.075, 0.115] } else { [0.045, 0.075] }, x[0]);
    // the dome ends at the stem's height
    let mut at = s.at(1.0);
    at[2] -= ray_m;
    if !main {
        let (a, d) = (s.az + 1.0 + u as f32 * 2.6, mix([0.12, 0.22], x[1]));
        at = [at[0] + d * a.cos(), at[1] + d * a.sin(), at[2] - mix([0.04, 0.20], x[2])];
    }
    Umbel { at, rays: if main { count([15, 25], x[3]) } else { count([12, 17], x[3]) }, ray_m }
}

// ------------------------------------------------------------------ the year

/// Share of full leaf size, and share of leaf area that has turned, on day `doy` at `elev_m`.
/// Spring climbs the mountain, autumn comes down it. `Extra::leafy` holds the same days
/// shifted to 1,500 m the spring way, right at [`YEAR_ELEV_M`].
pub fn leaves_on(w: Which, doy: f32, elev_m: f32) -> [f32; 2] {
    const DAY: f32 = 3.3 / 100.0;
    let e = w.extra().leafy.map(|d| d + (YEAR_ELEV_M - 1500.0) * DAY);
    let s = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (up, down) = (doy - (elev_m - YEAR_ELEV_M) * DAY, doy + (elev_m - YEAR_ELEV_M) * DAY);
    [s(e[0], e[1], up) * (1.0 - s(e[3] - 12.0, e[3] + 12.0, down)), s(e[2] - 18.0, e[2] + 18.0, down)]
}
pub const YEAR_ELEV_M: f32 = 2600.0;

/// A turned leaf: hellebore yellow then brown, fireweed red, the others wither.
pub fn leaf_colour(w: Which, turned: f32) -> [f32; 3] {
    const DRY: [f32; 3] = [0.227, 0.157, 0.096];
    let g = w.species().rgbt[LEAF as usize];
    let mid = match w {
        Hellebore => [0.34, 0.27, 0.06],
        Fireweed => [0.22, 0.06, 0.03],
        _ => DRY,
    };
    let t = turned.clamp(0.0, 1.0) * 2.0;
    std::array::from_fn(|c| if t < 1.0 { g[c] + (mid[c] - g[c]) * t } else { mid[c] + (DRY[c] - mid[c]) * (t - 1.0) })
}

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above in full bloom: leaves, flowers (m^2).
/// Measured on the forms themselves (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 2]; 4] = [[0.2298, 0.0182], [0.2047, 0.0175], [0.0783, 0.0043], [0.1313, 0.0054]];

/// Share of the ground hidden by plants standing at random at `plants_per_m2`.
pub fn cover(w: Which, plants_per_m2: f32) -> f32 {
    let a = HIDES_M2[w as usize];
    1.0 - (-plants_per_m2 * (a[0] + a[1])).exp()
}

/// Mean one-leaf and one-petal reflectance of a plant in bloom, from straight above, weighted
/// by visible area. No shadows in it.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    let (a, s) = (HIDES_M2[w as usize], &w.species().rgbt);
    // share of buds, pods or tubes in the flowering top
    let k = [0.0, 0.0, 0.5, 0.4][w as usize];
    std::array::from_fn(|c| {
        let f = s[PETAL as usize][c] * (1.0 - k) + s[ACCENT as usize][c] * k;
        (a[0] * s[LEAF as usize][c] + a[1] * f) / (a[0] + a[1])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 2000;
    /// Marking squares is slow; 1,000 plants settle the mean to about 1%.
    const PLANTS: u32 = 1000;
    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }
    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }
    #[track_caller]
    fn inside(what: &str, v: &[f32], r: [f32; 2]) {
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        println!("{what}: {lo:.3} to {hi:.3}, mean {:.3} (table {:.3} to {:.3})", mean(v), r[0], r[1]);
        assert!(lo >= r[0] - 1e-4 && hi <= r[1] + 1e-4, "{what}: {lo} to {hi} outside {r:?}");
    }

    /// Ground hidden by one plant's leaves and flowers, by marking 4 mm squares.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 2] {
        const G: i32 = 560;
        let cell = 0.004f32;
        let mut g = vec![0u8; (G * G) as usize];
        let mut put = |x: f32, y: f32, v: u8| {
            let (i, j) = ((x / cell).floor() as i32 + G / 2, (y / cell).floor() as i32 + G / 2);
            assert!(i >= 0 && j >= 0 && i < G && j < G, "{w:?} wider than the grid");
            let c = &mut g[(j * G + i) as usize];
            *c = (*c).max(v);
        };
        for k in 0..stems(w, a, 1) {
            for i in 0..stem(w, a, 1, k).leaves {
                let l = leaf(w, a, 1, k, i);
                let (c, s, rise_c) = (l.az.cos(), l.az.sin(), l.rise.cos());
                if w == Parsnip {
                    let rib: Vec<[f32; 3]> = (0..=200).map(|i| l.at(i as f32 / 200.0)).collect();
                    for j in 0..3 {
                        let f = parsnip_leaflet(&l, j);
                        for t in 0..150 {
                            let th = (t as f32 / 150.0 - 0.5) * TAU;
                            let (dc, ds) = ((th + f.dir).cos(), (th + f.dir).sin());
                            let e = f.len_m * parsnip_blade(th);
                            let n = (e / 0.003).ceil() as i32;
                            for m in 0..n {
                                let q = e * (m as f32 + 0.5) / n as f32;
                                let (along, across) = (f.at[0] + q * dc, f.at[1] + q * ds);
                                // lobes behind the leaf's base lie in the plane of its first bit
                                let o = rib[((along / l.len_m).clamp(0.0, 1.0) * 200.0).round() as usize];
                                let back = along.min(0.0) * rise_c;
                                put(o[0] + c * back - s * across, o[1] + s * back + c * across, 1);
                            }
                        }
                    }
                } else {
                    let n = (l.len_m / 0.003).ceil() as i32;
                    for m in 0..n {
                        let v = (m as f32 + 0.5) / n as f32;
                        let (o, e) = (l.at(v), 0.5 * l.width_m * half_width(w, v));
                        let q = (e / 0.003).ceil() as i32;
                        for u in -q..=q {
                            let x = e * u as f32 / q as f32;
                            put(o[0] - s * x, o[1] + c * x, 1);
                        }
                    }
                }
            }
            for f in flowers(w, a, 1, k) {
                // umbellets are nearly closed domes; bells and flowers are seen at their tilt
                let (rad, squash) = match w {
                    Parsnip => (0.5 * f.size_m, 1.0),
                    Bluebells => (0.27 * f.size_m, 1.0),
                    _ => (0.5 * f.size_m * 0.85, f.up.sin().abs().max(0.45)),
                };
                // half of a fireweed's raceme is buds and pods, a third as wide
                let rad = if w == Fireweed && open(w, &f, 0.5) != Stage::Open { rad * 0.33 } else { rad };
                for q in 0..90 {
                    let (rr, th) = (rad * ((q as f32 + 0.5) / 90.0).sqrt(), q as f32 * GOLDEN);
                    let (x, y) = (rr * th.cos() * squash, rr * th.sin());
                    put(f.at[0] + x * f.az.cos() - y * f.az.sin(), f.at[1] + x * f.az.sin() + y * f.az.cos(), 2);
                }
            }
        }
        let n = |v: u8| g.iter().filter(|&&c| c == v).count() as f32 * cell * cell;
        [n(1), n(2)]
    }

    #[test]
    fn far_means_match_the_plants() {
        let mut off = vec![];
        let all = ALL.map(|w| std::thread::spawn(move || (0..PLANTS).map(|q| hidden(w, at(q + 50_000))).collect::<Vec<[f32; 2]>>()));
        for (w, v) in ALL.into_iter().zip(all) {
            let v = v.join().unwrap();
            let m: [f32; 2] = std::array::from_fn(|i| v.iter().map(|x| x[i]).sum::<f32>() / PLANTS as f32);
            println!("{w:?} hides [{:.4}, {:.4}], cover at 1 per m2 {:.3}, mean {:?}", m[0], m[1], cover(w, 1.0), mean_reflectance(w));
            let have = HIDES_M2[w as usize];
            for i in 0..2 {
                if (m[i] / have[i] - 1.0).abs() >= 0.03 {
                    off.push(format!("{w:?} {i}: {} vs {}", m[i], have[i]));
                }
            }
        }
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn plants_stay_in_the_measured_ranges() {
        // A Utah Flora 1987: height; blade length; blade width (m)
        type Row = ([f32; 2], [f32; 2], [f32; 2]);
        let t: [Row; 4] = [
            ([0.80, 2.50], [0.08, 0.50], [0.08, 0.50]),
            ([1.00, 2.40], [0.10, 0.30], [0.035, 0.20]),
            ([0.30, 2.00], [0.05, 0.20], [0.005, 0.040]),
            ([0.10, 1.20], [0.04, 0.15], [0.010, 0.10]),
        ];
        let mut off = vec![];
        for (w, (hr, lr, wr)) in ALL.into_iter().zip(t) {
            println!("-- {w:?}");
            let (mut hs, mut len, mut wid, mut crown, mut ns, mut nl) = (vec![], vec![], vec![], vec![], vec![], vec![]);
            for q in 0..N {
                let (a, p) = (at(q), herb(w, at(q), 1));
                crown.push(p.crown_r_m);
                ns.push(p.stems as f32);
                nl.push(p.leaves as f32);
                for k in 0..p.stems {
                    let s = stem(w, a, 1, k);
                    if s.flowering {
                        hs.push(s.height_m);
                    }
                    for i in 0..s.leaves {
                        let l = leaf(w, a, 1, k, i);
                        len.push(l.len_m);
                        wid.push(l.width_m);
                        assert!(l.base[2] <= s.height_m - s.head_m + 1e-4, "{w:?}: a leaf among the flowers");
                        assert!(l.at(1.0)[2] > -0.05, "{w:?}: a leaf in the ground, {}", l.at(1.0)[2]);
                    }
                }
            }
            inside("flowering stem", &hs, hr);
            inside("blade length", &len, lr);
            inside("blade width", &wid, wr);
            inside("crown radius", &crown, [0.10, 1.10]);
            let (s, e) = (w.species(), w.extra());
            assert_eq!(e.height_range_m, hr);
            println!("stems {:.2}, leaves {:.1}", mean(&ns), mean(&nl));
            if (mean(&crown) / e.crown_r_m - 1.0).abs() >= 0.05 {
                off.push(format!("{w:?} crown {}", mean(&crown)));
            }
            if (mean(&ns) / s.stems as f32 - 1.0).abs() > 0.05 || (mean(&nl) / s.leaves as f32 - 1.0).abs() > 0.09 {
                off.push(format!("{w:?} stems {}, leaves {}", mean(&ns), mean(&nl)));
            }
            // the entry's stem_m gives the same mean height after the engine's own scatter
            let engine = s.stem_m * 0.985 * if w == Parsnip { 0.86 } else { 0.92 };
            if (engine / mean(&hs) - 1.0).abs() >= 0.05 {
                off.push(format!("{w:?}: engine {engine}, form {}", mean(&hs)));
            }
        }
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn flowers_stay_in_the_measured_ranges() {
        for w in ALL {
            println!("-- {w:?}");
            let (mut size, mut n, mut up, mut some) = (vec![], vec![], vec![], 0);
            for q in 0..N {
                let f = flowers(w, at(q), 1, 0);
                if !f.is_empty() {
                    some += 1;
                    n.push(f.len() as f32);
                }
                size.extend(f.iter().map(|f| f.size_m));
                up.extend(f.iter().map(|f| f.up));
            }
            let share = some as f32 / N as f32;
            println!("flowering stems {share:.3}");
            assert!((share - w.plan().flowering_of_4 as f32 / 4.0).abs() < 0.03);
            match w {
                Parsnip => {
                    // two pedicels of 6 to 26 mm
                    inside("umbellet", &size, [0.012, 0.052]);
                    let (mut rays, mut len, mut wide) = (vec![], vec![], vec![]);
                    for q in 0..N {
                        for u in 0..umbels(at(q), 1) {
                            let m = umbel(at(q), 1, u);
                            rays.push(m.rays as f32);
                            len.push(m.ray_m);
                            if u == 0 {
                                wide.push(2.0 * (m.ray_m * 1.15f32.sin() + 0.015));
                            }
                        }
                    }
                    inside("rays", &rays, [12.0, 25.0]);
                    inside("ray", &len, [0.035, 0.12]);
                    inside("main umbel", &wide, [0.08, 0.30]);
                    assert!((mean(&wide) / HEMA80.head_m - 1.0).abs() < 0.12);
                }
                Hellebore => {
                    inside("flower", &size, [0.013, 0.034]);
                    inside("flowers on a stem", &n, [60.0, 400.0]);
                    let head: Vec<f32> = (0..N).map(|q| stem(w, at(q), 1, 0)).filter(|s| s.flowering).map(|s| s.head_m).collect();
                    inside("panicle", &head, [0.20, 0.60]);
                }
                Fireweed => {
                    inside("flower", &size, [0.019, 0.038]);
                    inside("flowers on a stem", &n, [15.0, 80.0]);
                    let head: Vec<f32> = (0..N).map(|q| stem(w, at(q), 1, 0)).filter(|s| s.flowering).map(|s| s.head_m).collect();
                    inside("raceme", &head, [0.076, 0.203]);
                }
                Bluebells => {
                    inside("bell", &size, [0.010, 0.018]);
                    assert!(up.iter().all(|&u| u < -0.5), "bells hang");
                    // Pelton: 14 x 10.7, 30 x 3.1, 32 x 4.1, 3 x 13.3 mature flowers: 5.3 per stem
                    inside("flowers on a stem", &n, [2.0, 13.3]);
                    let pelton = (14.0 * 10.7 + 30.0 * 3.1 + 32.0 * 4.1 + 3.0 * 13.3) / 79.0;
                    assert!((mean(&n) / pelton - 1.0f32).abs() < 0.05, "{} vs {pelton}", mean(&n));
                }
            }
        }
    }

    /// Cosgriff and others 2004, figure 1: 5.7 to 8.7 stems per 0.25 m^2 in dense patches.
    #[test]
    fn a_hellebore_patch_is_as_dense_as_measured() {
        let n = (0..N).map(|q| stems(Hellebore, at(q), 1)).sum::<u32>() as f32 / N as f32;
        let d = VECA2.density * n;
        println!("{d:.1} stems per m2, cover {:.2}", cover(Hellebore, VECA2.density));
        assert!(d > 22.8 && d < 34.8);
        assert!(cover(Hellebore, VECA2.density) > 0.7);
    }

    /// The entries put the mean cover of 2,137 aspen stands (Mueggler 1988) under aspen.
    #[test]
    fn entries_give_the_measured_aspen_cover() {
        for (w, c) in ALL.into_iter().zip([0.04 * 0.09, 0.01 * 0.17, 0.12 * 0.03, 0.13 * 0.08]) {
            let s = w.species();
            let have = cover(w, s.density * s.drift_share * s.habitat[Habitat::Aspen as usize]);
            println!("{w:?} under aspen: {have:.4}, measured {c:.4}");
            assert!((have / c - 1.0f32).abs() < 0.2, "{w:?} {have} vs {c}");
        }
    }

    /// Every stand in `Extra` holds the cover it names.
    #[test]
    fn stands_agree_with_the_form() {
        for w in ALL {
            for &(name, d, c) in w.extra().stands {
                let have = cover(w, d);
                println!("{w:?} {name}: {d} per m2 covers {have:.4}, table {c}");
                assert!((have / c - 1.0).abs() < 0.12, "{w:?} {name}: {have} vs {c}");
            }
        }
    }

    /// Bloom windows against 582 dated, placed Wasatch flowering records (table, "Bloom").
    #[test]
    fn bloom_follows_the_records() {
        for (w, p10, p50, p90) in [(Parsnip, 146.0, 167.0, 191.0), (Hellebore, 149.0, 164.0, 178.0), (Fireweed, 158.0, 175.0, 203.0), (Bluebells, 120.0, 147.0, 164.0)] {
            let b = w.species().bloom;
            assert!(b[0] < p10 && b[1] > p10 && b[1] < p50 && b[2] > p50 && b[2] < p90 && b[3] > p90 && b[3] - p90 < 13.0, "{w:?} {b:?}");
            // no flower without its plant
            let l = w.extra().leafy;
            assert!(l[1] <= b[0] + 4.0 && l[2] >= b[3] - 0.1, "{w:?} {b:?} {l:?}");
        }
    }

    #[test]
    fn leaves_outlast_the_flowers_and_turn() {
        for w in ALL {
            assert!(leaves_on(w, 201.0, 2600.0)[0] > 0.99 && leaves_on(w, 201.0, 2600.0)[1] < 0.02, "{w:?}");
            assert_eq!(leaves_on(w, 15.0, 2600.0)[0], 0.0);
            assert_eq!(leaves_on(w, 330.0, 2600.0)[0], 0.0);
            assert!(leaves_on(w, 235.0, 2900.0)[1] >= leaves_on(w, 235.0, 2300.0)[1]);
            // measured single leaves: G over R 1.2 to 1.6
            let g = leaf_colour(w, 0.0);
            assert!(g[1] / g[0] > 1.2 && g[1] / g[0] < 1.6);
        }
    }

    #[test]
    fn fireweed_shows_pods_flowers_and_buds_together() {
        let mut open_n = vec![];
        for q in 0..N {
            let f = flowers(Fireweed, at(q), 1, 0);
            if f.is_empty() {
                continue;
            }
            let s: Vec<Stage> = f.iter().map(|f| open(Fireweed, f, 0.5)).collect();
            assert!(s[0] == Stage::Past && s[s.len() - 1] == Stage::Bud);
            open_n.push(s.iter().filter(|&&x| x == Stage::Open).count() as f32);
        }
        inside("open at once", &open_n, [3.0, 14.0]);
        for w in ALL {
            for f in flowers(w, at(4), 1, 0) {
                assert_eq!(open(w, &f, -0.01), Stage::Bud);
                assert_eq!(open(w, &f, 1.01), Stage::Past);
            }
        }
    }

    #[test]
    fn same_address_same_plant() {
        for w in ALL {
            for q in 0..200 {
                assert_eq!(herb(w, at(q), 1), herb(w, at(q), 1));
                assert_eq!(leaf(w, at(q), 1, 0, 3), leaf(w, at(q), 1, 0, 3));
                assert_eq!(flowers(w, at(q), 1, 0), flowers(w, at(q), 1, 0));
            }
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(2), 1, 0));
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(1), 2, 0));
        }
    }
}
