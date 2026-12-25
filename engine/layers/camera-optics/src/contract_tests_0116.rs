//! ADR 0116 (the viewing camera), on the shader's own text like its parent. The meter's own rule is
//! also in `exposure::tests::light_meter_holds_still_and_follows_real_darkness`.

use super::*;
use crate::exposure::{STEADY_FOLLOW, STEADY_RANGE_STOPS, SUNLIT_COMPENSATION_EV, incident_luminance, steady_metered};
use crate::pass::{CAMERA_CHROMA, CAMERA_CURVE};

/// Point 2: an incident reading with ISO 2720's C = 340 and the dome averaged over headings.
#[test]
fn light_sets_the_exposure() {
    assert!((incident_luminance(100_000.0, 15_000.0) - 65_000.0 * 12.5 / 340.0).abs() < 1e-6);
    assert!((incident_luminance(0.0, 5000.0) * 2.0 - incident_luminance(0.0, 10_000.0)).abs() < 1e-9);
    assert_eq!((STEADY_FOLLOW, SUNLIT_COMPENSATION_EV), (0.75, 0.33));
}

/// "At constant light the exposure moves by [no] more than 0.75 of the frame meter's own swing, or
/// a turn on the spot shows a visible jump": both, over 12 stops of frame brightness.
#[test]
fn turning_on_the_spot_never_jumps() {
    let light = 2400.0;
    let at = |stops: f64| steady_metered(light, light * stops.exp2(), 1.0).log2();
    for i in -600..600 {
        let (a, b) = (f64::from(i) * 0.01, f64::from(i + 1) * 0.01);
        let share = (at(b) - at(a)) / (b - a);
        let inside = a.abs().max(b.abs()) <= STEADY_RANGE_STOPS + 1e-9;
        assert!(share > 0.0 && share <= if inside { 0.75 + 1e-6 } else { 1.0 + 1e-6 }, "{a:.2}: follows by {share}");
    }
    // twilight and space hand over to the frame without a step
    let mix = |s: f64| steady_metered(light, 100.0, s).log2();
    assert!((0..100).all(|i| (mix(f64::from(i + 1) * 0.01) - mix(f64::from(i) * 0.01)).abs() < 0.005));
}

/// Point 1: the shader draws the fitted curve, white comes 4 stops over the meter (98% of display
/// light) and not at DoRF's 2.7, and the shadows are DoRF's within 1 code down to 5 stops under.
#[test]
fn camera_curve_is_the_fitted_one() {
    let img: Vec<_> = (-9..=5).map(|i| grey(L * f64::from(i).exp2() * 1.0)).collect();
    let o = |r| Observer::Camera(CameraObserver { shadow_chroma: false, ..camera(L, r) });
    let Some(s) = shoot(&o(CameraResponse::CameraMedian), &img, 15, 0.0, None, 0) else { return };
    let dorf = shoot(&o(CameraResponse::DorfDigitalMedian), &img, 15, 0.0, None, 0).unwrap();
    for (i, (p, want)) in s.display.iter().zip(CAMERA_CURVE).enumerate() {
        let got = decode(p[1]);
        assert!((got / f64::from(want) - 1.0).abs() < 0.02, "knot {i}: {got} for {want}");
        eprintln!("{:+} stops: camera {:.1}, DoRF {:.1}", i as i32 - 9, 255.0 * p[1], 255.0 * dorf.display[i][1]);
    }
    let code = |s: &Shot, stops: usize| 255.0 * s.display[9 + stops][1];
    assert!(code(&dorf, 3) > 254.9 && code(&s, 3) < 246.0 && code(&s, 4) > 250.0);
}

/// Point 1: chroma by hue. The shader's gains are `CAMERA_CHROMA`'s: 0.84 at pure green (hue 120) and
/// 1.13 at pure blue (240). Real foliage (about 95) and sky (about 215) get 0.92 and 1.04.
#[test]
fn camera_chroma_by_hue_is_the_fitted_one() {
    let k = CAMERA_CHROMA.map(f64::from);
    let gain = |deg: f64| {
        let h = deg.to_radians();
        k[0] + k[1] * h.cos() + k[2] * h.sin() + k[3] * (2.0 * h).cos() + k[4] * (2.0 * h).sin()
    };
    eprintln!("foliage {:.2}, soil {:.2}, sky {:.2}", gain(95.0), gain(25.0), gain(215.0));
    assert!((gain(120.0) - 0.84).abs() < 0.01 && (gain(240.0) - 1.13).abs() < 0.01);
    // through the shader: saturation of the encoded colour, before (no colour stage: grey-curve) and after
    for (name, c) in COLOURS {
        let c = scaled(c, 0.3 * L);
        let o = Observer::Camera(CameraObserver { shadow_chroma: false, ..camera(L, CameraResponse::CameraMedian) });
        let Some(s) = shoot(&o, &[c], 1, 0.0, None, 0) else { return };
        let bare = |k: usize| f64::from(shoot(&o, &[[c[k]; 3]], 1, 0.0, None, 0).unwrap().display[0][1]);
        let b = [bare(0), bare(1), bare(2)];
        let l = 0.2126 * b[0] + 0.7152 * b[1] + 0.0722 * b[2];
        let hue = (0.866_025_4 * (b[1] - b[2])).atan2(b[0] - 0.5 * (b[1] + b[2])).to_degrees();
        for (i, &v) in b.iter().enumerate() {
            let want = (l + gain(hue) * (v - l)).clamp(0.0, 1.0);
            assert!((f64::from(s.display[0][i]) - want).abs() < 2e-3, "{name}: {:?}, wanted {want} in channel {i}", s.display[0]);
        }
    }
}

/// A broken pixel of the scene stays one pixel under the chroma blur of the photo signature.
#[test]
fn a_nan_pixel_stays_one_pixel() {
    let o = Observer::Camera(camera(L, CameraResponse::CameraMedian).with_photo_signature(&crate::PhotoCamera::MEASURED));
    let mut img = vec![grey(L); 21 * 21];
    img[220] = [f64::NAN; 3];
    let Some(s) = shoot(&o, &img, 21, 0.0, None, 0) else { return };
    assert!(s.display.iter().flatten().all(|v| v.is_finite()));
    let dark = s.display.iter().filter(|p| p[1] < 0.2).count();
    assert!(dark <= 1, "{dark} dark pixels");
}

/// Points 3 and 4: white balance keeps 0.7 of the light (`partial_white_balance_ends_navy_shade` holds
/// what that must do), and the scoring camera is as it was.
#[test]
fn defaults_are_the_stated_ones() {
    let app = include_str!("../../../apps/stw/src/engine.rs");
    assert!(app.contains("wb_keep: 0.7,"));
    let c = camera(L, CameraResponse::DorfDigitalMedian);
    let clean = c.with_photo_signature(&crate::PhotoCamera { full_well_iso100: c.full_well_iso100, read_noise_e: 0.0, ..crate::PhotoCamera::CLEAN });
    assert_eq!(c, clean);
}

/// The lens's veiling glare (off by default) spreads light and adds none: its kernel over the whole
/// grid sums to 1, and the picture takes `1 - g` of itself.
#[test]
fn veiling_glare_kernel_adds_no_energy() {
    let r0 = f64::from(crate::pass::GLARE_CORE_TEXELS);
    let norm = r0.sqrt() / (4.0 * std::f64::consts::PI);
    let n = 400i32;
    let inside: f64 = (-n..=n).flat_map(|y| (-n..=n).map(move |x| f64::from(x * x + y * y))).filter(|d2| *d2 <= f64::from(n * n)).map(|d2| (d2 + r0 * r0).powf(-1.25)).sum();
    let sum = inside * norm + (f64::from(n * n) + r0 * r0).powf(-0.25) * r0.sqrt();
    eprintln!("veiling glare kernel sums to {sum:.4}");
    assert!((sum - 1.0).abs() < 0.005, "{sum}");
    let src = include_str!("../shaders/optics.slang");
    assert!(src.contains("c = (1.0 - P.optic.w) * c + P.optic.w * glare_at(id.xy);") && src.contains("rsqrt(q * q * sqrt(q))"));
}
