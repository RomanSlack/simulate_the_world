//! The joint network: shaders/joints.slang (through the joints_check kernel) against the CPU
//! twin src/joints.rs. Needs a Vulkan device: `tools/gpu-lock --shared cargo test -p
//! stw-geology --test joints_gpu` (AGENTS.md).

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use stw_geology::joints::{JointIn, LEVELS, joint_frame, joints};
use stw_procgen_core::noise::pcg3d;
use stw_render_core::GpuContext;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Q {
    p: [i32; 4],
    sub_fp: [f32; 4],
    n: [f32; 4],
    fall: [f32; 4],
    bend: [f32; 4],
    wiggle: [f32; 4],
    pinch: [f32; 4],
    sun: [f32; 4],
    skew: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct A {
    hg: [f32; 4],
    gats: [f32; 4],
    act: [f32; 4],
    id: [u32; 8],
}

#[test]
fn joints_gpu_matches_twin() {
    let gpu = if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    };
    let frame = joint_frame(DVec3::X, DVec3::Y, DVec3::Z).map(|v| v.as_vec3());
    let count = 65_536u32;
    let ins: Vec<JointIn> = (0..count)
        .map(|k| {
            let r = |s: u32| pcg3d([k, s, 9]).map(|x| x as f32 / 4294967296.0 - 0.5);
            let (a, b, c, d, e) = (r(1), r(2), r(3), r(4), r(5));
            // every fourth surface lies on a joint plane
            let n = if k % 4 == 0 { frame[(k / 4 % 3) as usize] } else { (Vec3::from_array(a) + Vec3::Z * 0.55).normalize() };
            JointIn {
                p: pcg3d([k, 7, 7]).map(|x| (x as i32) >> 12),
                sub: Vec3::from_array(b) + 0.5,
                frame,
                n,
                fall: (n * n.z - Vec3::Z).normalize_or_zero(),
                fp: 0.002 * 2f32.powf((c[0] + 0.5) * 14.0),
                bend: (c[1], Vec3::from_array(d) * 0.06),
                wiggle: (c[2], Vec3::from_array(e) * 0.9),
                sun: (Vec3::from_array(r(8)) + Vec3::Z * 0.6).normalize(),
                pinch: (r(6)[0], Vec3::from_array(r(10)) * 0.2),
                skew: Vec3::from_array(r(11)).reject_from(n) * 4.0,
                seed: 1,
                levels: LEVELS,
            }
        })
        .collect();
    let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
    let qs: Vec<Q> = ins
        .iter()
        .map(|i| Q {
            p: [i.p[0], i.p[1], i.p[2], 0],
            sub_fp: v4(i.sub, i.fp),
            n: v4(i.n, 0.0),
            fall: v4(i.fall, 0.0),
            bend: [i.bend.0, i.bend.1.x, i.bend.1.y, i.bend.1.z],
            wiggle: [i.wiggle.0, i.wiggle.1.x, i.wiggle.1.y, i.wiggle.1.z],
            pinch: [i.pinch.0, i.pinch.1.x, i.pinch.1.y, i.pinch.1.z],
            skew: v4(i.skew, 0.0),
            sun: v4(i.sun, 0.0),
        })
        .collect();
    let mut uni = [[0u32; 4]; 4];
    for a in 0..3 {
        uni[a] = v4(frame[a], 0.0).map(f32::to_bits);
    }
    uni[3] = [count, 1, 0, 0];

    let module = gpu.shader_module("joints_check", stw_geology::JOINTS_CHECK_SPIRV);
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("joints_check"),
        layout: None,
        module: &module,
        entry_point: Some("joints_check_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    use wgpu::BufferUsages as B;
    let mk = |data: &[u8], usage: B| gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("joints"), contents: data, usage });
    let (qb, fb) = (mk(bytemuck::cast_slice(&qs), B::STORAGE), mk(bytemuck::cast_slice(&uni), B::UNIFORM));
    let size = count as u64 * std::mem::size_of::<A>() as u64;
    let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("res"), size, usage: B::STORAGE | B::COPY_SRC, mapped_at_creation: false });
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size, usage: B::MAP_READ | B::COPY_DST, mapped_at_creation: false });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("joints_check"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: qb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: rb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: fb.as_entire_binding() },
        ],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut c = enc.begin_compute_pass(&Default::default());
        c.set_pipeline(&pipe);
        c.set_bind_group(0, &bg, &[]);
        c.dispatch_workgroups(count.div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&rb, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map joints readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let got: Vec<A> = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");

    // a point within rounding of a joint may land on its other side: allow a few in a thousand
    let (mut names, mut values, mut worst) = (0, 0, 0.0f32);
    for (g, i) in got.iter().zip(&ins) {
        let o = joints(i);
        if g.id[..6] != o.id {
            names += 1;
            continue;
        }
        let want = [o.height, o.grad.x, o.grad.y, o.grad.z, o.gap, o.ao, o.tone, o.stain, o.act, o.sigma2, o.sun, o.near[..4].iter().fold(f32::MAX, |a, b| a.min(*b))];
        let have = [g.hg[0], g.hg[1], g.hg[2], g.hg[3], g.gats[0], g.gats[1], g.gats[2], g.gats[3], g.act[0], g.act[1], g.act[2], g.act[3]];
        let off = want.iter().zip(&have).map(|(a, b)| (a - b).abs() / (1.0 + a.abs())).map(|x| if x.is_nan() { f32::INFINITY } else { x }).fold(0.0, f32::max);
        values += (off > 0.01) as u32;
        worst = worst.max(off);
    }
    println!("of {count}: {names} other blocks, {values} values off by over 1%, worst {worst}");
    assert!(names < count / 500, "{names} points in another block");
    assert!(values < count / 200, "{values} values differ");
}
