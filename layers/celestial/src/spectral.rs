//! Spectrum to linear Rec.709: the engine's colour convention (layer specs of
//! `atmosphere` and `celestial`, "Units and colour convention").
//!
//! Spectral quantity (per nm) integrated against the CIE 1931 2 deg colour
//! matching functions, then XYZ to linear Rec.709 / sRGB primaries (D65 white,
//! IEC 61966-2-1 matrix, the same numbers as the atmosphere reference driver
//! `libradtran_ref.py`). Integration: midpoint rule on 1 nm bins from 360 to
//! 830 nm, CMFs linearly interpolated to the bin centre.
//!
//! This is the one implementation of the convention; `atmosphere` (task
//! atmosphere-0007) is meant to call it rather than keep its own copy. A
//! measured difference: the atmosphere reference integrated the Kurucz spectrum
//! with a 5 nm rectangle rule over 380 to 780 nm (see layer README log).

use crate::cie1931::{CIE1931_2DEG, CIE1931_2DEG_START_NM};

/// CIE XYZ (D65) to linear Rec.709, IEC 61966-2-1.
pub const XYZ_TO_REC709: [[f64; 3]; 3] = [
    [3.240_454_2, -1.537_138_5, -0.498_531_4],
    [-0.969_266_0, 1.876_010_8, 0.041_556_0],
    [0.055_643_4, -0.204_025_9, 1.057_225_2],
];

/// Linear Rec.709 to CIE Y (luminance weights), for converting to photometric
/// units: multiply by 683 lm/W for cd/m^2 from W m^-2 sr^-1.
/// (Middle row of the inverse of `XYZ_TO_REC709`.)
pub const REC709_LUMA: [f64; 3] = [0.212_672_9, 0.715_152_2, 0.072_175_0];

/// Luminous efficacy of radiation at 555 nm (lm/W), SI definition of the candela.
pub const KM_LM_PER_W: f64 = 683.0;

/// Wavelength range covered by the integration (nm).
pub const LAMBDA_MIN_NM: f64 = 360.0;
pub const LAMBDA_MAX_NM: f64 = 830.0;

/// CIE 1931 2 deg colour matching functions at `lambda_nm`, linearly
/// interpolated from the 1 nm table, zero outside 360 to 830 nm.
pub fn cie_1931_2deg(lambda_nm: f64) -> [f64; 3] {
    let x = lambda_nm - CIE1931_2DEG_START_NM;
    if !(0.0..=(CIE1931_2DEG.len() - 1) as f64).contains(&x) {
        return [0.0; 3];
    }
    let i = (x as usize).min(CIE1931_2DEG.len() - 2);
    let f = x - i as f64;
    let (a, b) = (CIE1931_2DEG[i], CIE1931_2DEG[i + 1]);
    [0, 1, 2].map(|k| a[k] as f64 * (1.0 - f) + b[k] as f64 * f)
}

pub fn xyz_to_rec709(xyz: [f64; 3]) -> [f64; 3] {
    XYZ_TO_REC709.map(|r| r[0] * xyz[0] + r[1] * xyz[1] + r[2] * xyz[2])
}

/// Integral of `f(lambda) * cmf(lambda) d lambda` (midpoint rule, 1 nm bins,
/// 360 to 830 nm). If `f` is in W m^-2 nm^-1 the result is in W m^-2.
pub fn integrate_xyz(f: impl Fn(f64) -> f64) -> [f64; 3] {
    let mut xyz = [0.0; 3];
    let n = (LAMBDA_MAX_NM - LAMBDA_MIN_NM) as usize;
    for i in 0..n {
        let l = LAMBDA_MIN_NM + i as f64 + 0.5;
        let v = f(l);
        let c = cie_1931_2deg(l);
        for k in 0..3 {
            xyz[k] += v * c[k];
        }
    }
    xyz
}

/// Linear Rec.709 channels of a spectral quantity (see `integrate_xyz`).
pub fn integrate_rec709(f: impl Fn(f64) -> f64) -> [f64; 3] {
    xyz_to_rec709(integrate_xyz(f))
}

/// Luminance-type photometric value (cd/m^2 from radiance, lux from
/// irradiance) of linear Rec.709 channels in W.
pub fn rec709_to_photometric(rgb: [f64; 3]) -> f64 {
    KM_LM_PER_W * (REC709_LUMA[0] * rgb[0] + REC709_LUMA[1] * rgb[1] + REC709_LUMA[2] * rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_energy_white_is_neutral_and_y_matches_table_sum() {
        // An equal-energy spectrum has chromaticity (1/3, 1/3); in Rec.709 (D65)
        // it is slightly pink but within a few percent of neutral.
        let xyz = integrate_xyz(|_| 1.0);
        let s = xyz[0] + xyz[1] + xyz[2];
        assert!((xyz[0] / s - 1.0 / 3.0).abs() < 2e-4, "{xyz:?}");
        assert!((xyz[1] / s - 1.0 / 3.0).abs() < 2e-4, "{xyz:?}");
        // CIE: sum of y-bar at 1 nm over 360..830 is 106.857.
        assert!((xyz[1] - 106.857).abs() < 0.01, "{}", xyz[1]);
        // Rec.709 luminance weights reproduce Y.
        let rgb = xyz_to_rec709(xyz);
        let y = REC709_LUMA.iter().zip(rgb).map(|(a, b)| a * b).sum::<f64>();
        assert!((y / xyz[1] - 1.0).abs() < 1e-4);
    }
}
