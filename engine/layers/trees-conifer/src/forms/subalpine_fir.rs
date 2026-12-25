//! Subalpine fir (*Abies lasiocarpa* var. *bifolia*, ABLA) in the Wasatch: what the near conifer
//! entry cannot say alone. Stem groups made by layering, bough set, cone crop, needles.
//! Numbers, sources and wiring: docs/research/species/subalpine-fir.md.
//!
//! Pure functions of (integer address, seed), `std` only. How many stems, which kind and which
//! crop come from integer hashes and integer inputs; floats only place and size them.

use std::f32::consts::{PI, TAU};

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

/// The species' record. Differs from the engine of 2026-12-24 in bough angles, sag, needle size,
/// needles per metre and transmittance; the table gives the source of each field.
pub const KIND: ConiferKind = ConiferKind {
    name: "subalpine fir",
    symbol: "ABLA",
    height_m: (8.8, 14.0, 22.6),
    belt_m: (2_100.0, 2_410.0, 2_920.0, 3_500.0),
    width: (0.302, 0.55),
    profile: (0.137, 0.745),
    tip_slope: 0.4,
    base: [0.30, 0.15, 0.06, 0.02],
    whorl_m: 0.30,
    per_whorl: (4, 6),
    angle_top: 32.0,
    angle_base: -10.0,
    missing: (0.12, 0.05),
    stubs: 0.9,
    dbh_over_h: 0.0157,
    stems: (1, 3),
    sag: 0.25,
    lift: 0.40,
    spacing: 0.043,
    hang: 0.05,
    live_m: 1.7,
    needle_m: 0.018,
    needle_w_m: 0.0014,
    needles_per_m: 2020.0,
    needle_deg: 55.0,
    comb: 0.75,
    round: 0.0,
    needle_refl: [0.054, 0.075, 0.034],
    needle_under: [0.064, 0.090, 0.064],
    needle_trans: [0.017, 0.025, 0.000],
    bark: [0.172, 0.165, 0.150],
    bark_inner: [0.115, 0.095, 0.075],
    twig: [0.17, 0.135, 0.095],
    cone: [0.060, 0.045, 0.075],
    furrow_m: 0.004,
    cone_m: 0.075,
    cone_up: 1.0,
};
/// One-sided needle area per metre of sun shoot (m).
pub const NEEDLE_AREA_PER_M: f32 = 0.0334;

fn hash(a: [u32; 2], seed: u32, c: u32) -> u32 {
    let mut h = a[0].wrapping_mul(73_856_093) ^ a[1].wrapping_mul(19_349_663) ^ seed.wrapping_mul(0x9e37_79b9) ^ c.wrapping_mul(0x85eb_ca6b);
    for m in [0x7feb_352d, 0x846c_a68b] {
        h = (h ^ (h >> 16)).wrapping_mul(m);
    }
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// Closed stand: layering is of minor importance.
    Forest,
    /// Meadow edge, glade, avalanche path side: boughs to the ground take root.
    Open,
    /// Treeline ecotone: clonal tree island.
    Island,
    /// Wind-swept upper limit: krummholz mat.
    Mat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The tree of the map, at the origin (forest and open sites).
    Leader,
    /// A second tall stem touching it.
    Codominant,
    /// Young stem at the foot of the group.
    Skirt,
    /// Rooted branch grown upright, in an island or mat.
    Layer,
    /// Stem that has escaped above a mat: boughs on the lee side only ([`flag_reach`]).
    Flag,
}

/// One stem; x is downwind, y across (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub x: f32,
    pub y: f32,
    pub height: f32,
    pub radius: f32,
    pub role: Role,
    pub seed: u32,
}

/// Tall stems of a group, by hash % 20.
const TALL_FOREST: [u8; 20] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3];
const TALL_OPEN: [u8; 20] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 4];
/// Young stems over 1.4 m at its foot, by hash % 10.
const SKIRT_FOREST: [u8; 10] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 4];
const SKIRT_OPEN: [u8; 10] = [1, 2, 2, 3, 4, 4, 5, 6, 7, 9];
/// Stems of a tree island (9 to over 120) and stems per m2 (1.8 +- 1.2).
const ISLAND_N: [u8; 16] = [9, 11, 13, 15, 17, 20, 23, 27, 31, 36, 42, 49, 58, 70, 90, 120];
const ISLAND_PER_M2: [f32; 8] = [0.6, 0.9, 1.1, 1.4, 1.7, 2.0, 2.6, 4.1];
/// Stems per m2 of a mat (0.5 +- 0.4); it has 2 to 18.
const MAT_PER_M2: [f32; 8] = [0.15, 0.2, 0.25, 0.3, 0.45, 0.6, 0.85, 1.2];

pub fn crown_radius(h: f32) -> f32 {
    KIND.radius_m(h)
}

/// The stems of the group at `addr`, tallest first, so a far view may keep only the first few.
/// `top` is the height (m) of its tallest stem; `windy` stretches an island downwind.
pub fn group(addr: [u32; 2], seed: u32, site: Site, top: f32, windy: bool) -> Vec<Stem> {
    let h = |c: u32| hash(addr, seed, c);
    let mut out = Vec::new();
    match site {
        Site::Forest | Site::Open => {
            let open = site == Site::Open;
            let tall = if open { TALL_OPEN } else { TALL_FOREST }[h(1) as usize % 20];
            let skirt = if open { SKIRT_OPEN } else { SKIRT_FOREST }[h(2) as usize % 10];
            let r0 = crown_radius(top);
            out.push(Stem { x: 0.0, y: 0.0, height: top, radius: r0, role: Role::Leader, seed: h(3) });
            let turn = TAU * unit(h(4));
            for k in 1..tall as u32 {
                let c = 16 * k;
                // Layers root about 1 m from their mother.
                let (r, a) = (0.6 + 0.9 * unit(h(c)), turn + 2.4 * k as f32 + 0.8 * (unit(h(c + 1)) - 0.5));
                let height = top * (0.70 + 0.27 * unit(h(c + 2)));
                out.push(Stem { x: r * a.cos(), y: r * a.sin(), height, radius: 0.85 * crown_radius(height), role: Role::Codominant, seed: h(c + 3) });
            }
            for k in 0..skirt as u32 {
                let c = 1000 + 16 * k;
                // Around the edge of the leader's crown, more on one side.
                let r = r0 * (0.65 + 0.75 * unit(h(c))) + 0.3;
                let a = turn + 2.399_963 * k as f32 + 1.2 * (unit(h(c + 1)) - 0.5);
                // Sapling heights 10 / 50 / 90%: 2.4 / 3.7 / 6.7 m.
                let height = (2.1 + 2.9 * unit(h(c + 2)) + 3.6 * unit(h(c + 2)).powi(5)).min(0.55 * top);
                out.push(Stem { x: r * a.cos(), y: r * a.sin(), height, radius: crown_radius(height), role: Role::Skirt, seed: h(c + 3) });
            }
        }
        Site::Island => {
            let n = ISLAND_N[h(1) as usize % 16] as u32;
            let density = ISLAND_PER_M2[h(2) as usize % 8];
            let ratio = if windy { 1.6 + 1.6 * unit(h(3)) } else { 1.0 + 0.3 * unit(h(3)) };
            let b = (n as f32 / density / (PI * ratio)).sqrt();
            let phase = TAU * unit(h(4));
            for k in 0..n {
                let c = 16 * (k + 1);
                let r = ((k as f32 + 0.2 + 0.6 * unit(h(c))) / n as f32).sqrt();
                let a = phase + 2.399_963 * k as f32;
                let (u, v) = (r * a.cos(), r * a.sin());
                // Sheltered: tallest in the middle. Wind-swept: a wedge, low edge to windward.
                let form = if windy { (0.22 + 0.78 * smooth((u + 1.0) / 1.3)) * (1.0 - 0.45 * v * v) } else { 1.0 - 0.62 * r * r };
                let height = (top * form * (0.80 + 0.20 * unit(h(c + 1)))).max(0.4);
                let radius = (crown_radius(height) * 0.8).min(0.9 / density.sqrt() + 0.15);
                out.push(Stem { x: u * b * ratio, y: v * b, height, radius, role: Role::Layer, seed: h(c + 2) });
            }
        }
        Site::Mat => {
            let n = 2 + h(1) % 17;
            let density = MAT_PER_M2[h(2) as usize % 8];
            // A fan, its point to windward: half-width grows as 0.45 of the length run.
            let len = (n as f32 / density / 0.45).sqrt();
            let flagged = h(3) % 3 == 0;
            for k in 0..n {
                let c = 16 * (k + 1);
                let s = ((k as f32 + 0.2 + 0.6 * unit(h(c))) / n as f32).sqrt();
                let y = (2.0 * unit(h(c + 1)) - 1.0) * 0.45 * s * len;
                let mut stem = Stem { x: (s - 0.67) * len, y, height: top * (0.45 + 0.55 * s) * (0.85 + 0.15 * unit(h(c + 2))), radius: 0.62 / density.sqrt(), role: Role::Layer, seed: h(c + 3) };
                if flagged && k + 1 == n {
                    stem.height = top * (2.0 + 1.5 * unit(h(c + 4)));
                    stem.radius = crown_radius(stem.height);
                    stem.role = Role::Flag;
                }
                out.push(stem);
            }
        }
    }
    out.sort_by(|a, b| b.height.total_cmp(&a.height).then(a.seed.cmp(&b.seed)));
    out
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mean plan area of a forest or open group over its leader's own crown (pi r^2), by leader
/// height: a far view that draws one crown per group widens its radius by the square root.
/// Raster means of [`group`]; the test holds them within 3%.
pub const AREA_HEIGHTS: [f32; 3] = [10.0, 15.0, 20.0];
pub const AREA_FOREST: [f32; 3] = [1.478, 1.332, 1.244];
pub const AREA_OPEN: [f32; 3] = [2.226, 1.864, 1.642];
/// Mean plan area (m2) of an island with a 4 m top and of a 0.6 m mat.
pub const AREA_ISLAND_4M: f32 = 16.2;
pub const AREA_MAT: f32 = 26.9;

/// Direction (radians above horizontal) of a live bough at `t` of its length (0 stem, 1 tip), at
/// relative crown height `z`, `len` m long: the mean of shoots.rs `bough` with this file's habit.
pub fn bough_angle(z: f32, len: f32, t: f32) -> f32 {
    bough_angle_of([KIND.angle_base, KIND.angle_top, KIND.sag, KIND.lift], z, len, t)
}

fn bough_angle_of([base, top, sag, lift]: [f32; 4], z: f32, len: f32, t: f32) -> f32 {
    let low = 1.0 - z;
    let (sag, lift) = (sag * low * (len / 1.6).min(1.4), lift * low);
    let e = ((t - 0.5) / 0.5).max(0.0);
    (base + (top - base) * z.powf(0.8)).to_radians() - sag * (1.0 - (1.0 - t) * (1.0 - t)) + (sag + lift) * e * e
}

/// Bough length factor of a wind-shaped stem: `z` m above ground, `snow` m of winter snow, `off`
/// the bough's azimuth from downwind (rad). Full under the snow, none to windward in the abrasion
/// zone just above it, recovering higher up.
pub fn flag_reach(z: f32, snow: f32, off: f32) -> f32 {
    let above = z - snow;
    if above <= 0.0 {
        return 1.0;
    }
    let harm = 1.0 - 0.6 * smooth((above - 1.0) / 2.5);
    let lee = 0.5 + 0.5 * off.cos();
    1.0 - harm * (1.0 - smooth((lee - 0.35) / 0.5))
}

/// Cones on a tree `height_dm` decimetres tall in `year`. `region` is the address of a cell of a
/// few km: neighbours bear together, a good crop every third year.
pub fn cones(addr: [u32; 2], region: [u32; 2], seed: u32, year: u32, height_dm: u32) -> u32 {
    const GOOD: [u32; 8] = [6, 14, 22, 32, 45, 62, 85, 130];
    const POOR: [u32; 8] = [0, 0, 0, 0, 0, 1, 3, 8];
    if height_dm < 15 {
        return 0;
    }
    let good = (year.wrapping_add(hash(region, seed, 71))).is_multiple_of(3);
    let n = if good { GOOD } else { POOR }[hash(addr, seed ^ year.wrapping_mul(0x9e37_79b9), 72) as usize % 8];
    // Most seed comes from the dominant trees.
    n * height_dm.min(120) / 120
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// Height over the tree's, azimuth (rad), distance from the stem over the crown radius there.
    pub z: f32,
    pub az: f32,
    pub out: f32,
    /// m; the axis points up.
    pub length: f32,
    pub width: f32,
}

pub fn cone(addr: [u32; 2], seed: u32, k: u32) -> Cone {
    let h = |c: u32| unit(hash(addr, seed, 5000 + 8 * k + c));
    Cone { z: 0.80 + 0.18 * h(0), az: TAU * h(1), out: 0.25 + 0.55 * h(2), length: 0.05 + 0.05 * 0.5 * (h(3) + h(4)), width: 0.030 + 0.005 * h(5) }
}

/// Share of a cone still standing on day `doy`: it falls apart on the tree while the seed is shed.
pub fn cone_left(doy: u32) -> f32 {
    smooth((doy as f32 - 170.0) / 40.0) * (1.0 - smooth((doy as f32 - 258.0) / 42.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needle {
    pub length: f32,
    pub width: f32,
    /// Angle from the twig, and position around it above its horizontal plane (rad, below if < 0).
    pub open: f32,
    pub rise: f32,
}

/// Needle `j` of a sun shoot: attached all round, swept to the upper side.
pub fn needle(addr: [u32; 2], seed: u32, j: u32) -> Needle {
    let h = |c: u32| unit(hash(addr, seed, 90_000 + 8 * j + c));
    Needle { length: 0.011 + 0.014 * h(0).powf(1.8), width: 0.001_25 + 0.000_25 * h(1), open: 0.75 + 0.45 * h(2), rise: if hash(addr, seed, 90_004 + 8 * j) % 16 == 0 { -0.3 * h(3) } else { 0.15 + 1.35 * h(3) } }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 2_000;

    fn all(site: Site, top: f32, windy: bool) -> Vec<Vec<Stem>> {
        seeded(11, site, top, windy)
    }

    fn seeded(seed: u32, site: Site, top: f32, windy: bool) -> Vec<Vec<Stem>> {
        // Mat areas are skewed (thin mats are large): 2,000 groups leave 2% noise in their mean.
        let n = if site == Site::Mat { 10 * N } else { N };
        (0..n).map(|k| group([k, k * 7 + 3], seed, site, top, windy)).collect()
    }

    /// Plan area covered by the crowns (m2), counted on a grid.
    fn area(g: &[Stem]) -> f32 {
        let step = 0.1;
        let lo = g.iter().fold([f32::MAX; 2], |m, s| [m[0].min(s.x - s.radius), m[1].min(s.y - s.radius)]);
        let hi = g.iter().fold([f32::MIN; 2], |m, s| [m[0].max(s.x + s.radius), m[1].max(s.y + s.radius)]);
        let (nx, ny) = (((hi[0] - lo[0]) / step) as usize + 1, ((hi[1] - lo[1]) / step) as usize + 1);
        let mut hit = 0;
        for i in 0..nx * ny {
            let (x, y) = (lo[0] + ((i % nx) as f32 + 0.5) * step, lo[1] + ((i / nx) as f32 + 0.5) * step);
            hit += g.iter().any(|s| (s.x - x).powi(2) + (s.y - y).powi(2) < s.radius * s.radius) as usize;
        }
        hit as f32 * step * step
    }

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let v: Vec<f32> = v.collect();
        v.iter().sum::<f32>() / v.len() as f32
    }

    #[test]
    fn same_address_same_group() {
        assert_eq!(all(Site::Open, 15.0, false), all(Site::Open, 15.0, false));
        assert_ne!(group([1, 2], 3, Site::Island, 4.0, true), group([1, 2], 4, Site::Island, 4.0, true));
    }

    #[test]
    fn counts_and_density_match_the_table() {
        let count = |g: &[Stem], r: Role| g.iter().filter(|s| s.role == r).count() as f32;
        for (site, multi, skirt) in [(Site::Forest, 0.30, 1.3), (Site::Open, 0.50, 4.3)] {
            let g = all(site, 15.0, false);
            let m = mean(g.iter().map(|g| (count(g, Role::Codominant) > 0.0) as u32 as f32));
            let s = mean(g.iter().map(|g| count(g, Role::Skirt)));
            assert!((m - multi).abs() < 0.04, "{site:?} groups with a second stem {m}");
            assert!((s - skirt).abs() < 0.15, "{site:?} skirt {s}");
            assert!(g.iter().all(|g| g[0].role == Role::Leader && g[0].x == 0.0));
        }
        let g = all(Site::Island, 4.0, true);
        assert!(g.iter().all(|g| (9..=120).contains(&g.len())));
        assert!(g.iter().any(|g| g.len() == 9) && g.iter().any(|g| g.len() == 120));
        let g = all(Site::Mat, 0.6, true);
        assert!(g.iter().all(|g| (2..=18).contains(&g.len())));
        let d = ISLAND_PER_M2.iter().sum::<f32>() / 8.0;
        assert!((d - 1.8).abs() < 0.05, "{d}");
        assert!((MAT_PER_M2.iter().sum::<f32>() / 8.0 - 0.5).abs() < 0.02);
    }

    /// The density table must survive the placement: stems inside the hull ellipse.
    #[test]
    fn islands_are_as_dense_as_measured_and_wedge_shaped() {
        let g = all(Site::Island, 5.0, true);
        let d = mean(g.iter().map(|g| {
            // Second moments of an even ellipse: var = a^2 / 4.
            let (vx, vy) = (mean(g.iter().map(|s| s.x * s.x)) - mean(g.iter().map(|s| s.x)).powi(2), mean(g.iter().map(|s| s.y * s.y)) - mean(g.iter().map(|s| s.y)).powi(2));
            g.len() as f32 / (4.0 * PI * (vx * vy).sqrt())
        }));
        assert!((1.6..2.1).contains(&d), "stems per m2 {d}");
        let side = |up: bool| mean(g.iter().flatten().filter(|s| (s.x < 0.0) == up).map(|s| s.height));
        assert!(side(false) > 1.3 * side(true), "{} {}", side(true), side(false));
        assert!(g.iter().flatten().all(|s| s.height <= 5.0));
    }

    #[test]
    fn heights_match_the_table() {
        let g = all(Site::Open, 18.0, false);
        let mut young: Vec<f32> = g.iter().flatten().filter(|s| s.role == Role::Skirt).map(|s| s.height).collect();
        young.sort_by(f32::total_cmp);
        let q = |p: f32| young[(p * young.len() as f32) as usize];
        for (p, want) in [(0.1, 2.4), (0.5, 3.7), (0.9, 6.7)] {
            assert!((q(p) / want - 1.0).abs() < 0.10, "{p}: {} not {want}", q(p));
        }
        for s in g.iter().flatten().filter(|s| s.role == Role::Codominant) {
            let r = s.x.hypot(s.y);
            assert!((0.6..=1.5).contains(&r) && s.height > 0.69 * 18.0);
        }
        let w = 2.0 * crown_radius(18.0) / 18.0;
        assert!((w - 0.16).abs() < 0.01, "width over height {w}");
        for s in all(Site::Mat, 0.6, true).iter().flatten() {
            assert!(if s.role == Role::Flag { s.height <= 2.1 } else { (0.2..=0.6).contains(&s.height) });
        }
    }

    /// Other seeds than the ones the constants were measured with (11).
    #[test]
    fn far_area_equals_near_area() {
        let check = |what: &str, near: f32, far: f32| {
            println!("{what}: {near:.3} (constant {far})");
            (near / far - 1.0).abs() < 0.03
        };
        let mut ok = true;
        for (site, table) in [(Site::Forest, AREA_FOREST), (Site::Open, AREA_OPEN)] {
            for (h, far) in AREA_HEIGHTS.into_iter().zip(table) {
                let one = PI * crown_radius(h).powi(2);
                ok &= check(&format!("{site:?} {h} m"), mean(seeded(29, site, h, false).iter().map(|g| area(g) / one)), far);
            }
        }
        ok &= check("island", mean(seeded(29, Site::Island, 4.0, true).iter().map(|g| area(g))), AREA_ISLAND_4M);
        ok &= check("mat", mean(seeded(29, Site::Mat, 0.6, true).iter().map(|g| area(g))), AREA_MAT);
        assert!(ok);
    }

    #[test]
    fn boughs_are_stiff_not_hanging() {
        let chord = |f: &dyn Fn(f32) -> f32| {
            let (mut x, mut y) = (0.0f32, 0.0f32);
            for k in 0..50 {
                let a = f((k as f32 + 0.5) / 50.0);
                (x, y) = (x + a.cos(), y + a.sin());
            }
            y.atan2(x).to_degrees()
        };
        // Relative crown height, bough length of an 18 m tree, chord range (deg).
        for (z, len, lo, hi) in [(0.0, 1.45, -20.0, -5.0), (0.25, 1.5, -5.0, 10.0), (0.5, 1.15, 5.0, 20.0), (0.8, 0.55, 15.0, 35.0)] {
            let c = chord(&|t| bough_angle(z, len, t));
            assert!((lo..=hi).contains(&c), "{z}: {c}");
            assert!((0..50).all(|k| bough_angle(z, len, k as f32 / 50.0).to_degrees() > -25.0));
        }
        // What the engine draws today at the crown base, fir and spruce.
        let fir = chord(&|t| bough_angle_of([-20.0, 30.0, 0.60, 0.40], 0.0, 1.45, t));
        let spruce = chord(&|t| bough_angle_of([-25.0, 25.0, 0.55, 0.95], 0.0, 1.45, t));
        println!("chord at the crown base today: fir {fir:.1}, spruce {spruce:.1} deg");
        assert!((fir - spruce).abs() < 3.0);
    }

    #[test]
    fn flags_point_to_leeward_above_the_snow() {
        assert_eq!(flag_reach(0.5, 1.0, PI), 1.0);
        assert!(flag_reach(1.5, 1.0, PI) < 0.01 && flag_reach(1.5, 1.0, 0.0) > 0.99);
        assert!(flag_reach(5.0, 1.0, PI) > 0.3);
    }

    #[test]
    fn cone_crops_come_every_third_year() {
        let crop = |y: u32| mean((0..N).map(|k| cones([k, 5], [9, 9], 1, y, 180) as f32));
        let good: Vec<u32> = (2000..2030).filter(|&y| crop(y) > 20.0).collect();
        assert_eq!(good.len(), 10);
        assert!(good.windows(2).all(|w| w[1] - w[0] == 3));
        assert_eq!(cones([1, 1], [1, 1], 1, 2001, 14), 0);
        for k in 0..N {
            let c = cone([k, 2], 3, k % 90);
            assert!((0.05..=0.10).contains(&c.length) && (0.0299..=0.0351).contains(&c.width) && c.z >= 0.8);
        }
        assert!(cone_left(230) > 0.99 && cone_left(305) == 0.0 && cone_left(150) == 0.0);
    }

    #[test]
    fn needles_turn_up_and_carry_the_measured_area() {
        let v: Vec<Needle> = (0..20_000).map(|j| needle([4, 4], 2, j)).collect();
        assert!(v.iter().all(|n| (0.011..=0.025).contains(&n.length) && (0.00125..=0.0015).contains(&n.width)));
        let up = mean(v.iter().map(|n| (n.rise > 0.0) as u32 as f32));
        assert!((up - 15.0 / 16.0).abs() < 0.01, "{up}");
        // 0.85: a needle is not quite a rectangle.
        let a = KIND.needles_per_m * mean(v.iter().map(|n| 0.85 * n.length * n.width));
        assert!((a / NEEDLE_AREA_PER_M - 1.0).abs() < 0.15, "{a}");
        // The shader's needles are 0.72 to 1.14 of KIND.needle_m, 0.93 in the mean.
        let near = mean(v.iter().map(|n| n.length));
        assert!((0.93 * KIND.needle_m / near - 1.0).abs() < 0.06, "{near}");
        println!("mean cone {:.3} m", mean((0..N).map(|k| cone([k, 2], 3, 0).length)));
    }
}
