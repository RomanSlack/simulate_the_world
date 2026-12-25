//! The cloud passes in render-core's frame graph (clouds-0006, spec "Outputs" and
//! "Fly-through at speed"; clouds-0010 added `clouds.bake`, the density clipmap of
//! [`crate::clipmap`] that the march samples): `clouds.march` (half resolution, near segment plus far segment),
//! `clouds.reconstruct` (temporal accumulation of the far segment, near merge, aerial
//! perspective through the atmosphere's published functions) and `clouds.composite`
//! (depth-aware upsample, `color = color x T + L` over `color.hdr` after
//! `atmosphere.composite`). Spike S9's measured configuration: 3 sun samples, at most 24
//! near and 32 far steps, history blend 0.1.
//!
//! Wiring (an app or bench):
//! ```text
//! pass::import_clouds(&mut graph, gpu, w, h);   // also the clipmap texture
//! let clouds = pass::shared_state(field, noise, CloudParams::default());
//! for p in pass::cloud_passes(gpu, clouds.clone()) { graph.add_pass(p) }   // after atmosphere.composite
//! // per frame: clouds.lock().unwrap().frame = CloudFrameInput { .. };
//! ```

use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec3, DVec4};
use stw_atmosphere::sky_pass::{consumer_bind_group, consumer_layout};
use stw_planet_shape::ellipsoid::WGS84;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::clipmap::{self, ClipSettings, Clipmap};
use crate::density::CloudParams;
use crate::field::CloudField;
use crate::noise::CloudNoise;
use crate::snapshot::CloudColumn;

pub const BAKE_PASS: &str = "clouds.bake";
pub const MARCH_PASS: &str = "clouds.march";
pub const RECONSTRUCT_PASS: &str = "clouds.reconstruct";
pub const COMPOSITE_PASS: &str = "clouds.composite";
/// Timing group of the three passes (`pass.clouds` in the spec's metrics).
pub const TIMING_GROUP: &str = "clouds";
/// Budget lines (spec "Budgets", proposed per band): camera above 1 km / at or below.
pub const BUDGET_MS_ABOVE_1KM: f64 = 1.5;
pub const BUDGET_MS_BELOW_1KM: f64 = 0.6;

/// Contract outputs (spec "Outputs"): rgb cloud radiance with aerial perspective x
/// `pre_exposure`, a = cloud transmittance; and the transmittance-weighted mean cloud
/// distance (m, 1e30 where clear). Both at render resolution / 2, after `clouds.reconstruct`.
pub const RADIANCE: ResourceId = ResourceId::Shared("clouds.radiance");
pub const DEPTH: ResourceId = ResourceId::Shared("clouds.depth");
/// Internal: march outputs (far segment, near segment, depths and ray limit).
pub const MARCH_FAR: ResourceId = ResourceId::Shared("clouds.march_far");
pub const MARCH_NEAR: ResourceId = ResourceId::Shared("clouds.march_near");
pub const MARCH_AUX: ResourceId = ResourceId::Shared("clouds.march_aux");
pub const MARCH_FDEPTH: ResourceId = ResourceId::Shared("clouds.march_fdepth");
/// Internal: the baked density clipmap (`clouds.bake` writes, `clouds.march` samples).
pub const CLIPMAP: ResourceId = ResourceId::Shared("clouds.clipmap");
pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const VIS_DEPTH: ResourceId = ResourceId::Shared("vis.depth");

pub mod spirv {
    pub const BAKE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bake.spv"));
    pub const MARCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/march.spv"));
    pub const RECONSTRUCT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reconstruct.spv"));
    pub const COMPOSITE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/composite.spv"));
    pub const FIELD_PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/field_probe.spv"));
    /// Baked-vs-direct probe (clouds_bench parity --baked).
    pub const CLIP_PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/clip_probe.spv"));
    /// clouds_bench glue (resolve stand-in, non-finite counter); never used by the engine.
    pub const BENCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bench.spv"));
    /// `clouds.shadow` (clouds-0016).
    pub const SHADOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shadow.spv"));
}

/// March resolution for a render size (half per axis, rounded up).
pub fn march_size(w: u32, h: u32) -> (u32, u32) {
    (w.div_ceil(2), h.div_ceil(2))
}

/// Creates the march (half resolution) and result (render resolution) textures and imports them into `graph`.
pub fn import_clouds(graph: &mut FrameGraph, gpu: &GpuContext, w: u32, h: u32) {
    graph.import_texture(crate::shadow::SUN_TRANSMITTANCE, crate::shadow::create_texture(gpu));
    let (mw, mh) = march_size(w, h);
    let tex = |id: ResourceId, format, width, height| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(id.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    use wgpu::TextureFormat as F;
    graph.import_texture(MARCH_FAR, tex(MARCH_FAR, F::Rgba16Float, mw, mh));
    graph.import_texture(MARCH_NEAR, tex(MARCH_NEAR, F::Rgba16Float, mw, mh));
    graph.import_texture(MARCH_AUX, tex(MARCH_AUX, F::Rgba32Float, mw, mh));
    graph.import_texture(MARCH_FDEPTH, tex(MARCH_FDEPTH, F::R32Float, mw, mh));
    graph.import_texture(RADIANCE, tex(RADIANCE, F::Rgba16Float, w, h));
    graph.import_texture(DEPTH, tex(DEPTH, F::R32Float, w, h));
    graph.import_texture(CLIPMAP, clipmap::create_texture(gpu));
}

/// How the march uses history (bench and reference renders; the engine uses `Temporal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarchMode {
    /// The spec scheme: near segment every frame, far segment accumulated.
    Temporal,
    /// Converged reference: the whole ray as one segment, a running mean over samples
    /// 0..=sample of the same camera (no reprojection).
    Reference { sample: u32 },
    /// The spec scheme without history (S9's "no reuse").
    NoHistory,
}

#[derive(Clone, Copy, Debug)]
pub struct CloudSettings {
    pub far_steps: u32,
    pub near_steps: u32,
    pub sun_samples: u32,
    /// Weight of the current frame in the exponential average.
    pub alpha: f32,
    /// Distance along the ray after which the snapshot column is fetched again (m).
    pub refetch_m: f32,
    /// Footprint of a sun sample in units of its segment length (band-limits the shadow
    /// march: a segment of length ds averages out features shorter than about ds).
    pub sun_fp_scale: f32,
    /// Far segment update: 1 = every pixel every frame, 4 = one pixel of each 2 x 2 block
    /// per frame (the others reprojected), as Hillaire 2016 and Schneider 2015 do with 1 in 16.
    pub far_interleave: u32,
    pub mode: MarchMode,
    /// The baked density clipmap (clouds-0010); `clip.enabled = false` is clouds-0006's direct
    /// density at every sample.
    pub clip: ClipSettings,
    /// Column refetch distance as a fraction of the ray distance (on top of `refetch_m`).
    pub refetch_frac: f32,
    /// clouds-0012: diffusion term for optically thick cloud and the surface search on
    /// entering it (march.slang). Off by default (Dive look unchanged) until measured there.
    pub thick_light: bool,
    /// clouds-0012: in-scatter vertical probability at the cloud base and the diffusion decay
    /// per unit sun-path optical depth (0.75 (1 - g) = 0.1125), march.slang; both act only with
    /// `thick_light`. Base 0.5, not Nubis' 0.1: shaded/sky 1.31 to 1.61 at fixed exposure
    /// (photos 2.57), the base stays flat and distinct (gallery 935, lead's pick). Stand-in
    /// until the physical base-light model (clouds-0013).
    pub base_vprob: f32,
    pub diff_k: f32,
    /// clouds-0021: footprint (m) from which a coarse cloud sample is composited as its cloudy
    /// fraction (independent columns: p x cloud + (1 - p) x what is behind) instead of a
    /// diluted medium of p x the in-cloud extinction; faded in from a quarter of it. 0 = off.
    /// The near field (footprints under a quarter of it) is unchanged.
    pub ica_fp_m: f32,
    /// clouds-0021: the slab multiple scattering (march.slang `slab_source`) at every footprint,
    /// not only on coarse samples. Only without `thick_light` (the Valley View profile keeps its
    /// photo-calibrated diffusion term).
    pub slab_near: bool,
}

impl Default for CloudSettings {
    /// clouds-0010: the baked clipmap with 24 far / 12 near steps and 2 sun samples, the
    /// configuration that meets the L40S budget on both Dive bands and the stress path
    /// (clouds-0006 used spike S9's 32 / 24 / 3 with the direct density).
    fn default() -> Self {
        Self {
            far_steps: 24,
            near_steps: 12,
            sun_samples: 2,
            alpha: 0.1,
            refetch_m: 2000.0,
            sun_fp_scale: 1.0,
            far_interleave: 1,
            mode: MarchMode::Temporal,
            clip: ClipSettings::default(),
            refetch_frac: 0.0,
            thick_light: false,
            base_vprob: 0.5,
            diff_k: 0.1125,
            ica_fp_m: 1000.0,
            slab_near: true,
        }
    }
}

/// What the passes need to know about the frame (fed by the app, like the atmosphere's
/// `SkyFrameInput`).
#[derive(Clone, Copy, Debug)]
pub struct CloudFrameInput {
    /// Camera position, ECEF (m).
    pub camera_ecef: DVec3,
    /// Camera-relative reversed-Z view-projection (`core_coords::view_proj_rte_f64`), without
    /// the TAA jitter.
    pub view_proj: DMat4,
    /// The view-projection `vis.depth` and `color.hdr` are rasterised with, where it differs
    /// from `view_proj` (TAA jitter).
    pub raster_view_proj: Option<DMat4>,
    /// Vertical field of view (rad).
    pub fov_y_rad: f64,
    /// Render size (`color.hdr`, `vis.depth`).
    pub width: u32,
    pub height: u32,
    /// Same value as the atmosphere's (`color.hdr` = radiance x pre_exposure).
    pub pre_exposure: f64,
    /// Simulated time since the weather snapshot's valid time (s): advects the noise.
    pub seconds_since_snapshot: f64,
    /// Camera velocity, ECEF (m/s), and the frame time (s): the near segment is
    /// D_near = clamp(50 |v| dt, 0, 5 km) (spec "Fly-through at speed").
    pub velocity_mps: DVec3,
    pub frame_dt_s: f64,
    /// Drop the history this frame (path start, teleport).
    pub reset: bool,
    /// Snapshot column at the camera (`cloud_column`): its winds carry the history along with
    /// the clouds. The default (no layers) leaves the history where it was.
    pub column: CloudColumn,
    /// Unit direction to the sun, ECEF (`clouds.shadow`; zero: no map).
    pub sun_dir: DVec3,
}

impl Default for CloudFrameInput {
    fn default() -> Self {
        Self {
            camera_ecef: DVec3::new(WGS84.a + 10_000.0, 0.0, 0.0),
            view_proj: DMat4::IDENTITY,
            raster_view_proj: None,
            fov_y_rad: 1.0,
            width: 1920,
            height: 1080,
            pre_exposure: 1.0,
            seconds_since_snapshot: 0.0,
            velocity_mps: DVec3::ZERO,
            frame_dt_s: 0.01,
            reset: true,
            column: CloudColumn::default(),
            sun_dir: DVec3::ZERO,
        }
    }
}

/// GPU layout of `CloudFrame` (shaders/clouds_frame.slang).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CloudFrameGpu {
    pub inv_view_proj: [[f32; 4]; 4],
    pub prev_view_proj: [[f32; 4]; 4],
    pub prev_delta: [f32; 4],
    pub shell_bot: [f32; 4],
    pub shell_bot_up: [f32; 4],
    pub shell_top: [f32; 4],
    pub shell_top_up: [f32; 4],
    pub shell_gnd: [f32; 4],
    pub shell_gnd_up: [f32; 4],
    pub cam: [f32; 4],
    pub ctl: [f32; 4],
    pub light: [f32; 4],
    pub ms: [f32; 4],
    pub drop: [f32; 4],
    pub light2: [f32; 4],
    pub size: [u32; 4],
    /// Regional shells (clouds-0011), tier k in 0..2: bottom, bottom up, top, top up, as the
    /// global shell; `region`: x, y = tier radii (m), z, w = 1 where the tier has cloud.
    pub reg_shells: [[f32; 4]; 8],
    pub region: [f32; 4],
    /// clouds-0012: x = 1 for thick-cloud lighting (`CloudSettings::thick_light`), z =
    /// `base_vprob`, w = `diff_k`; y unused.
    pub thick: [f32; 4],
    /// clouds-0021: x = `ica_fp_m`, y = 1 for `slab_near`; zw unused.
    pub orbit: [f32; 4],
    /// Per layer: how far its clouds moved since the last frame (m, ECEF); w = the height below
    /// which it is meant (m).
    pub drift: [[f32; 4]; 3],
}

/// Regional shell radii (clouds-0011): within `REGION_M[k]` of the camera a ray is clipped to
/// the lowest base and highest top of the snapshot cells there (`CellRange::query`), beyond the
/// last tier to the global shell. The global shell is 0 to 20 km for the default snapshot, so
/// without the tiers every ray below 20 km marched clear air (all terrain pixels at the ground).
pub const REGION_M: [f64; 2] = [20_000.0, 200_000.0];

/// Shell of height `z` (m) above the ellipsoid for a camera at `cam` (see CloudFrame).
fn shell(cam: DVec3, z: f64) -> ([f32; 4], [f32; 4]) {
    let a = WGS84.a + z;
    let b = WGS84.b + z;
    let s = a / b;
    let c = DVec3::new(cam.x, cam.y, cam.z * s);
    let r = c.length();
    let up = c / r;
    ([(a - r) as f32, (a + r) as f32, s as f32, r as f32], [up.x as f32, up.y as f32, up.z as f32, z as f32])
}

/// March jitter of frame `index`: the golden-ratio sequence, its fraction taken in f64. In f32
/// (the shader did it until audit-sky) a session of 360,000 frames has 64 phases left and one
/// of 2,000,000 has 8, so the marches stop converging and band.
fn jitter_phase(index: f64) -> f32 {
    (index * 0.618_033_988_749_894_9).fract() as f32
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Prev {
    camera_ecef: DVec3,
    view_proj: DMat4,
    pre_exposure: f64,
    seconds: f64,
}

/// How far each layer's clouds near `pos` moved between two instants (m, ECEF) and the height below which that layer
/// is meant: halfway to the next one. Low, middle and high; empty layers take the next one's
/// place.
fn layer_drift(column: &CloudColumn, pos: DVec3, from_s: f64, to_s: f64) -> [[f32; 4]; 3] {
    let (lat, lon, _) = WGS84.ecef_to_geodetic(pos);
    let (e, n) = crate::density::east_north(lat, lon);
    let ((own0, turned0), (own1, turned1)) = (crate::density::drift(from_s), crate::density::drift(to_s));
    let turned = DVec3::Z.cross(pos) * (turned1 - turned0);
    let mut out = [[0.0, 0.0, 0.0, f32::MAX]; 3];
    let present: Vec<_> = column.layers.iter().filter(|l| l.top_m > l.base_m && l.cover.max(l.cover_lod0) > 0.0).collect();
    for (k, l) in present.iter().enumerate() {
        let d = (e * l.wind_u + n * l.wind_v) * (own1 - own0) + turned;
        let below = present.get(k + 1).map_or(f64::from(f32::MAX), |up| 0.5 * (l.top_m + up.base_m));
        out[k] = [d.x as f32, d.y as f32, d.z as f32, below as f32];
    }
    out
}

/// Per-frame state shared by the three passes.
pub struct CloudState {
    pub frame: CloudFrameInput,
    pub settings: CloudSettings,
    pub params: CloudParams,
    pub noise: Arc<CloudNoise>,
    pub field: CloudField,
    pub(crate) uniform: Option<wgpu::Buffer>,
    prev: Option<Prev>,
    /// The clock runs fast (`shadow::accelerated`). The clipmap refreshes a few rows a frame, so
    /// its rows would hold clouds from different times: the march takes the direct density.
    fast: bool,
    /// The clipmap's planner, bake pipeline and uniform (created by `cloud_passes`).
    pub clipmap: Option<Clipmap>,
    /// This frame's uniform (written by `clouds.bake`, the first pass of the frame).
    gpu_frame: Option<CloudFrameGpu>,
    /// Frames since the last history reset (jitter index, history ping-pong).
    pub frames: u64,
    /// D_near of the last frame (m).
    pub d_near_m: f64,
    /// Regional cloud ranges of the last frame (m above the ellipsoid; None: clear), per
    /// `REGION_M` tier.
    pub region_m: [Option<(f64, f64)>; 2],
    /// Mapping of the published `clouds.sun_transmittance` (ADR 0037; None until the first
    /// build completes). Pass it to lighting-gi's `SunFrame::cloud`.
    pub sun_map: Option<crate::shadow::SunMapping>,
    /// Cloudy over clear sky irradiance at the camera, per channel, smoothed over
    /// `sky::SMOOTH_S` (clouds.sky, clouds-0016; None until the first readback). Multiply the
    /// clear-sky irradiance by it.
    pub sky_ratio: Option<[f32; 3]>,
    /// Cloud radiance and transmittance, 16 cosine rings by 16 fixed azimuths.
    pub sky_directions: Option<Box<[[f32; 4]; 256]>>,
    /// Bumped by `set_field`: passes that cache bind groups over the field's resources key
    /// them on it (`bind_key`).
    pub(crate) field_gen: u64,
    /// `set_field` happened: the next frame drops every derived cache like `frame.reset`.
    swap_reset: bool,
}

pub type SharedCloudState = Arc<Mutex<CloudState>>;

impl CloudSettings {
    /// Valley View profile (ADR 0019, clouds-0012): standing on the ground, the far segment
    /// spans 5 to 60 km of sky, so 64 far steps (cauliflower edges resolve; 24 smear them,
    /// 160 look the same as 64), 4 sun samples, and the direct density (the baked clipmap
    /// softens the billows and left dotted patches that varied from run to run in stills).
    /// RTX 4070 SUPER at the standpoint: clouds group p99 6.7 ms (default 3.2), L40S 2.75 ms
    /// (1.30). Raised to 128 far steps after the fine skin steps (clouds-0012): at 64 the
    /// step jitter left a woven pattern on the shaded faces (single-frame high-pass rms 5.7 of
    /// 255, 1.7 at 128, 1.1 at 256); L40S clouds p99 4.42 to 6.06 ms.
    pub fn valley_view() -> Self {
        let mut s = Self { far_steps: 128, sun_samples: 4, thick_light: true, ..Self::default() };
        s.clip.enabled = false;
        s
    }

    /// Applies `key=value` overrides separated by commas (keys: far, near, sun, alpha,
    /// interleave, clip (0/1), clip_q, clip_fine, sun_fp, thick, vbase, diffk, ica, slab_near). Used for `STW_CLOUDS_SETTINGS`, the
    /// research knob of clouds-0012 (profile experiments without app changes).
    pub fn apply_overrides(&mut self, spec: &str) {
        for kv in spec.split(',').filter(|x| !x.trim().is_empty()) {
            let (k, v) = kv.split_once('=').unwrap_or_else(|| panic!("STW_CLOUDS_SETTINGS: {kv:?} is not key=value"));
            let f: f64 = v.trim().parse().unwrap_or_else(|_| panic!("STW_CLOUDS_SETTINGS: bad value in {kv:?}"));
            match k.trim() {
                "far" => self.far_steps = f as u32,
                "near" => self.near_steps = f as u32,
                "sun" => self.sun_samples = f as u32,
                "alpha" => self.alpha = f as f32,
                "interleave" => self.far_interleave = f as u32,
                "sun_fp" => self.sun_fp_scale = f as f32,
                "clip" => self.clip.enabled = f != 0.0,
                "clip_q" => self.clip.max_coarsening = f as f32,
                "clip_fine" => self.clip.fine_level = f as u32,
                "thick" => self.thick_light = f != 0.0,
                "vbase" => self.base_vprob = f as f32,
                "diffk" => self.diff_k = f as f32,
                "ica" => self.ica_fp_m = f as f32,
                "slab_near" => self.slab_near = f != 0.0,
                x => panic!("STW_CLOUDS_SETTINGS: unknown key {x:?}"),
            }
        }
    }
}

/// Valley View profile (ADR 0019, clouds-0012): `CloudSettings::valley_view` (then the
/// `STW_CLOUDS_SETTINGS` overrides) and the fine cumulus shapes (`CloudParams::fine_shapes`).
pub fn set_valley_view_profile(state: &SharedCloudState) {
    let mut s = CloudSettings::valley_view();
    if let Ok(spec) = std::env::var("STW_CLOUDS_SETTINGS") {
        s.apply_overrides(&spec);
    }
    let mut st = state.lock().unwrap();
    st.settings = s;
    st.params.fine_shapes = true;
}

pub fn shared_state(field: CloudField, noise: Arc<CloudNoise>, mut params: CloudParams) -> SharedCloudState {
    if let Ok(spec) = std::env::var("STW_CLOUDS_MS") {
        let v: Vec<f32> = spec.split(',').map(|x| x.trim().parse().expect("STW_CLOUDS_MS a,b,c")).collect();
        params.ms_octaves = [v[0], v[1], v[2]];
        eprintln!("clouds: ms_octaves {:?}", params.ms_octaves);
    }
    let mut settings = CloudSettings::default();
    if let Ok(spec) = std::env::var("STW_CLOUDS_SETTINGS") {
        settings.apply_overrides(&spec);
        eprintln!("clouds: settings {settings:?}");
    }
    Arc::new(Mutex::new(CloudState {
        frame: CloudFrameInput::default(),
        settings,
        params,
        noise,
        field,
        uniform: None,
        prev: None,
        fast: false,
        clipmap: None,
        gpu_frame: None,
        frames: 0,
        d_near_m: 0.0,
        region_m: [None; 2],
        sun_map: None,
        sky_ratio: None,
        sky_directions: None,
        field_gen: 0,
        swap_reset: false,
    }))
}

/// Key of a cached bind group over the field's resources: the graph's resource generation
/// and the field generation (`CloudState::set_field`).
pub(crate) fn bind_key(generation: u64, field_gen: u64) -> u64 {
    generation ^ field_gen.rotate_left(32)
}

impl CloudState {
    /// Replaces the cloud field (a new snapshot, for example a date change) without
    /// rebuilding the passes. The next frame drops everything derived from the old field,
    /// as a history reset does: the temporal history, the clipmap's planner (everything is
    /// baked again), `clouds.sun_transmittance` (rebuilt in catch-up mode) and `sky_ratio`;
    /// bind groups over the field's textures are rebuilt. The caller sets the matching
    /// `frame.seconds_since_snapshot`.
    pub fn set_field(&mut self, field: CloudField) {
        self.field = field;
        self.field_gen += 1;
        self.swap_reset = true;
    }

    /// Builds this frame's uniform and advances the history state (called once per frame by
    /// `clouds.march`).
    fn begin_frame(&mut self) -> CloudFrameGpu {
        let f = self.frame;
        if f.reset || self.swap_reset {
            self.prev = None;
            self.frames = 0;
            self.frame.reset = false;
            self.swap_reset = false;
            if let Some(c) = &mut self.clipmap {
                c.planner.reset();
            }
        }
        self.fast = self.prev.as_ref().is_some_and(|p| crate::shadow::accelerated(f.seconds_since_snapshot - p.seconds, self.fast));
        let cam = f.camera_ecef;
        let (lat, lon, h) = WGS84.ecef_to_geodetic(cam);
        let (mw, mh) = march_size(f.width, f.height);
        let st = self.settings;
        let (z_bot, z_top) = self.field.shell_m;
        let (sb, sbu) = shell(cam, z_bot);
        let (stp, stu) = shell(cam, z_top);
        let (sg, sgu) = shell(cam, 0.0);
        let mut reg_shells = [[0.0f32; 4]; 8];
        let mut region = [REGION_M[0] as f32, REGION_M[1] as f32, 0.0, 0.0];
        for (k, &r) in REGION_M.iter().enumerate() {
            self.region_m[k] = None;
            if let Some((lo, hi)) = self.field.cells.query(lat, lon, r) {
                let (lo, hi) = (lo.max(z_bot), hi.min(z_top));
                if hi > lo {
                    let (b, bu) = shell(cam, lo);
                    let (t, tu) = shell(cam, hi);
                    reg_shells[4 * k..4 * k + 4].copy_from_slice(&[b, bu, t, tu]);
                    region[2 + k] = 1.0;
                    self.region_m[k] = Some((lo, hi));
                }
            }
        }
        // Near segment: 50 frames of camera motion (spec "Fly-through"), at most 5 km.
        let d_near = (50.0 * f.velocity_mps.length() * f.frame_dt_s).clamp(0.0, 5000.0);
        self.d_near_m = d_near;
        let (prev_vp, delta, valid, pre_ratio) = match &self.prev {
            Some(p) => (p.view_proj, cam - p.camera_ecef, 1.0, f.pre_exposure / p.pre_exposure.max(1e-30)),
            None => (f.view_proj, DVec3::ZERO, 0.0, 1.0),
        };
        let (index, sample) = match st.mode {
            MarchMode::Reference { sample } => (1.0, sample as f32),
            MarchMode::NoHistory => (2.0, 0.0),
            MarchMode::Temporal => (0.0, 0.0),
        };
        let phase = jitter_phase(match st.mode {
            MarchMode::Reference { sample } => sample as f64,
            _ => self.frames as f64,
        });
        // Screen uv, in the unjittered camera, of the ray through a raster pixel, minus its own uv.
        let raster_jitter = f.raster_view_proj.map_or([0.0; 2], |r| {
            let ray = r.inverse() * DVec4::new(0.0, 0.0, 1.0, 1.0);
            let c = f.view_proj * (ray.truncate() / ray.w).extend(1.0);
            [(0.5 * c.x / c.w) as f32, (-0.5 * c.y / c.w) as f32]
        });
        let p = &self.params;
        let g = CloudFrameGpu {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            prev_view_proj: prev_vp.as_mat4().to_cols_array_2d(),
            prev_delta: [delta.x as f32, delta.y as f32, delta.z as f32, valid],
            shell_bot: sb,
            shell_bot_up: sbu,
            shell_top: stp,
            shell_top_up: stu,
            shell_gnd: sg,
            shell_gnd_up: sgu,
            cam: [h as f32, d_near as f32, (2.0 * (f.fov_y_rad * 0.5).tan() / f.height as f64) as f32, phase],
            ctl: [st.alpha, pre_ratio as f32, st.far_steps as f32, st.near_steps as f32],
            light: [st.sun_samples as f32, p.ms_octave_count as f32, smoothstep(10_000.0, 15_000.0, h) as f32, st.refetch_m],
            ms: [p.ms_octaves[0], p.ms_octaves[1], p.ms_octaves[2], p.ice_g],
            drop: [2.0 * p.r_eff_liquid_um[0], 2.0 * p.r_eff_liquid_um[1], index, sample],
            light2: [st.sun_fp_scale, if st.mode == MarchMode::Temporal { st.far_interleave as f32 } else { 1.0 }, (self.frames % 4) as f32, st.refetch_frac],
            size: [mw, mh, f.width, f.height],
            reg_shells,
            region,
            thick: [if st.thick_light { 1.0 } else { 0.0 }, (self.frames % 4) as f32, st.base_vprob, st.diff_k],
            orbit: [st.ica_fp_m, if st.slab_near { 1.0 } else { 0.0 }, raster_jitter[0], raster_jitter[1]],
            drift: layer_drift(&f.column, cam, self.prev.as_ref().map_or(f.seconds_since_snapshot, |p| p.seconds), f.seconds_since_snapshot),
        };
        self.prev = Some(Prev { camera_ecef: cam, view_proj: f.view_proj, pre_exposure: f.pre_exposure, seconds: f.seconds_since_snapshot });
        self.frames += 1;
        g
    }
}

fn storage_tex(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 },
        count: None,
    }
}

fn sampled_tex(binding: u32, visibility: wgpu::ShaderStages, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}

pub(crate) fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn depth_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

pub(crate) fn compute_pipeline(gpu: &GpuContext, label: &str, spirv: &[u8], entry: &str, layouts: &[&wgpu::BindGroupLayout]) -> wgpu::ComputePipeline {
    let module = gpu.shader_module(label, spirv);
    let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &layouts.iter().map(|l| Some(*l)).collect::<Vec<_>>(), immediate_size: 0 });
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pl),
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// `clouds.bake` (clouds-0010): the first cloud pass of a frame. Builds the frame's uniform and
/// the density parameter words, plans the clipmap and bakes this frame's jobs into it.
pub struct BakePass {
    state: SharedCloudState,
}

const BAKE_WRITES: &[ResourceId] = &[CLIPMAP];

impl Pass for BakePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: BAKE_PASS, kind: PassKind::Compute, reads: &[], writes: BAKE_WRITES, max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut guard = self.state.lock().unwrap();
        let st = &mut *guard;
        let g = st.begin_frame();
        let f = st.frame;
        st.field.write_params(ctx.gpu, f.camera_ecef, f.seconds_since_snapshot, &st.params, &st.noise);
        if let Some(u) = &st.uniform {
            ctx.gpu.queue.write_buffer(u, 0, bytemuck::bytes_of(&g));
        }
        st.gpu_frame = Some(g);
        let (_, _, h) = WGS84.ecef_to_geodetic(f.camera_ecef);
        let mut clip_settings = st.settings.clip;
        clip_settings.enabled &= !st.fast;
        let field_gen = st.field_gen;
        let CloudState { clipmap, field, .. } = st;
        if let Some(c) = clipmap.as_mut() {
            c.prepare(ctx.gpu, &clip_settings, f.camera_ecef, h, g.cam[2] as f64, field.shell_m, &field.cells);
            if let Some((p, bg, wx, wy)) = c.dispatch_args(ctx.gpu, field, ctx.resources.view(CLIPMAP), bind_key(ctx.generation, field_gen)) {
                let mut e = ctx.compute();
                e.set_pipeline(p);
                e.set_bind_group(0, bg, &[]);
                e.dispatch_workgroups(wx, wy, 1);
            }
        }
    }
}

/// `clouds.march`.
pub struct MarchPass {
    state: SharedCloudState,
    pipeline: wgpu::ComputePipeline,
    /// Sparse far update (`far_interleave` 4): quarter-size dispatch after `march_main`.
    far_pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

const MARCH_READS: &[ResourceId] = &[
    VIS_DEPTH,
    CLIPMAP,
    stw_atmosphere::lut_pass::TRANSMITTANCE_LUT,
    stw_atmosphere::lut_pass::MULTISCATTER_LUT,
    stw_atmosphere::sky_pass::SKY_VIEW_LUT,
    stw_atmosphere::lut_pass::MIE_PHASE_LUT,
    stw_atmosphere::sky_pass::ATMO_PARAMS,
    stw_atmosphere::sky_pass::ATMO_FRAME,
    stw_atmosphere::sky_pass::SKY_SH9,
    stw_atmosphere::sky_pass::AP_INSCATTER,
    stw_atmosphere::sky_pass::AP_TRANSMITTANCE,
];
const MARCH_WRITES: &[ResourceId] = &[MARCH_FAR, MARCH_NEAR, MARCH_AUX, MARCH_FDEPTH];

impl Pass for MarchPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: MARCH_PASS, kind: PassKind::Compute, reads: MARCH_READS, writes: MARCH_WRITES, max_dispatches: 2 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let (g, size, key) = {
            let st = self.state.lock().unwrap();
            let g = st.gpu_frame.expect("clouds.bake runs before clouds.march");
            (g, (g.size[0], g.size[1]), bind_key(ctx.generation, st.field_gen))
        };
        let sparse = g.light2[1] > 1.5;
        if self.bind.as_ref().is_none_or(|b| b.0 != key) {
            let res = ctx.resources;
            let st = self.state.lock().unwrap();
            let dv = depth_view(res.texture(VIS_DEPTH));
            let mut entries = st.field.bind_entries();
            let tv = wgpu::BindingResource::TextureView;
            let clip = st.clipmap.as_ref().expect("cloud_passes creates the clipmap");
            entries.push(wgpu::BindGroupEntry { binding: 6, resource: st.uniform.as_ref().unwrap().as_entire_binding() });
            entries.push(wgpu::BindGroupEntry { binding: 25, resource: tv(res.view(CLIPMAP)) });
            entries.push(wgpu::BindGroupEntry { binding: 26, resource: wgpu::BindingResource::Sampler(&clip.sampler) });
            entries.push(wgpu::BindGroupEntry { binding: 27, resource: clip.uniform.as_entire_binding() });
            entries.push(wgpu::BindGroupEntry { binding: 7, resource: tv(&dv) });
            entries.push(wgpu::BindGroupEntry { binding: 8, resource: tv(res.view(MARCH_FAR)) });
            entries.push(wgpu::BindGroupEntry { binding: 9, resource: tv(res.view(MARCH_NEAR)) });
            entries.push(wgpu::BindGroupEntry { binding: 10, resource: tv(res.view(MARCH_AUX)) });
            entries.push(wgpu::BindGroupEntry { binding: 23, resource: tv(res.view(MARCH_FDEPTH)) });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(MARCH_PASS), layout: &self.layout, entries: &entries });
            let ag = consumer_bind_group(ctx.gpu, res, &self.atmo_layout);
            self.bind = Some((key, bg, ag));
        }
        let (_, bg, ag) = self.bind.as_ref().unwrap();
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        c.set_bind_group(1, ag, &[]);
        c.dispatch_workgroups(size.0.div_ceil(8), size.1.div_ceil(8), 1);
        if sparse {
            c.set_pipeline(&self.far_pipeline);
            c.dispatch_workgroups(size.0.div_ceil(16), size.1.div_ceil(16), 1);
        }
    }
}

/// `clouds.reconstruct`. Owns the two history textures (ping-pong by frame parity).
pub struct ReconstructPass {
    state: SharedCloudState,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    history: [wgpu::TextureView; 2],
    sampler: wgpu::Sampler,
    bind: Option<(u64, [wgpu::BindGroup; 2], wgpu::BindGroup)>,
}

const RECONSTRUCT_READS: &[ResourceId] = &[
    VIS_DEPTH,
    MARCH_FAR,
    MARCH_NEAR,
    MARCH_AUX,
    MARCH_FDEPTH,
    stw_atmosphere::lut_pass::TRANSMITTANCE_LUT,
    stw_atmosphere::lut_pass::MULTISCATTER_LUT,
    stw_atmosphere::sky_pass::SKY_VIEW_LUT,
    stw_atmosphere::lut_pass::MIE_PHASE_LUT,
    stw_atmosphere::sky_pass::ATMO_PARAMS,
    stw_atmosphere::sky_pass::ATMO_FRAME,
    stw_atmosphere::sky_pass::SKY_SH9,
    stw_atmosphere::sky_pass::AP_INSCATTER,
    stw_atmosphere::sky_pass::AP_TRANSMITTANCE,
];
const RECONSTRUCT_WRITES: &[ResourceId] = &[RADIANCE, DEPTH];

impl Pass for ReconstructPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: RECONSTRUCT_PASS, kind: PassKind::Compute, reads: RECONSTRUCT_READS, writes: RECONSTRUCT_WRITES, max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let (parity, size) = {
            let st = self.state.lock().unwrap();
            ((st.frames % 2) as usize, (st.frame.width, st.frame.height))
        };
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let tv = wgpu::BindingResource::TextureView;
            let dv = depth_view(res.texture(VIS_DEPTH));
            let make = |p: usize| {
                let entries = [
                    wgpu::BindGroupEntry { binding: 7, resource: tv(&dv) },
                    wgpu::BindGroupEntry { binding: 6, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 11, resource: tv(res.view(MARCH_FAR)) },
                    wgpu::BindGroupEntry { binding: 12, resource: tv(res.view(MARCH_NEAR)) },
                    wgpu::BindGroupEntry { binding: 13, resource: tv(res.view(MARCH_AUX)) },
                    wgpu::BindGroupEntry { binding: 14, resource: tv(&self.history[p]) },
                    wgpu::BindGroupEntry { binding: 15, resource: tv(&self.history[1 - p]) },
                    wgpu::BindGroupEntry { binding: 16, resource: tv(res.view(RADIANCE)) },
                    wgpu::BindGroupEntry { binding: 17, resource: tv(res.view(DEPTH)) },
                    wgpu::BindGroupEntry { binding: 18, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 24, resource: tv(res.view(MARCH_FDEPTH)) },
                ];
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(RECONSTRUCT_PASS), layout: &self.layout, entries: &entries })
            };
            let groups = [make(0), make(1)];
            let ag = consumer_bind_group(ctx.gpu, res, &self.atmo_layout);
            self.bind = Some((ctx.generation, groups, ag));
        }
        let (_, groups, ag) = self.bind.as_ref().unwrap();
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        // clouds.march already advanced `frames` for this frame (see `history_group`).
        c.set_bind_group(0, &groups[history_group(parity)], &[]);
        c.set_bind_group(1, ag, &[]);
        c.dispatch_workgroups(size.0.div_ceil(8), size.1.div_ceil(8), 1);
    }
}

/// Bind group for this frame: group g reads history[g] and writes history[1 - g]. Frame k
/// since the reset (`frames` = k + 1 once clouds.march ran, parity = `frames` % 2) uses
/// group k % 2 = 1 - parity, so it reads what frame k - 1 wrote.
fn history_group(parity: usize) -> usize {
    1 - parity
}

/// `clouds.composite`.
pub struct CompositePass {
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const COMPOSITE_READS: &[ResourceId] = &[RADIANCE, DEPTH, VIS_DEPTH];
const COMPOSITE_TARGET: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }];

impl Pass for CompositePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: COMPOSITE_PASS,
            kind: PassKind::Raster(RasterTargets { color: COMPOSITE_TARGET, depth: None }),
            reads: COMPOSITE_READS,
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let dv = depth_view(res.texture(VIS_DEPTH));
            let tv = wgpu::BindingResource::TextureView;
            let entries = [
                wgpu::BindGroupEntry { binding: 6, resource: self.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: tv(&dv) },
                wgpu::BindGroupEntry { binding: 18, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 19, resource: tv(res.view(RADIANCE)) },
            ];
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(COMPOSITE_PASS), layout: &self.layout, entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..3, 0..1);
    }
}

/// Creates the five passes, in registration order. Register them after
/// `atmosphere.composite` (both load `color.hdr`; ties keep registration order).
pub fn cloud_passes(gpu: &GpuContext, state: SharedCloudState) -> Vec<Box<dyn Pass>> {
    let dev = &gpu.device;
    let uniform = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("clouds.frame"),
        size: std::mem::size_of::<CloudFrameGpu>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    {
        let mut st = state.lock().unwrap();
        st.uniform = Some(uniform.clone());
        st.clipmap = Some(Clipmap::new(gpu, spirv::BAKE));
    }
    let cs = wgpu::ShaderStages::COMPUTE;
    use wgpu::TextureFormat as F;

    // march
    let mut entries = CloudField::layout_entries(cs);
    entries.extend([
        uniform_entry(6, cs),
        sampled_tex(7, cs, false),
        storage_tex(8, F::Rgba16Float),
        storage_tex(9, F::Rgba16Float),
        storage_tex(10, F::Rgba32Float),
        storage_tex(23, F::R32Float),
        wgpu::BindGroupLayoutEntry {
            binding: 25,
            visibility: cs,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
            count: None,
        },
        wgpu::BindGroupLayoutEntry { binding: 26, visibility: cs, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        uniform_entry(27, cs),
    ]);
    let march_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(MARCH_PASS), entries: &entries });
    let atmo_layout = consumer_layout(dev);
    let march = MarchPass {
        state: state.clone(),
        pipeline: compute_pipeline(gpu, MARCH_PASS, spirv::MARCH, "march_main", &[&march_layout, &atmo_layout]),
        far_pipeline: compute_pipeline(gpu, MARCH_PASS, spirv::MARCH, "march_far_main", &[&march_layout, &atmo_layout]),
        layout: march_layout,
        atmo_layout: consumer_layout(dev),
        bind: None,
    };

    // reconstruct
    let entries = [
        uniform_entry(6, cs),
        sampled_tex(7, cs, false),
        sampled_tex(11, cs, false),
        sampled_tex(12, cs, false),
        sampled_tex(13, cs, false),
        sampled_tex(14, cs, true),
        storage_tex(15, F::Rgba16Float),
        storage_tex(16, F::Rgba16Float),
        storage_tex(17, F::R32Float),
        wgpu::BindGroupLayoutEntry { binding: 18, visibility: cs, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        sampled_tex(24, cs, false),
    ];
    let rec_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(RECONSTRUCT_PASS), entries: &entries });
    let (w, h) = {
        let st = state.lock().unwrap();
        (st.frame.width, st.frame.height)
    };
    let hist = |label: &str| {
        dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: F::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
    };
    let reconstruct = ReconstructPass {
        state: state.clone(),
        pipeline: compute_pipeline(gpu, RECONSTRUCT_PASS, spirv::RECONSTRUCT, "reconstruct_main", &[&rec_layout, &atmo_layout]),
        layout: rec_layout,
        atmo_layout,
        uniform: uniform.clone(),
        history: [hist("clouds.history0"), hist("clouds.history1")],
        sampler: dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds.history_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        }),
        bind: None,
    };

    // composite
    let fs = wgpu::ShaderStages::FRAGMENT;
    let entries = [uniform_entry(6, fs), sampled_tex(7, fs, false), wgpu::BindGroupLayoutEntry { binding: 18, visibility: fs, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }, sampled_tex(19, fs, true)];
    let comp_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(COMPOSITE_PASS), entries: &entries });
    let module = gpu.shader_module(COMPOSITE_PASS, spirv::COMPOSITE);
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(COMPOSITE_PASS), bind_group_layouts: &[Some(&comp_layout)], immediate_size: 0 });
    let blend = wgpu::BlendState {
        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add },
    };
    let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(COMPOSITE_PASS),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("composite_vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("composite_fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: F::Rgba16Float, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let composite = CompositePass { sampler: reconstruct.sampler.clone(), pipeline, layout: comp_layout, uniform, bind: None };
    let shadow = crate::shadow::ShadowPass::new(gpu, state.clone());
    let sky = crate::sky::SkyPass::new(gpu, state.clone());
    vec![Box::new(BakePass { state }), Box::new(shadow), Box::new(march), Box::new(sky), Box::new(reconstruct), Box::new(composite)]
}

/// Names of the passes in `cloud_passes` order, for `FrameGraph::set_timing_group(name, TIMING_GROUP)`.
pub const PASSES: [&str; 6] = [BAKE_PASS, crate::shadow::SHADOW_PASS, MARCH_PASS, crate::sky::SKY_PASS, RECONSTRUCT_PASS, COMPOSITE_PASS];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_layout_is_std140_sized() {
        assert_eq!(std::mem::size_of::<CloudFrameGpu>(), 2 * 64 + 28 * 16);
    }

    /// The cloud at x now was at x - drift one frame ago.
    #[test]
    fn drift_follows_the_noise() {
        let mut column = CloudColumn::default();
        column.layers[1] = crate::snapshot::LayerColumn { cover: 0.5, cover_lod0: 0.5, base_m: 3000.0, top_m: 5000.0, water_path_g_m2: 100.0, wind_u: 14.0, wind_v: -6.0, ..Default::default() };
        column.layers[2] = crate::snapshot::LayerColumn { base_m: 9000.0, top_m: 11_000.0, wind_u: 30.0, ..column.layers[1] };
        let (lat, lon) = (40.7f64.to_radians(), (-111.9f64).to_radians());
        let noise = CloudNoise::new(&crate::layer_seed(crate::NP_WORLD_SEED));
        let p = CloudParams::default();
        let sigma = |x: DVec3, h, t| {
            let (lat, lon, _) = WGS84.ecef_to_geodetic(x);
            f64::from(crate::density::density_at(x, lat, lon, h, &column, t, 100.0, &p, &noise).sigma_t_per_m)
        };
        // While the wind is free, while it eases off, and days later.
        for t in [5000.0, 9000.0, 300_000.0] {
            let drift = layer_drift(&column, WGS84.geodetic_to_ecef(lat, lon, 1500.0), t, t + 14.4);
            assert_eq!([drift[0][3], drift[1][3]], [7000.0, f32::MAX]);
            for (k, h) in [(0, 4000.0), (1, 10_000.0)] {
                let (mut along, mut still, mut sum) = (0.0, 0.0, 0.0);
                for i in 0..4000 {
                    let x = WGS84.geodetic_to_ecef(lat, lon, h) + crate::density::east_north(lat, lon).0 * (f64::from(i - 2000) * 20.0);
                    let d = DVec3::new(f64::from(drift[k][0]), f64::from(drift[k][1]), f64::from(drift[k][2]));
                    let now = sigma(x, h, t + 14.4);
                    along += (now - sigma(x - d, h, t)).abs();
                    still += (now - sigma(x, h, t)).abs();
                    sum += now;
                }
                // Up to 40 km from the camera, where east points a little elsewhere.
                assert!(sum > 0.0 && along < 0.1 * still, "layer {k} at {t} s: change {along:.3} along the drift, {still:.3} in place, of {sum:.3}");
            }
        }
    }

    #[test]
    fn baked_clouds_do_not_trail_the_clock() {
        // Rows of clipmap level L are up to refresh_frames x 2^L frames old. How far a 30 m/s
        // wind has moved the clouds since, in voxels of that level (the same for every level).
        let s = ClipSettings::default();
        for (rate, fps) in [(1.0, 100.0), (1.0, 20.0), (1.0, 4.0), (4.0, 60.0), (60.0, 60.0), (1200.0, 50.0)] {
            let (step, dt) = (rate / fps, 1.0 / fps);
            if !crate::shadow::accelerated(step, false) {
                let trail = 30.0 * step * s.refresh_frames as f64 / s.v0_m;
                assert!(rate == 1.0 || trail < 4.0, "clock x{rate}: baked clouds trail by {trail:.0} voxels");
            } else {
                assert!(rate > 1.0, "real time at {fps} fps must keep the clipmap");
            }
        }
    }

    #[test]
    fn jitter_keeps_its_phases_in_long_sessions() {
        for start in [0u64, 360_000, 2_000_000, 50_000_000] {
            let mut phases: Vec<f32> = (start..start + 64).map(|k| jitter_phase(k as f64)).collect();
            phases.sort_by(f32::total_cmp);
            // 64 golden-ratio steps leave gaps of at most 1.618^2 / 64 of the circle.
            let gap = phases.windows(2).map(|w| w[1] - w[0]).fold(1.0 - phases[63] + phases[0], f32::max);
            assert!(gap < 0.042, "from frame {start}: gap {gap}");
        }
    }

    #[test]
    fn history_ping_pong_reads_last_write() {
        // Frame k uses group k % 2: reads history[k % 2], writes history[1 - k % 2].
        // Frame k + 1 must read what frame k wrote.
        for k in 0..4usize {
            let g = history_group((k + 1) % 2);
            assert_eq!(g, k % 2);
            let wrote = 1 - g;
            let read_next = history_group((k + 2) % 2);
            assert_eq!(read_next, wrote);
        }
    }

    #[test]
    fn shell_contains_camera_height() {
        let cam = WGS84.geodetic_to_ecef(40.6f64.to_radians(), (-111.7f64).to_radians(), 5000.0);
        let (s, _) = shell(cam, 3000.0);
        assert!(s[0] < 0.0, "camera above the 3 km shell: A - r' must be negative, got {}", s[0]);
        let (s, _) = shell(cam, 8000.0);
        assert!(s[0] > 0.0);
    }
}
