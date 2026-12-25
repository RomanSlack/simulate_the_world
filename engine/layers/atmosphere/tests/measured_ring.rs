//! The clear sky on the ring at the sun's own height, against a photometer in our own dry
//! country (hour-1000). CPU only, about a second.

use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_STEPS};
use stw_atmosphere::model::{Luts, Model, Rgb, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance};
use stw_atmosphere::params::SCATTERING_BAND_NONE;
use stw_atmosphere::phase_table::OPAC_CONTINENTAL_CLEAN;

/// Azimuth from the sun (deg) and sky radiance over solar irradiance (1/sr) at 675 and 440 nm.
/// AERONET V3 raw almucantars, NEON_ONAQ (40.18 N 112.45 W, 1,656 m), July 2016 to 2025, AOD at
/// 550 nm 0.043 to 0.057, sun 36 deg high, both halves of the ring within 10%: medians of 11
/// scans (675 nm) and 8 scans (440 nm); Kurucz solar spectrum at the July distance.
const MEASURED: [[f64; 3]; 24] = [
    [3.0, 0.3314, 0.3346], [3.5, 0.2589, 0.2657], [4.0, 0.2119, 0.2205], [5.0, 0.1579, 0.1678],
    [6.0, 0.1178, 0.1409], [8.0, 0.0764, 0.1117], [10.0, 0.05648, 0.0984], [12.0, 0.04746, 0.09057],
    [14.0, 0.04068, 0.08595], [16.0, 0.03597, 0.08239], [20.0, 0.03025, 0.07593], [25.0, 0.02573, 0.06918],
    [30.0, 0.02232, 0.06359], [40.0, 0.01752, 0.05473], [50.0, 0.01418, 0.04757], [60.0, 0.01202, 0.0418],
    [70.0, 0.01032, 0.03717], [80.0, 0.008965, 0.03355], [90.0, 0.007903, 0.03081], [100.0, 0.007172, 0.02877],
    [120.0, 0.006393, 0.02668], [140.0, 0.006204, 0.02656], [160.0, 0.006243, 0.02695], [180.0, 0.006322, 0.02721],
];

/// Engine over measured at every azimuth: [675 nm, 440 nm].
fn ratios(p: AtmosphereParams) -> Vec<[f64; 2]> {
    // Red and blue moved from the engine's 630 and 445 nm to the photometer's channels:
    // Rayleigh lambda^-4.08, this aerosol lambda^-1.21, ozone 0.4 (Chappuis band, estimate).
    let mut p = AtmosphereParams { ground_altitude_m: 1_656.0, bottom_radius_m: 6_371_656.0, scattering_band: SCATTERING_BAND_NONE, ..p };
    for (c, k, ozone) in [(0, 675.0f32 / 630.0, 0.4), (2, 440.0 / 445.0, 1.0)] {
        p.rayleigh_scattering[c] *= k.powf(-4.08);
        p.mie_scattering[c] *= k.powf(-1.21);
        p.mie_extinction[c] *= k.powf(-1.21);
        p.ozone_absorption[c] *= ozone;
    }
    let mut m = Model::new(&p);
    m.albedo = [0.2; 3];
    let trans = build_transmittance_lut(&p, 256, 64, 100);
    let (ms, msa) = build_multiscatter_lut(&p, &trans, 32, 32, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: trans, multiscatter: ms, multiscatter_albedo: msa };
    let el = 36f64.to_radians();
    let ring = |az: f64| [el.cos() * az.to_radians().sin(), el.cos() * az.to_radians().cos(), el.sin()];
    let sun = ring(0.0);
    MEASURED
        .iter()
        .map(|r| {
            let d = ring(r[0]);
            assert!(dot(d, sun) < 1.0);
            let l: Rgb = sky_radiance(&m, &luts, [0.0, 0.0, m.bottom + 2.0], d, sun, 64);
            [l[0] / r[1], l[2] / r[2]]
        })
        .collect()
}

/// Largest departure from the measurement over the whole ring, 2.4 to 108 deg from the sun.
fn worst(r: &[[f64; 2]], c: usize) -> f64 {
    r.iter().map(|x| x[c].ln().abs()).fold(0.0, f64::max).exp()
}

#[test]
fn clean_summer_sky_matches_measured_ring() {
    let clean = AtmosphereParams::natural_present_slc_clean_summer();
    let r = ratios(clean);
    let opac = ratios(AtmosphereParams { mie_phase_table: Some(&OPAC_CONTINENTAL_CLEAN), ..clean });
    for ((m, a), b) in MEASURED.iter().zip(&r).zip(&opac) {
        println!("az {:5.1}: engine/measured 675 nm {:.2}, 440 nm {:.2}   with OPAC {:.2}, {:.2}", m[0], a[0], a[1], b[0], b[1]);
    }
    println!("worst factor: {:.2} and {:.2}, with OPAC {:.2} and {:.2}", worst(&r, 0), worst(&r, 1), worst(&opac, 0), worst(&opac, 1));
    assert!(worst(&r, 0) < 1.15 && worst(&r, 1) < 1.15);
    // The generic aerosol fails the same limit: it lacks the narrow glow and is too bright around it.
    assert!(worst(&opac, 0) > 1.5);
}
