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

use glam::{DMat2, DMat4, DVec2, DVec3, DVec4};
use stw_lighting_gi::horizon::{HeightPages, KernelParams, PAGE_CELLS, PageData, PageFrame, PageId, SECTORS, surface_height};
use stw_lighting_gi::horizon_gpu::{HorizonGpu, HzJob, job, job_arc, needed_pages};
use stw_lighting_gi::resources::LIGHT_HORIZON_PAGES;
use stw_lighting_gi::sun::HorizonPageDesc;
use stw_planet_shape::{WGS84, enu_basis, finest_to_normal, normal_to_key};
use stw_render_core::{Pass, PassContext, PassDesc, PassKind};
use stw_terrain::{PageKey, PageStore};

/// Levels of the clipmap (the descriptor list holds `LEVELS x 9` clipmap pages plus up to
/// `TARGET_PAGES` targets and the pages still fading out, <= 128).
pub const LEVELS: u8 = 6;
/// Finest and coarsest clipmap levels (lighting-gi-0002 measured L9 to L23).
const FINEST: u8 = 18;
/// March levels of a horizon page generated per frame (lighting-gi-0010; a page has
/// level - 5 of them, about 5 frames at L19; 3 since lighting-gi-0014 made target pages
/// finer, which kept the per-frame job cost at main's). `STW_HZ_LEVELS` overrides it (A/B; 64 is a
/// whole page per frame).
const LEVELS_PER_FRAME_DEFAULT: u32 = 3;
const COARSEST: u8 = 9;
/// Generated horizon pages kept (128 KB each). As many again hold the arc pages (hour-0630):
/// page slot s has its finer horizons around the sun in slot `OUT_PAGES + s`.
const OUT_PAGES: u32 = 128;
/// `STW_HZ_ARC=0`: the sun's horizon from the 16 sectors alone (A/B).
fn arc_on() -> bool {
    std::env::var("STW_HZ_ARC").map_or(true, |v| v != "0")
}
/// View-targeted pages (lighting-gi-0010): where the plan rays hit visible ground, horizon
/// pages up to TARGET_LEVELS finer than the clipmap level there, the finest whose texel is
/// at least TARGET_TEXEL_PX pixel footprints (texels near the prefilter scale of the sun and
/// sky terms), at most TARGET_FINEST and TARGET_PAGES pages, nearest first. Their content
/// is a function of the page address alone; only which pages exist follows the view.
const TARGET_LEVELS: u8 = 4;
const TARGET_FINEST: u8 = 21;
const TARGET_TEXEL_PX: f64 = 2.0;
const TARGET_PAGES: usize = 48;
/// `STW_HZK=a,b,..` (lighting-gi-0014 research knobs; empty or unset entries keep the
/// default): 0 TARGET_TEXEL_PX, 1 TARGET_LEVELS, 2 TARGET_PAGES, 3 near steps,
/// 4 NEAR_RANGE_TEXELS, 5 NEAR_MAX_LEVELS, 6 and 7 NEAR_GRID, 8 NEAR_RAYS_PER_FRAME, 9 NEAR_FOOTPRINT, 10 NEAR_LATERAL, 11 near march start in footprints.
pub fn hzk(i: usize, default: f64) -> f64 {
    std::env::var("STW_HZK").ok().and_then(|v| v.split(',').nth(i).and_then(|x| x.parse().ok())).unwrap_or(default)
}
fn near_grid() -> (u32, u32) {
    (hzk(6, NEAR_GRID.0 as f64) as u32, hzk(7, NEAR_GRID.1 as f64) as u32)
}
/// Frames over which a page fades in after it is generated and out after it is last
/// wanted (against the next coarser page): level changes are not pops. `STW_HZ_FADE`
/// overrides it (A/B; 1 is a hard switch).
fn fade_frames() -> u64 {
    std::env::var("STW_HZ_FADE").ok().and_then(|v| v.parse().ok()).unwrap_or(30).max(1)
}
/// Data pages resident for the generator (9.2 KB each); the pool is cleared when full.
const DATA_SLOTS: u32 = 6_144;
/// Data pages uploaded per frame at most (96 cost 2.0 to 2.4 ms of CPU at startup on the
/// L40S and 59 about 1.6 ms, lighting-gi-0011; 48 keeps a frame well under 2 ms).
const MAX_UPLOADS: usize = 48;
/// Near-terrain march (lighting-gi-0010): screen grid of CPU rays that find the visible
/// ground, cast NEAR_RAYS_PER_FRAME per frame (lighting-gi-0011: the whole 32 x 20 grid in
/// one frame took 45 ms on the L40S and hitched turns, and a ray to the 80 km limit about
/// 0.4 ms; now a 24 x 15 grid to NEAR_RAY_MAX_M, a full plan in 360 / 4 = 90 frames,
/// replacing the previous one when complete), and the march's parameters as `lighting.sun`
/// uses them: 7 levels below the page level (vv014: 4 stopped at level 22 and only the
/// largest clefts cast shadows, 7 reaches level 23), cell >= 1 footprint, range 4.4 page
/// texels.
const NEAR_GRID: (u32, u32) = (24, 15);
const NEAR_RAYS_PER_FRAME: u32 = 4;
/// Rays per frame are this many times more while there is no complete plan (lighting-gi-0016).
const FIRST_PLAN_RAY_FACTOR: u32 = 3;
/// Plan rays stop here: farther ground is covered by the horizon pages' own levels.
const NEAR_RAY_MAX_M: f64 = 40_000.0;
const NEAR_MAX_LEVELS: u8 = 7;
const NEAR_FOOTPRINT: f64 = 1.0;
const NEAR_RANGE_TEXELS: f64 = 4.4;
/// Data pages requested to each side of a plan ray's sun path (lighting-gi-0016).
const NEAR_LATERAL: u32 = 1;
/// Level of the heights the CPU rays are cast against (150 m cells).
const NEAR_RAY_LEVEL: u8 = 16;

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
    /// View-targeted pages wanted (lighting-gi-0010).
    pub targets: u32,
    pub uploads: u32,
    pub generated: u32,
    /// Near-terrain march: data pages wanted, of them resident, finest level wanted.
    pub near_wanted: u32,
    pub near_resident: u32,
    pub near_finest: u8,
}

/// The view the near-terrain pages are planned for.
#[derive(Clone, Copy, Debug)]
pub struct NearView {
    /// Camera-relative clip -> position (reversed Z).
    pub inv_view_proj: DMat4,
    /// Radians per pixel.
    pub px_angle: f64,
    /// Unit direction to the sun (ECEF).
    pub sun: DVec3,
}

pub struct HorizonFeed {
    pub hz: HorizonGpu,
    kp: KernelParams,
    /// Generated pages: output slot, the frame they were last wanted, the frame generated,
    /// and whether they were generated as view targets (near march from the coarser page).
    pages: HashMap<PageId, (u32, u64, u64, bool)>,
    /// Arc page of each page: the slot it belongs to, the arc and the frame it was made.
    arcs: HashMap<PageId, (u32, u32, u64)>,
    /// View-targeted pages (lighting-gi-0010) from the last complete plan, nearest first,
    /// and the plan in progress.
    targets: Vec<PageId>,
    target_hits: Vec<(f64, PageId)>,
    /// The page being generated, `levels_per_frame()` march levels a frame (lighting-gi-0010:
    /// a whole page in one frame cost up to 4.7 ms on the L40S and hitched turns). It joins
    /// `pages` on the frame its last levels are recorded.
    in_gen: Option<Gen>,
    /// What `HorizonPass` records this frame: (job, march levels n0 .. n1, n1 0: to the end).
    /// With sweep pages, up to `pages_per_frame()` whole-page jobs (lighting-gi-0016).
    job: Option<(HzJob, u32, u32)>,
    sweep_jobs: Vec<HzJob>,
    frame: u64,
    pub stats: HorizonStats,
    /// Data pages the near-terrain march wants (nearest first), from the last complete plan.
    near: Vec<PageId>,
    /// The plan in progress: next grid ray and the hits so far (distance, page).
    near_next: u32,
    near_hits: Vec<(f64, PageId)>,
    /// A complete near plan exists (lighting-gi-0016: the first one is used while it grows).
    plan_done: bool,
}

pub type SharedHorizon = Rc<RefCell<HorizonFeed>>;

/// Sweep pages (lighting-gi-0009, -0016) are generated whole in one frame; the per-texel
/// kernel (`STW_HZ_SWEEP=0`, A/B) keeps `LEVELS_PER_FRAME_DEFAULT` march levels a frame.
fn sweep_on() -> bool {
    std::env::var("STW_HZ_SWEEP").map_or(true, |v| v != "0")
}

/// Sweep pages generated per frame at most (`STW_HZ_PAGES` overrides, up to
/// `MAX_PAGES_PER_FRAME`).
const PAGES_PER_FRAME_DEFAULT: usize = 1;
const MAX_PAGES_PER_FRAME: u32 = 8;
fn pages_per_frame() -> usize {
    std::env::var("STW_HZ_PAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(PAGES_PER_FRAME_DEFAULT).clamp(1, MAX_PAGES_PER_FRAME as usize)
}

/// Whether page `id` (corners, edge midpoints and centre at its centre height) projects
/// into the view (with a 20% margin), or contains the camera.
fn page_in_view(src: &Pages, id: PageId, camera: DVec3, vp: &DMat4) -> bool {
    let h = centre_height(src, id);
    let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(
        stw_planet_shape::ecef_to_geodetic(camera).0,
        stw_planet_shape::ecef_to_geodetic(camera).1,
    ), 32);
    if k.face == id.face && (k.i >> (38 - id.level)) == id.pi && (k.j >> (38 - id.level)) == id.pj {
        return true;
    }
    [0.0, 32.0, 64.0].iter().any(|&x| {
        [0.0, 32.0, 64.0].iter().any(|&y| {
            let c = *vp * (lattice(id, x, y, h) - camera).extend(1.0);
            c.w > 0.0 && (c.x / c.w).abs() <= 1.2 && (c.y / c.w).abs() <= 1.2
        })
    })
}

fn levels_per_frame() -> u32 {
    let d = if sweep_on() { 64 } else { LEVELS_PER_FRAME_DEFAULT };
    std::env::var("STW_HZ_LEVELS").ok().and_then(|v| v.parse().ok()).unwrap_or(d).clamp(1, 64)
}

/// A horizon page in generation (see `HorizonFeed::in_gen`).
struct Gen {
    id: PageId,
    job: HzJob,
    slot: u32,
    /// Next march level to record, and the last level (page level - 6).
    level: u32,
    levels: u32,
    target: bool,
}

impl HorizonFeed {
    pub fn new(gpu: &stw_render_core::GpuContext) -> SharedHorizon {
        Rc::new(RefCell::new(Self {
            hz: HorizonGpu::new(gpu, DATA_SLOTS, MAX_PAGES_PER_FRAME, 1, 2 * OUT_PAGES),
            kp: if sweep_on() { KernelParams::default() } else { KernelParams::per_texel() },
            pages: HashMap::new(),
            arcs: HashMap::new(),
            in_gen: None,
            job: None,
            sweep_jobs: Vec::new(),
            frame: 0,
            stats: HorizonStats::default(),
            near: Vec::new(),
            near_next: 0,
            near_hits: Vec::new(),
            plan_done: false,
            targets: Vec::new(),
            target_hits: Vec::new(),
        }))
    }

    /// Plans this frame: uploads data pages, queues at most one page job for
    /// `HorizonPass`, and returns the descriptors of the generated pages, finest first.
    pub fn update(&mut self, gpu: &stw_render_core::GpuContext, store: &PageStore, camera: DVec3, agl: f64, view: Option<&NearView>) -> Vec<HorizonPageDesc> {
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
        let clip = wanted.len();
        let extra: Vec<PageId> = self.targets.iter().copied().filter(|t| !wanted.contains(t)).collect();
        wanted.extend(extra);
        let mut st = HorizonStats { finest, wanted: wanted.len() as u32, targets: (wanted.len() - clip) as u32, ..Default::default() };
        for id in &wanted {
            if let Some(p) = self.pages.get_mut(id) {
                p.1 = frame;
            }
        }
        // Fill the camera column from coarse to fine before the outer
        // ring. A stationary observer should not wait for the whole
        // valley to load before a nearby ridge blocks the sun.
        let pages = wanted[..clip].iter().rev();
        let centers = pages.clone().filter(|id| {
            id.pi == key.i >> (38 - id.level) && id.pj == key.j >> (38 - id.level)
        });
        let next = centers.clone().chain(pages).chain(&wanted[clip..])
            .find(|id| !self.pages.contains_key(id)).copied();
        // The arc of 22.5 deg that holds the sun, seen from the camera (hour-0630).
        let arc = view.filter(|_| sweep_on() && arc_on()).map(|v| {
            let enu = enu_basis(n);
            let az = v.sun.dot(enu.x_axis).atan2(v.sun.dot(enu.y_axis)).rem_euclid(std::f64::consts::TAU);
            ((az / std::f64::consts::TAU * SECTORS as f64) as u32).min(SECTORS as u32 - 1)
        });
        if sweep_on() {
            // lighting-gi-0016: sweep pages cost about 0.2 ms whole, so several per frame,
            // in screen order: clipmap pages in view (coarsest first), the targets (nearest
            // first), then the clipmap pages out of view.
            let vp = view.map(|v| v.inv_view_proj.inverse());
            let in_view = |id: &PageId| vp.is_none_or(|vp| page_in_view(&src, *id, camera, &vp));
            // The camera column goes first (as below); a page listed twice is generated once.
            let mut listed = std::collections::HashSet::new();
            let order: Vec<PageId> = centers
                .clone()
                .chain(wanted[..clip].iter().rev().filter(|id| in_view(id)))
                .chain(wanted[clip..].iter())
                .chain(wanted[..clip].iter().rev().filter(|id| !in_view(id)))
                .filter(|id| listed.insert(**id))
                .copied()
                .collect();
            // Pages first; with none missing, the arc pages in the same order.
            let mut todo: Vec<(PageId, Option<u32>)> = order.iter().filter(|id| !self.pages.contains_key(id)).map(|&id| (id, None)).collect();
            if todo.is_empty() && let Some(a) = arc {
                let made = |id: &PageId| self.arcs.get(id).is_some_and(|&(slot, x, _)| x == a && self.pages[id].0 == slot);
                todo = order.iter().filter(|id| !made(id)).map(|&id| (id, Some(a))).collect();
            }
            let exists = |p: PageId| store.get(PageKey { level: p.level, face: p.face, pi: p.pi, pj: p.pj }).is_some();
            let mut budget = MAX_UPLOADS;
            for (id, arc) in todo.into_iter().take(pages_per_frame()) {
                let f = page_frame(&src, id);
                let need = needed_pages(id, f.cell_m, &self.kp, &exists);
                let missing: Vec<PageId> = need.iter().copied().filter(|p| !self.hz.has(*p)).collect();
                if self.hz.resident() + missing.len() > self.hz.page_slots as usize {
                    if !self.sweep_jobs.is_empty() {
                        break; // never clear the pool under this frame's earlier jobs
                    }
                    self.hz.clear_pages();
                }
                let missing: Vec<PageId> = need.iter().copied().filter(|p| !self.hz.has(*p)).collect();
                let batch = &missing[..missing.len().min(budget)];
                if !batch.is_empty() {
                    let n = self.hz.upload_at(gpu, &src, batch, frame as u32).unwrap_or(0);
                    st.uploads += n as u32;
                    budget -= batch.len();
                }
                if batch.len() < missing.len() {
                    break;
                }
                if let Some(a) = arc {
                    let slot = self.pages[&id].0;
                    self.sweep_jobs.push(job_arc(&f, OUT_PAGES + slot, a));
                    self.arcs.insert(id, (slot, a, frame));
                    st.generated += 1;
                    continue;
                }
                let Some(slot) = self.free_slot(frame) else { break };
                self.sweep_jobs.push(job(&f, slot));
                self.pages.insert(id, (slot, frame, frame, !wanted[..clip].contains(&id)));
                st.generated += 1;
            }
        } else if let Some(g) = self.in_gen.as_mut() {
            // continue the page in progress (its data stays resident: the pool is only
            // cleared by this branch's start, and a near-plan clear below restarts it)
            let n1 = g.level + levels_per_frame();
            let last = n1 > g.levels;
            self.job = Some((g.job, g.level, if last { 0 } else { n1 }));
            g.level = n1;
            st.generated = 1;
            if last {
                let g = self.in_gen.take().unwrap();
                self.pages.insert(g.id, (g.slot, frame, frame, g.target));
            }
        } else if let Some(id) = next {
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
                st.uploads = self.hz.upload_at(gpu, &src, batch, frame as u32).unwrap_or(0) as u32;
            }
            if batch.len() == missing.len()
                && let Some(slot) = self.free_slot(frame)
            {
                let j = job(&f, slot);
                let n1 = levels_per_frame();
                let levels = id.level as u32 - 6;
                let last = n1 > levels;
                self.job = Some((j, 0, if last { 0 } else { n1 }));
                st.generated = 1;
                let g = Gen { id, job: j, slot, level: n1, levels, target: !wanted[..clip].contains(&id) };
                if last {
                    self.pages.insert(id, (slot, frame, frame, g.target));
                } else {
                    self.in_gen = Some(g);
                }
            }
        }
        // Near-terrain data pages (lighting-gi-0010): a fixed number of plan rays per frame
        // (deterministic in frames, so headless runs repeat), the plan swapped in when its
        // grid is done; uploaded with what is left of this frame's budget.
        if let Some(v) = view {
            let total = near_grid().0 * near_grid().1;
            // lighting-gi-0016: until the first plan completes (startup, or after a jump that
            // dropped it), 3x the rays and the partial plan is used as it grows.
            let first = !self.plan_done;
            let rays = hzk(8, NEAR_RAYS_PER_FRAME as f64) as u32 * if first { FIRST_PLAN_RAY_FACTOR } else { 1 };
            let end = (self.near_next + rays).min(total);
            // `STW_HZ_TARGETS=0`: clipmap only (as before lighting-gi-0010's targets);
            // `STW_HZ_TARGETS=N`: targets from frame N on (A/B and pop measurements)
            let after: u64 = std::env::var("STW_HZ_TARGETS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
            let targets_on = after != 0 && frame >= after;
            for r in self.near_next..end {
                let tg = targets_on.then_some(&mut self.target_hits);
                near_ray(&src, store, camera, v, &wanted[..clip], r, &mut self.near_hits, tg);
            }
            self.near_next = end;
            let dedup = |mut hits: Vec<(f64, PageId)>| -> Vec<PageId> {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut seen = std::collections::HashSet::new();
                hits.into_iter().filter_map(|(_, p)| seen.insert(p).then_some(p)).collect()
            };
            if first && end < total {
                self.near = dedup(self.near_hits.clone());
                let mut t = dedup(self.target_hits.clone());
                t.truncate(hzk(2, TARGET_PAGES as f64) as usize);
                self.targets = t;
            }
            if end == total {
                self.plan_done = true;
                self.near = dedup(std::mem::take(&mut self.near_hits));
                let mut t = dedup(std::mem::take(&mut self.target_hits));
                // `STW_HZ_TARGETS=0`: clipmap only (A/B)
                t.truncate(hzk(2, TARGET_PAGES as f64) as usize);
                self.targets = t;
                self.near_next = 0;
            }
            let missing: Vec<PageId> = self.near.iter().copied().filter(|p| !self.hz.has(*p)).collect();
            let budget = MAX_UPLOADS.saturating_sub(st.uploads as usize);
            if self.hz.resident() + missing.len().min(budget) > self.hz.page_slots as usize {
                self.hz.clear_pages();
                // the page in progress lost its data: start it again (its slot is unused)
                self.in_gen = None;
            }
            let batch = &missing[..missing.len().min(budget)];
            if !batch.is_empty() {
                st.uploads += self.hz.upload_at(gpu, &src, batch, frame as u32).unwrap_or(0) as u32;
            }
            st.near_wanted = self.near.len() as u32;
            st.near_resident = self.near.iter().filter(|p| self.hz.has(**p)).count() as u32;
            st.near_finest = self.near.iter().map(|p| p.level).max().unwrap_or(0);
        }
        // Descriptors finest first: the pages wanted now and those still fading out, each
        // with its fade against the next coarser page.
        let fade_n = fade_frames();
        let mut live: Vec<(PageId, u32, f32, bool)> = self
            .pages
            .iter()
            .filter(|(_, v)| v.1 + fade_n >= frame)
            .map(|(id, &(slot, last, born, target))| {
                let fin = (frame - born) as f32 / fade_n as f32;
                let fout = 1.0 - (frame - last) as f32 / fade_n as f32;
                (*id, slot, fin.min(fout).clamp(0.0, 1.0), target)
            })
            .collect();
        let arc_of = |id: PageId, slot: u32| {
            let &(s, a, born) = self.arcs.get(&id)?;
            (s == slot && Some(a) == arc).then_some((OUT_PAGES + slot, a, (frame - born) as f32 / fade_n as f32))
        };
        live.sort_by_key(|(id, _, _, _)| (std::cmp::Reverse(id.level), id.face, id.pi, id.pj));
        let descs: Vec<HorizonPageDesc> =
            live.iter().map(|&(id, slot, fade, target)| HorizonPageDesc { fade, near_from_coarser: target, arc: arc_of(id, slot), ..desc(&src, id, slot) }).collect();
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
        let (&old, &(slot, last, _, _)) = self.pages.iter().min_by_key(|(_, v)| v.1)?;
        if last + fade_frames() >= frame {
            return None;
        }
        self.pages.remove(&old);
        Some(slot)
    }
}

/// Data pages for the near-terrain march: CPU rays on a screen grid find the visible
/// ground; at each hit, the finest data level whose cell is at least NEAR_FOOTPRINT
/// pixel footprints (at most NEAR_MAX_LEVELS below the clipmap page level there), and the
/// pages under the march from the hit toward the sun out to the page's r_h. This casts grid
/// ray `r` (row-major over NEAR_GRID) and appends its (distance, page) hits.
#[allow(clippy::too_many_arguments)]
fn near_ray(src: &Pages, store: &PageStore, camera: DVec3, v: &NearView, wanted: &[PageId], r: u32, hits: &mut Vec<(f64, PageId)>, targets: Option<&mut Vec<(f64, PageId)>>) {
    let unproject = |x: f64, y: f64, z: f64| {
        let p = v.inv_view_proj * DVec4::new(x, y, z, 1.0);
        p.truncate() / p.w
    };
    let face_m = std::f64::consts::FRAC_PI_2 * WGS84.a;
    let (gw, gh) = near_grid();
    let (gx, gy) = (r % gw, r / gw);
    let x = (gx as f64 + 0.5) / gw as f64 * 2.0 - 1.0;
    let y = (gy as f64 + 0.5) / gh as f64 * 2.0 - 1.0;
    let (a, b) = (unproject(x, y, 1.0), unproject(x, y, 1e-7));
    let dir = (b - a).normalize();
    let Some(t) = cast(src, camera + a, dir) else { return };
    let hit = camera + a + dir * t;
    let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(hit);
    let n = stw_planet_shape::normal_from_geodetic(lat, lon);
    let (key, _) = normal_to_key(n, 32);
    let (i, j) = (key.i as u64, key.j as u64);
    // clipmap page level covering the hit (finest first, as the shader picks)
    let Some(lh) = wanted.iter().find(|p| p.face == key.face && (i >> (38 - p.level)) as u32 == p.pi && (j >> (38 - p.level)) as u32 == p.pj).map(|p| p.level)
    else {
        return;
    };
    let foot = (t * v.px_angle).max(1e-3);
    // view-targeted horizon page (lighting-gi-0010)
    let lt = ((face_m / (hzk(0, TARGET_TEXEL_PX) * foot)).log2().floor().max(0.0) as u8).min(lh + hzk(1, TARGET_LEVELS as f64) as u8).min(TARGET_FINEST);
    // Target pages take their near march from the clipmap page under them (the shader), so
    // the near data plan is the clipmap level's alone.
    if let Some(targets) = targets
        && lt > lh
        && let Some(k) = store.deepest(key.face, i, j, lt)
        && k.level > lh
    {
        targets.push((t, PageId { level: k.level, face: k.face, pi: k.pi, pj: k.pj }));
    }
    let cell_h = face_m / (1u64 << lh) as f64;
    let nlev = ((cell_h / (hzk(9, NEAR_FOOTPRINT) * foot)).log2().floor().max(0.0) as u8).min(hzk(5, NEAR_MAX_LEVELS as f64) as u8);
    let Some(k) = store.deepest(key.face, i, j, lh + nlev) else { return };
    if k.level < lh {
        return;
    }
    // march footprint toward the sun: page keys every half page out to r_h
    let enu = enu_basis(n);
    let up = enu.z_axis;
    let sh = (v.sun - up * v.sun.dot(up)).normalize_or_zero();
    let page_m = face_m / (1u64 << (k.level - 6)) as f64;
    let range = hzk(4, NEAR_RANGE_TEXELS) * cell_h;
    let steps = (range / (0.5 * page_m)).ceil() as u32 + 1;
    // lighting-gi-0016: and `NEAR_LATERAL` pages to each side across the sun path, so the
    // pixels between plan rays (a grid cell is about a data page wide at 15 km) find their
    // march's pages resident (a missing page reads as no occluder).
    let lat = sh.cross(up);
    let nl = hzk(10, NEAR_LATERAL as f64) as i32;
    for s in 0..=steps {
        for l in -nl..=nl {
            let q = hit + sh * (range * s as f64 / steps as f64) + lat * (page_m * l as f64);
            let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(q);
            let (kq, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(la, lo), 32);
            let pk = PageStore::key_at(k.level, kq.face, kq.i as u64, kq.j as u64);
            if store.get(pk).is_some() {
                hits.push((t, PageId { level: pk.level, face: pk.face, pi: pk.pi, pj: pk.pj }));
            }
        }
    }
}

/// Distance along a ray to the level-NEAR_RAY_LEVEL data surface (none within NEAR_RAY_MAX_M).
fn cast(src: &Pages, o: DVec3, dir: DVec3) -> Option<f64> {
    let above = |t: f64| {
        let p = o + dir * t;
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(p);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let s = (1u64 << (32 - NEAR_RAY_LEVEL)) as f64;
        h - surface_height(src, k.face, NEAR_RAY_LEVEL, k.i as f64 / s, k.j as f64 / s)
    };
    let (mut t0, mut t) = (0.0, 5.0);
    while t < NEAR_RAY_MAX_M {
        if above(t) < 0.0 {
            for _ in 0..12 {
                let m = 0.5 * (t0 + t);
                if above(m) < 0.0 { t = m } else { t0 = m }
            }
            return Some(t);
        }
        t0 = t;
        t += (0.05 * t).max(20.0);
    }
    None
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
        page: Some(id),
        fade: 1.0,
        near_from_coarser: false,
        arc: None,
    }
}

/// `app.horizon_pages` (copy kind, compute inside): records the frame's page job into
/// `light.horizon_pages`, which is the generator's output buffer (imported by the engine).
pub struct HorizonPass(pub SharedHorizon);

impl Pass for HorizonPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "app.horizon_pages", kind: PassKind::Copy, reads: &[], writes: &[LIGHT_HORIZON_PAGES], max_dispatches: 2 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut f = self.0.borrow_mut();
        let gpu = ctx.gpu;
        if !f.sweep_jobs.is_empty() {
            let jobs = std::mem::take(&mut f.sweep_jobs);
            f.hz.dispatch_page_levels(gpu, ctx.encoder(), &jobs, 0, 0, &f.kp, None);
            return;
        }
        let Some((j, n0, n1)) = f.job.take() else { return };
        f.hz.dispatch_page_levels(gpu, ctx.encoder(), &[j], n0, n1, &f.kp, None);
    }
}
