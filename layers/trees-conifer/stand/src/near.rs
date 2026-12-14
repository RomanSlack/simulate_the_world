//! Near conifers (trees-conifer-0020, ADR 0026): one procedural archetype per species and
//! variant, drawn by trees-broadleaf's instancing pass inside about 1 km, where the stand's
//! analytic crowns hand over to real trees.
//!
//! A conifer here is excurrent: one leaning, tapering stem to the top, branches in whorls
//! (golden-angle offsets between whorls, a seeded share missing), each branch a drooping
//! polyline with flattened side shoots, and needle sprays (flat cards, `LeafShape::Needles`)
//! along the outer shoots. The crown fits the stand's spheroid of its form: the same top-view
//! radius `r`, crown base `hc - b` and top `hc + b`, so an instance replaces a stand crown of
//! the same projected area (rule 4). Species shape the crown inside that envelope: profile,
//! whorl spacing, branches per whorl, branch angle and droop, spray size, bark.
//!
//! Sources for the species forms: USDA Silvics of North America (Burns and Honkala 1990),
//! vol. 1: Douglas fir (Hermann and Lavender), white fir (Laacke), subalpine fir (Alexander
//! et al.), Engelmann spruce (Alexander and Shepperd).

use std::sync::Arc;

use glam::{DVec3, Vec3};
use stw_ecology::CommunityField;
use stw_ecology::field::W_WATER;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_planet_shape::ellipsoid::enu_basis;
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};
use stw_trees_broadleaf::grow::{Archetype, CARD_KEEP, LODS, MIN_RADIUS, Mesh, Rng, Vertex};
use stw_trees_broadleaf::species::LeafShape;
use stw_trees_broadleaf::{ExtTree, ExtraPlaceFn, ExtraTrees, SpeciesOptics};

use crate::pass::FORM_STRIDE;
use crate::{OPEN_MATRIX_RGB, 
    CLIFF_SLOPE_DEG, COVER_TABLE_N, CROWN_CELL_M, Form, GNOISE3_RMS, MAX_CLUMP_COVER, MIXED_CONIFER, PIXEL_CLUMP_MAX_W, SPRUCE_FIR, TOPO_SPACING_M, aspect_insolation, aspect_within, member_threshold, pixel_cover,
};

/// One conifer species' shape inside its stand form's envelope.
#[derive(Clone, Copy, Debug)]
pub struct ConiferSpecies {
    pub name: &'static str,
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    /// Stand form whose crown spheroid the archetype fills.
    pub form: Form,
    /// Crown radius at relative height t (0 base, 1 top) is r_max (1 - t)^profile: 1 is a
    /// cone, below 1 fuller shouldered, above 1 a spire.
    pub profile: f32,
    /// Whorl spacing (m) at the form's height.
    pub whorl_m: f32,
    /// Branches per whorl (min, max).
    pub per_whorl: (u32, u32),
    /// Branch angle above horizontal at the crown top and at its base (deg).
    pub angle_top: f32,
    pub angle_base: f32,
    /// Downward bend of branches per metre, and the tip's upturn (0 none).
    pub droop: f32,
    pub upturn: f32,
    /// Side shoots hang below the branch (spruce's pendent sprays) by this much (0 to 1).
    pub pendent: f32,
    /// Chance a branch is missing (wind, snow, shading), at the crown base and at the top.
    pub missing: (f32, f32),
    /// Dead branch stubs below the live crown: 0 self-pruned clean bole, 1 stubs to the
    /// ground.
    pub stubs: f32,
    /// Stem diameter at breast height over tree height.
    pub dbh_over_h: f32,
    /// Spray card edge (m) and needle length (m): Silvics needle lengths, sprays drawn at
    /// the mid-range.
    pub card_m: f32,
    pub needle_m: f32,
    pub bark: [f32; 3],
    pub furrow: f32,
    /// Needle colour relative to the stand's needle optics (white fir is glaucous).
    pub tint: [f32; 3],
}

pub const DOUGLAS_FIR: u8 = 0;
pub const WHITE_FIR: u8 = 1;
pub const SUBALPINE_FIR: u8 = 2;
pub const ENGELMANN_SPRUCE: u8 = 3;

pub const CONIFERS: [ConiferSpecies; 4] = [
    // Rocky Mountain Douglas fir: conical when young, the crown rounds with age; long
    // spreading branches, the lower ones drooping with upturned tips; 4 to 6 per whorl
    // plus internodal branches; needles 2 to 3 cm on all sides of the twig; thick, deeply
    // furrowed red-brown to grey bark; self-prunes in closed stands.
    ConiferSpecies {
        name: "Douglas fir",
        symbol: "PSMEG",
        form: MIXED_CONIFER,
        profile: 0.85,
        whorl_m: 0.45,
        per_whorl: (4, 6),
        angle_top: 35.0,
        angle_base: -12.0,
        droop: 0.10,
        upturn: 0.5,
        pendent: 0.25,
        missing: (0.22, 0.06),
        stubs: 0.35,
        dbh_over_h: 0.022,
        card_m: 0.60,
        needle_m: 0.025,
        bark: [0.15, 0.11, 0.08],
        furrow: 0.9,
        tint: [1.0, 1.0, 1.0],
    },
    // White fir: dense, regular, narrowly conical crown; branches short, horizontal to
    // slightly upturned, 4 to 5 per whorl in distinct tiers; needles 4 to 7 cm, flat,
    // silvery blue-green (glaucous wax); bark smooth grey, furrowed only on old stems.
    ConiferSpecies {
        name: "white fir",
        symbol: "ABCO",
        form: MIXED_CONIFER,
        profile: 1.0,
        whorl_m: 0.40,
        per_whorl: (4, 5),
        angle_top: 30.0,
        angle_base: -2.0,
        droop: 0.04,
        upturn: 0.3,
        pendent: 0.0,
        missing: (0.15, 0.04),
        stubs: 0.5,
        dbh_over_h: 0.020,
        card_m: 0.65,
        needle_m: 0.055,
        bark: [0.19, 0.18, 0.17],
        furrow: 0.35,
        tint: [1.06, 1.0, 1.25],
    },
    // Subalpine fir: the narrowest spire of the Rockies, live branches to near the ground,
    // short and dense, the lower ones drooping; needles 2.5 to 4 cm, crowded upward on the
    // twig; bark smooth, grey-white with resin blisters.
    ConiferSpecies {
        name: "subalpine fir",
        symbol: "ABLA",
        form: SPRUCE_FIR,
        profile: 1.35,
        whorl_m: 0.30,
        per_whorl: (4, 6),
        angle_top: 30.0,
        angle_base: -20.0,
        droop: 0.16,
        upturn: 0.15,
        pendent: 0.1,
        missing: (0.12, 0.05),
        stubs: 0.9,
        dbh_over_h: 0.020,
        card_m: 0.50,
        needle_m: 0.032,
        bark: [0.21, 0.20, 0.19],
        furrow: 0.15,
        tint: [0.95, 1.0, 1.05],
    },
    // Engelmann spruce: narrow, dense conical crown, branches drooping with the side shoots
    // hanging in curtains; 5 to 7 per whorl; needles 1.5 to 3 cm, four-sided, blue-green;
    // bark thin, scaly, purplish brown.
    ConiferSpecies {
        name: "Engelmann spruce",
        symbol: "PIEN",
        form: SPRUCE_FIR,
        profile: 1.1,
        whorl_m: 0.35,
        per_whorl: (5, 7),
        angle_top: 25.0,
        angle_base: -25.0,
        droop: 0.12,
        upturn: 0.35,
        pendent: 0.7,
        missing: (0.15, 0.05),
        stubs: 0.7,
        dbh_over_h: 0.021,
        card_m: 0.50,
        needle_m: 0.022,
        bark: [0.16, 0.12, 0.10],
        furrow: 0.45,
        tint: [0.97, 1.0, 1.1],
    },
];

/// Archetypes per conifer species.
pub const VARIANTS: u32 = 4;

/// Projected spray (shoot silhouette) area per unit crown top-view area. Assumed: crown
/// needle area index about 8 (the stand's [`crate::CROWN_PATH_LAI`] = 2 per half-crown beam
/// path at G = 0.5) and a shoot silhouette to needle area ratio (STAR) of about 0.5 for
/// flat sprays.
pub const CROWN_SHOOT_INDEX: f32 = 4.0;

fn shader_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

fn shader_h01(x: u32) -> f32 {
    (shader_hash(x) >> 8) as f32 / 16_777_216.0
}

/// Mean opaque fraction of a needle-spray card with needles `wn` long (over the card edge):
/// CPU twin of trees-broadleaf's `spray_mask` (the unresolved band at 0.75 of the needle
/// length, the comb's mean), 64 cards at 128 x 128 samples: 0.164 at 0.03, 0.251 at 0.05,
/// 0.308 at 0.07, 0.366 at 0.1. The shader's blob uses a quadratic fit (`spray_cover`, within
/// 0.003 over 0.03 to 0.1; test `spray_fit_matches_the_twin`).
pub fn spray_coverage(wn: f32) -> f32 {
    const SIDE: i32 = 16;
    const N: usize = 128;
    let mut hit = 0usize;
    for card in 1..=64u32 {
        let bend = (shader_h01(card) - 0.5) * 0.12;
        let twig = |k: i32| -> ([f32; 2], [f32; 2]) {
            let t = (k as f32 + 0.5) / SIDE as f32;
            let a = [0.5 + bend * t, 0.15 + t * 0.8 * 0.92];
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let l = (0.36 * (1.0 - t).powf(0.6) + 0.05) * (0.8 + 0.4 * shader_h01(card + 11 + k as u32));
            let ang = (50.0 + (shader_h01(card + 31 + k as u32) - 0.5) * 20.0f32).to_radians();
            (a, [a[0] + side * ang.sin() * l, a[1] + ang.cos() * l])
        };
        for iy in 0..N {
            for ix in 0..N {
                let (x, y) = ((ix as f32 + 0.5) / N as f32, (iy as f32 + 0.5) / N as f32);
                // The shader's candidates: the axis and three twigs of the point's side.
                let ax = 0.5 + bend * ((y - 0.15) / 0.736).clamp(0.0, 1.0);
                let par = if x >= ax { 0 } else { 1 };
                let y0 = y - (x - ax).abs() * 0.8391;
                let tk = (y0 - 0.15) / 0.736 * SIDE as f32 - 0.5;
                let k0 = ((tk - par as f32) * 0.5).round() as i32 * 2 + par;
                let mut segs = vec![([0.5f32, 0.15f32], [0.5 + bend, 0.95f32])];
                for j in 1..4 {
                    let k = k0 + 2 * (j - 2);
                    if (0..SIDE).contains(&k) {
                        segs.push(twig(k));
                    }
                }
                let inside = segs.iter().any(|(a, b)| {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let (px, py) = (x - a[0], y - a[1]);
                    let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    let dist = (px - t * dx).hypot(py - t * dy);
                    dist < 0.75 * wn * (0.55 + 0.45 * (1.0 - t))
                });
                hit += inside as usize;
            }
        }
    }
    hit as f32 / (64 * N * N) as f32
}

/// Tree height (m) of a form: crown top above ground.
pub fn form_height(f: &Form) -> f32 {
    f.hc + f.b
}

/// Stand optics of a conifer species for the broadleaf pass.
/// Instance needle optics over the stand's (leaf_r, leaf_t), per channel: the near conifers
/// must show the stand's mean where they hand over (rule 4). Measured, not modelled: band
/// radiance of instances over the stand with the same crowns, front-lit (heading 180) and
/// backlit (270) together (log-mean ratio near 1 in green and blue; red barely responds, as
/// red radiance there is mostly ground and bark). Shoot needles then come out at green 0.070,
/// red 0.045. `STW_NEEDLE_SCALE=r,g,b` overrides for calibration renders.
pub const NEEDLE_CALIB: [f32; 3] = [1.3, 0.72, 0.85];

fn needle_calib() -> [f32; 3] {
    std::env::var("STW_NEEDLE_SCALE")
        .ok()
        .and_then(|v| {
            let x: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            (x.len() == 3).then(|| [x[0], x[1], x[2]])
        })
        .unwrap_or(NEEDLE_CALIB)
}

/// Photon recollision probability within a conifer shoot: about 0.47 for Scots pine shoots
/// (Smolander and Stenberg 2003, Remote Sens. Environ. 88:363-373). A spray card is a shoot's
/// silhouette, so light it scatters has met the needles inside it: by the spectral invariant
/// the shoot's scattering is the needle's times (1 - p) / (1 - p w), w = needle r + t
/// (green 0.23 -> 0.13; red 0.07 -> 0.04).
pub const SHOOT_RECOLLISION: f32 = 0.47;

/// Shoot scattering over needle scattering for needle albedo `w` (spectral invariant).
pub fn shoot_factor(w: f32) -> f32 {
    (1.0 - SHOOT_RECOLLISION) / (1.0 - SHOOT_RECOLLISION * w)
}

pub fn optics(sp: &ConiferSpecies) -> SpeciesOptics {
    let f = &sp.form;
    let k = needle_calib();
    let fs: [f32; 3] = std::array::from_fn(|c| shoot_factor((f.leaf_r[c] + f.leaf_t[c]) * sp.tint[c]));
    SpeciesOptics {
        leaf_refl: std::array::from_fn(|c| f.leaf_r[c] * sp.tint[c] * fs[c] * k[c]),
        leaf_trans: std::array::from_fn(|c| f.leaf_t[c] * sp.tint[c] * fs[c] * k[c]),
        leaf: LeafShape::Needles,
        leaf_len: sp.needle_m / sp.card_m,
        bark: sp.bark,
        furrow: sp.furrow,
    }
}

struct Branch {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
}

fn perpendicular(d: Vec3) -> Vec3 {
    let a = if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    d.cross(a).normalize()
}

/// A branch from `start` leaving at `dir`, `len` m long in `n` segments, bending down by
/// `droop` per metre and turning its last third up by `upturn`.
#[allow(clippy::too_many_arguments)]
fn bend(start: Vec3, dir: Vec3, len: f32, r0: f32, r1: f32, droop: f32, upturn: f32, rng: &mut Rng) -> Branch {
    let n = ((len / 0.5).ceil() as usize).clamp(2, 6);
    let seg = len / n as f32;
    let (mut p, mut d) = (start, dir);
    let mut pts = vec![p];
    let mut radii = vec![r0];
    for k in 1..=n {
        let t = k as f32 / n as f32;
        let up = if t > 0.66 { upturn * 0.6 } else { 0.0 };
        d = (d + Vec3::Z * (up - droop) * seg + rng.unit() * 0.05).normalize();
        p += d * seg;
        pts.push(p);
        radii.push(r0 + (r1 - r0) * t);
    }
    Branch { pts, radii }
}

fn point_at(b: &Branch, t: f32) -> (Vec3, Vec3) {
    let n = b.pts.len() - 1;
    let x = (t * n as f32).min(n as f32 - 1e-4);
    let k = x.floor() as usize;
    let f = x - k as f32;
    (b.pts[k].lerp(b.pts[k + 1], f), (b.pts[k + 1] - b.pts[k]).normalize())
}

fn append(m: &mut Mesh, v: &[Vertex], idx: &[u32]) {
    let base = m.vertices.len() as u32;
    m.vertices.extend_from_slice(v);
    m.indices.extend(idx.iter().map(|i| i + base));
}

/// Bark tube along a branch (rings at the polyline nodes), if at least `min_r` thick.
fn tube(m: &mut Mesh, b: &Branch, min_r: f32, lod: usize) {
    if b.radii[0] < min_r {
        return;
    }
    let sides = (match b.radii[0] {
        r if r > 0.2 => 10,
        r if r > 0.06 => 6,
        r if r > 0.025 => 4,
        _ => 3,
    } >> lod.min(1))
    .max(3);
    let mut verts = Vec::new();
    let mut side = perpendicular((b.pts[1] - b.pts[0]).normalize());
    let mut along = 0.0;
    for (k, p) in b.pts.iter().enumerate() {
        let d = if k + 1 < b.pts.len() { (b.pts[k + 1] - *p).normalize() } else { (*p - b.pts[k - 1]).normalize() };
        side = (side - d * d.dot(side)).normalize();
        let up = d.cross(side);
        if k > 0 {
            along += (*p - b.pts[k - 1]).length();
        }
        let r = b.radii[k].max(0.002);
        for s in 0..=sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            let n = side * a.cos() + up * a.sin();
            verts.push(Vertex { pos: (*p + n * r).to_array(), nrm: n.to_array(), uv: [s as f32 / sides as f32, along], meta: (r * 1000.0) as u32 });
        }
    }
    let ring = sides + 1;
    let mut idx = Vec::new();
    for k in 0..b.pts.len() as u32 - 1 {
        for s in 0..sides {
            let a = k * ring + s;
            let c = a + ring;
            idx.extend_from_slice(&[a, a + 1, c + 1, a, c + 1, c]);
        }
    }
    append(m, &verts, &idx);
}

/// Grows conifer `species` variant `variant` at its form's height (tree-local metres, x
/// east, y north, z up; stem base at the origin).
pub fn grow_conifer(species: u8, variant: u32) -> Archetype {
    let sp = &CONIFERS[species as usize];
    let f = &sp.form;
    let mut rng = Rng::new([crate::LAYER_ID as u32, 0x4e45_4152 ^ species as u32, variant, crate::GENERATOR_VERSION]);
    let h = form_height(f);
    let base = f.hc - f.b;
    // Crown radius at relative height t; r_max so the crown's top view has the stand
    // form's area (the widest whorl sets the outline).
    let r_max = f.r;
    let radius_at = |t: f32| r_max * (1.0 - t).max(0.0).powf(sp.profile);

    // Stem: a slight lean and sweep (wind, slope creep), per variant.
    let lean = rng.range(0.0, 0.05);
    let lean_az = rng.range(0.0, std::f32::consts::TAU);
    let sweep = rng.range(-0.02, 0.02);
    let r_dbh = 0.5 * sp.dbh_over_h * h;
    let stem_at = |z: f32| -> Vec3 {
        let t = z / h;
        Vec3::new(lean_az.cos(), lean_az.sin(), 0.0) * (lean * z + sweep * h * t * t) + Vec3::Z * z
    };
    let n_stem = 12;
    let stem = Branch {
        pts: (0..=n_stem).map(|k| stem_at(h * k as f32 / n_stem as f32)).collect(),
        radii: (0..=n_stem).map(|k| r_dbh * (1.3 - 1.25 * k as f32 / n_stem as f32).max(0.01) + if k == 0 { 0.4 * r_dbh } else { 0.0 }).collect(),
    };
    let mut branches = vec![stem];
    let mut shoots: Vec<(usize, f32)> = Vec::new(); // (branch, first t carrying sprays)

    // Dead stubs on the bole below the live crown.
    let mut z = 1.5;
    while z < base {
        if rng.f() < sp.stubs * 0.6 {
            let az = rng.range(0.0, std::f32::consts::TAU);
            let dir = Vec3::new(az.cos(), az.sin(), rng.range(-0.3, 0.1)).normalize();
            let r_stem = r_dbh * (1.3 - 1.25 * z / h);
            branches.push(bend(stem_at(z) + dir * r_stem, dir, rng.range(0.2, 0.7), 0.025, 0.008, 0.0, 0.0, &mut rng));
        }
        z += sp.whorl_m * rng.range(0.6, 1.4);
    }

    // Whorls from the crown base to the top.
    let mut z = base;
    let mut az0 = rng.range(0.0, std::f32::consts::TAU);
    while z < h - 0.3 {
        let t = (z - base) / (h - base);
        let n = sp.per_whorl.0 + rng.u32() % (sp.per_whorl.1 - sp.per_whorl.0 + 1);
        az0 += 137.5f32.to_radians();
        let ang = (sp.angle_base + (sp.angle_top - sp.angle_base) * t).to_radians();
        let miss = sp.missing.0 + (sp.missing.1 - sp.missing.0) * t;
        let r_stem = r_dbh * (1.3 - 1.25 * z / h).max(0.01);
        for k in 0..n {
            if rng.f() < miss {
                continue;
            }
            let az = az0 + k as f32 * std::f32::consts::TAU / n as f32 + rng.range(-0.3, 0.3);
            let a = ang + rng.range(-8.0, 8.0).to_radians();
            let dir = Vec3::new(a.cos() * az.cos(), a.cos() * az.sin(), a.sin());
            // Reach: the crown radius at the tip's height, so the outline follows the
            // profile; lower branches droop, so they reach out a little farther.
            let len = (radius_at(t) * rng.range(0.8, 1.05) / a.cos().max(0.3)).max(0.15);
            // Basal diameter about 1.4 cm per metre of branch (estimate, PLACEHOLDER until a
            // branch allometry is cited), tapering to 15% at the tip; the sprays clothe the
            // live length beyond the shaded inner stem.
            let r0 = (0.006 + 0.007 * len).min(0.6 * r_stem);
            let droop = sp.droop * (1.0 - t) * 2.0;
            let b = bend(stem_at(z) + dir * r_stem, dir, len, r0, r0 * 0.15, droop, sp.upturn * (1.0 - t), &mut rng);
            branches.push(b);
            let bi = branches.len() - 1;
            shoots.push((bi, 0.16));
            // Side shoots, alternating, in the branch's plane or hanging below it.
            let m = ((len / 0.3) as u32).clamp(1, 10);
            for j in 0..m {
                let tj = 0.33 + 0.6 * (j as f32 + rng.range(0.0, 0.6)) / m as f32;
                let (p, d) = point_at(&branches[bi], tj);
                let side = d.cross(Vec3::Z).normalize_or_zero() * if j % 2 == 0 { 1.0 } else { -1.0 };
                let sdir = (d * 0.6 + side * 0.8 + Vec3::NEG_Z * sp.pendent).normalize();
                let slen = len * (1.0 - tj) * rng.range(0.35, 0.55);
                if slen < 0.12 {
                    continue;
                }
                branches.push(bend(p, sdir, slen, 0.008, 0.003, sp.droop + 0.5 * sp.pendent, 0.0, &mut rng));
                shoots.push((branches.len() - 1, 0.0));
            }
        }
        z += sp.whorl_m * rng.range(0.8, 1.2) * (1.0 - 0.4 * t);
    }
    // Leader: the top 0.3 m.
    branches.push(bend(stem_at(h - 0.6), Vec3::Z, 0.6, 0.015, 0.004, 0.0, 0.0, &mut rng));
    shoots.push((branches.len() - 1, 0.0));

    // Needle sprays along the shoots, to the crown's shoot area. Each spray is a crossed pair
    // of cards sharing the shoot axis (so no spray vanishes edge-on), half as many pairs.
    let crown_area = std::f32::consts::PI * r_max * r_max;
    let card = sp.card_m;
    let shoot_index = std::env::var("STW_SHOOT_INDEX").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(CROWN_SHOOT_INDEX);
    let n_cards = (shoot_index * crown_area / (2.0 * spray_coverage(sp.needle_m / card) * card * card)).round() as usize;
    // Give the main limb (positive start fraction) more of the fixed
    // spray budget than its laterals, which otherwise hide only the tips.
    let lens: Vec<f32> = shoots.iter().map(|&(bi, t0)| {
        let length: f32 = branches[bi].pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let weight = if t0 > 0.0 { 2.1 } else { 1.0 };
        weight * (1.0 - t0) * length
    }).collect();
    let total: f32 = lens.iter().sum();
    let mut cards: Vec<(Vec3, Vec3, Vec3, u32)> = Vec::with_capacity(n_cards);
    // Stratify by live length so a long limb cannot lose all its sprays
    // to another limb. The ordered samples need just one pass over the shoots.
    let mut pick = 0;
    let mut start = 0.;
    for j in 0..n_cards {
        let x = (j as f32 + rng.f()) * total / n_cards as f32;
        while pick + 1 < lens.len() && x >= start + lens[pick] {
            start += lens[pick];
            pick += 1;
        }
        let (bi, t0) = shoots[pick];
        let t = ((x - start) / lens[pick]).clamp(0., 1.);
        let (p, d) = point_at(&branches[bi], t0 + (1.0 - t0) * t);
        // Sprays lie roughly flat (shade shoots spread to catch light), tilted with the
        // shoot and hanging with it on pendent species.
        let mut n = (Vec3::Z + rng.unit() * 0.45 - d * d.z).normalize();
        if sp.pendent > 0.3 && rng.f() < sp.pendent {
            n = (n + d.cross(Vec3::Z).normalize_or_zero() * rng.range(-1.0, 1.0)).normalize();
        }
        let mut v = d - n * n.dot(d);
        if v.length_squared() < 1e-4 {
            v = perpendicular(n);
        }
        let v = v.normalize();
        let u = n.cross(v);
        let centre = p + v * (0.3 * card) + rng.unit() * 0.08 * card;
        cards.push((centre, u, v, rng.u32()));
    }

    let mut bark: [Mesh; LODS] = Default::default();
    let mut leaves: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for b in &branches {
            tube(m, b, MIN_RADIUS[l], l);
        }
    }
    for (l, m) in leaves.iter_mut().enumerate() {
        let s = card * (CARD_KEEP[l] as f32).sqrt() * 0.5;
        for &(c, u, v, hash) in &cards {
            if hash % CARD_KEEP[l] != 0 {
                continue;
            }
            for (side, meta) in [(u, hash), (u.cross(v), hash.rotate_left(16))] {
                let nrm = side.cross(v).to_array();
                let vx = |a: f32, b: f32| Vertex { pos: (c + side * (a * s) + v * (b * s)).to_array(), nrm, uv: [0.5 + 0.5 * a, 0.5 + 0.5 * b], meta };
                append(m, &[vx(-1.0, -1.0), vx(1.0, -1.0), vx(1.0, 1.0), vx(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3]);
            }
        }
    }

    // Crown spheroid of the form (self-shadowing in the broadleaf shader); extinction from
    // the shoot area density over the spheroid's volume, clumping 0.7 as broadleaf.
    let crown_c = Vec3::new(0.0, 0.0, f.hc) + stem_at(f.hc) - Vec3::Z * f.hc;
    let crown_r = Vec3::new(f.r, f.r, f.b);
    let volume = 4.0 / 3.0 * std::f32::consts::PI * f.r * f.r * f.b;
    let shoot_area = 2.0 * cards.len() as f32 * spray_coverage(sp.needle_m / card) * card * card;
    let centre = Vec3::new(0.0, 0.0, 0.5 * h);
    let bound_r = branches.iter().flat_map(|b| b.pts.iter()).chain(cards.iter().map(|c| &c.0)).map(|p| (*p - centre).length()).fold(0.0f32, f32::max) + card;
    Archetype {
        species,
        variant,
        height_m: h,
        bark,
        leaves,
        crown_c,
        crown_r,
        k_ext: 0.5 * 0.7 * shoot_area / volume,
        cards: cards.len(),
        leaf_area_m2: shoot_area,
        crown_area_m2: crown_area,
        bound_r,
    }
}

/// All conifer archetypes, species-major: index = species * VARIANTS + variant. Grown once
/// per process (about 2.5 s; pure functions of species and variant) and cloned after that,
/// so an app that rebuilds its engine for a new date does not grow them again
/// (time-slider-0004).
pub fn library() -> Vec<Archetype> {
    static LIBRARY: std::sync::OnceLock<Vec<Archetype>> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(|| (0..CONIFERS.len() as u8).flat_map(|s| (0..VARIANTS).map(move |v| grow_conifer(s, v))).collect()).clone()
}

/// Placement radius of the near conifers around trees-broadleaf's anchor (m): the outer
/// handover distance plus the farthest a camera gets from its anchor cell's centre (level 14,
/// about 430 m), plus the stand's 50 m table margin and 20 m spare (the stand falls back to
/// its own statistics where the table does not cover the outer distance).
pub const PLACE_RADIUS_M: f64 = 1_500.0;

/// Height of the ground (ellipsoidal, m) at (lat, lon) degrees: terrain's CPU `height_at`.
pub type HeightFn = Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>;
/// Terrain's land albedo (linear rgb) at a unit geodetic normal, if any.
pub type AlbedoFn = Arc<dyn Fn(DVec3) -> Option<[f32; 3]> + Send + Sync>;

/// One crown of the stand's lattice that the near placement keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearCrown {
    /// Lattice cell (4 m, planet-fixed ECEF).
    pub cell: [i32; 3],
    /// Jittered lattice point (ECEF, m): the crown's base.
    pub base: DVec3,
    /// Handover hash ([`handover_u`]).
    pub u: f32,
    /// Index into [`library`] and the tree height (m).
    pub archetype: u32,
    pub height_m: f32,
    pub yaw: f32,
    pub seed: u32,
}

/// What the near placement shares with the stand: the forms table, seeds and terrain terms.
pub struct NearPlacement {
    pub field: Arc<CommunityField>,
    pub forms: Vec<[f32; 4]>,
    pub octaves: Vec<(u32, f32, OctaveSeed3)>,
    pub crown_seed: [u32; 3],
    pub topo: f32,
    pub edge: f32,
    pub height: HeightFn,
    pub albedo: AlbedoFn,
}

/// Handover hash of a crown cell from its jitter hash `h2`: the low bytes, which the jitter
/// (high 24 bits) does not use. Twin of `handover_u` in `shaders/stand.slang`.
pub fn handover_u(h2: [u32; 3]) -> f32 {
    (((h2[0] & 255) << 16) | ((h2[1] & 255) << 8) | (h2[2] & 255)) as f32 / 16_777_216.0
}

/// Raster spacing of the local height grid (m): an eighth of the concavity spacing, so the
/// 30 m ring falls on grid points along the axes.
const RASTER_M: f64 = TOPO_SPACING_M as f64 / 8.0;

/// Terrain positions on a local east-north grid around an anchor.
struct Raster {
    origin: DVec3,
    east: DVec3,
    north: DVec3,
    half: f64,
    n: usize,
    pos: Vec<DVec3>,
}

impl Raster {
    fn build(height: &HeightFn, lat_deg: f64, lon_deg: f64, half: f64) -> Raster {
        let (lat0, lon0) = (lat_deg.to_radians(), lon_deg.to_radians());
        let (a, e2) = (6_378_137.0f64, 6.694_379_990_14e-3f64);
        let sl = lat0.sin();
        let w = 1.0 - e2 * sl * sl;
        let (rn, rm) = (a / w.sqrt(), a * (1.0 - e2) / (w * w.sqrt()));
        let n = (2.0 * half / RASTER_M).ceil() as usize + 1;
        let mut pos = Vec::with_capacity(n * n);
        for iy in 0..n {
            for ix in 0..n {
                let (x, y) = (-half + ix as f64 * RASTER_M, -half + iy as f64 * RASTER_M);
                let (la, lo) = (lat0 + y / rm, lon0 + x / (rn * lat0.cos()));
                let h = height(la.to_degrees(), lo.to_degrees());
                pos.push(geodetic_to_ecef(la, lo, h));
            }
        }
        let enu = enu_basis(normal_from_geodetic(lat0, lon0));
        Raster { origin: geodetic_to_ecef(lat0, lon0, 0.0), east: enu.x_axis, north: enu.y_axis, half, n, pos }
    }

    fn xy(&self, p: DVec3) -> (f64, f64) {
        let d = p - self.origin;
        (d.dot(self.east), d.dot(self.north))
    }

    /// Bilinear terrain position at local (x, y); None outside.
    fn at(&self, x: f64, y: f64) -> Option<DVec3> {
        let (gx, gy) = ((x + self.half) / RASTER_M, (y + self.half) / RASTER_M);
        if gx < 0.0 || gy < 0.0 || gx >= (self.n - 1) as f64 || gy >= (self.n - 1) as f64 {
            return None;
        }
        let (ix, iy) = (gx.floor() as usize, gy.floor() as usize);
        let (tx, ty) = (gx - ix as f64, gy - iy as f64);
        let p = |i: usize, j: usize| self.pos[j * self.n + i];
        Some((p(ix, iy) * (1.0 - tx) + p(ix + 1, iy) * tx) * (1.0 - ty) + (p(ix, iy + 1) * (1.0 - tx) + p(ix + 1, iy + 1) * tx) * ty)
    }

    /// Ground normal at (x, y) from the raster (one spacing each way).
    fn normal(&self, x: f64, y: f64) -> Option<DVec3> {
        let dx = self.at(x + RASTER_M, y)? - self.at(x - RASTER_M, y)?;
        let dy = self.at(x, y + RASTER_M)? - self.at(x, y - RASTER_M)?;
        Some(dx.cross(dy).normalize())
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn noise_cdf(z: f32) -> f32 {
    0.5 * ((0.851 * z).tanh() + 1.0)
}

fn phi_inv(p: f32) -> f32 {
    (2.0 * p - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851
}

impl NearPlacement {
    /// Crowns of the instanced communities within `radius_m` of (lat, lon) degrees: the
    /// stand's crown lattice and existence (the same cells, hashes, jitter, cover table, clump
    /// membership and per-crown membership as `shaders/stand.slang` at full resolution), with
    /// terms the stand takes per pixel taken at the crown's base: albedo from terrain's store
    /// (the stand reads the rendered albedo, with materials' detail), the normal and the 30 m
    /// concavity from a height raster (the stand: from vis.depth), the clump edge at its
    /// half-width (the stand widens it to the footprint's noise gradient). Those differences
    /// are what debug 16 to 18 measure.
    pub fn crowns(&self, lat_deg: f64, lon_deg: f64, radius_m: f64) -> Vec<NearCrown> {
        let ring = TOPO_SPACING_M as f64;
        let raster = Raster::build(&self.height, lat_deg, lon_deg, radius_m + ring + 4.0 * RASTER_M);
        let cell_m = CROWN_CELL_M as f64;
        let shift = (CROWN_CELL_M.log2() + 8.0) as u32;
        // Candidate cells: every cell within one of the ground (the stand tests 27 per pixel).
        let mut cells = std::collections::HashSet::new();
        let r2 = radius_m * radius_m;
        for (k, p) in raster.pos.iter().enumerate() {
            let (x, y) = (-raster.half + (k % raster.n) as f64 * RASTER_M, -raster.half + (k / raster.n) as f64 * RASTER_M);
            if x * x + y * y > r2 {
                continue;
            }
            let c = (*p * 256.0).floor().as_i64vec3();
            let c = [(c.x >> shift) as i32, (c.y >> shift) as i32, (c.z >> shift) as i32];
            for d in 0..27 {
                cells.insert([c[0] + d % 3 - 1, c[1] + (d / 3) % 3 - 1, c[2] + d / 9 - 1]);
            }
        }
        let mut cells: Vec<[i32; 3]> = cells.into_iter().collect();
        cells.sort_unstable();
        let var_all: f32 = self.octaves.iter().map(|o| o.1 * o.1).sum();
        let s = self.crown_seed;
        let mut out = Vec::new();
        // Diagnostics: `STW_NEAR_DUMP=path` writes every candidate that reaches the existence
        // test (east, north m from the call's centre, which names the file; cover, occ, albedo
        // index y, pe, tm, kept).
        let mut dump = std::env::var("STW_NEAR_DUMP").ok().and_then(|p| std::fs::File::create(format!("{p}.{lat_deg:.5}_{lon_deg:.5}_{radius_m:.0}")).ok()).map(std::io::BufWriter::new);
        for c in cells {
            let h = pcg3d([c[0] as u32 ^ s[0], c[1] as u32 ^ s[1], c[2] as u32 ^ s[2]]);
            let h2 = pcg3d([h[0] ^ s[2], h[1] ^ s[0], h[2] ^ s[1]]);
            let j = h2.map(|v| (v >> 8) as f64 / 16_777_216.0);
            let q = DVec3::new((c[0] as f64 + j[0]) * cell_m, (c[1] as f64 + j[1]) * cell_m, (c[2] as f64 + j[2]) * cell_m);
            let (x, y) = raster.xy(q);
            if x * x + y * y > r2 {
                continue;
            }
            let (Some(t), Some(n)) = (raster.at(x, y), raster.normal(x, y)) else { continue };
            let (lat, lon, _) = ecef_to_geodetic(t);
            let up = normal_from_geodetic(lat, lon);
            let n = if n.dot(up) < 0.0 { -n } else { n };
            // Plane test: the stand keeps lattice points within half a cell of the ground plane.
            if (q - t).dot(n).abs() >= 0.5 * cell_m {
                continue;
            }
            let hx = (h[0] >> 8) as f32 / 16_777_216.0;
            let hz = (h[2] >> 8) as f32 / 16_777_216.0;
            // Community at level 20 (the stand's level at metre footprints).
            let (key, _) = normal_to_key(up, 32);
            let wd = self.field.state_word(key.face as u32, key.i, key.j, 20);
            let (id0, id1) = (wd & 1023, (wd >> 10) & 1023);
            if id0 >= W_WATER {
                continue;
            }
            let w0 = ((wd >> 20) & 255) as f32 / 255.0;
            let row = |id: u32, r: usize| self.forms.get(id as usize * FORM_STRIDE + r).copied().unwrap_or([0.0; 4]);
            let alb = (self.albedo)(up);
            let cover_of = |id: u32| {
                if row(id, 2)[3] > 0.5 {
                    let Some(a) = alb else { return 0.0 };
                    let mut t = [0.0f32; COVER_TABLE_N];
                    for (k, v) in t.iter_mut().enumerate() {
                        *v = row(id, 3 + k / 4)[k % 4];
                    }
                    pixel_cover(a, &t)
                } else {
                    row(id, 0)[3]
                }
            };
            let valid1 = id1 < W_WATER;
            let m0 = w0 * cover_of(id0);
            let m1 = if valid1 { (1.0 - w0) * cover_of(id1) } else { 0.0 };
            let cover = m0 + m1;
            if cover <= 1e-3 {
                continue;
            }
            let t1 = m1 / cover;
            let (f0, f1) = (row(id0, 0), if valid1 { row(id1, 0) } else { row(id0, 0) });
            let r = f0[0] + (f1[0] - f0[0]) * t1;
            let i0 = row(id0, 7)[0];
            let inst = i0 + ((if valid1 { row(id1, 7)[0] } else { i0 }) - i0) * t1;
            if inst <= 0.5 {
                continue;
            }
            let per_pixel = row(id0, 2)[3] > 0.5;
            // Cliffs carry no stand.
            let slope = n.dot(up).clamp(-1.0, 1.0).acos().to_degrees() as f32;
            if 1.0 - smoothstep(CLIFF_SLOPE_DEG[0], CLIFF_SLOPE_DEG[1], slope) < 0.5 {
                continue;
            }
            // Clump membership (shader step 3, 3b).
            let occ_mean = cover.sqrt().max(cover / MAX_CLUMP_COVER).min(1.0);
            let (nf, upf) = (n.as_vec3(), up.as_vec3());
            let south = -(Vec3::Z - upf * upf.z).normalize();
            let latf = lat as f32;
            let mut ins = aspect_insolation(nf, south, latf);
            let mut conc = 0.0f32;
            {
                let mut ringp = DVec3::ZERO;
                let mut ctr = DVec3::ZERO;
                let mut r2s = 0.0f64;
                let mut qa = [DVec3::ZERO; 4];
                let mut ok = true;
                for k in 0..8 {
                    let ang = k as f64 * std::f64::consts::FRAC_PI_4;
                    let (cx, cy) = (ang.cos(), ang.sin());
                    let Some(pr) = raster.at(x + ring * cx, y + ring * cy) else {
                        ok = false;
                        break;
                    };
                    ringp += pr;
                    r2s += (pr - t).length_squared();
                    if k % 2 == 0 {
                        qa[k / 2] = pr;
                        let Some(pc) = raster.at(x + ring / 8.0 * cx, y + ring / 8.0 * cy) else {
                            ok = false;
                            break;
                        };
                        ctr += pc;
                    }
                }
                if ok {
                    let (ringp, ctr, r2s) = (ringp / 8.0, ctr / 4.0, r2s / 8.0);
                    let hgt = n.dot(ringp - ctr) * ring * ring / r2s.max(1.0);
                    conc = (hgt as f32 / 3.0).clamp(-2.0, 2.0);
                    if per_pixel {
                        let n30 = (qa[2] - qa[0]).cross(qa[3] - qa[1]);
                        let n30 = if n30.length() > 0.0 { n30.normalize() } else { n };
                        let n30 = if n30.dot(n) < 0.0 { -n30 } else { n30 };
                        ins = aspect_within(nf, n30.as_vec3(), south, latf);
                    }
                }
            }
            let tshift = -self.topo * ins + conc;
            let zt0 = phi_inv(1.0 - occ_mean);
            let mut occ = if occ_mean < 0.999 { noise_cdf(tshift - zt0) } else { occ_mean };
            if occ_mean < 0.999 {
                let u = q * 256.0;
                let ui = u.floor();
                let lp = LatticePoint3 { p: [ui.x as i32, ui.y as i32, ui.z as i32], sub: (u - ui).as_vec3().to_array() };
                let (mut z, mut var_kept) = (0.0f32, 0.0f32);
                for (w, amp, sd) in &self.octaves {
                    if per_pixel && *w > PIXEL_CLUMP_MAX_W {
                        continue;
                    }
                    var_kept += amp * amp;
                    z += amp * gnoise3(&lp, *w, sd).v;
                }
                let keep = (var_kept / var_all.max(1e-12)).sqrt();
                if keep > 1e-3 {
                    let zn = z * (1.0 / GNOISE3_RMS) / var_kept.sqrt();
                    let zt = zt0 - tshift;
                    let fine = smoothstep(zt - self.edge, zt + self.edge, zn);
                    occ += (fine - occ) * keep;
                }
            }
            let c_in = (cover / occ_mean).min(MAX_CLUMP_COVER);
            let lam = (-(1.0 - c_in.min(0.999)).ln() / (std::f32::consts::PI * r * r)).min(1.0 / (CROWN_CELL_M * CROWN_CELL_M));
            let pe = lam * CROWN_CELL_M * CROWN_CELL_M;
            let tm = member_threshold(occ, c_in, r);
            if let Some(d) = dump.as_mut() {
                use std::io::Write;
                let a = alb.unwrap_or([0.0; 3]);
                let yv = 0.5 * (a[0] / OPEN_MATRIX_RGB[0] + a[1] / OPEN_MATRIX_RGB[1]);
                let _ = writeln!(d, "{:.2} {:.2} {:.5} {:.5} {:.5} {:.5} {:.5} {}", x, y, cover, occ, yv, pe, tm, (hx < pe && hz < tm) as u8);
            }
            if hx >= pe || hz >= tm {
                continue;
            }
            // Species: the instance group of the larger community, then a hash.
            let group = row(if t1 > 0.5 { id1 } else { id0 }, 7)[1] as u32;
            let sp = group * 2 + (h[1] & 1);
            let archetype = sp * VARIANTS + (h[1] >> 1) % VARIANTS;
            let f = CONIFERS[sp as usize].form;
            // Seeded height variety of mean square 1 (ADR 0026 decision 4).
            let v = ((h[1] >> 8) & 0xffff) as f32 / 65_536.0;
            out.push(NearCrown {
                cell: c,
                base: q,
                u: handover_u(h2),
                archetype,
                height_m: form_height(&f) * (0.7 + 0.6 * v).sqrt(),
                yaw: (h[2] & 0xff) as f32 / 256.0 * std::f32::consts::TAU,
                seed: h[1] ^ h2[0],
            });
        }
        out
    }

    /// The near conifers as trees-broadleaf extra trees (ADR 0026 decision 1).
    pub fn extra_trees(self: Arc<Self>, radius_m: f64, fade_m: [f64; 2]) -> ExtraTrees {
        let place: ExtraPlaceFn = Arc::new(move |lat, lon, r| {
            self.crowns(lat, lon, r)
                .into_iter()
                .map(|c| ExtTree { base: c.base, archetype: c.archetype, height_m: c.height_m, yaw: c.yaw, seed: c.seed, fade_u: c.u })
                .collect()
        });
        ExtraTrees { archetypes: library(), optics: CONIFERS.iter().map(optics).collect(), place, radius_m, fade_m, applied: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_cell_comes_back_from_the_base() {
        // handover_applied recovers cells as floor(base / cell); bases are built as here.
        let cm = CROWN_CELL_M as f64;
        for k in 0..100_000u32 {
            let h = pcg3d([k, k ^ 0x9e37_79b9, k.wrapping_mul(7)]);
            let c = [(h[0] >> 9) as i32 - (1 << 21), (h[1] >> 9) as i32 - (1 << 21), (h[2] >> 9) as i32 - (1 << 21)];
            let j = [0u32, (1u32 << 24) - 1, h[0] >> 8].map(|v| v as f64 / 16_777_216.0);
            for (i, ji) in j.iter().enumerate() {
                let q = (c[i] as f64 + ji) * cm;
                assert_eq!((q / cm).floor() as i32, c[i]);
            }
        }
    }

    #[test]
    #[ignore]
    fn print_spray_coverage() {
        for k in 0..8 {
            let w = 0.03 + 0.01 * k as f32;
            eprintln!("COV {w} {}", spray_coverage(w));
        }
    }

    #[test]
    fn spray_fit_matches_the_twin() {
        for w in [0.03f32, 0.05, 0.08, 0.1] {
            let fit = 0.00740 + 6.081 * w - 25.26 * w * w;
            assert!((spray_coverage(w) - fit).abs() < 0.005, "{w}: {} vs {fit}", spray_coverage(w));
        }
    }

    #[test]
    fn archetypes_are_deterministic() {
        let a = grow_conifer(DOUGLAS_FIR, 2);
        let b = grow_conifer(DOUGLAS_FIR, 2);
        let bytes = |m: &Mesh| bytemuck::cast_slice::<Vertex, u8>(&m.vertices).to_vec();
        for l in 0..LODS {
            assert_eq!(bytes(&a.bark[l]), bytes(&b.bark[l]));
            assert_eq!(bytes(&a.leaves[l]), bytes(&b.leaves[l]));
        }
    }

    /// The crown's top view stays inside the stand form's radius (with the sprays' reach)
    /// and the tree has its form's height, so an instance replaces a stand crown of the same
    /// size (rule 4).
    #[test]
    fn crowns_fit_the_stand_form() {
        for s in 0..CONIFERS.len() as u8 {
            for v in 0..VARIANTS {
                let a = grow_conifer(s, v);
                let f = &CONIFERS[s as usize].form;
                let pts = a.leaves[0].vertices.iter().map(|x| Vec3::from_array(x.pos));
                let (mut rmax, mut zmax) = (0.0f32, 0.0f32);
                for p in pts {
                    rmax = rmax.max(p.truncate().length());
                    zmax = zmax.max(p.z);
                }
                assert!(rmax < 1.35 * f.r && rmax > 0.7 * f.r, "{} v{v}: crown reach {rmax} vs form r {}", CONIFERS[s as usize].name, f.r);
                assert!((zmax - form_height(f)).abs() < 1.0, "{} v{v}: top {zmax} vs {}", CONIFERS[s as usize].name, form_height(f));
                assert!(a.leaves[0].triangles() > 1000 && a.bark[0].triangles() > 500);
            }
        }
    }
}
