//! Evaluation of the Sun and Moon series fitted to JPL DE440 (celestial-0009,
//! `tools/fit_de440.py`, tables in `de440_series.rs`).
//!
//! Each body has three coordinates in a fixed J2000 ecliptic frame (ICRS
//! rotated by the IAU 2006 J2000 obliquity about x): longitude and latitude
//! (rad) and distance (km). A coordinate is a polynomial in T plus Poisson
//! series, T in Julian centuries TDB from J2000 (TT is used for TDB: under
//! 2 ms apart).

use glam::DVec3;

use crate::de440_series::Term;
use crate::fastmath;
use crate::time::Tt;

const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;
const SECONDS_PER_CENTURY: f64 = 36_525.0 * 86_400.0;
/// IAU 2006 mean obliquity at J2000 (rad): defines the fit frame.
const EPS0: f64 = 84_381.406 * ARCSEC;

/// One coordinate: `poly(T) + scale (S0 + T S1 + T^2 S2)`, with S_k sums of
/// A sin(p0 + p1 T + p2 T^2 + p3 T^3). `rate_terms` leading S0 terms (largest
/// first) give the time derivative used for light time and aberration.
pub(crate) struct Coordinate {
    pub poly: &'static [f64],
    pub scale: f64,
    pub t0: &'static [Term],
    pub t1: &'static [Term],
    pub t2: &'static [Term],
    pub rate_terms: usize,
}

/// Sum of the terms of one table. Four partial sums, so the compiler can
/// evaluate several terms at once (IEEE addition is not reassociated on its own).
#[inline]
fn sum(terms: &[Term], t: f64, t2: f64, t3: f64) -> f64 {
    let term = |c: &Term| c[0] * fastmath::sin(c[1] + c[2] * t + c[3] * t2 + c[4] * t3);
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

fn poly(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, k| acc * t + k)
}

impl Coordinate {
    /// Value at T (Julian centuries).
    pub fn value(&self, t: f64) -> f64 {
        let (t2, t3) = (t * t, t * t * t);
        let s =
            sum(self.t0, t, t2, t3) + t * (sum(self.t1, t, t2, t3) + t * sum(self.t2, t, t2, t3));
        poly(self.poly, t) + self.scale * s
    }

    /// Time derivative per century: the polynomial and the leading S0 terms.
    pub fn rate(&self, t: f64) -> f64 {
        let dp = self
            .poly
            .iter()
            .enumerate()
            .skip(1)
            .rev()
            .fold(0.0, |acc, (k, c)| acc * t + k as f64 * c);
        let s: f64 = self.t0[..self.rate_terms]
            .iter()
            .map(|c| {
                let w = c[2] + 2.0 * c[3] * t + 3.0 * c[4] * t * t;
                c[0] * w * fastmath::cos(c[1] + c[2] * t + c[3] * t * t + c[4] * t * t * t)
            })
            .sum();
        dp + self.scale * s
    }
}

/// Geometric geocentric position (m) and velocity (m/s), ICRS axes, from the
/// three coordinates of one body.
pub(crate) fn geocentric(
    lon: &Coordinate,
    lat: &Coordinate,
    dist: &Coordinate,
    t: Tt,
) -> (DVec3, DVec3) {
    let tc = t.centuries();
    let (v, u, r) = (lon.value(tc), lat.value(tc), dist.value(tc) * 1e3);
    let dv = lon.rate(tc) / SECONDS_PER_CENTURY;
    let du = lat.rate(tc) / SECONDS_PER_CENTURY;
    let dr = dist.rate(tc) * 1e3 / SECONDS_PER_CENTURY;
    let (sv, cv) = v.sin_cos();
    let (su, cu) = u.sin_cos();
    let x = DVec3::new(r * cu * cv, r * cu * sv, r * su);
    let xdot = DVec3::new(
        dr * cu * cv - r * su * du * cv - r * cu * sv * dv,
        dr * cu * sv - r * su * du * sv + r * cu * cv * dv,
        dr * su + r * cu * du,
    );
    (ecliptic_j2000_to_icrs(x), ecliptic_j2000_to_icrs(xdot))
}

/// Fit frame to ICRS: rotation by -EPS0 about x.
fn ecliptic_j2000_to_icrs(x: DVec3) -> DVec3 {
    let (s, c) = EPS0.sin_cos();
    DVec3::new(x.x, c * x.y - s * x.z, s * x.y + c * x.z)
}
