//! One rule for where a lake is and how high it stands, whoever asks and in every month
//! (test-water). Users go through `Region::open_month` and `Region::water_over`.

use stw_water_lakes::{LakeBody, Lakes, Region, WaterKind, default_dir};

/// One tarn at 2,700 m whose mask covers all 4 x 4 texels, over `month`'s level.
fn tarn(month: u32) -> Region {
    let body = LakeBody {
        id: 3,
        kind: WaterKind::FreshLake,
        name: "tarn".into(),
        level_m: 2_700.0,
        grid: None,
        monthly_anomaly_m: [0.0, 0.0, 0.0, 0.0, 0.3, 0.7, 0.6, 0.3, 0.1, 0.0, 0.0, 0.0],
        salinity_g_per_l: 0.0,
        n_water: 1.333,
        iop_set: "alpine_tarn".into(),
        max_depth_m: 10.0,
        bed_slope: 0.15,
        provenance: String::new(),
    };
    Region {
        north: 40.61, west: -111.70, step_deg: 1.0 / 1200.0, rows: 4, cols: 4, month,
        body: vec![3; 16], coverage: vec![255; 16], shore_unit_m: 1.0, shore: vec![-20; 16],
        fetch: std::sync::Arc::new(vec![0; 64]), fetch_rows: 2, fetch_cols: 2, bodies: vec![body],
    }
}

#[test]
fn the_bank_and_the_slope_below_the_outlet_are_dry_in_every_month() {
    for month in 1..=12 {
        let r = tarn(month);
        let (la, lo) = (40.609, -111.699);
        let level = r.bodies[0].surface_h(la, lo, month);
        let wet = |h: f64| r.water_over(la, lo, month, h).map(|w| w.1);
        assert_eq!(wet(level - 0.01), Some(level), "month {month}");
        assert_eq!(wet(2_699.9), Some(level), "surveyed water, month {month}");
        assert_eq!(wet(level), None);
        assert_eq!(wet(level + 0.5), None);
        assert_eq!(wet(2_690.0), None, "10 m below the outlet, month {month}");
        assert!(r.water_over(41.5, lo, month, 0.0).is_none(), "off the raster");
        // The sample with depth and coverage is the same water.
        let lakes = Lakes { region: r };
        for h in [2_690.0, 2_699.5, 2_699.9, 2_700.2, 2_700.5, 2_701.0] {
            let (a, b) = (lakes.region.water_over(la, lo, month, h).map(|w| w.1), lakes.water_at(la, lo, month, h).map(|w| w.surface_h_ellipsoidal));
            assert_eq!(a, b, "{h} m, month {month}");
        }
    }
}

/// Three rasters are built. A month without its own must not take its neighbour's level: grass
/// and flowers read `Region::month`, the picture the world month.
#[test]
fn every_month_has_its_own_level() {
    let root = default_dir();
    if !root.join("m06/region.json").exists() {
        eprintln!("skipped: no lake region at {}", root.display());
        return;
    }
    for month in [1, 4, 5, 6, 8, 12] {
        let r = Region::open_month(&root, month).unwrap();
        assert_eq!(r.month, month);
        for b in &r.bodies {
            let (la, lo) = (40.6, -111.7);
            let year: f64 = b.surface_h(la, lo, r.month) - b.monthly_anomaly_m[month as usize - 1];
            assert!((year - b.grid.as_ref().map_or(b.level_m, |g| g.at(la, lo))).abs() < 1e-9, "{} in month {month}", b.name);
        }
    }
}
