//! CPU vs GPU parity of the grain function (S2 tolerance 0.37 mm for continuous values;
//! grain identity equal away from height ties). Needs a GPU: run it under
//! `tools/gpu-lock --shared`. Skips (passes with a note) when no adapter is found.

use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain_micro::ground::{Consts, OctCam, Schedule, point_sample};
use stw_terrain_micro::{GroundRecipe, MicroFrame, TerrainMicro, Tables};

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
fn gpu_matches_cpu_twin() {
    if skip_gpu() {
        return;
    }
    let Ok(gpu) = GpuContext::headless() else {
        eprintln!("no GPU adapter: skipped");
        return;
    };
    let mut graph = FrameGraph::new(&gpu, 4);
    let r = GroundRecipe::talus_broads_fork();
    let tables = Tables::build(&Consts::new(&r), 32);
    let micro = TerrainMicro::new(&gpu, &mut graph, 8, 8, r, Some(tables));
    let k = micro.consts.clone();
    let cam_xy = [-4_321.987_654, 11_002.5];
    let cams: Vec<OctCam> = k.oct.iter().map(|o| OctCam::new(cam_xy, o.cell as f64)).collect();
    let seed = 0xC0FF_EE00;
    let f = MicroFrame::for_probe(&k, seed, &cams);
    let mut x: u64 = 3;
    let mut u = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 11) as f64 / 9_007_199_254_740_992.0
    };
    let n = 8192;
    let pts: Vec<[f32; 4]> = (0..n)
        .map(|_| {
            let dist = 10f64.powf(-3.0 + 4.0 * u());
            let a = u() * std::f64::consts::TAU;
            let foot = if u() < 0.25 { -1.0 } else { dist * 1e-3 };
            [(dist * a.cos()) as f32, (dist * a.sin()) as f32, foot as f32, 0.0]
        })
        .collect();
    let g = micro.probe(&gpu, &f, &pts);
    let (mut max_dh, mut mismatch, mut grains) = (0.0f64, 0, 0);
    for (p, r) in pts.iter().zip(&g) {
        let w = if p[2] <= 0.0 { vec![1.0; k.oct.len()] } else { Schedule::new(&k).geom_weights(p[2] as f64) };
        let s = point_sample(&k, seed, &cams, &w, [p[0] as f64, p[1] as f64]);
        max_dh = max_dh.max((s.h - r[0][0] as f64).abs());
        let cpu = s.top.map(|t| (t.0 as i32, t.1.id));
        let gpu_top = if r[0][1] < 0.0 { None } else { Some((r[0][1] as i32, r[0][2].to_bits())) };
        if cpu.is_some() {
            grains += 1;
        }
        if cpu != gpu_top {
            mismatch += 1;
        }
    }
    eprintln!("{n} points ({grains} on grains): max |dh| {max_dh:.3e} m, top-grain mismatches {mismatch} on {}", gpu.adapter_info.name);
    assert!(grains > n / 4);
    assert!(max_dh < 0.37e-3, "max |dh| {max_dh}");
    assert!(mismatch * 1000 <= n, "{mismatch} mismatches");
}
