//! Integer-lattice gradient noise with analytic derivatives (spec: Noise),
//! generalized from spike S1's `generate.wgsl`.
//!
//! * Position: a finest-unit lattice point (face, I, J) plus a sub-unit
//!   offset. Octave `w` has a wavelength of 2^w finest units (w in 1..=32);
//!   its lattice index is I >> w (exact) and the in-cell fraction is
//!   (I mod 2^w) / 2^w. In f32 that fraction is exact for w <= 24; above, the
//!   top 24 bits of the remainder are used (position error < 2^-24 of a
//!   wavelength).
//! * Gradients: 16 unit vectors at multiples of 22.5 degrees, picked by
//!   `pcg2d(ix ^ s0, iy ^ s1)` (Jarzynski and Olano 2020), where (s0, s1) is a
//!   per-octave seed from `seed4` with a domain-tagged key (no tables, nothing
//!   uploaded). `pcg2d` is a permutation, so distinct lattice points of one
//!   octave never share a hash input.
//! * Value: quintic-faded gradient noise scaled by sqrt(2) to about [-1, 1];
//!   derivatives d/dI, d/dJ are per finest unit.
//!
//! `gnoise_ref` is the f64 reference; `gnoise` is the f32 path that the shader
//! mirrors operation for operation (it may differ from the shader by FMA
//! contraction only). Face edges are not handled here (procgen-core-0007):
//! lattice indices are face-local.

use crate::seed::LayerSeed;

/// Gradient directions: (cos, sin) of k x 22.5 degrees, as f32 literals that
/// the shader repeats verbatim (`GRAD16` in procgen.slang).
pub const GRAD16: [[f32; 2]; 16] = [
    [1.0, 0.0],
    [0.923_879_5, 0.382_683_43],
    [0.707_106_77, 0.707_106_77],
    [0.382_683_43, 0.923_879_5],
    [0.0, 1.0],
    [-0.382_683_43, 0.923_879_5],
    [-0.707_106_77, 0.707_106_77],
    [-0.923_879_5, 0.382_683_43],
    [-1.0, 0.0],
    [-0.923_879_5, -0.382_683_43],
    [-0.707_106_77, -0.707_106_77],
    [-0.382_683_43, -0.923_879_5],
    [0.0, -1.0],
    [0.382_683_43, -0.923_879_5],
    [0.707_106_77, -0.707_106_77],
    [0.923_879_5, -0.382_683_43],
];

/// Output scale so that the value spans about [-1, 1] (2D gradient noise with
/// unit gradients peaks at sqrt(2)/2).
pub const NORM: f32 = std::f32::consts::SQRT_2;

/// Domain tag in the reserved upper 16 bits of key word 0: noise octave seeds
/// can never equal a cell key's seed (cell keys keep those bits zero).
pub const NOISE_TAG: u32 = 1 << 16;

/// A point on a face's finest-unit grid plus a sub-unit offset in [0, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticePoint {
    pub face: u8,
    pub i: u32,
    pub j: u32,
    pub sub: [f32; 2],
}

/// Per-octave hash seed (s0, s1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OctaveSeed(pub [u32; 2]);

/// Seed of octave `w` on `face` for a layer and stream. `ls` must be a
/// 3-word layer seed (`LayerSeed::new(.., 3)`).
pub fn octave_seed(ls: &LayerSeed, face: u8, w: u32, stream: u32) -> OctaveSeed {
    let s = ls.seed4_cell([NOISE_TAG | (face as u32) << 8 | w, 0, 0], stream);
    OctaveSeed([s[0], s[1]])
}

/// Jarzynski and Olano 2020 `pcg2d`; a permutation of (Z/2^32)^2.
#[inline]
pub fn pcg2d(x: u32, y: u32) -> [u32; 2] {
    const M: u32 = 1_664_525;
    let mut x = x.wrapping_mul(M).wrapping_add(1_013_904_223);
    let mut y = y.wrapping_mul(M).wrapping_add(1_013_904_223);
    x = x.wrapping_add(y.wrapping_mul(M));
    y = y.wrapping_add(x.wrapping_mul(M));
    x ^= x >> 16;
    y ^= y >> 16;
    x = x.wrapping_add(y.wrapping_mul(M));
    y = y.wrapping_add(x.wrapping_mul(M));
    x ^= x >> 16;
    y ^= y >> 16;
    [x, y]
}

/// Gradient index (0..16) of lattice point (ix, iy).
#[inline]
pub fn grad_index(ix: u32, iy: u32, s: OctaveSeed) -> usize {
    (pcg2d(ix ^ s.0[0], iy ^ s.0[1])[0] >> 28) as usize
}

/// Noise value and derivatives (per finest unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample<T> {
    pub v: T,
    pub d_di: T,
    pub d_dj: T,
}

/// f64 reference. `sub` may be any offset (not only [0, 1)) as long as the
/// point stays in the lattice cell of (i, j); tests use that for exact
/// boundary and derivative probes.
pub fn gnoise_ref(i: u32, j: u32, sub: [f64; 2], w: u32, s: OctaveSeed) -> Sample<f64> {
    assert!((1..=32).contains(&w));
    let size = (1u64 << w) as f64;
    let mask = (1u64 << w) - 1;
    let (ix, iy) = ((i as u64 >> w) as u32, (j as u64 >> w) as u32);
    let fx = ((i as u64 & mask) as f64 + sub[0]) / size;
    let fy = ((j as u64 & mask) as f64 + sub[1]) / size;
    let g = |dx: u32, dy: u32| {
        let gr = GRAD16[grad_index(ix.wrapping_add(dx), iy.wrapping_add(dy), s)];
        [gr[0] as f64, gr[1] as f64]
    };
    let (ga, gb, gc, gd) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
    let r = gradient_mix_f64(ga, gb, gc, gd, fx, fy);
    let n = NORM as f64;
    Sample {
        v: r.0 * n,
        d_di: r.1 * n / size,
        d_dj: r.2 * n / size,
    }
}

fn gradient_mix_f64(
    ga: [f64; 2],
    gb: [f64; 2],
    gc: [f64; 2],
    gd: [f64; 2],
    fx: f64,
    fy: f64,
) -> (f64, f64, f64) {
    let va = ga[0] * fx + ga[1] * fy;
    let vb = gb[0] * (fx - 1.0) + gb[1] * fy;
    let vc = gc[0] * fx + gc[1] * (fy - 1.0);
    let vd = gd[0] * (fx - 1.0) + gd[1] * (fy - 1.0);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let dfade = |t: f64| 30.0 * t * t * (t * (t - 2.0) + 1.0);
    let (ux, uy, dux, duy) = (fade(fx), fade(fy), dfade(fx), dfade(fy));
    let (k1, k2, k3) = (vb - va, vc - va, va - vb - vc + vd);
    let v = va + k1 * ux + k2 * uy + k3 * ux * uy;
    let dx = ga[0]
        + (gb[0] - ga[0]) * ux
        + (gc[0] - ga[0]) * uy
        + (ga[0] - gb[0] - gc[0] + gd[0]) * ux * uy
        + dux * (k1 + k3 * uy);
    let dy = ga[1]
        + (gb[1] - ga[1]) * ux
        + (gc[1] - ga[1]) * uy
        + (ga[1] - gb[1] - gc[1] + gd[1]) * ux * uy
        + duy * (k2 + k3 * ux);
    (v, dx, dy)
}

/// In-cell fraction in f32: exact for w <= 24, top 24 bits of the remainder above.
#[inline]
pub fn fraction_f32(c: u32, w: u32, sub: f32) -> f32 {
    let inv = f32::from_bits((127 - w) << 23); // 2^-w, exact
    let rem = if w >= 32 { c } else { c & ((1u32 << w) - 1) };
    let base = if w <= 24 {
        rem as f32 * inv
    } else {
        (rem >> (w - 24)) as f32 * (1.0 / 16_777_216.0)
    };
    base + sub * inv
}

/// f32 noise, the shader's algorithm.
pub fn gnoise(p: &LatticePoint, w: u32, s: OctaveSeed) -> Sample<f32> {
    assert!((1..=32).contains(&w));
    let (ix, iy) = if w >= 32 {
        (0, 0)
    } else {
        (p.i >> w, p.j >> w)
    };
    let fx = fraction_f32(p.i, w, p.sub[0]);
    let fy = fraction_f32(p.j, w, p.sub[1]);
    let g = |dx: u32, dy: u32| GRAD16[grad_index(ix.wrapping_add(dx), iy.wrapping_add(dy), s)];
    let (ga, gb, gc, gd) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
    let va = ga[0] * fx + ga[1] * fy;
    let vb = gb[0] * (fx - 1.0) + gb[1] * fy;
    let vc = gc[0] * fx + gc[1] * (fy - 1.0);
    let vd = gd[0] * (fx - 1.0) + gd[1] * (fy - 1.0);
    // Quintic fade, evaluated on the half nearer its own endpoint: near t = 1 the
    // direct form cancels (-9 + 10) and loses 1e-6; 1 - t is exact for t >= 0.5.
    let poly = |s: f32| s * s * s * (s * (s * 6.0 - 15.0) + 10.0);
    let fade = |t: f32| {
        if t <= 0.5 {
            poly(t)
        } else {
            1.0 - poly(1.0 - t)
        }
    };
    let dfade = |t: f32| {
        let q = t * (1.0 - t);
        30.0 * q * q
    };
    let (ux, uy, dux, duy) = (fade(fx), fade(fy), dfade(fx), dfade(fy));
    let (k1, k2, k3) = (vb - va, vc - va, va - vb - vc + vd);
    let x0 = va + (vb - va) * ux;
    let x1 = vc + (vd - vc) * ux;
    let v = x0 + (x1 - x0) * uy; // nested lerps: better conditioned in f32 than the k-form
    let dx = ga[0]
        + (gb[0] - ga[0]) * ux
        + (gc[0] - ga[0]) * uy
        + (ga[0] - gb[0] - gc[0] + gd[0]) * ux * uy
        + dux * (k1 + k3 * uy);
    let dy = ga[1]
        + (gb[1] - ga[1]) * ux
        + (gc[1] - ga[1]) * uy
        + (ga[1] - gb[1] - gc[1] + gd[1]) * ux * uy
        + duy * (k2 + k3 * ux);
    let inv = f32::from_bits((127 - w) << 23);
    Sample {
        v: v * NORM,
        d_di: dx * NORM * inv,
        d_dj: dy * NORM * inv,
    }
}

/// Non-linear octave transforms. All except `S1Ridged` are zero-mean in
/// expectation (procgen-core-0006); `S1Ridged` is S1's `0.55 - |n|`, kept
/// only as the negative control for the bias test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Transform {
    Plain = 0,
    /// `E|n| - |n|`: sharp ridges, zero mean.
    Ridged,
    /// `|n| - E|n|`: rounded billows, zero mean.
    Billow,
    /// `(1 - |n|)^2 - E[(1 - |n|)^2]`: sharper ridges, zero mean.
    RidgedSquared,
    /// S1: `0.55 - |n|`, NOT zero mean (negative control only).
    S1Ridged,
}

/// E|n| of [`gnoise_ref`], measured with `examples/measure_expectations.rs`
/// (10^9 independent samples, 2026-12-10): 0.249008 +- 0.000006 (1 s.e.).
/// Depends on GRAD16, the fade curve and NORM: change any of them and this
/// must be re-measured (the bias test in `tests/zero_mean.rs` will fail).
pub const E_ABS: f64 = 0.249008;
/// E[(1 - |n|)^2], same measurement: 0.594931 +- 0.000008.
pub const E_ONE_MINUS_ABS_SQ: f64 = 0.594931;

impl Transform {
    /// Transformed value and the factor that multiplies the derivatives.
    #[inline]
    pub fn apply(self, n: f64) -> (f64, f64) {
        let sgn = if n < 0.0 { -1.0 } else { 1.0 };
        match self {
            Transform::Plain => (n, 1.0),
            Transform::Ridged => (E_ABS - n.abs(), -sgn),
            Transform::Billow => (n.abs() - E_ABS, sgn),
            Transform::RidgedSquared => {
                let a = 1.0 - n.abs();
                (a * a - E_ONE_MINUS_ABS_SQ, -2.0 * a * sgn)
            }
            Transform::S1Ridged => (0.55 - n.abs(), -sgn),
        }
    }

    /// f32 twin of [`Transform::apply`] (the shader's `noise_transform`).
    #[inline]
    pub fn apply_f32(self, n: f32) -> (f32, f32) {
        let sgn = if n < 0.0 { -1.0 } else { 1.0 };
        let (ea, eq) = (E_ABS as f32, E_ONE_MINUS_ABS_SQ as f32);
        match self {
            Transform::Plain => (n, 1.0),
            Transform::Ridged => (ea - n.abs(), -sgn),
            Transform::Billow => (n.abs() - ea, sgn),
            Transform::RidgedSquared => {
                let a = 1.0 - n.abs();
                (a * a - eq, -2.0 * a * sgn)
            }
            Transform::S1Ridged => (0.55 - n.abs(), -sgn),
        }
    }

    /// Shader code of the transform (`noise_transform` in procgen.slang).
    pub fn code(self) -> u32 {
        self as u32
    }
}

/// One octave of a noise table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctaveSpec {
    /// Wavelength is 2^w finest units (1..=32).
    pub w: u32,
    pub amp: f32,
    pub transform: Transform,
}

/// Fractal sum over `table` at `p` (f64 reference). Band limit: an octave is
/// included only if its wavelength is at least 2 vertex spacings
/// (w >= vertex_spacing_w + 1); the shortest included octave
/// (w == vertex_spacing_w + 1) is weighted by `morph` in [0, 1], driven by the
/// same screen-space quantity as geometry morphing, so octaves fade in
/// instead of popping. `ls` is a 3-word layer seed.
pub fn fbm_ref(
    p: &LatticePoint,
    table: &[OctaveSpec],
    vertex_spacing_w: u32,
    morph: f32,
    ls: &LayerSeed,
    stream: u32,
) -> Sample<f64> {
    let mut acc = Sample {
        v: 0.0,
        d_di: 0.0,
        d_dj: 0.0,
    };
    for o in table {
        if o.w < vertex_spacing_w + 1 {
            continue;
        }
        let weight = if o.w == vertex_spacing_w + 1 {
            morph as f64
        } else {
            1.0
        };
        let s = octave_seed(ls, p.face, o.w, stream);
        let n = gnoise_ref(p.i, p.j, [p.sub[0] as f64, p.sub[1] as f64], o.w, s);
        let (t, dt) = o.transform.apply(n.v);
        let a = o.amp as f64 * weight;
        acc.v += a * t;
        acc.d_di += a * dt * n.d_di;
        acc.d_dj += a * dt * n.d_dj;
    }
    acc
}

/// f32 fractal sum (the shader's algorithm), same rules as [`fbm_ref`].
pub fn fbm(
    p: &LatticePoint,
    table: &[OctaveSpec],
    vertex_spacing_w: u32,
    morph: f32,
    ls: &LayerSeed,
    stream: u32,
) -> Sample<f32> {
    let mut acc = Sample {
        v: 0.0f32,
        d_di: 0.0,
        d_dj: 0.0,
    };
    for o in table {
        if o.w < vertex_spacing_w + 1 {
            continue;
        }
        let weight = if o.w == vertex_spacing_w + 1 {
            morph
        } else {
            1.0
        };
        let s = octave_seed(ls, p.face, o.w, stream);
        let n = gnoise(p, o.w, s);
        let (t, dt) = o.transform.apply_f32(n.v);
        let a = o.amp * weight;
        acc.v += a * t;
        acc.d_di += a * dt * n.d_di;
        acc.d_dj += a * dt * n.d_dj;
    }
    acc
}
