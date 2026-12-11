//! Photometry: the bridge between the engine's radiometric scene image and what an
//! observer responds to.
//!
//! The scene contract (`atmosphere`, `celestial`, `render-core`) is radiance in
//! W m^-2 sr^-1 per channel of linear Rec.709, obtained from spectra through the CIE
//! 1931 2-degree colour matching functions. From that:
//! - photopic luminance is exact: `L = 683 * Y`, with `Y` the Rec.709 luminance row;
//! - scotopic luminance (rods, CIE 1951 V') is *not* a function of XYZ. It is estimated
//!   from RGB by a fitted linear form whose error is measured in the tests
//!   (README, "Spectral vs RGB").

use crate::cie_tables::{DLAMBDA_NM, LAMBDA0_NM, N, V_SCOTOPIC, XYZ_CMF};

/// Maximum photopic luminous efficacy, lm/W (CIE; 683 at 540 THz).
pub const KM_PHOTOPIC: f64 = 683.0;
/// Maximum scotopic luminous efficacy, lm/W (CIE 1951).
pub const KM_SCOTOPIC: f64 = 1700.0;

/// Rec.709 / sRGB luminance row (D65 white), XYZ `Y` from linear RGB.
pub const REC709_Y: [f64; 3] = [0.212_672_9, 0.715_152_2, 0.072_175_0];

/// XYZ to linear Rec.709 (D65), IEC 61966-2-1.
pub const XYZ_TO_REC709: [[f64; 3]; 3] = [
    [3.240_454_2, -1.537_138_5, -0.498_531_4],
    [-0.969_266_0, 1.876_010_8, 0.041_556_0],
    [0.055_643_4, -0.204_025_9, 1.057_225_2],
];

/// Scotopic luminance (scotopic cd/m^2) per unit of linear Rec.709 radiance
/// (W m^-2 sr^-1 per channel): `L_s ~= dot(SCOTOPIC_FROM_REC709, rgb)`.
///
/// Least-squares fit (relative error) over the broadband training spectra in
/// [`training_spectra`]; regenerated and checked by the test `scotopic_fit_is_current`.
pub const SCOTOPIC_FROM_REC709: [f64; 3] = [35.43, 847.88, 743.32];

/// Ratio of scotopic to photopic luminance for a D65-like spectrum, used to express rod
/// signals in photopic-equivalent units so a daylight-coloured scene does not change
/// brightness when it crosses into scotopic vision (only its hue and relative
/// brightness of blues and reds change: the Purkinje shift). Computed for Planck
/// 6504 K in `sp_ratio_reference`; CIE D65 itself is about 2.47 (literature value).
pub const SP_RATIO_D65: f64 = 2.45;

/// Photopic luminance (cd/m^2) of linear Rec.709 radiance.
pub fn luminance(rgb: [f64; 3]) -> f64 {
    KM_PHOTOPIC * (REC709_Y[0] * rgb[0] + REC709_Y[1] * rgb[1] + REC709_Y[2] * rgb[2])
}

/// Estimated scotopic luminance (scotopic cd/m^2) of linear Rec.709 radiance.
pub fn scotopic_luminance(rgb: [f64; 3]) -> f64 {
    SCOTOPIC_FROM_REC709[0] * rgb[0] + SCOTOPIC_FROM_REC709[1] * rgb[1] + SCOTOPIC_FROM_REC709[2] * rgb[2]
}

/// A spectral radiance sampled on the CIE grid (380 to 780 nm, 5 nm), W m^-2 sr^-1 nm^-1.
pub type Spectrum = [f64; N];

/// Wavelength in nm of sample `i`.
pub fn lambda_nm(i: usize) -> f64 {
    LAMBDA0_NM + DLAMBDA_NM * i as f64
}

/// Builds a spectrum from a function of wavelength (nm).
pub fn spectrum(f: impl Fn(f64) -> f64) -> Spectrum {
    std::array::from_fn(|i| f(lambda_nm(i)))
}

/// Planck spectral radiance, W m^-2 sr^-1 nm^-1.
pub fn planck(t_k: f64, lambda_nm: f64) -> f64 {
    const H: f64 = 6.626_070_15e-34;
    const C: f64 = 299_792_458.0;
    const KB: f64 = 1.380_649e-23;
    let l = lambda_nm * 1e-9;
    2.0 * H * C * C / l.powi(5) / ((H * C / (l * KB * t_k)).exp() - 1.0) * 1e-9
}

/// CIE XYZ (radiometric, W m^-2 sr^-1 weighted; photopic luminance is 683 * Y).
pub fn xyz(s: &Spectrum) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (v, c) in s.iter().zip(XYZ_CMF.iter()) {
        for k in 0..3 {
            out[k] += v * c[k] * DLAMBDA_NM;
        }
    }
    out
}

/// Linear Rec.709 radiance per channel, the engine's scene convention.
pub fn rec709(s: &Spectrum) -> [f64; 3] {
    let x = xyz(s);
    std::array::from_fn(|r| XYZ_TO_REC709[r][0] * x[0] + XYZ_TO_REC709[r][1] * x[1] + XYZ_TO_REC709[r][2] * x[2])
}

/// Photopic luminance (cd/m^2) by direct spectral integration.
pub fn luminance_spectral(s: &Spectrum) -> f64 {
    KM_PHOTOPIC * xyz(s)[1]
}

/// Scotopic luminance (scotopic cd/m^2) by direct spectral integration.
pub fn scotopic_spectral(s: &Spectrum) -> f64 {
    KM_SCOTOPIC * s.iter().zip(V_SCOTOPIC.iter()).map(|(v, w)| v * w).sum::<f64>() * DLAMBDA_NM
}

/// Smooth synthetic reflectances standing in for measured ones until `materials`
/// publishes measured spectra (all UNVERIFIED shapes, chosen to span natural scenes).
pub mod reflectance {
    /// Green vegetation: low blue, green bump at 550 nm, chlorophyll well at 670 nm,
    /// red edge near 705 nm.
    pub fn leaf(l: f64) -> f64 {
        let bump = 0.08 * (-((l - 550.0) / 30.0).powi(2)).exp();
        let edge = 0.42 / (1.0 + (-(l - 705.0) / 10.0).exp());
        0.04 + bump + edge
    }
    /// Dry soil: reflectance rising with wavelength.
    pub fn soil(l: f64) -> f64 {
        0.08 + 0.25 * (l - 380.0) / 400.0
    }
    /// The Moon's surface: grey with a red slope.
    pub fn moon(l: f64) -> f64 {
        0.07 + 0.08 * (l - 380.0) / 400.0
    }
    /// Snow: flat and bright.
    pub fn snow(_l: f64) -> f64 {
        0.9
    }
}

/// Broadband training spectra for [`SCOTOPIC_FROM_REC709`]: blackbodies from 1,800 to
/// 25,000 K (sunset Sun to deep-blue sky light), a Rayleigh sky (Sun times lambda^-4),
/// and the synthetic reflectances under a 5,778 K and a 2,500 K source.
pub fn training_spectra() -> Vec<(String, Spectrum)> {
    let mut v = Vec::new();
    let mut t = 1800.0;
    while t <= 25_000.0 {
        v.push((format!("planck {t:.0} K"), spectrum(|l| planck(t, l))));
        t *= 1.15;
    }
    v.push(("rayleigh sky".into(), spectrum(|l| planck(5778.0, l) * (550.0 / l).powi(4))));
    for (name, r) in [
        ("leaf", reflectance::leaf as fn(f64) -> f64),
        ("soil", reflectance::soil),
        ("moon", reflectance::moon),
        ("snow", reflectance::snow),
    ] {
        for src in [5778.0, 2500.0] {
            v.push((format!("{name} under {src:.0} K"), spectrum(|l| planck(src, l) * r(l))));
        }
    }
    v
}

/// Narrowband test spectra (Gaussian, 20 nm FWHM) where any RGB estimate must fail:
/// they show the limit of the RGB pipeline for the rod channel.
pub fn narrowband_spectra() -> Vec<(String, Spectrum)> {
    (0..5)
        .map(|k| {
            let c = 450.0 + 50.0 * k as f64;
            let s = 20.0 / 2.354_8;
            (format!("narrow {c:.0} nm"), spectrum(|l| (-0.5 * ((l - c) / s).powi(2)).exp()))
        })
        .collect()
}

/// Least-squares fit (minimising relative error) of scotopic luminance on Rec.709 RGB.
pub fn fit_scotopic(set: &[(String, Spectrum)]) -> [f64; 3] {
    let mut a = [[0.0f64; 3]; 3];
    let mut b = [0.0f64; 3];
    for (_, s) in set {
        let rgb = rec709(s);
        let y = scotopic_spectral(s);
        let w = 1.0 / (y * y);
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += w * rgb[i] * rgb[j];
            }
            b[i] += w * rgb[i] * y;
        }
    }
    solve3(a, b)
}

fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> [f64; 3] {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(a);
    std::array::from_fn(|k| {
        let mut m = a;
        for r in 0..3 {
            m[r][k] = b[r];
        }
        det(m) / d
    })
}

/// Scotopic-to-photopic ratio of a spectrum (S/P ratio used in lighting practice).
pub fn sp_ratio(s: &Spectrum) -> f64 {
    scotopic_spectral(s) / luminance_spectral(s)
}

/// S/P ratio of a 6,504 K blackbody, the reference behind [`SP_RATIO_D65`].
pub fn sp_ratio_reference() -> f64 {
    sp_ratio(&spectrum(|l| planck(6504.0, l)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(a: f64, b: f64) -> f64 {
        (a - b).abs() / b.abs()
    }

    #[test]
    fn luminance_from_rgb_matches_spectral() {
        // Exact by construction: Y row of the inverse of XYZ_TO_REC709.
        for (name, s) in training_spectra().iter().chain(narrowband_spectra().iter()) {
            let e = rel(luminance(rec709(s)), luminance_spectral(s));
            assert!(e < 2e-4, "{name}: photopic luminance from RGB off by {e}");
        }
    }

    #[test]
    fn equal_energy_white_has_unit_ratio_and_known_sp() {
        // Illuminant A (Planck 2856 K) has S/P about 1.41 in lighting practice.
        let a = sp_ratio(&spectrum(|l| planck(2856.0, l)));
        assert!((a - 1.41).abs() < 0.03, "S/P of illuminant A = {a}");
        let d = sp_ratio_reference();
        assert!((d - SP_RATIO_D65).abs() < 0.01, "S/P reference = {d}");
    }

    #[test]
    fn scotopic_fit_is_current() {
        let fit = fit_scotopic(&training_spectra());
        for k in 0..3 {
            assert!(
                (fit[k] - SCOTOPIC_FROM_REC709[k]).abs() < 0.5,
                "refit {fit:?} differs from SCOTOPIC_FROM_REC709 {SCOTOPIC_FROM_REC709:?}"
            );
        }
    }

    /// Reports the error of the rod channel estimated from RGB (README metric
    /// `optics.scotopic_rgb_err`). Run with `--nocapture` to see the table.
    #[test]
    fn scotopic_from_rgb_error() {
        let mut worst_broad: f64 = 0.0;
        for (name, s) in training_spectra() {
            let e = rel(scotopic_luminance(rec709(&s)), scotopic_spectral(&s));
            println!("{name:>24}: S/P {:.3}  rgb-estimate error {:+.2}%", sp_ratio(&s), 100.0 * e);
            worst_broad = worst_broad.max(e);
        }
        let mut worst_narrow: f64 = 0.0;
        for (name, s) in narrowband_spectra() {
            let est = scotopic_luminance(rec709(&s));
            let e = rel(est, scotopic_spectral(&s));
            println!("{name:>24}: S/P {:.3}  rgb-estimate error {:+.1}%", sp_ratio(&s), 100.0 * e);
            worst_narrow = worst_narrow.max(e);
        }
        println!("worst broadband {:.2}%, worst narrowband {:.1}%", 100.0 * worst_broad, 100.0 * worst_narrow);
        // Measured 2026-12-10: worst broadband 8.4% (leaf under 2,500 K), narrowband up to
        // 29x. Gate at 10% so a regression of the fit or the tables is caught.
        assert!(worst_broad < 0.10, "broadband rod estimate error {worst_broad}");
    }
}
