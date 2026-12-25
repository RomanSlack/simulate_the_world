//! Static flow perturbations from exposed channel stones. The map stays in the
//! river tangent plane, so the wake does not follow the camera or the depth
//! buffer. This is a shading model, not a hydraulic boundary condition.

use glam::{DVec3, Vec2};

use crate::Rivers;

pub const SIDE: u32 = 1024;

// Inputs in units of the effective stone radius, x pointing downstream.
// Upstream stagnation, contact occlusion, turbulent lee, lateral deflection.
// Heuristic envelopes. The shader scales run-up by local velocity head.
fn wake(x: f32, y: f32) -> [f32; 4] {
    let taper = |u: f32| (1.0 - u * u).max(0.0).powi(2);
    let d2 = x * x + y * y;
    let bow = taper((x + 0.93) / 1.20) * taper(y / 1.55);
    let shade = (1.0 - d2 / 3.65).clamp(0.0, 1.0);
    let lee = taper((x - 2.35) / 3.55) * taper(y / (1.0 + 0.23 * x.max(0.0)));
    let turn = (1.9 * y / (0.9 + d2) * taper((x + 0.1) / 3.25) * taper(y / 3.75))
        .clamp(-1.0, 1.0);
    [bow, shade, lee, turn]
}

/// Flow map texels (`SIDE`^2, or none) and its place in the river plane.
pub type Wakes = (Vec<[u8; 4]>, [f32; 4]);

impl Rivers {
    /// How the flow turns, piles up and breaks round these stones (centre, radius in m).
    pub fn wakes(&self, stones: &[(DVec3, f32)]) -> Wakes {
        map(self, stones)
    }
}

pub fn map(rivers: &Rivers, stones: &[(DVec3, f32)]) -> Wakes {
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut sources = Vec::new();
    for &(position, radius) in stones {
        let Some(ch) = rivers.channel_at(position) else {
            continue;
        };
        let height = stw_planet_shape::ecef_to_geodetic(position).2;
        let clearance = (height - ch.surface_h) as f32;
        let exposure = (0.82 + clearance / radius.max(0.01)).clamp(0.0, 1.0);
        if exposure <= 0.0 || radius < 0.08 {
            continue;
        }
        let (e, n) = rivers.plane(position);
        let p = Vec2::new(e as f32, n as f32);
        lo = lo.min(p);
        hi = hi.max(p);
        sources.push((p, 0.71 * radius, exposure, Vec2::from(ch.dir)));
    }
    if sources.is_empty() {
        return (Vec::new(), [0.0; 4]);
    }
    let width = ((hi - lo).max_element() + 12.0).max(32.0);
    let base = 0.5 * (lo + hi - Vec2::splat(width));
    let scale = SIDE as f32 / width;
    let mut map = vec![[0, 0, 0, 128u8]; (SIDE * SIDE) as usize];
    for (p, extent, exposure, dir) in sources {
        let origin = (p - base) * scale;
        let rad = extent * scale;
        let span = Vec2::splat(6.5 * rad);
        let lo = (origin - span).max(Vec2::ZERO).as_uvec2();
        let hi = (origin + span).ceil().min(Vec2::splat(SIDE as f32)).as_uvec2();
        for j in lo.y..hi.y {
            for i in lo.x..hi.x {
                let d = (Vec2::new(i as f32 + 0.5, j as f32 + 0.5) - origin) / rad;
                let response = wake(dir.dot(d), dir.perp_dot(d));
                let q = &mut map[(j * SIDE + i) as usize];
                for k in 0..3 {
                    q[k] = q[k].max((255.0 * exposure * response[k]).round() as u8);
                }
                let turn = (127.0 * exposure * response[3]).round() as i16;
                if turn.abs() > (i16::from(q[3]) - 128).abs() {
                    q[3] = (128 + turn) as u8;
                }
            }
        }
    }
    (map, [base.x, base.y, width.recip(), scale])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_is_upstream_and_deflection_changes_sign() {
        let up = wake(-1.0, 0.0);
        let down = wake(2.0, 0.0);
        assert!(up[0] > 0.95 && up[2] < 0.05);
        assert!(down[2] > 0.95 && down[0] == 0.0);
        assert_eq!(wake(-7.0, 0.0), [0.0; 4]);
        assert_eq!(wake(7.0, 0.0), [0.0; 4]);
        assert_eq!(wake(0.0, 1.0)[3], -wake(0.0, -1.0)[3]);
    }
}
