//! Earth orientation: nutation, obliquity, sidereal time, and the rotation
//! from the true equator and equinox of date to the Earth-fixed frame.
//!
//! - Nutation: IAU 1980 series, 63 terms (terms under 0.0003 arcsec dropped),
//!   Meeus 1998 table 22.A. Differs from IAU 2000A by tens of milliarcseconds.
//! - Mean obliquity: IAU 2006 (IERS Conventions 2010, eq. 5.40).
//! - GMST: IAU 2006, from the Earth rotation angle (IERS Conventions 2010,
//!   eqs. 5.15 and 5.32). GAST adds the equation of the equinoxes
//!   (delta psi cos epsilon; complementary terms under 0.003 arcsec dropped).
//! - Polar motion is ignored (under 0.5 arcsec): ECEF here is the true-of-date
//!   frame rotated by GAST about the pole.

use glam::DVec3;

use crate::time::{EarthOrientation, Tt};

pub(crate) const ARCSEC: f64 = std::f64::consts::PI / (180.0 * 3600.0);
const DEG: f64 = std::f64::consts::PI / 180.0;

/// Nutation in longitude and obliquity (radians), IAU 1980.
pub fn nutation(t: Tt) -> (f64, f64) {
    let t = t.centuries();
    let poly = |c: [f64; 4]| (c[0] + t * (c[1] + t * (c[2] + t * c[3]))) * DEG;
    let d = poly([297.85036, 445_267.111_48, -0.001_914_2, 1.0 / 189_474.0]);
    let m = poly([357.52772, 35_999.050_34, -0.000_160_3, -1.0 / 300_000.0]);
    let mp = poly([134.96298, 477_198.867_398, 0.008_697_2, 1.0 / 56_250.0]);
    let f = poly([93.27191, 483_202.017_538, -0.003_682_5, 1.0 / 327_270.0]);
    let om = poly([125.04452, -1_934.136_261, 0.002_070_8, 1.0 / 450_000.0]);
    let (mut dpsi, mut deps) = (0.0, 0.0);
    // Smallest terms first for accuracy.
    for r in NUTATION_1980.iter().rev() {
        let arg =
            r.0 as f64 * d + r.1 as f64 * m + r.2 as f64 * mp + r.3 as f64 * f + r.4 as f64 * om;
        let (s, c) = arg.sin_cos();
        dpsi += s * (r.5 + r.6 * t);
        deps += c * (r.7 + r.8 * t);
    }
    (dpsi * 1e-4 * ARCSEC, deps * 1e-4 * ARCSEC)
}

/// Mean obliquity of the ecliptic (radians), IAU 2006.
pub fn mean_obliquity(t: Tt) -> f64 {
    let t = t.centuries();
    let c = [
        84_381.406,
        -46.836_769,
        -0.000_183_1,
        0.002_003_40,
        -0.000_000_576,
        -0.000_000_043_4,
    ];
    let mut e = 0.0;
    for k in c.iter().rev() {
        e = e * t + k;
    }
    e * ARCSEC
}

/// Greenwich apparent sidereal time (radians, 0..2 pi).
pub fn gast(t: Tt, eo: EarthOrientation, dpsi: f64, eps_true: f64) -> f64 {
    let du = t.ut1_days(eo);
    // Earth rotation angle; split the day count so the fractional part stays exact.
    let frac = du.rem_euclid(1.0);
    let era = std::f64::consts::TAU * (frac + 0.779_057_273_264_0 + 0.002_737_811_911_354_48 * du);
    let tc = t.centuries();
    let poly = 0.014_506
        + tc * (4_612.156_534
            + tc * (1.391_581_7
                + tc * (-0.000_000_44 + tc * (-0.000_029_956 + tc * -0.000_000_036_8))));
    (era + poly * ARCSEC + dpsi * eps_true.cos()).rem_euclid(std::f64::consts::TAU)
}

/// Unit vector from right ascension and declination (radians).
pub fn radec_to_unit(ra: f64, dec: f64) -> DVec3 {
    let (sd, cd) = dec.sin_cos();
    let (sa, ca) = ra.sin_cos();
    DVec3::new(cd * ca, cd * sa, sd)
}

/// True-of-date equatorial vector to Earth-fixed (rotation by GAST about z).
pub fn tod_to_ecef(v: DVec3, gast: f64) -> DVec3 {
    let (s, c) = gast.sin_cos();
    DVec3::new(c * v.x + s * v.y, -s * v.x + c * v.y, v.z)
}

/// IAU 1980 nutation (Meeus 1998, table 22.A): multipliers of D, M, M', F,
/// Omega; then psi sine coefficients (constant, per century) and epsilon
/// cosine coefficients, in units of 0.0001 arcsec.
type NutationTerm = (i8, i8, i8, i8, i8, f64, f64, f64, f64);

#[rustfmt::skip]
const NUTATION_1980: [NutationTerm; 63] = [
    (0, 0, 0, 0, 1, -171_996.0, -174.2, 92_025.0, 8.9),
    (-2, 0, 0, 2, 2, -13_187.0, -1.6, 5_736.0, -3.1),
    (0, 0, 0, 2, 2, -2_274.0, -0.2, 977.0, -0.5),
    (0, 0, 0, 0, 2, 2_062.0, 0.2, -895.0, 0.5),
    (0, 1, 0, 0, 0, 1_426.0, -3.4, 54.0, -0.1),
    (0, 0, 1, 0, 0, 712.0, 0.1, -7.0, 0.0),
    (-2, 1, 0, 2, 2, -517.0, 1.2, 224.0, -0.6),
    (0, 0, 0, 2, 1, -386.0, -0.4, 200.0, 0.0),
    (0, 0, 1, 2, 2, -301.0, 0.0, 129.0, -0.1),
    (-2, -1, 0, 2, 2, 217.0, -0.5, -95.0, 0.3),
    (-2, 0, 1, 0, 0, -158.0, 0.0, 0.0, 0.0),
    (-2, 0, 0, 2, 1, 129.0, 0.1, -70.0, 0.0),
    (0, 0, -1, 2, 2, 123.0, 0.0, -53.0, 0.0),
    (2, 0, 0, 0, 0, 63.0, 0.0, 0.0, 0.0),
    (0, 0, 1, 0, 1, 63.0, 0.1, -33.0, 0.0),
    (2, 0, -1, 2, 2, -59.0, 0.0, 26.0, 0.0),
    (0, 0, -1, 0, 1, -58.0, -0.1, 32.0, 0.0),
    (0, 0, 1, 2, 1, -51.0, 0.0, 27.0, 0.0),
    (-2, 0, 2, 0, 0, 48.0, 0.0, 0.0, 0.0),
    (0, 0, -2, 2, 1, 46.0, 0.0, -24.0, 0.0),
    (2, 0, 0, 2, 2, -38.0, 0.0, 16.0, 0.0),
    (0, 0, 2, 2, 2, -31.0, 0.0, 13.0, 0.0),
    (0, 0, 2, 0, 0, 29.0, 0.0, 0.0, 0.0),
    (-2, 0, 1, 2, 2, 29.0, 0.0, -12.0, 0.0),
    (0, 0, 0, 2, 0, 26.0, 0.0, 0.0, 0.0),
    (-2, 0, 0, 2, 0, -22.0, 0.0, 0.0, 0.0),
    (0, 0, -1, 2, 1, 21.0, 0.0, -10.0, 0.0),
    (0, 2, 0, 0, 0, 17.0, -0.1, 0.0, 0.0),
    (2, 0, -1, 0, 1, 16.0, 0.0, -8.0, 0.0),
    (-2, 2, 0, 2, 2, -16.0, 0.1, 7.0, 0.0),
    (0, 1, 0, 0, 1, -15.0, 0.0, 9.0, 0.0),
    (-2, 0, 1, 0, 1, -13.0, 0.0, 7.0, 0.0),
    (0, -1, 0, 0, 1, -12.0, 0.0, 6.0, 0.0),
    (0, 0, 2, -2, 0, 11.0, 0.0, 0.0, 0.0),
    (2, 0, -1, 2, 1, -10.0, 0.0, 5.0, 0.0),
    (2, 0, 1, 2, 2, -8.0, 0.0, 3.0, 0.0),
    (0, 1, 0, 2, 2, 7.0, 0.0, -3.0, 0.0),
    (-2, 1, 1, 0, 0, -7.0, 0.0, 0.0, 0.0),
    (0, -1, 0, 2, 2, -7.0, 0.0, 3.0, 0.0),
    (2, 0, 0, 2, 1, -7.0, 0.0, 3.0, 0.0),
    (2, 0, 1, 0, 0, 6.0, 0.0, 0.0, 0.0),
    (-2, 0, 2, 2, 2, 6.0, 0.0, -3.0, 0.0),
    (-2, 0, 1, 2, 1, 6.0, 0.0, -3.0, 0.0),
    (2, 0, -2, 0, 1, -6.0, 0.0, 3.0, 0.0),
    (2, 0, 0, 0, 1, -6.0, 0.0, 3.0, 0.0),
    (0, -1, 1, 0, 0, 5.0, 0.0, 0.0, 0.0),
    (-2, -1, 0, 2, 1, -5.0, 0.0, 3.0, 0.0),
    (-2, 0, 0, 0, 1, -5.0, 0.0, 3.0, 0.0),
    (0, 0, 2, 2, 1, -5.0, 0.0, 3.0, 0.0),
    (-2, 0, 2, 0, 1, 4.0, 0.0, 0.0, 0.0),
    (-2, 1, 0, 2, 1, 4.0, 0.0, 0.0, 0.0),
    (0, 0, 1, -2, 0, 4.0, 0.0, 0.0, 0.0),
    (-1, 0, 1, 0, 0, -4.0, 0.0, 0.0, 0.0),
    (-2, 1, 0, 0, 0, -4.0, 0.0, 0.0, 0.0),
    (1, 0, 0, 0, 0, -4.0, 0.0, 0.0, 0.0),
    (0, 0, 1, 2, 0, 3.0, 0.0, 0.0, 0.0),
    (0, 0, -2, 2, 2, -3.0, 0.0, 0.0, 0.0),
    (-1, -1, 1, 0, 0, -3.0, 0.0, 0.0, 0.0),
    (0, 1, 1, 0, 0, -3.0, 0.0, 0.0, 0.0),
    (0, -1, 1, 2, 2, -3.0, 0.0, 0.0, 0.0),
    (2, -1, -1, 2, 2, -3.0, 0.0, 0.0, 0.0),
    (0, 0, 3, 2, 2, -3.0, 0.0, 0.0, 0.0),
    (2, -1, 0, 2, 2, -3.0, 0.0, 0.0, 0.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeus_example_22a_nutation() {
        // Meeus 1998 example 22.a: 1987 April 10, 0h TD (JDE 2446895.5):
        // delta psi = -3.788", delta epsilon = +9.443".
        let (dpsi, deps) = nutation(Tt::from_jd_tt(2_446_895.5));
        assert!((dpsi / ARCSEC + 3.788).abs() < 0.002, "{}", dpsi / ARCSEC);
        assert!((deps / ARCSEC - 9.443).abs() < 0.002, "{}", deps / ARCSEC);
    }

    #[test]
    fn mean_obliquity_j2000() {
        assert!((mean_obliquity(Tt(0)) / ARCSEC - 84_381.406).abs() < 1e-9);
    }

    #[test]
    fn mean_obliquity_matches_erfa_over_the_ephemeris_span() {
        // ERFA obl06 (IAU 2006), arcsec, at J2000.0 + (year - 2000) x 365.25 days.
        for (year, want) in [(1550.0, 84_591.985_037), (1800.0, 84_475.062_771), (2200.0, 84_287.747_746), (2650.0, 84_077.507_917)] {
            let t = Tt::from_jd_tt(crate::time::JD_J2000 + (year - 2000.0) * 365.25);
            let got = mean_obliquity(t) / ARCSEC;
            assert!((got - want).abs() < 1e-3, "{year}: {got} vs {want}");
        }
    }
}
