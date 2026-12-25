//! ocean-0002: CPU and Slang `water_brdf_glint` agree within 1e-3 relative on
//! 10^6 random (wind, n, l, v) samples (GPU read-back). Skips without a GPU.
//! Run GPU tests through `tools/gpu-lock --shared`.

use stw_ocean::brdf;
use stw_ocean::gpu::{BrdfSample, OceanGpu};

/// SplitMix64, so the sample set is fixed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn hemisphere(&mut self) -> [f32; 3] {
        let z = self.next().max(1e-4);
        let p = 2.0 * std::f32::consts::PI * self.next();
        let r = (1.0 - z * z).sqrt();
        [r * p.cos(), r * p.sin(), z]
    }
}

/// `STW_SKIP_GPU=1` keeps the tests off the GPU.
fn skip_gpu() -> bool {
    use std::io::Write;
    let skip = std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

#[test]
fn cpu_gpu_brdf_agree() {
    if skip_gpu() {
        return;
    }
    let gpu = match OceanGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipping: {e}");
            return;
        }
    };
    let mut rng = Rng(0x0cea_0002);
    let n = 1_000_000;
    let samples: Vec<BrdfSample> = (0..n)
        .map(|_| {
            let w = 20.0 * rng.next();
            let a = 2.0 * std::f32::consts::PI * rng.next();
            let nw = 1.33 + 0.02 * rng.next();
            let surf = if rng.next() < 0.2 { rng.next() } else { 0.0 };
            let l = rng.hemisphere();
            let v = rng.hemisphere();
            BrdfSample {
                wind_n_surf: [w * a.cos(), w * a.sin(), nw, surf],
                l: [l[0], l[1], l[2], 0.0],
                v: [v[0], v[1], v[2], 0.0],
            }
        })
        .collect();
    let out = gpu.brdf(&samples);
    let (mut worst, mut counted, mut tiny) = (0.0f64, 0usize, 0usize);
    for (s, g) in samples.iter().zip(&out) {
        let sv = brdf::slope_variance_total([s.wind_n_surf[0], s.wind_n_surf[1]], s.wind_n_surf[3]);
        let l = [s.l[0], s.l[1], s.l[2]];
        let v = [s.v[0], s.v[1], s.v[2]];
        let c = brdf::water_brdf_glint(s.wind_n_surf[2], sv, l, v) as f64;
        let g = *g as f64;
        // Relative error where the BRDF is above f32's normal range with margin;
        // below 1e-30 (deep in the distribution's tail, invisible) absolute.
        if c > 1e-30 {
            worst = worst.max(((g - c) / c).abs());
            counted += 1;
        } else {
            tiny += 1;
            assert!(g.abs() < 1e-29, "tail value {g} vs {c}");
        }
    }
    eprintln!(
        "adapter {}; {counted} samples compared, {tiny} below 1e-30; worst relative error {worst:.3e}",
        gpu.adapter
    );
    assert!(worst < 1e-3, "worst relative CPU/GPU difference {worst}");
}
