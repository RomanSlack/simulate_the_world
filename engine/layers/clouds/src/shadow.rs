//! `clouds.shadow` (clouds-0016, ADR 0037): the sun-transmittance map.
//!
//! `clouds.sun_transmittance` is a `SIZE` x `SIZE` `R16Float` texture, sun-space orthographic,
//! centred on the camera or the point `FOCUS_M` up below it (snapped to whole texels),
//! `HALF_M` half-width, wider from above `WIDEN_M`. Texel (i, j) holds
//! exp(-tau) along the line through `centre + ((i + 0.5) / SIZE - 0.5) 2 HALF_M axis_u + (same
//! for j) axis_v` parallel to the sun direction, so it is the cloud transmittance of direct sun
//! for every receiver below cloud base on that line. Border texels are 1 (no cloud outside).
//!
//! A build marches the map into a private back texture over `SLICES` frames (rows in order), or
//! `CALM_FACTOR` times as many while the next map would hardly differ ([`calm`]);
//! the frame after a build completes copies it to the published texture before
//! `lighting.sun`, and [`SunMapping`] (read by the app for `SunFrame::cloud`) changes on the
//! same frame. The published texture then dissolves from the previous map to the new one over
//! the frames the next build takes ([`Fade`]), so cloud shadows glide instead of jumping at
//! every publish. A new build starts when the camera moved by more than `HALF_M / 8` from the
//! published centre, the sun by more than `SUN_EPS_RAD`, or cloud time advanced. The first
//! map (and the first after a teleport) is published `SLICES` + 1 frames after the start.
//!
//! Each frame's rows are marched in shares (3 layers x 16 runs of at most 4 steps of each
//! march, one fragment each, into a scratch), then summed into the back texture: the
//! pass time is set by the longest chain of dependent fetches in one fragment more than by the
//! number of texels (32 rows took 0.22 ms with one fragment per texel, 16 rows 0.17).

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;
use stw_render_core::{GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::field::CloudField;
use crate::pass::SharedCloudState;

pub const SHADOW_PASS: &str = "clouds.shadow";
/// Contract output (ADR 0037).
pub const SUN_TRANSMITTANCE: ResourceId = ResourceId::Shared("clouds.sun_transmittance");
pub const SIZE: u32 = 1024;
pub const HALF_M: f64 = 48_000.0;
/// The map is centred under the camera at most this high (m): above every receiver, so views
/// from the ground keep the camera itself as the centre.
const FOCUS_M: f64 = 4_500.0;
/// Up to this height the half-width is `HALF_M`; above, it doubles with each doubling of the
/// height (4 to 8 mrad per texel straight down), at most `MAX_WIDEN` times.
const WIDEN_M: f64 = 24_000.0;
const MAX_WIDEN: f64 = 8.0;
/// The map fades out between these heights: from further out its square would show.
const FADE_OUT_M: [f64; 2] = [200_000.0, 400_000.0];
/// Frames per build with the sun above `LOW_SUN_DEG`; `LOW_SUN_FACTOR` times that below
/// (paths through the layers are up to 8x longer: 0.136 ms p50 per frame at 7 deg with 2x).
pub const SLICES: u32 = 64;
pub const LOW_SUN_DEG: f64 = 20.0;
pub const LOW_SUN_FACTOR: u32 = 4;
/// Builds are this many times longer while the clouds and the camera hardly move ([`calm`]).
const CALM_FACTOR: u32 = 4;
/// Longest calm build in cloud time (s): 10 m/s of wind move the shadows by half a texel.
const CALM_BUILD_S: f64 = 5.0;
/// Frames in which the dissolve goes once over the published map (a strip of it per frame).
const FADE_STRIPS: u32 = 4;
/// Most march steps per cloud layer, and the longest step (m): a 3 km cumulus layer is
/// about 20 steps at 64 deg sun and the cap (about 10 km of path) below 15 deg.
pub const STEPS: u32 = 64;
pub const MAX_STEP_M: f64 = 150.0;
/// Density footprint as a multiple of the texel (octaves finer than about 2 footprints fade).
pub const FP_TEXELS: f64 = 1.0;
const SUN_EPS_RAD: f64 = 0.1 * std::f64::consts::PI / 180.0;
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const PARTIAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const RANGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Cell of the layer-range grid, texels (shadow.slang `RANGE_CELL`).
const RANGE_CELL: u32 = 8;
/// Slices per frame while no map is published (start, teleport): 4 frames to the first map
/// with the sun high, 16 at low sun.
const CATCH_UP: u32 = 16;
const UNIFORM_STRIDE: u64 = 256;
/// Fragments per texel in the first pass: 3 layers x 16 shares of each march, `PART_COLS`
/// across and `PART_ROWS` down per layer (shadow.slang, same names). One fragment's chain of
/// dependent fetches sets the pass time.
const PART_COLS: u32 = 4;
const PART_ROWS: u32 = 4;
// During accelerated weather pack four quarter-width rows across the
// scratch target. The public map and its sun-space extent stay unchanged.
const FAST_SCALE: u32 = 4;
const FAST_ROWS: u32 = SIZE / (FAST_SCALE * FAST_SCALE);

fn accelerated(dt: f64, was_fast: bool) -> bool {
    dt.abs() > if was_fast { 0.1 } else { 0.25 }
}

/// Whether a build of `frames` frames from here may take its time: the cloud clock advances by
/// `dt` (s) and the camera by `travel_m` per frame, over a map `half_m` in half-width. The map in
/// use is up to two builds old, in which the camera may cross 1/16 of the half-width.
fn calm(frames: u32, dt: f64, travel_m: f64, half_m: f64) -> bool {
    let n = f64::from(frames);
    n * dt.abs() <= CALM_BUILD_S && 2.0 * n * travel_m <= half_m / 16.0
}

/// Placement of the published map (ADR 0037): u along `axis_u`, v along `axis_v`, square of
/// half-width `half_m` centred on `centre` (ECEF; only its projection on the axes matters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunMapping {
    pub centre: DVec3,
    pub axis_u: DVec3,
    pub axis_v: DVec3,
    pub half_m: f64,
}

/// GPU layout of `ShadowFrame` (shaders/shadow.slang).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ShadowFrameGpu {
    o0: [f32; 4],
    du: [f32; 4],
    dv: [f32; 4],
    s: [f32; 4],
    up: [f32; 4],
    zr: [f32; 4],
    rows: [u32; 4],
}

struct Build {
    map: SunMapping,
    strength: f64,
    rows: u32,
    sun: DVec3,
    time_s: f64,
    next_row: u32,
}

/// A dissolve in progress from the previous published map to the current one.
struct Fade {
    prev: SunMapping,
    frame: u32,
    frames: u32,
}

/// Rows of the affine map from (u, v, 1) on `next` to u and v on `prev`, for the line parallel
/// to the sun through each texel, matched at the height of `pivot` (the camera).
fn remap(prev: &SunMapping, next: &SunMapping, pivot: DVec3) -> [[f64; 3]; 2] {
    let s = next.axis_u.cross(next.axis_v);
    let origin = next.centre + s * (pivot - next.centre).dot(s) - (next.axis_u + next.axis_v) * next.half_m;
    let k = 0.5 / prev.half_m;
    [prev.axis_u, prev.axis_v].map(|a| {
        let step = |b: DVec3| b.dot(a) * 2.0 * next.half_m * k;
        [step(next.axis_u), step(next.axis_v), (origin - prev.centre).dot(a) * k + 0.5]
    })
}

/// Build settings (defaults: the consts above; `STW_SHADOW=dt=M,fp=X,slices=N,steps=N,calm=N,strips=N`
/// overrides them for experiments, fp as a multiple of the texel).
#[derive(Clone, Copy, Debug)]
pub struct ShadowSettings {
    pub max_step_m: f64,
    pub fp_texels: f64,
    pub slices: u32,
    pub steps: u32,
    pub calm: u32,
    pub strips: u32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        let mut s = ShadowSettings { max_step_m: MAX_STEP_M, fp_texels: FP_TEXELS, slices: SLICES, steps: STEPS, calm: CALM_FACTOR, strips: FADE_STRIPS };
        if let Ok(spec) = std::env::var("STW_SHADOW") {
            for kv in spec.split(',').filter(|x| !x.trim().is_empty()) {
                let (k, v) = kv.split_once('=').unwrap_or_else(|| panic!("STW_SHADOW: {kv:?} is not key=value"));
                let f: f64 = v.trim().parse().unwrap_or_else(|_| panic!("STW_SHADOW: bad value in {kv:?}"));
                match k.trim() {
                    "dt" => s.max_step_m = f,
                    "fp" => s.fp_texels = f,
                    "slices" => s.slices = f as u32,
                    "steps" => s.steps = f as u32,
                    "calm" => s.calm = f as u32,
                    "strips" => s.strips = f as u32,
                    x => panic!("STW_SHADOW: unknown key {x:?}"),
                }
            }
            eprintln!("clouds.shadow: {s:?}");
        }
        s
    }
}

pub struct ShadowPass {
    pub settings: ShadowSettings,
    state: SharedCloudState,
    ranges_pipeline: wgpu::RenderPipeline,
    partial_pipeline: wgpu::RenderPipeline,
    resolve_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    partial_layout: wgpu::BindGroupLayout,
    /// Cloud layer height ranges per RANGE_CELL x RANGE_CELL cells (pass 0, once per build).
    ranges_view: wgpu::TextureView,
    uniform: wgpu::Buffer,
    back: wgpu::Texture,
    back_view: wgpu::TextureView,
    /// Optical-depth shares of one slice: SIZE x PART_COLS by 3 x PART_ROWS x rows.
    partial_view: wgpu::TextureView,
    resolve_bind: wgpu::BindGroup,
    bind: Option<wgpu::BindGroup>,
    partial_bind: Option<wgpu::BindGroup>,
    build: Option<Build>,
    /// The completed build waiting to be copied to the published texture (next frame).
    pending: Option<Build>,
    published: Option<Build>,
    fade: Option<Fade>,
    fade_pipeline: wgpu::RenderPipeline,
    fade_uniform: wgpu::Buffer,
    fade_bind: wgpu::BindGroup,
    /// The maps the published texture dissolves between.
    fade_maps: [wgpu::Texture; 2],
    last_time: f64,
    last_camera: DVec3,
    fast: bool,
    /// `CloudState::field_gen` the bind groups were made for.
    field_gen: u64,
}

fn map_texture(gpu: &GpuContext, label: &str, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// The published texture (import it into the graph as [`SUN_TRANSMITTANCE`]).
pub fn create_texture(gpu: &GpuContext) -> wgpu::Texture {
    map_texture(gpu, "clouds.sun_transmittance", wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT)
}

/// Sun-space axes for a sun direction: u horizontal-ish (perpendicular to the sun and the
/// Earth's axis), v completing the right-handed frame. Deterministic in `sun`.
fn axes(sun: DVec3) -> (DVec3, DVec3) {
    let k = if sun.z.abs() < 0.99 { DVec3::Z } else { DVec3::X };
    let u = k.cross(sun).normalize();
    (u, sun.cross(u))
}

/// Where a map serves a camera best: its centre, half-width and strength (0: no shadows). A
/// centre at the camera itself puts the ground below it `h cos(sun elevation)` off, outside
/// the map from about 48 km up. `current`: the half-width in use, kept within 5% of a step so
/// that hovering at one does not flip the map.
fn placement(camera: DVec3, current: Option<f64>) -> (DVec3, f64, f64) {
    let (lat, lon, h) = WGS84.ecef_to_geodetic(camera);
    if h <= FOCUS_M {
        return (camera, HALF_M, 1.0);
    }
    let step = |h: f64| (h / WIDEN_M).log2().ceil().exp2().clamp(1.0, MAX_WIDEN);
    let kept = current.map(|c| c / HALF_M).filter(|c| (step(h / 1.05)..=step(h * 1.05)).contains(c));
    let widen = kept.unwrap_or_else(|| step(h));
    let x = ((h - FADE_OUT_M[0]) / (FADE_OUT_M[1] - FADE_OUT_M[0])).clamp(0.0, 1.0);
    (WGS84.geodetic_to_ecef(lat, lon, FOCUS_M), HALF_M * widen, 1.0 - x * x * (3.0 - 2.0 * x))
}

/// Mapping for a camera and sun: centre snapped to whole texels in sun space.
pub fn mapping(camera: DVec3, sun: DVec3) -> SunMapping {
    let (focus, half_m, _) = placement(camera, None);
    lattice(focus, half_m, sun)
}

fn lattice(camera: DVec3, half_m: f64, sun: DVec3) -> SunMapping {
    let (axis_u, axis_v) = axes(sun);
    let texel = 2.0 * half_m / SIZE as f64;
    // Rotate the texel lattice about a nearby fixed ECEF point. A changing sun
    // would otherwise rotate it about Earth's centre, scrambling the subtexel
    // phase on every atlas refresh, even with a stationary camera.
    let anchor = (camera / 16_384.0).round() * 16_384.0;
    let snap = |axis| anchor.dot(axis) + ((camera - anchor).dot(axis) / texel).round() * texel;
    let cu = snap(axis_u);
    let cv = snap(axis_v);
    SunMapping { centre: axis_u * cu + axis_v * cv, axis_u, axis_v, half_m }
}

impl ShadowPass {
    pub fn new(gpu: &GpuContext, state: SharedCloudState) -> ShadowPass {
        let settings = ShadowSettings::default();
        let dev = &gpu.device;
        let vis = wgpu::ShaderStages::FRAGMENT;
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 33,
            visibility: vis,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<ShadowFrameGpu>() as u64) },
            count: None,
        };
        let mut entries = CloudField::layout_entries(vis);
        entries.push(uniform_entry);
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("clouds.shadow_ranges"), entries: &entries });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 36,
            visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        });
        let partial_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(SHADOW_PASS), entries: &entries });
        let resolve_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clouds.shadow_resolve"),
            entries: &[
                uniform_entry,
                wgpu::BindGroupLayoutEntry {
                    binding: 35,
                    visibility: vis,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let module = gpu.shader_module(SHADOW_PASS, crate::pass::spirv::SHADOW);
        let pipeline = |label: &str, l: &wgpu::BindGroupLayout, entry: &str, format: wgpu::TextureFormat| {
            let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(l)], immediate_size: 0 });
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let ranges_pipeline = pipeline("clouds.shadow_ranges", &layout, "fs_ranges", RANGE_FORMAT);
        let partial_pipeline = pipeline(SHADOW_PASS, &partial_layout, "fs_partial", PARTIAL_FORMAT);
        let resolve_pipeline = pipeline("clouds.shadow_resolve", &resolve_layout, "fs_resolve", FORMAT);
        let uniform = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds.shadow_frame"),
            size: UNIFORM_STRIDE * CATCH_UP as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let back = map_texture(gpu, "clouds.sun_transmittance_back", wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let back_view = back.create_view(&Default::default());
        let partial = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds.shadow_partial"),
            size: wgpu::Extent3d { width: SIZE * PART_COLS, height: 3 * PART_ROWS * (SIZE / settings.slices).max(FAST_ROWS), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PARTIAL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let partial_view = partial.create_view(&Default::default());
        let ranges = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds.shadow_ranges"),
            size: wgpu::Extent3d { width: 2 * SIZE / RANGE_CELL, height: SIZE / RANGE_CELL, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: RANGE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let ranges_view = ranges.create_view(&Default::default());
        let resolve_bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds.shadow_resolve"),
            layout: &resolve_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 33, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &uniform, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<ShadowFrameGpu>() as u64) }) },
                wgpu::BindGroupEntry { binding: 35, resource: wgpu::BindingResource::TextureView(&partial_view) },
            ],
        });
        let map_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let fade_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clouds.shadow_fade"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 45, visibility: vis, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(32) }, count: None },
                map_entry(46),
                map_entry(47),
                wgpu::BindGroupLayoutEntry { binding: 48, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let fade_pipeline = pipeline("clouds.shadow_fade", &fade_layout, "fs_fade", FORMAT);
        let fade_uniform = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("clouds.shadow_fade"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let fade_maps = ["prev", "next"].map(|n| map_texture(gpu, &format!("clouds.sun_transmittance_{n}"), wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST));
        let fade_views = fade_maps.each_ref().map(|t| t.create_view(&Default::default()));
        let fade_sampler = dev.create_sampler(&wgpu::SamplerDescriptor { label: Some("clouds.shadow_fade"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let fade_bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds.shadow_fade"),
            layout: &fade_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 45, resource: fade_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 46, resource: wgpu::BindingResource::TextureView(&fade_views[0]) },
                wgpu::BindGroupEntry { binding: 47, resource: wgpu::BindingResource::TextureView(&fade_views[1]) },
                wgpu::BindGroupEntry { binding: 48, resource: wgpu::BindingResource::Sampler(&fade_sampler) },
            ],
        });
        ShadowPass {
            settings,
            fade: None,
            fade_pipeline,
            fade_uniform,
            fade_bind,
            fade_maps,
            state,
            ranges_pipeline,
            partial_pipeline,
            resolve_pipeline,
            layout,
            partial_layout,
            ranges_view,
            uniform,
            back,
            back_view,
            partial_view,
            resolve_bind,
            bind: None,
            partial_bind: None,
            build: None,
            pending: None,
            field_gen: 0,
            published: None,
            last_time: 0.0,
            last_camera: DVec3::ZERO,
            fast: false,
        }
    }

    fn needs_build(&self, camera: DVec3, sun: DVec3, time_s: f64) -> bool {
        let Some(p) = self.pending.as_ref().or(self.published.as_ref()) else { return true };
        let (focus, half_m, strength) = placement(camera, Some(p.map.half_m));
        if strength == 0.0 && p.strength == 0.0 {
            return false; // blank map, too high for shadows
        }
        let off = focus - p.map.centre;
        let moved = off.dot(p.map.axis_u).abs().max(off.dot(p.map.axis_v).abs()) > half_m / 8.0;
        moved || half_m != p.map.half_m || (strength - p.strength).abs() > 0.02 || p.sun.angle_between(sun) > SUN_EPS_RAD || time_s != p.time_s
    }
}

const SHADOW_WRITES: &[ResourceId] = &[SUN_TRANSMITTANCE];

impl Pass for ShadowPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: SHADOW_PASS, kind: PassKind::Copy, reads: &[], writes: SHADOW_WRITES, max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut st = self.state.lock().unwrap();
        let f = st.frame;
        let shell = st.field.shell_m;
        // history reset (path start, teleport, `set_field`): clouds.bake's begin_frame cleared
        // frame.reset already; frames restarts at 1 on that frame
        if st.frames <= 1 {
            self.build = None;
            self.pending = None;
            self.published = None;
            self.fade = None;
            if st.field_gen != self.field_gen {
                self.field_gen = st.field_gen;
                self.bind = None;
            }
        }
        // Publish the build completed last frame (its mapping went to the app at the end of
        // that frame's record, so lighting reads both from this frame on).
        if let Some(b) = self.pending.take() {
            let front = ctx.resources.texture(SUN_TRANSMITTANCE).clone();
            let size = wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
            // Dissolve over the build's own length: the next publish comes later than that.
            let frames = SIZE / b.rows;
            self.fade = self.published.as_ref().filter(|_| frames > 1).map(|p| Fade { prev: p.map, frame: 0, frames });
            let enc = ctx.encoder();
            if self.fade.is_some() {
                enc.copy_texture_to_texture(front.as_image_copy(), self.fade_maps[0].as_image_copy(), size);
                enc.copy_texture_to_texture(self.back.as_image_copy(), self.fade_maps[1].as_image_copy(), size);
            } else {
                enc.copy_texture_to_texture(self.back.as_image_copy(), front.as_image_copy(), size);
            }
            self.published = Some(b);
        }
        if let (Some(fade), Some(p)) = (self.fade.as_mut(), self.published.as_ref()) {
            fade.frame += 1;
            let [pu, pv] = remap(&fade.prev, &p.map, placement(f.camera_ecef, None).0);
            // The whole map on its first frame (its placement is new), then a strip per frame.
            // The last round of strips is the new map alone.
            let strips = self.settings.strips.clamp(1, fade.frames);
            let w = f64::from((fade.frame + strips - 1).min(fade.frames)) / f64::from(fade.frames);
            let (y0, rows) = if fade.frame == 1 { (0, SIZE) } else { (fade.frame % strips * (SIZE / strips), SIZE / strips) };
            let u: [[f32; 4]; 2] = [[pu[0], pu[1], pu[2], w].map(|x| x as f32), [pv[0], pv[1], pv[2], 0.0].map(|x| x as f32)];
            ctx.gpu.queue.write_buffer(&self.fade_uniform, 0, bytemuck::bytes_of(&u));
            let view = ctx.resources.texture(SUN_TRANSMITTANCE).create_view(&Default::default());
            let mut pass = ctx.encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds.shadow_fade"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.fade_pipeline);
            pass.set_bind_group(0, &self.fade_bind, &[]);
            pass.set_scissor_rect(0, y0, SIZE, rows);
            pass.draw(0..3, 0..1);
            drop(pass);
            if fade.frame >= fade.frames {
                self.fade = None;
            }
        }
        // Never mix weather times from different rows in a fast replay.
        let dt = f.seconds_since_snapshot - self.last_time;
        let travel = (f.camera_ecef - self.last_camera).length();
        self.last_camera = f.camera_ecef;
        let fast = accelerated(dt, self.fast);
        self.last_time = f.seconds_since_snapshot;
        if fast != self.fast {
            self.build = None;
            self.fast = fast;
        }
        let sun = f.sun_dir;
        if sun.length_squared() == 0.0 {
            return;
        }
        if self.build.is_none() && self.needs_build(f.camera_ecef, sun, f.seconds_since_snapshot) {
            let (la, lo, _) = WGS84.ecef_to_geodetic(f.camera_ecef);
            let low = sun.dot(stw_planet_shape::ellipsoid::normal_from_geodetic(la, lo)) < LOW_SUN_DEG.to_radians().sin();
            let current = self.pending.as_ref().or(self.published.as_ref()).map(|p| p.map.half_m);
            let (focus, half_m, strength) = placement(f.camera_ecef, current);
            let slow = self.settings.calm * self.settings.slices;
            let frames = if low {
                LOW_SUN_FACTOR * self.settings.slices
            } else if current.is_some() && calm(slow, dt, travel, half_m) {
                slow
            } else {
                self.settings.slices
            };
            let rows = if fast { SIZE } else { SIZE / frames };
            self.build = Some(Build { map: lattice(focus, half_m, sun), strength, rows, sun, time_s: f.seconds_since_snapshot, next_row: 0 });
        }
        if self.build.is_none() {
            return;
        }
        let set = self.settings;
        let cam = f.camera_ecef;
        let (lat, lon, h_cam) = WGS84.ecef_to_geodetic(cam);
        let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
        let e2 = 1.0 - (WGS84.b * WGS84.b) / (WGS84.a * WGS84.a);
        let w = 1.0 - e2 * lat.sin().powi(2);
        let r_gauss = (WGS84.a / w.sqrt() * WGS84.a * (1.0 - e2) / w.powf(1.5)).sqrt();
        if self.bind.is_none() {
            let mut e = st.field.bind_entries();
            e.push(wgpu::BindGroupEntry { binding: 33, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.uniform, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<ShadowFrameGpu>() as u64) }) });
            self.bind = Some(ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("clouds.shadow_ranges"), layout: &self.layout, entries: &e }));
            e.push(wgpu::BindGroupEntry { binding: 36, resource: wgpu::BindingResource::TextureView(&self.ranges_view) });
            self.partial_bind = Some(ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(SHADOW_PASS), layout: &self.partial_layout, entries: &e }));
        }
        let subs = if self.published.is_none() && self.pending.is_none() { CATCH_UP } else { 1 };
        let scale = if fast { FAST_SCALE } else { 1 };
        let grid = SIZE / scale;
        let rn = grid / RANGE_CELL;
        let queue = ctx.gpu.queue.clone();
        let enc = ctx.encoder();
        for sub in 0..subs {
            let b = self.build.as_mut().unwrap();
            let row0 = b.next_row;
            let rows = b.rows.min(SIZE - row0);
            let m = b.map;
            let texel = 2.0 * m.half_m / grid as f64;
            // A point on texel (0, 0)'s line, near the camera: remove the offset's sun component.
            let c0 = m.centre + (m.axis_u + m.axis_v) * (texel * 0.5 - m.half_m) - cam;
            let o0 = c0 - b.sun * c0.dot(b.sun);
            let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
            let g = ShadowFrameGpu {
                o0: v4(o0, texel * set.fp_texels),
                du: v4(m.axis_u * texel, r_gauss + h_cam),
                dv: v4(m.axis_v * texel, h_cam),
                s: v4(b.sun, set.steps as f64),
                up: v4(up, 0.0),
                zr: [shell.0 as f32, shell.1 as f32, b.strength as f32, set.max_step_m as f32],
                rows: [row0, rows, grid, scale],
            };
            let off = sub as u64 * UNIFORM_STRIDE;
            queue.write_buffer(&self.uniform, off, bytemuck::bytes_of(&g));
            let mut passes = Vec::with_capacity(3);
            if row0 == 0 {
                passes.push((&self.ranges_view, &self.ranges_pipeline, self.bind.as_ref().unwrap(), (0, 0, 2 * rn, rn)));
            }
            let scratch_rows = if fast { FAST_ROWS } else { rows };
            passes.push((&self.partial_view, &self.partial_pipeline, self.partial_bind.as_ref().unwrap(), (0, 0, SIZE * PART_COLS, 3 * PART_ROWS * scratch_rows)));
            passes.push((&self.back_view, &self.resolve_pipeline, &self.resolve_bind, (0, row0, SIZE, rows)));
            for (view, pipeline, bind, scissor) in passes {
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(SHADOW_PASS),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                p.set_pipeline(pipeline);
                p.set_bind_group(0, bind, &[off as u32]);
                p.set_scissor_rect(scissor.0, scissor.1, scissor.2, scissor.3);
                p.draw(0..3, 0..1);
            }
            b.next_row += rows;
            if b.next_row >= SIZE {
                let done = self.build.take().unwrap();
                st.sun_map = Some(done.map);
                self.pending = Some(done);
                break;
            }
        }
    }
}

#[cfg(test)]
mod mapping_tests {
    #[test]
    fn fast_shadow_layout_and_hysteresis() {
        assert_eq!(super::FAST_ROWS * super::SIZE, (super::SIZE / super::FAST_SCALE).pow(2));
        assert!(!super::accelerated(1.0 / 30.0, false));
        assert!(super::accelerated(2.4, false));
        assert!(super::accelerated(0.2, true));
        assert!(!super::accelerated(0.2, false));
        assert!(!super::accelerated(0.04, true));
    }

    use super::*;

    /// Views at 100 FPS build slowly; time lapses, 30 FPS exports and fast flight do not.
    #[test]
    fn calm_builds() {
        let n = CALM_FACTOR * SLICES;
        assert!(calm(n, 0.01, 0.0, HALF_M) && calm(n, 0.01, 2.5, HALF_M));
        assert!(!calm(n, 1.0 / 30.0, 0.0, HALF_M) && !calm(n, 0.1, 0.0, HALF_M));
        assert!(!calm(n, 0.01, 10.0, HALF_M) && calm(n, 0.01, 10.0, 2.0 * HALF_M));
    }

    /// Ground below and around a high camera keeps full-strength shadows (inside the 12.5%
    /// edge fade), whatever the sun; ground views keep the map centred on the camera.
    #[test]
    fn high_cameras_keep_cloud_shadows_below_them() {
        let (lat, lon) = (40.7f64.to_radians(), -111.8f64.to_radians());
        let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
        let east = DVec3::Z.cross(up).normalize();
        let at = |h| WGS84.geodetic_to_ecef(lat, lon, h);
        for h in [1_500.0, 10_000.0, 30_000.0, 60_000.0, 100_000.0, 190_000.0] {
            for el in [5f64, 30.0, 60.0] {
                let el = el.to_radians();
                let m = mapping(at(h), up * el.sin() + east * el.cos());
                let ground = at(1_300.0) + up.cross(east) * h.min(100_000.0);
                for a in [m.axis_u, m.axis_v] {
                    let x = (ground - m.centre).dot(a).abs() / m.half_m;
                    assert!(x < 0.75, "h {h} el {el}: ground at {x} of the half-width");
                }
                assert_eq!(placement(at(h), None).2, 1.0);
            }
        }
        assert_eq!(placement(at(4_000.0), None), (at(4_000.0), HALF_M, 1.0));
        assert_eq!(placement(at(1e6), None).2, 0.0);
        // Hovering at a step keeps the map in use; leaving it by more than 5% does not.
        let half = |h, now| placement(at(h), Some(now)).1;
        assert_eq!([half(23_900.0, HALF_M), half(24_100.0, HALF_M), half(25_500.0, HALF_M)], [HALF_M, HALF_M, 2.0 * HALF_M]);
        assert_eq!([half(24_100.0, 2.0 * HALF_M), half(23_900.0, 2.0 * HALF_M), half(22_500.0, 2.0 * HALF_M)], [2.0 * HALF_M, 2.0 * HALF_M, HALF_M]);
        assert_eq!(half(90_000.0, HALF_M), 4.0 * HALF_M);
    }

    /// The dissolve moves the old map by whole texels when only the camera moved, and by
    /// little at the camera when the sun turned (the centres sit in planes through Earth's
    /// centre, so a naive remap is off by kilometres).
    #[test]
    fn fade_remap_keeps_ground_points() {
        let cam = DVec3::new(-1_800_000.0, -4_470_000.0, 4_140_000.0);
        let sun = DVec3::new(-0.5, -0.6, 0.62).normalize();
        let (a, b) = (mapping(cam, sun), mapping(cam + DVec3::new(900.0, -700.0, 300.0), sun));
        let [u, v] = remap(&a, &b, cam);
        for (row, unit) in [(u, [1.0, 0.0]), (v, [0.0, 1.0])] {
            assert!((row[0] - unit[0]).abs() < 1e-12 && (row[1] - unit[1]).abs() < 1e-12);
            let shift = row[2] * f64::from(SIZE);
            assert!((shift - shift.round()).abs() < 1e-5, "{shift}");
        }
        let c = mapping(cam, (sun + DVec3::new(0.0, 0.0, 0.002)).normalize());
        let [u, v] = remap(&a, &c, cam);
        let at = |m: &SunMapping, k: DVec3| [m.axis_u, m.axis_v].map(|x| (cam - m.centre).dot(x) / (2.0 * m.half_m) + 0.5 + k.dot(x) / (2.0 * m.half_m));
        let (q, want) = (at(&c, DVec3::ZERO), at(&a, DVec3::ZERO));
        for (row, w) in [(u, want[0]), (v, want[1])] {
            assert!((row[0] * q[0] + row[1] * q[1] + row[2] - w).abs() * f64::from(SIZE) < 1e-3);
        }
    }

    #[test]
    fn changing_sun_preserves_local_anchor_phase() {
        let pivot = DVec3::new(0.0, 0.0, 388.0 * 16384.0);
        let camera = pivot + DVec3::new(450.0, 1900.0, 3000.0);
        let texel = 2.0 * HALF_M / SIZE as f64;
        for x in [0.2, 0.205] {
            let m = mapping(camera, DVec3::new(x, 0.3, 1.0).normalize());
            for axis in [m.axis_u, m.axis_v] {
                let p = (pivot - m.centre).dot(axis) / texel;
                assert!((p - p.round()).abs() < 1e-8);
                assert!((camera - m.centre).dot(axis).abs() <= 0.5 * texel);
            }
        }
    }
}
