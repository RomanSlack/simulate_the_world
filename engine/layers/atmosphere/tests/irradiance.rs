//! GPU tests of the lighting outputs (atmosphere-0007): `atmosphere.sky_sh9`,
//! `sky_irradiance(n)` and `sun_radiance(pos)`, called through the consumer descriptor set
//! exactly as lighting-gi and clouds will. Need a Vulkan device; run through
//! `tools/gpu-lock --shared cargo test` (AGENTS.md), or `STW_SOFTWARE=1` for llvmpipe.

use glam::DVec3;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::sky_pass::{ConsumerQuery, SharedSkyState, probe_consumer, read_sky_sh9, standalone_graph};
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

/// A tilted local frame (up is not an axis), so the basis code is exercised.
fn frame() -> (DVec3, DVec3, DVec3) {
    let up = DVec3::new(0.3, -0.5, 0.8).normalize();
    let east = up.cross(DVec3::Z).normalize();
    (up, east, up.cross(east))
}

fn dir(el: f64, az: f64) -> DVec3 {
    let (up, east, north) = frame();
    let (e, a) = (el.to_radians(), az.to_radians());
    (east * a.sin() + north * a.cos()) * e.cos() + up * e.sin()
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn luma(c: [f64; 3]) -> f64 {
    (0..3).map(|i| c[i] * LUMA[i]).sum()
}

fn run(gpu: &GpuContext, g: &mut FrameGraph, sky: &SharedSkyState, el: f64, solar: [f64; 3], height_m: f64) {
    {
        let mut st = sky.lock().unwrap();
        st.frame.up = frame().0;
        st.frame.height_m = height_m;
        st.frame.sun_dir = dir(el, 40.0);
        st.frame.solar_irradiance = solar;
        st.frame.pre_exposure = if el < 0.0 { 1.0 } else { 0.01 };
    }
    g.run_frame(gpu).unwrap();
    g.finish(gpu);
}

/// Equal-area quadrature of `sky_radiance` (the shipping lookup, probed on the GPU) over
/// the sphere: SH9 projection and the exact cosine-weighted irradiance on `normals`.
fn quadrature(gpu: &GpuContext, g: &FrameGraph, normals: &[DVec3]) -> ([[f64; 3]; 9], Vec<[f64; 3]>) {
    let (nz, nphi) = (512usize, 1024usize);
    let mut dirs = Vec::with_capacity(nz * nphi);
    let mut q = Vec::with_capacity(nz * nphi);
    let (up, east, north) = frame();
    for i in 0..nz {
        let z = 1.0 - 2.0 * (i as f64 + 0.5) / nz as f64;
        let s = (1.0 - z * z).max(0.0).sqrt();
        for j in 0..nphi {
            let phi = 2.0 * std::f64::consts::PI * (j as f64 + 0.5) / nphi as f64;
            let d = east * (s * phi.cos()) + north * (s * phi.sin()) + up * z;
            dirs.push(d);
            q.push(ConsumerQuery::SkyRadiance(f3(d)));
        }
    }
    let l = probe_consumer(gpu, g, &q);
    let dw = 4.0 * std::f64::consts::PI / (nz * nphi) as f64;
    let mut sh = [[0.0; 3]; 9];
    let mut e = vec![[0.0; 3]; normals.len()];
    for (d, v) in dirs.iter().zip(&l) {
        let b = stw_atmosphere::sh9::basis([d.x, d.y, d.z]);
        for k in 0..9 {
            for c in 0..3 {
                sh[k][c] += v[c] as f64 * b[k] * dw;
            }
        }
        for (n, en) in normals.iter().zip(e.iter_mut()) {
            let cosn = d.dot(*n).max(0.0);
            for c in 0..3 {
                en[c] += v[c] as f64 * cosn * dw;
            }
        }
    }
    (sh, e)
}

/// `atmosphere.sky_sh9` is the SH9 projection of the sky the composite draws (fine
/// quadrature of `sky_radiance`), and `sky_irradiance(n)` is the SH9 irradiance of those
/// coefficients. Also prints SH9's truncation error against the exact irradiance of the
/// same sky: 2 to 6% high for E(up) (the clamped cosine's l >= 4 bands, lost on a sky
/// brightest near the horizon); that is the format's limit, not asserted tightly.
#[test]
fn sky_sh9_matches_quadrature() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let (mut g, sky) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), 16, 16);
    let normals: Vec<DVec3> = [(90.0, 0.0), (-90.0, 0.0), (0.0, 40.0), (0.0, 220.0), (45.0, 130.0), (30.0, 40.0)]
        .iter()
        .map(|&(el, az)| dir(el, az))
        .collect();
    let mut out = Vec::new();
    for el in [-4.0, 5.0, 15.0, 30.0, 60.0] {
        run(&gpu, &mut g, &sky, el, [1.0; 3], 1.0);
        let sh = read_sky_sh9(&gpu, &g);
        let (sh_ref, e_ref) = quadrature(&gpu, &g, &normals);
        // Coefficient error relative to the DC term (luminance).
        let dc = luma(sh_ref[0]);
        let coef_err = (0..9).map(|k| ((luma(sh[k].map(|v| v as f64)) - luma(sh_ref[k])) / dc).abs()).fold(0.0, f64::max);
        let q: Vec<ConsumerQuery> = normals.iter().map(|n| ConsumerQuery::SkyIrradiance(f3(*n))).collect();
        let e = probe_consumer(&gpu, &g, &q);
        let e_up_ref = luma(e_ref[0]);
        let sh_ref32 = sh_ref.map(|c| c.map(|v| v as f32));
        let impl_err: Vec<f64> = e
            .iter()
            .zip(&normals)
            .map(|(a, n)| (luma(a.map(|v| v as f64)) - luma(stw_atmosphere::sh9::irradiance(&sh_ref32, n.to_array()))) / e_up_ref)
            .collect();
        let trunc: Vec<f64> = e.iter().zip(&e_ref).map(|(a, b)| (luma(a.map(|v| v as f64)) - luma(*b)) / e_up_ref).collect();
        println!(
            "{{\"sun_el\": {el}, \"sh9_coef_err_rel_dc\": {coef_err:.5}, \"irr_vs_sh9_of_quadrature\": {impl_err:?}, \"sh9_truncation_rel_e_up\": {trunc:?}, \"e_up_exact\": {e_up_ref:.5}, \"e_down_exact\": {:.5}}}",
            luma(e_ref[1])
        );
        out.push((el, coef_err, impl_err, trunc));
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    for (el, coef, e, trunc) in out {
        assert!(coef < 0.01, "sun {el}: SH9 coefficients vs quadrature {coef}");
        let worst = e.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        assert!(worst < 0.01, "sun {el}: sky_irradiance vs SH9 of the quadrature {e:?}");
        // Truncation bound measured 2026-12-11: 5.9% at sun 5 deg.
        assert!(trunc[0].abs() < 0.08, "sun {el}: sky_irradiance(up) vs exact {}", trunc[0]);
    }
}

/// `atmosphere.ground_irradiance_err` through the shipping functions: direct
/// (`sun_radiance` at the camera x cos sun zenith) plus diffuse (`sky_irradiance(up)`)
/// horizontal irradiance against libRadtran DISORT `edir + edn` (sky-dome-slc, the
/// reference's own solar spectrum), luminance, sun 15, 30, 60 deg: gate 5%.
#[test]
fn ground_irradiance_err_gate() {
    let refp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/refs/public/atmosphere/sky_dome_slc.json");
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(refp).unwrap()).unwrap();
    let f = |v: &serde_json::Value| -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    let sun = f(&r["meta"]["solar_toa_rgb_w_m2"]);
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let (mut g, sky) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), 16, 16);
    let (up, _, _) = frame();
    let mut worst: f64 = 0.0;
    for el in [5.0, 15.0, 30.0, 60.0] {
        run(&gpu, &mut g, &sky, el, [sun[0], sun[1], sun[2]], 1.0);
        let v = probe_consumer(&gpu, &g, &[ConsumerQuery::SunRadiance([0.0; 3]), ConsumerQuery::SkyIrradiance(f3(up))]);
        let mu = f64::to_radians(el).sin();
        let edir: [f64; 3] = std::array::from_fn(|c| v[0][c] as f64 * mu);
        let edn: [f64; 3] = std::array::from_fn(|c| v[1][c] as f64);
        let d = &r["dome"][format!("{el}")]["disort"];
        let (rdir, rdn) = (f(&d["edir_rgb"]), f(&d["edn_rgb"]));
        let tot: [f64; 3] = std::array::from_fn(|c| edir[c] + edn[c]);
        let rtot: [f64; 3] = std::array::from_fn(|c| rdir[c] + rdn[c]);
        let err = (luma(tot) - luma(rtot)) / luma(rtot);
        let rgb: Vec<f64> = (0..3).map(|c| (tot[c] - rtot[c]) / rtot[c]).collect();
        let dir_err = (luma(edir) - luma([rdir[0], rdir[1], rdir[2]])) / luma([rdir[0], rdir[1], rdir[2]]);
        let dn_err = (luma(edn) - luma([rdn[0], rdn[1], rdn[2]])) / luma([rdn[0], rdn[1], rdn[2]]);
        println!(
            "{{\"sun_el\": {el}, \"total_lum_rel_err\": {err:.5}, \"total_rgb_rel_err\": {rgb:?}, \"direct_lum_rel_err\": {dir_err:.5}, \"diffuse_lum_rel_err\": {dn_err:.5}, \"engine_edn_rgb\": {edn:?}, \"ref_edn_rgb\": {rdn:?}}}"
        );
        if el >= 15.0 {
            worst = worst.max(err.abs());
        }
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    println!("{{\"atmosphere.ground_irradiance_err\": {worst:.5}}}");
    assert!(worst <= 0.05, "ground irradiance error {worst} > 5%");
}

/// SplitMix64.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `sun_radiance(pos)` at points around the camera (up to 300 km away and 0 to 400 km
/// high) against the CPU integrator `sun_irradiance_mono_at` (10,000 Simpson steps; the LUT is
/// monochromatic, the band-integrated `sun_irradiance_at` is CPU only, atmosphere-0016).
#[test]
fn sun_radiance_matches_cpu_integrator() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
    let (up, east, north) = frame();
    let solar = [400.0f32, 450.0, 500.0];
    let mut rng = Rng(20261211);
    let (mut worst, mut n, mut zeros_ok) = (0.0f64, 0usize, true);
    let mut errs = Vec::new();
    for (el, cam_h) in [(5.0, 1.7), (15.0, 1.7), (60.0, 1.7), (2.0, 3_000.0), (30.0, 40_000.0), (10.0, 400_000.0)] {
        run(&gpu, &mut g, &sky, el, solar.map(|v| v as f64), cam_h);
        let sun_dir = dir(el, 40.0);
        let mut q = Vec::new();
        let mut cpu = Vec::new();
        for _ in 0..200 {
            let (az, dist) = (rng.next() * std::f64::consts::TAU, 300e3 * rng.next() * rng.next());
            let h = 400e3 * rng.next().powi(3);
            let rel = (east * az.cos() + north * az.sin()) * dist + up * (h - cam_h);
            q.push(ConsumerQuery::SunRadiance(f3(rel)));
            let centre = up * (p.bottom_radius_m as f64 + cam_h) + rel;
            cpu.push(stw_atmosphere::model::sun_irradiance_mono_at(centre.to_array(), sun_dir.to_array(), solar, &p));
        }
        let got = probe_consumer(&gpu, &g, &q);
        for (a, b) in got.iter().zip(&cpu) {
            for c in 0..3 {
                let want = b[c] as f64;
                if want < 1e-3 * solar[c] as f64 {
                    // Below 1e-3 of TOA (grazing or hidden sun): absolute check only.
                    zeros_ok &= (a[c] as f64 - want).abs() < 2e-3 * solar[c] as f64;
                    continue;
                }
                let e = (a[c] as f64 - want) / want;
                worst = worst.max(e.abs());
                errs.push(e.abs());
                n += 1;
            }
        }
    }
    errs.sort_by(f64::total_cmp);
    let p99 = errs[(errs.len() as f64 * 0.99) as usize];
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    println!("{{\"sun_radiance_vs_cpu\": {{\"max_rel\": {worst:.5}, \"p99_rel\": {p99:.5}, \"n\": {n}}}}}");
    assert!(zeros_ok, "sun_radiance: grazing or hidden sun not near zero");
    assert!(worst < 0.01, "sun_radiance vs CPU integrator: max relative error {worst}");
}

/// How far `up` may turn before a cached ground sun is stale (apps/stw `ground_irradiance`):
/// 1e-3 rad is 6.4 km of flight, which moves a 1 deg sun by 0.057 deg.
#[test]
fn low_sun_changes_visibly_over_a_milliradian() {
    let p = stw_atmosphere::AtmosphereParams::natural_present_slc();
    let at = |el_deg: f64| {
        let e = el_deg.to_radians();
        stw_atmosphere::sun_by_height([0.0, 0.0, 1.0], [e.cos(), 0.0, e.sin()], [1.0; 3], &p, 250.0, 1)[0]
    };
    for el in [0.6, 1.0, 2.0] {
        let step = |rad: f64| -> f32 {
            let (a, b) = (at(el), at(el + rad.to_degrees()));
            (0..3).map(|c| (b[c] / a[c] - 1.0).abs()).fold(0.0, f32::max)
        };
        println!("sun {el} deg: largest channel change {:.3} over 1e-3 rad, {:.4} over 1e-4 rad", step(1e-3), step(1e-4));
        assert!(step(1e-4) < 0.02, "a pop at the 1e-4 rad cache tolerance, sun {el} deg");
    }
}
