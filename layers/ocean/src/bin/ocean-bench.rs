//! ocean-bench: physics metrics of ocean-0002 and ocean-0003.
//!
//!   ocean-bench glint [--full]   ocean.glint_radiance_err (GPU scene vs f64 reference), needs the GPU
//!   ocean-bench albedo           BRDF energy check and ocean.albedo_err vs Jin et al.
//!   ocean-bench nomad            ocean.rrs_vs_nomad from $STW_DATA/refs/ocean/nomad_case1.csv (not in git)
//!   ocean-bench colour           RGB vs spectral Delta u'v', LUT check
//!   ocean-bench ms-table         regenerate src/ms_table.rs (energy compensation table)
//!
//! Results print as JSON and are written to $STW_DATA/derived/ocean/<cmd>.json.

use serde_json::{Value, json};
use std::f64::consts::PI;
use stw_ocean::{bio, brdf, compensation, reference, scene};

fn stw_data() -> std::path::PathBuf {
    std::env::var_os("STW_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/data/stw".into())
}

fn out_dir() -> std::path::PathBuf {
    let p = stw_data().join("derived/ocean");
    std::fs::create_dir_all(&p).expect("create derived/ocean");
    p
}

fn emit(name: &str, v: Value) {
    let s = serde_json::to_string_pretty(&v).unwrap();
    println!("{s}");
    std::fs::write(out_dir().join(format!("{name}.json")), s).expect("write json");
}

fn glint(full: bool) {
    let gpu = stw_ocean::gpu::OceanGpu::new().expect("GPU needed for the glint scene");
    let (w, h) = if full { (1920, 1080) } else { (480, 270) };
    let sub = 4;
    let mut cases = Vec::new();
    let mut all_rel_mean = Vec::new();
    let mut worst_p95: f64 = 0.0;
    let dump = out_dir().join(if full { "glint_full" } else { "glint_quick" });
    std::fs::create_dir_all(&dump).unwrap();
    for c in scene::Case::all() {
        let img = gpu.glint_scene(&scene::scene_gpu(&c, w, h));
        let reference = scene::reference_image(&c, w, h, sub, true);
        let st = scene::err_stats(&img, &reference, 0.01);
        let st_e2 = scene::err_stats(&img, &reference, (-2f64).exp());
        // Effect of shadowing alone (reference without the Smith term), for the record.
        let noshadow = scene::reference_image(&c, w, h, 1, false);
        let sh = scene::err_stats(&img, &noshadow, 0.01);
        let name = format!(
            "w{}_sz{}_wa{}",
            c.wind, c.sun_zenith_deg, c.wind_azimuth_deg
        );
        let bytes: Vec<u8> = img.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dump.join(format!("{name}.f32")), bytes).unwrap();
        all_rel_mean.push(st.mean_rel);
        worst_p95 = worst_p95.max(st.p95_rel);
        cases.push(json!({
            "case": name, "wind": c.wind, "sun_zenith_deg": c.sun_zenith_deg, "wind_azimuth_deg": c.wind_azimuth_deg,
            "glint_px": st.glint_px, "peak_L_over_E0": st.peak, "rho_g_peak": st.peak * PI,
            "mean_rel_err": st.mean_rel, "p95_rel_err": st.p95_rel, "max_rel_err": st.max_rel,
            "e2_glint_px": st_e2.glint_px, "e2_mean_rel_err": st_e2.mean_rel, "e2_p95_rel_err": st_e2.p95_rel,
            "shadowing_effect_mean": sh.mean_rel, "shadowing_effect_p95": sh.p95_rel,
        }));
    }
    let mean = all_rel_mean.iter().sum::<f64>() / all_rel_mean.len() as f64;
    emit(
        if full { "glint_full" } else { "glint_quick" },
        json!({
            "metric": "ocean.glint_radiance_err", "resolution": [w, h], "subsamples": sub * sub,
            "adapter": gpu.adapter, "driver": gpu.driver, "glint_threshold": "reference >= 0.01 x image peak",
            "mean_of_case_mean_rel_err": mean, "worst_case_p95_rel_err": worst_p95,
            "worst_case_mean_rel_err": all_rel_mean.iter().cloned().fold(0.0, f64::max),
            "target": {"mean": 0.02, "p95": 0.05}, "cases": cases,
        }),
    );
}

/// Water-volume albedo: pi Rrs integrated against the TSIS spectrum over
/// 300 to 2725 nm (Rrs taken as 0 beyond 780 nm, where a_w > 2.5 /m), as a
/// fraction of the total solar irradiance in that range.
fn volume_albedo_broadband(chl: f64) -> (f64, f64) {
    let (mut num, mut den, mut num_vis, mut den_vis) = (0.0, 0.0, 0.0, 0.0);
    let mut wl = 300.0;
    while wl <= 2725.0 {
        let e = bio::solar(wl);
        let r = if wl <= 780.0 {
            PI * bio::rrs_deep(wl, chl)
        } else {
            0.0
        };
        num += r * e;
        den += e;
        if (400.0..=700.0).contains(&wl) {
            num_vis += r * e;
            den_vis += e;
        }
        wl += 5.0;
    }
    (num / den, num_vis / den_vis)
}

fn albedo() {
    let n = brdf::N_SEAWATER as f64;
    let mut rows = Vec::new();
    let (mut worst_ss, mut worst_comp, mut worst_jin, mut worst_jin_60) =
        (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (vol, vol_vis) = volume_albedo_broadband(0.1);
    for &wind in &[0.0f64, 2.0, 5.0, 7.0, 10.0, 15.0] {
        let s32 = brdf::slope_variance_total([wind as f32, 0.0], 0.0);
        let s = reference::Slopes::from_engine(s32);
        for k in 0..=8 {
            let ts = (10.0 * k as f64).to_radians();
            let f32v = |a: [f64; 3]| [a[0] as f32, a[1] as f32, a[2] as f32];
            let albedo_ss = reference::hemispherical_albedo(ts, 512, 1440, |l, v| {
                brdf::water_brdf_glint(n as f32, s32, f32v(l), f32v(v)) as f64
            });
            // Without masking (G1 on the light side only): isolates the masking loss.
            let albedo_g1 = reference::hemispherical_albedo(ts, 512, 1440, |l, v| {
                let lam_l = brdf::smith_lambda(f32v(l), s32) as f64;
                let lam_v = brdf::smith_lambda(f32v(v), s32) as f64;
                brdf::water_brdf_glint(n as f32, s32, f32v(l), f32v(v)) as f64
                    * (1.0 + lam_l + lam_v)
                    / (1.0 + lam_l)
            });
            let albedo_comp = reference::hemispherical_albedo(ts, 512, 1440, |l, v| {
                let (l, v) = (f32v(l), f32v(v));
                (brdf::water_brdf_glint(n as f32, s32, l, v)
                    + compensation::water_brdf_ms(s32, l, v)) as f64
            });
            let analytic = reference::slope_space_albedo(n, s, ts, 1200);
            let jin_s = reference::jin_surface_direct(n, ts.cos(), wind);
            let ours_total = albedo_comp + vol * (1.0 - albedo_comp);
            let jin_total = jin_s + 0.006;
            worst_ss = worst_ss.max((albedo_ss - analytic).abs());
            worst_comp = worst_comp.max((albedo_comp - analytic).abs());
            worst_jin = worst_jin.max((ours_total - jin_total).abs());
            if k <= 6 {
                worst_jin_60 = worst_jin_60.max((ours_total - jin_total).abs());
            }
            rows.push(json!({
                "wind": wind, "sun_zenith_deg": 10 * k, "brdf_albedo_single": albedo_ss, "brdf_albedo_g1_light_only": albedo_g1,
                "brdf_albedo_compensated": albedo_comp, "slope_space_analytic": analytic,
                "energy_err_single": albedo_ss - analytic, "energy_err_compensated": albedo_comp - analytic,
                "jin_surface": jin_s, "surface_compensated_minus_jin": albedo_comp - jin_s,
                "ours_total_chl0.1": ours_total, "jin_total": jin_total, "total_minus_jin": ours_total - jin_total,
            }));
        }
    }
    emit(
        "albedo",
        json!({
            "n_water": n, "volume_albedo_broadband_chl0.1": vol, "volume_albedo_400_700_chl0.1": vol_vis,
            "jin_volume_broadband": 0.006, "energy_target": 0.002, "albedo_target": 0.005,
            "worst_energy_err_single": worst_ss, "worst_energy_err_compensated": worst_comp,
            "worst_total_minus_jin": worst_jin, "worst_total_minus_jin_to_60deg": worst_jin_60,
            "rows": rows,
        }),
    );
}

fn read_nomad() -> Vec<Vec<f64>> {
    // NOMAD is "research use only", so the subset lives under $STW_DATA, not in
    // git; bench/refs/public/ocean/nomad_case1.manifest.json says how to rebuild it.
    let path = stw_data().join("refs/ocean/nomad_case1.csv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!(
            "ocean-bench nomad: cannot read {} ({e}).\n\
             NOMAD is research-use data kept outside git. Download NOMAD v2 \
             (see bench/refs/public/ocean/nomad_case1.manifest.json) to \
             $STW_DATA/raw/ocean/nomad_v2/, then run\n  \
             /data/stw/.venv/bin/python layers/ocean/tools/nomad_eval.py --write-subset",
            path.display()
        );
        std::process::exit(2);
    });
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("id"))
        .map(|l| l.split(',').map(|x| x.parse::<f64>().unwrap()).collect())
        .collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

fn nomad() {
    let rows = read_nomad();
    let mut res = serde_json::Map::new();
    // Columns: id, depth, chl, wl443, rrs443, wl547, rrs547, wl667, rrs667.
    for (name, cw, cr) in [("443", 3, 4), ("547", 5, 6), ("667", 7, 8)] {
        let mut by_wl: std::collections::BTreeMap<i64, (Vec<f64>, Vec<f64>)> = Default::default();
        let (mut apd, mut rel, mut apd_odd) = (Vec::new(), Vec::new(), Vec::new());
        for r in &rows {
            if r[cr] <= 0.0 {
                continue;
            }
            let pred = bio::rrs_deep(r[cw], r[2]);
            let d = (pred - r[cr]) / r[cr];
            apd.push(d.abs() * 100.0);
            rel.push(d * 100.0);
            if (r[0] as i64) % 2 == 1 {
                apd_odd.push(d.abs() * 100.0);
            }
            let e = by_wl.entry(r[cw] as i64).or_default();
            e.0.push(d.abs() * 100.0);
            e.1.push(d * 100.0);
        }
        let per_wl: serde_json::Map<String, Value> = by_wl
            .into_iter()
            .map(|(k, (a, b))| (k.to_string(), json!({"n": a.len(), "median_apd_pct": median(a), "median_bias_pct": median(b)})))
            .collect();
        res.insert(
            name.into(),
            json!({
                "n": apd.len(), "median_apd_pct": median(apd), "median_bias_pct": median(rel),
                "held_out_odd_ids_median_apd_pct": median(apd_odd), "by_wavelength": per_wl,
            }),
        );
    }
    emit(
        "nomad",
        json!({
            "metric": "ocean.rrs_vs_nomad", "stations": "NOMAD v2 ETOPO2 depth > 200 m", "n_rows": rows.len(),
            "target_median_apd_pct": {"443": 20, "547": 20, "667": 50}, "bands": res,
        }),
    );
}

fn colour() {
    let surface_sun = |wl: f64| {
        // TSIS at the surface for a 60 deg sun: Rayleigh only (tau = 0.0088 lambda_um^-4.05), air mass 2.
        bio::solar(wl) * (-2.0 * 0.0088 * (wl / 1000.0).powf(-4.05)).exp()
    };
    let inv = bio::inverse3(&bio::XYZ_TO_709);
    let lut = bio::bake_lut();
    let mut rows = Vec::new();
    for &chl in &[0.03f64, 0.3, 3.0] {
        for (illum_name, illum) in [
            ("tsis_toa", &bio::solar as &dyn Fn(f64) -> f64),
            ("surface_sun60", &surface_sun),
        ] {
            let sun_rgb = bio::mat3(&bio::XYZ_TO_709, bio::xyz_of(illum));
            let xyz_spec = bio::xyz_of(|wl| bio::rrs_deep(wl, chl) * illum(wl));
            let three = |wls: [f64; 3]| {
                let rgb = [0, 1, 2].map(|c| bio::rrs_deep(wls[c], chl) * sun_rgb[c]);
                bio::mat3(&inv, rgb)
            };
            let up = bio::lut_sample(&lut, chl as f32);
            let inf = f32::INFINITY;
            let deep_lut = bio::upwelling_rrs_rgb(&up, inf, [0.0; 3], 1.0, 1.0);
            let lut_rgb = [0, 1, 2].map(|c| deep_lut[c] as f64 * sun_rgb[c]);
            let xyz_lut = bio::mat3(&inv, lut_rgb);
            let x680 = three([680.0, 550.0, 440.0]);
            let x630 = three([630.0, 550.0, 445.0]);
            // Shallow cases: 2, 5, 10, 20 m over a 0.3 albedo bottom, sun 30 deg, nadir view.
            let (sz, rho) = (30f64.to_radians(), 0.3);
            let mut shallow = Vec::new();
            for h in [2.0f64, 5.0, 10.0, 20.0] {
                let xyz_sh = bio::xyz_of(|wl| {
                    let (a, bb) = bio::iops(wl, chl);
                    bio::rrs_shallow_iops(a, bb, h, rho, sz, 0.0) * illum(wl)
                });
                let cos_sw = (1.0 - (sz.sin() / 1.34).powi(2)).sqrt() as f32;
                let sh = bio::upwelling_rrs_rgb(&up, h as f32, [rho as f32; 3], cos_sw, 1.0);
                let sh_lut = [0, 1, 2].map(|c| sh[c] as f64 * sun_rgb[c]);
                let sh_680 = [0, 1, 2].map(|c| {
                    let (a, bb) = bio::iops([680.0, 550.0, 440.0][c], chl);
                    bio::rrs_shallow_iops(a, bb, h, rho, sz, 0.0) * sun_rgb[c]
                });
                shallow.push(json!({"depth_m": h, "duv_3wl_680": bio::delta_uv(xyz_sh, bio::mat3(&inv, sh_680)),
                                "duv_band_lut": bio::delta_uv(xyz_sh, bio::mat3(&inv, sh_lut))}));
            }
            let spec_rgb = bio::mat3(&bio::XYZ_TO_709, xyz_spec);
            rows.push(json!({
                "chl": chl, "illuminant": illum_name,
                "spectral_uv": bio::uv_prime(xyz_spec), "spectral_rgb_over_sun_rgb": ([0, 1, 2].map(|c| spec_rgb[c] / sun_rgb[c])),
                "duv_3wl_680_550_440": bio::delta_uv(xyz_spec, x680),
                "duv_3wl_630_550_445": bio::delta_uv(xyz_spec, x630),
                "duv_band_lut": bio::delta_uv(xyz_spec, xyz_lut),
                "shallow_rho0.3": shallow,
                "luminance_ratio_3wl680_over_spectral": x680[1] / xyz_spec[1],
                "luminance_ratio_lut_over_spectral": xyz_lut[1] / xyz_spec[1],
            }));
        }
    }
    let swatches: Vec<Value> = (0..=16)
        .map(|i| {
            let chl = 10f64.powf(-2.0 + 0.25 * i as f64);
            let xyz = bio::xyz_of(|wl| bio::rrs_deep(wl, chl) * bio::solar(wl));
            let sun_y = bio::xyz_of(bio::solar)[1];
            json!({"chl": chl, "rgb_rel_sun_y": (bio::mat3(&bio::XYZ_TO_709, xyz).map(|c| c / sun_y)),
                   "rrs443": bio::rrs_deep(443.0, chl), "rrs555": bio::rrs_deep(555.0, chl), "rrs670": bio::rrs_deep(670.0, chl)})
        })
        .collect();
    emit(
        "colour",
        json!({"rows": rows, "swatches": swatches, "lut_len": bio::LUT_LEN}),
    );
}

fn ms_table() {
    let (n_mu, n_s2, lo, hi) = (33usize, 16usize, 0.001f64, 0.07f64);
    let (delta, moment) = compensation::build_table(n_mu, n_s2, lo, hi);
    let fmt = |v: &[f64]| {
        v.iter()
            .map(|x| format!("{x:.6e}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let src = format!(
        "// @generated by `ocean-bench ms-table` (stw_ocean::compensation::build_table). Do not edit by hand.\n\
         // D(mu, sigma2_iso) = slope-space albedo - single-scattering BRDF albedo, n = 1.3395.\n\
         #![allow(clippy::excessive_precision)]\n\
         pub const MS_N_MU: usize = {n_mu};\npub const MS_N_S2: usize = {n_s2};\n\
         pub const MS_S2_MIN: f64 = {lo:?};\npub const MS_S2_MAX: f64 = {hi:?};\n\
         pub const MS_DELTA: [f32; {}] = [{}];\npub const MS_MOMENT: [f32; {n_s2}] = [{}];\n",
        n_mu * n_s2,
        fmt(&delta),
        fmt(&moment)
    );
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/ms_table.rs");
    std::fs::write(path, src).unwrap();
    println!(
        "wrote {path}; max D {:.4}",
        delta.iter().cloned().fold(0.0, f64::max)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("glint") => glint(args.iter().any(|a| a == "--full")),
        Some("albedo") => albedo(),
        Some("nomad") => nomad(),
        Some("colour") => colour(),
        Some("ms-table") => ms_table(),
        _ => eprintln!("usage: ocean-bench glint [--full] | albedo | nomad | colour"),
    }
}
