//! Globe coverage (terrain-0010): every pixel whose view ray hits the WGS84 ellipsoid
//! must show terrain (README guarantee 5, "no holes"). Before terrain-0010 the GPU-driven
//! selection dropped every node more than 2^31 finest units from its face's camera anchor,
//! so from orbit only a shield-shaped patch of the globe was drawn.
//!
//! The terrain surface lies below the ellipsoid over the oceans (bathymetry, down to
//! about -11 km), so at the limb a ray can graze the ellipsoid and still pass above the
//! seafloor. [`Coverage::uncovered`] therefore counts rays that hit the ellipsoid lowered
//! by [`LIMB_DEPTH_M`]; [`Coverage::uncovered_strict`] counts every ray that hits the
//! ellipsoid itself (the difference is a band under 1 px wide at the limb from orbit).

use glam::DVec3;
use stw_core_coords::CameraState;
use stw_planet_shape::WGS84;

/// Deepest terrain below the ellipsoid (Challenger Deep plus margin), metres.
pub const LIMB_DEPTH_M: f64 = 11_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Coverage {
    /// Pixels whose ray hits the WGS84 ellipsoid.
    pub hit_px: usize,
    /// Of those, pixels showing background.
    pub uncovered_strict: usize,
    /// Pixels whose ray hits the ellipsoid lowered by `LIMB_DEPTH_M` and show background.
    pub uncovered: usize,
}

/// Distance along the unit ray `v` from `p` to the ellipsoid with semi-axes (a, a, b),
/// if it hits in front of `p`.
fn ray_ellipsoid(p: DVec3, v: DVec3, a: f64, b: f64) -> Option<f64> {
    let s = DVec3::new(1.0 / a, 1.0 / a, 1.0 / b);
    let (q, d) = (p * s, v * s);
    let (qa, qb, qc) = (d.length_squared(), q.dot(d), q.length_squared() - 1.0);
    let disc = qb * qb - qa * qc;
    if disc < 0.0 {
        return None;
    }
    let far = (-qb + disc.sqrt()) / qa;
    (far >= 0.0).then_some(far)
}

/// View ray (unit, ECEF) through the centre of pixel (x, y) of a w x h image, the
/// convention of `terrain-crack-bench` (y down, camera looking along -z).
pub fn pixel_ray(cam: &CameraState, x: u32, y: u32, w: u32, h: u32) -> DVec3 {
    let tan = (cam.fov_y * 0.5).tan();
    let aspect = w as f64 / h as f64;
    let dir = DVec3::new((2.0 * (x as f64 + 0.5) / w as f64 - 1.0) * tan * aspect, (1.0 - 2.0 * (y as f64 + 0.5) / h as f64) * tan, -1.0);
    cam.rot * dir.normalize()
}

/// Coverage of one frame: `background[y * w + x]` is true where the render shows the
/// clear colour.
pub fn coverage(cam: &CameraState, background: &[bool], w: u32, h: u32) -> Coverage {
    let mut c = Coverage::default();
    let (a, b) = (WGS84.a, WGS84.b);
    for y in 0..h {
        for x in 0..w {
            let v = pixel_ray(cam, x, y, w, h);
            if ray_ellipsoid(cam.pos, v, a, b).is_none() {
                continue;
            }
            c.hit_px += 1;
            if !background[(y * w + x) as usize] {
                continue;
            }
            c.uncovered_strict += 1;
            if ray_ellipsoid(cam.pos, v, a - LIMB_DEPTH_M, b - LIMB_DEPTH_M).is_some() {
                c.uncovered += 1;
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_hits_and_misses() {
        let p = DVec3::new(2.0e7, 0.0, 0.0);
        assert!((ray_ellipsoid(p, DVec3::NEG_X, WGS84.a, WGS84.b).unwrap() - (2.0e7 + WGS84.a)).abs() < 1e-6);
        assert!(ray_ellipsoid(p, DVec3::X, WGS84.a, WGS84.b).is_none());
        assert!(ray_ellipsoid(p, DVec3::Y, WGS84.a, WGS84.b).is_none());
        // grazing the pole: hits the a = b sphere of radius a, misses the WGS84 ellipsoid
        let q = DVec3::new(2.0e7, 0.0, WGS84.b + 10.0);
        assert!(ray_ellipsoid(q, DVec3::NEG_X, WGS84.a, WGS84.b).is_none());
        assert!(ray_ellipsoid(q, DVec3::NEG_X, WGS84.a, WGS84.a).is_some());
    }
}
