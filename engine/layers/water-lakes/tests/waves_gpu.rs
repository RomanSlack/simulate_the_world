//! `water.waves` (shaders/waves.slang) against the CPU reference field (`waves.rs`, f64):
//! slopes of all three cascades at a time late in the 2,048 s period, where the integer
//! phase reduction matters. Needs a Vulkan device: `tools/gpu-lock --shared cargo test
//! -p stw-water-lakes --test waves_gpu` (or `STW_SOFTWARE=1` for llvmpipe).

use stw_render_core::GpuContext;
use stw_water_lakes::wave_pass::WaveGpu;
use stw_water_lakes::waves::{N, Spectrum, WaveField, WaveInput, WaveTime};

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
fn gpu_slopes_match_cpu() {
    if skip_gpu() {
        return;
    }
    let gpu = ctx();
    for &(u, x) in &[(3.9, 76.0), (3.0, 2_000.0), (10.0, 50_000.0)] {
        let mut sp = Spectrum::fit(WaveInput { u10: u, wind_dir: 0.7, fetch_m: x, depth_m: f64::INFINITY, body: 1 });
        let cm = stw_ocean::brdf::slope_variance_total([u as f32, 0.0], 0.0);
        sp.set_budget([cm[0] as f64, cm[1] as f64]);
        let mut field = WaveField::new(sp);
        let t = WaveTime::from_ticks(836_000_000_000_000 + 2_041_123_457);
        let w = WaveGpu::new(&gpu);
        w.upload(&gpu, &field);
        w.set_frame(&gpu, &field, t);
        let got = w.run_readback(&gpu);
        for c in [0, 1, 2, 4, 5] {
            // Progressively remove high frequencies from the CPU reference.
            if c >= 4 {
                let radius = if c == 4 { 20 } else { 8 };
                for (i, h) in field.cascades[0].h0.iter_mut().enumerate() {
                    let x = (i % N).min(N - i % N);
                    let y = (i / N).min(N - i / N);
                    if x * x + y * y > radius * radius { *h = Default::default(); }
                }
            }
            let g = field.grid(if c < 3 { c } else { 0 }, t);
            if c < 2 {
                let elevations = &got[3 * N * N..];
                let err2: f64 = elevations.iter().zip(&g.eta)
                    .map(|(pair, h)| (pair[c] as f64 - h).powi(2)).sum();
                let ref2: f64 = g.eta.iter().map(|h| h * h).sum();
                let relative = (err2 / ref2).sqrt();
                println!("wind {u} fetch {x} band {c} height rms {:.6} m relative error {relative:.5}", (ref2 / (N * N) as f64).sqrt());
                assert!(relative < 0.003);
            }
            let (mut err2, mut ref2, mut worst) = (0.0f64, 0.0f64, 0.0f64);
            for i in 0..N * N {
                let s = got[c * N * N + i];
                let d = [(s[0] as f64 - g.sx[i]), (s[1] as f64 - g.sy[i])];
                err2 += d[0] * d[0] + d[1] * d[1];
                ref2 += g.sx[i] * g.sx[i] + g.sy[i] * g.sy[i];
                worst = worst.max(d[0].abs().max(d[1].abs()));
            }
            let rel = (err2 / ref2.max(1e-20)).sqrt();
            println!("u {u} x {x} cascade {c}: rms slope {:.4}, relative rms error {rel:.2e}, worst {worst:.2e}", (ref2 / (2 * N * N) as f64).sqrt());
            // f16 storage (11-bit mantissa) and f32 phases: 1e-3 relative is the floor.
            assert!(rel < 3e-3, "cascade {c}: {rel}");
        }
    }
}
