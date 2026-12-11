//! Branch-free sine and cosine for the ephemeris series.
//!
//! The series evaluate thousands of `A sin(phase)` terms per call; libm's
//! `sin` is an out-of-line call that blocks vectorisation. These use only adds
//! and multiplies, so they are deterministic IEEE arithmetic and loops over
//! terms vectorise. Absolute error under 2e-13 for |x| < 1e6 (tested against
//! libm below), far below what the series need (1e-9 relative on the largest
//! term is 0.00002 arcsec).

/// Reduce `x` modulo pi: returns (r, s) with x = k pi + r, |r| <= pi/2 and
/// s = (-1)^k, so sin x = s sin r and cos x = s cos r. Cody-Waite three-part
/// pi, exact for |k| < 2^20.
#[inline(always)]
fn reduce(x: f64) -> (f64, f64) {
    // Round to nearest without SSE4.1: adding and subtracting 1.5 * 2^52.
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    const PI_A: f64 = 3.141_592_653_468_251_2; // 33 significant bits
    const PI_B: f64 = 1.215_420_101_260_793_2e-10; // 33 significant bits
    const PI_C: f64 = 4.044_532_497_591_901e-21;
    let k = (x * std::f64::consts::FRAC_1_PI + MAGIC) - MAGIC;
    let r = ((x - k * PI_A) - k * PI_B) - k * PI_C;
    // half = k/2 rounded to even, so k - 2 half is 0 or +-1.
    let half = (k * 0.5 + MAGIC) - MAGIC;
    let s = 1.0 - 2.0 * (k - 2.0 * half).abs();
    (r, s)
}

/// sin r for |r| <= pi/2: Taylor series to r^17 (truncation error 4e-14).
#[inline(always)]
fn sin_poly(r: f64) -> f64 {
    let r2 = r * r;
    let mut p = 1.0 - r2 * (1.0 / 272.0);
    for d in [210.0, 156.0, 110.0, 72.0, 42.0, 20.0, 6.0] {
        p = 1.0 - r2 * (1.0 / d) * p;
    }
    r * p
}

/// cos r for |r| <= pi/2: Taylor series to r^18 (truncation error 3e-15).
#[inline(always)]
fn cos_poly(r: f64) -> f64 {
    let r2 = r * r;
    let mut p = 1.0 - r2 * (1.0 / 306.0);
    for d in [240.0, 182.0, 132.0, 90.0, 56.0, 30.0, 12.0, 2.0] {
        p = 1.0 - r2 * (1.0 / d) * p;
    }
    p
}

#[inline(always)]
pub(crate) fn sin(x: f64) -> f64 {
    let (r, s) = reduce(x);
    s * sin_poly(r)
}

#[inline(always)]
pub(crate) fn cos(x: f64) -> f64 {
    let (r, s) = reduce(x);
    s * cos_poly(r)
}

#[inline(always)]
pub(crate) fn sin_cos(x: f64) -> (f64, f64) {
    let (r, s) = reduce(x);
    (s * sin_poly(r), s * cos_poly(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_libm() {
        let (mut ws, mut wc) = (0.0f64, 0.0f64);
        let mut x = -1.0e6;
        while x < 1.0e6 {
            let (s, c) = sin_cos(x);
            ws = ws.max((s - x.sin()).abs()).max((sin(x) - s).abs());
            wc = wc.max((c - x.cos()).abs()).max((cos(x) - c).abs());
            x += 0.987_654_321;
        }
        for x in [
            0.0,
            1e-9,
            -1e-9,
            1.0,
            std::f64::consts::FRAC_PI_2,
            3.0,
            1e3,
            -1e5,
        ] {
            ws = ws.max((sin(x) - x.sin()).abs());
            wc = wc.max((cos(x) - x.cos()).abs());
        }
        assert!(ws < 2e-13 && wc < 2e-13, "sin {ws:e} cos {wc:e}");
    }
}
