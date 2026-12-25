//! The observer as render-core passes: `camera_optics.meter_clear`, `.meter`,
//! `.meter_readback`, `.observe`, `.blur_h`, `.finish`.
//!
//! Reads `color.hdr` (render-core contract: linear Rec.709 radiance times
//! `pre_exposure`, `Rgba16Float`), writes `color.display` (`Rgba8Unorm`, sRGB-encoded
//! bytes at output resolution, owned by this layer). The meter histogram reaches the
//! CPU through a ring of mapped buffers without waiting; observer state is updated on
//! the CPU from it (see [`CameraOptics::poll_histogram`]).
//!
//! On a frame with nothing to blur, `.observe` does the work of `.meter`, `.blur_h` and
//! `.finish` too, and those record nothing (`STW_POST_DIRECT=0`: always the separate passes).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use stw_render_core::taau::TaauOutput;
use stw_render_core::readback;
use stw_render_core::vis::VIS_DEPTH;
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
    /// Cinematic look (camera-optics-0014): replaces `response` and `shadow_chroma` when set.
    /// For shots to post only; never used in a score against photographs. `None` = the
    /// photo-matched camera, byte-identical to the output before the look existed.
    pub look: Option<Look>,
}

/// A display look for the camera (camera-optics-0014, `--look`): AgX tone mapping of the
/// unclipped sensor signal (the metered level as AgX's middle grey 0.18), as three.js
/// (Filament's fit of Blender's AgX), then an ASC CDL power and saturation grade in AgX's
/// display-encoded space (as Blender's AgX looks; "Punchy" is power 1.35, saturation 1.4),
/// then an optional TPDF display dither of +-1 LSB. Sensor noise, exposure, white balance and
/// vignetting are unchanged. Not a measured camera: never used in photo scoring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Exposure offset before AgX, stops (AgX's 16.5-stop range lowers midtone contrast;
    /// the grade's power then pulls the midtones back down).
    pub exposure_stops: f32,
    /// CDL power on AgX's encoded value (1 = none; above 1 deepens midtones and shadows).
    pub grade_power: f32,
    /// CDL saturation around Rec.709 luma (1 = none).
    pub grade_saturation: f32,
    /// TPDF dither of +-1 LSB of 8 bits before quantisation.
    pub dither: bool,
    /// Highlight shoulder after AgX: `[start, end, strength]`, start and end in stops of scene
    /// luminance over grey after `exposure_stops`. Display luminance moves towards white by
    /// `strength * smoothstep(start, end, stops)`, hue kept, chroma cut only where a channel
    /// would pass 1. Strength 0 = off. Brings AgX's grey cumulus back towards white.
    pub highlight: [f32; 3],
    /// Fraction of the white-balance gains applied, in log space (gain^a): 1 = the camera's
    /// full white balance, 0 = fixed daylight (D65 gains 1), as a camera on the daylight
    /// preset, which keeps golden-hour warmth. Scene AWB neutralises it (clouds-0015:
    /// bright-cloud R/B 1.39 at D65 against 1.18 with AWB at 20:15 MDT).
    pub wb_adaptation: f32,
}

impl Look {
    /// AgX base: the tone curve alone, no grade.
    pub const AGX: Look = Look { exposure_stops: 0.0, grade_power: 1.0, grade_saturation: 1.0, dither: true, highlight: [0.0, 1.0, 0.0], wb_adaptation: 1.0 };
    /// AgX graded back to the photo-matched camera's chroma (+1 stop, power 1.5, saturation
    /// 1.5) with a highlight shoulder from 1.5 to 4 stops over grey that brings cumulus back
    /// near white (camera-optics-0014-2, `tools/co14_look_tune.py`; cloud p95 L* within 2 of
    /// the look-off camera on the owner view at 15:00 and 20:30 and on vv014, shadows untouched).
    pub const CINEMATIC: Look =
        Look { exposure_stops: 1.0, grade_power: 1.5, grade_saturation: 1.5, dither: true, highlight: [1.5, 4.0, 1.0], wb_adaptation: 1.0 };
}

/// AgX middle grey and log2 range (three.js `AgXToneMapping`: 2^-10 to 2^6.5 times 0.18).
const AGX_MIN_EV: f32 = -12.47393;
const AGX_MAX_EV: f32 = 4.026069;

fn mul_cols(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2])
}

/// CPU mirror of `optics.slang` `agx_look`: scene-linear Rec.709 (middle grey 0.18) to
/// linear Rec.709 display values in [0, 1]. Matrices by column, as the shader and three.js.
pub fn agx_display(rgb: [f32; 3], look: &Look) -> [f32; 3] {
    const TO_2020: [[f32; 3]; 3] = [[0.6274, 0.0691, 0.0164], [0.3293, 0.9195, 0.0880], [0.0433, 0.0113, 0.8956]];
    const INSET: [[f32; 3]; 3] = [
        [0.85662717, 0.13731897, 0.11189821],
        [0.09512124, 0.761242, 0.076799415],
        [0.048251607, 0.10143904, 0.81130236],
    ];
    const OUTSET: [[f32; 3]; 3] = [
        [1.1271006, -0.14132977, -0.14132977],
        [-0.11060664, 1.1578237, -0.11060664],
        [-0.016493939, -0.016493939, 1.2519364],
    ];
    const TO_709: [[f32; 3]; 3] = [[1.6605, -0.1246, -0.0182], [-0.5876, 1.1329, -0.1006], [-0.0728, -0.0083, 1.1187]];
    let x = mul_cols(INSET, mul_cols(TO_2020, rgb.map(|v| v * look.exposure_stops.exp2())));
    let x = x.map(|v| {
        let t = ((v.max(1e-10).log2() - AGX_MIN_EV) / (AGX_MAX_EV - AGX_MIN_EV)).clamp(0.0, 1.0);
        let (t2, t4) = (t * t, t * t * t * t);
        15.5 * t4 * t2 - 40.14 * t4 * t + 31.96 * t4 - 6.868 * t2 * t + 0.4298 * t2 + 0.1191 * t - 0.00232
    });
    let luma = 0.2126 * x[0] + 0.7152 * x[1] + 0.0722 * x[2];
    let x = x.map(|v| luma + look.grade_saturation * (v.max(0.0).powf(look.grade_power) - luma));
    let x = mul_cols(OUTSET, x).map(|v| v.max(0.0).powf(2.2));
    let y = mul_cols(TO_709, x).map(|v| v.clamp(0.0, 1.0));
    let [start, end, strength] = look.highlight;
    if strength <= 0.0 {
        return y;
    }
    let lum = |c: [f32; 3]| 0.212_672_9 * c[0] + 0.715_152_2 * c[1] + 0.072_175 * c[2];
    let stops = (lum(rgb) * look.exposure_stops.exp2()).max(1e-10).log2() - 0.18f32.log2();
    let t = ((stops - start) / (end - start)).clamp(0.0, 1.0);
    let yl = lum(y).max(1e-10);
    let yt = yl + (1.0 - yl) * strength * t * t * (3.0 - 2.0 * t);
    let c = y.map(|v| v * yt / yl);
    let m = c[0].max(c[1]).max(c[2]);
    let k = if m > 1.0 { (1.0 - yt) / (m - yt).max(1e-10) } else { 1.0 };
    c.map(|v| (yt + (v - yt) * k).clamp(0.0, 1.0))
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
        Self { settings, white_balance: [1.0; 3], full_well_iso100: 30_000.0, read_noise_e: 3.0, vignetting: true, lens_vignetting: None, shadow_chroma: true, lens_sigma_px: 0.0, seed: 1, response: CameraResponse::StandIn, look: None }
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
    look: [f32; 4],
    look_hl: [f32; 4],
    moon: [f32; 4],
    focus: [f32; 4],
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
            let wb = match c.look {
                Some(l) => c.white_balance.map(|g| g.powf(l.wb_adaptation as f64)),
                None => c.white_balance,
            };
            p.wb = v4(wb, if c.shadow_chroma { 1.0 } else { 0.0 });
            if let Some(k) = c.lens_vignetting {
                p.lens = v4(k, 1.0);
            }
            if let Some(l) = c.look {
                p.misc[3] = 1;
                p.look = [l.grade_power, l.grade_saturation, if l.dither { 1.0 } else { 0.0 }, l.exposure_stops];
                p.look_hl = [l.highlight[0], l.highlight[1], l.highlight[2], 0.0];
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
    pipelines: [wgpu::ComputePipeline; 5],
    /// This frame: `.observe` runs the `direct` entry point; it also meters (no Moon).
    direct: AtomicBool,
    direct_meters: AtomicBool,
    /// Where the TAA leaves the resolved frame when it does not copy it back to `color.hdr`.
    resolved: Mutex<Option<TaauOutput>>,
    depth: bool,
    width: u32,
    height: u32,
}

/// Owns the observer passes and the CPU side of metering.
pub struct CameraOptics {
    /// Apparent unit direction and angular radius (radians) of the Moon when
    /// lighting the scene. Measure its visible flux in HDR after occlusion.
    pub moon: Option<([f64; 3], f64)>,
    /// One pass instead of four when there is nothing to blur. Off only for comparisons.
    pub direct: bool,
    /// A fixed run (stills, benches): use each histogram at one stated age, whenever it arrives.
    pub fixed: bool,
    shared: Arc<Shared>,
    frame: u64,
    focus_diopters: f64,
    near_m: f64,
}

impl CameraOptics {
    /// Registers the passes. The caller imports `color.hdr`; this creates and imports
    /// `color.display` and the histogram buffer.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32) -> Self {
        Self::register(gpu, graph, width, height, false)
    }

    /// Camera with a finite aperture. Requires reversed-Z vis.depth.
    pub fn with_depth(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32) -> Self {
        Self::register(gpu, graph, width, height, true)
    }

    fn register(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, depth: bool) -> Self {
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
        let pipelines = [pipe("meter"), pipe(if depth { "observe_focus" } else { "observe" }), pipe("blur_h"), pipe("finish"), pipe("direct")];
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
                size: hist_size + 3 * 4, // GPU-only visible lunar flux after the bins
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
        let shared = Arc::new(Shared {
            uniforms,
            readback,
            pending: Mutex::new(None),
            pipelines,
            direct: AtomicBool::new(false),
            direct_meters: AtomicBool::new(false),
            resolved: Mutex::new(None),
            width,
            height,
            depth,
        });
        for stage in [Stage::MeterClear, Stage::Meter, Stage::MeterReadback, Stage::Observe, Stage::BlurH, Stage::Finish] {
            graph.add_pass(Box::new(OpticsPass { stage, shared: shared.clone(), generation: 0, binds: Vec::new() }));
        }
        let direct = std::env::var("STW_POST_DIRECT").as_deref() != Ok("0");
        Self { shared, frame: 0, moon: None, fixed: false, direct, focus_diopters: 0.0, near_m: 0.0 }
    }

    /// Reads the frame from the TAA's own result whenever that is not copied back to `color.hdr`.
    pub fn read_resolved(&self, taa: TaauOutput) {
        *self.shared.resolved.lock().unwrap() = Some(taa);
    }

    /// Track a focus target in inverse metres, independent of render rate.
    pub fn track_focus(&mut self, near_m: f64, target_diopters: f64, dt_s: f64) {
        self.near_m = near_m;
        let target = target_diopters.clamp(0.0, 4.0);
        self.focus_diopters += (target - self.focus_diopters) * (1.0 - (-dt_s.max(0.0) / 0.16).exp());
    }

    /// Writes this frame's observer parameters. Call before `FrameGraph::run_frame`,
    /// with the same `pre_exposure` the scene passes multiplied into `color.hdr`.
    pub fn set_frame(&mut self, gpu: &GpuContext, obs: &Observer, view: &ViewParams, pre_exposure: f64, frame: u64) {
        self.frame = frame;
        let mut p = params(obs, view, pre_exposure, self.shared.width, self.shared.height, frame);
        if self.shared.depth && self.near_m > 0.0 && let Observer::Camera(c) = obs {
            // 36 mm wide sensor, cropped to the viewport. The per-axis
            // standard deviation of a uniform defocus disc is diameter / 4.
            let density = f64::from(self.shared.width) / 0.036;
            let focal = f64::from(self.shared.height) / (2.0 * density * (view.fov_y_deg.to_radians() * 0.5).tan());
            let sigma = density * focal * focal / (4.0 * c.settings.f_number * (1.0 - focal * self.focus_diopters).max(0.1));
            p.focus = [self.near_m.recip() as f32, self.focus_diopters as f32, sigma as f32, 0.0];
        }
        if let Some((dir, radius)) = self.moon {
            p.moon = v4(dir, radius);
        }
        let direct = self.direct && p.misc[1] == 0 && p.focus[2] == 0.0;
        self.shared.direct.store(direct, Ordering::Relaxed);
        self.shared.direct_meters.store(direct && p.moon[3] <= 0.0, Ordering::Relaxed);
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
    /// without waiting (None if none yet), or in a `fixed` run the one of its stated age.
    /// Older arrivals are discarded.
    pub fn poll_histogram(&mut self, gpu: &GpuContext) -> Option<(u64, Vec<u32>)> {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let now = self.frame + 1;
        let mut out: Option<(u64, Vec<u32>)> = None;
        for (buf, state, frame) in &self.shared.readback {
            let f = frame.load(Ordering::SeqCst);
            if state.load(Ordering::SeqCst) == FREE || !readback::due(self.fixed, f, now, state.load(Ordering::SeqCst) == READY) {
                continue;
            }
            readback::wait(gpu, || state.load(Ordering::SeqCst) == MAPPING);
            if state.load(Ordering::SeqCst) == READY {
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
    /// Bind groups of `generation`, by (pipeline, input: 0 `color.hdr`, 1 and 2 the TAA's views).
    generation: u64,
    binds: Vec<((usize, usize), wgpu::BindGroup)>,
}

impl Pass for OpticsPass {
    fn desc(&self) -> PassDesc {
        let (name, kind, reads, writes): (&'static str, PassKind, &'static [ResourceId], &'static [ResourceId]) = match self.stage {
            Stage::MeterClear => ("camera_optics.meter_clear", PassKind::Copy, &[], &[HIST]),
            Stage::Meter => ("camera_optics.meter", PassKind::Compute, &[COLOR_HDR, HIST], &[HIST]),
            Stage::MeterReadback => ("camera_optics.meter_readback", PassKind::Copy, &[HIST], &[]),
            Stage::Observe if self.shared.depth => ("camera_optics.observe", PassKind::Compute, &[COLOR_HDR, HIST, VIS_DEPTH], &[LINEAR, HIST, COLOR_DISPLAY]),
            Stage::Observe => ("camera_optics.observe", PassKind::Compute, &[COLOR_HDR, HIST], &[LINEAR, HIST, COLOR_DISPLAY]),
            Stage::BlurH => ("camera_optics.blur_h", PassKind::Compute, &[LINEAR], &[BLUR_TMP]),
            Stage::Finish => ("camera_optics.finish", PassKind::Compute, &[BLUR_TMP, LINEAR], &[COLOR_DISPLAY]),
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
        let direct = sh.direct.load(Ordering::Relaxed);
        let pipe = match self.stage {
            Stage::Meter if sh.direct_meters.load(Ordering::Relaxed) => return,
            Stage::BlurH | Stage::Finish if direct => return,
            Stage::Observe if direct => 4,
            Stage::Meter => 0,
            Stage::Observe => 1,
            Stage::BlurH => 2,
            _ => 3,
        };
        if self.generation != ctx.generation {
            self.generation = ctx.generation;
            self.binds.clear();
        }
        let resolved = sh.resolved.lock().unwrap();
        let taa = resolved.as_ref().filter(|t| !t.copies_back() && matches!(self.stage, Stage::Meter | Stage::Observe));
        let key = (pipe, taa.map_or(0, |t| 1 + t.newest()));
        if !self.binds.iter().any(|b| b.0 == key) {
            let r = ctx.resources;
            let u = wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() };
            let tv = |binding, id| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(r.view(id)) };
            let hdr = || match taa {
                Some(t) => wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&t.views()[t.newest()]) },
                None => tv(1, COLOR_HDR),
            };
            let hist = || wgpu::BindGroupEntry { binding: 2, resource: r.binding(HIST) };
            let mut entries = match pipe {
                0 => vec![u, hdr(), hist()],
                1 => vec![u, hdr(), hist(), tv(3, LINEAR)],
                2 => vec![u, tv(4, LINEAR), tv(5, BLUR_TMP)],
                4 => vec![u, hdr(), hist(), tv(6, COLOR_DISPLAY)],
                _ => vec![u, tv(4, BLUR_TMP), tv(6, COLOR_DISPLAY), tv(8, LINEAR)],
            };
            let depth;
            if pipe == 1 && sh.depth {
                depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
                entries.push(wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&depth) });
            }
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("camera_optics"),
                layout: &sh.pipelines[pipe].get_bind_group_layout(0),
                entries: &entries,
            });
            self.binds.push((key, bg));
        }
        let bind = &self.binds.iter().find(|b| b.0 == key).unwrap().1;
        let g = if matches!(pipe, 0 | 4) { 16 } else { 8 };
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipelines[pipe]);
        c.set_bind_group(0, bind, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(g), sh.height.div_ceil(g), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AgX: neutral stays neutral, the grey ramp rises monotonically, middle grey lands near
    /// 18% display (0.21 base, 0.17 cinematic), and highlights roll off instead of clipping:
    /// sensor saturation (0.18 / 0.104 = 1.73) stays below white, 6.5 stops over grey is white.
    #[test]
    fn agx_look_is_a_monotone_neutral_shoulder() {
        for look in [Look::AGX, Look::CINEMATIC] {
            let mut prev = -1.0;
            for i in 0..=200 {
                let g = 0.18 * (2f32).powf(-12.0 + i as f32 * 0.1);
                let d = agx_display([g; 3], &look);
                assert!((d[0] - d[1]).abs() < 2e-3 && (d[2] - d[1]).abs() < 2e-3, "neutral {g}: {d:?}");
                assert!(d[1] >= prev - 1e-6, "monotone at {g}"); // the grade dips 1e-8 in the toe
                prev = d[1];
            }
            let grey = agx_display([0.18; 3], &look)[1];
            assert!((0.12..0.25).contains(&grey), "grey {grey}");
            assert!(agx_display([0.18 * 90.5; 3], &look)[1] > 0.99);
        }
        // AgX alone keeps sensor saturation (0.18 / 0.104) below white; the cinematic shoulder
        // takes 4 stops over grey (after its +1 stop) to white and leaves grey untouched.
        assert!(agx_display([0.18 / 0.104; 3], &Look::AGX)[1] < 0.75);
        assert!(agx_display([0.18 * 8.0; 3], &Look::CINEMATIC)[1] > 0.999);
        let no_shoulder = Look { highlight: [0.0, 1.0, 0.0], ..Look::CINEMATIC };
        assert_eq!(agx_display([0.18; 3], &Look::CINEMATIC), agx_display([0.18; 3], &no_shoulder));
        // Hue kept: a saturated bright colour keeps its channel order and moves towards white.
        let c = agx_display([0.18 * 6.0, 0.18 * 4.0, 0.18 * 2.0], &Look::CINEMATIC);
        let c0 = agx_display([0.18 * 6.0, 0.18 * 4.0, 0.18 * 2.0], &no_shoulder);
        assert!(c[0] >= c[1] && c[1] >= c[2] && c[2] > c0[2], "{c:?} {c0:?}");
        // The grade deepens midtones and shadows, by under a stop at grey.
        let (base, cine) = (agx_display([0.18; 3], &Look::AGX)[1], agx_display([0.18; 3], &Look::CINEMATIC)[1]);
        assert!(cine < base && cine > 0.5 * base, "{base} {cine}");
    }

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
