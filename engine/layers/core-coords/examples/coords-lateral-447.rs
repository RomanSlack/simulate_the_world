//! Bench scene `coords-lateral-447` (`core-coords-0003`): precision during
//! lateral flight across thousands of anchors, the case spike S0 never tested.
//!
//! The camera flies 60 s at 447 m/s (1000 mph), 100 m above the WGS84
//! ellipsoid, due north along the meridian 112.52 W, across the cube face 4 /
//! face 2 edge (the edge nearest The Dive; it is crossed at second 30),
//! looking 15 degrees below the horizon. Every frame, terrain clusters are
//! selected with S1's rule (a cluster at level L holds 8 x 8 cells at level
//! L + 3; split while a cell is larger than 4 px), frustum-culled, and drawn
//! as 9 x 9 vertices on the ellipsoid (h = 0) relative to an anchor at the
//! cluster centre (`planet-shape` key-to-ECEF and ENU basis), vertices stored
//! in f32 in the anchor basis, CPU-computed `rel()` per anchor (the
//! CPU-driven path). The GPU's own clip positions are read back
//! (`GpuClipProbe`) and compared with f64 truth.
//!
//! Two numbers: the worst on-screen error of any vertex against truth, and
//! the worst on-screen distance between the GPU results for the same vertex
//! drawn from two different anchors (neighbouring clusters, LOD boundaries,
//! and clusters on the two sides of the face edge).
//!
//! It lives in `examples/` because it uses `stw-planet-shape`, which depends
//! on this crate (a dev-dependency is allowed to close that loop).
//!
//! Usage: cargo run --release -p stw-core-coords --example coords-lateral-447 [-- --quick] [--every N]
//! Output: out/coords-lateral-447/{frames.jsonl,summary.json}, one scorecard
//! line appended to out/scorecards.jsonl (repo root).

use glam::{DMat3, DVec3, UVec2};
use rustc_hash::{FxHashMap, FxHashSet};
use std::io::Write;
use std::path::PathBuf;
use stw_core_coords::gpu::{GpuClipProbe, ProbeSample};
use stw_core_coords::precision::{check, truth_rel};
use stw_core_coords::{
    Anchor, AnchorOwner, AnchorRte, CameraGpu, CameraState, near_plane, view_proj_rte_f64,
};
use stw_planet_shape::cube::{face_of, finest_to_normal};
use stw_planet_shape::offset::{OffsetAnchor, rel_offset_f64};
use stw_planet_shape::{CellKey, WGS84, cell_metrics, enu_basis, normal_from_geodetic};

const W: u32 = 1920;
const H: u32 = 1080;
const SPEED: f64 = 447.0; // m/s, 1000 mph
const ALTITUDE: f64 = 100.0; // m above the ellipsoid
const DURATION: f64 = 60.0; // s
const DT: f64 = 0.01; // 100 FPS
const LON_DEG: f64 = -112.52;
const PITCH_DEG: f64 = -15.0;
const SPLIT_PX: f64 = 4.0;
const MAX_LEVEL: u8 = 29;

/// One drawn cluster: its key, anchor and f64 vertex locals (anchor basis).
struct Cluster {
    anchor: Anchor,
    locals: Vec<DVec3>,
    /// Vertex identity: bit pattern of the (face-independent) unit normal.
    ids: Vec<[u64; 3]>,
}

fn build_cluster(k: CellKey) -> Cluster {
    let shift = 32 - k.level as u32;
    let size = 1u64 << shift;
    let (i0, j0) = ((k.i as u64) << shift, (k.j as u64) << shift);
    let (ci, cj) = (i0 + size / 2, j0 + size / 2);
    let oa = OffsetAnchor::enu(k.face, ci, cj, 0.0);
    let anchor = Anchor {
        origin: oa.origin(),
        basis: oa.basis,
        owner: AnchorOwner::Cell([(k.face as u32) << 8 | k.level as u32, k.i, k.j]),
    };
    let step = size / 8;
    let mut locals = Vec::with_capacity(81);
    let mut ids = Vec::with_capacity(81);
    for gy in 0..=8u64 {
        for gx in 0..=8u64 {
            let (vi, vj) = (i0 + gx * step, j0 + gy * step);
            // Cancellation-free f64 offset from the anchor (planet-shape-0004 truth).
            let l = rel_offset_f64(
                &oa,
                vi as i64 - ci as i64,
                vj as i64 - cj as i64,
                Default::default(),
                0.0,
            );
            locals.push(l);
            let n = finest_to_normal(k.face, vi, vj);
            ids.push([n.x.to_bits(), n.y.to_bits(), n.z.to_bits()]);
        }
    }
    Cluster {
        anchor,
        locals,
        ids,
    }
}

/// View frustum planes through the camera (inward unit normals, camera-
/// relative) plus the near plane, for bounding-sphere culling.
fn frustum(cam: &CameraState) -> [(DVec3, f64); 5] {
    let r = cam.rot;
    let (right, up, fwd) = (r * DVec3::X, r * DVec3::Y, -(r * DVec3::Z));
    let ty = (cam.fov_y * 0.5).tan();
    let tx = ty * cam.aspect();
    [
        (up.cross(fwd + right * tx).normalize(), 0.0),
        ((fwd - right * tx).cross(up).normalize(), 0.0),
        ((fwd + up * ty).cross(right).normalize(), 0.0),
        (right.cross(fwd - up * ty).normalize(), 0.0),
        (fwd, cam.near),
    ]
}

fn visible(planes: &[(DVec3, f64); 5], c_rel: DVec3, radius: f64) -> bool {
    planes.iter().all(|(n, d)| n.dot(c_rel) - d >= -radius)
}

/// S1-style quadtree selection from the six face roots.
fn select(cam: &CameraState, out: &mut Vec<CellKey>) {
    let planes = frustum(cam);
    // Flat terrain at h = 0: nothing beyond the geometric horizon (35.7 km) is visible.
    let horizon = (2.0 * WGS84.a * ALTITUDE).sqrt() + 1_000.0;
    let mut stack: Vec<CellKey> = (0..6).map(|f| CellKey::new(f, 0, 0, 0)).collect();
    while let Some(k) = stack.pop() {
        let (es, et, _) = cell_metrics(k);
        let size = es.max(et);
        let radius = 0.75 * (es + et) + size * size / (8.0 * WGS84.b * WGS84.b / WGS84.a);
        let c = stw_planet_shape::key_point(k, 0.0) - cam.pos;
        let dist = (c.length() - radius).max(cam.near);
        if dist > horizon {
            continue;
        }
        if !visible(&planes, c, radius) {
            continue;
        }
        let cell = size / 8.0;
        if k.level < MAX_LEVEL && cell / dist * cam.px_per_rad() > SPLIT_PX {
            for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                stack.push(CellKey::new(
                    k.face,
                    k.level + 1,
                    2 * k.i + di,
                    2 * k.j + dj,
                ));
            }
        } else if k.level >= 3 {
            out.push(k);
        }
    }
}

/// Latitude (radians) on the flight meridian where the face changes from 4 to 2.
fn face_edge_lat() -> f64 {
    let lon = LON_DEG.to_radians();
    let (mut lo, mut hi) = (40f64.to_radians(), 46f64.to_radians());
    assert_eq!(face_of(normal_from_geodetic(lo, lon)), 4);
    assert_eq!(face_of(normal_from_geodetic(hi, lon)), 2);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if face_of(normal_from_geodetic(mid, lon)) == 4 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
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
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    let every: usize = args
        .iter()
        .position(|a| a == "--every")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(if quick { 100 } else { 1 });
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/coords-lateral-447");
    std::fs::create_dir_all(&out).expect("out dir");
    let probe = GpuClipProbe::new().expect("GPU required");
    eprintln!("adapter: {} (driver {})", probe.adapter, probe.driver);

    let lon = LON_DEG.to_radians();
    let lat_edge = face_edge_lat();
    // Start half the flight south of the edge (meridian arc, M at the edge).
    let m_edge = WGS84.meridian_radius(lat_edge);
    let mut lat = lat_edge - 0.5 * SPEED * DURATION / (m_edge + ALTITUDE);
    let frames = (DURATION / DT).round() as usize;

    let mut cache: FxHashMap<CellKey, Cluster> = FxHashMap::default();
    let mut distinct: FxHashSet<CellKey> = FxHashSet::default();
    let mut jsonl = std::fs::File::create(out.join("frames.jsonl")).expect("frames.jsonl");
    let (mut worst_px, mut worst_seam, mut worst_frame_p99) = (0.0f64, 0.0f64, 0.0f64);
    let (mut total_samples, mut measured_frames, mut seam_pairs) = (0usize, 0usize, 0usize);
    let mut face_edge_seam = 0.0f64;
    let mut max_level = 0u8;
    let mut sel = Vec::new();
    for fi in 0..frames {
        let t = fi as f64 * DT;
        if fi > 0 {
            lat += SPEED * DT / (WGS84.meridian_radius(lat) + ALTITUDE);
        }
        if fi % every != 0 {
            continue;
        }
        let n = normal_from_geodetic(lat, lon);
        let pos = WGS84.point_from_normal(n, ALTITUDE);
        let b = enu_basis(n);
        let (north, up) = (b.y_axis, b.z_axis);
        let p = PITCH_DEG.to_radians();
        let dir = north * p.cos() + up * p.sin();
        let cam = CameraState::look_to(
            pos,
            dir,
            up,
            60f64.to_radians(),
            UVec2::new(W, H),
            near_plane(ALTITUDE),
        );
        sel.clear();
        select(&cam, &mut sel);
        let mut anchors = Vec::with_capacity(sel.len());
        let mut samples = Vec::with_capacity(sel.len() * 81);
        let mut truth = Vec::with_capacity(sel.len() * 81);
        let mut ids = Vec::with_capacity(sel.len() * 81);
        let mut faces = Vec::with_capacity(sel.len() * 81);
        for k in &sel {
            distinct.insert(*k);
            max_level = max_level.max(k.level);
            let c = cache.entry(*k).or_insert_with(|| build_cluster(*k));
            let ai = anchors.len() as u32;
            anchors.push(AnchorRte::new(&c.anchor, &cam));
            for (l, id) in c.locals.iter().zip(&c.ids) {
                samples.push(ProbeSample::new(l.as_vec3(), ai));
                truth.push(truth_rel(&c.anchor, *l, &cam));
                ids.push(*id);
                faces.push(k.face);
            }
        }
        let cg = CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, fi as u32);
        let gpu = probe.run(&cg, &anchors, &samples);
        let e = check("gpu_readback", &truth, &gpu, &cam);
        // Seams: the same vertex from different anchors, on screen.
        let vp = view_proj_rte_f64(&cam);
        let to_px = |c: glam::Vec4| {
            let c = c.as_dvec4();
            glam::DVec2::new(c.x / c.w * W as f64 * 0.5, c.y / c.w * H as f64 * 0.5)
        };
        let mut first: FxHashMap<[u64; 3], usize> = FxHashMap::default();
        let mut seam = 0.0f64;
        for (s, id) in ids.iter().enumerate() {
            match first.get(id) {
                None => {
                    first.insert(*id, s);
                }
                Some(&f) => {
                    if samples[f].anchor == samples[s].anchor {
                        continue;
                    }
                    let tc = vp * truth[s].extend(1.0);
                    if tc.w <= 0.0 || (tc.x / tc.w).abs() > 1.0 || (tc.y / tc.w).abs() > 1.0 {
                        continue;
                    }
                    let d = (to_px(gpu[s]) - to_px(gpu[f])).length();
                    seam = seam.max(d);
                    seam_pairs += 1;
                    if faces[s] != faces[f] {
                        face_edge_seam = face_edge_seam.max(d);
                    }
                }
            }
        }
        worst_px = worst_px.max(e.max_px);
        worst_seam = worst_seam.max(seam);
        worst_frame_p99 = worst_frame_p99.max(e.p99_px);
        total_samples += e.n;
        measured_frames += 1;
        let line = serde_json::json!({
            "frame": fi, "t_s": t, "lat_deg": lat.to_degrees(), "clusters": sel.len(),
            "gpu": e.to_json(), "seam_max_px": seam, "distinct_anchors_so_far": distinct.len(),
        });
        writeln!(jsonl, "{line}").expect("frames.jsonl");
        if measured_frames % (600 / every).max(1) == 1 || every >= 100 && measured_frames % 10 == 1
        {
            eprintln!(
                "t {t:5.2} s lat {:.5}: {} clusters, max {:.2e} px, seam {:.2e} px, distinct anchors {}",
                lat.to_degrees(),
                sel.len(),
                e.max_px,
                seam,
                distinct.len()
            );
        }
        if cache.len() > 100_000 {
            cache.clear();
        }
    }
    let metric = worst_px.max(worst_seam);
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "coords-lateral-447",
        "layer": "core-coords",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "frames_measured": measured_frames, "every_nth_frame": every,
        "adapter": probe.adapter, "driver": probe.driver,
        "resolution": [W, H], "fov_y_deg": 60,
        "flight": {"speed_m_s": SPEED, "altitude_m": ALTITUDE, "duration_s": DURATION, "lon_deg": LON_DEG,
                   "face_edge_lat_deg": lat_edge.to_degrees(), "pitch_deg": PITCH_DEG},
        "distinct_anchors": distinct.len(), "samples_checked": total_samples, "seam_pairs": seam_pairs,
        "max_cluster_level": max_level,
        "metrics": {
            "core-coords/precision_px_max_lateral": metric,
            "precision_px_max_vs_truth": worst_px,
            "precision_px_frame_p99_max": worst_frame_p99,
            "seam_px_max_shared_vertex": worst_seam,
            "seam_px_max_across_face_edge": face_edge_seam,
        },
        "target": {"core-coords/precision_px_max_lateral": 0.01, "distinct_anchors_min": 10000},
        "pass": metric <= 0.01 && distinct.len() >= 10_000,
    });
    std::fs::write(
        out.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .expect("summary");
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{summary}").expect("append scorecard");
    eprintln!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
