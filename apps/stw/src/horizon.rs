//! Horizon pages for `lighting.sun` (lighting-gi-0004 integration note, item 3): the app
//! feeds lighting's GPU generator (`horizon_gpu`, lighting-gi-0002) from terrain's data
//! pyramid, because terrain does not publish `terrain.height_pages` yet (terrain-0009).
//!
//! A clipmap of horizon pages around the camera: `LEVELS` cube-sphere levels, 3 x 3 pages
//! each, the finest chosen from the camera height so a page spans about twice the height
//! above the ground (at least 2.4 km, level 18 at most). Pages are listed finest first, so the first page
//! containing a point wins. At most one page is generated per frame (coarse levels first,
//! so coverage arrives before detail) and its data pages are uploaded over earlier frames,
//! `MAX_UPLOADS` at a time: steady flight costs one page job on frames that cross a page.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use glam::{DMat2, DVec2, DVec3};
use stw_lighting_gi::horizon::{HeightPages, KernelParams, PAGE_CELLS, PageData, PageFrame, PageId, surface_height};
use stw_lighting_gi::horizon_gpu::{HorizonGpu, HzJob, job, needed_pages};
use stw_lighting_gi::resources::LIGHT_HORIZON_PAGES;
use stw_lighting_gi::sun::HorizonPageDesc;
use stw_planet_shape::{WGS84, enu_basis, finest_to_normal, normal_to_key};
use stw_render_core::{Pass, PassContext, PassDesc, PassKind};
use stw_terrain::{PageKey, PageStore};

/// Levels of the clipmap (the descriptor list holds `LEVELS x 9` <= 64 pages).
pub const LEVELS: u8 = 6;
/// Finest and coarsest clipmap levels (lighting-gi-0002 measured L9 to L23).
const FINEST: u8 = 18;
const COARSEST: u8 = 9;
/// Generated horizon pages kept (128 KB each).
const OUT_PAGES: u32 = 96;
/// Data pages resident for the generator (9.2 KB each); the pool is cleared when full.
const DATA_SLOTS: u32 = 6_144;
/// Data pages uploaded per frame at most.
const MAX_UPLOADS: usize = 96;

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
    pub descs: u32,
    pub wanted: u32,
    pub uploads: u32,
    pub generated: u32,
}

pub struct HorizonFeed {
    pub hz: HorizonGpu,
    kp: KernelParams,
    /// Generated pages: output slot and the frame they were last wanted.
    pages: HashMap<PageId, (u32, u64)>,
    /// The job recorded by `HorizonPass` this frame.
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
            job: None,
            frame: 0,
            stats: HorizonStats::default(),
        }))
    }

    /// Plans this frame: uploads data pages, queues at most one page job for
    /// `HorizonPass`, and returns the descriptors of the generated pages, finest first.
    pub fn update(&mut self, gpu: &stw_render_core::GpuContext, store: &PageStore, camera: DVec3, agl: f64) -> Vec<HorizonPageDesc> {
        self.frame += 1;
        let frame = self.frame;
        let src = Pages(store);
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(camera);
        let n = stw_planet_shape::normal_from_geodetic(lat, lon);
        let finest = finest_level(agl);
        let (key, _) = normal_to_key(n, 32);
        let mut wanted = Vec::with_capacity(LEVELS as usize * 9);
        for l in (finest.saturating_sub(LEVELS - 1).max(COARSEST)..=finest).rev() {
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
        let mut st = HorizonStats { finest, wanted: wanted.len() as u32, ..Default::default() };
        for id in &wanted {
            if let Some(p) = self.pages.get_mut(id) {
                p.1 = frame;
            }
        }
        // One missing page, coarsest first: upload its data, then generate it.
        if let Some(&id) = wanted.iter().rev().find(|id| !self.pages.contains_key(id)) {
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
                self.job = Some(job(&f, slot));
                self.pages.insert(id, (slot, frame));
                st.generated = 1;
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
    let l = (face_m * PAGE_CELLS as f64 / (2.0 * h).max(2_400.0)).log2().floor();
    (l as i64).clamp(COARSEST as i64 + LEVELS as i64 - 1, FINEST as i64) as u8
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
