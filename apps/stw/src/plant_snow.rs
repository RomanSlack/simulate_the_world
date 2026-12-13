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

#[cfg(test)]
mod tests {
    use super::*;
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
