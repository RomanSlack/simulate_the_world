//! Geocentric position of the Moon.
//!
//! Method: series fitted to JPL DE440 (Park et al. 2021, public domain) by
//! `tools/fit_de440.py` (celestial-0009): longitude, latitude and distance in a
//! fixed J2000 ecliptic frame, terms chosen by frequency analysis of DE440
//! itself (arguments are Delaunay combinations where the data prefer them,
//! free frequencies otherwise). See `series.rs` and the layer README for the
//! fit error inside and outside the fit span.

use glam::DVec3;

use crate::de440_series as s;
use crate::series::{Coordinate, geocentric};
use crate::time::Tt;

/// Speed of light (m/s).
const C_M_S: f64 = 299_792_458.0;
const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;

static LON: Coordinate = Coordinate {
    poly: &s::MOON_LON_POLY,
    scale: ARCSEC,
    t0: &s::MOON_LON_T0,
    t1: &s::MOON_LON_T1,
    t2: &s::MOON_LON_T2,
    rate_terms: s::MOON_LON_RATE_TERMS,
};
static LAT: Coordinate = Coordinate {
    poly: &s::MOON_LAT_POLY,
    scale: ARCSEC,
    t0: &s::MOON_LAT_T0,
    t1: &s::MOON_LAT_T1,
    t2: &s::MOON_LAT_T2,
    rate_terms: s::MOON_LAT_RATE_TERMS,
};
static DIST: Coordinate = Coordinate {
    poly: &s::MOON_DIST_POLY,
    scale: 1.0,
    t0: &s::MOON_DIST_T0,
    t1: &s::MOON_DIST_T1,
    t2: &s::MOON_DIST_T2,
    rate_terms: s::MOON_DIST_RATE_TERMS,
};

/// Geometric geocentric position of the Moon at TT `t` (metres), ICRS axes,
/// with its velocity (m/s). TDB is taken equal to TT (under 2 ms).
pub fn moon_geocentric_geometric(t: Tt) -> (DVec3, DVec3) {
    geocentric(&LON, &LAT, &DIST, t)
}

/// Geocentric position of the Moon as seen from the Earth's centre at TT `t`
/// (metres, ICRS axes): the geometric position at t - tau, tau = r / c (light
/// time, about 1.28 s, 0.7 arcsec). For a geocentric observer the Earth's
/// own motion during tau cancels annual aberration to first order, so no
/// aberration term is added (gravitational deflection by the Sun is a few
/// milliarcseconds and is ignored).
pub fn moon_geocentric(t: Tt) -> DVec3 {
    let (x, v) = moon_geocentric_geometric(t);
    x - v * (x.length() / C_M_S)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_matches_finite_difference() {
        let t = Tt::from_jd_tt(2_461_000.5);
        let (_, v) = moon_geocentric_geometric(t);
        let (a, _) = moon_geocentric_geometric(Tt(t.0 - 500_000));
        let (b, _) = moon_geocentric_geometric(Tt(t.0 + 500_000));
        let fd = b - a; // over 1 s
        assert!((fd - v).length() < 1e-3 * v.length(), "{fd} vs {v}");
    }

    #[test]
    fn matches_de440_sample() {
        // DE440 (jplephem: segment 3->301 minus 3->399) at JD 2461000.5 TDB, km,
        // ICRS. The fit error is under 1 arcsec (1.9 km across) and 1 km in range.
        let want = DVec3::new(-162_509.709_444, -326_349.963_920, -179_664.561_463) * 1e3;
        let (x, _) = moon_geocentric_geometric(Tt::from_jd_tt(2_461_000.5));
        assert!((x - want).length() < 2.5e3, "{x} vs {want}");
    }
}
