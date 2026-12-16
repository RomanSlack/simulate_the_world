//! Export the `cumulus-box` reference volume (task clouds-0003): an 8 x 8 x 4 km box at
//! 25 m voxels (320 x 320 x 160) of extinction sigma_t in 1/m, written in Mitsuba 3's
//! `.vol` grid format, from the S9 CPU density (see s9_density.rs for provenance).
//!
//!     cargo run --release -- <out.vol>
//!
//! Box frame: local east-north-up tangent frame at the ground point below the S9 descent
//! column (40.668 N, 111.660 W, S9's spherical planet R = 6,371 km). x east, y north, z up,
//! box x, y in [-4000, 4000] m, z in [Z0, Z0 + 4000] m above the ground. The density is
//! evaluated at the exact ECEF point of every voxel centre (no flat-earth shortcut), with a
//! horizontal taper of TAPER_M at the side walls so the box does not cut clouds with flat
//! walls (the engine's bench scene must apply the same taper: `taper(x) * taper(y)`,
//! taper(d) = smoothstep(0, TAPER_M, distance to the nearest side wall)).
mod s9_density;

use glam::DVec3;
use s9_density::{Field, R_EARTH, unit_from_latlon};
use std::io::Write;

const SEED: u32 = 0x5339; // S9's seed
const LAT: f64 = 40.668;
const LON: f64 = -111.660;
const N_XY: usize = 320;
const N_Z: usize = 160;
const VOXEL_M: f64 = 25.0;
const Z0: f64 = 2000.0; // box bottom above ground; S9's cumulus field spans 2.4 to 5.4 km
const TAPER_M: f64 = 400.0;

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: cumulus-export <out.vol>");
    let t0 = std::time::Instant::now();
    let field = Field::new(SEED);
    eprintln!("field ready in {:.1} s", t0.elapsed().as_secs_f64());

    let up = unit_from_latlon(LAT, LON);
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let centre = up * R_EARTH;
    let half = N_XY as f64 * VOXEL_M * 0.5;

    let mut data = vec![0f32; N_XY * N_XY * N_Z];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let slab = N_XY * N_XY;
    std::thread::scope(|s| {
        for (t, part) in data.chunks_mut(slab * N_Z.div_ceil(threads)).enumerate() {
            let field = &field;
            s.spawn(move || {
                let k0 = t * N_Z.div_ceil(threads);
                for (idx, v) in part.iter_mut().enumerate() {
                    let k = k0 + idx / slab;
                    let j = (idx % slab) / N_XY;
                    let i = idx % N_XY;
                    let x = (i as f64 + 0.5) * VOXEL_M - half;
                    let y = (j as f64 + 0.5) * VOXEL_M - half;
                    let z = Z0 + (k as f64 + 0.5) * VOXEL_M;
                    let p = centre + east * x + north * y + up * z;
                    let (d, smax) = field.density(p);
                    let wall = (half - x.abs()).min(half - y.abs());
                    *v = (d * smax * smoothstep(0.0, TAPER_M, wall)) as f32;
                }
            });
        }
    });

    // Mitsuba 3 .vol: "VOL", version 3, encoding 1 (float32), xres, yres, zres, channels,
    // bounding box (xmin, ymin, zmin, xmax, ymax, zmax), then data with x fastest.
    // The bounding box is written in kilometres (the Mitsuba scene's unit); values stay in 1/m.
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out).unwrap());
    f.write_all(b"VOL").unwrap();
    f.write_all(&[3u8]).unwrap();
    for v in [1i32, N_XY as i32, N_XY as i32, N_Z as i32, 1] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    let hk = (half / 1000.0) as f32;
    let (z0k, z1k) = ((Z0 / 1000.0) as f32, ((Z0 + N_Z as f64 * VOXEL_M) / 1000.0) as f32);
    for v in [-hk, -hk, z0k, hk, hk, z1k] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    for v in &data {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    f.flush().unwrap();

    let nz = data.iter().filter(|&&v| v > 0.0).count();
    let max = data.iter().cloned().fold(0f32, f32::max);
    // column optical depth statistics (vertical, 25 m steps)
    let mut taus: Vec<f64> = (0..N_XY * N_XY)
        .map(|c| (0..N_Z).map(|k| data[k * slab + c] as f64 * VOXEL_M).sum())
        .collect();
    let cloudy = taus.iter().filter(|&&t| t > 0.1).count() as f64 / taus.len() as f64;
    taus.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| taus[((taus.len() - 1) as f64 * p) as usize];
    println!(
        "{{\"voxels_nonzero\":{nz},\"sigma_max_per_m\":{max},\"column_cloud_fraction_tau_gt_0.1\":{cloudy:.4},\
         \"column_tau_p50\":{:.3},\"column_tau_p90\":{:.3},\"column_tau_max\":{:.3},\"seconds\":{:.1}}}",
        pct(0.5),
        pct(0.9),
        pct(1.0),
        t0.elapsed().as_secs_f64()
    );
}
