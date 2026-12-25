//! Coyote willow (*Salix exigua*) and redosier dogwood (*Cornus sericea*): the two shrubs that
//! edge Wasatch water. Numbers and sources: docs/research/species/coyote-willow-dogwood.md.
//!
//! - [`willow_patch`]: a piece of a clone. Straight wands stand side by side over the whole
//!   patch, bare below, with short ascending leafy shoots above.
//! - [`dogwood_clump`]: a fan of stems from one stock that arch outward to a rounded dome, with
//!   leaves and shoots in crossed pairs and flat flower heads at the shoot tips.
//! - [`WillowClone`]: the outline of one clone on a bar.
//!
//! Pure functions of (seed, height). Counts come from integer hashing only.

use crate::species::{LeafShape, Species};

/// Replaces the "coyote willow" entry of `SPECIES`.
pub const COYOTE_WILLOW_ENTRY: Species = Species {
    name: "coyote willow",
    symbol: "SAEX",
    height_m: (1.6, 4.0),
    crown_w_over_h: 1.1,
    crown_base: 0.2,
    crown_top_exp: 3.0,
    fork: 0.4,
    // Over the 7.5 m^2 of a 2.8 m patch: 3.2 to 5.1 stems per m^2.
    stems: (24, 38),
    stem_spread: 0.85,
    scaffolds: (1, 1),
    scaffold_deg: 8.0,
    child_deg: 35.0,
    children: 4,
    levels: 1,
    droop: 0.0,
    // One wand: 0.0085 of its height at the ground; crown.rs divides by sqrt(stems).
    dbh_over_h: 0.047,
    crown_lai: 2.6,
    leaf: LeafShape::Lance,
    leaf_len: 0.2,
    leaf_refl: [0.084, 0.109, 0.051],
    leaf_trans: [0.062, 0.087, 0.000],
    leaf_under: [0.165, 0.185, 0.150],
    blade_m: 0.087,
    blade_w: 0.07,
    blade_at: 0.45,
    bark: [0.20, 0.16, 0.11],
    furrow: 0.1,
};

/// New entry.
pub const REDOSIER_DOGWOOD_ENTRY: Species = Species {
    name: "redosier dogwood",
    symbol: "COSE16",
    height_m: (1.0, 3.0),
    crown_w_over_h: 1.45,
    crown_base: 0.08,
    crown_top_exp: 2.4,
    fork: 0.25,
    stems: (18, 34),
    stem_spread: 0.2,
    scaffolds: (1, 3),
    scaffold_deg: 30.0,
    child_deg: 45.0,
    children: 2,
    levels: 2,
    droop: 0.03,
    dbh_over_h: 0.031,
    crown_lai: 3.4,
    leaf: LeafShape::Leaflet,
    leaf_len: 0.2,
    leaf_refl: [0.071, 0.106, 0.019],
    leaf_trans: [0.079, 0.107, 0.000],
    leaf_under: [0.160, 0.190, 0.125],
    blade_m: 0.080,
    blade_w: 0.53,
    blade_at: 0.42,
    bark: DOGWOOD_BARK_WINTER,
    furrow: 0.0,
};

/// Dogwood bark, linear Rec.709: leafless season, and greenish in full leaf.
pub const DOGWOOD_BARK_WINTER: [f32; 3] = [0.190, 0.057, 0.060];
pub const DOGWOOD_BARK_SUMMER: [f32; 3] = [0.130, 0.085, 0.045];

/// Willow: branches per wand, shoots per branch and on the leader, leaves per shoot.
const WILLOW_BRANCHES: (u32, u32) = (10, 14);
const WILLOW_SHOOTS: u32 = 7;
const WILLOW_LEAVES: u32 = 24;
/// Dogwood: opposite pairs of branches per stem, shoots per branch (two pairs and the tip), leaf
/// pairs per shoot (12.7 leaves per axis measured).
const DOGWOOD_BRANCHES: u32 = 4;
const DOGWOOD_SHOOTS: u32 = 5;
const DOGWOOD_PAIRS: u32 = 6;

/// Share of the crown disc hidden from straight above, and the mean reflectance of what hides
/// it: for the far field. The tests hold the near form to both.
pub const WILLOW_COVER: f32 = 0.60;
pub const WILLOW_MEAN: [f32; 3] = [0.092, 0.113, 0.056];
pub const DOGWOOD_COVER: f32 = 0.62;
pub const DOGWOOD_MEAN: [f32; 3] = [0.076, 0.104, 0.021];

/// A stem from below the ground to its tip.
#[derive(Clone, Debug, PartialEq)]
pub struct Stem {
    pub pts: Vec<[f32; 3]>,
    pub radii: Vec<f32>,
}

/// One record of `crown.rs`: point at 0.4 of the blade, blade direction, normal, and length over
/// the species' `blade_m`. Size 0 is a bare twig, centred on `pos`, [`Thicket::shoot_m`] long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub nrm: [f32; 3],
    pub size: f32,
}

/// A flat flower head (June), the same place holds the white fruit (August to September).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub radius_m: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thicket {
    pub height_m: f32,
    /// Crown radius: the disc the leaf area index refers to.
    pub radius_m: f32,
    pub shoot_m: f32,
    pub stems: Vec<Stem>,
    pub blades: Vec<Blade>,
    pub heads: Vec<Head>,
}

type V = [f32; 3];
const UP: V = [0.0, 0.0, 1.0];
/// Golden angle.
const GOLD: f32 = 2.399_963_2;
const TAU: f32 = std::f32::consts::TAU;

fn add(a: V, b: V, k: f32) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}
/// Two directions across `d`.
fn frame(d: V) -> (V, V) {
    let u = norm(cross(if d[2].abs() < 0.9 { UP } else { [1.0, 0.0, 0.0] }, d));
    (u, cross(d, u))
}
/// `v` made perpendicular to `d`.
fn across(v: V, d: V) -> V {
    norm(add(v, d, -dot(v, d)))
}

/// Integer hash of a seed and an address inside the plant.
fn hash(seed: [u32; 4], a: u32, b: u32, c: u32) -> u32 {
    let mut x = 0x9e37_79b9u32;
    for w in [seed[0], seed[1], seed[2], seed[3], a, b, c] {
        x = (x ^ w).wrapping_mul(0xcc9e_2d51);
        x ^= x >> 15;
        x = x.wrapping_mul(0x1b87_3593);
        x ^= x >> 13;
    }
    x
}
/// The hash as a number in [0, 1).
fn rnd(seed: [u32; 4], a: u32, b: u32, c: u32) -> f32 {
    (hash(seed, a, b, c) >> 8) as f32 / (1u32 << 24) as f32
}
fn count(seed: [u32; 4], (lo, hi): (u32, u32)) -> u32 {
    lo + hash(seed, 1, 0, 0) % (hi - lo + 1)
}
fn radius(sp: &Species, seed: [u32; 4], h: f32) -> f32 {
    sp.crown_radius(h) * (0.92 + 0.16 * rnd(seed, 2, 0, 0))
}

/// Point and direction at `t` in [0, 1] along the part of a stem above its foot.
fn along(s: &Stem, t: f32) -> (V, V) {
    let n = s.pts.len() - 2;
    let x = t.clamp(0.0, 0.9999) * n as f32;
    let i = 1 + x as usize;
    let d = add(s.pts[i + 1], s.pts[i], -1.0);
    (add(s.pts[i], d, x.fract()), norm(d))
}

/// Direction `ang` radians off `d`, at azimuth `az` around it.
fn off(d: V, az: f32, ang: f32) -> V {
    let (u, v) = frame(d);
    let k = ang.sin();
    let side = add([u[0] * az.cos() * k, u[1] * az.cos() * k, u[2] * az.cos() * k], v, az.sin() * k);
    norm(add(side, d, ang.cos()))
}

/// Draws an axis as twig records, all `seg` long, from its foot to its tip.
fn twigs(out: &mut Vec<Blade>, a: V, d: V, len: f32, seg: f32) {
    let n = (len / seg).ceil().max(1.0);
    for k in 0..n as u32 {
        let x = if n > 1.0 { 0.5 * seg + (len - seg) * k as f32 / (n - 1.0) } else { len - 0.5 * seg };
        out.push(Blade { pos: add(a, d, x), dir: d, nrm: frame(d).0, size: 0.0 });
    }
}

/// Scales the blades so that the leaf area over the crown disc is the species' index exactly.
fn hold_area(sp: &Species, r: f32, blades: &mut [Blade]) {
    let one = sp.blade_m * sp.blade_m * sp.blade_w * 0.5;
    let got: f32 = blades.iter().map(|b| (b.size * b.size) as f64).sum::<f64>() as f32 * one;
    let k = (sp.crown_lai * std::f32::consts::PI * r * r / got).sqrt();
    blades.iter_mut().for_each(|b| b.size *= k);
}

/// One wand in eight is a sucker of the last year or two; never the first, the leader.
fn sucker(seed: [u32; 4], i: u32) -> bool {
    i > 0 && hash(seed, 5, i, 0) % 8 == 0
}

/// Wands of a patch of willow `h` metres tall: position by the sunflower spiral (even spacing, no
/// rows), tallest inside, a few young suckers between.
pub fn willow_stems(seed: [u32; 4], h: f32) -> Vec<Stem> {
    let sp = &COYOTE_WILLOW_ENTRY;
    let r = radius(sp, seed, h);
    let n = count(seed, sp.stems);
    let az0 = TAU * rnd(seed, 3, 0, 0);
    let place = |i: u32| {
        let q = ((i as f32 + 0.5) / n as f32).sqrt();
        let az = az0 + i as f32 * GOLD + 0.7 * (rnd(seed, 4, i, 0) - 0.5);
        (sp.stem_spread * q, az)
    };
    // Share of the patch height.
    let share = |i: u32| {
        let (q, _) = place(i);
        if sucker(seed, i) { 0.35 + 0.3 * rnd(seed, 6, i, 0) } else { (1.0 - 0.25 * q * q) * (0.80 + 0.2 * rnd(seed, 6, i, 0)) }
    };
    let top = (0..n).map(share).fold(0.0f32, f32::max);
    (0..n)
        .map(|i| {
            let (q, az) = place(i);
            let out = [az.cos(), az.sin(), 0.0];
            let foot = [out[0] * q * r, out[1] * q * r, 0.0];
            let hs = h * share(i) / top;
            // 2 to 5 degrees inside, up to 12 at the rim, and a slight bow outward.
            let lean = (2.0 + 7.0 * q + 3.0 * rnd(seed, 7, i, 0)).to_radians().tan();
            let turn = az + 1.6 * (rnd(seed, 8, i, 0) - 0.5);
            let side = [turn.cos(), turn.sin(), 0.0];
            let rb = 0.5 * 0.0085 * hs * (0.8 + 0.4 * rnd(seed, 9, i, 0));
            // The foot reaches the ground of a 35 degree slope.
            let mut s = Stem { pts: vec![[foot[0], foot[1], -0.25 - 0.7 * q * r]], radii: vec![rb] };
            for k in 0..=6 {
                let t = k as f32 / 6.0;
                s.pts.push(add(add(foot, UP, hs * t), side, hs * lean * (0.75 * t + 0.25 * t * t)));
                s.radii.push(rb * (1.0 - 0.85 * t));
            }
            s
        })
        .collect()
}

/// A piece of a coyote willow clone, `h` metres tall.
pub fn willow_patch(seed: [u32; 4], h: f32) -> Thicket {
    let sp = &COYOTE_WILLOW_ENTRY;
    let r = radius(sp, seed, h);
    let stems = willow_stems(seed, h);
    let shoot_m = 0.045 * h;
    let mut blades = Vec::new();
    let mut leaves = Vec::new();
    let mut shoot = |blades: &mut Vec<Blade>, id: u32, a: V, dir: V, len: f32| {
        // Every second shoot shows its twig between the leaves.
        if hash(seed, 13, id, 1) % 2 == 0 {
            twigs(blades, a, dir, len, shoot_m);
        }
        let turn = TAU * rnd(seed, 15, id, 0);
        for j in 0..WILLOW_LEAVES {
            let lid = j << 8 | 1;
            let x = (j as f32 + rnd(seed, 14, id, lid)) / WILLOW_LEAVES as f32;
            // Alternate blades ascend 25 to 55 degrees off the shoot, almost without a stalk.
            let bd = off(dir, turn + j as f32 * GOLD, (25.0 + 30.0 * rnd(seed, 16, id, lid)).to_radians());
            let bd = norm(add(bd, UP, -0.3 * rnd(seed, 17, id, lid)));
            let size = 0.72 + 0.56 * rnd(seed, 18, id, lid);
            let face = [rnd(seed, 19, id, lid) - 0.5, rnd(seed, 20, id, lid) - 0.5, 0.8];
            leaves.push(Blade { pos: add(add(a, dir, len * x), bd, 0.4 * sp.blade_m * size), dir: bd, nrm: across(face, bd), size });
        }
    };
    for (i, s) in stems.iter().enumerate() {
        let i = i as u32;
        let hs = s.pts[7][2];
        let q = (s.pts[1][0].hypot(s.pts[1][1])) / r;
        // Bare to 0.4 of the height inside the patch, to 0.2 in the light of the rim.
        let bare = 0.40 - 0.20 * (q / sp.stem_spread).powi(2);
        // Suckers are short whips with few branches.
        let branches = if sucker(seed, i) { 3 } else { WILLOW_BRANCHES.0 + hash(seed, 3, i, 1) % (WILLOW_BRANCHES.1 - WILLOW_BRANCHES.0 + 1) };
        for b in 0..=branches {
            let bid = i << 12 | b << 6;
            // The last one is the leader of the wand itself.
            let leader = b == branches;
            let t = if leader { 0.80 } else { bare + (0.90 - bare) * (b as f32 + rnd(seed, 10, bid, 0)) / branches as f32 };
            let (a, d) = along(s, t);
            let up = (1.0 - t) / (1.0 - bare);
            let az = b as f32 * GOLD + 1.2 * rnd(seed, 11, bid, 0);
            let dir = if leader { d } else { norm(add(off(d, az, (22.0 + 16.0 * rnd(seed, 12, bid, 0)).to_radians()), UP, 0.15)) };
            let len = if leader { 0.19 * hs } else { hs * (0.09 + 0.20 * up) * (0.65 + 0.7 * rnd(seed, 13, bid, 0)) };
            twigs(&mut blades, a, dir, len, shoot_m);
            for k in 0..WILLOW_SHOOTS {
                let id = bid | (k + 1);
                let tip = k + 1 == WILLOW_SHOOTS;
                let at = add(a, dir, len * if tip { 0.85 } else { 0.1 + 0.8 * (k as f32 + rnd(seed, 10, id, 0)) / WILLOW_SHOOTS as f32 });
                let sd = if tip { dir } else { norm(add(off(dir, k as f32 * GOLD + az, 0.55 + 0.35 * rnd(seed, 12, id, 0)), UP, 0.2)) };
                shoot(&mut blades, id, at, sd, h * (0.035 + 0.05 * rnd(seed, 13, id, 0)));
            }
        }
    }
    hold_area(sp, r, &mut leaves);
    blades.append(&mut leaves);
    Thicket { height_m: h, radius_m: r, shoot_m, stems, blades, heads: Vec::new() }
}

/// Stems of a dogwood `h` metres tall: a fan from one stock whose tips lie on a dome.
pub fn dogwood_stems(seed: [u32; 4], h: f32) -> Vec<Stem> {
    let sp = &REDOSIER_DOGWOOD_ENTRY;
    let r = radius(sp, seed, h);
    let n = count(seed, sp.stems);
    let az0 = TAU * rnd(seed, 3, 0, 0);
    (0..n)
        .map(|i| {
            let q = if i == 0 { 0.0 } else { 0.86 * ((i as f32 + 0.5) / n as f32).sqrt() };
            let az = az0 + i as f32 * GOLD + 0.6 * (rnd(seed, 4, i, 0) - 0.5);
            let out = [az.cos(), az.sin(), 0.0];
            // One stem in five has layered: it rises, lower, from where a low branch took root.
            let layered = i > 0 && hash(seed, 5, i, 0) % 5 == 0;
            let base = if layered { 0.55 * q * r } else { sp.stem_spread * q * r };
            let dome = (1.0 - q.powf(sp.crown_top_exp)).powf(1.0 / sp.crown_top_exp);
            // The shoots add the last tenth of the height.
            let top = 0.9 * h * dome * if i == 0 { 1.0 } else { 0.84 + 0.16 * rnd(seed, 6, i, 0) } * if layered { 0.6 } else { 1.0 };
            // Rises steeply, then arches outward: a quadratic curve through a high control point.
            let (p0, p2) = ([out[0] * base, out[1] * base, 0.0], [out[0] * q * r, out[1] * q * r, top]);
            let c = base + 0.38 * (q * r - base);
            let p1 = [out[0] * c, out[1] * c, 0.72 * top];
            let len = top.hypot(q * r - base);
            let rb = 0.5 * 0.0062 * len * (0.8 + 0.4 * rnd(seed, 9, i, 0));
            let mut s = Stem { pts: vec![[p0[0], p0[1], -0.2 - 0.7 * base]], radii: vec![rb] };
            for k in 0..=8 {
                let t = k as f32 / 8.0;
                let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                s.pts.push(add(add([p0[0] * a, p0[1] * a, 0.0], p1, b), p2, c));
                s.radii.push(rb * (1.0 - 0.75 * t));
            }
            s
        })
        .collect()
}

/// A redosier dogwood `h` metres tall. `open`: in the sun it flowers on one shoot in ten, under
/// trees on one in fifty.
pub fn dogwood_clump(seed: [u32; 4], h: f32, open: bool) -> Thicket {
    let sp = &REDOSIER_DOGWOOD_ENTRY;
    let r = radius(sp, seed, h);
    let stems = dogwood_stems(seed, h);
    let shoot_m = 0.05 * h;
    let mut blades = Vec::new();
    let mut leaves = Vec::new();
    let mut heads = Vec::new();
    let mut shoot = |blades: &mut Vec<Blade>, id: u32, a: V, dir: V| {
        // Axes measured 0.21 m on average on shrubs of 2 m, very unequal.
        let len = h * (0.05 + 0.11 * rnd(seed, 13, id, 0));
        twigs(blades, a, dir, len, shoot_m);
        let turn = TAU * rnd(seed, 15, id, 0);
        for j in 0..DOGWOOD_PAIRS {
            let at = add(a, dir, len * (j as f32 + 1.0) / DOGWOOD_PAIRS as f32);
            for g in 0..2 {
                let lid = j << 8 | g << 1 | 1;
                let side = off(dir, turn + (j as f32 * 0.25 + g as f32 * 0.5) * TAU, 0.5 * std::f32::consts::PI);
                // Stalk 13 to 25 mm; the blade spreads and droops from it.
                let hub = add(at, norm(add(side, dir, 0.7)), 0.013 + 0.012 * rnd(seed, 16, id, lid));
                let bd = norm(add(add(side, dir, 0.45), UP, -0.15 - 0.45 * rnd(seed, 17, id, lid)));
                let size = 0.72 + 0.56 * rnd(seed, 18, id, lid);
                let face = [0.5 * (rnd(seed, 19, id, lid) - 0.5), 0.5 * (rnd(seed, 20, id, lid) - 0.5), 1.0];
                leaves.push(Blade { pos: add(hub, bd, 0.4 * sp.blade_m * size), dir: bd, nrm: across(face, bd), size });
            }
        }
        if hash(seed, 21, id, 0) % 50 < if open { 5 } else { 1 } {
            heads.push(Head { pos: add(add(a, dir, len), UP, 0.03), nrm: norm(add(dir, UP, 1.0)), radius_m: 0.019 + 0.0128 * rnd(seed, 22, id, 0) });
        }
    };
    for (i, s) in stems.iter().enumerate() {
        let i = i as u32;
        let (end, d) = along(s, 1.0);
        shoot(&mut blades, i << 12, end, d);
        let reach = end[2].hypot(end[0].hypot(end[1]));
        for b in 0..2 * DOGWOOD_BRANCHES {
            let bid = i << 12 | (b + 1) << 6;
            // Branches leave in opposite pairs, each pair turned a quarter from the last.
            let (pair, twin) = (b / 2, b % 2);
            let pid = i << 12 | pair;
            let t = 0.22 + 0.68 * (pair as f32 + 0.8 * rnd(seed, 10, pid, 0)) / DOGWOOD_BRANCHES as f32;
            let (a, d) = along(s, t);
            let az = (pair as f32 * 0.25 + twin as f32 * 0.5) * TAU + i as f32 + 0.3 * rnd(seed, 11, bid, 0);
            let dir = norm(add(off(d, az, (30.0 + 16.0 * rnd(seed, 12, bid, 0)).to_radians()), UP, 0.25));
            let len = reach * (0.10 + 0.26 * (1.0 - t)) * (0.7 + 0.6 * rnd(seed, 13, bid, 0));
            twigs(&mut blades, a, dir, len, shoot_m);
            for k in 0..DOGWOOD_SHOOTS {
                let id = bid | (k + 1);
                if k + 1 == DOGWOOD_SHOOTS {
                    shoot(&mut blades, id, add(a, dir, len), dir);
                    continue;
                }
                let at = add(a, dir, len * [0.40, 0.75][(k / 2) as usize]);
                let sd = off(dir, ((k / 2) as f32 * 0.25 + (k % 2) as f32 * 0.5) * TAU + az, 0.75);
                shoot(&mut blades, id, at, norm(add(sd, UP, 0.25)));
            }
        }
    }
    hold_area(sp, r, &mut leaves);
    blades.append(&mut leaves);
    Thicket { height_m: h, radius_m: r, shoot_m, stems, blades, heads }
}

/// Clone areas (m^2), equally likely: mean 116, largest 325.
pub const CLONE_AREA_M2: [f32; 8] = [30.0, 45.0, 60.0, 80.0, 95.0, 120.0, 170.0, 325.0];
/// Height above the late summer water between which willow stands (m).
pub const WILLOW_ABOVE_M: (f32, f32) = (0.0, 2.0);

/// The outline of one clone, longer along the stream than across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WillowClone {
    pub area_m2: f32,
    /// Mean half axes along and across the stream (m).
    pub half: (f32, f32),
    phase: [f32; 3],
}

const LOBES: [(f32, f32); 3] = [(2.0, 0.12), (3.0, 0.10), (5.0, 0.06)];

impl WillowClone {
    pub fn new(seed: [u32; 4]) -> Self {
        let area_m2 = CLONE_AREA_M2[(hash(seed, 30, 0, 0) % 8) as usize];
        let aspect = 1.5 + 2.5 * rnd(seed, 31, 0, 0);
        // Lobes add half their squared amplitude to the area of an ellipse.
        let lobed = 1.0 + 0.5 * LOBES.iter().map(|l| l.1 * l.1).sum::<f32>();
        let b = (area_m2 / (std::f32::consts::PI * aspect * lobed)).sqrt();
        WillowClone { area_m2, half: (aspect * b, b), phase: [0, 1, 2].map(|k| TAU * rnd(seed, 32, k, 0)) }
    }

    /// Whether the clone covers a point `x` along and `y` across the stream from its centre (m).
    /// The edge is a line: willow stands or does not.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let (u, v) = (x / self.half.0, y / self.half.1);
        let a = v.atan2(u);
        let r = 1.0 + LOBES.iter().zip(self.phase).map(|((n, k), p)| k * (n * a + p).sin()).sum::<f32>();
        u * u + v * v < r * r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(i: u32) -> [u32; 4] {
        [i, 905, i ^ 0x5a5a, 7]
    }
    fn tip(s: &Stem) -> V {
        *s.pts.last().unwrap()
    }
    /// Angle from vertical of the part of a stem between two points above the foot (deg).
    fn lean(s: &Stem, a: usize, b: usize) -> f32 {
        norm(add(s.pts[b], s.pts[a], -1.0))[2].acos().to_degrees()
    }

    #[test]
    fn willow_wands_match_the_measured_stands() {
        let sp = &COYOTE_WILLOW_ENTRY;
        let h = 0.5 * (sp.height_m.0 + sp.height_m.1);
        let (mut density, mut suckers, mut wands) = (0.0, 0, 0);
        for i in 0..1500 {
            let s = willow_stems(seed(i), h);
            let r = radius(sp, seed(i), h);
            density += s.len() as f32 / (std::f32::consts::PI * r * r) / 1500.0;
            let top = s.iter().map(|w| tip(w)[2]).fold(0.0f32, f32::max);
            assert!((top - h).abs() < 1e-3, "{top}");
            for w in &s {
                let hs = tip(w)[2];
                wands += 1;
                suckers += (hs < 0.68 * h) as u32;
                let d = 2.0 * w.radii[1] / hs;
                assert!((0.0055..0.0111).contains(&d), "basal diameter over height {d}");
                assert!(lean(w, 1, 7) < 13.0 && lean(w, 6, 7) - lean(w, 1, 2) < 7.0, "not straight");
                assert!(w.pts[1][0].hypot(w.pts[1][1]) < 0.9 * r);
            }
            // Wands stand apart: no two share a foot.
            for (a, w) in s.iter().enumerate() {
                assert!(s[..a].iter().all(|v| (v.pts[1][0] - w.pts[1][0]).hypot(v.pts[1][1] - w.pts[1][1]) > 0.06));
            }
        }
        // Plot means on four stands: 2.7, 3.75, 4.5, 5.8 per m^2.
        assert!((3.6..4.8).contains(&density), "{density} stems per m^2");
        let s = suckers as f32 / wands as f32;
        assert!((0.08..0.17).contains(&s), "{s}");
    }

    #[test]
    fn dogwood_stems_arch_out_to_a_dome() {
        let sp = &REDOSIER_DOGWOOD_ENTRY;
        let mut wide = 0.0;
        for i in 0..1500 {
            let h = 1.0 + 2.0 * (i as f32 + 0.5) / 1500.0;
            let s = dogwood_stems(seed(i), h);
            assert!((18..=34).contains(&s.len()));
            let r = radius(sp, seed(i), h);
            wide += 2.0 * r / h / 1500.0;
            assert!((tip(&s[0])[2] - 0.9 * h).abs() < 1e-3);
            for (k, w) in s.iter().enumerate() {
                let t = tip(w);
                assert!(t[2] <= 0.9 * h + 1e-3 && t[2] > 0.25 * h, "{}", t[2] / h);
                assert!(t[0].hypot(t[1]) < 0.87 * r);
                if k > s.len() / 2 {
                    assert!(lean(w, 8, 9) > lean(w, 1, 2) + 8.0, "outer stems arch: {} to {}", lean(w, 1, 2), lean(w, 8, 9));
                }
            }
        }
        // 10 to 15 ft wide at 7 to 10 ft tall.
        assert!((1.4..1.5).contains(&wide), "{wide}");
    }

    #[test]
    fn leaves_have_the_measured_size_and_arrangement() {
        for i in 0..40 {
            let w = willow_patch(seed(i), 2.8);
            let d = dogwood_clump(seed(i), 2.0, true);
            for (t, sp, len, wid) in [(&w, &COYOTE_WILLOW_ENTRY, (0.045, 0.125), (0.002, 0.010)), (&d, &REDOSIER_DOGWOOD_ENTRY, (0.045, 0.12), (0.025, 0.064))] {
                let one = sp.blade_m * sp.blade_m * sp.blade_w * 0.5;
                let area: f32 = t.blades.iter().map(|b| b.size * b.size * one).sum();
                let lai = area / (std::f32::consts::PI * t.radius_m * t.radius_m);
                assert!((lai / sp.crown_lai - 1.0).abs() < 0.01, "{lai}");
                let leaves: Vec<&Blade> = t.blades.iter().filter(|b| b.size > 0.0).collect();
                let mean = leaves.iter().map(|b| b.size * sp.blade_m).sum::<f32>() / leaves.len() as f32;
                assert!((len.0..len.1).contains(&mean) && (wid.0..wid.1).contains(&(mean * sp.blade_w)), "{} {mean}", sp.name);
                for b in &leaves {
                    assert!(b.size < 1.98, "a record holds sizes below 2: {}", b.size);
                    assert!(dot(b.dir, b.nrm).abs() < 1e-3 && b.pos[2] > 0.0 && b.pos[2] < 1.12 * t.height_m, "{b:?}");
                }
                let out = leaves.iter().filter(|b| b.pos[0].hypot(b.pos[1]) > 1.1 * t.radius_m).count();
                assert!(out < leaves.len() / 50, "{} of {} leaves outside the crown", out, leaves.len());
            }
            // Willow is bare below: few leaves in the lowest quarter.
            let n = w.blades.iter().filter(|b| b.size > 0.0).count();
            let low = w.blades.iter().filter(|b| b.size > 0.0 && b.pos[2] < 0.25 * 2.8).count();
            assert!(low < n / 12, "{low} of {n}");
            // Dogwood leaves are opposite: the two of a pair point away from each other in plan.
            let leaves: Vec<&Blade> = d.blades.iter().filter(|b| b.size > 0.0).collect();
            let apart = leaves.chunks(2).filter(|p| dot(add(p[0].dir, p[1].dir, -1.0), add(p[0].dir, p[1].dir, -1.0)) > 1.4).count();
            assert!(apart > leaves.len() / 2 * 9 / 10, "{apart} of {}", leaves.len() / 2);
        }
    }

    #[test]
    fn flower_heads_are_as_frequent_as_measured() {
        for (open, want) in [(true, 0.10), (false, 0.02)] {
            let (mut heads, mut shoots) = (0, 0);
            for i in 0..60 {
                let d = dogwood_clump(seed(i), 2.0, open);
                heads += d.heads.len();
                shoots += d.stems.len() * (1 + 2 * DOGWOOD_BRANCHES * DOGWOOD_SHOOTS) as usize;
                assert!(d.heads.iter().all(|f| (0.019..0.032).contains(&f.radius_m)));
            }
            let f = heads as f32 / shoots as f32;
            assert!((f / want - 1.0).abs() < 0.12, "{f} against {want}");
        }
    }

    #[test]
    fn the_same_address_grows_the_same_plant() {
        assert_eq!(willow_patch(seed(3), 2.8), willow_patch(seed(3), 2.8));
        assert_eq!(dogwood_clump(seed(3), 2.0, true), dogwood_clump(seed(3), 2.0, true));
        assert_eq!(WillowClone::new(seed(3)), WillowClone::new(seed(3)));
        assert_ne!(willow_stems(seed(3), 2.8), willow_stems(seed(4), 2.8));
    }

    /// Seen from straight above: share of the crown disc that is hidden, and the mean top or
    /// underside reflectance of what hides it.
    fn from_above(t: &Thicket, sp: &Species) -> (f32, V) {
        const CELL: f32 = 0.02;
        let n = (2.4 * t.radius_m / CELL) as i32;
        let mut z = vec![(f32::MIN, [0.0f32; 3]); (n * n) as usize];
        // A flat strip about a line, its half width at `x` in [0, 1] given by `w`.
        let mut strip = |a: V, d: V, nrm: V, len: f32, w: &dyn Fn(f32) -> f32, wmax: f32, c: V| {
            if nrm[2].abs() < 0.02 {
                return;
            }
            let side = cross(nrm, d);
            let e = add(a, d, len);
            let cell = |v: f32| (v / CELL + 0.5 * n as f32).floor() as i32;
            for i in cell(a[0].min(e[0]) - wmax).max(0)..=cell(a[0].max(e[0]) + wmax).min(n - 1) {
                for j in cell(a[1].min(e[1]) - wmax).max(0)..=cell(a[1].max(e[1]) + wmax).min(n - 1) {
                    let (x, y) = ((i as f32 + 0.5 - 0.5 * n as f32) * CELL - a[0], (j as f32 + 0.5 - 0.5 * n as f32) * CELL - a[1]);
                    let p = [x, y, -(nrm[0] * x + nrm[1] * y) / nrm[2]];
                    let u = dot(p, d) / len;
                    if (0.0..1.0).contains(&u) && dot(p, side).abs() < w(u) {
                        let k = &mut z[(i * n + j) as usize];
                        if a[2] + p[2] > k.0 {
                            *k = (a[2] + p[2], c);
                        }
                    }
                }
            }
        };
        let flat = |d: V| across(UP, d);
        for b in &t.blades {
            if b.size == 0.0 {
                strip(add(b.pos, b.dir, -0.5 * t.shoot_m), b.dir, flat(b.dir), t.shoot_m, &|_| 0.003, 0.003, sp.bark);
            } else {
                let len = b.size * sp.blade_m;
                let half = 0.5 * len * sp.blade_w;
                let at = sp.blade_at;
                strip(add(b.pos, b.dir, -0.4 * len), b.dir, b.nrm, len, &|u| half * (u / at).min((1.0 - u) / (1.0 - at)), half, if b.nrm[2] > 0.0 { sp.leaf_refl } else { sp.leaf_under });
            }
        }
        for s in &t.stems {
            for k in 1..s.pts.len() - 1 {
                let v = add(s.pts[k + 1], s.pts[k], -1.0);
                let r = s.radii[k];
                strip(s.pts[k], norm(v), flat(norm(v)), dot(v, v).sqrt(), &|_| r, r, sp.bark);
            }
        }
        let (mut all, mut hit, mut sum) = (0u32, 0u32, [0.0f32; 3]);
        for i in 0..n {
            for j in 0..n {
                let (x, y) = ((i as f32 + 0.5 - 0.5 * n as f32) * CELL, (j as f32 + 0.5 - 0.5 * n as f32) * CELL);
                if x.hypot(y) < t.radius_m {
                    all += 1;
                    let k = z[(i * n + j) as usize];
                    if k.0 > f32::MIN {
                        hit += 1;
                        sum = add(sum, k.1, 1.0);
                    }
                }
            }
        }
        (hit as f32 / all as f32, sum.map(|v| v / hit as f32))
    }

    #[test]
    fn far_means_equal_the_near_form() {
        let grow: [(&Species, f32, V, fn([u32; 4]) -> Thicket); 2] = [
            (&COYOTE_WILLOW_ENTRY, WILLOW_COVER, WILLOW_MEAN, |s| willow_patch(s, 2.8)),
            (&REDOSIER_DOGWOOD_ENTRY, DOGWOOD_COVER, DOGWOOD_MEAN, |s| dogwood_clump(s, 2.0, true)),
        ];
        let mut bad = false;
        for (sp, cover, mean, f) in grow {
            let (mut c, mut m) = (0.0, [0.0; 3]);
            let n = 40;
            for i in 0..n {
                let (a, b) = from_above(&f(seed(i)), sp);
                c += a / n as f32;
                m = add(m, b, 1.0 / n as f32);
            }
            println!("{}: cover {c}, mean {m:?}", sp.name);
            bad |= (c / cover - 1.0).abs() > 0.03;
            for k in 0..3 {
                bad |= (m[k] / mean[k] - 1.0).abs() > 0.03;
            }
        }
        assert!(!bad, "the far means moved away from the form");
    }

    #[test]
    fn clones_have_the_measured_area() {
        let mean = CLONE_AREA_M2.iter().sum::<f32>() / 8.0;
        // 285 and 441 stems per clone at 2.7 and 3.75 stems per m^2: 106 and 118 m^2.
        assert!((106.0..118.0).contains(&mean), "{mean}");
        let mut long = 0;
        for i in 0..1000 {
            let k = WillowClone::new(seed(i));
            let step = (k.area_m2 / 4000.0).sqrt();
            let (nx, ny) = ((1.4 * k.half.0 / step) as i32, (1.4 * k.half.1 / step) as i32);
            let mut cells = 0;
            for x in -nx..=nx {
                for y in -ny..=ny {
                    cells += k.contains(x as f32 * step, y as f32 * step) as u32;
                }
            }
            let got = cells as f32 * step * step;
            assert!((got / k.area_m2 - 1.0).abs() < 0.03, "{got} against {}", k.area_m2);
            long += (2.0 * k.half.0 > 20.0) as u32;
        }
        // "A few" of 34 clones were longer than 20 m.
        assert!((50..350).contains(&long), "{long}");
    }
}
