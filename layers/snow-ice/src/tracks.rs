//! Observer boot prints. Store contacts in ECEF so streaming and camera
//! re-anchoring cannot drag the trail. All distances are in metres.
use glam::DVec3;
use std::collections::VecDeque;
use stw_procgen_core::{pcg4d, rand01};

const HISTORY: usize = 4096;
const RADIUS: f64 = 18.0;

struct Print {
    center: DVec3,
    toe: DVec3,
    side: f32,
    exposure: f64,
}

#[derive(Default)]
pub struct Tracks {
    prints: VecDeque<Print>,
    last: Option<DVec3>,
    remaining: f64,
    step: u32,
    travel: f64,
    exposure: f64,
}

impl Tracks {
    /// Supply the ground contact or None for flight, jumps and bare ground.
    /// The wind clock is integrated speed since the beginning of the storm.
    pub fn advance(&mut self, feet: Option<DVec3>, up: DVec3, facing: DVec3, travel_m: f64, wet: f32) {
        if travel_m < self.travel {
            *self = Self::default();
        }
        // Tunable infill proxy. Wet, cohesive snow moves less readily.
        let drift = (travel_m - self.travel) * (1.0 - 0.9 * f64::from(wet.clamp(0., 1.)));
        self.exposure += drift;
        self.travel = travel_m;
        let previous = self.last;
        self.last = feet;
        let (Some(a), Some(b)) = (previous, feet) else {
            self.remaining = 0.32;
            return;
        };
        let delta = b - a;
        if delta.length_squared() > 4.0 {
            // Never bridge teleports with fictitious footsteps.
            self.remaining = 0.32;
            return;
        }
        let tangent = delta - up * delta.dot(up);
        let length = tangent.length();
        if length < 1e-8 {
            return;
        }
        let forward = (facing - up*facing.dot(up)).try_normalize().unwrap_or(tangent / length);
        let right = forward.cross(up);
        // Interpolate contact position and weather at each stride crossing.
        // Residual path length survives stops and changes in frame cadence.
        while self.remaining <= length {
            let t = self.remaining / length;
            let [width, yaw, stride, sway] = pcg4d([self.step, 0x424f4f54, crate::LAYER_ID.into(), 0]);
            let side = if self.step & 1 == 0 { 1.0 } else { -1.0 };
            if self.prints.len() == HISTORY {
                self.prints.pop_front();
            }
            // Slow lateral meander spans several strides. Keep the two feet
            // on opposite sides of the path even in the narrowest stance.
            let weave = 0.026 * (f64::from(self.step) * 0.83).sin();
            let offset = side * (0.053 + 0.065 * f64::from(rand01(width))) + weave;
            self.prints.push_back(Print {
                center: a + delta * t + right * offset,
                toe: forward + right * (side * (0.03 + 0.21 * f64::from(rand01(yaw))) + 0.14 * (f64::from(rand01(sway)) - 0.5)),
                side: side as f32,
                exposure: self.exposure - (1.0 - t) * drift,
            });
            self.remaining += 0.54 + 0.24 * f64::from(rand01(stride));
            self.step = self.step.wrapping_add(1);
        }
        self.remaining -= length;
    }

    /// Newest first. Local east/north, toe angle from east towards north,
    /// signed strength (positive right). Unused rows are zero.
    pub fn nearby(&self, camera: DVec3, east: DVec3, north: DVec3) -> [[f32; 4]; 64] {
        let mut rows = [[0.; 4]; 64];
        let mut slots = rows.iter_mut();
        for p in self.prints.iter().rev() {
            let remaining = 1.0 - (self.exposure - p.exposure) / 2400.0;
            if remaining <= 0.0 {
                break;
            }
            let offset = p.center - camera;
            if offset.length_squared() > RADIUS * RADIUS {
                continue;
            }
            let Some(row) = slots.next() else { break };
            *row = [
                offset.dot(east) as f32,
                offset.dot(north) as f32,
                p.toe.dot(north).atan2(p.toe.dot(east)) as f32,
                p.side * remaining as f32,
            ];
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: DVec3 = DVec3::new(0., 0., 6_370_000.);
    fn walk(n: u32) -> Tracks {
        let mut marks = Tracks::default();
        for i in 0..=n {
            let t = f64::from(i) / f64::from(n);
            marks.advance(Some(BASE + DVec3::Y * (8. * t)), DVec3::Z, DVec3::Y, 80. * t, 0.);
        }
        marks
    }

    #[test]
    fn stride_crossings_are_independent_of_frame_cadence() {
        let rows = walk(4).nearby(BASE, DVec3::X, DVec3::Y);
        assert_eq!(rows, walk(400).nearby(BASE, DVec3::X, DVec3::Y));
        let prints: Vec<_> = rows.iter().filter(|p| p[3] != 0.).collect();
        assert!((11..=13).contains(&prints.len()));
        assert!(prints.iter().all(|p| p[0] * p[3] > 0.));
        assert!(prints.windows(2).all(|p| p[0][3] * p[1][3] < 0.));
    }

    #[test]
    fn no_stamps_in_flight_or_across_teleports() {
        let mut marks = walk(30);
        let rows = marks.nearby(BASE, DVec3::X, DVec3::Y);
        let far = BASE + DVec3::X * 100.;
        for feet in [Some(far), None, Some(BASE), Some(BASE + DVec3::Z)] {
            marks.advance(feet, DVec3::Z, DVec3::Y, 80., 0.);
        }
        assert_eq!(rows, marks.nearby(BASE, DVec3::X, DVec3::Y));
        assert_eq!([[0.; 4]; 64], marks.nearby(far, DVec3::X, DVec3::Y));
    }

    #[test]
    fn reverse_motion_keeps_toes_facing_forward() {
        let mut t = Tracks::default();
        for p in [BASE, BASE - DVec3::Y] {
            t.advance(Some(p), DVec3::Z, DVec3::Y, 0., 0.);
        }
        assert!(t.prints.front().unwrap().toe.y > 0.9);
    }

    #[test]
    fn dry_tracks_fill_faster_than_wet_tracks() {
        let [mut dry, mut wet] = [walk(30), walk(30)];
        dry.advance(None, DVec3::Z, DVec3::Y, 2500., 0.);
        wet.advance(None, DVec3::Z, DVec3::Y, 2500., 1.);
        assert!(wet.nearby(BASE, DVec3::X, DVec3::Y)[0][3].abs() > 0.8);
        assert_eq!([[0.; 4]; 64], dry.nearby(BASE, DVec3::X, DVec3::Y));
    }
}
