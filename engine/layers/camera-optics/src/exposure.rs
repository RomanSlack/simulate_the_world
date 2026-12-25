//! Absolute exposure: camera settings, metering, and the engine's `pre_exposure`.
//!
//! Sources: ISO 12232 (saturation-based sensitivity, 78 lx s at ISO 1), ISO 2720
//! (reflected-light meter constant K = 12.5 cd s m^-2), and Lagarde and de Rousiers
//! 2014, "Moving Frostbite to PBR", section 5.1 (lens and sensor factor q = 0.65).

/// Reflected-light meter calibration constant K (cd s m^-2), ISO 2720 (Canon, Nikon).
pub const METER_K: f64 = 12.5;
/// Lens and sensor factor q = (pi/4) T v(theta) cos^4(theta) for a typical lens
/// (T = 0.9 transmission, v = 0.98 vignetting, theta = 10 deg): 0.65.
pub const LENS_Q: f64 = 0.65;
/// Saturation-based sensitivity constant (lx s) of ISO 12232: H_sat = 78 / S.
pub const ISO_SATURATION: f64 = 78.0;

/// `color.hdr` stores radiance times `pre_exposure`. This value is where the observer's
/// adaptation luminance lands: low enough that the noon Sun disc (about 1.6e9 cd/m^2,
/// 3.2e5 times a 5,000 cd/m^2 sky) stays under the f16 maximum of 65,504 with 3x margin,
/// high enough that 1e-4 of the adaptation level is still resolved (f16 subnormals).
pub const PRE_EXPOSURE_TARGET: f64 = 0.0625;

/// Camera settings as recorded in EXIF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraSettings {
    /// Relative aperture N (f-number).
    pub f_number: f64,
    /// Exposure time t, seconds.
    pub shutter_s: f64,
    /// ISO speed S (saturation-based).
    pub iso: f64,
}

impl CameraSettings {
    /// EV at ISO 100: log2(N^2 / t) - log2(S / 100).
    pub fn ev100(&self) -> f64 {
        (self.f_number * self.f_number / self.shutter_s).log2() - (self.iso / 100.0).log2()
    }
    /// Scene luminance (cd/m^2) that just saturates the sensor on axis:
    /// L_sat = 78 / (S q) * N^2 / t.
    pub fn saturation_luminance(&self) -> f64 {
        ISO_SATURATION / (self.iso * LENS_Q) * self.f_number * self.f_number / self.shutter_s
    }
}

/// Limits of an automatic exposure program (what a real camera can do handheld).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExposureProgram {
    pub f_number: f64,
    pub shutter_min_s: f64,
    pub shutter_max_s: f64,
    pub iso_min: f64,
    pub iso_max: f64,
    /// Exposure compensation in stops (positive = brighter).
    pub compensation_ev: f64,
}

impl ExposureProgram {
    /// Aperture priority at f/4, 1/8000 to 1/30 s, ISO 100 to 12,800: a handheld
    /// mirrorless camera. At night it runs out of exposure and the image goes dark
    /// and noisy, as real handheld photos do.
    pub fn handheld() -> Self {
        Self { f_number: 4.0, shutter_min_s: 1.0 / 8000.0, shutter_max_s: 1.0 / 30.0, iso_min: 100.0, iso_max: 12_800.0, compensation_ev: 0.0 }
    }

    /// Settings for a metered average luminance (cd/m^2), reflected-meter rule
    /// N^2 / t = L S / K: shutter first, then ISO, then underexpose.
    pub fn settings_for(&self, metered_luminance: f64) -> CameraSettings {
        let l = metered_luminance.max(1e-12) * 2f64.powf(-self.compensation_ev);
        let n2 = self.f_number * self.f_number;
        // At ISO_min: t = N^2 K / (L S).
        let t = (n2 * METER_K / (l * self.iso_min)).clamp(self.shutter_min_s, self.shutter_max_s);
        let iso = (n2 * METER_K / (l * t)).clamp(self.iso_min, self.iso_max);
        CameraSettings { f_number: self.f_number, shutter_s: t, iso }
    }
}

/// Incident-light meter constant C (lx s), ISO 2720, for a dome receptor (Sekonic: 340).
pub const METER_C_DOME: f64 = 340.0;

/// Scene luminance (cd/m^2) an incident-light meter stands for: a dome receptor held upright at
/// the camera, averaged over the headings it could face. A dome takes `(1 + cos theta) / 2` of a
/// beam, so the average over headings is half the beam whatever the sun's height, plus the
/// sky's illuminance on a level card. The settings follow as for a reflected reading:
/// `N^2 / t = E S / C`, so `L = E K / C`.
pub fn incident_luminance(beam_normal_lux: f64, sky_lux: f64) -> f64 {
    (0.5 * beam_normal_lux + sky_lux) * METER_K / METER_C_DOME
}

/// Share of the frame's departure from the light that the exposure follows inside
/// [`STEADY_RANGE_STOPS`]. Measured on 92 daylight raw files against their own cameras' JPEGs
/// (`tools/exposure_follow.py`): 0.75, 90% interval 0.68 to 0.80, the same for bright and dark frames.
pub const STEADY_FOLLOW: f64 = 0.75;
/// Compensation (stops) of those cameras where the frame reads what sunlight reads (EV100 14.4):
/// +0.33 over the 44 sunlit scenes (0.21 to 0.48), +0.38 over all 92 (0.24 to 0.52).
pub const SUNLIT_COMPENSATION_EV: f64 = 0.33;
/// Departure (stops) up to which the frame counts as the same place seen another way.
pub const STEADY_RANGE_STOPS: f64 = 1.5;

/// Metered luminance of a camera that knows the light: the light on the scene sets it, and the
/// frame's own average moves it by [`STEADY_FOLLOW`] of the difference within
/// [`STEADY_RANGE_STOPS`]. Beyond that (under a canopy, in a gorge) the rest is followed in full.
/// `light_share` 1 = this rule, 0 = the frame's average alone (night, space).
pub fn steady_metered(light: f64, frame: f64, light_share: f64) -> f64 {
    let inside = (frame / light).log2().clamp(-STEADY_RANGE_STOPS, STEADY_RANGE_STOPS);
    frame * (-light_share * (1.0 - STEADY_FOLLOW) * inside).exp2()
}

/// How far a camera develops a scene from its frame average, by the scene's highlights: stops of
/// brightness = [`HIGHLIGHT_OFFSET_EV`] - [`HIGHLIGHT_WEIGHT`] x (98th percentile over the average).
/// Fitted on 92 daylight raw files against their own cameras' JPEGs (`tools/scene_contrast.py`
/// meters): 90% intervals 0.39 to 0.56 and 0.82 to 1.26 over 78 camera groups; the residual falls
/// from 0.72 to 0.53 stop. Metering the lower part of the frame (the land) explains nothing (0.73).
pub const HIGHLIGHT_WEIGHT: f64 = 0.47;
pub const HIGHLIGHT_OFFSET_EV: f64 = 1.05;

/// Metered luminance of a camera that weighs highlights: `average` (its frame average) moved by the
/// highlights of the same histogram. `share` 0 leaves the average alone (night, space).
pub fn highlight_metered(hist: &[u32], average: f64, share: f64) -> f64 {
    let Some(p98) = metered_luminance(hist, 0.97, 0.99) else { return average };
    average * (share * (HIGHLIGHT_WEIGHT * (p98 / average).log2() - HIGHLIGHT_OFFSET_EV)).exp2()
}

/// Where a raw converter sets black and white (camera-optics-0019): the scene's 1st and 99th
/// percentile are moved outwards towards where they sit in photographs, within
/// [`DEVELOP_BLACK_MAX`] and [`DEVELOP_WHITE_MAX`]. A scene that has the range already is left alone.
/// Cameras' own JPEGs do not do this (`tools/scene_contrast.py raws`: slope against scene contrast
/// has exponent -0.02, 90% -0.09 to 0.04): it is the photographer's step, not the camera's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DevelopPoints {
    /// Stops from the metered level down to the 1st and up to the 99th percentile.
    pub black_at: f64,
    pub white_at: f64,
    /// Slope at those points, 1 = unchanged.
    pub black: f64,
    pub white: f64,
}

/// Median 1st and 99th percentile of 17 daylight landscapes, stops from the frame meter.
pub const PHOTO_BLACK_STOPS: f64 = 2.70;
pub const PHOTO_WHITE_STOPS: f64 = 2.28;
/// Largest slope at the black point: the steepest any of those 92 cameras gives its picture.
pub const DEVELOP_BLACK_MAX: f64 = 1.4;
/// Largest slope at the white point, chosen by blind review after the fact: 1.4 made sunlit rock
/// chalky on vv014 (99th percentile 236, photo 226, 223 with 1.2) and was preferred only at the feet.
pub const DEVELOP_WHITE_MAX: f64 = 1.2;

impl DevelopPoints {
    pub const NONE: Self = Self { black_at: 1.0, white_at: 1.0, black: 1.0, white: 1.0 };

    /// From a frame's histogram and its metered luminance; `share` 0 = none (night, space).
    pub fn from_histogram(hist: &[u32], metered: f64, share: f64) -> Self {
        let Some((lo, hi)) = histogram_percentile(hist, 0.01).zip(histogram_percentile(hist, 0.99)) else { return Self::NONE };
        let (black_at, white_at) = ((metered / lo).log2().max(0.1), (hi / metered).log2().max(0.1));
        let slope = |at: f64, photo: f64, most: f64| 1.0 + share * ((photo / at).clamp(1.0, most) - 1.0);
        Self { black_at, white_at, black: slope(black_at, PHOTO_BLACK_STOPS, DEVELOP_BLACK_MAX), white: slope(white_at, PHOTO_WHITE_STOPS, DEVELOP_WHITE_MAX) }
    }

    /// One step of `a` (0 to 1) towards `to`.
    pub fn ease(self, to: Self, a: f64) -> Self {
        let e = |x: f64, y: f64| x + (y - x) * a;
        Self { black_at: e(self.black_at, to.black_at), white_at: e(self.white_at, to.white_at), black: e(self.black, to.black), white: e(self.white, to.white) }
    }

    /// Stops over the metered level after the development (CPU twin of `optics.slang` `develop`).
    pub fn develop_stops(&self, u: f64) -> f64 {
        let [x, y, z, w] = self.params().map(f64::from);
        if u < 0.0 { u * (1.0 + y * (-u * x).min(1.0)) } else { u * (1.0 + w * (u * z).min(1.0)) }
    }

    pub(crate) fn params(&self) -> [f32; 4] {
        [1.0 / self.black_at, self.black - 1.0, 1.0 / self.white_at, self.white - 1.0].map(|v| v as f32)
    }
}

/// Luminance (cd/m^2) below which the share `q` of the pixels lies, linear in log2 inside a bin.
pub fn histogram_percentile(hist: &[u32], q: f64) -> Option<f64> {
    let total: u64 = hist.iter().map(|&c| c as u64).sum();
    let (want, mut seen) = (q * total as f64, 0.0);
    for (i, &c) in hist.iter().enumerate().filter(|&(_, &c)| c > 0) {
        if seen + c as f64 >= want {
            return Some((HIST_LOG2_MIN + (i as f64 + (want - seen) / c as f64) * HIST_LOG2_STEP).exp2());
        }
        seen += c as f64;
    }
    None
}

/// Number of log2-luminance bins of the GPU meter histogram.
pub const HIST_BINS: usize = 128;
/// log2(cd/m^2) of the lower edge of bin 0 (1e-6 cd/m^2, below the absolute threshold).
pub const HIST_LOG2_MIN: f64 = -20.0;
/// Bin width in stops: 128 bins span -20 to +34 (1e-6 to 1.7e10 cd/m^2).
pub const HIST_LOG2_STEP: f64 = 54.0 / HIST_BINS as f64;

/// Geometric-mean luminance (cd/m^2) of the pixels between two percentiles of the
/// histogram (`lo`, `hi` in 0..1). Excluding the brightest few percent keeps the Sun
/// disc from setting exposure, the way matrix metering and eye adaptation both
/// discount small bright sources.
pub fn metered_luminance(hist: &[u32], lo: f64, hi: f64) -> Option<f64> {
    let total: u64 = hist.iter().map(|&c| c as u64).sum();
    if total == 0 {
        return None;
    }
    let (a, b) = (lo * total as f64, hi * total as f64);
    let (mut seen, mut wsum, mut lsum) = (0.0f64, 0.0f64, 0.0f64);
    for (i, &c) in hist.iter().enumerate() {
        let (c0, c1) = (seen, seen + c as f64);
        seen = c1;
        let w = (c1.min(b) - c0.max(a)).max(0.0);
        if w > 0.0 {
            wsum += w;
            lsum += w * (HIST_LOG2_MIN + (i as f64 + 0.5) * HIST_LOG2_STEP);
        }
    }
    (wsum > 0.0).then(|| 2f64.powf(lsum / wsum))
}

/// Integer bin of a luminance (used by tests to build histograms; the GPU uses the
/// same formula in `optics.slang`).
pub fn hist_bin(luminance: f64) -> usize {
    let x = ((luminance.max(1e-30).log2() - HIST_LOG2_MIN) / HIST_LOG2_STEP).floor();
    x.clamp(0.0, (HIST_BINS - 1) as f64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sunny_16() {
        // Sunny 16 rule: f/16, 1/100 s at ISO 100 for a sunlit scene: EV100 about 14.6.
        let s = CameraSettings { f_number: 16.0, shutter_s: 0.01, iso: 100.0 };
        assert!((s.ev100() - 14.64).abs() < 0.01);
        // The meter maps a metered average to q K / 78 = 10.4% of saturation.
        let p = ExposureProgram { f_number: 16.0, ..ExposureProgram::handheld() };
        let l = 3000.0;
        let set = p.settings_for(l);
        let frac = l / set.saturation_luminance();
        assert!((frac - LENS_Q * METER_K / ISO_SATURATION).abs() < 1e-9, "{frac}");
    }

    #[test]
    fn development_leaves_a_full_range_alone() {
        let hist = |lo: f64, hi: f64| {
            let mut h = vec![0u32; HIST_BINS];
            h[hist_bin(1000.0 * (-lo).exp2())] = 30;
            h[hist_bin(1000.0)] = 940;
            h[hist_bin(1000.0 * hi.exp2())] = 30;
            h
        };
        let full = DevelopPoints::from_histogram(&hist(3.5, 3.0), 1000.0, 1.0);
        assert_eq!((full.black, full.white), (1.0, 1.0));
        let flat = DevelopPoints::from_histogram(&hist(1.0, 1.0), 1000.0, 1.0);
        assert_eq!((flat.black, flat.white), (DEVELOP_BLACK_MAX, DEVELOP_WHITE_MAX));
        // Dark, middle and light keep their order, and the metered level does not move.
        let s: Vec<f64> = (-60..=60).map(|i| flat.develop_stops(f64::from(i) * 0.1)).collect();
        assert!(s.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(flat.develop_stops(0.0), 0.0);
        assert_eq!(DevelopPoints::from_histogram(&hist(1.0, 1.0), 1000.0, 0.0).black, 1.0);
    }

    #[test]
    fn highlights_hold_the_exposure_down() {
        let scene = |bright: f64| {
            let mut h = vec![0u32; HIST_BINS];
            h[hist_bin(1000.0)] = 900;
            h[hist_bin(bright)] = 100;
            let m = metered_luminance(&h, 0.05, 0.95).unwrap();
            (m, highlight_metered(&h, m, 1.0), highlight_metered(&h, m, 0.0))
        };
        let (flat, cloud) = (scene(1000.0), scene(16_000.0));
        // A flat scene is developed a stop over its average, one with cloud four stops up is not.
        assert!(((flat.0 / flat.1).log2() - HIGHLIGHT_OFFSET_EV).abs() < 0.1);
        assert!((cloud.0 / cloud.1).log2() < -0.5);
        assert_eq!(cloud.2, cloud.0);
    }

    #[test]
    fn compensation_brightens() {
        let p = ExposureProgram::handheld();
        let q = ExposureProgram { compensation_ev: 0.5, ..p };
        assert!((p.settings_for(3000.0).ev100() - q.settings_for(3000.0).ev100() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn handheld_runs_out_at_night() {
        let p = ExposureProgram::handheld();
        let night = p.settings_for(1e-3);
        assert_eq!(night.shutter_s, p.shutter_max_s);
        assert_eq!(night.iso, p.iso_max);
        // Underexposed: the metered level lands far below 10.4% of saturation.
        assert!(1e-3 / night.saturation_luminance() < 1e-3);
    }

    #[test]
    fn light_meter_holds_still_and_follows_real_darkness() {
        // Clear noon (100 klx beam, 15 klx sky) lands near the sunny 16 rule, EV100 14.6.
        let l = incident_luminance(100_000.0, 15_000.0);
        let ev = ExposureProgram::handheld().settings_for(l).ev100();
        assert!((14.0..15.0).contains(&ev), "{ev}");
        // Looking from dark grass to bright cloud (2 stops) moves the exposure by 1.5, as cameras do.
        let swing = (steady_metered(l, 2.0 * l, 1.0) / steady_metered(l, 0.5 * l, 1.0)).log2();
        assert!((swing - 2.0 * STEADY_FOLLOW).abs() < 1e-9, "{swing}");
        // Five stops down (a cave of trees) is followed but for the steady range.
        let deep = (steady_metered(l, l / 32.0, 1.0) / l).log2();
        assert!((deep + 5.0 - (1.0 - STEADY_FOLLOW) * STEADY_RANGE_STOPS).abs() < 1e-9, "{deep}");
        assert_eq!(steady_metered(l, 3.0, 0.0), 3.0);
    }

    #[test]
    fn metering_ignores_the_sun() {
        let mut h = vec![0u32; HIST_BINS];
        h[hist_bin(5000.0)] += 980_000; // sky and ground
        h[hist_bin(1.6e9)] += 2_000; // Sun disc, 0.2% of pixels
        let m = metered_luminance(&h, 0.05, 0.95).unwrap();
        assert!((m.log2() - 5000f64.log2()).abs() < HIST_LOG2_STEP, "{m}");
    }
}
