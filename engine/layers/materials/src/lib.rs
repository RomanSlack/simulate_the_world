//! `stw-materials`: procedural surface detail (materials-0002 spike of ADR 0018).
//!
//! Spec: `layers/materials/README.md`. One material ("talus regolith v0") evaluated two
//! ways so they can be compared on cost, pops and determinism:
//!
//! - [`Mode::Analytic`]: every octave per pixel, band-limited by the footprint (no state).
//! - [`Mode::Pvt`]: albedo octaves baked into a page cache (ADR 0018's procedural
//!   virtual texture): 2D pages on a region's tangent plane, one window of pages per
//!   level around the camera, a feedback buffer read back 1 to 3 frames late, a bake
//!   budget in pages per frame, coarser levels as fallback. Relief stays analytic.
//!
//! The GPU twin is `shaders/materials.slang`; [`Material::eval`] is the CPU twin (same
//! f32 noise as procgen-core's shader).

pub mod bands;
pub mod measured;
pub mod plants;
mod steppe;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::sync::atomic::{AtomicU8, Ordering};

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec3};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, octave_seed3, split_metres};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

pub mod veg_aggregate;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/materials.spv"));
/// `shaders/veg_probe.slang`: the shader twin of [`veg_aggregate`] on a buffer of stands, for tests.
pub const VEG_PROBE_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/veg_probe.spv"));

pub mod foliage;
/// `shaders/foliage_probe.slang`: [`foliage`]'s functions on test input (`tests/foliage.rs`).
#[doc(hidden)]
pub const FOLIAGE_PROBE_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/foliage_probe.spv"));

pub const LAYER_ID: u16 = stw_procgen_core::layer_id("materials").unwrap();
/// Generator version: changing the material function re-rolls its look.
pub const GENERATOR_VERSION: u32 = 1;
/// Same world as terrain (`stw_terrain::height::WORLD_SEED`, "STW_NP01").
pub const WORLD_SEED: u64 = 0x5354_575f_4e50_3031;

pub const DETAIL_PASS: &str = "materials.detail";
pub const BAKE_PASS: &str = "materials.bake";
pub const FEEDBACK_PASS: &str = "materials.feedback";
/// Rgba16Float: rgb albedo ratio (mean 1), a roughness.
pub const ALBEDO: ResourceId = ResourceId::Shared("materials.albedo");
/// Rgba16Float: xyz shading normal (ECEF, unit), w 1 where detail was evaluated, plus the share of the pixel that is steppe (ADR 0103).
pub const NORMAL: ResourceId = ResourceId::Shared("materials.normal");
/// The page cache (PVT mode only).
pub const ATLAS: ResourceId = ResourceId::Shared("materials.atlas");

/// Finest and coarsest octave (`gnoise3` w: cell 2^w lattice units of 2^-8 m), 7.8 mm to 32 m.
pub const W_MIN: u32 = 1;
pub const W_MAX: u32 = 13;
const MAX_OCT: usize = 16;
const MAX_LEVELS: usize = 24;
const STREAM_ALBEDO: u32 = 0;
const STREAM_RELIEF: u32 = 1;
/// The shader's warm (iron-oxide) colour direction: zero-mean octaves along it shift hue.
pub const WARM: [f32; 3] = [0.5, 0.15, -0.45];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Analytic,
    Pvt,
}

/// One octave of the material.
#[derive(Clone, Copy, Debug)]
pub struct OctDef {
    pub w: u32,
    /// Standard deviation this octave adds to the luminance ratio (zero mean).
    pub albedo_std: f32,
    /// Standard deviation along `WARM`.
    pub warm_std: f32,
    /// RMS tangential slope (rad) this octave's relief adds where fully weighted.
    pub slope_rms: f32,
}

/// "Talus regolith v0": every number here is an UNVERIFIED estimate until materials-0006
/// measures the talus photos (README, Open question 3).
#[derive(Clone, Debug)]
pub struct Material {
    pub octaves: Vec<OctDef>,
    /// Measured on the CPU noise: std of `gnoise3`'s value and RMS of its per-cell
    /// tangential gradient magnitude (2 of 3 components).
    pub noise_std: f32,
    pub grad_rms_t: f32,
    /// Relief from octaves whose cell is between 2 and `relief_out.1` footprints, faded
    /// out from `relief_out.0` (the terrain mesh carries coarser relief).
    pub relief_out: (f32, f32),
    pub base_rough: f32,
    seeds_a: Vec<OctaveSeed3>,
    seeds_r: Vec<OctaveSeed3>,
}

/// Octave seeds of the quartzite material (shaders/include/quartzite.slang), per slot the hash
/// seed then the lattice offset as `uint4`s: (w, stream) of slot k as QZ_SLOT_* there.
pub fn quartzite_seeds() -> [[u32; 4]; 48] {
    const WARP: u32 = 1;
    const LICHEN: u32 = 2;
    const STREAK: u32 = 3;
    const FADE: u32 = 4;
    const JMASK: u32 = 5;
    const RELIEF: u32 = 7;
    let mut slots = vec![(11, WARP), (10, WARP + 8), (9, JMASK), (9, JMASK + 16)];
    slots.extend([6, 8, 10].map(|w| (w, LICHEN)));
    slots.extend([7, 9, 11].map(|w| (w, STREAK)));
    slots.push((12, FADE));
    slots.extend((3..=8).map(|w| (w, RELIEF)));
    slots.extend([(11, JMASK + 32), (11, JMASK + 48)]);
    slots.push((13, JMASK + 64));
    assert_eq!(slots.len(), 20);
    let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let mut out = [[0u32; 4]; 48];
    for (k, &(w, stream)) in slots.iter().enumerate() {
        let o = octave_seed3(&ls, w, stream);
        out[2 * k] = [o.s[0], o.s[1], o.s[2], 0];
        out[2 * k + 1] = [o.off.0[0], o.off.0[1], o.off.0[2], 0];
    }
    out
}

impl Material {
    pub fn talus_regolith() -> Self {
        let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
        let octaves: Vec<OctDef> = (W_MIN..=W_MAX)
            .map(|w| {
                let cell = (1u64 << w) as f32 / 256.0;
                // Albedo: patches of rock and soil mixture at 4 to 32 m, block-scale at
                // 12 cm to 2 m, grains and crumbs below; total std about 0.25.
                let albedo_std = if w >= 10 {
                    0.08
                } else if w >= 5 {
                    0.07
                } else {
                    0.06
                };
                let warm_std = if w % 3 == 0 { 0.03 } else { 0.0 };
                // Relief: self-affine, H 0.8 (Brown and Scholz 1985): slope ~ cell^(H - 1),
                // 0.15 rad at the 7.8 mm octave.
                let slope_rms = 0.15 * (cell / 0.0078125).powf(-0.2);
                OctDef { w, albedo_std, warm_std, slope_rms }
            })
            .collect();
        let (noise_std, grad_rms_t) = noise_stats();
        Material {
            seeds_a: octaves.iter().map(|o| octave_seed3(&ls, o.w, STREAM_ALBEDO)).collect(),
            seeds_r: octaves.iter().map(|o| octave_seed3(&ls, o.w, STREAM_RELIEF)).collect(),
            octaves,
            noise_std,
            grad_rms_t,
            relief_out: (16.0, 32.0),
            base_rough: 0.6,
        }
    }

    /// GPU octave table (`Oct` in the shader).
    pub fn gpu_octaves(&self) -> Vec<GpuOct> {
        self.octaves
            .iter()
            .zip(self.seeds_a.iter().zip(&self.seeds_r))
            .map(|(o, (sa, sr))| GpuOct {
                amp: [o.albedo_std / self.noise_std, o.warm_std / self.noise_std, o.slope_rms / self.grad_rms_t, o.slope_rms],
                sa: [sa.s[0], sa.s[1], sa.s[2], o.w],
                oa: [sa.off.0[0], sa.off.0[1], sa.off.0[2], 0],
                sr: [sr.s[0], sr.s[1], sr.s[2], 0],
                orl: [sr.off.0[0], sr.off.0[1], sr.off.0[2], 0],
            })
            .collect()
    }

    /// CPU twin of the shader's `mat_eval` (analytic, relief on) at lattice point `q`
    /// with footprint `f` (m): (albedo ratio before compensation and clamp, slope per m
    /// in ECEF axes, sigma^2, roughness).
    pub fn eval(&self, q: &LatticePoint3, f: f32) -> MatSample {
        let g = self.gpu_octaves();
        let mut lum = 0.0f32;
        let mut warm = 0.0f32;
        let mut s = [0.0f32; 3];
        let mut sig2 = 0.0f32;
        let mut omit2 = 0.0f32;
        for (k, o) in g.iter().enumerate() {
            let w = o.sa[3];
            let cell = (1u32 << w) as f32 * (1.0 / 256.0);
            let r = cell / f;
            let wt = smooth01(2.0, 4.0, r);
            let wr = wt * (1.0 - smooth01(self.relief_out.0, self.relief_out.1, r));
            omit2 += (1.0 - wt) * (1.0 - wt) * o.amp[3] * o.amp[3];
            if wt > 0.0 {
                let v = gnoise3(q, w, &self.seeds_a[k]).v;
                lum += wt * o.amp[0] * v;
                warm += wt * o.amp[1] * v;
            }
            if wr > 0.0 {
                let n = gnoise3(q, w, &self.seeds_r[k]);
                let h = o.amp[2] * cell;
                for (sc, d) in s.iter_mut().zip(n.d) {
                    *sc += (wr * h * 256.0) * d;
                }
                sig2 += wr * wr * o.amp[3] * o.amp[3];
            }
        }
        MatSample {
            ratio: std::array::from_fn(|c| 1.0 + lum + WARM[c] * warm),
            slope: s,
            sigma2: sig2,
            rough: (self.base_rough * self.base_rough + omit2).sqrt(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatSample {
    pub ratio: [f32; 3],
    pub slope: [f32; 3],
    pub sigma2: f32,
    pub rough: f32,
}

fn smooth01(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Std of `gnoise3`'s value and RMS per-cell tangential gradient magnitude, on 16,384
/// fixed points of octave 8 (the noise is scale-invariant in cells).
pub fn noise_stats() -> (f32, f32) {
    let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let s = octave_seed3(&ls, 8, 99);
    let (mut v2, mut g2, mut vm) = (0.0f64, 0.0f64, 0.0f64);
    let n = 16_384u32;
    for i in 0..n {
        let h = stw_procgen_core::pcg4d([i, 0x51ed_270b, 7, 11]);
        let p = LatticePoint3 { p: [(h[0] >> 8) as i32, (h[1] >> 8) as i32, (h[2] >> 8) as i32], sub: [0.5, 0.25, 0.75] };
        let x = gnoise3(&p, 8, &s);
        vm += x.v as f64;
        v2 += (x.v as f64).powi(2);
        // per cell: d per finest unit x 2^8
        g2 += x.d.iter().map(|d| (*d as f64 * 256.0).powi(2)).sum::<f64>();
    }
    let n = n as f64;
    let var = v2 / n - (vm / n).powi(2);
    (var.sqrt() as f32, (g2 / n * 2.0 / 3.0).sqrt() as f32)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuOct {
    pub amp: [f32; 4],
    pub sa: [u32; 4],
    pub oa: [u32; 4],
    pub sr: [u32; 4],
    pub orl: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MatFrame {
    pub inv_view_proj: [[f32; 4]; 4],
    pub cam: [i32; 4],
    pub cam_sub: [f32; 4],
    pub lod: [f32; 4],
    pub relief: [f32; 4],
    pub dims: [u32; 4],
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub cam_plane: [f32; 4],
    pub pvt: [i32; 4],
    pub lvl_page: [[i32; 4]; MAX_LEVELS],
    pub lvl_frac: [[f32; 4]; MAX_LEVELS],
    pub steppe_ij: [u32; 4],
    pub steppe_ri: [f32; 4],
    pub steppe_rj: [f32; 4],
    pub steppe_ei: [f32; 4],
    pub steppe_ej: [f32; 4],
    pub steppe_up: [f32; 4],
    pub steppe_sun: [f32; 4],
    pub steppe_cover: [f32; 4],
    pub steppe_sage: [f32; 4],
    pub steppe_sun_w: [f32; 4],
    pub steppe_sky_w: [f32; 4],
}

/// Finest-unit coordinates (I, J) of the ground under `x` on `face`.
fn lattice_ij(face: u8, x: DVec3) -> glam::DVec2 {
    use stw_planet_shape::cube::{face_xyz_to_uv, quadratic_uv_to_st};
    let (lat, lon, _) = ecef_to_geodetic(x);
    let uv = face_xyz_to_uv(face, normal_from_geodetic(lat, lon));
    glam::DVec2::new(quadratic_uv_to_st(uv.x), quadratic_uv_to_st(uv.y)) * 4_294_967_296.0
}

/// Ecology's ground cover with the river network's wet ground, or `None` without the data (no
/// steppe is drawn then).
fn load_cover() -> Option<stw_ecology::landcover::LandCover> {
    use stw_ecology::{CommunityField, PageSet, landcover};
    let page = CommunityField::default_dir().join("S18.pages");
    let state = PageSet::read(&page).map_err(|e| eprintln!("stw: steppe without land cover: {}: {e}", page.display())).ok()?;
    let mut wet = Vec::new();
    match stw_water_rivers::Rivers::open(&stw_water_rivers::default_dir()) {
        Ok(r) => {
            let (o, e, n) = r.plane_frame();
            let face = state.keys.first()?.0 as u8;
            for s in &r.segments {
                let (a, b) = (glam::DVec2::new(s.a[0] as f64, s.a[1] as f64), glam::DVec2::new(s.a[2] as f64, s.a[3] as f64));
                let k = ((b - a).length() / 25.0).ceil().max(1.0) as usize;
                for q in 0..k {
                    let x = a.lerp(b, (q as f64 + 0.5) / k as f64);
                    let c = lattice_ij(face, o + e * x.x + n * x.y) / 16384.0;
                    // ground watered on each side: 35 m by a brook, about 300 m by the Jordan
                    let reach = ((35.0 + 18.0 * s.half_width() as f64) / 35.0).min(10.0);
                    wet.push(landcover::Wet { at: [c.x, c.y], reach });
                }
            }
        }
        Err(e) => eprintln!("stw: steppe without rivers: {e}"),
    }
    let c = landcover::land_cover(&state, &wet)?;
    eprintln!("stw: steppe land cover {} x {} cells, {} channel points", c.size[0], c.size[1], wet.len());
    Some(c)
}

/// Ground height (m above the ellipsoid) and normal at the finest-unit lattice point (face, I, J),
/// resolved to the given vertex level.
pub type GroundHeight = Arc<dyn Fn(u8, u64, u64, u8) -> (f64, DVec3) + Send + Sync>;
/// Terrain's albedo (linear rgb) at a geodetic normal.
pub type GroundAlbedo = Arc<dyn Fn(DVec3) -> [f32; 3] + Send + Sync>;

/// Nodes per side of a ground grid (wrapped, so moving only fills the rows that come in).
const GROUND_N: i64 = 512;
/// Node spacing of the two grids, log2 of finest units: 2.2 m and 8.8 m.
const GROUND_SHIFT: [u32; 2] = [10, 12];
/// Nodes per side of the albedo grid and its spacing (35 m).
const TINT_N: i64 = 128;
const TINT_SHIFT: u32 = 14;
/// Above this height over the ground (m) every plant is under a pixel.
const GROUND_CEILING_M: f64 = 1500.0;
/// The grids are asked for from here down, so a descent finds them filled.
const GROUND_ASK_M: f64 = 2000.0;
/// Nodes the camera may be ahead of the grids: steppe.slang reads 251 of 256 to each side.
const GROUND_LAG: i64 = 4;
/// Live runs wait for a fill of at most this many rows (a few ms) and hide the plants for a longer one.
const GROUND_WAIT: i64 = 16;

/// The face a grid is on and its first node.
type GridAt = (u8, [i64; 2]);

/// The node rectangles (first node, size) of the window at `o` that the one at `old` does not
/// hold, split where the texture wraps.
fn missing(old: Option<[i64; 2]>, o: [i64; 2]) -> Vec<([i64; 2], [i64; 2])> {
    let new = |k: usize| match old.map(|p| o[k] - p[k]) {
        Some(d) if (0..GROUND_N).contains(&d) => (o[k] + GROUND_N - d, d),
        Some(d) if (-GROUND_N..0).contains(&d) => (o[k], -d),
        _ => (o[k], GROUND_N),
    };
    let (x, y) = (new(0), new(1));
    let kept_y = if y.0 == o[1] { o[1] + y.1 } else { o[1] };
    let split = |a: i64, n: i64| {
        let m = n.min(GROUND_N - a.rem_euclid(GROUND_N));
        [(a, m), (a + m, n - m)].into_iter().filter(|r| r.1 > 0)
    };
    // the new rows in full, then the new columns of the rows that stay
    [((o[0], GROUND_N), y), (x, (kept_y, GROUND_N - y.1))]
        .into_iter()
        .flat_map(|(x, y)| split(y.0, y.1).flat_map(move |(y, h)| split(x.0, x.1).map(move |(x, w)| ([x, y], [w, h]))))
        .collect()
}

/// Nodes of one grid, row by row.
struct Patch {
    level: usize,
    at: [i64; 2],
    size: [i64; 2],
    heights: Vec<f32>,
    /// Plant densities (the coarser grid only).
    plants: Vec<u8>,
}

/// What one fill brings: the height patches, and the albedo grid when it moved.
type Filled = (Vec<Patch>, Option<Vec<[u8; 4]>>);

/// The albedo grid: its place and square-root rgb, wrapped.
struct Tint {
    at: Option<GridAt>,
    px: Vec<[u8; 4]>,
}

impl Tint {
    /// The whole small texture when it moved, centred like the coarser height grid `coarse`.
    fn update(&mut self, albedo: &GroundAlbedo, coarse: GridAt) -> Option<Vec<[u8; 4]>> {
        let (face, step) = (coarse.0, TINT_SHIFT - GROUND_SHIFT[1]);
        let o = coarse.1.map(|v| ((v + GROUND_N / 2) >> step) - TINT_N / 2);
        let old = self.at.replace((face, o)).filter(|a| a.0 == face).map(|a| a.1);
        if old == Some(o) {
            return None;
        }
        for (y, x) in (o[1]..o[1] + TINT_N).flat_map(|y| (o[0]..o[0] + TINT_N).map(move |x| (y, x))) {
            if old.is_some_and(|p| (p[0]..p[0] + TINT_N).contains(&x) && (p[1]..p[1] + TINT_N).contains(&y)) {
                continue;
            }
            let n = |v: i64| ((v.max(0) as u64) << TINT_SHIFT).min((1 << 32) - 1);
            let a = albedo(stw_planet_shape::cube::finest_to_normal(face, n(x), n(y)));
            let q = |v: f32| (v.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8;
            self.px[(y.rem_euclid(TINT_N) * TINT_N + x.rem_euclid(TINT_N)) as usize] = [q(a[0]), q(a[1]), q(a[2]), 255];
        }
        Some(self.px.clone())
    }
}

/// Smooth heights around the camera, on lattice nodes: a plant's foot is the same for every pixel.
/// A thread computes them; heights and densities land in one frame.
struct GroundGrid {
    height: GroundHeight,
    /// Terrain's albedo, 35 m nodes, for the drawn plants.
    tint: wgpu::Texture,
    tex: wgpu::Texture,
    /// Plant densities on the nodes of the coarser grid.
    density: wgpu::Texture,
    at: Cell<[Option<GridAt>; 2]>,
    jobs: mpsc::Sender<([Option<GridAt>; 2], [GridAt; 2])>,
    done: mpsc::Receiver<Filled>,
    /// The windows the thread is filling.
    filling: Cell<Option<[GridAt; 2]>>,
}

impl GroundGrid {
    fn new(height: GroundHeight, albedo: GroundAlbedo, cover: Arc<stw_ecology::landcover::LandCover>, tex: wgpu::Texture, density: wgpu::Texture, tint: wgpu::Texture) -> Self {
        let (jobs, todo) = mpsc::channel::<([Option<GridAt>; 2], [GridAt; 2])>();
        let (tx, done) = mpsc::channel();
        let h = height.clone();
        std::thread::spawn(move || {
            let mut colours = Tint { at: None, px: vec![[0; 4]; (TINT_N * TINT_N) as usize] };
            for (old, to) in todo {
                let patches = (0..2).flat_map(|l| fill(&h, &cover, l, old[l], to[l])).collect();
                if tx.send((patches, colours.update(&albedo, to[1]))).is_err() {
                    return;
                }
            }
        });
        GroundGrid { height, tint, tex, density, at: Cell::new([None; 2]), jobs, done, filling: Cell::new(None) }
    }

    /// Keeps the grids around the camera; false when the camera is too high to need them or, in a
    /// live run, when they are not filled yet. `wait`: every frame waits for its own nodes.
    fn update(&self, gpu: &GpuContext, face: u8, c: glam::DVec2, cam_h: f64, wait: bool) -> bool {
        let max = (1u64 << 32) - 1;
        let unit = |x: f64| x.clamp(0.0, max as f64) as u64;
        let over = cam_h - (self.height)(face, unit(c.x), unit(c.y), 18).0;
        let to = GROUND_SHIFT.map(|shift| (face, [(c.x as i64 >> shift) - GROUND_N / 2, (c.y as i64 >> shift) - GROUND_N / 2]));
        // nodes from the grids in place to the ones wanted
        let behind = || {
            let d = |l: usize| self.at.get()[l].filter(|a| a.0 == face).map_or(i64::MAX, |a| (a.1[0] - to[l].1[0]).abs().max((a.1[1] - to[l].1[1]).abs()));
            d(0).max(d(1))
        };
        if over <= if wait { GROUND_CEILING_M } else { GROUND_ASK_M } {
            let t0 = std::time::Instant::now();
            let first = self.at.get()[0].is_none();
            // Twice at most: a job from an earlier frame, then this frame's.
            for _ in 0..2 {
                if self.filling.get().is_none() && behind() > 0 {
                    self.jobs.send((self.at.get(), to)).expect("ground grid thread");
                    self.filling.set(Some(to));
                }
                if let Some(at) = self.filling.get() {
                    let block = wait || (GROUND_LAG + 1..=GROUND_WAIT).contains(&behind());
                    let patches = if block { Some(self.done.recv().expect("ground grid thread")) } else { self.done.try_recv().ok() };
                    if let Some((patches, tint)) = patches {
                        if let Some(px) = tint {
                            gpu.queue.write_texture(
                                self.tint.as_image_copy(),
                                bytemuck::cast_slice(&px),
                                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TINT_N as u32 * 4), rows_per_image: Some(TINT_N as u32) },
                                self.tint.size(),
                            );
                        }
                        patches.iter().for_each(|p| self.upload(gpu, p));
                        self.at.set(at.map(Some));
                        self.filling.set(None);
                    }
                }
            }
            if first && self.at.get()[0].is_some() {
                eprintln!("stw: steppe ground grids in place, {:.1} ms on this thread", t0.elapsed().as_secs_f64() * 1e3);
            }
        }
        over <= GROUND_CEILING_M && behind() <= GROUND_LAG
    }

    fn upload(&self, gpu: &GpuContext, p: &Patch) {
        let write = |tex: &wgpu::Texture, z: u32, data: &[u8]| {
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: p.at[0].rem_euclid(GROUND_N) as u32, y: p.at[1].rem_euclid(GROUND_N) as u32, z },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(p.size[0] as u32 * 4), rows_per_image: Some(p.size[1] as u32) },
                wgpu::Extent3d { width: p.size[0] as u32, height: p.size[1] as u32, depth_or_array_layers: 1 },
            );
        };
        write(&self.tex, p.level as u32, bytemuck::cast_slice(&p.heights));
        if p.level == 1 {
            write(&self.density, 0, &p.plants);
        }
    }
}

/// The nodes of grid `level` that come in when its window moves from `old` to `to`.
fn fill(height: &GroundHeight, cover: &stw_ecology::landcover::LandCover, level: usize, old: Option<GridAt>, to: GridAt) -> Vec<Patch> {
    let (face, shift) = (to.0, GROUND_SHIFT[level]);
    let n = |v: i64| ((v.max(0) as u64) << shift).min((1u64 << 32) - 1);
    let patch = |(at, size): ([i64; 2], [i64; 2])| {
        let (mut heights, mut plants) = (Vec::new(), Vec::new());
        for y in at[1]..at[1] + size[1] {
            for x in at[0]..at[0] + size[0] {
                let (h, normal) = height(face, n(x), n(y), 32 - shift as u8);
                heights.push(h as f32);
                if level == 1 {
                    // the node's own up: against the camera's, plants would depend on the way here
                    let up = stw_planet_shape::cube::finest_to_normal(face, n(x), n(y));
                    plants.extend(steppe::densities(cover, n(x) as u32, n(y) as u32, 1.0 - normal.dot(up) as f32));
                }
            }
        }
        Patch { level, at, size, heights, plants }
    };
    missing(old.filter(|a| a.0 == face).map(|a| a.1), to.1).into_iter().map(patch).collect()
}

fn ground_texture(gpu: &GpuContext, label: &str, n: i64, layers: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Uploads the cover with its mips (box filter: shares are linear, so every mip keeps the mean).
fn cover_texture(gpu: &GpuContext, c: Option<&stw_ecology::landcover::LandCover>) -> wgpu::TextureView {
    let one = [0u8; 4];
    let (mut w, mut h, mut px) = c.map_or((1, 1, one.to_vec()), |c| (c.size[0], c.size[1], c.rgba.clone()));
    let mips = if c.is_some() { 6 } else { 1 };
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("materials.land_cover"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for m in 0..mips {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: m, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &px,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        if m + 1 < mips {
            let (nw, nh) = (w / 2, h / 2); // page-aligned sizes: even for six levels
            let at = |x: u32, y: u32, k: u32| px[((y * w + x) * 4 + k) as usize] as u32;
            px = (0..nh * nw * 4)
                .map(|i| {
                    let (x, y, k) = ((i / 4 % nw) * 2, (i / 4 / nw) * 2, i % 4);
                    ((at(x, y, k) + at(x + 1, y, k) + at(x, y + 1, k) + at(x + 1, y + 1, k) + 2) / 4) as u8
                })
                .collect();
            (w, h) = (nw, nh);
        }
    }
    t.create_view(&Default::default())
}

/// `STW_STEPPE`: 2 (default) drawn as plants (ADR 0168; marched where trees are off), 1 marched per pixel (ADR 0103), 0 no steppe.
fn steppe_mode() -> u32 {
    std::env::var("STW_STEPPE").map_or(2, |v| v.parse::<u32>().unwrap_or(2))
}

/// The cube-face lattice (finest units, `core-coords` `CellKey` level 32) linearised at the
/// camera: integer and fractional units under it, d(I, J) per metre and its inverse on the
/// tangent plane. Second-order error d^2 / R (1.4 m at 3 km), under the pixel there.
fn steppe_frame(f: &mut MatFrame, cam: DVec3, sun: DVec3, near: (f32, f32), cover: Option<&stw_ecology::landcover::LandCover>) {
    let (lat, lon, _) = ecef_to_geodetic(cam);
    let up = normal_from_geodetic(lat, lon);
    let face = stw_planet_shape::cube::face_of(up);
    let ij = |x: DVec3| lattice_ij(face, x);
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = up.cross(east);
    let h = 50.0;
    let de = (ij(cam + east * h) - ij(cam - east * h)) / (2.0 * h);
    let dn = (ij(cam + north * h) - ij(cam - north * h)) / (2.0 * h);
    let inv = glam::DMat2::from_cols(de, dn).inverse(); // units -> (east, north) metres
    let c = ij(cam);
    let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
    let on = steppe_mode();
    f.steppe_ij = [c.x.floor() as u32, c.y.floor() as u32, face as u32, on];
    f.steppe_ri = v4(east * de.x + north * dn.x, c.x.fract());
    f.steppe_rj = v4(east * de.y + north * dn.y, c.y.fract());
    let (ei, ej) = (east * inv.x_axis.x + north * inv.x_axis.y, east * inv.y_axis.x + north * inv.y_axis.y);
    f.steppe_ei = v4(ei, 0.5 * (ei.length() + ej.length()));
    f.steppe_ej = v4(ej, -1e7); // w: the camera's height, once the ground grid is filled
    f.steppe_up = v4(up, near.0 as f64);
    f.steppe_sun = v4(sun, near.1 as f64);
    if let Some(l) = cover.filter(|l| l.face == face as u32) {
        let u = [c.x / 16384.0 - l.origin[0] as f64, c.y / 16384.0 - l.origin[1] as f64];
        f.steppe_cover = [u[0] as f32, u[1] as f32, 1.0 / l.size[0] as f32, 1.0 / l.size[1] as f32];
    }
}

/// Page-cache configuration.
#[derive(Clone, Copy, Debug)]
pub struct PvtConfig {
    /// Finest texel (m).
    pub t0: f64,
    pub levels: usize,
    /// Texels per page side (each page carries one more texel of border).
    pub page: u32,
    /// Pages per window side, per level.
    pub window: u32,
    pub atlas_px: u32,
    /// Pages baked per frame at most.
    pub budget: usize,
}

impl Default for PvtConfig {
    fn default() -> Self {
        // t0 = 1/512 m: the 7.8 mm octave is fully weighted at 4 texels.
        PvtConfig { t0: 1.0 / 512.0, levels: 14, page: 64, window: 32, atlas_px: 4096, budget: 64 }
    }
}

impl PvtConfig {
    pub fn per_row(&self) -> u32 {
        self.atlas_px / (self.page + 1)
    }
    pub fn slots(&self) -> u32 {
        self.per_row() * self.per_row()
    }
    pub fn entries(&self) -> usize {
        self.levels * (self.window * self.window) as usize
    }
}

/// The cache region: a planet-fixed tangent plane (0.25 deg cells, as terrain-micro).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub index: [i32; 2],
    pub anchor: DVec3,
    /// Columns east, north, up (ECEF).
    pub basis: DMat3,
}

impl Region {
    pub const DEG: f64 = 0.25;
    pub fn of(p: DVec3) -> Self {
        let (lat, lon, _) = ecef_to_geodetic(p);
        let index = [(lat.to_degrees() / Self::DEG).floor() as i32, (lon.to_degrees() / Self::DEG).floor() as i32];
        let (la, lo) = (((index[0] as f64 + 0.5) * Self::DEG).to_radians(), ((index[1] as f64 + 0.5) * Self::DEG).to_radians());
        let up = normal_from_geodetic(la, lo);
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let north = up.cross(east);
        Region { index, anchor: geodetic_to_ecef(la, lo, 0.0), basis: DMat3::from_cols(east, north, up) }
    }
    pub fn local(&self, p: DVec3) -> DVec3 {
        self.basis.transpose() * (p - self.anchor)
    }
}

/// Per-frame statistics of the cache.
#[derive(Clone, Copy, Debug, Default)]
pub struct PvtStats {
    pub baked: usize,
    pub queued: usize,
    pub resident: usize,
    pub requested: usize,
    pub evicted: usize,
    pub atlas_full: usize,
}

struct Ring {
    bufs: Vec<(wgpu::Buffer, Arc<AtomicU8>)>,
    pending: Cell<Option<usize>>,
}
const FREE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

/// CPU side of the cache: residency, window, bake queue.
struct PvtState {
    cfg: PvtConfig,
    region: Option<Region>,
    /// slot + 1 per entry (0: empty), and which page it holds.
    table: Vec<u32>,
    held: Vec<Option<(usize, i64, i64)>>,
    free: Vec<u32>,
    origin: Vec<[i64; 2]>,
    queue: BTreeSet<(std::cmp::Reverse<usize>, u64, i64, i64)>,
    queued: HashSet<(usize, i64, i64)>,
    jobs: Vec<[i32; 4]>,
    stats: PvtStats,
    seq: u64,
    /// Frame each entry's page was last wanted (by a pixel or as an ancestor): LRU.
    last_used: Vec<u64>,
    frame: u64,
}

impl PvtState {
    fn new(cfg: PvtConfig) -> Self {
        PvtState {
            cfg,
            region: None,
            table: vec![0; cfg.entries()],
            held: vec![None; cfg.entries()],
            free: (0..cfg.slots()).rev().collect(),
            origin: vec![[0, 0]; cfg.levels],
            queue: BTreeSet::new(),
            queued: HashSet::new(),
            jobs: Vec::new(),
            stats: PvtStats::default(),
            seq: 0,
            last_used: vec![0; cfg.entries()],
            frame: 0,
        }
    }

    fn index(&self, l: usize, px: i64, py: i64) -> usize {
        let w = self.cfg.window as i64;
        l * (w * w) as usize + (py.rem_euclid(w) * w + px.rem_euclid(w)) as usize
    }

    fn in_window(&self, l: usize, px: i64, py: i64) -> bool {
        let o = self.origin[l];
        let w = self.cfg.window as i64;
        (0..w).contains(&(px - o[0])) && (0..w).contains(&(py - o[1]))
    }

    fn resident(&self, l: usize, px: i64, py: i64) -> bool {
        let i = self.index(l, px, py);
        self.held[i] == Some((l, px, py))
    }

    fn clear(&mut self) {
        self.table.iter_mut().for_each(|e| *e = 0);
        self.held.iter_mut().for_each(|h| *h = None);
        self.free = (0..self.cfg.slots()).rev().collect();
        self.queue.clear();
        self.queued.clear();
    }

    /// Moves the windows to the camera; evicts pages that left them.
    fn set_windows(&mut self, origins: &[[i64; 2]]) {
        self.origin.copy_from_slice(origins);
        let mut evicted = 0;
        for i in 0..self.held.len() {
            if let Some((l, px, py)) = self.held[i]
                && !self.in_window(l, px, py)
            {
                self.free.push(self.table[i] - 1);
                self.table[i] = 0;
                self.held[i] = None;
                evicted += 1;
            }
        }
        self.stats.evicted = evicted;
    }

    fn enqueue(&mut self, l: usize, px: i64, py: i64) {
        // the page and its coarser ancestors (fallback chain)
        let (mut l, mut px, mut py) = (l, px, py);
        while l < self.cfg.levels {
            if self.in_window(l, px, py) && self.resident(l, px, py) {
                let i = self.index(l, px, py);
                self.last_used[i] = self.frame;
            }
            if self.in_window(l, px, py) && !self.resident(l, px, py) && self.queued.insert((l, px, py)) {
                self.seq += 1;
                self.queue.insert((std::cmp::Reverse(l), self.seq, px, py));
            }
            l += 1;
            px = px.div_euclid(2);
            py = py.div_euclid(2);
        }
    }

    /// Takes up to `budget` pages: coarse levels first, then in request order.
    fn take_jobs(&mut self) {
        self.jobs.clear();
        let mut full = 0;
        // LRU victims: resident pages not wanted for at least 8 frames, oldest first
        let mut victims: Vec<(u64, usize)> = if self.queue.is_empty() || self.free.len() >= self.cfg.budget {
            Vec::new()
        } else {
            let mut v: Vec<(u64, usize)> =
                self.held.iter().enumerate().filter(|(i, h)| h.is_some() && self.last_used[*i] + 8 <= self.frame).map(|(i, _)| (self.last_used[i], i)).collect();
            v.sort_unstable_by(|a, b| b.cmp(a)); // pop() takes the oldest
            v
        };
        while self.jobs.len() < self.cfg.budget {
            let Some(k) = self.queue.pop_first() else { break };
            let (l, px, py) = (k.0.0, k.2, k.3);
            self.queued.remove(&(l, px, py));
            if !self.in_window(l, px, py) || self.resident(l, px, py) {
                continue;
            }
            let i = self.index(l, px, py);
            if self.held[i].is_some() {
                // window slot still held by an old page that is out of window (cannot
                // happen after set_windows); keep it simple
                continue;
            }
            if self.free.is_empty()
                && let Some((_, vi)) = victims.pop()
            {
                self.free.push(self.table[vi] - 1);
                self.table[vi] = 0;
                self.held[vi] = None;
            }
            let Some(slot) = self.free.pop() else {
                full += 1;
                break;
            };
            self.last_used[i] = self.frame;
            self.table[i] = slot + 1;
            self.held[i] = Some((l, px, py));
            self.jobs.push([l as i32, px as i32, py as i32, slot as i32]);
        }
        self.stats.baked = self.jobs.len();
        self.stats.queued = self.queue.len();
        self.stats.atlas_full = full;
        self.stats.resident = self.held.iter().filter(|h| h.is_some()).count();
    }
}

struct Shared {
    ground: wgpu::Texture,
    ground_view: wgpu::TextureView,
    density: wgpu::Texture,
    density_view: wgpu::TextureView,
    cover: wgpu::TextureView,
    linear: wgpu::Sampler,
    detail: wgpu::ComputePipeline,
    bake: wgpu::ComputePipeline,
    frame: wgpu::Buffer,
    octs: wgpu::Buffer,
    page_table: wgpu::Buffer,
    feedback: wgpu::Buffer,
    jobs: wgpu::Buffer,
    n_jobs: Cell<u32>,
    ring: Ring,
    stand_in: wgpu::TextureView,
    atlas_stand_in: wgpu::TextureView,
    width: u32,
    height: u32,
    micro: bool,
    reads: &'static [ResourceId],
    mode: Mode,
    cfg: PvtConfig,
}

/// The layer's passes and CPU state.
pub struct Materials {
    shared: Rc<Shared>,
    pub material: Material,
    pvt: RefCell<PvtState>,
    pub mode: Mode,
    /// Bake nothing (cache frozen): the pop measurement's control.
    pub freeze: Cell<bool>,
    /// Distances (m) where the standing steppe starts and is complete: past the blades when
    /// `grass` draws the foreground.
    pub steppe_near: Cell<(f32, f32)>,
    /// Distances (m) over which the steppe's sagebrush fades in: past the ones `shrubs` draws.
    pub sage_near: Cell<(f32, f32)>,
    cover: Option<Arc<stw_ecology::landcover::LandCover>>,
    ground: RefCell<Option<GroundGrid>>,
    deterministic: Cell<bool>,
    tint: wgpu::Texture,
    /// The steppe's plants as geometry, instead of the march (ADR 0168).
    pub plants: Option<plants::Plants>,
}

fn buffer(gpu: &GpuContext, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage, mapped_at_creation: false })
}

fn tex(gpu: &GpuContext, label: &str, w: u32, h: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

impl Materials {
    /// Imports `materials.albedo` and `materials.normal` (and the atlas in PVT mode) and
    /// registers the passes. `micro`: `terrain_micro.surface` and `.material` exist in
    /// the graph and are read (detail is then evaluated on the grains). `hiders`: which of
    /// [`TREES_SURFACE`] and [`GRASS_SURFACE`] are in the graph (the pixels they cover are skipped).
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, micro: bool, mode: Mode, cfg: PvtConfig, hiders: &[ResourceId]) -> Self {
        let mut reads = vec![VIS_DEPTH, TERRAIN_NORMAL, TERRAIN_COLOR, SURFACE_LDR];
        if micro {
            reads.extend([ResourceId::Shared("terrain_micro.surface"), ResourceId::Shared("terrain_micro.material")]);
        }
        reads.extend((mode == Mode::Pvt).then_some(ATLAS));
        reads.extend(hiders);
        let reads = &*reads.leak(); // once per engine
        // the plants of ADR 0168 are drawn into the trees' surface
        let trees = hiders.contains(&TREES_SURFACE) && steppe_mode() == 2;
        let material = Material::talus_regolith();
        let dev = &gpu.device;
        let module = gpu.shader_module("materials", SPIRV);
        let pipe = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        use wgpu::BufferUsages as B;
        use wgpu::TextureUsages as T;
        let octs_data = material.gpu_octaves();
        assert!(octs_data.len() <= MAX_OCT && cfg.levels <= MAX_LEVELS);
        let octs = buffer(gpu, "materials.octaves", (octs_data.len() * 80) as u64, B::STORAGE | B::COPY_DST);
        gpu.queue.write_buffer(&octs, 0, bytemuck::cast_slice(&octs_data));
        let n = cfg.entries() as u64 * 4;
        let ring = Ring {
            bufs: (0..3).map(|_| (buffer(gpu, "materials.feedback_read", n, B::MAP_READ | B::COPY_DST), Arc::new(AtomicU8::new(FREE)))).collect(),
            pending: Cell::new(None),
        };
        graph.import_texture(ALBEDO, tex(gpu, "materials.albedo", width, height, T::STORAGE_BINDING | T::TEXTURE_BINDING | T::COPY_SRC));
        graph.import_texture(NORMAL, tex(gpu, "materials.normal", width, height, T::STORAGE_BINDING | T::TEXTURE_BINDING | T::COPY_SRC));
        if mode == Mode::Pvt {
            graph.import_texture(ATLAS, tex(gpu, "materials.atlas", cfg.atlas_px, cfg.atlas_px, T::STORAGE_BINDING | T::TEXTURE_BINDING | T::COPY_SRC));
        }
        let cover = load_cover();
        let ground = ground_texture(gpu, "materials.ground", GROUND_N, 2, wgpu::TextureFormat::R32Float);
        let density = ground_texture(gpu, "materials.density", GROUND_N, 1, wgpu::TextureFormat::Rgba8Uint);
        let tint = ground_texture(gpu, "materials.tint", TINT_N, 1, wgpu::TextureFormat::Rgba8Unorm);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let plants = trees.then(|| plants::Plants::new(gpu, graph, [view(&ground), view(&density), view(&tint)]));
        let shared = Rc::new(Shared {
            ground_view: ground.create_view(&Default::default()),
            ground,
            density_view: density.create_view(&Default::default()),
            density,
            cover: cover_texture(gpu, cover.as_ref()),
            linear: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("materials.land_cover"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            detail: pipe("detail_main"),
            bake: pipe("bake_main"),
            frame: buffer(gpu, "materials.frame", std::mem::size_of::<MatFrame>() as u64, B::UNIFORM | B::COPY_DST),
            octs,
            page_table: buffer(gpu, "materials.page_table", n, B::STORAGE | B::COPY_DST),
            feedback: buffer(gpu, "materials.feedback", n, B::STORAGE | B::COPY_SRC | B::COPY_DST),
            jobs: buffer(gpu, "materials.bake_jobs", cfg.budget.max(1) as u64 * 48, B::STORAGE | B::COPY_DST),
            n_jobs: Cell::new(0),
            ring,
            stand_in: tex(gpu, "materials.no_micro", 1, 1, T::TEXTURE_BINDING).create_view(&Default::default()),
            atlas_stand_in: tex(gpu, "materials.no_atlas", 1, 1, T::TEXTURE_BINDING).create_view(&Default::default()),
            width,
            height,
            micro,
            reads,
            mode,
            cfg,
        });
        if mode == Mode::Pvt {
            graph.add_pass(Box::new(BakePass { shared: shared.clone(), bind: None }));
        }
        graph.add_pass(Box::new(DetailPass { shared: shared.clone(), bind: None }));
        if mode == Mode::Pvt {
            graph.add_pass(Box::new(FeedbackPass { shared: shared.clone() }));
        }
        Materials { shared, material, pvt: RefCell::new(PvtState::new(cfg)), mode, freeze: Cell::new(false), steppe_near: Cell::new((4.0, 9.0)), sage_near: Cell::new((0.0, 1.0)), cover: cover.map(Arc::new), ground: RefCell::new(None), tint, plants, deterministic: Cell::new(true) }
    }

    /// Gives the steppe terrain's heights, so plants stand on the ground every pixel agrees on.
    /// `albedo` colours the drawn ones.
    pub fn set_ground(&self, height: GroundHeight, albedo: GroundAlbedo) {
        *self.ground.borrow_mut() = self.cover.clone().map(|cover| GroundGrid::new(height, albedo, cover, self.shared.ground.clone(), self.shared.density.clone(), self.tint.clone()));
    }

    /// Off in live runs: a frame then never waits for a whole ground grid (default on).
    pub fn set_deterministic(&self, on: bool) {
        self.deterministic.set(on);
    }

    /// Writes this frame's inputs (and in PVT mode applies feedback and picks the pages
    /// to bake). `lod_camera`: the camera footprints are computed from (None: `cam`; the
    /// pop measurement passes the previous frame's camera). Call before `run_frame`.
    /// `sun_w`, `sky_w`: the frame's light in terrain's units.
    pub fn set_frame(&self, gpu: &GpuContext, cam: &CameraState, sun: DVec3, sun_w: [f32; 3], sky_w: [f32; 3], lod_camera: Option<DVec3>) -> PvtStats {
        let vp = view_proj_rte_f64(cam);
        let (ip, sub) = split_metres(cam.pos.to_array());
        let lod = lod_camera.unwrap_or(cam.pos) - cam.pos;
        let pix = 2.0 * (cam.fov_y * 0.5).tan() / cam.viewport.y as f64;
        let mut f = MatFrame::zeroed();
        f.inv_view_proj = vp.inverse().as_mat4().to_cols_array_2d();
        f.cam = [ip[0], ip[1], ip[2], self.material.octaves.len() as i32];
        f.cam_sub = [sub[0] as f32, sub[1] as f32, sub[2] as f32, pix as f32];
        f.lod = [lod.x as f32, lod.y as f32, lod.z as f32, self.shared.micro as u32 as f32];
        // STW_MAT_DEBUG: 1 no relief, 2 no albedo (cost split; spike only)
        let dbg = std::env::var("STW_MAT_DEBUG").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        f.relief = [self.material.relief_out.0, self.material.relief_out.1, self.material.base_rough, dbg as f32];
        f.dims = [self.shared.width, self.shared.height, W_MIN, if self.mode == Mode::Pvt { 1 } else { 0 }];
        steppe_frame(&mut f, cam.pos, sun, self.steppe_near.get(), self.cover.as_deref());
        f.steppe_sage = [self.sage_near.get().0, self.sage_near.get().1, 0.0, 0.0];
        f.steppe_sun_w = [sun_w[0], sun_w[1], sun_w[2], 0.0];
        f.steppe_sky_w = [sky_w[0], sky_w[1], sky_w[2], 0.0];
        if self.plants.is_none() {
            f.steppe_ij[3] = f.steppe_ij[3].min(1);
        }
        let mut below = None;
        if let Some(g) = &*self.ground.borrow() {
            let h = ecef_to_geodetic(cam.pos).2;
            let face = f.steppe_ij[2] as u8;
            if self.cover.as_ref().is_some_and(|c| c.face == face as u32) && g.update(gpu, face, lattice_ij(face, cam.pos), h, self.deterministic.get()) {
                f.steppe_ej[3] = h as f32;
                let c = f.steppe_ij;
                below = Some(h - (g.height)(face, c[0] as u64, c[1] as u64, 18).0);
            }
        }
        if let Some(p) = &self.plants {
            p.set_frame(gpu, &f, vp, pix, below);
        }
        let mut st = PvtStats::default();
        if self.mode == Mode::Pvt {
            st = self.pvt_frame(gpu, cam.pos, &mut f);
        }
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&f));
        st
    }

    fn pvt_frame(&self, gpu: &GpuContext, cam: DVec3, f: &mut MatFrame) -> PvtStats {
        let cfg = self.shared.cfg;
        let mut p = self.pvt.borrow_mut();
        let reg = Region::of(cam);
        if p.region != Some(reg) {
            p.clear();
            p.region = Some(reg);
        }
        let local = reg.local(cam);
        let (e, n) = (reg.basis.col(0), reg.basis.col(1));
        f.east = [e.x as f32, e.y as f32, e.z as f32, cfg.t0 as f32];
        f.north = [n.x as f32, n.y as f32, n.z as f32, cfg.levels as f32];
        f.cam_plane = [0.0, 0.0, local.z as f32, 0.0];
        f.pvt = [cfg.window as i32, cfg.page as i32, cfg.per_row() as i32, 1];
        let mut origins = vec![[0i64; 2]; cfg.levels];
        for (l, o) in origins.iter_mut().enumerate() {
            let t = cfg.t0 * (1u64 << l) as f64;
            let c = [local.x / t, local.y / t];
            let ci = [c[0].floor(), c[1].floor()];
            let half = cfg.window as i64 / 2;
            *o = [(ci[0] as i64).div_euclid(cfg.page as i64) - half, (ci[1] as i64).div_euclid(cfg.page as i64) - half];
            f.lvl_page[l] = [ci[0] as i32, ci[1] as i32, o[0] as i32, o[1] as i32];
            f.lvl_frac[l] = [(c[0] - ci[0]) as f32, (c[1] - ci[1]) as f32, 0.0, 0.0];
        }
        p.set_windows(&origins);
        // feedback that arrived (1 to 3 frames old), mapped onto the current windows
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let mut requested = 0;
        let w = cfg.window as i64;
        for (buf, state) in &self.shared.ring.bufs {
            if state.load(Ordering::SeqCst) != READY {
                continue;
            }
            let v: Vec<u32> = bytemuck::cast_slice(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec();
            buf.unmap();
            state.store(FREE, Ordering::SeqCst);
            for (i, &x) in v.iter().enumerate() {
                if x == 0 {
                    continue;
                }
                requested += 1;
                let l = i / (w * w) as usize;
                let r = (i % (w * w) as usize) as i64;
                let (mx, my) = (r % w, r / w);
                let o = p.origin[l];
                // the unique page of the window with these residues
                let px = o[0] + (mx - o[0]).rem_euclid(w);
                let py = o[1] + (my - o[1]).rem_euclid(w);
                p.enqueue(l, px, py);
            }
        }
        p.frame += 1;
        if self.freeze.get() {
            p.jobs.clear();
            p.stats.baked = 0;
        } else {
            p.take_jobs();
        }
        p.stats.requested = requested;
        gpu.queue.write_buffer(&self.shared.page_table, 0, bytemuck::cast_slice(&p.table));
        if !p.jobs.is_empty() {
            // per job: address, page origin on the region plane as a lattice point (f64)
            let mut v: Vec<[i32; 4]> = Vec::with_capacity(p.jobs.len() * 3);
            for j in &p.jobs {
                let t = cfg.t0 * (1u64 << j[0]) as f64;
                let o = (j[1] as f64 * cfg.page as f64) * t;
                let o2 = (j[2] as f64 * cfg.page as f64) * t;
                let x = reg.anchor + reg.basis.col(0) * o + reg.basis.col(1) * o2;
                let (ip, sub) = split_metres(x.to_array());
                v.push(*j);
                v.push([ip[0], ip[1], ip[2], 0]);
                v.push([(sub[0] as f32).to_bits() as i32, (sub[1] as f32).to_bits() as i32, (sub[2] as f32).to_bits() as i32, 0]);
            }
            gpu.queue.write_buffer(&self.shared.jobs, 0, bytemuck::cast_slice(&v));
        }
        self.shared.n_jobs.set(p.jobs.len() as u32);
        p.stats
    }

    /// Call after `run_frame`: maps the feedback copy recorded this frame.
    pub fn after_frame(&self) {
        if let Some(k) = self.shared.ring.pending.take() {
            let (buf, state) = &self.shared.ring.bufs[k];
            state.store(MAPPING, Ordering::SeqCst);
            let st = state.clone();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { FREE }, Ordering::SeqCst));
        }
    }

    /// Resident page list (level, page x, page y, slot) for determinism checks.
    pub fn resident_pages(&self) -> Vec<[i64; 4]> {
        let p = self.pvt.borrow();
        let mut v: Vec<[i64; 4]> = p.held.iter().zip(&p.table).filter_map(|(h, &e)| h.map(|(l, x, y)| [l as i64, x, y, e as i64 - 1])).collect();
        v.sort();
        v
    }

    /// FNV-1a hash of each resident page's texels (Rgba16Float bytes, border included),
    /// keyed by (level, page x, page y): page content must be a pure function of the
    /// address. Blocking readback of the whole atlas; spike tool only.
    pub fn page_hashes(&self, gpu: &GpuContext, graph: &FrameGraph) -> Vec<([i64; 3], u64)> {
        let cfg = self.shared.cfg;
        let atlas = graph.resources().texture(ATLAS);
        let (w, h) = (cfg.atlas_px, cfg.atlas_px);
        let row = w as u64 * 8;
        let buf = buffer(gpu, "materials.atlas_read", row * h as u64, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            atlas.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let data = buf.slice(..).get_mapped_range().expect("mapped");
        let side = (cfg.page + 1) as usize;
        let per = cfg.per_row() as usize;
        let mut out = Vec::new();
        for [l, x, y, slot] in self.resident_pages() {
            let (sx, sy) = ((slot as usize % per) * side, (slot as usize / per) * side);
            let mut hsh: u64 = 0xcbf2_9ce4_8422_2325;
            for r in 0..side {
                let o = (sy + r) * row as usize + sx * 8;
                for b in &data[o..o + side * 8] {
                    hsh = (hsh ^ *b as u64).wrapping_mul(0x100_0000_01b3);
                }
            }
            out.push(([l, x, y], hsh));
        }
        out
    }

    pub fn config(&self) -> PvtConfig {
        self.shared.cfg
    }

    /// Runs the material function on the GPU at points (offset from the camera lattice
    /// point `cam` in metres, footprint in metres). Blocking; tests only.
    pub fn probe(gpu: &GpuContext, material: &Material, cam: &LatticePoint3, pts: &[[f32; 4]]) -> Vec<[[f32; 4]; 2]> {
        let dev = &gpu.device;
        let module = gpu.shader_module("materials.probe", SPIRV);
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("materials.probe"),
            layout: None,
            module: &module,
            entry_point: Some("probe_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        use wgpu::BufferUsages as B;
        let mut f = MatFrame::zeroed();
        f.cam = [cam.p[0], cam.p[1], cam.p[2], material.octaves.len() as i32];
        f.cam_sub = [cam.sub[0], cam.sub[1], cam.sub[2], 0.0];
        f.relief = [material.relief_out.0, material.relief_out.1, material.base_rough, 0.0];
        f.dims = [0, 0, W_MIN, 0];
        let fb = buffer(gpu, "probe.frame", std::mem::size_of::<MatFrame>() as u64, B::UNIFORM | B::COPY_DST);
        gpu.queue.write_buffer(&fb, 0, bytemuck::bytes_of(&f));
        let oc = material.gpu_octaves();
        let ob = buffer(gpu, "probe.octs", (oc.len() * 80) as u64, B::STORAGE | B::COPY_DST);
        gpu.queue.write_buffer(&ob, 0, bytemuck::cast_slice(&oc));
        let pin = buffer(gpu, "probe.in", (pts.len() * 16) as u64, B::STORAGE | B::COPY_DST);
        gpu.queue.write_buffer(&pin, 0, bytemuck::cast_slice(pts));
        let size = (pts.len() * 32) as u64;
        let pout = buffer(gpu, "probe.out", size, B::STORAGE | B::COPY_SRC);
        let read = buffer(gpu, "probe.read", size, B::MAP_READ | B::COPY_DST);
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[bentry(0, &fb), bentry(1, &ob), bentry(12, &pin), bentry(13, &pout)],
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            p.set_pipeline(&pipeline);
            p.set_bind_group(0, &bg, &[]);
            p.dispatch_workgroups((pts.len() as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&pout, 0, &read, 0, size);
        gpu.queue.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        let v: Vec<[[f32; 4]; 2]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec();
        v
    }
}

fn bentry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}

fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

/// terrain.normal (terrain-0025): the normal terrain shaded with, the base under the detail.
const TERRAIN_NORMAL: ResourceId = ResourceId::Shared("terrain.normal");
/// Terrain's own shade, and the same with the grass canopy blended over it.
const TERRAIN_COLOR: ResourceId = ResourceId::Shared("terrain.color");
const SURFACE_LDR: ResourceId = ResourceId::Shared("app.surface_ldr");
pub const TREES_SURFACE: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
pub const GRASS_SURFACE: ResourceId = ResourceId::Shared("grass.surface");

struct DetailPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for DetailPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: DETAIL_PASS, kind: PassKind::Compute, reads: self.shared.reads, writes: &[ALBEDO, NORMAL], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let (ms, mm) = if sh.micro {
                (r.view(ResourceId::Shared("terrain_micro.surface")), r.view(ResourceId::Shared("terrain_micro.material")))
            } else {
                (&sh.stand_in, &sh.stand_in)
            };
            let atlas = if sh.mode == Mode::Pvt { r.view(ATLAS) } else { &sh.atlas_stand_in };
            let entries = vec![
                bentry(0, &sh.frame),
                bentry(1, &sh.octs),
                tv(2, &dv),
                tv(3, ms),
                tv(4, mm),
                tv(5, r.view(ALBEDO)),
                tv(6, r.view(NORMAL)),
                bentry(7, &sh.page_table),
                bentry(8, &sh.feedback),
                tv(9, atlas),
                tv(14, r.view(TERRAIN_NORMAL)),
                tv(15, &sh.cover),
                wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::Sampler(&sh.linear) },
                tv(17, &sh.ground_view),
                tv(18, &sh.density_view),
                tv(19, r.view(TERRAIN_COLOR)),
                tv(20, r.view(SURFACE_LDR)),
                tv(21, if sh.reads.contains(&TREES_SURFACE) { r.view(TREES_SURFACE) } else { &sh.stand_in }), // zeros: no trees
                tv(22, if sh.reads.contains(&GRASS_SURFACE) { r.view(GRASS_SURFACE) } else { &sh.stand_in }),
            ];
            // one entry point serves both modes: every binding is bound (stand-ins in analytic mode)
            let layout = sh.detail.get_bind_group_layout(0);
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(DETAIL_PASS), layout: &layout, entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.detail);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}

struct BakePass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for BakePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: BAKE_PASS, kind: PassKind::Compute, reads: &[], writes: &[ATLAS], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(BAKE_PASS),
                layout: &sh.bake.get_bind_group_layout(0),
                entries: &[
                    bentry(0, &sh.frame),
                    bentry(1, &sh.octs),
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(r.view(ATLAS)) },
                    bentry(11, &sh.jobs),
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let n = sh.n_jobs.get();
        if n == 0 {
            return;
        }
        let tiles = (sh.cfg.page + 1).div_ceil(8);
        let mut c = ctx.compute();
        c.set_pipeline(&sh.bake);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(tiles * tiles, n, 1);
    }
}

/// Copies this frame's feedback to a free readback buffer and clears it.
struct FeedbackPass {
    shared: Rc<Shared>,
}

impl Pass for FeedbackPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: FEEDBACK_PASS, kind: PassKind::Copy, reads: &[ALBEDO], writes: &[], max_dispatches: 0 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let enc = ctx.encoder();
        if let Some(k) = sh.ring.bufs.iter().position(|(_, s)| s.load(Ordering::SeqCst) == FREE) {
            let (buf, state) = &sh.ring.bufs[k];
            enc.copy_buffer_to_buffer(&sh.feedback, 0, buf, 0, sh.feedback.size());
            state.store(COPIED, Ordering::SeqCst);
            sh.ring.pending.set(Some(k));
        }
        enc.clear_buffer(&sh.feedback, 0, None);
    }
}

/// quartzite.slang: scale of a noise's x derivative (per cell) to the value's spread, for the
/// B joint masks (test `quartzite_derivative_masks`).
pub const QZ_DMASK: f64 = 0.3834;
/// quartzite.slang: mean of a major-joint length mask taken from a derivative (both sets).
pub const QZ_MJ_SHARE_B: f64 = 0.3238;

#[cfg(test)]
mod tests {
    use super::*;

    /// The quartzite material's masks have the means quartzite.slang divides by: the major
    /// joints' length mask saturate(0.17 + 2 n) (QZ_MJ_SHARE), and the symmetric masks
    /// (joint, lichen, varnish: saturate(0.5 + k n)) 0.5.
    #[test]
    fn quartzite_mask_means() {
        let seeds = quartzite_seeds();
        let s = OctaveSeed3 { s: [seeds[34][0], seeds[34][1], seeds[34][2]], off: stw_procgen_core::noise::OctaveSeed([seeds[35][0], seeds[35][1], seeds[35][2]]) };
        let (mut mj, mut sym, mut n) = (0.0f64, 0.0f64, 0.0f64);
        let mut h = 0x1234_5678u32;
        for _ in 0..200_000 {
            let mut r = || {
                h ^= h << 13;
                h ^= h >> 17;
                h ^= h << 5;
                h
            };
            // points over 64 km (w 11 cells are 8 m)
            let p = LatticePoint3 { p: [(r() >> 8) as i32, (r() >> 8) as i32, (r() >> 8) as i32], sub: [0.5; 3] };
            let v = gnoise3(&p, 11, &s).v as f64;
            mj += (0.17 + 2.0 * v).clamp(0.0, 1.0);
            sym += (0.5 + 2.5 * v).clamp(0.0, 1.0);
            n += 1.0;
        }
        let (mj, sym) = (mj / n, sym / n);
        eprintln!("major joint mask mean {mj:.4}, symmetric {sym:.4}");
        assert!((mj - 0.321).abs() < 0.005, "QZ_MJ_SHARE is {mj:.4}");
        assert!((sym - 0.5).abs() < 0.005, "{sym:.4}");
    }

    /// The B joint masks reuse the A masks' noise call: the derivative along x, times the cell
    /// size and QZ_DMASK (so its spread matches the value's), is a second mask with about the
    /// same statistics. Prints the scale and the B means for quartzite.slang.
    #[test]
    fn quartzite_derivative_masks() {
        let seeds = quartzite_seeds();
        let s = OctaveSeed3 { s: [seeds[34][0], seeds[34][1], seeds[34][2]], off: stw_procgen_core::noise::OctaveSeed([seeds[35][0], seeds[35][1], seeds[35][2]]) };
        let mut h = 0x9e37_79b9u32;
        let mut r = || {
            h ^= h << 13;
            h ^= h >> 17;
            h ^= h << 5;
            h
        };
        let n = 200_000;
        let mut vs = Vec::with_capacity(n);
        let mut ds = Vec::with_capacity(n);
        let mut dy = Vec::with_capacity(n);
        let mut dz = Vec::with_capacity(n);
        for _ in 0..n {
            let p = LatticePoint3 { p: [(r() >> 8) as i32, (r() >> 8) as i32, (r() >> 8) as i32], sub: [(r() >> 8) as f32 / 16777216.0, (r() >> 8) as f32 / 16777216.0, (r() >> 8) as f32 / 16777216.0] };
            let g = gnoise3(&p, 11, &s);
            vs.push(g.v as f64);
            ds.push(g.d[0] as f64 * 2048.0);
            dy.push(g.d[1] as f64 * 2048.0);
            dz.push(g.d[2] as f64 * 2048.0);
        }
        let sd = |x: &[f64]| (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
        let k = sd(&vs) / sd(&ds);
        let mean = |x: &[f64], f: &dyn Fn(f64) -> f64| x.iter().map(|&v| f(v)).sum::<f64>() / x.len() as f64;
        let mj_a = mean(&vs, &|v| (0.17 + 2.0 * v).clamp(0.0, 1.0));
        let mj_b = mean(&ds, &|d| (0.17 + 2.0 * k * d).clamp(0.0, 1.0));
        let sym_b = mean(&ds, &|d| (0.5 + 2.5 * k * d).clamp(0.0, 1.0));
        let corr = vs.iter().zip(&ds).map(|(a, b)| a * b).sum::<f64>() / n as f64 / (sd(&vs) * sd(&ds));
        eprintln!("QZ_DMASK {k:.5}; major joint mask mean A {mj_a:.4} B {mj_b:.4}; symmetric B {sym_b:.4}; corr(v, d) {corr:.3}");
        assert!((k - QZ_DMASK).abs() < 0.02 * QZ_DMASK, "QZ_DMASK is {k:.5}");
        assert!((mj_b - QZ_MJ_SHARE_B).abs() < 0.005, "QZ_MJ_SHARE_B is {mj_b:.4}");
        assert!((sym_b - 0.5).abs() < 0.005 && corr.abs() < 0.05);
        // the major-joint masks from the y and z derivatives of the 8 m warp (same scale)
        for (name, d) in [("y", &dy), ("z", &dz)] {
            let m = mean(d, &|v| (0.17 + 2.0 * QZ_DMASK * v).clamp(0.0, 1.0));
            let c = vs.iter().zip(d.iter()).map(|(a, b)| a * b).sum::<f64>() / n as f64 / (sd(&vs) * sd(d));
            eprintln!("major joint mask from d{name}: mean {m:.4}, sd ratio {:.4}, corr(v) {c:.3}", sd(&vs) / sd(d));
            assert!((m - QZ_MJ_SHARE_B).abs() < 0.005 && c.abs() < 0.05, "d{name}: {m:.4}");
        }
        let cyz = dy.iter().zip(&dz).map(|(a, b)| a * b).sum::<f64>() / n as f64 / (sd(&dy) * sd(&dz));
        assert!(cyz.abs() < 0.05, "corr(dy, dz) {cyz:.3}");
    }

    #[test]
    fn noise_stats_are_plausible() {
        let (s, g) = noise_stats();
        assert!(s > 0.1 && s < 0.6, "{s}");
        assert!(g > 0.3 && g < 5.0, "{g}");
    }

    /// README guarantee 1: the albedo ratio's mean over many points is 1 within 1% at
    /// every footprint octave.
    #[test]
    fn albedo_mean_is_one_at_every_footprint() {
        let m = Material::talus_regolith();
        for k in 0..12 {
            let f = 0.002 * 2f32.powi(k);
            let mut sum = [0.0f64; 3];
            let n = 4096;
            for i in 0..n {
                let h = stw_procgen_core::pcg4d([i, k as u32, 3, 5]);
                let x = [(h[0] % 4_000_000) as f64 * 0.0137, (h[1] % 4_000_000) as f64 * 0.0137, (h[2] % 4_000_000) as f64 * 0.0137];
                let q = LatticePoint3::from_metres(x);
                let s = m.eval(&q, f);
                for (sc, r) in sum.iter_mut().zip(s.ratio) {
                    *sc += r as f64;
                }
            }
            for (c, sc) in sum.iter().enumerate() {
                let mean = sc / n as f64;
                assert!((mean - 1.0).abs() < 0.01, "footprint {f} channel {c}: mean {mean}");
            }
        }
    }

    /// Every node of the new window that the old one lacks comes once, none that it holds, and no
    /// rectangle crosses the texture's edge.
    #[test]
    fn missing_nodes_come_exactly_once() {
        let n = GROUND_N;
        let p = [1000, -300];
        let moves = [[0, 0], [1, 0], [0, -1], [3, -7], [-20, 5], [n - 1, 1], [-n, 0], [n, 4], [5000, 5000], [-250, -250]];
        for (old, o) in moves.iter().map(|d| (Some(p), [p[0] + d[0], p[1] + d[1]])).chain([(None, p)]) {
            let mut seen = vec![0u8; (n * n) as usize];
            for (at, size) in missing(old, o) {
                assert!(at.iter().zip(size).all(|(&a, s)| s > 0 && a.rem_euclid(n) + s <= n));
                for y in at[1]..at[1] + size[1] {
                    for x in at[0]..at[0] + size[0] {
                        seen[((y - o[1]) * n + x - o[0]) as usize] += 1;
                    }
                }
            }
            for (k, &c) in seen.iter().enumerate() {
                let (x, y) = (o[0] + k as i64 % n, o[1] + k as i64 / n);
                let held = old.is_some_and(|p| (p[0]..p[0] + n).contains(&x) && (p[1]..p[1] + n).contains(&y));
                assert_eq!(c, u8::from(!held), "move {old:?} to {o:?}, node {x} {y}");
            }
        }
    }
}
