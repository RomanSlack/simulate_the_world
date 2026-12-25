//! The app's ground height is NaN in water and within 1.5 m of it (test-water). No reader of it
//! may let that NaN through: `NaN.min(1.0)` is 1.0 and `x >= NaN` is false, so an unchecked NaN
//! passes a survival test and stands a plant at a NaN position.
use std::sync::Arc;

use stw_trees_broadleaf::{place::place, shore::willows};

const M_LAT: f64 = 111_195.0;

#[test]
fn trees_keep_out_of_ground_that_is_not_a_number() {
    let Ok(field) = stw_ecology::CommunityField::load(&stw_ecology::CommunityField::default_dir().join("valley")) else {
        eprintln!("skipped: no field");
        return;
    };
    let (lat, lon) = (40.701214, -111.858794);
    // Creeks 3 m wide every 40 m.
    let creeks = |la: f64, _: f64| if ((la - lat) * M_LAT).rem_euclid(40.0) < 3.0 { f64::NAN } else { 1300.0 };
    let (dry, wet) = (place(&field, lat, lon, 1500.0, &|_: f64, _: f64| 1300.0), place(&field, lat, lon, 1500.0, &creeks));
    assert!(wet.len() < dry.len() && !wet.is_empty(), "{} of {}", wet.len(), dry.len());
    assert!(wet.iter().all(|t| t.base.is_finite()));
}

#[test]
fn a_creek_into_a_lake_takes_willows_away_and_adds_none() {
    let (lat, lon) = (40.605f64, -111.692);
    let xy = |la: f64, lo: f64| ((lo - lon) * M_LAT * lat.to_radians().cos(), (la - lat) * M_LAT);
    // A round lake of 100 m radius at 2,686 m, its bank rising 1 in 10.
    let bank = |la: f64, lo: f64| {
        let (x, y) = xy(la, lo);
        2_686.0 + (x.hypot(y) - 100.0) * 0.1
    };
    // Creeks 3 m wide every 12 m.
    let creeks = |la: f64, lo: f64| if xy(la, lo).1.rem_euclid(12.0) < 3.0 { f64::NAN } else { bank(la, lo) };
    let level: stw_trees_broadleaf::shore::LakeLevelFn = Arc::new(|_, _| Some(2_686.0));
    let (dry, wet) = (willows(lat, lon, 200.0, &bank, &level), willows(lat, lon, 200.0, &creeks, &level));
    let new = wet.iter().filter(|t| !dry.iter().any(|d| d.key == t.key)).count();
    eprintln!("{} willows without creeks, {} with, {new} of them new", dry.len(), wet.len());
    assert!(wet.iter().all(|t| t.base.is_finite()));
    assert!(!wet.is_empty() && new == 0, "{new} willows only because a creek is near");
}

/// Two branches that merge without a conflict can still meet here: one makes the ground NaN, the
/// other reads it. Every line that takes a height from `ground` is followed by its test.
#[test]
fn every_reader_of_the_ground_tests_for_nan() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut readers = 0;
    for f in std::fs::read_dir(src).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        let text = std::fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.contains("= ground(") || l.contains("= ground.height(")) {
            readers += 1;
            let after = lines[i + 1..lines.len().min(i + 5)].join("\n");
            // `(a..b).contains(&NaN)` is false.
            assert!(after.contains("is_finite()") || after.contains(".contains(&"), "{}:{}: {} takes a NaN height", f.display(), i + 1, l.trim());
        }
    }
    assert!(readers >= 4, "{readers} readers found: has `ground` been renamed?");
}
