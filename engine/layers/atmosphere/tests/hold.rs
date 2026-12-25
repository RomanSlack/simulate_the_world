//! Tables that are kept while their inputs stand still (fast-sky): the same frames with and
//! without `SkyState::hold` give the same light, and how often each table is built. Need a
//! Vulkan device; run through `tools/gpu-lock --shared cargo test`, or `STW_SOFTWARE=1`.

use glam::{DMat4, DQuat, DVec3};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{LutPass, MULTISCATTER_LUT, import_luts, read_lut_layer, shared_state};
use stw_atmosphere::sky_pass::{ConsumerQuery, SkyFrameInput, probe_consumer, probe_sky, standalone_graph};
use stw_render_core::{FrameGraph, GpuContext, register_pass};

fn ctx() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
}

const FPS: f64 = 60.0;
const FRAMES: usize = 120;

/// Frame `k` of a two-second scene: sun at elevation `el` rising by `sun_rate` deg/s, camera
/// climbing at `climb` m/s, turning at `turn` deg/s with a sub-pixel jitter, exposure settling.
fn frame(k: usize, el: f64, sun_rate: f64, climb: f64, turn: f64) -> SkyFrameInput {
    let t = k as f64 / FPS;
    let e = (el + sun_rate * t).to_radians();
    let px = 60f64.to_radians() / 1080.0;
    let jitter = DVec3::new(((k * 7 % 16) as f64 / 16.0 - 0.5) * px, ((k * 3 % 16) as f64 / 16.0 - 0.5) * px, 0.0);
    let yaw = (turn * t).to_radians() + jitter.x;
    let look = DQuat::from_rotation_z(yaw) * DQuat::from_rotation_y(jitter.y) * DVec3::X;
    SkyFrameInput {
        view_proj: DMat4::perspective_infinite_reverse_rh(60f64.to_radians(), 16.0 / 9.0, 0.1) * DMat4::look_to_rh(DVec3::ZERO, look, DVec3::Z),
        up: DVec3::Z,
        height_m: 100.0 + climb * t,
        sun_dir: DVec3::new(0.6 * e.cos(), 0.8 * e.cos(), e.sin()),
        solar_irradiance: [1.0; 3],
        pre_exposure: if el < 0.0 { 1e3 } else { 10.0 } * (1.0 + 0.3 * (-t).exp()),
        ..Default::default()
    }
}

#[test]
fn kept_tables_give_the_same_light() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let (mut ga, a) = standalone_graph(&gpu, p, 64, 36);
    let (mut gb, b) = standalone_graph(&gpu, p, 64, 36);
    a.lock().unwrap().hold = true;
    b.lock().unwrap().hold = false;
    let dirs: Vec<[f32; 4]> = (0..60)
        .map(|i| {
            let (z, az) = ((3.0 + 1.45 * i as f64).to_radians(), (i as f64 * 77.0).to_radians());
            [(z.sin() * az.cos()) as f32, (z.sin() * az.sin()) as f32, z.cos() as f32, 0.0]
        })
        .collect();
    let mut report = Vec::new();
    // (name, sun elevation, sun deg/s, climb m/s, turn deg/s, most sky builds, most froxel builds)
    let clock = 15.0 / 3600.0;
    for (name, el, sun, climb, turn, max_sky, max_ap) in [
        ("still clock, still camera", 20.0, 0.0, 0.0, 0.0, 1, 1),
        ("running clock, noon", 60.0, clock, 0.0, 0.0, 9, 9),
        ("running clock, twilight", -5.0, clock, 0.0, 0.0, 33, 33),
        ("still clock, turning camera", 20.0, 0.0, 0.0, 20.0, 1, FRAMES as u64),
        ("climb at 10 m/s", 5.0, clock, 10.0, 0.0, 30, 30),
        ("clock at 600x", 2.0, 600.0 * clock, 0.0, 0.0, FRAMES as u64, FRAMES as u64),
    ] {
        let start = { let s = a.lock().unwrap(); (s.sky_builds, s.ap_builds) };
        let (mut worst, mut worst_step) = ([0.0f64; 2], 0.0f64);
        let mut last: Option<Vec<[f64; 3]>> = None;
        for k in 0..FRAMES {
            let f = SkyFrameInput { width: 1920, height: 1080, ..frame(k, el, sun, climb, turn) };
            a.lock().unwrap().frame = f;
            b.lock().unwrap().frame = f;
            ga.run_frame(&gpu).unwrap();
            gb.run_frame(&gpu).unwrap();
            if k % 7 != 6 && k + 1 != FRAMES {
                continue;
            }
            let fwd = (f.view_proj.inverse() * glam::DVec4::new(0.3, -0.2, 1.0, 1.0)).truncate().normalize();
            let q: Vec<_> = [0.05, 2.0, 12.0, 60.0]
                .iter()
                .map(|d_km| ConsumerQuery::ApInscatter { uv: [0.65, 0.6], pos: (fwd * d_km * 1e3).as_vec3().to_array() })
                .collect();
            let sky = [probe_sky(&gpu, &ga, &a, &dirs), probe_sky(&gpu, &gb, &b, &dirs)];
            let ap = [probe_consumer(&gpu, &ga, &q), probe_consumer(&gpu, &gb, &q)];
            for (x, y) in sky[0].iter().zip(&sky[1]) {
                for c in 0..3 {
                    worst[0] = worst[0].max((f64::from(x[c]) / f64::from(y[c]) - 1.0).abs());
                }
            }
            for (x, y) in ap[0].iter().zip(&ap[1]) {
                for c in 0..3 {
                    worst[1] = worst[1].max((f64::from(x[c]) / f64::from(y[c]) - 1.0).abs());
                }
            }
            let now: Vec<[f64; 3]> = sky[0].iter().map(|v| std::array::from_fn(|c| f64::from(v[c]))).collect();
            if let Some(l) = &last {
                for (x, y) in l.iter().zip(&now) {
                    worst_step = worst_step.max((0..3).map(|c| (y[c] / x[c] - 1.0).abs()).fold(0.0, f64::max));
                }
            }
            last = Some(now);
        }
        let s = a.lock().unwrap();
        let (sky_n, ap_n) = (s.sky_builds - start.0, s.ap_builds - start.1);
        drop(s);
        println!("{}", serde_json::json!({"case": name, "frames": FRAMES, "sky_builds": sky_n, "froxel_builds": ap_n,
            "sky_max_rel": worst[0], "inscatter_max_rel": worst[1], "sky_change_over_7_frames": worst_step}));
        report.push((name, worst, sky_n <= max_sky, ap_n <= max_ap));
    }
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    for (name, worst, sky_ok, ap_ok) in report {
        assert!(sky_ok && ap_ok, "{name}: too many builds");
        // One 8-bit level near white is 0.9% of luminance.
        assert!(worst[0] < 0.002 && worst[1] < 0.01, "{name}: {worst:?}");
    }
}

/// A new planet radius (1 km steps with the latitude) keeps the multiple-scattering LUT inside
/// `MULTISCATTER_RADIUS_STEP_M`, and what is kept differs from a rebuilt one by less than the
/// table's own half-float steps.
#[test]
fn multiscatter_survives_small_radius_steps() {
    let gpu = ctx();
    let p = AtmosphereParams::natural_present_slc();
    let table = |radius_m: f32| {
        let mut g = FrameGraph::new(&gpu, 8);
        import_luts(&mut g, &gpu);
        let st = shared_state(AtmosphereParams { bottom_radius_m: radius_m, ..p });
        register_pass(&mut g, Box::new(LutPass::new(&gpu, st)));
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let t = g.resources().texture(MULTISCATTER_LUT);
        [read_lut_layer(&gpu, t, 0), read_lut_layer(&gpu, t, 1)]
    };
    let (a, b) = (table(6_368_000.0), table(6_376_000.0));
    let mut worst = 0.0f64;
    for (x, y) in a.iter().zip(&b) {
        let peak = x.data.iter().map(|v| v[2]).fold(0.0f32, f32::max);
        for (u, v) in x.data.iter().zip(&y.data) {
            for c in 0..3 {
                worst = worst.max(f64::from((u[c] - v[c]).abs() / peak));
            }
        }
    }
    println!("{{\"multiscatter_8km_radius_max_rel_to_peak\": {worst}}}");

    let mut g = FrameGraph::new(&gpu, 8);
    import_luts(&mut g, &gpu);
    let st = shared_state(p);
    st.lock().unwrap().multiscatter_radius_step_m = 8_000.0;
    register_pass(&mut g, Box::new(LutPass::new(&gpu, st.clone())));
    // The radius from equator to pole: sqrt(M N) runs from 6356.8 to 6399.6 km.
    for km in 6357..=6400 {
        st.lock().unwrap().params.bottom_radius_m = km as f32 * 1e3 + p.ground_altitude_m;
        g.run_frame(&gpu).unwrap();
    }
    let s = st.lock().unwrap();
    println!("{{\"equator_to_pole\": {{\"lut_rebuilds\": {}, \"multiscatter_rebuilds\": {}}}}}", s.recomputes, s.multiscatter_recomputes);
    assert_eq!(s.recomputes, 44);
    assert!(s.multiscatter_recomputes <= 7, "{}", s.multiscatter_recomputes);
    assert!(worst < 0.002, "{worst}");
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
}
