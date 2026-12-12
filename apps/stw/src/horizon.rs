//! Horizon pages for `lighting.sun` (lighting-gi-0004 integration note, item 3): the app
//! feeds lighting's GPU generator (`horizon_gpu`, lighting-gi-0002) from terrain's data
//! pyramid, because terrain does not publish `terrain.height_pages` yet (terrain-0009).
//!
//! A clipmap of horizon pages around the camera, 3 x 3 pages per level on up to 7
//! cube-sphere levels (`levels`): the finest chosen from the camera height so a page
//! spans about twice the height above the ground (at least `MIN_SPAN_M`, level
//! `FINEST` at most, texels down to 4.8 m), the next four below it, then every second
//! level for reach (finest 21: L21 to L17, L15, L13, about +-117 km). Pages are listed
//! finest first, so the first page containing a point wins.
//!
//! Generation is sliced (lighting-gi-0009): one page at a time, coarse levels first so
//! coverage arrives before detail; its data pages are uploaded first, `MAX_UPLOADS` per
//! frame, then each frame generates `PAIRS` of its 8 sector pairs (by level, from the
//! measured one-page latency). A page is published (gets a descriptor) on the frame its
//! last pair is generated.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glam::{DMat2, DVec2, DVec3};
use stw_lighting_gi::horizon::{HeightPages, KernelParams, PAGE_CELLS, PageData, PageFrame, PageId, surface_height};
use stw_lighting_gi::horizon_gpu::{HorizonGpu, HzJob, TEXEL_WORDS, job, needed_pages};
use stw_lighting_gi::resources::LIGHT_HORIZON_PAGES;
use stw_lighting_gi::sun::HorizonPageDesc;
use stw_planet_shape::{WGS84, enu_basis, finest_to_normal, normal_to_key};
use stw_render_core::{Pass, PassContext, PassDesc, PassKind};
use stw_terrain::{PageKey, PageStore};

/// Finest and coarsest clipmap levels (lighting-gi-0002 measured L9 to L23).
const FINEST: u8 = 21;
const COARSEST: u8 = 9;
/// The finest level never drops below this (at orbit: L15 to L11, L9).
const FINEST_MIN: u8 = 15;
/// Smallest page span (m): level 21 pages span 305 m.
const MIN_SPAN_M: f64 = 300.0;
/// Generated horizon pages kept (128 KB each).
const OUT_PAGES: u32 = 96;
/// Data pages resident for the generator (9.2 KB each); the pool is cleared when full.
const DATA_SLOTS: u32 = 6_144;
/// Data pages uploaded per frame at most.
const MAX_UPLOADS: usize = 96;
/// Sector pairs generated per frame, levels 9 to 21: the most (8, 4, 2, else 1) whose
/// one-page latency stays under 0.08 ms (`horizon-bench timing`, `pairs_per_frame`, RTX
/// 4070 SUPER, lighting-gi-0009; the README budget is 0.10 ms).
const PAIRS: [u32; 13] = [4, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1];
fn pairs_per_frame(level: u8) -> u32 {
    PAIRS[(level.clamp(COARSEST, FINEST) - COARSEST) as usize]
}

/// One page being generated over several frames.
struct Gen {
    id: PageId,
    slot: u32,
    job: HzJob,
    next: u32,
}

/// Clipmap levels for finest level `f`, finest first.
fn levels(f: u8) -> Vec<u8> {
    [0u8, 1, 2, 3, 4, 6, 8].iter().filter(|&&d| f >= COARSEST + d).map(|&d| f - d).collect()
}

/// terrain's pyramid as lighting's [`HeightPages`].
struct Pages<'a>(&'a PageStore);
impl HeightPages for Pages<'_> {
    fn page(&self, id: PageId) -> Option<PageData<'_>> {
        let p = self.0.get(PageKey { level: id.level, face: id.face, pi: id.pi, pj: id.pj })?;
        Some(PageData { q: p.q, offset: p.dir.offset, scale: p.dir.scale })
    }
}

/// What the feed did this frame (stats).
#[derive(Clone, Copy, Debug, Default)]
pub struct HorizonStats {
    pub finest: u8,
    pub coarsest: u8,
    pub descs: u32,
    pub wanted: u32,
    pub uploads: u32,
    /// Pages completed (published) this frame.
    pub generated: u32,
    /// Sector pairs generated this frame (0 to 8).
    pub pairs: u32,
}

pub struct HorizonFeed {
    pub hz: HorizonGpu,
    kp: KernelParams,
    /// Generated pages: output slot and the frame they were last wanted.
    pages: HashMap<PageId, (u32, u64)>,
    /// The page being generated.
    pending: Option<Gen>,
    /// The job slice recorded by `HorizonPass` this frame.
    job: Option<HzJob>,
    frame: u64,
    pub stats: HorizonStats,
}

pub type SharedHorizon = Rc<RefCell<HorizonFeed>>;

impl HorizonFeed {
    pub fn new(gpu: &stw_render_core::GpuContext) -> SharedHorizon {
        Rc::new(RefCell::new(Self {
            hz: HorizonGpu::new(gpu, DATA_SLOTS, 1, 1, OUT_PAGES),
            kp: KernelParams::default(),
            pages: HashMap::new(),
            pending: None,
            job: None,
            frame: 0,
            stats: HorizonStats::default(),
        }))
    }

    /// Plans this frame: uploads data pages, queues at most one job slice for
    /// `HorizonPass`, and returns the descriptors of the generated pages, finest first.
    pub fn update(&mut self, gpu: &stw_render_core::GpuContext, store: &PageStore, camera: DVec3, agl: f64) -> Vec<HorizonPageDesc> {
        self.frame += 1;
        let frame = self.frame;
        let src = Pages(store);
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(camera);
        let n = stw_planet_shape::normal_from_geodetic(lat, lon);
        let finest = finest_level(agl);
        let lv = levels(finest);
        let (key, _) = normal_to_key(n, 32);
        let mut wanted = Vec::with_capacity(lv.len() * 9);
        for &l in &lv {
            let m = (1i64 << (l - 6)) - 1;
            let (pc, pj) = ((key.i >> (38 - l)) as i64, (key.j >> (38 - l)) as i64);
            for dj in -1..=1 {
                for di in -1..=1 {
                    let (a, b) = (pc + di, pj + dj);
                    if (0..=m).contains(&a) && (0..=m).contains(&b) {
                        wanted.push(PageId { level: l, face: key.face, pi: a as u32, pj: b as u32 });
                    }
                }
            }
        }
        let mut st = HorizonStats { finest, coarsest: *lv.last().unwrap(), wanted: wanted.len() as u32, ..Default::default() };
        for id in &wanted {
            if let Some(p) = self.pages.get_mut(id) {
                p.1 = frame;
            }
        }
        // A page that left the clipmap mid-generation is dropped.
        if self.pending.as_ref().is_some_and(|g| !wanted.contains(&g.id)) {
            self.pending = None;
        }
        // Next missing page, coarsest first: upload its data (the pool is only touched
        // between pages), then start generating it.
        if self.pending.is_none()
            && let Some(&id) = wanted.iter().rev().find(|id| !self.pages.contains_key(id))
        {
            let f = page_frame(&src, id);
            let exists = |p: PageId| store.get(PageKey { level: p.level, face: p.face, pi: p.pi, pj: p.pj }).is_some();
            let need = needed_pages(id, f.cell_m, &self.kp, &exists);
            let missing: Vec<PageId> = need.iter().copied().filter(|p| !self.hz.has(*p)).collect();
            if self.hz.resident() + missing.len() > self.hz.page_slots as usize {
                self.hz.clear_pages();
            }
            let missing: Vec<PageId> = need.iter().copied().filter(|p| !self.hz.has(*p)).collect();
            let batch = &missing[..missing.len().min(MAX_UPLOADS)];
            if !batch.is_empty() {
                st.uploads = self.hz.upload(gpu, &src, batch).unwrap_or(0) as u32;
            }
            if batch.len() == missing.len()
                && let Some(slot) = self.free_slot(frame)
            {
                self.pending = Some(Gen { id, slot, job: job(&f, slot), next: 0 });
            }
        }
        // This frame's slice of the page being generated.
        if let Some(g) = self.pending.as_mut() {
            let take = pairs_per_frame(g.id.level).min(TEXEL_WORDS as u32 - g.next);
            self.job = Some(g.job.slice(g.next, take));
            g.next += take;
            st.pairs = take;
            if g.next == TEXEL_WORDS as u32 {
                self.pages.insert(g.id, (g.slot, frame));
                st.generated = 1;
                self.pending = None;
            }
        }
        let descs: Vec<HorizonPageDesc> = wanted.iter().filter_map(|id| self.pages.get(id).map(|&(slot, _)| desc(&src, *id, slot))).collect();
        st.descs = descs.len() as u32;
        self.stats = st;
        descs
    }

    /// A free output slot, else the least recently wanted page's (never one wanted now).
    fn free_slot(&mut self, frame: u64) -> Option<u32> {
        if (self.pages.len() as u32) < OUT_PAGES {
            let used: std::collections::HashSet<u32> = self.pages.values().map(|v| v.0).collect();
            return (0..OUT_PAGES).find(|s| !used.contains(s));
        }
        let (&old, &(slot, last)) = self.pages.iter().min_by_key(|(_, v)| v.1)?;
        if last == frame {
            return None;
        }
        self.pages.remove(&old);
        Some(slot)
    }
}

/// Finest clipmap level: a page (64 cells) spans about twice the camera height above
/// the ground.
fn finest_level(h: f64) -> u8 {
    let face_m = std::f64::consts::FRAC_PI_2 * WGS84.a;
    let l = (face_m * PAGE_CELLS as f64 / (2.0 * h).max(MIN_SPAN_M)).log2().floor();
    (l as i64).clamp(FINEST_MIN as i64, FINEST as i64) as u8
}

/// Data surface height at the page centre (the centre sample).
fn centre_height(src: &Pages, id: PageId) -> f64 {
    let c = |p: u32| (p * PAGE_CELLS) as f64 + 32.5;
    surface_height(src, id.face, id.level, c(id.pi), c(id.pj))
}

/// Page frame anchored at the data surface height of the page centre.
fn page_frame(src: &Pages, id: PageId) -> PageFrame {
    PageFrame::new(id, centre_height(src, id))
}

/// Lattice point at texel-corner coordinates (x, y) of page `id` (texel centres at +0.5).
fn lattice(id: PageId, x: f64, y: f64, h: f64) -> DVec3 {
    let s = (1u64 << (32 - id.level)) as f64;
    let i = (((id.pi * PAGE_CELLS) as f64 + x) * s) as u64;
    let j = (((id.pj * PAGE_CELLS) as f64 + y) * s) as u64;
    WGS84.point_from_normal(finest_to_normal(id.face, i, j), h)
}

/// The affine map from world position to texel coordinates, fitted at the page centre.
/// `axis_u` / `axis_v` are the dual basis of the texel steps times `texel_m`, so the
/// shader's `dot(r, axis) / texel_m` is exact to first order on the (non-square,
/// non-orthogonal) cube-sphere texels.
fn desc(src: &Pages, id: PageId, slot: u32) -> HorizonPageDesc {
    let h = centre_height(src, id);
    let c = lattice(id, 32.0, 32.0, h);
    let pu = (lattice(id, 64.0, 32.0, h) - lattice(id, 0.0, 32.0, h)) / 64.0;
    let pv = (lattice(id, 32.0, 64.0, h) - lattice(id, 32.0, 0.0, h)) / 64.0;
    let g = DMat2::from_cols(DVec2::new(pu.dot(pu), pu.dot(pv)), DVec2::new(pu.dot(pv), pv.dot(pv))).inverse();
    let du = pu * g.col(0).x + pv * g.col(0).y;
    let dv = pu * g.col(1).x + pv * g.col(1).y;
    let texel_m = (pu.length() * pv.length()).sqrt();
    let origin = c - pu * 32.0 - pv * 32.0;
    let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(origin);
    let enu = enu_basis(stw_planet_shape::normal_from_geodetic(lat, lon));
    HorizonPageDesc {
        origin,
        axis_u: du * texel_m,
        axis_v: dv * texel_m,
        up: enu.z_axis,
        north: enu.y_axis,
        texel_m,
        side: PAGE_CELLS,
        slot,
        curvature: 1.0 / origin.length(),
    }
}

/// `app.horizon_pages` (copy kind, compute inside): records the frame's page job into
/// `light.horizon_pages`, which is the generator's output buffer (imported by the engine).
pub struct HorizonPass(pub SharedHorizon);

impl Pass for HorizonPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "app.horizon_pages", kind: PassKind::Copy, reads: &[], writes: &[LIGHT_HORIZON_PAGES], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut f = self.0.borrow_mut();
        let Some(j) = f.job.take() else { return };
        let gpu = ctx.gpu;
        f.hz.dispatch_pages(gpu, ctx.encoder(), &[j], &f.kp, None);
    }
}
