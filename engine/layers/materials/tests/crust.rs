//! crust.slang (ADR 0146): shares, means from millimetres to metres, and the GPU twin.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use stw_materials::crust;
use stw_procgen_core::noise3::LatticePoint3;
use stw_procgen_core::pcg4d;

const UP: Vec3 = Vec3::new(-0.281_33, -0.703_9, 0.652_2); // Mount Olympus
const BARE: Vec3 = Vec3::new(0.38, 0.28, 0.22);

fn axes() -> (Vec3, Vec3, Vec3) {
    let up = UP.normalize();
    let east = Vec3::new(-up.y, up.x, 0.0).normalize();
    (up, east, up.cross(east))
}

/// Normal of a face of this slope looking to this azimuth (degrees).
fn face(slope: f32, az: f32) -> Vec3 {
    let (up, east, north) = axes();
    let (s, a) = (slope.to_radians(), az.to_radians());
    (up * s.cos() + (east * a.sin() + north * a.cos()) * s.sin()).normalize()
}

/// Point `k` of a random set on a 40 m wall through the summit with this normal.
fn point(k: u32, n: Vec3, div: Option<Vec3>) -> LatticePoint3 {
    let h = pcg4d([k, 11, 5, 9]);
    let u = |x: u32| (x as f64 / u32::MAX as f64 - 0.5) * 40.0;
    let a = n.any_orthonormal_vector();
    let b = n.cross(a);
    let p = a.as_dvec3() * u(h[0]) + b.as_dvec3() * u(h[1]);
    let p = match div {
        Some(fall) => p - fall.as_dvec3() * p.dot(fall.as_dvec3()) * 0.875,
        None => p,
    };
    LatticePoint3::from_metres([p.x - 1_828_830.25, p.y - 4_604_470.5, p.z + 4_126_500.75])
}

#[test]
fn north_faces_are_cooler() {
    let (up, ..) = axes();
    let h = |s, a| crust::heat(face(s, a), up);
    assert!(h(75.0, 45.0) < 0.05 && h(60.0, 0.0) < 0.35 && h(45.0, 225.0) > 0.95, "{} {} {}", h(75.0, 45.0), h(60.0, 0.0), h(45.0, 225.0));
    let s = |az| crust::site(2, face(60.0, az), up, 0.0, 0.0, 1.0);
    assert!(s(20.0).dark > s(225.0).dark && s(20.0).moss > s(225.0).moss);
    // a fresh break is clean
    let f = crust::site(2, face(60.0, 20.0), up, 0.0, 0.0, 0.0);
    assert!(f.dark == 0.0 && f.green == 0.0 && f.moss == 0.0);
    // off the creeks moss stays under 2%, lichen within the photos' counts
    for az in 0..36 {
        let s = s(az as f32 * 10.0);
        assert!(s.moss < 0.02 && (0.12..0.30).contains(&s.dark) && (0.03..0.30).contains(&s.green), "{s:?}");
    }
}

/// The mean over a face is `crust::mean` whatever a pixel covers (rule 4, no second darkening).
#[test]
fn mean_holds_at_every_footprint() {
    let (up, ..) = axes();
    let mut bad = vec![];
    for (name, host, slope, az, high, damp) in [("south slab", 2, 45.0, 200.0, 0.0, 0.0), ("north wall", 2, 80.0, 10.0, 0.0, 0.0), ("alpine top", 2, 10.0, 90.0, 1.0, 0.0), ("creek block", 5, 40.0, 0.0, 0.0, 1.0), ("limestone", 3, 70.0, 180.0, 0.5, 0.0), ("bark", 16, 88.0, 0.0, 0.0, 0.0)] {
        let n = face(slope, az);
        let fall = (up - n * up.dot(n)).normalize();
        let s = crust::site(host, n, up, high, damp, 1.0);
        let want = crust::mean(&s, BARE);
        for fp in [0.0005f32, 0.004, 0.02, 0.1, 0.4, 2.0] {
            let count = 40_000;
            let got = (0..count).map(|k| crust::crust(BARE, &s, &point(k, n, None), n, fp, 1.0, crust::run(&point(k, n, Some(fall)), fp)).0).sum::<Vec3>() / count as f32;
            let e = (got / want - 1.0).abs().max_element();
            eprintln!("{name:11} fp {fp:6}: {got:.3} want {want:.3} off {:.1}%", 100.0 * e);
            if e > 0.05 {
                bad.push(format!("{name} {fp}: {e:.3}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct P {
    p: [i32; 4],
    sub: [f32; 4],
    n: [f32; 4],
    up: [f32; 4],
    site: [f32; 4],
    x: [f32; 4],
}

#[test]
fn gpu_matches_cpu_twin() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    use wgpu::BufferUsages as B;
    use wgpu::util::DeviceExt;
    let gpu = stw_render_core::GpuContext::headless().expect("gpu");
    let (up, ..) = axes();
    let pts: Vec<P> = (0..20_000u32)
        .map(|k| {
            let h = pcg4d([k, 3, 1, 4]).map(|x| (x >> 8) as f32 / 16_777_216.0);
            let n = face(90.0 * h[0], 360.0 * h[1]);
            let q = point(k, n, None);
            let host = [2.0, 3.0, 4.0, 5.0, 16.0, 17.0][k as usize % 6];
            let e = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
            P { p: [q.p[0], q.p[1], q.p[2], 0], sub: [q.sub[0], q.sub[1], q.sub[2], 0.0005 * 2f32.powf(12.0 * h[2])], n: e(n, 0.0), up: e(up, 0.0), site: [host, h[3], h[1], h[0]], x: [2.0 * h[3], 0.0, 0.0, 0.0] }
        })
        .collect();
    let module = gpu.shader_module("crust_probe", stw_materials::CRUST_PROBE_SPIRV);
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("crust_probe"), layout: None, module: &module, entry_point: Some("crust_probe_main"), compilation_options: Default::default(), cache: None });
    let pb = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("pts"), contents: bytemuck::cast_slice(&pts), usage: B::STORAGE });
    let size = pts.len() as u64 * 48;
    let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("res"), size, usage: B::STORAGE | B::COPY_SRC, mapped_at_creation: false });
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size, usage: B::MAP_READ | B::COPY_DST, mapped_at_creation: false });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("crust_probe"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: pb.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: rb.as_entire_binding() }],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut c = enc.begin_compute_pass(&Default::default());
        c.set_pipeline(&pipe);
        c.set_bind_group(0, &bg, &[]);
        c.dispatch_workgroups((pts.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&rb, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let got: Vec<[f32; 4]> = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    // edges and kind boundaries are steep: count the outliers, bound the rest
    let mut off = 0;
    for (k, p) in pts.iter().enumerate() {
        let v = |a: [f32; 4]| Vec3::new(a[0], a[1], a[2]);
        let q = LatticePoint3 { p: [p.p[0], p.p[1], p.p[2]], sub: [p.sub[0], p.sub[1], p.sub[2]] };
        let s = crust::site(p.site[0] as u32, v(p.n), v(p.up), p.site[1], p.site[2], p.site[3]);
        let run = crust::run(&q, p.sub[3]);
        let (c, t) = crust::crust(BARE, &s, &q, v(p.n), p.sub[3], p.x[0], run);
        let m = crust::mean(&s, BARE);
        let e = (c - v(got[3 * k])).abs().max_element().max((run - got[3 * k][3]).abs()).max((t - v(got[3 * k + 1])).abs().max_element());
        assert!((m - v(got[3 * k + 2])).abs().max_element() < 1e-4, "mean {k}");
        off += (e > 2e-3) as u32;
    }
    eprintln!("{off} of {} points off by more than 0.002", pts.len());
    assert!(off < 40, "{off}");
}
