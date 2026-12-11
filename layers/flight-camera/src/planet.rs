//! Planet shape behind a small trait, so `stw-planet-shape`'s WGS84 ellipsoid
//! can replace the sphere without touching the evaluator. Swapping it changes
//! every pose (and so every golden pose hash): that is a path-version change.

use crate::Ecef;
use crate::dmath::{atan2, cbrt, cos, hypot, sin};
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

/// The WGS84 ellipsoid (NIMA TR8350.2), with geodetic latitude and heights
/// along the ellipsoid normal, as `stw-planet-shape` defines them. Evaluated
/// here with the deterministic `dmath` functions (the pure-Rust `libm`), so
/// poses stay bit-identical on every machine; `stw-planet-shape` uses the
/// platform libm, which may differ in the last bits. Agreement with it is a
/// test (`tests/wgs84.rs`).
#[derive(Clone, Copy, Debug)]
pub struct Wgs84;

impl Wgs84 {
    pub const A: f64 = 6_378_137.0;
    pub const INV_F: f64 = 298.257_223_563;

    fn e2() -> f64 {
        let f = 1.0 / Self::INV_F;
        f * (2.0 - f)
    }

    /// ECEF to geodetic latitude, longitude (radians) and ellipsoidal height:
    /// Vermeille's closed form in Karney's arrangement, the same algebra as
    /// `stw_planet_shape::Ellipsoid::ecef_to_geodetic` (outside the evolute;
    /// the camera is never within 43 km of the Earth's centre).
    pub fn ecef_to_geodetic(p: Ecef) -> (f64, f64, f64) {
        let (x, y, z) = (p.x, p.y, p.z);
        let a = Self::A;
        let f = 1.0 / Self::INV_F;
        let e2 = Self::e2();
        let e2m = (1.0 - f) * (1.0 - f);
        let e4 = e2 * e2;
        let r = hypot(x, y);
        let lon = atan2(y, x);
        let pp = (r / a) * (r / a);
        let q = e2m * (z / a) * (z / a);
        let rr = (pp + q - e4) / 6.0;
        let s = e4 * pp * q / 4.0;
        let r2 = rr * rr;
        let r3 = rr * r2;
        let disc = s * (2.0 * r3 + s);
        let mut u = rr;
        if disc >= 0.0 {
            let mut t3 = s + r3;
            t3 += if t3 < 0.0 { -disc.sqrt() } else { disc.sqrt() };
            let t = cbrt(t3);
            u += t + if t != 0.0 { r2 / t } else { 0.0 };
        } else {
            let ang = atan2((-disc).sqrt(), -(s + r3));
            u += 2.0 * rr * cos(ang / 3.0);
        }
        let v = (u * u + e4 * q).sqrt();
        let uv = if u < 0.0 { e4 * q / (v - u) } else { u + v };
        let w = (e2 * (uv - q) / (2.0 * v)).max(0.0);
        let k = uv / ((uv + w * w).sqrt() + w);
        let k2 = k + e2;
        let d = k * r / k2;
        let hh = hypot(z / k, r / k2);
        let (sphi, cphi) = ((z / k) / hh, (r / k2) / hh);
        let h = (1.0 - e2m / k) * hypot(d, z);
        (atan2(sphi, cphi), lon, h)
    }
}

impl PlanetShape for Wgs84 {
    fn geodetic_to_ecef(&self, lat: f64, lon: f64, h: f64) -> Ecef {
        let e2 = Self::e2();
        let (sphi, cphi) = (sin(lat), cos(lat));
        let n = Self::A / (1.0 - e2 * sphi * sphi).sqrt();
        DVec3::new(
            (n + h) * cphi * cos(lon),
            (n + h) * cphi * sin(lon),
            (n * (1.0 - e2) + h) * sphi,
        )
    }

    fn height(&self, p: Ecef) -> f64 {
        Self::ecef_to_geodetic(p).2
    }

    fn enu_basis(&self, p: Ecef) -> DMat3 {
        let (lat, lon, _) = Self::ecef_to_geodetic(p);
        let (sphi, cphi) = (sin(lat), cos(lat));
        let (slam, clam) = (sin(lon), cos(lon));
        let up = DVec3::new(cphi * clam, cphi * slam, sphi);
        let east = DVec3::new(-slam, clam, 0.0);
        DMat3::from_cols(east, up.cross(east), up)
    }
}

/// Planet named in a path file (`planet = "sphere" | "wgs84"`).
pub fn by_name(name: &str) -> Option<std::sync::Arc<dyn PlanetShape>> {
    match name {
        "sphere" => Some(std::sync::Arc::new(Sphere::EARTH)),
        "wgs84" => Some(std::sync::Arc::new(Wgs84)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmath::DEG;

    #[test]
    fn wgs84_round_trip() {
        let w = Wgs84;
        for (lat, lon, h) in [
            (40.7, -111.96, 1400.0),
            (89.9, 10.0, -50.0),
            (-33.0, 151.0, 3.0e7),
            (0.0, 0.0, 0.0),
        ] {
            let p = w.geodetic_to_ecef(lat * DEG, lon * DEG, h);
            let (la, lo, hh) = Wgs84::ecef_to_geodetic(p);
            assert!((la - lat * DEG).abs() < 1e-14, "{lat}");
            assert!((lo - lon * DEG).abs() < 1e-14, "{lon}");
            assert!((hh - h).abs() < 1e-6 * (1.0 + h.abs() * 1e-3), "{h}: {hh}");
            let b = w.enu_basis(p);
            assert!((b.x_axis.cross(b.y_axis) - b.z_axis).length() < 1e-12);
        }
    }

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
