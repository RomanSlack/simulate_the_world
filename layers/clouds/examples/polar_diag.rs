//! Diagnosis of `clouds.cover_vs_source` near the poles (clouds-0009).
//!
//! cargo run --release -p stw-clouds --example polar_diag -- [snapshot.stwc] [iterations] [rows]
//!
//! Calibrates the north cap (rows 0..rows, all columns), then reports per-row error of the
//! metric (`metrics::cell_cover`, 1 km) over rows 0..rows-2 (one row of margin), and for the
//! worst cells the realized response of the cell fraction to a uniform offset shift.
//! `DIAG_SLOPE=1`: only the realized-over-global slope ratio per latitude band (offset 0).
//! `DIAG_OUT=path`: also write per-cell max |error| over layers (f32, rows-1 x 1440) for
//! `pipeline/clouds/plot_clouds.py polar`.

use stw_clouds::calibrate::calibrate;
use stw_clouds::density::R_COV;
use stw_clouds::metrics::cell_cover;
use stw_clouds::snapshot::{GRID_DEG, NLAT, NLON};
use stw_clouds::{CloudNoise, NP_WORLD_SEED, Snapshot, layer_seed};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

/// Cell fraction of layer `l` over cell (i, j) at 1 km with `d` added to both offset slots.
fn cell_shifted(s: &Snapshot, noise: &CloudNoise, l: usize, i: usize, j: usize, d: f64) -> f64 {
    let lat_c = 90.0 - GRID_DEG * i as f64;
    let lon_c = GRID_DEG * j as f64;
    let n_lat = 28;
    let (mut sw, mut sp) = (0.0, 0.0);
    for a in 0..n_lat {
        let lat = (lat_c - GRID_DEG / 2.0 + GRID_DEG * (a as f64 + 0.5) / n_lat as f64).clamp(-90.0, 90.0);
        let cl = lat.to_radians().cos();
        let n_lon = ((GRID_DEG * 111_195.0 * cl / 1000.0).round() as usize).max(4);
        for b in 0..n_lon {
            let lon = lon_c - GRID_DEG / 2.0 + GRID_DEG * (b as f64 + 0.5) / n_lon as f64;
            let pos = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
            let x = (pos / pos.length() * R_COV).to_array();
            let c = s.column(lat, lon).layers[l];
            let off = [c.noise_offset[0] + d, c.noise_offset[1] + d];
            let p = noise.coverage(l, x, c.cover_lod0, c.cover, off, 1000.0);
            let w = cl / n_lon as f64;
            sw += w;
            sp += w * p;
        }
    }
    sp / sw
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data: std::path::PathBuf =
        std::env::var_os("STW_DATA").map(Into::into).unwrap_or_else(|| "/data/stw".into());
    let path = args
        .get(1)
        .filter(|a| !a.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| data.join("derived/clouds/snapshots/era5-2012-06-25T18.stwc"));
    let iterations: usize = args.get(2).map(|a| a.parse().unwrap()).unwrap_or(3);
    let rows: usize = args.get(3).map(|a| a.parse().unwrap()).unwrap_or(24);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
    let mut s = Snapshot::read_file(&path).expect("read snapshot");
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    if std::env::var_os("DIAG_SLOPE").is_some() {
        // Realized slope of the cell fraction vs a uniform offset shift (central difference,
        // +-0.05), over the slope calibration assumes (pdf of D_0 at the node's threshold), at
        // offset 0, for cells with 0.1 < cover < 0.9, every 7th column.
        for (name, band) in [("polar 85-90N", 0..21usize), ("70-75N", 60..81), ("35-40N", 200..221), ("equator", 355..366)] {
            let mut r = Vec::new();
            for i in band {
                for j in (0..NLON).step_by(7) {
                    for l in 0..3 {
                        let c = s.layers[l].cover[i * NLON + j] as f64;
                        if !(0.1..0.9).contains(&c) {
                            continue;
                        }
                        let real = (cell_shifted(&s, &noise, l, i, j, -0.05) - cell_shifted(&s, &noise, l, i, j, 0.05)) / 0.1;
                        r.push(real / noise.pdf0(noise.inv_cdf(1.0 - c)));
                    }
                }
            }
            r.sort_by(|a, b| a.total_cmp(b));
            let q = |f: f64| r[((r.len() - 1) as f64 * f) as usize];
            println!(
                "slope ratio realized/assumed, {name}: n {} p05 {:.2} p25 {:.2} median {:.2} p75 {:.2} p95 {:.2} max {:.2}; share > 2: {:.3}",
                r.len(), q(0.05), q(0.25), q(0.5), q(0.75), q(0.95), q(1.0),
                r.iter().filter(|&&x| x > 2.0).count() as f64 / r.len() as f64
            );
        }
        return;
    }
    let t = std::time::Instant::now();
    let hist = calibrate(&mut s, &noise, 0..rows, 0..NLON, iterations, threads);
    for (state, st) in &hist {
        println!("state {state}: (MAE, max, mean) per layer {st:.4?}");
    }
    println!("calibrated rows 0..{rows} in {:.0} s", t.elapsed().as_secs_f64());
    let eval_rows = rows.saturating_sub(1).min(NLAT);
    let mut errs: Vec<(f64, usize, usize, usize)>;
    {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let next = AtomicUsize::new(0);
        let acc = Mutex::new(Vec::new());
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= eval_rows * NLON {
                            break;
                        }
                        let (i, j) = (k / NLON, k % NLON);
                        for l in 0..3 {
                            let (g, _) = cell_cover(&s, &noise, l, i, j, 1000.0);
                            local.push((g - s.layers[l].cover[i * NLON + j] as f64, l, i, j));
                        }
                    }
                    acc.lock().unwrap().extend(local);
                });
            }
        });
        errs = acc.into_inner().unwrap();
    }
    errs.sort_by(|a, b| (a.2, a.3, a.1).cmp(&(b.2, b.3, b.1)));
    println!("row  lat     MAE     max    n>0.10");
    for i in 0..eval_rows {
        let r: Vec<f64> = errs.iter().filter(|e| e.2 == i).map(|e| e.0.abs()).collect();
        let mae = r.iter().sum::<f64>() / r.len() as f64;
        let max = r.iter().fold(0f64, |a, &b| a.max(b));
        let n = r.iter().filter(|&&e| e > 0.10).count();
        println!("{i:3} {:6.2} {mae:.4} {max:.4} {n}", 90.0 - GRID_DEG * i as f64);
    }
    let n_bad = errs.iter().filter(|e| e.0.abs() > 0.10).count();
    let max = errs.iter().fold(0f64, |a, e| a.max(e.0.abs()));
    let mae = errs.iter().map(|e| e.0.abs()).sum::<f64>() / errs.len() as f64;
    println!("rows 0..{eval_rows}: {} cell-layers, MAE {mae:.4}, max {max:.4}, {n_bad} above 0.10", errs.len());
    if let Some(out) = std::env::var_os("DIAG_OUT") {
        // Per cell, max |error| over the 3 layers: eval_rows x 1440 little-endian f32.
        let mut m = vec![0f32; eval_rows * NLON];
        for &(e, _, i, j) in &errs {
            let k = i * NLON + j;
            m[k] = m[k].max(e.abs() as f32);
        }
        let bytes: Vec<u8> = m.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(&out, bytes).expect("write DIAG_OUT");
        println!("wrote {}", std::path::Path::new(&out).display());
    }
    let mut worst = errs.clone();
    worst.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    for &(e, l, i, j) in worst.iter().take(10) {
        let k = i * NLON + j;
        let g = &s.layers[l];
        let mut nb = String::new();
        for a in 0..3 {
            let ii = (i + a).saturating_sub(1).min(NLAT - 1);
            for b in 0..3 {
                let kk = ii * NLON + (j + NLON + b - 1) % NLON;
                nb += &format!(" {:.2}/{:+.2}", g.cover[kk], g.noise_offset[1][kk]);
            }
            nb += " |";
        }
        println!(
            "worst: layer {l} row {i} col {j}: error {e:+.3}, cover {:.3}, off {:+.2} {:+.2}; 3x3 cover/off1:{nb}",
            g.cover[k], g.noise_offset[0][k], g.noise_offset[1][k]
        );
        let mut line = String::new();
        for d in [-1.0, -0.5, -0.2, -0.1, 0.0, 0.1, 0.2, 0.5, 1.0] {
            line += &format!(" {d:+.1}:{:.3}", cell_shifted(&s, &noise, l, i, j, d));
        }
        let t = (g.cover[k] as f64).clamp(0.02, 0.98);
        println!("   F(shift):{line}; assumed slope -{:.3}", noise.pdf0(noise.inv_cdf(1.0 - t)));
    }
}
