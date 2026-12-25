//! Willow belts on lake shores: the subalpine riparian shrubs that ring Wasatch tarns between
//! the water and the conifers (`$STW_DATA/refs/blanche` 06, 08, 11, 12, 13, 17: a broken belt
//! 5 to 15 m wide, 1.5 to 3.5 m tall, missing where bedrock enters the water).
//!
//! A function of the level-22 placement cell, the ground and the lake level, like
//! [`crate::place::place`]. The shrubs are Drummond willow.

use std::sync::Arc;

use glam::DVec3;
use rayon::prelude::*;
use stw_planet_shape::cube::{CellKey, cell_metrics, finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{WGS84, geodetic_from_normal, normal_from_geodetic};
use stw_procgen_core::{LayerSeed, PlacementSpec, candidates, layer_id, rand01, survives_q};

use crate::place::{PLACEMENT_VERSION, TREE_LEVEL, TREE_LOG2, TREE_STREAM, Tree, WORLD_SEED};
use crate::species::DRUMMOND_WILLOW;

/// Height of a lake's surface (ellipsoidal m) whose padded mask holds (lat, lon) degrees.
pub type LakeLevelFn = Arc<dyn Fn(f64, f64) -> Option<f64> + Send + Sync>;

const SHORE_STREAM: u32 = TREE_STREAM + 9;
/// Lakes are a few hundred metres across; farther shores leave the belt to the ground colour.
const REACH_M: f64 = 1_500.0;
/// Farthest a belt shrub roots from the water, and highest above it.
const BELT_M: f64 = 14.0;
const ABOVE_M: f64 = 2.2;
/// Survival per candidate at the water's edge inside a thicket (4 candidates in about 4.8 m^2).
const DENSITY: f64 = 0.15;
const HEIGHT_M: (f32, f32) = (1.3, 3.4);
/// Valley lakes have marsh instead (wetland layer).
const LOWEST_M: f64 = 2_000.0;

/// Thicket noise in [0, 1] on square cells of 2^shift finest-lattice steps, smooth between.
fn patch(ls: &LayerSeed, i: u32, j: u32, shift: u32) -> f64 {
    let c = |a: u32, b: u32| rand01(ls.seed4(&[(i >> shift) + a, (j >> shift) + b, shift, 0, 0], SHORE_STREAM)[0]) as f64;
    let s = |v: u32| {
        let t = (v & ((1 << shift) - 1)) as f64 / (1u64 << shift) as f64;
        t * t * (3.0 - 2.0 * t)
    };
    let (u, v) = (s(i), s(j));
    (c(0, 0) * (1.0 - u) + c(1, 0) * u) * (1.0 - v) + (c(0, 1) * (1.0 - u) + c(1, 1) * u) * v
}

/// Belt shrubs within `radius_m` of (lat, lon) degrees. `ground` as in [`crate::place::place`].
pub fn willows(lat_deg: f64, lon_deg: f64, radius_m: f64, ground: &(dyn Fn(f64, f64) -> f64 + Sync), level: &LakeLevelFn) -> Vec<Tree> {
    let radius_m = radius_m.min(REACH_M);
    let n0 = normal_from_geodetic(lat_deg.to_radians(), lon_deg.to_radians());
    let (c, _) = normal_to_key(n0, TREE_LEVEL);
    let (dx, dy, _) = cell_metrics(CellKey::new(c.face, TREE_LEVEL, c.i, c.j));
    let p0 = WGS84.surface_from_normal(n0);
    let eco = layer_id("ecology").unwrap();
    let spec = PlacementSpec { layer: eco, level: TREE_LEVEL, log2_count: TREE_LOG2, stream: SHORE_STREAM };
    let pls = LayerSeed::placement(WORLD_SEED, eco, PLACEMENT_VERSION);
    let look_seed = LayerSeed::new(WORLD_SEED, crate::LAYER_ID, crate::GENERATOR_VERSION, 5);
    let r = (radius_m / dx.min(dy)).ceil() as i64;
    let n = 1i64 << TREE_LEVEL;
    let t24 = (DENSITY * (1u64 << 24) as f64) as u32;
    let deg = |v: DVec3| {
        let (la, lo) = geodetic_from_normal(v);
        (la.to_degrees(), lo.to_degrees())
    };
    ((c.j as i64 - r).max(0)..(c.j as i64 + r + 1).min(n))
        .into_par_iter()
        .flat_map_iter(|j| {
            let mut out = Vec::new();
            for i in (c.i as i64 - r).max(0)..(c.i as i64 + r + 1).min(n) {
                let cell = stw_procgen_core::CellKey { face: c.face, level: TREE_LEVEL, i: i as u32, j: j as u32 };
                for k in candidates(&pls, &spec, cell) {
                    if !survives_q(k.seed[2], t24) {
                        continue;
                    }
                    let nrm = finest_to_normal(c.face, k.i as u64, k.j as u64);
                    let surf = WGS84.surface_from_normal(nrm);
                    if (surf - p0).length() > radius_m {
                        continue;
                    }
                    let (la, lo) = deg(nrm);
                    let Some(water) = level(la, lo) else { continue };
                    let h = ground(la, lo);
                    let above = h - water;
                    if water < LOWEST_M || !(0.03..ABOVE_M).contains(&above) {
                        continue;
                    }
                    // Nearest water in eight directions, and the slope from the same ring.
                    let (m_lat, m_lon) = (1.0 / 111_195.0, 1.0 / (111_195.0 * la.to_radians().cos()));
                    // `ground` is NaN where water keeps trees out: that is water here, too.
                    let at = |a: usize, d: f64| {
                        let (s, co) = (a as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                        let v = ground(la + d * s * m_lat, lo + d * co * m_lon);
                        if v.is_nan() { water - 0.1 } else { v }
                    };
                    let ring: [f64; 8] = std::array::from_fn(|a| at(a, 3.0));
                    let slope = ((ring[0] - ring[4]).hypot(ring[2] - ring[6]) / 6.0).atan().to_degrees();
                    let dist = if ring.iter().any(|&v| v < water) {
                        3.0
                    } else if (0..8).any(|a| at(a, 7.0) < water) {
                        7.0
                    } else if (0..8).any(|a| at(a, BELT_M) < water) {
                        BELT_M
                    } else {
                        continue;
                    };
                    // Thickets of 5 to 40 m with gaps; bedrock that dips into the lake stays bare.
                    let thick = 0.62 * patch(&look_seed, k.i, k.j, 13) + 0.38 * patch(&look_seed, k.i, k.j, 11);
                    let p = ((thick - 0.36) / 0.16).clamp(0.0, 1.0) * (1.25 - dist / BELT_M).min(1.0) * (1.0 - ((slope - 16.0) / 12.0).clamp(0.0, 1.0));
                    if (rand01(k.seed[3]) as f64) >= p {
                        continue;
                    }
                    let look = look_seed.seed4(&k.key.words(), SHORE_STREAM);
                    let u = rand01(look[1]);
                    // The middle of a thicket is oldest and tallest.
                    let tall = 0.55 + 0.45 * ((thick as f32 - 0.36) / 0.3).clamp(0.0, 1.0);
                    let height_m = (HEIGHT_M.0 + (HEIGHT_M.1 - HEIGHT_M.0) * u) * tall;
                    out.push(Tree { key: k.key, base: surf + nrm * h, species: DRUMMOND_WILLOW, height_m, look });
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f64 = 40.605;
    const LON: f64 = -111.692;

    /// A round lake of 100 m radius at 2,686 m in a bowl rising 1 in 10 (or 1 in 1.2 on the east).
    fn bowl(la: f64, lo: f64) -> f64 {
        let (y, x) = ((la - LAT) * 111_195.0, (lo - LON) * 111_195.0 * LAT.to_radians().cos());
        2_686.0 + (x.hypot(y) - 100.0) * if x > 0.0 { 0.8 } else { 0.1 }
    }

    #[test]
    fn a_belt_rings_gentle_shores_and_leaves_steep_rock_bare() {
        let level: LakeLevelFn = Arc::new(|_, _| Some(2_686.0));
        let w = willows(LAT, LON, 200.0, &bowl, &level);
        let pos: Vec<(f64, f64)> = w
            .iter()
            .map(|t| {
                let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(t.base);
                ((lo.to_degrees() - LON) * 111_195.0 * LAT.to_radians().cos(), (la.to_degrees() - LAT) * 111_195.0)
            })
            .collect();
        assert!(pos.len() > 60, "{}", pos.len());
        for (x, y) in &pos {
            assert!((99.0..116.0).contains(&x.hypot(*y)), "{x} {y}");
        }
        assert!(pos.iter().filter(|p| p.0 > 2.0).count() < pos.len() / 20);
        // the same shrubs from another window
        let v = willows(LAT + 0.0002, LON, 200.0, &bowl, &level);
        let common = |a: &[Tree], b: &[Tree]| a.iter().filter(|t| b.iter().any(|s| s.key == t.key && s.height_m == t.height_m && s.look == t.look)).count();
        assert_eq!(common(&w, &v), w.len());
        // Ground that is NaN under water, as the app passes it to keep trees out, moves few of them.
        let wet = |a: f64, b: f64| Some(bowl(a, b)).filter(|h| *h > 2_686.05).unwrap_or(f64::NAN);
        let u = willows(LAT, LON, 200.0, &wet, &level);
        assert!(u.len().abs_diff(w.len()) * 10 < w.len() && common(&u, &w) * 10 > w.len() * 9, "{} for {}", u.len(), w.len());
        // valley lakes keep their marsh
        let low: LakeLevelFn = Arc::new(|_, _| Some(1_347.0));
        assert!(willows(LAT, LON, 200.0, &|a, b| bowl(a, b) - 1_339.0, &low).is_empty());
    }
}
