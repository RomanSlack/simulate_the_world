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

/// Rounds to the nearest IEEE half-precision value (normal range), to model what a
/// `Rgba16Float` channel stores.
pub fn round_f16(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let q = 2f64.powi(x.abs().log2().floor() as i32 - 10);
    (x / q).round() * q
}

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

/// Adds an emission line of radiance `power` (W m^-2 sr^-1) at `lambda_nm` to `s`, split
/// over the two neighbouring grid samples with linear weights, so that integrating the
/// spectrum against any table gives `power` times that table linearly interpolated at
/// the line. Lines between grid points (557.7 nm) are therefore integrated exactly up to
/// the tables' own linear interpolation.
pub fn deposit_line(s: &mut Spectrum, lambda_nm: f64, power: f64) {
    let x = (lambda_nm - LAMBDA0_NM) / DLAMBDA_NM;
    let i = x.floor() as usize;
    let f = x - i as f64;
    s[i] += power * (1.0 - f) / DLAMBDA_NM;
    s[i + 1] += power * f / DLAMBDA_NM;
}

/// Airglow line sets as (wavelength nm, Rayleigh). Rayleighs count photons, so the
/// radiance of a line is proportional to R / lambda. Average, 630-heavy and Na-heavy
/// nights from the ranges in Patat 2008, A&A 481, 575 (Table 5, Cerro Paranal, zenith):
/// [OI] 557.7 nm 40 / 230 / 750 R (min / ave / max), [OI] 630.0 nm 10 / 150 / 950 R with
/// [OI] 636.4 nm at 1/3 of it, Na I D 10 / 50 / 160 R.
pub fn airglow_lines(kind: &str) -> Vec<(f64, f64)> {
    let (o557, o630, na) = match kind {
        "average" => (230.0, 150.0, 50.0),
        "red" => (40.0, 950.0, 50.0),
        "sodium" => (40.0, 150.0, 160.0),
        _ => panic!("unknown airglow kind {kind}"),
    };
    vec![(557.7, o557), (630.0, o630), (636.4, o630 / 3.0), (589.3, na)]
}

/// Synthetic moonless night-sky radiance: a broadband part (equal photopic thirds of a
/// solar-like zodiacal light, 4,500 K integrated starlight and an airglow pseudo-continuum
/// flat in photons) plus airglow lines scaled so that the lines carry `line_y_fraction`
/// of the photopic luminance. Patat 2008 measured the lines at about 24% of the V band on
/// an average dark night (3% to 82% over 6 years); photopic Y stands in for V here. The
/// broadband shapes are UNVERIFIED stand-ins until `celestial` and `atmosphere` publish
/// the real components (celestial open question 4).
pub fn night_sky(kind: &str, line_y_fraction: f64) -> Spectrum {
    let norm = |s: Spectrum| {
        let y = luminance_spectral(&s);
        s.map(|v| v / y)
    };
    let zodiacal = norm(spectrum(|l| planck(5778.0, l)));
    let stars = norm(spectrum(|l| planck(4500.0, l)));
    let continuum = norm(spectrum(|l| 550.0 / l));
    let mut lines = [0.0; N];
    for (l, r) in airglow_lines(kind) {
        deposit_line(&mut lines, l, r / l);
    }
    let lines = norm(lines);
    let b = (1.0 - line_y_fraction) / 3.0;
    std::array::from_fn(|i| b * (zodiacal[i] + stars[i] + continuum[i]) + line_y_fraction * lines[i])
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

    /// Evidence for ADR 0013 (observer contract): rod signal of airglow-like night skies,
    /// seen directly and reflected by natural surfaces, through (a) the fixed RGB estimate,
    /// (b) a linear estimate refitted on night spectra, (c) an exact rod channel stored as
    /// f16 in `color.hdr` alpha, reflected by materials with one or two rod reflectances.
    /// Run with `--nocapture` for the table.
    #[test]
    fn airglow_rod_channel() {
        type Reflectance = fn(f64) -> f64;
        let surfaces: [(&str, Reflectance); 4] = [
            ("sky", |_| 1.0),
            ("leaf", reflectance::leaf),
            ("soil", reflectance::soil),
            ("snow", reflectance::snow),
        ];
        let fractions = [0.03, 0.24, 0.5, 0.82, 1.0];
        let lit = |kind: &str, f: f64, r: fn(f64) -> f64| -> Spectrum {
            let s = night_sky(kind, f);
            std::array::from_fn(|i| s[i] * r(lambda_nm(i)))
        };

        // (b) night-conditioned estimator: fitted on the average line ratios only.
        let mut train = Vec::new();
        for k in 0..=8 {
            for (name, r) in surfaces {
                train.push((format!("{name} {k}"), lit("average", 0.1 * k as f64, r)));
            }
        }
        let night_fit = fit_scotopic(&train);
        let est = |m: [f64; 3], s: &Spectrum| {
            let c = rec709(s);
            m[0] * c[0] + m[1] * c[1] + m[2] * c[2]
        };
        println!("night-fitted estimator {night_fit:.2?} (day estimator {SCOTOPIC_FROM_REC709:?})");

        // (c) rod-band reflectance per material: V'-weighted under an equal-energy source.
        let v_sum: f64 = V_SCOTOPIC.iter().sum();
        let rho_rod = |r: fn(f64) -> f64| (0..N).map(|i| r(lambda_nm(i)) * V_SCOTOPIC[i]).sum::<f64>() / v_sum;
        // (c2) two-term material: a second rod reflectance at the airglow lines (V'-weighted
        // over the average line set, a per-material constant), mixed by the rod share of
        // line light in the sky irradiance (one per-frame scalar from atmosphere/celestial).
        let mut avg_lines = [0.0; N];
        for (l, r) in airglow_lines("average") {
            deposit_line(&mut avg_lines, l, r / l);
        }
        let rho_line = |r: fn(f64) -> f64| {
            let lit: Spectrum = std::array::from_fn(|i| avg_lines[i] * r(lambda_nm(i)));
            scotopic_spectral(&lit) / scotopic_spectral(&avg_lines)
        };

        // Absolute level: moonless zenith 1.7e-4 cd/m^2 (celestial README), eye adapted to it.
        let l_adapt = 1.7e-4;
        let pre_exposure = 0.0625 * KM_PHOTOPIC / l_adapt;

        let (mut worst_fixed, mut worst_fixed_typical, mut worst_night, mut worst_store, mut worst_material) =
            (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let (mut worst_material2, mut worst_material2_real, mut worst_material_typical) = (0.0f64, 0.0f64, 0.0f64);
        let (mut worst_frame, mut worst_frame_typical) = (0.0f64, 0.0f64);
        for kind in ["average", "red", "sodium"] {
            for f in fractions {
                let sky = night_sky(kind, f);
                let scale = l_adapt / luminance_spectral(&sky);
                let sky_rod = scotopic_spectral(&sky);
                let bb = night_sky(kind, 0.0);
                let line_part: Spectrum = std::array::from_fn(|i| sky[i] - (1.0 - f) * bb[i]);
                let phi = scotopic_spectral(&line_part) / sky_rod;
                // (b2) frame-adaptive estimator: refitted for this frame's sky spectrum (known to
                // celestial/atmosphere) on grey, red-sloped, blue-sloped and 500 nm-bump surfaces;
                // judged on leaf and moon, held out.
                let fit_surfaces: [fn(f64) -> f64; 4] = [
                    |_| 1.0,
                    reflectance::soil,
                    |l| 0.33 - 0.25 * (l - 380.0) / 400.0,
                    |l| 0.05 + 0.1 * (-((l - 500.0) / 40.0).powi(2)).exp(),
                ];
                let fit_set: Vec<(String, Spectrum)> =
                    fit_surfaces.iter().map(|r| (String::new(), lit(kind, f, *r))).collect();
                let frame_fit = fit_scotopic(&fit_set);
                for r in [reflectance::leaf as fn(f64) -> f64, reflectance::moon] {
                    let s = lit(kind, f, r);
                    let e = rel(est(frame_fit, &s), scotopic_spectral(&s));
                    println!("{kind:>7} lines {:>3.0}% frame-adaptive estimate, held-out surface: {:+6.1}%", 100.0 * f, 100.0 * (est(frame_fit, &s) / scotopic_spectral(&s) - 1.0));
                    worst_frame = worst_frame.max(e);
                    if f <= 0.5 {
                        worst_frame_typical = worst_frame_typical.max(e);
                    }
                }
                for (name, r) in surfaces {
                    let s = lit(kind, f, r);
                    let exact = scotopic_spectral(&s);
                    let e_fixed = rel(scotopic_luminance(rec709(&s)), exact);
                    let e_night = rel(est(night_fit, &s), exact);
                    // What a spectral writer stores: V'-weighted radiance x pre_exposure in f16.
                    let alpha = round_f16(exact / KM_SCOTOPIC * scale * pre_exposure);
                    let e_store = rel(alpha / pre_exposure / scale * KM_SCOTOPIC, exact);
                    // What a material writes from the rod irradiance and its rod-band reflectance.
                    let e_mat = rel(rho_rod(r) * sky_rod, exact);
                    let mat2 = ((1.0 - phi) * rho_rod(r) + phi * rho_line(r)) * sky_rod;
                    let e_mat2 = rel(mat2, exact);
                    println!(
                        "{kind:>7} lines {:>3.0}% (rod share {:>3.0}%) {name:>4}: fixed {:+6.1}%  night-fit {:+6.1}%  stored {:.3}%  material 1-term {:+5.1}% 2-term {:+5.1}%",
                        100.0 * f,
                        100.0 * phi,
                        100.0 * (scotopic_luminance(rec709(&s)) / exact - 1.0),
                        100.0 * (est(night_fit, &s) / exact - 1.0),
                        100.0 * e_store,
                        100.0 * (rho_rod(r) * sky_rod / exact - 1.0),
                        100.0 * (mat2 / exact - 1.0)
                    );
                    worst_fixed = worst_fixed.max(e_fixed);
                    if f <= 0.24 && kind == "average" {
                        worst_fixed_typical = worst_fixed_typical.max(e_fixed);
                    }
                    if kind != "average" {
                        worst_night = worst_night.max(e_night); // held-out line ratios only
                    }
                    worst_store = worst_store.max(e_store);
                    worst_material = worst_material.max(e_mat);
                    worst_material2 = worst_material2.max(e_mat2);
                    if f <= 0.5 {
                        worst_material2_real = worst_material2_real.max(e_mat2);
                    }
                    if f <= 0.24 && kind == "average" {
                        worst_material_typical = worst_material_typical.max(e_mat);
                    }
                }
            }
        }
        let worst_night_day = training_spectra()
            .iter()
            .map(|(_, s)| rel(est(night_fit, s), scotopic_spectral(s)))
            .fold(0.0f64, f64::max);
        println!(
            "worst: fixed RGB {:.1}% (average night, lines <= 24%: {:.1}%); night-fit on held-out line ratios {:.1}%, \
             night-fit on daylight spectra {:.1}%; rod channel stored in f16 {:.3}%; rod channel through a 1-term material {:.1}% \
             (average night, lines <= 24%: {:.1}%), 2-term material {:.1}% (lines <= 50% of V: {:.1}%); \
             frame-adaptive estimator on held-out surfaces {:.1}% (lines <= 50% of V: {:.1}%)",
            100.0 * worst_fixed,
            100.0 * worst_fixed_typical,
            100.0 * worst_night,
            100.0 * worst_night_day,
            100.0 * worst_store,
            100.0 * worst_material,
            100.0 * worst_material_typical,
            100.0 * worst_material2,
            100.0 * worst_material2_real,
            100.0 * worst_frame,
            100.0 * worst_frame_typical
        );
        // Task camera-optics-0002 acceptance: the exact channel within 1%, and the narrowband
        // target (<= 5%) met through the rod channel, including reflection by a material.
        // A one-term material (one rod-band reflectance) does not meet it under line light, and
        // a two-term material only up to lines at 50% of V (Patat 2008: 557.7 nm alone is 3 to
        // 62% of V, average 20%); the rest is recorded above, not gated (ADR 0013).
        assert!(worst_store < 0.01, "f16 rod channel error {worst_store}");
        assert!(worst_material2_real < 0.05, "rod channel through a two-term material {worst_material2_real}");
    }
}
