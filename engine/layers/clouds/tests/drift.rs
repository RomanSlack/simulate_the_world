//! The clouds move with their own wind for two hours, then as one rigid shell, so days on a
//! running clock do not tear them into streaks.

mod common;
use common::*;
use stw_clouds::density::{density_at, drift, east_north};
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_clouds::CloudParams;

#[test]
fn the_first_two_hours_are_the_winds_own() {
    for t in [-7200.0, -100.0, 0.0, 14.4, 7200.0] {
        assert_eq!(drift(t), (t, 0.0));
    }
    // No jump in place or speed afterwards, and never more than three hours of wind.
    let mut last = drift(7199.0);
    for i in 0..20_000 {
        let q = drift(7200.0 + f64::from(i) * 10.0);
        assert!((0.0..=10.0).contains(&(q.0 - last.0)) && q.1 >= last.1 && q.0 <= 10_800.0);
        last = q;
    }
}

#[test]
fn a_wind_gradient_does_not_shred_the_clouds() {
    // Wind growing by 8 m/s over 100 km eastward, as across a front. Edges met on an 80 km line.
    let (lat, lon0) = (40.7f64.to_radians(), (-111.9f64).to_radians());
    let origin = ecef(40.7, -111.9, 4000.0);
    let east = east_north(lat, lon0).0;
    let edges = |t: f64| {
        let mut n = 0;
        let mut was = false;
        for i in 0..4000 {
            let along = f64::from(i) * 20.0;
            let x = origin + east * along;
            let (la, lo, _) = stw_planet_shape::ellipsoid::WGS84.ecef_to_geodetic(x);
            let mut col = CloudColumn::default();
            col.layers[1] = LayerColumn {
                cover: 0.5, cover_lod0: 0.5, base_m: 3000.0, top_m: 5000.0, water_path_g_m2: 100.0,
                wind_u: 5.0 + 8.0 * along / 100_000.0, ..Default::default()
            };
            let is = density_at(x, la, lo, 4000.0, &col, t, 100.0, &CloudParams::default(), noise()).sigma_t_per_m > 0.0;
            n += usize::from(is != was);
            was = is;
        }
        n
    };
    let fresh: usize = [0.0, 1800.0, 3600.0].iter().map(|&t| edges(t)).sum();
    for day in [1.0, 3.0, 30.0] {
        let old: usize = [0.0, 1800.0, 3600.0].iter().map(|&t| edges(t + day * 86_400.0)).sum();
        println!("edges on 3 x 80 km: {fresh} fresh, {old} after {day} days");
        assert!(old < 2 * fresh, "{fresh} edges fresh, {old} after {day} days");
    }
}
