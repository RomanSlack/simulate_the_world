//! What the camera promises, checked on the app's own controller (`apps/stw/src/camera.rs`,
//! compiled in here, so its tests run too and none of it needs the app or a GPU).
//!
//! | From | Promise | Test |
//! |---|---|---|
//! | README | the pose is a pure function of (file, frame) | `path_playback.rs` |
//! | README | a recorded path gives the same camera at the same time at any frame rate | `a_recorded_path_is_the_same_at_any_frame_rate` |
//! | README | fixed 10 ms steps: so does held input | `held_keys_fly_the_same_way_at_any_frame_rate` |
//! | README | never below the ground, also at 1000 mph, 100 m up, over ridges | `a_thousand_miles_an_hour_over_ridges_stays_above_ground` |
//! | README | v / d at most R_max in `InteractiveCamera` | `cliff_dive.rs` |
//! | README | the near plane follows the distance of this frame | `a_jump_leaves_nothing_of_the_old_place` |
//! | README | predictions are exact in playback, within 1% of d by hand | `src/predict.rs`, `examples/predict-err.rs` |
//! | ADR 0067 | movement does not depend on the data loader | `flight_does_not_depend_on_what_is_loaded` |
//! | ADR 0067 | finest resident data, page budget | terrain's pages: needs the replay of flight 32 |
//! | (order) | no less precise at the poles, the date line and the far side | `flight_is_as_exact_everywhere_on_the_planet` |
//! | (order) | speed and turn rate stay within the stated limits | `speed_and_turn_stay_within_their_limits` |
//! | (order) | a jump leaves nothing of the old place | `a_jump_leaves_nothing_of_the_old_place` |
//! | ADR 0065 | field choice apart from loading, date tolerance kept | `snow-ice/tests/field_choice.rs` |
//! | ADR 0066 | billows vary the top, mean optical depth is kept | `clouds/tests/winter.rs` |
//! | ADR 0066 | CPU and GPU density agree | `clouds/tests/gpu_density.rs` (GPU) |
//! | ADR 0066 | cruise above the dominant deck, ordinary launches unchanged | not yet: `Engine::cruise_height` needs an engine |
//! | ADR 0079 | parcels land on the profile, endpoints alone do not | `water-rivers/src/falls.rs` |
//! | ADR 0080 | regional pages feathered into the global ones | not yet: a data build, no function to call |
//!
//! The app's flying modes are not held to R_max: they fly at the speed the wheel sets.
//! Playback draws the file's pose and does not look at the ground: a path has to be baked
//! above it (`examples/stress-agl.rs`).

#[allow(dead_code, clippy::all)]
#[path = "../../../apps/stw/src/camera.rs"]
mod camera;

use camera::{Controller, EYE_M, Mode, heading_pitch};
use glam::DVec3;
use std::sync::Arc;
use stw_flight_camera::interactive::InteractiveCamera;
use stw_flight_camera::surface::PlanetHeight;
use stw_flight_camera::{
    CameraState, DistanceSource, PathFile, PlanetShape, SurfaceQuery, Wgs84, evaluate_path_with,
    near_plane,
};

const DIVE: &str = include_str!("../testdata/dive-orbit-to-valley.path.toml");
const STRESS: &str = include_str!("../testdata/stress-1000mph-100m-standin.path.toml");
/// 1000 mph.
const MPH_1000: f64 = 447.04;
const FRAME_TIMES: [&[f64]; 5] = [
    &[1.0 / 24.0],
    &[1.0 / 60.0],
    &[1.0 / 144.0],
    &[0.002, 0.031, 0.0071, 0.2, 0.0101],
    &[0.25],
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Fly,
    Creative,
    Plane,
}
const WAYS: [Way; 3] = [Way::Fly, Way::Creative, Way::Plane];

fn controller(text: &str) -> Controller {
    let path = PathFile::parse(text).unwrap();
    let end = path.frame_count();
    Controller::new(path, 0, end, 1, false)
}

/// The controller in flight at `p`, at `speed` with the keys that keep it (forward, or the
/// plane's throttle and boost).
fn flight(way: Way, p: DVec3, heading: f64, speed: f64, ground: &dyn SurfaceQuery) -> Controller {
    let mut c = controller(DIVE);
    c.fly = Some(InteractiveCamera::new(Arc::new(Wgs84), p, heading, 0.0, 0.46));
    c.mode = Mode::Fly;
    match way {
        Way::Fly => c.fly_speed = speed,
        Way::Creative => (c.body.creative, c.creative_speed) = (true, speed),
        Way::Plane => {
            c.toggle_plane(ground);
            c.fly.as_mut().unwrap().position = p;
            let plane = c.body.plane.as_mut().unwrap();
            plane.throttle = if speed > 360.0 { speed / 4.0 } else { speed };
            plane.speed = speed;
            c.held.run = speed > 360.0;
        }
    }
    c.held.forward = way != Way::Plane; // forward is the plane's climb
    c
}

fn at(lat: f64, lon: f64, h: f64) -> DVec3 {
    Wgs84.geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h)
}

/// Calls `each` with every drawn frame, and with `true` when the frame is on a mark: a whole
/// number of `every` seconds, which every row of frame times hits.
fn run(c: &mut Controller, dts: &[f64], seconds: f64, every: f64, ground: &dyn SurfaceQuery, mut each: impl FnMut(f64, &CameraState, bool)) {
    let (mut t, mut mark) = (0.0, 1);
    for i in 0.. {
        let left = every * mark as f64 - t;
        let dt = dts[i % dts.len()].min(left);
        let on = dt == left;
        t = if on { every * mark as f64 } else { t + dt };
        if t > seconds + 1e-9 {
            break;
        }
        let Some((cs, _)) = c.next(dt, ground) else { break };
        each(t, &cs, on);
        mark += u64::from(on);
    }
}

#[test]
fn a_recorded_path_is_the_same_at_any_frame_rate() {
    for text in [DIVE, STRESS] {
        let path = PathFile::parse(text).unwrap();
        let ground = PlanetHeight(path.planet().clone());
        let seconds = path.duration();
        for dts in FRAME_TIMES {
            let mut c = controller(text);
            c.realtime = true;
            let mut marks = 0;
            run(&mut c, dts, seconds, 0.5, &ground, |t, cs, on| {
                if on && t < seconds - 0.1 {
                    marks += 1;
                    let want = evaluate_path_with(&path, (t * 100.0).round() as u64, &ground);
                    let off = cs.position.distance(want.position);
                    assert!(off < 1e-9 * want.d_eff_m + 1e-8, "{} at {t} s, {dts:?}: {off} m off", path.name);
                    let turned = (cs.orientation * DVec3::ONE).distance(want.orientation * DVec3::ONE);
                    assert!(turned < 1e-9 && cs.fov_y_rad == want.fov_y_rad, "{} at {t} s, {dts:?}: turned {turned}", path.name);
                } else if t < seconds - 0.1 {
                    // between two path frames: the straight line, 0.03% of the distance off at most
                    let off = cs.position.distance(path.pose_at(t).1.position);
                    assert!(off < 3e-4 * cs.d_eff_m, "{} at {t} s, {dts:?}: {off} m off", path.name);
                }
            });
            assert!(marks as f64 > 2.0 * seconds - 3.0, "{marks} marks in {seconds} s");
            // Without a window: one path frame a frame, whatever the wall clock does.
            let mut c = controller(text);
            for n in 0..200 {
                assert_eq!(c.next(dts[n as usize % dts.len()], &ground).unwrap().0, evaluate_path_with(&path, n, &ground));
            }
        }
    }
}

#[test]
fn held_keys_fly_the_same_way_at_any_frame_rate() {
    let ground = PlanetHeight(Arc::new(Wgs84));
    for way in WAYS {
        let go = |dts: &[f64]| {
            let mut c = flight(way, at(40.6, -111.7, 2_000.0), 0.4, 150.0, &ground);
            c.held.turn_right = true;
            let mut seen = Vec::new();
            run(&mut c, dts, 8.0, 0.5, &ground, |_, cs, on| {
                if on {
                    seen.push(cs.clone());
                }
            });
            seen
        };
        let want = go(&[0.01]);
        assert_eq!(want.len(), 16);
        for dts in FRAME_TIMES {
            for (a, b) in go(dts).iter().zip(&want) {
                let off = a.position.distance(b.position);
                let turned = (a.orientation * DVec3::ONE).distance(b.orientation * DVec3::ONE);
                assert!(off < 1e-6 && turned < 1e-8, "{way:?} {dts:?}: {off} m, {turned} rad");
            }
        }
    }
}

/// Ground by distance east of a line: `h(x)` metres above the ellipsoid.
struct Profile {
    from: DVec3,
    east: DVec3,
    h: fn(f64) -> f64,
}

impl SurfaceQuery for Profile {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let x = (p - self.from).dot(self.east);
        Some((Wgs84.height(p) - (self.h)(x), DistanceSource::Terrain))
    }
}

/// Ridges 600 m high every 1,500 m (39 degrees) with sharp crests, 20 m teeth on them every
/// 27 m, and between 3,000 and 3,300 m a mesa with 300 m walls.
fn ridges(x: f64) -> f64 {
    let tent = |x: f64, w: f64, h: f64| h * (1.0 - ((x / w).rem_euclid(1.0) * 2.0 - 1.0).abs());
    let mesa = if (3_000.0..3_300.0).contains(&x) { 300.0 } else { 0.0 };
    1_500.0 + tent(x, 1_500.0, 600.0) + tent(x, 27.0, 20.0) + mesa
}

#[test]
fn a_thousand_miles_an_hour_over_ridges_stays_above_ground() {
    let from = at(40.6, -111.7, 0.0);
    let ground = Profile { from, east: Wgs84.enu_basis(from).x_axis, h: ridges };
    for way in WAYS {
        for dts in FRAME_TIMES {
            let p = at(40.6, -111.7, ridges(0.0) + 100.0);
            let mut c = flight(way, p, 90f64.to_radians(), MPH_1000, &ground);
            let (mut least, mut far) = (f64::INFINITY, 0.0f64);
            run(&mut c, dts, 20.0, 1.0, &ground, |t, cs, _| {
                let d = ground.distance(cs.position).unwrap().0;
                least = least.min(d);
                far = far.max((cs.position - from).dot(ground.east));
                assert!(d > 0.499, "{way:?} {dts:?} at {t:.3} s, {far:.0} m east: {d} m above ground");
                assert!(cs.near_m < d, "{way:?} {dts:?} at {t:.3} s: near plane {} m, ground at {d} m", cs.near_m);
            });
            assert!(far > 8_000.0, "{way:?} {dts:?}: only {far} m flown");
            assert!(least < 99.0, "{way:?} {dts:?}: never lower than at the start, {least} m");
        }
    }
}

/// Terrain that answers late and in steps: nothing at first, then 40 m too low, then right.
struct Loading {
    late: bool,
    asked: std::cell::Cell<u32>,
}

impl SurfaceQuery for Loading {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let n = self.asked.replace(self.asked.get() + 1);
        let off = if !self.late || n > 900 { 0.0 } else { 40.0 };
        (!self.late || n > 300).then(|| (Wgs84.height(p) - 1_400.0 + off, DistanceSource::Terrain))
    }
}

#[test]
fn flight_does_not_depend_on_what_is_loaded() {
    for way in WAYS {
        let go = |late| {
            let ground = Loading { late, asked: Default::default() };
            let mut c = flight(way, at(40.6, -111.7, 2_400.0), 1.0, 300.0, &ground);
            c.held.jump = true; // the rapid climb of flight 32
            let mut seen = Vec::new();
            run(&mut c, &[1.0 / 60.0], 10.0, 0.5, &ground, |_, cs, _| seen.push(cs.position));
            assert!(ground.asked.get() > 1_000, "asked {} times", ground.asked.get());
            seen
        };
        assert_eq!(go(true), go(false), "{way:?}");
    }
}

/// Crossing places where longitude jumps or north turns round, slowly on foot and at speed.
#[test]
fn flight_is_as_exact_everywhere_on_the_planet() {
    // start south or west of the place by what is flown in 3 s, so the middle is on it
    let places = [
        ("valley", 40.7, -111.96, 90.0),
        ("far side", -40.7, 68.04, 90.0),
        ("date line", 0.0, 180.0, 90.0),
        ("date line, north", 71.0, 180.0, 90.0),
        ("north pole", 90.0, 37.0, 0.0),
        ("south pole", -90.0, -102.0, 180.0),
        ("Greenwich", 51.5, 0.0, 90.0),
    ];
    for (name, lat, lon, heading) in places {
        for speed in [1.0, MPH_1000] {
            for way in WAYS {
                if way == Way::Plane && speed < 25.0 {
                    continue; // its slowest is 25 m/s
                }
                let ground = PlanetHeight(Arc::new(Wgs84));
                let h = 3_000.0;
                let back = (3.0 * speed / 6.38e6_f64).to_degrees();
                let start = if heading == 90.0 {
                    at(lat, lon - back / lat.to_radians().cos(), h)
                } else {
                    at(lat - back * lat.signum(), lon, h)
                };
                let mut c = flight(way, start, f64::to_radians(heading), speed, &ground);
                let mut prev: Option<CameraState> = None;
                let dt = 1.0 / 144.0;
                let (mut nearest, target) = (f64::INFINITY, at(lat, lon, h));
                for i in 0..864 {
                    let cs = c.next(dt, &ground).unwrap().0;
                    if let Some(p) = prev.replace(cs.clone()).filter(|_| i > 288) {
                        let moved = cs.position.distance(p.position);
                        assert!((moved - speed * dt).abs() < 1e-7 + 1e-6 * speed * dt, "{name} {way:?} {speed} m/s frame {i}: moved {moved} m of {}", speed * dt);
                        let turned = (cs.orientation * DVec3::ONE).distance(p.orientation * DVec3::ONE);
                        assert!(turned < 1e-5, "{name} {way:?} {speed} m/s frame {i}: turned {turned} rad");
                        assert!((Wgs84.height(cs.position) - h).abs() < 1.0, "{name} {way:?} {speed} m/s frame {i}: height {}", Wgs84.height(cs.position));
                    }
                    nearest = nearest.min(cs.position.distance(target));
                }
                assert!(nearest < 0.05 * speed + 1.0, "{name} {way:?}: passed {nearest} m from the place");
            }
        }
        // On foot the eye is 1.7 m up at a jog of 3.5 m/s, there as anywhere.
        let ground = PlanetHeight(Arc::new(Wgs84));
        let start = if heading == 90.0 { at(lat, lon - 9e-5 / lat.to_radians().cos(), EYE_M) } else { at(lat - 9e-5 * lat.signum(), lon, EYE_M) };
        let mut c = flight(Way::Fly, start, f64::to_radians(heading), 1.0, &ground);
        c.walk = Some(EYE_M);
        let first = c.next(0.0, &ground).unwrap().0;
        let mut last = first.clone();
        for i in 0..864 {
            last = c.next(1.0 / 144.0, &ground).unwrap().0;
            assert!((last.d_raw_m - EYE_M).abs() < 0.06, "{name} on foot, frame {i}: eye {} m up", last.d_raw_m);
        }
        let gone = last.position.distance(first.position);
        assert!((20.0..21.1).contains(&gone), "{name}: {gone} m in 6 s on foot");
    }
}

#[test]
fn speed_and_turn_stay_within_their_limits() {
    let ground = PlanetHeight(Arc::new(Wgs84));
    let dt = 1.0 / 60.0;
    // The plane: 25 to 360 m/s by throttle, 600 with boost, 48 degrees of bank.
    for (up, boost, least, most) in [(true, false, 85.0, 360.0), (true, true, 85.0, 600.0), (false, false, 25.0, 85.0)] {
        let mut c = flight(Way::Plane, at(40.6, -111.7, 9_000.0), 0.0, 85.0, &ground);
        (c.held.up, c.held.down, c.held.run, c.held.right) = (up, !up, boost, true);
        let mut prev = c.next(0.0, &ground).unwrap().0;
        for i in 0..1200 {
            let from = c.fly.as_ref().unwrap().heading;
            let cs = c.next(dt, &ground).unwrap().0;
            let v = cs.position.distance(prev.position) / dt;
            assert!(i < 2 || v > least * 0.999 && v < most * 1.001, "frame {i}: {v} m/s, limits {least} to {most}");
            let turn = (c.fly.as_ref().unwrap().heading - from).abs() / dt;
            // two steps can fall in one frame: 20 ms of turn in 16.7 ms
            let limit = 9.81 * 48f64.to_radians().tan() / c.body.plane.unwrap().speed * 1.2;
            assert!(turn < limit * 1.01, "frame {i}: {turn} rad/s of {limit}");
            prev = cs;
        }
        let speed = c.body.plane.unwrap().speed;
        let end = if up { most } else { least };
        assert!((speed / end - 1.0).abs() < 0.01, "ends at {speed} m/s, not {end}");
    }
    // Flying by the wheel: 1 to 3,000 m/s, times 5 with Shift; creative 0.5 to 100,000, times 2.
    let wheel: [(Way, i32, bool, f64); 6] = [
        (Way::Fly, 99, false, 3_000.0),
        (Way::Fly, 99, true, 15_000.0),
        (Way::Fly, -99, false, 1.0),
        (Way::Creative, 99, false, 100_000.0),
        (Way::Creative, 99, true, 200_000.0),
        (Way::Creative, -99, false, 0.5),
    ];
    for (way, notches, fast, want) in wheel {
        let mut c = flight(way, at(40.6, -111.7, 400_000.0), 0.0, 10.0, &ground);
        c.scroll = notches;
        if way == Way::Fly { c.held.run = fast } else { c.held.slow = fast }
        let mut prev = c.next(0.0, &ground).unwrap().0.position;
        let mut v = 0.0;
        for i in 0..180 {
            let p = c.next(dt, &ground).unwrap().0.position;
            v = p.distance(prev) / dt;
            assert!(v < want.max(10.0) * 1.07, "{way:?} frame {i}: {v} m/s, limit {want}");
            prev = p;
        }
        assert!((v / want - 1.0).abs() < 0.07, "{way:?} ends at {v} m/s, not {want}");
    }
    // The arrow keys: 90 degrees a second round, 60 up, and never past 89.
    let mut c = flight(Way::Fly, at(40.6, -111.7, 2_000.0), 0.0, 10.0, &ground);
    (c.held.turn_right, c.held.turn_up) = (true, true);
    let mut prev = heading_pitch(&c.next(0.0, &ground).unwrap().0);
    for i in 0..240 {
        let now = heading_pitch(&c.next(dt, &ground).unwrap().0);
        let round = (now.0 - prev.0 + 3.0).rem_euclid(std::f64::consts::TAU) - 3.0;
        let (round, up) = (round.to_degrees() / dt, (now.1 - prev.1).to_degrees() / dt);
        assert!(i < 2 || (round - 90.0).abs() < 0.1, "frame {i}: {round} degrees a second");
        assert!(up < 60.1 && now.1.to_degrees() < 89.001, "frame {i}: {up} degrees a second, at {}", now.1.to_degrees());
        prev = now;
    }
}

/// F-keys, the cloud key and landing move the camera at once. The first frame there may hold
/// nothing of the place before: no in-between position, no speed, no near plane.
#[test]
fn a_jump_leaves_nothing_of_the_old_place() {
    let ground = Profile { from: DVec3::ZERO, east: DVec3::ZERO, h: |_| 1_400.0 };
    let fresh = |cs: &CameraState, what: &str| {
        let near = near_plane(cs.d_raw_m);
        assert!((cs.near_m / near - 1.0).abs() < 0.01, "{what}: near plane {} m, {near} m by the distance here", cs.near_m);
        let load = cs.speed() / cs.d_raw_m;
        assert!((cs.v_over_d - load).abs() < 0.01 * load + 1e-9, "{what}: v/d {}, {load} here", cs.v_over_d);
    };
    for dt in [1.0 / 144.0, 1.0 / 30.0] {
        let mut c = flight(Way::Creative, at(40.6, -111.7, 1_400.0 + EYE_M), 0.7, 300.0, &ground);
        c.held.turn_right = true;
        for _ in 0..60 {
            c.next(dt, &ground);
        }
        let under = Wgs84.enu_basis(c.last.as_ref().unwrap().position).z_axis;
        c.held = Default::default();
        c.over_clouds(&ground, 6_000.0);
        let up = c.next(0.0, &ground).unwrap().0;
        assert!((Wgs84.height(up.position) - 6_000.0).abs() < 1.0, "over the clouds at {} m", Wgs84.height(up.position));
        assert!(Wgs84.enu_basis(up.position).z_axis.distance(under) < 1e-6);
        fresh(&up, "over the clouds");
        for _ in 0..60 {
            c.next(dt, &ground);
        }
        c.land(&ground, EYE_M);
        let down = c.next(0.0, &ground).unwrap().0;
        assert!((down.d_raw_m - EYE_M).abs() < 0.01 && down.speed() < 1e-9, "landed {} m up at {} m/s", down.d_raw_m, down.speed());
        fresh(&down, "landed");
        for _ in 0..60 {
            let cs = c.next(dt, &ground).unwrap().0;
            assert!(cs.position.distance(down.position) < 0.01, "slid {} m after landing", cs.position.distance(down.position));
        }
        // back to the path (Tab): its own pose, from the frame it was left at
        c.toggle_mode();
        let cs = c.next(0.0, &ground).unwrap().0;
        assert_eq!(cs, evaluate_path_with(&c.path, 0, &ground));
    }
}
