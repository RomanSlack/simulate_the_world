//! Surface forcing for explicit vegetation and particle transport (ADR 0074).
use std::f64::consts::TAU;

pub(crate) fn parse(spec: &str) -> Result<[f32; 2], String> {
    let usage = "STW_WIND requires east_m/s,north_m/s";
    let (e, n) = spec.split_once(',').ok_or(usage)?;
    let component = |s: &str| s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(usage);
    Ok([component(e)?, component(n)?])
}

/// Steady-state response to snowfall.slang's advected gust, sampled once per
/// class. For each harmonic solve tau * velocity' + velocity = wind exactly.
/// No integration state to lose when a plant crosses a detail boundary.
pub(crate) fn response([east, north]: [f32; 2], time_s: f64, tau_s: f64) -> [f32; 2] {
    let omega = TAU * 431. / 4096.;
    let phase = time_s.rem_euclid(4096.) * omega;
    let harmonic = |k: f64| {
        let (s, c) = (phase * k).sin_cos();
        let a = omega * k * tau_s;
        ((s - a * c) / (1. + a * a), (c + a * s) / (1. + a * a))
    };
    let (s, c) = harmonic(1.);
    let along = (1. + 0.31 * s + 0.115 * harmonic(3.).0) as f32;
    let across = (0.14 * c) as f32;
    [east * along - north * across, north * along + east * across]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_wind_override() {
        assert_eq!(parse(" -2, 1 ").unwrap(), [-2., 1.]);
        for bad in ["3", "3,2,1", "NaN,2", "0,inf"] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn response_tracks_air_and_wraps() {
        for i in 0..512 {
            let t = f64::from(i) / 32.;
            let a = t * TAU * 431. / 4096.;
            let [x, y] = response([1., 0.], t, 0.);
            assert!((x as f64 - 1. - 0.31 * a.sin() - 0.115 * (3. * a).sin()).abs() < 1e-6);
            assert!((y as f64 - 0.14 * a.cos()).abs() < 1e-6);
            for tau in [0.12, 0.38, 1.15] {
                assert_eq!(response([0., 0.], t, tau), [0., 0.]);
                let [u, v] = response([-2., 1.], t, tau);
                assert_eq!([u, v], response([-2., 1.], t - 4096., tau));
                assert!(u < 0. && v > 0.);
            }
        }
        // At the rising zero crossing, inertia still carries the last lull.
        let along = |tau| response([1., 0.], 0., tau)[0];
        assert!(along(1.15) < along(0.38) && along(0.38) < along(0.12));
    }
}
