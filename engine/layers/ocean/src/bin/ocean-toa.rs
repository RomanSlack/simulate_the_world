//! ocean-toa: top-of-atmosphere radiance over the sea from the engine's CPU models, on
//! the OSOAA reference grid of ocean-0006, for `tools/score_toa.py`.
//!
//!   ocean-toa [out.json]     (default $STW_DATA/derived/ocean/toa_candidate.json)
//!
//! This is the composition the `water.surface` pass plus `atmosphere.composite` would do
//! (ocean-0005 is not built yet), evaluated on the CPU:
//!
//!   L_toa = L_path + T_view (L_glint + L_sky_reflected + L_water)
//!
//! - L_path: `stw_atmosphere::model::sky_radiance` from 2,000 km down to the surface
//!   point, ground term off (the LUT-based Hillaire 2020 ray march, ozone included).
//! - L_glint: sun transmittance x cos(sza) x (Cox-Munk glint BRDF + energy compensation
//!   lobe), engine f32 code. Slopes isotropic (sigma^2 = 0.003 + 0.00512 W split equally
//!   between the two axes) and n = 1.34, to match OSOAA's surface.
//! - L_sky_reflected: Fresnel(view) x sky radiance in the mirror direction (flat-mirror
//!   approximation; the pass will blur it by the slope variance).
//! - L_water: Rrs x downwelling irradiance (direct + sky, the sky integrated over the
//!   hemisphere from the same ray march). Rrs from `bio::rrs_deep` (the engine's Case-1
//!   model) or, in the `matched_iops` variant, from the reference table's OSOAA IOPs.
//!
//! Atmosphere: `natural_present_sea_level()` with its coefficients at 680, 550 and 440 nm
//! (the reference wavelengths) from the same libRadtran fit
//! ($STW_DATA/refs/atmosphere/derived_params.json, `derive_params.py` default channels).
//! Variants: the sky's regional ground albedo at the atmosphere's default 0.3 (no surface
//! layer supplying one), and at the ocean's diffuse albedo 0.06, which the ocean supplies
//! per frame since atmosphere ADR 0016 (multiple-scattering LUT with an albedo layer).
//!
//! Output unit: I = pi L / E0, as in the reference.

use serde_json::{Value, json};
use std::f64::consts::PI;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::params::{CHANNELS_TO_RGB, channels};
use stw_atmosphere::model::{
    Luts, Model, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance,
};
use stw_ocean::{bio, brdf, compensation};

const WL: [f64; 3] = [680.0, 550.0, 440.0]; // engine channel order (R, G, B)
const N_WATER: f32 = 1.34;
const PATH_STEPS: usize = 96;
const SKY_STEPS: usize = 48;

fn params() -> AtmosphereParams {
    // derive_params.py at 680/550/440 (derived_params.json, 2026-12-10); scale heights
    // and ozone shape as natural_present_slc(); ground at sea level.
    AtmosphereParams {
        rayleigh_scattering: channels([4.993206e-6, 11.832227e-6, 29.572475e-6]),
        mie_scattering: channels([20.472335e-6, 27.267077e-6, 35.92483e-6]),
        mie_extinction: channels([21.909596e-6, 28.897476e-6, 37.77586e-6]),
        ozone_absorption: channels([0.8466309e-6, 1.9227096e-6, 0.2925927e-6]),
        wavelengths_nm: channels([680.0, 550.0, 440.0]),
        to_rgb: CHANNELS_TO_RGB,
        // keep the single-exponential profile these coefficients were derived for (atmosphere-0006)
        density_profile: None,
        ..AtmosphereParams::natural_present_sea_level()
    }
}

fn f32v(v: [f64; 3]) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

fn add(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn load_reference() -> Value {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let p = repo.join("bench/refs/public/ocean/osoaa_toa.json");
    serde_json::from_str(&std::fs::read_to_string(&p).expect("reference osoaa_toa.json"))
        .expect("parse reference")
}

fn axis(v: &Value, k: &str) -> Vec<f64> {
    v["axes"][k]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

/// Rrs per channel from the reference's OSOAA IOPs (a, b_w / 2 + bb_p) at chl index `ic`.
fn matched_rrs(reference: &Value, ic: usize) -> [f64; 3] {
    let pw = reference["per_wavelength"].as_array().unwrap();
    let mut out = [0.0; 3];
    for (c, &wl) in WL.iter().enumerate() {
        let r = pw
            .iter()
            .find(|r| (r["wl_nm"].as_f64().unwrap() - wl).abs() < 0.01)
            .expect("wavelength in reference");
        let a = r["a_total_chl"][ic].as_f64().unwrap();
        let bb = 0.5 * r["b_w"].as_f64().unwrap() + r["bb_p_chl"][ic].as_f64().unwrap();
        out[c] = bio::rrs_from_iops(a, bb);
    }
    out
}

fn main() {
    let reference = load_reference();
    let sza = axis(&reference, "sza_deg");
    let wind = axis(&reference, "wind_m_s");
    let chl = axis(&reference, "chl_mg_m3");
    let vza = axis(&reference, "vza_deg");
    let raz = axis(&reference, "raz_deg");
    let out_path = std::env::args().nth(1).map(std::path::PathBuf::from).unwrap_or_else(|| {
        let d = std::env::var_os("STW_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "/data/stw".into())
            .join("derived/ocean");
        std::fs::create_dir_all(&d).unwrap();
        d.join("toa_candidate.json")
    });

    // The LUTs do not depend on the albedo (ADR 0016): build them once.
    let p = params();
    let trans = build_transmittance_lut(&p, 512, 128, 2_000);
    let [mw, mh] = stw_atmosphere::lut_pass::MULTISCATTER_SIZE;
    let (ms, ms_albedo) = build_multiscatter_lut(&p, &trans, mw as usize, mh as usize, stw_atmosphere::lut_pass::MULTISCATTER_DIRS as usize, stw_atmosphere::lut_pass::MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: trans, multiscatter: ms, multiscatter_albedo: ms_albedo };
    let mut variants = serde_json::Map::new();
    for (vname, albedo, matched) in [
        ("engine_ms_albedo_0.3", 0.3f32, false),
        ("ms_albedo_0.06", 0.06, false),
        ("ms_albedo_0.06_matched_iops", 0.06, true),
    ] {
        let mut m = Model::new(&p);
        m.albedo = [albedo as f64; 3]; // the regional albedo the sky sees
        m.ground_hit = false; // ray-march ground term off: the surface is added explicitly
        let surf = [0.0, 0.0, m.bottom + 1.0];
        // I[wl][sza][wind][chl][vza][raz], wl ascending (440, 550, 680) like the reference axes.
        let mut grid = vec![vec![vec![vec![vec![vec![0.0f64; raz.len()]; vza.len()]; chl.len()]; wind.len()]; sza.len()]; 3];
        for (is, &ts_deg) in sza.iter().enumerate() {
            let ts = ts_deg.to_radians();
            let sun = [ts.sin(), 0.0, ts.cos()];
            let t_sun = m.beam_to_rgb(luts.sun_transmittance(&m, m.bottom, ts.cos()));
            // Diffuse sky irradiance at the surface (per unit E0): Gauss-Legendre in mu x
            // uniform azimuth.
            let (xg, wg) = stw_ocean::reference::gauss_legendre(16);
            let n_az = 24;
            let mut e_sky = [0.0; 3];
            for (k, &x) in xg.iter().enumerate() {
                let mu = 0.5 * (x + 1.0);
                let w_mu = 0.5 * wg[k];
                let st = (1.0 - mu * mu).sqrt();
                for ia in 0..n_az {
                    let ph = 2.0 * PI * (ia as f64 + 0.5) / n_az as f64;
                    let d = [st * ph.cos(), st * ph.sin(), mu];
                    let l = sky_radiance(&m, &luts, surf, d, sun, SKY_STEPS);
                    e_sky = add(e_sky, l, mu * w_mu * 2.0 * PI / n_az as f64);
                }
            }
            let e_d = add(e_sky, t_sun, ts.cos());
            for (iv, &tv_deg) in vza.iter().enumerate() {
                let tv = tv_deg.to_radians();
                for (ir, &ph_deg) in raz.iter().enumerate() {
                    let ph = ph_deg.to_radians();
                    // Toward the sensor; raz 0 = sensor on the anti-solar side (glint plane).
                    let v = [-tv.sin() * ph.cos(), -tv.sin() * ph.sin(), tv.cos()];
                    let cam = add(surf, v, 2.0e6);
                    let view = [-v[0], -v[1], -v[2]];
                    let l_path = sky_radiance(&m, &luts, cam, view, sun, PATH_STEPS);
                    let t_view = m.beam_to_rgb(luts.transmittance(&m, m.bottom, dot(surf, v) / dot(surf, surf).sqrt()));
                    let mirror = [-v[0], -v[1], v[2]];
                    let l_sky = sky_radiance(&m, &luts, surf, mirror, sun, SKY_STEPS);
                    let fr = brdf::fresnel(tv.cos() as f32, N_WATER) as f64;
                    for (iw, &w) in wind.iter().enumerate() {
                        let s2 = (0.003 + 0.00512 * w) as f32;
                        let sl = [0.5 * s2, 0.5 * s2, 0.0];
                        let (l32, v32) = (f32v(sun), f32v(v));
                        let f_r = (brdf::water_brdf_glint(N_WATER, sl, l32, v32)
                            + compensation::water_brdf_ms(sl, l32, v32)) as f64;
                        for (ic, &c_chl) in chl.iter().enumerate() {
                            let rrs = if matched {
                                matched_rrs(&reference, ic)
                            } else {
                                WL.map(|wl| bio::rrs_deep(wl, c_chl))
                            };
                            for c in 0..3 {
                                let l_surf = t_sun[c] * ts.cos() * f_r + fr * l_sky[c] + rrs[c] * e_d[c];
                                let l_toa = l_path[c] + t_view[c] * l_surf;
                                grid[2 - c][is][iw][ic][iv][ir] = PI * l_toa;
                            }
                        }
                    }
                }
            }
            eprintln!("{vname}: sza {ts_deg} done (E_sky {:.4} {:.4} {:.4})", e_sky[0], e_sky[1], e_sky[2]);
        }
        variants.insert(vname.into(), json!(grid));
    }
    let out = json!({
        "generator": "layers/ocean/src/bin/ocean-toa.rs (engine CPU models; see module docs)",
        "unit": "I = pi L / E0",
        "axes": {"wl_nm": [440.0, 550.0, 680.0], "sza_deg": sza, "wind_m_s": wind, "chl_mg_m3": chl,
                 "vza_deg": vza, "raz_deg": raz},
        "includes_ozone": true,
        "variants": variants,
    });
    std::fs::write(&out_path, serde_json::to_string(&out).unwrap()).expect("write candidate");
    eprintln!("wrote {}", out_path.display());
}
