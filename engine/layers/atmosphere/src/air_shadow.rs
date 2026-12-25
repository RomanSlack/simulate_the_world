//! Shaded air (atmosphere, ADR 0305): the light missing from the haze where a cloud or a
//! mountain stands between the air and the sun. CPU (f64) reference of `atmosphere.air_shadow`
//! (shaders/air_shadow.slang) and the CPU half of its terrain input (`TerrainShade`).
//!
//! The clear-air integral ([`crate::model::aerial_perspective`]) lights every point of a view
//! ray. With V(x) the visible share of the sun at x, the true single scattering is that
//! integral minus the *deficit*, the same integrand times (1 - V). Multiple scattering is
//! left alone: it arrives from the whole sky and the ground around, most of it sunlit.
//! No shadow gives a deficit of exactly zero.

use rayon::prelude::*;

use crate::model::{Luts, Model, Rgb, dot, rayleigh_phase};

/// Angular radius of the sun (rad), mean.
pub const SUN_RADIUS: f64 = 0.004_65;
/// Distance of slice boundary k in units of the range: (k / 32)^2, as the froxels
/// (`AP_SLICES` in shaders/atmosphere_frame.slang).
pub fn slice_m(k: usize) -> f64 {
    crate::sky_pass::AP_RANGE_M * (k as f64 / crate::sky_pass::AP_SIZE as f64).powi(2)
}

/// Light that one piece [t0, t1] (m) of a view ray sends to the eye, per unit
/// top-of-atmosphere irradiance.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub t0: f64,
    pub t1: f64,
    /// Sunlight scattered once by air (phase applied).
    pub ray: Rgb,
    /// Sunlight scattered once by aerosol, without its phase.
    pub mie: Rgb,
    /// Light scattered before (shadow does not remove it).
    pub ms: Rgb,
}

/// The view ray cut at `bounds` (m, ascending), the integrand of
/// [`crate::model::aerial_perspective`]. `sub` midpoint samples per piece.
pub fn pieces(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], bounds: &[f64], sub: usize) -> Vec<Piece> {
    let ph_r = rayleigh_phase(dot(view, sun));
    let mut thr = [1.0; 3];
    bounds
        .windows(2)
        .map(|b| {
            let mut p = Piece { t0: b[0], t1: b[1], ray: [0.0; 3], mie: [0.0; 3], ms: [0.0; 3] };
            let dt = (b[1] - b[0]) / sub as f64;
            for s in 0..sub {
                let t = b[0] + (s as f64 + 0.5) * dt;
                let x = [pos[0] + view[0] * t, pos[1] + view[1] * t, pos[2] + view[2] * t];
                let r = dot(x, x).sqrt();
                let rp = r.max(m.bottom);
                let med = m.medium(rp - m.bottom);
                let ts = luts.sun_transmittance_dm(m, rp, dot(x, sun) / r);
                let ms = luts.multiscatter(m, rp, dot(x, sun) / r);
                for c in 0..3 {
                    let ext = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
                    let st = (-ext * dt).exp();
                    let w = thr[c] * (1.0 - st) / ext;
                    p.ray[c] += w * ts[c] * med.sca_ray[c] * ph_r;
                    p.mie[c] += w * ts[c] * med.sca_mie[c];
                    p.ms[c] += w * ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * med.sca_mie[c]);
                    thr[c] *= st;
                }
            }
            p
        })
        .collect()
}

/// Deficit up to the end of each piece (aerosol phase `ph_m` applied): the sum of the
/// single scattering times (1 - mean V of `sub` midpoints of the piece). What the shader
/// stores per froxel slice.
pub fn deficit(p: &[Piece], ph_m: Rgb, sub: usize, vis: impl Fn(f64) -> f64) -> Vec<Rgb> {
    let mut d = [0.0; 3];
    p.iter()
        .map(|p| {
            let dt = (p.t1 - p.t0) / sub as f64;
            let shade = 1.0 - (0..sub).map(|s| vis(p.t0 + (s as f64 + 0.5) * dt)).sum::<f64>() / sub as f64;
            for c in 0..3 {
                d[c] += shade * (p.ray[c] + ph_m[c] * p.mie[c]);
            }
            d
        })
        .collect()
}

/// Heights around a centre on a north-up grid (row 0 south, column 0 west), metres above
/// the ellipsoid: the input of [`TerrainShade::sweep`].
#[derive(Clone, Debug)]
pub struct HeightGrid {
    pub n: usize,
    pub texel_m: f64,
    pub h: Vec<f32>,
}

impl HeightGrid {
    /// Bilinear height at (east, north) metres from the centre, clamped at the border.
    pub fn at(&self, e: f64, n: f64) -> f64 {
        let k = self.n as f64;
        let x = (e / self.texel_m + 0.5 * k - 0.5).clamp(0.0, k - 1.001);
        let y = (n / self.texel_m + 0.5 * k - 0.5).clamp(0.0, k - 1.001);
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f64, y - j as f64);
        let g = |i: usize, j: usize| self.h[j * self.n + i] as f64;
        (g(i, j) * (1.0 - fx) + g(i + 1, j) * fx) * (1.0 - fy) + (g(i, j + 1) * (1.0 - fx) + g(i + 1, j + 1) * fx) * fy
    }
}

/// Top of the terrain's shadow over the ground: air below `top` cannot see the sun's
/// centre. A square grid turned so that +u points to the sun; `n` texels a side.
#[derive(Clone, Debug)]
pub struct TerrainShade {
    /// (m above the ellipsoid, km along the ground to what casts the shadow), row v.
    pub t: Vec<[f32; 2]>,
}

impl TerrainShade {
    /// `sun_h`: unit (east, north) towards the sun, `sun_el` its elevation at the centre (rad),
    /// `r` the radius of the Earth (m). One pass per row from the sunward end: the
    /// shadow top falls by the slope of the sunlight until ground stands above it. The slope
    /// follows the curvature (the sun stands s / r higher s metres nearer to it).
    pub fn sweep(g: &HeightGrid, sun_h: [f64; 2], sun_el: f64, r: f64) -> Self {
        let n = g.n;
        let mut t = vec![[0.0f32; 2]; n * n];
        t.par_chunks_exact_mut(n).enumerate().for_each(|(j, row)| {
            let v = (j as f64 + 0.5 - 0.5 * n as f64) * g.texel_m;
            let mut top = (f64::NEG_INFINITY, 0.0);
            for i in (0..n).rev() {
                let u = (i as f64 + 0.5 - 0.5 * n as f64) * g.texel_m;
                let h = g.at(u * sun_h[0] - v * sun_h[1], u * sun_h[1] + v * sun_h[0]);
                top = (top.0 - g.texel_m * (sun_el + (u + 0.5 * g.texel_m) / r).tan(), top.1 + g.texel_m * 1e-3);
                if h >= top.0 {
                    top = (h, 0.0);
                }
                row[i] = [top.0 as f32, top.1 as f32];
            }
        });
        Self { t }
    }
}

/// Visible share of the sun's disc at height `z` (m) over a point whose shadow top is `top`
/// (m), cast from `dist_km`. Half width of the edge: the sun's radius at that distance,
/// plus what one texel of the grid leaves open. Linear, as in the shader.
pub fn terrain_visibility(z: f64, top: f64, dist_km: f64, texel_m: f64, sun_el: f64) -> f64 {
    let w = dist_km * 1e3 * SUN_RADIUS + 0.5 * texel_m * sun_el.tan().abs() + 5.0;
    (0.5 + 0.5 * (z - top) / w).clamp(0.0, 1.0)
}
