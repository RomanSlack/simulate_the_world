//! Camera control through flight-camera's published API: golden-path playback
//! (`evaluate_path_with`, a pure function of the frame index) and interactive flight
//! (`InteractiveCamera`, fixed 10 ms steps, `v = k d`).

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
        }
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
            Mode::Fly => self.mode = Mode::Playback,
        }
        self.acc = 0.0;
    }

    /// Camera for the next frame, with the simulated time it covers. `None` when the
    /// path has ended and the controller does not loop.
    pub fn next(&mut self, wall_dt_s: f64, surface: &dyn SurfaceQuery) -> Option<(CameraState, f64)> {
        let out = match self.mode {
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
                cam.heading += (dx * 0.12).to_radians();
                cam.pitch = (cam.pitch - (dy * 0.12).to_radians()).clamp(-89.9f64.to_radians(), 89.9f64.to_radians());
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
                // Real time: as many fixed 10 ms steps as wall time allows (at most 10).
                self.acc += wall_dt_s.min(0.1);
                let n = ((self.acc / DT).floor() as u32).clamp(1, 10);
                self.acc = (self.acc - n as f64 * DT).max(0.0);
                let mut cs = cam.step(&input, surface);
                for _ in 1..n {
                    cs = cam.step(&input, surface);
                }
                (cs, n as f64 * DT)
            }
        };
        self.last = Some(out.0.clone());
        Some(out)
    }
}
