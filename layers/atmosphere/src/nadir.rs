//! Nadir-fitted sphere (spec, "Planet shape"; atmosphere-0006): the atmosphere is a sphere
//! touching the WGS84 ellipsoid under the camera, centred on the geodetic normal, of the
//! Gaussian radius of curvature sqrt(M N) there.
//!
//! Why Gaussian: worst tangent-height error of a 20 km limb against the true ellipsoid
//! (tools/reference/ellipsoid_limb.py), at 400 km: 1.20 km at the equator, 1.07 km at
//! 40.7 N, 0.07 km at the pole. The geocentric radius gives 2.33, 0.99 and 2.34 km; a fixed
//! 6,371.3 km gives 1.95, 0.87 and 1.52 km. 1.2 km at the 2,300 km limb distance is 0.03 deg,
//! half a pixel at 1080p with a 60 deg field of view. At 10,000 km the error grows to 13 to
//! 18 km (about a pixel); a scaled-space ellipsoid march is the path there.
//!
//! The radius is quantised to whole km so a moving camera rebuilds the LUTs (about
//! 0.085 ms) only when it crosses a km step (43 times from equator to pole), not
//! every frame.

use glam::DVec3;
use stw_planet_shape::{WGS84, ecef_to_geodetic, normal_from_geodetic};

use crate::params::AtmosphereParams;

/// The sphere under the camera and the camera on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NadirSphere {
    /// Unit geodetic normal under the camera (the atmosphere's "up"; `SkyFrame::up`).
    pub up: DVec3,
    /// Radius of the local ground (m): Gaussian radius (whole km) + ground altitude.
    pub bottom_radius_m: f64,
    /// Camera height above the local ground (m) (`SkyFrame::height_m`).
    pub height_m: f64,
}

/// Gaussian radius of curvature sqrt(M N) of WGS84 at geodetic latitude `lat` (radians), m.
pub fn gaussian_radius_m(lat: f64) -> f64 {
    (WGS84.meridian_radius(lat) * WGS84.prime_vertical_radius(lat)).sqrt()
}

/// Nadir sphere for a camera at `cam_ecef` (m) over ground at `ground_altitude_m` above the
/// ellipsoid (the value in [`AtmosphereParams::ground_altitude_m`]).
pub fn nadir_sphere(cam_ecef: DVec3, ground_altitude_m: f64) -> NadirSphere {
    let (lat, lon, h) = ecef_to_geodetic(cam_ecef);
    let r = (gaussian_radius_m(lat) * 1e-3).round() * 1e3;
    NadirSphere { up: normal_from_geodetic(lat, lon), bottom_radius_m: r + ground_altitude_m, height_m: h - ground_altitude_m }
}

impl NadirSphere {
    /// `p` with its bottom radius set to this sphere's.
    pub fn apply(&self, p: AtmosphereParams) -> AtmosphereParams {
        AtmosphereParams { bottom_radius_m: self.bottom_radius_m as f32, ..p }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_planet_shape::geodetic_to_ecef;

    #[test]
    fn gaussian_radius_limits() {
        // Equator sqrt(a^2 (1 - e^2)) = b, pole a^2 / b; 40.7 N in between.
        let eq = gaussian_radius_m(0.0);
        let pole = gaussian_radius_m(std::f64::consts::FRAC_PI_2);
        assert!((eq - 6_356_752.3).abs() < 1.0, "{eq}");
        assert!((pole - 6_399_593.6).abs() < 1.0, "{pole}");
        let slc = gaussian_radius_m(40.7f64.to_radians());
        assert!(slc > eq && slc < pole, "{slc}");
    }

    #[test]
    fn nadir_sphere_at_400km_over_slc() {
        let (lat, lon) = (40.7f64.to_radians(), -111.9f64.to_radians());
        let s = nadir_sphere(geodetic_to_ecef(lat, lon, 400_000.0), 1_300.0);
        assert!((s.height_m - 398_700.0).abs() < 1e-3, "{s:?}");
        assert!((s.up - normal_from_geodetic(lat, lon)).length() < 1e-12);
        assert_eq!(s.bottom_radius_m % 1e3, 300.0);
        assert!((s.bottom_radius_m - 1_300.0 - gaussian_radius_m(lat)).abs() <= 500.0);
    }
}
