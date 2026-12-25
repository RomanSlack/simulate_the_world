//! `trees_broadleaf.draw`: one raster pass after the terrain bridge. Loads `vis.depth`
//! (trees occlude terrain and later passes see them: lighting.sun's contact shadows, the
//! atmosphere's aerial perspective) and writes `trees_broadleaf.surface` (Rgba16Float):
//! rgb = shade in terrain's shade units (albedo x (S direct + K sky), the resolve's
//! units), a = 1 + the direct share of that shade, 0 where no tree was drawn. The
//! material resolve multiplies the direct share by `light.sun_vis`.
//!
//! CPU per frame: cull the placed trees against the frustum, pick a LOD from the tree's
//! height in pixels, bucket instances per (archetype, LOD) and upload them (32 bytes per
//! tree). Placement runs once around the first camera (synchronous) and again on a
//! thread when the camera enters another `ANCHOR_LEVEL` cell.

mod canopy;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DVec3, DVec4};
use stw_ecology::CommunityField;
use stw_planet_shape::cube::{finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{geodetic_from_normal, normal_from_geodetic};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};

use crate::cover::{ASPEN_FEWEST, Cover, leaf_share, leaf_step};
use crate::crown::{ASPEN_OPEN, Leaf, VARIANTS, library};
use crate::far_shadow::FarShadow;
use crate::grow::{Archetype, LODS, Vertex};
use crate::place::{CLONE_KEEP_MIN, Tree, clone_keep, clone_rank, place};
use crate::species::{LeafShape, QUAKING_ASPEN, SPECIES};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/broadleaf.spv"));
pub const LEAVES_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/leaves.spv"));
pub const PASS_NAME: &str = "trees_broadleaf.draw";
/// Published output (README "Outputs").
pub const SURFACE: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
pub const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Trees are placed within this radius of the anchor.
pub const RADIUS_M: f64 = 3_000.0;
/// The first placement (blocking, first frame) covers this radius in the live app; the
/// full radius follows on a thread. Deterministic runs place the full radius at once.
pub const FIRST_RADIUS_M: f64 = 800.0;
/// Deterministic mode: a background placement is applied exactly this many frames after
/// it starts (waiting for it then if it is late), so what is drawn at a frame does not
/// depend on thread timing (rule 3).
pub const APPLY_AFTER_FRAMES: u64 = 8;
/// Placement centres snap to the centre of the camera's cube cell at this level (about
/// 600 m), and placement re-runs when the camera enters another cell. The set drawn at a
/// pose then depends only on the pose, not on the path that led there (rule 3: terrain's
/// selection reads `vis.depth`, which trees write).
pub const ANCHOR_LEVEL: u8 = 14;
/// Own trees and their far shadows hand over to the stand between these distances (outer,
/// inner; m).
pub const OWN_FADE_M: [f64; 2] = [2_550.0, 2_350.0];
/// LOD by tree height on screen (pixels): LOD0 above the first, LOD1 above the second,
/// LOD2 above `MIN_PX`, culled below.
pub const LOD_PX: [f64; 2] = [350.0, 70.0];
pub const MIN_PX: f64 = 1.0;
/// Trees in leaf below this height (pixels) draw their stems alone, in few steps
/// ([`far_wood`]): a limb is then under a third of a pixel wide, inside the foliage.
pub const STEM_PX: f64 = 12.0;
/// The same for an aspen, whose thick wood is one straight leader: only its rings are lost.
pub const ASPEN_STEM_PX: f64 = 30.0;
/// Drawn leaves per squared pixel of tree height (shader `leaves_vs`), until every leaf is
/// drawn. A leaf then covers about 1.5 pixels.
const LEAVES_PER_PX2: f32 = 1.0;
/// Aspen trunks leave the picture one by one between these distances (m).
const BOLE_M: [f64; 2] = [550.0, 850.0];
/// Edge of the leaves in the sun map (m), a little over its 25 cm texel.
const CASTER_LEAF_M: f32 = 0.42;
/// Past this distance (m) the leaves in the sun map grow with it, up to `CASTER_GROW` times: their
/// shadows fall on ground seen in ever larger pixels. By distance alone, so a zoom keeps them.
const CASTER_FAR_M: f32 = 90.0;
const CASTER_GROW: f32 = 1.8;

/// Edge of the leaves of a tree `d` metres away in the sun map (twin of `leaf_vertex`).
fn caster_leaf(d: f32) -> f32 {
    CASTER_LEAF_M * if *CUTS & 32 == 0 { 1.0 } else { (d / CASTER_FAR_M).clamp(1.0, CASTER_GROW) }
}
/// Leaf draws halve in length every `LEAF_STEPS` levels; the shader's count is continuous, and
/// the leaves of a draw past a tree's count run through the vertex stage for nothing.
const LEAF_STEPS: usize = 4;
const LEAF_LEVELS: usize = 14 * LEAF_STEPS;
/// `STW_TREE_CUTS`: bits of the cost cuts in use, all by default; 0 for before and after timings.
/// 1 finer leaf levels, 2 near to far, 4 position-only sun map, 8 far shadow by cells, 16 far
/// stems, 32 larger leaves on far casters, 64 trees by cell, 128 fewer leaves on far aspens and those behind others.
pub(crate) static CUTS: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| std::env::var("STW_TREE_CUTS").ok().and_then(|v| v.parse().ok()).unwrap_or(!0));

/// Crowns nearer than this (m) hide each other for the leaf count (cover.rs).
const COVER_M: f32 = 600.0;
/// Days of the year when all clones are in full leaf (season.slang: out by 170, first fall 257).
const FULL_LEAF_DOY: std::ops::RangeInclusive<u32> = 170..=256;

/// Leaves in a draw of this level, of `n`.
fn level_leaves(n: u32, level: usize) -> u32 {
    ((n as f32 * (-(level as f32) / LEAF_STEPS as f32).exp2()).ceil() as u32 + 1).min(n)
}

/// The shortest draw that holds `k` of `n` leaves.
fn leaf_level(n: f32, k: f32) -> usize {
    let l = (((n / k).log2() * LEAF_STEPS as f32).floor().max(0.0) as usize).min(LEAF_LEVELS - 1);
    if *CUTS & 1 == 0 { l / LEAF_STEPS * LEAF_STEPS } else { l }
}
/// 32 bytes each. A tree takes two (wood, leaves), three when it casts a shadow.
const MAX_INSTANCES: usize = 1 << 19;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    enu_e: [f32; 4],
    enu_n: [f32; 4],
    enu_u: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    misc: [f32; 4],
    plant_snow: [f32; 4],
    wind_field: stw_wind::FieldRows,
    leaf: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LeafArchU {
    origin: [f32; 4],
    crown_c: [f32; 4],
    crown_r: [f32; 4],
    range: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LeafSpecU {
    refl: [f32; 4],
    under: [f32; 4],
    trans: [f32; 4],
    bark: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ArchU {
    crown_c: [f32; 4],
    crown_r: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SpecU {
    refl: [f32; 4],
    trans: [f32; 4],
    bark: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Inst {
    pub pos: [f32; 4],
    pub rot: [f32; 2],
    pub seed: u32,
    pub arch: u32,
}

/// Per-frame inputs (from the app's existing per-frame state).
#[derive(Clone, Copy, Debug)]
pub struct TreeFrameInput {
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection (rotation + reversed-Z infinite projection).
    pub view_proj: DMat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights (the resolve's `sun_w`, `sky_w`).
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Deciduous species bare (the world date in [`leaf_off`]'s window; ADR 0039): their leaf
    /// draws are skipped, the extra (evergreen) archetypes keep theirs.
    pub leaf_off: bool,
    /// Intercepted load, east and north wind (m/s), thaw fraction.
    pub plant_snow: [f32; 4],
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
    /// Day of year of the world date, for the leaf season of clonal species (ADR 0113).
    pub doy: f32,
    /// Ground snow depth for indirect illumination, independent of branch load.
    pub snow_depth_m: f32,
}

/// Deciduous leaf-off window, day of year: bare from LEAF_FALL_DOY to LEAF_OUT_DOY. Wasatch
/// front, rounded: cottonwood leaf-out mid to late April and Gambel oak early to mid May,
/// leaf fall October to early November (USDA FEIS species reviews). One window for all
/// species and trees for now (no per-tree spread, no autumn colour).
pub const LEAF_FALL_DOY: u32 = 305;
pub const LEAF_OUT_DOY: u32 = 110;

/// True when deciduous trees are bare on day of year `doy` (1 to 366).
pub fn leaf_off(doy: u32) -> bool {
    !(LEAF_OUT_DOY..LEAF_FALL_DOY).contains(&doy)
}

/// Ground height for placement: ellipsoidal height (m) at (lat, lon) degrees.
pub type GroundFn = Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>;
/// Can a tree root at finest units (face, i, j)?
pub type SoilFn = Arc<dyn Fn(u32, u32, u32) -> bool + Send + Sync>;

/// The ground trees are placed on. Without `soil` they root everywhere.
#[derive(Clone)]
pub struct Site {
    pub height: GroundFn,
    pub soil: Option<SoilFn>,
}

impl crate::place::Ground for Site {
    fn height(&self, lat: f64, lon: f64) -> f64 {
        (self.height)(lat, lon)
    }
    fn soil(&self, face: u32, i: u32, j: u32) -> bool {
        self.soil.as_ref().is_none_or(|s| s(face, i, j))
    }
}

/// Leaf and bark optics of an extra species (the fields of [`crate::species::Species`]
/// the shader reads).
#[derive(Clone, Copy, Debug)]
pub struct SpeciesOptics {
    pub leaf_refl: [f32; 3],
    pub leaf_trans: [f32; 3],
    pub leaf: LeafShape,
    /// Leaf (or spray) length over the card edge.
    pub leaf_len: f32,
    pub bark: [f32; 3],
    pub furrow: f32,
}

/// A tree placed by another layer (ADR 0026).
#[derive(Clone, Copy, Debug)]
pub struct ExtTree {
    /// Base of the stem, ECEF (m).
    pub base: DVec3,
    /// Index into [`ExtraTrees::archetypes`].
    pub archetype: u32,
    pub height_m: f32,
    /// Yaw (radians, from east toward north).
    pub yaw: f32,
    /// Appearance seed (per-tree colour variation).
    pub seed: u32,
    /// Handover hash in [0, 1): drawn only while it is under f(distance), f rising from 0 at
    /// [`ExtraTrees::fade_m`]'s outer distance to 1 at its inner one (the stand draws the
    /// rest, ADR 0026 decision 3). Negative: always drawn.
    pub fade_u: f32,
}

/// An extra tree of the current frame, for the layer that draws its foliage itself.
#[derive(Clone, Copy, Debug)]
pub struct ExtInst {
    /// Stem base relative to the camera (anchor ENU, m).
    pub rel: [f32; 3],
    pub scale: f32,
    /// Cosine and sine of the yaw.
    pub rot: [f32; 2],
    pub seed: u32,
    /// Index into [`ExtraTrees::archetypes`].
    pub arch: u32,
    pub visible: bool,
    /// Inside the sun map.
    pub casts: bool,
}

/// Extra placement: (lat deg, lon deg, radius m) to the trees within that radius.
pub type ExtraPlaceFn = Arc<dyn Fn(f64, f64, f64) -> Vec<ExtTree> + Send + Sync>;

/// Called on the main thread when a placement starts being drawn: (lat deg, lon deg, radius m
/// of the extra placement, its trees). The placing layer learns exactly which trees are drawn
/// from this frame on (ADR 0026: the stand's handover twin).
pub type ExtAppliedFn = Arc<dyn Fn(f64, f64, f64, &[ExtTree]) + Send + Sync>;

/// Archetypes and placements from another layer, drawn by this pass like its own trees
/// (ADR 0026). `Archetype::species` indexes `optics`.
pub struct ExtraTrees {
    pub archetypes: Vec<Archetype>,
    pub optics: Vec<SpeciesOptics>,
    pub place: ExtraPlaceFn,
    /// Extra trees are placed within this radius of the anchor (at most the pass's own).
    pub radius_m: f64,
    /// Handover distances (outer, inner) from the camera (m) for [`ExtTree::fade_u`].
    pub fade_m: [f64; 2],
    /// Told each placement as it is applied.
    pub applied: Option<ExtAppliedFn>,
}

/// A placed tree for drawing: ENU base position, scale, yaw (cos, sin), seed, archetype,
/// handover hash (negative: always drawn).
type PlacedTree = ([f64; 3], f32, [f32; 2], u32, u32, f32);

/// A placed set around an anchor, in the anchor's ENU frame.
struct Placed {
    anchor: DVec3,
    enu: DMat3,
    /// ENU base position, scale, yaw (cos, sin), seed, archetype.
    trees: Vec<PlacedTree>,
    /// The trees by square cells: their range, a middle, the farthest tree centre from it and
    /// the largest radius of a tree at its natural width.
    cells: Vec<(std::ops::Range<usize>, DVec3, f64, f64)>,
}

/// `lat`, `lon`: the anchor (radians, on the ellipsoid). Extra trees' archetypes start at
/// `ext_base` in `lib`.
fn to_placed(lat: f64, lon: f64, trees: &[Tree], ext: &[ExtTree], ext_base: u32, lib: &[Archetype]) -> Placed {
    let anchor = stw_planet_shape::geodetic_to_ecef(lat, lon, 0.0);
    let enu = stw_planet_shape::ellipsoid::enu_basis(stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon));
    let et = enu.transpose();
    let own = trees.iter().map(|t| {
        let p = et * (t.base - anchor);
        let arch = t.species as u32 * VARIANTS + t.look[0] % VARIANTS;
        let scale = t.height_m / lib[arch as usize].height_m;
        let a = stw_procgen_core::rand01(t.look[2]) * std::f32::consts::TAU;
        (p.to_array(), scale, [a.cos(), a.sin()], t.look[3], arch, -1.0)
    });
    let extra = ext.iter().map(|t| {
        let p = et * (t.base - anchor);
        let arch = ext_base.wrapping_add(t.archetype); // a wrapped index is one of our own crowns
        let scale = t.height_m / lib[arch as usize].height_m;
        (p.to_array(), scale, [t.yaw.cos(), t.yaw.sin()], t.seed, arch, t.fade_u)
    });
    let mut trees: Vec<PlacedTree> = own.chain(extra).collect();
    let cells = tree_cells(&mut trees, lib);
    Placed { anchor, enu, trees, cells }
}

/// Sorts the trees by cells of `CELL_M` and bounds each cell, so that a frame can pass over the
/// cells it neither sees nor needs in the sun map.
fn tree_cells(trees: &mut [PlacedTree], lib: &[Archetype]) -> Vec<(std::ops::Range<usize>, DVec3, f64, f64)> {
    const CELL_M: f64 = 64.0;
    let of = |t: &PlacedTree| ((t.0[1] / CELL_M).floor() as i32, (t.0[0] / CELL_M).floor() as i32);
    trees.sort_by_cached_key(of);
    let mut out = Vec::new();
    let mut at = 0;
    for list in trees.chunk_by(|a, b| of(a) == of(b)) {
        // The spheres `set_frame` culls by.
        let ball = |t: &PlacedTree| {
            let a = &lib[t.4 as usize];
            (DVec3::from_array(t.0) + DVec3::Z * 0.5 * a.height_m as f64 * t.1 as f64, a.bound_r as f64 * t.1 as f64)
        };
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for t in list {
            low = low.min(ball(t).0);
            high = high.max(ball(t).0);
        }
        let mid = 0.5 * (low + high);
        let (spread, r) = list.iter().map(ball).fold((0.0f64, 0.0f64), |m, (c, r)| (m.0.max(c.distance(mid)), m.1.max(r)));
        out.push((at..at + list.len(), mid, spread, r));
        at += list.len();
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
struct Range {
    first: u32,
    count: u32,
    base_vertex: i32,
}

/// A tree in leaf that the camera or the sun map sees.
struct Seen {
    inst: Inst,
    /// Distance of its middle from the eye (m), and its height in pixels.
    away: f32,
    px: f32,
    visible: bool,
    casts: bool,
}

/// Pipeline of a draw, in draw order: opaque wood and leaves before alpha-tested cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Bark,
    Leaves,
    /// Every leaf of a near tree, with cut outlines (alpha test).
    NearLeaves,
    Cards,
}

struct Draw {
    kind: Kind,
    range: Range,
    caster: Range,
    instances: std::ops::Range<u32>,
    /// Distance of the nearest instance, in half octaves.
    band: i32,
}

struct State {
    cover: Cover,
    /// Species left to another layer.
    left: Option<u8>,
    roots: [[f32; 4]; 16],
    collars: Vec<Vec<[f32; 3]>>, // local x, y and radius per stem at soil height
    canopy: Vec<canopy::Patch>,
    /// First leaf and leaf count of this layer's own archetypes.
    leaves: Vec<(u32, u32)>,
    lib: Vec<Archetype>,
    /// Index ranges per (archetype, lod): bark, leaves.
    ranges: Vec<[[Range; 2]; LODS]>,
    /// Wood of the smallest trees ([`far_wood`]), per own archetype.
    stems: Vec<Range>,
    placed: Option<Placed>,
    /// The placed set changed since the far shadow last took it.
    replaced: bool,
    far: Option<FarShadow>,
    /// Largest instance count logged, and whether an overflow was reported.
    peak: usize,
    warned: bool,
    pending: Option<mpsc::Receiver<PlacementResult>>,
    /// Extra placement (ADR 0026), its radius, and the first extra archetype in `lib`.
    extra_place: Option<(ExtraPlaceFn, f64)>,
    /// Lake levels for the willow belts ([`crate::shore`]).
    lakes: Option<crate::shore::LakeLevelFn>,
    extra_applied: Option<ExtAppliedFn>,
    fade_m: [f64; 2],
    ext_base: u32,
    /// Frame the pending placement started at, its anchor cell and whether it is the full
    /// radius.
    pending_frame: u64,
    pending_cell: Option<(u8, u32, u32)>,
    pending_full: bool,
    /// Anchor cell of the placed set.
    placed_cell: Option<(u8, u32, u32)>,
    /// Frames seen by `set_frame`.
    frame: u64,
    /// Apply background placements at a fixed frame (default; headless and bench). The
    /// windowed app turns it off and applies them whenever they are ready.
    deterministic: bool,
    field: Arc<CommunityField>,
    ground: Site,
    draws: Vec<Draw>,
    /// The extra trees of this frame.
    extra: Vec<ExtInst>,
    pub drawn: [usize; LODS],
    pub placed_count: usize,
    /// The placed set covers `RADIUS_M` (not only `FIRST_RADIUS_M`).
    full: bool,
}

pub const SUN_DEPTH: ResourceId = ResourceId::Shared("trees_broadleaf.sun_depth");
const SHADOW_N: u32 = 2048;

/// Use the same switch for shadow production and the app's depth binding.
pub fn tree_shadows() -> bool {
    std::env::var("STW_TREE_SUN").as_deref() != Ok("0")
}

struct Shadow {
    frame: wgpu::Buffer,
    leaves: wgpu::RenderPipeline,
    bark: wgpu::RenderPipeline,
    leaf: wgpu::RenderPipeline,
}

// Orthographic reversed Z. Snap the light-space origin to whole texels.
fn sun_matrix(camera: DVec3, sun: DVec3) -> DMat4 {
    let right = sun.cross(if sun.z.abs() < 0.95 { DVec3::Z } else { DVec3::Y }).normalize();
    // Snap to texels from a point near the camera. From the Earth's centre one second of the
    // sun's turn is 460 m, which would shift every shadow edge at random each frame.
    let near = camera - (camera / 64.0).round() * 64.0;
    let axis = |v: DVec3| {
        let q = near.dot(v) * 4.0;
        (v / 256.0).extend((q - q.round()) * 2.0 / SHADOW_N as f64)
    };
    DMat4::from_cols(axis(right), axis(sun.cross(right)), (sun / 1024.0).extend(0.5), DVec4::W).transpose()
}

struct Shared {
    shadow: Option<Shadow>,
    bark_pipe: wgpu::RenderPipeline,
    leaf_pipe: wgpu::RenderPipeline,
    leaves_pipe: wgpu::RenderPipeline,
    near_pipe: wgpu::RenderPipeline,
    leaves: wgpu::Buffer,
    leaf_archs: wgpu::Buffer,
    leaf_specs: wgpu::Buffer,
    /// Two triangles per leaf over four pulled vertices.
    leaf_idx: wgpu::Buffer,
    frame: wgpu::Buffer,
    archs: wgpu::Buffer,
    specs: wgpu::Buffer,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    inst: wgpu::Buffer,
    state: RefCell<State>,
}

pub struct TreesBroadleaf {
    shared: Rc<Shared>,
}

/// Anchor (radians), own trees, extra trees.
type PlacementResult = (f64, f64, Vec<Tree>, Vec<ExtTree>);

/// What the last frame drew (for the HUD and the stats file).
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeStats {
    pub placed: usize,
    pub drawn: [usize; LODS],
}

/// Twin of `dead_stem` in shaders/aspen.slang: these stems get no leaves.
fn dead_stem(seed: u32, scale: f32) -> bool {
    let hash = |x: u32, y: u32| {
        let mut h = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ 0xdead;
        h ^= h >> 16;
        h = h.wrapping_mul(0x7feb_352d);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846c_a68b);
        h ^ h >> 16
    };
    scale > 0.5 && hash(seed, 2) % 607 < hash(seed & 0xffff, 1) & 0xff
}

fn pipeline(gpu: &GpuContext, module: &wgpu::ShaderModule, fs: &str, cull: Option<wgpu::Face>, shadow: bool) -> wgpu::RenderPipeline {
    let pulled = fs.starts_with("leaves");
    // Leaves and wood are opaque: their sun map needs the position alone and no fragment stage.
    let solid = shadow && fs != "leaf_fs";
    let short = solid && *CUTS & 4 != 0;
    let vattrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32];
    let iattrs = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x2, 6 => Uint32, 7 => Uint32];
    let mesh = Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vattrs });
    let inst = Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &iattrs });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(PASS_NAME),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(match (pulled, short) {
                (true, true) => "leaves_sun_vs",
                (true, false) => "leaves_vs",
                (false, true) => "tree_sun_vs",
                (false, false) => "tree_vs",
            }),
            compilation_options: Default::default(),
            buffers: &[if pulled { None } else { mesh }, inst],
        },
        primitive: wgpu::PrimitiveState { cull_mode: cull, front_face: wgpu::FrontFace::Ccw, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: (!(short || pulled && shadow)).then_some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: if shadow { &[] } else { &[
                Some(wgpu::ColorTargetState { format: SURFACE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
            ] },
        }),
        multiview_mask: None,
        cache: None,
    })
}

// Tubes start with a closed ring at axial coordinate zero. Carry the
// same seam, grain direction and taper into an irregular root flare.
fn flare_roots(verts: &mut Vec<Vertex>, idx: &mut Vec<u32>, base: usize) -> Vec<[f32; 3]> {
    let mut collars = Vec::new();
    let end = verts.len();
    let mut start = base;
    while start < end {
        let first = verts[start];
        let r = first.meta as f32 * 0.001;
        if first.uv != [0.0, 0.0] || first.pos[2] > r {
            start += 1;
            continue;
        }
        let n = verts[start..end].iter().take_while(|v| v.uv[1] == 0.0).count();
        // Both generators already widen the first ring. Follow their
        // existing taper and lean instead of lifting a second wide rim.
        let length = verts[start + n].uv[1];
        let lift = (1.7 * r).min(0.75 * length);
        let along = |mut v: Vertex, next: Vertex, z: f32| {
            for k in 0..3 {
                v.pos[k] += (next.pos[k] - v.pos[k]) * (z.max(0.0) / length);
            }
            v.pos[2] += z.min(0.0);
            v.uv[1] = z;
            v
        };
        // A clump can have several off-centre stems starting below
        // the soil. Locate each centre where it crosses local z = 0.
        let center = |v: Vertex| {
            DVec3::from(v.pos.map(f64::from)) - DVec3::from(v.nrm.map(f64::from)) * (v.meta as f64 * 0.001)
        };
        let a = center(first);
        let b = center(verts[start + n]);
        let t = (-a.z / (b.z - a.z).max(1e-6)).clamp(0.0, 1.0);
        let c = a.lerp(b, t);
        let next_r = verts[start + n].meta as f32 * 0.001;
        collars.push([c.x as f32, c.y as f32, r + (next_r - r) * t as f32]);
        let mut prev = (start - base) as u32;
        for (z, flare) in [(0.45 * lift, 0.23), (0.0, 1.0), (-1.6 * r - 0.16, 1.45)] {
            let offset = (verts.len() - base) as u32;
            for j in 0..n {
                let mut v = along(verts[start + j], verts[start + n + j], z);
                let angle = std::f32::consts::TAU * v.uv[0];
                let rib = 0.5 + 0.5 * (4.0 * angle + (3.0 * angle).sin()).cos();
                let extra = flare * r * (0.02 + 0.27 * rib * rib);
                v.pos[0] += v.nrm[0] * extra;
                v.pos[1] += v.nrm[1] * extra;
                v.nrm[2] += extra / (r + lift);
                verts.push(v);
                if j > 0 {
                    let a = offset + j as u32 - 1;
                    let c = prev + j as u32 - 1;
                    idx.extend_from_slice(&[a, a + 1, c + 1, a, c + 1, c]);
                }
            }
            prev = offset;
        }
        for j in start..start + n {
            verts[j] = along(verts[j], verts[j + n], lift);
        }
        start += n;
    }
    collars
}

/// The heaviest stems of a wood mesh ([`crate::grow::tube`] rings), each in at most `STEPS`
/// steps of its own rings.
fn far_wood(m: &crate::grow::Mesh) -> crate::grow::Mesh {
    const STEPS: usize = 4;
    let mut out = crate::grow::Mesh::default();
    let heavy = m.vertices.iter().map(|v| v.meta).max().unwrap_or(0) / 2;
    let mut at = 0;
    while at < m.vertices.len() {
        let ring = m.vertices[at..].iter().take_while(|v| v.uv[1] == 0.0).count();
        let len = ring + m.vertices[at + ring..].iter().take_while(|v| v.uv != [0.0, 0.0]).count();
        let last = len / ring - 1;
        if m.vertices[at].meta >= heavy {
            let steps = last.min(STEPS);
            for k in 0..=steps {
                let from = at + k * last / steps * ring;
                let base = out.vertices.len() as u32;
                out.vertices.extend_from_slice(&m.vertices[from..from + ring]);
                if k > 0 {
                    for s in 0..ring as u32 - 1 {
                        let (c, a) = (base + s, base - ring as u32 + s);
                        out.indices.extend_from_slice(&[a, a + 1, c + 1, a, c + 1, c]);
                    }
                }
            }
        }
        at += len;
    }
    out
}

impl TreesBroadleaf {
    /// Grows the archetype library, uploads it, imports `trees_broadleaf.surface` and adds
    /// the pass. `field`: ecology's community field covering the view; `ground`: terrain
    /// height for tree bases; `extra`: another layer's archetypes and placement (ADR 0026).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: Arc<CommunityField>, ground: Site, extra: Option<ExtraTrees>) -> Self {
        use wgpu::util::DeviceExt;
        let dev = &gpu.device;
        let module = gpu.shader_module("trees_broadleaf", SPIRV);
        let bark_pipe = pipeline(gpu, &module, "bark_fs", Some(wgpu::Face::Back), false);
        let leaf_pipe = pipeline(gpu, &module, "leaf_fs", None, false);
        let grown = std::time::Instant::now();
        let mut lib = Vec::new();
        let mut leaves: Vec<Leaf> = Vec::new();
        let mut leaf_ranges = Vec::new();
        let mut leaf_archs = Vec::new();
        for c in library() {
            let a = &c.arch;
            let range = (leaves.len() as u32, c.leaves.len() as u32);
            leaf_archs.push(LeafArchU {
                origin: c.origin.extend(c.extent).to_array(),
                crown_c: a.crown_c.extend(a.height_m).to_array(),
                crown_r: a.crown_r.extend(a.species as f32).to_array(),
                range: [range.0, range.1, c.shoot_m.to_bits(), a.k_ext.to_bits()],
            });
            leaf_ranges.push(range);
            leaves.extend_from_slice(&c.leaves);
            lib.push(c.arch);
        }
        eprintln!("trees-broadleaf: {} crowns, {} leaves ({:.1} MB) grown in {:.0} ms", lib.len(), leaves.len(), (leaves.len() * std::mem::size_of::<Leaf>()) as f64 / 1e6, grown.elapsed().as_secs_f64() * 1e3);
        let ext_base = lib.len() as u32;
        let mut ext_optics = Vec::new();
        let mut extra_place = None;
        let mut fade_m = [0.0; 2];
        let mut extra_applied = None;
        let measured = std::env::var_os("STW_CANOPY_TILES");
        if let Some(x) = extra {
            extra_applied = x.applied;
            for mut a in x.archetypes {
                if x.optics[a.species as usize].leaf == LeafShape::Needles {
                    canopy::fork_sprays(&mut a.leaves[0]);
                }
                a.species += SPECIES.len() as u8;
                lib.push(a);
            }
            ext_optics = x.optics;
            extra_place = Some((x.place, x.radius_m));
            fade_m = x.fade_m;
        }
        let mut verts: Vec<Vertex> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let mut ranges = Vec::new();
        let mut stems = Vec::new();
        let mut collars = Vec::new();
        for (arch, a) in lib.iter().enumerate() {
            let mut r = [[Range::default(); 2]; LODS];
            let (verts_before, idx_before) = (verts.len(), idx.len());
            for (l, rl) in r.iter_mut().enumerate() {
                for (k, m) in [&a.bark[l], &a.leaves[l]].into_iter().enumerate() {
                    rl[k] = Range { first: idx.len() as u32, count: m.indices.len() as u32, base_vertex: verts.len() as i32 };
                    verts.extend_from_slice(&m.vertices);
                    idx.extend_from_slice(&m.indices);
                    if k == 0 {
                        let stems = flare_roots(&mut verts, &mut idx, rl[k].base_vertex as usize);
                        if l == 0 { collars.push(stems); }
                        rl[k].count = idx.len() as u32 - rl[k].first;
                    }
                }
            }
            // The extra trees' own layer draws them: only their root collars are used here.
            if arch as u32 >= ext_base {
                verts.truncate(verts_before);
                idx.truncate(idx_before);
                r = Default::default();
            } else {
                let m = far_wood(&a.bark[LODS - 1]);
                stems.push(Range { first: idx.len() as u32, count: m.indices.len() as u32, base_vertex: verts.len() as i32 });
                verts.extend_from_slice(&m.vertices);
                idx.extend_from_slice(&m.indices);
            }
            ranges.push(r);
        }
        let mut canopy = Vec::new();
        if let Some(dir) = measured.filter(|_| extra_place.is_some()) {
            let variants = lib.len() as u32 - ext_base;
            assert!(variants > 0, "measured canopy requires --trees --forest");
            let (patches, mut stems) = canopy::load(dir.as_ref(), &mut verts, &mut idx, variants);
            canopy = patches;
            // Survey and runtime terrain can differ substantially on slopes.
            // Use the same ellipsoidal surface as the procedural placement.
            let start = std::time::Instant::now();
            let mut max_delta = 0.0f64;
            for stem in &mut stems {
                let (lat, lon, old) = stw_planet_shape::ecef_to_geodetic(stem.base);
                let h = (ground.height)(lat.to_degrees(), lon.to_degrees());
                max_delta = max_delta.max((h - old).abs());
                stem.base = stw_planet_shape::geodetic_to_ecef(lat, lon, h);
            }
            eprintln!("canopy: grounded {} stems in {:?}, maximum shift {max_delta:.2} m", stems.len(), start.elapsed());
            // Enough overlap for anchor changes. Draw full tree archetypes
            // only within the near transition, never across the whole flight.
            extra_place = Some((Arc::new(move |lat: f64, lon: f64, radius: f64| {
                let origin = stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
                let up = origin.normalize();
                stems.iter().copied().filter(|t| {
                    let v = t.base - origin;
                    (v - up * v.dot(up)).length_squared() < radius * radius
                }).collect()
            }), 900.0));
            fade_m = [410.0, 220.0];
        }
        let archs: Vec<ArchU> = lib
            .iter()
            .map(|a| ArchU { crown_c: [a.crown_c.x, a.crown_c.y, a.crown_c.z, a.k_ext], crown_r: [a.crown_r.x, a.crown_r.y, a.crown_r.z, a.species as f32] })
            .collect();
        let specs: Vec<SpecU> = SPECIES
            .iter()
            .map(|s| SpeciesOptics { leaf_refl: s.leaf_refl, leaf_trans: s.leaf_trans, leaf: s.leaf, leaf_len: s.leaf_len, bark: s.bark, furrow: s.furrow })
            .chain(ext_optics)
            .map(|s| SpecU {
                refl: [s.leaf_refl[0], s.leaf_refl[1], s.leaf_refl[2], s.leaf as u32 as f32],
                trans: [s.leaf_trans[0], s.leaf_trans[1], s.leaf_trans[2], s.leaf_len],
                bark: [s.bark[0], s.bark[1], s.bark[2], s.furrow],
            })
            .collect();
        let leaf_specs: Vec<LeafSpecU> = SPECIES
            .iter()
            .map(|s| {
                let v = |c: [f32; 3], w| [c[0], c[1], c[2], w];
                LeafSpecU { refl: v(s.leaf_refl, s.blade_m), under: v(s.leaf_under, s.blade_w), trans: v(s.leaf_trans, s.blade_at), bark: v(s.bark, s.leaf.petiole()) }
            })
            .collect();
        let quads = leaf_ranges.iter().map(|r| r.1).max().unwrap_or(0);
        let leaf_idx: Vec<u32> = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| 4 * q + k)).collect();
        let buf = |label: &str, data: &[u8], usage| dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: data, usage });
        let vbuf = buf("trees_broadleaf.vertices", bytemuck::cast_slice(&verts), wgpu::BufferUsages::VERTEX);
        let ibuf = buf("trees_broadleaf.indices", bytemuck::cast_slice(&idx), wgpu::BufferUsages::INDEX);
        let archs = buf("trees_broadleaf.archetypes", bytemuck::cast_slice(&archs), wgpu::BufferUsages::STORAGE);
        let specs = buf("trees_broadleaf.species", bytemuck::cast_slice(&specs), wgpu::BufferUsages::STORAGE);
        let leaves = buf("trees_broadleaf.leaves", bytemuck::cast_slice(&leaves), wgpu::BufferUsages::STORAGE);
        let leaf_archs = buf("trees_broadleaf.leaf_archetypes", bytemuck::cast_slice(&leaf_archs), wgpu::BufferUsages::STORAGE);
        let leaf_specs = buf("trees_broadleaf.leaf_species", bytemuck::cast_slice(&leaf_specs), wgpu::BufferUsages::STORAGE);
        let leaf_idx = buf("trees_broadleaf.leaf_indices", bytemuck::cast_slice(&leaf_idx), wgpu::BufferUsages::INDEX);
        let leaves_module = gpu.shader_module("trees_broadleaf.leaves", LEAVES_SPIRV);
        let leaves_pipe = pipeline(gpu, &leaves_module, "leaves_fs", None, false);
        let near_pipe = pipeline(gpu, &leaves_module, "leaves_near_fs", None, false);
        let frame = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trees_broadleaf.frame"),
            size: std::mem::size_of::<FrameU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inst = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trees_broadleaf.instances"),
            size: (MAX_INSTANCES * std::mem::size_of::<Inst>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let out = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(SURFACE.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SURFACE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(SURFACE, out);
        eprintln!(
            "trees-broadleaf: {} archetypes, {} vertices, {} triangles ({:.1} MB)",
            lib.len(),
            verts.len(),
            idx.len() / 3,
            (verts.len() * std::mem::size_of::<Vertex>() + idx.len() * 4) as f64 / 1e6
        );
        // STW_TREE_FAR=0: no shadow past the sun map (before and after pictures).
        let far = tree_shadows().then(|| FarShadow::new(gpu, graph, &leaf_archs, &leaves, lib[..leaf_ranges.len()].iter().map(|a| a.bound_r).collect()));
        let state = RefCell::new(State { cover: Cover::default(), left: None, roots: [[0.0; 4]; 16], collars, canopy, leaves: leaf_ranges, lib, ranges, stems, placed: None, replaced: false, far, peak: 0, warned: false, pending: None, extra_place, lakes: None, extra_applied, fade_m, ext_base, field, ground, draws: Vec::new(), extra: Vec::new(), drawn: [0; LODS], placed_count: 0, full: false, pending_frame: 0, pending_cell: None, pending_full: false, placed_cell: None, frame: 0, deterministic: true });
        let shadow = tree_shadows().then(|| {
            graph.import_texture(SUN_DEPTH, dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(SUN_DEPTH.name()),
                size: wgpu::Extent3d { width: SHADOW_N, height: SHADOW_N, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[], texture_binding_view_dimension: None,
            }));
            Shadow {
                frame: dev.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("trees_broadleaf.sun_frame"), size: frame.size(),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
                }),
                leaves: pipeline(gpu, &leaves_module, "leaves_fs", None, true),
                bark: pipeline(gpu, &module, "bark_fs", None, true),
                leaf: pipeline(gpu, &module, "leaf_fs", None, true),
            }
        });
        let shared = Rc::new(Shared { shadow, bark_pipe, leaf_pipe, leaves_pipe, near_pipe, leaves, leaf_archs, leaf_specs, leaf_idx, frame, archs, specs, vbuf, ibuf, inst, state });
        if shared.shadow.is_some() {
            graph.add_pass(Box::new(TreePass { shared: shared.clone(), shadow: true, bind: None }));
        }
        graph.add_pass(Box::new(TreePass { shared: shared.clone(), shadow: false, bind: None }));
        TreesBroadleaf { shared }
    }

    /// A species another layer draws (Gambel oak, `shrubs`, ADR 0095): not placed here.
    pub fn leave(&self, species: u8) {
        self.shared.state.borrow_mut().left = Some(species);
    }

    /// Off: apply background placements as soon as they are ready (windowed app, never
    /// blocks). On (default): at a fixed frame after they start, for reproducible runs.
    pub fn set_deterministic(&self, on: bool) {
        self.shared.state.borrow_mut().deterministic = on;
    }

    pub fn sun_projection(&self, camera: DVec3, sun: DVec3) -> DMat4 {
        self.shared.shadow.as_ref().map_or(DMat4::ZERO, |_| sun_matrix(camera, sun))
    }

    /// Willow belts along these lakes, from the next placement on.
    pub fn set_lakes(&self, level: crate::shore::LakeLevelFn) {
        self.shared.state.borrow_mut().lakes = Some(level);
    }

    /// Reads `FAR_SHADOW` (`shaders/far_shadow_read.slang`): camera-relative ECEF to its map
    /// plane. Call after `set_frame`; zero while there is nothing to read.
    pub fn far_projection(&self, camera: DVec3) -> DMat4 {
        let s = self.shared.state.borrow();
        match (&s.far, &s.placed) {
            (Some(far), Some(p)) => far.matrix(p.enu, p.enu.transpose() * (camera - p.anchor)),
            _ => DMat4::ZERO,
        }
    }

    pub fn stats(&self) -> TreeStats {
        let s = self.shared.state.borrow();
        TreeStats { placed: s.placed_count, drawn: s.drawn }
    }

    /// Calls `f` with the anchor's ENU axes and the extra trees of the frame just set.
    pub fn with_extra<T>(&self, f: impl FnOnce(DMat3, &[ExtInst]) -> T) -> Option<T> {
        let s = self.shared.state.borrow();
        s.placed.as_ref().map(|p| f(p.enu, &s.extra))
    }

    /// Nearby ground contacts after set_frame, camera-relative ECEF
    /// metres and basal radius. Zero radius terminates the list.
    pub fn root_contacts(&self) -> [[f32; 4]; 16] {
        self.shared.state.borrow().roots
    }

    /// Culls, picks LODs and uploads this frame's instances and uniforms.
    pub fn set_frame(&self, gpu: &GpuContext, f: &TreeFrameInput) {
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        // Placement: first time synchronous, later on a thread.
        st.frame += 1;
        let ready = match &st.pending {
            None => None,
            Some(rx) if st.deterministic => (st.frame >= st.pending_frame + APPLY_AFTER_FRAMES).then(|| rx.recv().expect("placement thread")),
            Some(rx) => rx.try_recv().ok(),
        };
        if let Some((lat, lon, trees, ext)) = ready {
            if let (Some(f), Some((_, r))) = (&st.extra_applied, &st.extra_place) {
                f(lat.to_degrees(), lon.to_degrees(), r.min(if st.pending_full { RADIUS_M } else { FIRST_RADIUS_M }), &ext);
            }
            st.placed_count = trees.len() + ext.len();
            st.placed = Some(to_placed(lat, lon, &trees, &ext, st.ext_base, &st.lib));
            st.replaced = true;
            st.pending = None;
            st.placed_cell = st.pending_cell;
            st.full = st.pending_full;
        }
        // The camera's anchor cell (planet-fixed) and its centre.
        let (clat, clon, _) = stw_planet_shape::ecef_to_geodetic(f.camera_ecef);
        let (key, _) = normal_to_key(normal_from_geodetic(clat, clon), ANCHOR_LEVEL);
        let cell = Some((key.face, key.i, key.j));
        if (st.placed_cell != cell || !st.full) && st.pending.is_none() {
            let sh = 32 - ANCHOR_LEVEL as u32;
            let n = finest_to_normal(key.face, ((key.i as u64) << sh) | (1u64 << (sh - 1)), ((key.j as u64) << sh) | (1u64 << (sh - 1)));
            let (lat, lon) = geodetic_from_normal(n);
            let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
            let field = st.field.clone();
            let g = st.ground.clone();
            let first = st.placed.is_none();
            // Deterministic runs place everything on the first frame: they would wait for
            // the thread anyway, and that wait (0.3 to 10 s) was the tenth frame.
            let near_only = first && !st.deterministic;
            let radius = if near_only { FIRST_RADIUS_M } else { RADIUS_M };
            // A measured replay supplies its own stems. Do not also place
            // the independent ecology sample over the same flight.
            let measured = !st.canopy.is_empty();
            let extra = st.extra_place.clone();
            let lakes = st.lakes.clone();
            let left = st.left;
            let run = move || {
                let t0 = std::time::Instant::now();
                let mut trees = if measured { Vec::new() } else { place(&field, lat, lon, radius, &g) };
                trees.retain(|t| Some(t.species) != left);
                let ext = extra.map(|(f, r)| f(lat, lon, r.min(radius))).unwrap_or_default();
                eprintln!("trees-broadleaf: placed {} trees and {} extra within {radius} m in {:.0} ms", trees.len(), ext.len(), t0.elapsed().as_secs_f64() * 1e3);
                if let Some(level) = lakes {
                    let t1 = std::time::Instant::now();
                    let w = crate::shore::willows(lat, lon, radius, &|a: f64, b: f64| (g.height)(a, b), &level);
                    eprintln!("trees-broadleaf: {} lakeside willows in {:.0} ms", w.len(), t1.elapsed().as_secs_f64() * 1e3);
                    trees.extend(w);
                }
                (lat.to_radians(), lon.to_radians(), trees, ext)
            };
            if first {
                let (la, lo, trees, ext) = run();
                if let (Some(f), Some((_, r))) = (&st.extra_applied, &st.extra_place) {
                    f(la.to_degrees(), lo.to_degrees(), r.min(radius), &ext);
                }
                st.placed_count = trees.len() + ext.len();
                st.placed = Some(to_placed(la, lo, &trees, &ext, st.ext_base, &st.lib));
                st.replaced = true;
                st.placed_cell = cell;
                st.full = !near_only;
            } else {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(run());
                });
                st.pending = Some(rx);
                st.pending_frame = st.frame;
                st.pending_cell = cell;
                st.pending_full = true;
            }
        }
        let Some(p) = &st.placed else { return };
        st.extra.clear();

        // Frustum side planes from the camera-relative view-projection (Gribb-Hartmann).
        let m = f.view_proj;
        let row = |i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let planes: Vec<DVec4> = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].iter().map(|pl| *pl / pl.truncate().length()).collect();
        let cam = p.enu.transpose() * (f.camera_ecef - p.anchor);
        let n_arch = st.lib.len();
        if let Some(far) = &mut st.far {
            if st.replaced {
                let own = st.leaves.len();
                let trees: Vec<Inst> = p.trees.iter().filter(|t| (t.4 as usize) < own).map(|&(b, scale, rot, _, arch, fade_u)| Inst { pos: [b[0] as f32, b[1] as f32, b[2] as f32, scale], rot, seed: fade_u.to_bits(), arch }).collect();
                far.set_trees(gpu, trees);
                st.replaced = false;
            }
            far.update(gpu, cam, p.enu.transpose() * f.sun_dir, OWN_FADE_M, f.leaf_off);
        }
        // Casters outside the frustum use the same fixed sun geometry.
        // Do not also submit their camera LOD to the visible pass.
        // Visible trees outside the sun map (nearly all of them from the air) go in their own
        // buckets, so the sun pass does not transform and clip them (ADR 0111).
        // The last bucket holds the smallest trees' stems; their casters go in the bucket before.
        const BUCKETS: usize = 2 * LODS + 2;
        let mut buckets: Vec<Vec<Inst>> = vec![Vec::new(); n_arch * BUCKETS];
        // This layer's leaves: camera draws and sun map draws, by leaf count.
        let own = st.leaves.len();
        let mut leafy: Vec<Vec<Inst>> = vec![Vec::new(); 2 * own * LEAF_LEVELS];
        let mut seen: Vec<Seen> = Vec::new();
        let in_view = |pos: DVec3, r: f64| planes.iter().all(|pl| pl.truncate().dot(pos) >= -r);
        let sun_clip = self.sun_projection(f.camera_ecef, f.sun_dir);
        let in_shadow = |pos: DVec3, r: f64| {
            let uv = sun_clip * pos.extend(1.0);
            // The map is read at visible points only (app.slang direct_visibility): a caster
            // counts if its sphere, swept down the sun ray through the map's 1024 m of depth,
            // can reach the frustum (ADR 0111).
            self.shared.shadow.is_some()
                && uv.x.abs().max(uv.y.abs()) <= 1.0 + r / 256.0
                && planes.iter().all(|pl| pl.truncate().dot(pos) + 1024.0 * (-pl.truncate().dot(f.sun_dir)).max(0.0) >= -r)
        };
        // Whole cells of trees that are neither in view nor cast into it.
        let widest = if st.canopy.is_empty() { 1.0 } else { canopy::WIDEST as f64 };
        let cells = p.cells.iter().filter(|(_, mid, spread, r)| {
            let (pos, r) = (p.enu * (*mid - cam), spread + r * widest);
            *CUTS & 64 == 0 || in_view(pos, r) || in_shadow(pos, r + 3.0)
        });
        for &(pos, mut scale, rot, seed, mut arch, fade_u) in cells.flat_map(|c| &p.trees[c.0.clone()]) {
            let mut a = &st.lib[arch as usize];
            let h = a.height_m as f64 * scale as f64;
            let rel = DVec3::from_array(pos) - cam;
            if fade_u >= 0.0 {
                // The canopy envelope fades by distance even over short trees.
                let t = ((rel.length() - st.fade_m[0]) / (st.fade_m[1] - st.fade_m[0])).clamp(0.0, 1.0);
                if fade_u as f64 >= t * t * (3.0 - 2.0 * t) {
                    continue;
                }
            }
            // Beyond CLONE_THIN_M (place.rs) a grove shows fewer of its stems.
            let mut rot = rot;
            let mut bole = true;
            let dead = a.species == QUAKING_ASPEN && dead_stem(seed, scale);
            if a.species == QUAKING_ASPEN {
                let (keep, u) = (clone_keep(rel.length()), clone_rank(seed));
                if u >= keep {
                    continue;
                }
                // Stems grow in as they are reached; well inside CLONE_THIN_M all have their full
                // width. The ones left out are not made up for by wider crowns (flat plates from
                // afar): the stand's canopy closes between those that stay.
                let wide = if u < CLONE_KEEP_MIN as f32 { 1.0 } else { (6.0 * (1.0 - u / keep)).clamp(0.05, 1.0) };
                // Small aspens are broad, tall ones narrow: crown radius 0.349 h^0.69 (FVS Utah on
                // 8,746 Wasatch trees, scout-crowns' crown-allometry.md) over the mesh's 0.145 h.
                let broad = (2.407 * (h as f32).powf(-0.31)).clamp(0.9, 1.4);
                rot = rot.map(|v| v * wide * broad);
                // Where stems are thinned nothing hides the trunks a closed grove hides. A trunk
                // under a pixel leaves the picture, and its crown reaches down in its place.
                bole = rel.length() < BOLE_M[0] + (BOLE_M[1] - BOLE_M[0]) * f64::from((u * 97.0).fract());
                if !bole {
                    arch = QUAKING_ASPEN as u32 * VARIANTS + arch % ASPEN_OPEN;
                    a = &st.lib[arch as usize];
                    scale = h as f32 / a.height_m;
                }
            }
            let centre = rel + DVec3::Z * 0.5 * h;
            let ecef = p.enu * centre;
            // Horizontal scale of measured crowns. Their bases, height
            // and azimuth stay fixed. Carry the scale in the yaw vector.
            let width = if !st.canopy.is_empty() && arch >= st.ext_base {
                canopy::width(h as f32, a.crown_r.x * scale, seed)
            } else {
                1.0
            };
            let r = a.bound_r as f64 * scale as f64 * f64::from(width.max(1.0));
            let visible = in_view(ecef, r);
            let casts = in_shadow(ecef, r + 3.0); // 3 m: wind sway and the map's filter
            if !visible && !casts {
                continue;
            }
            let d = centre.length().max(1e-3);
            let px = h / d / f.px_angle;
            if px < MIN_PX {
                continue;
            }
            if arch >= st.ext_base {
                let rel = [rel.x as f32, rel.y as f32, rel.z as f32];
                st.extra.push(ExtInst { rel, scale, rot, seed, arch: arch - st.ext_base, visible, casts: in_shadow(ecef, r) });
            }
            let inst = Inst { pos: [rel.x as f32, rel.y as f32, rel.z as f32, scale], rot: [rot[0]*width, rot[1]*width], seed, arch };
            if (arch as usize) < own && !f.leaf_off && !dead {
                seen.push(Seen { inst, away: d as f32, px: px as f32, visible, casts });
            }
            let lod = if !visible || !bole { 2 * LODS } else { (if px > LOD_PX[0] { 0 } else if px > LOD_PX[1] { 1 } else { 2 }) + if casts { LODS } else { 0 } };
            if visible && bole && px < (if a.species == QUAKING_ASPEN { ASPEN_STEM_PX } else { STEM_PX }) && !f.leaf_off && (arch as usize) < own && *CUTS & 16 != 0 {
                buckets[arch as usize * BUCKETS + 2 * LODS + 1].push(inst);
                if casts {
                    buckets[arch as usize * BUCKETS + 2 * LODS].push(inst);
                }
            } else {
                buckets[arch as usize * BUCKETS + lod].push(inst);
            }
        }
        // Near to far: the cover of the crowns in front is known, and the depth test hides more.
        // Farther crowns stand on few leaves anyway, and there are many of them.
        let (mut seen, far): (Vec<Seen>, Vec<Seen>) = seen.into_iter().partition(|s| s.away < COVER_M);
        seen.sort_unstable_by_key(|s| s.away.to_bits());
        st.cover.clear();
        // While every clone holds all its leaves (season.slang): bare crowns hide nothing.
        let cut = *CUTS & 128 != 0 && FULL_LEAF_DOY.contains(&(f.doy as u32));
        // The table serves aspens alone.
        let table = cut && seen.iter().any(|s| s.inst.arch / VARIANTS == QUAKING_ASPEN as u32);
        for Seen { mut inst, away, px, visible, casts } in seen.into_iter().chain(far) {
            let a = &st.lib[inst.arch as usize];
            let (arch, scale) = (inst.arch as usize, inst.pos[3]);
            let n = st.leaves[arch].1 as f32;
            let full = n * scale.min(1.0).powi(2);
            // The shader's count, with a margin for rounding.
            let level = |want: f32, fewest: f32| leaf_level(n, (1.02 * want).max(fewest + 1.0).min(full + 1.0));
            let first = 2 * arch * LEAF_LEVELS;
            if casts {
                let blade = SPECIES[a.species as usize].blade_m;
                leafy[first + LEAF_LEVELS + level(full * (blade / caster_leaf(away)).powi(2), 24.0)].push(inst);
            }
            if visible {
                let (mut want, mut fewest) = (LEAVES_PER_PX2 * px * px, 24.0);
                let wide = glam::Vec2::from_array(inst.rot).length();
                let centre = glam::Vec3::new(inst.pos[0], inst.pos[1], inst.pos[2] + a.crown_c.z * scale);
                let open = if table && away < COVER_M { st.cover.add(centre, a.crown_r.x * scale * wide, a.crown_r.z * scale, a.k_ext / scale) } else { 1.0 };
                if a.species == QUAKING_ASPEN {
                    // An aspen counts leaves by its crown's pixels, as in leaves.slang.
                    want *= (5.0 * a.crown_r.x * a.crown_r.z / (a.height_m * a.height_m)).min(1.0);
                    if cut {
                        let step = leaf_step(open);
                        want *= leaf_share(step);
                        // The top bit tells the shader of the lower limit.
                        inst.arch |= (step | 0x80) << 24;
                        fewest = ASPEN_FEWEST;
                    }
                }
                leafy[first + level(want, fewest)].push(inst);
            }
        }
        let mut roots = Vec::new();
        let mut all: Vec<Inst> = Vec::new();
        let mut dropped = 0;
        st.draws.clear();
        st.drawn = [0; LODS];
        for (b, list) in buckets.iter().enumerate() {
            if list.is_empty() || all.len() + list.len() > MAX_INSTANCES {
                dropped += list.len();
                continue;
            }
            let (arch, lod) = (b / BUCKETS, b % BUCKETS);
            let inst = all.len() as u32..(all.len() + list.len()) as u32;
            let far = lod == 2 * LODS + 1;
            if lod < 2 * LODS || far { st.drawn[if far { LODS - 1 } else { lod % LODS }] += list.len(); }
            for i in list {
                let [x, y, z, scale] = i.pos;
                let base = DVec3::new(x as f64, y as f64, z as f64);
                if base.length_squared() < 70.0 * 70.0 {
                    let [cos, sin] = glam::Vec2::from_array(i.rot).normalize().to_array();
                    for &[u, v, r] in &st.collars[arch] {
                        let stem = base + DVec3::new((u * cos - v * sin) as f64, (u * sin + v * cos) as f64, 0.0) * scale as f64;
                        if stem.length_squared() < 64.0 * 64.0 {
                            // Nearby trunks behind the eye should not crowd visible
                            // contacts out of the fixed list. Keep the score continuous.
                            let pos = p.enu * stem;
                            let outside = planes.iter().map(|pl| -pl.truncate().dot(pos)).fold(0.0, f64::max);
                            let score = stem.length() + 4.0 * (outside - 5.0 * (r * scale) as f64).max(0.0);
                            // Avoid displacing mature contacts with distant seedlings.
                            let weight = ((r * scale) / 0.15).clamp(0.33, 1.0);
                            roots.push((score as f32 / weight, pos.as_vec3().extend(r * scale)));
                        }
                    }
                }
            }
            // The extra trees' own layer draws them from [`TreesBroadleaf::with_extra`].
            if arch as u32 >= st.ext_base {
                continue;
            }
            all.extend_from_slice(list);
            let r = if far { [st.stems[arch], Range::default()] } else if lod < 2 * LODS { st.ranges[arch][lod % LODS] } else { [Range::default(); 2] };
            // The sun map covers a fixed 25 cm per texel. A camera zoom must
            // not swap out all the branches and holes casting each shadow.
            let caster = if lod >= LODS && !far { st.ranges[arch][if arch < own { 2 } else { 1 }] } else { [Range::default(); 2] };
            st.draws.push(Draw { kind: Kind::Bark, range: r[0], caster: caster[0], instances: inst.clone(), band: 0 });
            if arch >= own {
                st.draws.push(Draw { kind: Kind::Cards, range: r[1], caster: caster[1], instances: inst, band: 0 });
            }
        }
        for (b, list) in leafy.iter().enumerate() {
            if list.is_empty() || all.len() + list.len() > MAX_INSTANCES {
                dropped += list.len();
                continue;
            }
            let (arch, casts, level) = (b / (2 * LEAF_LEVELS), b / LEAF_LEVELS % 2 == 1, b % LEAF_LEVELS);
            let (first, n) = st.leaves[arch];
            let range = Range { first: 0, count: 6 * level_leaves(n, level), base_vertex: 4 * first as i32 };
            let none = Range::default();
            let (range, caster) = if casts { (none, range) } else { (range, none) };
            let instances = all.len() as u32..(all.len() + list.len()) as u32;
            all.extend_from_slice(list);
            let kind = if casts || level >= LEAF_STEPS { Kind::Leaves } else { Kind::NearLeaves };
            st.draws.push(Draw { kind, range, caster, instances, band: 0 });
        }
        roots.sort_unstable_by(|a,b| a.0.total_cmp(&b.0));
        // Fade against the first omitted stem so selection changes do not pop.
        let limit = roots.get(st.roots.len()).map_or(64.0, |r| r.0.min(64.0));
        st.roots.fill([0.0; 4]);
        for (out, (d, mut root)) in st.roots.iter_mut().zip(roots) {
            root.w *= ((limit - d) / (0.2 * limit).max(0.1)).clamp(0.0, 1.0);
            *out = root.to_array();
        }
        for index in 0..st.canopy.len() {
            let patch = &st.canopy[index];
            let pos = patch.center - f.camera_ecef;
            let visible = in_view(pos, patch.radius);
            let casts = in_shadow(pos, patch.radius + 3.0);
            if pos.length() > 3200.0 + patch.radius || !(visible || casts) {
                continue;
            }
            let start = all.len() as u32;
            if all.len() == MAX_INSTANCES {
                break;
            }
            let range = if visible { patch.range } else { Range::default() };
            let caster = if casts { patch.range } else { Range::default() };
            // Patch vertices are ECEF offsets, so the three yaw and seed
            // words can carry the patch vertical for the canopy shader.
            let up = patch.center.normalize().as_vec3();
            all.push(Inst { pos: pos.as_vec3().extend(1.0).to_array(), rot: [up.x, up.y], seed: up.z.to_bits(), arch: u32::MAX });
            st.draws.push(Draw { kind: Kind::Cards, range, caster, instances: start..start+1, band: 0 });
        }
        // Near to far, so that near trees hide the leaves and bark behind them before those are
        // shaded; within a band the leaves come before the wood they cover.
        for d in &mut st.draws {
            let near = all[d.instances.start as usize..d.instances.end as usize].iter().map(|i| i.pos[0] * i.pos[0] + i.pos[1] * i.pos[1] + i.pos[2] * i.pos[2]).fold(f32::INFINITY, f32::min);
            d.band = near.max(1.0).log2() as i32;
        }
        if *CUTS & 2 == 0 {
            st.draws.sort_by_key(|d| d.kind);
        } else {
            st.draws.sort_by_key(|d| (d.band, d.kind == Kind::Bark, d.kind));
        }
        if all.len() > 2 * st.peak {
            st.peak = all.len();
            eprintln!("trees-broadleaf: {} instances, {} draws", all.len(), st.draws.len());
        }
        if dropped > 0 && !st.warned {
            st.warned = true;
            eprintln!("trees-broadleaf: WARNING {dropped} instances over the limit of {MAX_INSTANCES} are not drawn");
        }
        if !all.is_empty() {
            gpu.queue.write_buffer(&self.shared.inst, 0, bytemuck::cast_slice(&all));
        }
        let v4 = |v: DVec3, w| [v.x as f32, v.y as f32, v.z as f32, w];
        let sun = p.enu.transpose() * f.sun_dir;
        let u = FrameU {
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            enu_e: v4(p.enu.x_axis, 0.),
            enu_n: v4(p.enu.y_axis, 0.),
            enu_u: v4(p.enu.z_axis, 0.),
            sun: [sun.x as f32, sun.y as f32, sun.z as f32, f.px_angle as f32],
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 1.0 - (-f.snow_depth_m / 0.028).exp()],
            // y: needle-spray shading terms switched off (diagnostics, `STW_SPRAY_OFF` bits: 1
            // specular, 2 sky sheen, 4 transmission, 8 sunflecks to the mean, 16 direct
            // reflection, 32 sky).
            // z: spray cost experiments (`STW_SPRAY_COST` bits: 1 plain 0.5 alpha test, 2 no
            // mask (mean coverage), 4 discard every spray fragment at once).
            // w: broadleaf species are bare.
            misc: [if st.canopy.is_empty() { 0.0 } else { 1.0 }, std::env::var("STW_SPRAY_OFF").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as f32, std::env::var("STW_SPRAY_COST").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as f32, f.leaf_off as u32 as f32],
            plant_snow: f.plant_snow,
            wind_field: f.wind_field,
            leaf: [LEAVES_PER_PX2, 0.0, self.shared.shadow.is_some() as u32 as f32, f.doy],
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
        if let Some(shadow) = &self.shared.shadow {
            let view_proj = sun_clip.as_mat4().to_cols_array_2d();
            // Camera-facing coverage compensation for sparse sprays would
            // compound across overlapping layers in light space.
            let mut caster = FrameU { view_proj, ..u };
            caster.misc[0] = -u.misc[0];
            caster.leaf[0] = if *CUTS & 32 == 0 { 0.0 } else { 1.0 / CASTER_FAR_M };
            caster.leaf[1] = CASTER_LEAF_M;
            gpu.queue.write_buffer(&shadow.frame, 0, bytemuck::bytes_of(&caster));
        }
    }
}

struct TreePass {
    shadow: bool,
    shared: Rc<Shared>,
    bind: Option<[wgpu::BindGroup; 4]>,
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: Some(wgpu::Color::TRANSPARENT) }, ColorTarget { id: MOTION, clear: None }];

impl Pass for TreePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.shadow { "trees_broadleaf.sun" } else { PASS_NAME },
            kind: PassKind::Raster(if self.shadow {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: SUN_DEPTH, clear: Some(0.0) }) }
            } else {
                RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 4096,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let (bark, leaves, near, cards, frame) = if self.shadow {
            let sun = sh.shadow.as_ref().unwrap();
            (&sun.bark, &sun.leaves, &sun.leaves, &sun.leaf, &sun.frame)
        } else {
            (&sh.bark_pipe, &sh.leaves_pipe, &sh.near_pipe, &sh.leaf_pipe, &sh.frame)
        };
        if self.bind.is_none() {
            let mk = |p: &wgpu::RenderPipeline, buffers: &[&wgpu::Buffer]| {
                let entries: Vec<_> = buffers.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_NAME), layout: &p.get_bind_group_layout(0), entries: &entries })
            };
            self.bind = Some([mk(bark, &[frame, &sh.archs, &sh.specs]), mk(leaves, &[frame, &sh.leaf_archs, &sh.leaf_specs, &sh.leaves]), mk(near, &[frame, &sh.leaf_archs, &sh.leaf_specs, &sh.leaves]), mk(cards, &[frame, &sh.archs, &sh.specs])]);
        }
        let st = sh.state.borrow();
        let binds = self.bind.as_ref().unwrap();
        let mut e = ctx.raster();
        e.set_vertex_buffer(0, sh.vbuf.slice(..));
        e.set_vertex_buffer(1, sh.inst.slice(..));
        let mut cur = None;
        for d in &st.draws {
            let r = if self.shadow { d.caster } else { d.range };
            if r.count == 0 {
                continue;
            }
            if cur != Some(d.kind) {
                let (pipe, idx) = match d.kind {
                    Kind::Bark => (bark, &sh.ibuf),
                    Kind::Leaves => (leaves, &sh.leaf_idx),
                    Kind::NearLeaves => (near, &sh.leaf_idx),
                    Kind::Cards => (cards, &sh.ibuf),
                };
                e.set_pipeline(pipe);
                e.set_bind_group(0, &binds[d.kind as usize], &[]);
                e.set_index_buffer(idx.slice(..), wgpu::IndexFormat::Uint32);
                cur = Some(d.kind);
            }
            e.draw_indexed(r.first..r.first + r.count, r.base_vertex, d.instances.clone());
        }
    }
}

#[cfg(test)]
mod cost_tests {
    use super::*;

    /// Every tree is in one cell, inside its bounds.
    #[test]
    fn tree_cells_hold_their_trees() {
        let lib: Vec<Archetype> = library().into_iter().map(|c| c.arch).collect();
        let mut trees: Vec<PlacedTree> = (0..5000u32)
            .map(|i| {
                let (x, y) = ((i * 7919 % 6001) as f64 - 3000.0, (i * 104_729 % 5987) as f64 - 2993.0);
                ([x, y, 0.6 * x], 0.4 + (i % 9) as f32 * 0.1, [1.0, 0.0], i, i % lib.len() as u32, -1.0)
            })
            .collect();
        let cells = tree_cells(&mut trees, &lib);
        assert_eq!(cells.iter().map(|c| c.0.len()).sum::<usize>(), trees.len());
        assert!(cells.windows(2).all(|c| c[0].0.end == c[1].0.start));
        for (range, mid, spread, r) in cells {
            for t in &trees[range] {
                let a = &lib[t.4 as usize];
                let centre = DVec3::from_array(t.0) + DVec3::Z * 0.5 * a.height_m as f64 * t.1 as f64;
                assert!(centre.distance(mid) <= spread && a.bound_r as f64 * t.1 as f64 <= r);
            }
        }
    }

    /// The far stems run from the ground to the same top as the wood they stand for.
    #[test]
    fn far_stems_are_few_and_reach_as_high() {
        for c in library() {
            let wood = &c.arch.bark[LODS - 1];
            let far = far_wood(wood);
            if wood.vertices.is_empty() {
                assert!(far.indices.is_empty());
                continue;
            }
            assert!(far.triangles() <= wood.triangles());
            assert!(far.indices.iter().all(|&i| (i as usize) < far.vertices.len()));
            let span = |m: &crate::grow::Mesh, heavy: u32| m.vertices.iter().filter(|v| v.meta >= heavy).fold((f32::MAX, f32::MIN), |s, v| (s.0.min(v.pos[2]), s.1.max(v.pos[2])));
            let heavy = wood.vertices.iter().map(|v| v.meta).max().unwrap() / 2;
            let (a, b) = (span(wood, heavy), span(&far, 0));
            assert!((a.0 - b.0).abs() < 0.3 && b.1 >= a.1 - 0.25 * c.arch.height_m, "{a:?} {b:?}");
            println!("species {} wood {} far {}", c.arch.species, wood.triangles(), far.triangles());
        }
    }

    /// A draw holds every leaf the shader may show, and at most a fifth more than asked.
    #[test]
    fn a_level_holds_its_leaves_and_little_more() {
        for n in [25u32, 300, 7_000, 41_234, 260_000] {
            for i in 0..2000 {
                let k = 25.0 + (n as f32 + 1.0 - 25.0) * (i as f32 / 1999.0).powi(4);
                let got = level_leaves(n, leaf_level(n as f32, k));
                assert!(got as f32 >= (k / 1.02).min(n as f32), "{n} {k} {got}");
                assert!(got as f32 <= 1.2 * k + 2.0, "{n} {k} {got}");
            }
        }
    }
}

#[cfg(test)]
mod aspen_cost;

#[cfg(test)]
mod root_tests {
    use super::*;

    #[test]
    fn root_rings_keep_indices_local_and_extend_below_ground() {
        let mut saw_split = false;
        for tree in library() {
            for mesh in tree.arch.bark {
                let mut v = vec![Vertex::default(); 7];
                v.extend_from_slice(&mesh.vertices);
                let mut idx = Vec::new();
                let stems = flare_roots(&mut v, &mut idx, 7);
                if stems.len() > 1 {
                    saw_split = true;
                    assert_ne!(stems[0][..2], stems[1][..2]);
                }
                assert!(stems.iter().all(|s| s[2] > 0.0 && s.iter().all(|x| x.is_finite())));
                assert!(idx.iter().all(|&i| (i as usize) < v.len() - 7));
                if !mesh.vertices.is_empty() && mesh.vertices[0].uv[1] == 0.0 && mesh.vertices[0].pos[2] <= 0.0 {
                    assert!(!stems.is_empty());
                    assert!(!idx.is_empty());
                    assert!(v.iter().any(|v| v.uv[1] < 0.0));
                }
            }
        }
        assert!(saw_split);
    }
}
