//! Speed model (spec "Speed model and controls"): v = k * d_eff with
//! k <= R_max, where d_eff is the nearest-surface distance passed through an
//! asymmetric filter (drops instantly, rises with a 0.5 s time constant).

use crate::dmath::{exp, ln};
use crate::{D_MIN, DT};

/// Default rate: one decade of distance per 5 s (12 decades in 60 s).
pub const K_DEFAULT: f64 = 0.46;
/// Slowest user rate: one decade per 50 s.
pub const K_MIN: f64 = 0.046;
/// Load cap on v / d, 1/s: the S1 stress case (447 m/s at 100 m).
pub const R_MAX: f64 = 4.47;
/// Rise time constant of the distance filter, seconds.
pub const TAU_RISE: f64 = 0.5;
/// Easing time constant when the user changes k, seconds.
pub const TAU_K: f64 = 0.25;
/// Scroll step factor for k.
pub const K_STEP: f64 = 1.25;

#[derive(Clone, Debug)]
pub struct SpeedModel {
    /// Load cap on v / d.
    pub r_max: f64,
    k: f64,
    k_target: f64,
    d_eff: Option<f64>,
    rise_alpha: f64,
    k_alpha: f64,
}

impl SpeedModel {
    pub fn new(k: f64) -> Self {
        let k = k.clamp(K_MIN, R_MAX);
        SpeedModel {
            r_max: R_MAX,
            k,
            k_target: k,
            d_eff: None,
            rise_alpha: 1.0 - exp(-DT / TAU_RISE),
            k_alpha: 1.0 - exp(-DT / TAU_K),
        }
    }

    /// Current (eased) rate.
    pub fn k(&self) -> f64 {
        self.k
    }

    pub fn set_k_target(&mut self, k: f64) {
        self.k_target = k.clamp(K_MIN, self.r_max);
    }

    /// Scroll by `steps` (positive = faster), x1.25 per step.
    pub fn scroll(&mut self, steps: i32) {
        let mut k = self.k_target;
        for _ in 0..steps.unsigned_abs() {
            k = if steps > 0 { k * K_STEP } else { k / K_STEP };
        }
        self.set_k_target(k);
    }

    /// Advance one frame with the raw distance; returns d_eff.
    pub fn update(&mut self, d_raw: f64) -> f64 {
        // k eases in log space, so a x1.25 step feels the same at any k.
        if self.k != self.k_target {
            let lk = ln(self.k) + (ln(self.k_target) - ln(self.k)) * self.k_alpha;
            self.k = exp(lk);
            if (self.k - self.k_target).abs() <= 1e-12 * self.k_target {
                self.k = self.k_target;
            }
        }
        let d = match self.d_eff {
            Some(prev) if d_raw >= prev => prev + (d_raw - prev) * self.rise_alpha,
            _ => d_raw, // first frame, or the surface came closer: drop instantly
        };
        self.d_eff = Some(d);
        d.max(D_MIN)
    }

    /// Speed for the current frame, m/s.
    pub fn speed(&self, d_eff: f64) -> f64 {
        self.k.min(self.r_max) * d_eff
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_instantly_rises_with_tau() {
        let mut s = SpeedModel::new(R_MAX);
        assert_eq!(s.update(50.0), 50.0);
        assert_eq!(s.update(10.0), 10.0);
        // Step up 10 -> 1010: 63.2% after 0.5 s (50 frames).
        let mut d = 0.0;
        for _ in 0..50 {
            d = s.update(1010.0);
        }
        let frac = (d - 10.0) / 1000.0;
        assert!((frac - (1.0 - (-1.0f64).exp())).abs() < 1e-12, "{frac}");
    }

    #[test]
    fn scroll_clamps_to_range() {
        let mut s = SpeedModel::new(K_DEFAULT);
        s.scroll(100);
        for _ in 0..1000 {
            s.update(1.0);
        }
        assert_eq!(s.k(), R_MAX);
        s.scroll(-100);
        for _ in 0..1000 {
            s.update(1.0);
        }
        assert_eq!(s.k(), K_MIN);
    }
}
