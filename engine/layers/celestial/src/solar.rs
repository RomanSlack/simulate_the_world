//! The Sun as a light source: spectrum, per-channel irradiance at the top of
//! the atmosphere, and limb-darkened disc radiance (task `celestial-0004`).
//!
//! - Spectrum: TSIS-1 HSRS Extension v2 (Coddington et al. 2021, 2023; LASP,
//!   CC BY 4.0), 1 nm bins from 115 to 2,730 nm, coarser to 200 um. Integral
//!   1,361.49 W m^-2 at 1 au, 0.05% above the TSI of Kopp and Lean 2011
//!   (1,360.8; the two TIM instruments' scales differ by that much). Used as
//!   measured, not rescaled.
//! - Limb darkening: Neckel and Labs 1994 (Sol. Phys. 153, 91), Table I,
//!   fifth-order polynomials in mu at 30 continuum wavelengths, 303 to 1,099 nm,
//!   transcribed verbatim and checked against the table's own F/I column.
//!   Between table wavelengths the coefficients are interpolated linearly;
//!   outside they are clamped to the end rows.
//! - Disc radiance: per wavelength the centre intensity is fixed so that the
//!   disc integral equals the spectral irradiance exactly. Because the limb
//!   darkening law is a polynomial in mu, each Rec.709 channel's radiance is
//!   also a fifth-order polynomial in mu, with coefficients integrated once.
//!
//! Geometry: for a sphere seen from any distance, a line of sight at angle
//! theta from the centre meets the surface with mu = sqrt(1 - s^2), where
//! s = sin(theta) / sin(R) (R the angular radius), and the cosine-weighted
//! solid angle element is sin^2(R) s ds dphi. So the disc integral is
//! E = pi sin^2(R) I(1) F/I, exactly inverse-square in distance.

use std::sync::OnceLock;

use crate::solar_data::HSRS_SEGMENTS;
use crate::spectral::{cie_1931_2deg, integrate_rec709, xyz_to_rec709};
use crate::{AU_M, SUN_RADIUS_M};

/// Total solar irradiance at 1 au (W m^-2), Kopp and Lean 2011, GRL 38, L01706.
/// The reference for `celestial.solar_irradiance_err`.
pub const TSI_1AU_W_M2: f64 = 1360.8;

/// Neckel and Labs 1994, Table I: wavelength (nm) and A0..A5 of
/// I(mu)/I(1) = sum A_k mu^k. Verbatim. The 365.875 nm row sums to 0.998
/// rather than 1 (and misses its own F/I by 0.001): a misprint in the source,
/// most consistent with A2 = 0.17682. Every row is divided by its sum when
/// used, which fixes that row and removes rounding (all other rows sum to 1
/// within 2e-5).
#[rustfmt::skip]
pub const NECKEL_LABS_1994: [(f64, [f64; 6]); 30] = [
    (303.327, [0.08011, 0.70695, 0.49910, -0.31080, -0.02177, 0.04642]),
    (310.843, [0.08160, 0.71609, 0.69685, -0.87703, 0.47008, -0.08760]),
    (320.468, [0.08833, 0.77285, 0.65382, -1.04647, 0.72921, -0.19775]),
    (329.897, [0.09188, 0.92459, 0.19604, -0.39546, 0.23599, -0.05303]),
    (349.947, [0.11012, 1.02168, -0.10924, -0.00055, -0.08688, 0.06487]),
    (365.875, [0.12828, 1.04969, 0.17482, -1.13371, 1.23882, -0.45990]),
    (374.086, [0.12579, 0.85402, 0.54601, -1.15048, 0.88928, -0.26462]),
    (390.915, [0.12995, 0.91836, -0.07566, 0.19149, -0.28712, 0.12298]),
    (401.970, [0.12323, 1.08648, -0.43974, 0.45912, -0.32759, 0.09850]),
    (416.319, [0.12814, 1.19947, -0.84407, 1.07201, -0.79537, 0.23982]),
    (427.930, [0.14249, 1.28796, -1.19564, 1.68603, -1.36658, 0.44572]),
    (443.885, [0.16220, 1.24893, -0.92165, 0.89978, -0.50148, 0.11220]),
    (445.125, [0.15248, 1.38517, -1.49615, 1.99886, -1.48155, 0.44119]),
    (457.345, [0.16604, 1.38544, -1.52275, 2.00232, -1.45969, 0.42864]),
    (477.427, [0.19571, 1.30551, -1.25845, 1.50626, -1.05472, 0.30570]),
    (492.905, [0.20924, 1.30798, -1.20411, 1.21505, -0.67196, 0.14381]),
    (519.930, [0.23695, 1.29927, -1.28034, 1.37760, -0.85054, 0.21706]),
    (541.760, [0.26073, 1.27428, -1.30352, 1.47085, -0.96618, 0.26384]),
    (559.950, [0.26892, 1.34319, -1.58427, 1.91271, -1.31350, 0.37295]),
    (579.880, [0.28392, 1.36896, -1.75998, 2.22154, -1.56074, 0.44630]),
    (610.975, [0.30854, 1.36620, -1.83572, 2.33221, -1.63082, 0.45959]),
    (640.970, [0.33644, 1.30590, -1.79238, 2.45040, -1.89979, 0.59943]),
    (669.400, [0.34685, 1.37539, -2.04425, 2.70493, -1.94290, 0.55999]),
    (700.875, [0.37885, 1.25553, -1.70908, 2.19647, -1.59554, 0.47378]),
    (748.710, [0.40627, 1.22842, -1.67877, 2.05535, -1.39972, 0.38845]),
    (811.760, [0.42977, 1.25182, -1.85164, 2.31949, -1.59101, 0.44155]),
    (869.600, [0.45396, 1.25101, -2.02958, 2.75410, -2.02287, 0.59338]),
    (948.850, [0.47855, 1.19813, -1.86296, 2.36939, -1.64367, 0.46056]),
    (1046.600, [0.49870, 1.21429, -2.06976, 2.80703, -2.05247, 0.60221]),
    (1098.950, [0.51149, 1.19354, -2.00174, 2.66936, -1.94981, 0.57715]),
];

/// Solar spectral irradiance at 1 au (W m^-2 nm^-1): the TSIS-1 HSRS bin mean
/// containing `lambda_nm`; zero outside 115 nm to 200 um.
pub fn sun_spectral_irradiance(lambda_nm: f64) -> f64 {
    for (start, step, vals) in HSRS_SEGMENTS {
        let i = ((lambda_nm - start) / step).floor();
        if i >= 0.0 && (i as usize) < vals.len() {
            return vals[i as usize] as f64;
        }
    }
    0.0
}

/// Integral of `sun_spectral_irradiance` over all wavelengths at 1 au (W m^-2):
/// 1,361.49.
pub fn sun_total_irradiance_1au() -> f64 {
    HSRS_SEGMENTS
        .iter()
        .map(|(_, step, v)| step * v.iter().map(|&x| x as f64).sum::<f64>())
        .sum()
}

/// Limb darkening polynomial coefficients A0..A5 at `lambda_nm` (normalised
/// so that I(1) = 1), interpolated in Neckel and Labs 1994.
pub fn limb_darkening_coeffs(lambda_nm: f64) -> [f64; 6] {
    let norm = |a: &[f64; 6]| {
        let s: f64 = a.iter().sum();
        a.map(|x| x / s)
    };
    let t = &NECKEL_LABS_1994;
    if lambda_nm <= t[0].0 {
        return norm(&t[0].1);
    }
    if lambda_nm >= t[t.len() - 1].0 {
        return norm(&t[t.len() - 1].1);
    }
    let j = t.iter().position(|r| r.0 > lambda_nm).unwrap();
    let (l0, a0) = (t[j - 1].0, norm(&t[j - 1].1));
    let (l1, a1) = (t[j].0, norm(&t[j].1));
    let f = (lambda_nm - l0) / (l1 - l0);
    [0, 1, 2, 3, 4, 5].map(|k| a0[k] * (1.0 - f) + a1[k] * f)
}

/// I(mu) / I(1) at `lambda_nm`.
pub fn limb_darkening(lambda_nm: f64, mu: f64) -> f64 {
    poly(&limb_darkening_coeffs(lambda_nm), mu)
}

/// Disc mean over centre, F/I = 2 * integral of I(mu)/I(1) mu dmu.
pub fn flux_over_centre(coeffs: &[f64; 6]) -> f64 {
    coeffs
        .iter()
        .enumerate()
        .map(|(k, a)| 2.0 * a / (k as f64 + 2.0))
        .sum()
}

fn poly(c: &[f64; 6], mu: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, a| acc * mu + a)
}

/// sin^2 of the Sun's angular radius at 1 au.
fn sin2_radius_1au() -> f64 {
    (SUN_RADIUS_M / AU_M).powi(2)
}

/// Spectral radiance of the disc (W m^-2 sr^-1 nm^-1) at `lambda_nm` and
/// heliocentric angle cosine `mu`. Independent of distance. Reference path.
pub fn sun_spectral_radiance(lambda_nm: f64, mu: f64) -> f64 {
    let c = limb_darkening_coeffs(lambda_nm);
    let centre = sun_spectral_irradiance(lambda_nm)
        / (std::f64::consts::PI * sin2_radius_1au() * flux_over_centre(&c));
    centre * poly(&c, mu)
}

/// The Sun's disc in Rec.709 channels, integrated once from the spectrum and
/// the limb darkening table.
#[derive(Clone, Debug)]
pub struct SunDisc {
    /// Irradiance at 1 au per linear Rec.709 channel (W m^-2).
    pub irradiance_1au: [f64; 3],
    /// Radiance per channel as a polynomial in mu: L_c(mu) = sum_k
    /// radiance_coeffs[c][k] mu^k (W m^-2 sr^-1). radiance_coeffs[c][..].sum()
    /// is the centre radiance.
    pub radiance_coeffs: [[f64; 6]; 3],
}

impl SunDisc {
    fn integrate() -> Self {
        let irradiance_1au = integrate_rec709(sun_spectral_irradiance);
        // XYZ of each polynomial term, then to Rec.709 (linear, so exact).
        let mut xyz = [[0.0f64; 3]; 6];
        let k_disc = std::f64::consts::PI * sin2_radius_1au();
        let n = (crate::spectral::LAMBDA_MAX_NM - crate::spectral::LAMBDA_MIN_NM) as usize;
        for i in 0..n {
            let l = crate::spectral::LAMBDA_MIN_NM + i as f64 + 0.5;
            let c = limb_darkening_coeffs(l);
            let centre = sun_spectral_irradiance(l) / (k_disc * flux_over_centre(&c));
            let cmf = cie_1931_2deg(l);
            for (k, a) in c.iter().enumerate() {
                for j in 0..3 {
                    xyz[k][j] += centre * a * cmf[j];
                }
            }
        }
        let mut radiance_coeffs = [[0.0; 6]; 3];
        for (k, x) in xyz.iter().enumerate() {
            let rgb = xyz_to_rec709(*x);
            for c in 0..3 {
                radiance_coeffs[c][k] = rgb[c];
            }
        }
        SunDisc {
            irradiance_1au,
            radiance_coeffs,
        }
    }

    /// Radiance per channel (W m^-2 sr^-1) at heliocentric angle cosine `mu`.
    pub fn radiance(&self, mu: f64) -> [f64; 3] {
        self.radiance_coeffs.map(|c| poly(&c, mu.clamp(0.0, 1.0)))
    }

    /// Irradiance per channel at distance `r_m` from the Sun's centre (W m^-2).
    pub fn irradiance_at(&self, r_m: f64) -> [f64; 3] {
        let s = (AU_M / r_m).powi(2);
        self.irradiance_1au.map(|e| e * s)
    }
}

/// The Sun's disc model (computed on first use, about 0.2 ms).
pub fn sun_disc() -> &'static SunDisc {
    static DISC: OnceLock<SunDisc> = OnceLock::new();
    DISC.get_or_init(SunDisc::integrate)
}

/// Limb-darkened disc radiance per linear Rec.709 channel (W m^-2 sr^-1) at
/// heliocentric angle cosine `mu` (1 at the centre, 0 at the limb). Radiance
/// does not depend on distance; its disc integral is `sun_irradiance_toa`.
pub fn sun_disc_radiance(mu: f32) -> [f32; 3] {
    sun_disc().radiance(mu as f64).map(|v| v as f32)
}

/// Heliocentric angle cosine for a line of sight `theta` radians from the disc
/// centre when the disc's angular radius is `radius`; None off the disc.
pub fn disc_mu(theta: f64, radius: f64) -> Option<f64> {
    let s = theta.sin() / radius.sin();
    (theta <= radius).then(|| (1.0 - s * s).max(0.0).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neckel_labs_rows_match_their_published_f_over_i() {
        // Transcription check: F/I column of Table I (independent of A_k).
        let published = [
            0.6826, 0.6883, 0.6985, 0.7116, 0.7260, 0.7445, 0.7288, 0.7204, 0.7303, 0.7380, 0.7495,
            0.7588, 0.7596, 0.7651, 0.7751, 0.7823, 0.7925, 0.8002, 0.8061, 0.8125, 0.8221, 0.8290,
            0.8360, 0.8434, 0.8524, 0.8621, 0.8701, 0.8773, 0.8841, 0.8890,
        ];
        for ((l, a), fi) in NECKEL_LABS_1994.iter().zip(published) {
            let tol = if *l == 365.875 { 1.5e-3 } else { 1e-4 };
            assert!(
                (flux_over_centre(a) - fi).abs() < tol,
                "{l}: {}",
                flux_over_centre(a)
            );
        }
    }
}
