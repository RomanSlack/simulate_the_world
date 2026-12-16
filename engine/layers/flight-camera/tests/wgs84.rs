//! `flight-camera`'s deterministic WGS84 agrees with `stw-planet-shape` (the
//! owner of the planet's shape) to well under a millimetre.

use glam::DVec3;
use stw_flight_camera::{PlanetShape, Wgs84};

#[test]
fn agrees_with_planet_shape() {
    let mut worst_p: f64 = 0.0;
    let mut worst_h: f64 = 0.0;
    let mut worst_up: f64 = 0.0;
    for i in 0..37 {
        for j in 0..24 {
            for &h in &[-400.0, 0.0, 100.0, 12_000.0, 400_000.0] {
                let lat = (-90.0 + 5.0 * i as f64).to_radians();
                let lon = (-180.0 + 15.0 * j as f64 + 0.37).to_radians();
                let p = Wgs84.geodetic_to_ecef(lat, lon, h);
                let q = stw_planet_shape::geodetic_to_ecef(lat, lon, h);
                worst_p = worst_p.max((p - q).length());
                worst_h = worst_h.max((Wgs84.height(q) - h).abs());
                let up: DVec3 = Wgs84.enu_basis(q).z_axis;
                let n = stw_planet_shape::normal_from_geodetic(lat, lon);
                worst_up = worst_up.max((up - n).length());
            }
        }
    }
    assert!(worst_p < 1e-6, "position {worst_p} m");
    assert!(worst_h < 1e-6, "height {worst_h} m");
    assert!(worst_up < 1e-12, "up {worst_up}");
}
