//! celestial-0004 acceptance: solar spectrum, per-channel irradiance and
//! limb-darkened disc radiance.

use stw_celestial::solar::{
    NECKEL_LABS_1994, TSI_1AU_W_M2, disc_mu, limb_darkening, sun_disc, sun_spectral_radiance,
    sun_total_irradiance_1au,
};
use stw_celestial::spectral::integrate_rec709;
use stw_celestial::{AU_M, EarthOrientation, SUN_RADIUS_M, SkyState, Tt, sun_spectral_irradiance};

/// Integrate a radiance function of mu over the disc seen from distance `r_m`
/// in direction space, the way a renderer would: a square grid of view
/// directions (tangent-plane angles) around the centre, each weighted by its
/// solid angle and the cosine to the disc normal. Independent of the closed
/// form used to build the coefficients.
fn disc_integral(r_m: f64, n: usize, radiance: impl Fn(f64) -> [f64; 3]) -> [f64; 3] {
    let radius = (SUN_RADIUS_M / r_m).asin();
    let h = 2.0 * radius / n as f64;
    let mut e = [0.0; 3];
    for i in 0..n {
        for j in 0..n {
            // Gnomonic coordinates: direction (x, y, 1) normalised.
            let x = (-radius + (i as f64 + 0.5) * h).tan();
            let y = (-radius + (j as f64 + 0.5) * h).tan();
            let q = 1.0 + x * x + y * y;
            let cos_t = 1.0 / q.sqrt();
            let theta = cos_t.acos();
            let Some(mu) = disc_mu(theta, radius) else {
                continue;
            };
            // Solid angle of a gnomonic cell: dx dy / q^(3/2); dx = sec^2 * h.
            let ax = (-radius + (i as f64 + 0.5) * h).cos().powi(-2);
            let ay = (-radius + (j as f64 + 0.5) * h).cos().powi(-2);
            let d_omega = ax * ay * h * h / q.powf(1.5);
            let l = radiance(mu);
            for c in 0..3 {
                e[c] += l[c] * cos_t * d_omega;
            }
        }
    }
    e
}

#[test]
fn total_irradiance_matches_tsi() {
    let total = sun_total_irradiance_1au();
    let err = total / TSI_1AU_W_M2 - 1.0;
    println!(
        "HSRS total {total:.3} W/m^2, vs TSI 1360.8: {:+.4}%",
        err * 100.0
    );
    assert!(err.abs() <= 1e-3, "celestial.solar_irradiance_err {err}");
}

#[test]
fn channels_equal_direct_spectral_integration() {
    let disc = sun_disc();
    let direct = integrate_rec709(sun_spectral_irradiance);
    for (e, d) in disc.irradiance_1au.iter().zip(direct) {
        assert!((e / d - 1.0).abs() < 1e-12);
    }
    // Plausibility: about 135 klx at 1 au (Darula et al. 2005: 133.8 klx).
    let lux = stw_celestial::spectral::rec709_to_photometric(disc.irradiance_1au);
    println!(
        "irradiance_1au rgb {:?} W/m^2, {lux:.0} lx",
        disc.irradiance_1au
    );
    assert!((lux / 133_800.0 - 1.0).abs() < 0.03, "{lux}");
}

#[test]
fn disc_integral_of_radiance_equals_irradiance() {
    let disc = sun_disc();
    // 1 au, perihelion and aphelion distances.
    for r_au in [1.0, 0.983_29, 1.016_71] {
        let r = r_au * AU_M;
        let e = disc_integral(r, 1200, |mu| disc.radiance(mu));
        let want = disc.irradiance_at(r);
        for c in 0..3 {
            let err = e[c] / want[c] - 1.0;
            println!(
                "r {r_au} au channel {c}: disc integral {:.4} vs {:.4} ({:+.5}%)",
                e[c],
                want[c],
                err * 100.0
            );
            assert!(err.abs() < 1e-3, "channel {c} at {r_au} au: {err}");
        }
    }
    // Spectral: radiance at single wavelengths integrates to the spectrum.
    for l in [450.5, 550.5, 650.5, 1500.5] {
        let e = disc_integral(AU_M, 800, |mu| [sun_spectral_radiance(l, mu); 3])[0];
        let err = e / sun_spectral_irradiance(l) - 1.0;
        assert!(err.abs() < 1e-3, "{l} nm: {err}");
    }
}

#[test]
fn centre_to_limb_matches_neckel_labs_at_450_550_650() {
    // (1) At the published wavelengths the profile is the table's polynomial.
    // (2) At 450, 550 and 650 nm the value is interpolated between rows. Its
    //     error is measured by leaving out the row nearest each wavelength and
    //     predicting it from its neighbours.
    let mus: Vec<f64> = (0..=90).map(|i| 0.1 + 0.01 * i as f64).collect();
    let row_profile = |a: &[f64; 6], mu: f64| {
        let s: f64 = a.iter().sum();
        a.iter().rev().fold(0.0, |acc, x| acc * mu + x) / s
    };
    for (l, a) in NECKEL_LABS_1994 {
        for &mu in &mus {
            assert!((limb_darkening(l, mu) / row_profile(&a, mu) - 1.0).abs() < 1e-9);
        }
    }
    for target in [450.0, 550.0, 650.0] {
        let i = (0..NECKEL_LABS_1994.len())
            .min_by(|&a, &b| {
                (NECKEL_LABS_1994[a].0 - target)
                    .abs()
                    .total_cmp(&(NECKEL_LABS_1994[b].0 - target).abs())
            })
            .unwrap();
        let (l0, a0) = NECKEL_LABS_1994[i - 1];
        let (l1, a1) = NECKEL_LABS_1994[i + 1];
        let (l, a) = NECKEL_LABS_1994[i];
        let f = (l - l0) / (l1 - l0);
        let mut worst: f64 = 0.0;
        for &mu in &mus {
            let pred = row_profile(&a0, mu) * (1.0 - f) + row_profile(&a1, mu) * f;
            worst = worst.max((pred / row_profile(&a, mu) - 1.0).abs());
        }
        println!(
            "{target} nm: held-out row {l} nm, max interpolation error {:.3}% (mu 0.1..1)",
            worst * 100.0
        );
        assert!(worst < 0.01, "{target}: {worst}");
    }
}

#[test]
fn january_july_irradiance_ratio() {
    let eo = |t| EarthOrientation::assume_ut1_eq_utc(t);
    // 2026 perihelion 3 Jan 17 UT, aphelion 6 Jul 18 UT.
    let jan = Tt::from_utc(2026, 1, 3, 17, 0, 0.0);
    let jul = Tt::from_utc(2026, 7, 6, 18, 0, 0.0);
    let (sj, sl) = (
        SkyState::compute(jan, eo(jan)).expect("inside ephemeris validity"),
        SkyState::compute(jul, eo(jul)).expect("inside ephemeris validity"),
    );
    let ratio = sj.sun_total_irradiance() / sl.sun_total_irradiance();
    println!(
        "Jan {:.1} W/m^2, Jul {:.1} W/m^2, ratio {ratio:.4}; rgb Jan {:?}",
        sj.sun_total_irradiance(),
        sl.sun_total_irradiance(),
        sj.sun_irradiance_toa
    );
    assert!((ratio - 1.069).abs() < 5e-4, "{ratio}");
    for c in 0..3 {
        let r = sj.sun_irradiance_toa[c] / sl.sun_irradiance_toa[c];
        assert!((r as f64 - ratio).abs() < 1e-5);
    }
}
