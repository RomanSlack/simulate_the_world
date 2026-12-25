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
//!
//! Interactive movement (valley-view-0002) is a first-person game controller, not
//! flight-camera's `v = k d`: on foot (`walk`), Quake/Source-style ground acceleration and
//! friction, gravity, jump, terrain following that snaps up and down steps (never blocked
//! by terrain) with the eye smoothed over them; flying, a speed setting (wheel) with boost
//! and smooth acceleration, optionally proportional to height. Mouse look is raw counts
//! times a sensitivity, applied to the drawn frame directly (no step interpolation).

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use glam::DVec3;
use stw_flight_camera::interactive::{FrameInput, InteractiveCamera};
use stw_flight_camera::speed::SpeedModel;
use stw_flight_camera::{CameraState, DT, PathFile, PlanetShape, SurfaceQuery, Wgs84, evaluate_path_with, near_plane};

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
    /// Shift: sprint on foot, speed boost flying.
    pub run: bool,
    /// Ctrl: walk on foot, slow flying.
    pub slow: bool,
    /// Space: jump on foot, up flying.
    pub jump: bool,
}

/// Movement state of the interactive camera (ECEF velocity, on the ground or not, feet and
/// drawn eye heights above the ellipsoid).
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    pub plane: Option<Plane>,
    pub creative: bool,
    pub vel: DVec3,
    pub grounded: bool,
    crouch: f64,
    step_phase: f64,
    feet_h: f64,
    eye_h: f64,
    init: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub speed: f64,
    pub throttle: f64,
    bank: f64,
    gaze: (f64, f64),
}

impl Plane {
    pub fn target_speed(self, boost: bool) -> f64 {
        if boost { (self.throttle * 4.).min(600.) } else { self.throttle }
    }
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
    /// Heading, pitch and bank turned by the latest flight step (radians).
    turned: [f64; 3],
    /// Recently evaluated path frames (realtime playback evaluates two per frame).
    cache: Vec<(u64, CameraState)>,
    /// Walk mode (Valley View): eye height above the ground in metres. None: flying.
    pub walk: Option<f64>,
    pub body: Body,
    /// Flying speed setting (m/s; mouse wheel x 1.5 per notch).
    pub fly_speed: f64,
    pub creative_speed: f64,
    space_tap: Option<f64>,
    /// Flying speed grows with height above ground (at least half the height per second).
    pub fly_auto: bool,
    /// Mouse look: degrees per raw mouse count.
    pub sens: f64,
}

/// Speeds on foot (m/s), from human gait data: walk 1.4 (preferred walking speed), jog
/// 3.5, sprint 6.5 (recreational runners' sprint; elite sprinters reach 10 to 12).
/// Default is the jog (a game's "run"), Shift sprints, Ctrl walks.
pub const WALK_M_S: f64 = 1.4;
pub const JOG_M_S: f64 = 3.5;
pub const SPRINT_M_S: f64 = 6.5;

/// Mouse look sensitivity: degrees per raw mouse count (Source's 0.022 x sensitivity 3).
pub const MOUSE_DEG_PER_COUNT: f64 = 0.066;

/// Standing eye height above the ground (m).
pub const EYE_M: f64 = 1.7;

/// Ground movement (Quake/Source `PM_Friction` and `PM_Accelerate` in metres): friction
/// 6 /s, speeds below 1.5 m/s braked as if at 1.5 (a jog stops in 0.3 s, a sprint in 0.45 s), acceleration
/// 10 x wish speed per second (a jog in about 0.25 s); 1.5 in the air.
const FRICTION: f64 = 6.0;
const STOP_SPEED: f64 = 1.5;
const ACCEL: f64 = 10.0;
const AIR_ACCEL: f64 = 1.5;
const GRAVITY: f64 = 9.81;
/// Jump take-off speed (m/s): a 0.55 m jump.
const JUMP_M_S: f64 = 3.3;
/// Ground dropping away more than this in one 10 ms step leaves the feet in the air (a
/// ledge); smaller drops and any rise are followed (steps, slopes, never blocked).
const STEP_M: f64 = 0.6;
/// Time constant of the eye following the feet over steps and terrain roughness (s).
const EYE_TAU_S: f64 = 0.06;
/// Flying: time constant of the velocity approaching the wanted one (s), lowest height
/// above ground (m), speed range (m/s).
const FLY_TAU_S: f64 = 0.12;
const FLY_MIN_D: f64 = 0.5;
/// Steepest look up or down (radians).
const MAX_PITCH: f64 = 89.0 * std::f64::consts::PI / 180.0;
pub const FLY_SPEED_RANGE: (f64, f64) = (1.0, 3_000.0);

/// Quake's PM_Accelerate: add speed along `wish` up to `wish_speed`.
fn accelerate(v: DVec3, wish: DVec3, wish_speed: f64, accel: f64) -> DVec3 {
    let add = wish_speed - v.dot(wish);
    if add <= 0.0 {
        return v;
    }
    v + wish * (accel * wish_speed * DT).min(add)
}

/// Height of the ground above the ellipsoid at `p`'s latitude and longitude.
fn ground_h(p: DVec3, surface: &dyn SurfaceQuery) -> f64 {
    let (_, _, h) = stw_planet_shape::ecef_to_geodetic(p);
    surface.distance(p).map_or(0.0, |(d, _)| h - d)
}

/// `heading` at `from`, as the heading of the same direction at the nearby point `to`:
/// north turns under a moving camera, by half a turn when it crosses a pole.
fn carry_heading(heading: f64, from: DVec3, to: DVec3) -> f64 {
    let (a, b) = (Wgs84.enu_basis(from), Wgs84.enu_basis(to));
    let f = a.y_axis * heading.cos() + a.x_axis * heading.sin();
    f.dot(b.x_axis).atan2(f.dot(b.y_axis))
}

/// One fixed 10 ms step of the interactive camera: moves `cam.position` by the body's
/// physics, then lets `InteractiveCamera` build the frame's state (turn rates, near plane,
/// distance) with no motion of its own.
fn step_once(cam: &mut InteractiveCamera, body: &mut Body, h: &Held, walk: Option<f64>, fly: (f64, bool), turn: [f64; 2], surface: &dyn SurfaceQuery) -> CameraState {
    let axis = |a: bool, b: bool| (a as i32 - b as i32) as f64;
    let from = cam.position;
    let enu = cam.planet.enu_basis(from);
    let (e, n, u) = (enu.x_axis, enu.y_axis, enu.z_axis);
    let (sh, ch) = cam.heading.sin_cos();
    let fwd = n * ch + e * sh;
    let right = e * ch - n * sh;
    let (f, r) = (axis(h.forward, h.back), axis(h.right, h.left));
    match walk {
        Some(eye) => {
            let (lat, lon, h0) = stw_planet_shape::ecef_to_geodetic(cam.position);
            if !body.init {
                body.crouch = 0.0;
                // start on the ground, or falling when more than half a metre above it
                let g = ground_h(cam.position, surface);
                let air = h0 - eye > g + 0.5;
                body.feet_h = if air { h0 - eye } else { g };
                (body.eye_h, body.grounded, body.init) = (body.feet_h + eye, !air, true);
            }
            if (h0 - body.eye_h).abs() > 1e-3 {
                // moved by someone else (mode switch, teleport): fall from here
                body.eye_h = h0;
                body.feet_h = h0 - eye;
                body.grounded = false;
            }
            let wish = (fwd * f + right * r).normalize_or_zero();
            let speed = if h.down {
                0.38
            } else if h.run {
                SPRINT_M_S
            } else if h.slow {
                WALK_M_S
            } else {
                JOG_M_S
            };
            let mut vz = body.vel.dot(u);
            let mut vh = body.vel - u * vz;
            if body.grounded {
                let s = vh.length();
                if s > 0.0 {
                    // At crawl speed the normal stop impulse exceeds the
                    // acceleration per tick. Scale it only under active input.
                    let brake = if wish == DVec3::ZERO { STOP_SPEED } else { STOP_SPEED.min(speed) };
                    let drop = s.max(brake) * FRICTION * DT;
                    vh *= (s - drop).max(0.0) / s;
                }
                vh = accelerate(vh, wish, speed, ACCEL);
                vz = 0.0;
                if h.jump {
                    vz = JUMP_M_S;
                    body.grounded = false;
                }
            } else {
                vh = accelerate(vh, wish, speed, AIR_ACCEL);
                vz -= GRAVITY * DT;
            }
            let feet = stw_planet_shape::geodetic_to_ecef(lat, lon, body.feet_h) + vh * DT;
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(feet);
            let g = ground_h(stw_planet_shape::geodetic_to_ecef(lat, lon, body.feet_h), surface);
            if body.grounded {
                if body.feet_h - g > STEP_M {
                    body.grounded = false; // walked off a ledge
                } else {
                    body.feet_h = g;
                }
            }
            if !body.grounded {
                body.feet_h += vz * DT;
                if body.feet_h <= g {
                    (body.feet_h, body.grounded, vz) = (g, true, 0.0);
                }
            }
            // Ease the observer down without moving the collision feet.
            body.crouch = (body.crouch + if h.down { DT } else { -DT }).clamp(0.0, 1.0);
            let t = body.crouch;
            // Follow distance on foot, independent of render cadence. The
            // existing eye spring filters the lift and settles it at rest.
            let pace = if body.grounded { vh.length() } else { 0.0 };
            let stride = 0.48 + 0.26 * pace;
            body.step_phase = (body.step_phase + DT * pace / stride).fract();
            let lift = (body.step_phase * std::f64::consts::TAU).sin()
                * (0.019 * pace).min(0.042) * (1.0 - t)
                * if wish == DVec3::ZERO { 0.25 } else { 1.0 };
            let target = body.feet_h + eye + lift - (eye - 0.30).max(0.0) * t * t * (3.0 - 2.0 * t);
            body.eye_h = if body.grounded {
                let k = 1.0 - (-DT / EYE_TAU_S).exp();
                (body.eye_h + (target - body.eye_h) * k).clamp(target - 0.5, target + 0.5).max(g + 0.2)
            } else {
                // In the air the eye moves with the feet and what it lagged behind fades out.
                let k = 1.0 - (-DT / EYE_TAU_S).exp();
                let eye_h = body.eye_h + vz * DT;
                (eye_h + (target - eye_h) * k).clamp(target - 0.5, target + 0.5).max(g + 0.2)
            };
            cam.position = stw_planet_shape::geodetic_to_ecef(lat, lon, body.eye_h);
            body.vel = vh + u * vz;
        }
        None if body.creative => {
            // Use heading alone. Space and Shift control the vertical axis even
            // when looking straight down. Release brakes faster at travel speeds.
            let horizontal = (fwd * f + right * r).normalize_or_zero();
            let vertical = axis(h.jump || h.up, h.run || h.down);
            let speed = fly.0;
            let old_vz = body.vel.dot(u);
            let old_xy = body.vel - u * old_vz;
            let brake = (3.0 / speed.max(old_xy.length())).clamp(0.015, 0.12);
            let tau = if horizontal == DVec3::ZERO { brake } else { 0.10 };
            let xy = old_xy.lerp(horizontal * speed, 1.0 - (-DT / tau).exp());
            let vz = old_vz + (vertical * speed - old_vz) * (1.0 - (-DT / 0.045).exp());
            // Parallel transport the velocity onto the next local tangent plane.
            // Otherwise crossing the curved Earth at high speed gains altitude.
            let (_, _, height) = stw_planet_shape::ecef_to_geodetic(cam.position);
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.position + xy * DT);
            let p = stw_planet_shape::geodetic_to_ecef(lat, lon, height + vz * DT);
            let up = cam.planet.enu_basis(p).z_axis;
            let lift = surface.distance(p).map_or(0., |(d, _)| (EYE_M - d).max(0.));
            cam.position = p + up * lift;
            body.vel = xy - up * xy.dot(up) + up * if lift > 0. { vz.max(0.) } else { vz };
        }
        None if body.plane.is_some() => {
            let plane = body.plane.as_mut().unwrap();
            let bank = axis(h.right || h.turn_right, h.left || h.turn_left);
            let climb = axis(h.forward || h.turn_up, h.back || h.turn_down);
            let response = 1.0 - (-DT / 0.55).exp();
            plane.throttle = (plane.throttle + axis(h.up, h.down) * 75.0 * DT).clamp(25.0, 360.0);
            plane.speed += (plane.target_speed(h.run) - plane.speed) * (1.0 - (-DT / 0.65).exp());
            plane.bank += (bank * 48f64.to_radians() - plane.bank) * response;
            cam.pitch += (climb * 28f64.to_radians() - cam.pitch) * response;
            // Coordinated turn, with positive bank to starboard.
            cam.heading += GRAVITY * plane.bank.tan() / plane.speed * DT;
            let dir = stw_flight_camera::state::orientation(&enu, cam.heading, cam.pitch, 0.0) * -DVec3::Z;
            let velocity = dir * plane.speed;
            // Begin lifting ahead of rising terrain. Keep the last guard for sharp ridges.
            let lift = surface.distance(cam.position + velocity * 1.5)
                .map_or(0.0, |(d, _)| ((65.0 - d) / 1.5).max(0.0));
            let mut p = cam.position + (velocity + u * lift) * DT;
            if let Some((d, _)) = surface.distance(p) {
                p += u * (35.0 - d).max(0.0);
            }
            body.vel = (p - cam.position) / DT;
            cam.position = p;
        }
        None => {
            body.init = false;
            let (speed, auto) = fly;
            let d = surface.distance(cam.position).map_or(1e3, |x| x.0);
            let mut s = speed * if h.run { 5.0 } else { 1.0 } * if h.slow { 0.2 } else { 1.0 };
            if auto {
                s = s.max(0.5 * d);
            }
            let look = stw_flight_camera::state::orientation(&enu, cam.heading, cam.pitch, 0.0) * -DVec3::Z;
            let vert = axis(h.up || h.jump, h.down);
            let wish = (look * f + right * r + u * vert).normalize_or_zero();
            let k = 1.0 - (-DT / FLY_TAU_S).exp();
            body.vel += (wish * s - body.vel) * k;
            let mut p = cam.position + body.vel * DT;
            if let Some((d1, _)) = surface.distance(p)
                && d1 < FLY_MIN_D
            {
                let up = cam.planet.enu_basis(p).z_axis;
                p += up * (FLY_MIN_D - d1);
                let into = body.vel.dot(up);
                if into < 0.0 {
                    body.vel -= up * into;
                }
            }
            cam.position = p;
        }
    }
    if cam.position != from {
        cam.heading = carry_heading(cam.heading, from, cam.position);
    }
    let still = FrameInput { move_dir: DVec3::ZERO, turn_deg_s: if body.plane.is_some() { [0.0; 2] } else { turn } };
    let mut st = cam.step(&still, surface);
    cam.pitch = cam.pitch.clamp(-MAX_PITCH, MAX_PITCH);
    st.velocity = body.vel;
    st.v_over_d = body.vel.length() / st.d_eff_m.max(1e-9);
    st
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

/// Heading (clockwise from north) and pitch of a camera orientation at `pos`. Looking
/// straight up or down the view has no compass direction: the level right side gives it.
pub fn heading_pitch(cs: &CameraState) -> (f64, f64) {
    let enu = Wgs84.enu_basis(cs.position);
    let f = cs.orientation * -DVec3::Z;
    let (e, n, u) = (f.dot(enu.x_axis), f.dot(enu.y_axis), f.dot(enu.z_axis));
    let right = cs.orientation * DVec3::X;
    let heading = if e.hypot(n) < 1e-6 { (-right.dot(enu.y_axis)).atan2(right.dot(enu.x_axis)) } else { e.atan2(n) };
    (heading, u.clamp(-1.0, 1.0).asin())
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
            turned: [0.0; 3],
            cache: Vec::new(),
            walk: None,
            body: Body::default(),
            fly_speed: 10.0,
            creative_speed: 10.,
            space_tap: None,
            fly_auto: false,
            sens: MOUSE_DEG_PER_COUNT,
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

    pub fn creative_target(&self) -> f64 {
        self.creative_speed * if self.held.slow { 2. } else { 1. }
    }

    pub fn toggle_creative(&mut self) {
        if self.mode == Mode::Playback {
            self.toggle_mode();
        }
        let Some(cam) = &mut self.fly else { return };
        if self.body.plane.is_some() && let Some(cs) = &self.last {
            (cam.heading, cam.pitch) = heading_pitch(cs);
        }
        let active = !self.body.creative;
        self.walk = (!active).then_some(EYE_M);
        self.body = Body { creative: active, ..Body::default() };
        self.space_tap = None;
        self.held.jump = false;
        self.scroll = 0;
        self.acc = 0.;
        self.steps = None;
    }

    pub fn space(&mut self, down: bool, time: f64) {
        if down
            && !self.held.jump
            && (self.walk.is_some() || self.body.creative)
            && self.space_tap.replace(time).is_some_and(|last| time - last <= 0.30)
        {
            self.toggle_creative();
            self.held.jump = self.body.creative;
            return;
        }
        self.held.jump = down;
    }

    pub fn clear_tap(&mut self) {
        self.space_tap = None;
    }

    pub fn toggle_plane(&mut self, surface: &dyn SurfaceQuery) {
        self.clear_tap();
        if self.mode == Mode::Playback {
            self.toggle_mode();
        }
        let Some(cam) = &mut self.fly else { return };
        let launch = self.body.plane.is_none();
        self.walk = None;
        self.body = Body::default();
        self.steps = None;
        self.acc = 0.0;
        self.mouse = (0., 0.);
        self.scroll = 0;
        cam.pitch = 0.0;
        if launch {
            let agl = surface.distance(cam.position).map_or(0., |x| x.0);
            if agl < 100.0 {
                cam.position += cam.planet.enu_basis(cam.position).z_axis * (1200.0 - agl);
            }
            self.body.plane = Some(Plane {
                speed: 85., throttle: 85., bank: 0., gaze: (0., -10f64.to_radians()),
            });
        }
    }

    /// Start a level pass above the densest deck without changing heading.
    pub fn over_clouds(&mut self, surface: &dyn SurfaceQuery, height: f64) {
        if self.body.plane.is_none() {
            self.toggle_plane(surface);
        }
        let (Some(cam), Some(plane)) = (&mut self.fly, &mut self.body.plane) else { return };
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.position);
        let safe = height.max(ground_h(cam.position, surface) + 600.);
        cam.position = stw_planet_shape::geodetic_to_ecef(lat, lon, safe);
        cam.pitch = 0.;
        plane.bank = 0.;
        plane.gaze = (0., -17f64.to_radians());
        self.steps = None;
        self.acc = 0.;
        self.mouse = (0., 0.);
    }

    pub fn land(&mut self, surface: &dyn SurfaceQuery, eye: f64) {
        self.clear_tap();
        if self.body.plane.is_some() {
            self.toggle_plane(surface);
        }
        if let Some(cam) = &mut self.fly {
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.position);
            cam.position = stw_planet_shape::geodetic_to_ecef(lat, lon, ground_h(cam.position, surface) + eye);
        }
        self.body = Body::default();
        self.steps = None;
        self.walk = Some(eye);
    }

    /// Switches to interactive flight from the current pose (or back to playback).
    pub fn toggle_mode(&mut self) {
        self.clear_tap();
        match self.mode {
            Mode::Playback => {
                if let Some(cs) = &self.last {
                    let (h, p) = heading_pitch(cs);
                    // k = 0.46 /s: one decade of distance per 5 s, the Dive's rate.
                    let mut cam = InteractiveCamera::new(Arc::new(Wgs84), cs.position, h, p, 0.46);
                    cam.fov_y_rad = cs.fov_y_rad as f64;
                    self.fly = Some(cam);
                    self.walk = None;
                    self.mode = Mode::Fly;
                }
            }
            Mode::Fly => {
                self.body = Body::default();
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
                let sc = std::mem::take(&mut self.scroll);
                let fly = if self.body.creative {
                    self.creative_speed = (self.creative_speed * 1.6f64.powi(sc)).clamp(0.5, 100_000.);
                    (self.creative_target(), false)
                } else {
                    if self.body.plane.is_none() && sc != 0 {
                        self.fly_speed = (self.fly_speed * 1.5f64.powi(sc)).clamp(FLY_SPEED_RANGE.0, FLY_SPEED_RANGE.1);
                    }
                    (self.fly_speed, self.fly_auto)
                };
                let cam = self.fly.as_mut().expect("fly camera");
                let (dx, dy) = std::mem::take(&mut self.mouse);
                if let Some(plane) = &mut self.body.plane {
                    plane.gaze.0 = (plane.gaze.0 + (dx * self.sens).to_radians()).clamp(-2.8, 2.8);
                    plane.gaze.1 = (plane.gaze.1 - (dy * self.sens).to_radians()).clamp(-1.5, 1.5);
                    if self.held.jump {
                        plane.gaze = (0., -10f64.to_radians());
                    }
                    plane.throttle = (plane.throttle + f64::from(sc) * 15.).clamp(25., 360.);
                } else {
                    cam.heading = (cam.heading + (dx * self.sens).to_radians()).rem_euclid(std::f64::consts::TAU);
                    cam.pitch = (cam.pitch - (dy * self.sens).to_radians()).clamp(-MAX_PITCH, MAX_PITCH);
                }
                let h = self.held;
                let axis = |a: bool, b: bool| (a as i32 - b as i32) as f64;
                let turn = [axis(h.turn_right, h.turn_left) * 90.0, axis(h.turn_up, h.turn_down) * 60.0];
                // Fixed 10 ms steps on wall time; the drawn position is interpolated between
                // the last two steps by the time left over (Fiedler, "Fix your timestep").
                let dt = wall_dt_s.min(0.25);
                self.acc += dt;
                let (mut prev, mut cur) = match self.steps.take() {
                    Some(p) => p,
                    None => {
                        self.turned = [0.0; 3];
                        // a jump: the near plane follows the distance here at once
                        cam.speed = SpeedModel::new(cam.speed.k());
                        let s = step_once(cam, &mut self.body, &h, self.walk, fly, turn, surface);
                        (s.clone(), s)
                    }
                };
                let mut n = 0;
                while self.acc >= DT && n < MAX_STEPS {
                    prev = cur;
                    let bank = |b: &Body| b.plane.map_or(0., |p| p.bank);
                    let (from, before) = (cam.position, [cam.heading, cam.pitch, bank(&self.body)]);
                    cur = step_once(cam, &mut self.body, &h, self.walk, fly, turn, surface);
                    let turned = cam.heading - carry_heading(before[0], from, cam.position);
                    self.turned = [(turned + PI).rem_euclid(TAU) - PI, cam.pitch - before[1], bank(&self.body) - before[2]];
                    self.acc -= DT;
                    n += 1;
                }
                self.acc = self.acc.min(DT);
                let t = (self.acc / DT).min(1.0);
                let mut cs = lerp_state(&prev, &cur, t);
                // Two steps above the ground can have a crest between them.
                let apart = cur.position.distance(prev.position);
                if self.walk.is_none() && prev.d_raw_m.min(cur.d_raw_m) < 2.0 * apart
                    && let Some((d, _)) = surface.distance(cs.position)
                {
                    let lift = (FLY_MIN_D - d).max(0.0);
                    cs.position += cam.planet.enu_basis(cs.position).z_axis * lift;
                    cs.d_raw_m = d + lift;
                    cs.near_m = cs.near_m.min(near_plane(cs.d_raw_m));
                }
                // Look straight from this frame's heading and pitch: mouse motion shows on
                // the next frame, not up to a step later through the interpolation. Only the
                // part turned by the latest step (keys, plane) is interpolated like the position.
                let [dh, dp, db] = self.turned.map(|d| d * (1.0 - t));
                cs.orientation = stw_flight_camera::state::orientation(
                    &cam.planet.enu_basis(cs.position), carry_heading(cam.heading - dh, cam.position, cs.position), cam.pitch - dp, self.body.plane.map_or(0., |p| p.bank - db),
                );
                if let Some(p) = self.body.plane {
                    cs.orientation *= glam::DQuat::from_rotation_y(-p.gaze.0) * glam::DQuat::from_rotation_x(p.gaze.1);
                }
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
            if i > 150 {
                let r = (cs.position - prev.position).length() / (cs.speed() * dt);
                assert!((r - 1.0).abs() < 0.02, "frame {i} dt {dt}: r {r}");
            }
            prev = cs;
        }
    }

    /// Ground made of a 0.4 m step at 5 m east of `p0` and a 56 deg ramp from 10 m.
    struct Steps(DVec3, DVec3);
    impl SurfaceQuery for Steps {
        fn distance(&self, p: DVec3) -> Option<(f64, stw_flight_camera::DistanceSource)> {
            let x = (p - self.0).dot(self.1);
            let g = if x > 10.0 { 0.4 + (x - 10.0) * 1.5 } else if x > 5.0 { 0.4 } else { 0.0 };
            let (_, _, h) = stw_planet_shape::ecef_to_geodetic(p);
            Some((h - (2_000.0 + g), stw_flight_camera::DistanceSource::Terrain))
        }
    }

    fn walker(surface: &dyn SurfaceQuery, heading: f64) -> (Controller, DVec3) {
        let mut c = controller();
        let p = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 2_000.0 + EYE_M);
        c.fly = Some(InteractiveCamera::new(Arc::new(Wgs84), p, heading, 0.0, 0.46));
        c.mode = Mode::Fly;
        c.walk = Some(EYE_M);
        c.next(0.0, surface);
        (c, p)
    }

    #[test]
    fn creative_taps_pitch_independence_and_speed_limits() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        let (mut c, _) = walker(&flat, 0.);
        c.space(true, 0.);
        c.space(true, 0.1);
        assert!(!c.body.creative);
        c.space(false, 0.11);
        c.space(true, 0.5);
        assert!(!c.body.creative);
        c.space(false, 0.55);
        c.space(true, 0.7);
        assert!(c.body.creative);
        for _ in 0..60 { c.next(1. / 60., &flat); }
        c.space(false, 1.7);
        c.fly.as_mut().unwrap().pitch = -85f64.to_radians();
        c.held.forward = true;
        c.scroll = 20;
        for _ in 0..120 { c.next(1. / 60., &flat); }
        let a = c.last.as_ref().unwrap().clone();
        assert!((a.speed() - 100_000.).abs() < 0.1);
        assert!((a.d_raw_m - EYE_M - 10.).abs() < 0.2);
        c.held.slow = true;
        assert_eq!(c.creative_target(), 200_000.);
        c.held.forward = false;
        for _ in 0..60 { c.next(1. / 60., &flat); }
        assert!(c.last.as_ref().unwrap().speed() < 0.001);
        c.scroll = -100;
        c.next(0.1, &flat);
        assert_eq!(c.creative_speed, 0.5);
        assert_eq!(c.fly_speed, 10.);
        c.held.run = true;
        for _ in 0..60 { c.next(1. / 60., &flat); }
        assert!(c.last.as_ref().unwrap().d_raw_m < a.d_raw_m - 0.8);
        c.space(true, 6.);
        c.space(false, 6.1);
        c.space(true, 6.2);
        assert!(!c.body.creative && c.walk.is_some() && !c.held.jump);
    }

    #[test]
    fn cloud_jump_boost_and_recovery() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        let (mut c, _) = walker(&flat, 0.);
        c.over_clouds(&flat, 6100.);
        assert!((c.next(0., &flat).unwrap().0.d_raw_m - 4100.).abs() < 0.1);
        c.held.run = true;
        for _ in 0..120 { c.next(1. / 30., &flat); }
        assert!((c.body.plane.unwrap().speed - 340.).abs() < 1.);
        c.held.run = false;
        for _ in 0..120 { c.next(1. / 30., &flat); }
        assert!((c.body.plane.unwrap().speed - 85.).abs() < 1.);
        c.scroll = 99;
        c.next(0.1, &flat);
        assert_eq!(c.body.plane.unwrap().target_speed(true), 600.);
        c.over_clouds(&flat, 1200.);
        assert!(c.next(0., &flat).unwrap().0.d_raw_m > 599.);
    }

    #[test]
    fn cruise_banks_levels_guards_ground_and_lands() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for fps in [30, 100] {
            let (mut c, _) = walker(&flat, 0.);
            c.toggle_plane(&flat);
            let dt = 1. / f64::from(fps);
            assert!((c.next(dt, &flat).unwrap().0.d_raw_m - 1200.).abs() < 0.1);
            c.held.right = true;
            for _ in 0..fps * 2 { c.next(dt, &flat); }
            assert!(c.fly.as_ref().unwrap().heading > 0.1);
            c.held.right = false;
            c.held.back = true;
            for _ in 0..fps * 35 {
                assert!(c.next(dt, &flat).unwrap().0.d_raw_m >= 34.99);
            }
            assert!(c.body.plane.unwrap().bank.abs() < 1e-5);
            assert!(c.last.as_ref().unwrap().d_raw_m < 70.);
            c.toggle_plane(&flat);
            assert!(c.body.plane.is_none() && c.walk.is_none());
            c.land(&flat, EYE_M);
            assert!((c.next(dt, &flat).unwrap().0.d_raw_m - EYE_M).abs() < 0.01);
        }
    }

    #[test]
    fn crouched_walk_reaches_target_speed() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for fps in [30, 100] {
            let (mut c, _) = walker(&flat, 0.0);
            c.held.down = true;
            c.held.forward = true;
            for _ in 0..fps {
                c.next(1.0 / f64::from(fps), &flat);
            }
            let state = c.next(1.0 / f64::from(fps), &flat).unwrap().0;
            assert!((state.speed() - 0.38).abs() < 0.001);
        }
    }

    #[test]
    fn crouch_reaches_snow_and_stands_without_a_step() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for fps in [30, 100] {
            let (mut c, start) = walker(&flat, 0.0);
            let mut prev = start;
            for down in [true, false] {
                c.held.down = down;
                for _ in 0..2 * fps {
                    let p = c.next(1.0 / f64::from(fps), &flat).unwrap().0.position;
                    assert!(p.distance(prev) < 2.5 / f64::from(fps));
                    prev = p;
                }
                let expected = if down { 0.30 } else { EYE_M };
                assert!((flat.distance(prev).unwrap().0 - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn walking_lift_tracks_steps_then_settles() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for fps in [30, 120] {
            let (mut c, _) = walker(&flat, 0.);
            c.held.forward = true;
            c.held.slow = true;
            let mut peak = 0_f64;
            let dt = 1. / f64::from(fps);
            for _ in 0..2*fps {
                let state = c.next(dt, &flat).unwrap().0;
                peak = peak.max((state.d_raw_m - EYE_M).abs());
            }
            assert!((0.012..0.031).contains(&peak), "{peak}");
            c.held = Held::default();
            for _ in 0..fps { c.next(dt, &flat); }
            assert!((c.last.as_ref().unwrap().d_raw_m - EYE_M).abs() < 0.0001);
        }
    }

    /// On foot: a jog in under 0.3 s, a sprint with Shift, a stop from a sprint within 0.5 s;
    /// the eye stays at eye height on flat ground.
    #[test]
    fn walking_accelerates_sprints_and_stops() {
        let p0 = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 0.0);
        let flat = Steps(p0, DVec3::ZERO);
        let (mut c, _) = walker(&flat, 0.0);
        let dt = 1.0 / 60.0;
        let run = |c: &mut Controller, s: f64| {
            let mut cs = None;
            for _ in 0..(s / dt) as usize {
                cs = c.next(dt, &flat);
            }
            cs.unwrap().0
        };
        c.held.forward = true;
        let cs = run(&mut c, 0.3);
        assert!((cs.speed() - JOG_M_S).abs() < 0.1, "jog {}", cs.speed());
        c.held.run = true;
        let cs = run(&mut c, 0.5);
        assert!((cs.speed() - SPRINT_M_S).abs() < 0.1, "sprint {}", cs.speed());
        c.held = Held::default();
        let cs = run(&mut c, 0.5);
        assert!(cs.speed() < 0.05, "stopped {}", cs.speed());
        let (_, _, h) = stw_planet_shape::ecef_to_geodetic(cs.position);
        assert!((h - 2_000.0 - EYE_M).abs() < 1e-3, "eye {h}");
    }

    /// Never stuck: walking east up a 0.4 m step and a 56 deg ramp keeps jog speed over the
    /// ground plane, the feet on the ground and the eye within 0.5 m of eye height.
    #[test]
    fn walking_climbs_steps_and_ramps() {
        let p0 = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 0.0);
        let east = Wgs84.enu_basis(p0).x_axis;
        let ground = Steps(p0, east);
        let (mut c, start) = walker(&ground, 90f64.to_radians());
        c.held.forward = true;
        let dt = 1.0 / 60.0;
        let mut cs = c.next(dt, &ground).unwrap().0;
        for _ in 0..(6.0 / dt) as usize {
            cs = c.next(dt, &ground).unwrap().0;
            let (d, _) = ground.distance(cs.position).unwrap();
            assert!(d > EYE_M - 0.5 && d < EYE_M + 0.5, "eye {d} m above ground");
        }
        let x = (cs.position - start).dot(east);
        assert!(x > 0.9 * 6.0 * JOG_M_S, "only {x} m east in 6 s");
    }

    /// Flying: the wheel sets the speed, Shift multiplies it by 5, and the camera never
    /// goes below `FLY_MIN_D` above the ground.
    #[test]
    fn flying_speed_and_ground_clearance() {
        let p0 = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 0.0);
        let flat = Steps(p0, DVec3::ZERO);
        let (mut c, _) = walker(&flat, 0.0);
        c.walk = None;
        c.scroll = 2;
        c.held.forward = true;
        c.held.run = true;
        let dt = 1.0 / 60.0;
        let mut cs = c.next(dt, &flat).unwrap().0;
        for _ in 0..60 {
            cs = c.next(dt, &flat).unwrap().0;
        }
        assert!((cs.speed() - 10.0 * 2.25 * 5.0).abs() < 1.0, "fly {}", cs.speed());
        c.held = Held { down: true, ..Default::default() };
        for _ in 0..240 {
            cs = c.next(dt, &flat).unwrap().0;
            assert!(flat.distance(cs.position).unwrap().0 >= FLY_MIN_D - 1e-6);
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

    fn turned(a: &CameraState, b: &CameraState) -> f64 {
        a.orientation.angle_between(b.orientation).to_degrees()
    }

    /// Keys turn in 10 ms steps, so at 60 fps a frame holds one or two of them. The drawn
    /// view must still turn evenly (0.9, 1.8, 1.8 degrees was a visible judder), while the
    /// mouse acts on the very next frame.
    #[test]
    fn turning_is_even_at_any_frame_rate() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for fps in [60., 144.] {
            let (mut c, _) = walker(&flat, 0.);
            c.held.turn_right = true;
            let mut prev = c.next(1. / fps, &flat).unwrap().0;
            for i in 0..60 {
                let cs = c.next(1. / fps, &flat).unwrap().0;
                let r = turned(&prev, &cs) / (90. / fps);
                assert!(i < 3 || (r - 1.).abs() < 0.01, "{fps} fps frame {i}: {r} of an even turn");
                prev = cs;
            }
            c.held.turn_right = false;
            for _ in 0..5 { prev = c.next(1. / fps, &flat).unwrap().0; }
            c.mouse.0 = 100.;
            let cs = c.next(1e-4, &flat).unwrap().0;
            assert!((turned(&prev, &cs) - 100. * MOUSE_DEG_PER_COUNT).abs() < 1e-6);
            // the plane's bank and turn
            c.toggle_plane(&flat);
            c.held.right = true;
            for _ in 0..5 { prev = c.next(1. / fps, &flat).unwrap().0; }
            let mut last = 0.;
            for i in 0..60 {
                let cs = c.next(1. / fps, &flat).unwrap().0;
                let a = turned(&prev, &cs);
                assert!(i == 0 || (a / last - 1.).abs() < 0.2, "{fps} fps plane frame {i}: {a} after {last}");
                (prev, last) = (cs, a);
            }
        }
    }

    /// Holding the look-up key at the limit rests there (it swung between 89.6 and 90).
    #[test]
    fn look_up_key_rests_at_the_limit() {
        let flat = Steps(DVec3::ZERO, DVec3::ZERO);
        for up in [true, false] {
            let (mut c, _) = walker(&flat, 0.3);
            (c.held.turn_up, c.held.turn_down) = (up, !up);
            for i in 0..180 {
                let cs = c.next(1. / 60., &flat).unwrap().0;
                let p = heading_pitch(&cs).1.to_degrees().abs();
                assert!(i < 100 || (p - 89.).abs() < 1e-6, "frame {i}: {p}");
            }
        }
    }

    /// Straight on over the pole: north is behind the camera afterwards, but the view does
    /// not flip and the flight goes on (it turned back at the pole on every step).
    #[test]
    fn flies_straight_over_the_pole() {
        let surface = PlanetHeight(Arc::new(Wgs84));
        for creative in [false, true] {
            let mut c = controller();
            // 100 m short of the pole, not on a meridian through an axis
            let p = stw_planet_shape::geodetic_to_ecef(90f64.to_radians() - 100. / 6.4e6, 1.0, 2_000.);
            c.fly = Some(InteractiveCamera::new(Arc::new(Wgs84), p, 0., 0., 0.46));
            c.mode = Mode::Fly;
            c.body.creative = creative;
            (c.fly_speed, c.creative_speed) = (100., 100.);
            c.held.forward = true;
            let mut prev = c.next(1. / 60., &surface).unwrap().0;
            for i in 0..240 {
                let cs = c.next(1. / 60., &surface).unwrap().0;
                assert!(turned(&prev, &cs) < 0.01, "frame {i} turned {}", turned(&prev, &cs));
                prev = cs;
            }
            let gone = prev.position.distance(p);
            assert!(gone > 350., "only {gone} m from the start after 4 s at 100 m/s");
        }
    }

    /// Taking over from a path that looks straight down keeps the image's rotation.
    #[test]
    fn taking_over_looking_straight_down_keeps_the_heading() {
        for (from, to, pitch) in [("pitch_deg = -10.0", "pitch_deg = -90.0", -90.), ("pitch_deg = -10.0", "pitch_deg = 90.0", 90.)] {
            for want in [200., 75., -30.] {
                let text = PATH.replace(from, to).replace("heading_deg = 90.0", &format!("heading_deg = {want:.1}"));
                let path = PathFile::parse(&text).unwrap();
                let (h, p) = heading_pitch(&stw_flight_camera::evaluate_path(&path, 0));
                let off = (h.to_degrees() - want + 180.).rem_euclid(360.) - 180.;
                assert!(off.abs() < 1e-6 && (p.to_degrees() - pitch).abs() < 1e-5, "heading {} for {want}, pitch {}", h.to_degrees(), p.to_degrees());
            }
        }
    }

    /// Tab from playback to flight: same field of view, and flying even if an earlier flight
    /// ended on foot (the camera fell out of orbit).
    #[test]
    fn taking_over_keeps_the_field_of_view_and_flies() {
        let surface = PlanetHeight(Arc::new(Wgs84));
        let mut c = controller();
        c.path = PathFile::parse(&PATH.replace("fov_y_deg = 60.0", "fov_y_deg = 30.0")).unwrap();
        let a = c.next(0.01, &surface).unwrap().0;
        c.toggle_mode();
        let b = c.next(0.01, &surface).unwrap().0;
        assert_eq!(a.fov_y_rad, b.fov_y_rad);
        c.land(&surface, EYE_M);
        c.toggle_mode();
        let a = c.next(0.01, &surface).unwrap().0;
        c.toggle_mode();
        let mut b = c.next(0.01, &surface).unwrap().0;
        for _ in 0..100 { b = c.next(0.01, &surface).unwrap().0; }
        assert!(a.position.distance(b.position) < 0.01, "moved {} m with no key held", a.position.distance(b.position));
    }

    /// Ridges 30 m high every 40 m along the east vector.
    struct Ridges(DVec3, DVec3);
    impl SurfaceQuery for Ridges {
        fn distance(&self, p: DVec3) -> Option<(f64, stw_flight_camera::DistanceSource)> {
            let x = (p - self.0).dot(self.1);
            let (_, _, h) = stw_planet_shape::ecef_to_geodetic(p);
            Some((h - (2_000. + 1.5 * (x.rem_euclid(40.) - 20.).abs()), stw_flight_camera::DistanceSource::Terrain))
        }
    }

    /// Fast and low over sharp ridges: the steps stay above the ground, and so must the
    /// frames drawn between two steps (5 m apart here, a crest in between).
    #[test]
    fn fast_low_flight_never_draws_from_under_a_crest() {
        let p0 = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 0.);
        let ground = Ridges(p0, Wgs84.enu_basis(p0).x_axis);
        for creative in [false, true] {
            let (mut c, _) = walker(&ground, 90f64.to_radians());
            c.walk = None;
            c.body = Body { creative, ..Body::default() };
            (c.fly_speed, c.creative_speed) = (500., 500.);
            (c.held.forward, c.held.down) = (true, true);
            for i in 0..288 {
                let cs = c.next(1. / 144., &ground).unwrap().0;
                let d = ground.distance(cs.position).unwrap().0;
                assert!(d > FLY_MIN_D - 1e-3, "creative {creative} frame {i}: {d} m above ground");
            }
        }
    }

    /// Jumping while running uphill: the eye lags the feet there, and must not catch up in
    /// one step when they leave the ground.
    #[test]
    fn jumping_on_a_slope_does_not_jerk_the_eye() {
        let p0 = stw_planet_shape::geodetic_to_ecef(40.6f64.to_radians(), -111.7f64.to_radians(), 0.);
        let ground = Steps(p0, Wgs84.enu_basis(p0).x_axis);
        let (mut c, _) = walker(&ground, 90f64.to_radians());
        (c.held.forward, c.held.slow) = (true, true);
        let height = |c: &mut Controller| stw_planet_shape::ecef_to_geodetic(c.next(0.01, &ground).unwrap().0.position).2;
        let mut h = [0.; 2];
        for i in 0..1000 {
            c.held.jump = i == 900; // 2.6 m up the ramp, at 1.4 m/s
            h = [h[1], height(&mut c)];
            // 2.1 m/s up the ramp, 3.3 m/s off it: 33 mm a step and a little catching up
            assert!(i < 750 || (h[1] - h[0]).abs() < 0.06, "step {i}: {} m", h[1] - h[0]);
        }
    }
}
