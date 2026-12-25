//! Valley View bench (atmosphere-0013), CPU only: the engine's sky model at the Valley View
//! standpoint and time, in the format of `tools/valley/compare_valley.py`.
//!
//! valley-bench <out.json> [--aod A] [--albedo A] [--preset slc|clean] [--phase FILE] [--sun-el DEG] [--targets N:RAZ:KM:H,..]
//!
//! - Sky radiance on the view grid of `tools/valley/valley_ref.py` (zenith 0 to 89.5 deg,
//!   relative azimuth 0 to 180 every 10 deg) at sun elevation 64.42 deg, through the CPU LUTs
//!   and the f64 ray march (the shipping sky-view LUT path agrees to 0.5% rms, README).
//! - Direct and diffuse horizontal irradiance (diffuse: the march integrated over the upper
//!   hemisphere, 90 x 180 cells).
//! - Aerial perspective towards the Valley View targets: in-scatter and transmittance at the
//!   target distance and slant, plus the sky just above the ridge.
//!
//! `--aod`: aerosol optical depth at 550 nm; scales the preset's aerosol coefficients (the
//! preset is 0.082, like the libRadtran reference scales the OPAC mass profile).
//! `--preset clean`: `natural_present_slc_clean_summer()` (the Valley View profile, with its
//! band-averaged scattering, atmosphere-0014) instead of `natural_present_slc()`; `--aod`
//! then defaults to its 0.050.
//! `--phase FILE`: aerosol phase function from JSON (`theta_deg`, `phase_per_sr` per channel
//! 630/550/445, e.g. `tools/valley/onaq_phase.py`) instead of the preset's OPAC table.
//! Solar irradiance is the reference's Kurucz Rec.709 value so engine and libRadtran share it.

use std::f64::consts::PI;

use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::MULTISCATTER_SIZE;
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, sky_radiance};

const SUN_EL: f64 = 64.42;
const PRESET_AOD: f64 = 0.082;
const SOLAR_TOA: [f64; 3] = [214.1387481057201, 192.5951554185417, 183.70611872526035];

/// (name, azimuth from the sun deg, distance km, height of the target point above the
/// observer m). Bearings from the owner's standpoint (main 900ad34: 40.701214 N
/// 111.858794 W, heading 156), sun azimuth 234.1 deg.
const TARGETS: [(&str, f64, f64, f64); 6] = [
    ("olympus_face", 124.3 - 234.1, 9.0, 1200.0),
    ("twin_peaks_face", 135.6 - 234.1, 16.7, 1300.0),
    ("lone_peak_face", 155.7 - 234.1, 21.2, 1300.0),
    ("traverse_point_of_mtn", 187.0 - 234.1, 28.7, 250.0),
    ("oquirrh_foothills", 254.9 - 234.1, 17.6, 400.0),
    ("oquirrh_kesler", 247.5 - 234.1, 29.3, 900.0),
];

/// Phase table (1/sr per channel) from a JSON with `theta_deg` and `phase_per_sr`
/// ([630, 550, 445] nm), ln P interpolated onto the table's angles.
fn phase_from_json(path: &str) -> &'static stw_atmosphere::MiePhaseTable {
    use stw_atmosphere::params::MIE_PHASE_TABLE_SIZE;
    let d: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let f = |v: &serde_json::Value| v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect::<Vec<f64>>();
    let mut th = f(&d["theta_deg"]);
    let mut ps: Vec<Vec<f64>> = (0..3).map(|c| f(&d["phase_per_sr"][c])).collect();
    if th[0] > th[th.len() - 1] {
        th.reverse();
        ps.iter_mut().for_each(|p| p.reverse());
    }
    let values = std::array::from_fn(|i| {
        let t = 180.0 * (i as f64 / (MIE_PHASE_TABLE_SIZE - 1) as f64).powi(2);
        let k = th.partition_point(|&x| x <= t).clamp(1, th.len() - 1);
        let w = ((t - th[k - 1]) / (th[k] - th[k - 1])).clamp(0.0, 1.0);
        std::array::from_fn(|c| (ps[c][k - 1].ln() * (1.0 - w) + ps[c][k].ln() * w).exp() as f32)
    });
    Box::leak(Box::new(stw_atmosphere::MiePhaseTable { source: "valley-bench --phase", values }))
}

fn arg(a: &[String], name: &str) -> Option<String> {
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = a.get(1).expect("valley-bench <out.json>");
    let clean = arg(&a, "--preset").is_some_and(|s| s == "clean");
    let default_aod = if clean { stw_atmosphere::params::CLEAN_SUMMER_AOD550 as f64 } else { PRESET_AOD };
    let aod: f64 = arg(&a, "--aod").map_or(default_aod, |s| s.parse().unwrap());
    let albedo: f64 = arg(&a, "--albedo").map_or(0.10, |s| s.parse().unwrap());
    let mut p = if clean {
        AtmosphereParams { scattering_band: AtmosphereParams::natural_present_slc_clean_summer().scattering_band, ..AtmosphereParams::natural_present_slc() }
    } else {
        AtmosphereParams::natural_present_slc()
    };
    let k = (aod / PRESET_AOD) as f32;
    p.mie_scattering = p.mie_scattering.map(|x| x * k);
    p.mie_extinction = p.mie_extinction.map(|x| x * k);
    if let Some(f) = arg(&a, "--phase") {
        p.mie_phase_table = Some(phase_from_json(&f));
    }
    let mut m = Model::new(&p);
    m.albedo = [albedo; 3];
    let t = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let (ms, ms_a) = build_multiscatter_lut(&p, &t, mw as usize, mh as usize, stw_atmosphere::lut_pass::MULTISCATTER_DIRS as usize, stw_atmosphere::lut_pass::MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
    let obs = [0.0, 0.0, m.bottom + 1.7];
    let sun_el: f64 = arg(&a, "--sun-el").map_or(SUN_EL, |s| s.parse().unwrap());
    let er = sun_el.to_radians();
    let sun = [er.cos(), 0.0, er.sin()];
    let dir = |zen: f64, raz: f64| {
        let (z, r) = (zen.to_radians(), raz.to_radians());
        [z.sin() * r.cos(), z.sin() * r.sin(), z.cos()]
    };
    let sky = |v: [f64; 3]| -> [f64; 3] {
        let l = sky_radiance(&m, &luts, obs, v, sun, 128);
        [0, 1, 2].map(|c| l[c] * SOLAR_TOA[c])
    };

    let vza: Vec<f64> = (0..18).map(|i| i as f64 * 5.0).chain([89.5]).collect();
    let raz: Vec<f64> = (0..19).map(|i| i as f64 * 10.0).collect();
    let rgb: Vec<Vec<[f64; 3]>> = vza.iter().map(|&z| raz.iter().map(|&r| sky(dir(z, r))).collect()).collect();

    // Irradiance on a horizontal surface.
    let ts = luts.sun_transmittance(&m, obs[2], sun[2]);
    let edir: [f64; 3] = [0, 1, 2].map(|c| SOLAR_TOA[c] * ts[c] * sun[2]);
    let (nz, na) = (90usize, 180usize);
    let mut edn = [0.0; 3];
    for i in 0..nz {
        let (z0, z1) = (i as f64 * PI / 2.0 / nz as f64, (i + 1) as f64 * PI / 2.0 / nz as f64);
        let zc = 0.5 * (z0 + z1);
        // integral of cos(z) sin(z) dz over the band, times the azimuth width (both halves)
        let w = 0.5 * (z1.sin().powi(2) - z0.sin().powi(2)) * (PI / na as f64) * 2.0;
        for j in 0..na {
            let r = (j as f64 + 0.5) * PI / na as f64;
            let l = sky(dir(zc.to_degrees(), r.to_degrees()));
            for c in 0..3 {
                edn[c] += l[c] * w;
            }
        }
    }

    // Targets: in-scatter, transmittance, sky above the ridge (0.5 deg higher).
    // `--targets "name:raz:km:h,..."` replaces the Valley View targets (e.g. a photo view's).
    let custom: Vec<(String, f64, f64, f64)> = arg(&a, "--targets").map_or_else(
        || TARGETS.iter().map(|&(n, r, d, h)| (n.to_string(), r, d, h)).collect(),
        |s| {
            s.split(',')
                .map(|t| {
                    let f: Vec<&str> = t.split(':').collect();
                    (f[0].to_string(), f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap())
                })
                .collect()
        },
    );
    let targets: Vec<serde_json::Value> = custom
        .iter()
        .map(|(name, daz, d_km, h)| {
            let (daz, d_km, h) = (*daz, *d_km, *h);
            let d = d_km * 1e3;
            let el = (h / d).atan(); // flat-earth elevation; curvature drops it by d / 2R (under 0.13 deg)
            let el = el - d / (2.0 * m.bottom);
            let zen = PI / 2.0 - el;
            let v = dir(zen.to_degrees(), daz);
            let slant = d / el.cos();
            let (lin, tr) = aerial_perspective(&m, &luts, obs, v, sun, slant, 256);
            let lin = [0, 1, 2].map(|c| lin[c] * SOLAR_TOA[c]);
            let above = sky(dir(zen.to_degrees() - 0.5, daz));
            serde_json::json!({"name": name, "raz_deg": daz, "distance_km": d_km, "elevation_deg": el.to_degrees(),
                "inscatter_rgb": lin, "transmittance_rgb": tr, "sky_above_rgb": above})
        })
        .collect();

    // Horizontal path at eye height, towards and away from the sun's azimuth.
    let horiz: Vec<serde_json::Value> = [0.0, 90.0, 180.0]
        .iter()
        .map(|&daz| {
            let v = dir(90.0, daz);
            let rows: Vec<serde_json::Value> = [1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0]
                .iter()
                .map(|&dk| {
                    let (lin, tr) = aerial_perspective(&m, &luts, obs, v, sun, dk * 1e3, 256);
                    let lin: [f64; 3] = [0, 1, 2].map(|c| lin[c] * SOLAR_TOA[c]);
                    serde_json::json!({"d_km": dk, "inscatter_rgb": lin, "transmittance_rgb": tr})
                })
                .collect();
            serde_json::json!({"raz_deg": daz, "horizon_sky_rgb": sky(dir(89.5, daz)), "rows": rows})
        })
        .collect();

    let res = serde_json::json!({
        "generator": "layers/atmosphere/src/bin/valley-bench.rs", "path": "CPU LUTs (512x128, MS 64x32x2) + f64 march 128 steps",
        "params_version": p.version, "phase": arg(&a, "--phase"), "preset": if clean { "clean" } else { "slc" }, "scattering_band": p.scattering_band, "aod550": aod, "albedo": albedo, "sun_el_deg": sun_el, "solar_toa_rgb": SOLAR_TOA,
        "vza_deg": vza, "raz_deg": raz, "rgb": rgb, "edir_rgb": edir, "edn_rgb": edn,
        "targets": targets, "horizontal": horiz,
    });
    std::fs::write(out, res.to_string()).unwrap();
    println!("{}", serde_json::json!({"valley_bench": out, "aod550": aod, "edir_rgb": edir, "edn_rgb": edn}));
}
