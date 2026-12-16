//! Interactive flight and deterministic scripted-input replay (`stw.input/1`).
//!
//! Per frame, in this order:
//! 1. apply mouse-look (heading, pitch; roll is kept level to local up),
//! 2. query d_raw at the current position, filter it to d_eff,
//! 3. publish the state for this frame (its near plane uses this frame's d),
//! 4. move by v * dt, v = k * d_eff along the input direction.
//!
//! Distance floor: a step never takes the camera below `D_MIN` (10 um). When
//! |step| <= d_raw - D_MIN the 1-Lipschitz query contract proves it cannot
//! (no extra query). Otherwise the target point is queried and the step is
//! shortened by linear interpolation to land on D_MIN, then checked again;
//! if it still fails the camera does not move this frame. Pure `v = k d`
//! alone does not keep the floor: from 1 m at k = 0.46 it passes 10 um after
//! 25 s, and the spec's `max(d_eff, 10 um)` keeps a non-zero speed there, so
//! without this clamp the camera tunnels through at 0.45 um per frame.

use crate::dmath::DEG;
use crate::speed::SpeedModel;
use crate::state::{Band, CameraMode, CameraState, DistanceSource, orientation};
use crate::surface::SurfaceQuery;
use crate::{D_MIN, DT, Ecef, PlanetShape, near_plane};
use glam::DVec3;
use serde::Deserialize;
use std::sync::Arc;

/// Held input for one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameInput {
    /// Desired motion direction in camera axes (+X right, +Y up, -Z forward).
    /// Normalized internally; zero means hover.
    pub move_dir: DVec3,
    /// Heading and pitch rates, degrees per second.
    pub turn_deg_s: [f64; 2],
}

pub struct InteractiveCamera {
    pub planet: Arc<dyn PlanetShape>,
    pub position: Ecef,
    /// Radians, clockwise from north.
    pub heading: f64,
    /// Radians, up positive, clamped to [-90, 90] deg.
    pub pitch: f64,
    pub fov_y_rad: f64,
    pub speed: SpeedModel,
    pub frame: u64,
}

impl InteractiveCamera {
    pub fn new(
        planet: Arc<dyn PlanetShape>,
        position: Ecef,
        heading: f64,
        pitch: f64,
        k: f64,
    ) -> Self {
        InteractiveCamera {
            planet,
            position,
            heading,
            pitch,
            fov_y_rad: 60.0 * DEG,
            speed: SpeedModel::new(k),
            frame: 0,
        }
    }

    fn query(&self, surface: &dyn SurfaceQuery, p: Ecef) -> (f64, DistanceSource) {
        surface
            .distance(p)
            .unwrap_or((self.planet.height(p), DistanceSource::Ellipsoid))
    }

    /// Advance one frame; returns the state of the frame just begun.
    pub fn step(&mut self, input: &FrameInput, surface: &dyn SurfaceQuery) -> CameraState {
        self.heading += input.turn_deg_s[0] * DEG * DT;
        self.pitch = (self.pitch + input.turn_deg_s[1] * DEG * DT).clamp(-90.0 * DEG, 90.0 * DEG);
        let enu = self.planet.enu_basis(self.position);
        let q = orientation(&enu, self.heading, self.pitch, 0.0);

        let (d_raw, d_source) = self.query(surface, self.position);
        let d_eff = self.speed.update(d_raw);
        let speed = self.speed.speed(d_eff);

        let dir = if input.move_dir == DVec3::ZERO {
            DVec3::ZERO
        } else {
            q * input.move_dir.normalize()
        };
        let mut velocity = dir * speed;
        let margin = d_raw - D_MIN;
        if (velocity * DT).length() > margin {
            let (d1, _) = self.query(surface, self.position + velocity * DT);
            if d1 < D_MIN {
                // Linear estimate of the fraction that lands on D_MIN.
                let s = if d_raw > d1 {
                    (margin / (d_raw - d1)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                velocity *= s;
                if s > 0.0 && self.query(surface, self.position + velocity * DT).0 < D_MIN {
                    velocity = DVec3::ZERO;
                }
            }
        }
        let step = velocity * DT;
        let state = CameraState {
            frame_index: self.frame,
            position: self.position,
            orientation: q,
            fov_y_rad: self.fov_y_rad as f32,
            near_m: near_plane(d_eff),
            d_raw_m: d_raw,
            d_eff_m: d_eff,
            d_source,
            velocity,
            v_over_d: velocity.length() / d_eff,
            band: Band::from_distance(d_eff),
            band_blend: 0.0,
            mode: CameraMode::Interactive,
        };
        self.position += step;
        self.frame += 1;
        state
    }
}

/// `stw.input/1`: deterministic scripted input. Events set held input from
/// their frame on, until a later event changes it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct InputScript {
    pub format: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Which surface the script expects (resolved by the runner), e.g.
    /// `stand-in/wasatch-cliff`.
    pub surface: String,
    pub frames: u64,
    pub start: InputStart,
    #[serde(default)]
    pub event: Vec<InputEvent>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct InputStart {
    /// [lat_deg, lon_deg, h_m] above the planet's reference surface.
    pub position: [f64; 3],
    pub heading_deg: f64,
    pub pitch_deg: f64,
    pub k: f64,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct InputEvent {
    pub frame: u64,
    pub move_dir: Option<[f64; 3]>,
    pub turn_deg_s: Option<[f64; 2]>,
    pub k: Option<f64>,
}

pub const INPUT_FORMAT: &str = "stw.input/1";

impl InputScript {
    pub fn parse(text: &str) -> Result<InputScript, String> {
        let s: InputScript = toml::from_str(text).map_err(|e| format!("stw.input/1: {e}"))?;
        if s.format != INPUT_FORMAT {
            return Err(format!("stw.input/1: format is {:?}", s.format));
        }
        if s.event.windows(2).any(|w| w[1].frame < w[0].frame) {
            return Err("stw.input/1: events must be in frame order".into());
        }
        Ok(s)
    }

    /// Replay the whole script. Pure function of (script, planet, surface).
    pub fn replay(
        &self,
        planet: Arc<dyn PlanetShape>,
        surface: &dyn SurfaceQuery,
    ) -> Vec<CameraState> {
        let st = &self.start;
        let p = planet.geodetic_to_ecef(st.position[0] * DEG, st.position[1] * DEG, st.position[2]);
        let mut cam =
            InteractiveCamera::new(planet, p, st.heading_deg * DEG, st.pitch_deg * DEG, st.k);
        let mut input = FrameInput::default();
        let mut next = 0;
        let mut out = Vec::with_capacity(self.frames as usize);
        for n in 0..self.frames {
            while next < self.event.len() && self.event[next].frame == n {
                let e = &self.event[next];
                if let Some(m) = e.move_dir {
                    input.move_dir = DVec3::from_array(m);
                }
                if let Some(t) = e.turn_deg_s {
                    input.turn_deg_s = t;
                }
                if let Some(k) = e.k {
                    cam.speed.set_k_target(k);
                }
                next += 1;
            }
            out.push(cam.step(&input, surface));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sphere;
    use crate::speed::{K_DEFAULT, R_MAX};
    use crate::surface::FlatTerrain;

    /// Drive straight at a surface for 60 s: d never goes below 10 um, at the
    /// default rate and at the cap.
    #[test]
    fn never_below_floor() {
        for k in [K_DEFAULT, R_MAX] {
            let planet: Arc<dyn PlanetShape> = Arc::new(Sphere::EARTH);
            let ground = FlatTerrain {
                planet: planet.clone(),
                elevation_m: 1300.0,
            };
            let p = planet.geodetic_to_ecef(40.7 * DEG, -111.96 * DEG, 1301.0);
            let mut cam = InteractiveCamera::new(planet.clone(), p, 0.0, -90.0 * DEG, k);
            let input = FrameInput {
                move_dir: DVec3::NEG_Z,
                turn_deg_s: [0.0, 0.0],
            };
            let mut min_d = f64::INFINITY;
            for _ in 0..6000 {
                let s = cam.step(&input, &ground);
                min_d = min_d.min(s.d_raw_m);
                assert!(s.v_over_d <= R_MAX * (1.0 + 1e-12)); // rounding of |q * dir|
            }
            let end = ground.distance(cam.position).unwrap().0;
            min_d = min_d.min(end);
            assert!(min_d >= D_MIN, "k = {k}: reached {min_d:e} m");
            // It does get there: within one frame's step (k dt = 4.5%) of the
            // floor at the cap. The interpolated landing can round to just
            // under D_MIN (ECEF f64 spacing is 0.93 nm), and then it holds.
            if k == R_MAX {
                assert!(
                    min_d < D_MIN * (1.0 + R_MAX * DT),
                    "k = {k}: stalled at {min_d:e} m"
                );
            }
        }
    }

    #[test]
    fn can_leave_the_floor() {
        let planet: Arc<dyn PlanetShape> = Arc::new(Sphere::EARTH);
        let ground = FlatTerrain {
            planet: planet.clone(),
            elevation_m: 0.0,
        };
        let p = planet.geodetic_to_ecef(0.0, 0.0, D_MIN);
        let mut cam = InteractiveCamera::new(planet, p, 0.0, 90.0 * DEG, R_MAX);
        let input = FrameInput {
            move_dir: DVec3::NEG_Z,
            turn_deg_s: [0.0, 0.0],
        };
        for _ in 0..500 {
            cam.step(&input, &ground);
        }
        assert!(ground.distance(cam.position).unwrap().0 > 1e-3);
    }
}
