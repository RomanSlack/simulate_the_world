//! The published per-frame camera state (spec "Outputs (contract)").

use crate::Ecef;
use crate::dmath::{Fnv64, cos, sin};
use glam::{DMat3, DQuat, DVec3};

/// Scale band from the filtered distance to the nearest surface
/// (ARCHITECTURE.md section 3 thresholds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    B0,
    B1,
    B2,
    B3,
    B4,
    B5,
    B6,
}

impl Band {
    pub fn from_distance(d: f64) -> Band {
        if d >= 200e3 {
            Band::B0
        } else if d >= 10e3 {
            Band::B1
        } else if d >= 1e3 {
            Band::B2
        } else if d >= 100.0 {
            Band::B3
        } else if d >= 1.0 {
            Band::B4
        } else if d >= 1e-3 {
            Band::B5
        } else {
            Band::B6
        }
    }
}

/// Where `d_raw_m` came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistanceSource {
    /// Height above the planet's reference surface (sphere now, WGS84 later).
    Ellipsoid,
    Terrain,
    Hero(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CameraMode {
    Interactive,
    Playback { path_id: String, segment: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraState {
    /// N; sim time t = N / 100 s.
    pub frame_index: u64,
    /// f64 ECEF, metres.
    pub position: Ecef,
    /// Camera-to-ECEF; -Z forward, +Y up.
    pub orientation: DQuat,
    pub fov_y_rad: f32,
    /// `near_plane(d_eff)`: 0.05 d_eff clamped to [1e-7, 50] m.
    pub near_m: f64,
    pub d_raw_m: f64,
    pub d_eff_m: f64,
    pub d_source: DistanceSource,
    /// f64 ECEF, m/s.
    pub velocity: DVec3,
    /// |velocity| / d_eff, 1/s.
    pub v_over_d: f64,
    pub band: Band,
    /// 0..1 inside a band overlap zone. Always 0 for now: ARCHITECTURE.md
    /// section 3 says bands overlap but defines no overlap widths yet.
    pub band_blend: f32,
    pub mode: CameraMode,
}

impl CameraState {
    pub fn speed(&self) -> f64 {
        self.velocity.length()
    }
}

/// FNV-64 over the f64 bit patterns of the pose: frame index, position,
/// orientation, FOV and velocity of every state, in order.
///
/// Distance fields (`d_raw_m`, `d_eff_m`, `near_m`, `v_over_d`) are left out
/// on purpose: they depend on the surface provider (terrain, hero object),
/// whose determinism is that layer's metric. The pose alone is a pure function
/// of the path file and the frame index.
pub fn pose_hash(states: &[CameraState]) -> u64 {
    let mut h = Fnv64::default();
    for s in states {
        h.u64(s.frame_index);
        for v in [s.position.x, s.position.y, s.position.z] {
            h.f64(v);
        }
        for v in [
            s.orientation.x,
            s.orientation.y,
            s.orientation.z,
            s.orientation.w,
        ] {
            h.f64(v);
        }
        h.bytes(&s.fov_y_rad.to_bits().to_le_bytes());
        for v in [s.velocity.x, s.velocity.y, s.velocity.z] {
            h.f64(v);
        }
    }
    h.0
}

/// Unit view direction for heading (radians, clockwise from north), pitch
/// (radians, up positive) in the local frame `enu` (columns E, N, U).
pub fn view_dir(enu: &DMat3, heading: f64, pitch: f64) -> DVec3 {
    let cp = cos(pitch);
    enu.x_axis * (cp * sin(heading)) + enu.y_axis * (cp * cos(heading)) + enu.z_axis * sin(pitch)
}

/// Camera-to-ECEF rotation for heading, pitch, roll (radians; roll positive
/// rolls right, i.e. the right side goes down) in the local frame `enu`.
/// Built from rotation-matrix columns (right, up, back), so it is defined at
/// pitch = +-90 deg too (heading then sets the image rotation).
pub fn orientation(enu: &DMat3, heading: f64, pitch: f64, roll: f64) -> DQuat {
    let f = view_dir(enu, heading, pitch);
    let r0 = enu.x_axis * cos(heading) - enu.y_axis * sin(heading);
    let u0 = r0.cross(f);
    let (sr, cr) = (sin(roll), cos(roll));
    let r = r0 * cr - u0 * sr;
    let u = u0 * cr + r0 * sr;
    DQuat::from_mat3(&DMat3::from_cols(r, u, -f)).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmath::DEG;

    #[test]
    fn level_north_looks_north_with_up_up() {
        let enu = DMat3::from_cols(DVec3::X, DVec3::Y, DVec3::Z);
        let q = orientation(&enu, 0.0, 0.0, 0.0);
        assert!((q * DVec3::NEG_Z - DVec3::Y).length() < 1e-15);
        assert!((q * DVec3::Y - DVec3::Z).length() < 1e-15);
        let q = orientation(&enu, 90.0 * DEG, -90.0 * DEG, 0.0);
        assert!((q * DVec3::NEG_Z - DVec3::NEG_Z).length() < 1e-15);
        let q = orientation(&enu, 0.0, 0.0, 30.0 * DEG);
        assert!((q * DVec3::X).z < 0.0, "roll right lowers the right side");
    }

    #[test]
    fn bands() {
        assert_eq!(Band::from_distance(1e7), Band::B0);
        assert_eq!(Band::from_distance(100.0), Band::B3);
        assert_eq!(Band::from_distance(99.0), Band::B4);
        assert_eq!(Band::from_distance(1e-5), Band::B6);
    }
}
