//! Near conifers (trees-conifer-0020, ADR 0026): one procedural archetype per species and
//! variant, drawn by trees-broadleaf's instancing pass inside about 1 km, where the stand's
//! traced spires hand over to real trees ([`crate::map`] places both).
//!
//! A conifer here is excurrent: one leaning, tapering stem to the top, branches in whorls
//! (golden-angle offsets between whorls, a seeded share missing), each branch a drooping
//! polyline with flattened side shoots, and needle sprays (flat cards, `LeafShape::Needles`)
//! along the outer shoots. The crown's radius and base are [`crown_dims`], the same numbers the
//! stand's spire of that tree has (rule 4). Species shape the crown inside that envelope: profile,
//! whorl spacing, branches per whorl, branch angle and droop, spray size, bark.
//!
//! Sources for the species forms: USDA Silvics of North America (Burns and Honkala 1990),
//! vol. 1: Douglas fir (Hermann and Lavender), white fir (Laacke), subalpine fir (Alexander
//! et al.), Engelmann spruce (Alexander and Shepperd).

use std::sync::Arc;

use glam::{DVec3, Vec3};
use stw_ecology::CommunityField;
use stw_procgen_core::noise3::OctaveSeed3;
use stw_trees_broadleaf::grow::{Archetype, CARD_KEEP, LODS, MIN_RADIUS, Mesh, Rng, Vertex};
use stw_trees_broadleaf::species::LeafShape;
use stw_trees_broadleaf::{ExtTree, ExtraPlaceFn, ExtraTrees, SpeciesOptics};

use crate::map::{HeightKeyFn, RockFn};
use crate::{Form, MIXED_CONIFER, SPRUCE_FIR};

/// One conifer species' shape inside its stand form's envelope.
#[derive(Clone, Copy, Debug)]
pub struct ConiferSpecies {
    pub name: &'static str,
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    /// Stand form whose crown spheroid the archetype fills.
    pub form: Form,
    /// Median crown radius of a tree h m tall is width.0 h^width.1 (m): short trees are broad
    /// for their height, tall ones narrow ([`crown_dims`] varies it per variant).
    pub width: (f32, f32),
    /// Outline ([`outline`]): exponents of z and 1 - z, z from the crown base (0) to the top (1).
    pub profile: (f32, f32),
    /// Crown radius gained per metre below the tip, at most ([`TIP_SLOPE`]).
    pub tip_slope: f32,
    /// Height of the lowest live boughs over tree height, per variant.
    pub base: [f32; VARIANTS as usize],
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
    /// Stem diameter at breast height over tree height (all stems together).
    pub dbh_over_h: f32,
    /// Stems from the ground (min, max).
    pub stems: (u32, u32),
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

/// The tree map stores a kind in 3 bits: [`CONIFERS`], the snag, then [`DRY_CONIFERS`]. Full.
pub const SNAG_KIND: u8 = 4;
pub const LIMBER_PINE: u8 = 5;
pub const ROCKY_JUNIPER: u8 = 6;
pub const UTAH_JUNIPER: u8 = 7;
pub const KINDS: u8 = 8;

/// The conifer of a kind number.
pub fn kind(k: u8) -> &'static ConiferSpecies {
    match k {
        0..=3 => &CONIFERS[k as usize],
        5..=7 => &DRY_CONIFERS[k as usize - 5],
        _ => &SNAG,
    }
}

pub const CONIFERS: [ConiferSpecies; 4] = [
    // Rocky Mountain Douglas fir: conical when young, the crown rounds with age; long
    // spreading branches, the lower ones drooping with upturned tips; 4 to 6 per whorl
    // plus internodal branches; needles 2 to 3 cm on all sides of the twig; thick, deeply
    // furrowed red-brown to grey bark; self-prunes in closed stands.
    ConiferSpecies {
        name: "Douglas fir",
        symbol: "PSMEG",
        form: MIXED_CONIFER,
        width: (0.432, 0.59),
        profile: (0.2405, 0.558),
        tip_slope: TIP_SLOPE,
        base: [0.42, 0.20, 0.08, 0.03],
        whorl_m: 0.45,
        per_whorl: (4, 6),
        angle_top: 42.0,
        angle_base: 2.0,
        droop: 0.10,
        upturn: 0.5,
        pendent: 0.25,
        missing: (0.46, 0.06),
        stubs: 0.35,
        dbh_over_h: 0.018,
        stems: (1, 1),
        card_m: 0.60,
        needle_m: 0.022,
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
        width: (0.391, 0.58),
        tip_slope: TIP_SLOPE,
        profile: (0.205, 0.766),
        base: [0.30, 0.10, 0.04, 0.02],
        whorl_m: 0.23,
        per_whorl: (4, 5),
        angle_top: 45.0,
        angle_base: -5.0,
        droop: 0.04,
        upturn: 0.3,
        pendent: 0.0,
        missing: (0.15, 0.04),
        stubs: 0.5,
        dbh_over_h: 0.020,
        stems: (1, 1),
        card_m: 0.65,
        needle_m: 0.052,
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
        width: (0.302, 0.55),
        profile: (0.137, 0.745),
        tip_slope: TIP_SLOPE,
        base: [0.30, 0.15, 0.06, 0.02],
        whorl_m: 0.30,
        per_whorl: (4, 6),
        angle_top: 32.0,
        angle_base: -10.0,
        droop: 0.16,
        upturn: 0.15,
        pendent: 0.1,
        missing: (0.12, 0.05),
        stubs: 0.9,
        dbh_over_h: 0.0157,
        stems: (1, 1),
        card_m: 0.50,
        needle_m: 0.018,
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
        width: (0.565, 0.49),
        tip_slope: TIP_SLOPE,
        profile: (0.16, 0.66),
        base: [0.26, 0.10, 0.04, 0.02],
        whorl_m: 0.35,
        per_whorl: (5, 7),
        angle_top: 42.0,
        angle_base: -30.0,
        droop: 0.12,
        upturn: 0.35,
        pendent: 0.7,
        missing: (0.15, 0.05),
        stubs: 0.7,
        dbh_over_h: 0.0182,
        stems: (1, 1),
        card_m: 0.50,
        needle_m: 0.024,
        bark: [0.16, 0.12, 0.10],
        furrow: 0.45,
        tint: [0.97, 1.0, 1.1],
    },
];

/// Conifers of dry, windy and rocky ground (proposed ADR 0250).
/// Numbers: docs/research/species/.
pub const DRY_CONIFERS: [ConiferSpecies; 3] = [
    // Pinus flexilis: short stout trunk, a broad open crown of long limbs that sweep up at their
    // ends, needles in fives crowded at the twig ends.
    ConiferSpecies {
        name: "limber pine",
        symbol: "PIFL2",
        form: MIXED_CONIFER,
        width: (0.187, 1.03),
        profile: (0.09, 0.52),
        tip_slope: 1.8,
        base: [0.45, 0.15, 0.05, 0.03],
        whorl_m: 0.34,
        per_whorl: (3, 5),
        angle_top: 50.0,
        angle_base: 0.0,
        droop: 0.05,
        upturn: 0.6,
        pendent: 0.0,
        missing: (0.30, 0.15),
        stubs: 0.8,
        dbh_over_h: 0.0249,
        stems: (1, 1),
        card_m: 0.5,
        needle_m: 0.040,
        bark: [0.120, 0.110, 0.090],
        furrow: 0.5,
        tint: [1.0, 1.0, 1.0],
    },
    ConiferSpecies {
        name: "Rocky Mountain juniper",
        symbol: "JUSC2",
        form: MIXED_CONIFER,
        width: (0.699, 0.495),
        profile: (0.20, 0.66),
        tip_slope: 1.2,
        base: [0.22, 0.05, 0.01, 0.01],
        whorl_m: 0.20,
        per_whorl: (2, 3),
        angle_top: 50.0,
        angle_base: 0.0,
        droop: 0.0,
        upturn: 0.4,
        pendent: 0.2,
        missing: (0.12, 0.05),
        stubs: 0.5,
        dbh_over_h: 0.032,
        stems: (1, 3),
        card_m: 0.4,
        needle_m: 0.018,
        bark: [0.15, 0.11, 0.085],
        furrow: 0.5,
        tint: [1.0, 1.0, 1.1],
    },
    ConiferSpecies {
        name: "Utah juniper",
        symbol: "JUOS",
        form: MIXED_CONIFER,
        width: (1.197, 0.315),
        profile: (0.18, 0.35),
        tip_slope: 3.0,
        base: [0.20, 0.05, 0.01, 0.01],
        whorl_m: 0.18,
        per_whorl: (2, 3),
        angle_top: 65.0,
        angle_base: 5.0,
        droop: 0.0,
        upturn: 0.4,
        pendent: 0.0,
        missing: (0.15, 0.08),
        stubs: 0.8,
        dbh_over_h: 0.034,
        stems: (1, 8),
        card_m: 0.4,
        needle_m: 0.020,
        bark: [0.20, 0.17, 0.14],
        furrow: 0.5,
        tint: [1.1, 1.0, 0.9],
    },
];

/// Archetypes per conifer species.
pub const VARIANTS: u32 = 4;

/// A standing dead conifer: the stem and broken branch stubs, no needles, weathered grey.
pub const SNAG: ConiferSpecies = ConiferSpecies {
    name: "snag",
    symbol: "SNAG",
    width: (0.055, 1.0),
    profile: (0.0, 0.7),
    base: [0.26, 0.17, 0.11, 0.05],
    whorl_m: 0.7,
    per_whorl: (2, 4),
    angle_top: 10.0,
    angle_base: -25.0,
    droop: 0.10,
    upturn: 0.1,
    missing: (0.55, 0.35),
    stubs: 0.9,
    bark: [0.17, 0.15, 0.13],
    ..CONIFERS[SUBALPINE_FIR as usize]
};

/// Crown radius of the variants over the species' median: a slim pole of a packed stand, a
/// stand tree, a broad open-grown tree, and a short bushy one (young or stunted). Open-grown
/// (judged): the FIA trees grew in stands; six photographed lone firs are 0.23 to 0.47 as wide as
/// tall and lone crowns in the Lake Blanche lidar wider still (crown-allometry.md).
pub const VARIANT_WIDTH: [f32; VARIANTS as usize] = [0.80, 1.0, 1.4, 1.15];

/// Largest crown radius and the live crown base's height (m) of a tree `h` m tall.
///
/// Radius: the FVS Utah crown width equations (Crookston 2005 as coded in FVS `cwcalc.f`, eq.
/// 20205, 01505, 01905, 09305) at the DBH, height, crown ratio, elevation and stand basal area of
/// the measured FIA trees of the Wasatch counties (2,682 Douglas fir, 1,310 white fir, 4,064
/// subalpine fir, 2,033 Engelmann spruce), then a power fit in height. The slim variant sits at the
/// 10th percentile around it. Base: uncompacted crown ratio of the same trees
/// (10 / 50 / 90%: Douglas fir 50 / 80 / 95, white fir 66 / 90 / 98, subalpine fir 65 / 85 / 99,
/// spruce 70 / 90 / 99). Table and scripts: docs/research/crown-allometry.md.
pub fn crown_dims(sp: &ConiferSpecies, variant: u32, h: f32) -> (f32, f32) {
    let v = (variant % VARIANTS) as usize;
    // Utah junipers under 2.3 m are no wider than tall.
    let w = if v == 3 && sp.symbol == "JUOS" { 0.75 } else { VARIANT_WIDTH[v] };
    ((sp.width.0 * h.powf(sp.width.1) * w).min(4.0), sp.base[v] * h)
}

/// Crown radius over its largest at `z` (0 crown base, 1 top): the beta curve
/// z^a (1 - z)^b / max. Real crowns are bullets, not cones: subalpine fir is widest at 0.15 of its
/// crown and still 0.8 of that at half height (a cone: 0.5). Douglas fir: Ferrarese, Affleck and
/// Seielstad 2015 (Silva Fennica 49(1) 1106, table 2, terrestrial lidar). Subalpine fir: their
/// curve and the silhouettes of 6 whole photographed crowns (layer README) fitted together; the
/// two agree within 0.1. No measurement was found for the other two: both take the subalpine
/// fir's (judged).
pub fn outline(sp: &ConiferSpecies, z: f32) -> f32 {
    let (a, b) = sp.profile;
    let z = z.clamp(0.0, 1.0);
    let top = a / (a + b);
    let f = |z: f32| z.powf(a) * (1.0 - z).powf(b);
    f(z.max(0.02)) / f(top)
}

/// Share of its height a snag of each variant still stands at (its top has snapped off).
pub const SNAG_TOP: [f32; 4] = [0.95, 0.74, 0.86, 0.6];

/// Crown radius gained per metre below the tip, at most. The beta curve is blunt at the very top
/// (0.8 m wide a metre under a Douglas fir's tip, within its 0.26 m error), where the last years'
/// side shoots are shorter than the leader and rise. Judged, and what the photographed firs show
/// (0.3 to 0.5). It makes young crowns cones and leaves tall ones their pointed leader.
pub const TIP_SLOPE: f32 = 0.4;

/// Crown radius (m) at relative crown height `z` of a crown `r_max` wide and `len` long. Twin in
/// shaders/spires.slang.
pub fn crown_radius(sp: &ConiferSpecies, r_max: f32, len: f32, z: f32) -> f32 {
    (r_max * outline(sp, z)).min(sp.tip_slope * (1.0 - z).max(0.0) * len)
}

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
pub const NEEDLE_CALIB: [f32; 3] = [1.02, 0.47, 0.42];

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
    let sp = kind(species);
    let f = &sp.form;
    let mut rng = Rng::new([crate::LAYER_ID as u32, 0x4e45_4152 ^ species as u32, variant, crate::GENERATOR_VERSION]);
    let h = form_height(f);
    // Crown radius at relative height t; the widest whorl sets the outline.
    let (r_max, base) = crown_dims(sp, variant, h);
    let radius_at = |t: f32| crown_radius(sp, r_max, h - base, t);

    // Stem: a slight lean and sweep (wind, slope creep), per variant.
    let lean = rng.range(0.0, 0.05);
    let lean_az = rng.range(0.0, std::f32::consts::TAU);
    let sweep = rng.range(-0.02, 0.02);
    let r_dbh = 0.5 * sp.dbh_over_h * h;
    let stem_at = |z: f32| -> Vec3 {
        let t = z / h;
        Vec3::new(lean_az.cos(), lean_az.sin(), 0.0) * (lean * z + sweep * h * t * t) + Vec3::Z * z
    };
    let top = if species == SNAG_KIND { SNAG_TOP[(variant % VARIANTS) as usize] } else { 1.0 };
    let n_stem = 12;
    let stem = Branch {
        pts: (0..=n_stem).map(|k| stem_at(top * h * k as f32 / n_stem as f32)).collect(),
        radii: (0..=n_stem).map(|k| r_dbh * (1.3 - 1.25 * top * k as f32 / n_stem as f32).max(0.01) + if k == 0 { 0.4 * r_dbh } else { 0.0 }).collect(),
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
    while z < top * h - 0.3 {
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
    if top == 1.0 {
        branches.push(bend(stem_at(h - 0.6), Vec3::Z, 0.6, 0.015, 0.004, 0.0, 0.0, &mut rng));
        shoots.push((branches.len() - 1, 0.0));
    }

    // Needle sprays along the shoots, to the crown's shoot area. Each spray is a crossed pair
    // of cards sharing the shoot axis (so no spray vanishes edge-on), half as many pairs.
    // The index is per top-view area of a crown 2.5 times as long as wide; a slimmer spire has
    // more surface per top view and gets shoots in proportion, and so does a bullet over a cone
    // (mean outline over a cone's 0.5).
    let full = (0..20).map(|k| outline(sp, (k as f32 + 0.5) / 20.0)).sum::<f32>() / 10.0;
    let crown_area = std::f32::consts::PI * r_max * r_max * ((h - base) / (5.0 * r_max)).max(1.0) * full;
    let card = sp.card_m;
    let shoot_index = std::env::var("STW_SHOOT_INDEX").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(CROWN_SHOOT_INDEX);
    let live = if species == SNAG_KIND { 0.0 } else { 1.0 };
    let n_cards = (live * shoot_index * crown_area / (2.0 * spray_coverage(sp.needle_m / card) * card * card)).round() as usize;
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
    let half = 0.5 * (h - base);
    let crown_c = stem_at(base + half);
    let crown_r = Vec3::new(r_max, r_max, half);
    let volume = 4.0 / 3.0 * std::f32::consts::PI * r_max * r_max * half;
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

/// All conifer archetypes, by [`kind`]: index = species * VARIANTS + variant. Grown once
/// per process (about 2.5 s; pure functions of species and variant) and cloned after that,
/// so an app that rebuilds its engine for a new date does not grow them again
/// (time-slider-0004).
pub fn library() -> Vec<Archetype> {
    static LIBRARY: std::sync::OnceLock<Vec<Archetype>> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(|| (0..KINDS).flat_map(|s| (0..VARIANTS).map(move |v| grow_conifer(s, v))).collect()).clone()
}

/// Placement radius of the near conifers around trees-broadleaf's anchor (m): the outer
/// handover distance plus the farthest a camera gets from its anchor cell's centre (level 14,
/// about 430 m), plus 70 m spare.
pub const PLACE_RADIUS_M: f64 = 1_500.0;

/// Terrain's land albedo (linear rgb) at a unit geodetic normal, if any.
pub type AlbedoFn = Arc<dyn Fn(DVec3) -> Option<[f32; 3]> + Send + Sync>;

/// Whether another layer owns the canopy at a point (ECEF, m).
pub type TakenFn = Arc<dyn Fn(DVec3) -> bool + Send + Sync>;

/// The data and seeds the tree map is decided from ([`crate::map`]).
pub struct NearPlacement {
    pub field: Arc<CommunityField>,
    pub forms: Vec<[f32; 4]>,
    pub octaves: Vec<(u32, f32, OctaveSeed3)>,
    pub crown_seed: [u32; 3],
    pub height_key: HeightKeyFn,
    pub albedo: AlbedoFn,
    pub rock: Option<RockFn>,
    /// Ground (ECEF) whose canopy another layer draws, e.g. the foothill thickets of `shrubs`
    /// (ADR 0095): no tree there at any distance, except on rock.
    pub taken: Option<TakenFn>,
}

impl NearPlacement {
    /// The map's trees as trees-broadleaf extra trees (ADR 0026 decision 1, ADR 0090).
    pub fn extra_trees(self: Arc<Self>, radius_m: f64, fade_m: [f64; 2]) -> ExtraTrees {
        let place: ExtraPlaceFn = Arc::new(move |lat, lon, r| {
            self.trees_around(lat, lon, r)
                .into_iter()
                .map(|(base, t)| ExtTree {
                    base,
                    archetype: crate::shoots::archetype_of(t.species as u32, t.variant as u32, t.height_m),
                    height_m: t.height_m,
                    yaw: (t.hash & 0xff) as f32 / 256.0 * std::f32::consts::TAU,
                    seed: t.hash,
                    fade_u: (t.fade as f32 + 0.5) / 256.0,
                })
                .collect()
        });
        ExtraTrees { archetypes: crate::shoots::library().iter().map(|t| t.arch.clone()).collect(), optics: (0..KINDS).map(|k| optics(kind(k))).collect(), place, radius_m, fade_m, applied: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CROWN_CELL_M;
    use stw_procgen_core::noise::pcg3d;

    /// The engine's conifers carry the measured numbers of the species' forms
    /// (docs/research/species/). Spruce keeps its older width until a blind pair decides.
    #[test]
    fn forms_match() {
        use crate::forms::*;
        macro_rules! same {
            ($k:expr, $f:expr) => {
                let (e, f) = (kind($k), &$f);
                assert_eq!(e.symbol, f.symbol);
                assert_eq!((e.profile, e.base, e.whorl_m, e.per_whorl), (f.profile, f.base, f.whorl_m, f.per_whorl), "{}", e.name);
                assert_eq!((e.angle_top, e.angle_base, e.missing, e.needle_m), (f.angle_top, f.angle_base, f.missing, f.needle_m), "{}", e.name);
                assert!((e.dbh_over_h - f.dbh_over_h).abs() < 0.0005, "{}", e.name);
                assert!(e.symbol == "PIEN" || e.width == f.width, "{}", e.name);
            };
        }
        same!(0, douglas_fir::KIND);
        same!(1, white_fir::KIND);
        same!(2, subalpine_fir::KIND);
        same!(3, engelmann_spruce::KIND);
        same!(LIMBER_PINE, limber_pine::KIND);
        same!(ROCKY_JUNIPER, junipers::KIND_ROCKY);
        same!(UTAH_JUNIPER, junipers::KIND_UTAH);
    }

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

    /// Crown width over height of the measured Wasatch trees (10th and 90th percentile, FIA with
    /// the FVS Utah equations, docs/research/crown-allometry.md).
    #[test]
    fn crowns_have_the_measured_width() {
        let bins = [3.5f32, 6.5, 10.0, 14.0, 18.0, 22.5];
        let lo_hi: [[(f32, f32); 6]; 4] = [
            [(0.391, 0.634), (0.305, 0.553), (0.260, 0.429), (0.216, 0.397), (0.209, 0.353), (0.186, 0.32)],
            [(0.336, 0.542), (0.304, 0.466), (0.243, 0.380), (0.207, 0.329), (0.188, 0.294), (0.165, 0.266)],
            [(0.272, 0.443), (0.222, 0.338), (0.180, 0.261), (0.148, 0.221), (0.133, 0.203), (0.124, 0.182)],
            [(0.458, 0.743), (0.362, 0.551), (0.281, 0.449), (0.231, 0.360), (0.200, 0.323), (0.185, 0.287)],
        ];
        for (sp, rows) in CONIFERS.iter().zip(&lo_hi) {
            for (&h, &(lo, hi)) in bins.iter().zip(rows) {
                let w = |v: u32| 2.0 * crown_dims(sp, v, h).0 / h;
                assert!(w(1) > lo && w(1) < hi, "{} {h} m: {} not in {lo} to {hi}", sp.name, w(1));
                assert!(w(0) > 0.88 * lo && w(2) > w(1) && w(2) < 1.25 * hi, "{} {h} m: {} to {} against {lo} to {hi}", sp.name, w(0), w(2));
            }
        }
    }

    /// Ferrarese et al. 2015: widest at 0.15 (subalpine fir) and 0.30 (Douglas fir) of the crown,
    /// 0.80 and 0.93 of that at half height, a point at the top.
    #[test]
    fn crowns_are_bullets_not_cones() {
        for (s, widest, half) in [(SUBALPINE_FIR, 0.155, 0.794), (DOUGLAS_FIR, 0.301, 0.938)] {
            let sp = &CONIFERS[s as usize];
            let z = (0..=1000).map(|k| k as f32 / 1000.0).max_by(|a, b| outline(sp, *a).total_cmp(&outline(sp, *b))).unwrap();
            assert!((z - widest).abs() < 0.01, "{} widest at {z}", sp.name);
            assert!((outline(sp, 0.5) - half).abs() < 0.01, "{} at half height {}", sp.name, outline(sp, 0.5));
            assert!((outline(sp, z) - 1.0).abs() < 1e-4 && outline(sp, 1.0) == 0.0);
            // A tall crown keeps the measured outline below its tip; a sapling is a cone.
            let share = |h: f32, z: f32| {
                let (r, base) = crown_dims(sp, 1, h);
                crown_radius(sp, r, h - base, z) / (r * outline(sp, z))
            };
            assert!(share(18.0, 0.6) == 1.0 && share(18.0, 0.995) < 1.0 && share(2.5, 0.7) < 0.92, "{}: {} {} {}", sp.name, share(18.0, 0.6), share(18.0, 0.995), share(2.5, 0.7));
        }
    }

    /// The traced spires' tables are this file's (rule 4).
    #[test]
    fn spires_share_the_outline() {
        let src = include_str!("../shaders/spires.slang");
        let table = |name: &str| -> Vec<f32> {
            let line = src.lines().find(|l| l.contains(&format!(" {name}["))).unwrap();
            let body = &line[line.find('{').unwrap()..line.find("};").unwrap()];
            body.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|t| t.contains('.')).map(|t| t.parse().unwrap()).collect()
        };
        let (ol, base) = (table("OUTLINE"), table("CROWN_BASE"));
        let tip = table("TIP_SLOPE");
        for (k, sp) in (0..KINDS).map(|k| (k as usize, kind(k))) {
            assert_eq!(tip[k], sp.tip_slope, "{}", sp.name);
            assert_eq!(base[4 * k..4 * k + 4], sp.base, "{}", sp.name);
            assert_eq!((ol[3 * k], ol[3 * k + 1]), sp.profile, "{}", sp.name);
            let z = 0.4f32;
            assert!((z.powf(ol[3 * k]) * (1.0 - z).powf(ol[3 * k + 1]) * ol[3 * k + 2] - outline(sp, z)).abs() < 1e-3);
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

    /// The crown stays inside the spire the stand draws for it (with the sprays' reach) and
    /// the tree has its form's height (rule 4).
    #[test]
    fn crowns_fit_the_stand_form() {
        for s in 0..CONIFERS.len() as u8 {
            for v in 0..VARIANTS {
                let a = grow_conifer(s, v);
                let f = &CONIFERS[s as usize].form;
                let r = crown_dims(&CONIFERS[s as usize], v, form_height(f)).0;
                let pts = a.leaves[0].vertices.iter().map(|x| Vec3::from_array(x.pos));
                let (mut rmax, mut zmax) = (0.0f32, 0.0f32);
                for p in pts {
                    rmax = rmax.max(p.truncate().length());
                    zmax = zmax.max(p.z);
                }
                // 0.6 m of spray, and the stem leans off the origin by up to 0.05 h
                assert!(rmax < 1.2 * r + 0.6 + 0.025 * form_height(f) && rmax > 0.7 * r, "{} v{v}: crown reach {rmax} vs {r}", CONIFERS[s as usize].name);
                assert!((zmax - form_height(f)).abs() < 1.0, "{} v{v}: top {zmax} vs {}", CONIFERS[s as usize].name, form_height(f));
                assert!(a.leaves[0].triangles() > 800 && a.bark[0].triangles() > 500, "{} v{v}: {} spray, {} bark triangles", CONIFERS[s as usize].name, a.leaves[0].triangles(), a.bark[0].triangles());
            }
        }
    }
}
