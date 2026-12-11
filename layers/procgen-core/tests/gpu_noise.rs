//! procgen-core-0005: GPU f32 noise against the CPU f64 reference.
//! Metric: `procgen-core/noise_cpu_gpu_max_err` over 10^7 samples with
//! wavelengths 2^1 to 2^32 finest units (sample g uses w = 1 + g % 32),
//! plus an fbm table with every transform, and (procgen-core-0007) 10^7
//! samples pushed onto face edges and cube corners.

mod common;
use common::{gpu::gpu, *};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::*;

const SPV: &[u8] = include_bytes!("../shaders/gen/test_noise.spv");
const CHUNK: u32 = 64 * 65535;

fn params(
    ls: &LayerSeed,
    base: u32,
    mode: u32,
    table: &[OctaveSpec],
    vsw: u32,
    morph: f32,
) -> Vec<u32> {
    let mut p = vec![
        ls.state[0],
        ls.state[1],
        ls.state[2],
        ls.state[3],
        0,
        base,
        mode,
        table.len() as u32,
        vsw,
        morph.to_bits(),
    ];
    for o in table {
        p.extend([o.w, o.amp.to_bits(), o.transform.code()]);
    }
    p
}

/// Runs `total` samples; calls `check(g, gpu_sample)` for each.
fn run(
    g: &gpu::Gpu,
    total: u32,
    mode: u32,
    table: &[OctaveSpec],
    vsw: u32,
    morph: f32,
    mut check: impl FnMut(u32, [f32; 3]),
) {
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let mut base = 0;
    while base < total {
        let n = CHUNK.min(total - base);
        let p = params(&ls, base, mode, table, vsw, morph);
        let out = g.run(SPV, "noise_main", &[&p], n as usize * 3, n.div_ceil(64));
        for t in 0..n as usize {
            let s = [
                f32::from_bits(out[3 * t]),
                f32::from_bits(out[3 * t + 1]),
                f32::from_bits(out[3 * t + 2]),
            ];
            check(base + t as u32, s);
        }
        base += n;
    }
}

/// gnoise parity for one sampling mode (0: uniform points, 2: points pushed
/// onto face edges and cube corners, where cross-face lattice corners and the
/// missing-diagonal rule are exercised). Returns (max error, derivative error).
fn gnoise_parity(g: &gpu::Gpu, mode: u32, total: u32) -> (f64, f64) {
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let mut worst = [0f64; 33];
    let mut worst_deriv_rel = 0f64;
    let mut cross_face = 0u64;
    run(g, total, mode, &[], 0, 1.0, |gi, s| {
        let p = if mode == 2 {
            sample_point_edge(gi)
        } else {
            sample_point(gi)
        };
        let w = 1 + gi % 32;
        let os = octave_seed(&ls, w, 0);
        let c = octave_cell(p.face, p.i, p.j, w, os);
        let n = 1i64 << (32 - w);
        if c.ix < 0 || c.iy < 0 || c.ix + 1 >= n || c.iy + 1 >= n {
            cross_face += 1;
        }
        let r = gnoise_ref(p.face, p.i, p.j, [p.sub[0] as f64, p.sub[1] as f64], w, os);
        let e = (s[0] as f64 - r.v).abs();
        worst[w as usize] = worst[w as usize].max(e);
        let scale = (1u64 << w) as f64; // derivative per wavelength
        worst_deriv_rel = worst_deriv_rel
            .max((s[1] as f64 - r.d_di).abs() * scale)
            .max((s[2] as f64 - r.d_dj).abs() * scale);
    });
    let max = worst.iter().cloned().fold(0.0, f64::max);
    println!(
        "procgen-core/noise_cpu_gpu_max_err mode {mode} on {} ({total} samples, w 1..32, {cross_face} in cells with off-face corners) = {max:.3e} x amplitude",
        g.name
    );
    println!(
        "  per w: {:?}",
        worst[1..]
            .iter()
            .map(|e| format!("{e:.1e}"))
            .collect::<Vec<_>>()
    );
    println!("  derivative max error per wavelength = {worst_deriv_rel:.3e}");
    (max, worst_deriv_rel)
}

#[test]
fn gpu_gnoise_matches_f64_reference() {
    let Some(g) = gpu() else { return };
    let total: u32 = std::env::var("STW_NOISE_SAMPLES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000_000);
    for mode in [0, 2] {
        let (max, deriv) = gnoise_parity(&g, mode, total);
        assert!(max <= 1e-6, "mode {mode}: {max}");
        assert!(deriv <= 1e-5, "mode {mode}: {deriv}");
    }
}


#[test]
fn gpu_fbm_matches_f64_reference() {
    let Some(g) = gpu() else { return };
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let transforms = [
        Transform::Plain,
        Transform::Ridged,
        Transform::Billow,
        Transform::RidgedSquared,
        Transform::S1Ridged,
    ];
    // 24 octaves, w = 31 down to 8, amplitude halving per octave from 900.
    let table: Vec<OctaveSpec> = (0..24)
        .map(|o| OctaveSpec {
            w: 31 - o,
            amp: 900.0 * 0.5f32.powi(o as i32),
            transform: transforms[o as usize % 5],
        })
        .collect();
    let amp_sum: f64 = table.iter().map(|o| o.amp as f64).sum();
    let (vsw, morph) = (10, 0.37);
    let mut worst = 0f64;
    run(&g, 1_000_000, 1, &table, vsw, morph, |gi, s| {
        let r = fbm_ref(&sample_point(gi), &table, vsw, morph, &ls, 0);
        worst = worst.max((s[0] as f64 - r.v).abs());
    });
    println!(
        "fbm (24 octaves, all transforms) GPU vs f64: max err {worst:.3e} = {:.3e} x amplitude sum",
        worst / amp_sum
    );
    assert!(worst / amp_sum <= 1e-6);
}
