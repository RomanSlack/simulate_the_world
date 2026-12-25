//! Which height pages a camera needs, from the page directories alone (terrain-0050).
//!
//! The GPU selection asks for a page when a node wants it, so a page arrives a readback, a
//! load and an upload after it was first needed. [`wanted_pages`] answers the same question
//! for any camera, also one a fraction of a second ahead, without reading a single page: it
//! walks the page tree with each page's height range (in memory since `PageStore::open`).
//! It only decides what to load early. What is drawn stays the GPU selection's decision, and
//! a page that is not there yet is drawn from its parent as before.
//!
//! Rule (`eval_child` in `shaders/select.slang`): a node of vertex level V reads the page at
//! V, and a drawn one also those at V + 1 and V + 2 for its normal tile. A node of level V
//! exists where a cell of level V - 1 is over the target on screen. So page P is needed out
//! to the distance where a cell of P - 1 is over the target, or where a cell of P - 3 is and
//! a cell of P - 2 spans a pixel across the compressed direction.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use glam::DVec3;
use stw_core_coords::CameraState;
use stw_planet_shape::cube::finest_to_normal;
use stw_planet_shape::{WGS84, ecef_to_geodetic, normal_from_geodetic, normal_to_key};

use crate::pages::{MIN_PAGE_LEVEL, PageDir, PageKey, PageStore};
use crate::select::{OCCLUDER_R, SelectParams, View, incidence};

/// Local slopes over a page's mean one (height range over width), for the incidence bound:
/// a node's own slope decides, and it is steeper than the page as a whole.
pub const SLOPE_GAIN: f64 = 2.0;

/// A page a camera needs. `rank` is how many times nearer than its need distance the page
/// is: highest first loads the largest pages on screen first and a parent before its child.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub key: PageKey,
    pub rank: f32,
}

/// The camera `n` frames on, from its motion since the frame before (`prev`): constant velocity
/// and constant turn. A jump (over 50 m and 5 % of the height in one frame; 1000 mph is
/// 4.5 m, the Dive 0.5 %) is not a motion: the camera stays where it landed.
pub fn predict(prev: &CameraState, cam: &CameraState, n: f64) -> CameraState {
    let mut out = *cam;
    let step = cam.pos - prev.pos;
    let height = (cam.pos.length() - WGS84.b).max(0.0);
    if step.length() > 50.0 + 0.05 * height {
        return out;
    }
    out.pos = cam.pos + step * n;
    if turn_px(prev, cam) < JITTER_PX {
        return out;
    }
    let mut q = cam.rot * prev.rot.conjugate();
    if q.w < 0.0 {
        q = -q;
    }
    out.rot = (glam::DQuat::from_scaled_axis(q.to_scaled_axis() * n) * cam.rot).normalize();
    out
}

/// Turns below this many pixels are the anti-aliasing jitter (up to 1.4 px between two
/// frames), not a motion.
const JITTER_PX: f64 = 2.0;

/// The turn from `a` to `b`, screen pixels at the centre.
fn turn_px(a: &CameraState, b: &CameraState) -> f64 {
    a.rot.angle_between(b.rot) * b.px_per_rad()
}

/// The farthest point from `from` towards `to` (in eighths) that is above the highest ground
/// of its finest page. In a fast descent the predicted eye is below the ground, and looking
/// down from there every page is behind it.
fn above_ground(store: &PageStore, from: DVec3, to: DVec3) -> DVec3 {
    (1..=8).rev().map(|n| from.lerp(to, n as f64 / 8.0)).find(|&p| {
        let (lat, lon, h) = ecef_to_geodetic(p);
        let k = normal_to_key(normal_from_geodetic(lat, lon), 32).0;
        store.deepest(k.face, k.i as u64, k.j as u64, 32).and_then(|k| store.dir_of(k)).is_none_or(|d| h > d.hmax as f64)
    }).unwrap_or(from)
}

/// How far within its need distance page `key` is for `view` (over 1: needed), and whether it
/// touches the frustum and lies above the horizon.
fn need(view: &View, key: PageKey, d: &PageDir, p: &SelectParams) -> (f64, bool) {
    let size = 1u64 << (32 - key.level as u32 + 6);
    let (i0, j0) = (key.pi as u64 * size, key.pj as u64 * size);
    let (h0, h1) = (d.hmin as f64, d.hmax as f64);
    let hm = 0.5 * (h0 + h1);
    let at = |a: u64, b: u64| WGS84.point_from_normal(finest_to_normal(key.face, i0 + a * size / 2, j0 + b * size / 2), hm) - view.eye;
    let c = at(1, 1);
    let corners = [at(0, 0), at(2, 0), at(0, 2), at(2, 2)];
    let up = (c + view.eye).normalize();
    // cylinder around the page: radius, half height (with the ground's fall over the page)
    let hh = corners.iter().map(|q| (*q - c).reject_from_normalized(up).length()).fold(0.0, f64::max);
    let hv = 0.5 * (h1 - h0) + hh * hh / 6.3e6;
    let qv = -c.dot(up);
    let qh = (-c - qv * up).length();
    let dist = (qh - hh).max(0.0).hypot((qv.abs() - hv).max(0.0)).max(1e-3);
    let rad = hh.hypot(hv);
    let inside = view.planes.iter().all(|pl| pl.truncate().dot(c) + pl.w >= -rad);
    let cl = (c + view.eye).length();
    let beyond = ((cl + rad).max(OCCLUDER_R).powi(2) - OCCLUDER_R * OCCLUDER_R).sqrt();
    let seen = inside && c.length() - rad <= view.dh + beyond;
    let edge = (corners[1] - corners[0]).length().max((corners[2] - corners[0]).length());
    let cell = edge / 64.0;
    // upper bound of the incidence cosine over the page
    let rise = SLOPE_GAIN * (h1 - h0) / edge;
    let c_inc = ((qv.abs() + hv) / dist + rise / (1.0 + rise * rise).sqrt()).min(1.0);
    let (k, gmin) = incidence();
    let g = if k > 0.0 { (k * c_inc).clamp(gmin, 1.0) } else { 1.0 };
    let data = 2.0 * g / p.target_px;
    let shading = (8.0 * g / p.target_px).min(4.0 * c_inc);
    (cell * view.ppr * data.max(shading) / dist, seen)
}

/// The pages `cam` needs above level `pinned`, highest rank first, at most `cap`. A page's
/// siblings are needed as soon as it is (a node splits into all four children), so the
/// frustum is tested on the parent.
pub fn wanted_pages(store: &PageStore, cam: &CameraState, p: &SelectParams, pinned: u8, cap: usize, out: &mut Vec<Wanted>) {
    out.clear();
    let view = View::new(cam);
    let mut stack: Vec<(PageKey, f64)> = (0..6).map(|face| (PageKey { level: MIN_PAGE_LEVEL, face, pi: 0, pj: 0 }, f64::MAX)).collect();
    while let Some((key, above)) = stack.pop() {
        for q in 0..4u32 {
            let ck = PageKey { level: key.level + 1, face: key.face, pi: 2 * key.pi + (q & 1), pj: 2 * key.pj + (q >> 1) };
            let Some(d) = store.dir_of(ck) else { continue };
            let (rank, seen) = need(&view, ck, d, p);
            // never before its parent: a steep page can outrank the gentler one above it
            let rank = rank.min(above);
            if rank > 1.0 {
                if ck.level > pinned {
                    out.push(Wanted { key: ck, rank: rank as f32 });
                }
                if seen {
                    stack.push((ck, rank));
                }
            }
        }
    }
    let by_rank = |a: &Wanted, b: &Wanted| b.rank.total_cmp(&a.rank).then(a.key.cmp(&b.key));
    if out.len() > cap {
        out.select_nth_unstable_by(cap, by_rank);
        out.truncate(cap);
    }
    out.sort_unstable_by(by_rank);
}

/// Mean width of a page of `level`, m.
pub fn page_width_m(level: u8) -> f64 {
    std::f64::consts::FRAC_PI_2 * WGS84.a / (1u64 << (level - MIN_PAGE_LEVEL)) as f64
}

/// Distance from `eye` to the centre of page `key`, m (load order of the GPU's own requests).
pub fn page_distance(store: &PageStore, key: PageKey, eye: DVec3) -> f64 {
    let size = 1u64 << (32 - key.level as u32 + 6);
    let h = store.dir_of(key).map_or(0.0, |d| 0.5 * (d.hmin + d.hmax) as f64);
    let n = finest_to_normal(key.face, key.pi as u64 * size + size / 2, key.pj as u64 * size + size / 2);
    (WGS84.point_from_normal(n, h) - eye).length()
}

/// Frames ahead the planner looks: a request's round trip (4 frames) plus time to read.
pub const PLAN_AHEAD: f64 = 30.0;
/// Frames between plans.
const PLAN_EVERY: u32 = 4;
/// Pages a plan lists at most (half the page pool).
const PLAN_CAP: usize = 8_192;

/// Plans on a thread of its own and hands the newest list to the frame, never waiting.
pub struct Planner {
    ask: SyncSender<(DVec3, CameraState, SelectParams)>,
    plans: Receiver<Vec<Wanted>>,
    prev: Option<CameraState>,
    last: Option<CameraState>,
    busy: bool,
    wait: u32,
}

impl Planner {
    pub fn new(store: Arc<PageStore>, pinned: u8) -> Self {
        let (ask, asked) = sync_channel::<(DVec3, CameraState, SelectParams)>(1);
        let (send, plans) = sync_channel(1);
        std::thread::Builder::new()
            .name("stw-terrain-plan".into())
            .spawn(move || {
                while let Ok((now, mut cam, p)) = asked.recv() {
                    cam.pos = above_ground(&store, now, cam.pos);
                    let mut out = Vec::new();
                    wanted_pages(&store, &cam, &p, pinned, PLAN_CAP, &mut out);
                    if send.send(out).is_err() {
                        return;
                    }
                }
            })
            .expect("page planner thread");
        Planner { ask, plans, prev: None, last: None, busy: false, wait: 0 }
    }

    /// Call once per frame: the plan that finished since the last call, if any.
    pub fn update(&mut self, cam: &CameraState, p: &SelectParams) -> Option<Vec<Wanted>> {
        let done = self.plans.try_recv().ok();
        self.busy &= done.is_none();
        self.wait = self.wait.saturating_sub(1);
        let ahead = self.prev.map_or(*cam, |prev| predict(&prev, cam, PLAN_AHEAD));
        self.prev = Some(*cam);
        let same = |a: &CameraState| a.pos == ahead.pos && turn_px(a, &ahead) < JITTER_PX && a.fov_y == ahead.fov_y && a.viewport == ahead.viewport;
        if !self.busy && self.wait == 0 && !self.last.as_ref().is_some_and(same) && self.ask.try_send((cam.pos, ahead, *p)).is_ok() {
            (self.busy, self.wait, self.last) = (true, PLAN_EVERY, Some(ahead));
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DQuat, DVec3, UVec2};

    /// `agl` m above the Valley View mountains' foot, looking down at 15 degrees to the south.
    fn cam(store: &PageStore, agl: f64) -> CameraState {
        let n = normal_from_geodetic(40.66f64.to_radians(), (-111.80f64).to_radians());
        let (k, _) = stw_planet_shape::normal_to_key(n, 32);
        let page = store.get(store.deepest(k.face, k.i as u64, k.j as u64, 32).unwrap()).unwrap();
        let up = n;
        let north = (DVec3::Z - up * up.z).normalize();
        let (s, c) = 15f64.to_radians().sin_cos();
        let pos = WGS84.point_from_normal(n, page.dir.hmax as f64 + agl);
        let mut cam = CameraState::look_to(pos, -north * c - up * s, up, 60f64.to_radians(), UVec2::new(1920, 1080), 0.1);
        cam.rot = cam.rot.normalize();
        cam
    }

    #[test]
    fn prediction_follows_motion_and_turn_but_not_a_jump() {
        let at = |x: f64, a: f64| {
            let mut c = CameraState::look_to(DVec3::new(WGS84.a + 100.0, x, 0.0), DVec3::Y, DVec3::X, 1.0, UVec2::new(1920, 1080), 0.1);
            c.rot = (DQuat::from_axis_angle(DVec3::X, a) * c.rot).normalize();
            c
        };
        let p = predict(&at(0.0, 0.0), &at(4.5, 0.01), 30.0);
        assert!((p.pos - at(4.5 * 31.0, 0.0).pos).length() < 1e-6);
        assert!(p.rot.angle_between(at(0.0, 0.31).rot) < 1e-6);
        let landed = at(9_000.0, 0.0);
        assert_eq!(predict(&at(0.0, 0.0), &landed, 30.0).pos, landed.pos);
    }

    /// A plan lists parents before children (a page is of use only under a resident parent),
    /// reaches the finest page under the eye, and is the same every time.
    #[test]
    fn plans_are_nested_and_reach_the_ground_under_the_eye() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let cam = cam(&store, 100.0);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let p = SelectParams::default();
        wanted_pages(&store, &cam, &p, 9, PLAN_CAP, &mut a);
        wanted_pages(&store, &cam, &p, 9, PLAN_CAP, &mut b);
        assert_eq!(a, b);
        assert!(a.len() > 100 && a.len() < PLAN_CAP, "{} pages", a.len());
        assert_eq!(a.iter().map(|w| w.key.level).max(), Some(store.finest_level()));
        let mut seen = rustc_hash::FxHashSet::default();
        for w in &a {
            let k = w.key;
            let parent = PageKey { level: k.level - 1, face: k.face, pi: k.pi / 2, pj: k.pj / 2 };
            assert!(parent.level <= 9 || seen.contains(&parent), "{k:?} before its parent");
            seen.insert(k);
        }
    }

    /// A resting camera with the anti-aliasing jitter is planned for once.
    #[test]
    fn a_resting_jittered_camera_gets_one_plan() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let rest = cam(&store, 100.0);
        let mut planner = Planner::new(Arc::new(store), 9);
        let mut plans = 0;
        for n in 0..60 {
            let (jx, jy) = stw_render_core::taau::taa_jitter(n);
            let k = 1.0 / rest.px_per_rad();
            let mut c = rest;
            c.rot = c.rot * DQuat::from_rotation_y(-jx * k) * DQuat::from_rotation_x(-jy * k);
            plans += planner.update(&c, &SelectParams::default()).is_some() as u32;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(plans, 1);
    }

    /// 1000 mph straight down from 100 m: 30 frames on is under the ground, and the plan
    /// still holds the finest page under the eye.
    #[test]
    fn a_descent_plans_for_a_point_above_the_ground() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let now = cam(&store, 100.0);
        let (lat, lon, _) = ecef_to_geodetic(now.pos);
        let up = normal_from_geodetic(lat, lon);
        let north = (DVec3::Z - up * up.z).normalize();
        let down = |pos| CameraState::look_to(pos, -up, north, 1.0, UVec2::new(1920, 1080), 0.1);
        let k = normal_to_key(up, 32).0;
        let finest = store.deepest(k.face, k.i as u64, k.j as u64, 32).unwrap();
        let has = |pos| {
            let mut out = Vec::new();
            wanted_pages(&store, &down(pos), &SelectParams::default(), 9, PLAN_CAP, &mut out);
            out.iter().any(|w| w.key == finest)
        };
        let buried = now.pos - up * 4.5 * 30.0;
        assert!(!has(buried), "the case this guards against");
        assert!(has(above_ground(&store, now.pos, buried)));
    }
}
