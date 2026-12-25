//! A camera at rest selects once: the frames after it draw the same instance list, and the
//! picture is the one a fresh selection gives, bit for bit. Needs a GPU and the terrain
//! pages under `$STW_DATA`.
//!
//! Run with `tools/gpu-lock --shared cargo test --release -p stw-terrain --test still`.

use std::collections::BTreeSet;

use glam::{DQuat, DVec3};
use stw_core_coords::CameraState;
use stw_render_core::taau::taa_jitter;
use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::gpu::{Budget, TerrainGpu};
use stw_terrain::gpu_select::GpuFrame;
use stw_terrain::view::{by_name, camera, path};
use stw_terrain::{SelectParams, Terrain};

#[test]
fn a_resting_camera_draws_the_selected_picture() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("STW_SKIP_GPU=1, skipped");
        return;
    }
    let (w, h) = (1920u32, 1080u32);
    let t = Terrain::open_default().expect("terrain pages under $STW_DATA");
    let gpu = GpuContext::headless().expect("GPU");
    let mut graph = FrameGraph::new(&gpu, 12);
    let look = by_name("twin-peaks-5km").unwrap().look();
    let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, w, h, 16_384, 131_072, look.clear);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    let params = SelectParams::default();
    let frame = |tg: &mut TerrainGpu, graph: &mut FrameGraph, cam: &CameraState| -> GpuFrame {
        let f = tg.prepare_gpu(&gpu, graph, &t, cam, &look, Budget::default(), &params);
        graph.run_frame(&gpu).expect("frame");
        tg.end_frame();
        f
    };
    let poses = path(&t);
    // high in the descent, 100 m above the ground, on the ground
    for at in [100usize, 550, 1099] {
        let p = &poses[at];
        let cam = camera(p, (p.alt - t.height_at(p.lat, p.lon, 32).0).max(0.5), w, h);
        let jittered = |n: u64| {
            let (x, y) = taa_jitter(n);
            let k = 1.0 / cam.px_per_rad();
            let mut c = cam;
            c.rot = c.rot * DQuat::from_rotation_y(-x * k) * DQuat::from_rotation_x(-y * k);
            c
        };
        // no `graph.finish` here: with frames in flight the readbacks trail, as in the app
        let mut n = 0u64;
        while !frame(&mut tg, &mut graph, &jittered(n)).still {
            n += 1;
            assert!(n < 20_000, "pose {at}: never at rest");
        }
        eprintln!("pose {at}: at rest after {n} frames");
        for k in 1..=8 {
            let c = jittered(n + k);
            assert!(frame(&mut tg, &mut graph, &c).still, "pose {at}: selected again at rest");
        }
        let c = jittered(n + 8);
        let kept = tg.read_color(&gpu, &mut graph);
        let (kept_leaves, _, _) = tg.read_selection(&gpu, &mut graph);
        // a step away and back: selected anew
        let mut away = c;
        away.pos += DVec3::new(1e-3, 0.0, 0.0);
        assert!(!frame(&mut tg, &mut graph, &away).still);
        let back = frame(&mut tg, &mut graph, &c);
        assert!(!back.still && back.generated == 0, "pose {at}: {} generated", back.generated);
        let fresh = tg.read_color(&gpu, &mut graph);
        let (leaves, _, counts) = tg.read_selection(&gpu, &mut graph);
        eprintln!("  {} leaves kept, {} fresh, {} nodes tested per selection", kept_leaves.len(), leaves.len(), counts[37]);
        let kept_leaves: BTreeSet<_> = kept_leaves.into_iter().collect();
        assert!(leaves.iter().all(|l| kept_leaves.contains(l)), "pose {at}: a visible cluster is not in the kept list");
        let diff = kept.iter().zip(&fresh).filter(|(a, b)| a != b).count();
        assert_eq!(diff, 0, "pose {at}: {diff} colour bytes differ");
        // everything is resident: at rest again as soon as a readback of the new run is in
        let again = (0..200).position(|k| frame(&mut tg, &mut graph, &jittered(n + 9 + k)).still);
        eprintln!("  at rest again after {again:?} frames");
        assert!(again.is_some_and(|k| k <= 16), "pose {at}: selecting on at rest");
    }
    let errors = gpu.take_errors();
    assert!(errors.is_empty(), "wgpu errors: {errors:?}");
}
