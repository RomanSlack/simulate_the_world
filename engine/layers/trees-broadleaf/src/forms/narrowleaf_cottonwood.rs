//! Narrowleaf cottonwood (Populus angustifolia, POAN3), the tall tree of the Wasatch canyon
//! creeks. Numbers and sources: docs/research/species/narrowleaf-cottonwood.md.
//!
//! - [`ENTRY`]: the grower's numbers.
//! - [`group`]: what one entry cannot say. The tree spreads by root sprouts, so stems stand in
//!   groups of one age stretched along the bank, with a thicket of young sprouts at their feet.
//! - [`narrowleaf_per_mille`], [`belt_per_mille`]: where it stands beside Fremont cottonwood.
//! - [`bark`]: pale smooth young wood, grey-brown furrowed old trunks.
//!
//! How many stems and of which kind come from integer hashing only (hard rule 3).

#[path = "kind.rs"]
pub mod kind;

use kind::{LeafShape, Species};

pub const ENTRY: Species = Species {
    name: "narrowleaf cottonwood",
    symbol: "POAN3",
    // FIA Utah, stems from 30 cm: 13.8 / 18.6 / 22.6 m (10 / 50 / 90%, n = 68).
    height_m: (14.0, 22.5),
    // FVS Utah equation at the mean height: 0.54.
    crown_w_over_h: 0.55,
    // Crown ratio 65%; the grower multiplies by 1.05 on average.
    crown_base: 0.33,
    crown_top_exp: 2.0,
    fork: 0.35,
    stems: (1, 1),
    stem_spread: 0.0,
    scaffolds: (3, 5),
    scaffold_deg: 24.0,
    child_deg: 35.0,
    children: 4,
    levels: 3,
    droop: -0.01,
    // FIA median of the same 68 stems: 0.026.
    dbh_over_h: 0.026,
    crown_lai: 3.6,
    leaf: LeafShape::Lance,
    leaf_len: 0.17,
    leaf_refl: [0.044, 0.062, 0.023],
    leaf_trans: [0.052, 0.065, 0.001],
    leaf_under: [0.170, 0.200, 0.120],
    blade_m: 0.080,
    blade_w: 0.28,
    blade_at: 0.35,
    bark: [0.20, 0.19, 0.155],
    furrow: 0.6,
};

/// Root sprouts: clumps of upright pale whips with few side twigs and full-size leaves. A tree
/// scaled down to 2 m would carry leaves of 1 cm. Form estimated from Wasatch photos.
pub const SPROUT: Species = Species {
    name: "narrowleaf cottonwood sprouts",
    height_m: (1.0, 5.0),
    crown_w_over_h: 0.6,
    crown_base: 0.08,
    fork: 0.4,
    stems: (3, 7),
    stem_spread: 0.6,
    scaffolds: (1, 2),
    scaffold_deg: 16.0,
    child_deg: 28.0,
    levels: 2,
    dbh_over_h: 0.03,
    crown_lai: 2.2,
    bark: YOUNG_BARK,
    furrow: 0.0,
    ..ENTRY
};

/// Albedo of smooth young wood (estimate from photos, below measured paper birch).
pub const YOUNG_BARK: [f32; 3] = [0.38, 0.36, 0.31];
/// Radius (m) up to which wood is smooth and pale, and from which it is furrowed.
pub const BARK_R_M: (f32, f32) = (0.05, 0.14);

/// Albedo and furrow depth of wood of radius `r` metres.
pub fn bark(r: f32) -> ([f32; 3], f32) {
    let t = ((r - BARK_R_M.0) / (BARK_R_M.1 - BARK_R_M.0)).clamp(0.0, 1.0);
    let old = t * t * (3.0 - 2.0 * t);
    let c = std::array::from_fn(|k| YOUNG_BARK[k] + (ENTRY.bark[k] - YOUNG_BARK[k]) * old);
    (c, ENTRY.furrow * old)
}

/// Integer line through (metres, per mille) points, flat outside them.
fn table(x: i32, pts: &[(i32, i32)]) -> u32 {
    let k = pts.iter().position(|p| x < p.0);
    match k {
        Some(0) => pts[0].1 as u32,
        None => pts[pts.len() - 1].1 as u32,
        Some(k) => {
            let (a, b) = (pts[k - 1], pts[k]);
            (a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)) as u32
        }
    }
}

/// Of the two cottonwoods, how many of a thousand are narrowleaf at a height above sea level.
pub fn narrowleaf_per_mille(elev_m: i32) -> u32 {
    table(elev_m, &[(1250, 130), (1300, 220), (1400, 410), (1500, 800), (1700, 840), (1900, 920), (2050, 980)])
}

/// Share of its canyon density that is left near the top of its range.
pub fn belt_per_mille(elev_m: i32) -> u32 {
    table(elev_m, &[(2300, 1000), (2450, 0)])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Trunk,
    /// A clump of young root sprouts, drawn with [`SPROUT`].
    Sprout,
}

/// One stem of a group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub kind: Kind,
    /// Place from the group's centre (m): along the bank, and across it.
    pub along_m: f32,
    pub across_m: f32,
    pub height_m: f32,
    /// Lean from the vertical (rad), away from the group's centre.
    pub lean: f32,
    /// Appearance seed of the stem (shape variant, rotation).
    pub look: u32,
}

/// Stems that grew from one root system.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Shared by all stems: a clone leafs out and turns yellow in the same days.
    pub traits: u32,
    pub stems: Vec<Stem>,
}

/// Trunks per group: (per mille, fewest, most). Mean 6.6; largest measured clone 53 trunks.
const TRUNKS: [(u32, u32, u32); 10] =
    [(260, 2, 2), (180, 3, 3), (120, 4, 4), (90, 5, 5), (75, 6, 6), (105, 7, 9), (80, 10, 14), (55, 15, 24), (25, 25, 39), (10, 40, 53)];
/// Diameter of a group of n trunks (m): SPREAD_M sqrt(n), so the trunks keep their spacing.
const SPREAD_M: f32 = 6.1;
/// Length along the bank over width across it.
const STRETCH: f32 = 1.6;
/// Means over all groups, for views that do not draw stems (tested against [`group`]).
pub const MEAN_TRUNKS: f32 = 6.6;
pub const MEAN_TRUNK_CROWN_M2: f32 = 51.1;
/// Leaf colour seen from afar: a quarter of the leaves show the lower side in calm air.
pub const UNDER_SEEN: f32 = 0.25;

pub fn mean_leaf() -> [f32; 3] {
    // 0.02: cuticle gloss, which the entry leaves out of the upper side.
    std::array::from_fn(|k| (1.0 - UNDER_SEEN) * (ENTRY.leaf_refl[k] + 0.02) + UNDER_SEEN * ENTRY.leaf_under[k])
}

/// splitmix64, as grow.rs `Rng`.
struct Rng(u64);

impl Rng {
    fn new(s: [u32; 4]) -> Self {
        Rng((s[0] as u64) << 32 ^ s[1] as u64 ^ (s[2] as u64) << 17 ^ (s[3] as u64) << 41)
    }
    fn u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * ((self.u32() >> 8) as f32 / (1u32 << 24) as f32)
    }
}

/// The group at an integer address: `seed` is the address hashed with the layer seed
/// (`LayerSeed::seed4` of the group's placement cell).
pub fn group(seed: [u32; 4]) -> Group {
    let mut rng = Rng::new(seed);
    let traits = rng.u32();
    let mut pick = rng.u32() % 1000;
    let mut k = 0;
    while pick >= TRUNKS[k].0 {
        pick -= TRUNKS[k].0;
        k += 1;
    }
    let (_, lo, hi) = TRUNKS[k];
    let n = lo + rng.u32() % (hi - lo + 1);
    // One group in four is a younger cohort, as in place.rs.
    let young = rng.u32() % 4 == 0;
    // One in three was cut or scoured lately and sprouts all round.
    let sprouts = if rng.u32() % 3 == 0 { 6 + rng.u32() % 15 } else { rng.u32() % 5 };

    let top = rng.range(ENTRY.height_m.0, ENTRY.height_m.1) * if young { 0.62 } else { 1.0 };
    let radius = 0.5 * SPREAD_M * (n as f32).sqrt();
    let (ra, rc) = (radius * STRETCH.sqrt(), radius / STRETCH.sqrt());
    let turn = rng.range(0.0, std::f32::consts::TAU);
    let mut stems: Vec<Stem> = Vec::with_capacity((n + sprouts) as usize);
    for i in 0..n {
        let twin = i > 0 && rng.u32() % 5 == 0;
        let suppressed = rng.u32() % 10 == 0;
        // Sunflower order keeps the trunks apart without a search.
        let r = ((i as f32 + rng.range(0.2, 0.8)) / n as f32).sqrt();
        let a = turn + i as f32 * 2.399_963 + rng.range(-0.35, 0.35);
        let (mut x, mut y) = (ra * r * a.cos(), rc * r * a.sin());
        if twin {
            // A second trunk from the same root crown.
            let q = stems[i as usize - 1];
            let (b, d) = (rng.range(0.0, std::f32::consts::TAU), rng.range(0.6, 1.1));
            (x, y) = (q.along_m + d * b.cos(), q.across_m + d * b.sin());
        }
        let height_m = top * if suppressed { rng.range(0.5, 0.75) } else { rng.range(0.70, 1.06) };
        let lean = rng.range(0.0, 0.17);
        stems.push(Stem { kind: Kind::Trunk, along_m: x, across_m: y, height_m, lean, look: rng.u32() });
    }
    for _ in 0..sprouts {
        // Sprouts rise from the roots inside the group and a little beyond it.
        let (r, a) = (1.25 * rng.range(0.05, 1.0).sqrt(), rng.range(0.0, std::f32::consts::TAU));
        let height_m = rng.range(SPROUT.height_m.0, SPROUT.height_m.1);
        stems.push(Stem { kind: Kind::Sprout, along_m: ra * r * a.cos(), across_m: rc * r * a.sin(), height_m, lean: rng.range(0.0, 0.09), look: rng.u32() });
    }
    Group { traits, stems }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 40_000;

    fn all() -> Vec<Group> {
        (0..N).map(|i| group([i, i ^ 0x5bd1, 7, 28])).collect()
    }
    fn trunks(g: &Group) -> Vec<Stem> {
        g.stems.iter().copied().filter(|s| s.kind == Kind::Trunk).collect()
    }
    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (mut s, mut n) = (0.0f64, 0u32);
        for x in v {
            s += x as f64;
            n += 1;
        }
        (s / n as f64) as f32
    }
    fn pct(v: &mut [f32], p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(p * (v.len() - 1) as f32) as usize]
    }

    #[test]
    fn weights_sum() {
        assert_eq!(TRUNKS.iter().map(|t| t.0).sum::<u32>(), 1000);
    }

    #[test]
    fn same_address_same_group() {
        for i in 0..1000 {
            assert_eq!(group([i, 2, 3, 4]), group([i, 2, 3, 4]));
        }
        assert_ne!(group([1, 2, 3, 4]), group([2, 2, 3, 4]));
    }

    /// Gom and Rood 1999: 6.7 trunks and 9.2 m across in the mean, at most 53 trunks.
    #[test]
    fn counts_and_diameter() {
        let g = all();
        let n = mean(g.iter().map(|g| trunks(g).len() as f32));
        let max = g.iter().map(|g| trunks(g).len()).max().unwrap();
        // Mean of the longest distance along the bank and across it.
        let span = |v: Vec<f32>| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
        let d = mean(g.iter().map(|g| {
            let t = trunks(g);
            0.5 * (span(t.iter().map(|s| s.along_m).collect()) + span(t.iter().map(|s| s.across_m).collect()))
        }));
        println!("trunks {n:.2}, most {max}, across {d:.2} m");
        assert!((n / 6.7 - 1.0).abs() < 0.05 && max <= 53 && (n / MEAN_TRUNKS - 1.0).abs() < 0.03);
        assert!((d / 9.2 - 1.0).abs() < 0.15);
        for g in &g {
            let r = 0.5 * SPREAD_M * (trunks(g).len() as f32).sqrt() * STRETCH.sqrt();
            assert!(trunks(g).iter().all(|s| s.along_m.hypot(s.across_m) < r + 4.0));
        }
    }

    /// FIA stems from 30 cm: 13.8 / 18.6 / 22.6 m; whole stands reach down to 8 m. Height spread
    /// within a subplot: coefficient of variation 0.10 to 0.24 (quartiles), median 0.16.
    #[test]
    fn heights() {
        let g = all();
        let mut h: Vec<f32> = g.iter().flat_map(|g| trunks(g).into_iter().map(|s| s.height_m)).collect();
        let q = [pct(&mut h, 0.1), pct(&mut h, 0.5), pct(&mut h, 0.9)];
        let mut cv: Vec<f32> = g
            .iter()
            .map(trunks)
            .filter(|t| t.len() >= 3)
            .map(|t| {
                let m = mean(t.iter().map(|s| s.height_m));
                (mean(t.iter().map(|s| (s.height_m - m).powi(2))) * t.len() as f32 / (t.len() - 1) as f32).sqrt() / m
            })
            .collect();
        let c = pct(&mut cv, 0.5);
        println!("height {q:?}, cv {c:.3}");
        assert!(q[0] > 8.0 && q[0] < 11.0 && q[1] > 13.0 && q[1] < 18.6 && q[2] > 18.0 && q[2] < 22.6);
        assert!((0.10..0.24).contains(&c));
    }

    #[test]
    fn spacing_and_lean() {
        let (mut near, mut close) = (Vec::new(), 0);
        for g in all().iter().take(4000) {
            let t = trunks(g);
            for (i, a) in t.iter().enumerate() {
                let d = t.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| (a.along_m - b.along_m).hypot(a.across_m - b.across_m)).fold(f32::MAX, f32::min);
                close += (d < 0.3) as u32;
                near.push(d);
                assert!(a.lean <= 0.17);
            }
        }
        let q = [pct(&mut near, 0.1), pct(&mut near, 0.5), pct(&mut near, 0.9)];
        println!("nearest trunk {q:?}, closer than 0.3 m {close} of {}", near.len());
        assert!(q[1] > 2.0 && q[1] < 5.0 && (close as f32) < 0.02 * near.len() as f32);
    }

    /// Near and far agree on crown area (rule 4).
    #[test]
    fn far_mean() {
        let a = mean(all().iter().flat_map(trunks).map(|s| std::f32::consts::PI * ENTRY.crown_radius(s.height_m).powi(2)));
        println!("crown area {a:.2} m2");
        assert!((a / MEAN_TRUNK_CROWN_M2 - 1.0).abs() < 0.03);
        assert!(mean_leaf().iter().zip(ENTRY.leaf_under).all(|(m, u)| *m < u));
    }

    /// Records of both species, share of narrowleaf per 100 m band.
    #[test]
    fn elevation_split() {
        for (e, share) in [(1300, 0.22), (1400, 0.41), (1500, 0.80), (1600, 0.84), (1700, 0.81), (1800, 0.91), (1900, 0.92), (2000, 1.0)] {
            assert!((narrowleaf_per_mille(e) as f32 / 1000.0 - share).abs() < 0.05, "{e}");
        }
        assert!((1200..2600).all(|e| narrowleaf_per_mille(e) <= narrowleaf_per_mille(e + 1) && belt_per_mille(e) >= belt_per_mille(e + 1)));
        assert_eq!((belt_per_mille(2200), belt_per_mille(2500)), (1000, 0));
    }

    #[test]
    fn leaf_and_bark() {
        // USDA plant guide 5 to 9 cm x 1 to 2.5 cm; leaves are drawn at 0.7 to 1.25 times the size.
        assert!(ENTRY.blade_m * 0.7 >= 0.05 && ENTRY.blade_m * 1.25 <= 0.13);
        assert!((0.01..=0.025).contains(&(ENTRY.blade_m * ENTRY.blade_w)));
        assert_eq!(bark(0.02), (YOUNG_BARK, 0.0));
        assert_eq!(bark(0.3).1, ENTRY.furrow);
        assert!(bark(0.08).0[1] < YOUNG_BARK[1]);
    }
}
