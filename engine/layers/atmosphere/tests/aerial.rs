//! GPU tests of aerial perspective (atmosphere-0005): the froxel volumes, the per-pixel
//! march beyond 128 km and `atmosphere.composite`, against the CPU integrators. Need a
//! Vulkan device; run through `tools/gpu-lock --shared cargo test`, or `STW_SOFTWARE=1`.

use glam::{DMat4, DVec3, DVec4};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_LUT, TRANSMITTANCE_LUT, read_lut, read_lut_layer};
use stw_atmosphere::model::{Luts, Model, aerial_perspective};
use stw_atmosphere::sky_pass::{AP_PIXEL_STEPS, COLOR_HDR, ConsumerQuery, SharedSkyState, VIS_DEPTH, probe_consumer, standalone_graph};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, register_pass};

const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn ctx() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
}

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

const W: u32 = 160;
const H: u32 = 90;

/// Camera at `height_m`, looking at elevation `pitch` and azimuth 30 deg; sun at `sun_el`,
/// azimuth 200 deg. Returns the view-projection.
fn setup(sky: &SharedSkyState, height_m: f64, pitch: f64, sun_el: f64, pre: f64) -> DMat4 {
    let (up, _, _) = frame();
    let fwd = dir(pitch, 30.0);
    let vp = DMat4::perspective_infinite_reverse_rh(60f64.to_radians(), W as f64 / H as f64, 0.1) * DMat4::look_to_rh(DVec3::ZERO, fwd, up);
    let mut st = sky.lock().unwrap();
    st.frame.up = up;
    st.frame.height_m = height_m;
    st.frame.sun_dir = dir(sun_el, 200.0);
    st.frame.solar_irradiance = [1.0; 3];
    st.frame.pre_exposure = pre;
    st.frame.view_proj = vp;
    st.frame.width = W;
    st.frame.height = H;
    vp
}

fn cpu_luts(gpu: &GpuContext, g: &FrameGraph) -> Luts {
    Luts {
        transmittance: read_lut(gpu, g.resources().texture(TRANSMITTANCE_LUT)),
        multiscatter: read_lut(gpu, g.resources().texture(MULTISCATTER_LUT)),
        multiscatter_albedo: read_lut_layer(gpu, g.resources().texture(MULTISCATTER_LUT), 1),
    }
}

/// Screen uv of a camera-relative direction.
fn uv_of(vp: DMat4, d: DVec3) -> [f32; 2] {
    let c = vp * DVec4::new(d.x, d.y, d.z, 0.0);
    [((c.x / c.w) * 0.5 + 0.5) as f32, (0.5 - (c.y / c.w) * 0.5) as f32]
}

fn rel(a: [f32; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|c| (a[c] as f64 - b[c]) / b[c])
}

fn max_abs(v: [f64; 3]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

/// Acceptance (atmosphere-0005): horizontal transmittance at 20 km within 1% of the CPU
/// integrator (per channel), through `apply_aerial_perspective` at the pixel that looks
/// exactly horizontally. In-scatter checked against the CPU march (2,048 steps, same LUTs)
/// at 1 to 100 km.
#[test]
fn horizontal_aerial_perspective_vs_cpu() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    let h = 1.7;
    let vp = setup(&sky, h, 0.0, 20.0, 1.0);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let m = Model::new(&p);
    let luts = cpu_luts(&gpu, &g);
    let (up, _, _) = frame();
    let fwd = dir(0.0, 30.0);
    let sun = dir(20.0, 200.0);
    let uv = uv_of(vp, fwd);
    let mut worst_t20: f64 = 0.0;
    let mut worst_l: f64 = 0.0;
    for d_km in [1.0, 5.0, 20.0, 50.0, 100.0] {
        let pos = fwd * d_km * 1e3;
        let v = probe_consumer(&gpu, &g, &[ConsumerQuery::ApTransmittance { uv, pos: f3(pos) }, ConsumerQuery::ApInscatter { uv, pos: f3(pos) }]);
        let r0 = m.bottom + h;
        let t_cpu = m.optical_depth(r0, 0.0, d_km * 1e3, 10_000).map(|t| (-t).exp());
        let (l_cpu, t_march) = aerial_perspective(&m, &luts, (up * r0).to_array(), fwd.to_array(), sun.to_array(), d_km * 1e3, 2048);
        let et = rel(v[0], t_cpu);
        let el = rel(v[1], l_cpu);
        let lum = |c: [f64; 3]| (0..3).map(|i| c[i] * LUMA[i]).sum::<f64>();
        println!(
            "{{\"d_km\": {d_km}, \"T_gpu\": {:?}, \"T_cpu\": {t_cpu:?}, \"T_rel_err\": {et:?}, \"T_march_vs_integrator\": {:?}, \"L_rel_err\": {el:?}, \"L_lum_rel_err\": {:.5}}}",
            v[0],
            rel([t_march[0] as f32, t_march[1] as f32, t_march[2] as f32], t_cpu),
            (lum(v[1].map(|x| x as f64)) - lum(l_cpu)) / lum(l_cpu)
        );
        if d_km == 20.0 {
            worst_t20 = max_abs(et);
        }
        worst_l = worst_l.max(max_abs(el));
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    println!("{{\"atmosphere.ap_transmittance_err_20km\": {worst_t20:.5}, \"ap_inscatter_max_rel_1_100km\": {worst_l:.5}}}");
    assert!(worst_t20 <= 0.01, "horizontal transmittance at 20 km: {worst_t20}");
    assert!(worst_l <= 0.03, "in-scatter vs CPU: {worst_l}");
}

/// A black object at the end of the air is as bright as the sky the composite draws beside it
/// (ADR 0301): no line along a far, hazy crest. In-scatter (froxels, then the march) against
/// the sky-view LUT, from the valley floor.
#[test]
fn far_haze_meets_the_sky_at_the_skyline() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    let mut worst: f64 = 0.0;
    for sun_el in [5.0, 60.0] {
        let vp = setup(&sky, 1.7, 1.0, sun_el, 1.0);
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        for el in [0.3, 1.0, 2.0, 4.0] {
            for az in [5.0, 30.0, 55.0] {
                let d = dir(el, az);
                let pos = f3(d * 1.2e6);
                let v = probe_consumer(&gpu, &g, &[ConsumerQuery::ApInscatter { uv: uv_of(vp, d), pos }, ConsumerQuery::SkyRadiance(f3(d))]);
                let e = rel(v[0], v[1].map(|x| x as f64));
                println!("{{\"sun\": {sun_el}, \"el\": {el}, \"az\": {az}, \"haze_over_sky\": {e:.4?}}}");
                worst = worst.max(max_abs(e));
            }
        }
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    // Two approximations meet here (froxels 2 to 3% off the CPU march, sky-view LUT); 2.2% measured
    // at sun 5 deg on an RTX PRO 4500, 3.3% with the OPAC layer.
    assert!(worst <= 0.025, "far haze is {worst:.4} off the sky beside it");
}

/// Acceptance (atmosphere-0005): froxels and the per-pixel march agree at the 128 km seam
/// within 1% (the jump across it), from 10 km up looking 4 deg down. Both sides and the
/// march beyond (to 280 km) against the CPU march: transmittance (per pixel) within 1%,
/// in-scatter within 2% (froxel columns are interpolated across 1.9 deg).
#[test]
fn seam_at_128km() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    let h = 10_000.0;
    let vp = setup(&sky, h, -4.0, 25.0, 1.0);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let m = Model::new(&p);
    let luts = cpu_luts(&gpu, &g);
    let (up, _, _) = frame();
    let fwd = dir(-2.0, 30.0);
    let sun = dir(25.0, 200.0);
    let uv = uv_of(vp, fwd);
    let mut out = Vec::new();
    for d_km in [127.99, 128.01, 160.0, 200.0, 280.0] {
        let pos = fwd * d_km * 1e3;
        let v = probe_consumer(&gpu, &g, &[ConsumerQuery::ApTransmittance { uv, pos: f3(pos) }, ConsumerQuery::ApInscatter { uv, pos: f3(pos) }]);
        let (l_cpu, t_cpu) = aerial_perspective(&m, &luts, (up * (m.bottom + h)).to_array(), fwd.to_array(), sun.to_array(), d_km * 1e3, 4096);
        let (et, el) = (rel(v[0], t_cpu), rel(v[1], l_cpu));
        println!("{{\"d_km\": {d_km}, \"T\": {:?}, \"L\": {:?}, \"T_rel_err\": {et:?}, \"L_rel_err\": {el:?}}}", v[0], v[1]);
        out.push((d_km, v, et, el));
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    let (a, b) = (&out[0].1, &out[1].1);
    let jump_t = max_abs(std::array::from_fn(|c| (b[0][c] - a[0][c]) as f64 / a[0][c] as f64));
    let jump_l = max_abs(std::array::from_fn(|c| (b[1][c] - a[1][c]) as f64 / a[1][c] as f64));
    println!("{{\"seam_jump\": {{\"T\": {jump_t:.6}, \"L\": {jump_l:.6}}}}}");
    assert!(jump_t < 0.01 && jump_l < 0.01, "jump across the seam: T {jump_t}, L {jump_l}");
    for (d, _, et, el) in &out {
        assert!(max_abs(*et) < 0.01 && max_abs(*el) < 0.02, "at {d} km vs CPU: T {et:?}, L {el:?}");
    }
}

/// Raster pass that clears `color.hdr` to a marker and `vis.depth` to a constant.
struct Clear {
    color: &'static [ColorTarget],
    depth: f32,
}

impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "test.clear",
            kind: PassKind::Raster(RasterTargets { color: self.color, depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(self.depth) }) }),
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

/// Geometry pixels hold scene x transmittance + in-scatter x pre_exposure, equal to
/// `apply_aerial_perspective` at the same pixel: depth plane 20 km away (part of the
/// frame) and 300 km (beyond the froxels).
#[test]
fn composite_applies_aerial_perspective() {
    for view_z_km in [20.0, 300.0] {
        let gpu = ctx();
        let (mut g, sky) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), W, H);
        // Reversed-Z infinite: depth = near / view distance along the axis.
        register_pass(&mut g, Box::new(Clear { color: CLEAR_COLOR, depth: (0.1 / (view_z_km * 1e3)) as f32 }));
        let pre = 0.05;
        let vp = setup(&sky, 2_000.0, -1.0, 15.0, pre);
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let img = read_lut(&gpu, g.resources().texture(COLOR_HDR));
        let inv = vp.inverse();
        let depth = 0.1 / (view_z_km * 1e3);
        let (mut q, mut px) = (Vec::new(), Vec::new());
        for i in (0..(W * H) as usize).step_by(13) {
            let (x, y) = ((i as u32 % W) as f64 + 0.5, (i as u32 / W) as f64 + 0.5);
            let pw = inv * DVec4::new(x / W as f64 * 2.0 - 1.0, 1.0 - y / H as f64 * 2.0, depth, 1.0);
            let pos = pw.truncate() / pw.w;
            let uv = [(x / W as f64) as f32, (y / H as f64) as f32];
            q.push(ConsumerQuery::ApTransmittance { uv, pos: f3(pos) });
            q.push(ConsumerQuery::ApInscatter { uv, pos: f3(pos) });
            px.push(img.data[i]);
        }
        let v = probe_consumer(&gpu, &g, &q);
        let e = gpu.take_errors();
        assert!(e.is_empty(), "{e:?}");
        let mut worst = 0.0f64;
        for (k, p) in px.iter().enumerate() {
            let (t, l) = (v[2 * k], v[2 * k + 1]);
            for c in 0..3 {
                let want = MARKER[c] * t[c] as f64 + l[c] as f64 * pre;
                worst = worst.max((p[c] as f64 - want).abs() / want.abs().max(1e-6));
            }
        }
        println!("{{\"composite_vs_apply_aerial_perspective\": {{\"view_z_km\": {view_z_km}, \"max_rel\": {worst:.6}}}}}");
        assert!(worst < 3e-3, "composite vs apply_aerial_perspective at {view_z_km} km: {worst}");
    }
}

/// Downward views from camera heights 1 to 90 km at the ground (sphere) behind a froxel
/// column centre: in-scatter and transmittance against the CPU march (4,096 steps).
/// From above the aerosol layer the in-scatter piles up in the last few km before the
/// ground, shorter than the slice spacing there; this measures where the froxels stop
/// being enough: above 10 to 15 km the in-scatter comes from a per-pixel march.
#[test]
fn slant_views_vs_cpu() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    let m = Model::new(&p);
    let (up, _, _) = frame();
    let mut worst: f64 = 0.0;
    let mut rows = Vec::new();
    // Error against march length; asserted at the shipping AP_PIXEL_STEPS.
    for steps in [8, 12, 16] {
        sky.lock().unwrap().ap_pixel_steps = steps;
        let (mut worst_t, mut worst_l) = (0.0f64, 0.0f64);
        for h_km in [1.0, 3.0, 10.0, 12.5, 20.0, 40.0, 90.0] {
            for pitch in [-10.0, -30.0, -60.0, -85.0] {
                let vp = setup(&sky, h_km * 1e3, pitch, 35.0, 1.0);
                g.run_frame(&gpu).unwrap();
                g.finish(&gpu);
                let luts = cpu_luts(&gpu, &g);
                // Direction through a froxel column centre near the screen centre.
                let uv = [16.5f32 / 32.0, 16.5 / 32.0];
                let w = vp.inverse() * DVec4::new(uv[0] as f64 * 2.0 - 1.0, 1.0 - uv[1] as f64 * 2.0, 1.0, 1.0);
                let d = (w.truncate() / w.w).normalize();
                let r0 = m.bottom + h_km * 1e3;
                let mu = d.dot(up);
                let disc = r0 * r0 * mu * mu - (r0 * r0 - m.bottom * m.bottom);
                if mu >= 0.0 || disc < 0.0 {
                    continue;
                }
                let dist = -r0 * mu - disc.sqrt();
                let pos = d * dist;
                let v = probe_consumer(&gpu, &g, &[ConsumerQuery::ApTransmittance { uv, pos: f3(pos) }, ConsumerQuery::ApInscatter { uv, pos: f3(pos) }]);
                let sun = dir(35.0, 200.0);
                let (l_cpu, t_cpu) = aerial_perspective(&m, &luts, (up * r0).to_array(), d.to_array(), sun.to_array(), dist, 4096);
                let (et, el) = (rel(v[0], t_cpu), rel(v[1], l_cpu));
                println!("{{\"steps\": {steps}, \"h_km\": {h_km}, \"pitch\": {pitch}, \"dist_km\": {:.1}, \"T_rel_err\": {:.4}, \"L_rel_err\": {el:?}}}", dist * 1e-3, max_abs(et));
                worst_t = worst_t.max(max_abs(et));
                worst_l = worst_l.max(max_abs(el));
                if steps == AP_PIXEL_STEPS {
                    worst = worst.max(max_abs(el));
                    rows.push((h_km, pitch, max_abs(et), max_abs(el)));
                }
            }
        }
        println!("{{\"steps\": {steps}, \"slant_T_max_rel\": {worst_t:.4}, \"slant_L_max_rel\": {worst_l:.4}}}");
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    println!("{{\"slant_inscatter_max_rel\": {worst:.4}}}");
    for (h, pitch, et, el) in rows {
        assert!(et < 0.01, "T at {h} km, pitch {pitch}: {et}");
        assert!(el < 0.03, "L at {h} km, pitch {pitch}: {el}");
    }
}

/// In-scatter in front of geometry close to the sun (a ridge under a low sun): the aerosol
/// phase falls to a third within 1.5 deg of the sun, narrower than a froxel column (2.8 x
/// 1.9 deg here), so it must be applied per pixel, not interpolated between columns.
/// Positions sweep one column's width; reference: the CPU march (2,048 steps, same LUTs).
#[test]
fn near_sun_inscatter_vs_cpu() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    let h = 200.0;
    let sun_el = 4.0;
    let m = Model::new(&p);
    let (up, _, _) = frame();
    let sun = dir(sun_el, 200.0);
    let mut worst = (0.0f64, String::new());
    for yaw in [0.0, 0.7, 1.4, 2.1] {
        // `setup` with the camera turned to the sun: azimuth 200 deg + yaw.
        let vp = DMat4::perspective_infinite_reverse_rh(60f64.to_radians(), W as f64 / H as f64, 0.1) * DMat4::look_to_rh(DVec3::ZERO, dir(2.0, 200.0 + yaw), up);
        setup(&sky, h, 2.0, sun_el, 1.0);
        sky.lock().unwrap().frame.view_proj = vp;
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let luts = cpu_luts(&gpu, &g);
        let mut q = Vec::new();
        let mut want = Vec::new();
        for (de, da) in [(0.0, 0.0), (-1.0, 0.0), (-2.0, 0.0), (0.0, 1.0), (-1.0, 1.5), (0.0, 3.0), (-3.0, 3.0), (0.0, 8.0)] {
            for d_km in [10.0, 40.0] {
                let v = dir(sun_el + de, 200.0 + da);
                q.push(ConsumerQuery::ApInscatter { uv: uv_of(vp, v), pos: f3(v * d_km * 1e3) });
                let (l, _) = aerial_perspective(&m, &luts, (up * (m.bottom + h)).to_array(), v.to_array(), sun.to_array(), d_km * 1e3, 2048);
                want.push((de, da, d_km, l));
            }
        }
        for (got, (de, da, d_km, l)) in probe_consumer(&gpu, &g, &q).iter().zip(&want) {
            let e = rel(*got, *l);
            println!("{{\"yaw\": {yaw}, \"de\": {de}, \"da\": {da}, \"d_km\": {d_km}, \"L_rel_err\": [{:.3}, {:.3}, {:.3}]}}", e[0], e[1], e[2]);
            if max_abs(e) > worst.0 {
                worst = (max_abs(e), format!("yaw {yaw}, {de} deg above and {da} deg beside the sun, {d_km} km"));
            }
        }
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    println!("{{\"near_sun_inscatter_max_rel\": {:.4}, \"at\": \"{}\"}}", worst.0, worst.1);
    assert!(worst.0 < 0.05, "in-scatter near the sun: {} at {}", worst.0, worst.1);
}
