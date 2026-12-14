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
