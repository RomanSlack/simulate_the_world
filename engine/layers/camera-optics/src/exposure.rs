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
        let l = metered_luminance.max(1e-12) * 2f64.powf(self.compensation_ev);
        let n2 = self.f_number * self.f_number;
        // At ISO_min: t = N^2 K / (L S).
        let t = (n2 * METER_K / (l * self.iso_min)).clamp(self.shutter_min_s, self.shutter_max_s);
        let iso = (n2 * METER_K / (l * t)).clamp(self.iso_min, self.iso_max);
        CameraSettings { f_number: self.f_number, shutter_s: t, iso }
    }
}

/// How far sunlit snow sits above what the meter would make of it, in photographs: Provo,
/// 2009-01-03 12:30 MST, sun 27 deg, two frames at EV100 14.93 and two at 15.26 (EXIF, no
/// compensation), against snow of 17.0 under this light, so 1.7 to 2.1. The least of them leaves
/// the snow at 0.7 of white, as in those frames.
pub const SNOW_OVER_METER_EV: f64 = 1.7;
/// Visible reflectance of the snow that rule is written for (three days old).
const SNOW_REFLECTANCE: f64 = 0.86;

/// The meter's reading (cd/m^2) in snow country. A frame full of snow would be exposed as grey;
/// cameras stop [`SNOW_OVER_METER_EV`] below the snow instead. `beam_lux` is the sun normal to
/// itself, `sky_lux` the sky on level ground, `cover` 0..1 the snow around the camera. The light on
/// snow is that on a dome (half the beam and the sky), as slopes face the sun at any height. It
/// only ever lowers the reading, and does nothing without snow or in twilight and at night.
pub fn snow_metered(metered: f64, beam_lux: f64, sky_lux: f64, cover: f64) -> f64 {
    let dome = 0.5 * beam_lux + sky_lux;
    let day = ((dome.max(1e-9) / 300.0).log10()).clamp(0.0, 1.0);
    let most = SNOW_REFLECTANCE / std::f64::consts::PI * dome * (-SNOW_OVER_METER_EV).exp2();
    metered * (most / metered.max(1e-9)).min(1.0).powf(cover.clamp(0.0, 1.0) * day)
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
    fn snow_is_exposed_like_the_photographs() {
        let ev = |l: f64| ExposureProgram::handheld().settings_for(l).ev100();
        // The engine's own midday light on 15 January, frame reading 16.4: photographs have 14.6 to 15.6.
        let l = 12.5 / 100.0 * 16.4f64.exp2();
        let snow = ev(snow_metered(l, 100_600.0, 11_400.0, 1.0));
        assert!((14.9..15.5).contains(&snow), "{snow}");
        // No snow, a darker frame, or night: the reading stays.
        assert_eq!(snow_metered(l, 100_600.0, 11_400.0, 0.0), l);
        assert_eq!(snow_metered(1_000.0, 100_600.0, 11_400.0, 1.0), 1_000.0);
        assert_eq!(snow_metered(5.0, 0.0, 0.3, 1.0), 5.0);
    }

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
    fn handheld_runs_out_at_night() {
        let p = ExposureProgram::handheld();
        let night = p.settings_for(1e-3);
        assert_eq!(night.shutter_s, p.shutter_max_s);
        assert_eq!(night.iso, p.iso_max);
        // Underexposed: the metered level lands far below 10.4% of saturation.
        assert!(1e-3 / night.saturation_luminance() < 1e-3);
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
