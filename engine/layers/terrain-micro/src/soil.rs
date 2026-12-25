//! `soil.detail` (ADR 0128): bare ground as real relief within about 56 m of the camera.
//!
//! The generator (`shaders/include/soil_gen.slang`) is a pure function of integer cell address,
//! region seed and the soil survey's parameters. It fills planet-fixed tiles of height and
//! colour around the camera, one clipmap level per texel size (0.5 mm to 16 mm), a few tiles a
//! frame, coarse levels first. The per-pixel pass marches the view ray through that relief and
//! finds its own sun shadow and sky occlusion, so its cost does not depend on how rich the
//! generator is.

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use stw_core_coords::CameraState;
use stw_planet_shape::ecef_to_geodetic;
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::history::{CELL_UNITS, SIDE, STRIDES, TEXEL_UNITS};
use crate::pass::Region;

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/soil.spv"));
pub const PASS_NAME: &str = "soil.detail";
/// Rgba16Float: xyz normal (ECEF axes) scaled by the sky visibility in the relief, w weight
/// (0: keep the ground drawn so far).
pub const SURFACE: ResourceId = ResourceId::Shared("soil.surface");
/// Rgba16Float: rgb reflectance of the ground; w holds two values, 0.99 x sun visibility in the
/// relief plus the litter share in whole fifteenths (litter keeps the colour drawn so far).
pub const MATERIAL: ResourceId = ResourceId::Shared("soil.material");

const LEVELS: usize = 8;
const TILES: i32 = 32; // a side of a level's window
const TILE: i32 = 64; // texels
/// Finest units (texels of level 0) per metre.
const UNITS: f64 = 2048.0;
/// Tiles baked per frame at most.
const BUDGET: usize = 128;
/// Where the relief starts to give way to the ground drawn without it, and where it is gone (m).
pub const FADE_M: [f32; 2] = [26.0, 56.0];

/// Where the relief ends when the ground has a history (ADR 0182): inside what the tuft grid holds.
const HISTORY_FADE_M: [f32; 2] = [20.0, 36.0];
/// History cells (2 m) a side of the window, how far around the camera they are kept, and how
/// many are computed a frame at most.
const HIST_CELLS: i32 = 48;
const HIST_REACH: i32 = 21;
const HIST_BUDGET: usize = 48;
/// `grass.emergent`, the grass layer's published tuft grid (ADR 0038 amendment 1), and its half width (m).
pub const TUFTS: ResourceId = ResourceId::Shared("grass.emergent");
const TUFT_HALF_M: f64 = 48.0;

/// Where the tuft grid lies this frame.
#[derive(Clone, Copy, Debug)]
pub struct TuftGrid {
    /// Middle of the grid (ECEF) and its east and north axes.
    pub origin: DVec3,
    pub east: DVec3,
    pub north: DVec3,
}

/// Unit normal (ECEF) of the terrain at latitude and longitude in degrees.
pub type NormalFn = Box<dyn Fn(f64, f64) -> DVec3>;

/// What the soil survey says about one place; same order as `Soil` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SoilParams {
    /// Dry fine-earth reflectance (linear Rec.709), then moisture 0 to 1.
    pub dry: [f32; 4],
    /// Clay and sand fractions, stone cover 0 to 1, stone roundness 0 to 1.
    pub tex: [f32; 4],
    /// Cracking, salt, biological crust, organic matter, each 0 to 1.
    pub crust: [f32; 4],
    /// Stone reflectance, then litter 0 to 1.
    pub lith: [f32; 4],
}

impl Default for SoilParams {
    /// The area mean of the mapped soils (tools/soil_map.py): a gravelly loam.
    fn default() -> Self {
        SoilParams { dry: [0.209, 0.153, 0.102, 0.12], tex: [0.21, 0.38, 0.32, 0.48], crust: [0.10, 0.0, 0.27, 0.39], lith: [0.233, 0.188, 0.148, 0.57] }
    }
}

/// The survey raster: 30 m cells of map unit ids, one parameter set per unit.
pub struct SoilMap {
    width: usize,
    height: usize,
    origin: DVec2,
    cell: f64,
    units: Vec<SoilParams>,
    ids: Vec<u16>,
}

/// NAD83 / CONUS Albers (EPSG:5070), GRS 1980 ellipsoid (Snyder 1987, eq. 14-1 to 14-19).
fn albers(lat: f64, lon: f64) -> DVec2 {
    let (a, f) = (6_378_137.0, 1.0 / 298.257_222_101);
    let e2: f64 = f * (2.0 - f);
    let e = e2.sqrt();
    let q = |p: f64| {
        let s = p.sin();
        (1.0 - e2) * (s / (1.0 - e2 * s * s) - ((1.0 - e * s) / (1.0 + e * s)).ln() / (2.0 * e))
    };
    let m = |p: f64| p.cos() / (1.0 - e2 * p.sin().powi(2)).sqrt();
    let (p0, p1, p2) = (23f64.to_radians(), 29.5f64.to_radians(), 45.5f64.to_radians());
    let n = (m(p1).powi(2) - m(p2).powi(2)) / (q(p2) - q(p1));
    let c = m(p1).powi(2) + n * q(p1);
    let rho = |p: f64| a * (c - n * q(p)).max(0.0).sqrt() / n;
    let th = n * (lon + 96f64.to_radians());
    DVec2::new(rho(lat) * th.sin(), rho(p0) - rho(lat) * th.cos())
}

impl SoilMap {
    /// `$STW_SOIL_MAP`, else `$STW_DATA/derived/soils/aoi-v1.bin`; None (and a note) without it.
    pub fn load_default() -> Option<Self> {
        let dir = std::env::var_os("STW_DATA").map_or_else(|| "/data/stw".into(), std::path::PathBuf::from);
        let path = std::env::var_os("STW_SOIL_MAP").map_or_else(|| dir.join("derived/soils/aoi-v1.bin"), Into::into);
        let map = std::fs::read(&path).ok().and_then(|b| Self::parse(&b));
        if map.is_none() {
            eprintln!("stw: no soil map at {} (tools/soil_map.py); one loam everywhere", path.display());
        }
        map
    }

    fn parse(b: &[u8]) -> Option<Self> {
        let u = |i: usize| Some(u32::from_le_bytes(b.get(8 + 4 * i..12 + 4 * i)?.try_into().ok()?) as usize);
        let d = |i: usize| Some(f64::from_le_bytes(b.get(24 + 8 * i..32 + 8 * i)?.try_into().ok()?));
        let (width, height, n) = (u(0)?, u(1)?, u(2)?);
        let (tab, ids) = (48, 48 + n * 64);
        if b.get(..8)? != b"STWSOIL1" || u(3)? != 16 || b.len() != ids + width * height * 2 || n == 0 {
            return None;
        }
        let ids: Vec<u16> = bytemuck::pod_collect_to_vec(&b[ids..]);
        if ids.iter().any(|&i| usize::from(i) >= n) {
            return None;
        }
        Some(SoilMap { width, height, origin: DVec2::new(d(0)?, d(1)?), cell: d(2)?, units: bytemuck::pod_collect_to_vec(&b[tab..tab + n * 64]), ids })
    }

    /// Bilinear between cell centres, so a border between two soils is one cell wide.
    pub fn at(&self, lat: f64, lon: f64) -> SoilParams {
        let p = albers(lat, lon) - self.origin;
        let (x, y) = (p.x / self.cell - 0.5, -p.y / self.cell - 0.5);
        if x < 0.0 || y < 0.0 || x >= (self.width - 1) as f64 || y >= (self.height - 1) as f64 {
            return SoilParams::default();
        }
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let mut v = [0.0f32; 16];
        for (k, w) in [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy].into_iter().enumerate() {
            let s: [f32; 16] = bytemuck::cast(self.units[self.ids[(j + (k >> 1)) * self.width + i + (k & 1)] as usize]);
            v.iter_mut().zip(s).for_each(|(a, b)| *a += w * b);
        }
        bytemuck::cast(v)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SoilFrame {
    c2e: [[f32; 4]; 3],
    e2w: [[f32; 4]; 3],
    proj: [f32; 4],
    res: [f32; 4],
    sun: [f32; 4],
    cam: [i32; 4],
    range: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Job {
    at: [i32; 4],
    corner: [SoilParams; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HistJob {
    at: [i32; 4],
    node: [[i32; 4]; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TuftsGpu {
    at: [i32; 4],
    to: [f32; 4],
    frac: [f32; 4],
}

/// The passes and buffers of the ground history.
struct Hist {
    start: wgpu::ComputePipeline,
    /// By stride: 4, 2, 1.
    step: [wgpu::ComputePipeline; 3],
    store: wgpu::ComputePipeline,
    start_bind: std::cell::RefCell<Option<(u64, wgpu::BindGroup)>>,
    /// Per stride, reading state 0 or 1 and writing the other.
    step_bind: [[wgpu::BindGroup; 2]; 3],
    store_bind: wgpu::BindGroup,
    jobs: wgpu::Buffer,
    tufts: wgpu::Buffer,
    state: [wgpu::Buffer; 2],
    queued: Cell<u32>,
}

struct Shared {
    hist: Option<Hist>,
    bake: wgpu::ComputePipeline,
    main: wgpu::ComputePipeline,
    bake_bind: wgpu::BindGroup,
    height: wgpu::TextureView,
    colour: wgpu::TextureView,
    frame: wgpu::Buffer,
    jobs: wgpu::Buffer,
    pages: wgpu::Buffer,
    queued: Cell<u32>,
    size: (u32, u32),
}

/// Owns the pass, the tile cache's address book and the soil map.
pub struct SoilDetail {
    shared: Rc<Shared>,
    map: Option<SoilMap>,
    region: Option<Region>,
    /// Per level and slot: tile x, tile y, 1 = baked, 0.
    pages: Vec<[i32; 4]>,
    /// Per history slot the cell it holds.
    cells: Vec<Option<[i32; 2]>>,
    normal: Option<NormalFn>,
}

fn hist_slot(c: [i32; 2]) -> usize {
    (c[1].rem_euclid(HIST_CELLS) * HIST_CELLS + c[0].rem_euclid(HIST_CELLS)) as usize
}

/// History cells wanted around the camera's cell, near ones first. `held`: what the window has.
fn wanted_cells(c: [i32; 2], held: &[Option<[i32; 2]>], mut can: impl FnMut([i32; 2]) -> bool) -> Vec<[i32; 2]> {
    let r = HIST_REACH;
    let far = |t: &[i32; 2]| (t[0] - c[0]).pow(2) + (t[1] - c[1]).pow(2);
    let mut v: Vec<_> = (-r..=r).flat_map(|y| (-r..=r).map(move |x| [c[0] + x, c[1] + y])).filter(|t| far(t) <= r * r && held[hist_slot(*t)] != Some(*t) && can(*t)).collect();
    v.sort_by_key(|t| (far(t), t[0], t[1]));
    v.truncate(HIST_BUDGET);
    v
}

/// Whether every cell that tile `t` of level `l` reads (one texel past its edge) is held.
fn past_known(l: usize, t: [i32; 2], held: &[Option<[i32; 2]>]) -> bool {
    let side = i64::from(TILE) << l;
    let span = |a: usize| {
        let lo = i64::from(t[a]) * side - 2 * i64::from(TEXEL_UNITS);
        (lo.div_euclid(i64::from(CELL_UNITS)) as i32, (lo + side + 4 * i64::from(TEXEL_UNITS)).div_euclid(i64::from(CELL_UNITS)) as i32)
    };
    let (x, y) = (span(0), span(1));
    (y.0..=y.1).all(|j| (x.0..=x.1).all(|i| held[hist_slot([i, j])] == Some([i, j])))
}

/// Tiles wanted around camera `cam` (finest units), coarse levels first and near tiles first
/// within a level, that `pages` does not hold yet. `finest`: the finest level any pixel uses.
fn wanted(cam: [i32; 2], finest: usize, pages: &[[i32; 4]], ready: impl Fn(usize, [i32; 2]) -> bool) -> Vec<(usize, [i32; 2])> {
    let mut out = Vec::new();
    for l in (finest..LEVELS).rev() {
        let c = cam.map(|v| v >> (6 + l as i32));
        let mut level: Vec<_> = (0..TILES * TILES)
            .map(|i| [c[0] - TILES / 2 + 1 + i % TILES, c[1] - TILES / 2 + 1 + i / TILES])
            .filter(|t| pages[slot(l, *t)] != [t[0], t[1], 1, 0] && ready(l, *t))
            .collect();
        level.sort_by_key(|t| ((t[0] - c[0]).pow(2) + (t[1] - c[1]).pow(2), t[0], t[1]));
        out.extend(level.into_iter().map(|t| (l, t)));
        if out.len() >= BUDGET {
            out.truncate(BUDGET);
            return out;
        }
    }
    out
}

fn slot(level: usize, t: [i32; 2]) -> usize {
    level * (TILES * TILES) as usize + (t[1].rem_euclid(TILES) * TILES + t[0].rem_euclid(TILES)) as usize
}

fn at(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}

impl SoilDetail {
    /// Creates `soil.surface` and `soil.material` and registers the pass. The graph must hold
    /// `vis.depth` and `terrain.normal`.
    ///
    /// `normal`: the terrain's, which turns the ground history on (ADR 0182); the graph must then
    /// hold `grass.emergent`.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, normal: Option<NormalFn>) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("soil", SPIRV);
        let pipe = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };
        let tex = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let buf = |label: &str, size: usize, usage: wgpu::BufferUsages| {
            dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let side = (TILES * TILE) as u32;
        let view = |t: wgpu::Texture| t.create_view(&Default::default());
        let heights = view(tex("soil.height", 2 * side, side * LEVELS as u32 / 2, wgpu::TextureFormat::R32Float));
        let colour = view(tex("soil.colour", 2 * side, side * LEVELS as u32 / 2, wgpu::TextureFormat::Rgba8Unorm));
        let pages = vec![[0; 4]; LEVELS * (TILES * TILES) as usize];
        let jobs = buf("soil.jobs", BUDGET * std::mem::size_of::<Job>(), wgpu::BufferUsages::STORAGE);
        let with_history = normal.is_some();
        let bake = pipe(if with_history { "soil_bake_history" } else { "soil_bake" });
        let hist_view = with_history.then(|| {
            let n = HIST_CELLS as u32 * (CELL_UNITS / TEXEL_UNITS) as u32;
            view(tex("soil.history", n, n, wgpu::TextureFormat::Rg32Uint))
        });
        let hist = hist_view.as_ref().map(|out| {
            let size = HIST_BUDGET * SIDE * SIDE * 16;
            let state = ["soil.history.a", "soil.history.b"].map(|l| buf(l, size, wgpu::BufferUsages::STORAGE));
            let jobs = buf("soil.history.jobs", HIST_BUDGET * std::mem::size_of::<HistJob>(), wgpu::BufferUsages::STORAGE);
            let step = ["hist_step4", "hist_step2", "hist_step1"].map(pipe);
            let store = pipe("hist_store");
            let group = |p: &wgpu::ComputePipeline, entries: &[wgpu::BindGroupEntry]| dev.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("soil.history"), layout: &p.get_bind_group_layout(0), entries });
            let step_bind = step.each_ref().map(|p| [0, 1].map(|a| group(p, &[at(11, jobs.as_entire_binding()), at(13, state[a].as_entire_binding()), at(14, state[1 - a].as_entire_binding())])));
            let last = STRIDES.len() % 2;
            let store_bind = group(&store, &[at(11, jobs.as_entire_binding()), at(13, state[last].as_entire_binding()), at(16, wgpu::BindingResource::TextureView(out))]);
            Hist {
                start: pipe("hist_start"),
                step,
                store,
                start_bind: Default::default(),
                step_bind,
                store_bind,
                tufts: buf("soil.history.tufts", std::mem::size_of::<TuftsGpu>(), wgpu::BufferUsages::UNIFORM),
                jobs,
                state,
                queued: Cell::new(0),
            }
        });
        let mut bake_entries = vec![at(1, jobs.as_entire_binding()), at(2, wgpu::BindingResource::TextureView(&heights)), at(3, wgpu::BindingResource::TextureView(&colour))];
        bake_entries.extend(hist_view.as_ref().map(|v| at(17, wgpu::BindingResource::TextureView(v))));
        let bake_bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("soil.bake"),
            layout: &bake.get_bind_group_layout(0),
            entries: &bake_entries,
        });
        graph.import_texture(SURFACE, tex("soil.surface", width, height, wgpu::TextureFormat::Rgba16Float));
        graph.import_texture(MATERIAL, tex("soil.material", width, height, wgpu::TextureFormat::Rgba16Float));
        let shared = Rc::new(Shared {
            hist,
            main: pipe("soil_main"),
            bake,
            bake_bind,
            height: heights,
            colour,
            frame: buf("soil.frame", std::mem::size_of::<SoilFrame>(), wgpu::BufferUsages::UNIFORM),
            jobs,
            pages: buf("soil.pages", pages.len() * 16, wgpu::BufferUsages::STORAGE),
            queued: Cell::new(0),
            size: (width, height),
        });
        graph.add_pass(Box::new(SoilPass { shared: shared.clone(), bind: None }));
        SoilDetail { shared, map: SoilMap::load_default(), region: None, pages, cells: vec![None; (HIST_CELLS * HIST_CELLS) as usize], normal }
    }

    /// Writes this frame's inputs and queues the missing tiles. `hag`: camera height above the
    /// ground (m), which sets the finest level a pixel can use. `tufts`: where this frame's
    /// `grass.emergent` lies (None: nothing grows here). Call before `run_frame`.
    pub fn set_frame(&mut self, gpu: &GpuContext, cam: &CameraState, sun: DVec3, hag: f64, tufts: Option<TuftGrid>) {
        let reg = Region::of(cam.pos);
        if self.region != Some(reg) {
            self.pages.fill([0; 4]);
            self.cells.fill(None);
            self.region = Some(reg);
        }
        let on = hag < f64::from(FADE_M[1]);
        let local = reg.local(cam.pos);
        let units = [local.x * UNITS, local.y * UNITS];
        let cell = units.map(|u| u.floor() as i32);
        let pixel = cam.fov_y / f64::from(cam.viewport.y);
        let finest = ((hag.max(0.02) * pixel * UNITS).log2() - 0.7).floor().clamp(0.0, LEVELS as f64 - 2.0) as usize;
        if on {
            self.queue_history(gpu, &reg, cell, local.z, tufts);
        }
        let known = |l: usize, t: [i32; 2]| self.normal.is_none() || past_known(l, t, &self.cells);
        let list = if on { wanted(cell, finest, &self.pages, known) } else { Vec::new() };
        let jobs: Vec<Job> = list
            .iter()
            .map(|&(l, t)| {
                self.pages[slot(l, t)] = [t[0], t[1], 1, 0];
                let edge = f64::from(TILE << l) / UNITS;
                let corner = std::array::from_fn(|k| {
                    let (x, y) = (f64::from(t[0] + (k & 1) as i32) * edge, f64::from(t[1] + (k >> 1) as i32) * edge);
                    let (lat, lon, _) = ecef_to_geodetic(reg.anchor + reg.basis * DVec3::new(x, y, local.z));
                    self.map.as_ref().map_or_else(SoilParams::default, |m| m.at(lat, lon))
                });
                Job { at: [l as i32, t[0], t[1], reg.seed as i32], corner }
            })
            .collect();
        self.shared.queued.set(jobs.len() as u32);
        if !jobs.is_empty() {
            gpu.queue.write_buffer(&self.shared.jobs, 0, bytemuck::cast_slice(&jobs));
            gpu.queue.write_buffer(&self.shared.pages, 0, bytemuck::cast_slice(&self.pages));
        }
        let mut f = SoilFrame::zeroed();
        let inv = cam.rot.inverse();
        for k in 0..3 {
            f.c2e[k] = (inv * reg.basis.col(k)).as_vec3().extend(0.0).to_array();
            f.e2w[k] = [reg.basis.col(0)[k] as f32, reg.basis.col(1)[k] as f32, reg.basis.col(2)[k] as f32, 0.0];
        }
        let tany = (cam.fov_y * 0.5).tan();
        let (w, h) = (f64::from(cam.viewport.x), f64::from(cam.viewport.y));
        f.proj = [(tany * w / h) as f32, tany as f32, cam.near as f32, pixel as f32];
        f.res = [w as f32, h as f32, (1.0 / w) as f32, (1.0 / h) as f32];
        f.sun = (reg.basis.transpose() * sun).normalize().as_vec3().extend(f32::from(on)).to_array();
        f.cam = [cell[0], cell[1], (units[0].fract().rem_euclid(1.0) as f32).to_bits() as i32, (units[1].fract().rem_euclid(1.0) as f32).to_bits() as i32];
        let fade = if self.normal.is_some() { HISTORY_FADE_M } else { FADE_M };
        f.range = [fade[0], fade[1], 0.0, 0.0];
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&f));
    }

    /// Queues the missing history cells around the camera (finest units `cam`, height `z` in the
    /// region frame) that the tuft grid covers.
    fn queue_history(&mut self, gpu: &GpuContext, reg: &Region, cam: [i32; 2], z: f64, tufts: Option<TuftGrid>) {
        let (Some(h), Some(normal)) = (&self.shared.hist, &self.normal) else { return };
        let cell_m = f64::from(CELL_UNITS) / UNITS;
        let grid = tufts.map(|t| (reg.local(t.origin), reg.basis.transpose() * t.east, reg.basis.transpose() * t.north));
        let covered = |c: [i32; 2]| {
            grid.is_none_or(|(o, e, n)| {
                let m = DVec2::new((f64::from(c[0]) + 0.5) * cell_m, (f64::from(c[1]) + 0.5) * cell_m) - o.truncate();
                m.dot(e.truncate()).abs().max(m.dot(n.truncate()).abs()) < TUFT_HALF_M - 3.5
            })
        };
        let list = wanted_cells(cam.map(|v| v.div_euclid(CELL_UNITS)), &self.cells, covered);
        h.queued.set(list.len() as u32);
        if list.is_empty() {
            return;
        }
        let jobs: Vec<HistJob> = list
            .iter()
            .map(|&c| {
                self.cells[hist_slot(c)] = Some(c);
                let node = std::array::from_fn(|k| {
                    let (x, y) = (f64::from(c[0] + (k & 3) as i32 - 1) * cell_m, f64::from(c[1] + (k >> 2) as i32 - 1) * cell_m);
                    let (lat, lon, _) = ecef_to_geodetic(reg.anchor + reg.basis * DVec3::new(x, y, z));
                    let n = reg.basis.transpose() * normal(lat.to_degrees(), lon.to_degrees());
                    // rise per texel in 1/64 mm
                    let rise = |v: f64| (-v / n.z.max(0.2) * f64::from(TEXEL_UNITS) / UNITS * 64_000.0).round().clamp(-3000.0, 3000.0) as i32;
                    let s = self.map.as_ref().map_or_else(SoilParams::default, |m| m.at(lat, lon));
                    [rise(n.x), rise(n.y), (s.tex[2] * 1024.0).round() as i32, (s.tex[3] * 1024.0).round() as i32]
                });
                HistJob { at: [c[0], c[1], reg.seed as i32, 0], node }
            })
            .collect();
        gpu.queue.write_buffer(&h.jobs, 0, bytemuck::cast_slice(&jobs));
        let mut t = TuftsGpu::zeroed();
        if let Some((o, e, n)) = grid {
            let u = [o.x * UNITS, o.y * UNITS];
            t.at = [u[0].floor() as i32, u[1].floor() as i32, 1, 0];
            t.frac = [(u[0].rem_euclid(1.0) / UNITS) as f32, (u[1].rem_euclid(1.0) / UNITS) as f32, 0.0, 0.0];
            t.to = [e.x as f32, e.y as f32, n.x as f32, n.y as f32];
        }
        gpu.queue.write_buffer(&h.tufts, 0, bytemuck::bytes_of(&t));
    }
}

struct SoilPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for SoilPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: if self.shared.hist.is_some() { &[VIS_DEPTH, stw_terrain::gpu::NORMAL, TUFTS] } else { &[VIS_DEPTH, stw_terrain::gpu::NORMAL] }, writes: &[SURFACE, MATERIAL], max_dispatches: 4 + STRIDES.len() as u32 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let tv = |b, id| at(b, wgpu::BindingResource::TextureView(r.view(id)));
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.main.get_bind_group_layout(0),
                entries: &[
                    at(0, sh.frame.as_entire_binding()),
                    at(4, wgpu::BindingResource::TextureView(&sh.height)),
                    at(5, wgpu::BindingResource::TextureView(&sh.colour)),
                    at(6, sh.pages.as_entire_binding()),
                    tv(7, VIS_DEPTH),
                    tv(8, stw_terrain::gpu::NORMAL),
                    tv(9, SURFACE),
                    tv(10, MATERIAL),
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        if let Some(h) = sh.hist.as_ref().filter(|h| h.queued.get() > 0 && h.start_bind.borrow().as_ref().is_none_or(|b| b.0 != ctx.generation)) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("soil.history.start"),
                layout: &h.start.get_bind_group_layout(0),
                entries: &[at(11, h.jobs.as_entire_binding()), at(12, h.tufts.as_entire_binding()), at(14, h.state[0].as_entire_binding()), at(15, ctx.resources.binding(TUFTS))],
            });
            *h.start_bind.borrow_mut() = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        if let Some(h) = &sh.hist {
            let n = h.queued.replace(0);
            if n > 0 {
                let side = (SIDE as u32).div_ceil(8);
                c.set_pipeline(&h.start);
                c.set_bind_group(0, &h.start_bind.borrow().as_ref().unwrap().1, &[]);
                c.dispatch_workgroups(side, side, n);
                for (i, s) in STRIDES.iter().enumerate() {
                    let k = [4, 2, 1].iter().position(|v| v == s).unwrap();
                    c.set_pipeline(&h.step[k]);
                    c.set_bind_group(0, &h.step_bind[k][i % 2], &[]);
                    c.dispatch_workgroups(side, side, n);
                }
                c.set_pipeline(&h.store);
                c.set_bind_group(0, &h.store_bind, &[]);
                c.dispatch_workgroups(8, 8, n);
            }
        }
        let n = sh.queued.replace(0);
        if n > 0 {
            c.set_pipeline(&sh.bake);
            c.set_bind_group(0, &sh.bake_bind, &[]);
            c.dispatch_workgroups(64, n, 1);
        }
        c.set_pipeline(&sh.main);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.size.0.div_ceil(8), sh.size.1.div_ceil(8), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn albers_matches_proj() {
        // PROJ: echo "-111.858794 40.701214" | cs2cs EPSG:4326 EPSG:5070 (rasterio.warp gave the same)
        let p = albers(40.701214f64.to_radians(), (-111.858794f64).to_radians());
        assert!((p - DVec2::new(ALB.0, ALB.1)).length() < 0.05, "{p}");
    }
    const ALB: (f64, f64) = (-1_322_744.958, 2_076_155.049);

    #[test]
    fn map_blends_between_cells_and_rejects_short_files() {
        let mut b = b"STWSOIL1".to_vec();
        for v in [2u32, 2, 2, 16] {
            b.extend(v.to_le_bytes());
        }
        for v in [-1_330_015.0f64, 2_077_000.0, 30.0] {
            b.extend(v.to_le_bytes());
        }
        for v in [0.0f32, 1.0] {
            b.extend(std::iter::repeat_n(v.to_le_bytes(), 16).flatten());
        }
        for v in [0u16, 1, 0, 1] {
            b.extend(v.to_le_bytes());
        }
        let m = SoilMap::parse(&b).unwrap();
        assert_eq!((m.width, m.height, m.units.len()), (2, 2, 2));
        assert!(SoilMap::parse(&b[..b.len() - 1]).is_none());
        assert_eq!(m.at(0.0, 0.0), SoilParams::default());
    }

    #[test]
    fn tiles_are_queued_once_and_coarse_first() {
        let mut pages = vec![[0; 4]; LEVELS * 1024];
        let mut seen = std::collections::HashSet::new();
        let (mut frames, mut last) = (0, LEVELS);
        loop {
            let w = wanted([123_456, -98_765], 1, &pages, |_, _| true);
            if w.is_empty() {
                break;
            }
            for (l, t) in w {
                assert!(l <= last && l >= 1 && seen.insert((l, t)));
                last = l;
                pages[slot(l, t)] = [t[0], t[1], 1, 0];
            }
            frames += 1;
        }
        assert_eq!(seen.len(), (LEVELS - 1) * 1024);
        assert_eq!(frames, seen.len().div_ceil(BUDGET));
        // one tile east: one new column a level at most
        assert!(wanted([123_456 + 128, -98_765], 1, &pages, |_, _| true).len() <= 32 * (LEVELS - 1));
    }
}
