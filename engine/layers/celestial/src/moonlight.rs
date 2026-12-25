//! How bright moonlight is: the Moon's irradiance by phase, from its measured reflectance.
//!
//! Reference: LIME, the ESA lunar irradiance model (ATBD D5, 2025, eq. of section 2.4 and
//! Table 2): 572 nights of a calibrated photometer at Izana and Teide, 2018 to 2022, SI
//! traceable, phase angles to 90 deg. The laws below are our own fit to it, within 1.2% at
//! 555 nm and 3% at 440 and 675 nm from 1.5 to 90 deg. Libration (a few percent) is left out.
//!
//! The opposition surge is the part a magnitude law of the form `0.026 a` misses: at 1.5 deg
//! the full Moon is 1.28 times that law, and 13 times a half Moon instead of 10.6.

use std::sync::OnceLock;

use glam::DVec3;

use crate::sky_pass::lommel_seeliger_phase;
use crate::spectral::integrate_rec709;
use crate::{AU_M, SkyState, sun_spectral_irradiance};

/// Distance the Moon's reflectance is normalised to (m).
pub const MOON_MEAN_DISTANCE_M: f64 = 384_400e3;
/// Solid angle of the Moon at that distance (sr), as used by ROLO and LIME.
const MOON_OMEGA: f64 = 6.4177e-5;
/// Smallest phase angle with data (deg); below it the Moon is entering the Earth's shadow.
const PHASE_MIN: f64 = 1.5;
const PHASE_MAX: f64 = 90.0;

/// Disc-equivalent reflectance at 555 nm. `phase`: signed phase angle (deg), positive while
/// waxing (the waxing half Moon is 13% brighter than the waning one in LIME, 17% in this fit).
/// Past 90 deg it follows Allen's magnitude law (Astrophysical Quantities, 4th ed.) and the
/// waxing term fades out; past 150 deg the light falls with the lit part of the drawn sphere
/// ([`lommel_seeliger_phase`]), to 0 at new Moon.
pub fn reflectance_555(phase: f64) -> f64 {
    let g = phase.abs().clamp(PHASE_MIN, PHASE_MAX);
    let r = g.to_radians();
    let waxing = 0.0495 * r.copysign(phase) * ((180.0 - phase.abs()) / 90.0).clamp(0.0, 1.0);
    let ln = -2.0936 + r * (-1.7100 + r * (0.5087 - 0.2523 * r)) + 0.3520 * (-g / 2.4).exp() + waxing;
    let allen = |a: f64| 0.026 * a + 4e-9 * a.powi(4);
    let past = allen(phase.abs().clamp(PHASE_MAX, 150.0)) - allen(PHASE_MAX);
    let thin = lommel_seeliger_phase(phase.abs().max(150.0).to_radians()) / lommel_seeliger_phase(150f64.to_radians());
    ln.exp() * 10f64.powf(-0.4 * past) * thin
}

/// Rise of the reflectance per 100 nm over its value at 555 nm: the Moon is redder than
/// sunlight, more so away from full.
pub fn reddening(phase: f64) -> f64 {
    let r = phase.abs().clamp(PHASE_MIN, PHASE_MAX).to_radians();
    0.1492 + r * (0.0860 - 0.0306 * r)
}

/// Moon irradiance per linear Rec.709 channel (W m^-2) outside the atmosphere for a signed
/// phase angle (deg), at 1 au from the Sun and `MOON_MEAN_DISTANCE_M` from the observer.
pub fn irradiance_mean_distance(phase: f64) -> [f64; 3] {
    // The reflectance is linear in wavelength, so two integrals of the solar spectrum do.
    static SUN: OnceLock<[[f64; 3]; 2]> = OnceLock::new();
    let [flat, slope] = SUN.get_or_init(|| [integrate_rec709(sun_spectral_irradiance), integrate_rec709(|l| sun_spectral_irradiance(l) * (l - 555.0) / 100.0)]);
    let (a, s) = (reflectance_555(phase) * MOON_OMEGA / std::f64::consts::PI, reddening(phase));
    std::array::from_fn(|c| a * (flat[c] + s * slope[c]))
}

/// Phase angle seen from `p` in degrees, positive while waxing.
pub fn signed_phase_deg(sky: &SkyState, p: DVec3) -> f64 {
    // Waxing: the Moon is east of the Sun, by the shorter way round.
    let east = (sky.moon.ra - sky.sun.ra).sin();
    sky.moon_phase(p).0.to_degrees().copysign(east)
}

/// Moon irradiance at `p`, outside the atmosphere, per linear Rec.709 channel (W m^-2).
pub fn moon_irradiance(sky: &SkyState, p: DVec3) -> [f64; 3] {
    let d_obs = (sky.moon.pos_ecef - p).length();
    let d_sun = (sky.sun.pos_ecef - sky.moon.pos_ecef).length();
    let k = (MOON_MEAN_DISTANCE_M / d_obs * AU_M / d_sun).powi(2);
    irradiance_mean_distance(signed_phase_deg(sky, p)).map(|e| e * k)
}
