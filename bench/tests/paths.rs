//! bench-0003: golden paths load, have the specified segments, play above the stand-in
//! terrain, and hash to the poses recorded in `bench/paths/paths.toml` (any process,
//! any machine: the evaluator is pure f64 with no platform libm).

use stw_bench::manifest::{self, hash_hex, played_frames, pose_hash_of, segment_frames};
use stw_flight_camera::speed::R_MAX;
use stw_flight_camera::{Band, evaluate_path_with};

fn entry(name: &str) -> manifest::PathEntry {
    manifest::load().path.into_iter().find(|e| e.name == name).expect(name)
}

#[test]
fn pose_hashes_match_manifest() {
    for e in manifest::load().path {
        let p = e.load_path();
        let all: Vec<u64> = (0..played_frames(&p)).collect();
        assert_eq!(hash_hex(pose_hash_of(&p, &all)), e.pose_hash_all, "{}", e.name);
        assert_eq!(hash_hex(pose_hash_of(&p, &e.determinism_frames)), e.pose_hash_det, "{}", e.name);
    }
}

#[test]
fn stress_segments_match_spec_table() {
    let p = entry("stress-1000mph-100m").load_path();
    assert_eq!(played_frames(&p), 2600);
    for (name, first, last) in [("warm", 0, 299), ("approach", 300, 1299), ("stress", 1300, 2299), ("exit", 2300, 2599)] {
        let f = segment_frames(&p, name);
        assert_eq!((f[0], *f.last().unwrap(), f.len() as u64), (first, last, last - first + 1), "{name}");
    }
}

#[test]
fn stress_segment_is_1000mph_at_100m_over_the_standin() {
    let e = entry("stress-1000mph-100m");
    let p = e.load_path();
    let t = e.terrain(&p);
    for n in segment_frames(&p, "stress") {
        let s = evaluate_path_with(&p, n, &t);
        assert!((s.speed() - 447.04).abs() < 0.01 * 447.04, "frame {n}: speed {}", s.speed());
        assert!((s.d_raw_m - 100.0).abs() <= 1.0, "frame {n}: AGL {}", s.d_raw_m);
        assert!((s.v_over_d / R_MAX - 1.0).abs() <= 0.02, "frame {n}: v/d {}", s.v_over_d);
    }
    let last = evaluate_path_with(&p, 2599, &t);
    assert!((last.d_raw_m - 2.0).abs() < 0.2, "exit ends at {} m AGL", last.d_raw_m);
}

#[test]
fn every_frame_is_above_the_standin_terrain() {
    for e in manifest::load().path {
        let p = e.load_path();
        let t = e.terrain(&p);
        for n in 0..played_frames(&p) {
            let s = evaluate_path_with(&p, n, &t);
            assert!(s.d_raw_m > 0.1, "{} frame {n}: {} m above ground", e.name, s.d_raw_m);
        }
    }
}

#[test]
fn dive_crosses_bands_b0_to_b5() {
    let e = entry("dive-orbit-to-valley");
    let p = e.load_path();
    let t = e.terrain(&p);
    let mut seen = Vec::new();
    for n in segment_frames(&p, "dive") {
        let b = evaluate_path_with(&p, n, &t).band;
        if !seen.contains(&b) {
            seen.push(b);
        }
    }
    assert_eq!(seen, vec![Band::B0, Band::B1, Band::B2, Band::B3, Band::B4, Band::B5]);
}
