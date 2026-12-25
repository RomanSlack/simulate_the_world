//! flight-camera-0002: stw.path/1 playback, determinism, join rules.

use std::process::Command;
use std::sync::Arc;
use stw_flight_camera::path::evaluate_all;
use stw_flight_camera::surface::{FlatTerrain, PlanetHeight};
use stw_flight_camera::{
    PathFile, PlanetShape, Sphere, evaluate_path, evaluate_path_with, pose_hash,
};

const DIVE: &str = include_str!("../testdata/dive-orbit-to-valley.path.toml");
const STRESS: &str = include_str!("../testdata/stress-1000mph-100m-standin.path.toml");
const TWELVE: &str = include_str!("../testdata/twelve-decades.path.toml");

/// Golden pose hashes (all frames, planet-height surface). These pin the
/// evaluator's exact f64 output: a change here means every recorded bench run
/// of these paths changes, so bump the path version and say why.
const GOLDEN: [(&str, &str, u64); 3] = [
    ("dive-orbit-to-valley", DIVE, 0x3ec2_406d_1def_d301),
    ("stress-1000mph-100m-standin", STRESS, 0xc6ba_e2a1_4e13_8029),
    ("twelve-decades", TWELVE, 0x5d8f_dfde_6884_8b19),
];

fn planet() -> Arc<dyn PlanetShape> {
    Arc::new(Sphere::EARTH)
}

fn all_frames(text: &str) -> Vec<stw_flight_camera::CameraState> {
    let p = PathFile::parse(text).unwrap();
    evaluate_all(&p, &PlanetHeight(planet()))
}

#[test]
fn golden_pose_hashes() {
    for (name, text, want) in GOLDEN {
        let got = pose_hash(&all_frames(text));
        assert_eq!(got, want, "{name}: pose hash {got:#018x}");
    }
}

#[test]
fn same_hash_in_separate_processes() {
    let bin = env!("CARGO_BIN_EXE_stw-flight-path");
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/dive-orbit-to-valley.path.toml"
    );
    let run = || {
        let out = Command::new(bin).args(["digest", file]).output().unwrap();
        assert!(out.status.success());
        let s = String::from_utf8(out.stdout).unwrap();
        s.split_whitespace()
            .find(|w| w.starts_with("pose_hash="))
            .unwrap()
            .to_string()
    };
    let (a, b) = (run(), run());
    assert_eq!(a, b);
    assert_eq!(
        a,
        format!("pose_hash={:016x}", pose_hash(&all_frames(DIVE)))
    );
}

#[test]
fn evaluation_is_order_independent() {
    // Frame N is a pure function of (file, N): random access matches a sweep.
    let p = PathFile::parse(DIVE).unwrap();
    let sweep = evaluate_all(&p, &PlanetHeight(planet()));
    for n in [3000u64, 17, 0, 3903, 1234, 299, 300, 301] {
        assert_eq!(evaluate_path(&p, n), sweep[n as usize]);
    }
}

#[test]
fn twelve_decades_never_overshoot() {
    // Distance to the target: from the camera's position, |target - camera|.
    // Sample every frame plus 10 sub-steps (the curve between frames too).
    let p = PathFile::parse(TWELVE).unwrap();
    let target = planet().geodetic_to_ecef(
        40.5958_f64.to_radians(),
        (-111.7311_f64).to_radians(),
        3453.0,
    );
    let mut prev = f64::INFINITY;
    let n = p.frame_count() * 10;
    for i in 0..n {
        let (_, pose) = p.pose_at(i as f64 / 1000.0);
        let r = (pose.position - target).length();
        assert!(
            r <= prev * (1.0 + 1e-9),
            "range rose at t = {} s: {r} > {prev}",
            i as f64 / 1000.0
        );
        assert!(
            (0.99e-5..=1.01e7).contains(&r),
            "range {r} out of key bounds"
        );
        prev = r;
    }
    assert!(prev < 1.01e-5, "ends at {prev}");
}

#[test]
fn analytic_velocity_matches_positions() {
    // Velocity is analytic; check it against central differences of the
    // positions (0.1 ms apart) along the Dive and the stress stand-in.
    for text in [DIVE, STRESS] {
        let p = PathFile::parse(text).unwrap();
        let mut t = 0.05;
        while t < p.duration() - 0.05 {
            let (sa, a) = p.pose_at(t - 1e-4);
            let (sb, b) = p.pose_at(t + 1e-4);
            let (sm, m) = p.pose_at(t);
            if sa == sm && sb == sm {
                let fd = (b.position - a.position) / 2e-4;
                let err = (fd - m.velocity).length();
                assert!(
                    err <= 1e-5 * m.velocity.length() + 1e-6,
                    "{}: t = {t}: analytic {} vs fd {} m/s",
                    p.name,
                    m.velocity.length(),
                    fd.length()
                );
            }
            t += 0.37;
        }
    }
}

#[test]
fn stress_standin_is_at_the_cap() {
    // Stress segment (frames 1300..2299) over the flat 1,300 m stand-in:
    // AGL 100 +/- 10 m and v/d 4.47 /s +/- 2% (flight.stress_v_over_d_err).
    let p = PathFile::parse(STRESS).unwrap();
    let ground = FlatTerrain {
        planet: planet(),
        elevation_m: 1300.0,
    };
    let (mut worst_agl, mut worst_vd) = (0.0f64, 0.0f64);
    for n in 1300..2300 {
        let s = evaluate_path_with(&p, n, &ground);
        worst_agl = worst_agl.max((s.d_raw_m - 100.0).abs());
        worst_vd = worst_vd.max((s.v_over_d / 4.4704 - 1.0).abs());
    }
    assert!(worst_agl < 10.0, "AGL off by {worst_agl} m");
    assert!(worst_vd < 0.02, "v/d off by {worst_vd}");
}

fn with_line_replaced(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "fixture lacks {from:?}");
    text.replacen(from, to, 1)
}

/// The end pose is a frame whatever the duration: 0.29 s x 100 is 28.999999999999996 in f64,
/// which used to cut the last pose off a recorded path of 30 poses.
#[test]
fn the_last_key_is_the_last_frame() {
    for n in 1..2000u64 {
        let key = |t: String, lat: f64| {
            format!(
                "[[segment.key]]\nt = {t}\nposition = [{lat}, 0.0, 10.0]\nheading_deg = 0.0\n\
                 pitch_deg = 0.0\nroll_deg = 0.0\nfov_y_deg = 60.0\n"
            )
        };
        let text = format!(
            "format = \"stw.path/1\"\nname = \"n\"\n[[segment]]\nkind = \"fly\"\n{}{}",
            key("0.0".into(), 0.0),
            key(format!("{:.2}", n as f64 * 0.01), 0.001)
        );
        let p = PathFile::parse(&text).unwrap();
        assert_eq!(p.frame_count(), n + 1, "duration {}", p.duration());
    }
}

#[test]
fn rejects_position_gap() {
    // Move the warm segment's last target 1.1 km (tolerance at 10^7 m is 10 m).
    let bad = with_line_replaced(
        DIVE,
        "t = 3.0\ntarget = [40.5958,",
        "t = 3.0\ntarget = [40.6058,",
    );
    let e = PathFile::parse(&bad).err().expect("must reject");
    assert!(e.0.contains("do not join in position"), "{e}");
}

#[test]
fn rejects_velocity_gap_unless_declared() {
    // Remove velocity_break from the stress segment: hover-to-dive and
    // dive-to-level both jump in velocity.
    let bad = STRESS.replace("velocity_break = true\n", "");
    let e = PathFile::parse(&bad).err().expect("must reject");
    assert!(e.0.contains("do not join in velocity"), "{e}");
    assert!(PathFile::parse(STRESS).is_ok());
}

#[test]
fn rejects_malformed() {
    let cases = [
        (DIVE.replace("stw.path/1", "stw.path/2"), "format"),
        (
            DIVE.replace(
                "kind = \"orbit\"\nname = \"warm\"",
                "kind = \"zoom\"\nname = \"warm\"",
            ),
            "unknown kind",
        ),
        (
            with_line_replaced(DIVE, "t = 3.0\n", "t = 0.0\n"),
            "strictly increase",
        ),
        (
            DIVE.replacen("fov_y_deg = 60.0", "fov_y_deg = 180.0", 1),
            "fov_y_deg",
        ),
        (
            DIVE.replacen("range_m = 10000000.0", "range_m = -1.0", 1),
            "range_m",
        ),
    ];
    for (text, want) in cases {
        let e = PathFile::parse(&text)
            .err()
            .unwrap_or_else(|| panic!("accepted bad file ({want})"));
        assert!(e.0.contains(want), "expected {want:?}, got {e}");
    }
}

#[test]
fn dive_reaches_the_summit_at_the_dive_rate() {
    let p = PathFile::parse(DIVE).unwrap();
    let ground = FlatTerrain {
        planet: planet(),
        elevation_m: 3453.0,
    };
    let states = evaluate_all(&p, &ground);
    let last = states.last().unwrap();
    assert!(
        last.d_raw_m > 0.0 && last.d_raw_m < 2.0,
        "ends {} m above the summit",
        last.d_raw_m
    );
    // B0 to B4 crossed; v/d stays far below the cap the whole way.
    let vd_max = states.iter().map(|s| s.v_over_d).fold(0.0, f64::max);
    assert!(vd_max < 1.0, "v/d peaked at {vd_max}");
}
