//! Water surface BRDF, engine path (f32). Mirrors `shaders/water_surface.slang`
//! operation for operation, so CPU and GPU agree to rounding (ocean-0002).
//!
//! Model: Cox and Munk (1954) Gaussian slope distribution, anisotropic
//! (upwind, crosswind) and rotated to the local wind; exact unpolarised
//! Fresnel reflectance of a dielectric of index `n_water`; height-correlated
//! Smith shadowing-masking for the same Gaussian slopes (Smith 1967, Walter et
//! al. 2007 for the microfacet form). The glint BRDF is the microfacet form
//! `F p G / (4 cos_s cos_v cos^4 beta)`, which is Cox-Munk's glint formula
//! `rho_g = pi F p / (4 cos_s cos_v cos^4 beta)` divided by pi, times `G`.
//!
//! Frames: vectors are in the local tangent frame (x east, y north, z up);
//! `l` points to the sun, `v` to the viewer, both unit length.

use std::f32::consts::PI;

/// Refractive index of seawater (35 g/kg, visible); spec "What reality looks like".
pub const N_SEAWATER: f32 = 1.3395;
/// Floor on each slope-variance component. Cox-Munk's upwind fit is 0 at
/// W = 0; a floor keeps the distribution finite (rms tilt 1.8 deg).
pub const SIGMA2_MIN: f32 = 1.0e-3;

/// Cox-Munk mean square slopes for the local 10 m wind (m/s, east and north;
/// Cox-Munk measured at 12.5 m, the 10 m difference is about 2% and ignored).
/// `surfactant` in 0..1 blends the clean-surface fit to the slick fit.
/// Returns (sigma2_up, sigma2_cross, wind azimuth in radians from east).
pub fn slope_variance_total(wind10: [f32; 2], surfactant: f32) -> [f32; 3] {
    let w = (wind10[0] * wind10[0] + wind10[1] * wind10[1]).sqrt();
    let s = surfactant.clamp(0.0, 1.0);
    // Clean: up 3.16e-3 W, cross 0.003 + 1.92e-3 W. Slick: up 0.005 + 0.78e-3 W,
    // cross 0.003 + 0.84e-3 W (Cox and Munk 1954, JOSA 44, eqs. for clean and slick).
    let up = (1.0 - s) * (3.16e-3 * w) + s * (0.005 + 0.78e-3 * w);
    let cross = (1.0 - s) * (0.003 + 1.92e-3 * w) + s * (0.003 + 0.84e-3 * w);
    let dir = if w > 0.0 {
        wind10[1].atan2(wind10[0])
    } else {
        0.0
    };
    [up.max(SIGMA2_MIN), cross.max(SIGMA2_MIN), dir]
}

/// `sigma2_brdf = sigma2_total - sigma2_resolved` per component (Decision 4),
/// floored at `SIGMA2_MIN`. The floor is a guard, not the contract: the
/// resolved share from `spectrum::slope_variance_resolved` is a fraction of the
/// total by construction, so the unclamped difference is never negative.
pub fn sigma2_brdf(total: [f32; 3], resolved: [f32; 2]) -> [f32; 3] {
    [
        (total[0] - resolved[0]).max(SIGMA2_MIN),
        (total[1] - resolved[1]).max(SIGMA2_MIN),
        total[2],
    ]
}

/// Unpolarised Fresnel reflectance of a dielectric interface (air to index
/// `n`) for the cosine of the incidence angle.
pub fn fresnel(cos_i: f32, n: f32) -> f32 {
    let c = cos_i.clamp(0.0, 1.0);
    let g2 = n * n - 1.0 + c * c;
    if g2 <= 0.0 {
        return 1.0;
    }
    let g = g2.sqrt();
    let a = (g - c) / (g + c);
    let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
    0.5 * a * a * (1.0 + b * b)
}

/// Complementary error function, Numerical Recipes `erfcc` (Chebyshev fit,
/// fractional error below 1.2e-7 for x >= 0). Same polynomial in Slang.
/// Coefficients kept as published, so they read against the source.
#[allow(clippy::excessive_precision)]
pub fn erfc_approx(x: f32) -> f32 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = -z * z - 1.265_512_2
        + t * (1.000_023_7
            + t * (0.374_091_96
                + t * (0.096_784_18
                    + t * (-0.186_288_06
                        + t * (0.278_868_07
                            + t * (-1.135_203_98
                                + t * (1.488_515_87 + t * (-0.822_152_23 + t * 0.170_872_77))))))));
    let r = t * poly.exp();
    if x >= 0.0 { r } else { 2.0 - r }
}

/// Slope variance along the azimuth of direction `w` (projected onto the
/// tangent plane), for the rotated anisotropic Gaussian.
pub fn sigma2_along(w: [f32; 3], s: [f32; 3]) -> f32 {
    let (sd, cd) = s[2].sin_cos();
    let h2 = w[0] * w[0] + w[1] * w[1];
    if h2 <= 0.0 {
        return s[0];
    }
    let cu = (w[0] * cd + w[1] * sd) / h2.sqrt();
    let cu2 = cu * cu;
    s[0] * cu2 + s[1] * (1.0 - cu2)
}

/// Smith Lambda for Gaussian (Beckmann-type) slopes:
/// Lambda = (exp(-a^2) / (a sqrt(pi)) - erfc(a)) / 2, a = cot(theta) / sqrt(2 sigma2).
pub fn smith_lambda(w: [f32; 3], s: [f32; 3]) -> f32 {
    let cos_t = w[2];
    if cos_t >= 1.0 {
        return 0.0;
    }
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let a = cos_t / (sin_t * (2.0 * sigma2_along(w, s)).sqrt());
    if a > 6.0 {
        return 0.0; // Lambda < 1e-17
    }
    0.5 * ((-a * a).exp() / (a * PI.sqrt()) - erfc_approx(a))
}

/// Cox-Munk slope probability density p(z_up, z_cross) (per unit slope^2).
pub fn slope_pdf(zx: f32, zy: f32, s: [f32; 3]) -> f32 {
    let (sd, cd) = s[2].sin_cos();
    let zu = zx * cd + zy * sd;
    let zc = -zx * sd + zy * cd;
    (-0.5 * (zu * zu / s[0] + zc * zc / s[1])).exp() / (2.0 * PI * (s[0] * s[1]).sqrt())
}

/// Glint BRDF (1/sr): Cox-Munk distribution, Fresnel, height-correlated Smith
/// shadowing-masking. `s` = (sigma2_up, sigma2_cross, wind azimuth).
pub fn water_brdf_glint(n_water: f32, s: [f32; 3], l: [f32; 3], v: [f32; 3]) -> f32 {
    if l[2] <= 0.0 || v[2] <= 0.0 {
        return 0.0;
    }
    let hx = l[0] + v[0];
    let hy = l[1] + v[1];
    let hz = l[2] + v[2];
    let inv = 1.0 / (hx * hx + hy * hy + hz * hz).sqrt();
    let (hx, hy, hz) = (hx * inv, hy * inv, hz * inv);
    let p = slope_pdf(-hx / hz, -hy / hz, s);
    let f = fresnel(l[0] * hx + l[1] * hy + l[2] * hz, n_water);
    let g = 1.0 / (1.0 + smith_lambda(l, s) + smith_lambda(v, s));
    let c2 = hz * hz;
    f * p * g / (4.0 * l[2] * v[2] * c2 * c2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresnel_normal_incidence() {
        // R0 = ((n-1)/(n+1))^2: 0.0211 for 1.3395, 0.0204 for 1.333 (spec table).
        assert!((fresnel(1.0, N_SEAWATER) - 0.02113).abs() < 1e-4);
        assert!((fresnel(1.0, 1.333) - 0.02037).abs() < 1e-4);
        assert!((fresnel(0.0, N_SEAWATER) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn erfc_matches_libm() {
        // Relative accuracy where it matters for Lambda (a <= 4), absolute beyond.
        for i in 0..400 {
            let x = -2.0 + i as f32 * 0.015;
            let e = libm::erfc(x as f64);
            assert!(((erfc_approx(x) as f64 - e) / e).abs() < 3e-6, "x {x}");
        }
        for i in 0..100 {
            let x = 4.0 + i as f32 * 0.02;
            assert!(
                (erfc_approx(x) as f64 - libm::erfc(x as f64)).abs() < 1e-12,
                "x {x}"
            );
        }
    }

    #[test]
    fn spec_glint_numbers() {
        // Spec: sun and view at 30 deg, specular point: rho_g = 0.19 at 7 m/s, 0.54 at 2 m/s.
        // The spec used the normal-incidence R0 = 0.0211; at the 30 deg facet incidence
        // F = 0.0221, so the exact values are 0.1935 and 0.5605 (4.7% higher).
        let t = 30f32.to_radians();
        let l = [t.sin(), 0.0, t.cos()];
        let v = [-t.sin(), 0.0, t.cos()];
        for (w, want) in [(7.0, 0.1935), (2.0, 0.5605)] {
            let s = slope_variance_total([w, 0.0], 0.0);
            let rho_g = PI * water_brdf_glint(N_SEAWATER, s, l, v);
            assert!((rho_g - want).abs() < 0.002, "W {w}: {rho_g}");
        }
    }
}
