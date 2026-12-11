//! Apparent geocentric position of the Sun.
//!
//! Method: Meeus 1998, ch. 25 "higher accuracy": heliocentric Earth from
//! VSOP87D (truncated, see `tools/gen_vsop87.py`: truncation error under
//! 0.05 arcsec over 1000 to 3000 CE), reversed to geocentric, corrected to the
//! FK5 frame, plus nutation in longitude and annual aberration
//! (-20.4898 arcsec / R, which also accounts for light time).

use crate::earth::ARCSEC;
use crate::fastmath;
use crate::time::Tt;
use crate::vsop87_earth::{EARTH_B, EARTH_L, EARTH_R};

/// Sum of A cos(B + C tau) and its derivative over one group. Four partial
/// sums, so the compiler can evaluate several terms at once.
fn group_sum(group: &[(f64, f64, f64)], tau: f64) -> (f64, f64) {
    let term = |&(a, b, c): &(f64, f64, f64)| {
        let (sn, cs) = fastmath::sin_cos(b + c * tau);
        (a * cs, -a * c * sn)
    };
    let (mut s, mut ds) = ([0.0; 4], [0.0; 4]);
    let chunks = group.chunks_exact(4);
    let (mut rs, mut rds) = (0.0, 0.0);
    for x in chunks.remainder() {
        let (v, d) = term(x);
        rs += v;
        rds += d;
    }
    for c in chunks {
        for k in 0..4 {
            let (v, d) = term(&c[k]);
            s[k] += v;
            ds[k] += d;
        }
    }
    (
        (s[0] + s[1]) + (s[2] + s[3]) + rs,
        (ds[0] + ds[1]) + (ds[2] + ds[3]) + rds,
    )
}

/// Value and derivative (per millennium) of sum_alpha tau^alpha sum A cos(B + C tau).
fn series(terms: &[&[(f64, f64, f64)]], tau: f64) -> (f64, f64) {
    let (mut total, mut rate) = (0.0, 0.0);
    let (mut power, mut dpower) = (1.0, 0.0); // tau^alpha, alpha tau^(alpha-1)
    for (alpha, group) in terms.iter().enumerate() {
        let (s, ds) = group_sum(group, tau);
        total += s * power;
        rate += s * dpower + ds * power;
        dpower = (alpha + 1) as f64 * power;
        power *= tau;
    }
    (total, rate)
}

/// Heliocentric ecliptic longitude, latitude (radians, dynamical ecliptic and
/// equinox of date) and distance (au) of the Earth, VSOP87D truncated.
pub fn earth_heliocentric(t: Tt) -> (f64, f64, f64) {
    earth_heliocentric_with_rates(t).0
}

/// [`earth_heliocentric`] and its time derivatives (rad/day, rad/day, au/day),
/// from one pass over the series.
pub fn earth_heliocentric_with_rates(t: Tt) -> ((f64, f64, f64), (f64, f64, f64)) {
    let tau = t.centuries() / 10.0; // TDB taken equal to TT (under 2 ms apart)
    let (l, dl) = series(&EARTH_L, tau);
    let (b, db) = series(&EARTH_B, tau);
    let (r, dr) = series(&EARTH_R, tau);
    const DAYS_PER_MILLENNIUM: f64 = 365_250.0;
    (
        (l, b, r),
        (
            dl / DAYS_PER_MILLENNIUM,
            db / DAYS_PER_MILLENNIUM,
            dr / DAYS_PER_MILLENNIUM,
        ),
    )
}

/// Apparent geocentric ecliptic longitude and latitude of the Sun (radians,
/// FK5, true equinox of date) and its distance (au), given the nutation in
/// longitude `dpsi` (radians).
pub fn sun_apparent_ecliptic(t: Tt, dpsi: f64) -> (f64, f64, f64) {
    sun_apparent_from_earth(t, earth_heliocentric(t), dpsi)
}

/// [`sun_apparent_ecliptic`] from an already evaluated heliocentric Earth
/// position `(l, b, r)` at `t`.
pub fn sun_apparent_from_earth(t: Tt, (l, b, r): (f64, f64, f64), dpsi: f64) -> (f64, f64, f64) {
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

    #[test]
    fn rates_match_finite_difference() {
        let t = Tt::from_jd_tt(2_461_000.5);
        let (_, (dl, db, dr)) = earth_heliocentric_with_rates(t);
        // Central difference over 0.01 day (864 s).
        let (h, h_us) = (0.01, 864_000_000i64);
        let (l0, b0, r0) = earth_heliocentric(Tt(t.0 - h_us / 2));
        let (l1, b1, r1) = earth_heliocentric(Tt(t.0 + h_us / 2));
        let close = |fd: f64, d: f64| (fd / h - d).abs() <= 1e-6 * d.abs() + 1e-12;
        assert!(close(l1 - l0, dl), "{} {dl}", (l1 - l0) / h);
        assert!(close(b1 - b0, db), "{} {db}", (b1 - b0) / h);
        assert!(close(r1 - r0, dr), "{} {dr}", (r1 - r0) / h);
    }
}
