//! The engine's clear-sky model (CPU LUTs and the f64 march, which the GPU passes match within
//! 0.5%, see tests/) on a list of rays, for tools/reference/skylight_compare.py.
//!
//! ray-bench RAYS.json OUT.json
//!
//! RAYS: [{"sun": deg, "zen": deg, "raz": deg, "eye_m": m above the ground, "aod": AOD 550 nm,
//! "km": path length or null for the sky, "albedo": ground albedo}, ...]. OUT: the same rays with
//! `rgb` (W m-2 sr-1, Kurucz solar), `trans` and `single`/`multi` where they apply. The preset is
//! `natural_present_slc_clean_summer()` with its aerosol scaled to `aod`; `--no-band` drops the
//! band factors on scattering; `--ms-dirs N` (N x N) and `--ms-steps N` set the quadrature of the
//! multiple-scattering LUT (shipping: 16, 40).

use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::MULTISCATTER_SIZE;
use stw_atmosphere::model::{Lut2, Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::params::SCATTERING_BAND_NONE;

const SOLAR_TOA: [f64; 3] = [214.1387481057201, 192.5951554185417, 183.70611872526035];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut rays: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let opt = |k: &str, d: usize| a.iter().position(|x| x == k).map_or(d, |i| a[i + 1].parse().unwrap());
    let mut built: Vec<(f64, Model, Luts, Luts)> = Vec::new();
    for ray in &mut rays {
        let f = |k: &str| ray[k].as_f64();
        let (aod, sun, zen, raz) = (f("aod").unwrap(), f("sun").unwrap(), f("zen").unwrap(), f("raz").unwrap());
        let i = built.iter().position(|b| b.0 == aod).unwrap_or_else(|| {
            // the reference (sky_mc.py) has OPAC's own haze profile, not the stirred layer of ADR 0301
            let scattering_band = AtmosphereParams::natural_present_slc_clean_summer().scattering_band;
            let mut p = AtmosphereParams { scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(stw_atmosphere::params::CLEAN_SUMMER_AOD550) };
            let k = (aod / stw_atmosphere::params::CLEAN_SUMMER_AOD550 as f64) as f32;
            p.mie_scattering = p.mie_scattering.map(|x| x * k);
            p.mie_extinction = p.mie_extinction.map(|x| x * k);
            if a.iter().any(|x| x == "--no-band") {
                p.scattering_band = SCATTERING_BAND_NONE;
            }
            let t = build_transmittance_lut(&p, 512, 128, 500);
            let [mw, mh] = MULTISCATTER_SIZE;
            let (ms, ms_a) = build_multiscatter_lut(&p, &t, mw as usize, mh as usize, opt("--ms-dirs", 16), opt("--ms-steps", 40));
            let zero = |l: &Lut2| { let mut z = l.clone(); z.data.fill([0.0; 4]); z };
            let single = Luts { transmittance: t.clone(), multiscatter: zero(&ms), multiscatter_albedo: zero(&ms_a) };
            built.push((aod, Model::new(&p), Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a }, single));
            built.len() - 1
        });
        let (_, m, luts, single) = &built[i];
        let mut m = *m;
        m.albedo = [f("albedo").unwrap(); 3];
        let pos = [0.0, 0.0, m.bottom + f("eye_m").unwrap()];
        let (z, r, e) = (zen.to_radians(), raz.to_radians(), sun.to_radians());
        let v = [z.sin() * r.cos(), z.sin() * r.sin(), z.cos()];
        let s = [e.cos(), 0.0, e.sin()];
        let rgb = |x: [f64; 3]| [0, 1, 2].map(|c| x[c] * SOLAR_TOA[c]);
        let (total, one, trans) = match f("km") {
            Some(km) => {
                let (l, t) = aerial_perspective(&m, luts, pos, v, s, km * 1e3, 512);
                (l, aerial_perspective(&m, single, pos, v, s, km * 1e3, 512).0, Some(t))
            }
            None => (sky_radiance(&m, luts, pos, v, s, 512), sky_radiance(&m, single, pos, v, s, 512), None),
        };
        ray["rgb"] = serde_json::json!(rgb(total));
        ray["single"] = serde_json::json!(rgb(one));
        ray["trans"] = serde_json::json!(trans);
    }
    std::fs::write(&a[2], serde_json::to_string(&rays).unwrap()).unwrap();
}
