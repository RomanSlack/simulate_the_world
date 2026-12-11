//! flight-camera-0003: interactive speed model on the cliff-dive replay
//! (bench/scenes/flight-camera/cliff-dive.input).

use std::sync::Arc;
use stw_flight_camera::interactive::InputScript;
use stw_flight_camera::speed::R_MAX;
use stw_flight_camera::surface::by_name;
use stw_flight_camera::{CameraState, D_MIN, DT, PlanetShape, Sphere, pose_hash};

const SCRIPT: &str = include_str!("../../../bench/scenes/flight-camera/cliff-dive.input");

fn replay() -> Vec<CameraState> {
    let script = InputScript::parse(SCRIPT).unwrap();
    let planet: Arc<dyn PlanetShape> = Arc::new(Sphere::EARTH);
    let surface = by_name(&script.surface, planet.clone()).unwrap();
    script.replay(planet, surface.as_ref())
}

/// flight.v_over_d_max_interactive <= R_max over the whole replay.
#[test]
fn v_over_d_never_exceeds_cap() {
    let states = replay();
    let max = states.iter().map(|s| s.v_over_d).fold(0.0, f64::max);
    // |q * dir| rounds to 1 +- a few ulp, so allow 1e-12 relative.
    assert!(max <= R_MAX * (1.0 + 1e-12), "max v/d = {max}");
    assert!(
        max >= R_MAX * (1.0 - 1e-12),
        "full throttle should sit at the cap, got {max}"
    );
}

/// After the cliff edge, speed covers 63.2% (1 - 1/e) of the step to its new
/// value in 0.5 +/- 0.05 s.
#[test]
fn speed_ramp_after_cliff_edge() {
    let states = replay();
    let edge = states
        .windows(2)
        .position(|w| w[1].d_raw_m > w[0].d_raw_m + 1000.0)
        .expect("no cliff edge");
    let v_old = states[edge].speed();
    let v_new = R_MAX * states[edge + 1].d_raw_m;
    let goal = v_old + (1.0 - (-1.0f64).exp()) * (v_new - v_old);
    let n63 = (edge + 1..states.len())
        .find(|&i| states[i].speed() >= goal)
        .unwrap();
    let t = (n63 - edge) as f64 * DT;
    assert!((t - 0.5).abs() <= 0.05, "63% after {t} s");
}

/// Camera never goes below 10 um, and it does reach the floor.
#[test]
fn floor_holds() {
    let states = replay();
    let min = states
        .iter()
        .map(|s| s.d_raw_m)
        .fold(f64::INFINITY, f64::min);
    assert!(min >= D_MIN, "reached {min:e} m");
    assert!(min < 1.05 * D_MIN, "never reached the floor: {min:e} m");
}

#[test]
fn replay_is_deterministic() {
    assert_eq!(pose_hash(&replay()), pose_hash(&replay()));
}
