//! CPU mirror of the S1/S1b terrain generator (same integer lattice, hash,
//! gradients and octave table), plus the zero-mean variant.

pub const FINEST_M: f64 = 0.015625;
pub const MAX_LEVEL: u32 = 20;
pub const N_OCT: u32 = 23;
pub const ROOT_M: f64 = 131_072.0;
pub const RIDGE_LO: u32 = 2;
pub const RIDGE_HI: u32 = 7;

pub fn hash(x: u32, y: u32, o: u32) -> u32 {
    let mut h = x.wrapping_mul(0x8da6b343) ^ y.wrapping_mul(0xd8163841) ^ o.wrapping_mul(0xcb1ab31f);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}
fn grad(h: u32, fx: f64, fy: f64) -> f64 {
    match h & 7 {
        0 => fx + fy,
        1 => fx - fy,
        2 => -fx + fy,
        3 => -fx - fy,
        4 => fx * 1.4142,
        5 => -fx * 1.4142,
        6 => fy * 1.4142,
        _ => -fy * 1.4142,
    }
}
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
pub fn noise(x: u32, y: u32, o: u32) -> f64 {
    let s = 23 - o;
    let (ix, iy) = (x >> s, y >> s);
    let mask = (1u32 << s) - 1;
    let inv = 1.0 / (1u32 << s) as f64;
    let (fx, fy) = ((x & mask) as f64 * inv, (y & mask) as f64 * inv);
    let (ux, uy) = (fade(fx), fade(fy));
    let (ix1, iy1) = (ix.wrapping_add(1), iy.wrapping_add(1));
    let a = grad(hash(ix, iy, o), fx, fy);
    let b = grad(hash(ix1, iy, o), fx - 1.0, fy);
    let c = grad(hash(ix, iy1, o), fx, fy - 1.0);
    let d = grad(hash(ix1, iy1, o), fx - 1.0, fy - 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}
pub fn amp(o: u32) -> f64 {
    900.0 * (-(o as f64 - 3.0).abs()).exp2()
}

/// Generator variant. `zero_mean`: ridged octaves use `mu_o - |n|` (mu_o = measured
/// E|n|), and the removed expectation is added back once as a constant at every
/// level, so the finest level is bit-for-bit the S1 surface (up to rounding) and
/// only the coarse levels change.
#[derive(Clone, Copy)]
pub struct Gen {
    pub zero_mean: bool,
    pub mu: [f64; 8],
    pub offset: f64,
}

impl Gen {
    pub fn new(zero_mean: bool, mu: [f64; 8]) -> Gen {
        let offset = if zero_mean { (RIDGE_LO..=RIDGE_HI).map(|o| amp(o) * (0.55 - mu[o as usize])).sum() } else { 0.0 };
        Gen { zero_mean, mu, offset }
    }
    /// Octave o's contribution in metres.
    pub fn octave(&self, x: u32, y: u32, o: u32) -> f64 {
        let n = noise(x, y, o);
        let n = if (RIDGE_LO..=RIDGE_HI).contains(&o) {
            if self.zero_mean { self.mu[o as usize] - n.abs() } else { 0.55 - n.abs() }
        } else {
            n
        };
        amp(o) * n
    }
    /// Height of the surface a node at `level` represents (octaves o <= level + 2, S1's rule).
    pub fn height(&self, x: u32, y: u32, level: u32) -> f64 {
        let n_oct = (level + 3).min(N_OCT);
        self.offset + (0..n_oct).map(|o| self.octave(x, y, o)).sum::<f64>()
    }
    pub fn ground(&self, xm: f64, ym: f64) -> f64 {
        let u = |m: f64| (m / FINEST_M).clamp(0.0, (8u32 << 20) as f64 - 1.0) as u32;
        self.height(u(xm), u(ym), MAX_LEVEL)
    }
}

/// Amplitude of octaves a node at this level does not include (S1 bounds slack).
pub fn slack(level: u32) -> f64 {
    ((level + 3).min(N_OCT)..N_OCT).map(amp).sum::<f64>()
}

/// Deterministic 64-bit mixer for sampling (splitmix64 finalizer).
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// Per-octave statistics of |n| and of S1's ridged transform 0.55 - |n|.
/// `ensemble`: lattice sampled over a 2^31 range (the expectation); otherwise
/// sampled inside S1's root tile only (what a renderer of that tile sees).
pub fn octave_abs_mean(o: u32, samples: u64, ensemble: bool) -> (f64, f64) {
    let range: u64 = if ensemble { 1 << 31 } else { 8 << 20 };
    let (mut s, mut s2) = (0.0, 0.0);
    for i in 0..samples {
        let r = mix64(i ^ ((o as u64) << 40) ^ if ensemble { 1 << 60 } else { 0 });
        let x = ((r & 0xffff_ffff) % range) as u32;
        let y = ((r >> 32) % range) as u32;
        let a = noise(x, y, o).abs();
        s += a;
        s2 += a * a;
    }
    let m = s / samples as f64;
    (m, (s2 / samples as f64 - m * m).sqrt())
}

/// Measured E|n| per octave (ensemble), used by the zero-mean variant.
pub fn measure_mu(samples: u64) -> [f64; 8] {
    let mut mu = [0.0; 8];
    for o in RIDGE_LO..=RIDGE_HI {
        mu[o as usize] = octave_abs_mean(o, samples, true).0;
    }
    mu
}
