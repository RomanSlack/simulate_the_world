//! The floor shader keeps its mean at every distance: what a pixel sees from 100 m is what a
//! square metre of drawn needles, leaves and twigs averages to. `STW_SKIP_GPU=1` skips it.

use stw_render_core::GpuContext;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Case {
    cover: [f32; 4],
    needle: [f32; 4],
    leaf: [f32; 4],
    at: [u32; 4],
}

#[test]
fn mean_colour_and_cover_do_not_depend_on_distance() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("STW_SKIP_GPU=1: skipped");
        return;
    }
    let gpu = GpuContext::headless().unwrap();
    let d = &gpu.device;
    let module = gpu.shader_module("test_floor", include_bytes!(concat!(env!("OUT_DIR"), "/test_floor.spv")));
    let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("mean_cs"), compilation_options: Default::default(), cache: None });
    // needles, leaves, twigs; leaf form; lengths in units
    let floors = [
        ("spruce", [0.80, 0.0, 0.07], 1, 10.0, 22.0),
        ("white fir", [0.90, 0.0, 0.07], 1, 22.0, 22.0),
        ("aspen", [0.0, 0.80, 0.04], 1, 10.0, 22.0),
        ("oak", [0.0, 0.92, 0.04], 2, 10.0, 43.0),
        ("maple", [0.0, 0.60, 0.04], 3, 10.0, 36.0),
        ("willow", [0.0, 0.40, 0.03], 4, 10.0, 36.0),
        ("mixed", [0.45, 0.40, 0.06], 1, 12.5, 22.0),
        ("edge", [0.10, 0.08, 0.01], 1, 12.5, 22.0),
    ];
    let feet = [0.25f32, 1.0, 1.5, 3.0, 5.0, 8.0, 20.0, 60.0, 200.0, 5000.0];
    // 512 samples a side over 756 m: 677.4 units apart, more than the widest noise cell, so that
    // the samples of a sparse floor are independent and its mean is known to about half a percent
    let cases: Vec<Case> = floors
        .iter()
        .flat_map(|f| feet.map(|foot| Case { cover: [f.1[0], f.1[1], f.1[2], foot], needle: [0.144, 0.095, 0.058, f.3], leaf: [0.30, 0.20, 0.09, f.4], at: [1_234_560, 7_654_320, f.2, 677 * 256 + 101] }))
        .collect();
    let input = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&cases), usage: wgpu::BufferUsages::STORAGE });
    let size = cases.len() as u64 * 20;
    let out = d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let read = d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }],
    });
    let t = std::time::Instant::now();
    let mut e = d.create_command_encoder(&Default::default());
    {
        let mut p = e.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bind, &[]);
        p.dispatch_workgroups(64, 64, cases.len() as u32);
    }
    e.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([e.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    d.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    println!("{:.1} s on {}", t.elapsed().as_secs_f32(), gpu.adapter_info.name);
    let sums: Vec<u32> = bytemuck::cast_slice(&read.get_mapped_range(..).unwrap()).to_vec();
    let mut worst = 0f32;
    for (k, (name, ..)) in floors.iter().enumerate() {
        let row = |f: usize| -> [f32; 5] { std::array::from_fn(|c| sums[(k * feet.len() + f) * 5 + c] as f32 / 1024.0 / (512.0 * 512.0)) };
        let far = row(feet.len() - 1);
        for (f, foot) in feet.iter().enumerate() {
            let near = row(f);
            let err: Vec<f32> = (0..4).map(|c| near[c] / far[c] - 1.0).collect();
            let sd = (near[4] / 8.0 - near[2] * near[2]).max(0.0).sqrt() / near[2];
            println!("{name:<10} footprint {foot:>6} units  cover {:.3}  against far: cover {:+.1}%  colour {:+.1}% {:+.1}% {:+.1}%  contrast {sd:.2}", near[0], err[0] * 100.0, err[1] * 100.0, err[2] * 100.0, err[3] * 100.0);
            worst = err.iter().fold(worst, |w, e| w.max(e.abs()));
        }
        assert!(row(0)[4] / 8.0 > 1.02 * row(0)[2] * row(0)[2], "{name}: nothing is drawn");
    }
    assert!(worst < 0.05, "the mean moves by {:.1}% with distance", worst * 100.0);
}
