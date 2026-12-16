//! Q2: the same 8-octave gradient-noise fBm heightfield (4096 x 4096) through
//! five shader paths. For each: does it compile and run, does the output match
//! the hand-written WGSL baseline and a CPU reference, and GPU time.

use std::borrow::Cow;
use std::time::Instant;
use wgpu::util::DeviceExt;

const SIZE: u32 = 4096;
const ORIGIN: [i32; 2] = [-1_234_567, 7_654_321]; // arbitrary world tile, includes negatives
const SEED: u32 = 20261210;
// GPU clocks drop to P5 (~1.5 GHz or lower) when idle and inflate timings
// several-fold. So every timed batch is one submission: WARMUP untimed
// dispatches first (keeps the GPU at full clock), then PER_ROUND timed ones
// back to back.
const WARMUP: usize = 50;
const ROUNDS: usize = 3;
const PER_ROUND: usize = 100; // 300 timed dispatches per path

const SLANG_WGSL: &str = include_str!("../shaders/gen/terrain_slang.wgsl");
const SLANG_SPV: &[u8] = include_bytes!("../shaders/gen/terrain_slang.spv");
const HAND_WGSL: &str = include_str!("../shaders/terrain.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    origin: [i32; 2],
    seed: u32,
    size: u32,
}

const PATHS: &[(&str, &str)] = &[
    ("a", "Slang -> WGSL -> naga"),
    ("b", "Slang -> SPIR-V -> naga (spv-in)"),
    ("c", "Slang -> SPIR-V passthrough (no naga)"),
    ("d", "hand WGSL -> naga (baseline)"),
    ("e", "hand WGSL -> naga, runtime checks off"),
    ("f", "hand WGSL -> naga, only bounds checks off"),
    ("g", "hand WGSL -> naga, only loop bounding off"),
    ("h", "Slang -> SPIR-V -> naga, only loop bounding off"),
];

// ---- CPU reference: same operations, Rust f32 (no FMA contraction) ---------
fn hash3(x: u32, y: u32, s: u32) -> u32 {
    let mut h = x.wrapping_mul(0x8da6b343) ^ y.wrapping_mul(0xd8163841) ^ s.wrapping_mul(0xcb1ab31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    h
}
fn corner(cx: i32, cy: i32, ox: i32, oy: i32, fx: f32, fy: f32, seed: u32) -> f32 {
    let h = hash3((cx + ox) as u32, (cy + oy) as u32, seed);
    let k = (1.0f64 / 32767.5) as f32;
    let gx = (h & 0xffff) as f32 * k - 1.0;
    let gy = (h >> 16) as f32 * k - 1.0;
    gx * (fx - ox as f32) + gy * (fy - oy as f32)
}
fn noise(cx: i32, cy: i32, fx: f32, fy: f32, seed: u32) -> f32 {
    let fade = |f: f32| f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (ux, uy) = (fade(fx), fade(fy));
    let n00 = corner(cx, cy, 0, 0, fx, fy, seed);
    let n10 = corner(cx, cy, 1, 0, fx, fy, seed);
    let n01 = corner(cx, cy, 0, 1, fx, fy, seed);
    let n11 = corner(cx, cy, 1, 1, fx, fy, seed);
    let nx0 = n00 + (n10 - n00) * ux;
    let nx1 = n01 + (n11 - n01) * ux;
    nx0 + (nx1 - nx0) * uy
}
fn cpu_height(x: u32, y: u32) -> f32 {
    let (px, py) = (ORIGIN[0] + x as i32, ORIGIN[1] + y as i32);
    let (mut h, mut amp) = (0.0f32, 1.0f32);
    for o in 0..8u32 {
        let shift = 10 - o;
        let period = 1i32 << shift;
        let (fx, fy) = ((px & (period - 1)) as f32 / period as f32, (py & (period - 1)) as f32 / period as f32);
        h += amp * noise(px >> shift, py >> shift, fx, fy, SEED + o);
        amp *= 0.5;
    }
    h * 1500.0
}

fn compare(a: &[f32], b: &[f32]) -> serde_json::Value {
    let (mut max_abs, mut exact, mut sum_abs) = (0f64, 0usize, 0f64);
    for (x, y) in a.iter().zip(b) {
        let d = (*x as f64 - *y as f64).abs();
        max_abs = max_abs.max(d);
        sum_abs += d;
        if x.to_bits() == y.to_bits() {
            exact += 1;
        }
    }
    serde_json::json!({
        "max_abs_diff_m": max_abs,
        "mean_abs_diff_m": sum_abs / a.len() as f64,
        "bit_exact_fraction": exact as f64 / a.len() as f64,
    })
}

fn checksum(v: &[f32]) -> (f64, u64) {
    let sum = v.iter().map(|x| *x as f64).sum::<f64>();
    let mut fnv = 0xcbf29ce484222325u64;
    for x in v {
        fnv = (fnv ^ x.to_bits() as u64).wrapping_mul(0x100000001b3);
    }
    (sum, fnv)
}

pub fn run(inst: &wgpu::Instance) {
    let g = crate::gpu(
        crate::adapter(inst),
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::PASSTHROUGH_SHADERS,
    )
    .expect("terrain device");
    let d = &g.device;

    let params = Params { origin: ORIGIN, seed: SEED, size: SIZE };
    let ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::bytes_of(&params),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bytes = (SIZE as u64) * (SIZE as u64) * 4;
    let out = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("heights"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    // Explicit layout for every path (passthrough has no reflection).
    let bgl = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("terrain bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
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
    let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&bgl)],
        ..Default::default()
    });
    let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });

    // ---- Build the five pipelines ------------------------------------------
    let mut pipes: Vec<(usize, wgpu::ComputePipeline)> = Vec::new();
    let mut results: Vec<serde_json::Value> = Vec::new();
    for (i, (id, desc)) in PATHS.iter().enumerate() {
        let t0 = Instant::now();
        let module = match *id {
            "a" => d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("a"),
                source: wgpu::ShaderSource::Wgsl(SLANG_WGSL.into()),
            }),
            "b" => d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("b"),
                source: wgpu::util::make_spirv(SLANG_SPV),
            }),
            "c" => unsafe {
                d.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                    label: Some("c"),
                    entry_points: Cow::Owned(vec![wgpu::PassthroughShaderEntryPoint {
                        name: "main".into(),
                        workgroup_size: (8, 8, 1),
                    }]),
                    spirv: Some(wgpu::util::make_spirv_raw(SLANG_SPV)),
                    ..Default::default()
                })
            },
            "d" => d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("d"),
                source: wgpu::ShaderSource::Wgsl(HAND_WGSL.into()),
            }),
            "h" => unsafe {
                d.create_shader_module_trusted(
                    wgpu::ShaderModuleDescriptor { label: Some("h"), source: wgpu::util::make_spirv(SLANG_SPV) },
                    wgpu::ShaderRuntimeChecks { force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() },
                )
            },
            _ => unsafe {
                let checks = match *id {
                    "e" => wgpu::ShaderRuntimeChecks::unchecked(),
                    "f" => wgpu::ShaderRuntimeChecks { bounds_checks: false, ..wgpu::ShaderRuntimeChecks::checked() },
                    _ => wgpu::ShaderRuntimeChecks { force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() },
                };
                d.create_shader_module_trusted(
                    wgpu::ShaderModuleDescriptor { label: Some(id), source: wgpu::ShaderSource::Wgsl(HAND_WGSL.into()) },
                    checks,
                )
            },
        };
        let info = pollster::block_on(module.get_compilation_info());
        let msgs: Vec<String> = info.messages.iter().map(|m| m.message.clone()).collect();
        let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(id),
            layout: Some(&layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let build_ms = t0.elapsed().as_secs_f64() * 1e3;
        let errs = g.take_errors();
        eprintln!("path {id} ({desc}): build {build_ms:.1} ms, errors {errs:?}, messages {msgs:?}");
        let ok = errs.is_empty();
        results.push(serde_json::json!({
            "path": id, "desc": desc, "compiles": ok,
            "module_plus_pipeline_ms": build_ms, "errors": errs, "compilation_messages": msgs,
        }));
        if ok {
            pipes.push((i, pipe));
        }
    }

    // ---- Timing ------------------------------------------------------------
    let n_q = (2 * PER_ROUND) as u32;
    let qs = d.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: n_q });
    let resolve = d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: n_q as u64 * 8,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let period = g.ts_period_ns();
    let wg = SIZE / 8;
    let batch = |pipe: &wgpu::ComputePipeline, n: usize| -> Vec<f64> {
        let mut enc = d.create_command_encoder(&Default::default());
        for _ in 0..WARMUP {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(wg, wg, 1);
        }
        for k in 0..n {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &qs,
                    beginning_of_pass_write_index: Some(2 * k as u32),
                    end_of_pass_write_index: Some(2 * k as u32 + 1),
                }),
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(wg, wg, 1);
        }
        enc.resolve_query_set(&qs, 0..(2 * n as u32), &resolve, 0);
        g.queue.submit([enc.finish()]);
        let raw = g.read_buffer(&resolve, n as u64 * 16);
        let ticks: &[u64] = bytemuck::cast_slice(&raw);
        (0..n).map(|k| ticks[2 * k + 1].saturating_sub(ticks[2 * k]) as f64 * period / 1e6).collect()
    };
    let mut times: Vec<Vec<f64>> = vec![Vec::new(); PATHS.len()];
    for (_, p) in &pipes {
        batch(p, 10); // first-use costs (pipeline upload, page faults)
    }
    let clocks = crate::ClockSampler::start();
    for r in 0..ROUNDS {
        // Rotate the order each round so no path always runs first.
        for j in 0..pipes.len() {
            let (i, p) = &pipes[(j + r) % pipes.len()];
            times[*i].extend(batch(p, PER_ROUND));
        }
    }

    let clocks = clocks.stop();
    eprintln!("clocks during timing: {clocks}");

    // ---- Correctness -------------------------------------------------------
    eprintln!("computing CPU reference ({}x{})...", SIZE, SIZE);
    let t0 = Instant::now();
    let cpu: Vec<f32> = (0..SIZE * SIZE).map(|i| cpu_height(i % SIZE, i / SIZE)).collect();
    eprintln!("CPU reference: {:.1} s single-threaded", t0.elapsed().as_secs_f64());
    let mut outputs: Vec<Option<Vec<f32>>> = vec![None; PATHS.len()];
    for (i, p) in &pipes {
        let mut enc = d.create_command_encoder(&Default::default());
        enc.clear_buffer(&out, 0, None);
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(p);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(wg, wg, 1);
        }
        g.queue.submit([enc.finish()]);
        let raw = g.read_buffer(&out, bytes);
        outputs[*i] = Some(bytemuck::cast_slice::<u8, f32>(&raw).to_vec());
    }
    let errs = g.take_errors();
    if !errs.is_empty() {
        eprintln!("runtime errors: {errs:?}");
    }
    let base = outputs[3].clone().expect("baseline (d) must run");
    for (i, r) in results.iter_mut().enumerate() {
        if let Some(o) = &outputs[i] {
            let (sum, fnv) = checksum(o);
            r["runs"] = true.into();
            r["checksum_sum_m"] = sum.into();
            r["checksum_fnv64"] = format!("{fnv:016x}").into();
            r["vs_hand_wgsl"] = compare(o, &base);
            r["vs_cpu_reference"] = compare(o, &cpu);
            r["gpu_ms"] = crate::stats(&times[i]);
            r["gpu_ms_samples"] = times[i].clone().into();
            eprintln!(
                "path {}: p50 {:.4} ms p95 {:.4} ms, max|diff| vs d {:.3e}, vs cpu {:.3e}",
                PATHS[i].0,
                r["gpu_ms"]["p50"].as_f64().unwrap(),
                r["gpu_ms"]["p95"].as_f64().unwrap(),
                r["vs_hand_wgsl"]["max_abs_diff_m"].as_f64().unwrap(),
                r["vs_cpu_reference"]["max_abs_diff_m"].as_f64().unwrap(),
            );
        } else {
            r["runs"] = false.into();
        }
    }
    let (cs, cf) = checksum(&cpu);
    let (min, max) = base.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    crate::write_json(
        "terrain.json",
        &serde_json::json!({
            "grid": [SIZE, SIZE], "octaves": 8, "origin": ORIGIN, "seed": SEED,
            "untimed_warmup_dispatches_per_batch": WARMUP, "timed_per_path": ROUNDS * PER_ROUND,
            "gpu_clocks_during_timing": clocks,
            "cpu_reference": {"checksum_sum_m": cs, "checksum_fnv64": format!("{cf:016x}")},
            "height_range_m": [min, max],
            "paths": results,
        }),
    );
    heightfield_png(&base, min, max);
}

/// Hillshaded, hypsometric-tinted view of the baseline output, 1024 x 1024.
fn heightfield_png(h: &[f32], min: f32, max: f32) {
    let s = SIZE as usize;
    let out_w = 1024usize;
    let step = s / out_w;
    let spacing = 10.0f32; // metres per sample, for shading only
    let at = |x: usize, y: usize| h[y.min(s - 1) * s + x.min(s - 1)];
    let mut img = image::RgbImage::new(out_w as u32, out_w as u32);
    let ramp: [(f32, [f32; 3]); 6] = [
        (0.0, [0.16, 0.30, 0.20]),
        (0.30, [0.33, 0.48, 0.27]),
        (0.50, [0.62, 0.58, 0.40]),
        (0.68, [0.55, 0.43, 0.33]),
        (0.85, [0.62, 0.60, 0.58]),
        (1.0, [0.97, 0.97, 0.98]),
    ];
    let light = {
        let (az, el) = (315f32.to_radians(), 40f32.to_radians());
        [el.cos() * az.sin(), el.cos() * az.cos(), el.sin()]
    };
    for oy in 0..out_w {
        for ox in 0..out_w {
            let (x, y) = (ox * step, oy * step);
            let v = at(x, y);
            let dx = (at(x + step, y) - at(x.saturating_sub(step), y)) / (2.0 * step as f32 * spacing);
            let dy = (at(x, y + step) - at(x, y.saturating_sub(step))) / (2.0 * step as f32 * spacing);
            let n = [-dx, dy, 1.0];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let shade = ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / len).max(0.0);
            let t = (v - min) / (max - min);
            let mut c = ramp[0].1;
            for w in ramp.windows(2) {
                if t >= w[0].0 && t <= w[1].0 {
                    let k = (t - w[0].0) / (w[1].0 - w[0].0);
                    c = [0, 1, 2].map(|i| w[0].1[i] + (w[1].1[i] - w[0].1[i]) * k);
                }
            }
            let lum = 0.35 + 0.75 * shade;
            img.put_pixel(ox as u32, oy as u32, image::Rgb(c.map(|ch| ((ch * lum).clamp(0.0, 1.0) * 255.0) as u8)));
        }
    }
    let p = crate::out_dir().join("heightfield.png");
    img.save(&p).unwrap();
    eprintln!("wrote {}", p.display());
}
