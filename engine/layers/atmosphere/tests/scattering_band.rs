//! Holds ADR 0022: the band factors on scattering are the arithmetic it states,
//! b_c = [integral w_c E0 beta / integral w_c E0] / beta(l_c), on celestial's observer and sun.

use stw_atmosphere::params::{AtmosphereParams, SCATTERING_BAND_KURUCZ_REC709, SCATTERING_BAND_NONE, WAVELENGTHS_NM};
use stw_celestial::{solar::sun_spectral_irradiance, spectral::integrate_rec709};

/// Rayleigh shape of Bodhaine et al. (1999).
fn rayleigh(nm: f64) -> f64 {
    let l = nm / 1000.0;
    l.powf(-(3.916 + 0.074 * l + 0.050 / l))
}

fn band(beta: impl Fn(f64) -> f64) -> [f64; 3] {
    let num = integrate_rec709(|l| sun_spectral_irradiance(l) * beta(l));
    let den = integrate_rec709(sun_spectral_irradiance);
    std::array::from_fn(|c| num[c] / den[c] / beta(WAVELENGTHS_NM[c]))
}

#[test]
fn factors_are_the_band_average_over_the_channel_value() {
    // the ADR used the Kurucz sun at 5 nm, celestial holds TSIS-1 at 1 nm: 0.4% apart at most
    let mie = AtmosphereParams::natural_present_slc().mie_scattering.map(f64::from);
    let angstrom = (mie[2] / mie[0]).ln() / (WAVELENGTHS_NM[0] / WAVELENGTHS_NM[2]).ln();
    for (want, have) in [band(rayleigh), band(|l| l.powf(-angstrom))].iter().zip(SCATTERING_BAND_KURUCZ_REC709) {
        for c in 0..3 {
            assert!((have[c] as f64 / want[c] - 1.0).abs() < 0.004, "integral {want:?}, constant {have:?}");
        }
    }
    // scattering that does not depend on wavelength needs no factor
    assert!(band(|_| 1.0).iter().all(|b| (b - 1.0).abs() < 1e-12));
}

#[test]
fn presets_carry_the_factors_the_adr_gives_them() {
    assert_eq!(AtmosphereParams::natural_present_slc_clean_summer().scattering_band, SCATTERING_BAND_KURUCZ_REC709);
    assert_eq!(AtmosphereParams::natural_present_slc().scattering_band, SCATTERING_BAND_NONE);
    assert_eq!(AtmosphereParams::hillaire2020().scattering_band, SCATTERING_BAND_NONE);
}
