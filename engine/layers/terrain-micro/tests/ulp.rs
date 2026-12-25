//! Hard rule 3 on talus: which blocks lie where, if every ground height moves by one unit in the
//! last place. The supply is counted from long hashed walks over the terrain's slopes, so one
//! changed step moves the whole rest of a walk.

use glam::DVec3;
use std::collections::BTreeSet;
use std::sync::Arc;
use stw_planet_shape::{finest_to_normal, geodetic_from_normal, geodetic_to_ecef};
use stw_terrain_micro::talus::{CLASSES, GroundFn, TILE, Talus, tile_level};

const O: u64 = 1 << 31;
const UNIT_M: f64 = 0.00246;

/// A 60 degree cliff over a 33 degree apron with gullies and bumps, on face 1; `nudge` moves
/// every height.
fn cliff(nudge: fn(f64) -> f64) -> Talus {
    let ground: GroundFn = Arc::new(move |face, i, j, _| {
        let f = |i: u64, j: u64| {
            let (x, y) = ((i as f64 - O as f64) * UNIT_M, (j as f64 - O as f64) * UNIT_M);
            let base = if x < 0.0 { -x * 1.73 } else if x < 90.0 { -0.65 * x } else { -58.5 - 0.05 * (x - 90.0) };
            nudge(2600.0 + base + 1.5 * (y / 11.0).sin() + 0.6 * (x / 7.0 + y / 5.0).sin())
        };
        let p = |i: u64, j: u64| {
            let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
            geodetic_to_ecef(la, lo, f(i, j))
        };
        let e = 512;
        let n: DVec3 = (p(i + e, j) - p(i - e, j)).cross(p(i, j + e) - p(i, j - e)).normalize();
        let up = finest_to_normal(face, i, j);
        (f(i, j), if n.dot(up) < 0.0 { -n } else { n })
    });
    Talus::new(ground, Arc::new(|_, i, _| (if i < O { 1.0 } else { 0.4 }, 2)))
}

/// Blocks as (class, tile, seed-like identity): their class and centre to 5 cm.
fn blocks(t: &Talus) -> BTreeSet<(u8, i64, i64)> {
    let mut out = BTreeSet::new();
    for class in 3..CLASSES as u8 {
        let s = 32 - tile_level(class);
        let span = (TILE as f64) * (1u64 << s) as f64 / TILE as f64 * UNIT_M;
        for a in 0..=(110.0 / span) as u32 {
            for b in 0..=(24.0 / span) as u32 {
                let key = (class, 1u8, (O >> s) as u32 + a, (O >> s) as u32 + b);
                out.extend(t.tile(key).iter().map(|k| (class, (k.centre.x * 4.0).round() as i64, (k.centre.z * 4.0).round() as i64)));
            }
        }
    }
    out
}

#[test]
fn one_ulp_of_the_ground_moves_few_blocks() {
    let base = blocks(&cliff(|h| h));
    assert!(base.len() > 500, "{} blocks", base.len());
    assert_eq!(base, blocks(&cliff(|h| h)));
    let share = |n: fn(f64) -> f64| base.symmetric_difference(&blocks(&cliff(n))).count() as f64 / base.len() as f64;
    let (f64_ulp, f32_ulp) = (share(f64::next_up), share(|h| (h as f32).next_up() as f64));
    let rounded = share(|h| h as f32 as f64);
    println!("{} blocks; changed by one f64 ulp of height {f64_ulp:.5}, by f32 rounding {rounded:.5}, by one f32 ulp {f32_ulp:.5}", base.len());
    assert!(f64_ulp < 0.001, "{f64_ulp}");
}
