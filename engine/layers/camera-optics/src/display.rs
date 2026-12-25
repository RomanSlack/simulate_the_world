//! CPU twin of the camera branch of `optics.slang` `finish`, without noise: one pixel's sensor
//! signal (fraction of saturation per channel, exposure and white balance applied) to the
//! linear display colour before the final clamp to 0..1, so a channel outside the display's
//! gamut or range shows (season-autumn).

use crate::pass::{CAMERA_CURVE, CAMERA_SATURATION, CameraResponse, PHONE_CURVE, PHONE_SATURATION, shadow_chroma_factor};

pub const LUMA: [f32; 3] = [0.212_672_9, 0.715_152_2, 0.072_175];
/// The metered level as a fraction of saturation, q K / 78 (ISO 12232 and 2720).
pub const METER_FRACTION: f32 = 0.104;
/// Signal of a channel above which the DoRF response gives 255: 1 / 1.4677 of saturation, 2.71
/// stops over the metered level.
pub const DORF_WHITE: f32 = 1.0 / 1.4677;

pub fn luma(c: [f32; 3]) -> f32 {
    LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2]
}

pub fn srgb_encode(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

fn srgb_decode(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// CIE L* of a linear display luminance.
pub fn lstar(y: f32) -> f32 {
    if y > 0.008856 { 116.0 * y.cbrt() - 16.0 } else { 903.3 * y }
}

fn saturate_about_luma(y: [f32; 3], k: f32) -> [f32; 3] {
    let l = luma(y);
    y.map(|v| l + k * (v - l))
}

fn measured_curve(k: &[f32; 15], x: f32) -> f32 {
    let l = x.max(1e-12).log2() + 9.0;
    if l <= 0.0 {
        return k[0] * l.exp2();
    }
    if l >= 14.0 {
        return (k[14].log2() * (1.0 - (l - 14.0).min(1.0))).exp2().min(1.0);
    }
    let i = l.floor() as usize;
    (k[i].log2() + (k[i + 1].log2() - k[i].log2()) * (l - i as f32)).exp2()
}

/// Linear Rec.709 display colour of a noise-free sensor signal, not yet clamped.
pub fn display_linear(signal: [f32; 3], response: CameraResponse, shadow_chroma: bool) -> [f32; 3] {
    let y = match response {
        CameraResponse::StandIn => signal.map(|c| (1.0 - (-1.4 * c.clamp(0.0, 1.0)).exp()) / (1.0 - (-1.4f32).exp())),
        CameraResponse::DorfDigitalMedian => {
            let kn = 0.2343f32.powf(1.0976);
            signal.map(|c| {
                let xn = (c.max(0.0) / DORF_WHITE).min(1.0).powf(1.0976);
                srgb_decode(xn / (xn + kn) * (1.0 + kn))
            })
        }
        CameraResponse::PhoneHdrPlus | CameraResponse::CameraMedian => {
            let (k, s) = if response == CameraResponse::PhoneHdrPlus { (&PHONE_CURVE, PHONE_SATURATION) } else { (&CAMERA_CURVE, CAMERA_SATURATION) };
            saturate_about_luma(signal.map(|c| measured_curve(k, c.max(0.0) / METER_FRACTION)), s)
        }
    };
    if shadow_chroma { saturate_about_luma(y, shadow_chroma_factor(lstar(luma(y)))) } else { y }
}

/// CIELAB (D65) L*, chroma and hue angle (degrees) of a linear Rec.709 colour, negative channels allowed.
pub fn lab_lch(c: [f32; 3]) -> [f32; 3] {
    let m = [[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.119192, 0.9503041]];
    let w = [0.95047, 1.0, 1.08883];
    let f: [f32; 3] = std::array::from_fn(|i| {
        let t: f32 = (0..3).map(|k| m[i][k] * c[k]).sum::<f32>() / w[i];
        if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 }
    });
    let (a, b) = (500.0 * (f[0] - f[1]), 200.0 * (f[1] - f[2]));
    [116.0 * f[1] - 16.0, a.hypot(b), b.atan2(a).to_degrees()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::{Look, agx_display};

    /// Turned leaves on 5 October 2026 at the Valley View stand, white-balanced sensor signals from
    /// `examples/autumn_light.rs` (AOD550 0.024): 08:30 facing the sun and backlit, 13:15 facing
    /// the sun and backlit. Aspen yellow, aspen orange, maple red, maple orange, oak russet.
    const LEAVES: [[f32; 3]; 20] = [
        [1.051, 0.593, 0.017], [0.766, 0.380, 0.009], [0.581, 0.366, 0.014], [0.424, 0.234, 0.007],
        [0.907, 0.344, 0.026], [0.661, 0.221, 0.013], [0.501, 0.213, 0.021], [0.366, 0.136, 0.011],
        [0.619, 0.082, 0.036], [0.451, 0.052, 0.019], [0.342, 0.050, 0.030], [0.249, 0.032, 0.015],
        [0.825, 0.417, 0.038], [0.601, 0.268, 0.020], [0.456, 0.257, 0.032], [0.332, 0.165, 0.016],
        [0.515, 0.172, 0.051], [0.376, 0.111, 0.027], [0.285, 0.106, 0.043], [0.208, 0.068, 0.021],
    ];

    /// The scene's own colour at the display's luminance against the display colour: chroma ratio, hue shift.
    fn kept(signal: [f32; 3], shown: [f32; 3]) -> (f32, f32) {
        let k = luma(shown) / luma(signal);
        let (a, b) = (lab_lch(signal.map(|v| v * k)), lab_lch(shown));
        (b[1] / a[1], (b[2] - a[2] + 540.0).rem_euclid(360.0) - 180.0)
    }

    #[test]
    fn turned_leaves_stay_in_gamut_and_keep_their_hue() {
        for response in [CameraResponse::StandIn, CameraResponse::DorfDigitalMedian] {
            for s in LEAVES {
                let d = display_linear(s, response, true);
                assert!(d.iter().all(|&v| v >= 0.0), "{response:?} {s:?}: {d:?} below 0");
                assert!(d[1] < 0.99 && d[2] < 0.99, "{response:?} {s:?}: {d:?}: only red may clip");
                let (chroma, hue) = kept(s, d.map(|v| v.min(1.0)));
                // Photographs turn as far towards yellow from their dark to their bright leaves
                // (aspen 69 to 90, bigtooth maple 51 to 82 degrees; docs/research/light/season-autumn.md).
                assert!((0.8..1.4).contains(&chroma) && hue.abs() < 21.0, "{response:?} {s:?}: chroma {chroma} hue {hue}");
            }
        }
    }

    #[test]
    fn looks_do_not_bleach_sunlit_leaves() {
        for look in [Look::CINEMATIC, Look { highlight: [1.5, 5.5, 0.72], ..Look::CINEMATIC }] {
            for s in LEAVES {
                let (chroma, hue) = kept(s, agx_display(s.map(|v| v / METER_FRACTION * 0.18), &look));
                assert!(chroma > 0.6 && hue.abs() < 21.0, "{look:?} {s:?}: chroma {chroma} hue {hue}");
            }
        }
        // Clouds keep the shoulder: white in daylight, and in golden light (R/B 1.39).
        for cloud in [[1.44f32; 3], [1.7, 1.45, 1.22]] {
            let bare = Look { highlight: [0.0, 1.0, 0.0], ..Look::CINEMATIC };
            assert!(luma(agx_display(cloud, &Look::CINEMATIC)) > luma(agx_display(cloud, &bare)) + 0.1);
        }
    }
}
