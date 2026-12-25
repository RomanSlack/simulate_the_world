//! `terrain_shade` (the resolve's divisor) on the GPU: terrain's colour over it must give back
//! the albedo on every slope, also those facing away from the sun.
use stw_render_core::GpuContext;
use wgpu::util::DeviceExt;

const MAIN: &str = r#"
#include "one_light.slang"
struct Case { float4 n; float4 sun; float4 sky; float4 dir; };
[[vk::binding(0, 0)]] StructuredBuffer<Case> cases;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> result;
[shader("compute")] [numthreads(1, 1, 1)]
void test_main(uint3 id : SV_DispatchThreadID)
{
    Case c = cases[id.x];
    result[id.x] = float4(terrain_shade(c.sun.rgb, c.sky.rgb, c.dir.xyz, c.n.xyz, float3(0, 0, 1), c.n.w > 0.5), 0);
}
"#;

fn run(gpu: &GpuContext, cases: &[[[f32; 4]; 4]]) -> Vec<[f32; 4]> {
    let slangc = std::env::var("SLANGC").unwrap_or_else(|_| {
        format!("{}/tools/slang/2026.23.1/bin/slangc", std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into()))
    });
    let dir = std::env::temp_dir().join(format!("stw-terrain-shade-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, spv) = (dir.join("test.slang"), dir.join("test.spv"));
    std::fs::write(&src, MAIN).unwrap();
    let ok = std::process::Command::new(slangc)
        .arg(&src)
        .args(["-target", "spirv", "-fvk-use-entrypoint-name", "-I", concat!(env!("CARGO_MANIFEST_DIR"), "/../../layers/lighting-gi/shaders"), "-o"])
        .arg(&spv)
        .status()
        .unwrap()
        .success();
    assert!(ok, "slangc failed");
    let module = gpu.shader_module("terrain_shade", &std::fs::read(&spv).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    let d = &gpu.device;
    let input = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(cases), usage: wgpu::BufferUsages::STORAGE });
    let size = cases.len() as u64 * 16;
    let buf = |usage| d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let out = buf(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = buf(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("test_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(cases.len() as u32, 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec()
}

#[test]
fn albedo_is_recovered_on_slopes_facing_away_from_the_sun() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    let gpu = GpuContext::headless().expect("gpu");
    // Clear noon: sun on flat ground about 5 times the sky, bluer sky.
    let (sun, sky) = ([1.0f32, 0.96, 0.9], [0.10f32, 0.14, 0.20]);
    let el = 45f32.to_radians();
    let dir = [el.cos(), 0.0, el.sin()];
    let slopes: Vec<f32> = (-85..=85).step_by(5).map(|a| (a as f32).to_radians()).collect();
    let cases: Vec<_> = [1.0, 0.0]
        .iter()
        .flat_map(|&stored| slopes.iter().map(move |a| [[a.sin(), 0.0, a.cos(), stored], [sun[0], sun[1], sun[2], 0.0], [sky[0], sky[1], sky[2], 0.0], [dir[0], 0.0, dir[2], 0.0]]))
        .collect();
    let got = run(&gpu, &cases);
    // terrain.slang fs_color: albedo x (sun x n.l + sky x (0.6 + 0.4 n.up))
    let shade = |a: f32, c: usize| sun[c] * (a.sin() * dir[0] + a.cos() * dir[2]).max(0.0) + sky[c] * (0.6 + 0.4 * a.cos());
    for (i, &a) in slopes.iter().enumerate() {
        for c in 0..3 {
            let albedo = 0.3 * shade(a, c) / got[i][c];
            assert!((albedo - 0.3).abs() < 1e-3, "slope {} deg, channel {c}: albedo {albedo}", a.to_degrees());
            // without terrain's normal the floor stays (no fringe on silhouettes)
            let floor = 0.25 * (sun[c] * dir[2] + sky[c]);
            assert!((got[slopes.len() + i][c] - shade(a, c).max(floor)).abs() < 1e-4);
        }
    }
}
