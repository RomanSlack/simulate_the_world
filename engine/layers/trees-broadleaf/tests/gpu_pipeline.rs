//! The pass builds on a real device (shader compiles in the driver, buffers upload).
use std::sync::Arc;
use stw_render_core::{FrameGraph, GpuContext};

#[test]
fn pass_builds_on_the_device() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    let Ok(gpu) = GpuContext::headless() else {
        eprintln!("skipped: no GPU");
        return;
    };
    let mut graph = FrameGraph::new(&gpu, 8);
    let field = Arc::new(stw_ecology::CommunityField::default());
    let _t = stw_trees_broadleaf::TreesBroadleaf::new(&gpu, &mut graph, 64, 64, field, stw_trees_broadleaf::pass::Site { height: Arc::new(|_, _| 0.0), soil: None }, None);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
}
