//! Bench scene `ocean/glint-700km` (bench/scenes/ocean/glint-700km/scene.toml).
//!
//! Spherical Earth (R = 6,371 km), camera 700 km above the nadir point
//! (0, 0, R), looking straight down (-z), pinhole with 120 deg horizontal
//! field of view so the glint stays in view up to 60 deg sun zenith (the limb
//! is at 64.3 deg off nadir). Sun direction fixed in world space, zenith
//! `sun_zenith` at the nadir point, azimuth +x. Uniform synthetic wind: one
//! horizontal direction at the nadir point, projected onto each local tangent
//! plane. Output per pixel: surface-leaving glint radiance per unit solar
//! irradiance, L / E0 = brdf * cos(sun zenith local) (1/sr), atmosphere off.

use crate::brdf;
use crate::reference::{self, Slopes};

pub const EARTH_RADIUS_M: f64 = 6_371_000.0;
pub const ALTITUDE_M: f64 = 700_000.0;
pub const HFOV_DEG: f64 = 120.0;

/// One case of the scene. `wind_azimuth` is measured from the sun azimuth
/// (0 up-sun, 90 cross-sun, 45 diagonal), degrees.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub wind: f32,
    pub sun_zenith_deg: f64,
    pub wind_azimuth_deg: f64,
}

impl Case {
    pub fn all() -> Vec<Case> {
        let mut v = Vec::new();
        for &wind in &[2.0f32, 7.0, 12.0] {
            for &sun_zenith_deg in &[10.0, 30.0, 60.0] {
                for &wind_azimuth_deg in &[0.0, 90.0, 45.0] {
                    v.push(Case {
                        wind,
                        sun_zenith_deg,
                        wind_azimuth_deg,
                    });
                }
            }
        }
        v
    }
    pub fn sun(&self) -> [f64; 3] {
        let t = self.sun_zenith_deg.to_radians();
        [t.sin(), 0.0, t.cos()]
    }
    pub fn wind0(&self) -> [f64; 3] {
        let a = self.wind_azimuth_deg.to_radians();
        [a.cos(), a.sin(), 0.0]
    }
    /// Engine slope variances in the per-pixel wind frame (wind along local x).
    pub fn slopes(&self) -> [f32; 3] {
        brdf::slope_variance_total([self.wind, 0.0], 0.0)
    }
}

/// GPU uniform for `glint_scene.slang` (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SceneGpu {
    /// width, height, 0, 0
    pub dims: [u32; 4],
    /// camera distance from centre, c = |o|^2 - R^2 (f64 on CPU), tan(hfov/2), n_water
    pub cam: [f32; 4],
    /// sun direction (world), 0
    pub sun: [f32; 4],
    /// wind direction at nadir (world), 0
    pub wind0: [f32; 4],
    /// sigma2_up, sigma2_cross, 0, 0
    pub slopes: [f32; 4],
}

pub fn scene_gpu(case: &Case, width: u32, height: u32) -> SceneGpu {
    let d = EARTH_RADIUS_M + ALTITUDE_M;
    let c = ALTITUDE_M * (2.0 * EARTH_RADIUS_M + ALTITUDE_M);
    let s = case.slopes();
    let f = |v: [f64; 3]| [v[0] as f32, v[1] as f32, v[2] as f32, 0.0];
    SceneGpu {
        dims: [width, height, 0, 0],
        cam: [
            d as f32,
            c as f32,
            (HFOV_DEG / 2.0).to_radians().tan() as f32,
            brdf::N_SEAWATER,
        ],
        sun: f(case.sun()),
        wind0: f(case.wind0()),
        slopes: [s[0], s[1], 0.0, 0.0],
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Local geometry at image coordinate (x, y) in pixels (continuous, origin top-left):
/// returns (sun, view) in the local frame (x = projected wind, z = up), or None off-Earth.
pub fn local_geometry(
    case: &Case,
    width: u32,
    height: u32,
    x: f64,
    y: f64,
) -> Option<([f64; 3], [f64; 3])> {
    let th = (HFOV_DEG / 2.0).to_radians().tan();
    let dx = (x / width as f64 * 2.0 - 1.0) * th;
    let dy = -(y / height as f64 * 2.0 - 1.0) * th * height as f64 / width as f64;
    let d = norm([dx, dy, -1.0]);
    let oz = EARTH_RADIUS_M + ALTITUDE_M;
    let b = oz * d[2];
    let disc = b * b - ALTITUDE_M * (2.0 * EARTH_RADIUS_M + ALTITUDE_M);
    if disc <= 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    let p = [t * d[0], t * d[1], oz + t * d[2]];
    let up = norm(p);
    let w0 = case.wind0();
    let wx = norm([
        w0[0] - dot(w0, up) * up[0],
        w0[1] - dot(w0, up) * up[1],
        w0[2] - dot(w0, up) * up[2],
    ]);
    let wy = cross(up, wx);
    let to_local = |a: [f64; 3]| [dot(a, wx), dot(a, wy), dot(a, up)];
    Some((to_local(case.sun()), to_local([-d[0], -d[1], -d[2]])))
}

/// f64 reference: Cox-Munk formula (with Smith shadowing when `shadowing`)
/// averaged over `sub` x `sub` points of the pixel footprint.
pub fn reference_pixel(
    case: &Case,
    width: u32,
    height: u32,
    px: u32,
    py: u32,
    sub: u32,
    shadowing: bool,
) -> f64 {
    let s = Slopes::from_engine(case.slopes());
    let s = Slopes { dir: 0.0, ..s };
    let mut acc = 0.0;
    for j in 0..sub {
        for i in 0..sub {
            let x = px as f64 + (i as f64 + 0.5) / sub as f64;
            let y = py as f64 + (j as f64 + 0.5) / sub as f64;
            if let Some((l, v)) = local_geometry(case, width, height, x, y) {
                let (ts, ps) = reference::angles(l);
                let (tv, pv) = reference::angles(v);
                let rho = reference::rho_g(brdf::N_SEAWATER as f64, s, ts, ps, tv, pv, shadowing);
                acc += rho * ts.cos().max(0.0) / std::f64::consts::PI;
            }
        }
    }
    acc / (sub * sub) as f64
}

/// Engine path on the CPU (f32 BRDF at the pixel centre), for debugging the GPU image.
pub fn engine_pixel_cpu(case: &Case, width: u32, height: u32, px: u32, py: u32) -> f32 {
    match local_geometry(case, width, height, px as f64 + 0.5, py as f64 + 0.5) {
        None => 0.0,
        Some((l, v)) => {
            let f = |a: [f64; 3]| [a[0] as f32, a[1] as f32, a[2] as f32];
            let (l, v) = (f(l), f(v));
            brdf::water_brdf_glint(brdf::N_SEAWATER, case.slopes(), l, v) * l[2].max(0.0)
        }
    }
}

/// Error statistics of an engine image against the reference over glint
/// pixels (reference >= `threshold` x the image's reference peak).
#[derive(Clone, Copy, Debug, Default)]
pub struct ErrStats {
    pub glint_px: usize,
    pub mean_rel: f64,
    pub p95_rel: f64,
    pub max_rel: f64,
    pub peak: f64,
}

pub fn err_stats(engine: &[f32], reference: &[f64], threshold: f64) -> ErrStats {
    let peak = reference.iter().cloned().fold(0.0, f64::max);
    let mut rel: Vec<f64> = engine
        .iter()
        .zip(reference)
        .filter(|(_, r)| **r >= threshold * peak && **r > 0.0)
        .map(|(e, r)| ((*e as f64 - r) / r).abs())
        .collect();
    if rel.is_empty() {
        return ErrStats {
            peak,
            ..Default::default()
        };
    }
    rel.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = rel.len();
    ErrStats {
        glint_px: n,
        mean_rel: rel.iter().sum::<f64>() / n as f64,
        p95_rel: rel[((n as f64 * 0.95) as usize).min(n - 1)],
        max_rel: rel[n - 1],
        peak,
    }
}

/// Reference image (multi-threaded over rows).
pub fn reference_image(
    case: &Case,
    width: u32,
    height: u32,
    sub: u32,
    shadowing: bool,
) -> Vec<f64> {
    let mut out = vec![0.0; (width * height) as usize];
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let rows_per = (height as usize).div_ceil(threads);
    std::thread::scope(|sc| {
        for (ci, chunk) in out.chunks_mut(rows_per * width as usize).enumerate() {
            sc.spawn(move || {
                for (k, v) in chunk.iter_mut().enumerate() {
                    let idx = ci * rows_per * width as usize + k;
                    let (px, py) = ((idx % width as usize) as u32, (idx / width as usize) as u32);
                    *v = reference_pixel(case, width, height, px, py, sub, shadowing);
                }
            });
        }
    });
    out
}
