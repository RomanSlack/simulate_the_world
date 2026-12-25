//! The aerosol of the day (smoke, dust) folded into the clear air: ADR 0302 and 0304.

use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance, sun_irradiance_mono_at};
use stw_atmosphere::params::column_nodes;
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

/// Beam on a facing card and sky on level ground, per unit sun, from the CPU tables.
fn light(p: &AtmosphereParams, sza: f64) -> Light {
    let mut m = Model::new(p);
    m.albedo = [0.18; 3];
    let trans = build_transmittance_lut(p, 256, 64, 200);
    let (ms, ms_a) = build_multiscatter_lut(p, &trans, 32, 32, 8, 40);
    let luts = Luts { transmittance: trans, multiscatter: ms, multiscatter_albedo: ms_a };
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

#[test]
#[ignore = "prints the table of docs/research/air/air-smoke.md"]
fn print_light() {
    for sza in [30.0, 45.0, 60.0, 70.0, 80.0] {
        for aod in [0.0, 0.25, 0.55, 0.95] {
            let l = light(&if aod > 0.0 { smoky(aod) } else { clear() }, sza);
            println!("{sza} {aod} direct {:.4?} diffuse {:.4?}", l.direct, l.diffuse);
        }
    }
}
