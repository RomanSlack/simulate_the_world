//! Throughput microbenches (ignored by default; timings are only valid
//! through the GPU lock):
//!
//! ```sh
//! tools/gpu-lock cargo test --release -p stw-procgen-core --test gpu_bench -- --ignored --nocapture
//! ```
//!
//! Metric `procgen-core/noise_gevals_per_s` (fbm octave evaluations per
//! second) and the GPU cost of one `seed4_cell` for other layers' budgets.
//! Each configuration: 20 untimed dispatches to bring clocks up, then 3 rounds
//! of 30 timed dispatches (one compute pass each, timestamp queries); p50
//! and p5 reported. Two module variants: naga default checks, and naga with
//! loop bounding off (`create_shader_module_trusted`, the configuration ADR
//! 0001 recommends for trusted engine shaders).
#![allow(unsafe_code)] // only for create_shader_module_trusted, as in spike S2

mod common;
use common::gpu::gpu_with;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::Transform;

const SPV: &[u8] = include_bytes!("../shaders/gen/bench_noise.spv");
const THREADS: u32 = 1 << 22;
const OCTAVES: u32 = 16;

fn nvidia_state() -> String {
    std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=pstate,clocks.gr,utilization.gpu",
            "--format=csv,noheader",
        ])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "nvidia-smi unavailable".into())
}

fn time_ms(g: &common::gpu::Gpu, module: &wgpu::ShaderModule, params: &[u32]) -> (f64, f64) {
    let pipe = g.pipeline(module, "bench_main");
    let pbuf = g.storage(params);
    let out = g.output(THREADS as usize);
    let bg = g.bind(&pipe, &[&pbuf, &out]);
    let n = 30u32;
    let qs = g.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None,
        ty: wgpu::QueryType::Timestamp,
        count: 2 * n,
    });
    let resolve = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16 * n as u64,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let groups = THREADS / 64;
    let (gx, gy) = (groups.min(65535), groups.div_ceil(65535));
    let mut samples = Vec::new();
    for _round in 0..3 {
        let mut enc = g.device.create_command_encoder(&Default::default());
        for _ in 0..20 {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }
        for k in 0..n {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &qs,
                    beginning_of_pass_write_index: Some(2 * k),
                    end_of_pass_write_index: Some(2 * k + 1),
                }),
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }
        enc.resolve_query_set(&qs, 0..2 * n, &resolve, 0);
        g.queue.submit([enc.finish()]);
        let raw = g.read(&resolve, 4 * n as usize);
        let period = g.queue.get_timestamp_period() as f64;
        for k in 0..n as usize {
            let t0 = raw[4 * k] as u64 | (raw[4 * k + 1] as u64) << 32;
            let t1 = raw[4 * k + 2] as u64 | (raw[4 * k + 3] as u64) << 32;
            samples.push(t1.saturating_sub(t0) as f64 * period / 1e6);
        }
    }
    samples.sort_by(f64::total_cmp);
    (samples[samples.len() / 2], samples[samples.len() / 20])
}

#[test]
#[ignore]
fn noise_and_seed_throughput() {
    let Some(g) = gpu_with(wgpu::Features::TIMESTAMP_QUERY) else {
        return;
    };
    let ls = LayerSeed::new(1, 7, 1, 3);
    let mut fbm = vec![
        ls.state[0],
        ls.state[1],
        ls.state[2],
        ls.state[3],
        0,
        OCTAVES,
    ];
    for o in 0..OCTAVES {
        fbm.extend([
            8 + o,
            (1.0f32 / (o + 1) as f32).to_bits(),
            Transform::Plain.code(),
        ]);
    }
    let seeds = vec![ls.state[0], ls.state[1], ls.state[2], ls.state[3], 1, 0];
    // procgen-core-0009: the same table through fbm3 (mode 2).
    let mut fbm3 = fbm.clone();
    fbm3[4] = 2;
    println!("adapter {}; before: {}", g.name, nvidia_state());
    let checked = g.module(SPV);
    // SAFETY: our own validated-by-naga kernel with bounded loops; only the
    // injected infinite-loop guard is removed (spike S2: 18% cost).
    let trusted = unsafe {
        g.device.create_shader_module_trusted(
            wgpu::ShaderModuleDescriptor {
                label: Some("bench trusted"),
                source: wgpu::util::make_spirv(SPV),
            },
            wgpu::ShaderRuntimeChecks {
                force_loop_bounding: false,
                ..wgpu::ShaderRuntimeChecks::checked()
            },
        )
    };
    for (name, m) in [("naga default", &checked), ("loop bounding off", &trusted)] {
        let (p50, p5) = time_ms(&g, m, &fbm);
        let evals = THREADS as f64 * OCTAVES as f64;
        println!(
            "procgen-core/noise_gevals_per_s [{name}] = {:.2e} (p50 {p50:.3} ms, p5 {p5:.3} ms, {THREADS} points x {OCTAVES} octaves)",
            evals / (p50 * 1e-3)
        );
        let (p50, p5) = time_ms(&g, m, &fbm3);
        println!(
            "procgen-core/noise3_gevals_per_s [{name}] = {:.2e} (p50 {p50:.3} ms, p5 {p5:.3} ms, {THREADS} points x {OCTAVES} octaves, 3D)",
            evals / (p50 * 1e-3)
        );
        println!("  clocks now: {}", nvidia_state());
        let (p50, p5) = time_ms(&g, m, &seeds);
        let calls = THREADS as f64 * 64.0;
        println!(
            "seed4_cell [{name}]: {:.4} ns per call aggregate, {:.2e} calls/s (p50 {p50:.3} ms, p5 {p5:.3} ms)",
            p50 * 1e6 / calls,
            calls / (p50 * 1e-3)
        );
    }
    println!("after: {}", nvidia_state());
}
