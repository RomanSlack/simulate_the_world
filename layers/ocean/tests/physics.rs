//! CPU acceptance tests for ocean-0002 and ocean-0003 that run in seconds.
//! The full tables come from `ocean-bench` (see layers/ocean/README.md).

use stw_ocean::{bio, brdf, compensation, reference};

/// Rust engine model vs the independent Python reference (tools/bio_optics.py).
#[test]
fn rust_bio_model_matches_python_reference() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../bench/refs/public/ocean/rrs_reference.json"
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for r in v["rows"].as_array().unwrap() {
        let (chl, wl) = (r["chl"].as_f64().unwrap(), r["wl"].as_f64().unwrap());
        let (a, bb) = bio::iops(wl, chl);
        let deep = bio::rrs_deep(wl, chl);
        let sh = bio::rrs_shallow_iops(a, bb, 5.0, 0.3, 30f64.to_radians(), 0.0);
        for (got, key) in [
            (a, "a"),
            (bb, "bb"),
            (deep, "rrs_deep"),
            (sh, "rrs_shallow_5m_rho0.3_sz30"),
        ] {
            let want = r[key].as_f64().unwrap();
            assert!(
                ((got - want) / want).abs() < 1e-9,
                "{key} chl {chl} wl {wl}: {got} vs {want}"
            );
        }
    }
}

/// Energy check (task ocean-0002): hemispherical albedo of the engine BRDF
/// (single-scattering lobe plus energy compensation) at n = 1.3395 vs the
/// Fresnel-weighted slope-space integral, within 0.002, sun zenith 0 to 80 deg.
/// Coarser grid than `ocean-bench albedo`. The single-scattering lobe alone
/// passes only to about 40 deg (README, Metrics).
#[test]
fn brdf_albedo_energy_check() {
    let n = brdf::N_SEAWATER;
    for &w in &[2.0f32, 7.0, 15.0] {
        let s32 = brdf::slope_variance_total([w, 0.0], 0.0);
        let s = reference::Slopes::from_engine(s32);
        for &deg in &[0.0f64, 60.0, 80.0] {
            let ts = deg.to_radians();
            let f = |a: [f64; 3]| [a[0] as f32, a[1] as f32, a[2] as f32];
            let alb = reference::hemispherical_albedo(ts, 192, 720, |l, v| {
                let (l, v) = (f(l), f(v));
                (brdf::water_brdf_glint(n, s32, l, v) + compensation::water_brdf_ms(s32, l, v))
                    as f64
            });
            let ana = reference::slope_space_albedo(n as f64, s, ts, 300);
            assert!(
                (alb - ana).abs() < 0.002,
                "W {w} sz {deg}: brdf {alb:.5} analytic {ana:.5}"
            );
        }
    }
}

/// The LUT reproduces the spectrally integrated band Rrs (deep water, signed) to f16 precision.
#[test]
fn lut_reproduces_band_rrs() {
    let lut = bio::bake_lut();
    for &chl in &[0.03f64, 0.3, 3.0] {
        let want = bio::band_effective(|wl| bio::rrs_deep(wl, chl), bio::solar);
        let s = bio::lut_sample(&lut, chl as f32);
        let got = bio::upwelling_rrs_rgb(&s, f32::INFINITY, [0.0; 3], 1.0, 1.0);
        for c in 0..3 {
            // f16 storage: 1e-3 relative, plus 1e-6 /sr absolute for the near-zero red channel.
            let tol = 0.002 * want[c].abs() + 1e-6;
            assert!(
                (got[c] as f64 - want[c]).abs() < tol,
                "chl {chl} c {c}: {} vs {}",
                got[c],
                want[c]
            );
        }
    }
}
