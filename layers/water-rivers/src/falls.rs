//! Ballistic sheets thrown from steep breaks of the surveyed channel.
//! The lidar gives us a smoothed slope, not the true rock edge. Use the
//! slope as the impact plane. A short throw rejoins it before the toe.

use glam::DVec3;

use crate::Rivers;

const G: f64 = 9.80665;
pub const RANGE_M: f64 = 180.0;
pub const VERTICES: u32 = (12 * 16 + 128 + 192) * 6; // sheet cells + impact packets + airborne fragments

pub type Instance = [[f32; 4]; 4];

pub struct Fall {
    pub lip: DVec3,
    instance: Instance,
}

impl Fall {
    pub fn relative(&self, offset: DVec3) -> Instance {
        let mut data = self.instance;
        data[0][..3].copy_from_slice(&offset.as_vec3().to_array());
        data
    }
}

// Unit discharge q = u d. Estimate a critical-depth brink speed plus
// partial kinetic head retained at the preceding step. Retention and
// the brink/critical depth ratio are approximations, not surveyed.
fn flight(run: f64, drop: f64, q: f64, approach_drop: f64) -> (f64, f64, f64) {
    let brink = (G * q).cbrt() / 0.71;
    let speed = (brink * brink + 2.0 * G * approach_drop * 0.32).sqrt();
    let grade = drop / run;
    let throw = run.min(2.0 * speed * speed * grade / G);
    let time = throw / speed;
    (throw, throw * grade, time)
}

pub fn build(rivers: &Rivers) -> Vec<Fall> {
    let (anchor, east, north) = rivers.plane_frame();
    let vertical = east.cross(north);
    let mut falls = Vec::new();
    for (i, s) in rivers.segments.iter().enumerate() {
        let [x, y, u, v] = s.a.map(f64::from);
        let run = (u - x).hypot(v - y);
        let drop = (s.b[0] - s.b[1]) as f64;
        if drop < 0.8 || run <= 0.01 || drop < 0.55 * run {
            continue;
        }
        let mut lip = anchor + east * x + north * y + vertical * s.b[0] as f64;
        for _ in 0..2 {
            lip += vertical * (s.b[0] as f64 - stw_planet_shape::ecef_to_geodetic(lip).2);
        }
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(lip);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        let direction = east * (u - x) + north * (v - y);
        let down = (direction - up * direction.dot(up)).normalize();
        let q = f64::from(s.b[3] * s.c[0]);
        if q <= 0.0 {
            continue;
        }
        let approach = if i > 0 && s.d[0] > 0.0 {
            let p = &rivers.segments[i - 1];
            (p.b[0] - p.b[1]).clamp(0.0, 3.0) as f64
        } else {
            0.0
        };
        let (throw, height, time) = flight(run, drop, q, approach);
        if height < 0.25 {
            continue;
        }
        let strength = ((drop / run - 0.55) * 2.0).min(1.0);
        falls.push(Fall {
            lip,
            instance: [
                [0.0, 0.0, 0.0, s.b[2]],
                down.as_vec3().extend(throw as f32).to_array(),
                up.as_vec3().extend(height as f32).to_array(),
                [time as f32, q as f32, strength as f32, (i & 65535) as f32],
            ],
        });
    }
    falls
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jet_intersects_slope_with_nonnegative_initial_descent() {
        for (run, drop, q, approach) in [
            (5.0, 7.45, 0.21, 2.4),
            (3.2, 2.38, 0.21, 0.0),
            (1.9, 8.0, 0.43, 1.8),
        ] {
            let (throw, height, time) = flight(run, drop, q, approach);
            assert!(throw > 0.0 && throw <= run);
            assert!((height / throw - drop / run).abs() < 1e-6);
            assert!(height + 1e-6 >= 0.5 * G * time * time);
        }
    }
}
