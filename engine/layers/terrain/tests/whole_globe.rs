//! terrain-0010: the whole globe from orbit. Plays `dive-orbit-to-valley-wgs84` (the
//! live app's default path) at 960 x 540 with the GPU-driven selection, holding each
//! frame for 60 frames as `apps/stw --headless --shots 0,600,1200 --warm 60` does, and checks
//! that every pixel whose view ray hits the WGS84 ellipsoid shows terrain at frames 0,
//! 600 and 1200 (before the fix only a shield-shaped patch around the face anchor was
//! drawn from orbit). Needs a GPU and the terrain pages under `$STW_DATA`.
//!
//! Run with `tools/gpu-lock --shared cargo test --release -p stw-terrain --test whole_globe`.

use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::coverage::coverage;
use stw_terrain::gpu::{Budget, TerrainGpu};
use stw_terrain::view::{by_name, dive_cameras};
use stw_terrain::{SelectParams, Terrain};

/// `STW_SKIP_GPU=1` keeps the tests off the GPU.
fn skip_gpu() -> bool {
    use std::io::Write;
    let skip = std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

#[test]
fn whole_globe_from_orbit() {
    let (w, h) = (960u32, 540u32);
    if skip_gpu() {
        return;
    }
    let t = Terrain::open_default().expect("terrain pages under $STW_DATA");
    let cams = dive_cameras(&t, "dive-orbit-to-valley-wgs84", w, h);
    let gpu = GpuContext::headless().expect("GPU");
    let mut graph = FrameGraph::new(&gpu, 12);
    let mut look = by_name("twin-peaks-5km").unwrap().look();
    look.clear = [1.0, 0.0, 1.0];
    let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, w, h, 16_384, 131_072, look.clear);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    let params = SelectParams::default();
    let shots = [0usize, 600, 1200];
    let mut failures = Vec::new();
    for fi in shots {
        // the app's stills: jump to the frame and hold it for 60 frames
        for _ in 0..60 {
            tg.prepare_gpu(&gpu, &graph, &t, &cams[fi], &look, Budget::default(), &params);
            graph.run_frame(&gpu).expect("frame");
            tg.end_frame();
        }
        let rgba = tg.read_color(&gpu, &mut graph);
        let bg: Vec<bool> = rgba.chunks(4).map(|p| p[..3] == [255, 0, 255]).collect();
        let c = coverage(&cams[fi], &bg, w, h);
        eprintln!("frame {fi}: {} px on the ellipsoid, {} uncovered ({} strict)", c.hit_px, c.uncovered, c.uncovered_strict);
        assert!(c.hit_px > 10_000, "frame {fi}: the ellipsoid should fill much of the view");
        if c.uncovered > 0 {
            failures.push((fi, c));
        }
    }
    let errors = gpu.take_errors();
    assert!(errors.is_empty(), "wgpu errors: {errors:?}");
    assert!(failures.is_empty(), "pixels on the globe without terrain: {failures:?}");
}
