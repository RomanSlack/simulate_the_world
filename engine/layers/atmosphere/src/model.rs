//! CPU (f64) version of the atmosphere model: the numerical reference for the GPU LUTs
//! (`atmosphere.transmittance_err`), CPU builders for the same LUTs, and a LUT-based sky
//! ray march used for the reference comparison and gallery renders. Mirrors
//! shaders/atmosphere.slang; units are metres.

use crate::params::{AtmosphereParams, DEFAULT_GROUND_ALBEDO, FORWARD_PEAK_DEG, PROFILE_NODES, PROFILE_STEP_KM};
use std::f64::consts::PI;

pub type Rgb = [f64; 3];

/// f64 copy of the parameters in metres.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub bottom: f64,
    pub top: f64,
    pub ground_alt: f64,
    pub ray_sca: Rgb,
    pub mie_sca: Rgb,
    pub mie_ext: Rgb,
    pub mie_g: f64,
    pub mie_table: Option<&'static crate::params::MiePhaseTable>,
    pub oz_abs: Rgb,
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
    pub fwd: Rgb,
    /// Band factors on the scattering coefficients for scattered light only
    /// (`AtmosphereParams::scattering_band`, atmosphere-0014); extinction unchanged.
    pub ray_band: Rgb,
    pub mie_band: Rgb,
}

/// Scattering and extinction at one point.
#[derive(Clone, Copy, Debug)]
pub struct Medium {
    pub sca_ray: Rgb,
    pub sca_mie: Rgb,
    pub extinction: Rgb,
}

fn f3(a: [f32; 3]) -> Rgb {
    [a[0] as f64, a[1] as f64, a[2] as f64]
}

impl Model {
    pub fn new(p: &AtmosphereParams) -> Self {
        Self { fwd: f3(p.mie_forward_fraction()), ..Self::direct(p) }
    }

    /// [`Model::new`] without the forward peak (`fwd`, 2,000 phase samples), which the direct
    /// beam does not use.
    fn direct(p: &AtmosphereParams) -> Self {
        Self {
            bottom: p.bottom_radius_m as f64,
            top: p.top_radius_m(),
            ground_alt: p.ground_altitude_m as f64,
            ray_sca: f3(p.rayleigh_scattering),
            mie_sca: f3(p.mie_scattering),
            mie_ext: f3(p.mie_extinction),
            mie_g: p.mie_g as f64,
            mie_table: p.mie_phase_table,
            oz_abs: f3(p.ozone_absorption),
            profile: p.density_nodes().map(|n| [n[0] as f64, n[1] as f64, n[2] as f64]),
            albedo: f3(DEFAULT_GROUND_ALBEDO),
            ground_hit: true,
            fwd: [0.0; 3],
            ray_band: f3(p.scattering_band[0]),
            mie_band: f3(p.scattering_band[1]),
        }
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
        let mut m = Medium { sca_ray: [0.0; 3], sca_mie: [0.0; 3], extinction: [0.0; 3] };
        for c in 0..3 {
            m.sca_ray[c] = self.ray_sca[c] * d_ray * self.ray_band[c];
            m.sca_mie[c] = self.mie_sca[c] * d_mie * self.mie_band[c];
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
    pub fn optical_depth(&self, r: f64, mu: f64, dist: f64, steps: usize) -> Rgb {
        self.optical_depth_and_aerosol(r, mu, dist, steps).0
    }

    /// [`Model::optical_depth`] and the aerosol density integral along the same path (m;
    /// aerosol scattering optical depth = `mie_sca` x this).
    pub fn optical_depth_and_aerosol(&self, r: f64, mu: f64, dist: f64, steps: usize) -> (Rgb, f64) {
        let n = steps.max(2).next_multiple_of(2);
        let dt = dist / n as f64;
        let mut tau = [0.0; 3];
        let mut dens = 0.0;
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
            let e = self.medium(ri - self.bottom).extinction;
            for c in 0..3 {
                tau[c] += w * e[c];
            }
            dens += w * self.densities(ri - self.bottom)[1];
        }
        (tau.map(|x| x * dt / 3.0), dens * dt / 3.0)
    }

    /// Transmittance from radius `r` along `mu` to the top of the atmosphere (the LUT's
    /// quantity; only meaningful for rays that do not hit the ground).
    pub fn transmittance_to_top(&self, r: f64, mu: f64, steps: usize) -> Rgb {
        let d = self.distance_to_top(r, mu);
        self.optical_depth(r, mu, d, steps).map(|t| (-t).exp())
    }
}

/// Transmittance from `pos` (metres, relative to the sphere centre) along `dir` until the
/// ray leaves the atmosphere or hits the ground, numerically integrated (10,000 Simpson
/// intervals). Spec contract: CPU, for exposure and tests.
pub fn transmittance(pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    let m = Model::new(p);
    let (r0, mu0) = r_mu(pos, dir);
    let (r, mu) = if r0 > m.top {
        // Outside: start at the entry point, if the ray enters at all.
        let disc = r0 * r0 * (mu0 * mu0 - 1.0) + m.top * m.top;
        if mu0 >= 0.0 || disc < 0.0 {
            return [1.0; 3];
        }
        let t = -r0 * mu0 - disc.sqrt();
        let l = dot(dir, dir).sqrt();
        let e = [0, 1, 2].map(|i| pos[i] + dir[i] / l * t);
        r_mu(e, dir)
    } else {
        (r0, mu0)
    };
    let d = m.distance_to_ground(r, mu).unwrap_or_else(|| m.distance_to_top(r, mu));
    m.optical_depth(r, mu, d, 10_000).map(|t| (-t).exp() as f32)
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
    // STW_SUN_MONO=1: the monochromatic transmittance (A/B for atmosphere-0016)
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
    // The density nodes are shared at every height. In place: 16 short paths take less time than
    // waiting for a free worker of the pool, which also runs placement.
    let m = Model::direct(p);
    let r0 = p.bottom_radius_m as f64 + 1.0;
    (0..n)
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
    const R_SUN: f64 = 0.2667;
    let (_, mu0) = r_mu(up, sun_dir);
    let el = mu0.clamp(-1.0, 1.0).asin().to_degrees();
    if el >= 0.5 {
        return sun_by_height(up, sun_dir, solar_toa, p, step_m, n);
    }
    let m = Model::direct(p);
    let ground = p.ground_altitude_m as f64;
    (0..n)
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
            let b = band_transmittance_path(&m, r, path);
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

/// [`sun_irradiance_at`] with the monochromatic 630/550/445 nm transmittance (the GPU LUT's
/// quantity, `sun_radiance` in shaders/atmosphere.slang): for checking the GPU path.
pub fn sun_irradiance_mono_at(pos: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams) -> [f32; 3] {
    let t = transmittance(pos, sun_dir, p);
    let m = Model::new(p);
    let (r, mu) = r_mu(pos, sun_dir);
    if r <= m.top && m.distance_to_ground(r, mu).is_some() {
        return [0.0; 3];
    }
    [t[0] * solar_toa[0], t[1] * solar_toa[1], t[2] * solar_toa[2]]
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

/// Band-integrated transmittance from `pos` towards `dir` (atmosphere-0016). The engine's
/// monochromatic 630/550/445 nm transmittance makes a grazing sun 13 to 30% too yellow against
/// libRadtran (bench/snow/alpenglow), because the spectrum within each Rec.709 band changes
/// steeply. Here the path's Rayleigh, aerosol and absorber columns are taken once, spread over
/// 380 to 780 nm with their spectral shapes (Rayleigh: Bodhaine 1999; aerosol: the parameters'
/// Angstrom exponent between 445 and 630 nm; absorbers: Bogumil 2003 O3 and NO2, split so the
/// parameters' absorption matches at 550 and 445 nm), and each channel's transmittance is the
/// Kurucz-solar x CIE-to-Rec.709 weighted mean of exp(-tau). The path follows the refracted
/// (apparent) elevation as a straight ray ([`refraction_deg`]); the lighting direction itself
/// stays celestial's geometric one.
pub fn sun_band_transmittance(pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    band_transmittance(&Model::new(p), pos, dir, p)
}

fn band_transmittance(m: &Model, pos: [f64; 3], dir: [f64; 3], p: &AtmosphereParams) -> [f32; 3] {
    let (r0, mu0) = r_mu(pos, dir);
    if r0 > m.top {
        return transmittance(pos, dir, p); // from space: the monochromatic path (not the low-sun case)
    }
    let el = mu0.clamp(-1.0, 1.0).asin();
    let h_sea = r0 - m.bottom + p.ground_altitude_m as f64;
    let mu = (el + refraction_deg(el.to_degrees(), h_sea).to_radians()).sin();
    band_transmittance_path(m, r0, mu)
}

/// Column (m) of Rayleigh, aerosol and absorber over `dist` along the ray (r0, mu): four
/// Gauss-Legendre points between the heights of the density table's nodes, where the density
/// has its kinks, counted from the ray's lowest point. About 400 samples; the Simpson rule with
/// 4,001 it replaces agrees to 2e-4 of the sun it lets through (`direct_sun_is_converged`).
/// A table with other nodes needs its own heights here.
fn path_columns(m: &Model, r0: f64, mu: f64, dist: f64) -> Rgb {
    let node = PROFILE_STEP_KM * 1e3;
    let low2 = r0 * r0 * (1.0 - mu * mu); // r^2 = low2 + s^2, s from the lowest point
    let height = |s: f64| (low2 + s * s).sqrt() - m.bottom;
    let mut col = [0.0; 3];
    let mut climb = |from: f64, to: f64| {
        let mut k = (height(from) / node).floor() + 1.0;
        let mut a = from;
        while a < to {
            let r = m.bottom + k * node;
            let b = if k < PROFILE_NODES as f64 { (r * r - low2).max(0.0).sqrt().clamp(a, to) } else { to };
            for (x, w) in [(-0.8611363115940526, 0.3478548451374538), (-0.3399810435848563, 0.6521451548625461), (0.3399810435848563, 0.6521451548625461), (0.8611363115940526, 0.3478548451374538)] {
                let d = m.densities(height(0.5 * (a + b + (b - a) * x)));
                for c in 0..3 {
                    col[c] += 0.5 * w * (b - a) * d[c];
                }
            }
            (a, k) = (b, k + 1.0);
        }
    };
    let (start, end) = (r0 * mu, r0 * mu + dist);
    if start < 0.0 {
        climb((-end).max(0.0), -start);
    }
    climb(start.max(0.0), end);
    col
}

/// [`band_transmittance`] along the straight path (r0, mu) (refraction already in `mu`).
fn band_transmittance_path(m: &Model, r0: f64, mu: f64) -> [f32; 3] {
    use crate::sun_band_table::{BAND_NM, BAND_NO2, BAND_OZ, BAND_RAY, BAND_W};
    let d = m.distance_to_ground(r0, mu).unwrap_or_else(|| m.distance_to_top(r0, mu));
    let col = path_columns(m, r0, mu, d);
    let alpha = (m.mie_ext[2] / m.mie_ext[0].max(1e-30)).max(1e-9).ln() / (630.0f64 / 445.0).ln();
    // absorber split: a_oz BAND_OZ + a_no2 BAND_NO2 = oz_abs at 550 (index 1) and 445 (index 2)
    let k445 = BAND_NM.iter().position(|&w| w == 445.0).unwrap_or(13);
    let (o445, n445) = (BAND_OZ[k445], BAND_NO2[k445]);
    let det = n445 - o445; // [1 1; o445 n445] [a_oz a_no2]^T = [abs550 abs445]
    let (a550, a445) = (m.oz_abs[1], m.oz_abs[2]);
    let (a_oz, a_no2) = if det.abs() > 1e-9 { ((a550 * n445 - a445) / det, (a445 - a550 * o445) / det) } else { (a550, 0.0) };
    let (a_oz, a_no2) = (a_oz.max(0.0), a_no2.max(0.0));
    let (mut num, mut den) = ([0.0f64; 3], [0.0f64; 3]);
    for k in 0..BAND_NM.len() {
        let l = BAND_NM[k];
        let tau = m.ray_sca[1] * BAND_RAY[k] * col[0]
            + m.mie_ext[1] * (550.0 / l).powf(alpha) * col[1]
            + (a_oz * BAND_OZ[k] + a_no2 * BAND_NO2[k]) * col[2];
        let t = (-tau).exp();
        for c in 0..3 {
            num[c] += BAND_W[c][k] * t;
            den[c] += BAND_W[c][k];
        }
    }
    // may be negative at grazing sun (out of gamut): sun_irradiance_at maps it (gamut_floor)
    std::array::from_fn(|c| (num[c] / den[c]) as f32)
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
    pub fn sample(&self, u: f64, v: f64) -> Rgb {
        let s = self.sample4(u, v);
        [s[0], s[1], s[2]]
    }

    /// All four channels.
    pub fn sample4(&self, u: f64, v: f64) -> [f64; 4] {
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
    /// Transmittance to the top; the table holds ln(optical depth) (see shaders/atmosphere.slang).
    pub fn transmittance(&self, m: &Model, r: f64, mu: f64) -> Rgb {
        let (u, v) = m.transmittance_uv(r, mu, self.transmittance.width as f64, self.transmittance.height as f64);
        self.transmittance.sample(u, v).map(|ln_tau| (-ln_tau.exp()).exp())
    }

    /// Sun transmittance at (r, mu_s), zero when the ground blocks the sun.
    pub fn sun_transmittance(&self, m: &Model, r: f64, mu_s: f64) -> Rgb {
        if m.distance_to_ground(r, mu_s).is_some() {
            return [0.0; 3];
        }
        self.transmittance(m, r, mu_s)
    }

    /// Delta-M transmittance to the top: the aerosol forward peak (fraction `m.fwd`) is
    /// left in the beam, exp(-(tau - fwd sigma_M D)) with D the aerosol density integral
    /// from the LUT's alpha channel (atmosphere-0009). For light that will be scattered
    /// again, never for the direct sun.
    pub fn transmittance_dm(&self, m: &Model, r: f64, mu: f64) -> Rgb {
        let (u, v) = m.transmittance_uv(r, mu, self.transmittance.width as f64, self.transmittance.height as f64);
        let s = self.transmittance.sample4(u, v);
        let d_m = s[3].exp() * 1e3;
        [0, 1, 2].map(|c| (-(s[c].exp() - m.fwd[c] * m.mie_sca[c] * d_m)).exp())
    }

    /// [`Luts::transmittance_dm`] towards the sun, zero when the ground blocks it.
    pub fn sun_transmittance_dm(&self, m: &Model, r: f64, mu_s: f64) -> Rgb {
        if m.distance_to_ground(r, mu_s).is_some() {
            return [0.0; 3];
        }
        self.transmittance_dm(m, r, mu_s)
    }

    /// Multiple-scattering factor at (r, mu_s) for the model's ground albedo.
    pub fn multiscatter(&self, m: &Model, r: f64, mu_s: f64) -> Rgb {
        let (u, v) = m.multiscatter_uv(r, mu_s, self.multiscatter.width as f64, self.multiscatter.height as f64);
        let a = self.multiscatter.sample(u, v);
        let b = self.multiscatter_albedo.sample(u, v);
        [0, 1, 2].map(|c| a[c] + m.albedo[c] * b[c])
    }
}

/// CPU transmittance LUT (same mapping and encoding as the GPU pass: ln(optical depth),
/// floored at 1e-12, in rgb; ln(aerosol density integral in km) in alpha), Simpson
/// quadrature in f64.
pub fn build_transmittance_lut(p: &AtmosphereParams, w: usize, h: usize, steps: usize) -> Lut2 {
    let m = Model::new(p);
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (r, mu) = m.transmittance_r_mu((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64, w as f64, h as f64);
            let d = m.distance_to_top(r, mu);
            let (tau, dens) = m.optical_depth_and_aerosol(r, mu, d, steps);
            let t = tau.map(|tau| tau.max(1e-12).ln() as f32);
            // Alpha: ln of the aerosol density integral in km (as the GPU kernel), for the
            // delta-M transmittance.
            data.push([t[0], t[1], t[2], (dens * 1e-3).max(1e-12).ln() as f32]);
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
        let (mut l_sum, mut g_sum, mut e_sum, mut f_sum) = ([0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]);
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
            let mut thr = [w_dir; 3];
            // Phase x 4 pi for sunlight scattered towards the texel along -dir; the
            // aerosol peak inside FORWARD_PEAK_DEG is truncated (it stays in the beam).
            let c_sun = dot(dir, sun);
            let s1_ray = 4.0 * PI * rayleigh_phase(c_sun);
            let s1_mie = if c_sun < FORWARD_PEAK_DEG.to_radians().cos() { m.mie_phase(c_sun).map(|v| 4.0 * PI * v) } else { [0.0; 3] };
            for s in 0..steps {
                let t0 = t_max * ms_step(ct, ground.is_some(), s as f64 / steps as f64);
                let t1 = t_max * ms_step(ct, ground.is_some(), (s as f64 + 1.0) / steps as f64);
                let (t, dt) = (0.5 * (t0 + t1), t1 - t0);
                let pp = [dir[0] * t, dir[1] * t, r + dir[2] * t];
                let rp = dot(pp, pp).sqrt();
                let mu_p = dot(pp, sun) / rp;
                let med = m.medium(rp - m.bottom);
                // Delta-M (atmosphere-0009): the aerosol forward peak stays in the beam.
                let ts = luts.sun_transmittance_dm(&m, rp, mu_p);
                let (u, v) = m.multiscatter_uv(rp, mu_p, w as f64, h as f64);
                let (psi, psi_a) = prev.map_or(([0.0; 3], [0.0; 3]), |q| (q[0].sample(u, v), q[1].sample(u, v)));
                for c in 0..3 {
                    let sca = med.sca_ray[c] + (1.0 - m.fwd[c]) * med.sca_mie[c];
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
                let e_sky = prev.map_or([0.0; 3], |q| q[2].sample(u, v));
                for c in 0..3 {
                    g_sum[c] += thr[c] * (ts[c] * mu_sg.max(0.0) + e_sky[c]) / PI;
                }
            }
        }
        // The seed closes the higher orders with Hillaire's transfer factor (no ground term).
        let k = |c: usize, v: &[f64; 3]| (v[c] / nd / if prev.is_some() { 1.0 } else { 1.0 - f_sum[c] / nd }) as f32;
        let e = |c: usize| (4.0 * PI * e_sum[c] / nd) as f32;
        [[k(0, &l_sum), k(1, &l_sum), k(2, &l_sum), 1.0], [k(0, &g_sum), k(1, &g_sum), k(2, &g_sum), 1.0], [e(0), e(1), e(2), 1.0]]
    };
    let out: Vec<[[f32; 4]; 3]> = (0..w * h).into_par_iter().map(texel).collect();
    [0, 1, 2].map(|i| Lut2 { width: w, height: h, data: out.iter().map(|o| o[i]).collect() })
}

// ---------------------------------------------------------------- sky ray march

pub fn rayleigh_phase(c: f64) -> f64 {
    3.0 / (16.0 * PI) * (1.0 + c * c)
}

pub fn hg_phase(g: f64, c: f64) -> f64 {
    let k = 1.0 + g * g - 2.0 * g * c;
    (1.0 - g * g) / (4.0 * PI * k * k.sqrt())
}

impl Model {
    /// Aerosol phase function (1/sr) per channel at scattering-angle cosine `c`.
    pub fn mie_phase(&self, c: f64) -> Rgb {
        match self.mie_table {
            Some(t) => t.eval(c),
            None => [hg_phase(self.mie_g, c); 3],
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
    pub rest: Rgb,
    pub mie: Rgb,
}

impl SkyParts {
    pub fn radiance(&self, mie_phase: Rgb) -> Rgb {
        [0, 1, 2].map(|c| self.rest[c] + mie_phase[c] * self.mie[c])
    }
}

/// Radiance per unit top-of-atmosphere solar irradiance arriving at `pos` (metres from
/// the sphere centre) from direction `-view` (i.e. looking along `view`), using the
/// LUTs for sun transmittance and multiple scattering (Hillaire 2020 sky ray march).
/// Rays that hit the ground add the sunlit Lambertian ground (direct sun only).
/// `steps` midpoint samples. Works from inside or outside the atmosphere.
pub fn sky_radiance(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], steps: usize) -> Rgb {
    let parts = sky_radiance_parts(m, luts, pos, view, sun, steps);
    parts.radiance(m.mie_phase(dot(view, sun)))
}

/// Aerial perspective between `pos` (metres from the sphere centre, inside the
/// atmosphere) and the point at distance `dist` (m) along `view`: in-scattered radiance
/// per unit TOA irradiance (aerosol phase applied) and the transmittance (true
/// extinction, per channel), with the integrand of [`sky_radiance_parts`] (delta-M weights
/// for the in-scatter). `steps` midpoint samples, uniform. The CPU reference for
/// `atmosphere.ap_volume` and the composite (atmosphere-0005).
pub fn aerial_perspective(m: &Model, luts: &Luts, pos: [f64; 3], view: [f64; 3], sun: [f64; 3], dist: f64, steps: usize) -> (Rgb, Rgb) {
    let cos_theta = dot(view, sun);
    let ph_r = rayleigh_phase(cos_theta);
    let ph_m = m.mie_phase(cos_theta);
    let mut lum = [0.0; 3];
    let mut thr = [1.0; 3];
    let mut thr_dm = [1.0; 3];
    let dt = dist / steps as f64;
    for s in 0..steps {
        let t = (s as f64 + 0.5) * dt;
        let p = [pos[0] + view[0] * t, pos[1] + view[1] * t, pos[2] + view[2] * t];
        let rp = dot(p, p).sqrt().max(m.bottom);
        let med = m.medium(rp - m.bottom);
        let mu_s = dot(p, sun) / dot(p, p).sqrt();
        let ts = luts.sun_transmittance_dm(m, rp, mu_s);
        let ms = luts.multiscatter(m, rp, mu_s);
        for c in 0..3 {
            let ext_dm = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
            let st_dm = (-ext_dm * dt).exp();
            let w = thr_dm[c] * (1.0 - st_dm) / ext_dm;
            lum[c] += w
                * (ts[c] * (med.sca_ray[c] * ph_r + med.sca_mie[c] * ph_m[c])
                    + ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * med.sca_mie[c]));
            thr[c] *= (-med.extinction[c] * dt).exp();
            thr_dm[c] *= st_dm;
        }
    }
    (lum, thr)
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
    let mut lum = [0.0; 3];
    let mut mie = [0.0; 3];
    let mut thr = [1.0; 3];
    let mut thr_dm = [1.0; 3];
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
        let ts = luts.sun_transmittance_dm(m, rp, mu_s);
        let ms = luts.multiscatter(m, rp, mu_s);
        for c in 0..3 {
            // Delta-M with the TMS correction (Nakajima and Tanaka 1988; atmosphere-0009):
            // scattering by less than FORWARD_PEAK_DEG leaves sky radiance unchanged, so the
            // aerosol forward fraction is taken out of the extinction along the view ray
            // and the sun path; single scattering keeps the full phase function. `thr`
            // (true extinction) only carries the ground, a surface seen through the air.
            let ext_dm = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
            let st = (-med.extinction[c] * dt).exp();
            let st_dm = (-ext_dm * dt).exp();
            let w = thr_dm[c] * (1.0 - st_dm) / ext_dm;
            lum[c] += w * (ts[c] * med.sca_ray[c] * ph_r + ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * med.sca_mie[c]));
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
        for c in 0..3 {
            lum[c] += thr[c] * ts[c] * mu_sg.max(0.0) * m.albedo[c] / PI;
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
            let l = |n| sky_radiance_parts(&m, &luts, obs, v, sun, n).radiance(m.mie_phase(dot(v, sun)))[1];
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

/// The direct sun's columns ([`path_columns`]) against Simpson's rule with 200,000 intervals,
/// from below the horizon to the zenith, at the heights of the sun table, in thin and thick
/// air: the light of every channel within 2e-4 of itself (plus 1% of the sun above the air).
/// The 4,001 samples it replaces are off by up to the second figure printed.
#[test]
fn direct_sun_is_converged() {
    let simpson = |m: &Model, r: f64, mu: f64, d: f64, n: usize| {
        let mut c = [0.0; 3];
        for i in 0..=n {
            let t = d * i as f64 / n as f64;
            let w = if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
            let q = m.densities((r * r + t * t + 2.0 * r * mu * t).sqrt() - m.bottom);
            for k in 0..3 {
                c[k] += w * q[k] * d / (3.0 * n as f64);
            }
        }
        c
    };
    let light = |m: &Model, c: Rgb| -> Rgb { std::array::from_fn(|k| (-(m.ray_sca[k] * c[0] + m.mie_ext[k] * c[1] + m.oz_abs[k] * c[2])).exp()) };
    let summer = AtmosphereParams::natural_present_slc_clean_summer();
    let (mut worst, mut old, mut samples) = (0.0f64, 0.0f64, 0);
    for p in [summer, AtmosphereParams::natural_present_slc().with_aod550(0.5), AtmosphereParams::natural_present_slc_exponential()] {
        let m = Model::direct(&p);
        for i in [0, 1, 4, 9, 15] {
            let r = m.bottom + 1.0 + 250.0 * f64::from(i);
            let dip = (m.bottom / r).acos().to_degrees();
            for el in [1e-4 - dip, 0.02 - 0.5 * dip, 0.0, 0.1, 0.5, 1.0, 3.0, 10.0, 35.0, 90.0] {
                let mu = f64::to_radians(el).sin();
                let d = m.distance_to_ground(r, mu).unwrap_or_else(|| m.distance_to_top(r, mu));
                let truth = light(&m, simpson(&m, r, mu, d, 200_000));
                let error = |c: Rgb| (0..3).map(|k| (light(&m, c)[k] - truth[k]).abs() / (truth[k] + 1e-2)).fold(0.0, f64::max);
                let e = error(path_columns(&m, r, mu, d));
                assert!(e < 2e-4, "height {} m, sun {el}: {e}", r - m.bottom);
                worst = worst.max(e);
                old = old.max(error(simpson(&m, r, mu, d, 4000)));
                samples += 1;
            }
        }
    }
    println!("{samples} paths: largest error {worst:.1e}, with 4,001 samples {old:.1e}");
    let (m, t) = (Model::new(&summer), std::time::Instant::now());
    (0..16).for_each(|i| { std::hint::black_box(simpson(&m, m.bottom + 250.0 * f64::from(i), 0.34, 2.8e5, 4000)); });
    println!("16 paths of 4,001 samples in {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
    let up = [0.0, 0.0, 1.0];
    for el in [20.0f64, 0.0] {
        let t = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(sunset_by_height(up, [el.to_radians().cos(), 0.0, el.to_radians().sin()], [1.0; 3], &summer, 250.0, 16));
        }
        println!("sun {el}: table of 16 heights in {:.3} ms", t.elapsed().as_secs_f64() * 50.0);
    }
}

/// The multiple-scattering table built at the far end of its radius step (4 km off) against the
/// one for the radius itself: far below the quadrature error above at every sun height.
#[test]
fn multiscatter_bears_a_rounded_radius() {
    use crate::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_RADIUS_STEP_M, MULTISCATTER_STEPS, multiscatter_params};
    let p = AtmosphereParams { bottom_radius_m: 6_371_990.0, ..AtmosphereParams::natural_present_slc_clean_summer() };
    let q = multiscatter_params(&p);
    assert!((p.bottom_radius_m - q.bottom_radius_m).abs() > 0.49 * MULTISCATTER_RADIUS_STEP_M);
    let t = build_transmittance_lut(&p, 256, 64, 200);
    let (w, h) = (28, 17);
    let table = |p| build_multiscatter_lut(p, &t, w, h, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let (a, b) = (table(&q), table(&p));
    for (lo, hi, limit) in [(-9.0, -5.0, 0.01), (-5.0, -2.0, 0.005), (-2.0, 90.0, 0.002)] {
        let mut worst = 0.0f64;
        for x in 0..w {
            let el = ms_mu_from_unit(unit_from_texel((x as f64 + 0.5) / w as f64, w as f64)).asin().to_degrees();
            for y in 0..5 {
                for c in 0..3 {
                    let psi = |l: &(Lut2, Lut2)| l.0.data[y * w + x][c] as f64 + 0.15 * l.1.data[y * w + x][c] as f64;
                    if el >= lo && el < hi {
                        worst = worst.max((psi(&a) / psi(&b) - 1.0).abs());
                    }
                }
            }
        }
        println!("sun {lo} to {hi} deg: largest change {:.3}%", 100.0 * worst);
        assert!(worst < limit, "sun {lo} to {hi}: {worst} over {limit}");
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
