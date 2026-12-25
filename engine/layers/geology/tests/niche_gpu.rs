//! qz_niche (ADR 0029): the GPU version (shaders/rock_niche.slang through the
//! niche_check kernel) against the f64 twin, at points on a quartzite face near the attitude
//! anchor seen from a camera 1 km away. Needs a Vulkan device: run through
//! `tools/gpu-lock --shared cargo test -p stw-geology` (AGENTS.md).

use glam::DVec3;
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

#[test]
fn niche_gpu_matches_twin() {
    // Olympus west face near the anchor: 40.6566 N, 111.7712 W, 2800 m
    let (lat, lon, h) = (40.6566f64.to_radians(), (-111.7712f64).to_radians(), 2800.0);
    let (a, e2) = (6378137.0, 6.69437999014e-3);
    let nn = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    let o = DVec3::new((nn + h) * lat.cos() * lon.cos(), (nn + h) * lat.cos() * lon.sin(), (nn * (1.0 - e2) + h) * lat.sin());
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = up.cross(east);
    let cam = o + east * -1000.0 + up * 200.0;
    let frame = stw_geology::niche_frame(cam);

    let mut s = 0x2545_f491u32;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s as f64 / u32::MAX as f64
    };
    let n_pts = 4096;
    let (mut pts, mut nrm, mut want) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..n_pts {
        // faces of 40 to 75 deg slope, any aspect, within 300 m of the anchor
        let az = r() * std::f64::consts::TAU;
        let sl = (40.0 + 35.0 * r()).to_radians();
        let hz = east * az.sin() + north * az.cos();
        let n = (up * sl.cos() + hz * sl.sin()).normalize();
        let p = o + east * (r() - 0.5) * 600.0 + north * (r() - 0.5) * 600.0 + up * (r() - 0.5) * 200.0;
        let rel = p - cam;
        pts.push([rel.x as f32, rel.y as f32, rel.z as f32, 0.0]);
        nrm.push([n.x as f32, n.y as f32, n.z as f32, 0.0]);
        // the twin at the point the GPU sees (its f32 relative position)
        let pg = cam + DVec3::new(rel.x as f32 as f64, rel.y as f32 as f64, rel.z as f32 as f64);
        want.push(stw_geology::qz_niche(pg, DVec3::new(n.x as f32 as f64, n.y as f32 as f64, n.z as f32 as f64)));
    }

    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    let module = gpu.shader_module("niche_check", stw_geology::NICHE_CHECK_SPIRV);
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("niche_check"),
        layout: None,
        module: &module,
        entry_point: Some("niche_check_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    use wgpu::BufferUsages as B;
    let mk = |label: &str, data: &[u8], usage: B| gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: data, usage });
    let fb = mk("frame", bytemuck::bytes_of(&frame), B::UNIFORM);
    let pb = mk("pts", bytemuck::cast_slice(&pts), B::STORAGE);
    let nb = mk("nrm", bytemuck::cast_slice(&nrm), B::STORAGE);
    let size = (n_pts * 16) as u64;
    let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("res"), size, usage: B::STORAGE | B::COPY_SRC, mapped_at_creation: false });
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size, usage: B::MAP_READ | B::COPY_DST, mapped_at_creation: false });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("niche_check"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: fb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: pb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: nb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: rb.as_entire_binding() },
        ],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut c = enc.begin_compute_pass(&Default::default());
        c.set_pipeline(&pipe);
        c.set_bind_group(0, &bg, &[]);
        c.dispatch_workgroups((n_pts as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&rb, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map niche readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let got: Vec<[f32; 4]> = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");

    let (mut max_n, mut max_m, mut sum_n, mut over) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for (g, w) in got.iter().zip(&want) {
        let dn = (g[0] as f64 - w[0]).abs();
        max_n = max_n.max(dn);
        max_m = max_m.max((g[1] as f64 - w[1]).abs());
        sum_n += dn;
        if dn > 0.02 {
            over += 1;
        }
    }
    eprintln!("niche |GPU - twin|: max {max_n:.4}, mean {:.6}, > 0.02 at {over} of {n_pts}; mean max {max_m:.2e}", sum_n / n_pts as f64);
    // f32 phases and noise: crack edges move by millimetres, so a few root-zone boxes differ
    assert!(max_m < 1e-4, "mean {max_m}");
    assert!(sum_n / (n_pts as f64) < 2e-3, "mean niche difference {}", sum_n / n_pts as f64);
    assert!(over * 100 < n_pts, "{over} points differ by more than 0.02");
}
