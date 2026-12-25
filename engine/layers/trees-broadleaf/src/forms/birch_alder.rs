//! Water birch (Betula occidentalis) and thinleaf alder (Alnus incana ssp. tenuifolia): the
//! thicket at the edge of the canyon creeks. Sources and the status of every number:
//! docs/research/species/birch-alder.md.
//!
//! [`WATER_BIRCH`] and [`THINLEAF_ALDER`] are the table entries. [`clump`] is what they cannot
//! say: many stems of unequal size fanned out from one base, the outer ones low over the water.
//! A clump is grown leaning to +x; [`yaw`] turns +x to the water. [`birch_per_mille`] is the
//! elevation split and [`lenticel`] the pale lines of birch bark.
//! Counts and kinds come from integer hashing only.

#[path = "kind.rs"]
pub mod kind;
use kind::{LeafShape, Species};

pub const WATER_BIRCH: Species = Species {
    name: "water birch",
    symbol: "BEOC2",
    height_m: (3.0, 8.5),
    crown_w_over_h: 0.90,
    crown_base: 0.18,
    crown_top_exp: 2.0,
    fork: 0.22,
    stems: (12, 22),
    stem_spread: 0.0,
    scaffolds: (1, 3),
    scaffold_deg: 20.0,
    child_deg: 35.0,
    children: 4,
    levels: 3,
    droop: 0.04,
    dbh_over_h: 0.034,
    crown_lai: 2.8,
    leaf: LeafShape::Leaflet,
    leaf_len: 0.12,
    leaf_refl: [0.037, 0.063, 0.015],
    leaf_trans: [0.063, 0.087, 0.002],
    leaf_under: [0.110, 0.150, 0.080],
    blade_m: 0.042,
    blade_w: 0.76,
    blade_at: 0.35,
    bark: [0.115, 0.058, 0.040],
    furrow: 0.05,
};

pub const THINLEAF_ALDER: Species = Species {
    name: "thinleaf alder",
    symbol: "ALINT",
    height_m: (3.5, 7.6),
    crown_w_over_h: 0.95,
    crown_base: 0.1,
    crown_top_exp: 2.2,
    fork: 0.2,
    stems: (4, 9),
    stem_spread: 0.25,
    scaffolds: (1, 3),
    scaffold_deg: 28.0,
    child_deg: 40.0,
    children: 4,
    levels: 3,
    droop: 0.02,
    dbh_over_h: 0.026,
    crown_lai: 3.2,
    leaf: LeafShape::Leaflet,
    leaf_len: 0.16,
    leaf_refl: [0.068, 0.099, 0.019],
    leaf_trans: [0.083, 0.105, 0.004],
    leaf_under: [0.110, 0.145, 0.080],
    blade_m: 0.075,
    blade_w: 0.68,
    blade_at: 0.42,
    bark: [0.20, 0.185, 0.16],
    furrow: 0.1,
};

/// One stem of a clump, lengths over the clump's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Foot, from the clump's centre; +x is toward the water.
    pub foot: [f32; 2],
    /// Direction it leans to (rad from +x), and angle from vertical at the foot (rad).
    pub azimuth: f32,
    pub lean: f32,
    /// Height of its tip.
    pub top: f32,
    /// Diameter at breast height.
    pub dbh: f32,
}

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9e37_79b9) ^ 0x4245_4f43;
    h = (h ^ h >> 16).wrapping_mul(0x7feb_352d);
    h = (h ^ h >> 15).wrapping_mul(0x846c_a68b);
    h ^ h >> 16
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// The stems of one clump, thickest first. A quarter of them are leaders.
pub fn clump(sp: &Species, seed: u32) -> Vec<Stem> {
    let n = sp.stems.0 + hash(seed, 1) % (sp.stems.1 - sp.stems.0 + 1);
    let leaders = n.div_ceil(4);
    let turn = unit(hash(seed, 2)) * std::f32::consts::TAU;
    let mut stems: Vec<Stem> = (0..n)
        .map(|i| {
            let u = |k: u32| unit(hash(seed, 16 + i * 8 + k));
            let leader = i < leaders;
            // Golden angle, then drawn toward the light over the water.
            let a = turn + i as f32 * 2.399_963 + 0.6 * (u(0) - 0.5);
            let azimuth = a - 0.45 * a.sin();
            // Leaders stand up, the rest fan out to 60 degrees; the water side leans most.
            let deg = if leader { 6.0 + 20.0 * u(1) } else { 14.0 + 38.0 * u(1) } + 8.0 * azimuth.cos();
            let r = sp.crown_radius(1.0) * sp.stem_spread * u(2).sqrt() + 0.012 + 0.02 * u(3);
            Stem {
                foot: [r * azimuth.cos(), r * azimuth.sin()],
                azimuth,
                lean: deg.max(2.0).to_radians(),
                top: if leader { 0.88 + 0.12 * u(4) } else { 0.45 + 0.4 * u(4) },
                dbh: if leader { 2.0 + 0.8 * u(5) } else { 0.7 + 0.5 * u(5) },
            }
        })
        .collect();
    // Together the stems have the cross section of the table's one trunk.
    let k = sp.dbh_over_h / stems.iter().map(|s| s.dbh * s.dbh).sum::<f32>().sqrt();
    stems.iter_mut().for_each(|s| s.dbh *= k);
    stems.sort_by(|a, b| b.dbh.total_cmp(&a.dbh));
    stems
}

/// Shift of the crown's centre toward the water over the clump's height (every clump alike,
/// so that near and far crowns stand in the same place).
pub const OVERHANG: f32 = 0.10;

/// Yaw that turns a clump's +x to the water. `to_water`: direction to the nearest water
/// (rad, same frame). Banks are uneven: up to 35 degrees off.
pub fn yaw(seed: u32, to_water: f32) -> f32 {
    to_water + (unit(hash(seed, 3)) - 0.5) * 70f32.to_radians()
}

/// Of 1,000 birch and alder clumps on a creek bank at `elev_m` (metres above sea level), how
/// many are birch.
pub fn birch_per_mille(elev_m: i32) -> u32 {
    let t = (elev_m - 1950).clamp(0, 400);
    (850 - t * 750 / 400) as u32
}

pub fn is_birch(seed: u32, elev_m: i32) -> bool {
    hash(seed, 4) % 1000 < birch_per_mille(elev_m)
}

/// Pale line on birch bark at `arc_mm` round the stem and `up_mm` along it: 1 on a lenticel.
/// One per cell of 26 by 9 mm in four cells of five, 10 to 22 mm long and 2.4 mm high.
pub fn lenticel(seed: u32, arc_mm: f32, up_mm: f32) -> bool {
    let row = (up_mm / 9.0).floor();
    let shift = 26.0 * unit(hash(seed ^ 0x1e77, row as i32 as u32));
    let col = ((arc_mm + shift) / 26.0).floor();
    let h = hash(seed ^ (row as i32 as u32).wrapping_mul(0x0127_4125), col as i32 as u32);
    let half = 5.0 + 6.0 * unit(hash(h, 1));
    let x = arc_mm + shift - 26.0 * col - half - (26.0 - 2.0 * half) * unit(hash(h, 2));
    let y = up_mm - 9.0 * row - 1.2 - 6.6 * unit(hash(h, 3));
    h % 5 != 0 && x.abs() < half && y.abs() < 1.2
}

pub const LENTICEL_RGB: [f32; 3] = [0.30, 0.26, 0.20];
/// Share of the bark under pale lines, and the mean colour of a birch stem seen from afar.
pub const LENTICEL_COVER: f32 = 0.131;
pub const BIRCH_BARK_FAR: [f32; 3] = [0.1392, 0.0845, 0.0610];

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 4000;
    const BOTH: [&Species; 2] = [&WATER_BIRCH, &THINLEAF_ALDER];

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0u32), |(s, n), x| (s + x as f64, n + 1));
        (s / n as f64) as f32
    }

    #[test]
    fn same_seed_same_clump() {
        for sp in BOTH {
            assert!((0..N).all(|s| clump(sp, s) == clump(sp, s)));
            assert_ne!(clump(sp, 1), clump(sp, 2));
        }
    }

    #[test]
    fn stems_fill_the_table_range() {
        for (sp, table) in [(&WATER_BIRCH, 12..=25), (&THINLEAF_ALDER, 4..=9)] {
            let n: Vec<usize> = (0..N).map(|s| clump(sp, s).len()).collect();
            assert!(n.iter().all(|k| table.contains(k)));
            assert_eq!(*n.iter().min().unwrap() as u32, sp.stems.0);
            assert_eq!(*n.iter().max().unwrap() as u32, sp.stems.1);
        }
    }

    #[test]
    fn heights_and_stems_are_in_the_table() {
        // USU: birch averages under 20 ft and its stems under 8 in; CNHP: alder 15 to 25 ft.
        let mid = |s: &Species| 0.5 * (s.height_m.0 + s.height_m.1);
        assert!(mid(&WATER_BIRCH) < 6.1 && WATER_BIRCH.height_m.1 <= 12.2);
        assert!((4.6..=7.6).contains(&mid(&THINLEAF_ALDER)) && THINLEAF_ALDER.height_m.1 <= 7.7);
        for sp in BOTH {
            for s in 0..N {
                let c = clump(sp, s);
                let sum: f32 = c.iter().map(|t| t.dbh * t.dbh).sum();
                assert!((sum.sqrt() / sp.dbh_over_h - 1.0).abs() < 1e-3);
                assert!(c[0].dbh * sp.height_m.1 < 0.203, "{}", c[0].dbh * sp.height_m.1);
                assert!(c.iter().all(|t| t.top > 0.4 && t.top <= 1.0) && c.iter().any(|t| t.top > 0.88));
            }
        }
    }

    #[test]
    fn stems_fan_out_and_hang_over_the_water() {
        for sp in BOTH {
            let all: Vec<Stem> = (0..N).flat_map(|s| clump(sp, s)).collect();
            let deg = |t: &Stem| t.lean.to_degrees();
            assert!(all.iter().all(|t| deg(t) >= 2.0 && deg(t) <= 60.5));
            let steep = all.iter().filter(|t| deg(t) > 40.0).count() as f32 / all.len() as f32;
            assert!((0.1..0.4).contains(&steep), "{steep}");
            let wet = all.iter().filter(|t| t.azimuth.cos() > 0.0).count() as f32 / all.len() as f32;
            assert!((0.58..0.70).contains(&wet), "{wet}");
        }
    }

    #[test]
    fn yaw_faces_the_water() {
        let off: Vec<f32> = (0..N).map(|s| (yaw(s, 2.0) - 2.0).to_degrees()).collect();
        assert!(off.iter().all(|d| d.abs() <= 35.01) && mean(off.iter().copied()).abs() < 1.0);
    }

    #[test]
    fn birch_low_alder_high() {
        // Wasatch records, one per 300 m square: 50 of 57 birch at 1400 to 2000 m, 1 of 10 above 2200 m.
        let share = |e: i32| (0..N).filter(|&s| is_birch(s, e)).count() as f32 / N as f32;
        assert!((share(1700) - 50.0 / 57.0).abs() < 0.06, "{}", share(1700));
        assert!((share(2500) - 0.1).abs() < 0.03, "{}", share(2500));
        assert!((1400..2700).all(|e| birch_per_mille(e) >= birch_per_mille(e + 1)));
    }

    #[test]
    fn far_bark_is_the_mean_of_near_bark() {
        let mut on = 0u32;
        let mut n = 0u32;
        for seed in 0..1000 {
            for k in 0..1000 {
                let (a, b) = (unit(hash(seed, 9000 + k)) * 300.0, unit(hash(seed, 19000 + k)) * 2000.0);
                on += lenticel(seed, a, b) as u32;
                n += 1;
            }
        }
        let cover = on as f32 / n as f32;
        assert!((cover / LENTICEL_COVER - 1.0).abs() < 0.03, "cover {cover}");
        for c in 0..3 {
            let near = WATER_BIRCH.bark[c] + (LENTICEL_RGB[c] - WATER_BIRCH.bark[c]) * cover;
            assert!((near / BIRCH_BARK_FAR[c] - 1.0).abs() < 0.03, "{c}: {near}");
        }
    }

    #[test]
    fn far_crown_area_is_the_mean_of_near_crowns() {
        for sp in BOTH {
            let near = mean((0..N).map(|s| {
                let h = sp.height_m.0 + (sp.height_m.1 - sp.height_m.0) * unit(hash(s, 5));
                std::f32::consts::PI * sp.crown_radius(h).powi(2)
            }));
            assert!((near / sp.mean_crown_area() - 1.0).abs() < 0.03, "{near} {}", sp.mean_crown_area());
        }
    }

    #[test]
    fn overhang_is_what_the_stems_do() {
        // Tips weighted by stem area, two thirds of the straight-line reach: stems curve up.
        for sp in BOTH {
            let x = mean((0..N).map(|s| {
                let c = clump(sp, s);
                let w: f32 = c.iter().map(|t| t.dbh * t.dbh).sum();
                c.iter().map(|t| t.dbh * t.dbh * (t.foot[0] + 0.67 * t.top * t.lean.tan() * t.azimuth.cos())).sum::<f32>() / w
            }));
            assert!((0.06..0.14).contains(&x), "{} {x}", sp.name);
        }
    }
}
