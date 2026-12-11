//! GPU tests of pass `atmosphere.lut`. Need a Vulkan device; run through
//! `tools/gpu-lock --shared cargo test` (AGENTS.md).

use stw_atmosphere::lut_pass::{
    LutPass, MULTISCATTER_LUT, TRANSMITTANCE_LUT, import_luts, probe_transmittance, read_lut, shared_state,
};
use stw_atmosphere::model::{Model, build_multiscatter_lut};
use stw_atmosphere::AtmosphereParams;
use stw_render_core::{FrameGraph, GpuContext, register_pass};

/// SplitMix64: deterministic pseudo-random numbers for the sample set.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn graph_with_luts(gpu: &GpuContext, p: AtmosphereParams) -> (FrameGraph, stw_atmosphere::lut_pass::SharedLutState) {
    let mut g = FrameGraph::new(gpu, 8);
    import_luts(&mut g, gpu);
    let st = shared_state(p);
    register_pass(&mut g, Box::new(LutPass::new(gpu, st.clone())));
    (g, st)
}

/// `atmosphere.transmittance_err`: LUT (GPU, sampled through the hardware sampler) vs the
/// CPU integrator with 10,000 steps, at 1,000 random (height, direction) pairs that do
/// not hit the ground (the LUT's domain). Heights uniform in [0, top), directions uniform
/// on the sphere (rejecting ground hits).
fn transmittance_err(p: AtmosphereParams, n: usize, seed: u64) -> (f64, f64, f64, serde_json::Value) {
    let gpu = GpuContext::headless().expect("GPU");
    let (mut g, _) = graph_with_luts(&gpu, p);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    let m = Model::new(&p);
    let mut rng = Rng(seed);
    let mut q = Vec::with_capacity(n);
    let mut qd = Vec::with_capacity(n);
    while q.len() < n {
        let h = rng.next() * (m.top - m.bottom);
        let mu = rng.next() * 2.0 - 1.0;
        let r = m.bottom + h;
        if m.distance_to_ground(r, mu).is_some() {
            continue;
        }
        q.push([(h * 1e-3) as f32, mu as f32]);
        qd.push((r, mu));
    }
    let got = probe_transmittance(&gpu, g.resources().texture(TRANSMITTANCE_LUT), &p, &q);
    let mut errs = Vec::with_capacity(n * 3);
    let mut worst = (0.0, 0.0, 0.0, 0usize);
    for (k, &(r, mu)) in qd.iter().enumerate() {
        // Use the f32 query values the GPU saw, so the error is the LUT's, not the input rounding.
        let (rf, muf) = (m.bottom + q[k][0] as f64 * 1e3, q[k][1] as f64);
        let _ = (r, mu);
        let t = m.transmittance_to_top(rf, muf, 10_000);
        for c in 0..3 {
            let e = (got[k][c] as f64 - t[c]).abs() / t[c];
            errs.push(e);
            if e > worst.0 {
                worst = (e, rf - m.bottom, muf, c);
            }
        }
    }
    errs.sort_by(f64::total_cmp);
    let max = *errs.last().unwrap();
    let p99 = errs[(errs.len() as f64 * 0.99) as usize];
    let mean = errs.iter().sum::<f64>() / errs.len() as f64;
    let info = serde_json::json!({
        "metric": "atmosphere.transmittance_err", "pairs": n, "seed": seed,
        "max_rel": max, "p99_rel": p99, "mean_rel": mean,
        "worst": {"height_m": worst.1, "mu": worst.2, "channel": worst.3},
        "adapter": gpu.adapter_info.name,
    });
    (max, p99, mean, info)
}

#[test]
fn transmittance_err_natural_present() {
    let (max, _, _, info) = transmittance_err(AtmosphereParams::natural_present_slc(), 1000, 20261210);
    println!("{info}");
    assert!(max <= 0.005, "atmosphere.transmittance_err max {max} > 0.5%: {info}");
}

#[test]
fn transmittance_err_hillaire_constants() {
    let (max, _, _, info) = transmittance_err(AtmosphereParams::hillaire2020(), 1000, 20261210);
    println!("{info}");
    assert!(max <= 0.005, "atmosphere.transmittance_err max {max} > 0.5%: {info}");
}

#[test]
fn pass_skips_when_params_unchanged() {
    let gpu = GpuContext::headless().expect("GPU");
    let (mut g, st) = graph_with_luts(&gpu, AtmosphereParams::natural_present_slc());
    for _ in 0..4 {
        g.run_frame(&gpu).unwrap();
    }
    assert_eq!(st.lock().unwrap().recomputes, 1);
    st.lock().unwrap().params.mie_g = 0.7;
    g.run_frame(&gpu).unwrap();
    g.run_frame(&gpu).unwrap();
    assert_eq!(st.lock().unwrap().recomputes, 2);
    g.finish(&gpu);
    // Skipped frames record no dispatch.
    let t = g.drain_timings();
    let dispatches: Vec<u32> = t.iter().map(|f| f.dispatches).collect();
    assert_eq!(dispatches, vec![2, 0, 0, 0, 2, 0], "{dispatches:?}");
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn multiscatter_gpu_matches_cpu() {
    let p = AtmosphereParams::natural_present_slc();
    let gpu = GpuContext::headless().expect("GPU");
    let (mut g, _) = graph_with_luts(&gpu, p);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let t = read_lut(&gpu, g.resources().texture(TRANSMITTANCE_LUT));
    let ms_gpu = read_lut(&gpu, g.resources().texture(MULTISCATTER_LUT));
    // CPU builder from the same (GPU) transmittance LUT, so only the MS kernel is compared.
    let ms_cpu = build_multiscatter_lut(&p, &t, 32, 32, 8, 20);
    let mut worst = 0.0f64;
    let peak = ms_cpu.data.iter().map(|v| v[2]).fold(0.0f32, f32::max) as f64;
    for (a, b) in ms_gpu.data.iter().zip(&ms_cpu.data) {
        for c in 0..3 {
            // Relative to the channel's peak: texels in the Earth's shadow are ~0.
            worst = worst.max((a[c] as f64 - b[c] as f64).abs() / peak);
        }
    }
    println!("{{\"multiscatter_gpu_vs_cpu_max_rel_to_peak\": {worst}}}");
    assert!(worst < 0.005, "MS LUT GPU vs CPU {worst}");
}
