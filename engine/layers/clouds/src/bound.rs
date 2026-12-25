//! Where along a view ray the snapshot can hold cloud at all: a small camera-centred table of
//! height ranges per azimuth sector and distance ring, from the same per-cell ranges the
//! clipmap's boxes use ([`CellRange`]). A ray leaves every ring whose height range it does not
//! cross; what is left, from the first crossed ring to the last, is a conservative first and
//! last distance with cloud. `ray_bound.slang` is the same function for the march.
//!
//! The march reads a column up to one refetch distance behind the sample it uses it for, so
//! each ring's range also covers the cells within [`lag_m`] of the ring.

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;

use crate::clipmap::CellRange;
use crate::snapshot::{GRID_DEG, NLAT, NLON};

pub const SECTORS: usize = 64;
/// Outer ground distance of each ring (km); beyond the last one nothing is excluded.
pub const RINGS_KM: [f64; 15] = [10.0, 20.0, 30.0, 45.0, 60.0, 80.0, 100.0, 130.0, 160.0, 200.0, 250.0, 310.0, 390.0, 490.0, 620.0];
/// Mean Earth radius for the ray's height over distance (the slack below covers the ellipsoid).
const R_M: f64 = 6_371_000.0;

/// Largest distance (m) between a sample and the point its column was read at, at `d` m: the
/// march refetches after 2 km, or after a step, and its steps are at most a tenth of `d`.
pub fn lag_m(d: f64) -> f64 {
    2_000.0 + 0.1 * d
}

/// Error of [`RayBound`]'s height (parabola, mean radius) at ground distance `d`, plus the 20 m of
/// [`CellRange::query`].
fn slack_m(d: f64) -> f64 {
    30.0 + 0.03 * d * d / (2.0 * R_M)
}

/// Lowest base and highest top (m above the ellipsoid) per sector and ring; lo > hi: clear.
#[derive(Clone, Debug)]
pub struct RayBound {
    pub table: Vec<[f32; 2]>,
    camera_h: f64,
}

impl RayBound {
    /// Table for a camera at geodetic `lat`, `lon` (rad), `h` (m). `slop_m`: how far the camera
    /// may move from there before the table is built again.
    pub fn new(cells: &CellRange, lat: f64, lon: f64, h: f64, slop_m: f64) -> RayBound {
        let mut table = vec![[f32::INFINITY, f32::NEG_INFINITY]; SECTORS * RINGS_KM.len()];
        let cam = WGS84.geodetic_to_ecef(lat, lon, 0.0);
        let (e, n) = crate::density::east_north(lat, lon);
        // A cell stands for every point whose bilinear lookup touches it: up to one cell away.
        let reach = GRID_DEG.to_radians() * 6_400_000.0 * std::f64::consts::SQRT_2 + slop_m;
        let far = RINGS_KM[RINGS_KM.len() - 1] * 1e3;
        let span = ((far + reach + lag_m(far)) / 111_000.0 / GRID_DEG).ceil() as i64 + 1;
        let i0 = ((90.0 - lat.to_degrees()) / GRID_DEG).round() as i64;
        let j0 = (lon.to_degrees() / GRID_DEG).round() as i64;
        let coslat = lat.cos().max(0.05);
        let jspan = ((span as f64 / coslat).ceil() as i64).min(NLON as i64 / 2);
        for i in (i0 - span).max(0)..=(i0 + span).min(NLAT as i64 - 1) {
            for j in j0 - jspan..=j0 + jspan {
                let Some((lo, hi)) = cells.cell(i as usize, j.rem_euclid(NLON as i64) as usize) else { continue };
                let p = WGS84.geodetic_to_ecef((90.0 - i as f64 * GRID_DEG).to_radians(), (j as f64 * GRID_DEG).to_radians(), 0.0) - cam;
                let d = p.length();
                let half = if d > reach * 1.01 { (reach / d).asin() } else { std::f64::consts::PI };
                let az = p.dot(e).atan2(p.dot(n));
                let w = std::f64::consts::TAU / SECTORS as f64;
                for (r, _) in RINGS_KM.iter().enumerate() {
                    let (r0, r1) = ring(r);
                    if d + reach < r0 - lag_m(r0) || d - reach > r1 {
                        continue;
                    }
                    let (a, b) = (((az - half) / w).floor() as i64, ((az + half) / w).floor() as i64);
                    for s in a..=b.min(a + SECTORS as i64 - 1) {
                        let t = &mut table[s.rem_euclid(SECTORS as i64) as usize * RINGS_KM.len() + r];
                        *t = [t[0].min(lo), t[1].max(hi)];
                    }
                }
            }
        }
        RayBound { table, camera_h: h }
    }

    /// First and last distance (m) along the ray at `sin_el` (sine of its elevation at the
    /// camera) and azimuth `az` (rad, clockwise from north) that can hold cloud; None: none.
    /// The last distance is infinite when the ray leaves the last ring below 20 km.
    pub fn range(&self, sin_el: f64, az: f64) -> Option<(f64, f64)> {
        let cos_el = (1.0 - sin_el * sin_el).sqrt().max(1e-4);
        let s = ((az / std::f64::consts::TAU).rem_euclid(1.0) * SECTORS as f64) as usize % SECTORS;
        let h = |t: f64| self.camera_h + t * sin_el + t * t * cos_el * cos_el / (2.0 * R_M);
        let low = (-sin_el * R_M / (cos_el * cos_el)).max(0.0);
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
        let end = RINGS_KM[RINGS_KM.len() - 1] * 1e3 / cos_el;
        if h(end) - slack_m(end * cos_el) < 20_000.0 {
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
