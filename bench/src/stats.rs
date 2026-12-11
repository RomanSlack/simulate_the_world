//! Percentiles by nearest rank (bench README rule 9).

use serde_json::{Value, json};

/// Nearest-rank percentile, `p` in [0, 1]. NaN for an empty slice.
pub fn pct(v: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    if s.is_empty() {
        return f64::NAN;
    }
    s.sort_by(f64::total_cmp);
    let rank = ((p * s.len() as f64).ceil() as usize).clamp(1, s.len());
    s[rank - 1]
}

fn r4(x: f64) -> Value {
    if x.is_finite() { json!((x * 1e4).round() / 1e4) } else { Value::Null }
}

/// `{p50, p95, p99, max}` in the scorecard's units (rounded to 0.1 us for ms values).
pub fn summary(v: &[f64]) -> Value {
    json!({ "p50": r4(pct(v, 0.5)), "p95": r4(pct(v, 0.95)), "p99": r4(pct(v, 0.99)), "max": r4(pct(v, 1.0)) })
}

pub fn round4(x: f64) -> Value {
    r4(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank() {
        let v: Vec<f64> = (1..=100).map(|x| x as f64).collect();
        assert_eq!(pct(&v, 0.5), 50.0);
        assert_eq!(pct(&v, 0.99), 99.0);
        assert_eq!(pct(&v, 1.0), 100.0);
        assert_eq!(pct(&v, 0.0), 1.0);
        assert!(pct(&[], 0.5).is_nan());
    }
}
