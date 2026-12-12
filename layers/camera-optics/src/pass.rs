//! The observer as render-core passes: `camera_optics.meter_clear`, `.meter`,
//! `.meter_readback`, `.observe`, `.blur_h`, `.finish`.
//!
//! Reads `color.hdr` (render-core contract: linear Rec.709 radiance times
//! `pre_exposure`, `Rgba16Float`), writes `color.display` (`Rgba8Unorm`, sRGB-encoded
//! bytes at output resolution, owned by this layer). The meter histogram reaches the
//! CPU through a ring of mapped buffers without waiting; observer state is updated on
//! the CPU from it (see [`CameraOptics::poll_histogram`]).

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, TransientDesc};

use crate::exposure::{CameraSettings, HIST_BINS, PRE_EXPOSURE_TARGET};
use crate::eye::{Display, EyeState, acuity_sigma_deg, ferwerda_scales};
use crate::photometry::{KM_PHOTOPIC, SCOTOPIC_FROM_REC709, SP_RATIO_D65, XYZ_TO_REC709};

pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const COLOR_DISPLAY: ResourceId = ResourceId::Shared("color.display");
const HIST: ResourceId = ResourceId::Shared("camera_optics.histogram");
const LINEAR: ResourceId = ResourceId::Transient("camera_optics.linear");
const BLUR_TMP: ResourceId = ResourceId::Transient("camera_optics.blur_tmp");

/// SPIR-V of `shaders/optics.slang`.
pub const OPTICS_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/optics.spv"));

/// A camera: what produced a reference photograph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraObserver {
    pub settings: CameraSettings,
    /// Per-channel gains applied to scene RGB (1, 1, 1 = daylight white balance, D65).
    pub white_balance: [f64; 3],
    /// Full-well capacity at ISO 100, electrons (typical large-pixel sensor; UNVERIFIED,
    /// to be replaced by an EMVA 1288 characterisation per reference camera).
    pub full_well_iso100: f64,
    /// Read noise, electrons RMS (typical at high ISO; UNVERIFIED).
    pub read_noise_e: f64,
    /// Natural (cos^4) vignetting on or off.
    pub vignetting: bool,
    /// Measured lens vignetting (camera-optics-0013): lensfun's `pa` model, relative
    /// illumination `1 + k1 r^2 + k2 r^4 + k3 r^6` with r = 1 at the image half-diagonal
    /// (Hugin normalisation of the lensfun database). Replaces cos^4 when set (the
    /// measurement includes it). `None`: cos^4 per [`Self::vignetting`].
    pub lens_vignetting: Option<[f64; 3]>,
    /// Deep-shadow chroma reduction of real camera JPEGs (camera-optics-0013, on by default):
    /// [`shadow_chroma_factor`] of display L*.
    pub shadow_chroma: bool,
    /// Lens blur sigma in output pixels (0 = perfect lens).
    pub lens_sigma_px: f64,
    /// Noise seed; noise is a pure function of (pixel, frame index, seed).
    pub seed: u32,
    /// Response curve from sensor signal (fraction of saturation) to display value.
    pub response: CameraResponse,
}

/// Camera response curve (sensor signal as a fraction of saturation to the encoded value).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraResponse {
    /// The first slice's stand-in: a shoulder `(1 - exp(-1.4 x)) / (1 - exp(-1.4))`, then
    /// the sRGB encoding. No toe: lifts the darkest stops about 3x above measured cameras.
    #[default]
    StandIn,
    /// Measured consumer digital cameras (atmosphere-0013): the median of the 25 digital
    /// camera curves in Columbia's DoRF database (Grossberg and Nayar 2003: Sony DSC-S315
    /// x 18, Fuji FinePix 2900Z x 3, Canon Optura x 4), fitted as
    /// `x^n / (x^n + k^n) (1 + k^n)` with n = 1.0976, k = 0.2343 (rms 0.004, max 0.014),
    /// x = 1.4677 times the signal so the meter's 10.4% lands on 118 of 255 (ISO 12232 SOS).
    /// Replaces curve and sRGB encoding: DoRF curves map irradiance to the final pixel.
    DorfDigitalMedian,
    /// Measured phone rendering (camera-optics-0003): population median of 46 daylight HDR+
    /// burst pairs (Hasinoff et al. 2016; merged linear raw vs the phone's own JPEG) relative
    /// to the engine's meter: per-channel curve [`PHONE_CURVE`] of x = signal / 10.4% of
    /// saturation (the metered level), saturation [`PHONE_SATURATION`], sRGB. No sensor clip.
    /// Held out (36 scenes): darker than `DorfDigitalMedian` (frame L* 42 vs 51, as the
    /// phone JPEGs), highlights rolled off. A global stand-in for HDR+'s local tone mapping.
    PhoneHdrPlus,
    /// Measured camera rendering (camera-optics-0003): population median of 35 daylight raw
    /// files (up to 2 per camera model) on raw.pixls.us against each camera's embedded JPEG, same
    /// form as `PhoneHdrPlus` with [`CAMERA_CURVE`] and [`CAMERA_SATURATION`].
    CameraMedian,
}

/// [`CameraResponse::PhoneHdrPlus`] tone curve: linear display value at log2 x = -9, -8,
/// ..., 5 (x = sensor signal over the metered level), the population median smoothed
/// (Gaussian, 0.5 stop) and made monotonic (`tools/hdrplus_fit.py`,
/// `$STW_DATA/derived/camera-optics/profile_fit_v2.json`). Interpolated in log-log, linear
/// below the first knot, rising to 1 at log2 x = 6. Must match `optics.slang`.
pub const PHONE_CURVE: [f32; 15] =
    [0.0001, 0.00012, 0.00023, 0.00025, 0.00034, 0.00078, 0.00324, 0.01465, 0.0541, 0.1451, 0.25668, 0.3648, 0.50086, 0.67348, 0.84608];
/// [`CameraResponse::PhoneHdrPlus`] saturation: scale of (rgb - Y) in linear display values
/// that matches the JPEGs' mean CIELAB chroma after the curve (median of the training scenes).
pub const PHONE_SATURATION: f32 = 1.481;
/// [`CameraResponse::CameraMedian`] tone curve, as [`PHONE_CURVE`].
pub const CAMERA_CURVE: [f32; 15] =
    [0.00005, 0.00042, 0.00092, 0.00096, 0.00129, 0.00289, 0.00624, 0.01697, 0.05384, 0.15301, 0.34733, 0.60596, 0.76893, 0.83494, 0.89906];
/// [`CameraResponse::CameraMedian`] saturation.
pub const CAMERA_SATURATION: f32 = 0.984;

/// Deep-shadow chroma of camera JPEGs relative to their midtones (camera-optics-0013): knots
/// (display L*, factor). Measured on 93 daylight raw.pixls.us scenes (`tools/dark_chroma.py`):
/// median JPEG C* over the DoRF rendering of the same raw is 0.61 at L* 2-8, 0.78 at 8-15,
/// 0.80 at 15-25 and 25-40, 0.85 at 40-70 (chroma noise reduction in the shadows). Divided by
/// the midtone 0.85 so midtones are untouched: 0.72, 0.92, 0.94, then 1 from L* 40 (the
/// 25-40 band's 0.94 is merged into the ramp). Phones go further (0.52 / 1.00), not used.
/// Must match `optics.slang`.
pub const SHADOW_CHROMA: [[f32; 2]; 4] = [[5.0, 0.72], [11.5, 0.92], [20.0, 0.94], [40.0, 1.0]];

/// Below this display L* the factor is 1: the population has no pixels there to measure
/// (and space, where the darkest pixels are sensor grain, stays unchanged).
pub const SHADOW_CHROMA_MIN_L: f32 = 2.0;

/// [`SHADOW_CHROMA`] at display L*: 1 below [`SHADOW_CHROMA_MIN_L`], the first knot's
/// value from there to the first knot, piecewise linear between knots, the last value above.
pub fn shadow_chroma_factor(l: f32) -> f32 {
    let k = SHADOW_CHROMA;
    if l < SHADOW_CHROMA_MIN_L {
        return 1.0;
    }
    if l <= k[0][0] {
        return k[0][1];
    }
    for w in k.windows(2) {
        if l <= w[1][0] {
            return w[0][1] + (w[1][1] - w[0][1]) * (l - w[0][0]) / (w[1][0] - w[0][0]);
        }
    }
    k[k.len() - 1][1]
}

impl CameraObserver {
    pub fn new(settings: CameraSettings) -> Self {
        Self { settings, white_balance: [1.0; 3], full_well_iso100: 30_000.0, read_noise_e: 3.0, vignetting: true, lens_vignetting: None, shadow_chroma: true, lens_sigma_px: 0.0, seed: 1, response: CameraResponse::StandIn }
    }
}

/// A source of veiling glare for the eye (the Sun or Moon disc, a bright star).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlareSource {
    /// Unit direction to the source, same frame as [`ViewParams`].
    pub dir: [f64; 3],
    /// Illuminance the source produces at the eye, normal to `dir`, lux.
    pub illuminance_lux: f64,
    /// Linear Rec.709 colour with luminance 1.
    pub rgb: [f64; 3],
}

/// The human eye looking at a display.
#[derive(Clone, Debug, PartialEq)]
pub struct EyeObserver {
    pub state: EyeState,
    pub display: Display,
    /// Observer age, years (glare grows steeply after about 50).
    pub age: f64,
    /// Eye pigmentation factor p of CIE 146 (0 very dark, 0.5 brown, 1 light blue).
    pub pigmentation: f64,
    /// CIE xy chromaticity given to the rod signal (the "blue shift" of night scenes).
    pub scotopic_tint_xy: [f64; 2],
    /// At most two glare sources (Sun and Moon) at M2.
    pub glare: Vec<GlareSource>,
}

impl EyeObserver {
    pub fn new(state: EyeState) -> Self {
        Self { state, display: Display { peak_cd_m2: 200.0 }, age: 25.0, pigmentation: 0.5, scotopic_tint_xy: [0.25, 0.25], glare: Vec::new() }
    }
}

/// Which observer turns the scene into display pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Observer {
    Camera(CameraObserver),
    Eye(EyeObserver),
}

impl Observer {
    /// Luminance (cd/m^2) the observer is adapted or exposed to: the camera's metered
    /// average for its settings, or the eye's adaptation luminance.
    pub fn adapt_luminance(&self) -> f64 {
        match self {
            Observer::Camera(c) => {
                let s = c.settings;
                s.f_number * s.f_number * crate::exposure::METER_K / (s.shutter_s * s.iso)
            }
            Observer::Eye(e) => e.state.adapt_luminance(),
        }
    }
    /// `pre_exposure` for the frame (render-core `frame.uniforms`).
    pub fn pre_exposure(&self) -> f64 {
        PRE_EXPOSURE_TARGET * KM_PHOTOPIC / self.adapt_luminance()
    }
}

/// Camera geometry the observer needs (vignetting, glare angles, acuity in degrees).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewParams {
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub fov_y_deg: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct OpticsParams {
    dims: [u32; 4],
    misc: [u32; 4],
    scale: [f32; 4],
    scot: [f32; 4],
    sensor: [f32; 4],
    view: [f32; 4],
    wb: [f32; 4],
    cam_fwd: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    glare_dir: [[f32; 4]; 2],
    glare_rgb: [[f32; 4]; 2],
    lens: [f32; 4],
}

fn v4(v: [f64; 3], w: f64) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, w as f32]
}

/// Linear Rec.709 colour with luminance 1 for a CIE xy chromaticity.
pub fn rgb_from_xy(xy: [f64; 2]) -> [f64; 3] {
    let xyz = [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]];
    std::array::from_fn(|r| (0..3).map(|k| XYZ_TO_REC709[r][k] * xyz[k]).sum())
}

/// Blur sigma (px) and radius for the eye's acuity at adaptation luminance `la`.
pub fn acuity_blur_px(la: f64, fov_y_deg: f64, height: u32) -> (f64, u32) {
    let sigma = acuity_sigma_deg(la) / (fov_y_deg / height as f64);
    blur_radius(sigma)
}

fn blur_radius(sigma: f64) -> (f64, u32) {
    if sigma < 0.3 { (sigma, 0) } else { (sigma, ((3.0 * sigma).ceil() as u32).min(24)) }
}

fn params(obs: &Observer, view: &ViewParams, pre_exposure: f64, w: u32, h: u32, frame: u64) -> OpticsParams {
    let tan_half = (0.5 * view.fov_y_deg.to_radians()).tan();
    let mut p = OpticsParams {
        dims: [w, h, 0, frame as u32],
        scot: v4(SCOTOPIC_FROM_REC709, 0.0),
        view: [tan_half as f32, w as f32 / h as f32, 0.0, SP_RATIO_D65 as f32],
        cam_fwd: v4(view.forward, 0.0),
        cam_right: v4(view.right, 0.0),
        cam_up: v4(view.up, 0.0),
        ..Default::default()
    };
    match obs {
        Observer::Camera(c) => {
            let (sigma, r) = blur_radius(c.lens_sigma_px);
            p.misc = [c.seed, r, 0, 0];
            p.scale = [(1.0 / pre_exposure) as f32, (KM_PHOTOPIC / c.settings.saturation_luminance()) as f32, sigma as f32, 0.0];
            let fwc = c.full_well_iso100 * 100.0 / c.settings.iso;
            let resp = match c.response {
                CameraResponse::StandIn => 0.0,
                CameraResponse::DorfDigitalMedian => 1.0,
                CameraResponse::PhoneHdrPlus => 2.0,
                CameraResponse::CameraMedian => 3.0,
            };
            p.sensor = [fwc as f32, c.read_noise_e as f32, if c.vignetting { 1.0 } else { 0.0 }, resp];
            p.wb = v4(c.white_balance, if c.shadow_chroma { 1.0 } else { 0.0 });
            if let Some(k) = c.lens_vignetting {
                p.lens = v4(k, 1.0);
            }
        }
        Observer::Eye(e) => {
            let la = e.state.adapt_luminance();
            let (sigma, r) = acuity_blur_px(la, view.fov_y_deg, h);
            let n = e.glare.len().min(2);
            p.dims[2] = 1;
            p.misc = [0, r, n as u32, 0];
            let (mc, mr) = ferwerda_scales(e.display.adapt_luminance(), la);
            p.scale = [(1.0 / pre_exposure) as f32, (mc / e.display.peak_cd_m2) as f32, sigma as f32, 0.8];
            p.scot[3] = (mr / e.display.peak_cd_m2) as f32;
            p.sensor = [0.0, 0.0, 0.0, e.age as f32];
            p.view[2] = e.pigmentation as f32;
            p.wb = v4(rgb_from_xy(e.scotopic_tint_xy), 0.0);
            for (k, g) in e.glare.iter().take(2).enumerate() {
                p.glare_dir[k] = v4(g.dir, g.illuminance_lux);
                p.glare_rgb[k] = v4(g.rgb, 0.0);
            }
        }
    }
    p
}

const SLOTS: usize = 4;
const FREE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

struct Shared {
    uniforms: wgpu::Buffer,
    /// (buffer, state, frame index of the histogram it holds).
    readback: Vec<(wgpu::Buffer, Arc<AtomicU8>, AtomicU64)>,
    /// Slot written by this frame's readback copy, mapped in `after_frame`.
    pending: Mutex<Option<usize>>,
    pipelines: [wgpu::ComputePipeline; 4],
    width: u32,
    height: u32,
}

/// Owns the observer passes and the CPU side of metering.
pub struct CameraOptics {
    shared: Arc<Shared>,
    frame: u64,
}

impl CameraOptics {
    /// Registers the passes. The caller imports `color.hdr`; this creates and imports
    /// `color.display` and the histogram buffer.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("camera_optics", OPTICS_SPV);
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
        let pipelines = [pipe("meter"), pipe("observe"), pipe("blur_h"), pipe("finish")];
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_optics.params"),
            size: std::mem::size_of::<OpticsParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hist_size = (HIST_BINS * 4) as u64;
        graph.import_buffer(
            HIST,
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(HIST.name()),
                size: hist_size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        );
        let readback = (0..SLOTS)
            .map(|_| {
                let b = dev.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("camera_optics.histogram_readback"),
                    size: hist_size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (b, Arc::new(AtomicU8::new(FREE)), AtomicU64::new(0))
            })
            .collect();
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        graph.import_texture(
            COLOR_DISPLAY,
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(COLOR_DISPLAY.name()),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        let tex = TransientDesc::Texture {
            size,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        };
        graph.declare_transient(LINEAR, tex.clone());
        graph.declare_transient(BLUR_TMP, tex);
        let shared = Arc::new(Shared { uniforms, readback, pending: Mutex::new(None), pipelines, width, height });
        for stage in [Stage::MeterClear, Stage::Meter, Stage::MeterReadback, Stage::Observe, Stage::BlurH, Stage::Finish] {
            graph.add_pass(Box::new(OpticsPass { stage, shared: shared.clone(), bind: None }));
        }
        Self { shared, frame: 0 }
    }

    /// Writes this frame's observer parameters. Call before `FrameGraph::run_frame`,
    /// with the same `pre_exposure` the scene passes multiplied into `color.hdr`.
    pub fn set_frame(&mut self, gpu: &GpuContext, obs: &Observer, view: &ViewParams, pre_exposure: f64, frame: u64) {
        self.frame = frame;
        let p = params(obs, view, pre_exposure, self.shared.width, self.shared.height, frame);
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&p));
    }

    /// Call right after `FrameGraph::run_frame`: starts mapping this frame's histogram.
    pub fn after_frame(&mut self) {
        if let Some(k) = self.shared.pending.lock().unwrap().take() {
            let (buf, state, _) = &self.shared.readback[k];
            state.store(MAPPING, Ordering::SeqCst);
            let st = state.clone();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { FREE }, Ordering::SeqCst));
        }
    }

    /// Newest histogram that has arrived, with the frame index it was measured in,
    /// without waiting (None if none yet). Older arrivals are discarded.
    pub fn poll_histogram(&mut self, gpu: &GpuContext) -> Option<(u64, Vec<u32>)> {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let mut out: Option<(u64, Vec<u32>)> = None;
        for (buf, state, frame) in &self.shared.readback {
            if state.load(Ordering::SeqCst) == READY {
                let f = frame.load(Ordering::SeqCst);
                if out.as_ref().is_none_or(|o| f > o.0) {
                    out = Some((f, bytemuck::cast_slice::<u8, u32>(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec()));
                }
                buf.unmap();
                state.store(FREE, Ordering::SeqCst);
            }
        }
        out
    }

    /// Waits for the GPU and returns the newest histogram. Tools and tests only,
    /// never in a frame loop.
    pub fn read_histogram_blocking(&mut self, gpu: &GpuContext) -> Option<(u64, Vec<u32>)> {
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        self.poll_histogram(gpu)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    MeterClear,
    Meter,
    MeterReadback,
    Observe,
    BlurH,
    Finish,
}

struct OpticsPass {
    stage: Stage,
    shared: Arc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for OpticsPass {
    fn desc(&self) -> PassDesc {
        let (name, kind, reads, writes): (&'static str, PassKind, &'static [ResourceId], &'static [ResourceId]) = match self.stage {
            Stage::MeterClear => ("camera_optics.meter_clear", PassKind::Copy, &[], &[HIST]),
            Stage::Meter => ("camera_optics.meter", PassKind::Compute, &[COLOR_HDR, HIST], &[HIST]),
            Stage::MeterReadback => ("camera_optics.meter_readback", PassKind::Copy, &[HIST], &[]),
            Stage::Observe => ("camera_optics.observe", PassKind::Compute, &[COLOR_HDR], &[LINEAR]),
            Stage::BlurH => ("camera_optics.blur_h", PassKind::Compute, &[LINEAR], &[BLUR_TMP]),
            Stage::Finish => ("camera_optics.finish", PassKind::Compute, &[BLUR_TMP], &[COLOR_DISPLAY]),
        };
        PassDesc { name, kind, reads, writes, max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = self.shared.clone();
        match self.stage {
            Stage::MeterClear => {
                let hist = ctx.resources.buffer(HIST);
                ctx.encoder().clear_buffer(hist, 0, None);
                return;
            }
            Stage::MeterReadback => {
                let mut pending = sh.pending.lock().unwrap();
                if let Some(k) = sh.readback.iter().position(|(_, s, _)| s.load(Ordering::SeqCst) == FREE) {
                    sh.readback[k].1.store(COPIED, Ordering::SeqCst);
                    sh.readback[k].2.store(ctx.frame_index, Ordering::SeqCst);
                    let src = ctx.resources.buffer(HIST);
                    ctx.encoder().copy_buffer_to_buffer(src, 0, &sh.readback[k].0, 0, (HIST_BINS * 4) as u64);
                    *pending = Some(k);
                }
                return;
            }
            _ => {}
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let u = wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() };
            let tv = |binding, id| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(r.view(id)) };
            let (pipe, entries) = match self.stage {
                Stage::Meter => (0, vec![u, tv(1, COLOR_HDR), wgpu::BindGroupEntry { binding: 2, resource: r.binding(HIST) }]),
                Stage::Observe => (1, vec![u, tv(1, COLOR_HDR), tv(3, LINEAR)]),
                Stage::BlurH => (2, vec![u, tv(4, LINEAR), tv(5, BLUR_TMP)]),
                _ => (3, vec![u, tv(4, BLUR_TMP), tv(6, COLOR_DISPLAY)]),
            };
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("camera_optics"),
                layout: &sh.pipelines[pipe].get_bind_group_layout(0),
                entries: &entries,
            });
            self.bind = Some((ctx.generation, bg));
        }
        let pipe = match self.stage {
            Stage::Meter => 0,
            Stage::Observe => 1,
            Stage::BlurH => 2,
            _ => 3,
        };
        let (gx, gy) = if self.stage == Stage::Meter { (16, 16) } else { (8, 8) };
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipelines[pipe]);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(gx), sh.height.div_ceil(gy), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_chroma_leaves_midtones_and_rises_monotonically() {
        assert_eq!(shadow_chroma_factor(0.0), 1.0);
        assert_eq!(shadow_chroma_factor(1.99), 1.0);
        assert_eq!(shadow_chroma_factor(2.0), 0.72);
        assert!((shadow_chroma_factor(11.5) - 0.92).abs() < 1e-6);
        for l in [40.0, 55.0, 70.0, 100.0] {
            assert_eq!(shadow_chroma_factor(l), 1.0);
        }
        let mut prev = 0.0;
        for i in 20..=1000 {
            let f = shadow_chroma_factor(i as f32 * 0.1);
            assert!(f >= prev);
            prev = f;
        }
    }

    #[test]
    fn measured_curves_are_monotonic_and_below_white() {
        for c in [PHONE_CURVE, CAMERA_CURVE] {
            assert!(c.windows(2).all(|w| w[1] > w[0]));
            assert!(c[14] < 1.0 && c[0] > 0.0);
            // The metered level (x = 1, knot 9) renders near the populations' 0.15 to 0.2.
            assert!((0.12..0.22).contains(&c[9]));
        }
    }
}
