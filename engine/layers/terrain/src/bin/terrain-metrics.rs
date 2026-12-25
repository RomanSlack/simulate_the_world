//! terrain metrics:
//! - `normal`: `terrain/normal_err_deg` at the Twin Peaks summit, vertex levels 24 to 31,
//!   GPU (generation kernel, read back) against the f64 reference; plus the negative
//!   control (absolute f32 heights, finite-difference normals at level 32).
//! - `lidar`: `terrain/lidar_rmse_m` against the held-out lidar checkpoints, surface at
//!   the data level (23), optionally on an alternative page set (`--pages DIR`).
//!
//! `terrain-metrics normal|lidar [--pages DIR] [--json OUT] [--at LAT,LON]`

use std::path::PathBuf;

use glam::{DVec2, DVec3, Vec3};
use stw_planet_shape::offset::face_frame;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_procgen_core::{CellKey, LayerSeed};
use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::gpu::{Budget, TerrainGpu};
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, WORLD_SEED, page_finest_m};
use stw_terrain::view::{TWIN_PEAKS, by_name};
use stw_terrain::{PageStore, Selected, Terrain};

/// Octahedral 12 + 12 bit normal (low 24 bits of a vertex word, `oct12` in terrain.slang).
fn oct_decode(p: u32) -> DVec3 {
    let ex = ((p << 20) as i32 >> 20) as f32 / 2047.0;
    let ey = ((p << 8) as i32 >> 20) as f32 / 2047.0;
    let mut n = Vec3::new(ex, ey, 1.0 - ex.abs() - ey.abs());
    if n.z < 0.0 {
        let s = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        let (x, y) = (n.x, n.y);
        n.x = (1.0 - y.abs()) * s(x);
        n.y = (1.0 - x.abs()) * s(y);
    }
    n.normalize().as_dvec3()
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if s.is_empty() { f64::NAN } else { s[((s.len() as f64 - 1.0) * p).round() as usize] }
}

fn angle_deg(a: DVec3, b: DVec3) -> f64 {
    a.normalize().dot(b.normalize()).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Twin Peaks, or the place given with `--at LAT,LON`.
fn summit_key() -> (u8, u64, u64) {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == "--at").and_then(|i| args.get(i + 1)).and_then(|v| v.split_once(',')).map_or(TWIN_PEAKS, |(a, b)| (a.parse().expect("--at LAT"), b.parse().expect("--at LON")));
    let n = normal_from_geodetic(at.0.to_radians(), at.1.to_radians());
    let (k, _) = normal_to_key(n, 32);
    (k.face, k.i as u64, k.j as u64)
}

fn normal_metric(t: &Terrain) -> serde_json::Value {
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 4);
    let mut tg = TerrainGpu::new(&gpu, &mut graph, 64, 64, 2048, 4096, [0.0; 3]);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    let (face, si, sj) = summit_key();
    let mut sel = Vec::new();
    // 20 to 23: data levels (the parent level reads the level V - 1 page); 24 to 32: refinement
    for v in 20u8..=32 {
        let l = v - 3;
        let k = CellKey::new(face, l, (si >> (32 - l)) as u32, (sj >> (32 - l)) as u32);
        let (_, i0, j0, size) = k.footprint();
        let page = t.page_for(face, i0 + size / 2, j0 + size / 2, v);
        let pr = t.store.get(page).unwrap();
        let sh = 32 - page.level as u32;
        let x = (((i0 + size / 2) >> sh) as i64 - page.pi as i64 * 64 + 2).clamp(0, 67);
        let y = (((j0 + size / 2) >> sh) as i64 - page.pj as i64 * 64 + 2).clamp(0, 67);
        let cell_m = size as f64 / 8.0 * page_finest_m(page);
        sel.push(Selected { key: k, page, h_ref: pr.h_at(x, y), cell_m, dist: 1.0 });
    }
    let cam = by_name("twin-peaks-500m").unwrap().camera(t, 64, 64);
    let look = by_name("twin-peaks-500m").unwrap().look();
    let _ = tg.prepare(&gpu, &graph, t, &cam, &sel, &look, Budget::default());
    graph.run_frame(&gpu).expect("frame");
    let slots: Vec<u32> = sel.iter().map(|s| tg.slot_of(s.key, s.page.level).unwrap()).collect();
    let verts = tg.read_vertices(&gpu, &mut graph, &slots);
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let f = face_frame(face);
    let mut rows = Vec::new();
    let mut worst_analytic: f64 = 0.0;
    for (c, s) in sel.iter().enumerate() {
        let v = s.key.level + 3;
        let (_, i0, j0, size) = s.key.footprint();
        let step = size / 8;
        let page = t.store.get(s.page).unwrap();
        let fm = page_finest_m(s.page);
        let mut ang = Vec::new();
        let mut dh = Vec::new();
        // the parent level's surface stored for the morph (terrain-0004), at even vertices
        let (mut ang_c, mut dh_c) = (Vec::new(), Vec::new());
        let cpage_key = t.page_for(face, i0 + size / 2, j0 + size / 2, v - 1);
        let cpage = t.store.get(cpage_key).unwrap();
        let cfm = page_finest_m(cpage_key);
        let mut h64 = [[0.0f64; 9]; 9];
        let mut h32 = [[0.0f32; 9]; 9];
        let mut hg = [[0.0f32; 9]; 9];
        for b in 0..9u64 {
            for a in 0..9u64 {
                let (i, j) = (i0 + a * step, j0 + b * step);
                let r = t.eval(&page, fm, face, i, j, DVec2::ZERO, v, s.h_ref);
                let n64 = Terrain::normal(face, i, j, v, s.h_ref + r.h_rel, &r);
                let w = verts[c * 81 + (b * 9 + a) as usize];
                let ng = f * oct_decode(w[1]);
                ang.push(angle_deg(ng, n64));
                let hgpu = f32::from_bits(w[0]);
                dh.push((hgpu as f64 - r.h_rel).abs());
                if a % 2 == 0 && b % 2 == 0 {
                    let rc = t.eval(&cpage, cfm, face, i, j, DVec2::ZERO, v - 1, s.h_ref);
                    let nc64 = Terrain::normal(face, i, j, v - 1, s.h_ref + rc.h_rel, &rc);
                    let dhc = stw_terrain::morph::f16_to_f64(((w[1] >> 24) | ((w[2] >> 24) << 8)) as u16);
                    dh_c.push((hgpu as f64 + dhc - rc.h_rel).abs());
                    ang_c.push(angle_deg(f * oct_decode(w[2]), nc64));
                }
                h64[b as usize][a as usize] = s.h_ref + r.h_rel;
                h32[b as usize][a as usize] = (s.h_ref + r.h_rel) as f32;
                hg[b as usize][a as usize] = hgpu;
            }
        }
        // geometric (finite-difference) normals over the interior 7 x 7 vertices:
        // from GPU relative heights, and from absolute f32 heights (negative control)
        let (mut fd_rel, mut fd_abs, mut fd_abs_fwd) = (Vec::new(), Vec::new(), Vec::new());
        for b in 1..8usize {
            for a in 1..8usize {
                let (i, j) = (i0 + a as u64 * step, j0 + b as u64 * step);
                let d64 = DVec2::new(h64[b][a + 1] - h64[b][a - 1], h64[b + 1][a] - h64[b - 1][a]) * 0.5;
                let drel = DVec2::new((hg[b][a + 1] - hg[b][a - 1]) as f64, (hg[b + 1][a] - hg[b - 1][a]) as f64) * 0.5;
                let dabs = DVec2::new((h32[b][a + 1] - h32[b][a - 1]) as f64, (h32[b + 1][a] - h32[b - 1][a]) as f64) * 0.5;
                let mk = |d: DVec2| {
                    let hs = stw_terrain::HeightSample { h_rel: 0.0, dh_di: d.x / step as f64, dh_dj: d.y / step as f64 };
                    Terrain::normal(face, i, j, v, h64[b][a], &hs)
                };
                let n_ref = mk(d64);
                fd_rel.push(angle_deg(mk(drel), n_ref));
                fd_abs.push(angle_deg(mk(dabs), n_ref));
                // one-sided differences over one cell, the case core-coords predicted (+-6.5 deg)
                let f64d = DVec2::new(h64[b][a + 1] - h64[b][a], h64[b + 1][a] - h64[b][a]);
                let f32d = DVec2::new((h32[b][a + 1] - h32[b][a]) as f64, (h32[b + 1][a] - h32[b][a]) as f64);
                fd_abs_fwd.push(angle_deg(mk(f32d), mk(f64d)));
            }
        }
        let max_a = ang.iter().cloned().fold(0.0, f64::max);
        if (24..=31).contains(&v) {
            worst_analytic = worst_analytic.max(max_a);
        }
        let row = serde_json::json!({
            "vertex_level": v, "cell_m": s.cell_m, "page_level": s.page.level, "h_ref": s.h_ref,
            "analytic_gpu_vs_f64_deg": {"max": max_a, "p99": pct(&ang, 0.99), "median": pct(&ang, 0.5)},
            "gpu_h_rel_err_m_max": dh.iter().cloned().fold(0.0, f64::max),
            "parent_level_h_err_m_max": dh_c.iter().cloned().fold(0.0, f64::max),
            "parent_level_normal_err_deg_max": ang_c.iter().cloned().fold(0.0, f64::max),
            "fd_relative_f32_vs_f64_deg": {"max": fd_rel.iter().cloned().fold(0.0, f64::max), "median": pct(&fd_rel, 0.5)},
            "fd_absolute_f32_vs_f64_deg": {"max": fd_abs.iter().cloned().fold(0.0, f64::max), "median": pct(&fd_abs, 0.5)},
            "fd_forward_absolute_f32_vs_f64_deg": {"max": fd_abs_fwd.iter().cloned().fold(0.0, f64::max), "median": pct(&fd_abs_fwd, 0.5)},
        });
        eprintln!("{row}");
        rows.push(row);
    }
    serde_json::json!({"metric": "terrain/normal_err_deg", "summit": TWIN_PEAKS, "worst_levels_24_31_deg": worst_analytic, "rows": rows})
}

fn stats(d: &[f64]) -> serde_json::Value {
    if d.is_empty() {
        return serde_json::json!({"n": 0});
    }
    let n = d.len() as f64;
    let mean = d.iter().sum::<f64>() / n;
    let rmse = (d.iter().map(|x| x * x).sum::<f64>() / n).sqrt();
    let med = pct(d, 0.5);
    let ad: Vec<f64> = d.iter().map(|x| (x - med).abs()).collect();
    let abs: Vec<f64> = d.iter().map(|x| x.abs()).collect();
    serde_json::json!({"n": d.len(), "bias_mean": mean, "rmse": rmse, "median": med, "nmad": 1.4826 * pct(&ad, 0.5), "p95_abs": pct(&abs, 0.95), "max_abs": pct(&abs, 1.0)})
}

fn lidar_metric(t: &Terrain, pages: &std::path::Path) -> serde_json::Value {
    let ck_dir = PageStore::default_dir();
    let bytes = std::fs::read(ck_dir.join("checkpoints.bin")).expect("checkpoints.bin");
    let rec: Vec<f64> = bytes.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let mut by: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    for r in rec.chunks_exact(6) {
        let (lat, lon, h, proj) = (r[0], r[1], r[2], r[3] as u32);
        let (ht, n) = t.height_at(lat, lon, 23);
        let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let slope = n.dot(up).clamp(-1.0, 1.0).acos().to_degrees();
        let d = ht - h;
        // project tags of index.json `checkpoints.record` (3 to 5 from pages v4, terrain-0018)
        let region = match proj {
            2 => "valley_2023_slco",
            3 => "2018_central_ql1",
            4 => "2018_central_ql2",
            5 => "2023_usfs_r4",
            _ => "mountains_2020_ql1",
        };
        let class = if slope < 10.0 { "slope_0_10" } else if slope < 30.0 { "slope_10_30" } else { "slope_30_plus" };
        by.entry("all".into()).or_default().push(d);
        by.entry(region.into()).or_default().push(d);
        by.entry(format!("{region}/{class}")).or_default().push(d);
    }
    let mut out = serde_json::Map::new();
    for (k, v) in &by {
        out.insert(k.clone(), stats(v));
        eprintln!("{k}: {}", stats(v));
    }
    serde_json::json!({"metric": "terrain/lidar_rmse_m", "pages": pages.display().to_string(), "level": 23, "groups": out})
}

/// terrain-0004: height step across the face 4 / face 2 edge. 600 edge points between
/// 125 W and 95 W; at each, the CPU height 1 cm to either side (one on each face) at the
/// data level 11 and at level 32 (data plus refinement).
fn seam_metric(t: &Terrain) -> serde_json::Value {
    let face = |lat: f64, lon: f64| stw_planet_shape::cube::face_of(normal_from_geodetic(lat.to_radians(), lon.to_radians()));
    let mut out = serde_json::Map::new();
    for level in [11u8, 20, 32] {
        let mut d = Vec::new();
        let mut over: Vec<serde_json::Value> = Vec::new();
        for k in 0..600 {
            let lon = -125.0 + 30.0 * (k as f64 + 0.5) / 600.0;
            let (mut lo, mut hi) = (30.0, 60.0);
            if face(lo, lon) != 4 || face(hi, lon) != 2 {
                continue;
            }
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if face(mid, lon) == 4 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let e = 1e-7; // degrees, about 1 cm
            let (a, b) = (t.height_at(lo - e, lon, level).0, t.height_at(hi + e, lon, level).0);
            d.push((a - b).abs());
            if (a - b).abs() > 1.0 {
                // page levels on each side: a data-coverage change rather than the edge itself?
                let pl = |lat: f64| {
                    let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
                    t.page_for(k.face, k.i as u64, k.j as u64, level).level
                };
                over.push(serde_json::json!([lon, (a - b).abs(), pl(lo - e), pl(hi + e)]));
            }
        }
        d.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let r = serde_json::json!({"points": d.len(), "p50_m": pct(&d, 0.5), "p99_m": pct(&d, 0.99), "max_m": d.last(), "over_1m_lon_step_pages": over});
        eprintln!("level {level}: {r}");
        out.insert(format!("level_{level}"), r);
    }
    serde_json::json!({"metric": "terrain/face_edge_step_m", "edge": "face 4 / face 2, 125 W to 95 W", "levels": out})
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let which = args.get(1).cloned().unwrap_or_default();
    let pages = arg("--pages").map(PathBuf::from).unwrap_or_else(PageStore::default_dir);
    let t = Terrain { store: PageStore::open(&pages).expect("pages"), ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3), albedo: None };
    let res = match which.as_str() {
        "normal" => normal_metric(&t),
        "lidar" => lidar_metric(&t, &pages),
        "seam" => seam_metric(&t),
        _ => panic!("usage: terrain-metrics normal|lidar|seam [--pages DIR] [--json OUT]"),
    };
    let text = serde_json::to_string_pretty(&res).unwrap();
    if let Some(p) = arg("--json") {
        std::fs::write(p, &text).unwrap();
    }
    println!("{text}");
}
