//! f64 references for the water BRDF (ocean-0002). Written independently of
//! the engine path in `brdf.rs`: angles instead of half vectors, libm `erfc`
//! instead of the polynomial, f64 throughout.

use std::f64::consts::PI;

/// Exact unpolarised Fresnel reflectance (f64), from the s and p amplitudes.
pub fn fresnel64(cos_i: f64, n: f64) -> f64 {
    let ci = cos_i.clamp(0.0, 1.0);
    let si2 = 1.0 - ci * ci;
    let ct2 = 1.0 - si2 / (n * n);
    if ct2 <= 0.0 {
        return 1.0;
    }
    let ct = ct2.sqrt();
    let rs = (ci - n * ct) / (ci + n * ct);
    let rp = (n * ci - ct) / (n * ci + ct);
    0.5 * (rs * rs + rp * rp)
}

/// Slope variances (sigma2_up, sigma2_cross) and wind azimuth, f64.
#[derive(Clone, Copy, Debug)]
pub struct Slopes {
    pub up: f64,
    pub cross: f64,
    pub dir: f64,
}

impl Slopes {
    pub fn from_engine(s: [f32; 3]) -> Self {
        Slopes {
            up: s[0] as f64,
            cross: s[1] as f64,
            dir: s[2] as f64,
        }
    }
    fn along(&self, azimuth: f64) -> f64 {
        let c = (azimuth - self.dir).cos();
        self.up * c * c + self.cross * (1.0 - c * c)
    }
    pub fn pdf(&self, zx: f64, zy: f64) -> f64 {
        let (sd, cd) = self.dir.sin_cos();
        let zu = zx * cd + zy * sd;
        let zc = -zx * sd + zy * cd;
        (-0.5 * (zu * zu / self.up + zc * zc / self.cross)).exp()
            / (2.0 * PI * (self.up * self.cross).sqrt())
    }
    /// Smith Lambda for direction (zenith, azimuth), exact erfc.
    pub fn lambda(&self, zenith: f64, azimuth: f64) -> f64 {
        if zenith <= 0.0 {
            return 0.0;
        }
        let a = 1.0 / (zenith.tan() * (2.0 * self.along(azimuth)).sqrt());
        0.5 * ((-a * a).exp() / (a * PI.sqrt()) - libm::erfc(a))
    }
}

/// Cox-Munk glint reflectance factor rho_g = pi F(omega) p(z) / (4 cos ts cos tv cos^4 beta),
/// times the height-correlated Smith factor when `shadowing`. Angles in radians;
/// azimuths in the same frame as `s.dir`. The facet slopes are Cox-Munk's
/// z_x = -(sin ts cos ps + sin tv cos pv) / (cos ts + cos tv) (and y), the
/// incidence angle from cos(2 omega) = l . v.
pub fn rho_g(n: f64, s: Slopes, ts: f64, ps: f64, tv: f64, pv: f64, shadowing: bool) -> f64 {
    let (cs, cv) = (ts.cos(), tv.cos());
    if cs <= 0.0 || cv <= 0.0 {
        return 0.0;
    }
    let den = cs + cv;
    let zx = -(ts.sin() * ps.cos() + tv.sin() * pv.cos()) / den;
    let zy = -(ts.sin() * ps.sin() + tv.sin() * pv.sin()) / den;
    let cos_beta = 1.0 / (1.0 + zx * zx + zy * zy).sqrt();
    let cos2w = cs * cv + ts.sin() * tv.sin() * (ps - pv).cos();
    let omega = 0.5 * cos2w.clamp(-1.0, 1.0).acos();
    let mut r = PI * fresnel64(omega.cos(), n) * s.pdf(zx, zy) / (4.0 * cs * cv * cos_beta.powi(4));
    if shadowing {
        r /= 1.0 + s.lambda(ts, ps) + s.lambda(tv, pv);
    }
    r
}

/// Zenith and azimuth of a unit vector in a local frame (z up).
pub fn angles(w: [f64; 3]) -> (f64, f64) {
    (w[2].clamp(-1.0, 1.0).acos(), w[1].atan2(w[0]))
}

/// Gauss-Legendre nodes and weights on [-1, 1] (Newton on P_n).
pub fn gauss_legendre(n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut x = vec![0.0; n];
    let mut w = vec![0.0; n];
    for i in 0..n {
        let mut z = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        for _ in 0..100 {
            let (mut p1, mut p2) = (1.0, 0.0);
            for j in 0..n {
                let p3 = p2;
                p2 = p1;
                p1 = ((2 * j + 1) as f64 * z * p2 - j as f64 * p3) / (j + 1) as f64;
            }
            let pp = n as f64 * (z * p1 - p2) / (z * z - 1.0);
            let dz = p1 / pp;
            z -= dz;
            if dz.abs() < 1e-15 {
                x[i] = z;
                w[i] = 2.0 / ((1.0 - z * z) * pp * pp);
                break;
            }
        }
    }
    (x, w)
}

/// Directional-hemispherical albedo of a BRDF for sun zenith `ts` (sun at
/// azimuth 0): integral of brdf(l, v) cos tv over the upper hemisphere.
/// Gauss-Legendre in cos tv (n_mu nodes) times midpoint in azimuth (n_phi).
pub fn hemispherical_albedo(
    ts: f64,
    n_mu: usize,
    n_phi: usize,
    brdf: impl Fn([f64; 3], [f64; 3]) -> f64,
) -> f64 {
    let (x, w) = gauss_legendre(n_mu);
    let l = [ts.sin(), 0.0, ts.cos()];
    let mut sum = 0.0;
    for (xi, wi) in x.iter().zip(&w) {
        let mu = 0.5 * (xi + 1.0);
        let st = (1.0 - mu * mu).max(0.0).sqrt();
        let mut ring = 0.0;
        for k in 0..n_phi {
            let p = 2.0 * PI * (k as f64 + 0.5) / n_phi as f64;
            ring += brdf(l, [st * p.cos(), st * p.sin(), mu]);
        }
        sum += 0.5 * wi * mu * ring * 2.0 * PI / n_phi as f64;
    }
    sum
}

/// Fresnel-weighted albedo of the Cox-Munk surface by integration over facet
/// slopes (no view integral): the flux on facets with slope z is
/// p(z) (l_z - z . l_h)+ per unit horizontal area, normalised by
/// cos ts (1 + Lambda(l)) so the illuminated (Smith) projected area is exactly
/// the beam cross-section; each facet reflects F(n . l) of it. Reflections
/// that leave below the horizon or hit another facet are still counted (this
/// is the single-scattering energy the BRDF should carry).
pub fn slope_space_albedo(n: f64, s: Slopes, ts: f64, steps: usize) -> f64 {
    let l = [ts.sin(), 0.0, ts.cos()];
    let span = 7.0 * s.up.max(s.cross).sqrt();
    let h = 2.0 * span / steps as f64;
    let mut sum = 0.0;
    for i in 0..steps {
        let zx = -span + (i as f64 + 0.5) * h;
        for j in 0..steps {
            let zy = -span + (j as f64 + 0.5) * h;
            let proj = l[2] - zx * l[0] - zy * l[1]; // (n . l) / cos beta, n = (-zx, -zy, 1) cos beta
            if proj <= 0.0 {
                continue;
            }
            let cos_beta = 1.0 / (1.0 + zx * zx + zy * zy).sqrt();
            sum += s.pdf(zx, zy) * proj * fresnel64(proj * cos_beta, n);
        }
    }
    sum * h * h / (l[2] * (1.0 + s.lambda(ts, 0.0)))
}

/// Jin et al. surface direct albedo (Fresnel part), the COART fit
/// alpha = r_f(n, mu) - r_f(n, mu) / r_f(1.34, mu) f(mu, sigma), with
/// sigma^2 = 0.003 + 0.00512 W. Coefficients p0..p10 from Jin, Charlock and
/// Rutledge 2006 (AMS 12th Conf. Atmospheric Radiation, paper 5.5, eq. 1); the
/// same function (prefactor rescaled by 1.72 inside p0..p5 and exp(p6)) is used
/// by Jin et al. 2011 (Opt. Express 19) and Seferian et al. 2018 (GMD 11).
pub fn jin_surface_direct(n: f64, mu: f64, wind: f64) -> f64 {
    const P: [f64; 11] = [
        0.0088445, -1.03884, 4.008862, -4.98572, 2.366114, -4.4432, 0.70689245, -7.840964,
        -3.5638735, -2.358853, 10.05397,
    ];
    let sigma = (0.003 + 0.00512 * wind).sqrt();
    let f =
        (P[0] + P[1] * mu + P[2] * mu * mu + P[3] * mu.powi(3) + P[4] * sigma + P[5] * mu * sigma)
            * (P[6] + P[7] * mu + P[8] * mu * mu + P[9] * sigma + P[10] * mu * sigma).exp();
    let rf = fresnel64(mu, n);
    rf - rf / fresnel64(mu, 1.34) * f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauss_legendre_integrates_polynomials() {
        let (x, w) = gauss_legendre(8);
        let s: f64 = x.iter().zip(&w).map(|(x, w)| w * x.powi(6)).sum();
        assert!((s - 2.0 / 7.0).abs() < 1e-13);
    }

    #[test]
    fn fresnel_routes_agree() {
        for i in 0..=100 {
            let c = i as f64 / 100.0;
            let a = fresnel64(c, 1.3395);
            let b = crate::brdf::fresnel(c as f32, 1.3395) as f64;
            assert!((a - b).abs() < 2e-6 * a.max(1e-3), "cos {c}: {a} {b}");
        }
    }

    #[test]
    fn jin_flat_is_fresnel() {
        // f(mu, sigma) is not exactly 0 at W = 0 (sigma = 0.055); check the
        // fit stays within 5% of flat Fresnel at high sun, as Jin's Fig. 5.
        let a = jin_surface_direct(1.34, 1.0, 0.0);
        assert!((a - fresnel64(1.0, 1.34)).abs() < 0.05 * a, "{a}");
    }
}
