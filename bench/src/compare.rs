//! `bench compare A B` (bench-0006): interleaved A/B blocks, effect size with a
//! bootstrap confidence interval, Mann-Whitney U and Wilcoxon signed-rank p values, a
//! verdict, and the minimum detectable effect of the run.
//!
//! Each arm is a long-lived child process (`<program> serve ...`) holding its own GPU
//! context, so the two builds alternate block by block (A B, B A, A B, ...) without
//! restarting: slow drifts (clock, temperature, other load) hit both arms of a pair
//! almost equally. This module holds the statistics; the process plumbing is in main.rs.

use serde_json::{Value, json};

use crate::stats::{bootstrap_ci, mann_whitney, median, robust_sd, signed_rank};

/// G1 (research 04 section 8): significance level for a verdict.
pub const ALPHA: f64 = 0.01;
/// Bootstrap resamples for the confidence interval.
const BOOT_REPS: usize = 4000;
const BOOT_SEED: u64 = 0x5717_be7c_0006;

/// One metric across the pairs: `a[i]` and `b[i]` are the per-block statistic (e.g. the
/// block's median GPU ms) of the two arms in pair `i`.
pub struct Series<'a> {
    pub name: &'a str,
    pub a: &'a [f64],
    pub b: &'a [f64],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Better,
    Worse,
    Same,
    Unknown,
}

impl Verdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Verdict::Better => "better",
            Verdict::Worse => "worse",
            Verdict::Same => "same",
            Verdict::Unknown => "unknown",
        }
    }
}

/// Result for one metric (lower is better for every bench timing).
pub struct Outcome {
    pub median_a: f64,
    pub median_b: f64,
    /// Paired effect: exp(median of ln(b_i / a_i)) - 1, as a fraction.
    pub effect: f64,
    pub ci: (f64, f64),
    pub p_mwu: f64,
    pub p_wsr: f64,
    /// Robust SD of the paired log ratios (the noise this run saw).
    pub sd_log: f64,
    /// Smallest true effect this many pairs detect with 80% power at `ALPHA`.
    pub mde: f64,
    pub verdict: Verdict,
}

/// Verdict rule. `worse`/`better`: the paired signed-rank test is significant at ALPHA,
/// the 95% CI excludes 0 and the effect exceeds `threshold`. `same`: the whole CI lies
/// inside +-threshold. Otherwise `unknown` (rerun with more pairs).
pub fn analyse(s: &Series, threshold: f64) -> Outcome {
    let n = s.a.len().min(s.b.len());
    let logr: Vec<f64> = (0..n).map(|i| (s.b[i] / s.a[i]).ln()).collect();
    let effect = median(&logr).exp_m1();
    let ci = bootstrap_ci(n, BOOT_REPS, 0.95, BOOT_SEED, |idx| median(&idx.iter().map(|&i| logr[i]).collect::<Vec<_>>()).exp_m1());
    let (_, p_mwu) = mann_whitney(&s.a[..n], &s.b[..n]);
    let (_, p_wsr) = signed_rank(&logr);
    let sd_log = robust_sd(&logr);
    let mde = mde(sd_log, n);
    let sig = p_wsr < ALPHA && (ci.0 > 0.0 || ci.1 < 0.0);
    let verdict = if sig && effect > threshold {
        Verdict::Worse
    } else if sig && effect < -threshold {
        Verdict::Better
    } else if ci.0 > -threshold && ci.1 < threshold {
        Verdict::Same
    } else {
        Verdict::Unknown
    };
    Outcome { median_a: median(&s.a[..n]), median_b: median(&s.b[..n]), effect, ci, p_mwu, p_wsr, sd_log, mde, verdict }
}

/// Minimum detectable effect for `n` pairs with paired log-ratio SD `sd_log`: normal
/// approximation (z_{1-ALPHA/2} + z_{0.8}) * sd / sqrt(n), inflated by 1/sqrt(0.955) for
/// the signed-rank test's efficiency. The exact test also cannot reach p < 0.01 with
/// fewer than 8 pairs (minimum p = 2 / 2^n), so the MDE is infinite there.
pub fn mde(sd_log: f64, n: usize) -> f64 {
    if n < 8 {
        return f64::INFINITY;
    }
    let z = 2.5758 + 0.8416;
    (z * sd_log / (n as f64).sqrt() / 0.955f64.sqrt()).exp_m1()
}

/// Overall verdict: `worse` if any gated metric is worse; `better` if the primary
/// metric is better and nothing gated is worse; `same` if every gated metric is same;
/// otherwise `unknown`.
pub fn overall(primary: &Verdict, gated: &[&Verdict]) -> Verdict {
    if gated.contains(&&Verdict::Worse) || *primary == Verdict::Worse {
        Verdict::Worse
    } else if *primary == Verdict::Better {
        Verdict::Better
    } else if *primary == Verdict::Same && gated.iter().all(|v| **v == Verdict::Same || **v == Verdict::Better) {
        Verdict::Same
    } else {
        Verdict::Unknown
    }
}

pub fn outcome_json(o: &Outcome, threshold: f64) -> Value {
    let r = |x: f64| if x.is_finite() { json!((x * 1e6).round() / 1e6) } else { Value::Null };
    json!({
        "median_a": r(o.median_a), "median_b": r(o.median_b),
        "effect": r(o.effect), "ci95": [r(o.ci.0), r(o.ci.1)],
        "p_mwu": r(o.p_mwu), "p_wsr": r(o.p_wsr),
        "sd_log": r(o.sd_log), "mde": r(o.mde), "threshold": threshold,
        "verdict": o.verdict.as_str(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_regression_is_worse() {
        let a: Vec<f64> = (0..10).map(|i| 1.6 + 0.01 * ((i * 7) % 5) as f64).collect();
        let b: Vec<f64> = a.iter().map(|x| x + 0.3).collect();
        let o = analyse(&Series { name: "gpu", a: &a, b: &b }, 0.02);
        assert_eq!(o.verdict, Verdict::Worse);
        assert!(o.effect > 0.17 && o.effect < 0.2, "{}", o.effect);
        assert!(o.p_mwu < 0.001 && o.p_wsr < 0.01);
    }

    #[test]
    fn identical_is_same() {
        let a: Vec<f64> = (0..10).map(|i| 1.6 + 0.002 * ((i * 7) % 5) as f64).collect();
        let b: Vec<f64> = a.iter().rev().copied().collect();
        let o = analyse(&Series { name: "gpu", a: &a, b: &b }, 0.02);
        assert_eq!(o.verdict, Verdict::Same);
    }

    #[test]
    fn mde_needs_eight_pairs() {
        assert!(mde(0.01, 7).is_infinite());
        let m = mde(0.01, 10);
        assert!(m > 0.01 && m < 0.012, "{m}");
    }
}
