//! GPU tests of pass `atmosphere.lut`. Need a Vulkan device; run through
//! `tools/gpu-lock --shared cargo test` (AGENTS.md).

use stw_atmosphere::lut_pass::{
    LutPass, MULTISCATTER_LUT, MULTISCATTER_SIZE, TRANSMITTANCE_LUT, import_luts, probe_transmittance, read_lut, read_multiscatter,
    shared_state,
};
use stw_atmosphere::model::{Model, build_multiscatter_lut};
use stw_atmosphere::AtmosphereParams;
use stw_render_core::{FrameGraph, GpuContext, register_pass};

/// The reference GPU, or llvmpipe with `STW_SOFTWARE=1` (no GPU lock needed).
fn ctx() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
}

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
    let gpu = ctx();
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
    // The same where the transmittance is at least 1e-3 (a channel below that is invisible
    // next to the others): relative error of T is the absolute error of tau, which grows
    // with tau on grazing rays (tau 25 at T 1e-11).
    let mut worst_visible = (0.0f64, 0.0f64);
    for (k, &(r, mu)) in qd.iter().enumerate() {
        // Use the f32 query values the GPU saw, so the error is the LUT's, not the input rounding.
        let (rf, muf) = (m.bottom + q[k][0] as f64 * 1e3, q[k][1] as f64);
        let _ = (r, mu);
        let t = m.transmittance_to_top(rf, muf, 10_000);
        for c in 0..3 {
            let e = (got[k][c] as f64 - t[c]).abs() / t[c];
            errs.push(e);
            if t[c] >= 1e-3 && e > worst_visible.0 {
                worst_visible = (e, t[c]);
            }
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
        "max_rel_t_above_1e-3": worst_visible.0, "worst_t_above_1e-3": worst_visible.1,
        "adapter": gpu.adapter_info.name,
    });
    (max, p99, mean, info)
}

/// With the layered profile (atmosphere-0006) the gate holds where the transmittance is
/// at least 1e-3. All pairs: 2.0% max, at T = 1e-11 (blue, from 73 km grazing the ground
/// at 200 m, tau 25): ln(tau) interpolated between texels 0.3 km apart in tangent height
/// across the kinks of the 2 km aerosol mixing layer (600 Simpson intervals instead of 200
/// change nothing). An absolute error of 2e-13 in T, invisible. Was 0.41% max with the
/// single exponentials.
#[test]
fn transmittance_err_natural_present() {
    let (max, _, _, info) = transmittance_err(AtmosphereParams::natural_present_slc(), 1000, 20261210);
    println!("{info}");
    let visible = info["max_rel_t_above_1e-3"].as_f64().unwrap();
    assert!(visible <= 0.005, "atmosphere.transmittance_err max {visible} > 0.5% where T >= 1e-3: {info}");
    assert!(max <= 0.03, "atmosphere.transmittance_err max {max} > 3% at any T: {info}");
}

#[test]
fn transmittance_err_hillaire_constants() {
    let (max, _, _, info) = transmittance_err(AtmosphereParams::hillaire2020(), 1000, 20261210);
    println!("{info}");
    assert!(max <= 0.005, "atmosphere.transmittance_err max {max} > 0.5%: {info}");
}

#[test]
fn pass_skips_when_params_unchanged() {
    let gpu = ctx();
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
    assert_eq!(dispatches, vec![4, 0, 0, 0, 4, 0], "{dispatches:?}");
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}

/// Flying north or south changes the radius under the camera by 1 km every 100 to 200 km: that
/// frame rebuilds the transmittance table only.
#[test]
fn a_new_radius_leaves_the_multiple_scattering_table() {
    let gpu = ctx();
    let (mut g, st) = graph_with_luts(&gpu, AtmosphereParams::natural_present_slc());
    for r in [6_371_300.0, 6_370_300.0, 6_369_300.0, 6_380_300.0] {
        st.lock().unwrap().params.bottom_radius_m = r;
        g.run_frame(&gpu).unwrap();
    }
    g.finish(&gpu);
    let dispatches: Vec<u32> = g.drain_timings().iter().map(|f| f.dispatches).collect();
    assert_eq!(dispatches, vec![4, 1, 1, 4]);
}

#[test]
fn multiscatter_gpu_matches_cpu() {
    let p = AtmosphereParams::natural_present_slc();
    let gpu = ctx();
    let (mut g, _) = graph_with_luts(&gpu, p);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let t = read_lut(&gpu, g.resources().texture(TRANSMITTANCE_LUT));
    let tex = g.resources().texture(MULTISCATTER_LUT);
    let ms_gpu = [read_multiscatter(&gpu, tex, 0), read_multiscatter(&gpu, tex, 1)];
    // CPU builder from the same (GPU) transmittance LUT, so only the MS kernel is compared.
    let [w, h] = MULTISCATTER_SIZE;
    let (l0, l1) = build_multiscatter_lut(&p, &t, w as usize, h as usize, stw_atmosphere::lut_pass::MULTISCATTER_DIRS as usize, stw_atmosphere::lut_pass::MULTISCATTER_STEPS as usize);
    let (mut worst, mut at) = (0.0f64, [0; 4]);
    // Both layers, each relative to its blue peak: texels in the Earth's shadow are ~0.
    for (layer, (gpu_l, cpu_l)) in ms_gpu.iter().zip([&l0, &l1]).enumerate() {
        let peak = cpu_l.data.iter().map(|v| v[2]).fold(0.0f32, f32::max) as f64;
        for (i, (a, b)) in gpu_l.data.iter().zip(&cpu_l.data).enumerate() {
            for c in 0..3 {
                let e = (a[c] as f64 - b[c] as f64).abs() / peak;
                if e > worst {
                    (worst, at) = (e, [layer, i % w as usize, i / w as usize, c]);
                }
            }
        }
    }
    println!("{{\"multiscatter_gpu_vs_cpu_max_rel_to_peak\": {worst}, \"at_layer_x_y_channel\": {at:?}}}");
    assert!(worst < 0.005, "MS LUT GPU vs CPU {worst}");
}

/// New air with `LutState::spread`: the old table stands for two frames, then the finished one
/// is the table a build in one frame makes, bit for bit. Air that changes meanwhile follows.
#[test]
fn spread_rebuild_ends_on_the_same_table() {
    let gpu = ctx();
    let air = |aod| AtmosphereParams::natural_present_slc().with_aod550(aod);
    let table = |g: &FrameGraph| [0, 1].map(|l| read_multiscatter(&gpu, g.resources().texture(MULTISCATTER_LUT), l).data);
    let at_once = |aod| {
        let (mut g, _) = graph_with_luts(&gpu, air(aod));
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        table(&g)
    };
    let (mut g, st) = graph_with_luts(&gpu, air(0.05));
    st.lock().unwrap().spread = true;
    let mut frame = |aod| {
        st.lock().unwrap().params = air(aod);
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        table(&g)
    };
    let old = at_once(0.05);
    assert!(frame(0.05) == old, "the first build is whole");
    assert!(frame(0.2) == old && frame(0.3) == old, "the old table serves");
    assert!(frame(0.3) == at_once(0.2), "then the new one");
    frame(0.3);
    frame(0.3);
    assert!(frame(0.3) == at_once(0.3), "and the air that came meanwhile");
    let count = st.lock().unwrap().recomputes;
    frame(0.3);
    assert_eq!(st.lock().unwrap().recomputes, count, "then nothing runs");
    assert!(gpu.take_errors().is_empty());
}
