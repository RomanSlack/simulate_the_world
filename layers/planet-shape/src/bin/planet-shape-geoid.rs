//! Unit bench for `planet-shape-0005`: EGM2008 geoid on CPU and GPU.
//!
//! 1. CPU (2.5' grid, bicubic) against GeographicLib GeoidEval at 10^4
//!    area-uniform random points (`tools/make_geoid_fixture.py 10000
//!    out/planet-shape/geoid_ref_1e4.csv`); bilinear against `GeoidEval -l`.
//! 2. GPU `geoid_n_gpu` on 5' and 15' grids (subsampled from 2.5'), bilinear
//!    and bicubic, against the CPU at 2x10^5 random points, split into ocean
//!    and land. Ocean = 1 x 1 degree cells with no Copernicus GLO-30 tile
//!    (`$STW_DATA/raw/copernicus_glo30/meta/tileList.txt`), excluding the
//!    Armenia/Azerbaijan cells GLO-30 omits (38-42 N, 43-51 E).
//! 3. N at Twin Peaks and the Great Salt Lake.
//! 4. Error maps on a 0.25 degree global grid for the chart.
//!
//! Usage: planet-shape-geoid [--quick]
//! Output: out/planet-shape/geoid.json, out/planet-shape/geoid_maps.f32
//! (raw little-endian: N, then GPU-minus-CPU for 5' bicubic and 15' bicubic,
//! each 720 x 1440 from 90 S), one scorecard line in out/scorecards.jsonl.

use glam::Vec3;
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;
use stw_planet_shape::geoid::{GeoidGrid, default_grid_path};
use stw_planet_shape::gpu::GeoidProbe;
use stw_planet_shape::normal_from_geodetic;

struct SplitMix(u64);
impl SplitMix {
    fn f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

fn stw_data() -> PathBuf {
    PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into()))
}

/// 1 x 1 degree cells (south-west corner) that have a GLO-30 tile.
fn land_cells() -> HashSet<(i32, i32)> {
    let path = stw_data().join("raw/copernicus_glo30/meta/tileList.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = HashSet::new();
    for l in text.lines() {
        // Copernicus_DSM_COG_10_N40_00_W112_00_DEM
        let p: Vec<&str> = l.split('_').collect();
        if p.len() < 8 {
            continue;
        }
        let lat: i32 = p[4][1..].parse().unwrap();
        let lon: i32 = p[6][1..].parse().unwrap();
        let lat = if p[4].starts_with('S') { -lat } else { lat };
        let lon = if p[6].starts_with('W') { -lon } else { lon };
        out.insert((lat, lon));
    }
    // GLO-30 omits Armenia and Azerbaijan; treat that box as land.
    for lat in 38..42 {
        for lon in 43..51 {
            out.insert((lat, lon));
        }
    }
    out
}

#[derive(Default)]
struct Err {
    v: Vec<f64>,
}
impl Err {
    fn json(&mut self) -> serde_json::Value {
        self.v.sort_by(f64::total_cmp);
        let n = self.v.len();
        if n == 0 {
            return serde_json::json!({"n": 0});
        }
        let rms = (self.v.iter().map(|x| x * x).sum::<f64>() / n as f64).sqrt();
        serde_json::json!({
            "n": n, "max_m": self.v[n - 1], "p99_m": self.v[((n - 1) as f64 * 0.99) as usize],
            "p50_m": self.v[n / 2], "rms_m": rms,
        })
    }
    fn max(&self) -> f64 {
        self.v.iter().copied().fold(0.0, f64::max)
    }
}

fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/planet-shape");
    std::fs::create_dir_all(&out).expect("out dir");

    let t = Instant::now();
    let grid = GeoidGrid::load_pgm(&default_grid_path()).expect("EGM2008 2.5' grid");
    let load_s = t.elapsed().as_secs_f64();
    eprintln!(
        "2.5' grid {} x {}, {:.1} MB, loaded in {load_s:.2} s",
        grid.width,
        grid.height,
        grid.bytes() as f64 / 1e6
    );

    // 1. CPU vs GeoidEval.
    let refs = std::fs::read_to_string(out.join("geoid_ref_1e4.csv"))
        .expect("run tools/make_geoid_fixture.py 10000 out/planet-shape/geoid_ref_1e4.csv");
    let (mut cub, mut lin) = (Err::default(), Err::default());
    let mut named = Vec::new();
    for l in refs
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("name"))
    {
        let v: Vec<&str> = l.split(',').collect();
        let f = |k: usize| v[k].parse::<f64>().unwrap();
        let (lat, lon) = (f(1), f(2));
        let c = grid.n_bicubic(lat, lon);
        cub.v.push((c - f(3)).abs());
        lin.v.push((grid.n_bilinear(lat, lon) - f(4)).abs());
        if !v[0].starts_with('p') {
            named.push(
                serde_json::json!({"name": v[0], "lat_deg": lat, "lon_deg": lon,
                "n_m": c, "geoideval_cubic_m": f(3)}),
            );
        }
    }
    let cpu_max = cub.max();
    let cpu_json = serde_json::json!({"bicubic_vs_geoideval_cubic": cub.json(),
        "bilinear_vs_geoideval_bilinear": lin.json()});
    eprintln!("CPU vs GeoidEval: {cpu_json}");

    // CPU speed.
    let mut rng = SplitMix(0x4745_4f49_0005);
    let pts: Vec<(f64, f64)> = (0..200_000)
        .map(|_| {
            (
                (rng.f64() * 2.0 - 1.0).asin().to_degrees(),
                rng.f64() * 360.0 - 180.0,
            )
        })
        .collect();
    let t = Instant::now();
    let mut acc = 0.0;
    for &(a, b) in &pts {
        acc += grid.n_bicubic(std::hint::black_box(a), std::hint::black_box(b));
    }
    std::hint::black_box(acc);
    let cpu_ns = t.elapsed().as_secs_f64() * 1e9 / pts.len() as f64;

    // 2. GPU grids against the CPU.
    let land = land_cells();
    let n_pts = if quick { 20_000 } else { 200_000 };
    let mut rng = SplitMix(0x4745_4f49_0105);
    let mut lat_lon = Vec::with_capacity(n_pts);
    for _ in 0..n_pts {
        lat_lon.push((
            (rng.f64() * 2.0 - 1.0).asin().to_degrees(),
            rng.f64() * 360.0 - 180.0,
        ));
    }
    let normals: Vec<Vec3> = lat_lon
        .iter()
        .map(|&(a, b)| normal_from_geodetic(a.to_radians(), b.to_radians()).as_vec3())
        .collect();
    let is_ocean: Vec<bool> = lat_lon
        .iter()
        .map(|&(a, b)| !land.contains(&(a.floor() as i32, b.floor() as i32)))
        .collect();
    let cpu_ref: Vec<f64> = lat_lon.iter().map(|&(a, b)| grid.n_bicubic(a, b)).collect();
    let ocean_n = is_ocean.iter().filter(|o| **o).count();
    eprintln!("{n_pts} GPU points, {ocean_n} over ocean");

    // Map points: 0.25 degree cell centres from 90 S.
    let (mw, mh) = (1440usize, 720usize);
    let map_ll: Vec<(f64, f64)> = (0..mh)
        .flat_map(|y| {
            (0..mw).map(move |x| {
                (
                    -90.0 + (y as f64 + 0.5) * 0.25,
                    -180.0 + (x as f64 + 0.5) * 0.25,
                )
            })
        })
        .collect();
    let map_n: Vec<Vec3> = map_ll
        .iter()
        .map(|&(a, b)| normal_from_geodetic(a.to_radians(), b.to_radians()).as_vec3())
        .collect();
    let map_cpu: Vec<f64> = map_ll.iter().map(|&(a, b)| grid.n_bicubic(a, b)).collect();
    let mut maps: Vec<f32> = map_cpu.iter().map(|v| *v as f32).collect();

    let mut table = Vec::new();
    let mut adapter = String::new();
    let mut chosen: Option<(String, f64, usize)> = None;
    // The 2.5' grid (8640 wide, 74.7 MB) exceeds both the 8192 texture limit
    // and the 20 MB budget, so only the coarser grids are candidates.
    for (name, factor) in [("5'", 2usize), ("15'", 6)] {
        let g = grid.subsample(factor);
        let probe = GeoidProbe::new(&g).expect("GPU required");
        adapter = format!("{} (driver {})", probe.adapter, probe.driver);
        for bicubic in [false, true] {
            let mut gpu = Vec::with_capacity(n_pts);
            for chunk in normals.chunks(1 << 20) {
                gpu.extend(probe.run(chunk, bicubic));
            }
            let (mut ocean, mut landerr, mut same_grid) =
                (Err::default(), Err::default(), Err::default());
            for (k, &(a, b)) in lat_lon.iter().enumerate() {
                let e = (gpu[k] as f64 - cpu_ref[k]).abs();
                if is_ocean[k] {
                    ocean.v.push(e)
                } else {
                    landerr.v.push(e)
                }
                let cg = if bicubic {
                    g.n_bicubic(a, b)
                } else {
                    g.n_bilinear(a, b)
                };
                same_grid.v.push((gpu[k] as f64 - cg).abs());
            }
            let interp = if bicubic { "bicubic" } else { "bilinear" };
            let ocean_max = ocean.max();
            let row = serde_json::json!({
                "grid": name, "interp": interp, "vram_mb": probe.vram_bytes as f64 / 1e6,
                "ocean_vs_cpu": ocean.json(), "land_vs_cpu": landerr.json(),
                "gpu_f32_vs_cpu_same_grid_max_m": same_grid.max(),
            });
            eprintln!(
                "{name:>5} {interp:8}: ocean max {ocean_max:.4} m, land max {:.4} m, VRAM {:.1} MB, f32 effect {:.2e} m",
                landerr.max(),
                probe.vram_bytes as f64 / 1e6,
                same_grid.max()
            );
            table.push(row);
            // Pick the smallest grid meeting 0.10 m over ocean within 20 MB.
            if ocean_max <= 0.10 && probe.vram_bytes <= 20_000_000 {
                // Ties (same grid) keep bilinear, which is evaluated first and is cheaper.
                let better = chosen.as_ref().is_none_or(|c| probe.vram_bytes < c.2);
                if better {
                    chosen = Some((format!("{name} {interp}"), ocean_max, probe.vram_bytes));
                }
            }
            if bicubic {
                let mut m = Vec::with_capacity(map_n.len());
                for chunk in map_n.chunks(1 << 20) {
                    m.extend(probe.run(chunk, true));
                }
                maps.extend(m.iter().zip(&map_cpu).map(|(g, c)| (*g as f64 - c) as f32));
            }
        }
    }
    let map_bytes: Vec<u8> = maps.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(out.join("geoid_maps.f32"), map_bytes).expect("maps");

    let (chosen_name, chosen_err, chosen_bytes) =
        chosen.clone().unwrap_or(("none".into(), f64::NAN, 0));
    let metric = cpu_max;
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "planet-shape-geoid",
        "layer": "planet-shape",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "adapter": adapter,
        "metrics": {
            "planet-shape/geoid_err_m": metric,
            "geoid_gpu_ocean_max_m": chosen_err,
            "geoid_gpu_vram_mb": chosen_bytes as f64 / 1e6,
            "geoid_cpu_ns": cpu_ns,
            "geoid_cpu_load_s": load_s,
        },
        "gpu_grid_chosen": chosen_name,
        "target": {"planet-shape/geoid_err_m": 0.01, "geoid_gpu_ocean_max_m": 0.10, "geoid_gpu_vram_mb": 20.0},
        "pass": metric <= 0.01 && chosen.is_some(),
    });
    let report = serde_json::json!({
        "summary": summary, "cpu": cpu_json, "named_points": named, "gpu_table": table,
        "gpu_points": n_pts, "gpu_points_ocean": ocean_n,
    });
    std::fs::write(
        out.join("geoid.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .expect("report");
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{summary}").expect("append scorecard");
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&report["named_points"]).unwrap()
    );
    eprintln!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
