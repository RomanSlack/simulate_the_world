//! Unit bench for `planet-shape-0004`: GPU `rel_offset` against f64 truth.
//!
//! Three sweeps, all evaluated by the shader (`shaders/planet_shape.slang`)
//! and read back:
//! - **levels**: node levels 0 to 29, anchors at node centres on random faces
//!   and positions (including nodes straddling the face midline), the 9 x 9
//!   cluster vertices plus random interior points with sub-unit offsets,
//!   node reference heights from -11 km to +9 km and relative heights up to
//!   the node size. Error in px at the distance the node is drawn (4 px
//!   target, S1's split rule: a cluster's cells are 1/8 of the node and are
//!   drawn at cell / distance x 935 = 4 px).
//! - **offsets**: the GPU-driven camera-cell case, anchors at level-16 cell
//!   centres and offsets of 2^0 to 2^24 finest units; relative error as a
//!   function of offset size (px when seen from the anchor = relative x 935).
//! - **edges**: nodes at levels 4, 12, 20, 29 on both sides of each of the 12
//!   face edges (including the corner nodes); the same edge vertex placed
//!   from both anchors, and each against truth.
//!
//! Negative control: the naive formula (absolute f32 positions subtracted).
//!
//! Usage: planet-shape-gpu-offset [--quick]
//! Output: out/planet-shape/gpu_offset.json, one scorecard line appended to
//! out/scorecards.jsonl (repo root).

use glam::{DVec2, DVec3, Vec2};
use std::io::Write;
use std::path::PathBuf;
use stw_planet_shape::cube::{FINEST, face_xyz_to_uv, finest_to_normal, quadratic_uv_to_st};
use stw_planet_shape::gpu::{OffsetSample, RelOffsetProbe};
use stw_planet_shape::offset::{
    OffsetAnchor, rel_offset_emulated, rel_offset_f64, rel_offset_naive_f32, split_offset,
};
use stw_planet_shape::{CellKey, cell_metrics};

const PX_PER_RAD: f64 = 935.3; // 1920x1080, 60 degree vertical field of view
const SPLIT_PX: f64 = 4.0;

struct SplitMix(u64);
impl SplitMix {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
}

/// One evaluation: anchor, offset, and how to score it.
struct Case {
    anchor: usize,
    di: i64,
    dj: i64,
    sub: DVec2,
    h_rel: f64,
    /// Distance at which the vertex is seen, metres (px = err / dist x 935).
    dist: f64,
    group: String,
}

/// Ground size of a node (longest cell edge at its centre) and the distance
/// at which it is drawn with the 4 px target (cells are 1/8 of the node).
fn draw_distance(face: u8, level: u8, i0: u64, j0: u64) -> (f64, f64) {
    let shift = 32 - level as u32;
    let k = CellKey::new(face, level, (i0 >> shift) as u32, (j0 >> shift) as u32);
    let (es, et, _) = cell_metrics(k);
    let size = es.max(et);
    (size, size / 8.0 * PX_PER_RAD / SPLIT_PX)
}

fn h_rel_for(rng: &mut SplitMix, h_ref: f64, span: f64) -> f64 {
    let h = (h_ref + (rng.f64() * 2.0 - 1.0) * span).clamp(-11_000.0, 9_000.0);
    h - h_ref
}

const H_REFS: [f64; 5] = [-11_000.0, 0.0, 1_300.0, 3_453.0, 9_000.0];

fn level_sweep(
    rng: &mut SplitMix,
    quick: bool,
    anchors: &mut Vec<OffsetAnchor>,
    cases: &mut Vec<Case>,
) {
    let nodes_per_level = if quick { 6 } else { 36 };
    for level in 0..=29u8 {
        let size = 1u64 << (32 - level as u32);
        let count = 1u64 << level;
        for k in 0..nodes_per_level {
            let face = (k % 6) as u8;
            let pick = |rng: &mut SplitMix| match k % 4 {
                0 => count / 2, // node touching the face midline (s = 1/2)
                1 => count - 1, // last node: touches a face edge
                _ => rng.below(count),
            };
            let (ni, nj) = (pick(rng), rng.below(count));
            let (i0, j0) = (ni * size + size / 2, nj * size + size / 2);
            let h_ref = H_REFS[k % H_REFS.len()];
            let (node_m, dist) = draw_distance(face, level, i0, j0);
            let span = node_m.min(20_000.0);
            anchors.push(OffsetAnchor::enu(face, i0, j0, h_ref));
            let a = anchors.len() - 1;
            let half = (size / 2) as i64;
            let step = (size / 8) as i64;
            for gy in 0..=8i64 {
                for gx in 0..=8i64 {
                    let h_rel = h_rel_for(rng, h_ref, span);
                    let (di, dj) = (-half + gx * step, -half + gy * step);
                    cases.push(Case {
                        anchor: a,
                        di,
                        dj,
                        sub: DVec2::ZERO,
                        h_rel,
                        dist,
                        group: format!("level {level}"),
                    });
                }
            }
            for _ in 0..32 {
                let di = rng.below(size) as i64 - half;
                let dj = rng.below(size) as i64 - half;
                let sub = DVec2::new(rng.f64(), rng.f64());
                let h_rel = h_rel_for(rng, h_ref, span);
                cases.push(Case {
                    anchor: a,
                    di,
                    dj,
                    sub,
                    h_rel,
                    dist,
                    group: format!("level {level}"),
                });
            }
        }
    }
}

fn offset_sweep(
    rng: &mut SplitMix,
    quick: bool,
    anchors: &mut Vec<OffsetAnchor>,
    cases: &mut Vec<Case>,
) {
    let anchors_n = if quick { 6 } else { 48 };
    let per = if quick { 8 } else { 64 };
    for k in 0..anchors_n {
        let face = (k % 6) as u8;
        let size = 1u64 << 16; // level-16 cell (Lc)
        let (ni, nj) = (rng.below(1 << 16), rng.below(1 << 16));
        let (i0, j0) = (ni * size + size / 2, nj * size + size / 2);
        let h_ref = H_REFS[k % H_REFS.len()];
        anchors.push(OffsetAnchor::enu(face, i0, j0, h_ref));
        let a = anchors.len() - 1;
        for e in 0..=24u32 {
            for _ in 0..per {
                let mag = (1u64 << e) as f64 * (1.0 + rng.f64());
                let ang = rng.f64() * std::f64::consts::TAU;
                let clamp = |c: u64, d: f64| (d as i64).clamp(-(c as i64), (FINEST - 1 - c) as i64);
                let di = clamp(i0, mag * ang.cos());
                let dj = clamp(j0, mag * ang.sin());
                let sub = DVec2::new(rng.f64(), rng.f64());
                let ground = mag * 2.0e-3; // finest unit is about 2 mm
                let h_rel = h_rel_for(rng, h_ref, ground.min(100.0));
                let t = rel_offset_f64(&anchors[a], di, dj, sub, h_rel);
                cases.push(Case {
                    anchor: a,
                    di,
                    dj,
                    sub,
                    h_rel,
                    dist: t.length().max(1e-9),
                    group: format!("offset 2^{e}"),
                });
            }
        }
    }
}

/// The 12 cube edges as (face, side) pairs seen from the lower face number.
/// side: 0 = u -1 (I = 0), 1 = u +1 (I = 2^32), 2 = v -1 (J = 0), 3 = v +1.
fn edges() -> Vec<(u8, u8, u8)> {
    let mut out = Vec::new();
    for f in 0..6u8 {
        for side in 0..4u8 {
            let (i, j) = match side {
                0 => (0, FINEST / 2),
                1 => (FINEST, FINEST / 2),
                2 => (FINEST / 2, 0),
                _ => (FINEST / 2, FINEST),
            };
            let n = finest_to_normal(f, i, j);
            let g = (0..6u8)
                .filter(|&g| g != f)
                .max_by(|&a, &b| {
                    let da = stw_planet_shape::cube::face_uv_to_xyz(a, 0.0, 0.0).dot(n);
                    let db = stw_planet_shape::cube::face_uv_to_xyz(b, 0.0, 0.0).dot(n);
                    da.total_cmp(&db)
                })
                .unwrap();
            if f < g {
                out.push((f, side, g));
            }
        }
    }
    out
}

/// Finest coordinates of a vertex `n` on face `g` (exact for edge vertices).
fn finest_on_face(g: u8, n: DVec3) -> (u64, u64) {
    let uv = face_xyz_to_uv(g, n);
    let to = |u: f64| (quadratic_uv_to_st(u.clamp(-1.0, 1.0)) * FINEST as f64).round() as u64;
    let (mut i, mut j) = (to(uv.x), to(uv.y));
    // Search a few units around the rounded value for the bit-identical vertex.
    'outer: for di in -2i64..=2 {
        for dj in -2i64..=2 {
            let (ci, cj) = (i as i64 + di, j as i64 + dj);
            if ci < 0 || cj < 0 || ci > FINEST as i64 || cj > FINEST as i64 {
                continue;
            }
            if finest_to_normal(g, ci as u64, cj as u64) == n {
                (i, j) = (ci as u64, cj as u64);
                break 'outer;
            }
        }
    }
    assert_eq!(
        finest_to_normal(g, i, j),
        n,
        "edge vertex not found on face {g}"
    );
    (i, j)
}

struct EdgePair {
    a: usize,
    b: usize,
    case_a: usize,
    case_b: usize,
    dist: f64,
    edge: String,
}

fn edge_sweep(
    rng: &mut SplitMix,
    anchors: &mut Vec<OffsetAnchor>,
    cases: &mut Vec<Case>,
    pairs: &mut Vec<EdgePair>,
) {
    for (f, side, g) in edges() {
        for level in [4u8, 12, 20, 29] {
            let size = 1u64 << (32 - level as u32);
            let count = 1u64 << level;
            for along in [0u64, count / 3, count - 1] {
                // Node on face f touching the edge, at position `along`.
                let (ni, nj) = match side {
                    0 => (0, along),
                    1 => (count - 1, along),
                    2 => (along, 0),
                    _ => (along, count - 1),
                };
                let (i0, j0) = (ni * size + size / 2, nj * size + size / 2);
                // The 9 edge vertices of that node.
                let verts: Vec<(u64, u64)> = (0..=8u64)
                    .map(|k| {
                        let t = along * size + k * size / 8;
                        match side {
                            0 => (0, t),
                            1 => (FINEST, t),
                            2 => (t, 0),
                            _ => (t, FINEST),
                        }
                    })
                    .collect();
                // Node on face g containing the middle edge vertex.
                let mid = finest_to_normal(f, verts[4].0, verts[4].1);
                let (gi, gj) = finest_on_face(g, mid);
                let gni = (gi.min(FINEST - 1)) / size;
                let gnj = (gj.min(FINEST - 1)) / size;
                let (gi0, gj0) = (gni * size + size / 2, gnj * size + size / 2);
                let h_ref = 1_300.0;
                let (node_m, dist) = draw_distance(f, level, i0, j0);
                anchors.push(OffsetAnchor::enu(f, i0, j0, h_ref));
                let a = anchors.len() - 1;
                anchors.push(OffsetAnchor::enu(g, gi0, gj0, h_ref));
                let b = anchors.len() - 1;
                for &(vi, vj) in &verts {
                    let n = finest_to_normal(f, vi, vj);
                    let (wi, wj) = finest_on_face(g, n);
                    let h_rel = h_rel_for(rng, h_ref, node_m.min(10.0));
                    let edge = format!("face {f}/{g}");
                    cases.push(Case {
                        anchor: a,
                        di: vi as i64 - i0 as i64,
                        dj: vj as i64 - j0 as i64,
                        sub: DVec2::ZERO,
                        h_rel,
                        dist,
                        group: edge.clone(),
                    });
                    cases.push(Case {
                        anchor: b,
                        di: wi as i64 - gi0 as i64,
                        dj: wj as i64 - gj0 as i64,
                        sub: DVec2::ZERO,
                        h_rel,
                        dist,
                        group: edge.clone(),
                    });
                    pairs.push(EdgePair {
                        a,
                        b,
                        case_a: cases.len() - 2,
                        case_b: cases.len() - 1,
                        dist,
                        edge,
                    });
                }
            }
        }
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

#[derive(Default, Clone)]
struct Stat {
    n: usize,
    max_px: f64,
    max_rel: f64,
    max_err_m: f64,
    naive_max_px: f64,
    naive_max_rel: f64,
    emu_max_px: f64,
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/planet-shape");
    std::fs::create_dir_all(&out).expect("out dir");
    let probe = RelOffsetProbe::new().expect("GPU required");
    eprintln!("adapter: {} (driver {})", probe.adapter, probe.driver);

    let mut rng = SplitMix(0x5354_5730_3034_0001);
    let (mut anchors, mut cases, mut pairs) = (Vec::new(), Vec::new(), Vec::new());
    level_sweep(&mut rng, quick, &mut anchors, &mut cases);
    offset_sweep(&mut rng, quick, &mut anchors, &mut cases);
    edge_sweep(&mut rng, &mut anchors, &mut cases, &mut pairs);
    eprintln!(
        "{} anchors, {} samples, {} edge pairs",
        anchors.len(),
        cases.len(),
        pairs.len()
    );

    let gpu_anchors: Vec<_> = anchors.iter().map(|a| a.gpu()).collect();
    let samples: Vec<OffsetSample> = cases
        .iter()
        .map(|c| {
            let (di, sx) = split_offset(c.di, c.sub.x);
            let (dj, sy) = split_offset(c.dj, c.sub.y);
            OffsetSample::new(di, dj, Vec2::new(sx, sy), c.h_rel as f32, c.anchor as u32)
        })
        .collect();
    let mut gpu = Vec::with_capacity(samples.len());
    for chunk in samples.chunks(1 << 20) {
        gpu.extend(probe.run(&gpu_anchors, chunk));
    }

    let mut groups: Vec<(String, Stat)> = Vec::new();
    let mut truths = Vec::with_capacity(cases.len());
    for (k, c) in cases.iter().enumerate() {
        let a = &anchors[c.anchor];
        let t = rel_offset_f64(a, c.di, c.dj, c.sub, c.h_rel);
        truths.push(t);
        let err = (gpu[k].as_dvec3() - t).length();
        let s = &samples[k];
        let emu = rel_offset_emulated(
            &gpu_anchors[c.anchor],
            s.di,
            s.dj,
            Vec2::from(s.sub),
            s.h_rel,
        )
        .as_dvec3();
        let naive = rel_offset_naive_f32(a, c.di, c.dj, c.sub, c.h_rel);
        let nerr = (naive - t).length();
        let len = t.length().max(1e-6);
        if groups.last().is_none_or(|(g, _)| *g != c.group) {
            if let Some(i) = groups.iter().position(|(g, _)| *g == c.group) {
                let item = groups.remove(i);
                groups.push(item);
            } else {
                groups.push((c.group.clone(), Stat::default()));
            }
        }
        let st = &mut groups.last_mut().unwrap().1;
        st.n += 1;
        st.max_px = st.max_px.max(err / c.dist * PX_PER_RAD);
        st.max_err_m = st.max_err_m.max(err);
        st.max_rel = st.max_rel.max(err / len);
        st.naive_max_px = st.naive_max_px.max(nerr / c.dist * PX_PER_RAD);
        st.naive_max_rel = st.naive_max_rel.max(nerr / len);
        st.emu_max_px = st.emu_max_px.max((emu - t).length() / c.dist * PX_PER_RAD);
    }
    // Edge seams: the same vertex from two faces' anchors, compared in f64.
    let mut seam_px = 0.0f64;
    let mut seam_by_edge: Vec<(String, f64)> = Vec::new();
    for p in &pairs {
        let (aa, ab) = (&anchors[p.a], &anchors[p.b]);
        let wa = aa.origin() + aa.basis * gpu[p.case_a].as_dvec3();
        let wb = ab.origin() + ab.basis * gpu[p.case_b].as_dvec3();
        let px = (wa - wb).length() / p.dist * PX_PER_RAD;
        seam_px = seam_px.max(px);
        match seam_by_edge.iter_mut().find(|(e, _)| *e == p.edge) {
            Some((_, m)) => *m = m.max(px),
            None => seam_by_edge.push((p.edge.clone(), px)),
        }
    }

    let to_json = |(g, s): &(String, Stat)| {
        serde_json::json!({
            "group": g, "n": s.n, "gpu_max_px": s.max_px, "gpu_max_rel": s.max_rel, "gpu_max_err_m": s.max_err_m,
            "emu_max_px": s.emu_max_px, "naive_max_px": s.naive_max_px, "naive_max_rel": s.naive_max_rel,
        })
    };
    let sel = |pre: &str| {
        groups
            .iter()
            .filter(|(g, _)| g.starts_with(pre))
            .collect::<Vec<_>>()
    };
    let max_of = |v: &[&(String, Stat)], f: fn(&Stat) -> f64| {
        v.iter().map(|(_, s)| f(s)).fold(0.0, f64::max)
    };
    let (lv, of, ed) = (sel("level"), sel("offset"), sel("face"));
    let drawn_px = max_of(&lv, |s| s.max_px).max(max_of(&ed, |s| s.max_px));
    let offset_px = max_of(&of, |s| s.max_px);
    for (g, s) in &groups {
        eprintln!(
            "{g:>12}: n {:6}  gpu {:.2e} px (rel {:.2e}, {:.2e} m)  naive {:.2e} px (rel {:.2e})",
            s.n, s.max_px, s.max_rel, s.max_err_m, s.naive_max_px, s.naive_max_rel
        );
    }
    eprintln!("edge seams: max {seam_px:.2e} px");
    let metric = drawn_px.max(offset_px).max(seam_px);
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "planet-shape-gpu-offset",
        "layer": "planet-shape",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "adapter": probe.adapter, "driver": probe.driver,
        "samples": cases.len(), "anchors": anchors.len(), "edge_pairs": pairs.len(),
        "metrics": {
            "planet-shape/gpu_offset_err_px": metric,
            "gpu_offset_px_at_draw_distance": drawn_px,
            "gpu_offset_px_seen_from_anchor_2e0_to_2e24": offset_px,
            "gpu_offset_edge_seam_px": seam_px,
            "gpu_offset_max_rel_levels": max_of(&lv, |s| s.max_rel),
            "gpu_offset_max_rel_offsets": max_of(&of, |s| s.max_rel),
            "naive_px_at_draw_distance": max_of(&lv, |s| s.naive_max_px),
        },
        "target": {"planet-shape/gpu_offset_err_px": 0.01},
        "pass": metric <= 0.01,
    });
    let report = serde_json::json!({
        "summary": summary,
        "groups": groups.iter().map(to_json).collect::<Vec<_>>(),
        "seams": seam_by_edge.iter().map(|(e, m)| serde_json::json!({"edge": e, "max_px": m})).collect::<Vec<_>>(),
    });
    std::fs::write(
        out.join("gpu_offset.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .expect("write report");
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{summary}").expect("append scorecard");
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&summary["metrics"]).unwrap()
    );
    eprintln!("pass: {}", summary["pass"]);
}
