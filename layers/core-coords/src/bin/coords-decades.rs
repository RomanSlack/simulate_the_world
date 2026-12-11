//! Bench scene `coords-decades`: spike S0's camera sweep (distance to target
//! from 10^7 m to 10^-5 m) through the `stw-core-coords` API, headless.
//!
//! Geometry: S0's nested rings (cell sizes 10 km down to 1 µm, factor 10 per
//! level) on a 6,371 km sphere at Twin Peaks, stored in f32 relative to one
//! anchor in its east-north-up basis (S0 used identity axes). For every frame
//! the vertices of levels relevant at that distance go through the GPU probe
//! (the blessed `rte_clip` vertex path, read back from a render target), the
//! CPU f32 emulation, and naive absolute f32, each checked against f64 truth.
//!
//! Usage: coords-decades [--quick] [--frames N]
//! Output: out/coords-decades/{frames.jsonl,summary.json} and one scorecard
//! line appended to out/scorecards.jsonl (repo root).

use glam::{DMat3, DVec3, UVec2, Vec3, Vec4};
use std::io::Write;
use std::path::PathBuf;
use stw_core_coords::gpu::{GpuClipProbe, ProbeSample};
use stw_core_coords::precision::{PxError, check, emulate_clip, max_px_between, truth_rel};
use stw_core_coords::{Anchor, AnchorOwner, AnchorRte, CameraGpu, CameraState, near_plane};

const W: u32 = 1920;
const H: u32 = 1080;
const R: f64 = 6_371_000.0; // S0's sphere radius
const TARGET_LAT: f64 = 40.5958; // Twin Peaks (Broads Fork), as in S0
const TARGET_LON: f64 = -111.7311;
const GRID: i32 = 40;
const HOLE: i32 = 4;
const K_MIN: i32 = -6;
const K_MAX: i32 = 4;
const D_START: f64 = 1.0e7;
const D_END: f64 = 1.0e-5;

struct Frame {
    anchor: Anchor,
    e: DVec3,
    n: DVec3,
    u: DVec3,
}

impl Frame {
    fn at(lat_deg: f64, lon_deg: f64) -> Self {
        let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
        let u = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        let e = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        let n = u.cross(e);
        let anchor = Anchor {
            origin: u * R,
            basis: DMat3::from_cols(e, n, u),
            owner: AnchorOwner::Free,
        };
        Frame { anchor, e, n, u }
    }

    /// Anchor-local (ENU) position of tangent-plane point (x, y) dropped onto
    /// the sphere, without cancellation (S0's formula).
    fn local(x: f64, y: f64) -> DVec3 {
        let r2 = x * x + y * y;
        DVec3::new(x, y, -r2 / (R + (R * R - r2).max(0.0).sqrt()))
    }
}

/// Unique grid vertices of every ring level, as (level, exact ENU local).
fn ring_vertices() -> Vec<(i32, DVec3)> {
    let mut out = Vec::new();
    let lo = (GRID - HOLE) / 2;
    for k in K_MIN..=K_MAX {
        let s = 10f64.powi(k);
        for j in 0..=GRID {
            for i in 0..=GRID {
                let inside = (lo + 1..lo + HOLE).contains(&i) && (lo + 1..lo + HOLE).contains(&j);
                if inside && k != K_MIN {
                    continue;
                }
                out.push((
                    k,
                    Frame::local((i - GRID / 2) as f64 * s, (j - GRID / 2) as f64 * s),
                ));
            }
        }
    }
    out
}

/// S0's camera path: log-uniform distance, elevation 85 to 30 degrees,
/// azimuth swinging 90 degrees.
fn camera(f: &Frame, t: f64) -> (CameraState, f64) {
    let dist = D_START * (D_END / D_START).powf(t);
    let elev = (85.0 - 55.0 * t).to_radians();
    let az = (90.0 * t).to_radians();
    let dir = f.u * elev.sin() + (f.e * az.cos() + f.n * az.sin()) * elev.cos();
    let pos = f.anchor.origin + dir * dist;
    let rel = dir * dist;
    let height = (2.0 * R * rel.dot(f.u) + rel.length_squared()) / (pos.length() + R);
    let cam = CameraState::look_to(
        pos,
        -dir,
        f.u,
        60f64.to_radians(),
        UVec2::new(W, H),
        near_plane(height),
    );
    (cam, dist)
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
    let frames: usize = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(if quick { 25 } else { 241 });
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/coords-decades");
    std::fs::create_dir_all(&out).expect("create out dir");

    let probe = GpuClipProbe::new().expect("GPU required for coords-decades");
    eprintln!("adapter: {} (driver {})", probe.adapter, probe.driver);
    let frame = Frame::at(TARGET_LAT, TARGET_LON);
    let verts = ring_vertices();

    let mut jsonl = std::fs::File::create(out.join("frames.jsonl")).expect("frames.jsonl");
    let (mut all_gpu, mut all_emu, mut gpu_emu_diff) = (Vec::new(), Vec::new(), 0.0f64);
    let mut worst_gpu = 0.0f64;
    let mut worst_frame = serde_json::Value::Null;
    for fi in 0..frames {
        let t = fi as f64 / (frames - 1) as f64;
        let (cam, dist) = camera(&frame, t);
        let sel: Vec<DVec3> = verts
            .iter()
            .filter(|(k, _)| {
                let s = 10f64.powi(*k);
                s >= dist * 1e-4 && s <= dist * 10.0
            })
            .map(|(_, l)| *l)
            .collect();
        let truth: Vec<DVec3> = sel
            .iter()
            .map(|l| truth_rel(&frame.anchor, *l, &cam))
            .collect();
        let cg = CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, fi as u32);
        let ar = AnchorRte::new(&frame.anchor, &cam);
        let samples: Vec<ProbeSample> = sel
            .iter()
            .map(|l| ProbeSample::new(l.as_vec3(), 0))
            .collect();
        let gpu = probe.run(&cg, &[ar], &samples);
        let emu: Vec<Vec4> = sel
            .iter()
            .map(|l| emulate_clip(&cg, &ar, l.as_vec3()))
            .collect();
        let vp = stw_core_coords::view_proj_rte(&cam);
        let (a32, c32) = (frame.anchor.origin.as_vec3(), cam.pos.as_vec3());
        let naive: Vec<Vec4> = sel
            .iter()
            .map(|l| {
                let world_local: Vec3 = (frame.anchor.basis * *l).as_vec3();
                vp * ((a32 + world_local) - c32).extend(1.0)
            })
            .collect();
        let g = check("gpu_readback", &truth, &gpu, &cam);
        let e = check("cpu_f32_emulation", &truth, &emu, &cam);
        let nv = check("naive_absolute_f32", &truth, &naive, &cam);
        // Largest per-sample screen distance between GPU and emulation (FMA effect).
        let diff = max_px_between(&truth, &gpu, &emu, &cam);
        gpu_emu_diff = gpu_emu_diff.max(diff);
        let line = serde_json::json!({
            "frame": fi, "dist_m": dist, "near_m": cam.near, "samples": sel.len(),
            "gpu": g.to_json(), "emu": e.to_json(), "naive": nv.to_json(), "gpu_vs_emu_max_px": diff,
        });
        writeln!(jsonl, "{line}").expect("write frames.jsonl");
        if g.max_px > worst_gpu {
            worst_gpu = g.max_px;
            worst_frame = line.clone();
        }
        all_gpu.push(g);
        all_emu.push(e);
        if fi % (frames / 12).max(1) == 0 {
            eprintln!(
                "dist {dist:9.2e} m: gpu max {:.2e} px, emu max {:.2e} px, naive max {:.2e} px ({} samples)",
                all_gpu.last().unwrap().max_px,
                all_emu.last().unwrap().max_px,
                nv.max_px,
                sel.len()
            );
        }
    }
    let p99_of = |v: &[PxError]| {
        let mut x: Vec<f64> = v.iter().map(|e| e.p99_px).collect();
        x.sort_by(f64::total_cmp);
        x[((x.len() - 1) as f64 * 0.99).round() as usize]
    };
    let max_of = |v: &[PxError]| v.iter().map(|e| e.max_px).fold(0.0f64, f64::max);
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "coords-decades",
        "layer": "core-coords",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "frames": frames,
        "adapter": probe.adapter, "driver": probe.driver,
        "resolution": [W, H], "fov_y_deg": 60,
        "metrics": {
            "core-coords/precision_px_max": max_of(&all_gpu),
            "core-coords/precision_px_p99_frame_p99": p99_of(&all_gpu),
            "core-coords/precision_px_max_cpu_emulation": max_of(&all_emu),
            "core-coords/gpu_vs_cpu_emulation_max_px": gpu_emu_diff,
        },
        "target": {"core-coords/precision_px_max": 0.01},
        "pass": max_of(&all_gpu) <= 0.01,
        "worst_frame": worst_frame,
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
    let mut line = summary.clone();
    line.as_object_mut().unwrap().remove("worst_frame");
    writeln!(sc, "{line}").expect("append scorecard");
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&summary["metrics"]).unwrap()
    );
    eprintln!("pass: {}", summary["pass"]);
}
