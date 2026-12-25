//! Rocky Mountain Douglas-fir (*Pseudotsuga menziesii* var. *glauca*, PSMEG) of the Wasatch: the
//! tree behind a map address, by age class and site, and its boughs. Table, sources and what is
//! only an estimate: docs/research/species/douglas-fir.md. The numbers below repeat that table.
//!
//! Pure function of (address, seed). Everything discrete (age class, height in cm, stem in mm,
//! crown base, top, fork, crook, number and place of boughs, which are missing) is integer
//! arithmetic on an integer hash; floats only carry positions, lengths and angles.
//! Only `std`, so it tests alone: `rustc --edition 2024 -O --test douglas_fir.rs`.

use std::f32::consts::{PI, TAU};

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

// ---------------------------------------------------------------- constants for the species entry

/// Outline z^a (1 - z)^b of the crown (Ferrarese et al. 2015, terrestrial lidar).
pub const PROFILE: (f32, f32) = (0.2405, 0.558);
/// The same for the flattened crown of an old tree (estimate).
pub const PROFILE_FLAT: (f32, f32) = (0.2405, 0.32);
/// Crown radius gained per metre below the tip, pointed and flattened (estimates; the first is
/// near.rs `TIP_SLOPE`).
pub const TIP_SLOPE: (f32, f32) = (0.4, 1.3);
/// Bough angle above the horizontal at the stem (degrees) at the crown's top and base, and its
/// standard deviation.
pub const ANGLE_TOP: f32 = 42.0;
pub const ANGLE_BASE: f32 = 2.0;
pub const ANGLE_SD: f32 = 13.0;
/// Share of boughs missing at the crown's base and top, in patches (mean 0.26).
pub const MISSING: (f32, f32) = (0.46, 0.06);
/// Boughs of a whorl, and lesser ones between two whorls.
pub const PER_WHORL: (u32, u32) = (4, 6);
pub const BETWEEN: u32 = 4;
/// Needle length (m).
pub const NEEDLE_M: f32 = 0.022;
/// Bark of trees with furrows and of smooth young stems, linear Rec.709.
pub const BARK: [f32; 3] = [0.118, 0.100, 0.084];
pub const BARK_YOUNG: [f32; 3] = [0.170, 0.160, 0.140];
/// One needle, linear Rec.709 (spruce and fir needles stand in: no spectrum of this species).
pub const NEEDLE_R: [f32; 3] = [0.067, 0.090, 0.035];
pub const NEEDLE_T: [f32; 3] = [0.020, 0.028, 0.001];
/// A whole stand from above, measured (`canopy_douglas_fir`). Far views show this.
pub const CANOPY_R: [f32; 3] = [0.031, 0.030, 0.018];
/// Of what the camera sees of a crown: share that is wood and dead twigs, and the light left
/// after shadow. With `TWIG_SEEN` fitted to
/// the three channels of `CANOPY_R`: estimates that make near and far agree, not measurements.
pub const WOOD_SEEN: f32 = 0.408;
pub const LIT: f32 = 0.417;
/// Share of twigs in that wood, the rest is bark.
pub const TWIG_SEEN: f32 = 0.20;
pub const TWIG: [f32; 3] = [0.17, 0.115, 0.065];

/// The engine's record. Differs from what near.rs and shoots.rs hold today in `angle_top`,
/// `angle_base`, `missing`, `sag`, `lift`, `needle_refl`, `needle_trans`, `needle_m`, `cone_m`.
pub const KIND: ConiferKind = ConiferKind {
    name: "Douglas fir",
    symbol: "PSMEG",
    height_m: (9.1, 15.2, 24.1),
    belt_m: (1_525.0, 2_200.0, 2_620.0, 3_050.0),
    width: (0.432, 0.59),
    profile: PROFILE,
    tip_slope: TIP_SLOPE.0,
    base: [0.42, 0.20, 0.08, 0.03],
    whorl_m: 0.45,
    per_whorl: PER_WHORL,
    angle_top: ANGLE_TOP,
    angle_base: ANGLE_BASE,
    missing: MISSING,
    stubs: 0.6,
    dbh_over_h: 0.018,
    stems: (1, 1),
    sag: 0.45,
    lift: 0.55,
    spacing: 0.052,
    hang: 0.35,
    live_m: 2.0,
    needle_m: NEEDLE_M,
    needle_w_m: 0.0012,
    needles_per_m: 1_500.0,
    needle_deg: 60.0,
    comb: 0.10,
    round: 0.0,
    needle_refl: NEEDLE_R,
    needle_under: [0.080, 0.106, 0.060],
    needle_trans: NEEDLE_T,
    bark: BARK,
    bark_inner: [0.30, 0.17, 0.09],
    twig: TWIG,
    cone: [0.20, 0.115, 0.06],
    furrow_m: 0.012,
    cone_m: 0.055,
    cone_up: 0.0,
};

// ---------------------------------------------------------------- integers

/// pcg4d (Jarzynski and Olano 2020).
fn pcg4d(mut v: [u32; 4]) -> [u32; 4] {
    for x in &mut v {
        *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    }
    for round in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        if round == 0 {
            for x in &mut v {
                *x ^= *x >> 16;
            }
        }
    }
    v
}

/// Hash of stream `k` of the tree at `id`.
fn draw(id: [u32; 3], seed: u32, k: u32) -> [u32; 4] {
    pcg4d([id[0], id[1], id[2] ^ k.wrapping_mul(0x9e37_79b9), seed ^ 0x5053_4d47])
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// True for `pm` of 1,000 hashes.
fn chance(h: u32, pm: u32) -> bool {
    ((h as u64 * 1000) >> 32) < pm as u64
}

/// Shares of the seven values of a quantile table, in 1/65,536: 5% (as the least), 10, 25, 50, 75,
/// 90, 95% (as the most).
const P: [i64; 7] = [0, 6_554, 16_384, 32_768, 49_152, 58_982, 65_536];

/// Draw from a quantile table.
fn quantile(h: u32, x: &[i64; 7]) -> i64 {
    let u = (h >> 16) as i64;
    let k = (1..6).find(|&k| u < P[k]).unwrap_or(6);
    x[k - 1] + (x[k] - x[k - 1]) * (u - P[k - 1]) / (P[k] - P[k - 1])
}

// ---------------------------------------------------------------- the tree

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// Closed or half-open forest (basal area over 9 m2/ha).
    Stand,
    /// Lone trees and open slopes.
    Open,
    /// Ledges and cliffs, 45 degrees and steeper.
    Ledge,
}

/// Age class by stem diameter (cm): under 12.7, to 25, to 40, to 60, over 60 (median age at breast
/// height about 35, 65, 90, 120, over 200 years).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Sapling = 0,
    Pole = 1,
    Mature = 2,
    Large = 3,
    Old = 4,
}
pub const STAGES: [Stage; 5] = [Stage::Sapling, Stage::Pole, Stage::Mature, Stage::Large, Stage::Old];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Top {
    Pointed,
    /// The leader has stopped; the upper boughs caught up.
    Flat,
    /// The last part of the stem stands bare and grey.
    Dead,
    /// The stem has snapped off at `top_cm`.
    Broken,
}

/// Stems of each class of 1,000 (FIA, 12 Wasatch counties).
const STAGE_PM: [u32; 5] = [472, 265, 166, 80, 17];
/// Stem diameter at breast height (mm) in each class.
const DBH_MM: [[i64; 7]; 5] = [
    [28, 33, 43, 71, 91, 109, 117],
    [132, 137, 152, 185, 216, 236, 241],
    [259, 266, 290, 320, 358, 384, 389],
    [406, 411, 432, 470, 521, 559, 582],
    [605, 610, 635, 688, 787, 917, 983],
];
/// Median height (cm) at a diameter (mm): the fit in the table, under 10 cm the class medians.
const HEIGHT_CM: [(i64, i64); 12] = [(25, 250), (50, 385), (80, 570), (120, 834), (180, 1182), (250, 1502), (320, 1752), (400, 1977), (500, 2190), (600, 2350), (750, 2520), (1000, 2685)];
/// Spread of height at a diameter (residual SD 0.237 of ln h), of 1,000.
const HEIGHT_PM: [i64; 7] = [677, 738, 852, 1000, 1173, 1355, 1477];
/// Height of open-grown trees over that of stand trees of the same stem, of 1,000.
const OPEN_HEIGHT_PM: i64 = 790;
/// Height (cm) of trees over 4 m on ground of 45 degrees and more above 2,300 m on Mount Olympus.
const LEDGE_CM: [i64; 7] = [430, 450, 540, 740, 1060, 1460, 1730];
/// Height over diameter of open-grown trees, m per m.
const OPEN_SLENDER: [i64; 7] = [28, 30, 37, 44, 50, 62, 66];
/// Uncompacted live crown ratio, of 1,000: per class in stands, and open-grown.
const CROWN_PM: [[i64; 7]; 5] = [
    [780, 800, 900, 960, 980, 990, 990],
    [410, 500, 650, 800, 900, 950, 980],
    [450, 500, 650, 800, 900, 950, 980],
    [500, 510, 690, 850, 940, 950, 980],
    [650, 720, 850, 900, 950, 980, 990],
];
const OPEN_CROWN_PM: [i64; 7] = [796, 850, 900, 950, 977, 990, 990];
/// Compacted over uncompacted crown ratio, of 1,000: what holes and one-sided boughs leave.
const FILL_PM: [[i64; 7]; 5] = [
    [390, 467, 599, 737, 845, 909, 933],
    [390, 467, 599, 737, 845, 909, 933],
    [471, 526, 632, 750, 842, 892, 928],
    [544, 600, 706, 800, 875, 939, 947],
    [628, 644, 691, 833, 882, 903, 921],
];
/// Broken, dead, forked and crooked live stems of 1,000 per class (FIA; forks and crooks are
/// recorded only where they spoil a tenth of the timber, so these are lower bounds).
const BROKEN_PM: [u32; 5] = [10, 26, 13, 12, 10];
const DEAD_TOP_PM: [u32; 5] = [0, 18, 34, 16, 41];
const FORK_PM: [u32; 5] = [10, 12, 156, 185, 286];
const CROOK_PM: [u32; 5] = [20, 31, 258, 276, 265];
/// Flattened crowns of 1,000 (estimate), and all five on ledges (estimate).
const FLAT_PM: [u32; 5] = [0, 0, 20, 150, 500];
const LEDGE_PM: [u32; 5] = [80, 120, 250, 700, 300];
/// Height a broken live tree keeps, of 1,000.
const KEPT_PM: [i64; 7] = [400, 450, 580, 720, 830, 910, 940];

/// Crown radius (m) = exp(R0) d^R1 h^R2 e^(RS z), d in cm, h in m: fitted to 2,682 trees through
/// the FVS Utah equation.
const R0: f32 = -1.055_41;
const R1: f32 = 0.631_2;
const R2: f32 = -0.100_1;
const RS: f32 = 0.074_7;
/// Radius of ledge crowns over that (lidar of Olympus against the equation).
const LEDGE_RADIUS: f32 = 0.80;

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub id: [u32; 3],
    pub seed: u32,
    pub site: Site,
    pub stage: Stage,
    /// Height the unbroken stem has.
    pub h_cm: i64,
    pub dbh_mm: i64,
    /// Lowest live bough.
    pub base_cm: i64,
    /// Where the stem ends (less than `h_cm` if broken), and where the living crown does.
    pub top_cm: i64,
    pub live_top_cm: i64,
    pub top: Top,
    /// Height at which the stem forks, 0 if it does not.
    pub fork_cm: i64,
    pub crooked: bool,
    /// Share of the crown's length that holes take, of 1,000.
    pub gap_pm: i64,
    /// Largest crown radius (m) before asymmetry.
    pub radius_m: f32,
    /// Crown centre off the stem, of the radius, and toward which azimuth (rad from east).
    pub lopsided: f32,
    pub toward: f32,
}

/// The tree at an address: its class by the shares of the forest inventory (on ledges by the
/// height the lidar gives).
pub fn tree(id: [u32; 3], seed: u32, site: Site) -> Tree {
    let h = draw(id, seed, 0);
    if site == Site::Ledge {
        let h_cm = quantile(h[0], &LEDGE_CM);
        let dbh = h_cm * 10 / quantile(h[1], &OPEN_SLENDER);
        return build(id, seed, site, stage_of(dbh), h_cm, dbh);
    }
    let mut left = ((h[0] as u64 * 1000) >> 32) as u32;
    let mut s = 0;
    while s < 4 && left >= STAGE_PM[s] {
        left -= STAGE_PM[s];
        s += 1;
    }
    let dbh = quantile(h[1], &DBH_MM[s]);
    let open = if site == Site::Open { OPEN_HEIGHT_PM } else { 1000 };
    build(id, seed, site, STAGES[s], median_height(dbh) * quantile(h[2], &HEIGHT_PM) / 1000 * open / 1000, dbh)
}

/// A tree whose height is already decided (the map's height, an archetype's height). `stage` is
/// the age it should look: an old tree of 12 m is stout, wide and flat where a pole is slim.
pub fn tree_of(id: [u32; 3], seed: u32, site: Site, stage: Stage, h_cm: i64) -> Tree {
    // The class's own stem diameter, unless the tree would be a pencil or a stump: 20 to 105 times
    // as tall as thick is the 5 to 95% range of all classes.
    let dbh = quantile(draw(id, seed, 0)[1], &DBH_MM[stage as usize]).clamp(h_cm * 10 / 105, h_cm * 10 / 20);
    build(id, seed, site, stage, h_cm, dbh)
}

fn stage_of(dbh_mm: i64) -> Stage {
    STAGES[[127, 250, 400, 600].iter().filter(|&&d| dbh_mm >= d).count()]
}

fn median_height(dbh_mm: i64) -> i64 {
    let t = &HEIGHT_CM;
    let k = (1..t.len() - 1).find(|&k| dbh_mm < t[k].0).unwrap_or(t.len() - 1);
    let ((d0, h0), (d1, h1)) = (t[k - 1], t[k]);
    h0 + (h1 - h0) * (dbh_mm - d0) / (d1 - d0)
}

fn build(id: [u32; 3], seed: u32, site: Site, stage: Stage, h_cm: i64, dbh_mm: i64) -> Tree {
    let (a, b, c) = (draw(id, seed, 1), draw(id, seed, 2), draw(id, seed, 3));
    let s = stage as usize;
    let ledge = site == Site::Ledge;
    let pm = |t: &[u32; 5], l: usize| if ledge { LEDGE_PM[l] } else { t[s] };
    let crown = quantile(a[0], if site == Site::Stand { &CROWN_PM[s] } else { &OPEN_CROWN_PM });
    let gap_pm = 1000 - quantile(a[1], &FILL_PM[s]);
    let (broken, dead, flat) = (pm(&BROKEN_PM, 0), pm(&DEAD_TOP_PM, 1), pm(&FLAT_PM, 4));
    let top = if chance(a[2], broken) {
        Top::Broken
    } else if chance(a[2], broken + dead) {
        Top::Dead
    } else if chance(a[2], broken + dead + flat) {
        Top::Flat
    } else {
        Top::Pointed
    };
    let base_cm = h_cm * (1000 - crown) / 1000;
    let top_cm = if top == Top::Broken { (h_cm * quantile(a[3], &KEPT_PM) / 1000).max(base_cm + (h_cm - base_cm) / 4) } else { h_cm };
    // A dead top is the last 8 to 25% of the stem (estimate).
    let live_top_cm = if top == Top::Dead { (h_cm * (750 + (170 * (a[3] >> 16) as i64 >> 16)) / 1000).max(base_cm + (h_cm - base_cm) / 4) } else { top_cm };
    // Forks sit between a quarter and seven tenths of the height (estimate).
    let fork_cm = if chance(b[0], pm(&FORK_PM, 2)) { (h_cm * (250 + (450 * (b[1] >> 16) as i64 >> 16)) / 1000).min(live_top_cm * 8 / 10) } else { 0 };
    let (d, h) = (dbh_mm as f32 * 0.1, h_cm as f32 * 0.01);
    // Sum of three uniforms: close to normal, never beyond 3 SD.
    let z = 2.0 * (unit(b[2]) + unit(b[3]) + unit(c[0]) - 1.5);
    let radius_m = (R0 + R1 * d.ln() + R2 * h.ln() + RS * z).exp() * if ledge { LEDGE_RADIUS } else { 1.0 };
    let lop = match site {
        Site::Stand => 0.10 + 0.40 * unit(c[1]),
        Site::Open => 0.25 * unit(c[1]),
        Site::Ledge => 0.15 + 0.40 * unit(c[1]),
    };
    Tree { id, seed, site, stage, h_cm, dbh_mm, base_cm, top_cm, live_top_cm, top, fork_cm, crooked: chance(b[0].rotate_left(16), pm(&CROOK_PM, 3)), gap_pm, radius_m, lopsided: lop, toward: unit(c[2]) * TAU }
}

/// Outline over its largest radius at `t` (0 crown base, 1 tip).
pub fn outline(profile: (f32, f32), t: f32) -> f32 {
    let (a, b) = profile;
    let f = |z: f32| z.powf(a) * (1.0 - z).max(0.0).powf(b);
    f(t.clamp(0.02, 1.0)) / f(a / (a + b))
}

impl Tree {
    pub fn height_m(&self) -> f32 {
        self.top_cm as f32 * 0.01
    }

    /// Stem centre at height `z` (m) of leader `l` (0 the stem, 1 the second above a fork): east,
    /// north, up from the foot.
    pub fn axis(&self, l: u32, z: f32) -> [f32; 3] {
        let h = self.h_cm as f32 * 0.01;
        let r = draw(self.id, self.seed, 4);
        let t = z / h;
        // Lean and sweep: up to 4% (the engine's), on ledges the foot points out of the slope and
        // the stem turns up within its first quarter (estimate).
        let lean = 0.04 * unit(r[0]);
        let out = if self.site == Site::Ledge { 0.03 + 0.05 * unit(r[1]) } else { 0.0 };
        let foot = out * h * (1.0 - (-4.0 * t).exp());
        // A crook: the stem steps aside once, by 1 to 3% of its height, over a tenth of it.
        let crook = if self.crooked { h * (0.01 + 0.02 * unit(r[2])) } else { 0.0 };
        let at = 0.2 + 0.45 * unit(r[3]);
        let x = ((t - at) / 0.05).clamp(-1.0, 1.0);
        let aside = crook * 0.5 * (1.0 + x * (1.5 - 0.5 * x * x));
        let (la, ca) = (self.toward, self.toward + 1.3 + 2.0 * unit(r[2].rotate_left(9)));
        // Leaders of a fork part to 0.35 of the crown's radius within 2 m and then run up side by side.
        let zf = self.fork_cm as f32 * 0.01;
        let part = if self.fork_cm > 0 && z > zf { 0.35 * self.radius_m * (1.0 - (-(z - zf) / 0.9).exp()) * if l == 0 { -1.0 } else { 1.0 } } else { 0.0 };
        let fa = TAU * unit(r[1].rotate_left(11));
        [
            la.cos() * (lean * z + foot) + ca.cos() * aside + fa.cos() * part,
            la.sin() * (lean * z + foot) + ca.sin() * aside + fa.sin() * part,
            z,
        ]
    }

    /// Stem radius (m) with bark at height `z`, without the root flare; both leaders of a fork
    /// share the wood.
    pub fn stem_radius(&self, z: f32) -> f32 {
        let (h, r) = (self.h_cm as f32 * 0.01, self.dbh_mm as f32 * 0.0005);
        let taper = ((1.0 - z / h).max(0.0) / (1.0 - 1.37 / h.max(1.6))).powf(0.9);
        r * taper * if self.fork_cm > 0 && z > self.fork_cm as f32 * 0.01 { 0.72 } else { 1.0 }
    }

    /// Bark thickness on one side (m): the double thickness is 13% of the diameter.
    pub fn bark_m(&self) -> f32 {
        0.065e-3 * self.dbh_mm as f32
    }

    /// 0 smooth grey with resin blisters, 1 deep furrows between corky ridges: starts at 10 cm of
    /// stem (about 40 years), full at 40 cm.
    pub fn furrow(&self) -> f32 {
        let t = ((self.dbh_mm as f32 - 100.0) / 300.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Crown radius (m) at height `z` toward azimuth `az`, 0 outside the living crown.
    pub fn crown_radius(&self, z: f32, az: f32) -> f32 {
        let (base, top) = (self.base_cm as f32 * 0.01, self.live_top_cm as f32 * 0.01);
        if z < base || z >= top {
            return 0.0;
        }
        let flat = self.top == Top::Flat;
        // A broken or dying crown keeps the outline it had below the break.
        let full = if matches!(self.top, Top::Broken | Top::Dead) { self.h_cm as f32 * 0.01 } else { top };
        let shape = outline(if flat { PROFILE_FLAT } else { PROFILE }, (z - base) / (full - base));
        let tip = if flat { TIP_SLOPE.1 } else { TIP_SLOPE.0 } * (full - z);
        (self.radius_m * shape).min(tip) * (1.0 + self.lopsided * (az - self.toward).cos())
    }

    /// Top-view area of the crown (m2): the limacon of its widest level.
    pub fn crown_area_m2(&self) -> f32 {
        PI * self.radius_m * self.radius_m * (1.0 + 0.5 * self.lopsided * self.lopsided)
    }
}

// ---------------------------------------------------------------- the boughs

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bough {
    /// Which leader carries it, and the height (m) where it leaves the stem.
    pub leader: u32,
    pub z: f32,
    pub az: f32,
    /// Angle above the horizontal at the stem (rad).
    pub up: f32,
    pub len: f32,
    /// Radius at the stem (m).
    pub r0: f32,
    /// Extra bend down toward the middle and up again over the last third (rad): shoots.rs `bough`.
    pub sag: f32,
    pub lift: f32,
    /// Share of its length, from the stem, without needles.
    pub bare: f32,
    pub dead: bool,
}

/// Whorl spacing (cm) at the crown's base and top: two years of height growth (0.15 to 0.22 m a
/// year, FIA breast height ages).
const PITCH_CM: (i64, i64) = (40, 28);
/// Holes are this tall (cm) and a fifth of the way round.
const HOLE_CM: i64 = 90;

/// The living boughs, from the base up, then the dead ones below the crown.
pub fn boughs(t: &Tree) -> Vec<Bough> {
    let mut out = Vec::new();
    let span = (t.h_cm - t.base_cm).max(1);
    let leaders = 1 + (t.fork_cm > 0) as u32;
    let mut z = t.base_cm;
    let mut k = 0u32;
    while z < t.live_top_cm - 15 {
        let w = draw(t.id, t.seed, 0x100 + k);
        let below = (z - t.base_cm) * 1000 / span; // 0 base, 1000 tip
        let pitch = PITCH_CM.0 + (PITCH_CM.1 - PITCH_CM.0) * below / 1000;
        let n = PER_WHORL.0 + ((w[0] as u64 * (PER_WHORL.1 - PER_WHORL.0 + 1) as u64) >> 32) as u32;
        // Some years reach out, others stay short.
        let year = 0.84 + 0.24 * unit(w[1]);
        for l in 0..if z > t.fork_cm { leaders } else { 1 } {
            for j in 0..n + BETWEEN {
                let q = draw(t.id, t.seed, 0x1_0000 + k * 64 + l * 32 + j);
                let between = j >= n;
                // Azimuth in 1/65,536 of a turn: golden angle from whorl to whorl.
                let turn = if between { q[0] >> 16 } else { ((k * 25_033).wrapping_add(l * 9_000).wrapping_add(j * 65_536 / n).wrapping_add(q[0] >> 19)) & 0xffff };
                let zc = z + if between { pitch * (200 + (600 * (q[1] >> 16) as i64 >> 16)) / 1000 } else { pitch * (((300 * (q[1] >> 16) as i64) >> 16) - 150) / 1000 };
                if zc >= t.live_top_cm - 8 || zc < t.base_cm {
                    continue;
                }
                // Holes: patches of the crown without boughs, twice the mean share at the base, none
                // at the tip.
                let hole = draw(t.id, t.seed, 0x8000_0000 + ((zc / HOLE_CM) as u32) * 8 + turn * 5 / 65_536);
                if chance(hole[0], (2 * t.gap_pm * (1000 - below) / 1000).clamp(0, 900) as u32) {
                    continue;
                }
                let zm = zc as f32 * 0.01;
                let tz = ((zc - t.base_cm) as f32 / span as f32).clamp(0.0, 1.0);
                let az = turn as f32 * TAU / 65_536.0;
                // Three uniforms have SD 0.5: scale to the measured scatter.
                let noise = (unit(q[2]) + unit(q[3]) + unit(q[2].rotate_left(13) ^ q[1]) - 1.5) * 2.0;
                let up = (ANGLE_BASE + (ANGLE_TOP - ANGLE_BASE) * tz.powf(1.3) + ANGLE_SD * noise).to_radians();
                // Tip on the outline: most fall short, one in twelve stands out.
                let reach = if chance(q[3].rotate_left(7), 80) { 1.18 } else { 0.74 + 0.30 * unit(q[1].rotate_left(5)) } * year * if between { 0.70 } else { 1.0 };
                let side = if leaders == 2 && z > t.fork_cm { 0.80 } else { 1.0 };
                let len = (t.crown_radius(zm, az) * reach * side / up.cos().max(0.5)).max(0.08);
                let low = 1.0 - tz;
                let heavy = (len / 1.6).min(1.4);
                out.push(Bough {
                    leader: l,
                    z: zm,
                    az,
                    up,
                    len,
                    r0: (0.0035 + 0.0056 * len).min(0.5 * t.stem_radius(zm)).max(0.002),
                    sag: 0.45 * low * heavy * (0.7 + 0.6 * unit(q[0].rotate_left(16))),
                    lift: 0.55 * low * (0.6 + 0.7 * unit(q[2].rotate_left(16))),
                    bare: (0.03 + 0.27 * low) * (0.8 + 0.4 * unit(q[3].rotate_left(16))),
                    dead: tz < 0.35 && chance(q[1].rotate_left(20), 150),
                });
            }
        }
        z += pitch * (800 + ((400 * (w[2] >> 16) as i64) >> 16)) / 1000;
        k += 1;
    }
    // Shaded limbs stay on the stem long after they die: "retained even when shaded out" (FEIS).
    let mut z = (t.h_cm * 6 / 100).max(40);
    let mut k = 0;
    while z < t.base_cm {
        let q = draw(t.id, t.seed, 0x4000_0000 + k);
        if chance(q[0], 620) {
            let zm = z as f32 * 0.01;
            let near = z as f32 / t.base_cm as f32;
            let len = t.radius_m * (0.12 + 0.75 * unit(q[1])) * (0.35 + 0.65 * near);
            out.push(Bough { leader: 0, z: zm, az: unit(q[2]) * TAU, up: -0.45 * unit(q[3]), len, r0: (0.004 + 0.0045 * len).min(0.5 * t.stem_radius(zm)), sag: 0.5, lift: 0.0, bare: 1.0, dead: true });
        }
        z += 5 + ((9 * (q[0] & 0xffff) as i64) >> 16);
        k += 1;
    }
    out
}

// ---------------------------------------------------------------- means for the far view (rule 4)

/// Mean top-view crown area (m2) of all stems at a site, small trees included.
pub fn mean_crown_area_m2(site: Site) -> f32 {
    match site {
        Site::Stand => MEAN_AREA[0],
        Site::Open => MEAN_AREA[1],
        Site::Ledge => MEAN_AREA[2],
    }
}
/// Mean of `crown_area_m2` over 200,000 addresses (test `far_means_are_the_near_ones`).
const MEAN_AREA: [f32; 3] = [10.45, 10.52, 7.84];

/// Mean share of the bough places that are filled, over the whole crown: the far crown's side view
/// is `outline` times the radius times this.
pub const MEAN_FILL: f32 = 0.755;

/// Mean colour of a crown built of `NEEDLE_R`, `BARK` and `TWIG` in its own shadow.
pub fn near_colour() -> [f32; 3] {
    // Needles in a shoot: spectral invariant, recollision 0.47 (near.rs `shoot_factor`).
    std::array::from_fn(|c| {
        let shoot = 0.53 / (1.0 - 0.47 * (NEEDLE_R[c] + NEEDLE_T[c]));
        LIT * ((1.0 - WOOD_SEEN) * NEEDLE_R[c] * shoot + WOOD_SEEN * ((1.0 - TWIG_SEEN) * BARK[c] + TWIG_SEEN * TWIG[c]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 20_000;

    fn id(k: u32) -> [u32; 3] {
        [k.wrapping_mul(7_919), 40_000 + k % 997, k / 997]
    }

    fn pct(mut v: Vec<f32>) -> [f32; 3] {
        assert!(v.len() >= 200, "{} samples", v.len());
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|p| v[((v.len() - 1) as f32 * p) as usize])
    }

    fn near(name: &str, got: [f32; 3], want: [f32; 3], tol: f32) {
        eprintln!("{name}: {got:.3?} table {want:.3?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g / w - 1.0).abs() < tol, "{name}: {got:?} against {want:?}");
        }
    }

    fn stand(s: Stage) -> Vec<Tree> {
        (0..N).map(|k| tree(id(k), 9, Site::Stand)).filter(|t| t.stage == s).collect()
    }

    /// FIA, 2,682 trees of 12 Wasatch counties: height, slenderness, crown width over height.
    #[test]
    fn sizes_are_the_inventory() {
        let rows = [
            (Stage::Sapling, [2.74, 4.88, 8.84], [55.9, 76.0, 105.5], [0.257, 0.422, 0.571]),
            (Stage::Pole, [7.93, 11.58, 16.46], [46.7, 64.1, 85.7], [0.206, 0.293, 0.417]),
            (Stage::Mature, [13.1, 18.3, 24.4], [41.8, 56.3, 73.2], [0.188, 0.258, 0.363]),
            (Stage::Large, [16.2, 21.9, 28.0], [33.5, 46.8, 61.1], [0.198, 0.268, 0.380]),
            (Stage::Old, [17.5, 24.4, 31.4], [21.6, 34.4, 47.7], [0.223, 0.315, 0.428]),
        ];
        for (s, h, hd, wh) in rows {
            let v = stand(s);
            near(&format!("{s:?} height"), pct(v.iter().map(|t| t.h_cm as f32 * 0.01).collect()), h, 0.18);
            near(&format!("{s:?} h / dbh"), pct(v.iter().map(|t| t.h_cm as f32 * 10.0 / t.dbh_mm as f32).collect()), hd, 0.18);
            near(&format!("{s:?} width / h"), pct(v.iter().map(|t| 200.0 * t.radius_m / t.h_cm as f32).collect()), wh, 0.20);
        }
    }

    #[test]
    fn classes_have_their_shares() {
        for (s, pm) in STAGES.iter().zip(STAGE_PM) {
            let got = stand(*s).len() as f32 / N as f32 * 1000.0;
            assert!((got - pm as f32).abs() < 12.0, "{s:?}: {got} of 1,000, table {pm}");
        }
    }

    /// Lidar of Mount Olympus: trees on 45 degrees and more, above 2,300 m.
    #[test]
    fn ledge_trees_are_short() {
        let v: Vec<Tree> = (0..N).map(|k| tree(id(k), 9, Site::Ledge)).collect();
        near("ledge height", pct(v.iter().map(|t| t.h_cm as f32 * 0.01).collect()), [4.5, 7.4, 14.6], 0.05);
        let w = pct(v.iter().map(|t| 200.0 * t.radius_m / t.h_cm as f32).collect());
        eprintln!("ledge width / h {w:?}, lidar 0.21 / 0.37 / 0.65");
        assert!((w[1] - 0.37).abs() < 0.04 && w[0] > 0.17 && w[2] < 0.65);
        let share = |f: &dyn Fn(&Tree) -> bool| v.iter().filter(|t| f(t)).count() as f32 / N as f32;
        assert!((share(&|t| t.crooked) - 0.70).abs() < 0.02);
        assert!((share(&|t| t.top != Top::Pointed) - 0.50).abs() < 0.02);
    }

    /// FIA damage records: forks and crooks of the bigger trees, few broken tops.
    #[test]
    fn defects_have_their_shares() {
        for s in [Stage::Mature, Stage::Large] {
            let v = stand(s);
            let share = |f: &dyn Fn(&Tree) -> bool| v.iter().filter(|t| f(t)).count() as f32 * 1000.0 / v.len() as f32;
            for (name, got, want) in [
                ("fork", share(&|t| t.fork_cm > 0), FORK_PM[s as usize]),
                ("crook", share(&|t| t.crooked), CROOK_PM[s as usize]),
                ("broken", share(&|t| t.top == Top::Broken), BROKEN_PM[s as usize]),
                ("dead top", share(&|t| t.top == Top::Dead), DEAD_TOP_PM[s as usize]),
            ] {
                assert!((got - want as f32).abs() < 28.0, "{s:?} {name}: {got} of 1,000, table {want}");
            }
        }
    }

    /// Live crown ratio 50 / 80 / 95% (FIA, stems over 12.7 cm), 85 / 95 / 99 in the open.
    #[test]
    fn crowns_start_where_they_should() {
        let r = |site, s: Option<Stage>| pct((0..N).map(|k| tree(id(k), 5, site)).filter(|t| s.is_none_or(|s| t.stage == s)).map(|t| 1.0 - t.base_cm as f32 / t.h_cm as f32).collect());
        near("crown ratio, stand", r(Site::Stand, Some(Stage::Pole)), [0.50, 0.80, 0.95], 0.03);
        near("crown ratio, open", r(Site::Open, None), [0.85, 0.95, 0.99], 0.02);
    }

    /// A bullet with its widest level at 0.30 of the crown, pointed when young, blunt when old.
    #[test]
    fn outlines() {
        let widest = (0..1000).max_by(|&a, &b| outline(PROFILE, a as f32 / 1000.0).total_cmp(&outline(PROFILE, b as f32 / 1000.0))).unwrap();
        assert!((widest as i32 - 301).abs() < 5, "{widest}");
        assert!((outline(PROFILE, 0.5) - 0.938).abs() < 0.005);
        let mut t = tree_of(id(3), 1, Site::Stand, Stage::Old, 2200);
        t.lopsided = 0.0;
        let at = |t: &Tree, below: f32| t.crown_radius(t.live_top_cm as f32 * 0.01 - below, 0.0) / t.radius_m;
        (t.top, t.top_cm, t.live_top_cm) = (Top::Pointed, 2200, 2200);
        let point = at(&t, 1.0);
        t.top = Top::Flat;
        assert!(at(&t, 1.0) > 2.0 * point && at(&t, 3.0) > 0.6 && at(&t, 3.0) <= 1.0, "flat {} {}, pointed {point}", at(&t, 1.0), at(&t, 3.0));
        t.top = Top::Broken;
        (t.top_cm, t.live_top_cm) = (1600, 1600);
        assert!(at(&t, 0.05) > 0.5 && t.crown_radius(16.5, 0.0) == 0.0);
    }

    /// Boughs: angles by height with the measured scatter, holes, needles off the inner wood,
    /// tips on the outline.
    #[test]
    fn boughs_follow_the_table() {
        let (mut low, mut high, mut dev) = (vec![], vec![], vec![]);
        let (mut per_m, mut reach, mut bare) = (vec![], vec![], vec![]);
        for k in 0..2_000 {
            let mut t = tree_of(id(k), 77, Site::Stand, Stage::Mature, 1_800);
            t.fork_cm = 0;
            let b = boughs(&t);
            let crown = (t.live_top_cm - t.base_cm) as f32 * 0.01;
            let live: Vec<&Bough> = b.iter().filter(|b| b.z >= t.base_cm as f32 * 0.01).collect();
            per_m.push(live.len() as f32 / crown);
            for b in live {
                let u = (b.z - t.base_cm as f32 * 0.01) / (0.01 * (t.h_cm - t.base_cm) as f32);
                let deg = b.up.to_degrees();
                if u < 0.15 { low.push(deg) } else if u > 0.85 { high.push(deg) }
                dev.push(deg - (ANGLE_BASE + (ANGLE_TOP - ANGLE_BASE) * u.powf(1.3)));
                let tip = b.len * b.up.cos().max(0.5) / t.crown_radius(b.z, b.az).max(0.01);
                if u < 0.9 { reach.push(tip) }
                if u < 0.1 { bare.push(b.bare) }
            }
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let sd = |v: &[f32]| { let m = mean(v); (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt() };
        eprintln!("angle low {:.1}, high {:.1}, sd {:.1}; per m {:.1}; reach mean {:.2} max {:.2}; bare {:.2}", mean(&low), mean(&high), sd(&dev), mean(&per_m), mean(&reach), reach.iter().fold(0f32, |a, &b| a.max(b)), mean(&bare));
        assert!((0.0..8.0).contains(&mean(&low)) && (32.0..45.0).contains(&mean(&high)));
        assert!((sd(&dev) - 13.0).abs() < 1.0);
        assert!((14.0..30.0).contains(&mean(&per_m)));
        assert!(reach.iter().all(|&r| r < 1.3) && (0.65..0.95).contains(&mean(&reach)));
        assert!((mean(&bare) - 0.29).abs() < 0.03);
    }

    /// The share of filled bough places is the inventory's compacted over uncompacted crown ratio.
    #[test]
    fn holes_and_means() {
        let (mut full, mut kept, mut gap) = (0usize, 0usize, 0i64);
        let mut n = 0i64;
        for k in 0..3_000 {
            let mut t = tree(id(k), 21, Site::Stand);
            if t.stage == Stage::Sapling {
                continue;
            }
            gap += t.gap_pm;
            n += 1;
            t.lopsided = 0.0;
            let live = |t: &Tree| boughs(t).iter().filter(|b| b.z >= t.base_cm as f32 * 0.01).count();
            kept += live(&t);
            t.gap_pm = 0;
            full += live(&t);
        }
        let (fill, want) = (kept as f32 / full as f32, 1.0 - gap as f32 / n as f32 / 1000.0);
        eprintln!("filled {fill:.3}, table mean {want:.3}, MEAN_FILL {MEAN_FILL}");
        assert!((fill / MEAN_FILL - 1.0).abs() < 0.03 && (fill - want).abs() < 0.05);
    }

    #[test]
    fn far_means_are_the_near_ones() {
        for site in [Site::Stand, Site::Open, Site::Ledge] {
            let m = (0..200_000).map(|k| tree(id(k), 3, site).crown_area_m2() as f64).sum::<f64>() / 200_000.0;
            eprintln!("{site:?} mean crown area {m:.3}");
        }
        for site in [Site::Stand, Site::Open, Site::Ledge] {
            let m = (0..20_000).map(|k| tree(id(k), 1_234, site).crown_area_m2() as f64).sum::<f64>() / 20_000.0;
            assert!((m as f32 / mean_crown_area_m2(site) - 1.0).abs() < 0.03, "{site:?} {m}");
        }
        let c = near_colour();
        eprintln!("near colour {c:.4?}, measured stand {CANOPY_R:?}");
        for k in 0..3 {
            assert!((c[k] / CANOPY_R[k] - 1.0).abs() < 0.03, "{c:?}");
        }
    }

    /// The same address gives the same tree; the integers are pinned, so another machine must
    /// give them too.
    #[test]
    fn same_address_same_tree() {
        let mut sum = 0u32;
        for k in 0..1_000 {
            for site in [Site::Stand, Site::Open, Site::Ledge] {
                let (a, b) = (tree(id(k), 1, site), tree(id(k), 1, site));
                assert_eq!(a, b);
                assert_eq!(boughs(&a), boughs(&b));
                let s = [a.h_cm, a.dbh_mm, a.base_cm, a.top_cm, a.live_top_cm, a.fork_cm, a.gap_pm, a.top as i64, a.crooked as i64, boughs(&a).len() as i64];
                sum = s.iter().fold(sum, |h, &v| (h.rotate_left(5) ^ v as u32).wrapping_mul(0x9e37_79b9));
            }
        }
        assert_ne!(tree(id(1), 1, Site::Stand), tree(id(1), 2, Site::Stand));
        assert_eq!(sum, PINNED, "discrete decisions changed: {sum:#x}");
    }
    const PINNED: u32 = 0x58b8_441f;

    /// Stem: starts at the foot, thins upward, ledge trees lean out, leaders part.
    #[test]
    fn stems() {
        for k in 0..2_000 {
            for site in [Site::Stand, Site::Ledge] {
                let t = tree(id(k), 8, site);
                let h = t.height_m();
                let foot = t.axis(0, 0.0);
                assert!(foot[0].hypot(foot[1]) < 0.05 * h, "{foot:?}");
                let tip = t.axis(0, h);
                assert!(tip[0].hypot(tip[1]) < 0.16 * h + 0.36 * t.radius_m, "{} of {h}", tip[0].hypot(tip[1]));
                assert!(t.stem_radius(0.3 * h) >= t.stem_radius(0.6 * h));
                assert!((t.stem_radius(1.37) * 2000.0 / t.dbh_mm as f32 - 1.0).abs() < 0.02 || h < 1.6 || t.fork_cm > 0 && t.fork_cm < 137);
            }
        }
        // Table: 13% of the diameter for both sides, 2 cm on a 30 cm stem.
        let t = tree_of(id(1), 1, Site::Stand, Stage::Mature, 1_800);
        assert!((t.bark_m() * 2000.0 / t.dbh_mm as f32 - 0.13).abs() < 1e-3);
    }
}
