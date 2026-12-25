//! What every user of `distance_to_water_m` may rely on (test-water). The network is made up,
//! so these run without data: a creek with a bend, a confluence and a wide river.

use crate::planform::MarshMap;
use crate::*;

fn seg(p: [f32; 2], q: [f32; 2], h: [f32; 2], hw: f32) -> SegmentGpu {
    SegmentGpu { a: [p[0], p[1], q[0], q[1]], b: [h[0], h[1], hw, 0.4], c: [1.0, 0.4, 0.0, 0.01], d: [0.0; 4] }
}

/// A 1.5 m wide creek with a bend that joins a 20 m wide river, on 32 m cells.
fn network() -> Rivers {
    let (lat, lon) = (40.6f64.to_radians(), (-111.8f64).to_radians());
    let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let mut r = Rivers {
        anchor_lat_deg: 40.6,
        anchor_lon_deg: -111.8,
        anchor: stw_planet_shape::ellipsoid::geodetic_to_ecef(lat, lon, 0.0),
        east,
        north: up.cross(east),
        cell_m: 32.0,
        pad_m: 32.0,
        e0: -320.0,
        n0: -320.0,
        cols: 20,
        rows: 20,
        segments: vec![
            seg([-60.0, 110.0], [-20.0, 70.0], [104.0, 102.5], 0.75),
            seg([-20.0, 70.0], [-25.0, 30.0], [102.5, 101.0], 0.75),
            seg([-25.0, 30.0], [0.0, 0.0], [101.0, 100.0], 0.75),
            seg([-200.0, 5.0], [0.0, 0.0], [100.2, 100.0], 10.0),
            seg([0.0, 0.0], [200.0, -40.0], [100.0, 99.8], 10.0),
        ],
        cell_start: vec![],
        cell_items: vec![],
        reaches: vec![],
        mouths: vec![],
        natural: Default::default(),
    };
    r.index();
    r
}

/// Every pair of neighbouring points 0.1 m apart on 60 lines through the network.
fn walk(mut f: impl FnMut((f64, f64), (f64, f64))) {
    for k in 0..60 {
        let (s, c) = (k as f64 * 0.41).sin_cos();
        let (e, n) = (-90.0 + 3.1 * k as f64, 90.0 - 2.3 * k as f64);
        let at = |i: i32| (e + c * 0.1 * i as f64, n + s * 0.1 * i as f64);
        for i in -900..900 {
            f(at(i), at(i + 1));
        }
    }
}

#[test]
fn distance_is_continuous_and_changes_sign_at_the_bank() {
    let r = network();
    let mut banks = 0;
    walk(|p, q| {
        let (a, b) = (r.distance_to_water_plane(p.0, p.1, 400.0), r.distance_to_water_plane(q.0, q.1, 400.0));
        assert!((a - b).abs() < 0.1 + 1e-4, "{a} then {b} within 0.1 m at {p:?}");
        assert_eq!(a < 0.0, r.channel_at_plane(p.0, p.1).is_some(), "{a} m at {p:?}");
        banks += usize::from((a < 0.0) != (b < 0.0));
    });
    assert!(banks > 100, "{banks} banks crossed");
}

/// A search that finds nothing within its range answers "far", at any range and off the grid.
#[test]
fn beyond_its_range_the_answer_is_far_and_never_wet() {
    let r = network();
    for max in [0.5, 1.0, 1.25, 4.0, 10.0, 31.0, 100.0] {
        walk(|p, _| {
            let (d, all) = (r.distance_to_water_plane(p.0, p.1, max), r.distance_to_water_plane(p.0, p.1, 2_000.0));
            if f64::from(all) <= max {
                assert_eq!(d, all, "range {max} m at {p:?}");
            } else {
                assert_eq!(d, f32::MAX, "{all} m away, range {max} m, at {p:?}");
            }
        });
    }
    for p in [(5_000.0, 0.0), (0.0, -9_000.0), (1e7, 1e7)] {
        assert_eq!(r.distance_to_water_plane(p.0, p.1, 10.0), f32::MAX);
        assert_eq!(r.channel_at_plane(p.0, p.1), None);
    }
}

/// Still water of the marsh counts like a channel; its reeds and mud do not.
#[test]
fn a_marsh_pool_is_water_and_its_reeds_are_not() {
    let mut r = network();
    // A pool of 12 m radius at (60, 60) with 8 m of reeds; mapped within 40 m only.
    r.natural.marsh = Some(MarshMap(std::sync::Arc::new(|e, n| {
        let d = ((e - 60.0).hypot(n - 60.0) - 12.0) as f32;
        (d < 28.0).then_some((d, if (0.0..8.0).contains(&d) { 1.0 } else { 0.0 }))
    })));
    let p = |e: f64| r.anchor + r.east * e + r.north * 60.0;
    assert!(r.in_water(p(60.0), 0.0) && r.in_water(p(71.9), 0.0) && !r.in_water(p(72.1), 0.0));
    assert!(r.in_water(p(73.0), roots::BROADLEAF_M) && !r.in_water(p(73.0), roots::CONIFER_M));
    assert!(r.marsh_cover(p(75.0)) == 1.0 && r.distance_to_water_m(p(75.0), 4.0) > 2.9);
    assert_eq!(r.distance_to_water_m(p(82.0), 4.0), f32::MAX);
}
