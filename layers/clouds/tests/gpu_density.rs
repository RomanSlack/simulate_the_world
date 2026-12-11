//! `clouds.determinism` GPU part: Slang `cloud_density` (f32, anchor-relative) against the f64
//! CPU reference. Contract tolerance (spec Outputs): max |GPU - CPU| <= 1% of the maximum
//! extinction in the test set. Uses the default-day ERA5 snapshot (18 UTC) when present under
//! $STW_DATA, else the synthetic one; prints which.

mod common;
use common::{gpu::gpu, *};
use glam::DVec3;
use stw_clouds::gpu::GpuInputs;
use stw_clouds::snapshot::GRID_DEG;
use stw_clouds::{CloudParams, Snapshot, cloud_density};

const SPV: &[u8] = include_bytes!("../shaders/gen/test_density.spv");
const N: usize = 200_000;
const DT_S: f64 = 1234.5;

fn run(snap: &Snapshot, label: &str, max_horizontal_m: f64) -> (f64, f64, f64, usize) {
    let Some(g) = gpu() else {
        return (0.0, 0.0, 0.0, 0);
    };
    let noise = noise();
    let p = CloudParams::default();
    let anchor = ecef(TWIN_PEAKS.0, TWIN_PEAKS.1, 3000.0);
    // Window of nodes around the anchor: 2 deg each way.
    let i_c = ((90.0 - TWIN_PEAKS.0) / GRID_DEG).round() as usize;
    let j_c = ((TWIN_PEAKS.1.rem_euclid(360.0)) / GRID_DEG).round() as usize;
    let window = (i_c - 8, j_c - 8, 17, 17);
    let inp = GpuInputs::new(anchor, DT_S, window, &p, snap, noise);
    let up = anchor.normalize();
    let east = DVec3::new(-anchor.y, anchor.x, 0.0).normalize();
    let north = up.cross(east);
    let mut rng = Rng::new(0x9e0_0005);
    let mut pts = Vec::with_capacity(N * 4);
    let mut cpu = Vec::with_capacity(N);
    for _ in 0..N {
        let e = (2.0 * rng.f64() - 1.0) * max_horizontal_m;
        let n = (2.0 * rng.f64() - 1.0) * max_horizontal_m;
        let u = -2500.0 + 12_000.0 * rng.f64();
        let o = (east * e + north * n + up * u).as_vec3(); // the f32 offset both sides use
        let fp = match rng.next() % 4 {
            0 => 0.0,
            1 => 300.0 * rng.f64(),
            2 => 3000.0 * rng.f64(),
            _ => 20_000.0 * rng.f64(),
        } as f32;
        pts.extend([o.x, o.y, o.z, fp]);
        let x = anchor + o.as_dvec3();
        cpu.push(cloud_density(x, DT_S, fp as f64, &p, snap, noise));
    }
    let pts_u: Vec<u32> = pts.iter().map(|v| v.to_bits()).collect();
    let mut out = Vec::with_capacity(2 * N);
    let chunk = 64 * 65535 / 2;
    for start in (0..N).step_by(chunk) {
        let n = chunk.min(N - start);
        let r = g.run(
            SPV,
            "density_main",
            &[&inp.params, &inp.volume, bytemuck::cast_slice(&inp.tables), bytemuck::cast_slice(&inp.window), &pts_u[4 * start..4 * (start + n)]],
            2 * n,
            (n as u32).div_ceil(64),
        );
        out.extend(r.into_iter().map(f32::from_bits));
    }
    let mut max_sigma = 0f64;
    let mut max_err = 0f64;
    let mut sum_err = 0f64;
    let mut cloudy = 0;
    for (k, c) in cpu.iter().enumerate() {
        let gs = out[2 * k] as f64;
        let cs = c.sigma_t_per_m as f64;
        max_sigma = max_sigma.max(cs);
        let e = (gs - cs).abs();
        max_err = max_err.max(e);
        sum_err += e;
        if cs > 0.0 {
            cloudy += 1;
        }
    }
    println!(
        "{label} on {}: {N} points within {:.0} km, {cloudy} cloudy; max sigma_t {max_sigma:.5} /m; \
         max |GPU - CPU| {max_err:.3e} /m = {:.4}% of max; mean {:.3e} /m",
        g.name,
        max_horizontal_m / 1000.0,
        100.0 * max_err / max_sigma.max(1e-30),
        sum_err / N as f64
    );
    (max_sigma, max_err, sum_err / N as f64, cloudy)
}

#[test]
fn gpu_density_matches_cpu_reference() {
    let mut cases = vec![(synthetic_calibrated(), "synthetic snapshot, calibrated block")];
    match real_snapshot() {
        Some(s) => cases.push((s, "ERA5 2012-06-25 18 UTC (uncalibrated)")),
        None => println!("no ERA5 snapshot under $STW_DATA: synthetic only"),
    }
    for (snap, label) in cases {
        for range in [20_000.0, 50_000.0] {
            let (max_sigma, max_err, _, cloudy) = run(snap, label, range);
            if cloudy == 0 && max_sigma == 0.0 {
                return; // GPU skipped
            }
            assert!(cloudy > N / 50, "too few cloudy points");
            assert!(max_err <= 0.01 * max_sigma, "{max_err} > 1% of {max_sigma}");
        }
    }
}
