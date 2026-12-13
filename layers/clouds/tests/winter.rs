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
