//! GPU tests of passes `atmosphere.sky` and `atmosphere.composite` (atmosphere-0004).
//! Need a Vulkan device; run through `tools/gpu-lock --shared cargo test` (AGENTS.md).

use glam::{DMat4, DVec3};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_LUT, TRANSMITTANCE_LUT, read_lut, read_lut_layer};
use stw_atmosphere::model::{Luts, Model, dot, sky_radiance};
use stw_atmosphere::sky_pass::{COLOR_HDR, SharedSkyState, VIS_DEPTH, probe_sky, standalone_graph};
use stw_render_core::{
    ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, register_pass,
};

const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// The reference GPU, or llvmpipe with `STW_SOFTWARE=1` (no GPU lock needed).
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

/// A tilted local frame (up is not an axis), so the pass's basis code is exercised.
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

fn set_sun(sky: &SharedSkyState, el: f64, solar: [f64; 3], pre_exposure: f64) {
    let mut st = sky.lock().unwrap();
    st.frame.up = frame().0;
    st.frame.height_m = 1.0;
    st.frame.sun_dir = dir(el, 0.0);
    st.frame.solar_irradiance = solar;
    st.frame.pre_exposure = pre_exposure;
}

/// The shipping path (sky-view LUT, 32 samples per ray, f16, bilinear) against the CPU
/// f64 ray march (STEPS samples) through the same GPU LUTs. Daylight (sun 5 and 30 deg):
/// rms 0.5%, max 2.5%. Twilight (-4 deg) separately, rms 4%, max 15%: with the layered
/// profile (atmosphere-0006) the twilight sky is lit by the stratospheric aerosol, whose
/// top at 35 km is a step (OPAC, as in the reference), crossed by the edge of the earth's
/// shadow; 32 midpoint samples resolve such edges to 3% rms, 14% max (96 samples: 0.7%,
/// 6% against a 128-sample CPU march). The twilight error against MYSTIC fell from 19.5%
/// to 13.1% at the same time.
#[test]
fn sky_view_matches_cpu_ray_march() {
    sky_view_vs_cpu(AtmosphereParams::natural_present_slc());
}

/// The Valley View preset: band-averaged scattering (atmosphere-0014) must reach the GPU
/// sky-view LUT exactly as the CPU model has it, per channel (it changes colour, not luminance).
#[test]
fn sky_view_matches_cpu_ray_march_clean_summer_band() {
    sky_view_vs_cpu(AtmosphereParams::natural_present_slc_clean_summer());
}

fn sky_view_vs_cpu(p: AtmosphereParams) {
    const STEPS: usize = 1024;
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let (mut g, sky) = standalone_graph(&gpu, p, 16, 16);
    let m = Model::new(&p);
    let mut stats = Vec::new();
    for el in [-4.0, 5.0, 30.0] {
        let mut worst = (0.0f64, 0.0, 0.0, 0.0);
        let mut worst_br = 0.0f64;
        let mut sum2 = 0.0;
        let mut n = 0usize;
        set_sun(&sky, el, [1.0; 3], if el < 0.0 { 1e3 } else { 10.0 });
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let luts = Luts {
            transmittance: read_lut(&gpu, g.resources().texture(TRANSMITTANCE_LUT)),
            multiscatter: read_lut(&gpu, g.resources().texture(MULTISCATTER_LUT)),
            multiscatter_albedo: read_lut_layer(&gpu, g.resources().texture(MULTISCATTER_LUT), 1),
        };
        let mut dirs = Vec::new();
        let mut local = Vec::new();
        for z in (0..=17).map(|i| i as f64 * 5.0 + 1.0) {
            for a in (0..=12).map(|i| i as f64 * 15.0) {
                let d = dir(90.0 - z, a);
                dirs.push([d.x as f32, d.y as f32, d.z as f32, 0.0]);
                let (zr, ar) = (z.to_radians(), a.to_radians());
                local.push([zr.sin() * ar.cos(), zr.sin() * ar.sin(), zr.cos()]);
            }
        }
        let got = probe_sky(&gpu, &g, &sky, &dirs);
        let er = f64::to_radians(el);
        let sun = [er.cos(), 0.0, er.sin()];
        for (k, v) in local.iter().enumerate() {
            let c = sky_radiance(&m, &luts, [0.0, 0.0, m.bottom + 1.0], *v, sun, STEPS);
            let (yc, yg) = ((0..3).map(|i| c[i] * LUMA[i]).sum::<f64>(), (0..3).map(|i| got[k][i] as f64 * LUMA[i]).sum::<f64>());
            let e = (yg - yc) / yc;
            // chromaticity: blue over red, GPU vs CPU
            let br = (got[k][2] as f64 / got[k][0] as f64) / (c[2] / c[0]) - 1.0;
            if el > 0.0 {
                worst_br = worst_br.max(br.abs());
            }
            sum2 += e * e;
            n += 1;
            if e.abs() > worst.0.abs() {
                worst = (e, el, v[2].acos().to_degrees(), dot(*v, sun));
            }
        }
        stats.push((el, (sum2 / n as f64).sqrt(), worst, worst_br));
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    let day: Vec<_> = stats.iter().filter(|s| s.0 > 0.0).collect();
    let rms = (day.iter().map(|s| s.1 * s.1).sum::<f64>() / day.len() as f64).sqrt();
    let worst = day.iter().map(|s| s.2).fold((0.0f64, 0.0, 0.0, 0.0), |a, b| if b.0.abs() > a.0.abs() { b } else { a });
    let tw = stats.iter().find(|s| s.0 < 0.0).unwrap();
    let per: Vec<_> =
        stats.iter().map(|s| serde_json::json!({"sun_el": s.0, "lum_rel_rms": s.1, "max": s.2.0, "vza": s.2.2, "blue_over_red_max": s.3})).collect();
    println!("{}", serde_json::json!({"sky_view_vs_cpu": {"preset_version": p.version, "cpu_steps": STEPS, "daylight_rms": rms, "per_sun": per}}));
    let br = day.iter().map(|s| s.3).fold(0.0f64, f64::max);
    assert!(br < 0.02, "sky-view LUT vs CPU ray march: daylight blue/red max {br}");
    assert!(rms < 0.005, "sky-view LUT vs CPU ray march: daylight luminance rms {rms}");
    assert!(worst.0.abs() < 0.025, "sky-view LUT vs CPU ray march: daylight max {worst:?}");
    assert!(tw.1 < 0.04 && tw.2.0.abs() < 0.15, "sky-view LUT vs CPU ray march: twilight {tw:?}");
}

/// Raster pass that only clears `color.hdr` and `vis.depth` (stand-in for the scene).
struct Clear {
    color: &'static [ColorTarget],
    depth: f32,
}

impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "test.clear",
            kind: PassKind::Raster(RasterTargets {
                color: self.color,
                depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(self.depth) }),
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 0,
        }
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

const MARKER: [f64; 4] = [3.0, 2.0, 1.0, 1.0];
const CLEAR_COLOR: &[ColorTarget] =
    &[ColorTarget { id: COLOR_HDR, clear: Some(wgpu::Color { r: MARKER[0], g: MARKER[1], b: MARKER[2], a: MARKER[3] }) }];

fn composite_frame(depth: f32) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, f32) {
    let gpu = ctx();
    let (w, h) = (160u32, 90u32);
    let (mut g, sky): (FrameGraph, _) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), w, h);
    register_pass(&mut g, Box::new(Clear { color: CLEAR_COLOR, depth }));
    let pre = 0.02;
    set_sun(&sky, 20.0, [400.0, 450.0, 500.0], pre);
    let (up, _, _) = frame();
    let fwd = dir(15.0, 30.0);
    let vp = DMat4::perspective_infinite_reverse_rh(70f64.to_radians(), w as f64 / h as f64, 0.1) * DMat4::look_to_rh(DVec3::ZERO, fwd, up);
    {
        let mut st = sky.lock().unwrap();
        st.frame.view_proj = vp;
        st.frame.width = w;
        st.frame.height = h;
    }
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let img = read_lut(&gpu, g.resources().texture(COLOR_HDR));
    // Directions of every 7th pixel centre, as the composite computes them.
    let inv = vp.inverse();
    let mut dirs = Vec::new();
    let mut px = Vec::new();
    for i in (0..(w * h) as usize).step_by(7) {
        let (x, y) = ((i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5);
        let ndc = glam::DVec4::new(x / w as f64 * 2.0 - 1.0, 1.0 - y / h as f64 * 2.0, 1.0, 1.0);
        let p = inv * ndc;
        let d = (p.truncate() / p.w).normalize();
        dirs.push([d.x as f32, d.y as f32, d.z as f32, 0.0]);
        px.push(img.data[i]);
    }
    let probe = probe_sky(&gpu, &g, &sky, &dirs);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    (px, probe, pre as f32)
}

/// Sky pixels hold sky_radiance(dir) x pre_exposure (f16 output).
#[test]
fn composite_writes_sky_radiance_times_pre_exposure() {
    if skip_gpu() {
        return;
    }
    let (px, probe, pre) = composite_frame(0.0);

    let mut worst = 0.0f32;
    for (a, b) in px.iter().zip(&probe) {
        for c in 0..3 {
            let want = b[c] * pre;
            worst = worst.max((a[c] - want).abs() / want.abs().max(1e-6));
        }
    }
    println!("{{\"composite_vs_probe_max_rel\": {worst}}}");
    assert!(worst < 2e-3, "composite vs sky_radiance: {worst}");
}

/// Geometry pixels (reversed-Z depth > 0) keep their alpha, and at depth 0.5 (0.2 m away)
/// their color within one fp16 step (color.hdr): aerial perspective over 0.2 m is negligible.
/// tests/aerial.rs checks it at distance.
#[test]
fn composite_keeps_near_geometry_pixels() {
    if skip_gpu() {
        return;
    }
    let (px, _, _) = composite_frame(0.5);
    for p in px {
        assert_eq!(p[3] as f64, MARKER[3], "alpha changed: {p:?}");
        for c in 0..3 {
            assert!((p[c] as f64 - MARKER[c]).abs() <= 1e-3 * MARKER[c], "geometry pixel changed: {p:?}");
        }
    }
}

/// `atmosphere.sky_radiance_rmse` through the shipping path against the committed
/// libRadtran DISORT tables (`sky-dome-slc`, sun 5, 15, 30, 60 deg): the gate of
/// atmosphere-0004. compare.py reports the same numbers with more detail.
#[test]
fn sky_radiance_rmse_gate() {
    let refp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/refs/public/atmosphere/sky_dome_slc.json");
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(refp).unwrap()).unwrap();
    let f = |v: &serde_json::Value| -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    let (vza, raz, sun) = (f(&r["meta"]["vza_deg"]), f(&r["meta"]["raz_deg"]), f(&r["meta"]["solar_toa_rgb_w_m2"]));
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let (mut g, sky) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), 16, 16);
    let uv = |c: [f64; 3]| {
        let x = 0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2];
        let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let z = 0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2];
        let d = x + 15.0 * y + 3.0 * z;
        (4.0 * x / d, 9.0 * y / d)
    };
    let (mut mse, mut duv, mut nel) = (0.0, 0.0, 0.0);
    for el in [5.0, 15.0, 30.0, 60.0] {
        set_sun(&sky, el, [sun[0], sun[1], sun[2]], 0.01);
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let dirs: Vec<[f32; 4]> = vza
            .iter()
            .flat_map(|&z| raz.iter().map(move |&a| (z, a)))
            .map(|(z, a)| {
                let d = dir(90.0 - z, a);
                [d.x as f32, d.y as f32, d.z as f32, 0.0]
            })
            .collect();
        let got = probe_sky(&gpu, &g, &sky, &dirs);
        let grid = &r["dome"][format!("{el}")]["disort"]["rgb"];
        let (mut s2, mut sduv, mut n) = (0.0, 0.0, 0.0);
        for (i, _) in vza.iter().enumerate() {
            for (j, _) in raz.iter().enumerate() {
                let rf: Vec<f64> = f(&grid[i][j]);
                let e = got[i * raz.len() + j];
                let eg = [e[0] as f64, e[1] as f64, e[2] as f64];
                let (yr, ye) = ((0..3).map(|c| rf[c] * LUMA[c]).sum::<f64>(), (0..3).map(|c| eg[c] * LUMA[c]).sum::<f64>());
                s2 += ((ye - yr) / yr).powi(2);
                let (a, b) = (uv(eg), uv([rf[0], rf[1], rf[2]]));
                sduv += ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                n += 1.0;
            }
        }
        mse += s2 / n;
        duv += sduv / n;
        nel += 1.0;
    }
    let (rmse, duv) = ((mse / nel).sqrt(), duv / nel);
    println!("{{\"atmosphere.sky_radiance_rmse\": {{\"lum_rel_rmse\": {rmse}, \"duv_mean\": {duv}}}}}");
    assert!(rmse <= 0.10, "sky luminance RMSE {rmse} > 10%");
    assert!(duv <= 0.01, "sky chromaticity {duv} > 0.01");
}
