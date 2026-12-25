//! Where along a view ray the snapshot can hold cloud at all: a small camera-centred table of
//! height ranges per azimuth sector and distance ring, from the same per-cell ranges the
//! clipmap's boxes use ([`CellRange`]). A ray leaves every ring whose height range it does not
//! cross; what is left, from the first crossed ring to the last, is a conservative first and
//! last distance with cloud. Not used by the march yet (task: `cost-clouds-march`).
//!
//! The march reads a column up to one refetch distance behind the sample it uses it for, so
//! each ring's range also covers the cells within [`Lag::at`] of the ring.

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;

use crate::clipmap::CellRange;
use crate::pass::CloudSettings;
use crate::snapshot::{GRID_DEG, NLAT, NLON};

pub const SECTORS: usize = 64;
/// Outer ground distance of each ring (km); beyond the last one nothing is excluded.
pub const RINGS_KM: [f64; 15] = [10.0, 20.0, 30.0, 45.0, 60.0, 80.0, 100.0, 130.0, 160.0, 200.0, 250.0, 310.0, 390.0, 490.0, 620.0];
const END_M: f64 = RINGS_KM[RINGS_KM.len() - 1] * 1e3;
/// Mean Earth radius for the ray's height over distance (the slack below covers the ellipsoid).
const R_M: f64 = 6_371_000.0;
/// No cloud above this height (m).
const TOP_M: f64 = 20_000.0;

/// How far a column can lie behind the sample that uses it (march.slang: refetch where
/// `|t - c_at| > max(refetch_m, dt, refetch_frac t)`).
#[derive(Clone, Copy, Debug)]
pub struct Lag {
    refetch_m: f64,
    frac: f64,
    /// Longest far step as a share of the distance.
    step: f64,
}

impl Lag {
    pub fn new(s: &CloudSettings) -> Lag {
        // tmap: steps grow by exp(ln(1 + len / base) / n), base >= 50 m, len below 3,000 km
        let step = ((1.0f64 + 3.0e6 / 50.0).ln() / f64::from(s.far_steps.max(1))).exp_m1();
        Lag { refetch_m: s.refetch_m.into(), frac: s.refetch_frac.into(), step }
    }

    /// Largest lag (m) of a sample `d` m away (base is at most 1,100 m above the ray's start).
    pub fn at(&self, d: f64) -> f64 {
        self.refetch_m.max(self.frac * d).max(self.step * (d + 1100.0))
    }
}

/// Error of the ray's height (mean radius) at ground distance `d`, plus the 20 m of
/// [`CellRange::query`].
fn slack_m(d: f64) -> f64 {
    30.0 + 0.03 * d * d / (2.0 * R_M)
}

/// Lowest base and highest top (m above the ellipsoid) per sector and ring; lo > hi: clear.
#[derive(Clone, Debug)]
pub struct RayBound {
    pub table: Vec<[f32; 2]>,
}

impl RayBound {
    /// Table for a camera at geodetic `lat`, `lon` (rad). `slop_m`: how far the camera may move
    /// from there before the table is built again.
    pub fn new(cells: &CellRange, lat: f64, lon: f64, slop_m: f64, lag: Lag) -> RayBound {
        let mut table = vec![[f32::INFINITY, f32::NEG_INFINITY]; SECTORS * RINGS_KM.len()];
        let cam = WGS84.geodetic_to_ecef(lat, lon, 0.0);
        let (e, n) = crate::density::east_north(lat, lon);
        // A cell stands for every point whose bilinear lookup touches it: up to one cell away.
        let reach = GRID_DEG.to_radians() * 6_400_000.0 * std::f64::consts::SQRT_2 + slop_m;
        let span = ((END_M + reach) / 111_000.0 / GRID_DEG).ceil() as i64 + 1;
        let i0 = ((90.0 - lat.to_degrees()) / GRID_DEG).round() as i64;
        let j0 = (lon.to_degrees() / GRID_DEG).round() as i64;
        let coslat = (lat.abs() + (END_M + reach) / R_M).min(1.55).cos();
        let jspan = ((span as f64 / coslat).ceil() as i64).min(NLON as i64 / 2);
        for i in (i0 - span).max(0)..=(i0 + span).min(NLAT as i64 - 1) {
            for j in j0 - jspan..=j0 + jspan {
                let Some((lo, hi)) = cells.cell(i as usize, j.rem_euclid(NLON as i64) as usize) else { continue };
                let p = WGS84.geodetic_to_ecef((90.0 - i as f64 * GRID_DEG).to_radians(), (j as f64 * GRID_DEG).to_radians(), 0.0) - cam;
                let d = p.length();
                let half = if d > reach * 1.01 { (reach / d).asin() } else { std::f64::consts::PI };
                let az = p.dot(e).atan2(p.dot(n));
                let w = std::f64::consts::TAU / SECTORS as f64;
                let (a, b) = (((az - half) / w).floor() as i64, ((az + half) / w).floor() as i64);
                for r in 0..RINGS_KM.len() {
                    let (r0, r1) = ring(r);
                    if d + reach < r0 - lag.at(r0) || d - reach > r1 {
                        continue;
                    }
                    for s in a..=b.min(a + SECTORS as i64 - 1) {
                        let t = &mut table[s.rem_euclid(SECTORS as i64) as usize * RINGS_KM.len() + r];
                        *t = [t[0].min(lo), t[1].max(hi)];
                    }
                }
            }
        }
        RayBound { table }
    }

    /// First and last distance (m) that can hold cloud along the ray from height `h_cam` (m) at
    /// `sin_el` (sine of its elevation at the camera) and azimuth `az` (rad, clockwise from
    /// north); None: none. The last distance is infinite when the ray leaves the last ring low
    /// enough for cloud, or still on its way down.
    pub fn range(&self, h_cam: f64, sin_el: f64, az: f64) -> Option<(f64, f64)> {
        let cos_el = (1.0 - sin_el * sin_el).sqrt().max(1e-4);
        let s = ((az / std::f64::consts::TAU).rem_euclid(1.0) * SECTORS as f64) as usize % SECTORS;
        let rc = R_M + h_cam;
        let h = |t: f64| (rc * rc + 2.0 * rc * t * sin_el + t * t).sqrt() - R_M;
        let low = (-sin_el * rc).max(0.0);
        let mut out: Option<(f64, f64)> = None;
        for r in 0..RINGS_KM.len() {
            let (d0, d1) = ring(r);
            let (t0, t1) = (d0 / cos_el, d1 / cos_el);
            let [lo, hi] = self.table[s * RINGS_KM.len() + r].map(f64::from);
            let hmin = h(low.clamp(t0, t1));
            let hmax = h(t0).max(h(t1));
            if hmax + slack_m(d1) >= lo && hmin - slack_m(d1) <= hi {
                out = Some((out.map_or(t0, |o| o.0), t1));
            }
        }
        let end = END_M / cos_el;
        if low > end || h(end) - slack_m(END_M) < TOP_M {
            out = Some((out.map_or(end, |o| o.0), f64::INFINITY));
        }
        out
    }
}

fn ring(r: usize) -> (f64, f64) {
    (if r == 0 { 0.0 } else { RINGS_KM[r - 1] * 1e3 }, RINGS_KM[r] * 1e3)
}

/// Sine of the elevation and azimuth of the unit direction `d` at geodetic `lat`, `lon` (rad).
pub fn elevation_azimuth(lat: f64, lon: f64, d: DVec3) -> (f64, f64) {
    let (e, n) = crate::density::east_north(lat, lon);
    (d.dot(e.cross(n)), d.dot(e).atan2(d.dot(n)))
}
