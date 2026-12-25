//! Street trees of the Salt Lake Valley: honeylocust, Norway maple, green ash, London plane.
//! What the species entries cannot carry: rows along a street in runs of one species and one
//! age, sizes as the public inventory has them, compound leaves, pointed lobes, purple maples,
//! the patched bark of the plane, autumn by date.
//! Planted trees: draw them only where towns are drawn, never as wild trees.
//! Numbers and sources: docs/research/species/street-broadleaf.md. Lengths in metres. Which,
//! how many and which kind come from integer hashes and integer millimetres only.
#![allow(dead_code)]

#[path = "kind.rs"]
pub mod kind;
use kind::{LeafShape, Species};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Kind {
    Honeylocust,
    NorwayMaple,
    GreenAsh,
    LondonPlane,
}
pub const KINDS: [Kind; 4] = [Kind::Honeylocust, Kind::NorwayMaple, Kind::GreenAsh, Kind::LondonPlane];

const HONEYLOCUST: Species = Species {
    name: "honeylocust",
    symbol: "GLTR",
    height_m: (3.0, 12.2),
    crown_w_over_h: 0.894,
    crown_base: 0.28,
    crown_top_exp: 2.6,
    fork: 0.25,
    stems: (1, 1),
    stem_spread: 0.0,
    scaffolds: (3, 5),
    scaffold_deg: 45.0,
    child_deg: 45.0,
    children: 4,
    levels: 3,
    droop: 0.02,
    dbh_over_h: 0.036,
    crown_lai: 2.5,
    leaf: LeafShape::Leaflet,
    leaf_len: 0.15,
    leaf_refl: [0.060, 0.090, 0.020],
    leaf_trans: [0.103, 0.134, 0.015],
    leaf_under: [0.120, 0.160, 0.095],
    blade_m: 0.0255,
    blade_w: 0.41,
    blade_at: 0.5,
    bark: [0.110, 0.095, 0.075],
    furrow: 0.5,
};

/// Indexed by [`Kind`]. Height range: 10 to 90% of the inventory; crown width over height is
/// set so that the mean crown area is the inventory's.
pub const ENTRIES: [Species; 4] = [
    HONEYLOCUST,
    Species {
        name: "Norway maple",
        symbol: "ACPL",
        height_m: (3.0, 10.7),
        crown_w_over_h: 0.679,
        crown_top_exp: 2.2,
        scaffolds: (4, 6),
        scaffold_deg: 38.0,
        droop: 0.0,
        dbh_over_h: 0.031,
        crown_lai: 5.0,
        leaf: LeafShape::Lobed,
        leaf_len: 0.20,
        leaf_refl: [0.049, 0.078, 0.015],
        leaf_trans: [0.088, 0.116, 0.000],
        leaf_under: [0.130, 0.165, 0.095],
        blade_m: 0.14,
        blade_w: 1.0,
        blade_at: 0.42,
        bark: [0.179, 0.156, 0.111],
        furrow: 0.4,
        ..HONEYLOCUST
    },
    Species {
        name: "green ash",
        symbol: "FRPE",
        height_m: (2.4, 15.2),
        crown_w_over_h: 0.764,
        crown_top_exp: 2.0,
        scaffolds: (3, 5),
        scaffold_deg: 35.0,
        droop: 0.01,
        dbh_over_h: 0.037,
        crown_lai: 3.5,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.17,
        leaf_refl: [0.049, 0.078, 0.015],
        leaf_trans: [0.088, 0.116, 0.000],
        leaf_under: [0.110, 0.145, 0.080],
        blade_m: 0.11,
        blade_w: 0.34,
        blade_at: 0.42,
        bark: [0.179, 0.156, 0.111],
        furrow: 0.8,
        ..HONEYLOCUST
    },
    Species {
        name: "London plane",
        symbol: "PLHY3",
        height_m: (4.6, 10.7),
        crown_w_over_h: 0.782,
        crown_top_exp: 2.3,
        fork: 0.3,
        scaffold_deg: 42.0,
        dbh_over_h: 0.031,
        crown_lai: 4.0,
        leaf: LeafShape::Lobed,
        leaf_len: 0.24,
        leaf_refl: [0.025, 0.054, 0.009],
        leaf_trans: [0.059, 0.084, 0.002],
        leaf_under: [0.125, 0.150, 0.100],
        blade_m: 0.19,
        blade_w: 1.32,
        blade_at: 0.4,
        bark: [0.290, 0.258, 0.185],
        furrow: 0.1,
        ..HONEYLOCUST
    },
];

/// Shares per mille of all street trees (park strips and sidewalk cutouts), and of all public
/// trees of the valley towns. The rest are other species: pear, linden, zelkova, elm, conifers.
pub const STREET: [u32; 4] = [98, 40, 23, 29];
pub const PUBLIC: [u32; 4] = [60, 58, 13, 21];

/// Mean crown area of the inventory's sized trees (m2).
pub const CROWN_AREA: [f32; 4] = [40.7, 18.8, 41.8, 29.6];

/// 48 real trees of each kind at even steps through the inventory sorted by size: height (ft),
/// crown width (ft), trunk diameter (in). Judged by eye there, in steps of about 5 ft.
const SIZES: [[(u8, u8, u8); 48]; 4] = [
    [
        (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 5), (10, 5, 2), (10, 5, 2), (10, 5, 2), (10, 10, 4), (14, 10, 3), (15, 5, 2), (15, 8, 2),
        (15, 10, 3), (15, 10, 5), (15, 15, 6), (20, 10, 5), (20, 15, 5), (20, 20, 5), (20, 20, 8), (20, 25, 10), (23, 8, 5), (23, 8, 5), (23, 8, 10), (23, 23, 5),
        (23, 23, 10), (23, 23, 16), (25, 20, 3), (25, 20, 9), (25, 25, 9), (26, 8, 4), (30, 20, 8), (30, 23, 10), (30, 24, 6), (30, 30, 10), (30, 30, 16), (30, 30, 16),
        (30, 30, 16), (30, 30, 16), (30, 40, 10), (35, 30, 9), (35, 35, 12), (40, 30, 12), (40, 35, 16), (40, 40, 18), (45, 35, 13), (45, 40, 22), (50, 40, 40), (55, 40, 18),
    ],
    [
        (8, 8, 2), (8, 8, 2), (8, 8, 5), (10, 4, 2), (10, 5, 2), (10, 5, 2), (10, 5, 2), (10, 5, 3), (10, 5, 4), (12, 4, 2), (15, 5, 1), (15, 5, 2),
        (15, 5, 3), (15, 6, 4), (15, 10, 3), (15, 10, 3), (15, 10, 4), (15, 10, 5), (15, 15, 4), (16, 11, 5), (19, 5, 4), (19, 9, 7), (20, 10, 4), (20, 10, 6),
        (20, 15, 5), (20, 15, 8), (20, 20, 9), (21, 11, 8), (23, 8, 5), (23, 8, 5), (23, 8, 5), (23, 8, 10), (23, 23, 16), (24, 10, 8), (25, 10, 5), (25, 15, 7),
        (25, 20, 8), (25, 25, 7), (26, 15, 10), (30, 18, 6), (30, 23, 10), (30, 30, 10), (35, 20, 10), (35, 25, 14), (40, 25, 10), (40, 35, 10), (45, 30, 16), (50, 35, 21),
    ],
    [
        (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 2), (8, 8, 5), (8, 8, 5), (8, 8, 10), (10, 5, 2), (10, 5, 2), (13, 6, 3),
        (15, 5, 3), (15, 10, 3), (15, 10, 4), (15, 10, 4), (15, 10, 4), (15, 10, 6), (15, 15, 5), (20, 5, 3), (20, 10, 4), (20, 10, 4), (20, 10, 4), (20, 15, 3),
        (23, 8, 2), (23, 8, 5), (23, 8, 5), (23, 8, 5), (23, 8, 16), (25, 14, 9), (25, 30, 13), (27, 33, 11), (30, 23, 10), (30, 30, 16), (30, 30, 28), (32, 13, 10),
        (35, 24, 10), (38, 30, 9), (40, 35, 12), (40, 42, 10), (45, 35, 22), (45, 40, 26), (45, 55, 24), (50, 37, 17), (50, 45, 35), (55, 35, 21), (55, 55, 35), (60, 50, 41),
    ],
    [
        (8, 8, 2), (8, 8, 5), (10, 5, 2), (15, 5, 2), (15, 5, 3), (15, 10, 3), (15, 10, 3), (15, 10, 4), (15, 10, 4), (15, 10, 4), (20, 5, 3), (20, 10, 4),
        (20, 10, 4), (20, 10, 4), (20, 10, 5), (20, 15, 5), (20, 15, 6), (20, 15, 6), (23, 12, 8), (25, 15, 5), (25, 15, 6), (25, 15, 6), (25, 20, 7), (25, 20, 10),
        (25, 20, 11), (25, 20, 13), (25, 25, 12), (30, 15, 10), (30, 20, 9), (30, 23, 10), (30, 25, 11), (30, 30, 9), (30, 30, 13), (30, 30, 13), (30, 30, 16), (35, 20, 9),
        (35, 20, 11), (35, 20, 12), (35, 20, 12), (35, 20, 14), (35, 25, 10), (35, 30, 10), (35, 30, 12), (35, 30, 13), (35, 30, 13), (35, 30, 16), (40, 30, 13), (40, 35, 15),
    ],
];

/// Uniform integers of one address.
struct Hash(u64);

impl Hash {
    fn new(id: [u32; 4], seed: u32, stream: u32) -> Self {
        let mut h = Hash((seed as u64) << 32 | stream as u64);
        for w in id {
            h.0 = h.0.rotate_left(23) ^ w as u64;
            h.0 = h.bits();
        }
        h
    }
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u32) -> u32 {
        ((self.bits() >> 32) * n as u64 >> 32) as u32
    }
    fn range(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * (self.bits() >> 40) as f32 / (1u32 << 24) as f32
    }
}

// ---- The row along a street ----

/// A new run of one species starts at a slot with this chance per mille: neighbours are then
/// of one species in 85% of cases, as counted (1 - .161 * (1 - .066); .066 is the chance that
/// two runs have the same species).
const NEW_RUN: u32 = 161;

/// Gap to the next tree of the row (mm) at these shares (per 10,000). From the counted
/// distances to the nearest tree, which is the smaller of two gaps: share = 1 - sqrt(1 - p).
/// The ends (2.5 and 40 m) are estimates.
const GAP_MM: [(u32, u32); 9] =
    [(0, 2500), (253, 4200), (513, 5100), (1340, 6500), (2929, 8300), (5000, 9900), (6838, 13600), (7764, 17800), (10000, 40000)];

/// One place of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub index: u32,
    /// Distance from the start of the row (mm).
    pub at_mm: u32,
    /// First slot of its run.
    pub run: u32,
    /// None: another street species (pear, linden, zelkova, ...).
    pub kind: Option<Kind>,
}

fn gap_mm(row: [u32; 4], seed: u32, i: u32) -> u32 {
    let x = Hash::new(row, seed, 0x1000_0000 | i).below(10_000);
    let k = GAP_MM.iter().rposition(|g| g.0 <= x).unwrap();
    let ((a, lo), (b, hi)) = (GAP_MM[k], GAP_MM[k + 1]);
    lo + (hi - lo) * (x - a) / (b - a)
}

/// The kind a number under 1,000 stands for.
fn pick(mix: &[u32; 4], mut x: u32) -> Option<Kind> {
    for (k, &w) in KINDS.into_iter().zip(mix) {
        if x < w {
            return Some(k);
        }
        x -= w;
    }
    None
}

/// The street trees on one side of a block. `row` is the address of that side, `len_mm` its
/// length. `mix`: [`STREET`] or [`PUBLIC`].
pub fn row(row: [u32; 4], seed: u32, len_mm: u32, mix: &[u32; 4]) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut at = gap_mm(row, seed, 0) / 2;
    let (mut run, mut kind) = (0, None);
    let mut i = 0;
    while at < len_mm {
        if i == 0 || Hash::new(row, seed, 0x2000_0000 | i).below(1000) < NEW_RUN {
            run = i;
            kind = pick(mix, Hash::new(row, seed, 0x3000_0000 | i).below(1000));
        }
        out.push(Slot { index: i, at_mm: at, run, kind });
        i += 1;
        at += gap_mm(row, seed, i);
    }
    out
}

// ---- One tree ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub kind: Kind,
    pub h: f32,
    pub crown_w: f32,
    pub dbh: f32,
    /// Height of the lowest leaves: street trees are pruned up over sidewalk and street.
    pub crown_base: f32,
    /// Norway maple with purple leaves all summer ('Crimson King' and others).
    pub purple: bool,
    /// Days the tree turns before or after its kind.
    pub shift: f32,
    outline: [(f32, f32); 3],
}

/// Purple trees among Norway maples, per mille. Estimate.
pub const PURPLE: u32 = 100;

/// Tree `index` of a row. Trees of one run were planted together: 84% have the size of the
/// run, the others are up to a third of the size table away.
pub fn tree(row: [u32; 4], seed: u32, slot: &Slot, kind: Kind) -> Tree {
    let base = Hash::new(row, seed, 0x4000_0000 | slot.run).below(48) as i32;
    let mut g = Hash::new(row, seed, 0x5000_0000 | slot.index);
    let mut r = base;
    if g.below(1000) >= 840 {
        r += g.below(33) as i32 - 16;
        // Mirrored at the ends, so that all rows of the table stay equally likely.
        r = if r < 0 { -1 - r } else if r > 47 { 95 - r } else { r };
    }
    let purple_run = Hash::new(row, seed, 0x6000_0000 | slot.run).below(1000) < PURPLE;
    let (h, w, d) = SIZES[kind as usize][r as usize];
    // The inventory's steps are about 5 ft: spread them.
    let h = 0.3048 * (h as f32 + g.range((-1.25, 1.25)));
    let crown_w = 0.3048 * (w as f32 + g.range((-1.25, 1.25)));
    let dbh = 0.0254 * d as f32 * g.range((0.85, 1.15));
    let outline = [0.14, 0.12, 0.08].map(|a| (g.range((0.0, a)), g.range((0.0, TAU))));
    Tree {
        kind,
        h,
        crown_w,
        dbh,
        crown_base: (0.3 * h).min(2.1 + 0.05 * h),
        purple: kind == Kind::NorwayMaple && purple_run,
        shift: g.range((-7.0, 7.0)),
        outline,
    }
}

impl Tree {
    /// Crown reach toward azimuth `az`, of area pi (w / 2)^2 whatever the unevenness.
    pub fn reach(&self, az: f32) -> f32 {
        let (mut r, mut area) = (1.0, 1.0);
        for (k, (a, ph)) in [2.0, 3.0, 5.0].into_iter().zip(self.outline) {
            r += a * (k * az + ph).cos();
            area += 0.5 * a * a;
        }
        0.5 * self.crown_w * r / f32::sqrt(area)
    }
    pub fn crown_area(&self) -> f32 {
        0.25 * PI * self.crown_w * self.crown_w
    }
    /// Leaf reflectance at a day of the year.
    pub fn leaf_colour(&self, doy: f32) -> [f32; 3] {
        colour(self.kind, self.purple, doy - self.shift)
    }
    /// Share of its leaves the tree still holds.
    pub fn leaves_held(&self, doy: f32) -> f32 {
        held(self.kind, doy - self.shift)
    }
}

// ---- Leaves ----

/// One blade in its leaf's plane: x from the shoot out along the leaf stalk, y to its left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    pub foot: [f32; 2],
    pub angle: f32,
    pub len: f32,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    /// Azimuth about the shoot (rad).
    pub az: f32,
    pub blades: Vec<Blade>,
}

impl Leaf {
    pub fn length(&self) -> f32 {
        self.blades.iter().map(|b| b.foot[0] + b.len * b.angle.cos()).fold(0.0, f32::max)
    }
}

/// Leaf `k` of a shoot. Honeylocust: 14 to 32 small leaflets, no end leaflet. Ash: 5, 7 or 9.
/// Maple and plane: one lobed blade ([`half_outline`]). Maple and ash stand in opposite pairs,
/// each across the last; honeylocust and plane one by one.
pub fn leaf(kind: Kind, shoot: [u32; 4], seed: u32, k: u32) -> Leaf {
    let mut g = Hash::new(shoot, seed, 0x7000_0000 | k);
    let opposite = PI * (k % 2) as f32 + 0.5 * PI * (k / 2 % 2) as f32;
    let e = &ENTRIES[kind as usize];
    let (az, blades) = match kind {
        Kind::NorwayMaple | Kind::LondonPlane => {
            let len = e.blade_m * g.range((0.75, 1.25));
            let stalk = len * if kind == Kind::NorwayMaple { g.range((0.7, 1.1)) } else { g.range((0.25, 0.4)) };
            let az = if kind == Kind::NorwayMaple { opposite } else { PI * (k % 2) as f32 };
            (az, vec![Blade { foot: [stalk, 0.0], angle: 0.0, len, width: len * e.blade_w * g.range((0.92, 1.08)) }])
        }
        Kind::Honeylocust => {
            let pairs = 7 + g.below(10);
            let whole = g.range((0.105, 0.195));
            let bare = 0.15 * whole;
            let step = (whole - bare) / pairs as f32;
            let mut v = Vec::new();
            for p in 0..pairs {
                for side in [1.0f32, -1.0] {
                    let len = g.range((0.018, 0.033));
                    let angle = side * g.range((60.0f32, 80.0)).to_radians();
                    v.push(Blade { foot: [bare + step * (p as f32 + 0.5), 0.0], angle, len, width: len * g.range((0.36, 0.46)) });
                }
            }
            (TAU * 0.4 * k as f32 % TAU, v)
        }
        Kind::GreenAsh => {
            let pairs = [2, 3, 3, 3, 3, 4, 4, 4][g.below(8) as usize];
            let end = g.range((0.09, 0.135));
            let whole = g.range((0.21, 0.30));
            let tip = whole - end;
            let bare = 0.35 * tip;
            let mut v = vec![Blade { foot: [tip, 0.0], angle: 0.0, len: end, width: end * g.range((0.29, 0.39)) }];
            for p in 0..pairs {
                let x = tip - (tip - bare) * p as f32 / pairs as f32 - 0.01;
                for side in [1.0f32, -1.0] {
                    let len = (end * g.range((0.85, 1.0))).max(0.076);
                    v.push(Blade { foot: [x, 0.0], angle: side * g.range((45.0f32, 65.0)).to_radians(), len, width: len * g.range((0.29, 0.39)) });
                }
            }
            (opposite, v)
        }
    };
    Leaf { az, blades }
}

/// Right half of a lobed blade, from the stalk (0, 0) to the tip (0, 1), in blade lengths: five
/// pointed lobes. The engine's `Lobed` mask is Gambel oak's round one. Shape: estimate.
pub fn half_outline(kind: Kind) -> &'static [[f32; 2]] {
    match kind {
        Kind::NorwayMaple => &[[0.0, 0.0], [0.12, -0.04], [0.36, 0.02], [0.28, 0.17], [0.40, 0.27], [0.50, 0.45], [0.36, 0.46], [0.18, 0.50], [0.23, 0.70], [0.12, 0.77], [0.0, 1.0]],
        Kind::LondonPlane => &[[0.0, 0.0], [0.18, -0.05], [0.50, 0.03], [0.42, 0.20], [0.55, 0.35], [0.66, 0.55], [0.46, 0.54], [0.24, 0.52], [0.28, 0.70], [0.14, 0.80], [0.0, 1.0]],
        _ => &[],
    }
}

// ---- Colour through the year ----

/// Middle day of turning, and days from there until the last leaf falls. Estimates.
pub const TURN: [(f32, f32); 4] = [(291.0, 22.0), (303.0, 25.0), (283.0, 18.0), (309.0, 40.0)];
const TURN_DAYS: f32 = 9.0;
/// First and last day of leafing out. Estimates; honeylocust is late.
const FLUSH: [(f32, f32); 4] = [(125.0, 150.0), (108.0, 130.0), (120.0, 143.0), (115.0, 140.0)];
/// Copper Norway maple leaf ('Schwedleri', measured), less .02 of gloss.
pub const PURPLE_LEAF: [f32; 3] = [0.008, 0.004, 0.015];
const AUTUMN: [[f32; 3]; 4] = [[0.490, 0.307, 0.0]; 4];
const AUTUMN_PLANE: [f32; 3] = [0.275, 0.181, 0.080];

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn colour(kind: Kind, purple: bool, doy: f32) -> [f32; 3] {
    let k = kind as usize;
    let green = if purple { PURPLE_LEAF } else { ENTRIES[k].leaf_refl };
    let autumn = if kind == Kind::LondonPlane { AUTUMN_PLANE } else { AUTUMN[k] };
    lerp3(green, autumn, ramp(TURN[k].0 - TURN_DAYS, TURN[k].0 + TURN_DAYS, doy))
}

fn held(kind: Kind, doy: f32) -> f32 {
    let (k, (turn, fall)) = (kind as usize, TURN[kind as usize]);
    ramp(FLUSH[k].0, FLUSH[k].1, doy) * (1.0 - ramp(turn, turn + fall, doy))
}

/// Far view: mean leaf reflectance of a kind and the mean share of leaves held.
pub fn mean_leaf(kind: Kind, doy: f32) -> ([f32; 3], f32) {
    const N: usize = 16;
    let p = if kind == Kind::NorwayMaple { PURPLE as f32 / 1000.0 } else { 0.0 };
    let (mut c, mut h) = ([0.0; 3], 0.0);
    for i in 0..N {
        let d = doy + 7.0 - 14.0 * (i as f32 + 0.5) / N as f32;
        let one = lerp3(colour(kind, false, d), colour(kind, true, d), p);
        c = [0, 1, 2].map(|j| c[j] + one[j] / N as f32);
        h += held(kind, d) / N as f32;
    }
    (c, h)
}

// ---- Bark of the plane ----

/// Old plates, and the patches they leave: cream, silver, olive. Estimates from the text.
pub const PLATE: [f32; 3] = [0.200, 0.165, 0.115];
pub const PATCH: [[f32; 3]; 3] = [[0.480, 0.440, 0.310], [0.390, 0.390, 0.330], [0.330, 0.310, 0.170]];
/// Fresh patches, per mille of the bark.
pub const FRESH: u32 = 450;

/// Colour of one bark plate (a few centimetres across), by its integer address on the trunk.
pub fn plane_bark(plate: [u32; 4], seed: u32) -> [f32; 3] {
    let mut g = Hash::new(plate, seed, 0x0800_0000);
    if g.below(1000) < FRESH { PATCH[g.below(3) as usize] } else { PLATE }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 4000;
    fn id(i: u32) -> [u32; 4] {
        [i, i ^ 0x5a5a, 11, 0]
    }
    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0u32), |(s, n), x| (s + x as f64, n + 1));
        (s / n as f64) as f32
    }
    fn near(a: f32, b: f32, rel: f32) {
        assert!((a - b).abs() <= rel * b.abs(), "{a} is not within {rel} of {b}");
    }
    fn at(v: &mut [f32], p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(p * v.len() as f32) as usize]
    }
    /// One tree from each of many rows.
    fn trees(kind: Kind, n: u32) -> Vec<Tree> {
        (0..n).map(|i| tree(id(i), 1, &Slot { index: 3, at_mm: 0, run: 1, kind: Some(kind) }, kind)).collect()
    }

    #[test]
    fn same_address_same_street() {
        for i in 0..1000 {
            let r = row(id(i), 3, 200_000, &STREET);
            assert_eq!(r, row(id(i), 3, 200_000, &STREET));
            // A longer row keeps the trees of the shorter one.
            assert_eq!(r[..], row(id(i), 3, 300_000, &STREET)[..r.len()]);
            for k in KINDS {
                assert_eq!(tree(id(i), 3, &r[0], k), tree(id(i), 3, &r[0], k));
                assert_eq!(leaf(k, id(i), 3, 5), leaf(k, id(i), 3, 5));
            }
        }
        assert_ne!(row(id(1), 3, 200_000, &STREET), row(id(2), 3, 200_000, &STREET));
        assert_ne!(row(id(1), 3, 200_000, &STREET), row(id(1), 4, 200_000, &STREET));
    }

    #[test]
    fn shares_of_the_inventory() {
        for (mix, want) in [(&STREET, [9.8, 4.0, 2.3, 2.9]), (&PUBLIC, [6.0, 5.8, 1.3, 2.1])] {
            let (mut n, mut all) = ([0u32; 4], 0u32);
            for i in 0..60_000 {
                for s in row(id(i), 1, 150_000, mix) {
                    all += 1;
                    if let Some(k) = s.kind {
                        n[k as usize] += 1;
                    }
                }
            }
            for k in 0..4 {
                near(100.0 * n[k] as f32 / all as f32, want[k], 0.06);
            }
        }
    }

    #[test]
    fn spacing_and_runs_as_counted() {
        let (mut nearest, mut runs, mut pairs, mut mine, mut same) = (Vec::new(), 0u32, 0u32, 0u32, 0u32);
        for i in 0..N {
            let r = row(id(i), 1, 400_000, &STREET);
            for w in r.windows(3) {
                let (a, b) = (w[1].at_mm - w[0].at_mm, w[2].at_mm - w[1].at_mm);
                nearest.push(a.min(b) as f32 / 1000.0);
                let n = if a < b { &w[0] } else { &w[2] };
                pairs += 1;
                runs += (n.run == w[1].run) as u32;
                if let Some(k) = w[1].kind {
                    mine += 1;
                    same += (n.kind == Some(k)) as u32;
                }
            }
        }
        // Counted: 4.2 / 5.1 / 6.5 / 8.3 / 9.9 / 13.6 / 17.8 m.
        for (p, m) in [(0.05, 4.2), (0.1, 5.1), (0.25, 6.5), (0.5, 8.3), (0.75, 9.9), (0.9, 13.6), (0.95, 17.8)] {
            near(at(&mut nearest, p), m, 0.04);
        }
        // 85% have a neighbour of the same species: in one run, or in two runs of one species.
        let r = runs as f32 / pairs as f32;
        near(r + (1.0 - r) * 0.066, 0.85, 0.02);
        near(same as f32 / mine as f32, 0.85, 0.04);
    }

    #[test]
    fn sizes_of_the_inventory() {
        // Height at 10 / 50 / 90% (m), from the table.
        let want = [[3.0, 7.0, 12.2], [3.0, 6.1, 10.7], [2.4, 6.1, 15.2], [4.6, 7.6, 10.7]];
        for k in KINDS {
            let t = trees(k, 20_000);
            let mut h: Vec<f32> = t.iter().map(|t| t.h).collect();
            for (p, m) in [0.1, 0.5, 0.9].into_iter().zip(want[k as usize]) {
                // Half a step of the inventory (5 ft).
                let got = at(&mut h, p);
                assert!((got - m).abs() < 0.77, "{k:?} {p}: {got} for {m}");
            }
            for t in &t {
                assert!(t.h > 2.0 && t.h < 18.7 && t.crown_w > 0.8 && t.crown_w < 17.2 && t.dbh > 0.02);
                assert!(t.crown_base < 0.31 * t.h && (t.h < 8.5 || t.crown_base > 2.1));
            }
        }
    }

    #[test]
    fn far_crowns_match_near_crowns() {
        for k in KINDS {
            let near_area = mean(trees(k, 40_000).iter().map(|t| t.crown_area()));
            near(near_area, CROWN_AREA[k as usize], 0.06);
            near(ENTRIES[k as usize].mean_crown_area(), CROWN_AREA[k as usize], 0.01);
            for t in trees(k, 200) {
                let a = mean((0..64).map(|j| PI * t.reach(j as f32 * TAU / 64.0).powi(2)));
                near(a, t.crown_area(), 0.005);
            }
        }
    }

    #[test]
    fn rows_are_of_one_age() {
        // Counted on streets: neighbours of one species have the same height in 76%, and the
        // correlation of their heights is 0.92.
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for i in 0..20_000 {
            let s = |index| Slot { index, at_mm: 0, run: 0, kind: Some(Kind::Honeylocust) };
            a.push(tree(id(i), 1, &s(0), Kind::Honeylocust).h);
            b.push(tree(id(i), 1, &s(1), Kind::Honeylocust).h);
        }
        let same = a.iter().zip(&b).filter(|(a, b)| (*a - *b).abs() < 0.77).count() as f32 / a.len() as f32;
        near(same, 0.76, 0.08);
        let (ma, mb) = (mean(a.iter().copied()), mean(b.iter().copied()));
        let cov = mean(a.iter().zip(&b).map(|(a, b)| (a - ma) * (b - mb)));
        let var = |v: &[f32], m: f32| mean(v.iter().map(|x| (x - m).powi(2)));
        near(cov / (var(&a, ma) * var(&b, mb)).sqrt(), 0.92, 0.04);
    }

    #[test]
    fn leaves_of_the_table() {
        for k in KINDS {
            let e = &ENTRIES[k as usize];
            let (mut len, mut wid) = (Vec::new(), Vec::new());
            for i in 0..N {
                let l = leaf(k, id(i), 1, i % 8);
                let n = l.blades.len();
                for b in &l.blades {
                    len.push(b.len);
                    wid.push(b.width);
                }
                match k {
                    // 14 to 32 leaflets of 1.3 to 3.8 by .5 to 1.6 cm, leaf 10 to 20 cm.
                    Kind::Honeylocust => {
                        assert!((14..=32).contains(&n) && n % 2 == 0);
                        assert!((0.10..=0.205).contains(&l.length()), "{}", l.length());
                        assert!(l.blades.iter().all(|b| (0.013..=0.038).contains(&b.len) && (0.005..=0.016).contains(&b.width)));
                    }
                    // 5 to 9 leaflets of 7.5 to 15 by 2.5 to 5 cm at most, leaf 20 to 30 cm.
                    Kind::GreenAsh => {
                        assert!([5, 7, 9].contains(&n));
                        assert!((0.20..=0.305).contains(&l.length()), "{}", l.length());
                        assert!(l.blades.iter().all(|b| (0.075..=0.15).contains(&b.len) && (0.021..=0.053).contains(&b.width)));
                    }
                    // One blade: 10 to 18 cm for the maple.
                    Kind::NorwayMaple => assert!(n == 1 && (0.10..=0.18).contains(&l.blades[0].len)),
                    Kind::LondonPlane => assert!(n == 1 && (0.14..=0.25).contains(&l.blades[0].len)),
                }
            }
            let (l, w) = (mean(len.into_iter()), mean(wid.into_iter()));
            near(l, e.blade_m, 0.05);
            near(w / l, e.blade_w, 0.05);
        }
        for k in [Kind::NorwayMaple, Kind::GreenAsh] {
            near(leaf(k, id(1), 1, 1).az - leaf(k, id(1), 1, 0).az, PI, 1e-5);
            near(leaf(k, id(1), 1, 2).az - leaf(k, id(1), 1, 0).az, 0.5 * PI, 1e-5);
        }
    }

    #[test]
    fn outlines_have_five_points() {
        for k in [Kind::NorwayMaple, Kind::LondonPlane] {
            let o = half_outline(k);
            // Widest points of the two sides over the length.
            let w = 2.0 * o.iter().map(|p| p[0]).fold(0.0, f32::max);
            near(w, ENTRIES[k as usize].blade_w, 0.01);
            // Lobe tips: points farther from the middle of the blade than both neighbours.
            let d: Vec<f32> = o.iter().map(|p| p[0].hypot(p[1] - 0.35)).collect();
            let side = (2..o.len() - 1).filter(|&i| d[i] > d[i - 1] && d[i] > d[i + 1] && d[i] > 0.4).count();
            assert_eq!(2 * side + 1, 5, "{k:?} {d:?}");
        }
    }

    #[test]
    fn far_colour_matches_near_colour() {
        for k in KINDS {
            // Runs share the purple flag, so many rows are needed.
            let t = trees(k, 60_000);
            for doy in [130.0, 200.0, 285.0, 300.0, 310.0] {
                let (far, held) = mean_leaf(k, doy);
                for j in 0..3 {
                    let n = mean(t.iter().map(|t| t.leaf_colour(doy)[j]));
                    assert!((n - far[j]).abs() <= 0.03 * far[j].max(0.02), "{k:?} {doy}: {n} for {}", far[j]);
                }
                let n = mean(t.iter().map(|t| t.leaves_held(doy)));
                assert!((n - held).abs() < 0.01, "{k:?} {doy}: {n} for {held}");
            }
            let bare = mean_leaf(k, 20.0).1;
            assert!(bare == 0.0 && mean_leaf(k, 200.0).1 > 0.999);
        }
        // Ash turns before the maple.
        assert!(TURN[Kind::GreenAsh as usize].0 < TURN[Kind::NorwayMaple as usize].0);
        near(trees(Kind::NorwayMaple, 60_000).iter().filter(|t| t.purple).count() as f32 / 60_000.0, 0.1, 0.05);
    }

    #[test]
    fn plane_bark_keeps_its_mean() {
        let e = ENTRIES[Kind::LondonPlane as usize].bark;
        for j in 0..3 {
            near(mean((0..100_000).map(|i| plane_bark(id(i), 1)[j])), e[j], 0.02);
        }
    }
}
