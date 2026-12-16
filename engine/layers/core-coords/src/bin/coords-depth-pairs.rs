//! Bench scene `coords-depth-pairs` (`core-coords-0005`): two parallel
//! surfaces at relative separations r of the camera distance D, at every
//! decade of D from 10^7 m to 10^-5 m, rendered with the engine's depth state
//! (reversed-Z, Depth32Float, Greater, infinite far, near = near_plane(D)).
//!
//! The camera looks straight down at a screen-filling square at local height
//! 0 (id 1) above a second square at -r D (id 2), both anchored at Twin Peaks
//! in an ENU basis. Each pair is drawn in both orders; it is resolved when no
//! pixel of the farther surface wins in either order and every pixel is
//! covered. Separations below 1e-6 are included to find the actual floor.
//!
//! Usage: coords-depth-pairs [--quick]   (quick: 480x270 instead of 1920x1080)
//! Output: out/coords-depth-pairs/{pairs.jsonl,summary.json}, one scorecard
//! line appended to out/scorecards.jsonl.

use glam::{DMat3, DVec3, UVec2};
use std::io::Write;
use std::path::PathBuf;
use stw_core_coords::depth::{DepthPairProbe, SurfaceVertex, square};
use stw_core_coords::{Anchor, AnchorOwner, AnchorRte, CameraGpu, CameraState, near_plane};

const SEPARATIONS: [f64; 8] = [1e-3, 1e-4, 1e-5, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8];
const TARGET_SEP: f64 = 1e-5;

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
    let res = if quick {
        (480u32, 270u32)
    } else {
        (1920, 1080)
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/coords-depth-pairs");
    std::fs::create_dir_all(&out).expect("out dir");
    let probe = DepthPairProbe::new().expect("GPU required for coords-depth-pairs");
    eprintln!("adapter: {} (driver {})", probe.adapter, probe.driver);

    // Twin Peaks on a 6,371 km sphere (as in coords-decades); the planet
    // itself is not drawn.
    let (lat, lon) = (40.5958f64.to_radians(), (-111.7311f64).to_radians());
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = up.cross(east);
    let anchor = Anchor {
        origin: up * 6_371_000.0,
        basis: DMat3::from_cols(east, north, up),
        owner: AnchorOwner::Free,
    };

    let mut jsonl = std::fs::File::create(out.join("pairs.jsonl")).expect("pairs.jsonl");
    let mut per_decade = Vec::new();
    let mut worst_floor = 0.0f64;
    let mut failing = Vec::new();
    for e in (-5..=7).rev() {
        let d = 10f64.powi(e);
        let near = near_plane(d);
        let cam = CameraState::look_to(
            anchor.origin + up * d,
            -up,
            north,
            60f64.to_radians(),
            UVec2::new(res.0, res.1),
            near,
        );
        let cg = CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, 0);
        let ar = AnchorRte::new(&anchor, &cam);
        let half = (1.5 * d) as f32;
        let mut floor = f64::INFINITY;
        let mut still_resolved = true;
        let mut rows = Vec::new();
        for &r in &SEPARATIONS {
            let verts: Vec<SurfaceVertex> = square(half, 0.0, 1)
                .iter()
                .chain(square(half, (-r * d) as f32, 2).iter())
                .copied()
                .collect();
            let a = probe.render_counts(&cg, &ar, &verts, &[0..6, 6..12], res, 2);
            let b = probe.render_counts(&cg, &ar, &verts, &[6..12, 0..6], res, 2);
            let px = (res.0 * res.1) as f64;
            let far_frac = (a[2].max(b[2])) as f64 / px;
            let uncovered = a[0].max(b[0]);
            let ok = far_frac == 0.0 && uncovered == 0;
            if ok && still_resolved {
                floor = r;
            } else {
                still_resolved = false;
            }
            let line = serde_json::json!({
                "dist_m": d, "near_m": near, "depth_near_surface": near / d, "rel_sep": r,
                "far_wins_frac_near_first": a[2] as f64 / px, "far_wins_frac_far_first": b[2] as f64 / px,
                "uncovered_px": uncovered, "resolved": ok,
            });
            writeln!(jsonl, "{line}").expect("write pairs.jsonl");
            rows.push(line);
        }
        eprintln!("D = 1e{e:+} m, near {near:.1e} m: smallest resolved separation {floor:.0e} x D");
        if floor > TARGET_SEP {
            failing.push(d);
        }
        worst_floor = worst_floor.max(floor);
        per_decade.push(
            serde_json::json!({"dist_m": d, "near_m": near, "smallest_resolved_rel_sep": floor}),
        );
    }
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "coords-depth-pairs",
        "layer": "core-coords",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "adapter": probe.adapter, "driver": probe.driver,
        "resolution": [res.0, res.1], "fov_y_deg": 60,
        "depth": {"format": "Depth32Float", "compare": "Greater", "far": "infinite", "near": "clamp(0.05 d_nearest, 1e-7 m, 50 m)"},
        "metrics": {"core-coords/zfight_rel_sep": worst_floor},
        "target": {"core-coords/zfight_rel_sep": TARGET_SEP},
        "pass": failing.is_empty(),
        "failing_decades_m": failing,
        "per_decade": per_decade,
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
    eprintln!(
        "core-coords/zfight_rel_sep (worst decade): {worst_floor:.0e}; pass: {}",
        summary["pass"]
    );
}
