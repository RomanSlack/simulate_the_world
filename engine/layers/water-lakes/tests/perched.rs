//! A perched tarn must not paint water on lower ground beside its outlet. The mask is wider
//! than the lake, so "terrain below the level inside the mask" alone floods the slope.

use stw_terrain::Terrain;
use stw_water_lakes::{Region, default_dir};

/// January: the seasonal anomaly of the tarns is 0, so the drawn area is the surveyed one.
#[test]
fn tarns_do_not_flood_the_slope_below_them() {
    let (Ok(r), Ok(t)) = (Region::open(&default_dir().join("m01")), Terrain::open_default()) else {
        eprintln!("skipped: no lake region or terrain");
        return;
    };
    // Cell area at 40.6 degrees north relative to a square of the latitude step.
    let texel_m2 = (r.step_deg * 111_195.0).powi(2) * 0.76;
    let sub = (r.step_deg * 111_195.0 / 3.0).round() as usize; // 3 m cells
    let cell = r.step_deg / sub as f64;
    let mut bad = Vec::new();
    for b in r.bodies.iter().filter(|b| b.grid.is_none() && b.bed_slope > 0.05) {
        let (mut raster, mut drawn) = (0.0, 0usize);
        for (k, _) in r.body.iter().enumerate().filter(|(_, v)| **v == b.id) {
            raster += r.coverage[k] as f64 / 255.0 * texel_m2;
            for c in 0..sub * sub {
                let lat = r.north - (k / r.cols) as f64 * r.step_deg - ((c / sub) as f64 + 0.5) * cell;
                let lon = r.west + (k % r.cols) as f64 * r.step_deg + ((c % sub) as f64 + 0.5) * cell;
                let depth = b.surface_h(lat, lon, 1) - t.height_at(lat, lon, 22).0;
                drawn += usize::from(depth > 0.0 && !b.is_spill(depth, 1));
            }
        }
        let ratio = drawn as f64 * texel_m2 / (sub * sub) as f64 / raster;
        eprintln!("{:<24} surveyed {raster:>7.0} m2, drawn / surveyed {ratio:.2}", b.name);
        if !(0.9..1.25).contains(&ratio) {
            bad.push((b.name.clone(), ratio));
        }
    }
    assert!(bad.is_empty(), "drawn area off the surveyed one: {bad:?}");
}
