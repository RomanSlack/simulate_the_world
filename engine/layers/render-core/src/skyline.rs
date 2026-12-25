//! Which plants, stones and tiles the ground hides from the eye, decided on the CPU
//! before an instance is written (no vertex shader, no upload, no readback).
//!
//! ```text
//! GroundMin::new   once per placement (a worker thread): lowest ground per cell
//! Skyline::new     once per eye position: per direction asked for, the steepest ground up to each distance
//! Skyline::hides   per instance: two to a few table reads
//! ```
//!
//! **No pop on a turn.** The table holds all directions and knows nothing of the camera's
//! heading, field of view or last frame, so a pan or a cut cannot change an answer. It
//! changes only as the eye moves, and it is made for this frame's eye.
//!
//! **Never hides what shows** (against the heights it was given): a cell keeps the lowest of
//! its samples, a lookup takes the lowest of the 3 x 3 cells around it from the level whose
//! cell is at least half as wide as the table's direction, so that ground stands in every
//! ray of that direction; the instance is tested with its whole width and full height, only
//! against ground nearer than its near side; and `slack` (radians) is left for the
//! difference to the drawn terrain, whose level of detail may be a pixel or so off.
//! What it misses is drawn as before.
//!
//! Frame: any fixed local axes with z up (trees-broadleaf's anchor ENU). Curvature is in the
//! heights: give the z of the ground point in that frame, not its height above the ellipsoid.

use std::sync::Arc;

use glam::DVec3;

/// Directions of the table (0.5 degrees each).
const BINS: usize = 720;
const TURN: f64 = std::f64::consts::TAU / BINS as f64;
/// Ground nearer than this is never used (m).
const FIRST_M: f64 = 6.0;
/// Each distance of the table over the one before.
const RATIO: f64 = 1.05;
/// Slope that hides nothing.
const OPEN: f32 = -1e9;

/// Lowest ground over square cells, with coarser levels (each cell already the lowest of
/// its 3 x 3 neighbourhood).
pub struct GroundMin {
    half_m: f64,
    cell_m: f64,
    levels: Vec<(usize, Vec<f32>)>,
}

impl GroundMin {
    /// East and north (m) of sample `k` of the `(side(half_m, cell_m) + 1)^2` that
    /// [`GroundMin::new`] wants, row by row from the south-west.
    pub fn at(half_m: f64, cell_m: f64, k: usize) -> [f64; 2] {
        let n = Self::side(half_m, cell_m) + 1;
        [(k % n) as f64 * cell_m - half_m, (k / n) as f64 * cell_m - half_m]
    }

    /// Cells per side.
    pub fn side(half_m: f64, cell_m: f64) -> usize {
        (2.0 * half_m / cell_m).round() as usize
    }

    /// `z`: ground at the corners of the cells ([`GroundMin::at`]). NaN hides nothing.
    pub fn new(half_m: f64, cell_m: f64, z: &[f32]) -> Self {
        let mut n = Self::side(half_m, cell_m);
        assert_eq!(z.len(), (n + 1) * (n + 1));
        // f32::min drops a NaN, so it is made low first
        let low = |v: f32| if v.is_nan() { OPEN } else { v };
        let mut own: Vec<f32> = (0..n * n)
            .map(|c| {
                let k = c / n * (n + 1) + c % n;
                low(z[k]).min(low(z[k + 1])).min(low(z[k + n + 1])).min(low(z[k + n + 2]))
            })
            .collect();
        let mut levels = Vec::new();
        loop {
            // the lowest of three along rows, then along columns; outside is open
            let pass = |v: &[f32], step: usize, along: &dyn Fn(usize) -> usize| -> Vec<f32> {
                (0..n * n)
                    .map(|c| {
                        let p = along(c);
                        if p == 0 || p + 1 == n { OPEN } else { v[c].min(v[c - step]).min(v[c + step]) }
                    })
                    .collect()
            };
            let wide = pass(&pass(&own, 1, &|c| c % n), n, &|c| c / n);
            levels.push((n, wide));
            if n < 8 {
                break;
            }
            let m = n / 2;
            own = (0..m * m)
                .map(|c| {
                    let k = 2 * (c / m) * n + 2 * (c % m);
                    own[k].min(own[k + 1]).min(own[k + n]).min(own[k + n + 1])
                })
                .collect();
            // an odd last row or column is dropped: it lies outside and hides nothing
            n = m;
        }
        GroundMin { half_m, cell_m, levels }
    }

    fn low(&self, level: usize, x: f64, y: f64) -> f32 {
        let (n, v) = &self.levels[level];
        let c = self.cell_m * (1u64 << level) as f64;
        let (i, j) = ((x + self.half_m) / c, (y + self.half_m) / c);
        if i < 0.0 || j < 0.0 || i >= *n as f64 || j >= *n as f64 {
            return OPEN;
        }
        v[j as usize * n + i as usize]
    }
}

/// The steepest ground in every direction, by distance, from one eye. A direction is worked
/// out when it is first asked for, so the cost follows what is in view.
pub struct Skyline {
    ground: Arc<GroundMin>,
    /// Eye it was made for.
    pub eye: DVec3,
    slack: f32,
    /// Distances of the table, and the level whose cells are wide enough there.
    dist: Vec<(f64, usize)>,
    /// `[bin][k]`: largest (z - eye z) / distance over the distances 0 to k; empty: not asked for.
    slope: Vec<Vec<f32>>,
}

impl Skyline {
    /// `slack` (radians): two or three pixels.
    pub fn new(ground: Arc<GroundMin>, eye: DVec3, slack: f64) -> Self {
        let reach = std::f64::consts::SQRT_2 * ground.half_m;
        let steps = ((reach / FIRST_M).ln() / RATIO.ln()).ceil() as usize + 1;
        let dist = (0..steps)
            .map(|k| {
                let d = FIRST_M * RATIO.powi(k as i32);
                let level = (0.5 * TURN * d / ground.cell_m).log2().ceil().max(0.0) as usize;
                (d, level.min(ground.levels.len() - 1))
            })
            .collect();
        Skyline { ground, eye, slack: slack as f32, dist, slope: vec![Vec::new(); BINS] }
    }

    fn look(&self, bin: usize) -> Vec<f32> {
        let (s, c) = ((bin as f64 + 0.5) * TURN).sin_cos();
        let mut top = OPEN;
        self.dist
            .iter()
            .map(|&(d, level)| {
                let z = self.ground.low(level, self.eye.x + d * c, self.eye.y + d * s);
                if z > OPEN {
                    top = top.max(((z as f64 - self.eye.z) / d) as f32);
                }
                top
            })
            .collect()
    }

    /// Whether the ground hides all of an upright thing: `foot` relative to the eye (same
    /// axes), its `radius` around the vertical through the foot, and its top, `height` above
    /// the foot.
    pub fn hides(&mut self, foot: DVec3, radius: f64, height: f64) -> bool {
        let d = foot.x.hypot(foot.y);
        let near = d - radius;
        if near <= FIRST_M {
            return false;
        }
        let k = (((near / FIRST_M).ln() / RATIO.ln()) as usize).min(self.dist.len() - 1);
        let top = foot.z + height;
        let slope = (top / if top > 0.0 { near } else { d + radius }) as f32;
        // a slope of s is an angle whose change costs 1 + s^2
        let need = slope + self.slack * (1.0 + slope * slope);
        let mid = foot.y.atan2(foot.x) / TURN + BINS as f64;
        let half = (radius / d).asin() / TURN;
        ((mid - half).floor() as usize..=(mid + half).floor() as usize).all(|b| {
            let b = b % BINS;
            if self.slope[b].is_empty() {
                self.slope[b] = self.look(b);
            }
            self.slope[b][k] > need
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: f64 = 1200.0;
    const CELL: f64 = 12.0;

    /// Rolling ground with a ridge that has a notch 30 m wide.
    fn ground(x: f64, y: f64) -> f64 {
        let ridge = 60.0 * (-((x - 400.0) / 50.0).powi(2)).exp();
        let notch = if (y - 80.0).abs() < 15.0 { 0.0 } else { 1.0 };
        ridge * notch + 6.0 * (x / 37.0).sin() * (y / 53.0).cos() + 0.02 * y
    }

    fn field() -> Arc<GroundMin> {
        let n = GroundMin::side(HALF, CELL) + 1;
        let z: Vec<f32> = (0..n * n).map(|k| GroundMin::at(HALF, CELL, k)).map(|[x, y]| ground(x, y) as f32).collect();
        Arc::new(GroundMin::new(HALF, CELL, &z))
    }

    /// A ray from the eye to a point, 0.5 m steps over the true ground.
    fn sees(eye: DVec3, p: DVec3) -> bool {
        let n = (p.length() * 2.0) as usize;
        (1..n).all(|i| {
            let q = eye + p * (i as f64 / n as f64);
            q.z > ground(q.x, q.y)
        })
    }

    /// Points all over 7 thousand upright things from 5 eyes: none that a ray reaches is hidden,
    /// and most of the hidden ones are found.
    #[test]
    fn hides_only_what_no_ray_reaches() {
        let g = field();
        let (mut hidden, mut found) = (0, 0);
        for (ex, ey, up) in [(0.0, 0.0, 2.0), (-300.0, 200.0, 2.0), (340.0, -100.0, 8.0), (0.0, 80.0, 1.7), (100.0, -400.0, 150.0)] {
            let eye = DVec3::new(ex, ey, ground(ex, ey) + up);
            let mut sky = Skyline::new(g.clone(), eye, 0.0);
            for i in 0..38 {
                for j in 0..38 {
                    let (x, y) = (-1080.0 + 57.0 * i as f64, -1070.0 + 57.3 * j as f64);
                    let (r, h) = (0.5 + (i % 5) as f64, 0.5 + 3.0 * (j % 6) as f64);
                    let foot = DVec3::new(x, y, ground(x, y)) - eye;
                    let side = DVec3::new(-foot.y, foot.x, 0.0).normalize_or_zero() * r;
                    let seen = [0.2, 0.7, 1.0].iter().any(|&t| [-1.0, 0.0, 1.0].iter().any(|&s| sees(eye, foot + side * s + DVec3::Z * h * t)));
                    let says = sky.hides(foot, r, h);
                    assert!(!(says && seen), "eye {eye}, thing at {x} {y}, {r} wide, {h} high shows but was hidden");
                    hidden += !seen as u32;
                    found += says as u32;
                }
            }
        }
        assert!(hidden > 1000 && found as f64 > 0.6 * hidden as f64, "found {found} of {hidden}");
    }

    #[test]
    fn open_ground_missing_data_and_outside_hide_nothing() {
        let n = GroundMin::side(HALF, CELL) + 1;
        let flat = Arc::new(GroundMin::new(HALF, CELL, &vec![0.0; n * n]));
        let none = Arc::new(GroundMin::new(HALF, CELL, &vec![f32::NAN; n * n]));
        for (g, eye) in [(&flat, DVec3::Z * 2.0), (&none, DVec3::Z * -50.0), (&flat, DVec3::new(9000.0, 0.0, -90.0))] {
            let mut sky = Skyline::new(g.clone(), eye, 0.002);
            for k in 0..400 {
                let (s, c) = (k as f64 * 0.7).sin_cos();
                let d = 3.0 + 2.5 * k as f64;
                assert!(!sky.hides(DVec3::new(c * d, s * d, -eye.z), 0.3, 0.4));
            }
        }
    }
}
