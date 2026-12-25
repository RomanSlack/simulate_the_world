//! Fremont cottonwood (Populus fremontii, POFR2) by cohort. Numbers and sources:
//! docs/research/species/fremont-cottonwood.md.
//!
//! One tree shape scaled to every size cannot carry this species: a 4 m sapling became a
//! 20 m veteran at a fifth of its size. The trunk keeps thickening after the height stops
//! (60 years on), so `ENTRY` is the old gallery tree, `YOUNG` the pole of a dense stand on a bar, and `tree`
//! gives each tree its own height, trunk, crown and dead limbs from its cohort.
//!
//! What exists, its cohort, limbs and dead segments come from integer hashing only.

#[path = "kind.rs"]
pub mod kind;
use kind::{LeafShape, Species};

/// Old gallery tree. Fields that differ from species.rs are marked; the rest agree with it.
pub const ENTRY: Species = Species {
    name: "Fremont cottonwood",
    symbol: "POFR2",
    height_m: (14.0, 20.5), // was 15 to 25
    crown_w_over_h: 0.88,
    crown_base: 0.17,
    crown_top_exp: 3.0,
    fork: 0.17,
    stems: (1, 1),
    stem_spread: 0.0,
    scaffolds: (3, 5),
    scaffold_deg: 40.0,
    child_deg: 42.0,
    children: 4,
    levels: 3,
    droop: 0.025,
    dbh_over_h: 0.056, // was 0.055
    crown_lai: 4.0,
    leaf: LeafShape::Deltoid,
    leaf_len: 0.16,
    leaf_refl: [0.067, 0.101, 0.033],
    leaf_trans: [0.072, 0.098, 0.008],
    leaf_under: [0.160, 0.195, 0.112], // was 0.140; blue over green of the measured aspen underside
    blade_m: 0.07, // was 0.085
    blade_w: 1.15, // was 0.9
    blade_at: 0.25, // was 0.3
    bark: [0.125, 0.104, 0.082],
    furrow: 1.0,
};

/// Pole of a dense even-aged stand, 10 to 30 years old.
pub const YOUNG: Species = Species {
    name: "Fremont cottonwood, young",
    height_m: (7.3, 14.4),
    crown_w_over_h: 0.38,
    crown_base: 0.25,
    crown_top_exp: 2.0,
    fork: 0.45,
    scaffolds: (2, 3),
    scaffold_deg: 25.0,
    child_deg: 35.0,
    droop: 0.0,
    dbh_over_h: 0.016,
    crown_lai: 3.5,
    bark: [0.24, 0.235, 0.19],
    furrow: 0.2,
    ..ENTRY
};

/// Trees of one patch recruit together after a flood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cohort {
    /// Thicket on a fresh bar, under 10 years.
    Bar = 0,
    /// Pole stand, 10 to 30 years.
    Pole = 1,
    /// Closed gallery, 30 to 110 years.
    Mature = 2,
    /// Wide spaced veterans, 110 to 250 years.
    Old = 3,
}

pub const COHORTS: [Cohort; 4] = [Cohort::Bar, Cohort::Pole, Cohort::Mature, Cohort::Old];

/// One cohort's stand and tree sizes.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    /// Lattice cell (cm) and the share of cells with a tree (per mille).
    pub cell_cm: u32,
    pub filled: u32,
    pub height_m: (f32, f32),
    /// Trunk diameter over height: median, and the factor to the 10% and 90% tree.
    pub dbh_over_h: f32,
    pub spread: f32,
    pub crown_w_over_h: f32,
    /// Dead sixteenths of the crown, eight equally likely draws.
    pub dead16: [u8; 8],
    /// Mean crown cover of the ground where the stand is unbroken (`cover_is_the_far_mean`).
    pub cover: f32,
}

impl Stand {
    pub fn per_ha(&self) -> f32 {
        let a = self.cell_cm as f32 * 0.01;
        self.filled as f32 * 10.0 / (a * a)
    }
}

pub const STANDS: [Stand; 4] = [
    Stand { cell_cm: 130, filled: 676, height_m: (1.5, 5.5), dbh_over_h: 0.011, spread: 1.3, crown_w_over_h: 0.36, dead16: [0; 8], cover: 0.455 },
    Stand { cell_cm: 260, filled: 676, height_m: YOUNG.height_m, dbh_over_h: YOUNG.dbh_over_h, spread: 1.4, crown_w_over_h: YOUNG.crown_w_over_h, dead16: [0, 0, 0, 1, 1, 1, 2, 2], cover: 0.834 },
    Stand { cell_cm: 850, filled: 722, height_m: (12.0, 19.5), dbh_over_h: 0.040, spread: 1.4, crown_w_over_h: 0.55, dead16: [0, 1, 2, 2, 2, 3, 4, 7], cover: 0.51 },
    Stand { cell_cm: 1300, filled: 592, height_m: ENTRY.height_m, dbh_over_h: ENTRY.dbh_over_h, spread: 1.4, crown_w_over_h: ENTRY.crown_w_over_h, dead16: [1, 2, 3, 3, 4, 4, 5, 7], cover: 0.528 },
];

/// Integer hash of an address (splitmix64 over the words).
pub fn hash(seed: u64, words: &[u32]) -> u64 {
    let mut h = seed ^ 0x504F_4652_3200;
    for &w in words {
        h = h.wrapping_add(w as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
    }
    h
}

fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / 16_777_216.0
}

/// Fremont's share of the cottonwoods at an elevation (per mille); the rest are narrowleaf.
pub fn share(elevation_m: i32) -> u32 {
    (950 - (elevation_m - 1500).clamp(0, 500) * 9 / 5) as u32
}

/// Cohort of a patch by its distance from the channel: young wood on the bars, old on the
/// terrace.
pub fn cohort(seed: u64, patch: [u32; 2], channel_m: u32) -> Cohort {
    let below: [u32; 3] = match channel_m {
        0..20 => [250, 600, 900],
        20..60 => [30, 270, 800],
        _ => [0, 60, 700],
    };
    let r = (hash(seed, &[1, patch[0], patch[1]]) % 1000) as u32;
    COHORTS[below.iter().filter(|&&b| r >= b).count()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    pub azimuth: f32,
    /// Angle from vertical (rad).
    pub angle: f32,
    /// Outer quarters of the limb that are bare dead wood (0 to 4).
    pub dead: u8,
    /// Dead end snapped off to a stub.
    pub broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub cohort: Cohort,
    /// Offset in the lattice cell (m).
    pub at: [f32; 2],
    pub height_m: f32,
    pub dbh_m: f32,
    pub crown_w_m: f32,
    /// Lean of the trunk (rad).
    pub lean: f32,
    /// Four heavy limbs of four quarters each: sixteen parts of the crown.
    pub limbs: [Limb; 4],
}

impl Tree {
    /// Share of the crown in leaf.
    pub fn live(&self) -> f32 {
        1.0 - self.limbs.iter().map(|l| l.dead as u32).sum::<u32>() as f32 / 16.0
    }

    pub fn crown_area(&self) -> f32 {
        std::f32::consts::FRAC_PI_4 * self.crown_w_m * self.crown_w_m
    }

    /// Which drawn shape carries this tree.
    pub fn shape(&self) -> &'static Species {
        if self.cohort as u8 <= Cohort::Pole as u8 { &YOUNG } else { &ENTRY }
    }
}

/// The tree of one lattice cell of a stand, if there is one.
pub fn tree(seed: u64, cohort: Cohort, cell: [u32; 2]) -> Option<Tree> {
    let s = &STANDS[cohort as usize];
    let h = |k: u32| hash(seed, &[2 + k, cohort as u32, cell[0], cell[1]]);
    if h(0) % 1000 >= s.filled as u64 {
        return None;
    }
    let side = s.cell_cm as f32 * 0.01;
    // Two draws: most trees near the middle of the range.
    let u = 0.5 * (unit(h(1)) + unit(h(2)));
    let height_m = s.height_m.0 + (s.height_m.1 - s.height_m.0) * u;
    // Triangular exponent: 0.553 of its half width holds the middle 80%.
    let thick = ((unit(h(3)) + unit(h(4)) - 1.0) / 0.553 * s.spread.ln()).exp();
    let mut limbs = [Limb { azimuth: 0.0, angle: 0.0, dead: 0, broken: false }; 4];
    let turn = unit(h(5));
    for (k, l) in limbs.iter_mut().enumerate() {
        let r = h(6 + k as u32);
        l.azimuth = std::f32::consts::TAU * ((k as f32 + 0.5 * (unit(r) - 0.5)) / 4.0 + turn);
        l.angle = (ENTRY.scaffold_deg * (0.55 + 0.6 * unit(r << 24))).to_radians();
    }
    // Dead wood gathers on one limb, then on the next: bare antlers, not a thin crown.
    let mut dead = s.dead16[(h(10) % 8) as usize];
    let first = (h(11) % 4) as usize;
    for k in 0..4 {
        let l = &mut limbs[(first + k) % 4];
        l.dead = dead.min(3 + (h(12) % 2) as u8);
        dead -= l.dead;
        l.broken = l.dead >= 2 && h(13 + k as u32) % 2 == 0;
    }
    Some(Tree {
        cohort,
        at: [side * unit(h(17)), side * unit(h(18))],
        height_m,
        dbh_m: s.dbh_over_h * height_m * thick,
        crown_w_m: s.crown_w_over_h * height_m,
        lean: 0.25 * unit(h(19)) * unit(h(20)),
        limbs,
    })
}

/// Mean share of the crown in leaf, for far views.
pub fn mean_live(cohort: Cohort) -> f32 {
    let d = &STANDS[cohort as usize].dead16;
    1.0 - d.iter().map(|&x| x as f32).sum::<f32>() / (16 * d.len()) as f32
}

/// Mean summer colour of a crown (reflectance): leaves and bare dead wood by their share.
pub fn mean_colour(cohort: Cohort) -> [f32; 3] {
    let live = mean_live(cohort);
    std::array::from_fn(|c| live * (ENTRY.leaf_refl[c] + 0.02) + (1.0 - live) * DEAD_WOOD[c])
}

/// Weathered grey wood (measured-optics.md, `wood_weathered_grey`).
pub const DEAD_WOOD: [f32; 3] = [0.142, 0.105, 0.074];

/// One leaf: blade length, blade width, stalk (m).
pub fn leaf(seed: u64, words: [u32; 2]) -> [f32; 3] {
    let h = |k: u32| unit(hash(seed, &[40 + k, words[0], words[1]]));
    let length = 0.04 + 0.03 * (h(0) + h(1));
    let width = (length * (0.90 + 0.25 * (h(2) + h(3)))).min(0.125);
    [length, width, length * (0.5 + 0.5 * h(4))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trees(c: Cohort, n: u32) -> Vec<Tree> {
        (0..n).flat_map(|i| (0..n).map(move |j| [i, j])).filter_map(|a| tree(7, c, a)).collect()
    }

    /// 10%, 50% and 90% value.
    fn q(mut v: Vec<f32>) -> [f32; 3] {
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|p| v[(p * (v.len() - 1) as f32) as usize])
    }

    fn within(x: f32, a: f32, b: f32, what: &str) {
        assert!((a..=b).contains(&x), "{what}: {x} not in {a}..{b}");
    }

    #[test]
    fn same_address_same_tree() {
        for c in COHORTS {
            assert_eq!(tree(3, c, [5, 9]), tree(3, c, [5, 9]));
            assert_eq!(trees(c, 40), trees(c, 40));
        }
        assert_ne!(trees(Cohort::Old, 20), (0..20).flat_map(|i| (0..20).filter_map(move |j| tree(8, Cohort::Old, [i, j]))).collect::<Vec<_>>());
    }

    #[test]
    fn sizes_follow_the_measured_trees() {
        // USGS P136LUQB (Dinosaur) and FIA Utah.
        let old = trees(Cohort::Old, 60);
        assert!(old.len() > 1000);
        let h = q(old.iter().map(|t| t.height_m).collect());
        within(h[0], 14.0, 16.0, "old height 10%");
        within(h[1], 16.0, 18.0, "old height 50%");
        within(h[2], 18.0, 20.5, "old height 90%");
        let r = q(old.iter().map(|t| t.dbh_m / t.height_m).collect());
        within(r[0], 0.037, 0.045, "old trunk over height 10%");
        within(r[1], 0.053, 0.059, "old trunk over height 50%");
        within(r[2], 0.070, 0.082, "old trunk over height 90%");
        let pole = trees(Cohort::Pole, 60);
        within(q(pole.iter().map(|t| t.height_m).collect())[1], 9.8, 11.8, "pole height");
        within(q(pole.iter().map(|t| t.dbh_m).collect())[1], 0.13, 0.20, "pole trunk");
        within(q(trees(Cohort::Bar, 60).iter().map(|t| t.dbh_m / t.height_m).collect())[1], 0.010, 0.013, "sapling trunk");
        for c in COHORTS {
            for t in trees(c, 60) {
                assert!(t.dbh_m < 2.0 && t.lean < 0.26);
                assert!(t.limbs.iter().all(|l| (20.0..=47.0).contains(&l.angle.to_degrees())));
            }
        }
    }

    #[test]
    fn stands_hold_the_measured_density_and_basal_area() {
        for (c, ha, ba) in [(Cohort::Pole, (900.0, 2700.0), (13.2, 28.9)), (Cohort::Mature, (90.0, 240.0), (13.2, 37.6)), (Cohort::Old, (10.0, 64.0), (13.2, 37.6))] {
            let s = &STANDS[c as usize];
            let t = trees(c, 100);
            let area = (s.cell_cm as f32).powi(2); // 100 x 100 cells, in m2
            let per_ha = t.len() as f32 / area * 1e4;
            assert!((per_ha / s.per_ha() - 1.0).abs() < 0.03);
            within(per_ha, ha.0, ha.1, "stems per ha");
            within(t.iter().map(|t| std::f32::consts::FRAC_PI_4 * t.dbh_m * t.dbh_m).sum::<f32>() / area * 1e4, ba.0, ba.1, "basal area");
        }
    }

    #[test]
    fn dead_crown_follows_the_measured_share() {
        // Live canopy of the Dinosaur trees, 10 / 50 / 90%.
        for (c, m) in [(Cohort::Pole, [0.85, 0.95, 1.0]), (Cohort::Mature, [0.55, 0.85, 0.95]), (Cohort::Old, [0.60, 0.775, 0.90])] {
            let t = trees(c, 60);
            let l = q(t.iter().map(Tree::live).collect());
            for k in 0..3 {
                within(l[k], m[k] - 0.07, m[k] + 0.07, "live crown");
            }
            let mean = t.iter().map(Tree::live).sum::<f32>() / t.len() as f32;
            assert!((mean / mean_live(c) - 1.0).abs() < 0.03, "{mean} {}", mean_live(c));
        }
    }

    #[test]
    fn cover_is_the_far_mean() {
        for c in COHORTS {
            let s = &STANDS[c as usize];
            let side = s.cell_cm as f32 * 0.01;
            let n = 60;
            let mut at = vec![None; n * n];
            for i in 0..n {
                for j in 0..n {
                    at[i * n + j] = tree(11, c, [i as u32, j as u32]).map(|t| (i as f32 * side + t.at[0], j as f32 * side + t.at[1], 0.5 * t.crown_w_m));
                }
            }
            let (mut hit, mut all) = (0, 0);
            for a in 0..300 {
                for b in 0..300 {
                    // Points in the inner cells, all crowns that can reach them.
                    let p = [a, b].map(|k| (3.0 + (k as f32 + 0.5) / 300.0 * (n as f32 - 6.0)) * side);
                    let k = p.map(|x| (x / side) as usize);
                    let over = (k[0] - 2..=k[0] + 2).any(|i| (k[1] - 2..=k[1] + 2).any(|j| at[i * n + j].is_some_and(|t| (t.0 - p[0]).powi(2) + (t.1 - p[1]).powi(2) < t.2 * t.2)));
                    hit += over as u32;
                    all += 1;
                }
            }
            let near = hit as f32 / all as f32;
            assert!((near / s.cover - 1.0).abs() < 0.03, "{c:?}: near {near}, far {}", s.cover);
        }
    }

    #[test]
    fn far_colour_is_the_near_mean() {
        for c in COHORTS {
            let t = trees(c, 60);
            let far = mean_colour(c);
            for k in 0..3 {
                let near = t.iter().map(|t| t.live() * (ENTRY.leaf_refl[k] + 0.02) + (1.0 - t.live()) * DEAD_WOOD[k]).sum::<f32>() / t.len() as f32;
                assert!((near / far[k] - 1.0).abs() < 0.03);
            }
        }
    }

    #[test]
    fn leaves_are_as_measured() {
        let l: Vec<[f32; 3]> = (0..5000).map(|i| leaf(1, [i, 0])).collect();
        for x in &l {
            within(x[0], 0.04, 0.10, "blade length");
            within(x[0] / x[1], 0.6, 1.2, "length over width");
            within(x[1], 0.015, 0.125, "blade width");
            within(x[2] / x[0], 0.5, 1.0, "stalk over blade");
        }
        let mean = |k: usize| l.iter().map(|x| x[k]).sum::<f32>() / l.len() as f32;
        assert!((mean(0) / ENTRY.blade_m - 1.0).abs() < 0.03);
        assert!((mean(1) / mean(0) / ENTRY.blade_w - 1.0).abs() < 0.03);
    }

    #[test]
    fn cohorts_and_elevation() {
        assert!(share(1300) == 950 && share(1500) == 950 && share(1750) == 500 && share(2000) == 50 && share(3000) == 50);
        // Averaged over the three bands: near the FIA plots' 29 / 52 / 19%.
        let mut n = [0u32; 4];
        for d in [5, 40, 100] {
            for i in 0..10_000 {
                n[cohort(2, [i, d], d) as usize] += 1;
            }
        }
        let f = n.map(|x| x as f32 / 30_000.0);
        within(f[0] + f[1], 0.26, 0.34, "young");
        within(f[2], 0.46, 0.56, "mature");
        within(f[3], 0.16, 0.24, "old");
    }
}
