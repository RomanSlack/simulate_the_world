//! `lighting.sun` (lighting-gi-0004): visibility of the key body's disc per pixel,
//! spec Decision 1. `light.sun_vis` = min(contact, cascades, horizon) x cloud.
//!
//! Two graph passes, timed together as the `lighting.sun` budget line:
//! - `lighting.sun_cascades` (copy kind; opens its own compute and render passes):
//!   culls `cull.candidates` against this frame's cascade *regions* and rasterizes them
//!   depth-only into the cached cascades (`shaders/sun_cascade.slang`);
//! - `lighting.sun` (raster): per-pixel contact march, PCSS on the cascades, horizon
//!   pages and cloud transmittance (`shaders/sun_vis.slang`).
//!
//! **Cached cascades** (S11 decision, [`CascadePlanner`]). Two cascades of N^2 D32 texels
//! (N = 2048), square windows centred on the camera in light space, half-widths
//! `k0 x d x ratio^k` (d = height above ground) quantized up to powers of two with
//! hysteresis. Texel grids are anchored to the world (f64 camera position), addressed
//! toroidally: a frame redraws only the band its window scrolled by. A full redraw
//! (extent change, sun moved by more than `sun_redraw_texels`, depth window drift) is
//! time-sliced by caster (cluster id mod S, at least `redraw_slices` frames) into a spare
//! layer while the old cascade stays in use, then the layers swap. `LightingMode::HistoryFree` redraws both cascades in
//! full every frame from a pure function of the frame's inputs (no cache).
//!
//! **Determinism.** Every discrete choice (extents, windows, which regions redraw, which
//! layer is front) is made here on the CPU from the f64 camera pose, height above
//! ground and sun direction: never from a GPU float (spec determinism rule 2). Cascade
//! 0 is therefore fitted from the height above ground, not from the previous frame's
//! depth range as S11 suggested (that would make the fit depend on a late GPU readback).
//! The cull's instance lists are written with integer atomics in a varying order, but a
//! depth raster keeps the minimum per texel, so cascade contents do not depend on it.

use std::cell::RefCell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Mat4};
use stw_render_core::cull::CULL_CANDIDATES;
use stw_render_core::vis::{CLUSTER_HEADERS, CLUSTER_TRIANGLES, CLUSTER_VERTICES, FRAME_ANCHORS, VIS_BUFFER, VIS_DEPTH};
use stw_render_core::{ColorTarget, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::LightingMode;
use crate::resources::*;

/// Private: the cascade depth array (3 layers: two fronts and one spare for time-sliced
/// redraws). Shared so the graph orders `lighting.sun` after `lighting.sun_cascades`.
pub const SUN_CASCADES: ResourceId = ResourceId::Shared("lighting.sun_cascades");
/// Input: the sun-space cloud transmittance map `clouds.sun_transmittance` (ADR 0037;
/// `R16Float`, linear filterable), placed by `SunFrame::cloud`. `add_lighting` imports a 1 x 1
/// map of 1.0 under this id; `clouds` (or [`crate::Lighting::set_cloud_map`], tests) replaces it.
pub const CLOUD_TRANSMITTANCE_INPUT: ResourceId = ResourceId::Shared("clouds.sun_transmittance");

/// Layers of [`SUN_CASCADES`].
pub const CASCADE_LAYERS: u32 = 3;
/// Half-depth of every cascade's light-space depth window, metres. D32 float near 0.5
/// resolves 2^-25 x 32 km, about 1 mm.
pub const DEPTH_HALF_RANGE_M: f64 = 16_000.0;
const MAX_REGIONS: usize = 8;
const MAX_PIECES: usize = 32;
const PIECE_STRIDE: u64 = 256;
/// PCF taps in `taps[0..48)`, blocker taps in `taps[48..64)` (shader layout).
const PCF_TAP_CAP: usize = 48;
const BLOCKER_TAP_CAP: usize = 16;

/// Cascade configuration ([`SunDesc::cascades`]).
#[derive(Clone, Copy, Debug)]
pub struct CascadeDesc {
    /// Texels per side (power of two).
    pub resolution: u32,
    /// Instances one region's list can hold.
    pub max_casters_per_region: u32,
    /// Layer ids (bit i = layer id i, below 64) never drawn into a cascade. Grass and
    /// other blade fields go here (S11: under 0.01 visibility change; contact shadows
    /// cover them).
    pub excluded_layers: u64,
    /// Cascade 0 half-width = `k0` x height above ground (before quantization).
    pub k0: f64,
    /// Smallest cascade 0 half-width, metres.
    pub min_half_width_m: f64,
    /// Largest half-width of any cascade, metres.
    pub max_half_width_m: f64,
    /// Cascade 1 half-width / cascade 0 half-width.
    pub ratio: f64,
    /// Keep the current extent while the wanted one is above this fraction of it.
    pub hysteresis: f64,
    /// Fewest frames a full redraw is spread over (Live). A redraw is sliced by caster,
    /// not by area: slice i draws the candidates with cluster id = i (mod S) over the
    /// whole window, S = max(`redraw_slices`, candidates / `casters_per_slice`). Row
    /// strips split area evenly but not work: near the camera the pool is densest (fine
    /// terrain, every tree), so the middle strips of a cascade 1 redraw cost 10 to 20x
    /// the outer ones (landing, lighting-gi-0004 log).
    pub redraw_slices: u32,
    pub casters_per_slice: u32,
    /// Redraw a cascade when the sun moved by more than this many texels at the
    /// cascade's half-width.
    pub sun_redraw_texels: f64,
    /// `false`: Live frames redraw both cascades in full every frame (no cache, the
    /// "exact" side of `lighting-gi/viscache_err`).
    pub cache: bool,
}

impl Default for CascadeDesc {
    fn default() -> Self {
        Self {
            resolution: 2048,
            max_casters_per_region: 1 << 18,
            excluded_layers: 0,
            k0: 2.0,
            min_half_width_m: 16.0,
            max_half_width_m: 16_384.0,
            ratio: 16.0,
            hysteresis: 0.4,
            redraw_slices: 4,
            casters_per_slice: 4096,
            sun_redraw_texels: 1.0,
            cache: true,
        }
    }
}

/// Estimator parameters of `lighting.sun` (bench-tunable).
#[derive(Clone, Copy, Debug)]
pub struct SunParams {
    /// Receiver offset along the (sun-facing) normal, cascade texels.
    pub normal_offset_texels: f32,
    /// Constant depth bias, cascade texels (metres along the sun ray per texel).
    pub depth_bias_texels: f32,
    /// Largest PCSS kernel radius, texels.
    pub max_kernel_texels: f32,
    /// Farthest occluder whose penumbra the blocker search covers, metres.
    pub blocker_search_m: f32,
    /// Contact shadow range: min(`contact_max_m`, `contact_max_px` x pixel footprint).
    pub contact_max_m: f32,
    pub contact_max_px: f32,
    /// An occluder in depth is this thick: `contact_min_thickness_m` + `contact_thickness_per_m`
    /// x march distance + `contact_thickness_px` pixel footprints at the sample. Thin on
    /// purpose: a thick occluder test darkens dense grass wholesale (every march passes
    /// behind some blade that is not on the sun ray); large occluders are the cascades' job.
    pub contact_min_thickness_m: f32,
    pub contact_thickness_per_m: f32,
    pub contact_thickness_px: f32,
    /// March start offset along the normal and depth tolerance, in pixel footprints.
    pub contact_start_px: f32,
    pub contact_eps_px: f32,
    /// March step in pixels (the step count adapts, up to `live_taps[2]`).
    pub contact_step_px: f32,
    /// Width of the cascade 0 -> 1 blend band, fraction of the window half-width.
    pub fade_fraction: f32,
    /// Live tap counts (PCF, blocker, contact steps, contact rays). Live contact uses one
    /// ray per pixel jittered over the disc (blue noise), so single Live frames are noisy
    /// at blade scale; temporal accumulation is the consumer's (spec rule 5).
    pub live_taps: [u32; 4],
    /// HistoryFree tap counts: contact traces several limb-weighted rays over the disc.
    pub history_free_taps: [u32; 4],
    /// Near-terrain march (lighting-gi-0010), active once a data page pool is set
    /// ([`crate::Lighting::set_height_pool`]): geometric steps from `near_start_cells`
    /// data cells (or one pixel footprint) to `near_range_texels` horizon-page texels
    /// (r_h is 4), on the finest resident data level at most `near_max_levels` below the
    /// page level whose cell is at least `near_footprint` pixel footprints. 0 steps: off.
    pub near_steps: u32,
    pub near_max_levels: u32,
    pub near_footprint: f32,
    pub near_range_texels: f32,
    pub near_start_cells: f32,
    /// The near march starts at least this many pixel footprints out (lighting-gi-0016;
    /// 1 before: occluders closer than a footprint were left to the material).
    pub near_start_footprints: f32,
    /// Write `light.sky_vis` from the same horizons in this pass (lighting-gi-0010: the
    /// far-field part of `lighting.sky`; the layer then skips the `lighting.sky` stub).
    pub sky_from_horizon: bool,
    /// Near-terrain steps per sky azimuth (8 azimuths); 0: far pages only.
    pub sky_near_steps: u32,
}

impl Default for SunParams {
    fn default() -> Self {
        Self {
            normal_offset_texels: 1.0,
            depth_bias_texels: 0.5,
            max_kernel_texels: 16.0,
            blocker_search_m: 2000.0,
            contact_max_m: 3.0,
            contact_max_px: 240.0,
            contact_min_thickness_m: 0.005,
            contact_thickness_per_m: 0.02,
            contact_thickness_px: 2.0,
            contact_start_px: 1.5,
            contact_eps_px: 1.0,
            contact_step_px: 5.0,
            fade_fraction: 0.15,
            live_taps: [12, 8, 48, 1],
            history_free_taps: [48, 16, 48, 16],
            near_steps: 24,
            near_max_levels: 4,
            near_footprint: 1.0,
            near_range_texels: 4.4,
            near_start_cells: 1.0,
            near_start_footprints: 1.0,
            sky_from_horizon: true,
            sky_near_steps: 8,
        }
    }
}

/// Configuration of the real `lighting.sun` ([`crate::LightingDesc::sun`]).
#[derive(Clone, Copy, Debug)]
pub struct SunDesc {
    /// `None`: no caster geometry in render-core's pools (e.g. apps/stw today); the pass
    /// runs contact, horizon and cloud terms only and needs neither the pools nor
    /// `vis.buffer` (normals come from depth derivatives).
    pub cascades: Option<CascadeDesc>,
    /// Horizon page descriptors per frame (stand-in for terrain's page table).
    pub max_horizon_descs: u32,
    pub params: SunParams,
}

impl Default for SunDesc {
    fn default() -> Self {
        Self { cascades: Some(CascadeDesc::default()), max_horizon_descs: 128, params: SunParams::default() }
    }
}

/// One resident horizon page as the sun pass sees it: a local affine map from world
/// position to texel coordinates (exact for the local-frame bench scenes, first-order for
/// cube-sphere pages, sub-texel at L13 and finer). Stand-in for terrain's page table
/// (terrain-0009). List the finest pages first: the first page containing a point wins.
#[derive(Clone, Copy, Debug)]
pub struct HorizonPageDesc {
    /// World position of the corner of texel (0, 0) (texel centres at +0.5).
    pub origin: DVec3,
    /// Unit axes along texel x and y.
    pub axis_u: DVec3,
    pub axis_v: DVec3,
    /// Geodetic up and north at the origin.
    pub up: DVec3,
    pub north: DVec3,
    pub texel_m: f64,
    /// Texels per side (64 for engine pages).
    pub side: u32,
    /// Page slot in `light.horizon_pages`.
    pub slot: u32,
    /// 1 / Earth radius for the change of up across the page (0 for flat test frames).
    pub curvature: f64,
    /// The data page this horizon page belongs to (level, face, pi, pj), for the
    /// near-terrain march; `None` turns the march off on this page.
    pub page: Option<crate::horizon::PageId>,
    /// lighting-gi-0010: weight of this page against the next coarser page that covers a
    /// point (1: this page alone). A page fades in over frames after it arrives and out
    /// before it leaves, so a level change is not a pop. Descriptors are finest first.
    pub fade: f32,
    /// Take the near-terrain march from the next coarser page under this one (view-targeted
    /// pages, lighting-gi-0010), so the near term does not change when this page comes or goes.
    pub near_from_coarser: bool,
}

/// Placement of the cloud transmittance input map: a square of half-width `half_m`
/// centred at `centre`, texture u along `axis_u`, v along `axis_v`.
#[derive(Clone, Copy, Debug)]
pub struct CloudMapping {
    pub centre: DVec3,
    pub axis_u: DVec3,
    pub axis_v: DVec3,
    pub half_m: f64,
}

/// Per-pixel term written instead of the combined visibility (gallery and tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SunDebugTerm {
    #[default]
    Combined = 0,
    Contact = 1,
    Cascades = 2,
    Horizon = 3,
    Cloud = 4,
    /// The near-terrain march alone (lighting-gi-0010).
    Near = 5,
}

/// Per-frame CPU input of `lighting.sun`.
#[derive(Clone, Debug)]
pub struct SunFrame<'a> {
    /// Absolute camera position (f64, the world frame the camera-relative frame is
    /// aligned with). Anchors the cascade texel grids.
    pub camera: DVec3,
    /// Camera-relative view-projection (render-core `frame.uniforms`).
    pub view_proj: Mat4,
    /// Unit direction towards the key body, world frame.
    pub sun_dir: DVec3,
    /// Angular radius of the key body, radians.
    pub angular_radius: f64,
    /// Camera height above the ground below it (CPU height query), metres.
    pub height_above_ground: f64,
    /// Entries of `cull.candidates` this frame (caster candidates for the cascades).
    pub caster_count: u32,
    pub horizon_pages: &'a [HorizonPageDesc],
    pub cloud: Option<CloudMapping>,
    pub frame_index: u32,
    pub debug: SunDebugTerm,
}

// ---------------------------------------------------------------------------------
// Key body (spec "Key light")

/// Which body gets the full shadow path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyBodyKind {
    Sun,
    Moon,
}

/// A light body as seen from the camera.
#[derive(Clone, Copy, Debug)]
pub struct BodyView {
    pub kind: KeyBodyKind,
    /// Unit direction (ECEF), refracted when the camera is below 100 km.
    pub dir: DVec3,
    pub angular_radius: f64,
    /// Apparent elevation of the disc centre above the camera's horizontal plane, rad.
    pub elevation: f64,
}

/// Result of [`key_body`].
#[derive(Clone, Copy, Debug)]
pub struct KeyBody {
    pub key: BodyView,
    /// The other body when any part of it is above the apparent horizon (horizon and
    /// cloud visibility only).
    pub secondary: Option<BodyView>,
    /// Dip of the apparent horizon below the horizontal plane at the camera, rad.
    pub horizon_dip: f64,
}

/// Height below which lighting uses refracted directions (`celestial` open question 5).
pub const REFRACTION_CEILING_M: f64 = 100_000.0;

/// Astronomical refraction for apparent... true altitude `alt` (rad), Saemundsson 1986
/// (Meeus, Astronomical Algorithms, eq. 16.4), scaled to the standard-atmosphere pressure
/// at height `h` (scale height 8.4 km). Radians, added to the true altitude.
pub fn refraction(alt: f64, h: f64) -> f64 {
    if h >= REFRACTION_CEILING_M {
        return 0.0;
    }
    let a = alt.to_degrees().max(-1.9);
    let arcmin = 1.02 / (a + 10.3 / (a + 5.11)).to_radians().tan();
    (arcmin / 60.0).to_radians().max(0.0) * (-h.max(0.0) / 8_434.0).exp()
}

/// Spec "Key light": the Sun while any part of its refracted disc is above the apparent
/// horizon at the camera, otherwise the Moon if it is up, otherwise the Sun (its direct
/// term is zero then, so the switch cannot pop). The camera position is ECEF metres
/// (the spec's `WorldPos`, converted by the caller).
pub fn key_body(sky: &stw_celestial::SkyState, camera_ecef: DVec3) -> KeyBody {
    let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(camera_ecef);
    let up = stw_planet_shape::normal_from_geodetic(lat, lon);
    // Apparent dip of the horizon: geometric dip with the refraction coefficient of
    // horizon::REFRACTION_K (curvature reduced by 13%).
    let r = crate::horizon::R0;
    let dip = (2.0 * h.max(0.0) * (1.0 - crate::horizon::REFRACTION_K) / r).sqrt();
    let view = |kind: KeyBodyKind, dir: DVec3, radius: f64| -> BodyView {
        let el = dir.dot(up).clamp(-1.0, 1.0).asin();
        let el_app = el + refraction(el, h);
        let horiz = (dir - up * dir.dot(up)).normalize_or_zero();
        let dir_app = if horiz == DVec3::ZERO { dir } else { (horiz * el_app.cos() + up * el_app.sin()).normalize() };
        BodyView { kind, dir: dir_app, angular_radius: radius, elevation: el_app }
    };
    let sun = view(KeyBodyKind::Sun, sky.sun_dir_from(camera_ecef), sky.sun_angular_radius(camera_ecef));
    let moon = view(KeyBodyKind::Moon, sky.moon_dir_from(camera_ecef), sky.moon_angular_radius(camera_ecef));
    let up_body = |b: &BodyView| b.elevation + b.angular_radius > -dip;
    let (key, other) = if up_body(&sun) || !up_body(&moon) { (sun, moon) } else { (moon, sun) };
    KeyBody { key, secondary: up_body(&other).then_some(other), horizon_dip: dip }
}

// ---------------------------------------------------------------------------------
// Cascade planner (CPU, pure)

/// What one cascade layer holds: the mapping its texels were drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeState {
    /// Half-width = 2^level metres.
    pub level: i32,
    /// Light basis: x, y, and z towards the sun (when drawn).
    pub lx: DVec3,
    pub ly: DVec3,
    pub lz: DVec3,
    /// Window origin, texels of the world-anchored grid.
    pub origin: [i64; 2],
    /// World depth reference (camera . lz when drawn).
    pub z0: f64,
    pub texel: f64,
}

impl CascadeState {
    fn new(level: i32, sun: DVec3, camera: DVec3, n: u32) -> Self {
        let lz = sun.normalize();
        let lx = lz.any_orthonormal_vector();
        let ly = lz.cross(lx);
        let texel = 2.0 * (level as f64).exp2() / n as f64;
        let mut s = Self { level, lx, ly, lz, origin: [0, 0], z0: camera.dot(lz), texel };
        s.origin = s.origin_for(camera, n);
        s
    }
    /// Window origin that centres the window on `camera`.
    pub fn origin_for(&self, camera: DVec3, n: u32) -> [i64; 2] {
        let h = n as i64 / 2;
        [(camera.dot(self.lx) / self.texel).floor() as i64 - h, (camera.dot(self.ly) / self.texel).floor() as i64 - h]
    }
    /// GPU mapping of camera-relative points to window texels and depth.
    fn mapping(&self, camera: DVec3) -> [[f32; 4]; 3] {
        let ox = camera.dot(self.lx) / self.texel - self.origin[0] as f64;
        let oy = camera.dot(self.ly) / self.texel - self.origin[1] as f64;
        let ax = self.lx / self.texel;
        let ay = self.ly / self.texel;
        let az = -self.lz / (2.0 * DEPTH_HALF_RANGE_M);
        let oz = 0.5 - (camera.dot(self.lz) - self.z0) / (2.0 * DEPTH_HALF_RANGE_M);
        [
            [ax.x as f32, ax.y as f32, ax.z as f32, ox as f32],
            [ay.x as f32, ay.y as f32, ay.z as f32, oy as f32],
            [az.x as f32, az.y as f32, az.z as f32, oz as f32],
        ]
    }
}

/// One rectangle of a cascade layer to redraw this frame, in that layer's window texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionDraw {
    pub layer: u32,
    pub state: CascadeState,
    /// [x0, y0, x1, y1), window texels.
    pub rect: [i64; 4],
    /// (S, i): draw only casters with cluster id = i (mod S); (1, 0) draws all.
    pub slice: [u32; 2],
    /// Clear the rect to the far plane first (false for slices after the first).
    pub clear: bool,
}

/// Why a cascade is being redrawn in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedrawCause {
    First,
    Extent,
    Sun,
    DepthWindow,
    Jump,
    HistoryFree,
}

/// The planner's decisions for one frame.
#[derive(Clone, Debug, Default)]
pub struct CascadePlan {
    pub draws: Vec<RegionDraw>,
    /// Layer and state each cascade is evaluated with (`None`: cascade off).
    pub eval: [Option<(u32, CascadeState)>; 2],
    /// Full redraws started or done immediately this frame.
    pub redraws: Vec<(usize, RedrawCause)>,
    /// Texels redrawn this frame (all regions).
    pub texels: u64,
}

#[derive(Clone, Copy, Debug)]
struct Redraw {
    cascade: usize,
    state: CascadeState,
    done: u32,
    slices: u32,
}

/// Decides, per frame, which cascade regions to redraw (module docs).
#[derive(Clone, Debug)]
pub struct CascadePlanner {
    pub desc: CascadeDesc,
    front: [Option<(u32, CascadeState)>; 2],
    spare: u32,
    redraw: Option<Redraw>,
}

impl CascadePlanner {
    pub fn new(desc: CascadeDesc) -> Self {
        assert!(desc.resolution.is_power_of_two(), "cascade resolution must be a power of two");
        Self { desc, front: [None, None], spare: 2, redraw: None }
    }

    /// Forgets every cached cascade (camera cut, mode change).
    pub fn reset(&mut self) {
        self.front = [None, None];
        self.spare = 2;
        self.redraw = None;
    }

    fn wanted_half_width(&self, k: usize, d: f64) -> f64 {
        let x0 = (self.desc.k0 * d.max(0.0)).max(self.desc.min_half_width_m);
        (x0 * self.desc.ratio.powi(k as i32)).min(self.desc.max_half_width_m)
    }

    /// Level for cascade k: ceil(log2(wanted)), keeping `current` while wanted is in
    /// (hysteresis x 2^current, 2^current].
    pub fn level(&self, k: usize, d: f64, current: Option<i32>) -> i32 {
        let x = self.wanted_half_width(k, d);
        if let Some(l) = current {
            let w = (l as f64).exp2();
            if x <= w && x > self.desc.hysteresis * w {
                return l;
            }
        }
        x.log2().ceil() as i32
    }

    fn sun_threshold(&self) -> f64 {
        // A shadow cast across the half-width W moves by W x angle; one texel is 2 W / N.
        self.desc.sun_redraw_texels * 2.0 / self.desc.resolution as f64
    }

    fn full_rect(&self) -> [i64; 4] {
        let n = self.desc.resolution as i64;
        [0, 0, n, n]
    }

    /// Plans frame for camera `camera`, sun `sun` (unit, world), height above ground `d`.
    /// `casters`: candidate clusters this frame (sets the slice count of a redraw).
    pub fn plan(&mut self, camera: DVec3, sun: DVec3, d: f64, casters: u32, mode: LightingMode) -> CascadePlan {
        let n = self.desc.resolution;
        let ni = n as i64;
        let mut plan = CascadePlan::default();
        if matches!(mode, LightingMode::HistoryFree { .. }) || !self.desc.cache {
            // Pure function of this frame: no hysteresis, no cache, layers 0 and 1.
            for k in 0..2 {
                let s = CascadeState::new(self.level(k, d, None), sun, camera, n);
                plan.draws.push(RegionDraw { layer: k as u32, state: s, rect: self.full_rect(), slice: [1, 0], clear: true });
                plan.redraws.push((k, RedrawCause::HistoryFree));
                plan.eval[k] = Some((k as u32, s));
            }
            self.reset();
            plan.texels = 2 * (ni * ni) as u64;
            return plan;
        }
        let threshold = self.sun_threshold();
        for k in 0..2 {
            let Some((layer, mut st)) = self.front[k] else {
                // First frame: draw at once into this cascade's own layer.
                let s = CascadeState::new(self.level(k, d, None), sun, camera, n);
                plan.draws.push(RegionDraw { layer: k as u32, state: s, rect: self.full_rect(), slice: [1, 0], clear: true });
                plan.redraws.push((k, RedrawCause::First));
                self.front[k] = Some((k as u32, s));
                continue;
            };
            let level = self.level(k, d, Some(st.level));
            let cause = if level != st.level {
                Some(RedrawCause::Extent)
            } else if st.lz.dot(sun).clamp(-1.0, 1.0).acos() > threshold {
                Some(RedrawCause::Sun)
            } else if (camera.dot(st.lz) - st.z0).abs() > 0.25 * DEPTH_HALF_RANGE_M {
                Some(RedrawCause::DepthWindow)
            } else {
                None
            };
            let new_origin = st.origin_for(camera, n);
            let jump = (new_origin[0] - st.origin[0]).abs() >= ni || (new_origin[1] - st.origin[1]).abs() >= ni;
            if jump {
                // The cache is useless (teleport): redraw at once.
                let s = CascadeState::new(level, sun, camera, n);
                plan.draws.push(RegionDraw { layer, state: s, rect: self.full_rect(), slice: [1, 0], clear: true });
                plan.redraws.push((k, RedrawCause::Jump));
                self.front[k] = Some((layer, s));
                if self.redraw.is_some_and(|r| r.cascade == k) {
                    self.redraw = None;
                }
                continue;
            }
            if let Some(c) = cause {
                let wanted = CascadeState::new(level, sun, camera, n);
                let slices = self.desc.redraw_slices.max(casters.div_ceil(self.desc.casters_per_slice.max(1))).clamp(1, 64);
                match self.redraw {
                    None => {
                        self.redraw = Some(Redraw { cascade: k, state: wanted, done: 0, slices });
                        plan.redraws.push((k, c));
                    }
                    Some(r) if r.cascade == k && (r.state.level != level || r.state.lz.dot(sun).acos() > threshold) => {
                        // The target moved on before the redraw finished: restart.
                        self.redraw = Some(Redraw { cascade: k, state: wanted, done: 0, slices });
                        plan.redraws.push((k, c));
                    }
                    _ => {}
                }
            }
            // Scroll the front with its own mapping.
            for rect in scroll_rects(st.origin, new_origin, ni) {
                plan.draws.push(RegionDraw { layer, state: CascadeState { origin: new_origin, ..st }, rect, slice: [1, 0], clear: true });
            }
            st.origin = new_origin;
            self.front[k] = Some((layer, st));
        }
        if let Some(mut r) = self.redraw {
            plan.draws.push(RegionDraw { layer: self.spare, state: r.state, rect: self.full_rect(), slice: [r.slices, r.done], clear: r.done == 0 });
            r.done += 1;
            if r.done >= r.slices {
                let (old_layer, _) = self.front[r.cascade].expect("redraw of a cascade without a front");
                self.front[r.cascade] = Some((self.spare, r.state));
                self.spare = old_layer;
                self.redraw = None;
            } else {
                self.redraw = Some(r);
            }
        }
        plan.eval = self.front;
        plan.texels = plan.draws.iter().map(|d| ((d.rect[2] - d.rect[0]) * (d.rect[3] - d.rect[1])) as u64).sum();
        plan
    }
}

/// Rectangles of the new window (origin `new`) not covered by the old one (`old`), in
/// new-window texels. At most two (an x band and the rest of a y band).
pub fn scroll_rects(old: [i64; 2], new: [i64; 2], n: i64) -> Vec<[i64; 4]> {
    let (dx, dy) = (new[0] - old[0], new[1] - old[1]);
    let mut out = Vec::new();
    // x band: columns of the new window outside the old one.
    let (cx0, cx1) = if dx > 0 { (n - dx, n) } else { (0, -dx) };
    if dx != 0 {
        out.push([cx0, 0, cx1, n]);
    }
    if dy != 0 {
        let (ry0, ry1) = if dy > 0 { (n - dy, n) } else { (0, -dy) };
        // Columns not already in the x band.
        let (x0, x1) = if dx > 0 { (0, n - dx) } else if dx < 0 { (-dx, n) } else { (0, n) };
        if x1 > x0 {
            out.push([x0, ry0, x1, ry1]);
        }
    }
    out
}

/// Physical pieces of a window rectangle under toroidal addressing: (scissor
/// [x, y, w, h] in physical texels, shift added to window coordinates).
pub fn pieces(rect: [i64; 4], origin: [i64; 2], n: i64) -> Vec<([u32; 4], [f32; 2])> {
    let split = |a0: i64, a1: i64, phase: i64| -> Vec<(i64, i64, i64)> {
        // Returns (physical start, length, shift) runs.
        let mut v = Vec::new();
        let wrap = n - phase; // window coordinate where physical wraps to 0
        if a0 < wrap {
            let e = a1.min(wrap);
            v.push((a0 + phase, e - a0, phase));
        }
        if a1 > wrap {
            let s = a0.max(wrap);
            v.push((s + phase - n, a1 - s, phase - n));
        }
        v
    };
    let (px, py) = (origin[0].rem_euclid(n), origin[1].rem_euclid(n));
    let mut out = Vec::new();
    for (sx, wx, hx) in split(rect[0], rect[2], px) {
        for (sy, wy, hy) in split(rect[1], rect[3], py) {
            if wx > 0 && wy > 0 {
                out.push(([sx as u32, sy as u32, wx as u32, wy as u32], [hx as f32, hy as f32]));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------
// GPU layouts (must match shaders/sun_cascade.slang and shaders/sun_vis.slang)

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct RegionGpu {
    lx: [f32; 4],
    ly: [f32; 4],
    lz: [f32; 4],
    rect: [i32; 4],
    slice: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CullUniform {
    regions: [RegionGpu; MAX_REGIONS],
    counts: [u32; 4],
    excluded: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PieceGpu {
    shift: [f32; 4],
    region: [u32; 4],
    _pad: [u32; 56],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CascadeEvalGpu {
    lx: [f32; 4],
    ly: [f32; 4],
    lz: [f32; 4],
    info: [f32; 4],
    phase: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct HorizonDescGpu {
    origin: [f32; 4],
    axis_u: [f32; 4],
    axis_v: [f32; 4],
    up: [f32; 4],
    north: [f32; 4],
    slot: [u32; 4],
}

/// `SunUniform` in `shaders/sun_vis.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SunUniform {
    inv_view_proj: [[f32; 4]; 4],
    view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    view: [f32; 4],
    size: [u32; 4],
    counts: [u32; 4],
    flags: [u32; 4],
    bias: [f32; 4],
    contact: [f32; 4],
    contact2: [f32; 4],
    casc: [CascadeEvalGpu; 2],
    cloud_u: [f32; 4],
    cloud_v: [f32; 4],
    taps: [[f32; 4]; 64],
    disc: [[f32; 4]; 16],
    layer_state: [u32; 4],
    march: [u32; 4],
    march2: [f32; 4],
    sky: [u32; 4],
    bin_x: [f32; 4],
    bin_y: [f32; 4],
    page_bins: [[u32; 4]; PAGE_BINS],
}

/// Rings and octants of [`page_bins`] (`find_pages` in `shaders/sun_vis.slang`).
const PAGE_BIN_RINGS: usize = 32;
const PAGE_BIN_OCTANTS: usize = 8;
const PAGE_BINS: usize = PAGE_BIN_RINGS * PAGE_BIN_OCTANTS;
/// Terrain within this height of a page's own is found (Earth's relief, with room).
const PAGE_BIN_HEIGHT_M: f64 = 20_000.0;

/// Which horizon descriptors (bit `i` of 128) can cover a point, by its horizontal distance
/// from the camera (rings of half an octave from 32 m) and octant, so that a pixel tests a few
/// pages and not all of them. Conservative: every page is taken as the disc around it.
/// Also the two axes of the camera's horizontal plane that distance and octant refer to.
fn page_bins(camera: DVec3, pages: &[HorizonPageDesc]) -> (DVec3, DVec3, [[u32; 4]; PAGE_BINS]) {
    let up = pages.first().map_or(DVec3::Y, |p| p.up);
    let (x, y) = up.any_orthonormal_pair();
    let mut bins = [[0u32; 4]; PAGE_BINS];
    for (i, p) in pages.iter().enumerate().take(128) {
        // Steps of one texel from the dual basis in `axis_u`, `axis_v`.
        let (du, dv) = (p.axis_u / p.texel_m, p.axis_v / p.texel_m);
        let n = du.cross(dv);
        let (pu, pv) = (dv.cross(n) / n.length_squared(), n.cross(du) / n.length_squared());
        let (side, n) = (f64::from(p.side), n.normalize());
        let flat = |v: DVec3| DVec2::new(v.dot(x), v.dot(y));
        let c = flat(p.origin - camera + (pu + pv) * (0.5 * side));
        let r = [(0.5, 0.5), (0.5, -0.5)].iter().map(|(a, b)| flat((pu * *a + pv * *b) * side).length()).fold(0.0, f64::max)
            + flat(n).length() * PAGE_BIN_HEIGHT_M;
        // A hundredth of slack for the shader's f32 logarithm and octant tests.
        let (near, far) = ((c.length() - r) * 0.99 - 1.0, (c.length() + r) * 1.01 + 1.0);
        let half = if c.length() > r { (r / c.length()).asin() + 0.01 } else { std::f64::consts::PI };
        let ring = |d: f64| (2.0 * (d.max(1.0) / 32.0).log2()).floor().clamp(0.0, (PAGE_BIN_RINGS - 1) as f64) as usize;
        for oct in 0..PAGE_BIN_OCTANTS {
            let (sx, sy) = (if oct & 1 != 0 { -1.0 } else { 1.0 }, if oct & 2 != 0 { -1.0 } else { 1.0 });
            let a = std::f64::consts::FRAC_PI_8;
            let mid = if oct & 4 != 0 { DVec2::new(sx * a.sin(), sy * a.cos()) } else { DVec2::new(sx * a.cos(), sy * a.sin()) };
            if half + a >= std::f64::consts::PI || c.angle_to(mid).abs() <= half + a {
                for bin in bins[oct..].iter_mut().step_by(PAGE_BIN_OCTANTS).take(ring(far) + 1).skip(ring(near)) {
                    bin[i / 32] |= 1 << (i % 32);
                }
            }
        }
    }
    (x, y, bins)
}

/// `n` taps over the unit disc in point-symmetric pairs (t, -t) of a Vogel spiral of n/2
/// points (plus the centre when n is odd), weighted by the Sun's limb darkening at the
/// tap's radius, so a kernel of radius = penumbra half-width integrates the
/// limb-darkened disc. Symmetry puts the kernel's 50% point exactly on a straight edge
/// through its centre; a plain Vogel spiral is lopsided by a few percent of the radius
/// (gnomon tip at 10 deg: up to 1.1 cm across the light, 1.9 px).
pub fn disc_taps(n: usize) -> Vec<[f32; 4]> {
    let a = crate::horizon::limb_coeffs();
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let m = n / 2;
    let tap = |r: f64, t: f64| {
        let mu = (1.0 - r * r).max(0.0).sqrt();
        let w: f64 = (0..6).map(|k| a[k] * mu.powi(k as i32)).sum();
        [(r * t.cos()) as f32, (r * t.sin()) as f32, w as f32, 0.0]
    };
    let mut out: Vec<[f32; 4]> = (0..m)
        .flat_map(|i| {
            let r = ((i as f64 + 0.5) / m as f64).sqrt();
            let t = i as f64 * golden;
            [tap(r, t), tap(r, t + std::f64::consts::PI)]
        })
        .collect();
    if n % 2 == 1 {
        out.push(tap(0.0, 0.0));
    }
    out
}

// ---------------------------------------------------------------------------------
// Passes

/// State shared by the two passes and [`crate::Lighting`].
pub(crate) struct SunShared {
    pub desc: SunDesc,
    pub planner: Option<CascadePlanner>,
    pub plan: CascadePlan,
    pub caster_count: u32,
    /// Pieces this frame: (region index, piece index) per layer, in draw order.
    pub piece_draws: Vec<(u32, u32, [u32; 4], bool)>,
    pub uniform: wgpu::Buffer,
    pub cull_uniform: wgpu::Buffer,
    pub pieces: wgpu::Buffer,
    pub args: wgpu::Buffer,
    pub lists: wgpu::Buffer,
    pub horizon_descs: wgpu::Buffer,
    /// lighting-gi-0002's data page pool for the near-terrain march (`None`: off).
    pub height_pool: Option<HeightPool>,
    /// Bumped when `height_pool` changes (the pass rebuilds its bind group).
    pub pool_gen: u64,
    pub sampler: wgpu::Sampler,
    pub width: u32,
    pub height: u32,
    pub mode: LightingMode,
    pub world_seed: u64,
}

pub(crate) type SharedSun = Rc<RefCell<SunShared>>;

/// A data page pool (`horizon_gpu::HorizonGpu::pool`): pages, dir, hash table, mask.
#[derive(Clone, Debug)]
pub struct HeightPool {
    pub pages: wgpu::Buffer,
    pub dir: wgpu::Buffer,
    pub table: wgpu::Buffer,
    pub mask: u32,
}

const SUN_TARGETS: &[ColorTarget] = &[
    ColorTarget { id: LIGHT_SUN_VIS, clear: Some(wgpu::Color { r: 1.0, g: 0.0, b: 0.0, a: 0.0 }) },
    ColorTarget { id: LIGHT_RESOLVED_SCALE, clear: Some(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }) },
    // the far-field part of `lighting.sky` (lighting-gi-0010); open sky where not written
    ColorTarget { id: LIGHT_SKY_VIS, clear: Some(wgpu::Color { r: 0.5, g: 0.5, b: 1.0, a: 0.0 }) },
];

const READS_WITH_CASCADES: &[ResourceId] = &[
    VIS_DEPTH,
    VIS_BUFFER,
    CLUSTER_HEADERS,
    CLUSTER_VERTICES,
    CLUSTER_TRIANGLES,
    LIGHT_HORIZON_PAGES,
    LIGHTING_BLUE_NOISE,
    SUN_CASCADES,
    CLOUD_TRANSMITTANCE_INPUT,
];
const READS_NO_CASCADES: &[ResourceId] =
    &[VIS_DEPTH, LIGHT_HORIZON_PAGES, LIGHTING_BLUE_NOISE, SUN_CASCADES, CLOUD_TRANSMITTANCE_INPUT];

fn uniform_entry(binding: u32, vis: wgpu::ShaderStages, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(binding: u32, vis: wgpu::ShaderStages, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32, dim: wgpu::TextureViewDimension, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: dim,
            multisampled: false,
        },
        count: None,
    }
}

/// `lighting.sun_cascades`.
pub(crate) struct SunCascadesPass {
    shared: SharedSun,
    cull: wgpu::ComputePipeline,
    clear: wgpu::RenderPipeline,
    caster: wgpu::RenderPipeline,
    cull_layout: wgpu::BindGroupLayout,
    raster_layout: wgpu::BindGroupLayout,
    piece_bg: wgpu::BindGroup,
    layer_views: Vec<wgpu::TextureView>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl SunCascadesPass {
    pub(crate) fn new(gpu: &GpuContext, shared: SharedSun, cascades: &wgpu::Texture) -> Self {
        let d = &gpu.device;
        let m = gpu.shader_module("sun_cascade", crate::spirv::SUN_CASCADE);
        use wgpu::ShaderStages as S;
        let cull_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting.sun_cascades cull"),
            entries: &[
                uniform_entry(0, S::COMPUTE, false),
                storage_entry(1, S::COMPUTE, true),
                storage_entry(2, S::COMPUTE, true),
                storage_entry(5, S::COMPUTE, true),
                storage_entry(6, S::COMPUTE, false),
                storage_entry(7, S::COMPUTE, false),
            ],
        });
        let raster_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting.sun_cascades raster"),
            entries: &[
                uniform_entry(0, S::VERTEX, false),
                storage_entry(1, S::VERTEX, true),
                storage_entry(2, S::VERTEX, true),
                storage_entry(3, S::VERTEX, true),
                storage_entry(4, S::VERTEX, true),
                storage_entry(8, S::VERTEX, true),
            ],
        });
        let piece_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting.sun_cascades piece"),
            entries: &[uniform_entry(0, S::VERTEX, true)],
        });
        let cull_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun cull"),
            bind_group_layouts: &[Some(&cull_layout)],
            immediate_size: 0,
        });
        let raster_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun raster"),
            bind_group_layouts: &[Some(&raster_layout), Some(&piece_layout)],
            immediate_size: 0,
        });
        let clear_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun clear"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let cull = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("lighting.sun cs_cull"),
            layout: Some(&cull_pl),
            module: &m,
            entry_point: Some("cs_cull"),
            compilation_options: Default::default(),
            cache: None,
        });
        let depth_pipe = |label, layout: &wgpu::PipelineLayout, entry, compare| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: &m, entry_point: Some(entry), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let clear = depth_pipe("lighting.sun clear", &clear_pl, "vs_clear", wgpu::CompareFunction::Always);
        let caster = depth_pipe("lighting.sun casters", &raster_pl, "vs_caster", wgpu::CompareFunction::LessEqual);
        let s = shared.borrow();
        let piece_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting.sun piece"),
            layout: &piece_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &s.pieces,
                    offset: 0,
                    size: std::num::NonZeroU64::new(32),
                }),
            }],
        });
        drop(s);
        let layer_views = (0..CASCADE_LAYERS)
            .map(|l| {
                cascades.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("lighting.sun_cascades layer"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: l,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self { shared, cull, clear, caster, cull_layout, raster_layout, piece_bg, layer_views, bind: None }
    }
}

impl Pass for SunCascadesPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "lighting.sun_cascades",
            kind: PassKind::Copy,
            // vis.depth is not used: it keeps this pass next to `lighting.sun` (one span).
            reads: &[VIS_DEPTH, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, CULL_CANDIDATES],
            writes: &[SUN_CASCADES],
            // Opens its own passes on the encoder: 1 cull dispatch, 2 draws per piece.
            max_dispatches: 1 + 2 * MAX_PIECES as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.plan.draws.is_empty() {
            return;
        }
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let e = |binding, id| wgpu::BindGroupEntry { binding, resource: r.binding(id) };
            fn b(binding: u32, buf: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
                wgpu::BindGroupEntry { binding, resource: buf.as_entire_binding() }
            }
            let cull_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lighting.sun cull"),
                layout: &self.cull_layout,
                entries: &[
                    b(0, &s.cull_uniform),
                    e(1, FRAME_ANCHORS),
                    e(2, CLUSTER_HEADERS),
                    e(5, CULL_CANDIDATES),
                    b(6, &s.lists),
                    b(7, &s.args),
                ],
            });
            let raster_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lighting.sun raster"),
                layout: &self.raster_layout,
                entries: &[
                    b(0, &s.cull_uniform),
                    e(1, FRAME_ANCHORS),
                    e(2, CLUSTER_HEADERS),
                    e(3, CLUSTER_VERTICES),
                    e(4, CLUSTER_TRIANGLES),
                    b(8, &s.lists),
                ],
            });
            self.bind = Some((ctx.generation, cull_bg, raster_bg));
        }
        let (_, cull_bg, raster_bg) = self.bind.as_ref().unwrap();
        let enc = ctx.encoder();
        if s.caster_count > 0 {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("lighting.sun cull"), timestamp_writes: None });
            cp.set_pipeline(&self.cull);
            cp.set_bind_group(0, cull_bg, &[]);
            cp.dispatch_workgroups(s.caster_count.div_ceil(64), 1, 1);
        }
        for layer in 0..CASCADE_LAYERS {
            let draws: Vec<&(u32, u32, [u32; 4], bool)> = s.piece_draws.iter().filter(|p| s.plan.draws[p.0 as usize].layer == layer).collect();
            if draws.is_empty() {
                continue;
            }
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lighting.sun cascade"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.layer_views[layer as usize],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for &&(region, piece, sc, clear) in &draws {
                rp.set_scissor_rect(sc[0], sc[1], sc[2], sc[3]);
                if clear {
                    rp.set_pipeline(&self.clear);
                    rp.draw(0..3, 0..1);
                }
                rp.set_pipeline(&self.caster);
                rp.set_bind_group(0, raster_bg, &[]);
                rp.set_bind_group(1, &self.piece_bg, &[(piece as u64 * PIECE_STRIDE) as u32]);
                rp.draw_indirect(&s.args, region as u64 * 16);
            }
        }
    }
}

/// `lighting.sun`: the per-pixel evaluation.
pub(crate) struct SunPass {
    shared: SharedSun,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    with_cascades: bool,
    dummy: DummyInputs,
    bind: Option<((u64, u64), wgpu::BindGroup)>,
}

/// Bound in place of the cluster pools and `vis.buffer` when cascades are off.
struct DummyInputs {
    buffer: wgpu::Buffer,
}

impl SunPass {
    pub(crate) fn new(gpu: &GpuContext, shared: SharedSun) -> Self {
        let d = &gpu.device;
        let m = gpu.shader_module("sun_vis", &crate::spv("sun_vis", crate::spirv::SUN_VIS));
        use wgpu::ShaderStages as S;
        use wgpu::TextureViewDimension as V;
        let f = S::FRAGMENT;
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting.sun"),
            entries: &[
                uniform_entry(0, f, false),
                texture_entry(1, V::D2, false),
                storage_entry(2, f, true),
                storage_entry(3, f, true),
                storage_entry(4, f, true),
                storage_entry(5, f, true),
                texture_entry(6, V::D2Array, false),
                storage_entry(7, f, true),
                storage_entry(8, f, true),
                texture_entry(9, V::D2, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: f,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_entry(11, f, true),
                storage_entry(12, f, true),
                storage_entry(13, f, true),
                storage_entry(14, f, true),
            ],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lighting.sun"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lighting.sun"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &m, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("fs_sun"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::TextureFormat::R16Float.into()),
                    Some(wgpu::TextureFormat::R16Float.into()),
                    Some(wgpu::TextureFormat::Rgba8Unorm.into()),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting.sun dummy"),
            size: 256,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let with_cascades = shared.borrow().desc.cascades.is_some();
        Self { shared, pipeline, layout, with_cascades, dummy: DummyInputs { buffer }, bind: None }
    }
}

impl Pass for SunPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "lighting.sun",
            kind: PassKind::Raster(RasterTargets { color: SUN_TARGETS, depth: None }),
            reads: if self.with_cascades { READS_WITH_CASCADES } else { READS_NO_CASCADES },
            writes: &[LIGHT_KEY],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let key = (ctx.generation, self.shared.borrow().pool_gen);
        if self.bind.as_ref().is_none_or(|b| b.0 != key) {
            let s = self.shared.borrow();
            let dummy = self.dummy.buffer.as_entire_binding();
            let hp = |f: fn(&HeightPool) -> &wgpu::Buffer| s.height_pool.as_ref().map_or(dummy.clone(), |h| f(h).as_entire_binding());
            let pool = |id| if self.with_cascades { r.binding(id) } else { dummy.clone() };
            let cascades = r.texture(SUN_CASCADES).create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                aspect: wgpu::TextureAspect::DepthOnly,
                ..Default::default()
            });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lighting.sun"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: s.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(r.view(VIS_DEPTH)) },
                    wgpu::BindGroupEntry { binding: 2, resource: pool(VIS_BUFFER) },
                    wgpu::BindGroupEntry { binding: 3, resource: pool(CLUSTER_HEADERS) },
                    wgpu::BindGroupEntry { binding: 4, resource: pool(CLUSTER_VERTICES) },
                    wgpu::BindGroupEntry { binding: 5, resource: pool(CLUSTER_TRIANGLES) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&cascades) },
                    wgpu::BindGroupEntry { binding: 7, resource: r.binding(LIGHT_HORIZON_PAGES) },
                    wgpu::BindGroupEntry { binding: 8, resource: s.horizon_descs.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(r.view(CLOUD_TRANSMITTANCE_INPUT)) },
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::Sampler(&s.sampler) },
                    wgpu::BindGroupEntry { binding: 11, resource: r.binding(LIGHTING_BLUE_NOISE) },
                    wgpu::BindGroupEntry { binding: 12, resource: hp(|h| &h.pages) },
                    wgpu::BindGroupEntry { binding: 13, resource: hp(|h| &h.dir) },
                    wgpu::BindGroupEntry { binding: 14, resource: hp(|h| &h.table) },
                ],
            });
            self.bind = Some((key, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut p = ctx.raster();
        p.set_pipeline(&self.pipeline);
        p.set_bind_group(0, bg, &[]);
        p.draw(0..3, 0..1);
    }
}

/// Creates the sun pass resources and state (called by `add_lighting`).
pub(crate) fn create(
    graph: &mut stw_render_core::FrameGraph,
    gpu: &GpuContext,
    desc: &SunDesc,
    width: u32,
    height: u32,
    mode: LightingMode,
    world_seed: u64,
) -> (SharedSun, Vec<Box<dyn Pass>>) {
    let d = &gpu.device;
    let buf = |label: &'static str, size: u64, usage: wgpu::BufferUsages| {
        d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage, mapped_at_creation: false })
    };
    use wgpu::BufferUsages as U;
    let n = desc.cascades.map_or(1, |c| c.resolution);
    let layers = if desc.cascades.is_some() { CASCADE_LAYERS } else { 1 };
    let cascades = d.create_texture(&wgpu::TextureDescriptor {
        label: Some("lighting.sun_cascades"),
        size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let cap = desc.cascades.map_or(1, |c| c.max_casters_per_region) as u64;
    let shared = Rc::new(RefCell::new(SunShared {
        desc: *desc,
        planner: desc.cascades.map(CascadePlanner::new),
        plan: CascadePlan::default(),
        caster_count: 0,
        piece_draws: Vec::new(),
        uniform: buf("lighting.sun uniform", size_of::<SunUniform>() as u64, U::UNIFORM | U::COPY_DST),
        cull_uniform: buf("lighting.sun cull uniform", size_of::<CullUniform>() as u64, U::UNIFORM | U::COPY_DST),
        pieces: buf("lighting.sun pieces", MAX_PIECES as u64 * PIECE_STRIDE, U::UNIFORM | U::COPY_DST),
        args: buf("lighting.sun args", MAX_REGIONS as u64 * 16, U::STORAGE | U::INDIRECT | U::COPY_DST),
        lists: buf("lighting.sun lists", MAX_REGIONS as u64 * cap * 4, U::STORAGE),
        horizon_descs: buf(
            "lighting.sun horizon descs",
            desc.max_horizon_descs.max(1) as u64 * size_of::<HorizonDescGpu>() as u64,
            U::STORAGE | U::COPY_DST,
        ),
        height_pool: None,
        pool_gen: 0,
        sampler: d.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lighting.sun cloud"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        }),
        width,
        height,
        mode,
        world_seed,
    }));
    let mut passes: Vec<Box<dyn Pass>> = Vec::new();
    if desc.cascades.is_some() {
        passes.push(Box::new(SunCascadesPass::new(gpu, shared.clone(), &cascades)));
    }
    graph.import_texture(SUN_CASCADES, cascades);
    graph.import_texture(CLOUD_TRANSMITTANCE_INPUT, white_cloud_map(gpu));
    passes.push(Box::new(SunPass::new(gpu, shared.clone())));
    graph.set_timing_group("lighting.sun_cascades", "lighting.sun");
    (shared, passes)
}

/// The 1 x 1 cloud transmittance map of 1.0 (clear sky).
pub fn white_cloud_map(gpu: &GpuContext) -> wgpu::Texture {
    cloud_map(gpu, 1, &[1.0])
}

/// An `n` x `n` R16Float cloud transmittance map (rows from `axis_v` -half to +half).
pub fn cloud_map(gpu: &GpuContext, n: u32, transmittance: &[f32]) -> wgpu::Texture {
    assert_eq!(transmittance.len(), (n * n) as usize);
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lighting.cloud_transmittance_input"),
        size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let half: Vec<u16> = transmittance.iter().map(|x| crate::f16_bits(*x)).collect();
    let rb = (n * 2).next_multiple_of(256);
    let mut rows = vec![0u8; (rb * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let o = (y * rb + 2 * x) as usize;
            rows[o..o + 2].copy_from_slice(&half[(y * n + x) as usize].to_le_bytes());
        }
    }
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &rows,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rb), rows_per_image: Some(n) },
        wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
    );
    t
}

impl SunShared {
    /// Plans the cascades and writes every uniform for the next frame. Returns the plan.
    pub(crate) fn write_frame(&mut self, gpu: &GpuContext, f: &SunFrame) -> CascadePlan {
        let q = &gpu.queue;
        let sun = f.sun_dir.normalize();
        // Camera-relative frame = world frame translated: directions are shared.
        let sun_rel = sun.as_vec3();
        let mut regions = [RegionGpu::zeroed(); MAX_REGIONS];
        let mut piece_data = vec![PieceGpu::zeroed(); MAX_PIECES];
        self.piece_draws.clear();
        self.caster_count = f.caster_count;
        let mut casc = [CascadeEvalGpu::zeroed(); 2];
        if let Some(planner) = self.planner.as_mut() {
            let n = planner.desc.resolution;
            let plan = planner.plan(f.camera, sun, f.height_above_ground, f.caster_count, self.mode);
            assert!(plan.draws.len() <= MAX_REGIONS, "{} cascade regions over {MAX_REGIONS}", plan.draws.len());
            let mut np = 0usize;
            for (i, d) in plan.draws.iter().enumerate() {
                let m = d.state.mapping(f.camera);
                regions[i] = RegionGpu {
                    lx: m[0],
                    ly: m[1],
                    lz: m[2],
                    rect: [d.rect[0] as i32, d.rect[1] as i32, d.rect[2] as i32, d.rect[3] as i32],
                    slice: [d.slice[0], d.slice[1], 0, 0],
                };
                for (sc, shift) in pieces(d.rect, d.state.origin, n as i64) {
                    assert!(np < MAX_PIECES, "cascade pieces over {MAX_PIECES}");
                    piece_data[np].shift = [shift[0], shift[1], 1.0 / n as f32, 0.0];
                    piece_data[np].region = [i as u32, 0, 0, 0];
                    self.piece_draws.push((i as u32, np as u32, sc, d.clear));
                    np += 1;
                }
            }
            for (k, e) in plan.eval.iter().enumerate() {
                if let Some((layer, st)) = e {
                    let m = st.mapping(f.camera);
                    casc[k] = CascadeEvalGpu {
                        lx: m[0],
                        ly: m[1],
                        lz: m[2],
                        info: [st.texel as f32, (2.0 * DEPTH_HALF_RANGE_M) as f32, 1.0, *layer as f32],
                        phase: [
                            st.origin[0].rem_euclid(n as i64) as f32,
                            st.origin[1].rem_euclid(n as i64) as f32,
                            n as f32,
                            self.desc.params.fade_fraction,
                        ],
                    };
                }
            }
            let cu = CullUniform {
                regions,
                counts: [f.caster_count, plan.draws.len() as u32, planner.desc.max_casters_per_region, 0],
                excluded: [planner.desc.excluded_layers as u32, (planner.desc.excluded_layers >> 32) as u32, 0, 0],
            };
            q.write_buffer(&self.cull_uniform, 0, bytemuck::bytes_of(&cu));
            q.write_buffer(&self.pieces, 0, bytemuck::cast_slice(&piece_data));
            let args: Vec<u32> = (0..MAX_REGIONS).flat_map(|_| [stw_render_core::vis::MAX_TRIANGLES * 3, 0, 0, 0]).collect();
            q.write_buffer(&self.args, 0, bytemuck::cast_slice(&args));
            self.plan = plan;
        }
        // Horizon descriptors, camera-relative.
        let nh = f.horizon_pages.len().min(self.desc.max_horizon_descs as usize);
        let v4 = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        let descs: Vec<HorizonDescGpu> = f.horizon_pages[..nh]
            .iter()
            .map(|h| HorizonDescGpu {
                origin: v4(h.origin - f.camera, (1.0 / h.texel_m) as f32),
                axis_u: v4(h.axis_u, h.texel_m as f32),
                axis_v: v4(h.axis_v, h.side as f32),
                up: v4(h.up, h.curvature as f32),
                north: v4(h.north, h.fade),
                slot: h.page.map_or([h.slot, (h.near_from_coarser as u32) << 16, 0, 0], |g| {
                    [h.slot, g.level as u32 | (g.face as u32) << 8 | (h.near_from_coarser as u32) << 16, g.pi, g.pj]
                }),
            })
            .collect();
        if !descs.is_empty() {
            q.write_buffer(&self.horizon_descs, 0, bytemuck::cast_slice(&descs));
        }
        let (bin_x, bin_y, page_bins) = page_bins(f.camera, &f.horizon_pages[..nh]);
        let p = &self.desc.params;
        let taps = match self.mode {
            LightingMode::Live => p.live_taps,
            LightingMode::HistoryFree { .. } => p.history_free_taps,
        };
        let (npcf, nblk) = (taps[0].min(PCF_TAP_CAP as u32), taps[1].min(BLOCKER_TAP_CAP as u32));
        let mut tap_arr = [[0f32; 4]; 64];
        for (i, t) in disc_taps(npcf as usize).into_iter().enumerate() {
            tap_arr[i] = t;
        }
        for (i, t) in disc_taps(nblk as usize).into_iter().enumerate() {
            tap_arr[PCF_TAP_CAP + i] = t;
        }
        let table = crate::horizon::disc_table(64);
        let mut disc = [[0f32; 4]; 16];
        for (i, v) in table.iter().enumerate() {
            disc[i / 4][i % 4] = *v;
        }
        let (cloud_u, cloud_v) = f.cloud.map_or(([0.0; 4], [0.0; 4]), |c| {
            let o = f.camera - c.centre;
            let s = 1.0 / (2.0 * c.half_m);
            let au = c.axis_u * s;
            let av = c.axis_v * s;
            ([au.x as f32, au.y as f32, au.z as f32, (0.5 + o.dot(au)) as f32], [av.x as f32, av.y as f32, av.z as f32, (0.5 + o.dot(av)) as f32])
        });
        let (mode, _) = match self.mode {
            LightingMode::Live => (0u32, 1u32),
            LightingMode::HistoryFree { spp } => (1, spp),
        };
        let radius = f.angular_radius;
        let rad_per_px = 2.0 * (fov_y_from(f.view_proj) * 0.5).tan() / self.height as f32;
        let u = SunUniform {
            inv_view_proj: f.view_proj.inverse().to_cols_array_2d(),
            view_proj: f.view_proj.to_cols_array_2d(),
            sun: [sun_rel.x, sun_rel.y, sun_rel.z, radius as f32],
            view: [rad_per_px, p.contact_max_m, p.contact_max_px, radius.tan() as f32],
            size: [self.width, self.height, mode, f.frame_index],
            counts: [npcf, nblk, taps[2], nh as u32],
            flags: [self.planner.is_some() as u32, self.planner.is_some() as u32, f.cloud.is_some() as u32, f.debug as u32],
            bias: [p.normal_offset_texels, p.depth_bias_texels, p.max_kernel_texels, p.blocker_search_m],
            contact: [p.contact_min_thickness_m, p.contact_thickness_per_m, p.contact_start_px, p.contact_eps_px],
            contact2: [p.contact_thickness_px, taps[3].max(1) as f32, p.contact_step_px, 0.0],
            casc,
            cloud_u,
            cloud_v,
            taps: tap_arr,
            disc,
            layer_state: crate::samples::layer_seed(self.world_seed).state,
            march: [
                self.height_pool.as_ref().map_or(0, |h| h.mask),
                p.near_steps,
                p.near_max_levels,
                (self.height_pool.is_some() && p.near_steps > 0) as u32,
            ],
            march2: [p.near_footprint, p.near_range_texels, p.near_start_cells, p.near_start_footprints],
            sky: [p.sky_from_horizon as u32, p.sky_near_steps, 0, 0],
            bin_x: v4(bin_x, 0.0),
            bin_y: v4(bin_y, 0.0),
            page_bins,
        };
        q.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        self.plan.clone()
    }
}

/// Vertical field of view of a perspective view-projection (any view rotation):
/// the projection's y scale is the length of the matrix's second row's xyz.
fn fov_y_from(view_proj: Mat4) -> f32 {
    let row1 = view_proj.row(1).truncate();
    2.0 * (1.0 / row1.length()).atan()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every point a page covers finds that page in its bin, and a bin holds few pages.
    #[test]
    fn page_bins_miss_no_page() {
        // A clipmap of six levels of 3 x 3 pages on a sphere, and finer pages far away.
        const R: f64 = 6_371_000.0;
        let camera = DVec3::new(0.3, -0.5, 0.81).normalize() * (R + 1500.0);
        let up = camera.normalize();
        let (e, n) = up.any_orthonormal_pair();
        let page = |cx: f64, cy: f64, size: f64| {
            let up = (up * R + e * cx + n * cy).normalize();
            let (u, v) = (e.reject_from(up).normalize(), (n + e * 0.2).reject_from(up).normalize()); // skewed texels
            let texel = size / 64.0;
            let d = 1.0 - u.dot(v).powi(2);
            HorizonPageDesc {
                origin: up * (R + 1300.0) - (u + v) * (0.5 * size),
                axis_u: (u - v * u.dot(v)) / d,
                axis_v: (v - u * u.dot(v)) / d,
                up,
                north: v,
                texel_m: texel,
                side: 64,
                slot: 0,
                curvature: 1.0 / R,
                page: None,
                fade: 1.0,
                near_from_coarser: false,
            }
        };
        let mut pages: Vec<HorizonPageDesc> = (0..40).map(|i| page(3000.0 + 300.0 * f64::from(i % 8), -9000.0 + 300.0 * f64::from(i / 8), 300.0)).collect();
        for l in 0..6 {
            let s = 2400.0 * f64::from(1 << l);
            pages.extend((0..9).map(|k| page((f64::from(k % 3) - 0.8) * s, (f64::from(k / 3) - 1.3) * s, s)));
        }
        let (x, y, bins) = page_bins(camera, &pages);
        let (mut tests, mut points) = (0u32, 0u32);
        for (i, p) in pages.iter().enumerate() {
            let n = p.axis_u.cross(p.axis_v);
            let (pu, pv) = (p.axis_v.cross(n) / n.length_squared(), n.cross(p.axis_u) / n.length_squared());
            for k in 0..500u32 {
                let h = stw_procgen_core::seed::pcg4d([i as u32, k, 7, 9]).map(|v| f64::from(v) / f64::from(u32::MAX));
                let q = p.origin + (pu * h[0] + pv * h[1]) * (p.texel_m * 64.0) + p.up * (h[2] * 5000.0 - 2500.0) - camera;
                let (qx, qy) = (q.dot(x) as f32, q.dot(y) as f32);
                let ring = ((qx * qx + qy * qy).max(1.0).log2() - 10.0).clamp(0.0, 31.0) as usize;
                let oct = usize::from(qx < 0.0) + 2 * usize::from(qy < 0.0) + 4 * usize::from(qx.abs() < qy.abs());
                let b = bins[ring * PAGE_BIN_OCTANTS + oct];
                assert!(b[i / 32] >> (i % 32) & 1 == 1, "page {i} point {k}");
                tests += b.iter().map(|w| w.count_ones()).sum::<u32>();
                points += 1;
            }
        }
        let mean = f64::from(tests) / f64::from(points);
        assert!(mean < 0.5 * pages.len() as f64, "{mean} pages per bin of {}", pages.len());
        println!("{mean:.1} of {} pages per bin", pages.len());
    }


    fn planner() -> CascadePlanner {
        CascadePlanner::new(CascadeDesc { resolution: 256, k0: 4.0, ..Default::default() })
    }

    #[test]
    fn scroll_rects_cover_exactly_the_new_texels() {
        let n = 16i64;
        for (dx, dy) in [(3, 0), (-2, 0), (0, 5), (0, -1), (4, -3), (-5, 6), (0, 0)] {
            let old = [100, -40];
            let new = [old[0] + dx, old[1] + dy];
            let rects = scroll_rects(old, new, n);
            let mut count = vec![0u8; (n * n) as usize];
            for r in &rects {
                for y in r[1]..r[3] {
                    for x in r[0]..r[2] {
                        count[(y * n + x) as usize] += 1;
                    }
                }
            }
            for y in 0..n {
                for x in 0..n {
                    let (wx, wy) = (x + new[0], y + new[1]);
                    let was = wx >= old[0] && wx < old[0] + n && wy >= old[1] && wy < old[1] + n;
                    assert_eq!(count[(y * n + x) as usize], (!was) as u8, "d=({dx},{dy}) texel ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn pieces_tile_the_rect_in_physical_space() {
        let n = 16i64;
        for origin in [[0, 0], [5, 11], [-3, 17], [15, 15]] {
            for rect in [[0, 0, 16, 16], [3, 2, 9, 16], [12, 0, 16, 4], [0, 12, 16, 16]] {
                let mut hit = vec![0u8; (n * n) as usize];
                for (sc, shift) in pieces(rect, origin, n) {
                    for y in sc[1]..sc[1] + sc[3] {
                        for x in sc[0]..sc[0] + sc[2] {
                            hit[(y as i64 * n + x as i64) as usize] += 1;
                            // The window texel that maps here must be inside the rect.
                            let wx = x as f32 - shift[0];
                            let wy = y as f32 - shift[1];
                            assert!(wx >= rect[0] as f32 && wx < rect[2] as f32 && wy >= rect[1] as f32 && wy < rect[3] as f32);
                        }
                    }
                }
                let want = ((rect[2] - rect[0]) * (rect[3] - rect[1])) as usize;
                assert_eq!(hit.iter().filter(|&&h| h == 1).count(), want);
                assert!(hit.iter().all(|&h| h <= 1));
            }
        }
    }

    #[test]
    fn extent_hysteresis_and_power_of_two() {
        let p = planner();
        // k0 = 4: d = 100 wants 400 m -> level 9 (512 m).
        assert_eq!(p.level(0, 100.0, None), 9);
        // Keeps 9 down to 0.4 x 512 = 204.8 m wanted (d = 51.2).
        assert_eq!(p.level(0, 60.0, Some(9)), 9);
        assert_eq!(p.level(0, 50.0, Some(9)), 8);
        // Minimum half-width 16 m.
        assert_eq!(p.level(0, 0.5, None), 4);
        // Cascade 1 = 16 x cascade 0.
        assert_eq!(p.level(1, 100.0, None), 13);
    }

    #[test]
    fn steady_flight_scrolls_and_redraws_are_time_sliced() {
        let mut p = planner();
        let sun = DVec3::new(0.3, 0.8, 0.52).normalize();
        let mut cam = DVec3::new(1000.0, 100.0, -5000.0);
        let first = p.plan(cam, sun, 100.0, 0, LightingMode::Live);
        assert_eq!(first.redraws.len(), 2);
        for _ in 0..50 {
            cam.z -= 4.47;
            let plan = p.plan(cam, sun, 100.0, 0, LightingMode::Live);
            assert!(plan.redraws.is_empty());
            assert!(plan.draws.len() <= 4);
            assert!(plan.eval.iter().all(|e| e.is_some()));
        }
        // Climb: cascade 0 extent changes -> 4-slice redraw into the spare layer (0 casters:
        // the minimum slice count).
        let front0 = p.front[0].unwrap().0;
        let plan = p.plan(cam, sun, 300.0, 0, LightingMode::Live);
        assert_eq!(plan.redraws[0].1, RedrawCause::Extent);
        for i in 0..3 {
            assert_eq!(p.front[0].unwrap().0, front0, "front kept during slice {i}");
            p.plan(cam, sun, 300.0, 0, LightingMode::Live);
        }
        assert_ne!(p.front[0].unwrap().0, front0, "swapped after 4 slices");
        assert!(p.redraw.is_some() || p.front[1].is_some());
    }

    #[test]
    fn history_free_plan_is_a_pure_function() {
        let mut a = planner();
        let mut b = planner();
        let sun = DVec3::new(0.0, 0.5, 0.866);
        let cam = DVec3::new(10.0, 20.0, 30.0);
        a.plan(DVec3::new(500.0, 0.0, 0.0), sun, 40.0, 0, LightingMode::Live);
        let pa = a.plan(cam, sun, 25.0, 0, LightingMode::HistoryFree { spp: 64 });
        let pb = b.plan(cam, sun, 25.0, 0, LightingMode::HistoryFree { spp: 64 });
        assert_eq!(pa.draws, pb.draws);
    }

    #[test]
    fn mapping_puts_the_camera_at_the_window_centre() {
        let st = CascadeState::new(9, DVec3::new(0.2, 0.9, 0.3), DVec3::new(6.4e6, 1.2e5, -3.3e5), 2048);
        let m = st.mapping(DVec3::new(6.4e6, 1.2e5, -3.3e5));
        assert!((m[0][3] - 1024.0).abs() <= 1.0 && (m[1][3] - 1024.0).abs() <= 1.0);
        assert!((m[2][3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn refraction_at_the_horizon_is_about_34_arcmin() {
        // Saemundsson takes the true altitude: 29.0' at true 0 deg (Meeus eq. 16.4), and
        // about 34' at true -0.57 deg, i.e. for a body on the apparent horizon.
        let r0 = refraction(0.0, 0.0).to_degrees() * 60.0;
        assert!((r0 - 29.0).abs() < 0.5, "{r0}");
        let r = refraction((-0.57f64).to_radians(), 0.0).to_degrees() * 60.0;
        assert!((r - 34.0).abs() < 1.0, "{r}");
        assert_eq!(refraction(0.1, 2e5), 0.0);
    }

    #[test]
    fn limb_weights_fall_to_the_edge() {
        let t = disc_taps(48);
        assert!(t[0][2] > t[47][2]);
        assert!(t.iter().all(|v| (v[0] * v[0] + v[1] * v[1]) <= 1.0));
    }

    #[test]
    fn taps_are_point_symmetric_pairs() {
        for n in [12usize, 16, 48, 256] {
            let t = disc_taps(n);
            assert_eq!(t.len(), n);
            for p in t.chunks(2) {
                assert!((p[0][0] + p[1][0]).abs() < 1e-6 && (p[0][1] + p[1][1]).abs() < 1e-6 && p[0][2] == p[1][2]);
            }
            // A straight edge through the centre splits the weight exactly in half.
            for ang in [0.1f32, 0.7, 1.3, 2.9] {
                let (c, s) = (ang.cos(), ang.sin());
                let (mut lo, mut all) = (0.0, 0.0);
                for v in &t {
                    let d = v[0] * c + v[1] * s;
                    if d < 0.0 {
                        lo += v[2];
                    }
                    all += v[2];
                }
                assert!((lo / all - 0.5).abs() < 1e-5, "{n} {ang} {}", lo / all);
            }
        }
    }
}
