//! Camera control through flight-camera's published API: golden-path playback
//! (`evaluate_path_with`, a pure function of the frame index) and interactive flight
//! (`InteractiveCamera`, fixed 10 ms steps, `v = k d`).
//!
//! Timing (render-core-0011): flight runs a fixed-step accumulator on wall time and
//! draws the state interpolated between the last two 10 ms steps, so the image moves
//! at the camera's speed at any frame rate. Windowed playback does the same with path
//! time (`realtime`): path frames are 10 ms apart and the drawn pose is interpolated
//! between the two around the wall-clock path time. Headless runs keep one path frame
//! per rendered frame (deterministic stills, recordings and timing runs).

use std::sync::Arc;

use glam::DVec3;
use stw_flight_camera::interactive::{FrameInput, InteractiveCamera};
use stw_flight_camera::{CameraState, DT, PathFile, PlanetShape, SurfaceQuery, Wgs84, evaluate_path_with};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Playback,
    Fly,
}

/// Keys and mouse held this frame (filled by the window loop).
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub turn_left: bool,
    pub turn_right: bool,
    pub turn_up: bool,
    pub turn_down: bool,
    /// Walk mode: Shift runs.
    pub run: bool,
}

pub struct Controller {
    pub mode: Mode,
    pub path: PathFile,
    /// Next path frame to show.
    pub path_frame: u64,
    pub first_frame: u64,
    pub end_frame: u64,
    pub step: u64,
    pub looping: bool,
    pub paused: bool,
    pub fly: Option<InteractiveCamera>,
    pub held: Held,
    /// Mouse-look delta accumulated since the last frame, pixels.
    pub mouse: (f64, f64),
    pub scroll: i32,
    acc: f64,
    pub last: Option<CameraState>,
    /// Playback follows the wall clock (windowed) instead of one path frame per
    /// rendered frame (headless).
    pub realtime: bool,
    /// Path time in path frames (realtime playback).
    path_t: f64,
    /// The two latest 10 ms flight steps (previous, current).
    steps: Option<(CameraState, CameraState)>,
    /// Recently evaluated path frames (realtime playback evaluates two per frame).
    cache: Vec<(u64, CameraState)>,
    /// Walk mode (Valley View, valley-view-0001): eye height above the ground in metres.
    /// Flight then moves horizontally at walking speed and follows the terrain.
    pub walk: Option<f64>,
}

/// Walking and running speeds (m/s): typical adult gait 1.4 m/s, a jog 4 m/s.
pub const WALK_M_S: f64 = 1.4;
pub const RUN_M_S: f64 = 4.0;

/// Mouse look sensitivity: degrees of turn per raw mouse count.
pub const MOUSE_DEG_PER_COUNT: f64 = 0.12;

/// Standing eye height above the ground (m).
pub const EYE_M: f64 = 1.7;

/// One fixed 10 ms step. Flight: `InteractiveCamera::step`. Walk: move horizontally in the
/// local east-north plane at `speed`, then put the eye `eye` metres above the terrain at
/// the new spot (vertical distance from `surface`), and let the camera build its state
/// there with no further motion.
fn step_once(
    cam: &mut InteractiveCamera,
    input: &FrameInput,
    walk: Option<(f64, f64)>,
    surface: &dyn SurfaceQuery,
) -> CameraState {
    let Some((eye, speed)) = walk else {
        return cam.step(input, surface);
    };
    let enu = cam.planet.enu_basis(cam.position);
    let (e, n, u) = (enu.x_axis, enu.y_axis, enu.z_axis);
    let (sh, ch) = cam.heading.sin_cos();
    let fwd = n * ch + e * sh;
    let right = e * ch - n * sh;
    // move_dir is in camera axes: +X right, -Z forward.
    let m = fwd * -input.move_dir.z + right * input.move_dir.x;
    let mut p = cam.position;
    if m.length_squared() > 0.0 {
        p += m.normalize() * speed * DT;
    }
    if let Some((d, _)) = surface.distance(p) {
        p += u * (eye - d);
    }
    cam.position = p;
    let still = FrameInput { move_dir: DVec3::ZERO, turn_deg_s: input.turn_deg_s };
    cam.step(&still, surface)
}

/// Most fixed steps taken in one rendered frame (0.25 s); time beyond it is dropped.
const MAX_STEPS: u32 = 25;

/// `a` to `b` at `t` in 0..1: position, orientation, distances, velocity and field of
/// view interpolated; discrete fields from `b`.
pub fn lerp_state(a: &CameraState, b: &CameraState, t: f64) -> CameraState {
    let l = |x: f64, y: f64| x + (y - x) * t;
    let mut s = b.clone();
    s.position = a.position.lerp(b.position, t);
    s.orientation = a.orientation.slerp(b.orientation, t);
    s.fov_y_rad = l(a.fov_y_rad as f64, b.fov_y_rad as f64) as f32;
    s.near_m = l(a.near_m, b.near_m);
    s.d_raw_m = l(a.d_raw_m, b.d_raw_m);
    s.d_eff_m = l(a.d_eff_m, b.d_eff_m);
    s.velocity = a.velocity.lerp(b.velocity, t);
    s.v_over_d = l(a.v_over_d, b.v_over_d);
    s
}

/// Heading (clockwise from north) and pitch of a camera orientation at `pos`.
pub fn heading_pitch(cs: &CameraState) -> (f64, f64) {
    let enu = Wgs84.enu_basis(cs.position);
    let f = cs.orientation * -DVec3::Z;
    let (e, n, u) = (f.dot(enu.x_axis), f.dot(enu.y_axis), f.dot(enu.z_axis));
    (e.atan2(n), u.clamp(-1.0, 1.0).asin())
}

impl Controller {
    pub fn new(path: PathFile, first: u64, end: u64, step: u64, looping: bool) -> Self {
        Controller {
            mode: Mode::Playback,
            path,
            path_frame: first,
            first_frame: first,
            end_frame: end,
            step: step.max(1),
            looping,
            paused: false,
            fly: None,
            held: Held::default(),
            mouse: (0.0, 0.0),
            scroll: 0,
            acc: 0.0,
            last: None,
            realtime: false,
            path_t: first as f64,
            steps: None,
            cache: Vec::new(),
            walk: None,
        }
    }

    fn eval(&mut self, frame: u64, surface: &dyn SurfaceQuery) -> CameraState {
        if let Some((_, cs)) = self.cache.iter().find(|(f, _)| *f == frame) {
            return cs.clone();
        }
        let cs = evaluate_path_with(&self.path, frame, surface);
        if self.cache.len() >= 3 {
            self.cache.remove(0);
        }
        self.cache.push((frame, cs.clone()));
        cs
    }

    /// Switches to interactive flight from the current pose (or back to playback).
    pub fn toggle_mode(&mut self) {
        match self.mode {
            Mode::Playback => {
                if let Some(cs) = &self.last {
                    let (h, p) = heading_pitch(cs);
                    // k = 0.46 /s: one decade of distance per 5 s, the Dive's rate.
                    self.fly = Some(InteractiveCamera::new(Arc::new(Wgs84), cs.position, h, p, 0.46));
                    self.mode = Mode::Fly;
                }
            }
            Mode::Fly => {
                self.mode = Mode::Playback;
                self.path_t = self.path_frame as f64;
            }
        }
        self.acc = 0.0;
        self.steps = None;
    }

    /// Camera for the next frame, with the simulated time it covers. `None` when the
    /// path has ended and the controller does not loop.
    pub fn next(&mut self, wall_dt_s: f64, surface: &dyn SurfaceQuery) -> Option<(CameraState, f64)> {
        let out = match self.mode {
            Mode::Playback if self.realtime => {
                let last = self.end_frame.saturating_sub(1).max(self.first_frame);
                if !self.paused {
                    self.path_t += wall_dt_s.min(0.25) / DT * self.step as f64;
                }
                if self.path_t >= last as f64 {
                    if !self.looping {
                        return None;
                    }
                    self.path_t = self.first_frame as f64;
                    self.cache.clear();
                }
                let i = self.path_t.floor() as u64;
                self.path_frame = i;
                let a = self.eval(i, surface);
                let b = self.eval((i + 1).min(last), surface);
                (lerp_state(&a, &b, self.path_t - i as f64), wall_dt_s.min(0.25))
            }
            Mode::Playback => {
                if self.path_frame >= self.end_frame {
                    if !self.looping {
                        return None;
                    }
                    self.path_frame = self.first_frame;
                }
                let cs = evaluate_path_with(&self.path, self.path_frame, surface);
                // Paused frames still advance time for exposure adaptation.
                let dt = self.step as f64 * DT;
                if !self.paused {
                    self.path_frame += self.step;
                }
                (cs, dt)
            }
            Mode::Fly => {
                let cam = self.fly.as_mut().expect("fly camera");
                let (dx, dy) = std::mem::take(&mut self.mouse);
                cam.heading += (dx * MOUSE_DEG_PER_COUNT).to_radians();
                cam.pitch = (cam.pitch - (dy * MOUSE_DEG_PER_COUNT).to_radians()).clamp(-89.9f64.to_radians(), 89.9f64.to_radians());
                let s = std::mem::take(&mut self.scroll);
                if s != 0 {
                    cam.speed.scroll(s);
                }
                let h = self.held;
                let axis = |a: bool, b: bool| (a as i32 - b as i32) as f64;
                let input = FrameInput {
                    move_dir: DVec3::new(axis(h.right, h.left), axis(h.up, h.down), axis(h.back, h.forward)),
                    turn_deg_s: [axis(h.turn_right, h.turn_left) * 60.0, axis(h.turn_up, h.turn_down) * 45.0],
                };
                // Fixed 10 ms steps on wall time; the drawn pose is interpolated between
                // the last two steps by the time left over (Fiedler, "Fix your timestep").
                let dt = wall_dt_s.min(0.25);
                self.acc += dt;
                let walk = self.walk.map(|eye| (eye, if h.run { RUN_M_S } else { WALK_M_S }));
                let (mut prev, mut cur) = match self.steps.take() {
                    Some(p) => p,
                    None => {
                        let s = step_once(cam, &input, walk, surface);
                        (s.clone(), s)
                    }
                };
                let mut n = 0;
                while self.acc >= DT && n < MAX_STEPS {
                    prev = cur;
                    cur = step_once(cam, &input, walk, surface);
                    self.acc -= DT;
                    n += 1;
                }
                self.acc = self.acc.min(DT);
                let cs = lerp_state(&prev, &cur, (self.acc / DT).min(1.0));
                self.steps = Some((prev, cur));
                (cs, dt)
            }
        };
        self.last = Some(out.0.clone());
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_flight_camera::surface::PlanetHeight;

    const PATH: &str = r#"format = "stw.path/1"
name = "hold"
planet = "wgs84"
description = "test"

[[segment]]
kind = "orbit"
name = "hold"

[[segment.key]]
t = 0.0
target = [40.6, -111.7, 3000.0]
range_m = 1000.0
heading_deg = 90.0
pitch_deg = -10.0
roll_deg = 0.0
fov_y_deg = 60.0

[[segment.key]]
t = 1.0
target = [40.6, -111.7, 3000.0]
range_m = 100.0
heading_deg = 90.0
pitch_deg = -10.0
roll_deg = 0.0
fov_y_deg = 60.0
"#;

    fn controller() -> Controller {
        let planet = stw_flight_camera::planet::by_name("wgs84").unwrap();
        let path = PathFile::parse_with_planet(PATH, planet).unwrap();
        let end = path.frame_count();
        Controller::new(path, 0, end, 1, false)
    }

    /// Image motion must follow wall time at any frame rate: displacement per rendered
    /// frame / (speed x frame time) stays 1 while frame times jump between 1 and 16 ms.
    /// The old code took at least one 10 ms step per frame (7x too fast at 1.4 ms).
    #[test]
    fn flight_moves_with_wall_time_at_any_frame_rate() {
        let surface = PlanetHeight(Arc::new(Wgs84));
        let mut c = controller();
        let p = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 2_000.0);
        c.fly = Some(InteractiveCamera::new(Arc::new(Wgs84), p, 0.5, 0.0, 0.46));
        c.mode = Mode::Fly;
        c.held.forward = true;
        let dts = [0.001, 0.0014, 0.016, 0.004, 0.0167, 0.001, 0.009, 0.0123];
        let mut prev = c.next(0.0, &surface).unwrap().0;
        for i in 0..400 {
            let dt = dts[i % dts.len()];
            let cs = c.next(dt, &surface).unwrap().0;
            if i > 20 {
                let r = (cs.position - prev.position).length() / (cs.speed() * dt);
                assert!((r - 1.0).abs() < 0.02, "frame {i} dt {dt}: r {r}");
            }
            prev = cs;
        }
    }

    /// Windowed playback runs at 100 path frames per wall second, whatever the frame rate.
    #[test]
    fn realtime_playback_follows_the_wall_clock() {
        let surface = PlanetHeight(Arc::new(Wgs84));
        let mut c = controller();
        c.realtime = true;
        let mut t = 0.0;
        for i in 0..200 {
            let dt = if i % 2 == 0 { 0.001 } else { 0.004 };
            t += dt;
            c.next(dt, &surface).unwrap();
        }
        assert_eq!(c.path_frame, (t / DT).floor() as u64);
    }
}
