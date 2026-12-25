//! Slope budget between explicit waves and the BRDF (Decision 4), f64.
//!
//! The spec assumed the Elfouhaily et al. (1997) unified spectrum never
//! exceeds Cox-Munk's mean square slope, so `sigma2_total - sigma2_resolved`
//! would stay positive. Measured here (`mss_band` over the whole spectrum,
//! test `elfouhaily_exceeds_cox_munk`): it does exceed it, for example by 9% in
//! total and 13% upwind at 7 m/s fully developed. So the resolved share is
//! defined as a fraction of Cox-Munk instead (`slope_variance_resolved`): the
//! spectrum only says *which fraction* of the slope variance a footprint
//! resolves; Cox-Munk fixes the total. `sigma2_brdf >= 0` then holds by
//! construction and the block-mean radiance cannot change between bands.
//!
//! Spectrum: Elfouhaily, Chapron, Katsaros and Vandemark 1997, JGR 102(C7),
//! omnidirectional curvature B = B_l + B_h (eqs. 31-44), spreading
//! Delta(k) = tanh(a0 + a_p (c/c_p)^2.5 + a_m (c_m/c)^2.5) (eq. 57), with the
//! L_PM factor on B_h as in Bruneton et al. 2010's implementation.

const G: f64 = 9.81;
const KM: f64 = 370.0; // rad/m, capillary-gravity minimum phase speed wavenumber
const CM: f64 = 0.23; // m/s, minimum phase speed

fn omega(k: f64) -> f64 {
    (G * k * (1.0 + (k / KM) * (k / KM))).sqrt()
}

/// Curvature spectrum B(k) = k^3 S(k) (omnidirectional) and spreading Delta(k),
/// for 10 m wind `u10` (m/s) and inverse wave age `om` (0.84 fully developed).
pub fn elfouhaily(k: f64, u10: f64, om: f64) -> (f64, f64) {
    let c = omega(k) / k;
    let kp = G * (om / u10) * (om / u10);
    let cp = omega(kp) / kp;
    let z0 = 3.7e-5 * u10 * u10 / G * (u10 / cp).powf(0.9);
    let u_star = 0.41 * u10 / (10.0 / z0).ln();
    let lpm = (-1.25 * (kp / k) * (kp / k)).exp();
    let gamma = if om < 1.0 {
        1.7
    } else {
        1.7 + 6.0 * om.log10()
    };
    let sigma = 0.08 * (1.0 + 4.0 / om.powi(3));
    let big_g = (-(((k / kp).sqrt() - 1.0).powi(2)) / (2.0 * sigma * sigma)).exp();
    let jp = gamma.powf(big_g);
    let fp = lpm * jp * (-om / 10f64.sqrt() * ((k / kp).sqrt() - 1.0)).exp();
    let alpha_p = 6e-3 * om.sqrt();
    let bl = 0.5 * alpha_p * cp / c * fp;
    // Eq. 44 turns negative for u* < c_m / e (below about 2.5 m/s wind): clamped to 0.
    let alpha_m = (0.01
        * if u_star < CM {
            1.0 + (u_star / CM).ln()
        } else {
            1.0 + 3.0 * (u_star / CM).ln()
        })
    .max(0.0);
    let fm = (-0.25 * (k / KM - 1.0).powi(2)).exp();
    let bh = 0.5 * alpha_m * CM / c * fm * lpm;
    let a0 = 2f64.ln() / 4.0;
    let am = 0.13 * u_star / CM;
    let delta = (a0 + 4.0 * (c / cp).powf(2.5) + am * (CM / c).powf(2.5)).tanh();
    (bl + bh, delta)
}

/// Mean square slopes (upwind, crosswind) of the Elfouhaily spectrum between
/// wavenumbers `k_lo` and `k_hi` (rad/m). With spreading (1 + Delta cos 2 phi) / (2 pi),
/// mss_up = integral of B (1/2 + Delta/4) d ln k, mss_cross with (1/2 - Delta/4).
pub fn mss_band(u10: f64, om: f64, k_lo: f64, k_hi: f64) -> (f64, f64) {
    if k_hi <= k_lo {
        return (0.0, 0.0);
    }
    let n = 2000;
    let (a, b) = (k_lo.ln(), k_hi.ln());
    let h = (b - a) / n as f64;
    let (mut up, mut cr) = (0.0, 0.0);
    for i in 0..n {
        let k = (a + (i as f64 + 0.5) * h).exp();
        let (bk, d) = elfouhaily(k, u10, om);
        up += bk * (0.5 + 0.25 * d);
        cr += bk * (0.5 - 0.25 * d);
    }
    (up * h, cr * h)
}

/// Integration limits that contain the whole spectrum (rad/m).
pub const K_MIN: f64 = 1e-4;
pub const K_MAX: f64 = 1e5;

/// Resolved slope variance (up, cross) for waves explicitly drawn up to
/// wavenumber `k_cut` (set by the footprint: about pi / (2 footprint)):
/// Cox-Munk's total times the fraction of the spectrum's slope variance below
/// `k_cut`. Never exceeds the total, so `brdf::sigma2_brdf` needs no clamp.
pub fn slope_variance_resolved(total: [f32; 3], u10: f64, om: f64, k_cut: f64) -> [f32; 2] {
    if u10 <= 0.0 {
        return [0.0, 0.0];
    }
    let (tu, tc) = mss_band(u10, om, K_MIN, K_MAX);
    // near 1 mm/s and below, every term of the spectrum underflows: nothing to resolve, not 0 / 0
    if tu <= 0.0 || tc <= 0.0 {
        return [0.0, 0.0];
    }
    let (ru, rc) = mss_band(u10, om, K_MIN, k_cut.min(K_MAX));
    [
        (total[0] as f64 * (ru / tu)) as f32,
        (total[1] as f64 * (rc / tc)) as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brdf::slope_variance_total;

    /// A wind of 1 mm/s gave 0 / 0 = NaN (audit-ocean).
    #[test]
    fn resolved_slope_is_finite_in_a_near_calm() {
        for w in [0.0, 1e-6, 1e-4, 1e-3, 2e-3, 0.1, 1.0] {
            let total = slope_variance_total([w as f32, 0.0], 0.0);
            let r = slope_variance_resolved(total, w, 0.84, 10.0);
            assert!((0.0..=total[0]).contains(&r[0]) && (0.0..=total[1]).contains(&r[1]), "u10 {w}: {r:?}");
        }
    }

    /// Records the measured falsification of the spec's assumption, so a
    /// change to the spectrum that fixes (or worsens) it is noticed.
    #[test]
    fn elfouhaily_exceeds_cox_munk() {
        let (up, cr) = mss_band(7.0, 0.84, K_MIN, K_MAX);
        let tot = up + cr;
        let cm_tot = 0.003 + 5.12e-3 * 7.0;
        let cm_up = 3.16e-3 * 7.0;
        assert!(
            tot > cm_tot * 1.05 && tot < cm_tot * 1.15,
            "total {tot} vs {cm_tot}"
        );
        assert!(up > cm_up * 1.05, "up {up} vs {cm_up}");
    }

    #[test]
    fn sigma2_brdf_never_negative() {
        for &w in &[0.5f64, 1.0, 2.0, 4.0, 7.0, 10.0, 15.0, 20.0, 25.0] {
            for &om in &[0.84f64, 1.0, 2.0, 3.5, 5.0] {
                let total = slope_variance_total([w as f32, 0.0], 0.0);
                for e in (-30..=40).step_by(5) {
                    let k_cut = 10f64.powf(e as f64 / 10.0);
                    let r = slope_variance_resolved(total, w, om, k_cut);
                    assert!(r[0] >= 0.0 && r[1] >= 0.0, "W {w} om {om} k {k_cut}: {r:?}");
                    // Unclamped residual, the contract itself.
                    assert!(
                        total[0] - r[0] >= -1e-7 && total[1] - r[1] >= -1e-7,
                        "W {w} om {om} k {k_cut}: {r:?}"
                    );
                }
            }
        }
    }
}
