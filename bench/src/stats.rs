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

/// Median (mean of the two middle values for an even count). NaN for an empty slice.
pub fn median(v: &[f64]) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    if s.is_empty() {
        return f64::NAN;
    }
    s.sort_by(f64::total_cmp);
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { 0.5 * (s[n / 2 - 1] + s[n / 2]) }
}

/// Midranks (1-based) of `v`; ties share the mean of their ranks.
fn ranks(v: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&i, &j| v[i].total_cmp(&v[j]));
    let mut r = vec![0.0; v.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
            j += 1;
        }
        let mid = (i + j) as f64 / 2.0 + 1.0;
        for &k in &idx[i..=j] {
            r[k] = mid;
        }
        i = j + 1;
    }
    r
}

/// Two-sided p from an exact null distribution given as counts per statistic value
/// on a half-step grid (index = 2 x statistic, so midrank statistics fit).
fn two_sided_p(counts: &[f64], stat2: f64) -> f64 {
    let total: f64 = counts.iter().sum();
    let mean2 = (counts.len() - 1) as f64 / 2.0;
    let dev = (stat2 - mean2).abs() - 1e-9;
    let tail: f64 = counts.iter().enumerate().filter(|(k, _)| (*k as f64 - mean2).abs() >= dev).map(|(_, c)| c).sum();
    (tail / total).min(1.0)
}

/// Mann-Whitney U test of `b` against `a`. Returns `(U_b, two-sided p)` where `U_b`
/// counts pairs with b > a (ties count 1/2). Exact null distribution without ties (with
/// continuous timings ties are rare; they make the test slightly conservative).
pub fn mann_whitney(a: &[f64], b: &[f64]) -> (f64, f64) {
    let (m, n) = (a.len(), b.len());
    if m == 0 || n == 0 {
        return (f64::NAN, f64::NAN);
    }
    let all: Vec<f64> = a.iter().chain(b).copied().collect();
    let r = ranks(&all);
    let rb: f64 = r[m..].iter().sum();
    let u_b = rb - (n * (n + 1)) as f64 / 2.0;
    // f[j][u]: arrangements of j b-values among the a-values so far with statistic u;
    // ways(i, j, u) = ways(i - 1, j, u - j) + ways(i, j - 1, u).
    let max_u = m * n;
    let mut f = vec![vec![0.0f64; max_u + 1]; n + 1];
    for row in f.iter_mut() {
        row[0] = 1.0;
    }
    for _ in 1..=m {
        let mut g = vec![vec![0.0f64; max_u + 1]; n + 1];
        g[0][0] = 1.0;
        for j in 1..=n {
            for u in 0..=max_u {
                let mut c = g[j - 1][u];
                if u >= j {
                    c += f[j][u - j];
                }
                g[j][u] = c;
            }
        }
        f = g;
    }
    let mut counts = vec![0.0; 2 * max_u + 1];
    for (u, c) in f[n].iter().enumerate() {
        counts[2 * u] = *c;
    }
    (u_b, two_sided_p(&counts, 2.0 * u_b))
}

/// Wilcoxon signed-rank test on paired differences `d` (zeros dropped). Returns
/// `(W+, two-sided p)` from the exact null distribution.
pub fn signed_rank(d: &[f64]) -> (f64, f64) {
    let nz: Vec<f64> = d.iter().copied().filter(|x| *x != 0.0 && !x.is_nan()).collect();
    let n = nz.len();
    if n == 0 {
        return (f64::NAN, f64::NAN);
    }
    let abs: Vec<f64> = nz.iter().map(|x| x.abs()).collect();
    let r = ranks(&abs);
    let w: f64 = nz.iter().zip(&r).filter(|(x, _)| **x > 0.0).map(|(_, r)| r).sum();
    let max_w = n * (n + 1) / 2;
    let mut c = vec![0.0f64; max_w + 1];
    c[0] = 1.0;
    for k in 1..=n {
        for s in (k..=max_w).rev() {
            c[s] += c[s - k];
        }
    }
    let mut counts = vec![0.0; 2 * max_w + 1];
    for (s, v) in c.iter().enumerate() {
        counts[2 * s] = *v;
    }
    (w, two_sided_p(&counts, 2.0 * w))
}

/// SplitMix64: the bench's only random numbers (bootstrap), always seeded.
pub struct SplitMix(pub u64);

impl SplitMix {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// Percentile bootstrap: `stat` over `reps` resamples (with replacement) of the indices
/// `0..n`. Returns `(lo, hi)` of the central `level` interval.
pub fn bootstrap_ci(n: usize, reps: usize, level: f64, seed: u64, stat: impl Fn(&[usize]) -> f64) -> (f64, f64) {
    let mut rng = SplitMix(seed);
    let mut v: Vec<f64> = (0..reps)
        .map(|_| {
            let idx: Vec<usize> = (0..n).map(|_| rng.below(n)).collect();
            stat(&idx)
        })
        .filter(|x| x.is_finite())
        .collect();
    if v.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    v.sort_by(f64::total_cmp);
    let q = |p: f64| v[((p * (v.len() - 1) as f64).round() as usize).min(v.len() - 1)];
    (q((1.0 - level) / 2.0), q(1.0 - (1.0 - level) / 2.0))
}

/// Median absolute deviation scaled to a normal SD (1.4826 MAD).
pub fn robust_sd(v: &[f64]) -> f64 {
    let m = median(v);
    1.4826 * median(&v.iter().map(|x| (x - m).abs()).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_even_odd() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
    }

    #[test]
    fn mann_whitney_exact() {
        // Complete separation at 5 vs 5: p = 2 / C(10, 5) = 2 / 252.
        let (u, p) = mann_whitney(&[1.0, 2.0, 3.0, 4.0, 5.0], &[6.0, 7.0, 8.0, 9.0, 10.0]);
        assert_eq!(u, 25.0);
        assert!((p - 2.0 / 252.0).abs() < 1e-12, "{p}");
        // Interleaved samples: U at the centre, p = 1.
        let (u, p) = mann_whitney(&[1.0, 4.0, 5.0, 8.0], &[2.0, 3.0, 6.0, 7.0]);
        assert_eq!(u, 8.0);
        assert!((p - 1.0).abs() < 1e-12, "{p}");
        // One inversion at 6 vs 6: U_b = 35 of 36; exact p = 2 * 2 / C(12, 6) = 4 / 924.
        let (u, p) = mann_whitney(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[5.5, 7.0, 8.0, 9.0, 10.0, 11.0]);
        assert_eq!(u, 35.0);
        assert!((p - 4.0 / 924.0).abs() < 1e-12, "{p}");
    }

    #[test]
    fn signed_rank_exact() {
        // All 10 differences positive: p = 2 / 2^10.
        let d: Vec<f64> = (1..=10).map(|x| x as f64).collect();
        let (w, p) = signed_rank(&d);
        assert_eq!(w, 55.0);
        assert!((p - 2.0 / 1024.0).abs() < 1e-12, "{p}");
    }

    #[test]
    fn bootstrap_is_seeded() {
        let v = [1.0, 2.0, 3.0, 4.0, 10.0];
        let f = |idx: &[usize]| median(&idx.iter().map(|&i| v[i]).collect::<Vec<_>>());
        let a = bootstrap_ci(5, 500, 0.95, 7, f);
        let b = bootstrap_ci(5, 500, 0.95, 7, f);
        assert_eq!(a, b);
        assert!(a.0 <= 3.0 && a.1 >= 3.0);
    }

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
