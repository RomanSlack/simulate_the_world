//! Astronomical refraction (celestial-0007, spec open question 5).
//!
//! Sky objects are drawn at their apparent (refracted) place and the atmosphere's
//! transmittance is taken along the apparent direction, the ray the light arrives on.
//! Saemundsson 1986 (Sky and Telescope 72, 70) gives the refraction from the true
//! elevation; Bennett 1982 (J. Navigation 35, 255) from the apparent one, both for
//! 101.0 kPa and 10 C, with Meeus' constants (Astronomical Algorithms ch. 16) that make
//! them zero at the zenith. The two disagree by up to 0.4 arcmin near the horizon, so
//! the apparent-to-true direction ([`true_elevation`]) inverts Saemundsson by fixed
//! point, starting from Bennett: stars and discs get the same refraction.
//! Scaled by pressure / 101 kPa x 283 K / temperature at the camera, from the standard
//! atmosphere until `weather` exists. The shader (`shaders/celestial_sky.slang`) mirrors
//! these functions in f32.

const ARCMIN: f64 = std::f64::consts::PI / 10_800.0;
/// Elevations below this are clamped before the fits are evaluated (they diverge near
/// -4.4 deg; an elevated camera sees the horizon a little below 0 deg).
const MIN_ELEVATION_DEG: f64 = -1.0;

/// Refraction (radians) for a true (airless) elevation `h` (radians), at `scale` x the
/// reference conditions (see [`standard_scale`]).
pub fn from_true(h: f64, scale: f64) -> f64 {
    let hd = h.to_degrees().max(MIN_ELEVATION_DEG);
    (1.02 / (hd + 10.3 / (hd + 5.11)).to_radians().tan() + 0.001_927_9).max(0.0) * ARCMIN * scale
}

/// Refraction (radians) for an apparent elevation `h` (radians).
pub fn from_apparent(h: f64, scale: f64) -> f64 {
    let hd = h.to_degrees().max(MIN_ELEVATION_DEG);
    (1.0 / (hd + 7.31 / (hd + 4.4)).to_radians().tan() + 0.001_351_5).max(0.0) * ARCMIN * scale
}

/// True elevation for an apparent elevation `h_app` (radians): Bennett's estimate,
/// then three fixed-point steps of `h_true = h_app - from_true(h_true)`, so that it
/// inverts [`from_true`] (to 0.005 arcmin, worst just above the -1 deg clamp; Bennett alone is off by up to 0.4 arcmin
/// near the horizon). This is what the shader does per pixel.
pub fn true_elevation(h_app: f64, scale: f64) -> f64 {
    let mut ht = h_app - from_apparent(h_app, scale);
    for _ in 0..3 {
        ht = h_app - from_true(ht, scale);
    }
    ht
}

/// Pressure (Pa) and temperature (K) of the 1976 US Standard Atmosphere at geopotential
/// height `h_m` (metres above sea level): troposphere to 11 km, isothermal above (the
/// stratosphere's warming changes the refraction scale by under 1% at the pressures
/// where it matters).
pub fn standard_atmosphere(h_m: f64) -> (f64, f64) {
    const P0: f64 = 101_325.0;
    const T0: f64 = 288.15;
    const LAPSE: f64 = 0.0065;
    const EXP: f64 = 5.255_88; // g M / (R L)
    const H11: f64 = 11_000.0;
    const T11: f64 = T0 - LAPSE * H11;
    const SCALE_H11: f64 = 6_341.6; // R T11 / (g M), metres
    let h = h_m.max(-500.0);
    if h <= H11 {
        let t = T0 - LAPSE * h;
        (P0 * (t / T0).powf(EXP), t)
    } else {
        let p11 = P0 * (T11 / T0).powf(EXP);
        (p11 * (-(h - H11) / SCALE_H11).exp(), T11)
    }
}

/// Refraction scale at camera height `h_m` above sea level: (P / 101.0 kPa) x
/// (283 K / T) of the standard atmosphere: 0.70 at Twin Peaks (3,456 m), 2e-7 at 100 km.
pub fn standard_scale(h_m: f64) -> f64 {
    let (p, t) = standard_atmosphere(h_m);
    (p / 101_000.0) * (283.0 / t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizon_and_zenith() {
        // Sea level, 10 C: the classic 34 to 35 arcmin at the horizon, zero overhead.
        let r0 = from_apparent(0.0, 1.0) / ARCMIN;
        assert!((r0 - 34.5).abs() < 0.5, "{r0}");
        assert!(from_true(90f64.to_radians(), 1.0).abs() < 1e-9);
        assert!(from_apparent(90f64.to_radians(), 1.0).abs() < 1e-9);
        // 45 deg: about 1 arcmin.
        let r45 = from_true(45f64.to_radians(), 1.0) / ARCMIN;
        assert!((r45 - 1.01).abs() < 0.02, "{r45}");
    }

    #[test]
    fn the_two_fits_and_the_inverse() {
        // h_app = h_true + R_true(h_true). Bennett alone gives h_true back to Meeus'
        // "about 0.1 arcmin" only well above the horizon; true_elevation inverts exactly.
        let (mut bennett, mut bennett_above_10, mut inverse): (f64, f64, f64) = (0.0, 0.0, 0.0);
        for i in 0..=910 {
            let ht = (-0.9 + 0.1 * i as f64).to_radians();
            let ha = ht + from_true(ht, 1.0);
            let e = (ha - from_apparent(ha, 1.0) - ht).abs() / ARCMIN;
            bennett = bennett.max(e);
            if ht.to_degrees() >= 10.0 {
                bennett_above_10 = bennett_above_10.max(e);
            }
            inverse = inverse.max((true_elevation(ha, 1.0) - ht).abs() / ARCMIN);
        }
        println!("round trip: Bennett worst {bennett:.4} arcmin ({bennett_above_10:.4} above 10 deg); true_elevation worst {inverse:.5}");
        assert!(bennett < 0.5 && bennett_above_10 < 0.07, "{bennett} {bennett_above_10}");
        assert!(inverse < 0.005, "{inverse}");
    }

    #[test]
    fn standard_atmosphere_scale() {
        let (p, t) = standard_atmosphere(0.0);
        assert!((p - 101_325.0).abs() < 1e-6 && (t - 288.15).abs() < 1e-9);
        // 1976 standard tables: 11 km 22,632 Pa; 20 km 5,475 Pa.
        assert!((standard_atmosphere(11_000.0).0 / 22_632.0 - 1.0).abs() < 2e-3);
        assert!((standard_atmosphere(20_000.0).0 / 5_474.9 - 1.0).abs() < 5e-3);
        let s = standard_scale(3_456.0);
        assert!((0.69..0.71).contains(&s), "{s}");
        assert!(standard_scale(100_000.0) < 1e-5);
    }
}
