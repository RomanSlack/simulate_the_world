//! Q3: CPU cost of encoding + submitting a frame with 2,000 small compute
//! dispatches in wgpu, plus the GPU time of the same frame (which exposes the
//! barriers wgpu inserts between dispatches that write the same buffer).

use std::time::Instant;
use wgpu::util::DeviceExt;

const N: u32 = 2000;
const WARMUP: usize = 30;
const FRAMES: usize = 200;

const SHADER: &str = r#"
struct U { base: u32, p0: u32, p1: u32, p2: u32 }
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read_write> out: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) li: u32, @builtin(workgroup_id) wg: vec3<u32>) {
    let slot = u.base + wg.x;
    var h = slot * 64u + li;
    for (var i = 0u; i < 64u; i++) {
        h = h * 747796405u + 2891336453u;
        h ^= h >> 13u;
    }
    out[(slot * 64u + li) % arrayLength(&out)] = h;
}
"#;

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    SameBindGroup,   // A: bind once, 2000 dispatches, all write one buffer
    RebindOffset,    // B: set_bind_group with a new dynamic offset per dispatch
    PipelineSwitch,  // C: alternate two pipelines + rebind per dispatch
    DistinctBuffers, // F: each dispatch has its own bind group and output buffer
    PassPerDispatch, // D: 2000 compute passes, one dispatch each
    OneBigDispatch,  // E: reference, one dispatch of 2000 workgroups
}

const SCENARIOS: &[(Scenario, &str, &str)] = &[
    (Scenario::SameBindGroup, "A", "1 pass, bind once, 2000 dispatches, same output buffer"),
    (Scenario::RebindOffset, "B", "1 pass, rebind (dynamic offset) per dispatch, same output buffer"),
    (Scenario::PipelineSwitch, "C", "1 pass, switch pipeline + rebind per dispatch, same output buffer"),
    (Scenario::DistinctBuffers, "F", "1 pass, own bind group + own output buffer per dispatch"),
    (Scenario::PassPerDispatch, "D", "2000 passes, 1 dispatch each, same output buffer"),
    (Scenario::OneBigDispatch, "E", "reference: 1 dispatch of 2000 workgroups"),
];

/// Read-modify-write chain: every dispatch adds 1 to each of 64 counters.
/// If wgpu orders the dispatches correctly (barriers), every counter ends at N.
fn hazard_check(g: &crate::Gpu) -> serde_json::Value {
    let d = &g.device;
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("rmw"),
        source: wgpu::ShaderSource::Wgsl(
            "@group(0) @binding(0) var<storage, read_write> c: array<u32>;
             @compute @workgroup_size(64)
             fn main(@builtin(local_invocation_index) li: u32) { c[li] = c[li] + 1u; }"
                .into(),
        ),
    });
    let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rmw"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let buf = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("counters"),
        size: 256,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
    });
    let mut out = serde_json::Map::new();
    for (name, per_pass) in [("one_pass", false), ("pass_per_dispatch", true)] {
        let mut trials = Vec::new();
        for _ in 0..5 {
            let mut enc = d.create_command_encoder(&Default::default());
            enc.clear_buffer(&buf, 0, None);
            if per_pass {
                for _ in 0..N {
                    let mut pass = enc.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&pipe);
                    pass.set_bind_group(0, &bg, &[]);
                    pass.dispatch_workgroups(1, 1, 1);
                }
            } else {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &bg, &[]);
                for _ in 0..N {
                    pass.dispatch_workgroups(1, 1, 1);
                }
            }
            g.queue.submit([enc.finish()]);
            let raw = g.read_buffer(&buf, 256);
            let c: &[u32] = bytemuck::cast_slice(&raw);
            trials.push(serde_json::json!({"min": c.iter().min(), "max": c.iter().max()}));
        }
        eprintln!("hazard check {name}: expected {N} per counter, got {trials:?}");
        out.insert(name.into(), serde_json::json!({"expected": N, "trials": trials}));
    }
    out.insert("errors".into(), g.take_errors().into());
    serde_json::Value::Object(out)
}

pub fn run(inst: &wgpu::Instance) {
    let g = crate::gpu(crate::adapter(inst), wgpu::Features::TIMESTAMP_QUERY).expect("cpu device");
    let d = &g.device;
    let hazard = hazard_check(&g);
    let stride = d.limits().min_uniform_buffer_offset_alignment.max(16) as u64;

    let mut uniforms = vec![0u8; (N as u64 * stride) as usize];
    for i in 0..N as usize {
        uniforms[i * stride as usize..i * stride as usize + 4].copy_from_slice(&(i as u32).to_le_bytes());
    }
    let ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("u"),
        contents: &uniforms,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let shared_out = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("out"),
        size: N as u64 * 64 * 4,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let own_out: Vec<wgpu::Buffer> = (0..N)
        .map(|_| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 64 * 4,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        })
        .collect();
    let bgl = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let make_bg = |out: &wgpu::Buffer| {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &ub,
                        offset: 0,
                        size: wgpu::BufferSize::new(16),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
            ],
        })
    };
    let shared_bg = make_bg(&shared_out);
    let own_bg: Vec<wgpu::BindGroup> = own_out.iter().map(make_bg).collect();
    let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&bgl)],
        ..Default::default()
    });
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("tiny"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipes: Vec<wgpu::ComputePipeline> = (0..2)
        .map(|_| {
            d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("tiny"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            })
        })
        .collect();
    let qs = d.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 });
    let resolve = d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let period = g.ts_period_ns();
    let off = |i: u32| (i as u64 * stride) as u32;
    let ts = |begin: bool, end: bool| {
        Some(wgpu::ComputePassTimestampWrites {
            query_set: &qs,
            beginning_of_pass_write_index: begin.then_some(0),
            end_of_pass_write_index: end.then_some(1),
        })
    };

    let mut rows = Vec::new();
    for (sc, id, desc) in SCENARIOS {
        let (mut rec, mut fin, mut sub, mut total, mut gpu, mut wall) = (vec![], vec![], vec![], vec![], vec![], vec![]);
        let clocks = crate::ClockSampler::start();
        for f in 0..WARMUP + FRAMES {
            // Heater: about a millisecond of untimed GPU work submitted before
            // the timed frame, so the GPU never idles into a low-clock state.
            let mut heat = d.create_command_encoder(&Default::default());
            {
                let mut pass = heat.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipes[0]);
                pass.set_bind_group(0, &shared_bg, &[0]);
                pass.dispatch_workgroups(65535, 8, 1);
            }
            g.queue.submit([heat.finish()]);
            let t0 = Instant::now();
            let mut enc = d.create_command_encoder(&Default::default());
            match sc {
                Scenario::PassPerDispatch => {
                    for i in 0..N {
                        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: None,
                            timestamp_writes: ts(i == 0, i == N - 1),
                        });
                        pass.set_pipeline(&pipes[0]);
                        pass.set_bind_group(0, &shared_bg, &[off(i)]);
                        pass.dispatch_workgroups(1, 1, 1);
                    }
                }
                _ => {
                    let mut pass =
                        enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: ts(true, true) });
                    pass.set_pipeline(&pipes[0]);
                    match sc {
                        Scenario::SameBindGroup => {
                            pass.set_bind_group(0, &shared_bg, &[0]);
                            for _ in 0..N {
                                pass.dispatch_workgroups(1, 1, 1);
                            }
                        }
                        Scenario::RebindOffset => {
                            for i in 0..N {
                                pass.set_bind_group(0, &shared_bg, &[off(i)]);
                                pass.dispatch_workgroups(1, 1, 1);
                            }
                        }
                        Scenario::PipelineSwitch => {
                            for i in 0..N {
                                pass.set_pipeline(&pipes[(i % 2) as usize]);
                                pass.set_bind_group(0, &shared_bg, &[off(i)]);
                                pass.dispatch_workgroups(1, 1, 1);
                            }
                        }
                        Scenario::DistinctBuffers => {
                            for i in 0..N {
                                pass.set_bind_group(0, &own_bg[i as usize], &[off(i)]);
                                pass.dispatch_workgroups(1, 1, 1);
                            }
                        }
                        Scenario::OneBigDispatch => {
                            pass.set_bind_group(0, &shared_bg, &[0]);
                            pass.dispatch_workgroups(N, 1, 1);
                        }
                        Scenario::PassPerDispatch => unreachable!(),
                    }
                }
            }
            enc.resolve_query_set(&qs, 0..2, &resolve, 0);
            let t1 = Instant::now();
            let cb = enc.finish();
            let t2 = Instant::now();
            g.queue.submit([cb]);
            let t3 = Instant::now();
            let raw = g.read_buffer(&resolve, 16); // waits for the GPU (outside the timed span)
            let t4 = Instant::now();
            let ticks: &[u64] = bytemuck::cast_slice(&raw);
            if f >= WARMUP {
                wall.push((t4 - t2).as_secs_f64() * 1e3);
                let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1e3;
                rec.push(ms(t0, t1));
                fin.push(ms(t1, t2));
                sub.push(ms(t2, t3));
                total.push(ms(t0, t3));
                gpu.push(ticks[1].saturating_sub(ticks[0]) as f64 * period / 1e6);
            }
        }
        let clocks = clocks.stop();
        let errs = g.take_errors();
        let row = serde_json::json!({
            "scenario": id, "desc": desc, "dispatches": if *sc == Scenario::OneBigDispatch { 1 } else { N },
            "cpu_record_ms": crate::stats(&rec), "cpu_finish_ms": crate::stats(&fin),
            "cpu_submit_ms": crate::stats(&sub), "cpu_total_ms": crate::stats(&total),
            "gpu_ms": crate::stats(&gpu),
            "wall_submit_to_readback_ms": crate::stats(&wall), "gpu_clocks": clocks, "errors": errs,
        });
        eprintln!(
            "{id} {desc}: CPU total p50 {:.3} ms p95 {:.3} ms (record {:.3}, finish {:.3}, submit {:.3}); GPU p50 {:.3} ms",
            row["cpu_total_ms"]["p50"].as_f64().unwrap(),
            row["cpu_total_ms"]["p95"].as_f64().unwrap(),
            row["cpu_record_ms"]["p50"].as_f64().unwrap(),
            row["cpu_finish_ms"]["p50"].as_f64().unwrap(),
            row["cpu_submit_ms"]["p50"].as_f64().unwrap(),
            row["gpu_ms"]["p50"].as_f64().unwrap(),
        );
        eprintln!("   wall submit->readback p50 {:.3} ms", row["wall_submit_to_readback_ms"]["p50"].as_f64().unwrap());
        rows.push(row);
    }
    crate::write_json(
        "cpu.json",
        &serde_json::json!({
            "frames": FRAMES, "warmup": WARMUP, "uniform_stride": stride,
            "note": "An untimed heater dispatch (~1 ms) is submitted before every frame to hold GPU clocks up. CPU spans exclude GPU wait; GPU time is pass begin to pass end (first to last pass for D)",
            "scenarios": rows,
            "hazard_check": hazard,
        }),
    );
}
