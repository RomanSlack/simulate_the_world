//! Engine-side check of the baked stress path (`flight-camera-0004`,
//! metric `flight.stress_v_over_d_err`).
//!
//! Plays `stress-1000mph-100m` with the flight-camera evaluator (WGS84, as the
//! file declares) and measures, every frame, the camera's height above an
//! engine-equivalent terrain query built independently of the Python baker:
//! - geodetic position from `stw-planet-shape` (not pyproj),
//! - GLO-30 posts from the corridor the baker exported (raw, unmodified),
//!   bicubic Catmull-Rom between posts (the C1 interpolant `terrain` names),
//! - EGM2008 undulation from `stw-planet-shape` (GeographicLib's 2.5' grid,
//!   bicubic; the baker used PROJ's grid, bilinear).
//!
//! `terrain` itself does not exist yet: when it lands, rerun this against its
//! `height_at` (the bench also logs AGL at runtime).
//!
//! Reports AGL (vertical, along the ellipsoid normal) and v/d on the stress
//! segment, the true nearest distance to the terrain surface (minimum over a
//! 300 m x 300 m patch sampled every 5 m; the flight-camera query contract asks
//! for a true distance), and a bilinear-interpolant variant (sensitivity).
//!
//! Usage: cargo run --release -p stw-flight-camera --example stress-agl [-- PATH_FILE]
//! Output: out/flight-camera/stress-agl.csv and stress-agl.json, one scorecard
//! line appended to out/scorecards.jsonl (repo root).

use glam::DVec3;
use std::io::Write;
use std::path::PathBuf;
use stw_flight_camera::path::evaluate_path_with;
use stw_flight_camera::surface::SurfaceQuery;
use stw_flight_camera::{CameraMode, DistanceSource, Ecef, PathFile};
use stw_planet_shape::{ecef_to_geodetic, enu_basis, geodetic_to_ecef, geoid_n, normal_from_geodetic};

const R_TARGET: f64 = 4.47;

struct Corridor {
    rows: usize,
    cols: usize,
    lat0: f64,
    lon0: f64,
    step: f64,
    h: Vec<f32>,
}

impl Corridor {
    fn load(dir: &std::path::Path) -> Corridor {
        let meta: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("glo30_corridor.json"))
                .expect("corridor json: run bench/tools/bake_stress_path.py"),
        )
        .expect("json");
        let bytes = std::fs::read(dir.join("glo30_corridor.f32")).expect("corridor f32");
        let h: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let rows = meta["rows"].as_u64().unwrap() as usize;
        let cols = meta["cols"].as_u64().unwrap() as usize;
        assert_eq!(h.len(), rows * cols);
        Corridor {
            rows,
            cols,
            lat0: meta["lat_first_row_deg"].as_f64().unwrap(),
            lon0: meta["lon_first_col_deg"].as_f64().unwrap(),
            step: meta["step_deg"].as_f64().unwrap(),
            h,
        }
    }

    fn post(&self, r: isize, c: isize) -> f64 {
        self.h[r as usize * self.cols + c as usize] as f64
    }

    /// Whether the bicubic stencil at geodetic degrees lies inside the window.
    fn covers(&self, lat: f64, lon: f64) -> bool {
        let fr = (self.lat0 - lat) / self.step;
        let fc = (lon - self.lon0) / self.step;
        fr >= 1.0 && fc >= 1.0 && fr < (self.rows - 3) as f64 && fc < (self.cols - 3) as f64
    }

    /// Orthometric height (m) at geodetic degrees.
    fn height(&self, lat: f64, lon: f64, bicubic: bool) -> f64 {
        let fr = (self.lat0 - lat) / self.step;
        let fc = (lon - self.lon0) / self.step;
        let (r0, c0) = (fr.floor(), fc.floor());
        let (tr, tc) = (fr - r0, fc - c0);
        let (r0, c0) = (r0 as isize, c0 as isize);
        if !bicubic {
            let a = self.post(r0, c0) * (1.0 - tc) + self.post(r0, c0 + 1) * tc;
            let b = self.post(r0 + 1, c0) * (1.0 - tc) + self.post(r0 + 1, c0 + 1) * tc;
            return a * (1.0 - tr) + b * tr;
        }
        let w = |t: f64| {
            let (t2, t3) = (t * t, t * t * t);
            [
                0.5 * (-t3 + 2.0 * t2 - t),
                0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
                0.5 * (-3.0 * t3 + 4.0 * t2 + t),
                0.5 * (t3 - t2),
            ]
        };
        let (wr, wc) = (w(tr), w(tc));
        let mut acc = 0.0;
        for (a, wa) in wr.iter().enumerate() {
            let mut row = 0.0;
            for (b, wb) in wc.iter().enumerate() {
                row += wb * self.post(r0 - 1 + a as isize, c0 - 1 + b as isize);
            }
            acc += wa * row;
        }
        acc
    }

    /// Ellipsoidal terrain height (m) at geodetic radians.
    fn ellipsoidal(&self, lat: f64, lon: f64, bicubic: bool) -> f64 {
        self.height(lat.to_degrees(), lon.to_degrees(), bicubic) + geoid_n(lat, lon)
    }
}

/// Vertical height above the terrain along the ellipsoid normal.
struct Agl<'a>(&'a Corridor, bool);

impl SurfaceQuery for Agl<'_> {
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = ecef_to_geodetic(p);
        self.0.covers(lat.to_degrees(), lon.to_degrees()).then(|| {
            (
                h - self.0.ellipsoidal(lat, lon, self.1),
                DistanceSource::Terrain,
            )
        })
    }
}

/// True distance from `p` to the terrain surface, minimum over a 300 m patch
/// sampled every 5 m around the nadir.
fn nearest_distance(c: &Corridor, p: Ecef) -> f64 {
    let (lat, lon, _) = ecef_to_geodetic(p);
    let b = enu_basis(normal_from_geodetic(lat, lon));
    let base = geodetic_to_ecef(lat, lon, 0.0);
    let mut best = f64::INFINITY;
    for iy in -30..=30 {
        for ix in -30..=30 {
            let q = base + b.x_axis * (ix as f64 * 5.0) + b.y_axis * (iy as f64 * 5.0);
            let (la, lo, _) = ecef_to_geodetic(q);
            let s = geodetic_to_ecef(la, lo, c.ellipsoidal(la, lo, true));
            best = best.min((s - p).length());
        }
    }
    best
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("bench/paths/stress-1000mph-100m-glo30.path.toml"));
    let text = std::fs::read_to_string(&file).expect("path file");
    let path = PathFile::parse(&text).expect("parse");
    let stw = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    let corr = Corridor::load(&PathBuf::from(stw).join("derived/flight-camera/stress-1000mph-100m"));
    let out = root.join("out/flight-camera");
    std::fs::create_dir_all(&out).expect("out dir");
    let mut csv = std::fs::File::create(out.join("stress-agl.csv")).expect("csv");
    writeln!(csv, "frame,t_s,segment,lat_deg,lon_deg,h_m,terrain_h_m,agl_m,speed_m_s,v_over_d,nearest_m,v_over_nearest,agl_bilinear_m").unwrap();
    let names: Vec<String> = path.segments.iter().map(|s| s.name.clone()).collect();
    let stress = names.iter().position(|n| n == "stress").expect("stress segment") as u32;
    let (mut agl_min, mut agl_max, mut vod_err, mut near_min) =
        (f64::INFINITY, f64::NEG_INFINITY, 0.0f64, f64::INFINITY);
    let (mut vod_err_near, mut vod_err_bilin, mut speed_min, mut speed_max) =
        (0.0f64, 0.0f64, f64::INFINITY, 0.0f64);
    let (mut exit_agl_min, mut n_stress, mut track_start, mut track_end) =
        (f64::INFINITY, 0, DVec3::ZERO, DVec3::ZERO);
    for n in 0..path.frame_count() {
        let s = evaluate_path_with(&path, n, &Agl(&corr, true));
        let seg = match &s.mode {
            CameraMode::Playback { segment, .. } => *segment,
            CameraMode::Interactive => unreachable!(),
        };
        let (lat, lon, h) = ecef_to_geodetic(s.position);
        let speed = s.speed();
        let in_stress = seg == stress;
        let (near, agl_b) = if in_stress {
            let b = Agl(&corr, false).distance(s.position).unwrap().0;
            (nearest_distance(&corr, s.position), b)
        } else {
            (f64::NAN, f64::NAN)
        };
        writeln!(
            csv,
            "{n},{},{},{:.9},{:.9},{:.4},{:.4},{:.4},{:.4},{:.6},{:.4},{:.6},{:.4}",
            n as f64 / 100.0,
            names[seg as usize],
            lat.to_degrees(),
            lon.to_degrees(),
            h,
            h - s.d_raw_m,
            s.d_raw_m,
            speed,
            s.v_over_d,
            near,
            speed / near,
            agl_b
        )
        .unwrap();
        if in_stress {
            if n_stress == 0 {
                track_start = s.position;
            }
            track_end = s.position;
            n_stress += 1;
            agl_min = agl_min.min(s.d_raw_m);
            agl_max = agl_max.max(s.d_raw_m);
            vod_err = vod_err.max((s.v_over_d / R_TARGET - 1.0).abs());
            near_min = near_min.min(near);
            vod_err_near = vod_err_near.max((speed / near / R_TARGET - 1.0).abs());
            vod_err_bilin = vod_err_bilin.max((speed / agl_b / R_TARGET - 1.0).abs());
            speed_min = speed_min.min(speed);
            speed_max = speed_max.max(speed);
        } else if names[seg as usize] == "exit" {
            exit_agl_min = exit_agl_min.min(s.d_raw_m);
        }
    }
    let pass = (agl_min - 100.0).abs() <= 10.0 && (agl_max - 100.0).abs() <= 10.0 && vod_err <= 0.02;
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "stress-1000mph-100m",
        "layer": "flight-camera",
        "path_file": file.file_name().unwrap().to_string_lossy(),
        "path_content_hash": format!("{:016x}", path.content_hash),
        "terrain_source": "GLO-30 corridor, bicubic Catmull-Rom, planet-shape EGM2008 (engine-equivalent; terrain layer not built yet)",
        "stress_frames": n_stress,
        "track_m": (track_end - track_start).length(),
        "metrics": {
            "flight.stress_v_over_d_err": vod_err,
            "agl_min_m": agl_min, "agl_max_m": agl_max,
            "speed_min_m_s": speed_min, "speed_max_m_s": speed_max,
            "nearest_distance_min_m": near_min,
            "v_over_nearest_err": vod_err_near,
            "v_over_d_err_bilinear_terrain": vod_err_bilin,
            "exit_agl_min_m": exit_agl_min,
        },
        "target": {"flight.stress_v_over_d_err": 0.02, "agl_m": [90.0, 110.0]},
        "pass": pass,
    });
    std::fs::write(
        out.join("stress-agl.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards");
    writeln!(sc, "{summary}").unwrap();
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
