//! The pass builds on a real device (shader compiles in the driver, buffers upload).
use std::sync::Arc;
use stw_render_core::{FrameGraph, GpuContext};

#[test]
fn pass_builds_on_the_device() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (pass_builds_on_the_device)\n");
        return;
    }
    let Ok(gpu) = GpuContext::headless() else {
        eprintln!("skipped: no GPU");
        return;
    };
    let mut graph = FrameGraph::new(&gpu, 8);
    let field = Arc::new(stw_ecology::CommunityField::default());
    let _t = stw_trees_broadleaf::TreesBroadleaf::new(&gpu, &mut graph, 64, 64, field, Arc::new(|_, _| 0.0), None);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
}

/// Time of a far shadow redraw (`-- --ignored --nocapture`): frames with a still sun against
/// frames whose sun turns past the threshold each time. The passes themselves do not run.
#[test]
#[ignore = "timing, needs the ecology field and a GPU"]
fn far_shadow_redraw_time() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (far_shadow_redraw_time)\n");
        return;
    }
    use stw_planet_shape::{ellipsoid::normal_from_geodetic, geodetic_to_ecef};
    let gpu = GpuContext::headless().expect("a GPU");
    let field = Arc::new(stw_ecology::CommunityField::load(&stw_ecology::CommunityField::default_dir().join("valley")).expect("field"));
    for (name, lat, lon) in [("valley", 40.701_214_f64, -111.858_794_f64), ("Olympus", 40.656, -111.79)] {
        let mut graph = FrameGraph::new(&gpu, 8);
        let t = stw_trees_broadleaf::TreesBroadleaf::new(&gpu, &mut graph, 64, 64, field.clone(), Arc::new(|_, _| 0.0), None);
        let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let side = up.any_orthonormal_vector();
        let frame = |a: f64| {
            t.set_frame(&gpu, &stw_trees_broadleaf::TreeFrameInput {
                camera_ecef: geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 2.0),
                view_proj: glam::DMat4::IDENTITY,
                px_angle: 1e-3,
                sun_dir: up * a.sin() + side * a.cos(),
                sun_w: [1.0; 3],
                sky_w: [0.2; 3],
                leaf_off: false,
                plant_snow: [0.0; 4],
                wind_field: [[0.0; 4]; stw_wind::ROWS],
                snow_depth_m: 0.0,
                doy: 177.0,
            });
            gpu.queue.submit([]);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        };
        (0..12).for_each(|_| frame(0.8));
        let run = |turn: f64| {
            let mut ms: Vec<f64> = (0..60)
                .map(|i| {
                    let t0 = std::time::Instant::now();
                    frame(0.8 + turn * i as f64);
                    t0.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            (ms[3], ms[30])
        };
        let (still, moving) = (run(0.0), run(0.004));
        println!("{name}: {} trees, frame with a still sun {:.2} ms (p5) {:.2} (p50), with a redraw {:.2} (p5) {:.2} (p50)", t.stats().placed, still.0, still.1, moving.0, moving.1);
    }
}
