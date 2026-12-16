//! Deterministic f64 math.
//!
//! Rust's `f64::sin`, `exp`, `ln` call the platform libm, whose last bits
//! differ between glibc, musl, macOS and Windows. Everything here goes through
//! the pure-Rust `libm` crate instead, so a pose is bit-identical on every
//! machine. `sqrt` and `+ - * /` are IEEE-754 correctly rounded already. Rust
//! never contracts `a * b + c` into an FMA on its own, and no `mul_add` is used.

use std::ops::{Add, Mul, Sub};

pub const DEG: f64 = std::f64::consts::PI / 180.0;

pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

/// Values a cubic Hermite spline can interpolate (f64 and DVec3).
pub trait Lerpable:
    Copy + Add<Output = Self> + Sub<Output = Self> + Mul<f64, Output = Self>
{
}
impl<T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f64, Output = T>> Lerpable for T {}

/// Piecewise cubic Hermite curve over strictly increasing knot times, with
/// tangents (d value / dt) chosen by the constructor. C1 in time.
#[derive(Clone, Debug)]
pub struct Hermite<T> {
    t: Vec<f64>,
    y: Vec<T>,
    m: Vec<T>,
}

impl<T: Lerpable> Hermite<T> {
    /// Index of the interval used for time `t`. Times outside the knot range
    /// use the first or last interval (polynomial extrapolation), which the
    /// evaluator needs for one-sided derivatives at segment ends.
    fn interval(&self, t: f64) -> usize {
        let n = self.t.len();
        if t <= self.t[0] {
            return 0;
        }
        if t >= self.t[n - 2] {
            return n - 2;
        }
        // Largest i with t[i] <= t.
        self.t.partition_point(|&k| k <= t) - 1
    }

    /// Value and time derivative at `t`.
    pub fn eval(&self, t: f64) -> (T, T) {
        let i = self.interval(t);
        let h = self.t[i + 1] - self.t[i];
        let s = (t - self.t[i]) / h;
        let s2 = s * s;
        let s3 = s2 * s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h10 = s3 - 2.0 * s2 + s;
        let h11 = s3 - s2;
        let dy = self.y[i + 1] - self.y[i];
        // Written relative to y[i] so large absolute values (ECEF ~6.4e6 m)
        // do not cancel: y = y_i + h01 dy + h (h10 m_i + h11 m_{i+1}).
        let v = self.y[i] + dy * h01 + (self.m[i] * h10 + self.m[i + 1] * h11) * h;
        let d01 = -6.0 * s2 + 6.0 * s;
        let d10 = 3.0 * s2 - 4.0 * s + 1.0;
        let d11 = 3.0 * s2 - 2.0 * s;
        let dv = dy * (d01 / h) + self.m[i] * d10 + self.m[i + 1] * d11;
        (v, dv)
    }

    pub fn start(&self) -> f64 {
        self.t[0]
    }
    pub fn end(&self) -> f64 {
        self.t[self.t.len() - 1]
    }
}

/// Catmull-Rom spline with **time** as the knot parameter (non-uniform,
/// Barry-Goldman tangents). Interior tangent at key i is the time-weighted
/// average of the neighbouring secant velocities; end tangents are the end
/// secants, so two keys give exact constant velocity and equally spaced
/// collinear keys give exact constant-speed straight motion.
///
/// Why not centripetal knots (as the spec first said): with explicit key
/// times, centripetal knots make d(position)/dt jump at every key whose time
/// spacing is not proportional to sqrt(chord). That breaks velocity continuity
/// inside a segment, the same property the loader enforces between segments.
pub fn catmull_rom_time<T: Lerpable>(t: &[f64], y: &[T]) -> Hermite<T> {
    let n = t.len();
    assert!(n >= 2 && n == y.len());
    let sec: Vec<T> = (0..n - 1)
        .map(|i| (y[i + 1] - y[i]) * (1.0 / (t[i + 1] - t[i])))
        .collect();
    let mut m = Vec::with_capacity(n);
    m.push(sec[0]);
    for i in 1..n - 1 {
        let h0 = t[i] - t[i - 1];
        let h1 = t[i + 1] - t[i];
        m.push(sec[i - 1] * (h1 / (h0 + h1)) + sec[i] * (h0 / (h0 + h1)));
    }
    m.push(sec[n - 2]);
    Hermite {
        t: t.to_vec(),
        y: y.to_vec(),
        m,
    }
}

/// Monotone piecewise cubic (Fritsch-Carlson 1980, in the PCHIP form of
/// Fritsch and Butland 1984 used by MATLAB/SciPy): never overshoots the key
/// values, flat at local extrema. Two keys give a straight line.
pub fn pchip(t: &[f64], y: &[f64]) -> Hermite<f64> {
    let n = t.len();
    assert!(n >= 2 && n == y.len());
    let h: Vec<f64> = (0..n - 1).map(|i| t[i + 1] - t[i]).collect();
    let d: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    let mut m = vec![0.0; n];
    if n == 2 {
        m[0] = d[0];
        m[1] = d[0];
    } else {
        for k in 1..n - 1 {
            if d[k - 1] == 0.0 || d[k] == 0.0 || (d[k - 1] > 0.0) != (d[k] > 0.0) {
                m[k] = 0.0;
            } else {
                let w1 = 2.0 * h[k] + h[k - 1];
                let w2 = h[k] + 2.0 * h[k - 1];
                m[k] = (w1 + w2) / (w1 / d[k - 1] + w2 / d[k]);
            }
        }
        m[0] = pchip_edge(h[0], h[1], d[0], d[1]);
        m[n - 1] = pchip_edge(h[n - 2], h[n - 3], d[n - 2], d[n - 3]);
    }
    Hermite {
        t: t.to_vec(),
        y: y.to_vec(),
        m,
    }
}

/// One-sided three-point end tangent with the monotonicity limiter.
fn pchip_edge(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    let m = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    let sign = |x: f64| {
        if x > 0.0 {
            1
        } else if x < 0.0 {
            -1
        } else {
            0
        }
    };
    if sign(m) != sign(d0) {
        0.0
    } else if sign(d0) != sign(d1) && m.abs() > (3.0 * d0).abs() {
        3.0 * d0
    } else {
        m
    }
}

/// FNV-1a, 64 bit.
pub struct Fnv64(pub u64);

impl Default for Fnv64 {
    fn default() -> Self {
        Fnv64(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv64 {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= x as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pchip_two_keys_is_linear() {
        let c = pchip(&[0.0, 2.0], &[1.0, 5.0]);
        let (v, dv) = c.eval(0.5);
        assert_eq!(v, 2.0);
        assert_eq!(dv, 2.0);
    }

    #[test]
    fn pchip_never_overshoots() {
        let t = [0.0, 1.0, 1.1, 5.0, 6.0];
        let y = [0.0, 0.0, 10.0, 10.5, 30.0];
        let c = pchip(&t, &y);
        let mut prev = f64::NEG_INFINITY;
        for i in 0..=6000 {
            let (v, _) = c.eval(i as f64 * 0.001);
            assert!(v >= prev - 1e-12, "not monotone at {i}");
            assert!((0.0..=30.0).contains(&v));
            prev = v;
        }
    }

    #[test]
    fn catmull_rom_is_c1_at_keys() {
        let t = [0.0, 1.0, 3.0, 3.5];
        let y = [0.0, 2.0, 1.0, 4.0];
        let c = catmull_rom_time(&t, &y);
        for &k in &t[1..3] {
            let (_, a) = c.eval(k - 1e-9);
            let (_, b) = c.eval(k + 1e-9);
            assert!((a - b).abs() < 1e-6, "velocity jump at {k}: {a} vs {b}");
        }
    }

    #[test]
    fn catmull_rom_constant_speed_line() {
        let t: Vec<f64> = (0..5).map(|i| i as f64).collect();
        let y: Vec<f64> = t.iter().map(|&x| 447.04 * x).collect();
        let c = catmull_rom_time(&t, &y);
        for i in 0..400 {
            let (_, dv) = c.eval(i as f64 * 0.01);
            assert!((dv - 447.04).abs() < 1e-9);
        }
    }
}
