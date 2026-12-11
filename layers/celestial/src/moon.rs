//! Geocentric position of the Moon.
//!
//! Method: ELP/MPP02 (Chapront and Francou 2003, A&A 404, 735) with the
//! constants fitted to lunar laser ranging, truncated by amplitude
//! (`tools/gen_elpmpp02.py`, table in `elpmpp02_moon.rs`). The series give the
//! longitude V (mean ecliptic of date, from the departure point), latitude U
//! and distance r; Laskar's P, Q rotate them to the mean ecliptic and equinox
//! of J2000, and the IAU 2006 obliquity at J2000 to equatorial axes, which are
//! ICRS to 0.03 arcsec (the frame tie fitted to DE440 in
//! `tools/moon_paths_check.py` is 0.016 arcsec at most, so it is not applied).
//!
//! The full series matches JPL Horizons (DE441) to 0.105 arcsec over
//! 1950-2050; see the layer README for the truncation error.

use glam::DVec3;

use crate::elpmpp02_moon as elp;
use crate::fastmath;
use crate::time::Tt;

const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;
/// Speed of light (m/s).
const C_M_S: f64 = 299_792_458.0;
const SECONDS_PER_CENTURY: f64 = 36_525.0 * 86_400.0;
/// ELP/MPP02 distance scale: the series are in the theory's own unit, rescaled
/// to the DE405 semi-major axis (as in the authors' ELPMPP02.for).
const DIST_SCALE: f64 = 384_747.961_370_172_5 / 384_747.980_674_318;
/// Mean longitude of the Moon W1 (rad, rad per century^k), LLR constants.
const W1: [f64; 5] = [
    3.810_343_920_321_909,
    8_399.684_730_207_433,
    -3.319_199_297_527_46e-5,
    3.201_709_550_047_375e-8,
    -1.536_374_555_436_12e-10,
];
/// Laskar (1986) P and Q polynomials (coefficients of T^1..T^5).
const P: [f64; 5] = [
    1.018_039_1e-5,
    4.702_043_9e-7,
    -5.417_367e-10,
    -2.507_948e-12,
    4.634_86e-15,
];
const Q: [f64; 5] = [
    -1.134_690_02e-4,
    1.237_267_4e-7,
    1.265_417e-9,
    -1.371_808e-12,
    -3.203_34e-15,
];
/// IAU 2006 mean obliquity at J2000 (arcsec).
const EPS0_ARCSEC: f64 = 84_381.406;

/// Sum of A sin(f0 + f1 T + ... + f4 T^4) over a table. Four partial sums,
/// so the compiler can evaluate several terms at once (IEEE addition is not
/// reassociated on its own).
#[inline]
fn series(terms: &[elp::Term], t: f64) -> f64 {
    let (t2, t3, t4) = (t * t, t * t * t, t * t * t * t);
    let term =
        |c: &elp::Term| c[0] * fastmath::sin(c[1] + c[2] * t + c[3] * t2 + c[4] * t3 + c[5] * t4);
    let mut acc = [0.0; 4];
    let chunks = terms.chunks_exact(4);
    let rest: f64 = chunks.remainder().iter().map(term).sum();
    for c in chunks {
        for k in 0..4 {
            acc[k] += term(&c[k]);
        }
    }
    (acc[0] + acc[1]) + (acc[2] + acc[3]) + rest
}

/// Time derivative (per century) of the first `n` terms of a table: the
/// largest ones, enough for the light-time correction (about 0.7 arcsec, so a
/// 1% velocity error is 0.007 arcsec).
fn series_rate(terms: &[elp::Term], n: usize, t: f64) -> f64 {
    terms[..n]
        .iter()
        .map(|c| {
            let y = c[1] + c[2] * t + c[3] * t * t;
            c[0] * (c[2] + 2.0 * c[3] * t) * fastmath::cos(y)
        })
        .sum()
}

fn poly(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, k| acc * t + k)
}

/// Geometric geocentric position of the Moon at TT `t` (metres), ICRS axes,
/// with its velocity (m/s). TDB is taken equal to TT (under 2 ms).
pub fn moon_geocentric_geometric(t: Tt) -> (DVec3, DVec3) {
    let tc = t.centuries();
    let v = (series(&elp::LON_T0, tc)
        + tc * series(&elp::LON_T1, tc)
        + tc * tc * series(&elp::LON_T2, tc)
        + tc * tc * tc * series(&elp::LON_T3, tc))
        * ARCSEC
        + poly(&W1, tc);
    let u = (series(&elp::LAT_T0, tc)
        + tc * series(&elp::LAT_T1, tc)
        + tc * tc * series(&elp::LAT_T2, tc))
        * ARCSEC;
    let r = (series(&elp::DIST_T0, tc)
        + tc * series(&elp::DIST_T1, tc)
        + tc * tc * series(&elp::DIST_T2, tc)
        + tc * tc * tc * series(&elp::DIST_T3, tc))
        * DIST_SCALE
        * 1e3;
    // Rates per second.
    let w1_rate = W1[1] + 2.0 * W1[2] * tc;
    let dv = (series_rate(&elp::LON_T0, elp::LON_T0_RATE_TERMS, tc) * ARCSEC + w1_rate)
        / SECONDS_PER_CENTURY;
    let du = series_rate(&elp::LAT_T0, elp::LAT_T0_RATE_TERMS, tc) * ARCSEC / SECONDS_PER_CENTURY;
    let dr = series_rate(&elp::DIST_T0, elp::DIST_T0_RATE_TERMS, tc) * DIST_SCALE * 1e3
        / SECONDS_PER_CENTURY;

    let (sv, cv) = v.sin_cos();
    let (su, cu) = u.sin_cos();
    let x = DVec3::new(r * cu * cv, r * cu * sv, r * su);
    let xdot = DVec3::new(
        dr * cu * cv - r * su * du * cv - r * cu * sv * dv,
        dr * cu * sv - r * su * du * sv + r * cu * cv * dv,
        dr * su + r * cu * du,
    );
    let to_icrs = ecliptic_of_date_to_icrs(tc);
    (to_icrs(x), to_icrs(xdot))
}

/// Laskar's P, Q rotation from the mean ecliptic of date (ELP's V origin) to
/// the J2000 ecliptic, followed by the J2000 obliquity rotation to equatorial
/// (ICRS) axes. The rotation's own rate (under 0.5 arcsec per year) is
/// negligible for velocities used over 1.3 s.
fn ecliptic_of_date_to_icrs(tc: f64) -> impl Fn(DVec3) -> DVec3 {
    let pw = poly(&P, tc) * tc;
    let qw = poly(&Q, tc) * tc;
    let ra = 2.0 * (1.0 - pw * pw - qw * qw).sqrt();
    let (pw2, qw2, pwqw) = (1.0 - 2.0 * pw * pw, 1.0 - 2.0 * qw * qw, 2.0 * pw * qw);
    let (se, ce) = (EPS0_ARCSEC * ARCSEC).sin_cos();
    move |x: DVec3| {
        let e = DVec3::new(
            pw2 * x.x + pwqw * x.y + pw * ra * x.z,
            pwqw * x.x + qw2 * x.y - qw * ra * x.z,
            -pw * ra * x.x + qw * ra * x.y + (pw2 + qw2 - 1.0) * x.z,
        );
        DVec3::new(e.x, ce * e.y - se * e.z, se * e.y + ce * e.z)
    }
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
}
