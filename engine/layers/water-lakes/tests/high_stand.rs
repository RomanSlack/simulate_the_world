//! What stands on a shore all year asks for the lake's high stand ([`LakeBody::reaches`]).

use stw_water_lakes::{LakeBody, WaterKind};

/// A tarn (steep synthesized bed) with the seasonal cycle of the region file, or a flat lake.
fn lake(bed_slope: f32, monthly_anomaly_m: [f64; 12]) -> LakeBody {
    LakeBody {
        id: 1,
        kind: WaterKind::parse("FreshLake").unwrap(),
        name: "test".into(),
        level_m: 2_684.6,
        grid: None,
        monthly_anomaly_m,
        salinity_g_per_l: 0.0,
        n_water: 1.33,
        iop_set: String::new(),
        max_depth_m: 5.0,
        bed_slope,
        provenance: String::new(),
    }
}

/// No month draws water on ground the rule calls dry, and the slope under the outlet stays dry.
#[test]
fn no_month_floods_what_the_rule_calls_dry() {
    let tarn = [0.0, 0.0, 0.0, 0.0, 0.3, 0.7, 0.6, 0.3, 0.1, 0.0, 0.0, 0.0];
    let falling = [-0.4, -0.2, 0.0, 0.1, 0.3, 0.2, 0.0, -0.1, -0.2, -0.3, -0.4, -0.4];
    for (slope, year) in [(0.15, tarn), (0.15, falling), (0.001, falling)] {
        let b = lake(slope, year);
        let high = b.high_h(40.6, -111.7);
        for cm in -300..300 {
            let h = 2_684.6 + f64::from(cm) * 0.01;
            let drawn = (1..=12).any(|m| {
                let s = b.surface_h(40.6, -111.7, m);
                h < s && !b.is_spill(s - h, m)
            });
            assert_eq!(b.reaches(40.6, -111.7, h, 0.0), drawn, "ground {cm} cm over the mean level");
            assert!(!drawn || b.reaches(40.6, -111.7, h, 0.05));
            assert!(h < high + 0.7 || !b.reaches(40.6, -111.7, h, 0.7));
        }
    }
    let b = lake(0.15, tarn);
    assert!((b.high_h(40.6, -111.7) - 2_685.3).abs() < 1e-9);
    // A point flooded in June only: it must not carry a tree in October either.
    assert!(b.reaches(40.6, -111.7, 2_685.2, 0.05) && b.surface_h(40.6, -111.7, 10) < 2_685.2);
    assert!(!b.reaches(40.6, -111.7, 2_683.0, 0.05), "the slope below the outlet");
}
