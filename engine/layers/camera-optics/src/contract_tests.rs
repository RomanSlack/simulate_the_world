//! The promises of ADR 0013 (observer contract), 0023 (white balance) and 0048 (disc glare), held
//! by `optics.slang` itself: the shader's text runs on the CPU (render-core `tests/support`), so
//! these need no GPU and are not about a copy of the code. README, "Contract tests", lists every
//! promise with its test, or why it has none.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::exposure::{CameraSettings, ExposureProgram, HIST_BINS, LENS_Q, ISO_SATURATION, METER_K, PRE_EXPOSURE_TARGET, hist_bin, metered_luminance};
use crate::eye::{EyeState, glare_psf, rod_share};
use crate::pass::{CameraObserver, CameraResponse, EyeObserver, Observer, ViewParams, params};
use crate::photometry::{KM_PHOTOPIC, SCOTOPIC_FROM_REC709, luminance, round_f16};

#[path = "../../render-core/tests/support/slang_cpu.rs"]
mod slang_cpu;

/// `meter`, `observe`, `blur_h` and `finish` over one image, then `direct` where it replaces them. The meter's groups run as one thread
/// each, so the clear and the flush of the group's bins move out here.
const MAIN: &str = r#"
void cpu_main() {
    int d[2]; get(d, 2); get(&P, 1);
    int w = d[0], h = d[1];
    hdr_in.size(w, h); get(hdr_in.px.data(), hdr_in.px.size());
    for (auto* t : {&lin_out, &blur_dst, &display_out}) t->size(w, h);
    hist.v.assign(HIST_BINS + 3, 0u);
    for (int gy = 0; gy < h; gy += 16) for (int gx = 0; gx < w; gx += 16) {
        for (uint& b : local_hist) b = 0;
        for (int i = 0; i < 256; i++) meter(uint3(gx + i % 16, gy + i / 16, 0), i);
        for (uint b = 0; b < HIST_BINS; b++) hist[b] += local_hist[b];
    }
    auto each = [&](auto f) { for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) f(uint3(x, y, 0)); };
    each(observe);
    static_cast<Texture2D<float4>&>(blur_src) = lin_out; static_cast<Texture2D<float4>&>(eye_source) = lin_out;
    each(blur_h);
    static_cast<Texture2D<float4>&>(blur_src) = blur_dst;
    each(finish);
    if (P.misc.y == 0u && P.focus.z == 0.0f) {
        // what runs on screen when there is nothing to blur: one pass, the same picture and meter
        auto apart = display_out.px;
        for (int gy = 0; gy < h; gy += 16) for (int gx = 0; gx < w; gx += 16) {
            for (uint& b : local_hist) b = 0;
            for (int i = 0; i < 256; i++) direct(uint3(gx + i % 16, gy + i / 16, 0), i);
            if (P.moon.w <= 0.0f) for (uint b = 0; b < HIST_BINS; b++) hist[b] -= local_hist[b];
        }
        if (memcmp(apart.data(), display_out.px.data(), apart.size() * sizeof(float4))) { fputs("direct differs from finish\n", stderr); exit(4); }
        for (uint b = 0; b < HIST_BINS; b++) if (P.moon.w <= 0.0f && hist[b] != 0u) { fputs("direct meters otherwise\n", stderr); exit(5); }
        for (int gy = 0; gy < h; gy += 16) for (int gx = 0; gx < w; gx += 16) if (P.moon.w <= 0.0f) {
            for (uint& b : local_hist) b = 0;
            for (int i = 0; i < 256; i++) direct(uint3(gx + i % 16, gy + i / 16, 0), i);
            for (uint b = 0; b < HIST_BINS; b++) hist[b] += local_hist[b];
        }
    }
    put(display_out.px.data(), display_out.px.size());
    put(lin_out.px.data(), lin_out.px.size());
    for (uint b : hist.v) { float f = b; put(&f, 1); }
}
"#;

fn shader() -> Option<&'static PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(|| {
        let edits = [
            ("local_hist[gi] = 0u;", ";"),
            ("if (gi < HIST_BINS && local_hist[gi] != 0u)\n        InterlockedAdd(hist[gi], local_hist[gi]);", ""),
        ];
        slang_cpu::compile("optics", include_str!("../shaders/optics.slang"), &edits, MAIN)
    })
    .as_ref()
}

struct Shot {
    /// `color.display` before the store rounds it to bytes, 0 to 1.
    display: Vec<[f32; 4]>,
    /// The observer's linear signal (camera: fraction of saturation).
    linear: Vec<[f32; 4]>,
    hist: Vec<f32>,
}

const VIEW: ViewParams = ViewParams { forward: [0.0, 0.0, -1.0], right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], fov_y_deg: 8.0 };

/// Runs the shader on `rad` (W m^-2 sr^-1, linear Rec.709), rows of `w`.
fn shoot(obs: &Observer, rad: &[[f64; 3]], w: usize, alpha: f64, moon: Option<f64>, frame: u64) -> Option<Shot> {
    let exe = shader()?;
    let h = rad.len() / w;
    let pre = obs.pre_exposure();
    let mut p = params(obs, &VIEW, pre, w as u32, h as u32, frame);
    if let Some(r) = moon {
        p.moon = [0.0, 0.0, -1.0, r as f32];
    }
    let mut input = bytemuck::cast_slice::<i32, u8>(&[w as i32, h as i32]).to_vec();
    input.extend_from_slice(bytemuck::bytes_of(&p));
    for c in rad {
        let px = [round_f16(c[0] * pre) as f32, round_f16(c[1] * pre) as f32, round_f16(c[2] * pre) as f32, alpha as f32];
        input.extend_from_slice(bytemuck::cast_slice(&px));
    }
    let out = slang_cpu::run(exe, &input);
    let px = |s: &[f32]| s.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect::<Vec<_>>();
    let n = rad.len() * 4;
    assert_eq!(out.len(), 2 * n + HIST_BINS + 3);
    Some(Shot { display: px(&out[..n]), linear: px(&out[n..2 * n]), hist: out[2 * n..].to_vec() })
}

/// A noiseless camera without vignetting, metered on `l` cd/m^2.
fn camera(l: f64, response: CameraResponse) -> CameraObserver {
    CameraObserver { full_well_iso100: 1e12, read_noise_e: 0.0, vignetting: false, response, ..CameraObserver::new(ExposureProgram::handheld().settings_for(l)) }
}

fn grey(l: f64) -> [f64; 3] {
    [l / KM_PHOTOPIC; 3]
}

const RESPONSES: [CameraResponse; 4] = [CameraResponse::StandIn, CameraResponse::DorfDigitalMedian, CameraResponse::PhoneHdrPlus, CameraResponse::CameraMedian];
/// Metered level of the pictures below, cd/m^2 (a sunlit meadow).
const L: f64 = 3000.0;

/// Colours a picture must not turn into others, linear Rec.709, brightest channel 1: sunlit leaf,
/// paintbrush red, lupine violet, yellow composite, sunset sky, clear zenith.
const COLOURS: [(&str, [f64; 3]); 6] = [
    ("leaf", [0.45, 1.0, 0.22]),
    ("red flower", [1.0, 0.08, 0.06]),
    ("violet flower", [0.42, 0.2, 1.0]),
    ("yellow flower", [1.0, 0.75, 0.06]),
    ("sunset", [1.0, 0.42, 0.12]),
    ("blue sky", [0.28, 0.5, 1.0]),
];

/// Colour `c` at `l` cd/m^2.
fn lit(c: [f64; 3], l: f64) -> [f64; 3] {
    scaled(c, l / KM_PHOTOPIC)
}

/// Relative luminance of linear Rec.709 (white 1).
fn rel_y(c: [f64; 3]) -> f64 {
    luminance(c) / KM_PHOTOPIC
}

/// Colour `c` with luminance `l`, in the units of `c`.
fn scaled(c: [f64; 3], l: f64) -> [f64; 3] {
    let y = rel_y(c);
    c.map(|v| v * l / y)
}

fn decode(v: f32) -> f64 {
    let v = f64::from(v);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// CIELAB (D65) lightness, chroma, hue in degrees of linear Rec.709.
fn lch(c: [f64; 3]) -> [f64; 3] {
    let m = [[0.412_456, 0.357_576, 0.180_438], [0.212_673, 0.715_152, 0.072_175], [0.019_334, 0.119_192, 0.950_304]];
    let f = |r: usize, n: f64| {
        let t = (m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2]) / n;
        if t > 0.008_856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 }
    };
    let (x, y, z) = (f(0, 0.950_47), f(1, 1.0), f(2, 1.088_83));
    let (a, b) = (500.0 * (x - y), 200.0 * (y - z));
    [116.0 * y - 16.0, a.hypot(b), b.atan2(a).to_degrees()]
}

fn hue_gap(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

// ---- ADR 0013 ----

/// Point 1: `pre_exposure = 0.0625 x 683 / L_adapt`, for both observers.
#[test]
fn pre_exposure_puts_the_adaptation_level_at_a_sixteenth() {
    for l in [0.5, 10.0, 300.0, 5000.0, 15_000.0] {
        let cam = Observer::Camera(camera(l, CameraResponse::StandIn));
        let eye = Observer::Eye(EyeObserver::new(EyeState::steady(l)));
        for o in [cam, eye] {
            let k = o.pre_exposure() * l / KM_PHOTOPIC;
            assert!((k / 0.0625 - 1.0).abs() < 1e-9 && PRE_EXPOSURE_TARGET == 0.0625, "{l} cd/m2: {k}");
        }
    }
    // "This keeps the noon Sun disc at 1.5e4 (f16 maximum 65,504) and 1e-4 of the adaptation level
    // at about 1% f16 precision": a 5,000 cd/m^2 sky, disc 1.6e9 cd/m^2.
    let disc = 1.6e9 / 5000.0 * PRE_EXPOSURE_TARGET;
    assert!((1.2e4..2.2e4).contains(&disc), "{disc}");
    for i in 0..200 {
        let x = PRE_EXPOSURE_TARGET * 1e-4 * (1.0 + 0.01 * f64::from(i));
        assert!((round_f16(x) / x - 1.0).abs() < 0.01, "{x}");
    }
}

/// Point 5: alpha of `color.hdr` is reserved, so nothing in it may reach the picture yet.
#[test]
fn hdr_alpha_does_not_reach_the_picture() {
    let img: Vec<_> = (0..64).map(|i| lit(COLOURS[i % 6].1, 0.01 * 1.1f64.powi(i as i32))).collect();
    for o in [Observer::Camera(CameraObserver::new(ExposureProgram::handheld().settings_for(30.0))), Observer::Eye(EyeObserver::new(EyeState::steady(0.05)))] {
        let Some(a) = shoot(&o, &img, 8, 0.0, None, 3) else { return };
        let b = shoot(&o, &img, 8, 9.0, None, 3).unwrap();
        assert!(a.display == b.display && a.hist == b.hist);
        assert!(a.display.iter().all(|p| p[3] == 1.0));
    }
}

/// Point 4: the rod signal is `SCOTOPIC_FROM_REC709 . rgb`, computed here alone: the eye's
/// linear signal is the cone picture plus the rod share of it in the scotopic tint.
#[test]
fn rods_come_from_rgb() {
    let e = EyeObserver::new(EyeState::steady(0.01));
    let o = Observer::Eye(e.clone());
    let img: Vec<_> = COLOURS.iter().flat_map(|c| [lit(c.1, 0.01), lit(c.1, 0.3)]).collect();
    let Some(s) = shoot(&o, &img, 4, 0.0, None, 0) else { return };
    let (mc, mr) = crate::eye::ferwerda_scales(e.display.adapt_luminance(), e.state.adapt_luminance());
    let tint = crate::pass::rgb_from_xy(e.scotopic_tint_xy);
    for (c, got) in img.iter().zip(&s.linear) {
        let rod: f64 = (0..3).map(|k| SCOTOPIC_FROM_REC709[k] * c[k]).sum();
        for k in 0..3 {
            let want = (mc * KM_PHOTOPIC * c[k] + rod_share(luminance(*c)) * mr * rod * tint[k]) / e.display.peak_cd_m2;
            assert!((f64::from(got[k]) / want - 1.0).abs() < 4e-3, "{c:?}: {got:?} for {want}");
        }
    }
}

/// Point 3: no observer state depends on wall clock. Noise is a pure function of pixel, frame and
/// seed, and it is noise: it leaves the mean alone.
#[test]
fn noise_is_replayable_and_unbiased() {
    let o = Observer::Camera(CameraObserver { vignetting: false, ..CameraObserver::new(CameraSettings { f_number: 4.0, shutter_s: 1.0 / 60.0, iso: 3200.0 }) });
    let img = vec![grey(o.adapt_luminance()); 64 * 64];
    let Some(a) = shoot(&o, &img, 64, 0.0, None, 7) else { return };
    let (b, c) = (shoot(&o, &img, 64, 0.0, None, 7).unwrap(), shoot(&o, &img, 64, 0.0, None, 8).unwrap());
    assert!(a.display == b.display && a.display != c.display);
    let clean = shoot(&Observer::Camera(camera(o.adapt_luminance(), CameraResponse::StandIn)), &img[..1], 1, 0.0, None, 0).unwrap();
    let mean = a.display.iter().map(|p| decode(p[1])).sum::<f64>() / img.len() as f64;
    assert!((mean / decode(clean.display[0][1]) - 1.0).abs() < 0.01, "{mean}");
}

/// The eye is integrated at a path's time step: the step's length must not decide where it ends.
#[test]
fn eye_state_does_not_depend_on_the_frame_rate() {
    for (from, to, t) in [(5000.0, 300.0, 4.0), (300.0, 5000.0, 2.0), (3000.0, 0.01, 600.0), (0.001, 100.0, 10.0)] {
        let end = |hz: f64| {
            let mut e = EyeState::steady(from);
            (0..(t * hz) as usize).for_each(|_| e.step(to, 1.0 / hz));
            e.adapt_log
        };
        let (slow, fast) = (end(30.0), end(240.0));
        eprintln!("{from} to {to} cd/m2 in {t} s: {slow:.3} at 30 Hz, {fast:.3} at 240 Hz");
        assert!((slow - fast).abs() < 0.05);
    }
}

// ---- exposure ----

/// `N^2 / t = L S / K`: a stop more light is a stop less exposure, without a jump, and the
/// metered level lands on `q K / 78` of saturation wherever shutter and ISO reach.
#[test]
fn exposure_follows_the_light_by_the_meter_rule() {
    let p = ExposureProgram::handheld();
    let mut prev: Option<f64> = None;
    for i in -100..=134 {
        let l = f64::from(i).mul_add(0.1, 0.0).exp2();
        let s = p.settings_for(l);
        if let Some(e) = prev {
            assert!((-1e-9..=0.1 + 1e-9).contains(&(s.ev100() - e)), "{l} cd/m2 steps {} stops", s.ev100() - e);
        }
        if l > 0.5 && l < 16_000.0 {
            let frac = l / s.saturation_luminance();
            assert!((frac / (LENS_Q * METER_K / ISO_SATURATION) - 1.0).abs() < 1e-9, "{l} cd/m2 at {frac} of saturation");
        }
        prev = Some(s.ev100());
    }
}

/// Fresh snow in full sun (100 klx x 0.9 / pi = 28,600 cd/m^2) fills a frame every winter day.
#[test]
#[ignore = "bug: handheld() stops at 1/8000 s, f/4, ISO 100 = 16,000 cd/m2, so sunlit snow is 0.8 stop over the meter rule; note to camera"]
fn exposure_reaches_sunlit_snow() {
    let l = 28_600.0;
    let over = (l / ExposureProgram::handheld().settings_for(l).saturation_luminance() / (LENS_Q * METER_K / ISO_SATURATION)).log2();
    assert!(over.abs() < 0.01, "{over:.2} stops over");
}

/// The meter reads the picture's own log average: twice the light is one stop, and the Rust bins
/// are the shader's.
#[test]
fn shader_histogram_is_the_meter_s() {
    let img: Vec<_> = (0..256).map(|i| lit(COLOURS[i % 6].1, 200.0 * (i as f64 / 40.0).exp2())).collect();
    let o = Observer::Camera(camera(L, CameraResponse::StandIn));
    let Some(s) = shoot(&o, &img, 16, 0.0, None, 0) else { return };
    let mut want = vec![0u32; HIST_BINS];
    // A luminance within rounding of a bin's edge may fall on either side.
    img.iter().for_each(|c| want[hist_bin(luminance(*c))] += 1);
    let moved: f32 = want.iter().zip(&s.hist).map(|(&a, &b)| (a as f32 - b).abs()).sum();
    assert!(moved <= 4.0, "{moved} pixels in other bins");
    let got: Vec<u32> = s.hist[..HIST_BINS].iter().map(|&v| v as u32).collect();
    let twice: Vec<u32> = (0..HIST_BINS).map(|i| if i < 32 { 0 } else { got[i - 32] }).collect();
    let (a, b) = (metered_luminance(&got, 0.05, 0.95).unwrap(), metered_luminance(&twice, 0.05, 0.95).unwrap());
    assert!(((b / a).log2() - 13.5).abs() < 1e-9); // 32 bins of 54/128 stop
}

// ---- tone and colour ----

/// Largest fall of a channel (codes) and of display luminance while the scene gets brighter, 12
/// stops under the meter to 8 over in sixteenths of a stop.
fn falls(r: CameraResponse, c: [f64; 3], shadow_chroma: bool) -> Option<(f32, f64, f64)> {
    let img: Vec<_> = (0..=320).map(|i| lit(c, L * (f64::from(i) / 16.0 - 12.0).exp2())).collect();
    let s = shoot(&Observer::Camera(CameraObserver { shadow_chroma, ..camera(L, r) }), &img, img.len(), 0.0, None, 0)?;
    let y = |p: &[f32; 4]| rel_y([decode(p[0]), decode(p[1]), decode(p[2])]);
    let (mut dip, mut at, mut lum) = (0f32, 0.0, 0f64);
    for (i, w) in s.display.windows(2).enumerate() {
        let d = (0..3).map(|k| 255.0 * (w[0][k] - w[1][k])).fold(0f32, f32::max);
        if d > dip {
            (dip, at) = (d, i as f64 / 16.0 - 12.0);
        }
        lum = lum.max(y(&w[0]) - y(&w[1]));
    }
    Some((dip, at, lum))
}

/// Every response keeps the order of two brightnesses, for grey and for strong colours; the curves
/// are monotonic in every channel (the phones' saturation of 1.48 after the curve is not).
#[test]
fn tone_curve_keeps_the_order_of_brightness() {
    for r in RESPONSES {
        for (name, c) in COLOURS.iter().chain(&[("grey", [1.0; 3])]) {
            let Some((dip, at, _)) = falls(r, *c, false) else { return };
            let lum = falls(r, *c, true).unwrap().2.max(falls(r, *c, false).unwrap().2);
            assert!(lum < 1e-6, "{r:?} {name}: luminance falls by {lum:.1e}");
            assert!(dip < 0.05 || (r == CameraResponse::PhoneHdrPlus && *name != "grey"), "{r:?} {name}: a channel falls {dip:.2} codes at {at:+.2} stops");
        }
    }
}

/// The same with the cameras' shadow chroma, which is on by default.
#[test]
#[ignore = "bug: shadow_chroma_factor steps from 1 to 0.72 at L* 2, so a channel of a dark strong colour falls 1 to 2.6 codes there; fix: ramp from L* 2 to 5 (note to camera)"]
fn shadow_chroma_does_not_step() {
    let mut bad = Vec::new();
    for r in [CameraResponse::StandIn, CameraResponse::DorfDigitalMedian, CameraResponse::CameraMedian] {
        for (name, c) in COLOURS {
            let Some((dip, at, _)) = falls(r, c, true) else { return };
            if dip > 0.5 {
                bad.push(format!("{r:?} {name}: {dip:.2} codes at {at:+.2} stops"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Strong colours within a stop of the meter keep their hue, and none turns neon: CIELAB hue and
/// chroma against the same colour shown at the same lightness without a camera. The limits are
/// today's worst (the phone's sunset and sky, DoRF's sky) and a little: a pin, not a stated number.
#[test]
fn strong_colours_keep_their_hue() {
    for r in RESPONSES {
        let (hue, chroma) = if r == CameraResponse::PhoneHdrPlus { (20.0, 2.1) } else { (12.0, 1.75) };
        for (name, c) in COLOURS {
            let img: Vec<_> = (-2..=2).map(|i| lit(c, L * (f64::from(i) / 2.0).exp2())).collect();
            let Some(s) = shoot(&Observer::Camera(camera(L, r)), &img, img.len(), 0.0, None, 0) else { return };
            for (i, p) in s.display.iter().enumerate() {
                let d = [decode(p[0]), decode(p[1]), decode(p[2])];
                let (got, same) = (lch(d), lch(scaled(c, rel_y(d))));
                let (gap, ratio) = (hue_gap(got[2], same[2]), got[1] / same[1]);
                assert!(gap < hue && ratio < chroma, "{r:?} {name} at {:+.1} stops: hue off {gap:.0} degrees, chroma {ratio:.2}", i as f64 / 2.0 - 1.0);
            }
        }
    }
}

/// No channel reaches white before the level its response states: saturation (the stand-in), 1 /
/// 1.4677 of it (DoRF), 6 stops over the meter (the camera curve). The phones' saturation takes a
/// strong red to white 1.3 stops before their curve does.
#[test]
fn no_channel_clips_before_the_stated_level() {
    for r in RESPONSES {
        let limit = match r {
            CameraResponse::StandIn => 1.0,
            CameraResponse::DorfDigitalMedian => 1.0 / 1.4677,
            CameraResponse::PhoneHdrPlus => 0.4 * 64.0 * 0.104,
            CameraResponse::CameraMedian => 64.0 * 0.104,
        };
        for (name, c) in COLOURS.iter().chain(&[("grey", [1.0; 3])]) {
            let img: Vec<_> = (0..176).map(|i| lit(*c, L * (f64::from(i) / 16.0 - 3.0).exp2())).collect();
            let Some(s) = shoot(&Observer::Camera(camera(L, r)), &img, img.len(), 0.0, None, 0) else { return };
            let first = s.display.iter().zip(&s.linear).find(|(d, _)| d[..3].iter().any(|&v| v > 0.9999));
            let at = first.map_or(f32::MAX, |(_, l)| l[0].max(l[1]).max(l[2]));
            assert!(at > 0.97 * limit as f32, "{r:?} {name}: white at {at:.3} of saturation, stated {limit:.3}");
        }
    }
}

// ---- ADR 0023 ----

/// The gains of `--wb scene`: they make `light`, the light on a level card, neutral. The sum
/// lives in apps/stw (`engine.rs`); `gains_come_from_the_light_alone` holds the two together.
fn gains(light: [f64; 3]) -> [f64; 3] {
    [light[1] / light[0], 1.0, light[1] / light[2]]
}

/// Same light, same gains, whatever the picture shows: the app works them out from the sun and
/// sky on a level card and from nothing else.
#[test]
fn gains_come_from_the_light_alone() {
    let app = include_str!("../../../apps/stw/src/engine.rs");
    for line in [
        "let mu = sun.dot(up).max(0.0) * fade;",
        "let g: [f64; 3] = std::array::from_fn(|c| e_ref[c] * mu + e_sky[c]);",
        "[g[1] / g[0], 1.0, g[1] / g[2]]",
        "let white_balance = if self.awb { self.white_balance } else { [1.0; 3] };",
    ] {
        assert!(app.contains(line), "white balance changed in apps/stw: `{line}` is gone; check ADR 0023 and update `gains`");
    }
}

/// Grey card on level ground in full sun (ADR 0023: libRadtran, Valley View, sun 64 deg): grey, and
/// where the meter rule puts it: code 118 (18%, ISO 12232), 107 for the phones' own rendering.
/// What stands round it changes nothing.
#[test]
fn grey_card_in_full_sun_is_grey_and_at_the_metered_level() {
    let light = [178.9, 160.4, 149.4];
    let g = gains(light);
    assert!((g[0] - 0.897).abs() < 1e-3 && (g[2] - 1.074).abs() < 1e-3, "{g:?}");
    let card = scaled(light, L / KM_PHOTOPIC);
    for (r, code) in [(CameraResponse::StandIn, 118.0), (CameraResponse::DorfDigitalMedian, 118.0), (CameraResponse::PhoneHdrPlus, 107.0)] {
        let o = Observer::Camera(CameraObserver { white_balance: g, ..camera(L, r) });
        let mut seen = Vec::new();
        for around in [grey(40.0), lit(COLOURS[1].1, 9000.0), lit(COLOURS[5].1, 5000.0)] {
            let mut img = vec![around; 81];
            img[40] = card;
            let Some(s) = shoot(&o, &img, 9, 0.0, None, 0) else { return };
            let p = s.display[40].map(|v| 255.0 * v);
            assert!((p[0] - p[1]).abs() < 0.5 && (p[2] - p[1]).abs() < 0.5, "{r:?}: not grey {p:?}");
            assert!((p[1] - code).abs() < 2.5, "{r:?}: {p:?}, stated {code}");
            seen.push(p);
        }
        eprintln!("{r:?}: grey card {:?}", seen[0]);
        assert!(seen.iter().all(|p| *p == seen[0]), "{r:?}: the card depends on its surroundings");
    }
}

/// Any daylight on the card comes out grey, from a high sun to a red one.
#[test]
fn gains_neutralise_any_light() {
    for light in [[1.0, 1.0, 1.0], [1.115, 1.0, 0.931], [1.6, 1.0, 0.45], [0.7, 1.0, 1.7]] {
        let o = Observer::Camera(CameraObserver { white_balance: gains(light), ..camera(L, CameraResponse::DorfDigitalMedian) });
        let Some(s) = shoot(&o, &[scaled(light, L / KM_PHOTOPIC)], 1, 0.0, None, 0) else { return };
        let p = s.display[0];
        assert!((p[0] - p[1]).abs() < 2e-3 && (p[2] - p[1]).abs() < 2e-3, "{light:?}: {p:?}");
    }
}

/// CIELAB chroma of grey rock in open shade, two stops under the meter, as the picture shows it.
fn shade_chroma(shade: [f64; 3], g: [f64; 3]) -> Option<f64> {
    let o = Observer::Camera(CameraObserver { white_balance: g, ..camera(L, CameraResponse::DorfDigitalMedian) });
    let p = shoot(&o, &[scaled(shade, 0.25 * L / KM_PHOTOPIC)], 1, 0.0, None, 0)?.display[0];
    let c = lch([decode(p[0]), decode(p[1]), decode(p[2])]);
    eprintln!("gains {g:.3?}: shade {:?}, L* {:.0}, C* {:.1}, hue {:.0}", p.map(|v| (255.0 * v).round()), c[0], c[1], c[2]);
    assert!((8.0..25.0).contains(&c[0]), "shade at L* {:.0} says nothing", c[0]);
    Some(c[1])
}

/// Navy shade, measured by lane light at Blanche with the sun 4.9 deg up under clouds: gains 0.765
/// and 1.369, shaded slopes blue over green 1.17. A blind reviewer took no correction over the full
/// one ("one saturated blue filter") and wanted near rock about half way: that is the limit.
const NAVY_SHADE: [f64; 3] = [1.0 / 1.10, 1.0, 1.17];
const NAVY_GAINS: [f64; 3] = [0.765, 1.0, 1.369];

fn navy_limit() -> Option<f64> {
    Some(0.5 * (shade_chroma(NAVY_SHADE, [1.0; 3])? + shade_chroma(NAVY_SHADE, NAVY_GAINS)?))
}

#[test]
#[ignore = "bug: --wb scene corrects a low sun in full and more than triples the chroma of its shade; fix: camera-wb a079d3be (--wb-keep 0.7)"]
fn low_sun_white_balance_does_not_make_shade_navy() {
    let Some(limit) = navy_limit() else { return };
    let app = include_str!("../../../apps/stw/src/engine.rs");
    let full = shade_chroma(NAVY_SHADE, NAVY_GAINS).unwrap();
    assert!(app.contains("wb_keep: 0.7,") || full <= limit, "shade C* {full:.1}, limit {limit:.1}");
}

/// What the fix has to do: camera-wb's gains, 0.7 of the way back to the daylight setting, stay
/// inside the limit; 0.5 does not.
#[test]
fn partial_white_balance_ends_navy_shade() {
    let Some(limit) = navy_limit() else { return };
    let day = [0.8917f64, 1.0, 1.0918];
    let at = |keep: f64| shade_chroma(NAVY_SHADE, std::array::from_fn(|c| day[c].powf(keep) * NAVY_GAINS[c].powf(1.0 - keep))).unwrap();
    let (half, most) = (at(0.5), at(0.7));
    eprintln!("limit {limit:.1}: keep 0.5 {half:.1}, keep 0.7 {most:.1}");
    assert!(most <= limit && half > limit);
}

/// At noon the same balance is harmless: shade keeps the blue of its sky and no more than 8 C* on top.
#[test]
fn noon_white_balance_leaves_shade_alone() {
    let shade = [0.72, 1.0, 1.45]; // clear sky light on grey rock
    let (Some(none), Some(full)) = (shade_chroma(shade, [1.0; 3]), shade_chroma(shade, gains([178.9, 160.4, 149.4]))) else { return };
    assert!(full - none < 8.0, "{none:.1} to {full:.1}");
}

// ---- ADR 0048 ----

const MOON_R: f64 = 0.0047; // rad
const N: usize = 128;

/// A full Moon of `l` cd/m^2 in a dark sky, its left `cover` hidden; pixel solid angles beside it.
fn moon_scene(l: f64, cover: f64) -> (Vec<[f64; 3]>, Vec<f64>) {
    let t = (0.5 * VIEW.fov_y_deg.to_radians()).tan();
    let pitch = 2.0 * t / N as f64;
    (0..N * N)
        .map(|i| {
            let (x, y) = (((i % N) as f64 + 0.5) * pitch - t, ((i / N) as f64 + 0.5) * pitch - t);
            let on = x.hypot(y) < MOON_R && x > (2.0 * cover - 1.0) * MOON_R;
            (grey(if on { l } else { 1e-3 }), pitch * pitch / (1.0 + x * x + y * y).powf(1.5))
        })
        .unzip()
}

/// Light the optics put outside the disc, and the whole picture's light, over the disc's own.
fn spread(o: &Observer, l: f64, cover: f64) -> Option<(f64, f64, Vec<f64>)> {
    let (img, omega) = moon_scene(l, cover);
    let (off, on) = (shoot(o, &img, N, 0.0, None, 0)?, shoot(o, &img, N, 0.0, Some(MOON_R), 0)?);
    assert_eq!(off.hist[..HIST_BINS], on.hist[..HIST_BINS], "glare must stay out of metering");
    let sum = |s: &Shot, dark: bool| s.linear.iter().zip(&omega).zip(&img).filter(|(_, c)| !dark || c[1] * KM_PHOTOPIC < 1.0).map(|((p, w), _)| f64::from(p[1]) * w).sum::<f64>();
    let (base, total) = (sum(&off, false), sum(&on, false));
    // outward from the disc's edge along the middle row
    let row = (N / 2..N).map(|x| f64::from(on.linear[N / 2 * N + x][1] - off.linear[N / 2 * N + x][1])).collect();
    Some(((sum(&on, true) - sum(&off, true)) / base, total / base, row))
}

/// Camera: a normalised wing with 0.5% of the disc's light, taken from the disc: no energy added.
#[test]
fn camera_disc_glare_adds_no_energy() {
    let o = Observer::Camera(camera(1.0, CameraResponse::StandIn));
    let Some((wing, total, row)) = spread(&o, 2500.0, 0.0) else { return };
    eprintln!("wing outside the disc {wing:.5} of its light, whole picture {total:.5}");
    assert!((0.994..1.0005).contains(&total), "{total}");
    assert!((0.002..0.005).contains(&wing), "{wing}");
    let out = &row[N / 10..];
    assert!(out.windows(2).all(|w| w[1] <= w[0] * 1.001) && out[0] > 0.0, "falls with angle");
}

/// "Partial occlusion, extinction and phase affect the sum automatically", and only luminous
/// ground counts: a disc under 1 cd/m^2 makes no glare.
#[test]
fn disc_glare_follows_the_visible_light() {
    for o in [Observer::Camera(camera(1.0, CameraResponse::StandIn)), Observer::Eye(EyeObserver::new(EyeState::steady(0.1)))] {
        let veil = |l: f64, cover: f64| spread(&o, l, cover).map(|s| s.2[N / 2 - 8]);
        let Some(full) = veil(2500.0, 0.0) else { return };
        let (half, dim, hidden, dark) = (veil(2500.0, 0.5).unwrap(), veil(250.0, 0.0).unwrap(), veil(2500.0, 1.0).unwrap(), veil(0.9, 0.0).unwrap());
        // The eye's rod part is not linear in light, so only its order is fixed.
        let exact = matches!(o, Observer::Camera(_));
        assert!(if exact { (half / full - 0.5).abs() < 0.03 && (dim / full - 0.1).abs() < 0.005 } else { dim < half && half < full }, "{half} {dim} of {full}");
        assert!(full > 0.0 && hidden == 0.0 && dark == 0.0, "{hidden} {dark}");
    }
}

/// Eye: the softened CIE veil holds 0.141 of the light over the hemisphere at the default age and
/// pigment, and the disc gives up 0.14 for it.
#[test]
fn eye_disc_glare_integral_is_the_stated_share() {
    let (r, e) = (0.27f64.to_radians(), EyeObserver::new(EyeState::steady(1.0)));
    let n = 200_000;
    let d = std::f64::consts::FRAC_PI_2 / f64::from(n);
    let share: f64 = (0..n)
        .map(|i| {
            let th = (f64::from(i) + 0.5) * d;
            let t2 = (2.0 * (0.5 * th).sin()).powi(2) + r * r;
            glare_psf((2.0 * (0.5 * t2.sqrt()).min(1.0).asin()).to_degrees(), e.age, e.pigmentation) * std::f64::consts::TAU * th.sin() * d
        })
        .sum();
    eprintln!("CIE veil over the hemisphere: {share:.4}");
    assert!((share - 0.141).abs() < 0.001, "{share}");
    assert!(include_str!("../shaders/optics.slang").contains("rad *= eye ? .86 : .995;"));
}
