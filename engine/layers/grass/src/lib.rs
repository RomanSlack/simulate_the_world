//! `stw-grass`: valley-floor grassland in the live engine (grass-0002).
//! Spec: `layers/grass/README.md`.
//!
//! [`Grass::new`] adds three passes to a render-core frame graph:
//!
//! - `grass.place` (compute): clump candidates on the `ecology.clump` lattice around the
//!   camera, integer survival per ecology profile, cull, LOD bucket, explicit fade by hash.
//! - `grass.canopy` (raster, full screen): ground pixels inside the grass domain get the
//!   interspace ground plus the residual canopy (clumps not drawn) as a Boolean gap-fraction
//!   mixture. This is the far band and the ground between near clumps.
//! - `grass.draw` (raster): blades and culms of the explicit clumps (near band).
//!
//! Both raster passes write terrain's 8-bit forward-shade convention into [`SURFACE`] (the
//! surface the app's material-resolve placeholder reads) and `grass.draw` writes
//! `vis.depth`, so lighting, aerial perspective and exposure see the grass. They also write
//! [`GRASS_SURFACE`] (Rgba16Float, cleared each frame), the contract with the material
//! resolve: r = blade coverage of the pixel (blades are coverage-blended: analytic edge and
//! thin-line coverage, v12), g = r times the direct sun's share of the blade shade
//! (light.sun_vis scales that share), a = canopy coverage of the ground in [0, 1].
//! Ground detail (terrain-micro, materials) belongs to the ground, so the resolve must not
//! apply it to blade pixels and must scale it down by the canopy coverage.
//!
//! CPU per frame: the uniform, plus on anchor moves (every ~9 m) a 256 x 256 height grid
//! from terrain's `height_at_key` and two ecology windows from `community_at`, and, with a
//! river product ([`Grass::set_rivers`], grass-0003), a wetted-channel mask on the height
//! grid from `water-rivers`' `distance_to_water_m` (ADR 0033 point 2): no clump roots in
//! the channel.

mod contact;
mod order;
pub mod species;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{mpsc, Arc};

use glam::{DMat3, DVec2, DVec3};
use rayon::prelude::*;
use stw_core_coords::CameraState as CoreCamera;
use stw_ecology::CommunityField;
use stw_planet_shape::cube::normal_to_key;
use stw_planet_shape::offset::{AnchorGpu, OffsetAnchor};
use stw_procgen_core::noise::LatticePoint;
use stw_procgen_core::seed::LayerSeed;
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}};
use stw_terrain::Terrain;
use stw_water_lakes::Region;
use stw_water_rivers::Rivers;

pub use species::{NUM_PROFILES, PROFILES, SPECIES};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/grass.spv"));

/// The 8-bit forward-shaded surface (terrain.color's sampled copy) that the app's
/// material-resolve placeholder turns into radiance. Grass writes it in the same convention.
pub const SURFACE: ResourceId = ResourceId::Shared("app.surface_ldr");
/// Grass's surface contract with the material resolve (see the crate docs).
pub const GRASS_SURFACE: ResourceId = ResourceId::Shared("grass.surface");
pub const GRASS_SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const VIS_DEPTH: ResourceId = stw_render_core::vis::VIS_DEPTH;
pub const CLUMPS: ResourceId = ResourceId::Shared("grass.clumps");
pub const ARGS: ResourceId = ResourceId::Shared("grass.args");
/// `grass.emergent` (ADR 0038 amendment 1): a storage buffer of EMERGENT_N^2 u32, the tallest
/// emergent tuft per EMERGENT_CELL_M cell in anchor-local (east, north) metres, centred on the
/// anchor, packed as (height above the snow, 2 mm) << 22 | (crown radius, 1 cm) << 16 |
/// (offset x, 1/256 cell) << 8 | offset y; 0 none. Written by `grass.place` under snow only.
pub const EMERGENT: ResourceId = ResourceId::Shared("grass.emergent");
pub const EMERGENT_N: u32 = 384;
pub const EMERGENT_CELL_M: f32 = 0.25;

/// Where `grass.emergent` lies this frame: its anchor relative to the camera (ECEF, m) and the
/// anchor's east and north axes (ECEF).
#[derive(Clone, Copy, Debug)]
pub struct EmergentFrame {
    /// The anchor (face, i, j finest units): the grid's content changes only with it.
    pub key: (u8, u64, u64),
    pub anchor_rel: [f32; 3],
    pub basis_e: [f32; 3],
    pub basis_n: [f32; 3],
}

pub const PASS_PLACE: &str = "grass.place";
pub const PASS_CANOPY: &str = "grass.canopy";
pub const PASS_DRAW: &str = "grass.draw";
pub const TIMING_GROUP: &str = "grass";

/// Placement class stand-in for ecology's `ecology.clump` (ADR 0012): level 26, 4 candidates
/// per cell, keyed by ecology's layer id, placement version 1, until ecology-0006 publishes
/// the class and its `class_t24`.
pub const CLUMP_LEVEL: u8 = 26;
pub const CLUMP_LAYER: u16 = 24;
pub const PLACEMENT_VERSION: u32 = 1;
pub const WORLD_SEED: u64 = stw_terrain::height::WORLD_SEED;

const BUCKETS: u64 = 4;
const CAPACITY: u64 = 262_144;
const CLUMP_BYTES: u64 = 32;
const GRID: u32 = 256;
/// Finest units per height texel (level 24, about 0.55 m).
const GRID_UNITS: u32 = 256;
/// Anchor snap (finest units): the grid is rebuilt when the snapped camera moves.
const ANCHOR_SNAP: u64 = 4096;
const ECO: u32 = 256;
const ECO_NEAR_SHIFT: u32 = 13; // level 19 texels (about 17 m)
const ECO_FAR_SHIFT: u32 = 18; // level 14 texels (about 560 m)
/// Terrain-normal window: NORM^2 texels of level 18 (about 35 m), about 18 km across,
/// rebuilt when the camera's texel moves by NORM_SNAP texels.
const NORM: u32 = 512;
const NORM_SHIFT: u32 = 14;
const NORM_SNAP: i64 = 64;
/// Terrain vertex level the normals are taken at (about 10 m cells: smooth like terrain's
/// own shading at a few km).
const NORM_LEVEL: u8 = 20;
/// Ground under the far tufts: FAR^2 texels of FAR_UNITS (about 4.7 m), centred on the anchor
/// (the shader's FAR_N, FAR_UNITS), and the distance they reach (its FAR_R1).
const FAR: u32 = 128;
const FAR_UNITS: i64 = 2048;
const FAR_R1_M: f32 = 285.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    anchor: AnchorGpu,
    anchor_rel: [f32; 4],
    basis_e: [f32; 4],
    basis_n: [f32; 4],
    basis_u: [f32; 4],
    cam_local: [f32; 4],
    window: [i32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    seed: [u32; 4],
    lod: [f32; 4],
    grid: [i32; 4],
    eco: [i32; 4],
    eco_far: [i32; 4],
    cell0: [u32; 4],
    wind: [f32; 4],
    debug: [f32; 4],
    /// Terrain-normal window: (texels, shift, first dI, first dJ) relative to the anchor.
    norm: [i32; 4],
    /// Anchor-local east/north metres -> finest-unit offsets (dI, dJ): row-major 2x2.
    l2f: [f32; 4],
    snow: [f32; 4],
    plant_snow: [f32; 4],
    bed: [[f32; 4]; 2],
    trail: [[f32; 4]; 32],
    roots: [[f32; 4]; 16],
    woodland: Woodland,
    shelter: [[f32; 4]; 18],
    wind_field: stw_wind::FieldRows,
}

/// A 16 m ECEF crown density lattice, camera position in lattice units
/// and reciprocal spacing (zero to disable). Four x-neighbours per word.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Woodland {
    pub offset: [f32; 4],
    pub packed: [[u32; 4]; 256],
}

impl Default for Woodland {
    fn default() -> Self {
        Self { offset: [0.; 4], packed: [[0; 4]; 256] }
    }
}

/// Per-frame inputs from the app.
#[derive(Clone, Copy, Debug)]
pub struct GrassFrame<'a> {
    pub cam: &'a CoreCamera,
    /// Unit direction to the sun (ECEF).
    pub sun: DVec3,
    /// Terrain's forward-shade weights: direct `sun_intensity x tint` and sky `Look::sky`.
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Seconds for walker contact recovery.
    pub time_s: f64,
    /// Snow depth at the camera (m; 0 without snow). Blade parts below it are not drawn
    /// (ADR 0038; the field is 1 km, the grass domain 50 m).
    pub snow_depth_m: f32,
    /// Interception, wind east/north and thaw (ADR 0047).
    pub plant_snow: [f32; 4],
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
    /// Grounded walker position in ECEF metres. None in flight.
    pub foot: Option<DVec3>,
    /// Relative ECEF to local snow UV, zero when inactive.
    pub bed: [[f32; 4]; 2],
    /// Nearby stem centres in camera-relative ECEF and radii in metres (ADR 0046).
    pub roots: [[f32; 4]; 16],
    pub woodland: Woodland,
    /// ECEF grid projection and 8 by 8 speed fractions (ADR 0075).
    pub shelter: [[f32; 4]; 18],
    /// Share of the leaves green in late June that have cured since (proposed ADR 0130).
    pub cured: f32,
}

/// Tunables that are not data (README "LOD").
#[derive(Clone, Copy, Debug)]
pub struct GrassOpts {
    /// Explicit clumps at full weight inside `r0`, none beyond `r1` (metres).
    pub r0: f32,
    pub r1: f32,
    /// Show profile shares as flat colours (debug).
    pub debug_profiles: bool,
}

impl Default for GrassOpts {
    fn default() -> Self {
        Self { r0: 22.0, r1: 54.0, debug_profiles: false }
    }
}

struct Anchor {
    face: u8,
    i0: u64,
    j0: u64,
    off: OffsetAnchor,
}

struct Shared {
    terrain: Arc<Terrain>,
    field: Arc<Option<CommunityField>>,
    opts: GrassOpts,
    frame_buf: wgpu::Buffer,
    order: order::ClumpOrder,
    heights: wgpu::Texture,
    eco_near: wgpu::Texture,
    eco_far: wgpu::Texture,
    /// Wetted-channel mask on the height grid (RG8Unorm, water and mountain bank influence); zero without water.
    wet: wgpu::Texture,
    /// Ground of the far tufts (Rg32Float: height above the anchor, root exclusion).
    far: wgpu::Texture,
    rivers: Option<Arc<Rivers>>,
    lakes: Option<Arc<Region>>,
    alpine: Option<AlpineFn>,
    norm: wgpu::Texture,
    /// (face, first texel i, first texel j) of the normal window, level NORM_LEVEL texels.
    norm_at: Option<(u8, i64, i64)>,
    /// `GrassFrame::cured` the species and profile buffers hold, and the profiles' cell area.
    cured: f32,
    cell_area: f64,
    /// Debug view (STW_GRASS_DEBUG=N, shader canopy_fs); 0 off.
    debug_mode: f32,
    /// STW_GRASS_AA=0 restores opaque v11 blades.
    /// STW_GRASS_PPR_SCALE scales the pixels per radian grass
    /// sees (0.5 at 3840x2160 keeps 1920x1080 geometry for a supersampled reference).
    legacy_aa: bool,
    forest_floor: bool,
    ppr_scale: f32,
    sampler: wgpu::Sampler,
    species: wgpu::Buffer,
    profiles: wgpu::Buffer,
    anchor: Option<Anchor>,
    /// Profile shares of every community id.
    comm_profile: Arc<Vec<Option<(usize, u8)>>>,
    pub stats: GrassStats,
    /// Background builds (the anchor windows and the normal window are pure functions of
    /// their snapped position): (requested key, frame started, result).
    pending_anchor: Option<Pending<(u8, u64, u64), AnchorData>>,
    trail: contact::Trail,
    /// This frame's `grass.emergent` placement (None until anchored).
    emergent: Option<EmergentFrame>,
    pending_norm: Option<Pending<(u8, i64, i64), NormData>>,
    frame: u64,
    /// One long-lived thread runs the builds (spawning a thread per build cost up to 57 ms
    /// on the render thread on the pod).
    worker: Worker,
    /// Apply background builds a fixed number of frames after they start (headless and
    /// bench: reproducible); off: as soon as they are ready (windowed: never blocks).
    deterministic: bool,
}

type Job = Box<dyn FnOnce() + Send>;

/// A long-lived build thread fed through a channel.
struct Worker(mpsc::Sender<Job>);

impl Worker {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("grass-windows".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            })
            .expect("grass worker thread");
        Self(tx)
    }
    fn send(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

/// A background build: (key, frame started, result channel).
type Pending<K, T> = (K, u64, mpsc::Receiver<T>);
type NormData = Vec<[i8; 4]>;

/// Frames after which a background build is applied in deterministic mode.
const APPLY_AFTER_FRAMES: u64 = 2;

/// Alpine ground (ecology, ADR 0107): the landform field for a window at (lat, lon) degrees and
/// today's snow threshold. Called outside rayon (it may bake).
pub type AlpineFn = Arc<dyn Fn(f64, f64) -> (Arc<stw_ecology::alpine::Field>, f32) + Send + Sync>;

/// CPU products of an anchor move (built off the render thread).
struct AnchorData {
    face: u8,
    i0: u64,
    j0: u64,
    h_ref: f64,
    heights: Vec<f32>,
    eco: [Vec<[u8; 4]>; 2],
    wet: Vec<[u8; 2]>,
    /// Far tufts' ground: height above the anchor and root exclusion.
    far: Vec<[f32; 2]>,
}

/// What the CPU did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct GrassStats {
    /// A new anchor was applied this frame.
    pub rebuilt: bool,
    /// Render-thread CPU spent on grass's windows this frame (uploads; builds run on
    /// worker threads except the first).
    pub rebuild_ms: f64,
    pub rebuilds: u64,
}

pub struct Grass {
    shared: Rc<RefCell<Shared>>,
    module: wgpu::ShaderModule,
}

fn tex(gpu: &GpuContext, label: &str, n: u32, rows: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: n, height: rows, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

impl Grass {
    /// Adds `grass.place`, `grass.canopy` and `grass.draw` to `graph`. Register after the
    /// pass that writes [`SURFACE`] and `vis.depth` (the app's terrain bridge) and before
    /// anything that reads them. `field`: ecology's community field (None: the steppe
    /// profile everywhere). `width` x `height`: the frame size, for [`GRASS_SURFACE`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, terrain: Arc<Terrain>, field: Option<CommunityField>, opts: GrassOpts) -> Self {
        use wgpu::util::DeviceExt;
        let d = &gpu.device;
        graph.import_texture(
            GRASS_SURFACE,
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(GRASS_SURFACE.name()),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: GRASS_SURFACE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        let module = gpu.shader_module("stw-grass", SPIRV);
        let frame_buf = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grass.frame"),
            size: std::mem::size_of::<FrameGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let species = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("grass.species"),
            contents: bytemuck::cast_slice(&species::species_gpu(0.0)),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let profiles = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grass.profiles"),
            size: (NUM_PROFILES * std::mem::size_of::<species::ProfileGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        graph.import_buffer(
            CLUMPS,
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grass.clumps"),
                size: BUCKETS * CAPACITY * CLUMP_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
        );
        graph.import_buffer(
            EMERGENT,
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grass.emergent"),
                size: (EMERGENT_N * EMERGENT_N * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
        );
        graph.import_buffer(
            ARGS,
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grass.args"),
                size: BUCKETS * (16 + 20), // counters, then DrawIndexedIndirectArgs (clamp_cs)
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        );
        let comm_profile = Arc::new(stw_ecology::communities().iter().map(|c| species::community_profile(&c.name)).collect());
        let shared = Rc::new(RefCell::new(Shared {
            terrain,
            field: Arc::new(field),
            opts,
            frame_buf,
            order: order::ClumpOrder::new(gpu, std::env::var("STW_GRASS_ORDER").ok().and_then(|v| v.parse().ok()).unwrap_or(1)),
            heights: tex(gpu, "grass.heights", GRID, GRID, wgpu::TextureFormat::R32Float),
            eco_near: tex(gpu, "grass.eco_near", ECO, 2 * ECO, wgpu::TextureFormat::Rgba8Unorm),
            eco_far: tex(gpu, "grass.eco_far", ECO, 2 * ECO, wgpu::TextureFormat::Rgba8Unorm),
            far: tex(gpu, "grass.far_ground", FAR, FAR, wgpu::TextureFormat::Rg32Float),
            wet: tex(gpu, "grass.wet", GRID, GRID, wgpu::TextureFormat::Rg8Unorm),
            rivers: None,
            lakes: None,
            alpine: None,
            norm: tex(gpu, "grass.norm", NORM, NORM, wgpu::TextureFormat::Rgba8Snorm),
            norm_at: None,
            debug_mode: 0.0,
            forest_floor: std::env::var("STW_FOREST_FLOOR").as_deref() == Ok("1"),
            legacy_aa: std::env::var("STW_GRASS_AA").is_ok_and(|v| v == "0"),
            ppr_scale: std::env::var("STW_GRASS_PPR_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0),
            sampler: d.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("grass.linear"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            species,
            cured: 0.0,
            cell_area: 0.0,
            profiles,
            anchor: None,
            comm_profile,
            stats: GrassStats::default(),
            pending_anchor: None,
            trail: Default::default(),
            emergent: None,
            pending_norm: None,
            frame: 0,
            worker: Worker::new(),
            deterministic: true,
        }));
        if let Some(v) = std::env::var_os("STW_GRASS_DEBUG") {
            shared.borrow_mut().opts.debug_profiles = true;
            shared.borrow_mut().debug_mode = v.to_str().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        }
        let g = Self { shared, module };
        graph.add_pass(Box::new(PlacePass::new(gpu, &g)));
        graph.add_pass(Box::new(CanopyPass::new(gpu, &g)));
        graph.add_pass(Box::new(DrawPass::new(gpu, &g)));
        for p in [PASS_PLACE, PASS_CANOPY, PASS_DRAW] {
            graph.set_timing_group(p, TIMING_GROUP);
        }
        g
    }

    /// On (default): background window builds are applied a fixed number of frames after
    /// they start (headless, bench: reproducible). Off: as soon as they are ready (windowed:
    /// the render thread never waits).
    pub fn set_deterministic(&self, on: bool) {
        self.shared.borrow_mut().deterministic = on;
    }

    /// Share the active lake map for root exclusion on subsequent anchor builds.
    pub fn set_lakes(&self, lakes: Arc<Region>) {
        self.shared.borrow_mut().lakes = Some(lakes);
    }

    /// Alpine ground: no roots on slab, talus or snow, sedge and forb turf between.
    pub fn set_alpine(&self, alpine: AlpineFn) {
        self.shared.borrow_mut().alpine = Some(alpine);
    }

    /// Rivers (grass-0003, ADR 0033 point 2, behind the app's `--rivers`): clumps whose root
    /// is in a wetted channel are not placed. Takes effect at the next anchor build.
    pub fn set_rivers(&self, rivers: Option<Arc<Rivers>>) {
        self.shared.borrow_mut().rivers = rivers;
    }

    pub fn stats(&self) -> GrassStats {
        self.shared.borrow().stats
    }

    /// Updates the anchor (and the height grid and ecology windows when it moved) and the
    /// frame uniform.
    /// Where `grass.emergent` lies this frame (after [`Self::set_frame`]); None before the
    /// first anchor.
    pub fn emergent_frame(&self) -> Option<EmergentFrame> {
        self.shared.borrow().emergent
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &GrassFrame) {
        let mut s = self.shared.borrow_mut();
        s.stats.rebuilt = false;
        s.stats.rebuild_ms = 0.0;
        s.frame += 1;
        let t0 = std::time::Instant::now();
        let cam = f.cam;
        let trail = s.trail.update(cam.pos, f.foot, f.time_s);
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.pos);
        let n = stw_planet_shape::normal_from_geodetic(lat, lon);
        let (k, _) = normal_to_key(n, 32);
        let snap = |x: u32| (x as u64 / ANCHOR_SNAP) * ANCHOR_SNAP + ANCHOR_SNAP / 2;
        let want = (k.face, snap(k.i), snap(k.j));
        // terrain-normal window around the camera (snapped)
        let nci = (k.i as i64 >> NORM_SHIFT).div_euclid(NORM_SNAP) * NORM_SNAP - (NORM / 2) as i64;
        let ncj = (k.j as i64 >> NORM_SHIFT).div_euclid(NORM_SNAP) * NORM_SNAP - (NORM / 2) as i64;
        let want_norm = (k.face, nci, ncj);
        if s.anchor.is_none() {
            // first frame: synchronous
            let mut d = build_anchor(&s.terrain, &s.field, &s.comm_profile, &s.rivers, s.lakes.as_deref(), want);
            if let Some(f) = &s.alpine {
                alpine_cover(&s.terrain, f, &mut d);
            }
            s.apply_anchor(gpu, d);
            let px = build_norm(&s.terrain, want_norm);
            s.apply_norm(gpu, want_norm, &px);
        }
        // finished background builds
        let det = s.deterministic;
        let frame = s.frame;
        if let Some(d) = s.pending_anchor.as_ref().and_then(|(_, started, rx)| ready(det, frame, *started, rx)) {
            s.pending_anchor = None;
            s.apply_anchor(gpu, d);
        }
        if let Some((key, px)) = s.pending_norm.as_ref().and_then(|(key, started, rx)| ready(det, frame, *started, rx).map(|px| (*key, px))) {
            s.pending_norm = None;
            s.apply_norm(gpu, key, &px);
        }
        // start builds for where the camera is now (the current windows stay in use meanwhile)
        let cur = s.anchor.as_ref().map(|a| (a.face, a.i0, a.j0));
        if cur != Some(want) && s.pending_anchor.is_none() {
            let (tx, rx) = mpsc::channel();
            let (lakes, alpine) = (s.lakes.clone(), s.alpine.clone());
            let (t, fd, cp, rv) = (s.terrain.clone(), s.field.clone(), s.comm_profile.clone(), s.rivers.clone());
            s.worker.send(Box::new(move || {
                let mut d = build_anchor(&t, &fd, &cp, &rv, lakes.as_deref(), want);
                if let Some(f) = &alpine {
                    alpine_cover(&t, f, &mut d);
                }
                let _ = tx.send(d);
            }));
            s.pending_anchor = Some((want, frame, rx));
        }
        if s.norm_at != Some(want_norm) && s.pending_norm.is_none() {
            let (tx, rx) = mpsc::channel();
            let t = s.terrain.clone();
            s.worker.send(Box::new(move || {
                let _ = tx.send(build_norm(&t, want_norm));
            }));
            s.pending_norm = Some((want_norm, frame, rx));
        }
        if s.cured != f.cured {
            s.cured = f.cured;
            gpu.queue.write_buffer(&s.species, 0, bytemuck::cast_slice(&species::species_gpu(s.cured)));
            gpu.queue.write_buffer(&s.profiles, 0, bytemuck::cast_slice(&species::profiles_gpu(s.cell_area, s.cured)));
        }
        let (nci, ncj) = s.norm_at.map_or((nci, ncj), |n| (n.1, n.2));
        s.stats.rebuild_ms = t0.elapsed().as_secs_f64() * 1e3;
        if s.stats.rebuild_ms > 5.0 && s.frame > 1 {
            eprintln!("grass: set_frame windows {:.1} ms at frame {} (anchor applied {})", s.stats.rebuild_ms, s.frame, s.stats.rebuilt);
        }
        let s = &mut *s;
        let a = s.anchor.as_ref().unwrap();
        let origin = a.off.origin();
        let basis: DMat3 = a.off.basis; // columns: east, north, up (ECEF)
        let cam_local = basis.transpose() * (cam.pos - origin);
        let vp = stw_core_coords::view_proj_rte_f64(cam);
        let col = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        // camera cell relative to the anchor cell (level 26: 64 finest units)
        let anchor_cell_i = (a.i0 >> 6) as i64;
        let anchor_cell_j = (a.j0 >> 6) as i64;
        let cam_cell_i = (k.i >> 6) as i64 - anchor_cell_i;
        let cam_cell_j = (k.j >> 6) as i64 - anchor_cell_j;
        let cell_m = {
            let (cx, cy, _) = stw_planet_shape::cell_metrics(stw_planet_shape::CellKey::new(a.face, CLUMP_LEVEL, (a.i0 >> 6) as u32, (a.j0 >> 6) as u32));
            (cx * cy).sqrt()
        };
        let half = ((s.opts.r1 as f64 * 1.1) / cell_m).ceil() as i32 + 2;
        let px_per_rad = cam.viewport.y as f64 / (2.0 * (cam.fov_y * 0.5).tan());
        let ls = LayerSeed::placement(WORLD_SEED, CLUMP_LAYER, PLACEMENT_VERSION);
        let grid0 = -((GRID / 2 * GRID_UNITS) as i32);
        let eco_origin = |shift: u32, x: u64| -> i32 {
            let c = (x >> shift) as i64 - (ECO / 2) as i64;
            ((c << shift) - x as i64) as i32
        };
        let fg = FrameGpu {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            anchor: a.off.gpu(),
            anchor_rel: {
                let r = origin - cam.pos;
                [r.x as f32, r.y as f32, r.z as f32, px_per_rad as f32 * s.ppr_scale]
            },
            basis_e: col(basis.x_axis),
            basis_n: col(basis.y_axis),
            basis_u: col(basis.z_axis),
            cam_local: [cam_local.x as f32, cam_local.y as f32, cam_local.z as f32, 0.0],
            window: [cam_cell_i as i32, cam_cell_j as i32, half, 6],
            sun: col(f.sun),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 1.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
            seed: ls.state,
            lod: [s.opts.r0, s.opts.r1, cell_m as f32, (GRID_UNITS as f64 * cell_m / 64.0) as f32],
            grid: [GRID as i32, GRID_UNITS as i32, grid0, grid0],
            eco: [ECO as i32, ECO_NEAR_SHIFT as i32, eco_origin(ECO_NEAR_SHIFT, a.i0), eco_origin(ECO_NEAR_SHIFT, a.j0)],
            eco_far: [ECO as i32, ECO_FAR_SHIFT as i32, eco_origin(ECO_FAR_SHIFT, a.i0), eco_origin(ECO_FAR_SHIFT, a.j0)],
            cell0: [a.face as u32, anchor_cell_i as u32, anchor_cell_j as u32, CLUMP_LAYER as u32],
            wind: [0.6, -0.8, 0.0, 0.0], // fixed growth lean
            debug: [if s.opts.debug_profiles { s.debug_mode.max(1.0) } else { 0.0 }, s.legacy_aa as u32 as f32, s.forest_floor as u32 as f32, stw_planet_shape::ecef_to_geodetic(origin).2 as f32 - 1500.0 * s.cured],
            norm: [NORM as i32, NORM_SHIFT as i32, ((nci << NORM_SHIFT) - a.i0 as i64) as i32, ((ncj << NORM_SHIFT) - a.j0 as i64) as i32],
            l2f: {
                // finest-unit steps in anchor ENU metres; the lattice axes are not east and north
                let st = 1i64 << 16;
                let bt = basis.transpose();
                let di = bt * stw_planet_shape::offset::rel_offset_f64_ecef(&a.off, st, 0, DVec2::ZERO, 0.0) / st as f64;
                let dj = bt * stw_planet_shape::offset::rel_offset_f64_ecef(&a.off, 0, st, DVec2::ZERO, 0.0) / st as f64;
                let m = glam::DMat2::from_cols(DVec2::new(di.x, di.y), DVec2::new(dj.x, dj.y)).inverse();
                [m.x_axis.x as f32, m.y_axis.x as f32, m.x_axis.y as f32, m.y_axis.y as f32]
            },
            snow: [f.snow_depth_m.max(0.0), 0.0, 0.0, 0.0],
            plant_snow: f.plant_snow,
            bed: f.bed,
            trail,
            roots: f.roots,
            woodland: f.woodland,
            shelter: f.shelter,
            wind_field: f.wind_field,
        };
        let r = origin - cam.pos;
        let c3 = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32];
        s.emergent = Some(EmergentFrame { key: (a.face, a.i0, a.j0), anchor_rel: c3(r), basis_e: c3(basis.x_axis), basis_n: c3(basis.y_axis) });
        gpu.queue.write_buffer(&s.frame_buf, 0, bytemuck::bytes_of(&fg));
    }
}

/// A background build's result if it is to be applied this frame (deterministic: blocks at
/// `started + APPLY_AFTER_FRAMES`).
fn ready<T>(det: bool, frame: u64, started: u64, rx: &mpsc::Receiver<T>) -> Option<T> {
    if det {
        (frame >= started + APPLY_AFTER_FRAMES).then(|| rx.recv().ok()).flatten()
    } else {
        rx.try_recv().ok()
    }
}

/// A finest address held on its cube face: windows past the edge repeat the ground at the edge
/// (a negative address wrapped to the far side of the planet).
fn on_face(v: i64) -> u64 {
    v.clamp(0, 1 << 32) as u64
}

/// The height grid and the two ecology windows of an anchor (pure; runs on a worker).
fn build_anchor(t: &Terrain, field: &Option<CommunityField>, cp: &[Option<(usize, u8)>], rivers: &Option<Arc<Rivers>>, lakes: Option<&Region>, (face, i0, j0): (u8, u64, u64)) -> AnchorData {
    // height grid: texel (x, y) at finest offset grid0 + (x, y) * GRID_UNITS
    let h_ref = t.height_at_key(face, i0, j0, DVec2::ZERO, 26).0;
    let grid0 = -((GRID / 2 * GRID_UNITS) as i64);
    let (heights, cliff): (Vec<f32>, Vec<u8>) = (0..GRID * GRID)
        .into_par_iter()
        .map(|n| {
            let (x, y) = ((n % GRID) as i64, (n / GRID) as i64);
            let i = on_face(i0 as i64 + grid0 + x * GRID_UNITS as i64);
            let j = on_face(j0 as i64 + grid0 + y * GRID_UNITS as i64);
            let (height, normal) = t.height_at_key(face, i, j, DVec2::ZERO, 26);
            let up = stw_planet_shape::finest_to_normal(face, i, j);
            // Ramp from vegetated slopes to exposed cliffs. Retain
            // continuous coverage between adjacent root-grid samples.
            let bare = ((0.79 - normal.dot(up)) / 0.22).clamp(0., 1.);
            ((height - h_ref) as f32, (bare * 255.).round() as u8)
        })
        .unzip();
    let aspen: Vec<bool> = stw_ecology::communities().iter().map(|c| stw_ecology::clones::groves_on() && c.name.contains("Aspen Forest")).collect();
    let aspen = |id: u16| aspen.get(id as usize).copied().unwrap_or(false);
    let eco = [ECO_NEAR_SHIFT, ECO_FAR_SHIFT].map(|shift| {
        let level = (32 - shift) as u8;
        let ci = (i0 >> shift) as i64 - (ECO / 2) as i64;
        let cj = (j0 >> shift) as i64 - (ECO / 2) as i64;
        // Stack two RGBA planes so both windows can interpolate a fifth
        // independent profile without stealing precision from valley shares.
        let mut planes = vec![[0u8; 4]; (2 * ECO * ECO) as usize];
        let (low, high) = planes.split_at_mut((ECO * ECO) as usize);
        low.par_iter_mut().zip(high.par_iter_mut()).enumerate()
            .for_each(|(n, (lo, hi))| {
                let n = n as u32;
                let (x, y) = ((n % ECO) as i64, (n / ECO) as i64);
                let Some(f) = field else { lo[0] = 255; return };
                let i = on_face(((ci + x) << shift) + (1 << (shift - 1))).min(u32::MAX as u64) as u32;
                let j = on_face(((cj + y) << shift) + (1 << (shift - 1))).min(u32::MAX as u64) as u32;
                let c = f.community_at(LatticePoint { face, i, j, sub: [0.0; 2] }, level);
                let mut out = [0f32; NUM_PROFILES];
                let mut w0 = c.w0_q8 as f32 / 255.0;
                // Aspens end at a crisp edge (ADR 0113): the floor follows the trees, not the blend.
                if shift == ECO_NEAR_SHIFT && aspen(c.ids[0]) != aspen(c.ids[1]) {
                    let first = aspen(c.ids[0]);
                    let share = if first { c.w0_q8 as u32 } else { 255 - c.w0_q8 as u32 };
                    let q = 1u32 << (shift - 2);
                    let inside = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .iter()
                        .filter(|(a, b)| stw_ecology::clones::aspen_edge(face as u32, i - q + 2 * q * a, j - q + 2 * q * b, share))
                        .count() as f32
                        / 4.0;
                    w0 = if first { inside } else { 1.0 - inside };
                }
                for (id, w) in [(c.ids[0], w0), (c.ids[1], 1.0 - w0)] {
                    if let Some(Some((p, s))) = cp.get(id as usize) {
                        out[*p] += w * *s as f32 / 255.0;
                    }
                }
                let bytes = out.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
                lo.copy_from_slice(&bytes[..4]);
                hi[0] = bytes[4];
            });
        planes
    });
    let mut wet: Vec<_> = build_wet(rivers.as_deref(), &heights, (face, i0, j0), h_ref, grid0)
        .into_iter().zip(cliff).map(|(water, rock)| [water.max(rock), 0]).collect();
    if let Some(region) = lakes {
        // The body raster is padded. Test root height against the same water
        // level as the renderer so dry banks in padded texels stay vegetated.
        wet.par_iter_mut().enumerate().for_each(|(k, mask)| {
            let i = on_face(i0 as i64 + grid0 + (k as u32 % GRID * GRID_UNITS) as i64);
            let j = on_face(j0 as i64 + grid0 + (k as u32 / GRID * GRID_UNITS) as i64);
            let n = stw_planet_shape::finest_to_normal(face, i, j);
            let (lat, lon) = stw_planet_shape::geodetic_from_normal(n);
            let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
            if let Some((x, y)) = region.texel(lat, lon)
                && let Some(body) = region.body(region.body[y * region.cols + x])
            {
                let level = body.surface_h(lat, lon, region.month);
                let bank = h_ref + heights[k] as f64 - level;
                if bank < 0.0 {
                    mask[0] = 255;
                }
                // June pilot: shorter, less cured growth near a mountain water table.
                // Fade with relief above the lake and toward the valley floor.
                let moisture = (1.0 - bank.max(0.0) / 4.0).max(0.0);
                mask[1] = (255.0 * moisture * ((level - 1600.0) / 800.0).clamp(0.0, 1.0)).round() as u8;
            }
        });
    }
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let far = (0..FAR * FAR)
        .into_par_iter()
        .map(|n| {
            let di = ((n % FAR) as i64 - (FAR / 2) as i64) * FAR_UNITS;
            let dj = ((n / FAR) as i64 - (FAR / 2) as i64) * FAR_UNITS;
            let (i, j) = (on_face(i0 as i64 + di), on_face(j0 as i64 + dj));
            let (height, normal) = t.height_at_key(face, i, j, DVec2::ZERO, 24);
            let up = stw_planet_shape::finest_to_normal(face, i, j);
            let cliff = ((0.79 - normal.dot(up)) / 0.22).clamp(0., 1.) as f32;
            let river = rivers.as_ref().is_some_and(|r| {
                let at = off.origin() + stw_planet_shape::offset::rel_offset_f64_ecef(&off, di, dj, DVec2::ZERO, height - h_ref);
                r.distance_to_water_m(at, 4.0) < 1.0 || r.marsh_cover(at) > 0.45 // as build_wet
            });
            let lake = lakes.is_some_and(|region| {
                let (lat, lon) = stw_planet_shape::geodetic_from_normal(up);
                let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
                region
                    .texel(lat, lon)
                    .and_then(|(x, y)| region.body(region.body[y * region.cols + x]))
                    .is_some_and(|body| height < body.surface_h(lat, lon, region.month) + 0.1)
            });
            [(height - h_ref) as f32, if river || lake { 1.0 } else { cliff }]
        })
        .collect();
    AnchorData { face, i0, j0, h_ref, heights, eco, wet, far }
}

/// Puts the alpine ground into an anchor's windows: roots stay off stone and snow, and the
/// zone's turf takes the sedge profile (index 4) in place of the valley communities' shares.
fn alpine_cover(t: &Terrain, alpine: &AlpineFn, d: &mut AnchorData) {
    let (face, i0, j0) = (d.face, d.i0 as i64, d.j0 as i64);
    let (lat0, lon0) = stw_planet_shape::geodetic_from_normal(stw_planet_shape::finest_to_normal(face, d.i0, d.j0));
    let (field, snow) = alpine(lat0.to_degrees(), lon0.to_degrees());
    let at = |i: i64, j: i64, h: f64, nu: f32| {
        let n = stw_planet_shape::finest_to_normal(face, on_face(i), on_face(j));
        let (lat, lon) = stw_planet_shape::geodetic_from_normal(n);
        field.mix(lat.to_degrees(), lon.to_degrees(), stw_planet_shape::geodetic_to_ecef(lat, lon, h).to_array(), nu, snow)
    };
    let mid = at(i0, j0, d.h_ref, 1.0);
    if mid.w > 0.0 {
        let half = (GRID / 2 * GRID_UNITS) as i64;
        let (heights, h_ref) = (&d.heights, d.h_ref);
        d.wet.par_iter_mut().enumerate().for_each(|(k, wet)| {
            let k = k as u32;
            let (i, j) = (i0 - half + (k % GRID * GRID_UNITS) as i64, j0 - half + (k / GRID * GRID_UNITS) as i64);
            let (_, normal) = t.height_at_key(face, on_face(i), on_face(j), DVec2::ZERO, 24);
            let nu = normal.dot(stw_planet_shape::finest_to_normal(face, on_face(i), on_face(j))) as f32;
            wet[0] = wet[0].max((255.0 * at(i, j, h_ref + heights[k as usize] as f64, nu).bare()).round() as u8);
        });
    }
    if field.data.is_some() {
        // the same ground under the far tufts
        let (half, h_ref) = ((FAR / 2) as i64, d.h_ref);
        d.far.par_iter_mut().enumerate().for_each(|(k, far)| {
            let k = k as i64;
            let (i, j) = (i0 + (k % FAR as i64 - half) * FAR_UNITS, j0 + (k / FAR as i64 - half) * FAR_UNITS);
            let (_, normal) = t.height_at_key(face, on_face(i), on_face(j), DVec2::ZERO, 24);
            let nu = normal.dot(stw_planet_shape::finest_to_normal(face, on_face(i), on_face(j))) as f32;
            far[1] = far[1].max(at(i, j, h_ref + far[0] as f64, nu).bare());
        });
    }
    let shift = ECO_NEAR_SHIFT;
    let (low, high) = d.eco[0].split_at_mut((ECO * ECO) as usize);
    low.par_iter_mut().zip(high.par_iter_mut()).enumerate().for_each(|(n, (lo, hi))| {
        let c = |v: i64, k: u32| (((v >> shift) - (ECO / 2) as i64 + k as i64) << shift) + (1 << (shift - 1));
        let m = at(c(i0, n as u32 % ECO), c(j0, n as u32 / ECO), d.h_ref, 1.0);
        if m.w > 0.0 {
            *lo = lo.map(|v| (v as f32 * (1.0 - m.w)).round() as u8);
            hi[0] = (hi[0] as f32 * (1.0 - m.w) + 255.0 * m.w * (0.55 + 0.45 * m.lush)).round() as u8;
        }
    });
}

/// Wetted-channel mask on the height grid: 255 where `distance_to_water_m` < 0 at the
/// texel centre (the ground point), else 0. All zero without rivers or with no channel
/// within reach of the window (one query first).
fn build_wet(rivers: Option<&Rivers>, heights: &[f32], (face, i0, j0): (u8, u64, u64), h_ref: f64, grid0: i64) -> Vec<u8> {
    let n = (GRID * GRID) as usize;
    let Some(r) = rivers else { return vec![0; n] };
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let origin = off.origin();
    let at = |x: i64, y: i64, h: f64| origin + stw_planet_shape::offset::rel_offset_f64_ecef(&off, grid0 + x * GRID_UNITS as i64, grid0 + y * GRID_UNITS as i64, DVec2::ZERO, h);
    // the window is about 141 m across: nothing to do if no water is within its half diagonal
    let half = (GRID / 2) as i64;
    let reach = at(0, 0, 0.0).distance(at(half, half, 0.0));
    if r.distance_to_water_m(at(half, half, 0.0), reach + 1.0) > reach as f32 {
        return vec![0; n];
    }
    (0..n)
        .into_par_iter()
        .map(|k| {
            let (x, y) = ((k as u32 % GRID) as i64, (k as u32 / GRID) as i64);
            let p = at(x, y, heights[k] as f64);
            if r.distance_to_water_m(p, 1.0) < 0.0 || r.marsh_cover(p) > 0.45 { 255 } else { 0 }
        })
        .collect()
}

/// Terrain's own normals (height_at_key at NORM_LEVEL) in the local ENU of the window
/// centre, at texel centres (pure; runs on a worker).
fn build_norm(t: &Terrain, (face, ci, cj): (u8, i64, i64)) -> Vec<[i8; 4]> {
    let half = 1i64 << (NORM_SHIFT - 1);
    let ctr = |x: i64| on_face(((x + (NORM / 2) as i64) << NORM_SHIFT) + half);
    let (_, nc) = t.height_at_key(face, ctr(ci), ctr(cj), DVec2::ZERO, NORM_LEVEL);
    let up = nc.normalize();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    (0..NORM * NORM)
        .into_par_iter()
        .map(|n| {
            let (x, y) = ((n % NORM) as i64, (n / NORM) as i64);
            let i = on_face(((ci + x) << NORM_SHIFT) + half);
            let j = on_face(((cj + y) << NORM_SHIFT) + half);
            let (_, nn) = t.height_at_key(face, i, j, DVec2::ZERO, NORM_LEVEL);
            let q = |v: f64| (v * 127.0).round().clamp(-127.0, 127.0) as i8;
            [q(nn.dot(east)), q(nn.dot(north)), q(nn.dot(up)), 0]
        })
        .collect()
}

impl Shared {
    fn apply_anchor(&mut self, gpu: &GpuContext, d: AnchorData) {
        write_tex(gpu, &self.heights, GRID, 4, bytemuck::cast_slice(&d.heights));
        write_tex(gpu, &self.eco_near, ECO, 4, bytemuck::cast_slice(&d.eco[0]));
        write_tex(gpu, &self.eco_far, ECO, 4, bytemuck::cast_slice(&d.eco[1]));
        write_tex(gpu, &self.wet, GRID, 2, bytemuck::cast_slice(&d.wet));
        write_tex(gpu, &self.far, FAR, 8, bytemuck::cast_slice(&d.far));
        let (face, i0, j0) = (d.face, d.i0, d.j0);
        let off = OffsetAnchor::enu(face, i0, j0, d.h_ref);
        let cell_area = {
            let (cx, cy, ang) = stw_planet_shape::cell_metrics(stw_planet_shape::CellKey::new(face, CLUMP_LEVEL, (i0 >> 6) as u32, (j0 >> 6) as u32));
            cx * cy * ang.sin()
        };
        self.cell_area = cell_area;
        gpu.queue.write_buffer(&self.profiles, 0, bytemuck::cast_slice(&species::profiles_gpu(cell_area, self.cured)));
        self.anchor = Some(Anchor { face, i0, j0, off });
        self.stats.rebuilt = true;
        self.stats.rebuilds += 1;
    }

    fn apply_norm(&mut self, gpu: &GpuContext, key: (u8, i64, i64), px: &[[i8; 4]]) {
        write_tex(gpu, &self.norm, NORM, 4, bytemuck::cast_slice(px));
        self.norm_at = Some(key);
    }
}

fn write_tex(gpu: &GpuContext, t: &wgpu::Texture, n: u32, bpp: u32, data: &[u8]) {
    gpu.queue.write_texture(
        t.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * bpp), rows_per_image: Some(t.height()) },
        t.size(),
    );
}

// ------------------------------------------------------------------ passes

struct PlacePass {
    shared: Rc<RefCell<Shared>>,
    reset: wgpu::ComputePipeline,
    place: wgpu::ComputePipeline,
    place_far: wgpu::ComputePipeline,
    clamp: wgpu::ComputePipeline,
    clear: wgpu::ComputePipeline,
    bind: Option<(u64, [wgpu::BindGroup; 5], [wgpu::BindGroup; 4])>,
}

fn compute(gpu: &GpuContext, m: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: m,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

impl PlacePass {
    fn new(gpu: &GpuContext, g: &Grass) -> Self {
        Self {
            shared: g.shared.clone(),
            reset: compute(gpu, &g.module, "reset_cs"),
            place: compute(gpu, &g.module, "place_cs"),
            place_far: compute(gpu, &g.module, "place_far_cs"),
            clamp: compute(gpu, &g.module, "clamp_cs"),
            clear: compute(gpu, &g.module, "emergent_clear_cs"),
            bind: None,
        }
    }
}

/// Bind group entries by binding number, for whatever an entry point's layout declares.
fn entries<'a>(s: &'a Shared, ctx: &'a PassContext, views: &'a [wgpu::TextureView; 7], wanted: &[u32]) -> Vec<wgpu::BindGroupEntry<'a>> {
    let r = ctx.resources;
    let mut out = Vec::new();
    for &b in wanted {
        let resource = match b {
            0 => s.frame_buf.as_entire_binding(),
            1 => wgpu::BindingResource::TextureView(&views[0]),
            2 => wgpu::BindingResource::TextureView(&views[1]),
            3 => wgpu::BindingResource::TextureView(&views[2]),
            4 => wgpu::BindingResource::Sampler(&s.sampler),
            5 | 9 => r.binding(CLUMPS),
            6 => r.binding(ARGS),
            7 => s.species.as_entire_binding(),
            8 => s.profiles.as_entire_binding(),
            10 => wgpu::BindingResource::TextureView(&views[3]),
            11 => wgpu::BindingResource::TextureView(&views[4]),
            12 => wgpu::BindingResource::TextureView(&views[5]),
            13 | 15 => r.binding(EMERGENT),
            14 => wgpu::BindingResource::TextureView(r.view(stw_terrain::gpu::SNOW_BED)),
            16 => wgpu::BindingResource::TextureView(&views[6]),
            17 => s.order.order.as_entire_binding(),
            _ => unreachable!(),
        };
        out.push(wgpu::BindGroupEntry { binding: b, resource });
    }
    out
}

/// The views by binding. `depth`: whether the pass reads `vis.depth` (placement does not and must
/// not touch it: the frame graph would see an undeclared read).
fn views(s: &Shared, ctx: &PassContext, depth: bool) -> [wgpu::TextureView; 7] {
    let depth = if depth {
        ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
    } else {
        s.heights.create_view(&Default::default())
    };
    [s.heights.create_view(&Default::default()), s.eco_near.create_view(&Default::default()), s.eco_far.create_view(&Default::default()), depth, s.norm.create_view(&Default::default()), s.wet.create_view(&Default::default()), s.far.create_view(&Default::default())]
}

impl Pass for PlacePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_PLACE, kind: PassKind::Compute, reads: &[], writes: &[CLUMPS, ARGS, EMERGENT], max_dispatches: 5 + order::DISPATCHES }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.anchor.is_none() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let v = views(&s, ctx, false);
            let mk = |p: &wgpu::ComputePipeline, wanted: &[u32]| {
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("grass.place"), layout: &p.get_bind_group_layout(0), entries: &entries(&s, ctx, &v, wanted) })
            };
            let b = [mk(&self.reset, &[6]), mk(&self.place, &[0, 1, 2, 5, 6, 7, 8, 12, 13]), mk(&self.clamp, &[6]), mk(&self.clear, &[13]), mk(&self.place_far, &[0, 2, 5, 6, 12, 16])];
            let o = s.order.bind(ctx.gpu, ctx.resources.buffer(CLUMPS), ctx.resources.buffer(ARGS));
            self.bind = Some((ctx.generation, b, o));
        }
        let half = {
            // same as the uniform's window.z
            let cell_m = 0.10f32; // at most the real level-26 edge, so the dispatch covers the window
            ((s.opts.r1 * 1.1) / cell_m).ceil() as u32 + 3
        };
        let n = 2 * half + 1;
        let b = &self.bind.as_ref().unwrap().1;
        let mut e = ctx.compute();
        e.set_pipeline(&self.reset);
        e.set_bind_group(0, &b[0], &[]);
        e.dispatch_workgroups(1, 1, 1);
        e.set_pipeline(&self.clear);
        e.set_bind_group(0, &b[3], &[]);
        e.dispatch_workgroups((EMERGENT_N * EMERGENT_N).div_ceil(256), 1, 1);
        e.set_pipeline(&self.place);
        e.set_bind_group(0, &b[1], &[]);
        e.dispatch_workgroups(n.div_ceil(16), n.div_ceil(16), 1);
        // the shader stops at the real level-24 edge (at least 4 x 0.10 m here)
        let nf = 2 * (FAR_R1_M / 0.40) as u32 + 4;
        e.set_pipeline(&self.place_far);
        e.set_bind_group(0, &b[4], &[]);
        e.dispatch_workgroups(nf.div_ceil(16), nf.div_ceil(16), 1);
        e.set_pipeline(&self.clamp);
        e.set_bind_group(0, &b[2], &[]);
        e.dispatch_workgroups(1, 1, 1);
        s.order.record(&mut e, &self.bind.as_ref().unwrap().2);
    }
}

// The canopy runs first and clears grass.surface; the blades load it.
const CANOPY_TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: GRASS_SURFACE, clear: Some(wgpu::Color::TRANSPARENT) }];
const DRAW_TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: GRASS_SURFACE, clear: None }, ColorTarget { id: MOTION, clear: None }];

struct CanopyPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl CanopyPass {
    fn new(gpu: &GpuContext, g: &Grass) -> Self {
        let m = &g.module;
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_CANOPY),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: m,
                entry_point: Some("canopy_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: stw_terrain::gpu::COLOR_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::COLOR,
                    }),
                    Some(wgpu::ColorTargetState { format: GRASS_SURFACE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { shared: g.shared.clone(), pipeline, bind: None }
    }
}

impl Pass for CanopyPass {
    fn desc(&self) -> PassDesc {
        // vis.depth is only sampled here; it is declared written so this pass and grass.draw
        // (which depth-tests and writes it) share a phase and keep registration order:
        // canopy first, then the blades over it.
        PassDesc {
            name: PASS_CANOPY,
            kind: PassKind::Raster(RasterTargets { color: CANOPY_TARGETS, depth: None }),
            reads: &[VIS_DEPTH, EMERGENT],
            writes: &[VIS_DEPTH],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.anchor.is_none() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let v = views(&s, ctx, true);
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_CANOPY),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries(&s, ctx, &v, &[0, 2, 3, 4, 8, 10, 11, 12, 15]),
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

struct DrawPass {
    shared: Rc<RefCell<Shared>>,
    pipelines: Vec<wgpu::RenderPipeline>,
    indices: wgpu::Buffer,
    bind: Option<(u64, Vec<wgpu::BindGroup>)>,
}

/// (blades, segments) per drawn group and bucket (shader GROUP_BLADES, BUCKET_SEGS).
const GROUP_SHAPE: [(u16, u16); BUCKETS as usize] = [(8, 6), (8, 4), (8, 2), (6, 1)];

/// Two triangles per blade segment over shared vertices: 2 (side) x (segments + 1) per blade,
/// buckets one after the other (ADR 0111). The triangles and their order are those of the
/// unindexed draw this replaces, which ran the vertex shader 6 times per segment.
fn blade_indices() -> Vec<u16> {
    let mut v = Vec::new();
    for (blades, segs) in GROUP_SHAPE {
        for blade in 0..blades {
            for seg in 0..segs {
                let a = blade * 2 * (segs + 1) + 2 * seg;
                v.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
            }
        }
    }
    v
}

impl DrawPass {
    fn new(gpu: &GpuContext, g: &Grass) -> Self {
        let m = &g.module;
        // Past 20 m every element is a plain leaf, stalk or far wisp: a shader without the near
        // plants' branches, over half the cost of the pass.
        let pipelines = [("vs_b0", "blade_fs"), ("vs_b1", "blade_fs"), ("vs_b2", "straw_fs"), ("vs_b3", "straw_fs")]
            .iter()
            .map(|(vs, fs)| {
                gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(PASS_DRAW),
                    layout: None,
                    vertex: wgpu::VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                    primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Greater),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: m,
                        entry_point: Some(fs),
                        compilation_options: Default::default(),
                        // coverage-blended (analytic edge and thin-line coverage); grass.surface
                        // keeps the canopy's coverage in alpha
                        targets: &[
                            Some(wgpu::ColorTargetState { format: stw_terrain::gpu::COLOR_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR }),
                            Some(wgpu::ColorTargetState { format: GRASS_SURFACE_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR }),
                            Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                        ],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        use wgpu::util::DeviceExt;
        let indices = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("grass.indices"),
            contents: bytemuck::cast_slice(&blade_indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self { shared: g.shared.clone(), pipelines, indices, bind: None }
    }
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_DRAW,
            kind: PassKind::Raster(RasterTargets { color: DRAW_TARGETS, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: &[CLUMPS, ARGS, stw_terrain::gpu::SNOW_BED],
            writes: &[],
            max_dispatches: 4,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.anchor.is_none() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let v = views(&s, ctx, true);
            let bgs = self
                .pipelines
                .iter()
                .map(|p| ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_DRAW), layout: &p.get_bind_group_layout(0), entries: &entries(&s, ctx, &v, &[0, 1, 4, 7, 8, 9, 14, 17]) }))
                .collect();
            self.bind = Some((ctx.generation, bgs));
        }
        let args = ctx.resources.buffer(ARGS).clone();
        let mut e = ctx.raster();
        // far buckets first, as the clumps inside each (order.rs)
        e.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        for (b, p) in self.pipelines.iter().enumerate().rev() {
            e.set_pipeline(p);
            e.set_bind_group(0, &self.bind.as_ref().unwrap().1[b], &[]);
            e.draw_indexed_indirect(&args, BUCKETS * 16 + b as u64 * 20);
        }
    }
}

/// Loads the two ecology state levels grass reads (14 and 19, 44 MB) from ecology's field
/// directory, instead of the whole field (2 GB).
pub fn load_field() -> Result<CommunityField, String> {
    let dir = CommunityField::default_dir();
    let mut f = CommunityField { cover_table: stw_ecology::table::cover_table(), ..Default::default() };
    for shift in [ECO_NEAR_SHIFT, ECO_FAR_SHIFT] {
        let l = (32 - shift) as u8;
        let p = dir.join(format!("S{l:02}.pages"));
        f.state.insert(l, stw_ecology::PageSet::read(&p).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The finest address at (lat, lon) degrees, and terrain if its pages are here.
    fn ground(lat: f64, lon: f64) -> Option<(Terrain, (u8, u64, u64))> {
        let t = Terrain::open_default().ok();
        if t.is_none() {
            eprintln!("skipped: no terrain pages");
        }
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        t.map(|t| (t, (k.face, k.i as u64, k.j as u64)))
    }

    /// Marsh belongs to the wetland layer. The near mask kept grass out of it, the far tufts' did
    /// not: dry tussocks stood in the reeds from 22 m on and vanished on approach.
    #[test]
    fn far_tufts_keep_out_of_the_marsh() {
        let Some((t, at)) = ground(40.7036, -111.8910) else { return };
        let Ok(mut r) = Rivers::open(&stw_water_rivers::default_dir()) else {
            eprintln!("skipped: no river product");
            return;
        };
        // reeds everywhere, still water 2 m away
        r.natural.marsh = Some(stw_water_rivers::planform::MarshMap(Arc::new(|_, _| Some((2.0, 1.0)))));
        let d = build_anchor(&t, &None, &[], &Some(Arc::new(r)), None, at);
        assert!(d.wet.iter().all(|w| w[0] == 255), "near mask");
        let open = d.far.iter().filter(|e| e[1] < 0.35).count();
        assert_eq!(open, 0, "far tufts may root in {open} of {} marsh texels", d.far.len());
    }

    /// Bare alpine rock carries no far tufts either.
    #[test]
    fn far_tufts_keep_off_alpine_rock() {
        let Some((t, at)) = ground(40.7, -111.9) else { return };
        let n = 256;
        // slab and zone weight full, everything else zero
        let data = (0..2 * n * n * 4).map(|k| if k % 4 == 0 { 255 } else { 0 }).collect();
        let field = Arc::new(stw_ecology::alpine::Field { anchor: (1628, -4476), data: Some(data), n });
        let mut d = build_anchor(&t, &None, &[], &None, None, at);
        alpine_cover(&t, &(Arc::new(move |_, _| (field.clone(), 1f32)) as AlpineFn), &mut d);
        assert!(d.wet.iter().all(|w| w[0] > 128), "near mask");
        let open = d.far.iter().filter(|e| e[1] < 0.35).count();
        assert_eq!(open, 0, "far tufts may root in {open} of {} rock texels", d.far.len());
    }

    /// The windows reach past the face the camera is on: 10 m from two edges.
    #[test]
    fn windows_build_beside_a_cube_edge() {
        for lon in [-134.9999, -45.0001] {
            let Some((t, at)) = ground(20.0, lon) else { return };
            let d = build_anchor(&t, &None, &[], &None, None, at);
            assert!(d.heights.iter().all(|h| h.abs() < 2000.0), "heights at {lon}");
            assert!(d.far.iter().all(|h| h[0].abs() < 2000.0), "far ground at {lon}");
        }
    }
}
