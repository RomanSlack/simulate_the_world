//! The streamside belt on Big Cottonwood Creek (needs the river bake; skipped without it).
//! The ground is a plain bank rising 1 in 6 from the water.
use std::sync::Arc;

use stw_planet_shape::ellipsoid::geodetic_to_ecef;
use stw_trees_broadleaf::crown::library;
use stw_trees_broadleaf::place::Tree;
use stw_trees_broadleaf::species::*;
use stw_trees_broadleaf::streamside::{BELT_M, Streamside};
use stw_water_rivers::{Rivers, default_dir};

fn belt() -> Option<(Streamside, Vec<Tree>)> {
    let Ok(rivers) = Rivers::open(&default_dir()) else {
        eprintln!("skipped: no river bake at {}", default_dir().display());
        return None;
    };
    let s = Streamside { rivers: Arc::new(rivers) };
    let t = grow(&s);
    Some((s, t))
}

fn grow(s: &Streamside) -> Vec<Tree> {
    let bank = |lat: f64, lon: f64| s.at(geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 1770.0)).map_or(1770.0, |(d, h)| h + d / 6.0);
    s.place(40.629371, -111.739258, 300.0, &bank)
}

#[test]
fn species_follow_the_water_outward() {
    let Some((s, trees)) = belt() else { return };
    assert_eq!(trees, grow(&s), "placement is deterministic");
    let mean = |sp: u8| {
        let d: Vec<f64> = trees.iter().filter(|t| t.species == sp).map(|t| s.at(t.base).unwrap().0).collect();
        eprintln!("{:24} {:5}  mean distance {:5.1} m", SPECIES[sp as usize].name, d.len(), d.iter().sum::<f64>() / d.len().max(1) as f64);
        assert!(d.len() > 20 && d.iter().all(|&d| d > -1.0 && d < BELT_M));
        d.iter().sum::<f64>() / d.len() as f64
    };
    let order = [COYOTE_WILLOW, REDOSIER_DOGWOOD, THINLEAF_ALDER, WATER_BIRCH, NARROWLEAF_COTTONWOOD, BIGTOOTH_MAPLE].map(mean);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    let _ = [LADY_FERN, THIMBLEBERRY, COW_PARSNIP].map(mean);
}

/// Ground without a height (open water) carries no plant, and the rest of the belt stays.
#[test]
fn no_plant_without_ground() {
    let Some((s, all)) = belt() else { return };
    let dry = |t: &Tree| s.at(t.base).is_some_and(|(d, _)| d >= 1.5);
    let bank = |lat: f64, lon: f64| match s.at(geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 1770.0)) {
        Some((d, _)) if d < 1.5 => f64::NAN,
        Some((d, h)) => h + d / 6.0,
        None => 1770.0,
    };
    let trees = s.place(40.629371, -111.739258, 300.0, &bank);
    assert!(trees.iter().all(|t| t.base.is_finite()));
    let want = all.iter().filter(|t| dry(t)).count();
    assert!(want > 100 && trees.len().abs_diff(want) * 50 < want, "{} plants, {want} on dry ground before", trees.len());
}

#[test]
fn herbs_are_leaves_that_stand_on_the_ground() {
    for c in library().iter().filter(|c| c.arch.species >= LADY_FERN) {
        assert!(c.arch.bark.iter().all(|m| m.triangles() == 0));
        assert!(c.origin.z > -0.25 * c.arch.height_m && c.origin.z + c.extent < 2.5 * c.arch.height_m, "{} {} {}", c.arch.species, c.origin, c.extent);
    }
}
