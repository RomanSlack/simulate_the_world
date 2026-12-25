//! Predicted poses for streaming prefetch (spec "Outputs", `CameraPrediction`;
//! `flight-camera-0005`).
//!
//! - **Playback** ([`PathPrediction`]): exact. Frame N + n is a pure function
//!   of (path file, N + n), so the prediction is the path itself.
//! - **Interactive** ([`LogRatePredictor`]): constant velocity in log distance.
//!   Under held input the speed model gives `v = k d` along a fixed direction,
//!   so the camera's distance changes at a constant *log* rate and every
//!   velocity component scales with it: with `r = d ln(d) / dt` (from the last
//!   two published distances) and the current velocity `v0`,
//!   `d(t) = d0 e^(r t)`, `v(t) = v0 e^(r t)` and
//!   `p(t) = p0 + v0 (e^(r t) - 1) / r` (`p0 + v0 t` when r = 0).
//!   Orientation continues at the last frame's angular velocity (the last
//!   frame-to-frame rotation applied n more times).
//!
//! Only IEEE operations and `dmath` (pure-Rust libm), so predictions are as
//! deterministic as the poses they extrapolate.

use crate::dmath::{exp, ln};
use crate::path::{PathFile, evaluate_path_with};
use crate::state::{Band, CameraState};
use crate::surface::SurfaceQuery;
use crate::{D_MIN, DT, near_plane};
use glam::DQuat;

/// Longest supported horizon, frames (0.6 s).
pub const MAX_FRAMES_AHEAD: u32 = 60;

pub trait CameraPrediction {
    /// Predicted pose at `frame_index + frames_ahead` (1..=60). Exact in
    /// playback, constant-velocity-in-log-distance extrapolation in
    /// interactive mode.
    fn predict(&self, frames_ahead: u32) -> CameraState;
}

/// Exact prediction in playback: the path evaluated at a later frame.
pub struct PathPrediction<'a> {
    pub path: &'a PathFile,
    pub surface: &'a dyn SurfaceQuery,
    /// The current frame.
    pub frame: u64,
}

impl CameraPrediction for PathPrediction<'_> {
    fn predict(&self, frames_ahead: u32) -> CameraState {
        evaluate_path_with(self.path, self.frame + frames_ahead as u64, self.surface)
    }
}

/// Interactive-mode predictor. Feed it every published state with
/// [`LogRatePredictor::update`]; it keeps only the last one and the rates.
#[derive(Clone, Debug)]
pub struct LogRatePredictor {
    cur: Option<CameraState>,
    /// d ln(d) / dt, 1/s.
    log_rate: f64,
    /// Rotation from the previous frame's orientation to the current one.
    spin: DQuat,
}

impl Default for LogRatePredictor {
    fn default() -> Self {
        LogRatePredictor {
            cur: None,
            log_rate: 0.0,
            spin: DQuat::IDENTITY,
        }
    }
}

impl LogRatePredictor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the state published for the current frame.
    pub fn update(&mut self, s: &CameraState) {
        if let Some(prev) = &self.cur {
            let frames = s.frame_index.saturating_sub(prev.frame_index).max(1) as f64;
            let moved = s.position.distance(prev.position);
            if moved > prev.d_eff_m + 2.0 * prev.speed() * frames * DT {
                // A jump, not flight: its rates would throw every prediction off.
                *self = Self::new();
            } else {
                self.log_rate = ln(s.d_eff_m / prev.d_eff_m) / (frames * DT);
                let mut q = s.orientation * prev.orientation.conjugate();
                if q.w < 0.0 {
                    q = -q; // shortest arc
                }
                self.spin = q;
            }
        }
        self.cur = Some(s.clone());
    }

    /// d ln(d) / dt estimated from the last two states, 1/s.
    pub fn log_rate(&self) -> f64 {
        self.log_rate
    }
}

impl CameraPrediction for LogRatePredictor {
    fn predict(&self, frames_ahead: u32) -> CameraState {
        let s = self
            .cur
            .as_ref()
            .expect("LogRatePredictor::predict before any update");
        let n = frames_ahead.clamp(1, MAX_FRAMES_AHEAD);
        let t = n as f64 * DT;
        let rt = self.log_rate * t;
        let growth = exp(rt);
        // (e^(r t) - 1) / r, with the series near r = 0 to avoid cancellation.
        let span = if rt.abs() < 1e-4 {
            t * (1.0 + rt * (0.5 + rt / 6.0))
        } else {
            (growth - 1.0) / self.log_rate
        };
        let mut q = s.orientation;
        for _ in 0..n {
            q = self.spin * q;
        }
        let d = (s.d_eff_m * growth).max(D_MIN);
        let velocity = s.velocity * growth;
        CameraState {
            frame_index: s.frame_index + n as u64,
            position: s.position + s.velocity * span,
            orientation: q.normalize(),
            fov_y_rad: s.fov_y_rad,
            near_m: near_plane(d),
            d_raw_m: s.d_raw_m * growth,
            d_eff_m: d,
            d_source: s.d_source,
            velocity,
            v_over_d: velocity.length() / d,
            band: Band::from_distance(d),
            band_blend: 0.0,
            mode: s.mode.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CameraMode, DistanceSource};
    use glam::DVec3;

    fn state(n: u64, p: DVec3, v: DVec3, d: f64, q: DQuat) -> CameraState {
        CameraState {
            frame_index: n,
            position: p,
            orientation: q,
            fov_y_rad: 1.0,
            near_m: near_plane(d),
            d_raw_m: d,
            d_eff_m: d,
            d_source: DistanceSource::Terrain,
            velocity: v,
            v_over_d: v.length() / d,
            band: Band::from_distance(d),
            band_blend: 0.0,
            mode: CameraMode::Interactive,
        }
    }

    /// Held input under v = k d: straight descent at a constant log rate and a
    /// constant turn rate is predicted to rounding.
    #[test]
    fn exact_for_constant_log_rate() {
        let (r, d0) = (-0.46, 1000.0);
        let v0 = DVec3::new(300.0, 0.0, r * d0);
        let spin = DQuat::from_rotation_y(0.002);
        let at = |n: u64| {
            let t = n as f64 * DT;
            let g = exp(r * t);
            let p = DVec3::new(0.0, 0.0, d0) + v0 * ((g - 1.0) / r);
            let mut q = DQuat::IDENTITY;
            for _ in 0..n {
                q = spin * q;
            }
            state(n, p, v0 * g, d0 * g, q)
        };
        let mut pr = LogRatePredictor::new();
        pr.update(&at(9));
        pr.update(&at(10));
        let got = pr.predict(20);
        let want = at(30);
        assert!((got.position - want.position).length() < 1e-9 * want.d_eff_m);
        assert!((got.d_eff_m / want.d_eff_m - 1.0).abs() < 1e-12);
        assert!((got.velocity - want.velocity).length() < 1e-9);
        assert!(got.orientation.angle_between(want.orientation) < 1e-12);
    }

    /// A jump from orbit to a hover over the valley: what is asked for next is there, not
    /// what the jump would lead to if it went on.
    #[test]
    fn a_jump_leaves_no_rates_behind() {
        let far = state(1, DVec3::new(0.0, 0.0, 1e7), DVec3::ZERO, 1e7, DQuat::IDENTITY);
        let turned = DQuat::from_rotation_y(1.0);
        let here = state(2, DVec3::new(9e6, 0.0, 2.0), DVec3::X, 2.0, turned);
        let mut pr = LogRatePredictor::new();
        pr.update(&far);
        pr.update(&here);
        let p = pr.predict(20);
        assert_eq!(p.d_eff_m, 2.0);
        assert!((p.position - here.position).length() < 0.2001);
        assert!(p.orientation.angle_between(turned) < 1e-7);
    }

    #[test]
    fn playback_is_the_path() {
        let text = include_str!("../testdata/dive-orbit-to-valley.path.toml");
        let path = PathFile::parse(text).unwrap();
        let surface = crate::surface::PlanetHeight(path.planet().clone());
        let pp = PathPrediction {
            path: &path,
            surface: &surface,
            frame: 1500,
        };
        assert_eq!(pp.predict(20), crate::evaluate_path(&path, 1520));
    }
}
