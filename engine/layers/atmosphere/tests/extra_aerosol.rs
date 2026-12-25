//! The aerosol of the day (smoke, dust) folded into the clear air: ADR 0302 and 0304.

use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_STEPS};
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance, sun_irradiance_mono_at};
use stw_atmosphere::params::{SCATTERING_BAND_NONE, column_nodes};
use stw_atmosphere::{AtmosphereGpu, AtmosphereParams, ExtraAerosol, smoke};

fn clear() -> AtmosphereParams {
    AtmosphereParams::natural_present_slc_clean_summer()
}

fn smoky(aod: f32) -> AtmosphereParams {
    AtmosphereParams { extra: Some(smoke::smoke(aod)), ..clear() }
}

fn column(p: &AtmosphereParams, c: usize) -> f64 {
    let a = p.aerosol();
    column_nodes(&a.nodes)[127][1] as f64 * 1e3 * a.extinction[c] as f64
}

#[test]
fn nothing_added_is_the_clear_air_bit_for_bit() {
    let (a, b) = (clear(), smoky(0.0));
    assert_eq!(a.hash(), b.hash());
    assert_eq!(bytemuck::bytes_of(&AtmosphereGpu::new(&a, 40, 20)), bytemuck::bytes_of(&AtmosphereGpu::new(&b, 40, 20)));
    assert_eq!(a.mie_phase_values(), b.mie_phase_values());
    assert_ne!(a.hash(), smoky(0.002).hash());
    // The first step of a fading state moves nothing by more than its own share.
    let (x, y) = (a.aerosol(), smoky(0.002).aerosol());
    for c in 0..3 {
        assert!((y.band[c] - x.band[c]).abs() < 2e-3);
        assert!((column(&smoky(0.002), c) - column(&a, c)).abs() < 0.004);
    }
}

#[test]
fn columns_albedo_and_phase_are_exact_for_any_layer() {
    let base = clear();
    for (b, t) in [(0.0, 2800.0), (0.0, 400.0), (0.0, 3499.0), (2300.0, 4100.0), (3000.0, 5000.0)] {
        let e = ExtraAerosol { base_m: b, top_m: t, ..smoke::smoke(0.6) };
        let p = AtmosphereParams { extra: Some(e), ..base };
        let air = p.aerosol();
        let phase = air.phase.unwrap();
        for c in 0..3 {
            let (t0, t1) = (column(&base, c), e.tau()[c]);
            assert!((column(&p, c) / (t0 + t1) - 1.0).abs() < 1e-5, "{b} {t}");
            let s0 = t0 * (base.mie_scattering[c] / base.mie_extinction[c]) as f64;
            let s1 = t1 * e.ssa[c] as f64;
            let ssa = (air.scattering[c] / air.extinction[c]) as f64;
            assert!((ssa - (s0 + s1) / (t0 + t1)).abs() < 1e-5);
            // Integrates to 1 over the sphere.
            let n = 20_000;
            let sum: f64 = (0..n).map(|i| {
                let th = std::f64::consts::PI * (i as f64 + 0.5) / n as f64;
                2.0 * std::f64::consts::PI * phase.eval(th.cos())[c] * th.sin() * std::f64::consts::PI / n as f64
            }).sum();
            assert!((sum - 1.0).abs() < 0.01, "{sum}");
        }
    }
}

struct Light {
    direct: [f64; 3],
    diffuse: [f64; 3],
}

fn tables(p: &AtmosphereParams) -> (Model, Luts) {
    let mut m = Model::new(p);
    m.albedo = [0.18; 3];
    let trans = build_transmittance_lut(p, 256, 64, 200);
    let (ms, ms_a) = build_multiscatter_lut(p, &trans, 32, 32, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    (m, Luts { transmittance: trans, multiscatter: ms, multiscatter_albedo: ms_a })
}

/// Beam on a facing card and sky on level ground, per unit sun, from the CPU tables.
fn light(p: &AtmosphereParams, sza: f64) -> Light {
    let (m, luts) = tables(p);
    let (s, c) = sza.to_radians().sin_cos();
    let sun = [s, 0.0, c];
    let pos = [0.0, 0.0, m.bottom + 1.0];
    let (nz, na) = (40, 48);
    let mut diffuse = [0.0; 3];
    for i in 0..nz {
        let mu = (i as f64 + 0.5) / nz as f64;
        for j in 0..na {
            let az = std::f64::consts::TAU * (j as f64 + 0.5) / na as f64;
            let r = (1.0 - mu * mu).sqrt();
            let v = [r * az.cos(), r * az.sin(), mu];
            debug_assert!((dot(v, v) - 1.0).abs() < 1e-9);
            let l = sky_radiance(&m, &luts, pos, v, sun, 40);
            for k in 0..3 {
                diffuse[k] += l[k] * mu * std::f64::consts::TAU / (nz * na) as f64;
            }
        }
    }
    Light { direct: sun_irradiance_mono_at(pos, sun, [1.0; 3], p).map(f64::from), diffuse }
}

/// (sun zenith angle deg, smoke optical depth at 550 nm, beam, sky light on level ground) at
/// 630/550/445 nm per unit sun: libRadtran 2.0.6, DISORT with 8 streams, afglms above 1,288 m,
/// ground albedo 0.18, clear air of optical depth 0.05 and the smoke of `smoke_table`.
type Reference = (f64, f32, [f64; 3], [f64; 3]);
const LIBRADTRAN: [Reference; 16] = [
    (30.0, 0.0, [0.8618, 0.8283, 0.7320], [0.0605, 0.0855, 0.1509]),
    (30.0, 0.25, [0.6844, 0.6206, 0.4856], [0.1833, 0.2283, 0.3146]),
    (30.0, 0.55, [0.5191, 0.4389, 0.2968], [0.2867, 0.3383, 0.4172]),
    (30.0, 0.95, [0.3590, 0.2765, 0.1539], [0.3712, 0.4154, 0.4624]),
    (45.0, 0.0, [0.8336, 0.7941, 0.6825], [0.0568, 0.0800, 0.1401]),
    (45.0, 0.25, [0.6286, 0.5576, 0.4129], [0.1661, 0.2053, 0.2775]),
    (45.0, 0.55, [0.4481, 0.3648, 0.2259], [0.2511, 0.2920, 0.3494]),
    (45.0, 0.95, [0.2853, 0.2072, 0.1011], [0.3124, 0.3423, 0.3666]),
    (60.0, 0.0, [0.7733, 0.7219, 0.5828], [0.0505, 0.0708, 0.1218]),
    (60.0, 0.25, [0.5188, 0.4379, 0.2863], [0.1367, 0.1661, 0.2160]),
    (60.0, 0.55, [0.3214, 0.2403, 0.1220], [0.1929, 0.2177, 0.2465]),
    (60.0, 0.95, [0.1697, 0.1080, 0.0391], [0.2224, 0.2343, 0.2362]),
    (70.0, 0.0, [0.6869, 0.6213, 0.4544], [0.0436, 0.0607, 0.1020]),
    (70.0, 0.25, [0.3833, 0.2991, 0.1608], [0.1061, 0.1256, 0.1556]),
    (70.0, 0.55, [0.1903, 0.1244, 0.0462], [0.1367, 0.1486, 0.1590]),
    (70.0, 0.95, [0.0748, 0.0386, 0.0088], [0.1439, 0.1455, 0.1408]),
];

#[test]
fn smoke_light_matches_libradtran() {
    let mut worst = 0.0f64;
    for (sza, aod, beam, sky) in LIBRADTRAN {
        // The reference is monochromatic, so without the band factors.
        let p = AtmosphereParams { scattering_band: SCATTERING_BAND_NONE, ..smoky(aod) };
        let l = light(&p, sza);
        let e: [f64; 3] = std::array::from_fn(|c| l.diffuse[c] / sky[c] - 1.0);
        let d: [f64; 3] = std::array::from_fn(|c| l.direct[c] / beam[c] - 1.0);
        assert!(e.iter().all(|e| e.abs() < 0.08), "{sza} {aod} {e:?}");
        println!("{sza} {aod} beam {d:+.3?} sky {e:+.3?} sky light {:.4?}", l.diffuse);
        assert!(d.iter().all(|d| d.abs() < 0.02));
        worst = e.iter().fold(worst, |w, e| w.max(e.abs()));
    }
    println!("worst sky {worst:.3}");
}

#[test]
#[ignore = "prints sky radiance for a comparison with libRadtran"]
fn print_sky() {
    for (sza, aod) in [(25.0f64, 0.95f32), (73.0, 0.95), (45.0, 0.25)] {
        let p = AtmosphereParams { scattering_band: SCATTERING_BAND_NONE, ..smoky(aod) };
        let (m, luts) = tables(&p);
        let (s, c) = sza.to_radians().sin_cos();
        for zenith in [45.0f64, 75.0, 82.0] {
            for azimuth in [0.0f64, 40.0, 65.0, 100.0, 140.0, 165.0] {
                let ((sv, cv), (sa, ca)) = (zenith.to_radians().sin_cos(), azimuth.to_radians().sin_cos());
                let l = sky_radiance(&m, &luts, [0.0, 0.0, m.bottom + 1.0], [sv * ca, sv * sa, cv], [s, 0.0, c], 64);
                println!("{sza} {aod} {zenith} {azimuth} {:.5} {:.5} {:.5}", l[0], l[1], l[2]);
            }
        }
        let a = p.aerosol();
        if aod > 0.9 && sza < 30.0 {
            for (i, v) in a.phase.unwrap().values.iter().enumerate() {
                println!("PHASE {i} {:.6e} {:.6e} {:.6e}", v[0], v[1], v[2]);
            }
        }
        println!("AIR {sza} {aod} {:?} {:?}", [0, 1, 2].map(|c| column(&p, c)), [0, 1, 2].map(|c| a.scattering[c] / a.extinction[c]));
    }
}
