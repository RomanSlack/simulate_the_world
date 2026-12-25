//! rf_cell (ADR 0093, shaders/rockface.slang) on the GPU: the edge direction points at the
//! neighbouring block. Shadows, risers and rounded rims all hang on its sign. Needs a Vulkan
//! device: run through `tools/gpu-lock --shared timeout 120 cargo test -p stw-geology`. Keep the
//! timeout: it normally takes 6 s, but hung twice on the L40S on 2026-12-24 (100 % CPU, cause not
//! found), once holding the lock for 13 minutes.

use stw_render_core::GpuContext;
use wgpu::util::DeviceExt;

fn ctx() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
}

fn skip() -> bool {
    let skip = std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1");
    if skip {
        eprintln!("skipped: STW_SKIP_GPU=1");
    }
    skip
}

fn run(entry: &str, group: u32, pts: &[[f32; 4]]) -> Vec<[f32; 4]> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); // one device at a time
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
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
    let done = gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) });
    assert!(done.is_ok(), "GPU gave no answer in 60 s: {done:?}");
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
    if skip() {
        return;
    }
    let res = run("rockface_check_main", 64, &points());
    let nearer = res.iter().filter(|r| r[1] < r[0]).count();
    eprintln!("edge nearer after a step along dir: {nearer} of {}", res.len());
    assert!(nearer * 100 > 95 * res.len(), "dir leads away from the edge: nearer at only {nearer} of {}", res.len());
}

/// A wall drawn with the joint network keeps its mean reflectance and sun share from 5 cm to 30 m a
/// pixel. From 0.8 m on it shows no contrast that finer pixels average out (ADR 0010); nearer it does,
/// on purpose: a step drawn by shading alone fades close up (`jn_far`).
#[test]
fn far_view_is_the_mean_of_the_near_view() {
    if skip() {
        return;
    }
    let stat = |v: &[[f32; 4]], k: usize| {
        let m = v.iter().map(|r| r[k] as f64).sum::<f64>() / v.len() as f64;
        (m, (v.iter().map(|r| (r[k] as f64 - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
    };
    let mut bad = Vec::new();
    for fp in [0.05f32, 0.2, 0.8, 3.0, 10.0, 30.0] {
        let at = |n: f32| -> Vec<[f32; 4]> { (0..1024).map(|k| [(k % 32) as f32 * 61.7 - 990.0, (k / 32) as f32 * 47.3 - 750.0, fp, n]).collect() };
        let (far, near) = (run("rockface_far_main", 8, &at(-1.0)), run("rockface_far_main", 8, &at(-12.0)));
        for (k, name) in ["refl", "sun", "g/r"].iter().enumerate() {
            let ((m, s), (mn, sn)) = (stat(&far, k), stat(&near, k));
            eprintln!("fp {fp:5} m {name:4}: far {m:.3} +- {s:.3}   mean of 12 x 12 finer {mn:.3} +- {sn:.3}");
            // 10 %: the 0.25 and 0.06 m cells (ADR 0093, unchanged here) are 9 % brighter close up than
            // the 0.93 each leaves from afar; lane agree-rock corrects that constant
            if (m / mn - 1.0).abs() > 0.10 || fp > 0.5 && s > 1.5 * sn + 0.02 {
                bad.push(format!("fp {fp} {name}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
