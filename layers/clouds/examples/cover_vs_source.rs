//! `clouds.cover_vs_source` over the whole globe and `clouds.size_distribution_slope`
//! (report only) for one snapshot.
//!
//! cargo run --release -p stw-clouds --example cover_vs_source -- [snapshot.stwc] [iterations]
//!
//! Calibrates the snapshot over all 1,038,240 nodes (calibrate.rs), then reports the generated
//! cloud fraction per 0.25 deg cell (1 km sampling, 1 km footprint, profile core) against the
//! snapshot cover per layer, before calibration (offset 0) and after. Writes a JSON summary
//! to $STW_DATA/derived/clouds/metrics/.

use std::io::Write;
use std::time::Instant;

use stw_clouds::calibrate::calibrate;
use stw_clouds::density::column_cover;
use stw_clouds::snapshot::{NLAT, NLON};
use stw_clouds::{CloudNoise, NP_WORLD_SEED, Snapshot, layer_seed};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

fn data_dir() -> std::path::PathBuf {
    std::env::var_os("STW_DATA").map(Into::into).unwrap_or_else(|| "/data/stw".into())
}

/// Connected cloudy areas (4-connected, p >= 0.5) on a ~1 km lat/lon grid over a box; returns
/// the equivalent sizes sqrt(area) in km, the cloud fraction and the pixel count.
fn cloud_sizes(
    s: &Snapshot,
    noise: &CloudNoise,
    l: usize,
    lat: (f64, f64),
    lon: (f64, f64),
) -> (Vec<f64>, f64, usize) {
    let km_per_deg = 111.195;
    let lat_mid = 0.5 * (lat.0 + lat.1);
    let ny = ((lat.1 - lat.0) * km_per_deg).round() as usize;
    let nx = ((lon.1 - lon.0) * km_per_deg * lat_mid.to_radians().cos()).round() as usize;
    let dy = (lat.1 - lat.0) / ny as f64;
    let dx = (lon.1 - lon.0) / nx as f64;
    let mut mask = vec![false; nx * ny];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
    let rows_per = ny.div_ceil(threads);
    std::thread::scope(|sc| {
        for (ci, chunk) in mask.chunks_mut(rows_per * nx).enumerate() {
            sc.spawn(move || {
                for (k, m) in chunk.iter_mut().enumerate() {
                    let (x, y) = (k % nx, ci * rows_per + k / nx);
                    let la = lat.0 + (y as f64 + 0.5) * dy;
                    let lo = lon.0 + (x as f64 + 0.5) * dx;
                    let pos = geodetic_to_ecef(la.to_radians(), lo.to_radians(), 0.0);
                    let col = s.column(la, lo);
                    *m = column_cover(pos, l, &col, 0.0, 1000.0, la.to_radians(), lo.to_radians(), noise)
                        >= 0.5;
                }
            });
        }
    });
    let cloudy = mask.iter().filter(|&&m| m).count();
    let mut seen = vec![false; nx * ny];
    let mut sizes = Vec::new();
    let px_km2 = (dy * km_per_deg) * (dx * km_per_deg * lat_mid.to_radians().cos());
    let mut stack = Vec::new();
    for start in 0..nx * ny {
        if !mask[start] || seen[start] {
            continue;
        }
        let mut area = 0usize;
        seen[start] = true;
        stack.push(start);
        while let Some(k) = stack.pop() {
            area += 1;
            let (x, y) = (k % nx, k / nx);
            let mut nb = |kk: usize| {
                if mask[kk] && !seen[kk] {
                    seen[kk] = true;
                    stack.push(kk);
                }
            };
            if x > 0 {
                nb(k - 1);
            }
            if x + 1 < nx {
                nb(k + 1);
            }
            if y > 0 {
                nb(k - nx);
            }
            if y + 1 < ny {
                nb(k + nx);
            }
        }
        sizes.push((area as f64 * px_km2).sqrt());
    }
    (sizes, cloudy as f64 / (nx * ny) as f64, nx * ny)
}

/// Least-squares slope of log n(L) vs log L, n = number density per log-spaced bin width,
/// over bins between `lo` and `hi` km with at least 3 clouds.
fn size_slope(sizes: &[f64], lo: f64, hi: f64) -> (f64, usize) {
    let nb = 12;
    let edges: Vec<f64> = (0..=nb).map(|k| lo * (hi / lo).powf(k as f64 / nb as f64)).collect();
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for k in 0..nb {
        let n = sizes.iter().filter(|&&s| s >= edges[k] && s < edges[k + 1]).count();
        if n >= 3 {
            let mid = (edges[k] * edges[k + 1]).sqrt();
            xs.push(mid.ln());
            ys.push((n as f64 / (edges[k + 1] - edges[k])).ln());
        }
    }
    let m = xs.len() as f64;
    if xs.len() < 3 {
        return (f64::NAN, xs.len());
    }
    let (mx, my) = (xs.iter().sum::<f64>() / m, ys.iter().sum::<f64>() / m);
    let sxy: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    (sxy / sxx, xs.len())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).map(std::path::PathBuf::from).unwrap_or_else(|| {
        data_dir().join("derived/clouds/snapshots/era5-2012-06-25T18.stwc")
    });
    let iterations: usize = args.get(2).map(|a| a.parse().unwrap()).unwrap_or(2);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
    let t0 = Instant::now();
    let mut s = Snapshot::read_file(&path).expect("read snapshot");
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    println!("{}: loaded with noise in {:.1} s", s.id, t0.elapsed().as_secs_f64());
    let t1 = Instant::now();
    let hist = calibrate(&mut s, &noise, 0..NLAT, 0..NLON, iterations, threads);
    let cal_s = t1.elapsed().as_secs_f64();
    for (state, st) in &hist {
        println!("state {state}: per layer (MAE, max, mean) {st:.4?}");
    }
    println!("calibration: {cal_s:.0} s on {threads} threads");
    let n_per_state = iterations + 1;
    let before = hist[n_per_state].1; // state 2, offset 0 (independent of state 1's slot)
    let after = hist[2 * n_per_state - 1].1;
    for l in 0..3 {
        println!(
            "layer {l}: cover_vs_source over all cells: uncalibrated MAE {:.4} max {:.4}; \
             calibrated MAE {:.4} max {:.4} (limits 0.03 / 0.10)",
            before[l].0, before[l].1, after[l].0, after[l].1
        );
    }
    // Independent check with the metric function itself, and the cells above the 0.10 limit.
    let t2 = Instant::now();
    let mut bad: Vec<(f64, usize, usize, usize, f64, f64, f64)>;
    let check: [(f64, f64); 3];
    {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let next = AtomicUsize::new(0);
        let acc = Mutex::new((Vec::new(), [(0f64, 0f64); 3]));
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    let mut local = (Vec::new(), [(0f64, 0f64); 3]);
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= NLAT {
                            break;
                        }
                        for j in 0..NLON {
                            for l in 0..3 {
                                let (g, _) = stw_clouds::metrics::cell_cover(&s, &noise, l, i, j, 1000.0);
                                let t = s.layers[l].cover[i * NLON + j] as f64;
                                let e = (g - t).abs();
                                local.1[l].0 += e;
                                local.1[l].1 = local.1[l].1.max(e);
                                if e > 0.10 {
                                    let mut mn = 1f64;
                                    let mut mx = 0f64;
                                    for a in 0..3 {
                                        let ii = (i + a).saturating_sub(1).min(NLAT - 1);
                                        for b in 0..3 {
                                            let v = s.layers[l].cover[ii * NLON + (j + NLON + b - 1) % NLON] as f64;
                                            mn = mn.min(v);
                                            mx = mx.max(v);
                                        }
                                    }
                                    local.0.push((g - t, l, i, j, t, mn, mx));
                                }
                            }
                        }
                    }
                    let mut a = acc.lock().unwrap();
                    a.0.extend(local.0);
                    for l in 0..3 {
                        a.1[l].0 += local.1[l].0;
                        a.1[l].1 = a.1[l].1.max(local.1[l].1);
                    }
                });
            }
        });
        let a = acc.into_inner().unwrap();
        bad = a.0;
        check = a.1;
    }
    bad.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
    for (l, c) in check.iter().enumerate() {
        let n_bad = bad.iter().filter(|b| b.1 == l).count();
        println!(
            "check with metrics::cell_cover, layer {l}: MAE {:.4} max {:.4}; {n_bad} cells above 0.10 [{:.0} s]",
            c.0 / (NLAT * NLON) as f64,
            c.1,
            t2.elapsed().as_secs_f64()
        );
    }
    let bands = [0.0, 60.0, 70.0, 80.0, 85.0, 90.1];
    let mut hist = vec![0usize; bands.len() - 1];
    for b in &bad {
        let a = (90.0 - 0.25 * b.2 as f64).abs();
        let k = bands.windows(2).position(|w| a >= w[0] && a < w[1]).unwrap();
        hist[k] += 1;
    }
    println!("cells above 0.10 by |lat| band {bands:?}: {hist:?}");
    for b in bad.iter().take(12) {
        let (lat, lon) = (90.0 - 0.25 * b.2 as f64, 0.25 * b.3 as f64);
        let off = [s.layers[b.1].noise_offset[0][b.2 * NLON + b.3], s.layers[b.1].noise_offset[1][b.2 * NLON + b.3]];
        println!(
            "  worst: layer {} at {lat:.2} N {lon:.2} E: error {:+.3}, cover {:.3}, 3x3 min {:.3} max {:.3}, offsets {off:.2?}",
            b.1, b.0, b.4, b.5, b.6
        );
    }
    let regions = [
        ("NE Pacific stratocumulus", 0usize, (25.0, 35.0), (230.0, 240.0)),
        ("Great Basin", 1, (36.0, 46.0), (240.0, 250.0)),
        ("tropical W Pacific", 2, (0.0, 10.0), (140.0, 150.0)),
    ];
    let mut size_json = Vec::new();
    for (name, l, lat, lon) in regions {
        let t = Instant::now();
        let (sizes, frac, npx) = cloud_sizes(&s, &noise, l, lat, lon);
        let (slope, bins) = size_slope(&sizes, 1.0, 100.0);
        println!(
            "size distribution, {name} (layer {l}): {npx} px, cloudy {frac:.3}, {} clouds, \
             slope of n(L) over 1 to 100 km {slope:.3} ({bins} bins) [{:.0} s]",
            sizes.len(),
            t.elapsed().as_secs_f64()
        );
        size_json.push(format!(
            "{{\"region\":\"{name}\",\"layer\":{l},\"lat\":[{},{}],\"lon\":[{},{}],\"cloudy_fraction\":{frac:.4},\"clouds\":{},\"slope_1_100km\":{slope:.4},\"bins\":{bins}}}",
            lat.0, lat.1, lon.0, lon.1, sizes.len()
        ));
    }
    let out_dir = data_dir().join("derived/clouds/metrics");
    std::fs::create_dir_all(&out_dir).unwrap();
    let out = out_dir.join(format!("cover_vs_source-{}.json", s.id));
    let layer_json = |v: &[(f64, f64, f64); 3]| {
        v.iter()
            .map(|(a, b, c)| format!("{{\"mae\":{a:.5},\"max\":{b:.5},\"mean\":{c:.5}}}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut f = std::fs::File::create(&out).unwrap();
    writeln!(
        f,
        "{{\"snapshot\":\"{}\",\"iterations\":{iterations},\"threads\":{threads},\"calibration_s\":{cal_s:.1},\"uncalibrated\":[{}],\"calibrated\":[{}],\"size_distribution\":[{}]}}",
        s.id,
        layer_json(&before),
        layer_json(&after),
        size_json.join(",")
    )
    .unwrap();
    println!("wrote {}", out.display());
}
