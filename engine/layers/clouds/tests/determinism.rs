//! `clouds.determinism` (CPU parts): noise volume bytes and tables are a pure function of the
//! seed (identical across builds, pinned by a golden digest), and the density hash at 10^6
//! fixed points is the same on 1, 4 and 16 threads.

mod common;
use common::*;
use stw_clouds::{CloudNoise, CloudParams, cloud_density, layer_seed, NP_WORLD_SEED};

const GOLDEN: &str = include_str!("fixtures/noise_digest.txt");

fn noise_digest(n: &CloudNoise) -> (u64, u64) {
    let tex = fnv1a64(n.texels.iter().copied());
    let tables = fnv1a64(
        n.cdf
            .iter()
            .flat_map(|c| std::iter::once(c.r).chain(c.v.iter().copied()))
            .chain(n.inv_cdf0.iter().copied())
            .flat_map(|x| x.to_bits().to_le_bytes()),
    );
    (tex, tables)
}

#[test]
fn noise_volume_bytes_are_bit_identical() {
    let a = noise();
    let b = CloudNoise::volume(&layer_seed(NP_WORLD_SEED));
    assert!(a.texels == b, "volume differs between two builds in one process");
    let (tex, tables) = noise_digest(a);
    let line = format!("{tex:016x} {tables:016x}");
    println!("noise digest (texels, tables): {line}");
    assert_eq!(line, GOLDEN.trim(), "noise digest changed: bump NOISE_VERSION and re-record the fixture");
    // A different world seed gives a different volume.
    assert!(CloudNoise::volume(&layer_seed(1)) != a.texels);
}

/// Hash of quantized density (1e-4 /m steps) over `n` fixed points, evaluated on `threads`.
fn density_hash(n: usize, threads: usize) -> u64 {
    let noise = noise();
    let snap = synthetic();
    let p = CloudParams::default();
    let mut rng = Rng::new(0xc10d_0005);
    // Points in a 4 x 4 deg box around the Wasatch, 0 to 12 km, footprints 0 to 4 km.
    let pts: Vec<(glam::DVec3, f64)> = (0..n)
        .map(|_| {
            let lat = 38.6 + 4.0 * rng.f64();
            let lon = -113.7 + 4.0 * rng.f64();
            let h = 12_000.0 * rng.f64();
            let fp = if rng.next() & 1 == 0 { 0.0 } else { 4000.0 * rng.f64() };
            (ecef(lat, lon, h), fp)
        })
        .collect();
    let mut q = vec![0u32; n];
    let chunk = n.div_ceil(threads);
    std::thread::scope(|s| {
        for (ci, out) in q.chunks_mut(chunk).enumerate() {
            let pts = &pts;
            let p = &p;
            s.spawn(move || {
                for (k, o) in out.iter_mut().enumerate() {
                    let (x, fp) = pts[ci * chunk + k];
                    let d = cloud_density(x, 600.0, fp, p, snap, noise);
                    *o = (d.sigma_t_per_m as f64 * 1e4).round() as u32;
                }
            });
        }
    });
    let nonzero = q.iter().filter(|&&v| v > 0).count();
    assert!(nonzero > n / 20, "too few cloudy points ({nonzero}) to mean anything");
    fnv1a64(q.iter().flat_map(|v| v.to_le_bytes()))
}

#[test]
fn density_hash_same_on_1_4_16_threads() {
    let n: usize = std::env::var("STW_CLOUDS_HASH_POINTS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1_000_000);
    let h1 = density_hash(n, 1);
    let h4 = density_hash(n, 4);
    let h16 = density_hash(n, 16);
    println!("clouds.determinism CPU density hash over {n} points: {h1:016x} (1, 4, 16 threads)");
    assert_eq!(h1, h4);
    assert_eq!(h1, h16);
}
