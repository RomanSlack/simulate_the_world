//! GPU-driven cluster selection (terrain-0003): the quadtree traversal, culling,
//! residency lookups, ancestor fallback and the instance list run on the GPU
//! (`shaders/select.slang`); the CPU uploads the camera, applies last frames'
//! requests (page uploads, cluster slots, generation jobs) and never walks the tree.
//!
//! Design (S1b's scheme on the real cube-sphere terrain):
//! - **Traversal:** from the 384 pinned level-3 clusters, one indirect dispatch per
//!   three levels, 84 threads per node (one per descendant down to three levels
//!   below, evaluated at once and kept only where every ancestor in between splits).
//!   Dispatches stop at this frame's cap (the deepest split level in the latest
//!   readback plus 2; nodes that would split at the cap are counted). The kernel
//!   writes the next dispatch's arguments itself; two argument buffers alternate.
//!   Why: each step costs the latency of one node evaluation (S1b's floor), not its
//!   throughput, so evaluating three levels side by side costs about one
//!   (`experiments.jsonl`: 0.249 to 0.130 ms p99 at 447 m/s on the L40S).
//! - **Pages on the GPU:** a hash table (page key to pool slot) and per-slot records
//!   (offset, scale, finest-unit length, refinement pad, child-page existence mask), so
//!   a node finds the deepest resident page `<= V` by walking down from its parent's
//!   page. The pyramid nests (every page has its parent page, checked by a test), so
//!   the walk reaches the deepest existing page once the chain is resident. Missing
//!   pages go to a page request list; the CPU uploads the whole chain.
//! - **Bounds:** per page slot, min/max tables for nodes covering 8 and 4 samples,
//!   built by `terrain.page_bounds` when the page arrives.
//! - **Residency:** a child table (cluster slot to its 4 children's slots, CPU-mirrored).
//!   A parent splits for drawing only if every visible child is resident, otherwise
//!   it draws itself (the nearest resident ancestor: never a hole) and the children
//!   continue as non-drawable nodes, so the whole missing path is requested at once.
//!   Clusters generated from a coarser page than the node now uses are drawn and
//!   requested again ("stale").
//! - **Feedback:** counters, cluster requests, page requests and windows of the
//!   GPU's last-used stamps are copied into a ring of mapped buffers and read as soon as
//!   they are mapped, never waiting: when the next ring entry is still in flight the
//!   frame records no readback (terrain-0014; waiting there drained the whole queue).
//!   Page requests are deduplicated on the GPU (one per wanted page per frame).
//!   Eviction: CLOCK windows (16,384 cluster slots and 4,096 page slots per frame), as
//!   in S1b.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec3, DVec4};
use rustc_hash::{FxHashMap, FxHashSet};
use stw_core_coords::CameraState;
use stw_planet_shape::camera::{CAMERA_CELL_LEVEL, CameraCell, CameraFacesGpu};
use stw_planet_shape::cube::FINEST;
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::CellKey;
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::gpu::{Budget, DRAW_ARGS, DRAW_UNIFORMS, GEN_PARAMS, GenParams, INSTANCES, JOBS, Look, NO_TILE, NTILE_COLS, PAGES, SLOT_META, TerrainGpu, make_job, set_fine};
use crate::height::{Terrain, page_finest_m};
use crate::loader::{LoaderStats, PageLoader};
use crate::pages::{PageKey, PageStore};
use crate::select::{ROOT_LEVEL, SelectParams, Selected, View, cluster_href, frustum_planes, refinement_pad, roots};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/select.spv"));

pub const SEL_PARAMS: ResourceId = ResourceId::Shared("terrain.sel_params");
pub const LEVELS: ResourceId = ResourceId::Shared("terrain.sel_levels");
pub const PAGE_TABLE: ResourceId = ResourceId::Shared("terrain.page_table");
pub const PAGE_INFO: ResourceId = ResourceId::Shared("terrain.page_info");
pub const PAGE_BOUNDS: ResourceId = ResourceId::Shared("terrain.page_bounds");
pub const CHILD: ResourceId = ResourceId::Shared("terrain.child");
pub const LISTS: ResourceId = ResourceId::Shared("terrain.sel_lists");
pub const COUNTERS: ResourceId = ResourceId::Shared("terrain.sel_counters");
pub const ARGS_A: ResourceId = ResourceId::Shared("terrain.sel_args_even");
pub const ARGS_B: ResourceId = ResourceId::Shared("terrain.sel_args_odd");
pub const REQUESTS: ResourceId = ResourceId::Shared("terrain.requests");
pub const PAGE_REQUESTS: ResourceId = ResourceId::Shared("terrain.page_requests");
pub const LEAVES: ResourceId = ResourceId::Shared("terrain.leaves");
pub const SLOT_USED: ResourceId = ResourceId::Shared("terrain.slot_used");
pub const PAGE_USED: ResourceId = ResourceId::Shared("terrain.page_used");
pub const EDITS: ResourceId = ResourceId::Shared("terrain.sel_edits");
pub const ROOT_SLOTS: ResourceId = ResourceId::Shared("terrain.root_slots");
pub const BOUNDS_LIST: ResourceId = ResourceId::Shared("terrain.bounds_list");
pub const PREQ_SEEN_BUF: ResourceId = ResourceId::Shared("terrain.preq_seen");

const INVALID: u32 = u32::MAX;
const TOMB: u32 = u32::MAX - 1;
const LIST_CAP: u64 = 65_536;
const BOUNDS_WORDS: u64 = 320;
pub const REQ_CAP: u32 = 8_192;
pub const PREQ_CAP: u32 = 2_048;
/// Entries of the page request dedupe table (`preq_seen` in `shaders/select.slang`).
const PREQ_SEEN: u64 = 16_384;
pub const LEAF_CAP: u32 = 262_144;
const MAX_EDITS: usize = 1 << 17;
const MAX_BOUNDS: usize = 1 << 14;
/// Cluster slot stamps read back per frame: the whole pool (512 KB at 131,072 slots), so
/// every slot's last use is known with only the readback lag (terrain-0019; a 16,384
/// window took 8 frames to sweep the pool and eviction had to wait 30 frames).
const SLOT_WINDOW: u32 = 131_072;
const PAGE_WINDOW: u32 = 4_096;
/// Readback ring entries. More than the frames the graph keeps in flight (3 in the
/// window, 6 in the bench), so the entry reused is normally mapped already; if not,
/// that frame skips its readback instead of waiting (terrain-0014).
const RING: usize = 8;
/// A page is sampled once per sweep and reported after the readback delay.
pub(crate) fn page_feedback_lag(slots: u32) -> u64 {
    u64::from(slots.div_ceil(PAGE_WINDOW)) + RING as u64
}
/// Read-back frames a cluster slot must be unused in before it may be evicted. Counted
/// against the newest read-back frame, not the current one, so the readback lag never
/// lets a cluster the view still draws (or a drawn ancestor: interior nodes are stamped
/// too) be evicted (terrain-0019).
const EVICT_AGE: u64 = 4;
/// Start evicting cluster slots when fewer than this many are free ...
const FREE_LOW: usize = 16_384;
/// ... and evict, least recently used first, until this many are free.
const FREE_TARGET: usize = 32_768;
/// terrain-0023: evictions per frame at least this many, else twice the last frame's
/// allocations (all that is needed below FREE_LOW / 4) ...
const EVICT_FRAME_MIN: usize = 1_024;
/// ... taken oldest first from the eligible slots of a window of this many slots, the next
/// window when it runs dry (a clock hand over the pool) ...
const SCAN_WINDOW: usize = 16_384;
/// ... at most this many windows per frame (all of the pool below FREE_LOW / 4).
const SCANS_PER_FRAME: usize = 2;
/// Cluster generations per frame when the caller sets no budget (terrain-0019). Requests
/// are taken coarse first, so a fast turn shows coarser clusters for a few frames instead
/// of one long frame: about 1 ms of CPU per 1,000 jobs at the Valley View (job setup and
/// page lookups), and 6,500 in one frame were measured in a 240 deg/s turn.
const GEN_FRAME_CAP: u32 = 4_096;
/// The generation cap's factor while the ground near the eye is missing (terrain-0020).
const GAP_LIFT: u32 = 4;
/// Visible nodes missing within 50 m of the eye above which the generation cap is lifted.
const NEAR_GAP: u32 = 1_000;
/// terrain-0020: nodes whose bounding sphere comes within this many metres of the camera
/// stay resident (requested, stamped) also outside the frustum, so a turn finds the ground
/// around the eye resident. `STW_TERRAIN_RING_M` overrides it (0 turns the ring off) for
/// measurements.
const RING_M: f32 = 0.0;

fn ring_m() -> f32 {
    static R: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *R.get_or_init(|| std::env::var("STW_TERRAIN_RING_M").ok().and_then(|v| v.parse().ok()).unwrap_or(RING_M))
}

// Measure requests ahead of near splits without changing the selected mesh.
fn preload_splits() -> f32 {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = ENABLED.get_or_init(|| std::env::var("STW_TERRAIN_PRELOAD_SPLITS").is_ok_and(|v| v == "1"));
    if *enabled { 1.0 } else { 0.0 }
}

/// `STW_TERRAIN_STILL=0`: select every frame, also when nothing changed (A/B).
fn still_on() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("STW_TERRAIN_STILL").map_or(true, |v| v != "0"))
}
/// How far (pixels at the image centre) a resting camera's selection frustum is opened, so
/// that one selection holds for every sub-pixel TAA jitter of that camera.
const STILL_GUARD_PX: f64 = 4.0;
/// A camera within this many metres of the last selection's is the same camera. The live
/// camera at rest is not bit-stable (interpolation between fixed steps, geodetic round
/// trips: some 1e-9 m); at 2 cm from a surface this is 0.05 px. Measured from the last
/// selection, so it cannot add up.
const STILL_M: f64 = 1e-6;

/// The camera a selection was made for. While it rests the same planes are selected with
/// again, so frames in flight cannot hide that nothing changes: readbacks trail the frames
/// by a few, and any one from the unbroken run of equal, clean selections speaks for all.
#[derive(Clone, Copy)]
struct LastSelect {
    /// First frame of the run of selections with this camera and nothing changed.
    since: u64,
    pos: DVec3,
    ppr: f64,
    target_px: f64,
    max_level: u8,
    /// The side planes selected with (inward, through the camera).
    planes: [DVec4; 4],
    /// No table edit, page or generation job went to the GPU in that frame.
    clean: bool,
}

impl LastSelect {
    /// The selection of `frame` for `cam`; the caller sets `clean`.
    fn next(last: Option<&LastSelect>, cam: &CameraState, params: &SelectParams, frame: u64) -> LastSelect {
        let exact = LastSelect {
            since: frame,
            pos: cam.pos,
            ppr: cam.px_per_rad(),
            target_px: params.target_px,
            max_level: params.max_level,
            planes: frustum_planes(cam),
            clean: false,
        };
        let slack = STILL_GUARD_PX / cam.px_per_rad();
        match last {
            Some(l) if still_on() && l.covers(cam, params, 0.0) => LastSelect { since: if l.clean { l.since } else { frame }, ..*l },
            // at rest, but turned by the TAA jitter: open the frustum once for all of them
            Some(l) if still_on() && l.covers(cam, params, slack) => LastSelect { planes: open_planes(cam, exact.planes, slack), ..exact },
            _ => exact,
        }
    }
    fn covers(&self, cam: &CameraState, params: &SelectParams, slack: f64) -> bool {
        self.pos.distance_squared(cam.pos) <= STILL_M * STILL_M
            && self.ppr == cam.px_per_rad()
            && self.target_px == params.target_px
            && self.max_level == params.max_level
            && frustum_inside(cam, &self.planes, slack)
    }
    /// Selecting for `cam` again would repeat this one, whose readback `rb_frame` is in.
    fn holds(&self, cam: &CameraState, params: &SelectParams, rb_frame: u64) -> bool {
        self.clean && rb_frame >= self.since && self.covers(cam, params, 0.0)
    }
}

/// Every view ray of `cam` lies inside `planes` opened by `slack` radians.
fn frustum_inside(cam: &CameraState, planes: &[DVec4; 4], slack: f64) -> bool {
    let ty = (0.5 * cam.fov_y).tan();
    let tx = ty * cam.viewport.x as f64 / cam.viewport.y as f64;
    [(-tx, -ty), (tx, -ty), (-tx, ty), (tx, ty)].into_iter().all(|(x, y)| {
        let d = cam.rot * DVec3::new(x, y, -1.0);
        planes.iter().all(|p| p.truncate().dot(d) + slack >= -1e-12)
    })
}

/// The side planes turned outward by `slack` radians.
fn open_planes(cam: &CameraState, planes: [DVec4; 4], slack: f64) -> [DVec4; 4] {
    let fwd = cam.rot * -DVec3::Z;
    planes.map(|p| {
        let n = p.truncate() + slack * fwd;
        (n / n.length()).extend(p.w)
    })
}

const MAX_PAGE_LEVEL: u8 = 26;
/// terrain-0026: normal tiles checked per steal attempt.
const TILE_SCAN: usize = 256;
/// terrain-0021: pages warmed around the eye and the predicted eye, in pages of each
/// level. A level-P page is needed out to about 500 level-P cells (4 px at 1080p) from
/// the eye, about 8 pages, in every direction: a turn needs the whole disc, not a cone.
const PREFETCH_R: i64 = 8;
/// Seconds of motion ahead for the predicted eye.
const PREDICT_S: f64 = 1.0;

/// (generation cap per frame, lift factor while the ground near the eye is missing);
/// `STW_TERRAIN_GEN_CAP` and `STW_TERRAIN_GAP_LIFT` override them for measurements.
fn gen_caps() -> (u32, u32) {
    static S: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        let v = |k: &str, d: u32| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
        (v("STW_TERRAIN_GEN_CAP", GEN_FRAME_CAP), v("STW_TERRAIN_GAP_LIFT", GAP_LIFT))
    })
}

/// `NEAR_GAP`, `STW_TERRAIN_NEAR_GAP` overrides it.
fn near_gap_n() -> u32 {
    static S: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("STW_TERRAIN_NEAR_GAP").ok().and_then(|s| s.parse().ok()).unwrap_or(NEAR_GAP))
}

/// `STW_TERRAIN_SYNC_PAGES=1`: upload pages read on the render thread (A/B of terrain-0021).
fn sync_pages() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("STW_TERRAIN_SYNC_PAGES").is_ok_and(|v| v == "1"))
}

fn prefetch_r() -> i64 {
    std::env::var("STW_TERRAIN_PREFETCH_R").ok().and_then(|s| s.parse().ok()).unwrap_or(PREFETCH_R)
}

/// Prefetch around the eye and ahead of its motion (terrain-0021). Warming only reads
/// the file cache; it never changes what is drawn.
#[derive(Default)]
pub struct Prefetch {
    last: Option<(DVec3, Instant)>,
    /// Per point (eye, predicted) and level: the centre page last enumerated.
    centre: FxHashMap<(u8, u8), (u8, i64, i64)>,
    r: Option<i64>,
}

/// The finest-lattice cell under ECEF point `p`. Cells are addressed by the ellipsoid's normal:
/// the direction from the Earth's centre is up to 0.19 deg off it, 21 km on the ground.
fn key_under(p: DVec3) -> stw_planet_shape::CellKey {
    let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
    stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32).0
}

impl Prefetch {
    pub(crate) fn update(&mut self, loader: &mut PageLoader, store: &PageStore, pos: DVec3) {
        let r = *self.r.get_or_insert_with(prefetch_r);
        if r <= 0 {
            return;
        }
        let now = Instant::now();
        let vel = match self.last {
            Some((p, t)) if now > t => (pos - p) / (now - t).as_secs_f64().max(1e-3),
            _ => DVec3::ZERO,
        };
        self.last = Some((pos, now));
        if loader.warmed() > 400_000 {
            loader.reset_warm();
            self.centre.clear();
        }
        let ahead = pos + vel * PREDICT_S;
        for (pt, p) in [(0u8, pos), (1u8, ahead)] {
            let k = key_under(p);
            for &level in store.levels.keys() {
                let sh = 32 - level as u32 + 6;
                let n = 1i64 << (level - 6);
                let (ci, cj) = ((k.i as u64 >> sh) as i64, (k.j as u64 >> sh) as i64);
                if self.centre.insert((pt, level), (k.face, ci, cj)) == Some((k.face, ci, cj)) {
                    continue;
                }
                let keys = (-r..=r).flat_map(|dj| (-r..=r).map(move |di| (ci + di, cj + dj)))
                    .filter(|&(i, j)| (0..n).contains(&i) && (0..n).contains(&j))
                    .map(|(i, j)| PageKey { level, face: k.face, pi: i as u32, pj: j as u32 });
                loader.warm(store, keys);
            }
        }
    }
}
/// Counter indices (see `shaders/select.slang`).
const C_REQ: usize = 32;
const C_LEAF: usize = 33;
const C_DRAWN: usize = 34;
const C_FALLBACK: usize = 35;
const C_OVERFLOW: usize = 36;
const C_VISITED: usize = 37;
const C_PAGE_REQ: usize = 38;
const C_STALE: usize = 39;
const C_FRUSTUM: usize = 40;
const C_HORIZON: usize = 41;
const C_MISSING: usize = 43;
const C_CAPPED: usize = 44;
const C_NEAR_MISSING: usize = 45;
const C_NEAR_FALLBACK: usize = 46;
/// terrain-0010: the per-face camera anchors with every face usable. `core-coords-0004`
/// marks a face more than about 78 degrees from the nadir not valid (the nadir has no
/// projection onto its plane); seen from orbit such faces are on screen, and before
/// terrain-0010 the selection dropped them (and every node more than 2^31 finest units
/// from its anchor: `lattice_diff` in `shaders/select.slang`). Terrain anchors those faces
/// at their centre vertex itself, with the camera's f64 offset, through planet-shape's
/// published `OffsetAnchor` (nothing is assumed about the contents of a not-valid record).
/// The f32 placement error is a few roundings of the offsets from the anchor (a few metres
/// at 10^4 km), far below a node's bounding radius wherever such nodes are visible.
pub fn whole_globe_faces(cell: &CameraCell, pos: DVec3) -> CameraFacesGpu {
    let mut g = cell.gpu();
    for (f, fa) in cell.faces.iter().enumerate().filter(|(_, fa)| !fa.valid) {
        let a = OffsetAnchor { face: f as u8, i0: FINEST / 2, j0: FINEST / 2, h_ref: fa.anchor.h_ref, basis: cell.basis };
        let d = cell.basis.transpose() * (pos - a.origin());
        g.anchor[f] = a.gpu();
        g.in_cell[f] = [d.x as f32, d.y as f32, d.z as f32, 1.0];
    }
    g
}

/// Levels dispatched beyond the deepest split list seen in the latest readback.
const CAP_MARGIN: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SelParamsGpu {
    faces: CameraFacesGpu,
    planes: [[f32; 4]; 4],
    cam_e: [f32; 4],
    basis: [[f32; 4]; 3],
    p: [f32; 4],
    q: [u32; 4],
    l6a: [u32; 4],
    l6b: [u32; 4],
    caps: [u32; 4],
    /// terrain-0019: the refinement noise's layer seed (tight node bounds).
    ls: [u32; 4],
    /// terrain-0020: (ring radius around the eye, metres; 0; 0; 0).
    ring: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Edit {
    h: [u32; 4],
    a: [u32; 4],
    b: [u32; 4],
    c: [u32; 4],
}

/// Must match `page_hash` in `shaders/select.slang`.
pub fn page_hash(k0: u32, k1: u32) -> u32 {
    let mut h = k0.wrapping_mul(0x9E37_79B1) ^ k1.wrapping_mul(0x85EB_CA77).wrapping_add(0x632B_E5AB);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

fn page_k(k: PageKey) -> (u32, u32) {
    (k.level as u32 | (k.face as u32) << 5 | k.pi << 8, k.pj)
}

/// CPU mirror of the GPU page hash table (open addressing, linear probing, tombstones).
struct PageTable {
    e: Vec<[u32; 3]>,
    mask: u32,
    used: usize,
}

impl PageTable {
    fn new(cap: usize) -> Self {
        assert!(cap.is_power_of_two());
        PageTable { e: vec![[INVALID, 0, 0]; cap], mask: cap as u32 - 1, used: 0 }
    }
    fn find(&self, k0: u32, k1: u32) -> Option<usize> {
        let mut h = page_hash(k0, k1) & self.mask;
        for _ in 0..=self.mask {
            let e = self.e[h as usize];
            if e[0] == k0 && e[1] == k1 {
                return Some(h as usize);
            }
            if e[0] == INVALID {
                return None;
            }
            h = (h + 1) & self.mask;
        }
        None
    }
    fn insert(&mut self, key: PageKey, slot: u32, edits: &mut Vec<Edit>) {
        let (k0, k1) = page_k(key);
        debug_assert!(self.find(k0, k1).is_none());
        let mut h = page_hash(k0, k1) & self.mask;
        loop {
            let e = self.e[h as usize];
            if e[0] == INVALID || e[0] == TOMB {
                if e[0] == INVALID {
                    self.used += 1;
                }
                self.e[h as usize] = [k0, k1, slot];
                edits.push(Edit { h: [1, h, 0, 0], a: [k0, k1, slot, 0], b: [0; 4], c: [0; 4] });
                return;
            }
            h = (h + 1) & self.mask;
        }
    }
    fn remove(&mut self, key: PageKey, edits: &mut Vec<Edit>) {
        let (k0, k1) = page_k(key);
        if let Some(h) = self.find(k0, k1) {
            self.e[h] = [TOMB, 0, 0];
            edits.push(Edit { h: [1, h as u32, 0, 0], a: [TOMB, 0, 0, 0], b: [0; 4], c: [0; 4] });
        }
    }
    /// Rebuilds without tombstones when more than 3/4 of the entries are used.
    fn maybe_rebuild(&mut self, edits: &mut Vec<Edit>) {
        if self.used * 4 < self.e.len() * 3 {
            return;
        }
        let live: Vec<[u32; 3]> = self.e.iter().copied().filter(|e| e[0] != INVALID && e[0] != TOMB).collect();
        self.e.iter_mut().for_each(|e| *e = [INVALID, 0, 0]);
        self.used = 0;
        for x in live {
            let mut h = page_hash(x[0], x[1]) & self.mask;
            while self.e[h as usize][0] != INVALID {
                h = (h + 1) & self.mask;
            }
            self.e[h as usize] = x;
            self.used += 1;
        }
        edits.retain(|e| e.h[0] != 1);
        for (h, e) in self.e.iter().enumerate() {
            edits.push(Edit { h: [1, h as u32, 0, 0], a: [e[0], e[1], e[2], 0], b: [0; 4], c: [0; 4] });
        }
    }
}

/// Counters of one GPU selection frame (read back 1 to 3 frames later).
#[derive(Clone, Debug, Default)]
pub struct SelCounters {
    pub frame: u64,
    pub per_level: [u32; 32],
    pub visited: u32,
    pub leaves: u32,
    pub drawn: u32,
    /// Parents drawn in place of children that are not resident yet.
    pub fallback: u32,
    /// Drawn clusters generated from a coarser page than the node now uses.
    pub stale: u32,
    /// Visible nodes without a resident cluster.
    pub missing: u32,
    pub requests: u32,
    pub page_requests: u32,
    pub culled_frustum: u32,
    pub culled_horizon: u32,
    /// Bit 0 list, 1 requests, 2 page requests, 3 leaves.
    pub overflow: u32,
    /// Nodes that wanted to split but sat at the frame's dispatch cap (drawn coarser).
    pub capped: u32,
    /// The frame's dispatch cap (split levels below it).
    pub cap: u32,
    /// terrain-0020: visible nodes without a cluster within 50 m of the eye, and tiles
    /// drawn in place of missing children within 50 m (kept below the eye).
    pub near_missing: u32,
    pub near_fallback: u32,
}

/// What `prepare_gpu` did on the CPU this frame.
#[derive(Clone, Debug, Default)]
pub struct GpuFrame {
    /// Camera cell, uniforms and per-frame records (the selection's own CPU cost).
    pub cpu_select_ms: f64,
    /// Feedback processing: page uploads, slot allocation, eviction, generation jobs.
    pub cpu_residency_ms: f64,
    pub generated: u32,
    pub page_uploads: u32,
    pub evicted: u32,
    /// terrain-0026: normal tiles in use (of `NTILE_COLS`^2), and drawn clusters that
    /// asked for one this frame and got none (pool full of clusters still in view).
    pub tiles_used: u32,
    pub tiles_short: u32,
    pub edits: u32,
    pub resident: u32,
    /// `generated` by cause: a cluster that was not resident, one made again from a finer
    /// data page, one made again only for its normal tile.
    pub gen_new: u32,
    pub gen_finer: u32,
    pub gen_tile: u32,
    /// Nothing changed since the last selection: its instance list is drawn again.
    pub still: bool,
    /// No readback this frame: the ring entry was still in flight (terrain-0014).
    pub readback_skipped: bool,
    /// Counters that arrived this frame (from earlier frames).
    pub counters: Vec<SelCounters>,
    /// Page loader counters (terrain-0021).
    pub loader: LoaderStats,
    /// `cpu_residency_ms` split (terrain-0023), ms: readback drain, page requests (and
    /// prefetch), stamps, eviction, page events plus request sort and allocation,
    /// parallel generation job setup; [6]: the eviction candidate scans (part of [3]).
    pub res_parts: [f32; 7],
}

/// Section timer for `GpuFrame::res_parts`.
struct Lap(Instant);

impl Lap {
    fn new(t0: Instant) -> Self {
        Lap(t0)
    }
    fn mark(&mut self, out: &mut GpuFrame, part: usize) {
        let now = Instant::now();
        out.res_parts[part] += (now - self.0).as_secs_f32() * 1e3;
        self.0 = now;
    }
}

/// One GPU-selected leaf (the desired cut, independent of residency).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Leaf {
    pub key: CellKey,
    pub page_level: u8,
}

struct Readback {
    buf: wgpu::Buffer,
    frame: Cell<u64>,
    slot_ws: Cell<u32>,
    page_ws: Cell<u32>,
    /// 0 idle, 1 copied (map not requested), 2 map requested, 3 mapped
    state: Arc<AtomicU8>,
}

const RB_COUNTERS: u64 = 0;
const RB_REQ: u64 = 256;
const RB_PREQ: u64 = RB_REQ + REQ_CAP as u64 * 16;
const RB_SLOTS: u64 = RB_PREQ + PREQ_CAP as u64 * 16;
const RB_PAGES: u64 = RB_SLOTS + SLOT_WINDOW as u64 * 4;
const RB_SIZE: u64 = RB_PAGES + PAGE_WINDOW as u64 * 4;

/// Shared between the CPU state and the passes.
#[derive(Default)]
struct Shared {
    edits: u32,
    bounds: u32,
    max_level: u32,
    /// No selection this frame: the buffers still hold the right one.
    still: bool,
    /// Ring entry the readback pass copies into, with its window starts.
    rb: Option<(usize, u32, u32)>,
}

/// terrain-0029: the resident clusters, (key -> slot), as a fixed open-addressing table
/// (linear probing, backward-shift deletion). `FxHashMap` rehashed in place whenever its
/// tombstones used up the free space: 3 to 5 ms on one frame of a spin. This table never
/// grows or rehashes: capacity is twice the slot count, and deletion leaves no tombstones.
struct ResidentTable {
    keys: Vec<u64>,
    vals: Vec<u32>,
    shift: u32,
    len: usize,
}

const RES_EMPTY: u64 = u64::MAX;

impl ResidentTable {
    fn new(slots: usize) -> Self {
        let cap = (2 * slots).next_power_of_two().max(16);
        ResidentTable { keys: vec![RES_EMPTY; cap], vals: vec![INVALID; cap], shift: 64 - cap.trailing_zeros(), len: 0 }
    }
    /// Unique per key: a marker bit at 2 * level above (i, j), the face in the top 3 bits
    /// (levels up to 29: 62 bits).
    fn pack(k: &CellKey) -> u64 {
        let l = k.level as u32;
        (k.face as u64) << 61 | 1u64 << (2 * l) | (k.i as u64) << l | k.j as u64
    }
    fn home(&self, p: u64) -> usize {
        (p.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> self.shift) as usize
    }
    fn get(&self, k: &CellKey) -> Option<u32> {
        let p = Self::pack(k);
        let m = self.keys.len() - 1;
        let mut h = self.home(p);
        loop {
            match self.keys[h] {
                x if x == p => return Some(self.vals[h]),
                RES_EMPTY => return None,
                _ => h = (h + 1) & m,
            }
        }
    }
    fn insert(&mut self, k: &CellKey, v: u32) {
        let p = Self::pack(k);
        let m = self.keys.len() - 1;
        let mut h = self.home(p);
        loop {
            match self.keys[h] {
                x if x == p => {
                    self.vals[h] = v;
                    return;
                }
                RES_EMPTY => {
                    self.keys[h] = p;
                    self.vals[h] = v;
                    self.len += 1;
                    return;
                }
                _ => h = (h + 1) & m,
            }
        }
    }
    fn remove(&mut self, k: &CellKey) {
        let p = Self::pack(k);
        let m = self.keys.len() - 1;
        let mut h = self.home(p);
        loop {
            match self.keys[h] {
                x if x == p => break,
                RES_EMPTY => return,
                _ => h = (h + 1) & m,
            }
        }
        self.len -= 1;
        // backward shift: an entry later in the run moves into the hole unless its home
        // lies (cyclically) in (hole, entry]
        let mut hole = h;
        let mut j = h;
        loop {
            j = (j + 1) & m;
            let x = self.keys[j];
            if x == RES_EMPTY {
                break;
            }
            let home = self.home(x);
            if (j.wrapping_sub(home) & m) >= (j.wrapping_sub(hole) & m) {
                self.keys[hole] = x;
                self.vals[hole] = self.vals[j];
                hole = j;
            }
        }
        self.keys[hole] = RES_EMPTY;
        self.vals[hole] = INVALID;
    }
    fn len(&self) -> usize {
        self.len
    }
}

pub struct GpuSelect {
    shared: Rc<RefCell<Shared>>,
    ring: Rc<Vec<Readback>>,
    ring_next: usize,
    pt: PageTable,
    edits: Vec<Edit>,
    bounds_list: Vec<u32>,
    resident: ResidentTable,
    slot_key: Vec<Option<CellKey>>,
    slot_page: Vec<u8>,
    /// terrain-0026: each slot's normal tile (`NO_TILE`: none) and the shading levels its
    /// generation found resident (baked if it has a tile).
    slot_tile: Vec<u32>,
    slot_nb: Vec<u8>,
    tile_free: Vec<u32>,
    /// terrain-0026: each tile's slot and the steal hand. A slot whose tile is taken has
    /// its GPU records cleared by the taking job (`GenJob::fine`).
    tile_owner: Vec<u32>,
    tile_hand: usize,
    /// terrain-0028: tiles checked in a row without a victim, and the read-back frame they
    /// were checked against. Within one read-back frame no tile becomes a victim again
    /// (stamps and allocation frames only grow), so after a whole circle the search stops
    /// until the next read-back: 2,000 failed 256-tile scans cost 2 to 3 ms in the spin.
    tile_miss: usize,
    tile_miss_rb: u64,
    /// `STW_TERRAIN_FINE_NORMALS=0`: no tiles (vertex normals; A/B).
    tiles_off: bool,
    alloc_frame: Vec<u64>,
    /// Newest read-back frame each slot was used in (terrain-0019).
    last_used: Vec<u64>,
    /// Newest frame whose readback has been consumed.
    rb_frame: u64,
    pinned: Vec<bool>,
    free: Vec<u32>,
    /// Eviction candidates, oldest last (terrain-0023).
    evict_q: Vec<u32>,
    /// Slots allocated in the last frame (terrain-0023).
    last_alloc: usize,
    /// Next eviction scan window start (terrain-0023).
    scan_hand: usize,
    child: Vec<u32>,
    root_slots: Vec<u32>,
    slot_ws: u32,
    page_ws: u32,
    vertex_slots: u32,
    page_slots: u32,
    pending_req: Vec<[u32; 4]>,
    pending_preq: Vec<[u32; 4]>,
    pending_stamps: Vec<(u32, Vec<u32>, u32, Vec<u32>)>,
    counters_in: Vec<SelCounters>,
    /// Deepest non-empty split list in the latest readback.
    deepest: Option<u32>,
    /// The latest readback counted nodes that wanted to split at its cap.
    capped: bool,
    /// The latest readback asked for nothing: no cluster, page or deeper level is missing.
    quiet: bool,
    last: Option<LastSelect>,
    initialized: bool,
}

fn storage(gpu: &GpuContext, label: &str, size: u64, extra: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC | extra,
        mapped_at_creation: false,
    })
}

impl GpuSelect {
    pub(crate) fn new(gpu: &GpuContext, graph: &mut FrameGraph, page_slots: u32, vertex_slots: u32) -> Self {
        assert!(vertex_slots <= 1 << 20, "eviction packs slots in 20 bits");
        let d = &gpu.device;
        let uni = |label: &str, size: u64| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let pt_cap = (2 * page_slots as usize).next_power_of_two();
        graph.import_buffer(SEL_PARAMS, uni("terrain.sel_params", std::mem::size_of::<SelParamsGpu>() as u64));
        let levels = uni("terrain.sel_levels", 32 * 256);
        let mut lv = vec![0u8; 32 * 256];
        for l in 0..32u32 {
            lv[l as usize * 256..l as usize * 256 + 4].copy_from_slice(&l.to_le_bytes());
        }
        gpu.queue.write_buffer(&levels, 0, &lv);
        graph.import_buffer(LEVELS, levels);
        let none = wgpu::BufferUsages::empty();
        let pt = storage(gpu, "terrain.page_table", pt_cap as u64 * 16, none);
        gpu.queue.write_buffer(&pt, 0, bytemuck::cast_slice(&vec![[INVALID, 0, 0, 0]; pt_cap]));
        graph.import_buffer(PAGE_TABLE, pt);
        graph.import_buffer(PAGE_INFO, storage(gpu, "terrain.page_info", page_slots as u64 * 48, none));
        graph.import_buffer(PAGE_BOUNDS, storage(gpu, "terrain.page_bounds", page_slots as u64 * BOUNDS_WORDS * 4, none));
        let child = storage(gpu, "terrain.child", vertex_slots as u64 * 16, none);
        gpu.queue.write_buffer(&child, 0, bytemuck::cast_slice(&vec![INVALID; vertex_slots as usize * 4]));
        graph.import_buffer(CHILD, child);
        graph.import_buffer(LISTS, storage(gpu, "terrain.sel_lists", 2 * LIST_CAP * 16, none));
        graph.import_buffer(COUNTERS, storage(gpu, "terrain.sel_counters", 256, none));
        graph.import_buffer(ARGS_A, storage(gpu, "terrain.sel_args_even", 32 * 16, wgpu::BufferUsages::INDIRECT));
        graph.import_buffer(ARGS_B, storage(gpu, "terrain.sel_args_odd", 32 * 16, wgpu::BufferUsages::INDIRECT));
        graph.import_buffer(REQUESTS, storage(gpu, "terrain.requests", REQ_CAP as u64 * 16, none));
        graph.import_buffer(PAGE_REQUESTS, storage(gpu, "terrain.page_requests", PREQ_CAP as u64 * 16, none));
        graph.import_buffer(LEAVES, storage(gpu, "terrain.leaves", LEAF_CAP as u64 * 16, none));
        graph.import_buffer(SLOT_USED, storage(gpu, "terrain.slot_used", vertex_slots as u64 * 4, none));
        graph.import_buffer(PAGE_USED, storage(gpu, "terrain.page_used", page_slots as u64 * 4, none));
        graph.import_buffer(EDITS, storage(gpu, "terrain.sel_edits", MAX_EDITS as u64 * 64, none));
        graph.import_buffer(ROOT_SLOTS, storage(gpu, "terrain.root_slots", 384 * 4, none));
        graph.import_buffer(BOUNDS_LIST, storage(gpu, "terrain.bounds_list", MAX_BOUNDS as u64 * 4, none));
        graph.import_buffer(PREQ_SEEN_BUF, storage(gpu, "terrain.preq_seen", PREQ_SEEN * 4, none));
        let ring: Vec<Readback> = (0..RING)
            .map(|i| Readback {
                buf: d.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("terrain.sel_readback{i}")),
                    size: RB_SIZE,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                frame: Cell::new(0),
                slot_ws: Cell::new(0),
                page_ws: Cell::new(0),
                state: Arc::new(AtomicU8::new(0)),
            })
            .collect();
        let ring = Rc::new(ring);
        let shared = Rc::new(RefCell::new(Shared { max_level: 29, ..Default::default() }));
        let module = gpu.shader_module("terrain.select", SPIRV);
        graph.add_pass(Box::new(BoundsPass::new(gpu, &module, shared.clone())));
        graph.add_pass(Box::new(SelectPass::new(gpu, &module, shared.clone())));
        graph.add_pass(Box::new(ReadbackPass { shared: shared.clone(), ring: ring.clone() }));
        graph.set_timing_group("terrain.select", "terrain.select");
        GpuSelect {
            shared,
            ring,
            ring_next: 0,
            pt: PageTable::new(pt_cap),
            edits: Vec::new(),
            bounds_list: Vec::new(),
            resident: ResidentTable::new(vertex_slots as usize),
            slot_key: vec![None; vertex_slots as usize],
            slot_page: vec![0; vertex_slots as usize],
            slot_tile: vec![NO_TILE; vertex_slots as usize],
            slot_nb: vec![0; vertex_slots as usize],
            tile_free: (0..NTILE_COLS * NTILE_COLS).rev().collect(),
            tile_owner: vec![INVALID; (NTILE_COLS * NTILE_COLS) as usize],
            tile_hand: 0,
            tile_miss: 0,
            tile_miss_rb: 0,
            tiles_off: std::env::var("STW_TERRAIN_FINE_NORMALS").is_ok_and(|v| v == "0"),
            alloc_frame: vec![0; vertex_slots as usize],
            last_used: vec![0; vertex_slots as usize],
            rb_frame: 0,
            pinned: vec![false; vertex_slots as usize],
            free: (0..vertex_slots).rev().collect(),
            evict_q: Vec::new(),
            last_alloc: 0,
            scan_hand: 0,
            child: vec![INVALID; vertex_slots as usize * 4],
            root_slots: Vec::new(),
            slot_ws: 0,
            page_ws: 0,
            vertex_slots,
            page_slots,
            pending_req: Vec::new(),
            pending_preq: Vec::new(),
            pending_stamps: Vec::new(),
            counters_in: Vec::new(),
            deepest: None,
            capped: false,
            quiet: false,
            last: None,
            initialized: false,
        }
    }

    fn set_child(&mut self, idx: usize, v: u32) {
        if self.child[idx] != v {
            self.child[idx] = v;
            self.edits.push(Edit { h: [0, idx as u32, 0, 0], a: [v, 0, 0, 0], b: [0; 4], c: [0; 4] });
        }
    }

    fn alloc(&mut self, k: CellKey, frame: u64) -> Option<u32> {
        let slot = self.free.pop()?;
        self.resident.insert(&k, slot);
        self.slot_key[slot as usize] = Some(k);
        self.alloc_frame[slot as usize] = frame;
        if k.level < 29 {
            for (q, ck) in k.children().into_iter().enumerate() {
                let v = self.resident.get(&ck).unwrap_or(INVALID);
                self.set_child(slot as usize * 4 + q, v);
            }
        }
        if k.level > ROOT_LEVEL
            && let Some(ps) = self.resident.get(&k.parent())
        {
            self.set_child(ps as usize * 4 + ((k.i & 1) + 2 * (k.j & 1)) as usize, slot);
        }
        Some(slot)
    }

    /// terrain-0026: a free normal tile for `slot`, else one taken from a cluster not
    /// visited in the newest read-back frame (off screen), else none.
    /// Returns the tile and the slot it was taken from, if any.
    fn take_tile(&mut self, slot: u32) -> Option<(u32, Option<u32>)> {
        if self.tiles_off {
            return None;
        }
        let (tile, from) = match self.tile_free.pop() {
            Some(t) => (t, None),
            None => {
                let n = self.tile_owner.len();
                if self.tile_miss_rb != self.rb_frame {
                    (self.tile_miss, self.tile_miss_rb) = (0, self.rb_frame);
                }
                let mut found = None;
                for _ in 0..TILE_SCAN.min(n.saturating_sub(self.tile_miss)) {
                    let t = self.tile_hand;
                    self.tile_hand = (self.tile_hand + 1) % n;
                    let o = self.tile_owner[t] as usize;
                    if self.last_used[o].max(self.alloc_frame[o]) < self.rb_frame {
                        found = Some(t as u32);
                        break;
                    }
                    self.tile_miss += 1;
                }
                let t = found?;
                self.tile_miss = 0;
                let o = self.tile_owner[t as usize];
                self.slot_tile[o as usize] = NO_TILE;
                self.slot_nb[o as usize] = 0;
                (t, Some(o))
            }
        };
        self.tile_owner[tile as usize] = slot;
        Some((tile, from))
    }

    fn evict(&mut self, slot: u32) {
        let Some(k) = self.slot_key[slot as usize].take() else { return };
        self.resident.remove(&k);
        let tile = std::mem::replace(&mut self.slot_tile[slot as usize], NO_TILE);
        if tile != NO_TILE {
            self.tile_free.push(tile);
            self.tile_owner[tile as usize] = INVALID;
        }
        self.slot_nb[slot as usize] = 0;
        if k.level > ROOT_LEVEL
            && let Some(ps) = self.resident.get(&k.parent())
        {
            self.set_child(ps as usize * 4 + ((k.i & 1) + 2 * (k.j & 1)) as usize, INVALID);
        }
        self.free.push(slot);
    }

    /// Consumes every mapped readback, oldest first, without waiting.
    fn drain(&mut self, gpu: &GpuContext) {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let mut order: Vec<usize> = (0..RING).filter(|&i| self.ring[i].state.load(Ordering::Acquire) == 3).collect();
        order.sort_by_key(|&i| self.ring[i].frame.get());
        for i in order {
            let rb = &self.ring[i];
            let data = rb.buf.slice(..).get_mapped_range().expect("mapped");
            let u = |o: u64, n: usize| -> &[u32] { bytemuck::cast_slice(&data[o as usize..o as usize + n * 4]) };
            let c = u(RB_COUNTERS, 64);
            let mut sc = SelCounters { frame: rb.frame.get(), ..Default::default() };
            sc.per_level.copy_from_slice(&c[..32]);
            sc.requests = c[C_REQ];
            sc.leaves = c[C_LEAF];
            sc.drawn = c[C_DRAWN];
            sc.fallback = c[C_FALLBACK];
            sc.overflow = c[C_OVERFLOW];
            sc.visited = c[C_VISITED];
            sc.page_requests = c[C_PAGE_REQ];
            sc.stale = c[C_STALE];
            sc.culled_frustum = c[C_FRUSTUM];
            sc.culled_horizon = c[C_HORIZON];
            sc.missing = c[C_MISSING];
            sc.capped = c[C_CAPPED];
            sc.near_missing = c[C_NEAR_MISSING];
            sc.near_fallback = c[C_NEAR_FALLBACK];
            sc.cap = c[63];
            self.deepest = (2..32u32).rev().find(|&l| sc.per_level[l as usize] > 0);
            self.capped = sc.capped > 0;
            self.quiet = sc.requests == 0 && sc.page_requests == 0 && sc.missing == 0 && sc.capped == 0 && sc.overflow == 0;
            let nr = sc.requests.min(REQ_CAP) as usize;
            let np = sc.page_requests.min(PREQ_CAP) as usize;
            let req: &[[u32; 4]] = bytemuck::cast_slice(&data[RB_REQ as usize..RB_REQ as usize + nr * 16]);
            self.pending_req.extend_from_slice(req);
            let preq: &[[u32; 4]] = bytemuck::cast_slice(&data[RB_PREQ as usize..RB_PREQ as usize + np * 16]);
            self.pending_preq.extend_from_slice(preq);
            let sw = (SLOT_WINDOW.min(self.vertex_slots)) as usize;
            let pw = (PAGE_WINDOW.min(self.page_slots)) as usize;
            self.pending_stamps.push((rb.slot_ws.get(), u(RB_SLOTS, sw).to_vec(), rb.page_ws.get(), u(RB_PAGES, pw).to_vec()));
            self.rb_frame = self.rb_frame.max(rb.frame.get());
            self.counters_in.push(sc);
            drop(data);
            rb.buf.unmap();
            rb.state.store(0, Ordering::Release);
        }
    }
}

impl GpuSelect {
    /// The last selection was made for this camera, found everything resident and nothing
    /// changed with it or since: selecting again would give the same instance list.
    fn is_still(&self, cam: &CameraState, params: &SelectParams) -> bool {
        self.quiet && self.pending_req.is_empty() && self.pending_preq.is_empty() && self.last.as_ref().is_some_and(|l| l.holds(cam, params, self.rb_frame))
    }
}

/// Threads for the frame's own parallel loop. Tree placement, grass windows and the lake
/// mirror run on rayon's global pool, in pieces of up to tenths of a second, and a worker
/// takes a job from outside the pool only when it has none of its own left: on the global
/// pool the frame waited for such a piece to end (terrain-0048).
fn frame_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let n = (rayon::current_num_threads() / 2).clamp(1, 4);
        rayon::ThreadPoolBuilder::new().num_threads(n).thread_name(|i| format!("terrain-frame-{i}")).build().expect("frame threads")
    })
}

impl TerrainGpu {
    fn gsel(&mut self) -> &mut GpuSelect {
        self.gsel.as_mut().expect("TerrainGpu::new_gpu_driven")
    }

    /// One GPU-driven frame on the CPU side: applies feedback from earlier frames
    /// (page uploads, slot allocation, eviction, generation jobs) and writes this
    /// frame's camera records. Call `graph.run_frame` and then [`TerrainGpu::end_frame`].
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_gpu(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain, cam: &CameraState, look: &Look, budget: Budget, params: &SelectParams) -> GpuFrame {
        let t0 = Instant::now();
        let mut out = GpuFrame::default();
        self.jobs.clear();
        let mut gs = self.gsel.take().expect("TerrainGpu::new_gpu_driven");
        let cur = gs.ring_next;
        gs.drain(gpu);
        out.counters = std::mem::take(&mut gs.counters_in);
        let still = still_on() && gs.is_still(cam, params) && self.page_events.is_empty();
        gs.shared.borrow_mut().still = still;
        self.gsel = Some(gs);
        if still {
            // The frame number stands still too: ages of slots and pages count selections.
            self.draw_again(gpu, graph, cam, look, params, &mut out);
            out.cpu_select_ms = t0.elapsed().as_secs_f64() * 1e3;
            return out;
        }
        self.frame += 1;
        let frame = self.frame;
        let mut lap = Lap::new(t0);
        lap.mark(&mut out, 0);
        if !self.gsel().initialized {
            self.init_roots(gpu, graph, t);
        }
        let loader = self.loader.get_or_insert_with(PageLoader::new);
        loader.poll();
        self.prefetch.update(loader, &t.store, cam.pos);

        // page requests: upload the whole missing chain down to min(V, finest)
        let preq = std::mem::take(&mut self.gsel().pending_preq);
        let mut seen = FxHashSet::default();
        let mut uploads = 0u32;
        for r in preq {
            let (face, v, p0) = ((r[0] & 255) as u8, ((r[0] >> 8) & 255) as u8, ((r[0] >> 16) & 255) as u8);
            let (ic, jc) = (r[1] as u64, r[2] as u64);
            for lvl in p0 + 1..=v.min(MAX_PAGE_LEVEL) {
                let key = PageStore::key_at(lvl, face, ic, jc);
                if !seen.insert(key) {
                    continue;
                }
                if t.store.get(key).is_none() {
                    break;
                }
                if let Some(&s) = self.page_map.get(&key) {
                    self.pages.used[s as usize] = frame;
                    continue;
                }
                if budget.page_uploads.is_some_and(|b| uploads >= b) {
                    break;
                }
                // terrain-0021: only pages the loader has read; the rest of the chain is
                // queued and uploaded when it arrives (the GPU asks again every frame)
                if sync_pages() {
                    // A/B only: read on the render thread, as terrain-0021a did
                    if self.upload_page(gpu, graph, &t.store, key, false).is_none() {
                        break;
                    }
                    uploads += 1;
                    continue;
                }
                let loader = self.loader.as_mut().expect("loader");
                let Some(words) = loader.take(&t.store, key) else {
                    for l in lvl + 1..=v.min(MAX_PAGE_LEVEL) {
                        let k = PageStore::key_at(l, face, ic, jc);
                        if !self.page_map.contains_key(&k) && seen.insert(k) {
                            loader.take(&t.store, k);
                        }
                    }
                    break;
                };
                if self.stage_words(key, words).is_none() {
                    break;
                }
                uploads += 1;
            }
        }
        out.page_uploads = uploads;
        out.loader = self.loader.as_ref().unwrap().stats();
        self.flush_uploads(gpu, graph);

        lap.mark(&mut out, 1);
        // GPU last-used stamps: page CLOCK ages, cluster eviction windows
        let stamps = std::mem::take(&mut self.gsel().pending_stamps);
        let mut evicted = 0u32;
        let mut scan_ms = 0f32;
        for (sws, sv, pws, pv) in stamps {
            for (k, &f) in pv.iter().enumerate() {
                let s = (pws as usize + k) % self.page_slots as usize;
                if f != 0 && self.pages.keys[s].is_some() {
                    self.pages.used[s] = self.pages.used[s].max(f as u64);
                }
            }
            let gs = self.gsel();
            // the window wraps at the end of the pool: two contiguous pieces (vectorizes)
            let first = sv.len().min(gs.vertex_slots as usize - sws as usize);
            let (lu_tail, lu_head) = (&mut gs.last_used[sws as usize..sws as usize + first], &sv[..first]);
            lu_tail.iter_mut().zip(lu_head).for_each(|(u, &f)| *u = (*u).max(f as u64));
            gs.last_used[..sv.len() - first].iter_mut().zip(&sv[first..]).for_each(|(u, &f)| *u = (*u).max(f as u64));
        }
        lap.mark(&mut out, 2);
        // terrain-0019: least recently used first, only slots unused in the last EVICT_AGE
        // read-back frames (and not allocated since), down to FREE_TARGET free.
        // terrain-0023: spread over frames. Evicting 16k to 19k slots at once, after a
        // whole-pool scan, cost 4 to 6 ms in the spin; now at most about twice the last
        // frame's allocations per frame, oldest first within windows of the pool (a clock
        // hand), so LRU is approximate. Every slot is checked again when it is taken.
        let gs = self.gsel();
        if gs.free.len() < FREE_LOW || (!gs.evict_q.is_empty() && gs.free.len() < FREE_TARGET) {
            let horizon = gs.rb_frame.saturating_sub(EVICT_AGE);
            let need = FREE_TARGET - gs.free.len();
            let n = if gs.free.len() < FREE_LOW / 4 { need } else { need.min(EVICT_FRAME_MIN.max(2 * gs.last_alloc)) };
            // terrain-0020: leaves first. A node with resident children is not evicted
            // before them: evicting it cut the chain to its whole resident subtree, so
            // after a spin brought it back one coarse tile stood in for tens of thousands
            // of resident clusters until it was regenerated (drawn 40k to 3k and back)
            let ok = |gs: &GpuSelect, s: usize| -> bool {
                !gs.pinned[s] && gs.slot_key[s].is_some() && gs.child[s * 4..s * 4 + 4].iter().all(|&c| c == INVALID) && gs.last_used[s].max(gs.alloc_frame[s]) < horizon
            };
            let mut scans = 0;
            while (evicted as usize) < n {
                if gs.evict_q.is_empty() {
                    // terrain-0023: a window of the pool per scan (a whole-pool scan with
                    // its select cost 2 to 3 ms in the spin), oldest first within it; at
                    // most SCANS_PER_FRAME windows, all of them below FREE_LOW / 4
                    if scans >= SCANS_PER_FRAME && gs.free.len() >= FREE_LOW / 4 || scans * SCAN_WINDOW >= gs.vertex_slots as usize {
                        break;
                    }
                    scans += 1;
                    let ts = Instant::now();
                    let (w0, nv) = (gs.scan_hand, gs.vertex_slots as usize);
                    let w1 = (w0 + SCAN_WINDOW).min(nv);
                    gs.scan_hand = if w1 == nv { 0 } else { w1 };
                    let mut cand: Vec<u64> = (w0..w1)
                        .filter_map(|s| {
                            let age = gs.last_used[s].max(gs.alloc_frame[s]);
                            (age < horizon && !gs.pinned[s] && gs.slot_key[s].is_some() && gs.child[s * 4..s * 4 + 4].iter().all(|&c| c == INVALID))
                                .then_some(age << 20 | s as u64)
                        })
                        .collect();
                    // newest first, so `pop` takes the oldest
                    cand.sort_unstable_by(|a, b| b.cmp(a));
                    gs.evict_q = cand.into_iter().map(|c| (c & 0xf_ffff) as u32).collect();
                    scan_ms += ts.elapsed().as_secs_f32() * 1e3;
                    continue;
                }
                let s = gs.evict_q.pop().unwrap();
                if ok(gs, s as usize) {
                    gs.evict(s);
                    evicted += 1;
                }
            }
            if gs.free.len() >= FREE_TARGET {
                gs.evict_q.clear();
            }
        }
        out.evicted = evicted;
        out.tiles_used = NTILE_COLS * NTILE_COLS - self.gsel.as_ref().unwrap().tile_free.len() as u32;
        out.res_parts[6] = scan_ms;

        lap.mark(&mut out, 3);
        // page events -> hash table, records, bounds tables
        let events = std::mem::take(&mut self.page_events);
        {
            let gs = self.gsel.as_mut().unwrap();
            for (slot, key, old) in events {
                if let Some(o) = old {
                    gs.pt.remove(o, &mut gs.edits);
                }
                gs.pt.insert(key, slot, &mut gs.edits);
                let pr = t.store.get(key).expect("uploaded page exists");
                let fm = page_finest_m(key);
                let mut mask = 0u32;
                for q in 0..4u32 {
                    let ck = PageKey { level: key.level + 1, face: key.face, pi: 2 * key.pi + (q & 1), pj: 2 * key.pj + (q >> 1) };
                    if key.level < MAX_PAGE_LEVEL && t.store.get(ck).is_some() {
                        mask |= 1 << q;
                    }
                }
                let f = [pr.dir.offset, pr.dir.scale, fm as f32, refinement_pad(key.level, fm) as f32];
                gs.edits.push(Edit {
                    h: [2, slot, 0, 0],
                    a: bytemuck::cast(f),
                    b: [key.level as u32, key.face as u32, key.pi, key.pj],
                    c: [mask, 0, 0, 0],
                });
                gs.bounds_list.push(slot);
            }
            gs.pt.maybe_rebuild(&mut gs.edits);
        }

        // cluster requests: dedupe, coarse first, allocate or regenerate in place
        let req = std::mem::take(&mut self.gsel().pending_req);
        // (level, face, i, j, finest page first) packed into one u128: the same order as the
        // tuple. terrain-0029: the list (often full: 8,192 entries) is not sorted whole any
        // more. It is bucketed by level (coarse first, O(n)), and only the part of a bucket
        // the generation cap lets through is selected and sorted, a chunk at a time; what
        // is processed comes in the order a full sort gave (slots and tiles are assigned in
        // that order), duplicates (same node, coarser page) dropped as before.
        let ord = |r: &[u32; 4]| -> u128 {
            ((r[0] & 255) as u128) << 80 | ((r[0] >> 8 & 255) as u128) << 72 | (r[1] as u128) << 40 | (r[2] as u128) << 8 | (255 - (r[0] >> 16 & 255)) as u128
        };
        // bucket b is by[start[b]..start[b + 1]] (levels are at most 31)
        let mut start = [0usize; 34];
        for r in &req {
            start[(r[0] & 31) as usize + 2] += 1;
        }
        for b in 2..34 {
            start[b] += start[b - 1];
        }
        let mut by = vec![[0u32; 4]; req.len()];
        for r in &req {
            let b = &mut start[(r[0] & 31) as usize + 1];
            by[*b] = *r;
            *b += 1;
        }
        let mut last = None;
        let mut gen_uploads = 0u32;
        // terrain-0020: when the ground near the eye is missing (startup, a jump) the cap is
        // lifted 4x: one long frame beats a third of a second of coarse tiles at the feet
        let near_gap = out.counters.last().is_some_and(|c| c.near_missing > near_gap_n());
        let (gcap, lift) = gen_caps();
        let frame_cap = if near_gap { lift * gcap } else { gcap };
        let cap = budget.generations.unwrap_or(frame_cap).min(crate::gpu::MAX_JOBS) as usize;
        let mut pending = Vec::with_capacity(cap.min(req.len()));
        let mut allocs = 0usize;
        'req: for b in 0..32 {
            let (mut lo, hi) = (start[b], start[b + 1]);
            while lo < hi {
                let room = cap.saturating_sub(self.jobs.len() + pending.len());
                if room == 0 {
                    break 'req;
                }
                let n = room.min(hi - lo);
                let chunk = &mut by[lo..hi];
                if n < chunk.len() {
                    chunk.select_nth_unstable_by_key(n, ord);
                }
                chunk[..n].sort_unstable_by_key(ord);
                lo += n;
                for &r in &by[lo - n..lo] {
                    let dk = (r[0] & 0xffff, r[1], r[2]);
                    if last == Some(dk) {
                        continue;
                    }
                    last = Some(dk);
                    if self.jobs.len() + pending.len() >= cap {
                        break 'req;
                    }
                    let key = CellKey::new(((r[0] >> 8) & 255) as u8, (r[0] & 255) as u8, r[1], r[2]);
                    let p_req = ((r[0] >> 16) & 255) as u8;
                    let nb_req = ((r[0] >> 25) & 3) as u8;
                    let cell_m = f32::from_bits(r[3]) as f64;
                    let gs = self.gsel.as_mut().unwrap();
                    let mut allocated = false;
                    let slot = match gs.resident.get(&key) {
                        Some(s) if gs.slot_page[s as usize] >= p_req && gs.slot_nb[s as usize] >= nb_req => continue,
                        Some(s) => s,
                        None => match gs.alloc(key, frame) {
                            Some(s) => {
                                allocs += 1;
                                allocated = true;
                                s
                            }
                            None => break 'req,
                        },
                    };
                    let (face, i0, j0, size) = key.footprint();
                    let (ic, jc) = (i0 + size / 2, j0 + size / 2);
                    // The request was produced before this frame's page uploads.
                    // Use newly resident levels up to the cluster vertex grid.
                    let mut want = PageStore::key_at(p_req, face, ic, jc);
                    for level in p_req + 1..=(key.level + 3).min(MAX_PAGE_LEVEL) {
                        let child = PageStore::key_at(level, face, ic, jc);
                        if !self.page_map.contains_key(&child) { break; }
                        want = child;
                    }
                    let (pk, pslot, _) = self.page_slot(gpu, graph, t, want, ic, jc, &mut gen_uploads, Some(0));
                    let coarse = self.coarse_page(gpu, graph, t, pk, key.level as u32 + 3, ic, jc, &mut gen_uploads, Some(0));
                    // terrain-0026: the resident shading pages (levels V + 1, V + 2) for the normal tile
                    let mut fine = [None; 2];
                    let mut nb = 0u8;
                    for (k, f) in fine.iter_mut().enumerate() {
                        let level = key.level + 4 + k as u8;
                        if level > MAX_PAGE_LEVEL {
                            break;
                        }
                        let fk = PageStore::key_at(level, face, ic, jc);
                        let Some(&fs) = self.page_map.get(&fk) else { break };
                        self.pages.used[fs as usize] = self.frame;
                        *f = Some((fk, fs));
                        nb += 1;
                    }
                    let gs = self.gsel.as_mut().unwrap();
                    if allocated {
                        out.gen_new += 1;
                    } else if pk.level > gs.slot_page[slot as usize] {
                        out.gen_finer += 1;
                    } else {
                        out.gen_tile += 1;
                    }
                    gs.slot_page[slot as usize] = pk.level;
                    // a tile for drawn clusters only (selection asks with nb_req > 0) or one that has
                    // one; without a tile to be had the levels are recorded anyway (vertex normals
                    // then) so selection does not ask again
                    let mut tile = gs.slot_tile[slot as usize];
                    let mut from = None;
                    if nb > 0 && tile == NO_TILE && nb_req > 0 {
                        (tile, from) = gs.take_tile(slot).unwrap_or((NO_TILE, None));
                        out.tiles_short += (tile == NO_TILE) as u32;
                    } else if nb == 0 && tile != NO_TILE {
                        gs.tile_free.push(tile);
                        gs.tile_owner[tile as usize] = INVALID;
                        tile = NO_TILE;
                    }
                    gs.slot_tile[slot as usize] = tile;
                    if tile == NO_TILE && nb_req == 0 {
                        nb = 0;
                    }
                    gs.slot_nb[slot as usize] = nb;
                    pending.push((key, want, cell_m, pk, pslot, slot, coarse, fine, tile, nb, from));
                }
            }
        }
        self.gsel.as_mut().unwrap().last_alloc = allocs;
        lap.mark(&mut out, 4);
        // terrain-0020: job setup (anchor, geoid, albedo tiles) is pure per job and about
        // 1 to 5 us each; a fast turn asks for thousands per frame, so build them in parallel
        // (the order, and so the job list, is unchanged)
        {
            use rayon::prelude::*;
            let built: Vec<_> = frame_pool().install(|| pending
                .par_iter()
                .map(|&(key, want, cell_m, pk, pslot, slot, coarse, fine, tile, nb, from)| {
                    let s = Selected { key, page: want, h_ref: cluster_href(t, key, want), cell_m, dist: 0.0 };
                    let mut job = make_job(t, &s, pk, pslot, slot, coarse);
                    set_fine(t, &mut job, key, &fine, tile, nb);
                    // terrain-0026: the slot whose tile this job took shades with vertex
                    // normals (levels baked 0) and asks again if drawn; the job clears it
                    job.fine[0][3] = from.map_or(0, |o| o as i32 + 1);
                    job
                })
                .collect());
            self.jobs.extend(built);
        }
        out.generated = self.jobs.len() as u32;
        lap.mark(&mut out, 5);
        let t1 = Instant::now();

        // this frame's records
        let h_cam = {
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.pos);
            crate::gpu::quantize_href(t.height_at(lat.to_degrees(), lon.to_degrees(), 14).0)
        };
        let cell = CameraCell::new(cam.pos, CAMERA_CELL_LEVEL, h_cam);
        let b: DMat3 = cell.basis;
        let view = View::new(cam);
        let mut selected = LastSelect::next(self.gsel().last.as_ref(), cam, params, frame);
        let planes = selected.planes.map(|p| {
            let n = b.transpose() * p.truncate();
            [n.x as f32, n.y as f32, n.z as f32, p.w as f32]
        });
        let e = b.transpose() * cam.pos;
        let col = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        let l6: Vec<u32> = (0..6u8).map(|f| self.page_map[&PageKey { level: 6, face: f, pi: 0, pj: 0 }]).collect();
        let gs = self.gsel.as_mut().unwrap();
        // dispatch only the levels in use plus CAP_MARGIN (each costs a few us even when
        // empty); a node at the cap that wants to split is counted (`capped`) and the cap
        // follows next readback; when the latest readback was capped, all levels are
        // dispatched once, so a jump in depth settles in one readback round trip instead of
        // one per CAP_MARGIN levels (terrain-0014: the round trip is up to RING frames)
        let cap = match gs.deepest {
            Some(d) if !gs.capped => (d + CAP_MARGIN).max(4),
            _ => params.max_level as u32,
        }
        .min(params.max_level as u32);
        // terrain-0019: the GPU applies edits in parallel, so two edits of one entry in a
        // frame (a child pointer cleared by an eviction and set by an allocation, a page
        // table entry removed and inserted) raced and could leave the older value: resident
        // clusters the selection never reached ("missing" forever). Keep the last per entry.
        if gs.edits.len() > 1 {
            let mut seen = FxHashSet::default();
            let mut kept: Vec<Edit> = gs.edits.iter().rev().filter(|e| seen.insert((e.h[0], e.h[1]))).copied().collect();
            kept.reverse();
            gs.edits = kept;
        }
        assert!(gs.edits.len() <= MAX_EDITS, "too many selection edits in one frame: {}", gs.edits.len());
        let sp = SelParamsGpu {
            faces: whole_globe_faces(&cell, cam.pos),
            planes,
            cam_e: [e.x as f32, e.y as f32, e.z as f32, view.dh as f32],
            basis: [col(b.x_axis), col(b.y_axis), col(b.z_axis)],
            p: [view.ppr as f32, params.target_px as f32, h_cam as f32, (view.dh * view.dh) as f32],
            q: [cap, frame as u32, gs.pt.mask, gs.edits.len() as u32],
            l6a: [l6[0], l6[1], l6[2], l6[3]],
            l6b: [l6[4], l6[5], params.max_level as u32, 0],
            caps: [gs.vertex_slots, REQ_CAP, PREQ_CAP, LEAF_CAP],
            ls: t.ls.state,
            ring: { let (k, g) = crate::select::incidence(); [ring_m(), k as f32, g as f32, preload_splits()] },
        };
        let r = graph.resources();
        let q = &gpu.queue;
        q.write_buffer(r.buffer(SEL_PARAMS), 0, bytemuck::bytes_of(&sp));
        if !gs.edits.is_empty() {
            q.write_buffer(r.buffer(EDITS), 0, bytemuck::cast_slice(&gs.edits));
        }
        let nb = gs.bounds_list.len().min(MAX_BOUNDS);
        if nb > 0 {
            q.write_buffer(r.buffer(BOUNDS_LIST), 0, bytemuck::cast_slice(&gs.bounds_list[..nb]));
        }
        out.edits = gs.edits.len() as u32;
        out.resident = gs.resident.len() as u32;
        {
            let mut sh = gs.shared.borrow_mut();
            sh.edits = gs.edits.len() as u32;
            sh.bounds = nb as u32;
            sh.max_level = cap;
            // the entry is still in flight (GPU more than RING frames behind): no readback
            // this frame; requests and stamp windows follow one frame later
            let free = gs.ring[cur].state.load(Ordering::Acquire) == 0;
            sh.rb = free.then_some((cur, gs.slot_ws, gs.page_ws));
            out.readback_skipped = !free;
        }
        selected.clean = gs.edits.is_empty() && gs.bounds_list.is_empty() && self.jobs.is_empty() && uploads == 0;
        gs.last = Some(selected);
        gs.bounds_list.drain(..nb);
        gs.edits.clear();
        if !self.jobs.is_empty() {
            q.write_buffer(r.buffer(JOBS), 0, bytemuck::cast_slice(&self.jobs));
        }
        let gp = GenParams { ls: t.ls.state, counts: [self.jobs.len() as u32, 0, 0, 0] };
        q.write_buffer(r.buffer(GEN_PARAMS), 0, bytemuck::bytes_of(&gp));
        self.morph_target_px = params.target_px;
        q.write_buffer(r.buffer(DRAW_UNIFORMS), 0, bytemuck::bytes_of(&self.draw_uniforms(cam, cam, look)));
        self.counts.set((self.jobs.len() as u32, 1));
        let t2 = Instant::now();
        out.cpu_residency_ms = (t1 - t0).as_secs_f64() * 1e3;
        out.cpu_select_ms = (t2 - t1).as_secs_f64() * 1e3;
        out
    }

    /// A frame whose selection is the last one's: only the draw uniforms are new.
    fn draw_again(&mut self, gpu: &GpuContext, graph: &FrameGraph, cam: &CameraState, look: &Look, params: &SelectParams, out: &mut GpuFrame) {
        let gs = self.gsel.as_ref().unwrap();
        out.still = true;
        out.resident = gs.resident.len() as u32;
        out.tiles_used = NTILE_COLS * NTILE_COLS - gs.tile_free.len() as u32;
        {
            let mut sh = gs.shared.borrow_mut();
            (sh.edits, sh.bounds, sh.rb) = (0, 0, None);
        }
        self.morph_target_px = params.target_px;
        gpu.queue.write_buffer(graph.resources().buffer(DRAW_UNIFORMS), 0, bytemuck::bytes_of(&self.draw_uniforms(cam, cam, look)));
        self.counts.set((0, 1));
    }

    /// Call after `graph.run_frame`: requests the map of this frame's readback.
    pub fn end_frame(&mut self) {
        let frame = self.frame;
        let gs = self.gsel();
        let Some((cur, sws, pws)) = gs.shared.borrow_mut().rb.take() else { return };
        let rb = &gs.ring[cur];
        rb.frame.set(frame);
        rb.slot_ws.set(sws);
        rb.page_ws.set(pws);
        let st = rb.state.clone();
        st.store(2, Ordering::Release);
        rb.buf.slice(..).map_async(wgpu::MapMode::Read, move |res| {
            st.store(if res.is_ok() { 3 } else { 0 }, Ordering::Release);
        });
        gs.ring_next = (cur + 1) % RING;
        gs.slot_ws = (sws + SLOT_WINDOW) % gs.vertex_slots;
        gs.page_ws = (pws + PAGE_WINDOW) % gs.page_slots;
    }

    /// Allocates and generates the 384 level-3 root clusters (pinned) and uploads the
    /// root slot table. Needs `pin_coarse` first.
    fn init_roots(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain) {
        let frame = self.frame;
        let mut slots = Vec::with_capacity(384);
        let mut dummy = 0u32;
        for k in roots() {
            let gs = self.gsel.as_mut().unwrap();
            let s = gs.alloc(k, frame).expect("slots for roots");
            gs.pinned[s as usize] = true;
            slots.push(s);
            let (face, i0, j0, size) = k.footprint();
            let (ic, jc) = (i0 + size / 2, j0 + size / 2);
            let want = t.page_for(face, ic, jc, k.level + 3);
            let (pk, pslot, _) = self.page_slot(gpu, graph, t, want, ic, jc, &mut dummy, Some(0));
            let coarse = self.coarse_page(gpu, graph, t, pk, k.level as u32 + 3, ic, jc, &mut dummy, Some(0));
            let gs = self.gsel.as_mut().unwrap();
            gs.slot_page[s as usize] = pk.level;
            // skirt depth: 3 cells (was 0, so the roots had 5 cm skirts)
            let cell_m = crate::morph::selection_cell(k.face, k.level, k.i, k.j, 0.0);
            let sel = Selected { key: k, page: want, h_ref: cluster_href(t, k, want), cell_m, dist: 0.0 };
            self.jobs.push(make_job(t, &sel, pk, pslot, s, coarse));
        }
        gpu.queue.write_buffer(graph.resources().buffer(ROOT_SLOTS), 0, bytemuck::cast_slice(&slots));
        let gs = self.gsel.as_mut().unwrap();
        gs.root_slots = slots;
        gs.initialized = true;
    }

    /// Blocks until the GPU is idle and reads back the last frame's desired leaves,
    /// drawn cluster slots and counters (tests and the comparison bench only).
    pub fn read_selection(&mut self, gpu: &GpuContext, graph: &mut FrameGraph) -> (Vec<Leaf>, Vec<CellKey>, [u32; 64]) {
        graph.finish(gpu);
        let r = graph.resources();
        let size = 256 + LEAF_CAP as u64 * 16 + self.vertex_slots as u64 * 16 + 32;
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain.selection.readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(r.buffer(COUNTERS), 0, &dst, 0, 256);
        enc.copy_buffer_to_buffer(r.buffer(LEAVES), 0, &dst, 256, LEAF_CAP as u64 * 16);
        enc.copy_buffer_to_buffer(r.buffer(INSTANCES), 0, &dst, 256 + LEAF_CAP as u64 * 16, self.vertex_slots as u64 * 16);
        enc.copy_buffer_to_buffer(r.buffer(DRAW_ARGS), 0, &dst, size - 32, 32);
        gpu.queue.submit([enc.finish()]);
        dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let data = dst.slice(..).get_mapped_range().expect("mapped");
        let c: [u32; 64] = bytemuck::cast_slice::<u8, u32>(&data[..256]).try_into().unwrap();
        let nl = c[C_LEAF].min(LEAF_CAP) as usize;
        let lv: &[[u32; 4]] = bytemuck::cast_slice(&data[256..256 + nl * 16]);
        let leaves = lv
            .iter()
            .map(|l| Leaf { key: CellKey::new(((l[0] >> 8) & 255) as u8, (l[0] & 255) as u8, l[1], l[2]), page_level: ((l[0] >> 16) & 255) as u8 })
            .collect();
        let args: &[u32] = bytemuck::cast_slice(&data[size as usize - 32..]);
        let ni = (args[1] as usize).min(self.vertex_slots as usize);
        let o = 256 + LEAF_CAP as usize * 16;
        let inst: &[[f32; 4]] = bytemuck::cast_slice(&data[o..o + ni * 16]);
        let gs = self.gsel();
        let drawn = inst.iter().map(|i| gs.slot_key[(i[3].to_bits() & 0x7fff_ffff) as usize].expect("drawn slot has a key")).collect();
        drop(data);
        dst.unmap();
        (leaves, drawn, c)
    }

    /// Frame number of the last `prepare_gpu` (GPU stamps and counters carry it).
    pub fn frame_number(&self) -> u64 {
        self.frame
    }

    /// Resident cluster count (GPU-driven mode).
    pub fn resident_clusters(&self) -> usize {
        self.gsel.as_ref().map_or(0, |g| g.resident.len())
    }
}

// ---------------------------------------------------------------- passes

#[derive(Clone, Copy)]
enum B {
    U(u64),
    R,
    W,
}

fn layout(gpu: &GpuContext, label: &str, entries: &[(u32, B)]) -> wgpu::BindGroupLayout {
    let e: Vec<wgpu::BindGroupLayoutEntry> = entries
        .iter()
        .map(|&(binding, b)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: match b {
                B::U(size) => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(size) },
                B::R => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                B::W => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
            },
            count: None,
        })
        .collect();
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &e })
}

fn pipeline(gpu: &GpuContext, m: &wgpu::ShaderModule, bgl: &wgpu::BindGroupLayout, entry: &str) -> wgpu::ComputePipeline {
    let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(bgl)], immediate_size: 0 });
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: Some(&pl),
        module: m,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

struct BoundsPass {
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    bind: Option<(u64, wgpu::BindGroup)>,
    shared: Rc<RefCell<Shared>>,
}

impl BoundsPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: Rc<RefCell<Shared>>) -> Self {
        let bgl = layout(gpu, "terrain.page_bounds", &[(2, B::R), (5, B::W), (21, B::R)]);
        BoundsPass { pipeline: pipeline(gpu, m, &bgl, "cs_page_bounds"), bgl, bind: None, shared }
    }
}

impl Pass for BoundsPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "terrain.page_bounds", kind: PassKind::Compute, reads: &[PAGES, BOUNDS_LIST], writes: &[PAGE_BOUNDS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.shared.borrow().bounds;
        if n == 0 {
            return;
        }
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.page_bounds"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 2, resource: r.binding(PAGES) },
                    wgpu::BindGroupEntry { binding: 5, resource: r.binding(PAGE_BOUNDS) },
                    wgpu::BindGroupEntry { binding: 21, resource: r.binding(BOUNDS_LIST) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        c.dispatch_workgroups(n, 1, 1);
    }
}

struct SelectPass {
    reset: wgpu::ComputePipeline,
    expand: wgpu::ComputePipeline,
    reset_bgl: wgpu::BindGroupLayout,
    expand_bgl: wgpu::BindGroupLayout,
    binds: Option<(u64, wgpu::BindGroup, Vec<wgpu::BindGroup>)>,
    shared: Rc<RefCell<Shared>>,
}

impl SelectPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: Rc<RefCell<Shared>>) -> Self {
        let sp = std::mem::size_of::<SelParamsGpu>() as u64;
        let reset_bgl = layout(gpu, "terrain.select.reset", &[(0, B::U(sp)), (3, B::W), (4, B::W), (6, B::W), (8, B::W), (9, B::W), (10, B::W), (11, B::W), (13, B::W), (19, B::R)]);
        let expand_bgl = layout(
            gpu,
            "terrain.select.expand",
            &[
                (0, B::U(sp)),
                (1, B::U(16)),
                (2, B::R),
                (3, B::W),
                (4, B::W),
                (5, B::W),
                (6, B::W),
                (7, B::R),
                (8, B::W),
                (9, B::W),
                (10, B::W),
                (12, B::W),
                (13, B::W),
                (14, B::W),
                (15, B::W),
                (16, B::W),
                (17, B::W),
                (18, B::W),
                (20, B::R),
                (22, B::W),
            ],
        );
        SelectPass {
            reset: pipeline(gpu, m, &reset_bgl, "cs_reset"),
            expand: pipeline(gpu, m, &expand_bgl, "cs_expand"),
            reset_bgl,
            expand_bgl,
            binds: None,
            shared,
        }
    }
}

impl Pass for SelectPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "terrain.select",
            kind: PassKind::Compute,
            reads: &[SEL_PARAMS, LEVELS, PAGES, PAGE_BOUNDS, SLOT_META, EDITS, ROOT_SLOTS],
            writes: &[PAGE_TABLE, PAGE_INFO, CHILD, LISTS, COUNTERS, ARGS_A, ARGS_B, INSTANCES, DRAW_ARGS, REQUESTS, PAGE_REQUESTS, LEAVES, SLOT_USED, PAGE_USED, PREQ_SEEN_BUF],
            max_dispatches: 32,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let (edits, max_level) = {
            let s = self.shared.borrow();
            if s.still {
                return;
            }
            (s.edits, s.max_level)
        };
        let r = ctx.resources;
        if self.binds.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let d = &ctx.gpu.device;
            let e = |binding: u32, id: ResourceId| wgpu::BindGroupEntry { binding, resource: r.binding(id) };
            let reset = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.select.reset"),
                layout: &self.reset_bgl,
                entries: &[e(0, SEL_PARAMS), e(3, PAGE_TABLE), e(4, PAGE_INFO), e(6, CHILD), e(8, LISTS), e(9, COUNTERS), e(10, ARGS_A), e(11, ARGS_B), e(13, DRAW_ARGS), e(19, EDITS)],
            });
            let levels: Vec<wgpu::BindGroup> = (0..32u64)
                .map(|l| {
                    d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("terrain.select.expand"),
                        layout: &self.expand_bgl,
                        entries: &[
                            e(0, SEL_PARAMS),
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: r.buffer(LEVELS), offset: l * 256, size: wgpu::BufferSize::new(16) }),
                            },
                            e(2, PAGES),
                            e(3, PAGE_TABLE),
                            e(4, PAGE_INFO),
                            e(5, PAGE_BOUNDS),
                            e(6, CHILD),
                            e(7, SLOT_META),
                            e(8, LISTS),
                            e(9, COUNTERS),
                            e(10, args_of(l + 3)),
                            e(12, INSTANCES),
                            e(13, DRAW_ARGS),
                            e(14, REQUESTS),
                            e(15, PAGE_REQUESTS),
                            e(16, LEAVES),
                            e(17, SLOT_USED),
                            e(18, PAGE_USED),
                            e(20, ROOT_SLOTS),
                            e(22, PREQ_SEEN_BUF),
                        ],
                    })
                })
                .collect();
            self.binds = Some((ctx.generation, reset, levels));
        }
        let (_, reset_bg, level_bgs) = self.binds.as_ref().unwrap();
        let args_a = r.buffer(ARGS_A);
        let args_b = r.buffer(ARGS_B);
        let mut c = ctx.compute();
        c.set_pipeline(&self.reset);
        c.set_bind_group(0, reset_bg, &[]);
        c.dispatch_workgroups(edits.div_ceil(64).max(2), 1, 1);
        c.set_pipeline(&self.expand);
        // one dispatch per three levels (descendants of list L down to L + 3, writes list L + 3)
        for l in (2..max_level).step_by(3) {
            c.set_bind_group(0, &level_bgs[l as usize], &[]);
            c.dispatch_workgroups_indirect(if args_of(l as u64) == ARGS_A { args_a } else { args_b }, l as u64 * 16);
        }
    }
}

/// Indirect arguments of list `level` (2 + 3 d): ARGS_A for even d, ARGS_B for odd;
/// a dispatch reads one and writes the other.
fn args_of(level: u64) -> ResourceId {
    if ((level - 2) / 3).is_multiple_of(2) { ARGS_A } else { ARGS_B }
}

struct ReadbackPass {
    shared: Rc<RefCell<Shared>>,
    ring: Rc<Vec<Readback>>,
}

impl Pass for ReadbackPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "terrain.sel_readback", kind: PassKind::Copy, reads: &[COUNTERS, REQUESTS, PAGE_REQUESTS, SLOT_USED, PAGE_USED], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let Some((cur, sws, pws)) = self.shared.borrow().rb else { return };
        let r = ctx.resources;
        let dst = &self.ring[cur].buf;
        let (slots, pages) = (r.buffer(SLOT_USED), r.buffer(PAGE_USED));
        let sw = SLOT_WINDOW.min((slots.size() / 4) as u32) as u64;
        let pw = PAGE_WINDOW.min((pages.size() / 4) as u32) as u64;
        let enc = ctx.encoder();
        enc.copy_buffer_to_buffer(r.buffer(COUNTERS), 0, dst, RB_COUNTERS, 256);
        enc.copy_buffer_to_buffer(r.buffer(REQUESTS), 0, dst, RB_REQ, REQ_CAP as u64 * 16);
        enc.copy_buffer_to_buffer(r.buffer(PAGE_REQUESTS), 0, dst, RB_PREQ, PREQ_CAP as u64 * 16);
        // windows wrap at the end of the pool: copy in up to two pieces
        let mut copy_win = |src: &wgpu::Buffer, start: u64, n: u64, total: u64, off: u64| {
            let first = n.min(total - start);
            enc.copy_buffer_to_buffer(src, start * 4, dst, off, first * 4);
            if first < n {
                enc.copy_buffer_to_buffer(src, 0, dst, off + first * 4, (n - first) * 4);
            }
        };
        copy_win(slots, sws as u64, sw, slots.size() / 4, RB_SLOTS);
        copy_win(pages, pws as u64, pw, pages.size() / 4, RB_PAGES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page prefetch is centred on the ground below the eye, not on the point the Earth's
    /// centre lines up with it (21 km south at Olympus).
    #[test]
    fn key_under_is_the_cell_below_the_eye() {
        let (lat, lon) = (40.656f64.to_radians(), (-111.79f64).to_radians());
        let k = key_under(stw_planet_shape::geodetic_to_ecef(lat, lon, 3000.0));
        let (t, _) = stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        assert_eq!(k.face, t.face);
        let off = (k.i as i64 - t.i as i64).abs().max((k.j as i64 - t.j as i64).abs());
        assert!(off < 1 << 9, "{off} finest units off"); // a level-23 cell
    }

    /// `terrain.page_bounds` holds the min and max of every node's sample window, for all
    /// pages of a store's coarse levels (the kernel combines 4 x 4 blocks; this reads the
    /// windows one by one).
    #[test]
    fn page_bounds_are_the_windows_min_and_max() {
        if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
            eprintln!("STW_SKIP_GPU=1, skipped");
            return;
        }
        let Ok(t) = Terrain::open_default() else {
            eprintln!("pages not built, skipped");
            return;
        };
        let gpu = GpuContext::headless().expect("GPU");
        let mut graph = FrameGraph::new(&gpu, 2);
        let view = crate::view::by_name("twin-peaks-5km").unwrap();
        let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, 64, 64, 16_384, 4_096, [0.0; 3]);
        tg.pin_coarse(&gpu, &graph, &t.store, 9);
        tg.prepare_gpu(&gpu, &graph, &t, &view.camera(&t, 64, 64), &view.look(), Budget::default(), &SelectParams::default());
        graph.run_frame(&gpu).expect("frame");
        tg.end_frame();
        graph.finish(&gpu);
        let src = graph.resources().buffer(PAGE_BOUNDS);
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: src.size(),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &dst, 0, src.size());
        gpu.queue.submit([enc.finish()]);
        dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let data = dst.slice(..).get_mapped_range().expect("mapped");
        let got: &[u32] = bytemuck::cast_slice(&data);
        assert!(tg.page_map.len() > 100);
        for (key, &slot) in &tg.page_map {
            let w = t.store.get(*key).unwrap().words();
            let q = |x: usize, y: usize| w[(y * 68 + x) / 2] >> (16 * (x & 1)) & 0xffff;
            for e in 0..BOUNDS_WORDS as usize {
                let (x0, y0, n) = if e < 64 { (e % 8 * 8, e / 8 * 8, 12) } else { ((e - 64) % 16 * 4, (e - 64) / 16 * 4, 8) };
                let all = (0..n * n).map(|k| q(x0 + k % n, y0 + k / n));
                let want = all.clone().min().unwrap() | all.max().unwrap() << 16;
                assert_eq!(got[slot as usize * BOUNDS_WORDS as usize + e], want, "{key:?} window {e}");
            }
        }
        assert!(gpu.take_errors().is_empty());
    }

    /// One selection of a resting camera holds for every TAA jitter of it, not for a turn.
    #[test]
    fn a_resting_frustum_covers_every_jitter() {
        let pos = stw_planet_shape::geodetic_to_ecef(0.71, -1.95, 2_000.0);
        let up = pos.normalize();
        let east = DVec3::Z.cross(up).normalize();
        let cam = CameraState::look_to(pos, east, up, 0.9, glam::UVec2::new(1920, 1080), 0.1);
        let px = 1.0 / cam.px_per_rad();
        let turned = |x: f64, y: f64| {
            let mut c = cam;
            c.rot = c.rot * glam::DQuat::from_rotation_y(x * px) * glam::DQuat::from_rotation_x(y * px);
            c
        };
        let jitters: Vec<CameraState> = (0..8).map(stw_render_core::taau::taa_jitter).map(|(x, y)| turned(-x, -y)).collect();
        for a in &jitters {
            let exact = frustum_planes(a);
            assert!(frustum_inside(a, &exact, 0.0));
            let open = open_planes(a, exact, STILL_GUARD_PX * px);
            for b in &jitters {
                assert!(frustum_inside(b, &exact, STILL_GUARD_PX * px));
                assert!(frustum_inside(b, &open, 0.0));
            }
            let last = LastSelect { planes: open, clean: true, ..LastSelect::next(None, a, &SelectParams::default(), 1) };
            let moved = |m: f64| {
                let mut c = *a;
                c.pos += up * m;
                last.covers(&c, &SelectParams::default(), 0.0)
            };
            assert!(moved(0.0) && moved(2e-9) && !moved(1e-5));
            for t in [turned(20.0, 0.0), turned(-20.0, 0.0), turned(0.0, 20.0), turned(0.0, -20.0)] {
                assert!(!frustum_inside(&t, &open, 0.0) && !frustum_inside(&t, &exact, STILL_GUARD_PX * px));
            }
        }
    }

    /// With readbacks trailing by `lag` frames, a jittered camera at rest stops selecting as
    /// soon as the first of its equal selections is back, and any change starts over.
    #[test]
    fn a_resting_camera_stops_selecting_with_frames_in_flight() {
        if !still_on() {
            return;
        }
        let pos = stw_planet_shape::geodetic_to_ecef(0.71, -1.95, 2_000.0);
        let up = pos.normalize();
        let cam = CameraState::look_to(pos, DVec3::Z.cross(up).normalize(), up, 0.9, glam::UVec2::new(1920, 1080), 0.1);
        let params = SelectParams::default();
        let at = |frame: u64| {
            let (x, y) = stw_render_core::taau::taa_jitter(frame);
            let k = 1.0 / cam.px_per_rad();
            let mut c = cam;
            c.rot = c.rot * glam::DQuat::from_rotation_y(-x * k) * glam::DQuat::from_rotation_x(-y * k);
            c
        };
        for lag in 1..=RING as u64 {
            let mut last: Option<LastSelect> = None;
            // frame 20 makes an edit, as a page that arrives late does
            let mut rested = Vec::new();
            for frame in 1..60 {
                let c = at(frame);
                let rb = frame.saturating_sub(lag);
                if frame != 20 && last.as_ref().is_some_and(|l| l.holds(&c, &params, rb)) {
                    rested.push(frame);
                    if frame < 20 {
                        continue;
                    }
                    break;
                }
                let mut l = LastSelect::next(last.as_ref(), &c, &params, frame);
                l.clean = frame != 20;
                last = Some(l);
            }
            // frame 1 exact, frame 2 opened, back `lag` frames later; the edit at 20: clean from 21
            assert_eq!((rested.first(), rested.last()), (Some(&(2 + lag)), Some(&(21 + lag))), "lag {lag}");
        }
    }

    /// terrain-0029: the resident table agrees with a hash map through a churn of inserts
    /// and removals in a small table (long runs, wrap-around), keys at every level.
    #[test]
    fn resident_table_matches_map() {
        let mut t = ResidentTable::new(512);
        let mut m: FxHashMap<CellKey, u32> = FxHashMap::default();
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut keys = Vec::new();
        for n in 0..200_000u32 {
            let r = rnd();
            if keys.len() < 500 && (r & 3 != 0 || keys.is_empty()) {
                let level = (r >> 8) as u8 % 30;
                let side = 1u64 << level;
                let k = CellKey::new((r >> 16) as u8 % 6, level, ((r >> 20) % side) as u32, ((r >> 40) % side) as u32);
                t.insert(&k, n);
                if m.insert(k, n).is_none() {
                    keys.push(k);
                }
            } else {
                let k = keys.swap_remove((r >> 32) as usize % keys.len());
                t.remove(&k);
                m.remove(&k);
            }
            if n % 997 == 0 {
                assert_eq!(t.len(), m.len());
                for k in &keys {
                    assert_eq!(t.get(k), m.get(k).copied());
                }
                let gone = CellKey::new(5, 29, (r >> 3) as u32 & ((1 << 29) - 1), 7);
                assert_eq!(t.get(&gone), m.get(&gone).copied());
            }
        }
    }

    /// The frame's loop finishes while background work holds every worker of the global pool
    /// (on the global pool it would never return here).
    #[test]
    fn frame_loop_runs_while_the_global_pool_is_full() {
        use rayon::prelude::*;
        use std::sync::mpsc::channel;
        let wait = std::time::Duration::from_secs(30);
        let (started, on) = channel();
        let (off, hold) = channel::<()>();
        let hold = std::sync::Arc::new(std::sync::Mutex::new(hold));
        let n = rayon::current_num_threads();
        for _ in 0..n {
            let (started, hold) = (started.clone(), hold.clone());
            rayon::spawn(move || {
                started.send(()).unwrap();
                let _ = hold.lock().unwrap().recv(); // until the test drops `off`
            });
        }
        for _ in 0..n {
            on.recv_timeout(wait).expect("global pool busy");
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(frame_pool().install(|| (0..10_000u64).into_par_iter().sum::<u64>())));
        assert_eq!(rx.recv_timeout(wait).expect("the frame waited for background work"), 49_995_000);
        drop(off);
    }

    /// The GPU page walk relies on nesting: every page has its parent page (level
    /// P - 1 at the same point), so the deepest existing page is reached level by
    /// level. Skipped when the pages have not been built.
    #[test]
    fn page_pyramid_nests() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("pages not built, skipped");
            return;
        };
        let mut n = 0;
        for (&level, lp) in store.levels.range(7..) {
            for d in &lp.dir {
                let parent = PageKey { level: level - 1, face: d.face, pi: d.pi / 2, pj: d.pj / 2 };
                assert!(store.get(parent).is_some(), "page {level} {d:?} has no parent page");
                n += 1;
            }
        }
        assert!(n > 0);
    }

    #[test]
    fn page_table_insert_remove_rebuild() {
        let mut pt = PageTable::new(64);
        let mut edits = Vec::new();
        let keys: Vec<PageKey> = (0..40u32).map(|k| PageKey { level: 6 + (k % 18) as u8, face: (k % 6) as u8, pi: k * 7, pj: k * 3 }).collect();
        for (s, k) in keys.iter().enumerate() {
            pt.insert(*k, s as u32, &mut edits);
        }
        for k in keys.iter().step_by(2) {
            pt.remove(*k, &mut edits);
        }
        pt.maybe_rebuild(&mut edits);
        for (s, k) in keys.iter().enumerate() {
            let (k0, k1) = page_k(*k);
            let got = pt.find(k0, k1).map(|h| pt.e[h][2]);
            assert_eq!(got, if s % 2 == 0 { None } else { Some(s as u32) });
        }
        // the edit log replays to the same table
        let mut g = vec![[INVALID, 0, 0]; 64];
        for e in edits.iter().filter(|e| e.h[0] == 1) {
            g[e.h[1] as usize] = [e.a[0], e.a[1], e.a[2]];
        }
        assert_eq!(g, pt.e);
    }
}
