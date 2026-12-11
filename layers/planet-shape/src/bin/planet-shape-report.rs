//! Unit bench for planet-shape: geodetic accuracy and speed.
//!
//! Usage: planet-shape-report
//! Output: out/planet-shape/report.json, one scorecard line appended to
//! out/scorecards.jsonl (repo root), and a human summary on stderr.

use glam::DVec3;
use std::hint::black_box;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;
use stw_planet_shape::cube::{face_of, face_uv_to_xyz, face_xyz_to_uv, st_to_normal};
use stw_planet_shape::{
    CellKey, WGS84, cell_metrics, ecef_to_geodetic, geodetic_from_normal, geodetic_to_ecef,
    normal_from_geodetic, normal_to_key,
};

/// Twin Peaks (Broads Fork), the same point spike S0 used.
const TWIN_PEAKS: (f64, f64) = (40.5958, -111.7311);
const EDGE_NAMES: [&str; 4] = ["u=-1", "u=+1", "v=-1", "v=+1"];

struct SplitMix(u64);
impl SplitMix {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

fn random_geodetic(rng: &mut SplitMix, h_lo: f64, h_hi: f64) -> (f64, f64, f64) {
    let lat = (rng.next_f64() * 2.0 - 1.0).asin();
    let lon = (rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI;
    let h = if h_lo < 0.0 {
        h_lo + (h_hi - h_lo) * rng.next_f64()
    } else {
        h_lo * (h_hi / h_lo).powf(rng.next_f64())
    };
    (lat, lon, h)
}

/// Round-trip error (metres) per height band, 10^6 points in total.
fn roundtrip_bands() -> Vec<serde_json::Value> {
    let bands = [
        (-11_000.0, 0.0),
        (1e-3, 1e4),
        (1e4, 1e6),
        (1e6, 1e7),
        (1e7, 1e8),
    ];
    let mut rng = SplitMix(0x5354_5732_3032_3631);
    bands
        .iter()
        .map(|&(lo, hi)| {
            let mut worst = 0.0f64;
            for _ in 0..200_000 {
                let (lat, lon, h) = random_geodetic(&mut rng, lo, hi);
                let p = geodetic_to_ecef(lat, lon, h);
                let (a, b, c) = ecef_to_geodetic(p);
                worst = worst.max((geodetic_to_ecef(a, b, c) - p).length());
            }
            serde_json::json!({"h_min_m": lo, "h_max_m": hi, "n": 200_000, "roundtrip_max_m": worst})
        })
        .collect()
}

/// Nanoseconds per conversion, best of 5 runs of 10^6 calls.
fn bench_ns() -> (f64, f64) {
    let mut rng = SplitMix(7);
    let pts: Vec<(f64, f64, f64)> = (0..1_000_000)
        .map(|_| random_geodetic(&mut rng, 1e-3, 1e5))
        .collect();
    let ecef: Vec<DVec3> = pts
        .iter()
        .map(|&(a, b, c)| geodetic_to_ecef(a, b, c))
        .collect();
    let (mut fwd, mut inv) = (f64::MAX, f64::MAX);
    for _ in 0..5 {
        let t = Instant::now();
        let mut acc = DVec3::ZERO;
        for &(a, b, c) in &pts {
            acc += geodetic_to_ecef(black_box(a), black_box(b), black_box(c));
        }
        black_box(acc);
        fwd = fwd.min(t.elapsed().as_secs_f64() * 1e9 / pts.len() as f64);
        let t = Instant::now();
        let mut acc = 0.0;
        for p in &ecef {
            let (a, b, c) = ecef_to_geodetic(black_box(*p));
            acc += a + b + c;
        }
        black_box(acc);
        inv = inv.min(t.elapsed().as_secs_f64() * 1e9 / pts.len() as f64);
    }
    (fwd, inv)
}

/// S2 agreement on the 10^6-point oracle file, if it exists
/// (tools/make_s2_fixture.py 1000000 out/planet-shape/s2_cells_1e6.csv).
fn s2_check(path: &std::path::Path) -> serde_json::Value {
    let Ok(text) = std::fs::read_to_string(path) else {
        return serde_json::json!({"status": "oracle file missing", "path": path.display().to_string()});
    };
    let (mut points, mut n, mut bad, mut near, mut near_bad) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("lat"))
    {
        let v: Vec<&str> = line.split(',').collect();
        let (lat, lon): (f64, f64) = (v[0].parse().unwrap(), v[1].parse().unwrap());
        let (face, i30, j30): (u8, u32, u32) = (
            v[2].parse().unwrap(),
            v[3].parse().unwrap(),
            v[4].parse().unwrap(),
        );
        let nrm = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        points += 1;
        for level in 0..=30u8 {
            let (k, frac) = normal_to_key(nrm, level);
            let shift = 30 - level;
            let ok = (k.face, k.i, k.j) == (face, i30 >> shift, j30 >> shift);
            if frac.min_element() < 1e-9 || frac.max_element() > 1.0 - 1e-9 {
                near += 1;
                near_bad += usize::from(!ok);
            } else {
                n += 1;
                bad += usize::from(!ok);
            }
        }
    }
    serde_json::json!({
        "points": points, "levels": "0..=30", "pairs_compared": n, "mismatches": bad,
        "pairs_within_1e-9_of_boundary": near, "mismatches_within_boundary_band": near_bad,
    })
}

/// Statistics over every cell of all six faces at `level`, on the WGS84
/// ellipsoid (height 0), plus the area ratio on the unit sphere.
fn cell_stats(level: u8) -> serde_json::Value {
    let n = 1usize << level;
    let g = n + 1;
    let (mut amin, mut amax, mut asum) = (f64::MAX, 0.0f64, 0.0f64);
    let (mut smin, mut smax) = (f64::MAX, 0.0f64);
    // Unit-sphere edges, interior cells only (enough for the ratio).
    let (mut semin, mut semax) = (f64::MAX, 0.0f64);
    let (mut emin, mut emax) = (f64::MAX, 0.0f64);
    let (mut angmin, mut angmax) = (f64::MAX, 0.0f64);
    let mut edge = |e: f64| {
        emin = emin.min(e);
        emax = emax.max(e);
    };
    for face in 0..6u8 {
        let mut ell = Vec::with_capacity(g * g);
        let mut sph = Vec::with_capacity(g * g);
        for b in 0..g {
            for a in 0..g {
                let nrm = st_to_normal(face, a as f64 / n as f64, b as f64 / n as f64);
                ell.push(WGS84.surface_from_normal(nrm));
                sph.push(nrm);
            }
        }
        let q = |v: &Vec<DVec3>, x: usize, y: usize| v[y * g + x];
        for b in 0..n {
            for a in 0..n {
                let (p00, p10) = (q(&ell, a, b), q(&ell, a + 1, b));
                let (p01, p11) = (q(&ell, a, b + 1), q(&ell, a + 1, b + 1));
                let area = 0.5 * (p11 - p00).cross(p01 - p10).length();
                amin = amin.min(area);
                amax = amax.max(area);
                asum += area;
                let (s00, s10) = (q(&sph, a, b), q(&sph, a + 1, b));
                let (s01, s11) = (q(&sph, a, b + 1), q(&sph, a + 1, b + 1));
                let sa = 0.5 * (s11 - s00).cross(s01 - s10).length();
                smin = smin.min(sa);
                smax = smax.max(sa);
                for e in [(s10 - s00).length(), (s01 - s00).length()] {
                    semin = semin.min(e);
                    semax = semax.max(e);
                }
                edge((p10 - p00).length());
                edge((p01 - p00).length());
                if a == n - 1 {
                    edge((p11 - p10).length());
                }
                if b == n - 1 {
                    edge((p11 - p01).length());
                }
                let ds = (p10 + p11 - p00 - p01) * 0.5;
                let dt = (p01 + p11 - p00 - p10) * 0.5;
                let ang = ds.angle_between(dt).to_degrees();
                angmin = angmin.min(ang);
                angmax = angmax.max(ang);
            }
        }
    }
    let cells = 6 * n * n;
    serde_json::json!({
        "level": level, "cells": cells,
        "area_ratio_ellipsoid": amax / amin, "area_ratio_unit_sphere": smax / smin,
        "area_mean_m2": asum / cells as f64, "area_min_m2": amin, "area_max_m2": amax,
        "edge_ratio": emax / emin, "edge_min_m": emin, "edge_max_m": emax,
        "edge_ratio_unit_sphere": semax / semin,
        "axis_angle_min_deg": angmin, "axis_angle_max_deg": angmax,
    })
}

/// Face, uv, and cell metrics at Twin Peaks, plus the nearest face edges.
fn dive_report() -> serde_json::Value {
    let (lat, lon) = (TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians());
    let n = normal_from_geodetic(lat, lon);
    let face = face_of(n);
    let uv = face_xyz_to_uv(face, n);
    let levels: Vec<serde_json::Value> = [16u8, 24, 30, 32]
        .iter()
        .map(|&l| {
            let (k, _) = normal_to_key(n, l);
            let (es, et, ang) = cell_metrics(k);
            serde_json::json!({
                "level": l, "i": k.i, "j": k.j, "edge_s_m": es, "edge_t_m": et,
                "axis_angle_deg": ang.to_degrees(),
            })
        })
        .collect();
    // Nearest point on each edge of this face: dense sampling, then a
    // golden-section refinement of the chord distance.
    let p0 = WGS84.surface_from_normal(n);
    let uv_on_edge = |e: usize, w: f64, beyond: f64| match e {
        0 => (-1.0 - beyond, w),
        1 => (1.0 + beyond, w),
        2 => (w, -1.0 - beyond),
        _ => (w, 1.0 + beyond),
    };
    let edge_point = |e: usize, w: f64| {
        let (u, v) = uv_on_edge(e, w, 0.0);
        WGS84.surface_from_normal(face_uv_to_xyz(face, u, v).normalize())
    };
    let rg = (WGS84.meridian_radius(lat) * WGS84.prime_vertical_radius(lat)).sqrt();
    let mut edges = Vec::new();
    for (e, edge_name) in EDGE_NAMES.iter().enumerate() {
        let d = |w: f64| (edge_point(e, w) - p0).length();
        let mut best = (-1.0, f64::MAX);
        for k in 0..=20_000 {
            let w = -1.0 + 2.0 * k as f64 / 20_000.0;
            if d(w) < best.1 {
                best = (w, d(w));
            }
        }
        let (mut lo, mut hi) = ((best.0 - 1e-4f64).max(-1.0), (best.0 + 1e-4f64).min(1.0));
        for _ in 0..100 {
            let m1 = lo + (hi - lo) * 0.382;
            let m2 = lo + (hi - lo) * 0.618;
            if d(m1) < d(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let w = 0.5 * (lo + hi);
        let chord = d(w);
        // Chord to arc on a sphere of the local Gaussian radius sqrt(M N).
        let arc = 2.0 * rg * (chord / (2.0 * rg)).asin();
        let (qlat, qlon, _) = ecef_to_geodetic(edge_point(e, w));
        let (bu, bv) = uv_on_edge(e, w, 1e-3);
        edges.push(serde_json::json!({
            "edge": edge_name,
            "neighbour_face": face_of(face_uv_to_xyz(face, bu, bv)),
            "chord_m": chord, "approx_arc_m": arc,
            "nearest_lat_deg": qlat.to_degrees(), "nearest_lon_deg": qlon.to_degrees(),
        }));
    }
    // Where the face 4 / face 2 edge (-y = z) crosses this meridian, and the
    // meridian arc to it.
    let edge_lat = (-lon.sin()).atan();
    let steps = 10_000;
    let meridian_m: f64 = (0..steps)
        .map(|k| {
            let phi = lat + (edge_lat - lat) * (k as f64 + 0.5) / steps as f64;
            WGS84.meridian_radius(phi) * (edge_lat - lat) / steps as f64
        })
        .sum();
    let (glat, glon) = geodetic_from_normal(n);
    serde_json::json!({
        "point": {"lat_deg": TWIN_PEAKS.0, "lon_deg": TWIN_PEAKS.1, "note": "spike S0's Twin Peaks (Broads Fork)"},
        "face": face, "u": uv.x, "v": uv.y,
        "normal_back_to_geodetic_deg": [glat.to_degrees(), glon.to_degrees()],
        "levels": levels, "face_edges": edges,
        "face4_face2_edge_on_meridian": {"lat_deg": edge_lat.to_degrees(), "meridian_arc_m": meridian_m},
    })
}

/// Per-cell area and axis angle at `level` for all six faces, for the
/// distortion map (tools/plot_cube.py).
fn distortion_map(level: u8) -> serde_json::Value {
    let n = 1u32 << level;
    let mut faces = Vec::new();
    for face in 0..6u8 {
        let (mut area, mut angle) = (Vec::new(), Vec::new());
        for j in 0..n {
            for i in 0..n {
                let (es, et, ang) = cell_metrics(CellKey::new(face, level, i, j));
                area.push(es * et * ang.sin());
                angle.push(ang.to_degrees());
            }
        }
        faces.push(serde_json::json!({"face": face, "area_m2": area, "axis_angle_deg": angle}));
    }
    serde_json::json!({"level": level, "n": n, "faces": faces})
}

fn cpu_name() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string())
        })
        .unwrap_or_default()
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
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/planet-shape");
    std::fs::create_dir_all(&out).expect("out dir");

    let bands = roundtrip_bands();
    // The metric covers the task's range, -11 km to 10^7 m; the 10^7 to 10^8 m
    // band is reported alongside.
    let roundtrip_max = bands
        .iter()
        .filter(|b| b["h_max_m"].as_f64().unwrap() <= 1e7)
        .map(|b| b["roundtrip_max_m"].as_f64().unwrap())
        .fold(0.0, f64::max);
    let (fwd_ns, inv_ns) = bench_ns();
    let s2 = s2_check(&out.join("s2_cells_1e6.csv"));
    let stats10 = cell_stats(10);
    let dive = dive_report();
    std::fs::write(
        out.join("distortion_level7.json"),
        distortion_map(7).to_string(),
    )
    .expect("distortion map");
    let report = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "planet-shape-unit",
        "layer": "planet-shape",
        "commit": git_commit(),
        "cpu": cpu_name(),
        "load_avg_1min": std::fs::read_to_string("/proc/loadavg").ok().and_then(|s| s.split(' ').next().and_then(|v| v.parse::<f64>().ok())),
        "metrics": {
            "planet-shape/geodetic_roundtrip_err_m": roundtrip_max,
            "planet-shape/geodetic_to_ecef_ns": fwd_ns,
            "planet-shape/ecef_to_geodetic_ns": inv_ns,
            "planet-shape/cell_area_ratio": stats10["area_ratio_ellipsoid"],
            "planet-shape/s2_mismatches": s2["mismatches"],
        },
        "target": {"planet-shape/geodetic_roundtrip_err_m": 1e-6, "planet-shape/cell_area_ratio": 2.09},
        "geodetic_roundtrip_bands": bands,
        "s2_oracle_1e6": s2,
        "cells_level10": stats10,
        "dive": dive,
    });
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .expect("report");
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{report}").expect("append scorecard");
    eprintln!("{}", serde_json::to_string_pretty(&report).unwrap());
}
