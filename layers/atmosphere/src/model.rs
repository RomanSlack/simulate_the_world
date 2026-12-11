//! CPU (f64) version of the atmosphere model: the numerical reference for the GPU LUTs
//! (`atmosphere.transmittance_err`), CPU builders for the same LUTs, and a LUT-based sky
//! ray march used for the reference comparison and gallery renders. Mirrors
//! shaders/atmosphere.slang; units are metres.

use crate::params::AtmosphereParams;
use std::f64::consts::PI;

pub type Rgb = [f64; 3];

/// f64 copy of the parameters in metres.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub bottom: f64,
    pub top: f64,
    pub ground_alt: f64,
    pub ray_sca: Rgb,
    pub ray_h: f64,
    pub mie_sca: Rgb,
    pub mie_ext: Rgb,
    pub mie_h: f64,
    pub mie_g: f64,
    pub mie_table: Option<&'static crate::params::MiePhaseTable>,
    pub oz_abs: Rgb,
    pub oz_peak: f64,
    pub oz_half: f64,
    pub albedo: Rgb,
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
        Self {
            bottom: p.bottom_radius_m as f64,
            top: p.top_radius_m(),
            ground_alt: p.ground_altitude_m as f64,
            ray_sca: f3(p.rayleigh_scattering),
            ray_h: p.rayleigh_scale_height_m as f64,
            mie_sca: f3(p.mie_scattering),
            mie_ext: f3(p.mie_extinction),
            mie_h: p.mie_scale_height_m as f64,
            mie_g: p.mie_g as f64,
            mie_table: p.mie_phase_table,
            oz_abs: f3(p.ozone_absorption),
            oz_peak: p.ozone_peak_m as f64,
            oz_half: p.ozone_half_width_m as f64,
            albedo: f3(p.ground_albedo),
        }
    }

    /// Medium at height `h` above the local ground.
    pub fn medium(&self, h: f64) -> Medium {
        let alt = h + self.ground_alt;
        let d_ray = (-alt / self.ray_h).exp();
        let d_mie = (-h.max(0.0) / self.mie_h).exp();
        let d_oz = (1.0 - (alt - self.oz_peak).abs() / self.oz_half).max(0.0);
        let mut m = Medium { sca_ray: [0.0; 3], sca_mie: [0.0; 3], extinction: [0.0; 3] };
        for c in 0..3 {
            m.sca_ray[c] = self.ray_sca[c] * d_ray;
            m.sca_mie[c] = self.mie_sca[c] * d_mie;
            m.extinction[c] = m.sca_ray[c] + self.mie_ext[c] * d_mie + self.oz_abs[c] * d_oz;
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
        let n = steps.max(2).next_multiple_of(2);
        let dt = dist / n as f64;
        let mut tau = [0.0; 3];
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
        }
        tau.map(|x| x * dt / 3.0)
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
/// irradiance per channel (from `celestial`) times the transmittance towards the sun,
/// zero when the ground blocks the sun.
pub fn sun_irradiance_at(pos: [f64; 3], sun_dir: [f64; 3], solar_toa: [f32; 3], p: &AtmosphereParams) -> [f32; 3] {
    let t = transmittance(pos, sun_dir, p);
    let m = Model::new(p);
    let (r, mu) = r_mu(pos, sun_dir);
    if r <= m.top && m.distance_to_ground(r, mu).is_some() {
        return [0.0; 3];
    }
    [t[0] * solar_toa[0], t[1] * solar_toa[1], t[2] * solar_toa[2]]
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
        let x = (mu_s * 0.5 + 0.5).clamp(0.0, 1.0);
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
        let x = (u * self.width as f64 - 0.5).clamp(0.0, (self.width - 1) as f64);
        let y = (v * self.height as f64 - 0.5).clamp(0.0, (self.height - 1) as f64);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let t = |xx: usize, yy: usize| self.data[yy * self.width + xx];
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let a = t(x0, y0)[c] as f64 * (1.0 - fx) + t(x1, y0)[c] as f64 * fx;
            let b = t(x0, y1)[c] as f64 * (1.0 - fx) + t(x1, y1)[c] as f64 * fx;
            *o = a * (1.0 - fy) + b * fy;
        }
        out
    }
}

/// The pair of LUTs a consumer samples.
#[derive(Clone, Debug)]
pub struct Luts {
    pub transmittance: Lut2,
    pub multiscatter: Lut2,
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

    pub fn multiscatter(&self, m: &Model, r: f64, mu_s: f64) -> Rgb {
        let (u, v) = m.multiscatter_uv(r, mu_s, self.multiscatter.width as f64, self.multiscatter.height as f64);
        self.multiscatter.sample(u, v)
    }
}

/// CPU transmittance LUT (same mapping and encoding as the GPU pass: ln(optical depth),
/// floored at 1e-12), Simpson quadrature in f64.
pub fn build_transmittance_lut(p: &AtmosphereParams, w: usize, h: usize, steps: usize) -> Lut2 {
    let m = Model::new(p);
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (r, mu) = m.transmittance_r_mu((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64, w as f64, h as f64);
            let d = m.distance_to_top(r, mu);
            let t = m.optical_depth(r, mu, d, steps).map(|tau| tau.max(1e-12).ln() as f32);
            data.push([t[0], t[1], t[2], 1.0]);
        }
    }
    Lut2 { width: w, height: h, data }
}

/// CPU multiple-scattering LUT (Hillaire 2020 section 5.5), `dirs_sqrt`^2 directions and
/// `steps` midpoint samples per ray, sun transmittance from `trans`.
pub fn build_multiscatter_lut(p: &AtmosphereParams, trans: &Lut2, w: usize, h: usize, dirs_sqrt: usize, steps: usize) -> Lut2 {
    let m = Model::new(p);
    let luts = Luts { transmittance: trans.clone(), multiscatter: Lut2 { width: 1, height: 1, data: vec![[0.0; 4]] } };
    let mut data = Vec::with_capacity(w * h);
    let iso = 1.0 / (4.0 * PI);
    for y in 0..h {
        for x in 0..w {
            let mu_s = unit_from_texel((x as f64 + 0.5) / w as f64, w as f64) * 2.0 - 1.0;
            let r = (m.bottom + unit_from_texel((y as f64 + 0.5) / h as f64, h as f64) * (m.top - m.bottom))
                .clamp(m.bottom + 1.0, m.top - 1.0);
            let sun = [(1.0 - mu_s * mu_s).max(0.0).sqrt(), 0.0, mu_s];
            let mut l_sum = [0.0; 3];
            let mut f_sum = [0.0; 3];
            for k in 0..dirs_sqrt * dirs_sqrt {
                let (i, j) = (k % dirs_sqrt, k / dirs_sqrt);
                let phi = 2.0 * PI * (i as f64 + 0.5) / dirs_sqrt as f64;
                let ct = 1.0 - 2.0 * (j as f64 + 0.5) / dirs_sqrt as f64;
                let st = (1.0 - ct * ct).max(0.0).sqrt();
                let dir = [st * phi.cos(), st * phi.sin(), ct];
                let ground = m.distance_to_ground(r, ct);
                let t_max = ground.unwrap_or_else(|| m.distance_to_top(r, ct));
                let dt = t_max / steps as f64;
                let mut thr = [1.0; 3];
                for s in 0..steps {
                    let t = (s as f64 + 0.5) * dt;
                    let pp = [dir[0] * t, dir[1] * t, r + dir[2] * t];
                    let rp = dot(pp, pp).sqrt();
                    let med = m.medium(rp - m.bottom);
                    let ts = luts.sun_transmittance(&m, rp, dot(pp, sun) / rp);
                    for c in 0..3 {
                        let sca = med.sca_ray[c] + med.sca_mie[c];
                        let st = (-med.extinction[c] * dt).exp();
                        let ext = med.extinction[c].max(1e-12);
                        l_sum[c] += thr[c] * ts[c] * sca * iso * (1.0 - st) / ext;
                        f_sum[c] += thr[c] * sca * (1.0 - st) / ext;
                        thr[c] *= st;
                    }
                }
                if let Some(dg) = ground {
                    let pg = [dir[0] * dg, dir[1] * dg, r + dir[2] * dg];
                    let n = dot(pg, pg).sqrt();
                    let mu_sg = dot(pg, sun) / n;
                    let ts = luts.sun_transmittance(&m, m.bottom, mu_sg);
                    for c in 0..3 {
                        l_sum[c] += thr[c] * ts[c] * mu_sg.max(0.0) * m.albedo[c] / PI;
                    }
                }
            }
            let nd = (dirs_sqrt * dirs_sqrt) as f64;
            let psi: Vec<f32> = (0..3).map(|c| ((l_sum[c] / nd) / (1.0 - f_sum[c] / nd)) as f32).collect();
            data.push([psi[0], psi[1], psi[2], 1.0]);
        }
    }
    Lut2 { width: w, height: h, data }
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
    // Non-uniform steps: denser near the start, where the camera's own air is densest.
    let n = steps as f64;
    let mut t_prev = 0.0;
    for s in 0..steps {
        let t1 = t_max * ((s as f64 + 1.0) / n).powi(2);
        let dt = t1 - t_prev;
        let t = t_prev + 0.5 * dt;
        t_prev = t1;
        let p = [o[0] + view[0] * t, o[1] + view[1] * t, o[2] + view[2] * t];
        let rp = dot(p, p).sqrt();
        let med = m.medium(rp - m.bottom);
        let mu_s = dot(p, sun) / rp;
        let ts = luts.sun_transmittance(m, rp, mu_s);
        let ms = luts.multiscatter(m, rp, mu_s);
        for c in 0..3 {
            let s_in = ts[c] * med.sca_ray[c] * ph_r + ms[c] * (med.sca_ray[c] + med.sca_mie[c]);
            let st = (-med.extinction[c] * dt).exp();
            let w = thr[c] * (1.0 - st) / med.extinction[c].max(1e-12);
            lum[c] += w * s_in;
            mie[c] += w * ts[c] * med.sca_mie[c];
            thr[c] *= st;
        }
    }
    if let Some(dg) = ground {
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
