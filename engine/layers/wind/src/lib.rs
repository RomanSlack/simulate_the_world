//! `wind`: the shared surface wind (README, ADR 0100, 0074, 0075). The app resolves one mean
//! wind; this crate turns it into the uniform every plant shader reads
//! (`shaders/wind.slang`), and samples the terrain for shelter and exposure.
use std::f64::consts::TAU;

pub fn parse(spec: &str) -> Result<[f32; 2], String> {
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
/// Plants now read `field_rows`; the airborne-particle test still checks against this.
pub fn response([east, north]: [f32; 2], time_s: f64, tau_s: f64) -> [f32; 2] {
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

/// `WIND_ROWS` in `shaders/wind.slang`.
pub const ROWS: usize = 128;
/// Rows of the shared field's uniform (`shaders/wind.slang`, ADR 0100): the gusts, the grid of
/// terrain exposure and the map of the next latitude band.
pub type FieldRows = [[f32; 4]; ROWS];

/// The field at one instant: mean wind and its integral since the clock's zero (m, east and
/// north), so the pattern depends on the world clock alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instant {
    pub time_s: f64,
    pub travel_m: [f64; 2],
}

/// Uniform rows of the field seen from `camera` now, and the same field at `before` (last
/// frame) for motion vectors. Lattice cells are reduced in f64: a map (equirectangular, one per
/// degree of latitude) fixes them to the planet, the wind's integral carries them. A plant
/// always reads the map of its own band, whichever band the camera is in.
pub fn field_rows(camera: DVec3, up: DVec3, wind: [f32; 2], exposure: &Exposure, now: Instant, before: Instant) -> FieldRows {
    const A: f64 = 6_378_137.;
    const E2: f64 = 0.006_694_379_990_14;
    const CELL: [f64; 3] = [74., 27., 9.];
    const CARRY: [f64; 3] = [1., 0.85, 0.7];
    let (lat, lon) = geodetic_from_normal(up);
    let n = A / (1. - E2 * lat.sin().powi(2)).sqrt();
    let (a, b) = polar_radius_and_height(camera, lat, n);
    let m = n * (1. - E2) / (1. - E2 * lat.sin().powi(2));
    let degree = lat.to_degrees();
    let north = degree.fract().rem_euclid(1.) >= 0.5;
    let parallel = degree.floor() + f64::from(u8::from(north));
    let [band, next] = [0., if north { 1. } else { -1. }].map(|k| (degree.floor() + k).to_radians().cos().max(0.01));
    let map = [lon * A * band, lat * A];
    let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
    let scale = [A * band / a.max(1.), A / (m + b)];
    let speed = wind[0].hypot(wind[1]);
    let mut rows = [[0.; 4]; ROWS];
    rows[9..11].copy_from_slice(&exposure.axes);
    rows[12..120].copy_from_slice(&exposure.cells);
    rows[120][0] = (lat.tan() / A) as f32;
    rows[8][3] = (parallel.to_radians() * A - map[1]) as f32;
    for k in 0..3 {
        rows[11][k] = (lon * A * (next - band) / CELL[k]).rem_euclid(4096.) as f32;
    }
    rows[11][3] = (next / band) as f32;
    rows[0] = (east * scale[0]).as_vec3().extend(wind[0]).to_array();
    rows[1] = (up.cross(east) * scale[1]).as_vec3().extend(wind[1]).to_array();
    for (f, at) in [now, before].iter().enumerate() {
        for k in 0..3 {
            for c in 0..2 {
                let x = (map[c] - at.travel_m[c] * CARRY[k]) / CELL[k];
                rows[2 + 3 * f + k][c] = x.rem_euclid(1.) as f32;
                rows[2 + 3 * f + k][2 + c] = x.floor().rem_euclid(4096.) as f32;
            }
        }
        rows[8][f] = at.time_s.rem_euclid(512.) as f32;
    }
    rows[8][2] = speed;
    rows
}

/// Distance from the polar axis and height above the ellipsoid (m).
fn polar_radius_and_height(p: DVec3, lat: f64, n: f64) -> (f64, f64) {
    let r = p.x.hypot(p.y);
    (r, if lat.cos() > 0.1 { r / lat.cos() - n } else { 0. })
}

/// Rows 0 and 1 project relative ECEF metres onto the terrain grid.
/// The remaining rows hold 8 by 8 speed fractions, four per vector.
pub type Shelter = [[f32; 4]; 18];

pub const OPEN: Shelter = {
    let mut field = [[1.; 4]; 18];
    field[0] = [0.; 4];
    field[1] = [0.; 4];
    field
};

/// Side of the exposure grid (`WIND_GRID` in `shaders/wind.slang`).
const GRID: usize = 36;

/// Terrain exposure on 36 by 36 planet-fixed cells of about 150 m around the camera, packed as
/// `shaders/wind.slang` reads it. The value of a cell does not depend on the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Exposure {
    axes: [[f32; 4]; 2],
    cells: [[f32; 4]; GRID * GRID / 12],
}

/// Exposure 1 everywhere.
pub const LEVEL_GROUND: Exposure = {
    let one = (102 * 0x0001_0101) as f32;
    Exposure { axes: [[0.; 4]; 2], cells: [[one; 4]; GRID * GRID / 12] }
};

/// Windy ridges and calm hollows (README): the exposure grid and the heights it comes from.
pub struct Ridges {
    heights: Vec<Option<(CellKey, f64)>>,
    key: Option<CellKey>,
    grid: Exposure,
}

impl Default for Ridges {
    fn default() -> Self {
        Self { heights: vec![None; 64 * 64], key: None, grid: LEVEL_GROUND }
    }
}

impl Ridges {
    /// Wind over the mean on cells of about 150 m, from the height above the ground one and two
    /// cells around. After Jackson and Hunt (1975) the speed-up over a low hill is about twice
    /// its height over its half length.
    pub fn exposure(&mut self, up: DVec3, height_at: impl Fn(f64, f64) -> f64) -> &Exposure {
        const LEVEL: u8 = 16;
        const CELL_M: f64 = 150.;
        let n = 1_i64 << LEVEL;
        let (key, f) = normal_to_key(up, LEVEL);
        let (ci, cj) = (i64::from(key.i), i64::from(key.j));
        let point = |i: i64, j: i64| {
            let (a, b) = geodetic_from_normal(key_center_normal(CellKey::new(key.face, LEVEL, i as u32, j as u32)));
            (geodetic_to_ecef(a, b, 0.), a, b)
        };
        // One cell along each axis, inward at the last cell of a face.
        let step = |c: i64| if c + 1 < n { 1 } else { -1 };
        let p = point(ci, cj).0;
        let dx = (point(ci + step(ci), cj).0 - p) * step(ci) as f64;
        let dy = (point(ci, cj + step(cj)).0 - p) * step(cj) as f64;
        let u = dy.cross(up) / dx.dot(dy.cross(up));
        let v = up.cross(dx) / dy.dot(up.cross(dx));
        const MID: i64 = GRID as i64 / 2 - 1;
        self.grid.axes = [u.as_vec3().extend(MID as f32 - 0.5 + f.x as f32).to_array(), v.as_vec3().extend(MID as f32 - 0.5 + f.y as f32).to_array()];
        if self.key == Some(key) {
            return &self.grid;
        }
        self.key = Some(key);
        let heights = &mut self.heights;
        let mut height = |i: i64, j: i64| {
            let k = CellKey::new(key.face, LEVEL, i as u32, j as u32);
            let slot = &mut heights[(j % 64 * 64 + i % 64) as usize];
            match *slot {
                Some((old, h)) if old == k => h,
                _ => {
                    let (_, a, b) = point(i, j);
                    let h = height_at(a.to_degrees(), b.to_degrees());
                    *slot = Some((k, h));
                    h
                }
            }
        };
        let mut packed = [0_u32; GRID * GRID / 3];
        for c in 0..GRID * GRID {
            let (i, j) = (ci - MID + (c % GRID) as i64, cj - MID + (c / GRID) as i64);
            // No cell knows its neighbours across a cube seam, so the wind is the mean on every
            // cell whose grid could reach one, from whichever side the camera looks.
            let edge = i.min(j).min(n - 1 - i).min(n - 1 - j);
            let weight = ((edge - 24) as f64 / 4.).clamp(0., 1.);
            let mut gain = 1.;
            if weight > 0. {
                let h = height(i, j);
                let mut above = |r: i64| {
                    let ring = [(-r, 0), (0, -r), (r, 0), (0, r), (-r, -r), (r, -r), (-r, r), (r, r)];
                    (h - ring.iter().map(|(a, b)| height(i + a, j + b)).sum::<f64>() / 8.) / (r as f64 * CELL_M)
                };
                gain = 1. + weight * ((1. + 2. * (above(1) + above(2))).clamp(0.4, 1.9) - 1.);
            }
            packed[c / 3] |= (((gain - 0.4) * 170.).round() as u32) << (8 * (c % 3));
        }
        for (i, v) in packed.iter().enumerate() {
            self.grid.cells[i / 4][i % 4] = *v as f32;
        }
        &self.grid
    }
}

/// CPU twin of `wind_exposure` in `shaders/wind.slang`: share of the mean wind at `pos`
/// (camera-relative ECEF, m).
pub fn exposure_at(field: &Exposure, pos: Vec3) -> f32 {
    let [a, b] = field.axes.map(Vec4::from_array);
    let q = glam::Vec2::new(a.truncate().dot(pos) + a.w, b.truncate().dot(pos) + b.w);
    let q = q.clamp(glam::Vec2::ZERO, glam::Vec2::splat(GRID as f32 - 1.0001));
    bilinear(q.as_dvec2(), |x, y| {
        let i = y * GRID + x;
        let three = field.cells[i / 12][i / 3 % 4] as u32;
        0.4 + f64::from(three >> (8 * (i % 3)) & 255) / 170.
    }) as f32
}

pub struct Heights {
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

/// Heights of 16 by 16 cells around a point, and the map from relative ECEF metres to cells.
struct Patch {
    rows: [[f32; 4]; 2],
    u: DVec3,
    v: DVec3,
    /// 0 at the edge of a cube face (the grids do not cross it), 1 inside.
    weight: f32,
    h: [f64; 256],
}

impl Heights {
    fn patch(&mut self, up: DVec3, level: u8, height_at: impl Fn(f64, f64) -> f64) -> Option<Patch> {
        let (key, f) = normal_to_key(up, level);
        // At cube seams fade to the mean before leaving the face.
        let edge = [key.i, key.j].into_iter().map(|v| v.min((1 << level) - 1 - v)).min().unwrap();
        if edge <= 8 {
            return None;
        }
        let at = |i: u32, j: u32| CellKey::new(key.face, level, key.i + i - 7, key.j + j - 7);
        let point = |k| {
            let (a, b) = geodetic_from_normal(key_center_normal(k));
            geodetic_to_ecef(a, b, 0.)
        };
        let p = point(key);
        let dx = point(at(8, 7)) - p;
        let dy = point(at(7, 8)) - p;
        let u = dy.cross(up) / dx.dot(dy.cross(up));
        let v = up.cross(dx) / dy.dot(up.cross(dx));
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
        let rows = [u.as_vec3().extend(2.5 + f.x as f32).to_array(), v.as_vec3().extend(2.5 + f.y as f32).to_array()];
        Some(Patch { rows, u, v, weight: ((edge - 8) as f32 / 4.).min(1.), h })
    }

    /// Shelter behind upwind ground within about 70 m (ADR 0075), as a share of the mean wind.
    pub fn field(&mut self, up: DVec3, wind: [f32; 2], height_at: impl Fn(f64, f64) -> f64) -> Shelter {
        let mut out = OPEN;
        let speed = wind[0].hypot(wind[1]);
        if speed < 0.01 {
            return out;
        }
        let Some(p) = self.patch(up, 19, height_at) else { return out };
        out[..2].copy_from_slice(&p.rows);
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        let from = -(east * wind[0] as f64 + up.cross(east) * wind[1] as f64) / speed as f64;
        let step = DVec2::new(p.u.dot(from), p.v.dot(from));
        let metres = step.abs().max_element().recip();
        let weight = p.weight * speed.min(1.);
        for i in 0..64 {
            let (x, y) = (4 + i % 8, 4 + i / 8);
            let z = p.h[16 * y + x];
            let mut grade = 0_f64;
            for distance in [1., 2., 3.9] {
                let run = metres * distance;
                let q = DVec2::new(x as f64, y as f64) + step * run;
                let rise = bilinear(q, |a, b| p.h[16 * b + a]) - z;
                grade = grade.max(rise / run);
            }
            out[2 + i / 4][i % 4] = 1. - weight * (1. - fraction(grade));
        }
        out
    }
}

pub fn local_speed(field: &Shelter, pos: Vec3) -> f32 {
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
    fn field_is_fixed_to_the_planet_and_the_clock() {
        let (lat, lon) = (0.71_f64, -1.952_f64);
        let at = |lat, lon| (geodetic_to_ecef(lat, lon, 1400.), stw_planet_shape::normal_from_geodetic(lat, lon));
        let now = Instant { time_s: 1.4e9, travel_m: [7.0e9, -4.2e9] };
        // Lattice coordinate of one plant, from two cameras 90 m apart.
        let plant = at(lat + 4e-6, lon - 6e-6).0;
        let coord = |cam: (DVec3, DVec3), t: Instant, k: usize| -> [f64; 2] {
            let r = field_rows(cam.0, cam.1, [5., -3.], &LEVEL_GROUND, t, t);
            let d = (plant - cam.0).as_vec3();
            std::array::from_fn(|c| {
                let along = Vec3::from_slice(&r[c][..3]).dot(d) / [74., 27., 9.][k];
                f64::from(r[2 + k][2 + c]) + f64::from(r[2 + k][c] + along)
            })
        };
        for k in 0..3 {
            let a = coord(at(lat, lon), now, k);
            let b = coord(at(lat + 1e-5, lon + 1e-5), now, k);
            for c in 0..2 {
                assert!((a[c] - b[c]).abs() < 2e-3, "octave {k}: {a:?} vs {b:?}");
            }
        }
        // A paused clock moves nothing; a running one carries the pattern downwind.
        let (cam, up) = at(lat, lon);
        let r = field_rows(cam, up, [5., -3.], &LEVEL_GROUND, now, now);
        assert_eq!(r[2..5], r[5..8]);
        assert_eq!(r[8][0], r[8][1]);
        let later = Instant { time_s: now.time_s + 1., travel_m: [now.travel_m[0] + 5., now.travel_m[1] - 3.] };
        let shift = coord((cam, up), later, 0)[0] - coord((cam, up), now, 0)[0];
        assert!((shift + 5. / 74.).abs() < 1e-3, "{shift}");
    }

    /// The camera walks over a whole parallel: a plant on either side keeps its lattice
    /// coordinate (audit-plants: the pattern used to jump 141 km at 41 N).
    #[test]
    fn crossing_a_parallel_keeps_the_pattern() {
        let lon = -1.953_f64;
        let edge = 41_f64.to_radians();
        let at = |lat| (geodetic_to_ecef(lat, lon, 1300.), stw_planet_shape::normal_from_geodetic(lat, lon));
        let now = Instant { time_s: 1.4e9, travel_m: [7.0e9, -4.2e9] };
        // `lattice` and `wind_map` of shaders/wind.slang.
        let coord = |cam: (DVec3, DVec3), plant: DVec3, k: usize| -> f64 {
            let r = field_rows(cam.0, cam.1, [5., -3.], &LEVEL_GROUND, now, now);
            let d = (plant - cam.0).as_vec3();
            let [x, y] = std::array::from_fn(|c| Vec3::from_slice(&r[c][..3]).dot(d));
            let over = if r[8][3] > 0. { y > r[8][3] } else { y <= r[8][3] };
            let (shift, ratio) = if over { (r[11][k], r[11][3]) } else { (0., 1.) };
            (f64::from(r[2 + k][2]) + f64::from(r[2 + k][0] + x * ratio / [74., 27., 9.][k]) + f64::from(shift)).rem_euclid(4096.)
        };
        for side in [-1., 1.] {
            let plant = at(edge + side * 2e-5).0; // about 130 m from the parallel
            for k in 0..3 {
                let a = coord(at(edge - 1e-6), plant, k);
                let b = coord(at(edge + 1e-6), plant, k);
                assert!((a - b).abs() < 5e-3, "side {side} octave {k}: {a} vs {b}");
            }
        }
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
    fn ridges_are_windier_than_hollows() {
        let up = stw_planet_shape::normal_from_geodetic(0.71, -1.95);
        let mut ridges = Ridges::default();
        let flat = ridges.exposure(up, |_, _| 1400.);
        assert_eq!(exposure_at(flat, Vec3::ZERO), 1.);
        let cone = |sign: f64| {
            move |lat: f64, lon: f64| {
                let d = ((lat.to_radians() - 0.71) * 6.37e6).hypot((lon.to_radians() + 1.95) * 4.83e6);
                1400. + sign * 0.3 * (600. - d).max(0.)
            }
        };
        let top = exposure_at(Ridges::default().exposure(up, cone(1.)), Vec3::ZERO);
        let bowl = exposure_at(Ridges::default().exposure(up, cone(-1.)), Vec3::ZERO);
        assert!(top > 1.4 && bowl < 0.6, "{top} {bowl}");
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
