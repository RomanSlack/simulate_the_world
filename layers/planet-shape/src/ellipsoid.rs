//! WGS84 ellipsoid and geodetic conversions in f64 (`planet-shape-0002`).
//!
//! Inverse (ECEF to geodetic): Vermeille's closed-form solution (H. Vermeille,
//! "Direct transformation from geocentric coordinates to geodetic coordinates",
//! J. Geodesy 76, 2002, 451-454; extended to the region inside the evolute in
//! J. Geodesy 85, 2011, 105-117), in the numerically careful arrangement Karney
//! uses in GeographicLib `Geocentric::IntReverse` (cancellation-free `uv` and
//! `k`, trigonometric branch when the discriminant is negative). It is
//! non-iterative: one cube root, a few square roots, no loop. Measured against
//! a 60-digit mpmath reference (tests/fixtures/geodetic_wgs84.csv): see the
//! layer README for numbers.

use glam::{DMat3, DVec3};
use stw_core_coords::Ecef;

/// A biaxial ellipsoid of revolution about the z axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipsoid {
    /// Equatorial radius, metres.
    pub a: f64,
    /// Inverse flattening.
    pub inv_f: f64,
    /// Polar radius, metres.
    pub b: f64,
    /// First eccentricity squared, f (2 - f).
    pub e2: f64,
}

impl Ellipsoid {
    pub const fn new(a: f64, inv_f: f64) -> Self {
        let f = 1.0 / inv_f;
        Ellipsoid {
            a,
            inv_f,
            b: a * (1.0 - f),
            e2: f * (2.0 - f),
        }
    }

    pub const fn f(&self) -> f64 {
        1.0 / self.inv_f
    }

    /// Geodetic latitude, longitude (radians) and ellipsoidal height (metres)
    /// to ECEF.
    pub fn geodetic_to_ecef(&self, lat: f64, lon: f64, h: f64) -> Ecef {
        let (sphi, cphi) = lat.sin_cos();
        let (slam, clam) = lon.sin_cos();
        let n = self.a / (1.0 - self.e2 * sphi * sphi).sqrt();
        DVec3::new(
            (n + h) * cphi * clam,
            (n + h) * cphi * slam,
            (n * (1.0 - self.e2) + h) * sphi,
        )
    }

    /// ECEF to geodetic latitude, longitude (radians) and ellipsoidal height
    /// (metres). Total: defined everywhere including the poles, the z axis and
    /// the centre (inside the evolute it returns the nearest-surface solution).
    pub fn ecef_to_geodetic(&self, p: Ecef) -> (f64, f64, f64) {
        let (x, y, z) = (p.x, p.y, p.z);
        let r = x.hypot(y);
        let lon = y.atan2(x);
        let a = self.a;
        let e2 = self.e2;
        let e2m = (1.0 - self.f()) * (1.0 - self.f()); // 1 - e2
        let e4 = e2 * e2;
        let pp = (r / a) * (r / a);
        let q = e2m * (z / a) * (z / a);
        let rr = (pp + q - e4) / 6.0;
        let (sphi, cphi, h);
        if !(e4 * q == 0.0 && rr <= 0.0) {
            let s = e4 * pp * q / 4.0;
            let r2 = rr * rr;
            let r3 = rr * r2;
            let disc = s * (2.0 * r3 + s);
            let mut u = rr;
            if disc >= 0.0 {
                let mut t3 = s + r3;
                // Pick the sign that avoids cancellation.
                t3 += if t3 < 0.0 { -disc.sqrt() } else { disc.sqrt() };
                let t = t3.cbrt();
                u += t + if t != 0.0 { r2 / t } else { 0.0 };
            } else {
                // Inside the evolute: three real roots, take the right one.
                let ang = (-disc).sqrt().atan2(-(s + r3));
                u += 2.0 * rr * (ang / 3.0).cos();
            }
            let v = (u * u + e4 * q).sqrt();
            let uv = if u < 0.0 { e4 * q / (v - u) } else { u + v };
            let w = (e2 * (uv - q) / (2.0 * v)).max(0.0);
            let k = uv / ((uv + w * w).sqrt() + w);
            let k1 = k;
            let k2 = k + e2;
            let d = k1 * r / k2;
            let hh = (z / k1).hypot(r / k2);
            sphi = (z / k1) / hh;
            cphi = (r / k2) / hh;
            h = (1.0 - e2m / k1) * d.hypot(z);
        } else {
            // On the equatorial plane inside the evolute (|r| < a e^2): the
            // nearest surface points are off the plane.
            let zz = ((e4 - pp) / e2m).sqrt();
            let xx = pp.sqrt();
            let hh = zz.hypot(xx);
            sphi = if z < 0.0 { -zz / hh } else { zz / hh };
            cphi = xx / hh;
            h = -a * e2m * hh / e2;
        }
        (sphi.atan2(cphi), lon, h)
    }

    /// Surface point whose ellipsoid normal is the unit vector `n`:
    /// `a (n.x, n.y, (1 - e^2) n.z) / sqrt(1 - e^2 n.z^2)` (Mapping point 2).
    pub fn surface_from_normal(&self, n: DVec3) -> Ecef {
        let k = self.a / (1.0 - self.e2 * n.z * n.z).sqrt();
        DVec3::new(k * n.x, k * n.y, k * (1.0 - self.e2) * n.z)
    }

    /// Point at ellipsoidal height `h` along the unit normal `n`.
    pub fn point_from_normal(&self, n: DVec3, h: f64) -> Ecef {
        self.surface_from_normal(n) + n * h
    }

    /// Meridional radius of curvature M at geodetic latitude `lat` (radians).
    pub fn meridian_radius(&self, lat: f64) -> f64 {
        let s = lat.sin();
        self.a * (1.0 - self.e2) / (1.0 - self.e2 * s * s).powf(1.5)
    }

    /// Prime-vertical radius of curvature N at geodetic latitude `lat` (radians).
    pub fn prime_vertical_radius(&self, lat: f64) -> f64 {
        let s = lat.sin();
        self.a / (1.0 - self.e2 * s * s).sqrt()
    }
}

/// WGS84 (NIMA TR8350.2): a = 6,378,137 m, 1/f = 298.257223563.
pub const WGS84: Ellipsoid = Ellipsoid::new(6_378_137.0, 298.257_223_563);

/// Unit geodetic normal (up) at geodetic latitude and longitude (radians).
pub fn normal_from_geodetic(lat: f64, lon: f64) -> DVec3 {
    let (sphi, cphi) = lat.sin_cos();
    let (slam, clam) = lon.sin_cos();
    DVec3::new(cphi * clam, cphi * slam, sphi)
}

/// Geodetic latitude and longitude (radians) of a unit normal: `asin(n.z)`
/// computed as `atan2(n.z, hypot(n.x, n.y))` for accuracy near the poles.
pub fn geodetic_from_normal(n: DVec3) -> (f64, f64) {
    (n.z.atan2(n.x.hypot(n.y)), n.y.atan2(n.x))
}

pub fn geodetic_to_ecef(lat: f64, lon: f64, h: f64) -> Ecef {
    WGS84.geodetic_to_ecef(lat, lon, h)
}

pub fn ecef_to_geodetic(p: Ecef) -> (f64, f64, f64) {
    WGS84.ecef_to_geodetic(p)
}

/// East-north-up basis (columns) at the unit geodetic normal `n`, in f64.
/// At the poles, where east is undefined, longitude 0 is used (east = +y at
/// the north pole).
pub fn enu_basis(n: DVec3) -> DMat3 {
    let lon = n.y.atan2(n.x);
    let (s, c) = lon.sin_cos();
    let east = DVec3::new(-s, c, 0.0);
    let north = n.cross(east);
    DMat3::from_cols(east, north, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_constants() {
        // b = 6,356,752.314245 m (TR8350.2 table 3.1).
        assert!((WGS84.b - 6_356_752.314_245).abs() < 1e-6, "{}", WGS84.b);
        assert!(
            (WGS84.e2 - 6.694_379_990_14e-3).abs() < 1e-14,
            "{}",
            WGS84.e2
        );
    }

    #[test]
    fn poles_and_centre_are_total() {
        let (lat, _, h) = ecef_to_geodetic(DVec3::new(0.0, 0.0, WGS84.b + 10.0));
        assert_eq!(lat, std::f64::consts::FRAC_PI_2);
        assert!((h - 10.0).abs() < 1e-9);
        let (lat, _, h) = ecef_to_geodetic(DVec3::new(0.0, 0.0, -WGS84.b));
        assert_eq!(lat, -std::f64::consts::FRAC_PI_2);
        assert!(h.abs() < 1e-9);
        let (lat, lon, h) = ecef_to_geodetic(DVec3::ZERO);
        assert!(lat.is_finite() && lon.is_finite() && h.is_finite());
        assert!(
            (h + WGS84.b).abs() < 1e-6,
            "centre is b below the pole: {h}"
        );
    }

    #[test]
    fn injected_offsets_are_recovered() {
        // S4 method: verify by injecting known offsets. +1 um of height moves
        // the point 1 um along the normal; +1e-9 rad of latitude moves it
        // M * 1e-9 m north.
        let (lat, lon) = (40.5958f64.to_radians(), (-111.7311f64).to_radians());
        let p0 = geodetic_to_ecef(lat, lon, 3453.0);
        let p1 = geodetic_to_ecef(lat, lon, 3453.0 + 1e-6);
        let n = normal_from_geodetic(lat, lon);
        assert!(((p1 - p0).dot(n) - 1e-6).abs() < 2e-9);
        let p2 = geodetic_to_ecef(lat + 1e-9, lon, 3453.0);
        let expect = (WGS84.meridian_radius(lat) + 3453.0) * 1e-9;
        assert!(
            ((p2 - p0).length() - expect).abs() < 2e-9,
            "{} vs {expect}",
            (p2 - p0).length()
        );
        let (lat2, _, h2) = ecef_to_geodetic(p2);
        assert!(((lat2 - lat) - 1e-9).abs() < 1e-15 && (h2 - 3453.0).abs() < 1e-8);
    }

    #[test]
    fn enu_is_orthonormal_and_up_is_normal() {
        for (lat, lon) in [
            (40.6, -111.7),
            (90.0, 0.0),
            (-90.0, 0.0),
            (0.0, 180.0),
            (-33.0, 151.0),
        ] {
            let n = normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon));
            let b = enu_basis(n);
            let m = b.transpose() * b;
            assert!(
                (m - DMat3::IDENTITY)
                    .to_cols_array()
                    .iter()
                    .all(|v| v.abs() < 1e-15)
            );
            assert!(b.determinant() > 0.0);
            assert_eq!(b.z_axis, n);
        }
    }

    #[test]
    fn normal_mapping_matches_geodetic() {
        // P(n) + h n equals geodetic_to_ecef for the geodetic normal n.
        let (lat, lon, h) = (0.7085f64, -1.95f64, 3453.0);
        let n = normal_from_geodetic(lat, lon);
        let d = WGS84.point_from_normal(n, h) - geodetic_to_ecef(lat, lon, h);
        assert!(d.length() < 2e-9, "{}", d.length());
    }
}
