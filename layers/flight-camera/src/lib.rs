//! `stw-flight-camera`: the viewpoint from orbit to micrometres.
//!
//! - [`CameraState`]: the one camera state published per frame (f64 pose, FOV,
//!   near plane, distance to surface, velocity, `v / d`, band).
//! - [`path`]: the `stw.path/1` format and its deterministic evaluator
//!   ([`evaluate_path`]), so the bench replays golden paths bit-exactly.
//! - [`speed`] and [`interactive`]: the speed model `v = k d` with a cap on
//!   `v / d` (R_max = 4.47 /s) and scripted input replay.
//!
//! Determinism: every pose is a pure function of (file bytes, frame index).
//! Only IEEE-754 `+ - * / sqrt` and the pure-Rust `libm` crate are used for
//! f64 math (no platform libm, no `mul_add`), so results are bit-identical on
//! any machine. See [`dmath`].
//!
//! Spec: `layers/flight-camera/README.md`.

pub mod dmath;
pub mod interactive;
pub mod path;
pub mod planet;
pub mod predict;
pub mod speed;
pub mod state;
pub mod surface;

pub use path::{PathError, PathFile, evaluate_path, evaluate_path_with};
pub use planet::{PlanetShape, Sphere, Wgs84};
pub use predict::{CameraPrediction, LogRatePredictor, PathPrediction};
pub use state::{Band, CameraMode, CameraState, DistanceSource, pose_hash};
pub use surface::SurfaceQuery;

/// World position: f64 ECEF metres. Local stand-in for `stw_core_coords::Ecef`
/// (same definition, `DVec3`); switch to the core-coords type when that crate
/// is on main.
pub type Ecef = glam::DVec3;

/// Simulation frames per second: frame N is at t = N / 100 s (research 04
/// section 4, ARCHITECTURE.md section 1).
pub const FPS: u32 = 100;

/// Fixed simulation step, seconds.
pub const DT: f64 = 0.01;

/// Distance floor, metres: bottom of B6 (10 um).
pub const D_MIN: f64 = 1e-5;

/// Sim time of frame `n`, seconds. Division is correctly rounded, so this is
/// bit-identical everywhere.
pub fn frame_time(n: u64) -> f64 {
    n as f64 / FPS as f64
}

/// Near plane for reversed-Z: 5% of the distance to the nearest surface,
/// clamped to [1e-7 m, 50 m]. Mirrors `stw_core_coords::near_plane`
/// (core-coords owns the depth policy); switch to it when it is on main.
pub fn near_plane(d_nearest: f64) -> f64 {
    (0.05 * d_nearest).clamp(1e-7, 50.0)
}
