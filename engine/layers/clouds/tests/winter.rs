//! Fixed Wasatch grid in a mixed-phase deck. Test advection, replay and
//! continuity through both ends of the detail transition.
mod common;
use stw_clouds::{CloudParams, cloud_density, snapshot::winter_deck};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

#[test]
fn storm_moves_and_replays() {
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let noise = common::noise();
    let mut counts = Vec::new();
    for id in ["winter-overcast", "winter-broken"] {
        let snap = winter_deck(id).unwrap();
        let mut cloudy = 0;
        let mut moved = 0;
        for y in 0..24 {
            for x in 0..24 {
                let lat = (40.5 + f64::from(y) * 0.01).to_radians();
                let lon = (-111.8 + f64::from(x) * 0.01).to_radians();
                let pos = geodetic_to_ecef(lat, lon, 4900.0);
                let sample = |dt, fp| cloud_density(pos, dt, fp, &p, &snap, noise);
                let a = sample(0.0, 20.0);
                if a.sigma_t_per_m > 0.0 {
                    cloudy += 1;
                    assert!(a.ice_fraction > 0.5);
                    if (sample(20.0, 20.0).sigma_t_per_m - a.sigma_t_per_m).abs() > 0.00001 {
                        moved += 1;
                    }
                }
                assert_eq!(a, sample(0.0, 20.0));
                for fp in [125.0, 250.0] {
                    let left = sample(0.0, fp - 0.0001);
                    let right = sample(0.0, fp + 0.0001);
                    assert!((left.sigma_t_per_m - right.sigma_t_per_m).abs() < 1e-6);
                }
            }
        }
        println!("{id} at 4900 m. Cloudy {cloudy}/576, changed after 20 s {moved}.");
        assert!(moved > cloudy / 2);
        counts.push(cloudy);
    }
    assert!(counts[0] > counts[1] && counts[1] > 0);
}

#[test]
fn west_sun_reaches_valley_before_east_front() {
    use glam::DVec3;
    use stw_clouds::snapshot::{CloudColumn, EAST_FRONT_LON, front_sun_column};

    let lon = (f64::from(EAST_FRONT_LON) - 0.08).to_radians();
    let lat = 40.67_f64.to_radians();
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    let east = DVec3::Z.cross(up).normalize();
    let mut col = CloudColumn::default();
    col.layers[1].base_m = 2850.;
    col.layers[1].top_m = 5840.;
    col.layers[1].cover = 0.96;
    let cover = |dir: DVec3, t| front_sun_column(col, up, 1360., dir.normalize(), t).layers[1].cover;
    assert_eq!(cover(-east + 0.15 * up, 0.), 0.);
    assert_eq!(cover(east + 0.15 * up, 0.), 0.96);
    assert_eq!(cover(up, 0.), 0.);
    assert_eq!(cover(up, 700.), 0.96);
}

#[test]
fn mixed_phase_has_relief_and_preserves_mean_optical_depth() {
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let noise = common::noise();
    for id in ["wasatch-east", "winter-broken"] {
        let snap = winter_deck(id).unwrap();
        let mut total = [0.; 6];
        let mut max_phase_error = 0.0_f64;
        let footprints = [20., 125., 187.5, 250., 500., 4000.];
        let mut bases = Vec::new();
        let mut tops = Vec::new();
        let mut expected = 0.;
        for y in 0..24 {
            for x in 0..24 {
                let lat = 40.5 + f64::from(y) * 0.01;
                let lon = -111.7 + f64::from(x) * 0.01;
                let mut col = snap.column(lat, lon);
                // Isolate the middle layer before the regional front mask.
                col.layers[0] = Default::default();
                col.layers[2] = Default::default();
                let l = col.layers[1];
                expected += l.cover * stw_clouds::density::layer_tau(&l, col.land, &p);
                let dz = (l.top_m - l.base_m) / 60.;
                let mut top = 0.;
                for i in 0..60 {
                    let h = l.base_m + (f64::from(i) + 0.5) * dz;
                    let pos = common::ecef(lat, lon, h);
                    for (j, fp) in footprints.into_iter().enumerate() {
                        let s = stw_clouds::density::density_at(
                            pos, lat.to_radians(), lon.to_radians(), h, &col, 0., fp, &p, noise,
                        );
                        total[j] += f64::from(s.sigma_t_per_m) * dz;
                        if s.sigma_t_per_m > 0.0 {
                            max_phase_error = max_phase_error.max((f64::from(s.ice_fraction) - l.ice_fraction).abs());
                        }
                        if j == 0 && s.sigma_t_per_m > 0.001 {
                            if top == 0. { bases.push(h); }
                            top = h;
                        }
                    }
                }
                if top > 0. { tops.push(top); }
            }
        }
        bases.sort_by(f64::total_cmp);
        let underside = bases[bases.len() * 9 / 10] - bases[bases.len() / 10];
        tops.sort_by(f64::total_cmp);
        let relief = tops[tops.len() * 9 / 10] - tops[tops.len() / 10];
        let ratios = total.map(|v| v / expected);
        println!("{id} P90-P10 base {underside:.0} m, top {relief:.0} m, optical depth ratios {ratios:.3?}, phase error {max_phase_error:.3}");
        if id == "wasatch-east" {
            assert!(underside > 300.);
            assert!(relief > 400.);
        }
        assert!(max_phase_error < 1e-6);
        assert!(ratios.iter().all(|r| (r - 1.).abs() < 0.15));
    }
}

#[test]
fn regional_front_preserves_global_weather_and_area_paths() {
    use glam::DVec3;
    use stw_clouds::snapshot::{front_sun_column, front_weight, overlay_east_front};

    let up = |lat: f64, lon: f64| {
        let (s, c) = lat.to_radians().sin_cos();
        let (y, x) = lon.to_radians().sin_cos();
        DVec3::new(c * x, c * y, s)
    };
    let fallback = winter_deck("wasatch-east").unwrap();
    let core = fallback.column(40.75, -111.75).layers;
    assert_eq!(core[1].cover, f64::from(0.96_f32));
    assert_eq!(fallback.column(40., 180.).layers[1].cover, 0.);
    // The tapered edge over a clear background must stay clear
    // ahead of the front, without an annulus of spurious cloud.
    let west = fallback.column(40.75, -113.5);
    assert!(west.layers[1].cover > 0.);
    let normal = up(40.75, -113.5);
    let clear = front_sun_column(west, normal, 1400., normal, 0.);
    assert!(clear.layers[1].cover < 1e-6);
    drop(fallback);

    let mut s = winter_deck("winter-broken").unwrap();
    let original = s.column(40.75, -110.).layers;
    overlay_east_front(&mut s);
    let local = s.column(40.75, -111.75);
    assert_eq!(local.layers[1].cover, core[1].cover);
    for lon in [-180., -179.99, 179.99, 180., 0., -75.] {
        let normal = up(40.75, lon);
        let col = s.column(40.75, lon);
        assert_eq!(front_weight(normal), 0.);
        let sun = front_sun_column(col, normal, 0., normal, 0.);
        assert!((sun.layers[1].cover - original[1].cover).abs() < 1e-12);
        assert!((col.layers[0].wind_u - original[0].wind_u).abs() < 1e-12);
    }
    let w = front_weight(up(40.75, -110.));
    assert!(w > 0. && w < 1.);
    let taper = s.column(40.75, -110.);
    for ((a, b), c) in original.iter().zip(core).zip(taper.layers) {
        let wa = (1. - w) * a.cover * a.water_path_g_m2;
        let wb = w * b.cover * b.water_path_g_m2;
        let water = c.cover * c.water_path_g_m2;
        assert!((water - wa - wb).abs() < 1e-4);
        assert!((water * c.ice_fraction - wa * a.ice_fraction - wb * b.ice_fraction).abs() < 1e-4);
    }
}

#[test]
fn rain_reaches_the_valley_before_the_western_shore() {
    let snap = winter_deck("wasatch-east").unwrap();
    let noise = common::noise();
    let edge = |lon: f64, t| {
        let pos = geodetic_to_ecef(40.67_f64.to_radians(), lon.to_radians(), 1320.);
        stw_clouds::density::front_rain_edge(pos, &snap.column(40.67, lon), t, noise)
    };
    assert_eq!(edge(-112.1, 900.), 0.);
    assert_eq!(edge(-111.79, 900.), 1.);
    let mut last = edge(-111.842, 0.);
    assert_eq!(last, 0.);
    for t in 1..=1200 {
        let next = edge(-111.842, f64::from(t));
        assert!((next - last).abs() < 0.08);
        last = next;
    }
    assert_eq!(last, 1.);
    assert_eq!(edge(-111.842, 0.), 0.);
}
