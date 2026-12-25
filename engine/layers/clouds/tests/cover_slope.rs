//! clouds_common.slang `CL_COV_SLOPE` (the march skips steps on it) bounds the slope of every
//! coverage octave of the noise volume.
mod common;
use stw_clouds::noise::{COVER_AMP, COVER_LAMBDA_M, N_CHANNELS, Q_SCALE, VOL_CELLS, VOL_N};

#[test]
fn cover_slope_bound() {
    let shader = include_str!("../shaders/clouds_common.slang");
    let tag = "CL_COV_SLOPE = float4(";
    let at = shader.find(tag).expect("CL_COV_SLOPE") + tag.len();
    let bound: Vec<f64> = shader[at..].split(')').next().unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect();
    let n = common::noise();
    let t = |x: usize, y: usize, z: usize, ch: usize| n.texels[(((z % VOL_N) * VOL_N + y % VOL_N) * VOL_N + x % VOL_N) * N_CHANNELS + ch] as f64;
    for k in 0..4 {
        // Per cell, the largest difference along each axis bounds the trilinear gradient.
        let mut worst = 0f64;
        for i in 0..VOL_N * VOL_N * VOL_N {
            let (x, y, z) = (i % VOL_N, i / VOL_N % VOL_N, i / VOL_N / VOL_N);
            let mut g = [0f64; 3];
            for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                g[0] = g[0].max((t(x + 1, y + a, z + b, k) - t(x, y + a, z + b, k)).abs());
                g[1] = g[1].max((t(x + a, y + 1, z + b, k) - t(x + a, y, z + b, k)).abs());
                g[2] = g[2].max((t(x + a, y + b, z + 1, k) - t(x + a, y + b, z, k)).abs());
            }
            worst = worst.max(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
        }
        let slope = COVER_AMP[k] * worst.sqrt() / Q_SCALE * VOL_N as f64 / (VOL_CELLS as f64 * COVER_LAMBDA_M[k]);
        println!("octave {k}: steepest slope {slope:.4e} per m, bound {:.4e}", bound[k]);
        assert!(slope <= bound[k], "octave {k}: {slope:.4e} > {:.4e}", bound[k]);
    }
}

/// `CL_RIDGE_SLOPE` bounds the slope of the ridge map, where the map is installed.
#[test]
fn ridge_slope_bound() {
    let Some(map) = stw_clouds::orography::Orography::load() else { return };
    let n = stw_clouds::orography::N;
    let t = |x: usize, y: usize| {
        let k = 2 * (y * n + x);
        f64::from(stw_clouds::snapshot::f16_to_f32(u16::from_le_bytes([map.0[k], map.0[k + 1]])))
    };
    let mut worst = 0f64;
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let gx = (t(x + 1, y) - t(x, y)).abs().max((t(x + 1, y + 1) - t(x, y + 1)).abs());
            let gy = (t(x, y + 1) - t(x, y)).abs().max((t(x + 1, y + 1) - t(x + 1, y)).abs());
            worst = worst.max(gx.hypot(gy));
        }
    }
    let slope = worst / stw_clouds::orography::STEP_M;
    println!("ridge map: steepest slope {slope:.3e} km per m");
    assert!(slope <= 1.5e-3, "{slope:.3e}");
}
