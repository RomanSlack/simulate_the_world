//! Geocentric position of the Sun.
//!
//! Method: series fitted to JPL DE440 (Park et al. 2021, public domain) by
//! `tools/fit_de440.py` (celestial-0009): the Sun's geocentric longitude,
//! latitude and distance in a fixed J2000 ecliptic frame, so the Earth's
//! motion about the Earth-Moon barycentre (6.4 arcsec) is included.
//!
//! Apparent place: for a geocentric observer, light time plus annual
//! aberration is S(t) + tau (v_earth - v_sun) = S(t) - tau dS/dt to first
//! order, with S the geometric geocentric Sun and tau = |S| / c (499 s). The
//! Earth's heliocentric velocity -dS/dt also drives the stars' aberration.

use glam::DVec3;

use crate::de440_series as s;
use crate::series::{Coordinate, geocentric};
use crate::time::Tt;

/// Speed of light (m/s).
pub(crate) const C_M_S: f64 = 299_792_458.0;
const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;

static LON: Coordinate = Coordinate {
    poly: &s::SUN_LON_POLY,
    scale: ARCSEC,
    t0: &s::SUN_LON_T0,
    t1: &s::SUN_LON_T1,
    t2: &s::SUN_LON_T2,
    rate_terms: s::SUN_LON_RATE_TERMS,
};
static LAT: Coordinate = Coordinate {
    poly: &s::SUN_LAT_POLY,
    scale: ARCSEC,
    t0: &s::SUN_LAT_T0,
    t1: &s::SUN_LAT_T1,
    t2: &s::SUN_LAT_T2,
    rate_terms: s::SUN_LAT_RATE_TERMS,
};
static DIST: Coordinate = Coordinate {
    poly: &s::SUN_DIST_POLY,
    scale: 1.0,
    t0: &s::SUN_DIST_T0,
    t1: &s::SUN_DIST_T1,
    t2: &s::SUN_DIST_T2,
    rate_terms: s::SUN_DIST_RATE_TERMS,
};

/// Geometric geocentric position of the Sun at TT `t` (metres, ICRS axes) and
/// its rate of change (m/s), which is minus the Earth's heliocentric velocity.
/// TDB is taken equal to TT (under 2 ms).
pub fn sun_geocentric_geometric(t: Tt) -> (DVec3, DVec3) {
    geocentric(&LON, &LAT, &DIST, t)
}

/// Apparent geocentric position of the Sun (metres, ICRS axes, light time and
/// annual aberration applied), from [`sun_geocentric_geometric`]'s output.
pub fn sun_apparent_from_geometric(x: DVec3, v: DVec3) -> DVec3 {
    x - v * (x.length() / C_M_S)
}

/// Factor on the Sun's light for the scattered sky below -6 deg (time-slider-0006, ADR 0108).
/// The real-time sky closes multiple scattering with a local isotropic series, which is right to
/// 5% at the zenith down to -6 deg and then falls behind once the direct beam only reaches thin
/// air: 2.3x too dark at -8 deg, 4x at -12. The knots are the zenith V brightness measured at
/// Paranal (Patat et al. 2006, A&A 455, 385, eq. 1 and table 1, less a dark sky of 2.2e-4 cd/m^2)
/// over the model's (`stw-atmosphere` example `twilight_table`). With it the horizontal
/// illuminance is within 1.4x of the USNO curve (Janiczek and DeYoung 1987) down to -12 deg.
/// Past -14 deg (no measurement above the night sky) the factor stops growing.
pub fn twilight_gain(elevation_deg: f64) -> f64 {
    const KNOTS: [(f64, f64); 8] = [(-14.0, 6.4), (-12.0, 4.0), (-11.0, 3.35), (-10.0, 2.9), (-9.0, 2.6), (-8.0, 2.1), (-7.0, 1.35), (-6.0, 1.0)];
    if elevation_deg >= -6.0 {
        return 1.0;
    }
    let i = KNOTS.iter().rposition(|k| k.0 <= elevation_deg);
    let Some(i) = i else { return KNOTS[0].1 };
    let (a, b) = (KNOTS[i], KNOTS[(i + 1).min(KNOTS.len() - 1)]);
    let t = if b.0 > a.0 { (elevation_deg - a.0) / (b.0 - a.0) } else { 0.0 };
    (a.1.ln() * (1.0 - t) + b.1.ln() * t).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_de440_sample() {
        // DE440 (jplephem: 0->10 minus 0->3 minus 3->399) at JD 2461000.5 TDB,
        // km, ICRS. 0.05 arcsec at 1 au is 36 km.
        let want = DVec3::new(
            -77_083_767.258_622,
            -115_707_540.678_237,
            -50_157_175.173_159,
        ) * 1e3;
        let (x, _) = sun_geocentric_geometric(Tt::from_jd_tt(2_461_000.5));
        assert!((x - want).length() < 40e3, "{x} vs {want}");
    }

    #[test]
    fn rate_matches_finite_difference() {
        let t = Tt::from_jd_tt(2_461_000.5);
        let (_, v) = sun_geocentric_geometric(t);
        // Central difference over 864 s.
        let h_us = 864_000_000i64;
        let (a, _) = sun_geocentric_geometric(Tt(t.0 - h_us / 2));
        let (b, _) = sun_geocentric_geometric(Tt(t.0 + h_us / 2));
        let fd = (b - a) / 864.0;
        assert!((fd - v).length() < 2e-3 * v.length(), "{fd} vs {v}");
    }

    #[test]
    fn twilight_gain_is_continuous_and_grows_downwards() {
        assert_eq!(twilight_gain(10.0), 1.0);
        assert_eq!(twilight_gain(-30.0), 6.4);
        let mut last = 1.0;
        for i in 0..=1000 {
            let g = twilight_gain(-6.0 - 0.01 * i as f64);
            assert!(g >= last && g / last < 1.02, "{i}: {last} -> {g}");
            last = g;
        }
    }
}
