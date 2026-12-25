//! CPU (f64) version of the atmosphere model: the numerical reference for the GPU LUTs
//! (`atmosphere.transmittance_err`), CPU builders for the same LUTs, and a LUT-based sky
//! ray march used for the reference comparison and gallery renders. Mirrors
//! shaders/atmosphere.slang; units are metres.

use crate::params::{AtmosphereParams, DEFAULT_GROUND_ALBEDO, FORWARD_PEAK_DEG, PROFILE_NODES, PROFILE_STEP_KM};
use std::f64::consts::PI;

/// Linear Rec.709.
pub type Rgb = [f64; 3];
/// One value per band ([`AtmosphereParams::wavelengths_nm`]).
pub type Bands = [f64; 4];

/// f64 copy of the parameters in metres.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub bottom: f64,
    pub top: f64,
    pub ground_alt: f64,
    pub ray_sca: Bands,
    pub mie_sca: Bands,
    pub mie_ext: Bands,
    pub mie_g: f64,
    pub mie_table: Option<&'static crate::params::MiePhaseTable>,
    pub oz_abs: Bands,
    /// Density table ([`AtmosphereParams::density_nodes`]): per node at k km above the
    /// ground, ln Rayleigh density, ln aerosol density, ozone density.
    pub profile: [[f64; 3]; PROFILE_NODES],
    /// Regional mean ground albedo (per frame, not a LUT input; ADR 0016): weights the
    /// albedo term of the multiple-scattering LUT and lights rays that hit the ground.
    pub albedo: Rgb,
    /// Whether rays that hit the ground add the sunlit Lambertian ground (off when the
    /// caller adds the surface itself, e.g. `ocean-toa`).
    pub ground_hit: bool,
    /// Aerosol forward-peak fraction (delta-M truncation, atmosphere-0009).
    pub fwd: Bands,
    /// Rows r, g, b of the bands to linear Rec.709 matrix.
    pub to_rgb: [Bands; 3],
}

/// Scattering and extinction at one point.
#[derive(Clone, Copy, Debug)]
pub struct Medium {
    pub sca_ray: Bands,
    pub sca_mie: Bands,
    pub extinction: Bands,
}

impl Model {
    pub fn new(p: &AtmosphereParams) -> Self {
        Self {
            bottom: p.bottom_radius_m as f64,
            top: p.top_radius_m(),
            ground_alt: p.ground_altitude_m as f64,
            ray_sca: p.rayleigh_scattering.map(f64::from),
            mie_sca: p.mie_scattering.map(f64::from),
            mie_ext: p.mie_extinction.map(f64::from),
            mie_g: p.mie_g as f64,
            mie_table: p.mie_phase_table,
            oz_abs: p.ozone_absorption.map(f64::from),
            profile: p.density_nodes().map(|n| [n[0] as f64, n[1] as f64, n[2] as f64]),
            albedo: DEFAULT_GROUND_ALBEDO.map(f64::from),
            ground_hit: true,
            fwd: p.mie_forward_fraction().map(f64::from),
            to_rgb: p.to_rgb.map(|r| r.map(f64::from)),
        }
    }

    /// Scattered light per unit top-of-atmosphere irradiance, bands to linear Rec.709 (as
    /// `scattered_to_rgb` in shaders/atmosphere.slang).
    pub fn scattered_to_rgb(&self, l: Bands) -> Rgb {
        scattered_to_rgb(&self.to_rgb, l)
    }

    /// Transmittance of a beam or of the air in front of a surface, bands to linear Rec.709:
    /// exact for a white surface in unattenuated sunlight (as `beam_to_rgb` in
    /// shaders/atmosphere.slang).
    pub fn beam_to_rgb(&self, t: Bands) -> Rgb {
        self.to_rgb.map(|r| ((r[0] * t[0] + r[1] * t[1] + r[2] * t[2] + r[3] * t[3]) / r.iter().sum::<f64>()).max(0.0))
    }

    /// The smoothest four-band spectrum whose beam colour is `rgb` ([`rgb_to_bands`]).
    pub fn rgb_to_bands(&self, rgb: Rgb) -> Bands {
        rgb_to_bands(&self.to_rgb, rgb)
    }

    /// Relative densities (Rayleigh, aerosol, ozone) at height `h` (m) above the local
    /// ground: the density table, linear between its nodes (in ln density for Rayleigh and
    /// aerosol), clamped at its ends. As `medium_densities` in shaders/atmosphere.slang.
    pub fn densities(&self, h: f64) -> [f64; 3] {
        let x = (h * 1e-3 / PROFILE_STEP_KM).clamp(0.0, (PROFILE_NODES - 1) as f64);
        let i = (x.floor() as usize).min(PROFILE_NODES - 2);
        let f = x - i as f64;
        let v = |c: usize| self.profile[i][c] * (1.0 - f) + self.profile[i + 1][c] * f;
        [v(0).exp(), v(1).exp(), v(2)]
    }

    /// Medium at height `h` above the local ground.
    pub fn medium(&self, h: f64) -> Medium {
        let [d_ray, d_mie, d_oz] = self.densities(h);
        let mut m = Medium { sca_ray: [0.0; 4], sca_mie: [0.0; 4], extinction: [0.0; 4] };
        for c in 0..4 {
            m.sca_ray[c] = self.ray_sca[c] * d_ray;
            m.sca_mie[c] = self.mie_sca[c] * d_mie;
            m.extinction[c] = self.ray_sca[c] * d_ray + self.mie_ext[c] * d_mie + self.oz_abs[c] * d_oz;
        }
        m
    }

    pub fn distance_to_top(&self, r: f64, mu: f64) -> f64 {
        let disc = r * r * (mu * mu - 1.0) + self.top * self.top;
        (-r * mu + disc.max(0.0).sqrt()).max(0.0)
    }

    /// Distance to the ground, or `None` when the ray misses it.
    pub fn distance_to_ground(&self, r: f64, mu: f64) -> Option<f64> {
        let disc = r * r * (mu * mu - 1.0) + self.bottom * self.bottom;
        if mu >= 0.0 || disc < 0.0 {
            None
        } else {
            Some((-r * mu - disc.sqrt()).max(0.0))
        }
    }

    /// Optical depth along (r, mu) over [0, dist], composite Simpson rule with `steps`
    /// intervals (rounded up to even).
    pub fn optical_depth(&self, r: f64, mu: f64, dist: f64, steps: usize) -> Bands {
        self.tau(self.columns(r, mu, dist, steps))
    }

    /// Optical depth per band of a path with these columns ([`Model::columns`]).
    pub fn tau(&self, col: [f64; 3]) -> Bands {
        [0, 1, 2, 3].map(|c| self.ray_sca[c] * col[0] + self.mie_ext[c] * col[1] + self.oz_abs[c] * col[2])
    }

    /// Columns (m x relative density) of Rayleigh, aerosol and ozone along (r, mu) over
    /// [0, dist], composite Simpson rule with `steps` intervals (rounded up to even).
    pub fn columns(&self, r: f64, mu: f64, dist: f64, steps: usize) -> [f64; 3] {
        let n = steps.max(2).next_multiple_of(2);
        let dt = dist / n as f64;
        let mut col = [0.0; 3];
        for i in 0..=n {
            let t = dt * i as f64;
            let ri = (r * r + t * t + 2.0 * r * mu * t).sqrt();
            let w = if i == 0 || i == n {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            };
            let d = self.densities(ri - self.bottom);
            for c in 0..3 {
                col[c] += w * d[c];
            }
        }
        col.map(|x| x * dt / 3.0)
    }

    /// Transmittance from radius `r` along `mu` to the top of the atmosphere (the LUT's
    /// quantity; only meaningful for rays that do not hit the ground).
    pub fn transmittance_to_top(&self, r: f64, mu: f64, steps: usize) -> Bands {
        let d = self.distance_to_top(r, mu);
        self.optical_depth(r, mu, d, steps).map(|t| (-t).exp())
    }
}

/// Transmittance from `pos` (metres, relative to the sphere centre) along `dir` until the
/// ray leaves the atmosphere or hits the ground, numerically integrated (10,000 Simpson
/// intervals), in linear Rec.709. Spec contract: CPU, for exposure and tests.
pub fn transmittance(pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    let m = Model::new(p);
    m.beam_to_rgb(transmittance_bands(&m, pos, dir)).map(|t| t as f32)
}

/// [`transmittance`] per band.
pub fn transmittance_bands(m: &Model, pos: [f64; 3], dir: [f64; 3]) -> Bands {
    let (r0, mu0) = r_mu(pos, dir);
    let (r, mu) = if r0 > m.top {
        // Outside: start at the entry point, if the ray enters at all.
        let disc = r0 * r0 * (mu0 * mu0 - 1.0) + m.top * m.top;
        if mu0 >= 0.0 || disc < 0.0 {
            return [1.0; 4];
        }
        let t = -r0 * mu0 - disc.sqrt();
        let l = dot(dir, dir).sqrt();
        let e = [0, 1, 2].map(|i| pos[i] + dir[i] / l * t);
        r_mu(e, dir)
    } else {
        (r0, mu0)
    };
    let d = m.distance_to_ground(r, mu).unwrap_or_else(|| m.distance_to_top(r, mu));
    m.optical_depth(r, mu, d, 10_000).map(|t| (-t).exp())
}

/// Direct sun irradiance (on a surface facing the sun) reaching `pos`: top-of-atmosphere solar
/// irradiance per channel (from `celestial`) times the band-integrated transmittance towards
/// the sun ([`sun_band_transmittance`]), zero when the ground blocks the sun.
pub fn sun_irradiance_at(pos: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams) -> [f32; 3] {
    irradiance(&Model::new(p), pos, sun_dir, solar_toa, p)
}

fn irradiance(m: &Model, pos: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams) -> [f32; 3] {
    let (r, mu) = r_mu(pos, sun_dir);
    if r <= m.top && m.distance_to_ground(r, mu).is_some() {
        return [0.0; 3];
    }
    // STW_SUN_MONO=1: the four-band transmittance the GPU uses (A/B for atmosphere-0016)
    if std::env::var_os("STW_SUN_MONO").is_some() {
        let t = transmittance(pos, sun_dir, p);
        return [t[0] * solar_toa[0], t[1] * solar_toa[1], t[2] * solar_toa[2]];
    }
    let t = band_transmittance(m, pos, sun_dir, p);
    gamut_floor([t[0] * solar_toa[0], t[1] * solar_toa[1], t[2] * solar_toa[2]])
}

/// Direct sun irradiance (as [`sun_irradiance_at`]) at `n` heights `step_m` apart above the
/// atmosphere's ground along the local vertical `up` (unit), the first 1 m above it
/// (atmosphere-0017): a per-frame table for lighting surfaces by their own altitude instead
/// of the valley floor's.
pub fn sun_by_height(up: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams, step_m: f64, n: usize) -> Vec<[f32; 3]> {
    use rayon::prelude::*;
    // The density nodes and integrated forward peak are shared at every height.
    let m = Model::new(p);
    let r0 = p.bottom_radius_m as f64 + 1.0;
    (0..n).into_par_iter()
        .map(|i| {
            let r = r0 + step_m * i as f64;
            irradiance(&m, [up[0] * r, up[1] * r, up[2] * r], sun_dir, solar_toa, p)
        })
        .collect()
}

/// [`sun_by_height`] through sunset (time-slider-0006, ADR 0108): the true sun at each height,
/// not lifted, times the share of its disc still above that height's own horizon. The disc's
/// centre sets at a geometric elevation of -(horizontal refraction + 1.08 x the geometric dip)
/// (refraction coefficient 0.13 along the dip arc): -0.5 deg on the 1.3 km valley floor, -2.0
/// deg on a crest 2 km above it. The path runs to the middle of the visible part of the disc.
/// From 0.5 deg up it is `sun_by_height` exactly.
pub fn sunset_by_height(up: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams, step_m: f64, n: usize) -> Vec<[f32; 3]> {
    use rayon::prelude::*;
    const R_SUN: f64 = 0.2667;
    let (_, mu0) = r_mu(up, sun_dir);
    let el = mu0.clamp(-1.0, 1.0).asin().to_degrees();
    if el >= 0.5 {
        return sun_by_height(up, sun_dir, solar_toa, p, step_m, n);
    }
    let m = Model::new(p);
    let ground = p.ground_altitude_m as f64;
    (0..n)
        .into_par_iter()
        .map(|i| {
            let h = 1.0 + step_m * i as f64;
            let r = m.bottom + h;
            let dip = (m.bottom / r).acos().to_degrees();
            let horizontal = 0.565 * (-ground / 8400.0).exp();
            let set = -(horizontal + 1.08 * dip);
            let x = el - set;
            let u = (x / R_SUN).clamp(-1.0, 1.0);
            let share = 0.5 + (u * (1.0 - u * u).sqrt() + u.asin()) / std::f64::consts::PI;
            if share <= 0.0 {
                return [0.0; 3];
            }
            let visible = if x < R_SUN { 0.5 * (x + R_SUN) } else { x };
            let el_c = set + visible;
            // refraction from the horizon's value (the ray then grazes the sphere) to the usual one at 0.5 deg
            let t = (visible / (0.5 - set)).clamp(0.0, 1.0);
            let bend = (horizontal + 0.08 * dip) * (1.0 - t) + refraction_deg(el_c.max(-1.0), h + ground) * t;
            let path = (el_c + bend).max(-dip + 1e-4).to_radians().sin();
            let b = band_transmittance_path(&m, p, r, path);
            gamut_floor([b[0] * solar_toa[0], b[1] * solar_toa[1], b[2] * solar_toa[2]]).map(|e| e * share as f32)
        })
        .collect()
}

/// Smallest channel of the sun as a share of its luminance (see [`gamut_floor`]).
pub const SUN_GAMUT_FLOOR: f32 = 0.02;

/// A grazing beam lies outside the Rec.709 gamut (libRadtran's own b/g reaches -0.13 at
/// 0.5 deg). The renderer's light cannot be negative or near zero in a channel: lighting
/// normalises the sky by the sun per channel (apps/stw `Lighting::new`), and a 0 blue sun made
/// the F3 frame black with a white sky. Desaturate towards the luminance Y (Rec.709) until the
/// smallest channel is `SUN_GAMUT_FLOOR` Y: hue and luminance kept, chroma reduced (r/g 3.54
/// -> 3.40 at 1 deg, 1.3 km). A no-op for in-gamut light with every channel above the floor.
pub fn gamut_floor(e: [f32; 3]) -> [f32; 3] {
    let y = 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
    let lo = e[0].min(e[1]).min(e[2]);
    let f = SUN_GAMUT_FLOOR * y;
    if y <= 0.0 || lo >= f {
        return e.map(|x| x.max(0.0));
    }
    let s = (y - f) / (y - lo);
    e.map(|x| y + s * (x - y))
}

/// [`sun_irradiance_at`] with the transmittance of the four bands (the GPU LUT's quantity,
/// `sun_radiance` in shaders/atmosphere_frame.slang): for checking the GPU path.
pub fn sun_irradiance_bands_at(pos: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams) -> [f32; 3] {
    let t = transmittance(pos, sun_dir, p);
    let m = Model::new(p);
    let (r, mu) = r_mu(pos, sun_dir);
    if r <= m.top && m.distance_to_ground(r, mu).is_some() {
        return [0.0; 3];
    }
    gamut_floor([t[0] * solar_toa[0], t[1] * solar_toa[1], t[2] * solar_toa[2]])
}

/// [`Model::scattered_to_rgb`] for the matrix alone.
pub fn scattered_to_rgb(to_rgb: &[Bands; 3], l: Bands) -> Rgb {
    to_rgb.map(|r| (r[0] * l[0] + r[1] * l[1] + r[2] * l[2] + r[3] * l[3]).max(0.0))
}

/// The smoothest four-band spectrum (least squared slope over wavelength) that `beam_to_rgb`
/// turns back into `rgb`: greys stay grey. For colours that enter the atmosphere's own light
/// transport, the regional ground albedo and a second light's colour. Closed form: the
/// matrix leaves one free direction `n`, and the slope picks the point along it.
pub fn rgb_to_bands(to_rgb: &[Bands; 3], rgb: Rgb) -> Bands {
    // One solution without the last band (Cramer's rule on the row-normalised matrix), and
    // the direction the matrix does not see.
    let row = to_rgb.map(|r| r.map(|x| x / r.iter().sum::<f64>()));
    let det = |a: Rgb, b: Rgb, c: Rgb| dot(a, [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]]);
    let col = |k: usize| [row[0][k], row[1][k], row[2][k]];
    let solve = |b: Rgb| [det(b, col(1), col(2)), det(col(0), b, col(2)), det(col(0), col(1), b)].map(|x| x / det(col(0), col(1), col(2)));
    let ([x0, x1, x2], [n0, n1, n2]) = (solve(rgb), solve(col(3)));
    let (x, n) = ([x0, x1, x2, 0.0], [-n0, -n1, -n2, 1.0]);
    // Slopes between neighbouring bands, weighted by 1 / sqrt(nm between them).
    let slope = |v: Bands| [(v[1] - v[0]) / 60f64.sqrt(), (v[2] - v[1]) / 100f64.sqrt(), (v[3] - v[2]) / 20f64.sqrt()];
    let (sx, sn) = (slope(x), slope(n));
    let t = -dot(sx, sn) / dot(sn, sn);
    [0, 1, 2, 3].map(|i| x[i] + t * n[i])
}

/// Astronomical refraction (deg) of a body at geometric elevation `el_deg`, Saemundsson (1986)
/// inverted to geometric elevation (Meeus 16.4 with the apparent-from-true form), scaled by the
/// pressure at height `h_m` above sea level (exp(-h / 8.4 km)) at 10 C. Zero below -1 deg.
pub fn refraction_deg(el_deg: f64, h_m: f64) -> f64 {
    if el_deg < -1.0 {
        return 0.0;
    }
    let r_arcmin = 1.02 / (el_deg + 10.3 / (el_deg + 5.11)).to_radians().tan();
    r_arcmin / 60.0 * (-h_m / 8400.0).exp()
}

/// Transmittance from `pos` towards `dir` over the whole spectrum (atmosphere-0016): the four
/// bands of the GPU follow it within 3% down to 2 deg, not below. Here the path's Rayleigh, aerosol and absorber columns are taken once, spread over
/// 380 to 780 nm with their spectral shapes (Rayleigh: Bodhaine 1999; aerosol: the parameters'
/// Angstrom exponent between the first and last band; absorbers: Bogumil 2003 O3 and NO2, split
/// so the parameters' absorption matches at the second and last band), and each channel's transmittance is the
/// Kurucz-solar x CIE-to-Rec.709 weighted mean of exp(-tau). The path follows the refracted
/// (apparent) elevation as a straight ray ([`refraction_deg`]); the lighting direction itself
/// stays celestial's geometric one.
pub fn sun_band_transmittance(pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    band_transmittance(&Model::new(p), pos, dir, p)
}

fn band_transmittance(m: &Model, pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    let (r0, mu0) = r_mu(pos, dir);
    if r0 > m.top {
        return transmittance(pos, dir, p); // from space: the four bands (not the low-sun case)
    }
    let el = mu0.clamp(-1.0, 1.0).asin();
    let h_sea = r0 - m.bottom + p.ground_altitude_m as f64;
    let mu = (el + refraction_deg(el.to_degrees(), h_sea).to_radians()).sin();
    band_transmittance_path(m, p, r0, mu)
}

/// [`band_transmittance`] along the straight path (r0, mu) (refraction already in `mu`).
fn band_transmittance_path(m: &Model, p: &AtmosphereParams, r0: f64, mu: f64) -> [f32; 3] {
    use crate::sun_band_table::{BAND_NM, BAND_NO2, BAND_OZ, BAND_RAY, BAND_W};
    let d = m.distance_to_ground(r0, mu).unwrap_or_else(|| m.distance_to_top(r0, mu));
    // columns (density integrals, m) of Rayleigh, aerosol and absorber along the path
    let n = 4000usize;
    let dt = d / n as f64;
    let mut col = [0.0f64; 3];
    for i in 0..=n {
        let t = dt * i as f64;
        let ri = (r0 * r0 + t * t + 2.0 * r0 * mu * t).sqrt();
        let w = if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
        let dn = m.densities(ri - m.bottom);
        for c in 0..3 {
            col[c] += w * dn[c];
        }
    }
    let col = col.map(|x| x * dt / 3.0);
    let wl = p.wavelengths_nm.map(f64::from);
    let at = |nm: f64| BAND_NM.iter().position(|&w| w == nm).expect("a band on the 5 nm grid");
    let (k1, k3) = (at(wl[1]), at(wl[3]));
    let alpha = (m.mie_ext[3] / m.mie_ext[0].max(1e-30)).max(1e-9).ln() / (wl[0] / wl[3]).ln();
    // absorber split: a_oz BAND_OZ + a_no2 BAND_NO2 = oz_abs at the second and the last band
    let det = BAND_OZ[k1] * BAND_NO2[k3] - BAND_NO2[k1] * BAND_OZ[k3];
    let (a_oz, a_no2) = ((m.oz_abs[1] * BAND_NO2[k3] - m.oz_abs[3] * BAND_NO2[k1]) / det, (m.oz_abs[3] * BAND_OZ[k1] - m.oz_abs[1] * BAND_OZ[k3]) / det);
    let (a_oz, a_no2) = (a_oz.max(0.0), a_no2.max(0.0));
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for k in 0..BAND_NM.len() {
            let l = BAND_NM[k];
            let tau = m.ray_sca[1] / BAND_RAY[k1] * BAND_RAY[k] * col[0]
                + m.mie_ext[1] * (wl[1] / l).powf(alpha) * col[1]
                + (a_oz * BAND_OZ[k] + a_no2 * BAND_NO2[k]) * col[2];
            num += BAND_W[c][k] * (-tau).exp();
            den += BAND_W[c][k];
        }
        // may be negative at grazing sun (out of gamut): sun_irradiance_at maps it (gamut_floor)
        out[c] = (num / den) as f32;
    }
    out
}

fn r_mu(pos: [f64; 3], dir: [f64; 3]) -> (f64, f64) {
    let r = dot(pos, pos).sqrt();
    let l = dot(dir, dir).sqrt();
    (r, dot(pos, dir) / (r * l))
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// ---------------------------------------------------------------- LUT mapping

pub fn texel_from_unit(x: f64, n: f64) -> f64 {
    0.5 / n + x * (1.0 - 1.0 / n)
}

pub fn unit_from_texel(u: f64, n: f64) -> f64 {
    (u - 0.5 / n) / (1.0 - 1.0 / n)
}

impl Model {
    /// Bruneton 2017 transmittance LUT coordinates of (r, mu), for a `w` x `h` texture.
    pub fn transmittance_uv(&self, r: f64, mu: f64, w: f64, h: f64) -> (f64, f64) {
        let hh = (self.top * self.top - self.bottom * self.bottom).sqrt();
        let rho = (r * r - self.bottom * self.bottom).max(0.0).sqrt();
        let d = self.distance_to_top(r, mu);
        let d_min = self.top - r;
        let d_max = rho + hh;
        let x_mu = (d - d_min) / (d_max - d_min).max(1e-3);
        (texel_from_unit(x_mu, w), texel_from_unit(rho / hh, h))
    }

    pub fn transmittance_r_mu(&self, u: f64, v: f64, w: f64, h: f64) -> (f64, f64) {
        let hh = (self.top * self.top - self.bottom * self.bottom).sqrt();
        let rho = hh * unit_from_texel(v, h);
        let r = (rho * rho + self.bottom * self.bottom).sqrt();
        let d_min = self.top - r;
        let d_max = rho + hh;
        let d = d_min + unit_from_texel(u, w) * (d_max - d_min);
        let mu = if d == 0.0 { 1.0 } else { (hh * hh - rho * rho - d * d) / (2.0 * r * d) };
        (r, mu.clamp(-1.0, 1.0))
    }

    pub fn multiscatter_uv(&self, r: f64, mu_s: f64, w: f64, h: f64) -> (f64, f64) {
        let x = ms_unit_from_mu(mu_s);
        let y = ((r - self.bottom) / (self.top - self.bottom)).clamp(0.0, 1.0);
        (texel_from_unit(x, w), texel_from_unit(y, h))
    }
}

/// A 2D RGBA float table with clamp-to-edge bilinear sampling (texel centres at
/// (i + 0.5) / w), the same addressing as a GPU texture.
#[derive(Clone, Debug)]
pub struct Lut2 {
    pub width: usize,
    pub height: usize,
    pub data: Vec<[f32; 4]>,
}

impl Lut2 {
    pub fn sample(&self, u: f64, v: f64) -> Bands {
        let x = (u * self.width as f64 - 0.5).clamp(0.0, (self.width - 1) as f64);
        let y = (v * self.height as f64 - 0.5).clamp(0.0, (self.height - 1) as f64);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let t = |xx: usize, yy: usize| self.data[yy * self.width + xx];
        let mut out = [0.0; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let a = t(x0, y0)[c] as f64 * (1.0 - fx) + t(x1, y0)[c] as f64 * fx;
            let b = t(x0, y1)[c] as f64 * (1.0 - fx) + t(x1, y1)[c] as f64 * fx;
            *o = a * (1.0 - fy) + b * fy;
        }
        out
    }
}

/// Multiple-scattering LUT axis: cos sun zenith from the unit coordinate. Quadratic about
/// the horizon (mu = t |t|, t = 2x - 1), so the texels crowd where the multiply scattered
/// light falls by orders of magnitude as the sun sets (atmosphere-0009: with the linear
/// axis the 32 texels were 3.7 deg apart and linear interpolation made the -4 deg sky
/// 35% too bright).
pub fn ms_mu_from_unit(x: f64) -> f64 {
    let t = 2.0 * x - 1.0;
    t * t.abs()
}

/// Inverse of [`ms_mu_from_unit`], clamped to [0, 1].
pub fn ms_unit_from_mu(mu_s: f64) -> f64 {
    let m = mu_s.clamp(-1.0, 1.0);
    0.5 + 0.5 * m.signum() * m.abs().sqrt()
}

/// The LUTs a consumer samples. The multiple-scattering LUT has two layers (ADR 0016):
/// `multiscatter` at ground albedo 0 and `multiscatter_albedo`, its derivative with
/// respect to the albedo (exactly linear in Hillaire's model).
#[derive(Clone, Debug)]
pub struct Luts {
    pub transmittance: Lut2,
    pub multiscatter: Lut2,
    pub multiscatter_albedo: Lut2,
}

impl Luts {
    /// Columns to the top (m x relative density) of Rayleigh, aerosol and ozone; the table
    /// holds their logarithms in km (see shaders/atmosphere.slang).
    fn columns(&self, m: &Model, r: f64, mu: f64) -> [f64; 3] {
        let (u, v) = m.transmittance_uv(r, mu, self.transmittance.width as f64, self.transmittance.height as f64);
        let s = self.transmittance.sample(u, v);
        [0, 1, 2].map(|c| s[c].exp() * 1e3)
    }

    /// Transmittance to the top.
    pub fn transmittance(&self, m: &Model, r: f64, mu: f64) -> Bands {
        m.tau(self.columns(m, r, mu)).map(|t| (-t).exp())
    }

    /// Sun transmittance at (r, mu_s), zero when the ground blocks the sun.
    pub fn sun_transmittance(&self, m: &Model, r: f64, mu_s: f64) -> Bands {
        if m.distance_to_ground(r, mu_s).is_some() {
            return [0.0; 4];
        }
        self.transmittance(m, r, mu_s)
    }

    /// Delta-M transmittance to the top: the aerosol forward peak (fraction `m.fwd`) is
    /// left in the beam, exp(-(tau - fwd sigma_M D)) with D the aerosol column
    /// (atmosphere-0009). For light that will be scattered again, never for the direct sun.
    pub fn transmittance_dm(&self, m: &Model, r: f64, mu: f64) -> Bands {
        let col = self.columns(m, r, mu);
        let tau = m.tau(col);
        [0, 1, 2, 3].map(|c| (-(tau[c] - m.fwd[c] * m.mie_sca[c] * col[1])).exp())
    }

    /// [`Luts::transmittance_dm`] towards the sun, zero when the ground blocks it.
    pub fn sun_transmittance_dm(&self, m: &Model, r: f64, mu_s: f64) -> Bands {
        if m.distance_to_ground(r, mu_s).is_some() {
            return [0.0; 4];
        }
        self.transmittance_dm(m, r, mu_s)
    }

    /// Multiple-scattering factor at (r, mu_s) for ground albedo `albedo` (per band).
    pub fn multiscatter(&self, m: &Model, r: f64, mu_s: f64, albedo: Bands) -> Bands {
        let (u, v) = m.multiscatter_uv(r, mu_s, self.multiscatter.width as f64, self.multiscatter.height as f64);
        let a = self.multiscatter.sample(u, v);
        let b = self.multiscatter_albedo.sample(u, v);
        [0, 1, 2, 3].map(|c| a[c] + albedo[c] * b[c])
    }
}

/// CPU transmittance LUT (same mapping and encoding as the GPU pass: ln of the Rayleigh,
/// aerosol and ozone columns to the top in km x relative density, floored at 1e-12), Simpson
/// quadrature in f64. No wavelength in it: any number of bands reads the same table.
pub fn build_transmittance_lut(p: &AtmosphereParams, w: usize, h: usize, steps: usize) -> Lut2 {
    let m = Model::new(p);
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (r, mu) = m.transmittance_r_mu((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64, w as f64, h as f64);
            let c = m.columns(r, mu, m.distance_to_top(r, mu), steps).map(|c| (c * 1e-3).max(1e-12).ln() as f32);
            data.push([c[0], c[1], c[2], 0.0]);
        }
    }
    Lut2 { width: w, height: h, data }
}

/// Elevation quadrature of the multiple-scattering LUT: x in 0..1 to (cos zenith angle,
/// weight relative to a uniform sphere). Half the samples lie above the texel's own horizon
/// `horizon` (cos zenith angle) and half below, crowding quadratically towards it: that is
/// where the light is at low sun. 8 uniform bands read 38% low on average at sun -5 to -9 deg.
fn ms_direction(horizon: f64, x: f64) -> (f64, f64) {
    let s = 2.0 * x - 1.0;
    let span = if s < 0.0 { 1.0 - horizon } else { -1.0 - horizon };
    (horizon + span * s * s, 2.0 * s.abs() * span.abs())
}

/// Step boundary f in 0..1 of a multiple-scattering ray to the fraction of its length:
/// quadratic from the dense end (the start of a climbing ray, the end of one that meets the
/// ground), uniform through a tangent point.
fn ms_step(ct: f64, ground: bool, f: f64) -> f64 {
    if ground {
        1.0 - (1.0 - f) * (1.0 - f)
    } else if ct >= 0.0 {
        f * f
    } else {
        f
    }
}

/// CPU multiple-scattering LUT, `dirs_sqrt`^2 directions and `steps` midpoint samples per ray
/// ([`ms_direction`], [`ms_step`]; shipping `MULTISCATTER_DIRS`, `MULTISCATTER_STEPS`), sun
/// transmittance from `trans`. Returns the two layers (ADR 0016): psi at ground albedo 0, and
/// d psi / d albedo. The first pass is Hillaire 2020 section 5.5, which closes the orders after
/// the second with 1 / (1 - f_ms) as if every point had the texel's own light. Each of the
/// `MULTISCATTER_REFINES` passes after it reads the previous psi along the ray instead, and the
/// ground reflects the sky's light as well as the sun's. The light that has met the ground
/// twice is left out, so psi stays linear in the albedo.
pub fn build_multiscatter_lut(p: &AtmosphereParams, trans: &Lut2, w: usize, h: usize, dirs_sqrt: usize, steps: usize) -> (Lut2, Lut2) {
    let mut l = multiscatter_pass(p, trans, w, h, dirs_sqrt, steps, None);
    for _ in 0..crate::lut_pass::MULTISCATTER_REFINES {
        l = multiscatter_pass(p, trans, w, h, dirs_sqrt, steps, Some(&l));
    }
    let [psi, albedo, _] = l;
    (psi, albedo)
}

/// One pass of [`build_multiscatter_lut`]: psi, d psi / d albedo, and the sky's irradiance on a
/// horizontal plane at albedo 0 (used at the ground), per unit solar irradiance.
fn multiscatter_pass(p: &AtmosphereParams, trans: &Lut2, w: usize, h: usize, dirs_sqrt: usize, steps: usize, prev: Option<&[Lut2; 3]>) -> [Lut2; 3] {
    use rayon::prelude::*;
    let m = Model::new(p);
    let zero = Lut2 { width: 1, height: 1, data: vec![[0.0; 4]] };
    let luts = Luts { transmittance: trans.clone(), multiscatter: zero.clone(), multiscatter_albedo: zero };
    let iso = 1.0 / (4.0 * PI);
    let nd = (dirs_sqrt * dirs_sqrt) as f64;
    let texel = |n: usize| {
        let (x, y) = (n % w, n / w);
        let mu_s = ms_mu_from_unit(unit_from_texel((x as f64 + 0.5) / w as f64, w as f64));
        let r = (m.bottom + unit_from_texel((y as f64 + 0.5) / h as f64, h as f64) * (m.top - m.bottom)).clamp(m.bottom + 1.0, m.top - 1.0);
        let sun = [(1.0 - mu_s * mu_s).max(0.0).sqrt(), 0.0, mu_s];
        let (mut l_sum, mut g_sum, mut e_sum, mut f_sum) = ([0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]);
        let horizon = -((r - m.bottom) * (r + m.bottom)).sqrt() / r;
        for k in 0..dirs_sqrt * dirs_sqrt {
            let (i, j) = (k % dirs_sqrt, k / dirs_sqrt);
            let (ct, w_dir) = ms_direction(horizon, (j as f64 + 0.5) / dirs_sqrt as f64);
            // The sky is symmetric about the sun's vertical plane: half the circle is enough.
            let phi = PI * (i as f64 + 0.5) / dirs_sqrt as f64;
            let st = (1.0 - ct * ct).max(0.0).sqrt();
            let dir = [st * phi.cos(), st * phi.sin(), ct];
            let ground = m.distance_to_ground(r, ct);
            let t_max = ground.unwrap_or_else(|| m.distance_to_top(r, ct));
            let mut thr = [w_dir; 4];
            // Phase x 4 pi for sunlight scattered towards the texel along -dir; the
            // aerosol peak inside FORWARD_PEAK_DEG is truncated (it stays in the beam).
            let c_sun = dot(dir, sun);
            let s1_ray = 4.0 * PI * rayleigh_phase(c_sun);
            let s1_mie = if c_sun < FORWARD_PEAK_DEG.to_radians().cos() { m.mie_phase(c_sun).map(|v| 4.0 * PI * v) } else { [0.0; 4] };
            for s in 0..steps {
                let t0 = t_max * ms_step(ct, ground.is_some(), s as f64 / steps as f64);
                let t1 = t_max * ms_step(ct, ground.is_some(), (s as f64 + 1.0) / steps as f64);
                let (t, dt) = (0.5 * (t0 + t1), t1 - t0);
                let pp = [dir[0] * t, dir[1] * t, r + dir[2] * t];
                let rp = dot(pp, pp).sqrt();
                let mu_p = dot(pp, sun) / rp;
                let med = m.medium(rp - m.bottom);
                let aniso = diffuse_aerosol(dot(pp, dir) / rp, mu_p);
                // Delta-M (atmosphere-0009): the aerosol forward peak stays in the beam.
                let ts = luts.sun_transmittance_dm(&m, rp, mu_p);
                let (u, v) = m.multiscatter_uv(rp, mu_p, w as f64, h as f64);
                let (psi, psi_a) = prev.map_or(([0.0; 4], [0.0; 4]), |q| (q[0].sample(u, v), q[1].sample(u, v)));
                for c in 0..4 {
                    let sca = med.sca_ray[c] + (1.0 - m.fwd[c]) * aniso * med.sca_mie[c];
                    let ext = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
                    let st = (-ext * dt).exp();
                    // First scattering of sunlight with the real (truncated) phase,
                    // not Hillaire's isotropic one: at low sun the isotropic phase
                    // loses 20% of the second-order energy (atmosphere-0009).
                    let s1 = s1_ray * med.sca_ray[c] + s1_mie[c] * med.sca_mie[c];
                    let a = thr[c] * (1.0 - st) / ext;
                    let l = a * (ts[c] * s1 * iso + psi[c] * sca);
                    l_sum[c] += l;
                    g_sum[c] += a * psi_a[c] * sca;
                    e_sum[c] += l * ct.max(0.0);
                    f_sum[c] += a * sca;
                    thr[c] *= st;
                }
            }
            if let Some(dg) = ground {
                let pg = [dir[0] * dg, dir[1] * dg, r + dir[2] * dg];
                let mu_sg = dot(pg, sun) / dot(pg, pg).sqrt();
                let ts = luts.sun_transmittance_dm(&m, m.bottom, mu_sg);
                let (u, v) = m.multiscatter_uv(m.bottom, mu_sg, w as f64, h as f64);
                let e_sky = prev.map_or([0.0; 4], |q| q[2].sample(u, v));
                for c in 0..4 {
                    g_sum[c] += thr[c] * (ts[c] * mu_sg.max(0.0) + e_sky[c]) / PI;
                }
            }
        }
        // The seed closes the higher orders with Hillaire's transfer factor (no ground term).
        let k = |c: usize, v: &Bands| (v[c] / nd / if prev.is_some() { 1.0 } else { 1.0 - f_sum[c] / nd }) as f32;
        let e = |c: usize| (4.0 * PI * e_sum[c] / nd) as f32;
        [[0, 1, 2, 3].map(|c| k(c, &l_sum)), [0, 1, 2, 3].map(|c| k(c, &g_sum)), [0, 1, 2, 3].map(e)]
    };
    let out: Vec<[[f32; 4]; 3]> = (0..w * h).into_par_iter().map(texel).collect();
    [0, 1, 2].map(|i| Lut2 { width: w, height: h, data: out.iter().map(|o| o[i]).collect() })
}

// ---------------------------------------------------------------- sky ray march

/// How much more (or less) of the scattered light around a point aerosol sends along a view ray
/// than an even phase function would: 1 - a P2(`mu_view`). The sky is brightest near the horizon
/// and aerosol scatters forward, so level rays gain and steep ones lose; the mean over all
/// directions stays 1. a = -5 x (second Legendre moment of the light) x (that of the aerosol phase
/// outside FORWARD_PEAK_DEG, 0.40). The light's moment at the ground, from the multiple
/// scattering LUT's own rays, is -0.07 at sun 61 deg, -0.16 at 28 and -0.23 at 5 and 2, which
/// 0.48 - 0.38 `mu_sun` follows. It fades out from sun 0 to -6 deg: twilight comes from one side,
/// and an expansion in elevation alone no longer describes it (ADR 0144).
pub fn diffuse_aerosol(mu_view: f64, mu_sun: f64) -> f64 {
    let a = (0.48 - 0.38 * mu_sun.max(0.0)) * (1.0 + mu_sun / 0.1).clamp(0.0, 1.0);
    1.0 - a * (1.5 * mu_view * mu_view - 0.5)
}

pub fn rayleigh_phase(c: f64) -> f64 {
    3.0 / (16.0 * PI) * (1.0 + c * c)
}

pub fn hg_phase(g: f64, c: f64) -> f64 {
    let k = 1.0 + g * g - 2.0 * g * c;
    (1.0 - g * g) / (4.0 * PI * k * k.sqrt())
}

impl Model {
    /// Aerosol phase function (1/sr) per band at scattering-angle cosine `c`.
    pub fn mie_phase(&self, c: f64) -> Bands {
        match self.mie_table {
            Some(t) => t.eval(c),
            None => [hg_phase(self.mie_g, c); 4],
        }
    }
}

/// Sky radiance split so the aerosol phase function can be applied afterwards:
/// radiance = `rest` + `mie_phase(cos theta)` * `mie`. The sun is at infinity, so the
/// scattering angle of sunlight is the same at every point of a view ray and single
/// aerosol scattering factors exactly into phase times an integral. `rest` holds
/// Rayleigh single scattering (with its phase), multiple scattering and the ground.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkyParts {
    pub rest: Bands,
    pub mie: Bands,
}

impl SkyParts {
    pub fn bands(&self, mie_phase: Bands) -> Bands {
        [0, 1, 2, 3].map(|c| self.rest[c] + mie_phase[c] * self.mie[c])
    }
}

/// Linear Rec.709 radiance per unit top-of-atmosphere solar irradiance arriving at `pos` (metres from
/// the sphere centre) from direction `-view` (i.e. looking along `view`), using the
/// LUTs for sun transmittance and multiple scattering (Hillaire 2020 sky ray march).
/// Rays that hit the ground add the sunlit Lambertian ground (direct sun only).
/// `steps` midpoint samples. Works from inside or outside the atmosphere.
pub fn sky_radiance(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], steps: usize) -> Rgb {
    let parts = sky_radiance_parts(m, luts, pos, view, sun, steps);
    m.scattered_to_rgb(parts.bands(m.mie_phase(dot(view, sun))))
}

/// Aerial perspective between `pos` (metres from the sphere centre, inside the
/// atmosphere) and the point at distance `dist` (m) along `view`: in-scattered radiance
/// per unit TOA irradiance (aerosol phase applied) and the transmittance (true
/// extinction), both in linear Rec.709, with the integrand of [`sky_radiance_parts`] (delta-M weights
/// for the in-scatter). `steps` midpoint samples, uniform. The CPU reference for
/// `atmosphere.ap_volume` and the composite (atmosphere-0005).
pub fn aerial_perspective(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], dist: f64, steps: usize) -> (Rgb, Rgb) {
    let cos_theta = dot(view, sun);
    let ph_r = rayleigh_phase(cos_theta);
    let ph_m = m.mie_phase(cos_theta);
    let albedo = m.rgb_to_bands(m.albedo);
    let mut lum = [0.0; 4];
    let mut thr = [1.0; 4];
    let mut thr_dm = [1.0; 4];
    let dt = dist / steps as f64;
    for s in 0..steps {
        let t = (s as f64 + 0.5) * dt;
        let p = [pos[0] + view[0] * t, pos[1] + view[1] * t, pos[2] + view[2] * t];
        let rp = dot(p, p).sqrt().max(m.bottom);
        let med = m.medium(rp - m.bottom);
        let mu_s = dot(p, sun) / dot(p, p).sqrt();
        let aniso = diffuse_aerosol(dot(p, view) / dot(p, p).sqrt(), mu_s);
        let ts = luts.sun_transmittance_dm(m, rp, mu_s);
        let ms = luts.multiscatter(m, rp, mu_s, albedo);
        for c in 0..4 {
            let ext_dm = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
            let st_dm = (-ext_dm * dt).exp();
            let w = thr_dm[c] * (1.0 - st_dm) / ext_dm;
            lum[c] += w
                * (ts[c] * (med.sca_ray[c] * ph_r + med.sca_mie[c] * ph_m[c])
                    + ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * aniso * med.sca_mie[c]));
            thr[c] *= (-med.extinction[c] * dt).exp();
            thr_dm[c] *= st_dm;
        }
    }
    (m.scattered_to_rgb(lum), m.beam_to_rgb(thr))
}

/// Distance (m) at which a ray leaves Earth's shadow, 0 if it starts in the light: the cylinder
/// of the ground sphere behind the plane through its centre. `mu`, `mu_s`: cosines of the view
/// and sun zenith angles at radius `r`; `nu`: cosine between view and sun.
fn shadow_exit(m: &Model, r: f64, mu: f64, mu_s: f64, nu: f64) -> f64 {
    let c = r * r * (1.0 - mu_s * mu_s) - m.bottom * m.bottom;
    if mu_s >= 0.0 || c >= 0.0 {
        return 0.0;
    }
    let a = 1.0 - nu * nu;
    let b = r * (mu - mu_s * nu);
    let t = if a > 1e-6 { ((b * b - a * c).max(0.0).sqrt() - b) / a } else { f64::INFINITY };
    if nu > 1e-6 { t.min(-r * mu_s / nu) } else { t }
}

/// Extra steps for the part of a sky ray in Earth's shadow.
const SHADOW_STEPS: usize = 8;

/// [`sky_radiance`] with the aerosol phase function factored out ([`SkyParts`]).
pub fn sky_radiance_parts(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], steps: usize) -> SkyParts {
    let mut o = pos;
    let (r0, mu0) = r_mu(pos, view);
    if r0 > m.top {
        let disc = r0 * r0 * (mu0 * mu0 - 1.0) + m.top * m.top;
        if mu0 >= 0.0 || disc < 0.0 {
            return SkyParts::default();
        }
        let t = -r0 * mu0 - disc.sqrt();
        o = [pos[0] + view[0] * t, pos[1] + view[1] * t, pos[2] + view[2] * t];
    }
    let (r, mu) = r_mu(o, view);
    let ground = m.distance_to_ground(r, mu);
    let t_max = ground.unwrap_or_else(|| m.distance_to_top(r, mu));
    let cos_theta = dot(view, sun);
    let ph_r = rayleigh_phase(cos_theta);
    let albedo = m.rgb_to_bands(m.albedo);
    let mut lum = [0.0; 4];
    let mut mie = [0.0; 4];
    let mut thr = [1.0; 4];
    let mut thr_dm = [1.0; 4];
    // Non-uniform steps: denser near the start, where the camera's own air is densest.
    // The ray is split where it leaves Earth's shadow (sky.slang `shadow_exit`).
    let t_lit = shadow_exit(m, r, mu, dot(o, sun) / r, cos_theta).min(t_max);
    let n0 = if t_lit > 0.0 { SHADOW_STEPS } else { 0 };
    let steps = if n0 > 0 && cos_theta > 0.5 { 4 * steps } else { steps };
    let mut t_prev = 0.0;
    for s in 0..n0 + steps {
        let t1 = if s < n0 {
            t_lit * ((s as f64 + 1.0) / n0 as f64).powi(2)
        } else {
            t_lit + (t_max - t_lit) * (((s - n0) as f64 + 1.0) / steps as f64).powi(2)
        };
        let dt = t1 - t_prev;
        let t = t_prev + 0.5 * dt;
        t_prev = t1;
        let p = [o[0] + view[0] * t, o[1] + view[1] * t, o[2] + view[2] * t];
        let rp = dot(p, p).sqrt();
        let med = m.medium(rp - m.bottom);
        let mu_s = dot(p, sun) / rp;
        let aniso = diffuse_aerosol(dot(p, view) / rp, mu_s);
        let ts = luts.sun_transmittance_dm(m, rp, mu_s);
        let ms = luts.multiscatter(m, rp, mu_s, albedo);
        for c in 0..4 {
            // Delta-M with the TMS correction (Nakajima and Tanaka 1988; atmosphere-0009):
            // scattering by less than FORWARD_PEAK_DEG leaves sky radiance unchanged, so the
            // aerosol forward fraction is taken out of the extinction along the view ray
            // and the sun path; single scattering keeps the full phase function. `thr`
            // (true extinction) only carries the ground, a surface seen through the air.
            let ext_dm = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
            let st = (-med.extinction[c] * dt).exp();
            let st_dm = (-ext_dm * dt).exp();
            let w = thr_dm[c] * (1.0 - st_dm) / ext_dm;
            lum[c] += w * (ts[c] * med.sca_ray[c] * ph_r + ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * aniso * med.sca_mie[c]));
            mie[c] += w * ts[c] * med.sca_mie[c];
            thr[c] *= st;
            thr_dm[c] *= st_dm;
        }
    }
    if let (Some(dg), true) = (ground, m.ground_hit) {
        let pg = [o[0] + view[0] * dg, o[1] + view[1] * dg, o[2] + view[2] * dg];
        let n = dot(pg, pg).sqrt();
        let mu_sg = dot(pg, sun) / n;
        let ts = luts.sun_transmittance(m, m.bottom, mu_sg);
        for c in 0..4 {
            lum[c] += thr[c] * ts[c] * mu_sg.max(0.0) * albedo[c] / PI;
        }
    }
    SkyParts { rest: lum, mie }
}

#[test]
fn solar_table_matches_independent_samples() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    for elevation in [-2.0_f64, 0.0, 3.0, 40.0, 89.0] {
        let (s, c) = elevation.to_radians().sin_cos();
        let sun = [c, 0.0, s];
        let toa = [1.5, 1.8, 1.7];
        let tab = sun_by_height([0.0, 0.0, 1.0], sun, toa, &p, 250.0, 16);
        for (i, v) in tab.iter().enumerate() {
            let r = p.bottom_radius_m as f64 + 1.0 + 250.0 * i as f64;
            assert_eq!(*v, sun_irradiance_at([0.0, 0.0, r], sun, toa, &p));
        }
    }
}

/// Colours that enter the atmosphere as bands come back as the same colour, greys stay grey.
#[test]
fn rgb_to_bands_round_trips() {
    for p in [AtmosphereParams::natural_present_slc(), AtmosphereParams::hillaire2020()] {
        let m = Model::new(&p);
        for rgb in [[0.3; 3], [0.12, 0.10, 0.06], [0.05, 0.09, 0.03], [0.9, 0.5, 0.2]] {
            let b = m.rgb_to_bands(rgb);
            let back = m.beam_to_rgb(b);
            for c in 0..3 {
                assert!((back[c] - rgb[c]).abs() < 1e-12, "{rgb:?} -> {b:?} -> {back:?}");
            }
            assert!(b.iter().all(|&x| x > 0.0), "{rgb:?} -> {b:?}");
            if rgb == [0.3; 3] {
                assert!(b.iter().all(|&x| (x - 0.3).abs() < 1e-6), "{b:?}");
            }
        }
    }
}

#[test]
fn sun_leaves_the_valley_before_the_crest() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let toa = [190.0, 196.0, 205.0];
    let at = |el: f64| {
        let (s, c) = el.to_radians().sin_cos();
        sunset_by_height([0.0, 0.0, 1.0], [c, 0.0, s], toa, &p, 250.0, 16)
    };
    // Continuous with the daytime table where the two meet.
    let (a, b) = (at(0.5), at(0.499));
    for i in 0..16 {
        for c in 0..3 {
            assert!((a[i][c] - b[i][c]).abs() < 0.01 * a[i][1], "{i}: {:?} {:?}", a[i], b[i]);
        }
    }
    // Upper limb: about -0.75 deg on the floor, -2.3 deg 2 km up.
    assert!(at(-0.65)[0][0] > 0.0 && at(-0.85)[0] == [0.0; 3]);
    assert!(at(-2.1)[8][0] > 0.0 && at(-2.5)[8] == [0.0; 3]);
    // Dimmer all the way down, brighter with height.
    let mut last = at(0.5);
    for k in 1..30 {
        let t = at(0.5 - 0.1 * k as f64);
        for i in 0..16 {
            assert!(t[i][0] <= last[i][0] * 1.001, "{k} {i}");
            assert!(i == 0 || t[i][0] >= t[i - 1][0] * 0.999, "{k} {i}");
        }
        last = t;
    }
}

#[test]
fn twilight_arch_has_no_hard_edge() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let m = Model::new(&p);
    let t = build_transmittance_lut(&p, 256, 64, 200);
    let (ms, ms_a) = build_multiscatter_lut(&p, &t, 64, 32, 8, 20);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
    let obs = [0.0, 0.0, m.bottom + 1.0];
    for e in [-2.0f64, -4.65, -5.7, -8.0] {
        let sun = [e.to_radians().cos(), 0.0, e.to_radians().sin()];
        let mut last = None;
        for i in 2..90 {
            let h = f64::from(i).to_radians();
            let v = [h.cos(), 0.0, h.sin()];
            let l = |n| sky_radiance_parts(&m, &luts, obs, v, sun, n).bands(m.mie_phase(dot(v, sun)))[1];
            let q = l(32) / l(1500);
            assert!((q - 1.0).abs() < 0.05, "sun {e} view {i}: {q}");
            // One degree must not step (it was 1.7x at 17 deg).
            assert!(last.is_none_or(|p: f64| (q / p - 1.0).abs() < 0.06), "sun {e} view {i}: {last:?} {q}");
            last = Some(q);
        }
    }
}

/// The multiple-scattering LUT's shipping quadrature against a converged one, on a coarse grid
/// of the same parameterisation, 0 to 25 km weighted by the air's density. The 8 x 8 uniform
/// directions and 20 uniform steps it replaces fail every band (5.9% to 40%).
#[test]
fn multiscatter_quadrature_is_converged() {
    use crate::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_STEPS};
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let t = build_transmittance_lut(&p, 256, 64, 200);
    let (w, h) = (28, 17);
    let a = build_multiscatter_lut(&p, &t, w, h, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let b = build_multiscatter_lut(&p, &t, w, h, 32, 60);
    for (lo, hi, limit) in [(-9.0, -5.0, 0.15), (-5.0, -2.0, 0.05), (-2.0, 1.0, 0.02), (1.0, 10.0, 0.02), (10.0, 90.0, 0.015)] {
        let (mut n, mut e) = (0.0f64, 0.0f64);
        for x in 0..w {
            let el = ms_mu_from_unit(unit_from_texel((x as f64 + 0.5) / w as f64, w as f64)).asin().to_degrees();
            if el < lo || el >= hi {
                continue;
            }
            for y in 0..5 {
                let k = (-(y as f64) * 6.25 / 8.0).exp();
                for c in 0..3 {
                    let psi = |l: &(Lut2, Lut2)| l.0.data[y * w + x][c] as f64 + 0.15 * l.1.data[y * w + x][c] as f64;
                    n += k;
                    e += k * (psi(&a) / psi(&b) - 1.0).abs();
                }
            }
        }
        println!("sun {lo} to {hi} deg: mean error {:.2}%", 100.0 * e / n);
        assert!(e / n < limit, "sun {lo} to {hi}: {} over {limit}", e / n);
    }
}

/// Sky and haze luminance against the spectral Monte Carlo reference (tools/reference/sky_mc.py:
/// 41 wavelengths, all orders; standard error 0.5%, 2% at -6 deg), AOD 0.05, ground albedo 0.15.
/// The limits are the accuracy measured on 2026-12-24 (day sky 1 to 7% bright, haze 3 to 5% dark,
/// zenith at -6 deg 14% bright: orders above the first are isotropic here). Hillaire's closed
/// form on 8 x 8 directions fails the haze at sun 60, 20 and 0 and both rows at -6 deg.
/// Rows: sun elevation, view zenith angle, azimuth from the sun, path km (0 = sky), W m-2 sr-1.
#[test]
fn sky_and_haze_match_the_spectral_reference() {
    use crate::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS};
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let t = build_transmittance_lut(&p, 512, 128, 200);
    let [w, h] = MULTISCATTER_SIZE;
    let (ms, ms_a) = build_multiscatter_lut(&p, &t, w as usize, h as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
    let mut m = Model::new(&p);
    m.albedo = [0.15; 3];
    let toa = [214.1387f64, 192.5952, 183.7061];
    for (sun, zen, az, km, want, limit) in [
        (60.0, 0.0, 90.0, 0.0, 4.298, 0.07),
        (60.0, 45.0, 180.0, 0.0, 2.405, 0.07),
        (60.0, 90.0, 90.0, 15.0, 4.248, 0.08),
        (20.0, 0.0, 90.0, 0.0, 1.433, 0.07),
        (20.0, 45.0, 180.0, 0.0, 1.837, 0.07),
        (20.0, 90.0, 90.0, 15.0, 2.789, 0.08),
        (5.0, 0.0, 90.0, 0.0, 0.6774, 0.07),
        (5.0, 45.0, 180.0, 0.0, 1.139, 0.07),
        (5.0, 90.0, 90.0, 15.0, 0.9824, 0.08),
        (0.0, 0.0, 90.0, 0.0, 0.1956, 0.07),
        (0.0, 45.0, 180.0, 0.0, 0.3414, 0.07),
        (0.0, 90.0, 90.0, 15.0, 0.1271, 0.08),
        (-6.0, 0.0, 90.0, 0.0, 0.0009117, 0.15),
        (-6.0, 45.0, 180.0, 0.0, 0.001184, 0.15),
    ] {
        let rad = |d: f64| d.to_radians();
        let v = [rad(zen).sin() * rad(az).cos(), rad(zen).sin() * rad(az).sin(), rad(zen).cos()];
        let s = [rad(sun).cos(), 0.0, rad(sun).sin()];
        let eye = [0.0, 0.0, m.bottom + 1.7];
        let l = if km > 0.0 { aerial_perspective(&m, &luts, eye, v, s, km * 1e3, 256).0 } else { sky_radiance(&m, &luts, eye, v, s, 256) };
        let y = 0.2126 * l[0] * toa[0] + 0.7152 * l[1] * toa[1] + 0.0722 * l[2] * toa[2];
        println!("sun {sun:4} zenith angle {zen:4} azimuth {az:3} km {km:2}: {y:.4e} / {want:.4e} = {:.3}", y / want);
        assert!((y / want - 1.0).abs() < limit, "sun {sun} zenith angle {zen} km {km}: {}", y / want);
    }
}
