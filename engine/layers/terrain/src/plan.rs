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
use stw_planet_shape::WGS84;
use stw_planet_shape::cube::finest_to_normal;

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
    let mut q = cam.rot * prev.rot.conjugate();
    if q.w < 0.0 {
        q = -q;
    }
    out.rot = (glam::DQuat::from_scaled_axis(q.to_scaled_axis() * n) * cam.rot).normalize();
    out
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
    let mut stack: Vec<PageKey> = (0..6).map(|face| PageKey { level: MIN_PAGE_LEVEL, face, pi: 0, pj: 0 }).collect();
    while let Some(key) = stack.pop() {
        for q in 0..4u32 {
            let ck = PageKey { level: key.level + 1, face: key.face, pi: 2 * key.pi + (q & 1), pj: 2 * key.pj + (q >> 1) };
            let Some(d) = store.dir_of(ck) else { continue };
            let (rank, seen) = need(&view, ck, d, p);
            if rank > 1.0 {
                if ck.level > pinned {
                    out.push(Wanted { key: ck, rank: rank as f32 });
                }
                if seen {
                    stack.push(ck);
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

/// Distance from `eye` to the centre of page `key`, m (load order of the GPU's own requests).
pub fn page_distance(store: &PageStore, key: PageKey, eye: DVec3) -> f64 {
    let size = 1u64 << (32 - key.level as u32 + 6);
    let h = store.dir_of(key).map_or(0.0, |d| 0.5 * (d.hmin + d.hmax) as f64);
    let n = finest_to_normal(key.face, key.pi as u64 * size + size / 2, key.pj as u64 * size + size / 2);
    (WGS84.point_from_normal(n, h) - eye).length()
}

/// Frames ahead the planner looks: a request's round trip (4 frames) plus time to read.
const PLAN_AHEAD: f64 = 30.0;
/// Frames between plans.
const PLAN_EVERY: u32 = 4;
/// Pages a plan lists at most (half the page pool).
const PLAN_CAP: usize = 8_192;

/// Plans on a thread of its own and hands the newest list to the frame, never waiting.
pub struct Planner {
    ask: SyncSender<(CameraState, SelectParams)>,
    plans: Receiver<Vec<Wanted>>,
    prev: Option<CameraState>,
    last: Option<CameraState>,
    busy: bool,
    wait: u32,
}

impl Planner {
    pub fn new(store: Arc<PageStore>, pinned: u8) -> Self {
        let (ask, asked) = sync_channel::<(CameraState, SelectParams)>(1);
        let (send, plans) = sync_channel(1);
        std::thread::Builder::new()
            .name("stw-terrain-plan".into())
            .spawn(move || {
                while let Ok((cam, p)) = asked.recv() {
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
        let same = |a: &CameraState| a.pos == ahead.pos && a.rot == ahead.rot && a.fov_y == ahead.fov_y && a.viewport == ahead.viewport;
        if !self.busy && self.wait == 0 && !self.last.as_ref().is_some_and(same) && self.ask.try_send((ahead, *p)).is_ok() {
            (self.busy, self.wait, self.last) = (true, PLAN_EVERY, Some(ahead));
        }
        done
    }
}
