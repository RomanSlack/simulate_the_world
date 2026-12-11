//! Planet shape behind a small trait, so `stw-planet-shape`'s WGS84 ellipsoid
//! can replace the sphere without touching the evaluator. Swapping it changes
//! every pose (and so every golden pose hash): that is a path-version change.

use crate::Ecef;
use crate::dmath::{atan2, cos, sin};
use glam::{DMat3, DVec3};

/// What the camera needs from the planet.
pub trait PlanetShape: Send + Sync {
    /// Geodetic (latitude, longitude in radians, height above the reference
    /// surface in metres) to ECEF.
    fn geodetic_to_ecef(&self, lat: f64, lon: f64, h: f64) -> Ecef;
    /// Height of `p` above the reference surface, metres (negative inside).
    fn height(&self, p: Ecef) -> f64;
    /// Local east, north, up basis at `p` (columns E, N, U).
    fn enu_basis(&self, p: Ecef) -> DMat3;
}

/// A sphere centred on the origin. Default: mean Earth radius 6,371,000 m.
#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub radius: f64,
}

impl Sphere {
    pub const EARTH: Sphere = Sphere {
        radius: 6_371_000.0,
    };
}

impl PlanetShape for Sphere {
    fn geodetic_to_ecef(&self, lat: f64, lon: f64, h: f64) -> Ecef {
        let r = self.radius + h;
        let cl = cos(lat);
        DVec3::new(r * cl * cos(lon), r * cl * sin(lon), r * sin(lat))
    }

    fn height(&self, p: Ecef) -> f64 {
        // f64 spacing at 6.4e6 m is 0.93 nm, two orders below the 10 um floor.
        p.length() - self.radius
    }

    fn enu_basis(&self, p: Ecef) -> DMat3 {
        let lon = atan2(p.y, p.x);
        let up = p.normalize();
        let east = DVec3::new(-sin(lon), cos(lon), 0.0);
        let north = up.cross(east);
        DMat3::from_cols(east, north, up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmath::DEG;

    #[test]
    fn enu_is_orthonormal_and_up_is_radial() {
        let s = Sphere::EARTH;
        let p = s.geodetic_to_ecef(40.5958 * DEG, -111.7311 * DEG, 3453.0);
        let b = s.enu_basis(p);
        assert!((s.height(p) - 3453.0).abs() < 1e-8);
        assert!((b.x_axis.cross(b.y_axis) - b.z_axis).length() < 1e-12);
        assert!(b.y_axis.z > 0.0, "north points toward +Z");
    }
}
