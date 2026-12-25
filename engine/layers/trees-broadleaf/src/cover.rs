//! How much of each crown the crowns in front of it leave open to the eye, worked out on the CPU
//! for the leaf count (`pass.rs`): in a closed grove most trees in the view stand behind others,
//! and their leaves would be drawn for a few pixels in the gaps.
//!
//! A table of directions around the camera, fixed to the ground and not to the view, so turning
//! the head changes nothing. Trees are added from near to far.

use glam::{Vec2, Vec3};

const AZ: usize = 360;
const EL: usize = 180;
/// A crown open to more than one part in `GAIN` keeps all its leaves.
pub(crate) const GAIN: f32 = 2.0;
/// `leaf_share` in steps of 2^(-1/STEPS): 2.2% of the leaves.
const STEPS: f32 = 32.0;
/// Fewest leaves of a hidden crown: one in eight, each 2.8 times as long.
const MAX_STEP: f32 = 3.0 * STEPS;

pub struct Cover {
    open: Vec<f32>,
}

impl Default for Cover {
    fn default() -> Self {
        Self { open: vec![1.0; AZ * EL] }
    }
}

impl Cover {
    pub fn clear(&mut self) {
        self.open.fill(1.0);
    }

    /// How open the way is to the freest part of the crown ellipsoid (centre `c` from the eye, radii
    /// `rxy`, `rz`, m) through the crowns added before. Then adds this one, `k` its extinction per metre.
    pub fn add(&mut self, c: Vec3, rxy: f32, rz: f32, k: f32) -> f32 {
        let d = c.length();
        if d <= rxy.max(rz) {
            return 1.0; // the eye is inside
        }
        let dir = c / d;
        // Half extents (cells) of the outline seen from the eye, and mean way through the crown.
        let flat = c.truncate().length();
        let tall = (rz * rz * (1.0 - dir.z * dir.z) + rxy * rxy * dir.z * dir.z).sqrt();
        let turn = AZ as f32 / std::f32::consts::TAU;
        let half = [rxy.atan2(flat) * turn, (tall / d).atan() * EL as f32 / std::f32::consts::PI];
        let way = 4.0 / 3.0 / (dir.truncate().length_squared() / (rxy * rxy) + dir.z * dir.z / (rz * rz)).sqrt();
        let dense = 1.0 - (-k * way).exp();
        let mid = [(c.y.atan2(c.x) + std::f32::consts::PI) * turn, (dir.z.asin() / std::f32::consts::PI + 0.5) * EL as f32];
        let span = |k: usize| ((mid[k] - half[k]).floor() as i32, (mid[k] + half[k]).floor() as i32);
        let part = |k: usize, i: i32| ((i + 1) as f32).min(mid[k] + half[k]) - (i as f32).max(mid[k] - half[k]);
        let (xs, ys) = (span(0), span(1));
        // An outline of under a cell fills pi/4 of its box; a larger one is weighed cell by cell.
        let small = half[0].min(half[1]) < 1.0;
        let least = 0.15 * (2.0 * half[0]).min(1.0) * (2.0 * half[1]).min(1.0);
        let mut open = 0.0f32;
        for y in ys.0.max(0)..=ys.1.min(EL as i32 - 1) {
            for x in xs.0..=xs.1 {
                let q = Vec2::new((x as f32 + 0.5 - mid[0]) / half[0], (y as f32 + 0.5 - mid[1]) / half[1]).length();
                let fill = if small { std::f32::consts::FRAC_PI_4 } else { ((1.0 - q) * half[0].min(half[1]) + 0.5).clamp(0.0, 1.0) };
                let a = part(0, x) * part(1, y) * fill;
                let cell = &mut self.open[y as usize * AZ + x.rem_euclid(AZ as i32) as usize];
                if a >= least {
                    open = open.max(*cell);
                }
                *cell *= 1.0 - a * dense;
            }
        }
        open
    }
}

/// Fewest leaves of an aspen in the camera's image (other species: 24). Past a kilometre a crown
/// covers under a dozen pixels.
pub const ASPEN_FEWEST: f32 = 8.0;

/// Step of the leaf share for a crown open to `open`: 0 draws all its leaves.
pub fn leaf_step(open: f32) -> u32 {
    (-(GAIN * open).max(1e-6).log2() * STEPS).clamp(0.0, MAX_STEP) as u32
}

/// Share of the leaves drawn at a step (twin: leaves.slang).
pub fn leaf_share(step: u32) -> f32 {
    (-(step as f32) / STEPS).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crown_behind_others_is_hidden_and_a_free_one_is_not() {
        let mut c = Cover::default();
        let k = 0.35;
        assert_eq!(c.add(Vec3::new(30.0, 0.0, 8.0), 1.8, 2.4, k), 1.0);
        // Half a crown to the side and behind: its free half shows.
        let beside = c.add(Vec3::new(40.0, 2.4, 10.7), 1.8, 2.4, k);
        assert!(beside > 0.9, "{beside}");
        for x in 0..12 {
            c.add(Vec3::new(50.0 + 5.0 * x as f32, 0.0, (50.0 + 5.0 * x as f32) * 8.0 / 30.0), 1.8, 2.4, k);
        }
        let behind = c.add(Vec3::new(120.0, 0.0, 32.0), 1.8, 2.4, k);
        assert!(behind < 0.1, "{behind}");
        assert_eq!(c.add(Vec3::new(-120.0, 0.0, 32.0), 1.8, 2.4, k), 1.0);
        // Straight down and across the seam of the table.
        assert!(c.add(Vec3::new(0.1, 0.0, -200.0), 1.8, 2.4, k) > 0.99);
        assert!(c.add(Vec3::new(-50.0, 0.01, 0.0), 1.8, 2.4, k) > 0.9);
        assert!(c.add(Vec3::new(-60.0, -0.01, 0.0), 1.8, 2.4, k) < 0.8);
    }

    #[test]
    fn shares_are_whole_for_open_crowns_and_never_under_an_eighth() {
        assert_eq!(leaf_step(1.0), 0);
        assert_eq!(leaf_step(1.0 / GAIN), 0);
        assert_eq!(leaf_share(leaf_step(0.0)), 0.125);
        for i in 1..1000 {
            let (a, b) = (leaf_share(leaf_step(i as f32 / 1000.0)), leaf_share(leaf_step((i + 1) as f32 / 1000.0)));
            assert!(a <= b, "{i}");
        }
    }
}
