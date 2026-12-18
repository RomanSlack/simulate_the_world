//! Interception for explicit plants (proposed ADR 0047). Load is the
//! available fraction of a fresh storm, separate from ground burial.
use stw_snow_ice::{FieldSample, INTERCEPT_DAYS};

pub(crate) fn state(sample: Option<FieldSample>, world_t: f64) -> [f32; 4] {
    let Some(q) = sample else { return [0.0; 4] };
    if let Ok(value) = std::env::var("STW_PLANT_SNOW") {
        if value == "cycle" {
            return cycle(world_t);
        }
        let [load, e, n, thaw]: [f32; 4] = value.split(',')
            .map(|v| v.trim().parse::<f32>().expect("STW_PLANT_SNOW=load,e,n,thaw"))
            .collect::<Vec<_>>().try_into().expect("STW_PLANT_SNOW=load,e,n,thaw");
        assert!([load, e, n, thaw].iter().all(|x| x.is_finite()));
        return [load.clamp(0.0, 1.0), e, n, thaw.clamp(0.0, 1.0)];
    }
    let load = if q.depth_m > 0.0 {
        q.age_days.map_or(0.0, |a| (1.0 - a / INTERCEPT_DAYS).clamp(0.0, 1.0))
    } else { 0.0 };
    [load, 0.0, 0.0, 0.0]
}

// Accelerated evaluation sequence. The simulation clock controls phase,
// so holds, time reversal and repeated captures all reproduce the state.
fn cycle(world_t: f64) -> [f32; 4] {
    let t = world_t.rem_euclid(16.0) as f32;
    let ramp = |a: f32, b: f32| {
        let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let wind = ramp(6.0, 9.0) * (1.0 - ramp(12.0, 16.0));
    let thaw = ramp(9.0, 13.0) * (1.0 - ramp(14.0, 16.0));
    let load = ramp(0.0, 5.0) * (1.0 - ramp(10.0, 15.0));
    [load, 9.0 * wind, 3.0 * wind, thaw]
}

// Integral of the two smooth ramps in cycle(). One period contains
// 1.5 s of rise, 3 s of full flow, and 2 s of fall at equivalent full speed.
pub(crate) fn cycle_offset(epoch: f64, now: f64) -> [f64; 2] {
    let distance = |time: f64| {
        let t = time.rem_euclid(16.);
        let ramp = |start: f64, width: f64| {
            let u = ((t - start) / width).clamp(0., 1.);
            width * u.powi(3) * (1. - 0.5 * u) + (t - start - width).max(0.)
        };
        6.5 * (time / 16.).floor() + ramp(6., 3.) - ramp(12., 4.)
    };
    let dt = distance(now) - distance(epoch);
    [9. * dt, 3. * dt]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle_displacement_has_the_prescribed_velocity() {
        assert_eq!(cycle_offset(0., 16.), [58.5, 19.5]);
        assert_eq!(cycle_offset(16., 0.), [-58.5, -19.5]);
        for i in -256..512 {
            let t = f64::from(i) / 16.;
            let delta = cycle_offset(t - 0.0005, t + 0.0005);
            for (dx, v) in delta.into_iter().zip(&cycle(t)[1..3]) {
                assert!((dx * 1000. - f64::from(*v)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn cycle_replays_and_unloads() {
        assert_eq!(cycle(0.0), [0.0; 4]);
        assert_eq!(cycle(5.0), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(cycle(9.0), [1.0, 9.0, 3.0, 0.0]);
        assert!(cycle(12.0)[3] > 0.5 && cycle(12.0)[0] < 1.0);
        for i in 0..1600 {
            let t = f64::from(i) / 128.0;
            assert_eq!(cycle(t), cycle(1600000000.0 + t));
        }
    }
}
