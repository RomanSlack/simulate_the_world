//! GPU tests of the sky above the modelled atmosphere (atmosphere-0006): the per-pixel
//! march `sky_march_scaled` that replaces the sky-view LUT above 100 km, against the
//! libRadtran MYSTIC limb (`atmosphere.limb_profile_err`), against the CPU f64 march, at
//! the 100 km switch (`atmosphere.lut_switch_delta`), and space being black. Need a Vulkan
//! device; run through `tools/gpu-lock --shared cargo test`, or `STW_SOFTWARE=1`.

use glam::DVec3;
use rayon::prelude::*;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_LUT, TRANSMITTANCE_LUT, read_lut, read_lut_layer};
use stw_atmosphere::model::{Luts, Model, sky_radiance};
use stw_atmosphere::sky_pass::{ORBIT_SKY_STEPS, SharedSkyState, probe_sky, standalone_graph};
use stw_render_core::{FrameGraph, GpuContext};

const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn ctx() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
}

/// `STW_SKIP_GPU=1` keeps the tests off the GPU; with `STW_SOFTWARE=1` they run on llvmpipe all the same.
fn skip_gpu() -> bool {
    use std::io::Write;
    let on = |k| std::env::var(k).is_ok_and(|v| v == "1");
    let skip = on("STW_SKIP_GPU") && !on("STW_SOFTWARE");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

fn luma(c: [f64; 3]) -> f64 {
    c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2]
}

fn f64s(v: &serde_json::Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

fn v3(v: &serde_json::Value) -> DVec3 {
    let a = f64s(v);
    DVec3::new(a[0], a[1], a[2])
}

fn limb_ref() -> serde_json::Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/refs/public/atmosphere/limb_400km.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// Sets the frame: camera on the +z axis of the sphere (as the MYSTIC geometry), height
/// above the ground, sun, TOA irradiance; runs one frame.
fn run(gpu: &GpuContext, g: &mut FrameGraph, sky: &SharedSkyState, height_m: f64, sun: DVec3, solar: [f64; 3]) {
    {
        let mut st = sky.lock().unwrap();
        st.frame.up = DVec3::Z;
        st.frame.height_m = height_m;
        st.frame.sun_dir = sun;
        st.frame.solar_irradiance = solar;
        st.frame.pre_exposure = 1.0;
    }
    g.run_frame(gpu).unwrap();
    g.finish(gpu);
}

fn probe(gpu: &GpuContext, g: &FrameGraph, sky: &SharedSkyState, dirs: &[DVec3]) -> Vec<[f64; 3]> {
    let q: Vec<[f32; 4]> = dirs.iter().map(|d| [d.x as f32, d.y as f32, d.z as f32, 0.0]).collect();
    probe_sky(gpu, g, sky, &q).iter().map(|v| [v[0] as f64, v[1] as f64, v[2] as f64]).collect()
}

/// Acceptance (atmosphere-0006): the limb from 400 km against libRadtran MYSTIC (spherical
/// geometry, 1e6 photons per wavelength, 81 wavelengths): relative RMSE of luminance along a
/// vertical cut through the limb, tangent heights 0 to 60 km, <= 20%. Through the shipping
/// path: `sky_radiance(dir)` with the camera above the atmosphere (`sky_march_scaled`).
/// Also prints the cut with the single-exponential profiles (`natural_present_slc_exponential`,
/// the model before atmosphere-0006), not gated, for the before/after figure.
#[test]
fn limb_profile_err_gate() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let layered = AtmosphereParams::natural_present_sea_level();
    let exponential = AtmosphereParams { bottom_radius_m: 6_370_000.0, ground_altitude_m: 0.0, ..AtmosphereParams::natural_present_slc_exponential() };
    let mut gate = 0.0;
    for (name, p) in [("layered", layered), ("exponential", exponential)] {
        let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
        let r = limb_ref();
        let solar = f64s(&r["meta"]["solar_toa_rgb_w_m2"]);
        let rows = r["limb"].as_array().unwrap();
        let geo = &rows[0]["geometry"];
        let cam_m = v3(&geo["camera_km"]) * 1e3;
        // MYSTIC's sphere is 6,370 km: the engine's sea-level sphere is the same.
        let height = cam_m.length() - p.bottom_radius_m as f64;
        assert!((height - 400e3).abs() < 1.0, "{height}");
        run(&gpu, &mut g, &sky, height, v3(&geo["sun"]), [solar[0], solar[1], solar[2]]);
        let dirs: Vec<DVec3> = rows.iter().map(|e| v3(&e["geometry"]["dir"])).collect();
        let got = probe(&gpu, &g, &sky, &dirs);
        let mut rel = Vec::new();
        let mut sum2 = [0.0f64; 2];
        let mut n = [0usize; 2];
        for (e, l) in rows.iter().zip(&got) {
            let h = e["tangent_km"].as_f64().unwrap();
            let y_ref = e["Y"].as_f64().unwrap();
            let y = luma(*l);
            let d = (y - y_ref) / y_ref;
            rel.push(serde_json::json!({"tangent_km": h, "engine_Y": y, "mystic_Y": y_ref, "rel": d}));
            for (k, top) in [60.0, 88.0].iter().enumerate() {
                if h <= *top {
                    sum2[k] += d * d;
                    n[k] += 1;
                }
            }
        }
        let rmse = [(sum2[0] / n[0] as f64).sqrt(), (sum2[1] / n[1] as f64).sqrt()];
        println!("{}", serde_json::json!({"metric": "atmosphere.limb_profile_err", "profile": name, "lum_rel_rmse_0_60km": rmse[0],
            "lum_rel_rmse_0_88km": rmse[1], "cut": rel, "adapter": gpu.adapter_info.name}));
        assert!(gpu.take_errors().is_empty());
        if name == "layered" {
            gate = rmse[0];
        }
    }
    assert!(gate <= 0.20, "limb luminance RMSE 0 to 60 km {gate:.3}");
}

/// The GPU march (`ORBIT_SKY_STEPS` segments, f32) against the CPU f64 march (4,096
/// samples) through the same GPU LUTs, from 400 km: limb rays at tangent heights 0 to 80
/// km in four azimuths from the sun and rays down to the ground. Luminance within 2%
/// where the radiance is above 1e-3 of the brightest, except for tangent heights 25 to
/// 35 km, within 6%: OPAC's stratospheric aerosol ends abruptly at 35 km (as in the
/// MYSTIC reference), a discontinuity the midpoint segments resolve only to O(segment):
/// 20% at 16 segments, 5% at 24 to 64, 2.3% at 96 (atmosphere-0006, experiments.jsonl).
/// Other segment counts are reported.
#[test]
fn orbit_march_matches_cpu() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_sea_level();
    let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
    let m = Model::new(&p);
    let height = 400e3;
    let sun_el = 20f64.to_radians();
    let sun = DVec3::new(sun_el.cos(), 0.0, sun_el.sin());
    run(&gpu, &mut g, &sky, height, sun, [1.0; 3]);
    let luts = Luts {
        transmittance: read_lut(&gpu, g.resources().texture(TRANSMITTANCE_LUT)),
        multiscatter: read_lut(&gpu, g.resources().texture(MULTISCATTER_LUT)),
        multiscatter_albedo: read_lut_layer(&gpu, g.resources().texture(MULTISCATTER_LUT), 1),
    };
    let rc = m.bottom + height;
    let mut dirs = Vec::new();
    let mut what = Vec::new();
    let mut tangent = Vec::new();
    for az in [0.0f64, 60.0, 120.0, 180.0] {
        let a = az.to_radians();
        let hz = DVec3::new(a.cos(), a.sin(), 0.0);
        for ht in [0.0, 2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 33.0, 40.0, 60.0, 80.0] {
            let s = (m.bottom + ht * 1e3) / rc;
            dirs.push(-DVec3::Z * (1.0 - s * s).sqrt() + hz * s);
            what.push(format!("az {az} tangent {ht} km"));
            tangent.push(Some(ht));
        }
        for nadir_deg in [0.0, 10.0, 15.0] {
            let n = f64::to_radians(nadir_deg);
            dirs.push(-DVec3::Z * n.cos() + hz * n.sin());
            what.push(format!("az {az} nadir {nadir_deg} deg"));
            tangent.push(None);
        }
    }
    let cpu: Vec<[f64; 3]> = dirs.iter().map(|d| sky_radiance(&m, &luts, [0.0, 0.0, rc], d.to_array(), sun.to_array(), 4096)).collect();
    let y_max = cpu.iter().map(|c| luma(*c)).fold(0.0, f64::max);
    let mut shipping = [0.0f64; 2];
    for steps in [16u32, 24, 32, 48, 64, 96] {
        sky.lock().unwrap().orbit_sky_steps = steps;
        run(&gpu, &mut g, &sky, height, sun, [1.0; 3]);
        let got = probe(&gpu, &g, &sky, &dirs);
        // [elsewhere, near the 35 km aerosol top]
        let mut worst = [(0.0f64, String::new()), (0.0f64, String::new())];
        let mut out = Vec::new();
        for (((gv, cv), w), ht) in got.iter().zip(&cpu).zip(&what).zip(&tangent) {
            let (yg, yc) = (luma(*gv), luma(*cv));
            let d = (yg - yc) / yc;
            out.push(serde_json::json!({"ray": w, "gpu_Y": yg, "cpu_Y": yc, "rel": d}));
            let k = usize::from(ht.is_some_and(|h| (25.0..=35.0).contains(&h)));
            if yc > 1e-3 * y_max && d.abs() > worst[k].0 {
                worst[k] = (d.abs(), w.clone());
            }
        }
        let ship = steps == ORBIT_SKY_STEPS;
        println!("{}", serde_json::json!({"test": "orbit_march_matches_cpu", "steps": steps, "shipping": ship,
            "worst_rel": worst[0].0, "worst_ray": worst[0].1, "worst_rel_25_35km": worst[1].0, "worst_ray_25_35km": worst[1].1,
            "rays": if ship { serde_json::json!(out) } else { serde_json::json!(null) }}));
        if ship {
            shipping = [worst[0].0, worst[1].0];
        }
    }
    assert!(gpu.take_errors().is_empty());
    assert!(shipping[0] <= 0.02 && shipping[1] <= 0.06, "GPU orbit march vs CPU at {ORBIT_SKY_STEPS} segments: {shipping:?}");
}

/// Acceptance (atmosphere-0006): `atmosphere.lut_switch_delta`, the radiance step when the
/// camera crosses the top of the atmosphere (100 km above sea level) and the sky moves from
/// the sky-view LUT to the per-pixel march. Camera 5 m under and 5 m over the top, 4,096
/// directions uniform on the sphere, sun at 30 and 5 deg. Gate: the mean luminance over the
/// directions that miss the ground (the sky pixels of the Dive, where terrain covers the
/// planet) steps by at most 1%. Reported: the same over the directions that hit the ground
/// (what `sky_radiance` returns there; the Dive draws terrain with aerial perspective,
/// which does not switch), and both sides against the CPU f64 march (1,024 samples).
#[test]
fn lut_switch_delta() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
    let m = Model::new(&p);
    let top_h = p.top_altitude_m as f64 - p.ground_altitude_m as f64;
    // Fibonacci sphere.
    let n = 4096;
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let dirs: Vec<DVec3> = (0..n)
        .map(|i| {
            let z = 1.0 - 2.0 * (i as f64 + 0.5) / n as f64;
            let r = (1.0 - z * z).sqrt();
            let a = golden * i as f64;
            DVec3::new(r * a.cos(), r * a.sin(), z)
        })
        .collect();
    let rc = m.bottom + top_h;
    let ground: Vec<bool> = dirs.iter().map(|d| m.distance_to_ground(rc, d.z).is_some()).collect();
    let mean = |v: &[f64], sel: bool| {
        let (s, k) = v.iter().zip(&ground).filter(|(_, g)| **g == sel).fold((0.0, 0usize), |a, (y, _)| (a.0 + y, a.1 + 1));
        s / k as f64
    };
    let mut worst: f64 = 0.0;
    let mut report = Vec::new();
    for el in [30.0f64, 5.0] {
        let e = el.to_radians();
        let sun = DVec3::new(e.cos(), 0.0, e.sin());
        let mut y = Vec::new();
        let mut luts = None;
        for dh in [-5.0, 5.0] {
            run(&gpu, &mut g, &sky, top_h + dh, sun, [1.0; 3]);
            y.push(probe(&gpu, &g, &sky, &dirs).iter().map(|c| luma(*c)).collect::<Vec<f64>>());
            luts.get_or_insert_with(|| Luts {
                transmittance: read_lut(&gpu, g.resources().texture(TRANSMITTANCE_LUT)),
                multiscatter: read_lut(&gpu, g.resources().texture(MULTISCATTER_LUT)),
                multiscatter_albedo: read_lut_layer(&gpu, g.resources().texture(MULTISCATTER_LUT), 1),
            });
        }
        let luts = luts.unwrap();
        let cpu: Vec<f64> = dirs.par_iter().map(|d| luma(sky_radiance(&m, &luts, [0.0, 0.0, rc], d.to_array(), sun.to_array(), 1024))).collect();
        let step_sky = (mean(&y[1], false) - mean(&y[0], false)) / mean(&y[0], false);
        let step_ground = (mean(&y[1], true) - mean(&y[0], true)) / mean(&y[0], true);
        let vs_cpu = |k: usize, sel: bool| (mean(&y[k], sel) - mean(&cpu, sel)) / mean(&cpu, sel);
        report.push(serde_json::json!({"sun_el": el, "mean_step_sky": step_sky, "mean_step_ground": step_ground,
            "lut_vs_cpu": {"sky": vs_cpu(0, false), "ground": vs_cpu(0, true)},
            "march_vs_cpu": {"sky": vs_cpu(1, false), "ground": vs_cpu(1, true)},
            "dirs_sky": ground.iter().filter(|g| !**g).count()}));
        worst = worst.max(step_sky.abs());
    }
    println!("{}", serde_json::json!({"metric": "atmosphere.lut_switch_delta", "worst_mean_step_sky": worst, "per_sun": report}));
    assert!(gpu.take_errors().is_empty());
    assert!(worst <= 0.01, "mean sky radiance step at the 100 km switch {worst:.4}");
}

/// From above the atmosphere, directions that miss the top shell see space: exactly 0.
#[test]
fn space_is_black() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
    run(&gpu, &mut g, &sky, 400e3, DVec3::new(0.6, 0.0, 0.8), [1.0; 3]);
    let rc = p.bottom_radius_m as f64 + 400e3;
    let s_top = p.top_radius_m() / rc;
    // Just above the top shell's tangent, straight up, and sideways.
    // Elevation of the ray that grazes the top shell (negative: below the horizontal).
    let el_top = s_top.asin().to_degrees() - 90.0;
    let dirs: Vec<DVec3> = [el_top + 0.01, 0.0, 45.0, 90.0]
        .iter()
        .map(|el: &f64| {
            let e = el.to_radians();
            DVec3::new(e.cos(), 0.0, e.sin())
        })
        .collect();
    let got = probe(&gpu, &g, &sky, &dirs);
    assert!(gpu.take_errors().is_empty());
    for (d, l) in dirs.iter().zip(&got) {
        assert_eq!(*l, [0.0; 3], "{d:?}");
    }
    // And a ray into the shell is not.
    let inside = probe(&gpu, &g, &sky, &[DVec3::new(0.2, 0.0, -1.0).normalize()]);
    assert!(luma(inside[0]) > 0.0);
}
