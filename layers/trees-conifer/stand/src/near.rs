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

use glam::Vec3;
use stw_trees_broadleaf::grow::{Archetype, CARD_KEEP, LODS, MIN_RADIUS, Mesh, Rng, Vertex};
use stw_trees_broadleaf::species::LeafShape;
use stw_trees_broadleaf::SpeciesOptics;

use crate::{Form, MIXED_CONIFER, SPRUCE_FIR};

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
    /// Spray card edge (m) and spray length over the card edge.
    pub card_m: f32,
    pub spray_len: f32,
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
        whorl_m: 0.65,
        per_whorl: (4, 6),
        angle_top: 35.0,
        angle_base: -12.0,
        droop: 0.10,
        upturn: 0.5,
        pendent: 0.25,
        missing: (0.22, 0.06),
        stubs: 0.35,
        dbh_over_h: 0.022,
        card_m: 0.42,
        spray_len: 0.48,
        bark: [0.17, 0.12, 0.09],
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
        whorl_m: 0.55,
        per_whorl: (4, 5),
        angle_top: 30.0,
        angle_base: -2.0,
        droop: 0.04,
        upturn: 0.3,
        pendent: 0.0,
        missing: (0.15, 0.04),
        stubs: 0.5,
        dbh_over_h: 0.020,
        card_m: 0.46,
        spray_len: 0.52,
        bark: [0.30, 0.29, 0.27],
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
        whorl_m: 0.38,
        per_whorl: (4, 6),
        angle_top: 30.0,
        angle_base: -20.0,
        droop: 0.16,
        upturn: 0.15,
        pendent: 0.1,
        missing: (0.12, 0.05),
        stubs: 0.9,
        dbh_over_h: 0.020,
        card_m: 0.34,
        spray_len: 0.45,
        bark: [0.34, 0.33, 0.31],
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
        whorl_m: 0.45,
        per_whorl: (5, 7),
        angle_top: 25.0,
        angle_base: -25.0,
        droop: 0.12,
        upturn: 0.35,
        pendent: 0.7,
        missing: (0.15, 0.05),
        stubs: 0.7,
        dbh_over_h: 0.021,
        card_m: 0.36,
        spray_len: 0.5,
        bark: [0.22, 0.15, 0.13],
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

/// Mean opaque fraction of a needle-spray card: the broadleaf shader's `leaf_mask` with
/// shape `Needles` (round window, 2 x 2 grid at spray length 0.45 to 0.52). PLACEHOLDER
/// until measured with a twin of the mask, as broadleaf did for its shapes.
pub const SPRAY_COVERAGE: f32 = 0.30;

/// Tree height (m) of a form: crown top above ground.
pub fn form_height(f: &Form) -> f32 {
    f.hc + f.b
}

/// Stand optics of a conifer species for the broadleaf pass.
pub fn optics(sp: &ConiferSpecies) -> SpeciesOptics {
    let f = &sp.form;
    SpeciesOptics {
        leaf_refl: std::array::from_fn(|c| f.leaf_r[c] * sp.tint[c]),
        leaf_trans: std::array::from_fn(|c| f.leaf_t[c] * sp.tint[c]),
        leaf: LeafShape::Needles,
        leaf_len: sp.spray_len,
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
            let r0 = (0.012 + 0.018 * len).min(0.6 * r_stem);
            let droop = sp.droop * (1.0 - t) * 2.0;
            let b = bend(stem_at(z) + dir * r_stem, dir, len, r0, r0 * 0.25, droop, sp.upturn * (1.0 - t), &mut rng);
            branches.push(b);
            let bi = branches.len() - 1;
            shoots.push((bi, 0.35));
            // Side shoots, alternating, in the branch's plane or hanging below it.
            let m = ((len / 0.3) as u32).clamp(1, 10);
            for j in 0..m {
                let tj = 0.2 + 0.7 * (j as f32 + rng.range(0.0, 0.6)) / m as f32;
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

    // Needle sprays along the shoots, to the crown's shoot area.
    let crown_area = std::f32::consts::PI * r_max * r_max;
    let card = sp.card_m;
    let n_cards = (CROWN_SHOOT_INDEX * crown_area / (SPRAY_COVERAGE * card * card)).round() as usize;
    let lens: Vec<f32> = shoots.iter().map(|&(bi, t0)| (1.0 - t0) * branches[bi].pts.windows(2).map(|w| (w[1] - w[0]).length()).sum::<f32>()).collect();
    let total: f32 = lens.iter().sum();
    let mut cards: Vec<(Vec3, Vec3, Vec3, u32)> = Vec::with_capacity(n_cards);
    for _ in 0..n_cards {
        let mut x = rng.f() * total;
        let mut pick = 0;
        for (i, l) in lens.iter().enumerate() {
            if x < *l {
                pick = i;
                break;
            }
            x -= l;
        }
        let (bi, t0) = shoots[pick];
        let (p, d) = point_at(&branches[bi], t0 + (1.0 - t0) * rng.f());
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
            let nrm = u.cross(v).to_array();
            let vx = |a: f32, b: f32| Vertex { pos: (c + u * (a * s) + v * (b * s)).to_array(), nrm, uv: [0.5 + 0.5 * a, 0.5 + 0.5 * b], meta: hash };
            append(m, &[vx(-1.0, -1.0), vx(1.0, -1.0), vx(1.0, 1.0), vx(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3]);
        }
    }

    // Crown spheroid of the form (self-shadowing in the broadleaf shader); extinction from
    // the shoot area density over the spheroid's volume, clumping 0.7 as broadleaf.
    let crown_c = Vec3::new(0.0, 0.0, f.hc) + stem_at(f.hc) - Vec3::Z * f.hc;
    let crown_r = Vec3::new(f.r, f.r, f.b);
    let volume = 4.0 / 3.0 * std::f32::consts::PI * f.r * f.r * f.b;
    let shoot_area = cards.len() as f32 * SPRAY_COVERAGE * card * card;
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

/// All conifer archetypes, species-major: index = species * VARIANTS + variant.
pub fn library() -> Vec<Archetype> {
    (0..CONIFERS.len() as u8).flat_map(|s| (0..VARIANTS).map(move |v| grow_conifer(s, v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
