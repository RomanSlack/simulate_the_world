//! Short-lived pressure from a grounded walker, retained across camera rebases.
use glam::DVec3;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Trail {
    points: VecDeque<(DVec3, f64)>,
}

impl Trail {
    pub fn update(&mut self, eye: DVec3, foot: Option<DVec3>, now: f64) -> [[f32; 4]; 32] {
        let points = &mut self.points;
        if points.front().is_some_and(|p| now < p.1) {
            points.clear();
        }
        points.truncate(31);
        while points.back().is_some_and(|p| now - p.1 >= 4.) {
            points.pop_back();
        }
        if let Some(p) = foot {
            // Keep one live contact. Save a new sample every 12 cm of travel.
            if points.get(1).is_some_and(|q| p.distance_squared(q.0) < 0.12 * 0.12) {
                points.pop_front();
            }
            points.push_front((p, now));
        }
        let mut rows = [[0.; 4]; 32];
        for (i, &(pos, time)) in points.iter().enumerate() {
            let age = (now - time) as f32;
            let tail = ((32 - i) as f32 * 0.25).min(1.);
            rows[i] = (pos - eye).as_vec3().extend(tail * (1. - age * 0.25).powi(2)).to_array();
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounded_contact_fades_in_place_after_takeoff() {
        let mut t = Trail::default();
        let p = DVec3::X * 6_371_000.;
        assert_eq!(t.update(p, None, 0.)[0][3], 0.);
        for i in 0..100 {
            t.update(p, Some(p), i as f64 / 100.);
        }
        let rows = t.update(p + DVec3::Y, None, 2.);
        assert_eq!(&rows[0][..3], &[0., -1., 0.]);
        assert!((0.5..0.6).contains(&rows[0][3]));
        assert_eq!(rows[2][3], 0.);
        assert_eq!(t.update(p, None, 5.)[0][3], 0.);
    }

    #[test]
    fn teleport_leaves_no_bridge() {
        let mut t = Trail::default();
        t.update(DVec3::ZERO, Some(DVec3::ZERO), 0.);
        let rows = t.update(DVec3::ZERO, Some(DVec3::X * 50.), 0.1);
        assert_eq!(rows[0][0], 50.);
        assert_eq!(rows[1][0], 0.);
        assert_eq!(rows[2][3], 0.);
    }
}
