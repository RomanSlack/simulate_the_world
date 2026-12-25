//! `stw.path/1`: camera path files and their deterministic evaluator.
//!
//! A path is a list of segments in TOML (`[[segment]]`, each with `[[segment.key]]`
//! keyframes, times in seconds from path start). Two kinds:
//!
//! - `orbit`: keys `{ t, target = [lat_deg, lon_deg, h_m], range_m, heading_deg,
//!   pitch_deg, roll_deg, fov_y_deg }`. Camera = target - range * view_dir, with
//!   heading and pitch in the local frame at the target. `ln(range)` uses a
//!   monotone cubic (no overshoot), so a dive is linear in log distance.
//! - `fly`: keys `{ t, position = [lat_deg, lon_deg, h_m], heading_deg, pitch_deg,
//!   roll_deg, fov_y_deg }`, heading and pitch in the local frame at the camera.
//!
//! Target and position: Catmull-Rom in ECEF with time knots. Heading (unwrapped,
//! shortest turn), pitch, roll, FOV: monotone cubic per angle, then a rotation
//! built from them. Both are C1 in time inside a segment.
//!
//! Why angles and not quaternion slerp (spec deviation, see README log): slerp
//! between keys has an angular-velocity jump at every key. In an orbit segment
//! the camera sits at `range` from the target, so that jump becomes a position
//! velocity jump of range * delta-omega: kilometres per second at orbit range.
//!
//! Joins: segment i+1 must start at exactly segment i's end time; the loader
//! rejects joins where position differs by more than 1e-6 of the camera's
//! height above the planet (1e-6 rad on screen, about 0.001 px), or velocity
//! by more than 1e-6 of the larger speed. A segment may opt out of the
//! velocity check with `velocity_break = true` (position is always checked).

use crate::dmath::{DEG, Fnv64, Hermite, catmull_rom_time, exp, ln, pchip};
use crate::state::{Band, CameraMode, CameraState, orientation, view_dir};
use crate::surface::{PlanetHeight, SurfaceQuery};
use crate::{D_MIN, Ecef, FPS, PlanetShape, frame_time, near_plane};
use glam::{DMat3, DQuat, DVec3};
use serde::Deserialize;
use std::fmt;
use std::sync::Arc;

pub const FORMAT: &str = "stw.path/1";

/// Join tolerance (relative), spec "Path format and playback".
pub const JOIN_REL_TOL: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq)]
pub struct PathError(pub String);

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "stw.path/1: {}", self.0)
    }
}
impl std::error::Error for PathError {}

fn err<T>(msg: impl Into<String>) -> Result<T, PathError> {
    Err(PathError(msg.into()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPath {
    format: String,
    name: String,
    #[serde(default)]
    #[allow(dead_code)]
    description: String,
    /// `"sphere"` (default, R = 6,371 km) or `"wgs84"`. Positions and targets
    /// are geodetic on this planet; heights are above its surface (ellipsoidal
    /// for WGS84).
    #[serde(default)]
    planet: Option<String>,
    segment: Vec<RawSegment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSegment {
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    velocity_break: bool,
    key: Vec<RawKey>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKey {
    t: f64,
    target: Option<[f64; 3]>,
    range_m: Option<f64>,
    position: Option<[f64; 3]>,
    heading_deg: f64,
    pitch_deg: f64,
    roll_deg: f64,
    fov_y_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Orbit,
    Fly,
}

pub struct Segment {
    pub kind: SegmentKind,
    pub name: String,
    pub velocity_break: bool,
    /// Target (orbit) or camera position (fly), ECEF.
    point: Hermite<DVec3>,
    ln_range: Option<Hermite<f64>>,
    heading: Hermite<f64>,
    pitch: Hermite<f64>,
    roll: Hermite<f64>,
    fov: Hermite<f64>,
}

/// Pose at a time, before any surface query.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub position: Ecef,
    pub orientation: DQuat,
    pub velocity: DVec3,
    pub fov_y_rad: f64,
}

impl Segment {
    pub fn start(&self) -> f64 {
        self.point.start()
    }
    pub fn end(&self) -> f64 {
        self.point.end()
    }

    fn pose(&self, t: f64, planet: &dyn PlanetShape) -> Pose {
        let (p, dp) = self.point.eval(t);
        let (h, dh) = self.heading.eval(t);
        let (pi, dpi) = self.pitch.eval(t);
        let (roll, _) = self.roll.eval(t);
        let (fov, _) = self.fov.eval(t);
        let enu = planet.enu_basis(p);
        let q = orientation(&enu, h, pi, roll);
        let (position, velocity) = match &self.ln_range {
            None => (p, dp),
            Some(lr) => {
                let (l, dl) = lr.eval(t);
                let r = exp(l);
                let dir = view_dir(&enu, h, pi);
                // d(dir)/dt from the angles, analytically ...
                let (sh, ch) = (crate::dmath::sin(h), crate::dmath::cos(h));
                let (sp, cp) = (crate::dmath::sin(pi), crate::dmath::cos(pi));
                let d_dh = enu.x_axis * (cp * ch) - enu.y_axis * (cp * sh);
                let d_dp = (enu.x_axis * sh + enu.y_axis * ch) * (-sp) + enu.z_axis * cp;
                let mut ddir = d_dh * dh + d_dp * dpi;
                // ... plus the local frame turning as the target moves
                // (central difference; exactly zero for a fixed target).
                if dp != DVec3::ZERO {
                    let e = 1e-3;
                    let local = DVec3::new(cp * sh, cp * ch, sp);
                    let a: DMat3 = planet.enu_basis(p + dp * e);
                    let b: DMat3 = planet.enu_basis(p - dp * e);
                    ddir += (a * local - b * local) * (1.0 / (2.0 * e));
                }
                (p - dir * r, dp - dir * (r * dl) - ddir * r)
            }
        };
        Pose {
            position,
            orientation: q,
            velocity,
            fov_y_rad: fov,
        }
    }
}

pub struct PathFile {
    pub name: String,
    pub segments: Vec<Segment>,
    /// FNV-64 of the file bytes, for scorecards.
    pub content_hash: u64,
    planet: Arc<dyn PlanetShape>,
}

fn unwrap_deg(prev: f64, x: f64) -> f64 {
    let mut d = (x - prev) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d <= -180.0 {
        d += 360.0;
    }
    prev + d
}

impl PathFile {
    /// Parse and validate against the planet the file names (`planet`,
    /// default the sphere R = 6,371 km).
    pub fn parse(text: &str) -> Result<PathFile, PathError> {
        let raw: RawPath = toml::from_str(text).map_err(|e| PathError(format!("parse: {e}")))?;
        let name = raw.planet.as_deref().unwrap_or("sphere");
        let planet = crate::planet::by_name(name)
            .ok_or_else(|| PathError(format!("unknown planet {name:?} (sphere | wgs84)")))?;
        Self::from_raw(raw, text, planet)
    }

    /// Parse against an explicit planet (overrides the file's `planet`).
    pub fn parse_with_planet(
        text: &str,
        planet: Arc<dyn PlanetShape>,
    ) -> Result<PathFile, PathError> {
        let raw: RawPath = toml::from_str(text).map_err(|e| PathError(format!("parse: {e}")))?;
        Self::from_raw(raw, text, planet)
    }

    fn from_raw(
        raw: RawPath,
        text: &str,
        planet: Arc<dyn PlanetShape>,
    ) -> Result<PathFile, PathError> {
        if raw.format != FORMAT {
            return err(format!("format is {:?}, expected {FORMAT:?}", raw.format));
        }
        if raw.segment.is_empty() {
            return err("no segments");
        }
        let mut segments = Vec::new();
        for (si, rs) in raw.segment.iter().enumerate() {
            segments.push(Self::build_segment(si, rs, planet.as_ref())?);
        }
        if segments[0].start() != 0.0 {
            return err("first key of the first segment must be at t = 0");
        }
        let mut h = Fnv64::default();
        h.bytes(text.as_bytes());
        let path = PathFile {
            name: raw.name,
            segments,
            content_hash: h.0,
            planet,
        };
        path.check_joins()?;
        Ok(path)
    }

    fn build_segment(
        si: usize,
        rs: &RawSegment,
        planet: &dyn PlanetShape,
    ) -> Result<Segment, PathError> {
        let kind = match rs.kind.as_str() {
            "orbit" => SegmentKind::Orbit,
            "fly" => SegmentKind::Fly,
            k => return err(format!("segment {si}: unknown kind {k:?}")),
        };
        if rs.key.len() < 2 {
            return err(format!("segment {si}: needs at least 2 keys"));
        }
        let mut t = Vec::new();
        let mut pts = Vec::new();
        let mut lr = Vec::new();
        let (mut hd, mut pd, mut rd, mut fd) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (ki, k) in rs.key.iter().enumerate() {
            let at = |m: &str| PathError(format!("segment {si} key {ki}: {m}"));
            let geo = match kind {
                SegmentKind::Orbit => {
                    if k.position.is_some() {
                        return Err(at("orbit keys use target, not position"));
                    }
                    let r = k.range_m.ok_or_else(|| at("missing range_m"))?;
                    if !(r.is_finite() && r > 0.0) {
                        return Err(at("range_m must be finite and > 0"));
                    }
                    lr.push(ln(r));
                    k.target.ok_or_else(|| at("missing target"))?
                }
                SegmentKind::Fly => {
                    if k.target.is_some() || k.range_m.is_some() {
                        return Err(at("fly keys use position, not target/range_m"));
                    }
                    k.position.ok_or_else(|| at("missing position"))?
                }
            };
            let vals = [
                k.t,
                geo[0],
                geo[1],
                geo[2],
                k.heading_deg,
                k.pitch_deg,
                k.roll_deg,
                k.fov_y_deg,
            ];
            if vals.iter().any(|v| !v.is_finite()) {
                return Err(at("non-finite value"));
            }
            if !(-90.0..=90.0).contains(&geo[0]) || !(-90.0..=90.0).contains(&k.pitch_deg) {
                return Err(at("latitude and pitch must be within [-90, 90] deg"));
            }
            if !(k.fov_y_deg > 0.0 && k.fov_y_deg < 180.0) {
                return Err(at("fov_y_deg must be in (0, 180)"));
            }
            if let Some(&prev) = t.last()
                && k.t <= prev
            {
                return Err(at("key times must strictly increase"));
            }
            t.push(k.t);
            pts.push(planet.geodetic_to_ecef(geo[0] * DEG, geo[1] * DEG, geo[2]));
            let h = match hd.last() {
                Some(&prev) => unwrap_deg(prev, k.heading_deg),
                None => k.heading_deg,
            };
            hd.push(h);
            pd.push(k.pitch_deg);
            rd.push(k.roll_deg);
            fd.push(k.fov_y_deg);
        }
        let rad = |v: &[f64]| v.iter().map(|x| x * DEG).collect::<Vec<_>>();
        Ok(Segment {
            kind,
            name: rs.name.clone(),
            velocity_break: rs.velocity_break,
            point: catmull_rom_time(&t, &pts),
            ln_range: (kind == SegmentKind::Orbit).then(|| pchip(&t, &lr)),
            heading: pchip(&t, &rad(&hd)),
            pitch: pchip(&t, &rad(&pd)),
            roll: pchip(&t, &rad(&rd)),
            fov: pchip(&t, &rad(&fd)),
        })
    }

    fn check_joins(&self) -> Result<(), PathError> {
        for i in 1..self.segments.len() {
            let (a, b) = (&self.segments[i - 1], &self.segments[i]);
            if a.end() != b.start() {
                return err(format!(
                    "segment {i} starts at t = {} but segment {} ends at t = {}",
                    b.start(),
                    i - 1,
                    a.end()
                ));
            }
            let pa = a.pose(a.end(), self.planet.as_ref());
            let pb = b.pose(b.start(), self.planet.as_ref());
            let d = self.planet.height(pb.position).abs().max(D_MIN);
            let dx = (pa.position - pb.position).length();
            if dx > JOIN_REL_TOL * d {
                return err(format!(
                    "segments {} and {i} do not join in position: gap {dx:.3e} m at height {d:.3e} m",
                    i - 1
                ));
            }
            if !b.velocity_break {
                let dv = (pa.velocity - pb.velocity).length();
                let vmax = pa.velocity.length().max(pb.velocity.length());
                if dv > JOIN_REL_TOL * vmax {
                    return err(format!(
                        "segments {} and {i} do not join in velocity: {:.6e} vs {:.6e} m/s \
                         (set velocity_break = true on segment {i} if the cut is intended)",
                        i - 1,
                        pa.velocity.length(),
                        pb.velocity.length()
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn duration(&self) -> f64 {
        self.segments.last().map_or(0.0, |s| s.end())
    }

    /// Frames 0..frame_count() cover the path; later frames hold the end pose.
    pub fn frame_count(&self) -> u64 {
        // The product can round below a whole frame (0.29 x 100): compare the frame's own time.
        let n = (self.duration() * FPS as f64).floor() as u64;
        n + 1 + u64::from(frame_time(n + 1) <= self.duration())
    }

    pub fn planet(&self) -> &Arc<dyn PlanetShape> {
        &self.planet
    }

    /// Segment index for time `t`: a join time belongs to the later segment.
    pub fn segment_at(&self, t: f64) -> usize {
        self.segments
            .iter()
            .rposition(|s| s.start() <= t)
            .unwrap_or(0)
    }

    /// Pose at time `t` (clamped to the path's time range).
    pub fn pose_at(&self, t: f64) -> (usize, Pose) {
        let t = t.clamp(0.0, self.duration());
        let si = self.segment_at(t);
        (si, self.segments[si].pose(t, self.planet.as_ref()))
    }
}

/// Camera state for frame `frame_index`, with distance measured as height
/// above the planet's reference surface. Pure and deterministic.
pub fn evaluate_path(path: &PathFile, frame_index: u64) -> CameraState {
    evaluate_path_with(path, frame_index, &PlanetHeight(path.planet.clone()))
}

/// As [`evaluate_path`], with distances from `surface`. In playback
/// `d_eff = max(d_raw, 10 um)` with no filter: the filter needs history, and
/// playback must stay a pure function of the frame index.
pub fn evaluate_path_with(
    path: &PathFile,
    frame_index: u64,
    surface: &dyn SurfaceQuery,
) -> CameraState {
    let (si, pose) = path.pose_at(frame_time(frame_index));
    let (d_raw, d_source) = surface.distance(pose.position).unwrap_or((
        path.planet.height(pose.position),
        crate::DistanceSource::Ellipsoid,
    ));
    let d_eff = d_raw.max(D_MIN);
    CameraState {
        frame_index,
        position: pose.position,
        orientation: pose.orientation,
        fov_y_rad: pose.fov_y_rad as f32,
        near_m: near_plane(d_eff),
        d_raw_m: d_raw,
        d_eff_m: d_eff,
        d_source,
        velocity: pose.velocity,
        v_over_d: pose.velocity.length() / d_eff,
        band: Band::from_distance(d_eff),
        band_blend: 0.0,
        mode: CameraMode::Playback {
            path_id: path.name.clone(),
            segment: si as u32,
        },
    }
}

/// All frames of a path.
pub fn evaluate_all(path: &PathFile, surface: &dyn SurfaceQuery) -> Vec<CameraState> {
    (0..path.frame_count())
        .map(|n| evaluate_path_with(path, n, surface))
        .collect()
}
