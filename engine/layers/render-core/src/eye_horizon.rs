//! What a camera close above the ground can see past the ground itself: a horizon around the eye,
//! per azimuth and distance. Objects under it cannot reach a pixel; shadows that fall only on
//! ground under it cannot either. Plants and loose blocks near a summit stand inside the frustum
//! but behind the rock under the camera (fast-dive: the Dive's last seconds). Conservative: when
//! in doubt an object counts as seen. Pure CPU geometry over the caller's ground.

use glam::{DMat4, DVec3, DVec4};

const LINES: usize = 64;
const RINGS: usize = 28;
/// First ring (m) and the growth from ring to ring: out to about 480 m.
const R0: f64 = 0.4;
const GROW: f64 = 1.3;
/// How far the drawn ground may lie under the caller's (m, and per metre of distance).
const SLACK_M: f64 = 0.1;
const SLACK: f64 = 0.01;
/// Low plants and stones on the ground that may catch a shadow (m).
const RECEIVER_M: f64 = 1.0;
/// How far ground may rise over its samples (m per metre of distance).
const SWELL: f64 = 0.03;

pub struct EyeHorizon {
    /// East, north, up at the eye.
    axes: [DVec3; 3],
    /// Highest slope (up over horizontal) of the ground from the eye to each ring, the lower of
    /// the two lines that bound a sector.
    slope: Vec<[f64; RINGS]>,
    /// Ground in the frustum that the eye may see: camera-relative centre and radius (m).
    seen: Vec<(DVec3, f64)>,
}

fn ring(k: usize) -> f64 {
    R0 * GROW.powi(k as i32)
}

impl EyeHorizon {
    /// Where [`Self::new`] wants the ground: metres east and north of the eye.
    pub fn offsets() -> Vec<(f64, f64)> {
        (0..LINES * RINGS)
            .map(|i| {
                let (s, c) = ((i / RINGS) as f64 * std::f64::consts::TAU / LINES as f64).sin_cos();
                (c * ring(i % RINGS), s * ring(i % RINGS))
            })
            .collect()
    }

    /// `ground`: the ground at each of [`Self::offsets`], camera-relative, in the axes' space.
    pub fn new(axes: [DVec3; 3], view_proj: DMat4, ground: &[DVec3]) -> Self {
        let m = view_proj.transpose();
        let planes: Vec<DVec4> = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis].iter().map(|p| *p / p.truncate().length().max(1e-9)).collect();
        let points: Vec<&[DVec3]> = ground.chunks(RINGS).collect();
        let line: Vec<[f64; RINGS]> = points
            .iter()
            .map(|p| {
                let mut top = f64::MIN;
                std::array::from_fn(|k| {
                    let r = ring(k);
                    top = top.max((p[k].dot(axes[2]) - SLACK_M - SLACK * r) / r);
                    top
                })
            })
            .collect();
        let slope: Vec<[f64; RINGS]> = (0..LINES).map(|a| std::array::from_fn(|k| line[a][k].min(line[(a + 1) % LINES][k]))).collect();
        let mut seen = vec![(DVec3::ZERO, 2.0 * R0 + RECEIVER_M)];
        for (a, before) in slope.iter().enumerate() {
            for k in 0..RINGS - 1 {
                let b = (a + 1) % LINES;
                let corners = [(a, k), (a, k + 1), (b, k), (b, k + 1)];
                let top = corners.iter().map(|&(l, j)| (points[l][j].dot(axes[2]) + RECEIVER_M + SWELL * ring(j)) / ring(j)).fold(f64::MIN, f64::max);
                if k > 0 && top < before[k - 1] {
                    continue;
                }
                let at = corners.iter().map(|&(l, j)| points[l][j]).sum::<DVec3>() / 4.0;
                let radius = corners.iter().map(|&(l, j)| points[l][j].distance(at)).fold(0.0, f64::max) + RECEIVER_M;
                if planes.iter().all(|p| p.truncate().dot(at) + p.w >= -radius) {
                    seen.push((at, radius));
                }
            }
        }
        Self { axes, slope, seen }
    }

    /// Does the ground hide this camera-relative sphere from the eye?
    pub fn hides(&self, at: DVec3, radius: f64) -> bool {
        let (e, n, top) = (at.dot(self.axes[0]), at.dot(self.axes[1]), at.dot(self.axes[2]) + radius);
        let d = e.hypot(n);
        let near = d - radius;
        if near <= R0 {
            return false;
        }
        let k = ((near / R0).ln() / GROW.ln()).floor() as usize;
        let slope = if top > 0.0 { top / near } else { top / (d + radius) };
        let step = std::f64::consts::TAU / LINES as f64;
        let (mid, half) = (n.atan2(e), (radius / d).asin());
        let (a, b) = (((mid - half) / step).floor() as i64, ((mid + half) / step).floor() as i64);
        (a..=b).all(|s| self.slope[s.rem_euclid(LINES as i64) as usize][k.min(RINGS - 1)] > slope)
    }

    /// Can the shadow of this sphere fall on ground the eye may see? `more`: other seen spheres.
    pub fn shades(&self, at: DVec3, radius: f64, sun: DVec3, more: &[(DVec3, f64)]) -> bool {
        self.seen.iter().chain(more).any(|&(p, r)| {
            let d = at - p;
            let along = d.dot(sun);
            let reach = radius + r;
            along >= -reach && (d - along * sun).length_squared() <= reach * reach
        })
    }

    pub fn seen(&self) -> usize {
        self.seen.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

    /// Everything in the frustum.
    fn wide() -> DMat4 {
        DMat4::from_cols(DVec4::ZERO, DVec4::ZERO, DVec4::ZERO, DVec4::W)
    }

    fn ground(z: impl Fn(f64, f64) -> f64) -> Vec<DVec3> {
        EyeHorizon::offsets().iter().map(|&(e, n)| DVec3::new(e, n, z(e, n))).collect()
    }

    fn rolling(x: f64, y: f64) -> f64 {
        -0.004 * (x * x + y * y) / (1.0 + 0.01 * x.hypot(y)) + 0.3 * (0.11 * x + 0.4).sin() * (0.07 * y).cos() - 0.3 * 0.4f64.sin()
    }

    #[test]
    fn what_it_hides_is_behind_ground() {
        for eye in [0.02, 0.1, 0.8] {
            let h = EyeHorizon::new(AXES, wide(), &ground(|e, n| rolling(e, n) - eye));
            let (mut hidden, mut u) = (0, 1u64);
            let mut rnd = || {
                u = u.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (u >> 33) as f64 / (1u64 << 31) as f64
            };
            for _ in 0..1500 {
                let (az, r, rad) = (rnd() * std::f64::consts::TAU, 1.0 + 300.0 * rnd() * rnd(), 0.2 + 5.0 * rnd());
                let (x, y) = (r * az.cos(), r * az.sin());
                let at = DVec3::new(x, y, rolling(x, y) - eye + rad * (2.0 * rnd() - 0.5));
                if !h.hides(at, rad) {
                    continue;
                }
                hidden += 1;
                // Rays to points on the sphere all meet the ground first.
                for _ in 0..12 {
                    let q = at + rad * DVec3::new(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5).normalize();
                    let steps = 800;
                    assert!((1..steps).any(|i| { let p = q * (i as f64 / steps as f64).powi(2); rolling(p.x, p.y) - eye > p.z }), "eye {eye}: {at} r {rad} is visible at {q}");
                }
            }
            assert!(hidden > 150, "eye {eye}: only {hidden} of 1500 hidden");
        }
    }

    #[test]
    fn flat_ground_hides_nothing_that_stands_on_it() {
        let h = EyeHorizon::new(AXES, wide(), &ground(|_, _| -0.1));
        assert!(!h.hides(DVec3::new(40.0, 5.0, 2.0), 2.0));
        assert!(h.shades(DVec3::new(40.0, 5.0, 2.0), 2.0, DVec3::new(0.0, 0.6, 0.8), &[]));
    }

    #[test]
    fn a_tree_down_the_far_side_shades_nothing_seen() {
        // A dome: past 15 m the ground lies far under the line of sight.
        let h = EyeHorizon::new(AXES, wide(), &ground(|e, n| -0.1 - 0.02 * (e * e + n * n)));
        let sun = DVec3::new(0.5, 0.0, 0.75f64.sqrt());
        let tree = DVec3::new(60.0, 0.0, -0.1 - 72.0 + 4.0);
        assert!(h.hides(tree, 5.0));
        assert!(!h.shades(tree, 5.0, sun, &[]));
        assert!(h.shades(DVec3::new(3.0, 0.0, 4.0), 2.0, sun, &[]), "a tree by the eye does");
        assert!(h.shades(tree, 5.0, sun, &[(tree - 20.0 * sun, 1.0)]), "or one with a seen thing below it");
    }
}
