//! Apparent geocentric position of the Sun.
//!
//! Method: Meeus 1998, ch. 25 "higher accuracy": heliocentric Earth from
//! VSOP87D (truncated, see `tools/gen_vsop87.py`: truncation error under
//! 0.05 arcsec over 1000 to 3000 CE), reversed to geocentric, corrected to the
//! FK5 frame, plus nutation in longitude and annual aberration
//! (-20.4898 arcsec / R, which also accounts for light time).

use crate::earth::ARCSEC;
use crate::time::Tt;
use crate::vsop87_earth::{EARTH_B, EARTH_L, EARTH_R};

fn series(terms: &[&[(f64, f64, f64)]], tau: f64) -> f64 {
    let mut total = 0.0;
    let mut power = 1.0;
    for group in terms {
        let s: f64 = group.iter().map(|(a, b, c)| a * (b + c * tau).cos()).sum();
        total += s * power;
        power *= tau;
    }
    total
}

/// Heliocentric ecliptic longitude, latitude (radians, dynamical ecliptic and
/// equinox of date) and distance (au) of the Earth, VSOP87D truncated.
pub fn earth_heliocentric(t: Tt) -> (f64, f64, f64) {
    let tau = t.centuries() / 10.0; // TDB taken equal to TT (under 2 ms apart)
    (
        series(&EARTH_L, tau),
        series(&EARTH_B, tau),
        series(&EARTH_R, tau),
    )
}

/// Apparent geocentric ecliptic longitude and latitude of the Sun (radians,
/// FK5, true equinox of date) and its distance (au), given the nutation in
/// longitude `dpsi` (radians).
pub fn sun_apparent_ecliptic(t: Tt, dpsi: f64) -> (f64, f64, f64) {
    let (l, b, r) = earth_heliocentric(t);
    let tc = t.centuries();
    let theta = l + std::f64::consts::PI;
    let beta = -b;
    // FK5 correction (Meeus eq. 32.3).
    let lp = theta - (1.397 * tc + 0.000_31 * tc * tc).to_radians();
    let theta = theta - 0.090_33 * ARCSEC;
    let beta = beta + 0.039_16 * ARCSEC * (lp.cos() - lp.sin());
    let lon = theta + dpsi - 20.4898 * ARCSEC / r;
    (lon.rem_euclid(std::f64::consts::TAU), beta, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_vs_full_vsop87() {
        // Date of Meeus 1998 example 25.b (1992 October 13.0 TD). Reference is
        // the full VSOP87D series (2,425 terms) evaluated by tools/gen_vsop87.py:
        // L = -43.634849268 rad, B = -3.6067e-6 rad, R = 0.997608520 au.
        // (Meeus' own values differ by 0.3 arcsec: his example uses his
        // abridged appendix series.)
        let (l, b, r) = earth_heliocentric(Tt::from_jd_tt(2_448_908.5));
        assert!((l + 43.634_849_268).abs() < 1e-7, "{l}");
        assert!((b + 3.606_652e-6).abs() < 1e-7, "{b}");
        assert!((r - 0.997_608_520).abs() < 3e-7, "{r}");
    }
}
