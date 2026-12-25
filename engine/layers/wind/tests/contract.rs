//! The promises of the shared wind (README, ADR 0100), checked on the shader itself:
//! `shader/probe.slang` is compiled to C++ by the pinned slangc and run on the CPU.

use glam::{DVec3, Mat4, Vec3};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic};
use stw_wind::{Exposure, FieldRows, Instant, LEVEL_GROUND, ROWS, Ridges, exposure_at, field_rows};

const VELOCITY: u32 = 0;
const PAIR: u32 = 1;
const SWAY: u32 = 2;
const DRAWN_SWAY: u32 = 3;
const BEAT: u32 = 4;
const OBJECT_MOTION: u32 = 5;
const HONAMI: u32 = 6;
const EDDY: u32 = 7;
const EXPOSURE: u32 = 8;

const LAT: f64 = 40.7;
const LON: f64 = -111.86;
/// 2012-06-25 18:30 UTC on the world clock.
const T0: f64 = 1.340_649e9;
const BREEZE: [f32; 2] = [3.2, -2.6];

fn host() -> &'static PathBuf {
    static HOST: OnceLock<PathBuf> = OnceLock::new();
    HOST.get_or_init(|| {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/shader");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
            data.join("tools/slang/2026.23.1/bin/slangc")
        });
        let run = |c: &mut Command| {
            let r = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
            assert!(r.status.success(), "{c:?}\n{}", String::from_utf8_lossy(&r.stderr));
        };
        let (cpp, exe) = (out.join("wind_probe.cpp"), out.join("wind_probe"));
        run(Command::new(slangc).arg(src.join("probe.slang")).args(["-target", "cpp", "-entry", "probe", "-stage", "compute", "-o"]).arg(&cpp));
        run(Command::new("c++").args(["-O2", "-w"]).arg(format!("-DPROBE=\"{}\"", cpp.display())).arg(src.join("host.cpp")).arg("-o").arg(&exe));
        exe
    })
}

/// Frames and queries of one call of the shader.
#[derive(Default)]
struct Batch {
    rows: Vec<[f32; 4]>,
    queries: Vec<u8>,
    n: usize,
}

impl Batch {
    fn frame(&mut self, r: FieldRows) -> u32 {
        self.rows.extend(r);
        (self.rows.len() / ROWS - 1) as u32
    }
    fn ask(&mut self, op: u32, frame: u32, prev: u32, conifer: bool, abc: [[f32; 4]; 3]) {
        for v in [op, frame, prev, u32::from(conifer)] {
            self.queries.extend(v.to_le_bytes());
        }
        for v in abc.as_flattened() {
            self.queries.extend(v.to_le_bytes());
        }
        self.n += 1;
    }
    /// `wind_velocity` at `p` (camera-relative, m).
    fn wind(&mut self, frame: u32, p: DVec3, lag: f32) {
        self.ask(VELOCITY, frame, 0, false, [p.as_vec3().extend(lag).to_array(), [0.; 4], [0.; 4]]);
    }
    fn run(self) -> Vec<[f32; 4]> {
        let mut child = Command::new(host()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        for n in [self.rows.len(), self.n] {
            input.write_all(&(n as u32).to_le_bytes()).unwrap();
        }
        let rows: Vec<u8> = self.rows.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect();
        input.write_all(&rows).unwrap();
        input.write_all(&self.queries).unwrap();
        drop(input);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let f: Vec<f32> = out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        assert_eq!(f.len(), 4 * self.n);
        assert!(f.iter().all(|v| v.is_finite()), "NaN or infinity");
        f.chunks_exact(4).map(|v| v.try_into().unwrap()).collect()
    }
}

/// A place: ECEF position and its axes east, north, up.
#[derive(Clone, Copy)]
struct Place {
    pos: DVec3,
    east: DVec3,
    north: DVec3,
    up: DVec3,
}

fn place(lat: f64, lon: f64, h: f64) -> Place {
    let (a, b) = (lat.to_radians(), lon.to_radians());
    let up = normal_from_geodetic(a, b);
    let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
    Place { pos: geodetic_to_ecef(a, b, h), east, north: up.cross(east), up }
}

/// `e`, `n` metres away on the ellipsoid.
fn near(lat: f64, lon: f64, e: f64, n: f64) -> Place {
    place(lat + n / 111_050., lon + e / (111_320. * lat.to_radians().cos()), 1400.)
}

/// The app's `Instant` in a steady wind.
fn steady(wind: [f32; 2], time_s: f64) -> Instant {
    Instant { time_s, travel_m: wind.map(|v| f64::from(v) * time_s) }
}

fn rows(cam: Place, wind: [f32; 2], exposure: &Exposure, now: f64, before: f64) -> FieldRows {
    field_rows(cam.pos, cam.up, wind, exposure, steady(wind, now), steady(wind, before))
}

/// Repeatable scatter in 0..1 (R2 sequence).
fn scatter(i: usize) -> [f64; 2] {
    [0.754_877_666_246_693, 0.569_840_290_998_053].map(|a| (0.5 + a * (i + 1) as f64).fract())
}

fn distance(a: [f32; 4], b: [f32; 4]) -> f32 {
    (Vec3::from_slice(&a) - Vec3::from_slice(&b)).length()
}

fn largest(v: impl IntoIterator<Item = f32>) -> f32 {
    v.into_iter().fold(0., f32::max)
}

/// Rolling ground, 40 m over 900 m.
fn hills(lat: f64, lon: f64) -> f64 {
    1400. + 40. * (lat * 111_050. / 143.).sin() * (lon * 84_400. / 143.).cos()
}

#[test]
fn same_place_and_time_same_wind_from_any_camera_at_any_frame_rate() {
    let cams = [near(LAT, LON, 0., 0.), near(LAT, LON, 130., -90.), near(LAT, LON, -60., 140.)];
    let mut b = Batch::default();
    let n = 2000;
    // Each camera has a frame rate of its own: 144, 30 and 1 frames per second.
    let frames = [1. / 144., 1. / 30., 1.];
    for (cam, dt) in cams.iter().zip(frames) {
        let exposure = Ridges::default().exposure(cam.up, hills).clone();
        let now = b.frame(rows(*cam, BREEZE, &exposure, T0, T0 - dt));
        for i in 0..n {
            let [x, y] = scatter(i);
            b.wind(now, near(LAT, LON, 80. * x, 80. * y).pos - cam.pos, 0.12);
        }
    }
    let r = b.run();
    let off = largest((n..3 * n).map(|i| distance(r[i % n], r[i])));
    println!("two cameras: {off:.4} m/s apart at most");
    assert!(off < 0.02, "{off} m/s");
}

/// Hard rule 3: the wind at a plant is a function of place and time, so one plant at one moment
/// has the same wind from cameras 0, 600 and 1,900 m away, and the same terrain exposure on CPU
/// and GPU.
#[test]
fn same_wind_from_a_camera_far_away() {
    let n = 1000;
    let cams = [near(LAT, LON, 0., 0.), near(LAT, LON, 600., 0.), near(LAT, LON, -1300., 1300.)];
    let mut b = Batch::default();
    let mut twin = Vec::new();
    for op in [VELOCITY, EXPOSURE] {
        for cam in cams {
            let mut ridges = Ridges::default();
            let exposure = ridges.exposure(cam.up, hills);
            let f = b.frame(rows(cam, BREEZE, exposure, T0, T0));
            for i in 0..n {
                let [x, y] = scatter(i);
                let p = (near(LAT, LON, 80. * x, 80. * y).pos - cam.pos).as_vec3();
                b.ask(op, f, 0, false, [p.extend(0.12).to_array(), [0.; 4], [0.; 4]]);
                twin.push(exposure_at(exposure, p));
            }
        }
    }
    let r = b.run();
    let (wind, exposure) = r.split_at(3 * n);
    let off = largest((n..3 * n).map(|i| distance(wind[i % n], wind[i])));
    let off_twin = largest(exposure.iter().zip(&twin[3 * n..]).map(|(a, b)| (a[0] - b).abs()));
    let spread = largest(twin.iter().copied()) + largest(twin.iter().map(|v| -v));
    println!("0, 600, 1900 m: {off:.4} m/s apart at most; CPU twin off by {off_twin:.5}; exposure spans {spread:.2}");
    assert!(spread > 0.1, "the test ground must shape the wind");
    assert!(off < 0.02, "{off} m/s apart");
    assert!(off_twin < 1e-3, "{off_twin}");
}

/// Where the drawn motion starts to fade (`wind_drawn`) a tree's sway is below what a pixel shows.
#[test]
fn motion_fades_only_where_it_is_below_a_pixel() {
    let pixel = 60_f32.to_radians() / 1080.;
    let cam = near(LAT, LON, 0., 0.);
    let mut b = Batch::default();
    let exposure = Ridges::default().exposure(cam.up, hills).clone();
    let f = b.frame(rows(cam, BREEZE, &exposure, T0, T0 - 0.25));
    let ranges = [225., 600., 1200., 1600., 2600.];
    let n = 1000;
    for range in ranges {
        for i in 0..n {
            let [x, y] = scatter(i);
            let a = std::f64::consts::TAU * x;
            let root = (near(LAT, LON, range * a.sin(), range * a.cos()).pos - cam.pos).as_vec3();
            let (r, top) = ([y as f32, x as f32, (3.7 * y).fract() as f32, (5.3 * x).fract() as f32], [0.5, 0.5, 25., 25.]);
            b.ask(EXPOSURE, f, 0, false, [root.extend(0.).to_array(), [0.; 4], [0.; 4]]);
            for prev in 0..2 {
                b.ask(SWAY, f, prev, true, [root.extend(0.).to_array(), top, r]);
            }
        }
    }
    let r = b.run();
    for (k, range) in ranges.iter().enumerate() {
        let part = &r[3 * n * k..3 * n * (k + 1)];
        let drawn = part.chunks_exact(3).map(|q| q[0][1]).fold(1., f32::min);
        let mut lean: Vec<f32> = part.chunks_exact(3).map(|q| distance(q[1], [0.; 4]) / (*range as f32 * pixel)).collect();
        lean.sort_by(f32::total_cmp);
        let step = largest(part.chunks_exact(3).map(|q| distance(q[1], q[2]) / (*range as f32 * pixel)));
        println!("{range} m: drawn share {drawn:.2}; 25 m tree top off its rest by {:.3} pixels (median), {:.3} (p99); moves {step:.3} in 0.25 s", lean[n / 2], lean[n * 99 / 100]);
        match *range {
            2600. => assert_eq!(largest(lean), 0.),
            1600. => assert!(drawn == 1. && lean[n * 99 / 100] < 0.6, "{drawn} {}", lean[n * 99 / 100]),
            _ => assert_eq!(drawn, 1.),
        }
    }
}

/// Fast-forward: the air moves metres per frame. The remembered wind may be this
/// frame's, never a wild one (it reached 4e9 m/s at 4 s per frame).
#[test]
fn motion_stays_bounded_in_fast_forward() {
    let cam = near(LAT, LON, 0., 0.);
    for dt in [0.25, 0.5, 0.74, 1., 4., 60.] {
        let mut b = Batch::default();
        let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, T0, T0 - dt));
        for i in 0..4000 {
            let [x, y] = scatter(i);
            let p = (near(LAT, LON, 900. * (x - 0.5), 900. * (y - 0.5)).pos - cam.pos).as_vec3().extend(0.12).to_array();
            b.ask(PAIR, f, 0, false, [p, [0.; 4], [0.; 4]]);
            b.ask(VELOCITY, f, 1, false, [p, [0.; 4], [0.; 4]]);
        }
        let r = b.run();
        let off = |q: &[[f32; 4]]| (q[0][2] - q[1][0]).hypot(q[0][3] - q[1][1]);
        let mean = r.chunks_exact(2).map(off).sum::<f32>() / 4000.;
        let worst = largest(r.chunks_exact(2).map(off));
        let step = r.chunks_exact(2).map(|q| (q[0][0] - q[1][0]).hypot(q[0][1] - q[1][1])).sum::<f32>() / 4000.;
        println!("{dt} s per frame: last wind off by {mean:.4} m/s, worst {worst:.3}; true change {step:.4}");
        assert!(worst < 20., "{dt} s: {worst} m/s");
    }
}

/// What the last frame showed is what this frame calls `before`, for a camera on the move.
#[test]
fn the_last_frame_is_remembered_as_it_was_drawn() {
    for (wind, dt) in [(BREEZE, 1. / 60.), (BREEZE, 1. / 25.), ([12., 9.], 1. / 60.)] {
        let (a, c) = (near(LAT, LON, 0., 0.), near(LAT, LON, 0.4, 0.9));
        let mut b = Batch::default();
        let last = b.frame(rows(a, wind, &LEVEL_GROUND, T0, T0 - dt));
        let now = b.frame(rows(c, wind, &LEVEL_GROUND, T0 + dt, T0));
        let n = 4000;
        for i in 0..n {
            let [x, y] = scatter(i);
            let root = near(LAT, LON, 600. * (x - 0.5), 600. * (y - 0.5)).pos;
            let tall = 2. + 28. * x as f32;
            let point = [1.5 * y as f32, -0.8, tall * 0.8, tall];
            let rnd = [x as f32, y as f32, (x * 7.).fract() as f32, (y * 7.).fract() as f32];
            for (frame, cam, prev) in [(last, a, 0), (now, c, 1), (now, c, 0)] {
                b.ask(DRAWN_SWAY, frame, prev, i % 2 == 0, [(root - cam.pos).as_vec3().extend(0.).to_array(), point, rnd]);
            }
        }
        let r = b.run();
        let step: f32 = r.chunks_exact(3).map(|q| distance(q[0], q[2])).sum::<f32>() / n as f32;
        let miss: f32 = r.chunks_exact(3).map(|q| distance(q[0], q[1])).sum::<f32>() / n as f32;
        let worst = largest(r.chunks_exact(3).map(|q| distance(q[0], q[1])));
        println!("wind {wind:?} dt {dt:.4}: step {step:.6} m, missed by {miss:.6} m, worst {worst:.6} m");
        assert!(miss < 0.1 * step, "motion vectors miss {miss} of {step} m");
    }
}

#[test]
fn object_motion_is_the_difference_of_two_positions() {
    let view = Mat4::perspective_infinite_reverse_rh(0.8, 16. / 9., 0.1) * Mat4::look_to_rh(Vec3::ZERO, Vec3::new(0.3, 1., -0.1), Vec3::Z);
    let m = view.transpose().to_cols_array_2d(); // rows
    let mut b = Batch::default();
    let mut r = [[0.; 4]; ROWS];
    r[..4].copy_from_slice(&m);
    let f = b.frame(r);
    let points: Vec<[Vec3; 2]> = (0..500)
        .map(|i| {
            let [x, y] = scatter(i).map(|v| v as f32);
            let now = Vec3::new(20. * (x - 0.5), 30. + 40. * y, 6. * (y - 0.5));
            [now, now + Vec3::new(0.05 * y, -0.04 * x, 0.02)]
        })
        .collect();
    for [now, before] in &points {
        b.ask(OBJECT_MOTION, f, 0, false, [now.extend(0.).to_array(), before.extend(0.).to_array(), [0.; 4]]);
    }
    for (r, [now, before]) in b.run().iter().zip(&points) {
        // TAA adds this to "NDC, this frame to the last".
        let want = view.project_point3(*before) - view.project_point3(*now);
        assert!((r[0] - want.x).abs() < 2e-5 && (r[1] - want.y).abs() < 2e-5, "{r:?} {want}");
    }
}

/// Steps of 5 ms over the wrap of the 512 s clock and of the 4096 cell lattice are no larger
/// than steps a second earlier.
#[test]
fn no_jump_when_a_phase_wraps_after_hours() {
    let cam = near(LAT, LON, 0., 0.);
    let cell = |t: f64| rows(cam, BREEZE, &LEVEL_GROUND, t, t)[4][2];
    let mut wrap = T0;
    while (cell(wrap + 1.) - cell(wrap)).abs() < 2000. {
        wrap += 1.;
    }
    assert!(wrap - T0 < 5. * 3600.);
    let clock = (T0 / 512.).ceil() * 512. + 40. * 512.; // after more than five hours
    for (name, start, len) in [("lattice", wrap, 1.), ("clock", clock - 0.1, 0.2)] {
        let mut b = Batch::default();
        let steps = (len / 0.005) as usize;
        let trees = 40;
        for from in [start - 2., start] {
            for s in 0..=steps {
                let t = from + s as f64 * 0.005;
                let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, t, t - 0.005));
                for i in 0..trees {
                    let [x, y] = scatter(i);
                    let p = near(LAT, LON, 200. * x, 200. * y).pos - cam.pos;
                    b.ask(SWAY, f, 0, i % 2 == 0, [p.as_vec3().extend(0.).to_array(), [2., 1., 14., 18.], [x as f32, y as f32, 0.3, 0.8]]);
                    b.wind(f, p, 0.12);
                }
            }
        }
        let r = b.run();
        let k = 2 * trees;
        let jump = |from: usize, kind: usize| largest((from * k..(from + steps) * k).filter(|i| i % 2 == kind).map(|i| distance(r[i], r[i + k])));
        for kind in 0..2 {
            let (usual, at_wrap) = (jump(0, kind), jump(steps + 1, kind));
            println!("{name} {}: usual step {usual:.6}, over the wrap {at_wrap:.6}", ["sway m", "wind m/s"][kind]);
            assert!(at_wrap < 2. * usual, "{name}: {at_wrap} against {usual}");
        }
    }
}

/// A walk in steps of 2 cm: no cell border, exposure border or parallel shows.
#[test]
fn the_field_has_no_seams_in_space() {
    for (name, lat, lon) in [("Salt Lake", LAT, LON), ("41 N", 41., LON), ("equator", 0., 20.), ("62 S", -62., 100.), ("45.5 N", 45.5, 7.)] {
        let cam = near(lat, lon, 3., -40.);
        let exposure = Ridges::default().exposure(cam.up, hills).clone();
        let mut b = Batch::default();
        let f = b.frame(rows(cam, BREEZE, &exposure, T0, T0));
        let n = 15_000;
        for i in 0..n {
            let s = (i as f64 / n as f64 - 0.5) * 300.;
            b.wind(f, near(lat, lon, 0.2 * s, s).pos - cam.pos, 0.);
        }
        let r = b.run();
        let step = largest(r.windows(2).map(|w| distance(w[0], w[1])));
        println!("{name}: largest change over 2 cm {step:.4} m/s");
        assert!(step < 0.08, "{name}: {step} m/s in 2 cm");
    }
}

#[test]
fn finite_everywhere_on_the_planet() {
    for lat in [-90., -89.99, -45., 0., 60., 84.4, 89.5, 90.] {
        for lon in [-180., -45., 0., 179.999_99, 180.] {
            let cam = place(lat, lon, 10.);
            let mut b = Batch::default();
            let f = b.frame(rows(cam, [-20., 14.], Ridges::default().exposure(cam.up, hills), T0, T0 - 0.1));
            for i in 0..64 {
                let [x, y] = scatter(i);
                b.wind(f, (cam.east * (x - 0.5) + cam.north * (y - 0.5)) * 2000., 0.4);
            }
            let fast = largest(b.run().iter().map(|v| v[0].hypot(v[1])));
            assert!(fast < 300., "{lat} {lon}: {fast} m/s");
        }
    }
}

#[test]
fn mean_and_gusts_are_as_written() {
    let cam = near(LAT, LON, 0., 0.);
    let speed = BREEZE[0].hypot(BREEZE[1]);
    let n = 60_000;
    let mut b = Batch::default();
    let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, T0, T0));
    for i in 0..n {
        let [x, y] = scatter(i);
        b.wind(f, near(LAT, LON, 6000. * (x - 0.5), 6000. * (y - 0.5)).pos - cam.pos, 0.);
    }
    for k in 0..3 {
        for i in 0..n {
            let [x, y] = scatter(i);
            b.ask(EDDY, f, k, false, [[(4000. * x) as f32, (4000. * y) as f32, 0., 0.], [0.; 4], [0.; 4]]);
        }
    }
    let r = b.run();
    let along: Vec<f32> = r[..n].iter().map(|v| (v[0] * BREEZE[0] + v[1] * BREEZE[1]) / speed / speed).collect();
    let across: Vec<f32> = r[..n].iter().map(|v| (v[1] * BREEZE[0] - v[0] * BREEZE[1]) / speed / speed).collect();
    let stats = |v: &[f32]| {
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32;
        let skew = v.iter().map(|x| (x - mean).powi(3)).sum::<f32>() / v.len() as f32 / var.powf(1.5);
        let mut s = v.to_vec();
        s.sort_by(f32::total_cmp);
        (mean, var.sqrt(), skew, s[v.len() * 99 / 100], s[v.len() - 1])
    };
    let (a, c) = (stats(&along), stats(&across));
    println!("along: mean {:.3} std {:.3} skew {:.2} p99 {:.2} max {:.2}; across: mean {:.3} std {:.3}", a.0, a.1, a.2, a.3, a.4, c.0, c.1);
    assert!((a.0 - 1.).abs() < 0.05, "gusts change the mean wind: {}", a.0);
    assert!((0.3..0.5).contains(&a.1), "spread {}", a.1);
    assert!((1.8..2.3).contains(&a.3), "p99 {}", a.3);
    assert!(a.2 > 0.5 && c.0.abs() < 0.03);
    for k in 0..3 {
        let e: Vec<f32> = r[(k + 1) * n..(k + 2) * n].iter().flat_map(|v| [v[0], v[1]]).collect();
        let (mean, rms, ..) = stats(&e);
        println!("eddy {k}: mean {mean:.4} rms {rms:.4}");
        assert!((rms - 0.17).abs() < 0.012 && mean.abs() < 0.02, "eddy {k}: {mean} {rms}");
    }
    // honami "averages about 1 over the passing gusts".
    let mut b = Batch::default();
    for v in &r[..n] {
        b.ask(HONAMI, 0, 0, false, [[v[0], v[1], speed, 0.], [0.; 4], [0.; 4]]);
    }
    b.frame([[0.; 4]; ROWS]);
    let h: Vec<f32> = b.run().iter().map(|v| v[0]).collect();
    let mean = stats(&h).0;
    println!("honami: mean {mean:.3}");
    assert!((mean - 1.).abs() < 0.05, "honami {mean}");
}

/// Along the wind: large eddies hold most of the variance and nothing is finer than a few
/// metres. Down the wind the pattern travels at 0.7 to 1.0 of the
/// mean speed; the best match leans to the small eddies, which are the slow ones.
#[test]
fn gust_spectrum_and_travel() {
    let cam = near(LAT, LON, 0., 0.);
    let speed = f64::from(BREEZE[0].hypot(BREEZE[1]));
    let dir = BREEZE.map(|v| f64::from(v) / speed);
    let (lines, n, dx) = (12, 512, 1.);
    let dt = 8.;
    let mut b = Batch::default();
    for t in [T0, T0 + dt] {
        let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, t, t));
        for l in 0..lines {
            for i in 0..n {
                let (s, side) = ((i as f64 - n as f64 / 2.) * dx, (l as f64 - 6.) * 97.);
                b.wind(f, near(LAT, LON, dir[0] * s - dir[1] * side, dir[1] * s + dir[0] * side).pos - cam.pos, 0.);
            }
        }
    }
    let r = b.run();
    let u: Vec<f64> = r.iter().map(|v| (f64::from(v[0]) * dir[0] + f64::from(v[1]) * dir[1]) / speed - 1.).collect();
    let mut share = [0.; 4]; // wavelengths over 40 m, 14 to 40, 4 to 14, under 4 m
    for l in 0..lines {
        let x = &u[l * n..(l + 1) * n];
        for k in 1..n / 2 {
            let (mut re, mut im) = (0., 0.);
            for (i, v) in x.iter().enumerate() {
                let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
                let a = std::f64::consts::TAU * (k * i % n) as f64 / n as f64;
                re += hann * v * a.cos();
                im += hann * v * a.sin();
            }
            let wave = n as f64 * dx / k as f64;
            share[if wave > 40. { 0 } else if wave > 14. { 1 } else if wave > 4. { 2 } else { 3 }] += re * re + im * im;
        }
    }
    let total: f64 = share.iter().sum();
    let share = share.map(|s| s / total);
    println!("variance over 40 m, 14 to 40, 4 to 14, under 4 m: {share:.3?}");
    assert!(share[0] > share[1] && share[1] > share[2] && share[3] < 0.01, "{share:?}");
    let likeness = |shift: usize| {
        let (mut ab, mut aa, mut bb) = (0., 0., 0.);
        for l in 0..lines {
            for i in 0..n - shift {
                let (a, b) = (u[l * n + i], u[(lines + l) * n + i + shift]);
                (ab, aa, bb) = (ab + a * b, aa + a * a, bb + b * b);
            }
        }
        ab / f64::sqrt(aa * bb)
    };
    let best = (0..60).max_by(|a, b| likeness(*a).total_cmp(&likeness(*b))).unwrap();
    let pace = best as f64 * dx / dt / speed;
    println!("the pattern travels at {pace:.2} of the mean wind, likeness {:.2}", likeness(best));
    assert!((0.7..=1.05).contains(&pace) && likeness(best) > 0.7);
}

/// "a first-order lag of `lag` seconds": against the same lag integrated step by step.
#[test]
fn a_lag_filters_like_a_slow_plant() {
    let cam = near(LAT, LON, 0., 0.);
    let speed = BREEZE[0].hypot(BREEZE[1]);
    let (steps, dt, points) = (1200, 0.1, 40);
    let lags = [0., 0.12, 0.4, 1.2];
    let mut b = Batch::default();
    for s in 0..steps {
        let t = T0 + f64::from(s) * dt;
        let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, t, t));
        for i in 0..points {
            let [x, y] = scatter(i);
            for lag in lags {
                b.wind(f, near(LAT, LON, 4000. * (x - 0.5), 4000. * (y - 0.5)).pos - cam.pos, lag);
            }
        }
    }
    let r = b.run();
    let along = |s: usize, i: usize, l: usize| {
        let v = r[(s * points + i) * lags.len() + l];
        (v[0] * BREEZE[0] + v[1] * BREEZE[1]) / speed / speed
    };
    let spread = |f: &mut dyn FnMut(usize, usize) -> f32| {
        let (mut m, mut q, mut n) = (0., 0., 0.);
        for i in 0..points {
            for s in 0..steps as usize {
                let v = f64::from(f(s, i));
                if s >= 100 {
                    (m, q, n) = (m + v, q + v * v, n + 1.);
                }
            }
        }
        (q / n - (m / n) * (m / n)).sqrt()
    };
    for (l, lag) in lags.iter().enumerate().skip(1) {
        let shader = spread(&mut |s, i| along(s, i, l));
        let mut state = 0.;
        let real = spread(&mut |s, i| {
            let air = along(s, i, 0);
            state = if s == 0 { air } else { state + (air - state) * (1. - (-dt as f32 / lag).exp()) };
            state
        });
        println!("lag {lag}: spread {shader:.3}, integrated {real:.3}");
        assert!((shader / real - 1.).abs() < 0.15, "lag {lag}: {shader} against {real}");
    }
}

#[test]
fn trees_stay_whole_in_the_strongest_wind() {
    let cam = near(LAT, LON, 0., 0.);
    for speed in [0., 5., 15., 35.] {
        let wind = [0.8 * speed, -0.6 * speed];
        let mut b = Batch::default();
        let f = b.frame(rows(cam, wind, &LEVEL_GROUND, T0, T0));
        let mut points = Vec::new();
        for i in 0..6000 {
            let [x, y] = scatter(i);
            let tall = 1. + 39. * x as f32;
            let s = [0., 0.25, 0.6, 1.][i % 4];
            // On the stem, and out on a limb a quarter of the height long.
            let limb = if i % 8 < 4 { 0. } else { 0.25 * tall * (1.1 - s) };
            let p = Vec3::new(limb * 0.6, limb * 0.8, s * tall);
            points.push((p, limb, tall));
            let root = near(LAT, LON, 3000. * (x - 0.5), 3000. * (y - 0.5)).pos - cam.pos;
            let rnd = [x as f32, y as f32, (x * 5.).fract() as f32, (y * 3.).fract() as f32];
            b.ask(SWAY, f, 0, i % 3 == 0, [root.as_vec3().extend(0.).to_array(), p.extend(tall).to_array(), rnd]);
        }
        let r = b.run();
        let (mut most, mut stretch) = (0_f32, 0_f32);
        for (o, (p, limb, tall)) in r.iter().zip(&points) {
            let o = Vec3::from_slice(o);
            if speed == 0. || p.z == 0. {
                assert_eq!(o, Vec3::ZERO, "still air and the root do not move");
                continue;
            }
            most = most.max(o.length() / p.length());
            if *limb == 0. {
                stretch = stretch.max(((*p + o).length() / p.length() - 1.).abs());
            }
            assert!((*p + o).z > 0., "{p} of a {tall} m tree goes under ground: {o}");
        }
        println!("{speed} m/s: a point moves at most {most:.3} of its distance from the root, stems stretch {stretch:.4}");
        assert!(most < 0.6 && stretch < 0.03, "{most} {stretch}");
    }
}

#[test]
fn beats_keep_their_pitch() {
    let mut b = Batch::default();
    let cam = near(LAT, LON, 0., 0.);
    let (n, dt) = (4096, 1. / 64.);
    for s in 0..n {
        let t = T0 + f64::from(s) * dt;
        let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, t, t));
        for hz in [0.24, 1.05, 4.6] {
            b.ask(BEAT, f, 0, false, [[hz, 0.37, 0., 0.], [0.; 4], [0.; 4]]);
        }
    }
    let r = b.run();
    for (k, hz) in [0.24, 1.05, 4.6].into_iter().enumerate() {
        let up = (1..n as usize).filter(|s| r[(s - 1) * 3 + k][0] < 0. && r[s * 3 + k][0] >= 0.).count() as f64;
        let measured = up / (f64::from(n) * dt);
        assert!((measured - hz).abs() < 1.5 / 64., "{hz} Hz sounds as {measured}");
    }
}

/// Contract test-wind, 2026-12-25. Over grass (roughness 3 cm) the wind at 0.1 m is about a
/// fifth of that at 10 m, and at 100 m about 1.4 times it.
#[test]
#[ignore = "gap: the field has no height profile, blades at 0.1 m and crowns at 30 m read the same wind (note to lane wind)"]
fn wind_grows_with_height() {
    let cam = near(LAT, LON, 0., 0.);
    let mut b = Batch::default();
    let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, T0, T0));
    let heights = [0.1, 10., 100.];
    for i in 0..400 {
        let [x, y] = scatter(i);
        for h in heights {
            b.wind(f, near(LAT, LON, 2000. * x, 2000. * y).pos + cam.up * h - cam.pos, 0.);
        }
    }
    let r = b.run();
    let mean = heights.iter().enumerate().map(|(k, _)| r.iter().skip(k).step_by(3).map(|v| v[0].hypot(v[1])).sum::<f32>() / 400.).collect::<Vec<_>>();
    assert!(mean[0] < 0.6 * mean[1] && mean[2] > 1.15 * mean[1], "0.1, 10, 100 m: {mean:?} m/s");
}

#[test]
#[ignore = "bug: the map x = longitude x radius restarts at 180 degrees (README, open questions)"]
fn the_date_line_is_no_seam() {
    let cam = near(-17., 180., 0., 0.);
    let mut b = Batch::default();
    let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, T0, T0));
    let other = place(-17., -179.999_99, 1400.);
    let g = b.frame(rows(other, BREEZE, &LEVEL_GROUND, T0, T0));
    for i in 0..200 {
        let [x, y] = scatter(i);
        let p = cam.pos + cam.east * 50. * x + cam.north * 50. * y;
        b.wind(f, p - cam.pos, 0.);
        b.wind(g, p - other.pos, 0.);
    }
    let off = largest(b.run().chunks_exact(2).map(|v| distance(v[0], v[1])));
    assert!(off < 0.02, "all plants change their wind by up to {off} m/s when the camera crosses 180 degrees");
}

#[test]
fn both_frames_at_once_equal_one_at_a_time() {
    let cam = near(LAT, LON, 0., 0.);
    let mut b = Batch::default();
    let f = b.frame(rows(cam, BREEZE, &LEVEL_GROUND, T0, T0 - 1. / 60.));
    for i in 0..4000 {
        let [x, y] = scatter(i);
        let p = (near(LAT, LON, 900. * (x - 0.5), 900. * (y - 0.5)).pos - cam.pos).as_vec3().extend(0.4).to_array();
        b.ask(PAIR, f, 0, false, [p, [0.; 4], [0.; 4]]);
        for prev in 0..2 {
            b.ask(VELOCITY, f, prev, false, [p, [0.; 4], [0.; 4]]);
        }
    }
    let r = b.run();
    let now = largest(r.chunks_exact(3).map(|q| (q[0][0] - q[1][0]).hypot(q[0][1] - q[1][1])));
    let last = largest(r.chunks_exact(3).map(|q| (q[0][2] - q[2][0]).hypot(q[0][3] - q[2][1])));
    println!("pair against single: {now:.5} now, {last:.5} last frame (m/s)");
    assert!(now < 1e-4 && last < 5e-3, "{now} {last}");
}
