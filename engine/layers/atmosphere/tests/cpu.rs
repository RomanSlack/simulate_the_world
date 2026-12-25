//! CPU checks of the reference integrator and the LUT parameterisation (no GPU).

use stw_atmosphere::model::{Model, build_transmittance_lut, diffuse_air};
use stw_atmosphere::{AtmosphereParams, transmittance};

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(1e-300)
}

#[test]
fn integrator_matches_analytic_vertical_column() {
    // Rayleigh only, exponential profile: vertical optical depth from the ground to the
    // top is beta * H * (1 - exp(-top/H)).
    let mut p = AtmosphereParams::hillaire2020();
    p.mie_extinction = [0.0; 3];
    p.mie_scattering = [0.0; 3];
    p.ozone_absorption = [0.0; 3];
    let m = Model::new(&p);
    let h = 8_000.0;
    let top = 100_000.0;
    for c in 0..3 {
        let analytic = p.rayleigh_scattering[c] as f64 * h * (1.0 - (-top / h).exp());
        let tau = m.optical_depth(m.bottom, 1.0, m.top - m.bottom, 10_000)[c];
        assert!(rel(tau, analytic) < 1e-9, "channel {c}: {tau} vs {analytic}");
    }
}

#[test]
fn integrator_converged_at_10000_steps() {
    // Grazing ray from the valley floor: the hardest case for the quadrature.
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let mu = -0.0;
    let d = m.distance_to_top(m.bottom, mu);
    let a = m.optical_depth(m.bottom, mu, d, 10_000);
    let b = m.optical_depth(m.bottom, mu, d, 40_000);
    for c in 0..3 {
        assert!(rel(a[c], b[c]) < 1e-7, "channel {c}: {} vs {}", a[c], b[c]);
    }
}

#[test]
fn natural_present_columns_match_libradtran() {
    // Columns above the valley floor at 630/550/445 nm from libRadtran's verbose optical
    // properties (STW_ATMO_WL=630,550,445 tools/reference/derive_params.py).
    let ray = [0.048094, 0.083601, 0.199418];
    let aer = [0.068924, 0.081992, 0.105753];
    let mol = [0.037596, 0.028841, 0.005258];
    let p = AtmosphereParams::natural_present_slc();
    let only = |f: &dyn Fn(&mut AtmosphereParams)| {
        let mut q = p;
        f(&mut q);
        let m = Model::new(&q);
        m.optical_depth(m.bottom, 1.0, m.top - m.bottom, 10_000)
    };
    let tr = only(&|q| {
        q.mie_extinction = [0.0; 3];
        q.mie_scattering = [0.0; 3];
        q.ozone_absorption = [0.0; 3];
    });
    let ta = only(&|q| {
        q.rayleigh_scattering = [0.0; 3];
        q.ozone_absorption = [0.0; 3];
    });
    let to = only(&|q| {
        q.rayleigh_scattering = [0.0; 3];
        q.mie_extinction = [0.0; 3];
        q.mie_scattering = [0.0; 3];
    });
    for c in 0..3 {
        assert!(rel(tr[c], ray[c]) < 0.005, "rayleigh {c}: {} vs {}", tr[c], ray[c]);
        assert!(rel(ta[c], aer[c]) < 0.005, "aerosol {c}: {} vs {}", ta[c], aer[c]);
        // The tent ozone profile above 1.3 km keeps the whole column only if the tent is
        // entirely above the ground (10 km): it is.
        assert!(rel(to[c], mol[c]) < 0.005, "ozone {c}: {} vs {}", to[c], mol[c]);
    }
}

#[test]
fn transmittance_lut_mapping_round_trips() {
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let (w, h) = (256.0, 64.0);
    for j in 0..64 {
        for i in 0..256 {
            let (u, v) = ((i as f64 + 0.5) / w, (j as f64 + 0.5) / h);
            let (r, mu) = m.transmittance_r_mu(u, v, w, h);
            let (u2, v2) = m.transmittance_uv(r, mu, w, h);
            assert!((u - u2).abs() < 1e-9 && (v - v2).abs() < 1e-9, "({i},{j}): {u},{v} -> {u2},{v2}");
        }
    }
}

#[test]
fn cpu_lut_texel_equals_integrator() {
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let lut = build_transmittance_lut(&p, 16, 8, 10_000);
    let (r, mu) = m.transmittance_r_mu(5.5 / 16.0, 3.5 / 8.0, 16.0, 8.0);
    let t = m.transmittance_to_top(r, mu, 10_000);
    for (ln_tau, t) in lut.data[3 * 16 + 5].iter().zip(t) {
        let stored = (-(*ln_tau as f64).exp()).exp();
        assert!(rel(stored, t) < 1e-6);
    }
}

#[test]
fn public_transmittance_handles_outside_and_ground() {
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    // From 400 km straight down: same as from the top straight down to the ground.
    let from_space = transmittance([0.0, 0.0, m.bottom + 400_000.0], [0.0, 0.0, -1.0], &p);
    let tau = m.optical_depth(m.top, -1.0, m.top - m.bottom, 10_000);
    for c in 0..3 {
        assert!(rel(from_space[c] as f64, (-tau[c]).exp()) < 1e-5);
    }
    // Pointing away from the planet from space: nothing in the way.
    assert_eq!(transmittance([0.0, 0.0, m.bottom + 400_000.0], [0.0, 0.0, 1.0], &p), [1.0; 3]);
}

#[test]
fn diffuse_air_keeps_the_mean_light() {
    // The factor only turns light, it must not make or lose any, at every Sun height.
    for el in [90.0f64, 45.0, 5.0, 0.0, -3.0, -7.0, -18.0] {
        let (sz, sx) = el.to_radians().sin_cos();
        let (n, mut sum) = (200, 0.0);
        for i in 0..n {
            let z = (i as f64 + 0.5) / n as f64 * 2.0 - 1.0;
            for j in 0..n {
                let phi = (j as f64 + 0.5) / n as f64 * std::f64::consts::TAU;
                let f = diffuse_air(z, sz, (1.0 - z * z).sqrt() * phi.cos() * sx + z * sz);
                assert!((0.6..1.5).contains(&f), "sun {el}: {f}");
                sum += f;
            }
        }
        // Straight overhead the Sun has no side, and the formula is 0.17% off.
        let tol = if el == 90.0 { 2e-3 } else { 1e-4 };
        assert!(rel(sum / (n * n) as f64, 1.0) < tol, "sun {el}: mean {}", sum / (n * n) as f64);
    }
}
