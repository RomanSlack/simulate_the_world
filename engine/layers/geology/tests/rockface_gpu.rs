//! rf_cell (ADR 0093, shaders/rockface.slang) on the GPU: the edge direction points at the
//! neighbouring block. Shadows, risers and rounded rims all hang on its sign. Needs a Vulkan
//! device: run through `tools/gpu-lock --shared cargo test -p stw-geology` (AGENTS.md).

use stw_render_core::GpuContext;
use wgpu::util::DeviceExt;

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

fn run(entry: &str, group: u32, pts: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let gpu = ctx();
    let module = gpu.shader_module("rockface_check", stw_geology::ROCKFACE_CHECK_SPIRV);
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rockface_check"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    });
    use wgpu::BufferUsages as B;
    let pb = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("pts"), contents: bytemuck::cast_slice(pts), usage: B::STORAGE });
    let size = std::mem::size_of_val(pts) as u64;
    let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("res"), size, usage: B::STORAGE | B::COPY_SRC, mapped_at_creation: false });
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size, usage: B::MAP_READ | B::COPY_DST, mapped_at_creation: false });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rockface_check"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: pb.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: rb.as_entire_binding() }],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut c = enc.begin_compute_pass(&Default::default());
        c.set_pipeline(&pipe);
        c.set_bind_group(0, &bg, &[]);
        c.dispatch_workgroups((pts.len() as u32).div_ceil(group), 1, 1);
    }
    enc.copy_buffer_to_buffer(&rb, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let got = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    got
}

fn points() -> Vec<[f32; 4]> {
    let mut s = 0x2545_f491u32;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s >> 8) as f32 / 16_777_216.0 * 60_000.0 - 30_000.0
    };
    (0..16_384).map(|k| [r(), r(), r(), [4.0, 6.0, 8.0, 10.0, 12.0][k % 5]]).collect()
}

/// A quarter of the way to the edge along `dir` brings the edge nearer by about that much.
#[test]
fn edge_direction_points_at_the_edge() {
    if skip_gpu() {
        return;
    }
    let res = run("rockface_check_main", 64, &points());
    let nearer = res.iter().filter(|r| r[1] < r[0]).count();
    eprintln!("edge nearer after a step along dir: {nearer} of {}", res.len());
    assert!(nearer * 100 > 95 * res.len(), "dir leads away from the edge: nearer at only {nearer} of {}", res.len());
}
