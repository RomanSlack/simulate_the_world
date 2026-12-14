//! Surface forcing for explicit vegetation and particle transport (ADR 0074).
use std::f64::consts::TAU;

pub(crate) fn parse(spec: &str) -> Result<[f32; 2], String> {
    let usage = "STW_WIND requires east_m/s,north_m/s";
    let (e, n) = spec.split_once(',').ok_or(usage)?;
    let component = |s: &str| {
        s.trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or(usage)
    };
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

use glam::{DVec2, DVec3, Vec3, Vec4};
use stw_planet_shape::{
    CellKey, geodetic_from_normal, geodetic_to_ecef, key_center_normal, normal_to_key,
};

/// Same wave fronts as the grass, filtered by the crown's response time.
/// For phase k*(x-v*t), the lag adds atan(k*v*tau). Reduce in f64 so
/// a change of camera origin cannot reset the gust.
pub(crate) fn crown_gust(camera: DVec3, offset: DVec3, velocity: DVec3) -> [[f32; 4]; 2] {
    let k = DVec3::new(0.31, 0.47, 0.63);
    let phase = (camera - 0.65 * offset) * k;
    let lag = velocity * k * (0.65 * 1.15);
    let mut waves = [[0.; 4]; 2];
    for i in 0..3 {
        waves[0][i] = (phase[i] + lag[i].atan()).rem_euclid(TAU) as f32;
        waves[1][i] = ([0.21, 0.17, 0.13][i] / lag[i].hypot(1.)) as f32;
    }
    waves
}

/// Rows 0 and 1 project relative ECEF metres onto the terrain grid.
/// The remaining rows hold 8 by 8 speed fractions, four per vector.
pub(crate) type Shelter = [[f32; 4]; 18];

pub(crate) const OPEN: Shelter = {
    let mut field = [[1.; 4]; 18];
    field[0] = [0.; 4];
    field[1] = [0.; 4];
    field
};

pub(crate) struct Heights {
    cells: [Option<(CellKey, f64)>; 256],
}

impl Default for Heights {
    fn default() -> Self {
        Self { cells: [None; 256] }
    }
}

fn bilinear(p: DVec2, get: impl Fn(usize, usize) -> f64) -> f64 {
    let (x, y) = (p.x as usize, p.y as usize);
    let f = p.fract();
    let row = |j| get(x, j) * (1. - f.x) + get(x + 1, j) * f.x;
    row(y) * (1. - f.y) + row(y + 1) * f.y
}

fn fraction(grade: f64) -> f32 {
    let t = ((grade - 0.025) / 0.4).clamp(0., 1.);
    (1. - 0.72 * t * t * (3. - 2. * t)) as f32
}

impl Heights {
    pub fn field(
        &mut self,
        up: DVec3,
        wind: [f32; 2],
        height_at: impl Fn(f64, f64) -> f64,
    ) -> Shelter {
        let mut out = OPEN;
        let (key, f) = normal_to_key(up, 19);
        // At cube seams fade to the mean before leaving the face.
        let edge = [key.i, key.j]
            .into_iter()
            .map(|v| v.min((1 << 19) - 1 - v))
            .min()
            .unwrap();
        let speed = wind[0].hypot(wind[1]);
        if edge <= 8 || speed < 0.01 {
            return out;
        }
        let at = |i: u32, j: u32| CellKey::new(key.face, 19, key.i + i - 7, key.j + j - 7);
        let point = |k| {
            let (a, b) = geodetic_from_normal(key_center_normal(k));
            geodetic_to_ecef(a, b, 0.)
        };
        let p = point(key);
        let dx = point(at(8, 7)) - p;
        let dy = point(at(7, 8)) - p;
        let u = dy.cross(up) / dx.dot(dy.cross(up));
        let v = up.cross(dx) / dy.dot(up.cross(dx));
        out[0] = u.as_vec3().extend(2.5 + f.x as f32).to_array();
        out[1] = v.as_vec3().extend(2.5 + f.y as f32).to_array();
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        let from = -(east * wind[0] as f64 + up.cross(east) * wind[1] as f64) / speed as f64;
        let step = DVec2::new(u.dot(from), v.dot(from));
        let metres = step.abs().max_element().recip();
        let mut h = [0.; 256];
        for (i, z) in h.iter_mut().enumerate() {
            let k = at((i % 16) as u32, (i / 16) as u32);
            let slot = &mut self.cells[((k.j % 16) * 16 + k.i % 16) as usize];
            *z = match *slot {
                Some((old, height)) if old == k => height,
                _ => {
                    let (a, b) = geodetic_from_normal(key_center_normal(k));
                    let height = height_at(a.to_degrees(), b.to_degrees());
                    *slot = Some((k, height));
                    height
                }
            };
        }
        let weight = ((edge - 8) as f32 / 4.).min(1.) * speed.min(1.);
        for i in 0..64 {
            let (x, y) = (4 + i % 8, 4 + i / 8);
            let z = h[16 * y + x];
            let mut grade = 0_f64;
            for distance in [1., 2., 3.9] {
                let run = metres * distance;
                let q = DVec2::new(x as f64, y as f64) + step * run;
                let rise = bilinear(q, |a, b| h[16 * b + a]) - z;
                grade = grade.max(rise / run);
            }
            out[2 + i / 4][i % 4] = 1. - weight * (1. - fraction(grade));
        }
        out
    }
}

pub(crate) fn local_speed(field: &Shelter, pos: Vec3) -> f32 {
    let a = Vec4::from_array(field[0]);
    let b = Vec4::from_array(field[1]);
    let d = glam::Vec2::new(a.truncate().dot(pos), b.truncate().dot(pos));
    let weight = (2.5 - d.abs().max_element()).clamp(0., 1.);
    if weight == 0. {
        return 1.;
    }
    let p = d + glam::Vec2::new(a.w, b.w);
    let sample = bilinear(p.as_dvec2(), |x, y| field[2 + 2 * y + x / 4][x % 4] as f64);
    1. - weight * (1. - sample as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_pressure_tracks_travel_across_camera_origins() {
        let root = DVec3::new(-1_780_000., -4_520_000., 4_140_000.);
        let velocity = DVec3::new(12., -5., 3.);
        let pressure = |cam, pos: DVec3, travel: DVec3| {
            let [phase, gain] = crown_gust(cam, travel, velocity);
            let rel = (pos - cam).as_vec3();
            1. + (0..3).map(|i| gain[i] * (phase[i] + rel[i] * [0.31, 0.47, 0.63][i]).sin()).sum::<f32>()
        };
        let travel = velocity * 7600.;
        let a = pressure(root, root, travel);
        let b = pressure(root + DVec3::splat(87.), root + velocity * 0.65, travel + velocity);
        assert!((a - b).abs() < 1e-5);
        let c = pressure(root, root + DVec3::splat(10.), travel);
        assert!((a - c).abs() > 0.01);
        assert!((0.49..=1.51).contains(&a));
    }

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
    #[test]
    fn flat_calm_and_reversing_ridge() {
        let mut terrain = Heights::default();
        let up = stw_planet_shape::normal_from_geodetic(0.71, -1.95);
        let calm = terrain.field(up, [0., 0.], |_, _| panic!("calm sampled terrain"));
        assert_eq!(local_speed(&calm, Vec3::ZERO), 1.);
        let flat = terrain.field(up, [10., 0.], |_, _| 1400.);
        assert_eq!(local_speed(&flat, Vec3::ZERO), 1.);

        // A raised shelf west of the origin shelters a flat valley floor.
        let mut terrain = Heights::default();
        let ridge = |_: f64, lon: f64| {
            if lon.to_radians() + 1.95 < -0.000005 {
                1420.
            } else {
                1400.
            }
        };
        let lee = terrain.field(up, [10., 0.], ridge);
        let open = terrain.field(up, [-10., 0.], |_, _| panic!("missed stationary cache"));
        assert!(local_speed(&lee, Vec3::ZERO) < 0.7);
        assert_eq!(local_speed(&open, Vec3::ZERO), 1.);
        assert_eq!(local_speed(&lee, Vec3::splat(1e5)), 1.);
    }

    #[test]
    fn stationary_root_survives_window_step() {
        let up = stw_planet_shape::normal_from_geodetic(0.71, -1.95);
        let (key, _) = normal_to_key(up, 19);
        let height = |lat: f64, lon: f64| 1600. + 10. * (lat * 9000. + lon * 7000.).sin();
        let mut terrain = Heights::default();
        let first = key_center_normal(key);
        let next = key_center_normal(CellKey::new(key.face, 19, key.i + 1, key.j));
        let point = |n| {
            let (a, b) = geodetic_from_normal(n);
            geodetic_to_ecef(a, b, 1600.)
        };
        let a = terrain.field(first, [8., 3.], height);
        let b = terrain.field(next, [8., 3.], height);
        for f in [0., 0.5, 1.] {
            let delta = (point(next) - point(first)).as_vec3();
            let old = local_speed(&a, delta * f);
            let new = local_speed(&b, delta * (f - 1.));
            assert!((old - new).abs() < 0.001, "{old} vs {new}");
        }
    }
}
