//! Integer-lattice gradient noise with analytic derivatives (spec: Noise),
//! generalized from spike S1's `generate.wgsl`, seam-free across cube-face
//! edges and corners (procgen-core-0007).
//!
//! * Position: a finest-unit lattice point (face, I, J) plus a sub-unit
//!   offset. Octave `w` has a wavelength of S = 2^w finest units (w in 1..=32).
//! * **Dual lattice.** The lattice points of octave w are the centres of the
//!   level-(32 - w) cells: (k + 1/2) S, k = 0..2^(32-w). Two reasons, both
//!   measured in procgen-core-0007: (1) a lattice line of one octave is never
//!   a lattice line of another (x = odd * 2^(w-1) has 2-adic valuation w - 1),
//!   so the lattice-line ridges of ridged octaves no longer stack into long
//!   straight creases (gallery 91); (2) offsets 0 and S/2 are the only ones
//!   symmetric under the I -> 2^32 - I flips of the cube net, and S/2 makes
//!   every lattice point a `CellKey`, so the tested cross-face `neighbor`
//!   canonicalizes it.
//! * The lattice cell containing a sample has corner indices {ixp - 1, ixp}
//!   with ixp = (I >> w) + bit (w - 1) of I, and the in-cell fraction is
//!   ((I mod S) xor S/2) / S (exact integer ops). Corner indices -1 and
//!   2^(32-w) lie on the neighbouring face: their gradient is hashed there
//!   (owner face, owner indices) and rotated back into this face's (i, j)
//!   axes by the neighbour rotation (an exact index shift of the 16
//!   gradients). A cell straddling a face edge is therefore one smooth cell in
//!   the unfolded plane, seen identically from both faces.
//! * **Cube corners** have valence 3: the cell around a cube corner has only 3
//!   lattice points; the 4th (diagonal) does not exist. Its slot gets the
//!   virtual contribution `-(g_x.x dx + g_y.y dy)` with (dx, dy) = position
//!   minus the cube corner (cell-local (1/2, 1/2)), where g_x is the gradient
//!   of the corner across this face's x edge and g_y the one across its y
//!   edge. On each of the three face edges this cancels the third face's
//!   contribution down to its value at the cube corner, which is the same
//!   from every face, so the value is continuous (C0) on all three edges and
//!   at the corner; its weight vanishes on the cell's outer lines, so the
//!   field stays C1 there.
//! * Gradients: 16 unit vectors at multiples of 22.5 degrees, picked by
//!   `pcg3d(ix ^ s0, iy ^ s1, face ^ s2)` (Jarzynski and Olano 2020), where
//!   (s0, s1, s2) is a per-octave seed from `seed4` with a domain-tagged key
//!   (no tables, nothing uploaded). `pcg3d` is a permutation, so distinct
//!   lattice points (on any face) of one octave never share a hash input.
//! * Value: quintic-faded gradient noise scaled by sqrt(2) to about [-1, 1];
//!   derivatives d/dI, d/dJ are per finest unit, in the sample face's axes.
//!
//! `gnoise_ref` is the f64 reference; `gnoise` is the f32 path that the shader
//! mirrors operation for operation (it may differ from the shader by FMA
//! contraction only).

use crate::key::{CellKey, Dir};
use crate::seed::LayerSeed;

/// Gradient directions: (cos, sin) of k x 22.5 degrees, as f32 literals that
/// the shader repeats verbatim (`GRAD16` in procgen.slang). Index + 4 is the
/// same vector turned a quarter turn counter-clockwise (exactly).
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

/// Per-octave hash seed (s0, s1, s2); the same on every face (the face is a
/// hash coordinate, so cross-face lattice points need no second seed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OctaveSeed(pub [u32; 3]);

/// Seed of octave `w` for a layer and stream. `ls` must be a 3-word layer
/// seed (`LayerSeed::new(.., 3)`).
pub fn octave_seed(ls: &LayerSeed, w: u32, stream: u32) -> OctaveSeed {
    let s = ls.seed4_cell([NOISE_TAG | w, 0, 0], stream);
    OctaveSeed([s[0], s[1], s[2]])
}

/// Jarzynski and Olano 2020 `pcg3d`; a permutation of (Z/2^32)^3.
#[inline]
pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

/// Gradient index (0..16) of lattice point (face, ix, iy), in that face's
/// axes. The lattice point is the centre of cell (face, 32 - w, ix, iy).
#[inline]
pub fn grad_index(face: u8, ix: u32, iy: u32, s: OctaveSeed) -> usize {
    (pcg3d([ix ^ s.0[0], iy ^ s.0[1], face as u32 ^ s.0[2]])[0] >> 28) as usize
}

/// Lattice index of the high corner of the dual-lattice cell containing
/// coordinate `c`: (c >> w) + bit (w - 1) of c, in [0, 2^(32-w)].
#[inline]
pub fn high_index(c: u32, w: u32) -> u32 {
    let base = if w >= 32 { 0 } else { c >> w };
    base + ((c >> (w - 1)) & 1)
}

/// The lattice cell of octave `w` that contains finest unit (face, i, j).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OctaveCell {
    /// Lattice index of corner a (low x, low y); -1 means off-face.
    pub ix: i64,
    pub iy: i64,
    /// Gradient indices in this face's axes for corners a (0, 0), b (1, 0),
    /// c (0, 1), d (1, 1) (index dx + 2 dy). Unused for `missing`.
    pub grad: [usize; 4],
    /// The corner that does not exist (cell around a cube corner).
    pub missing: Option<usize>,
}

/// Gradient index of lattice corner (a, b) of a level-`level` lattice, in
/// `face`'s axes. Indices may be -1 or 2^level (one step onto a neighbouring
/// face): the gradient is hashed on the owner face and rotated back. None if
/// off-face in both directions (the missing diagonal at a cube corner).
pub fn corner_grad(face: u8, level: u8, a: i64, b: i64, s: OctaveSeed) -> Option<usize> {
    let n = 1i64 << level;
    let (offx, offy) = (a < 0 || a >= n, b < 0 || b >= n);
    if !offx && !offy {
        return Some(grad_index(face, a as u32, b as u32, s));
    }
    if offx && offy {
        return None;
    }
    let dir = if a < 0 {
        Dir::W
    } else if a >= n {
        Dir::E
    } else if b < 0 {
        Dir::S
    } else {
        Dir::N
    };
    let clamp = |c: i64| c.clamp(0, n - 1) as u32;
    let nb = CellKey::new(face, level, clamp(a), clamp(b)).neighbor(dir);
    let g = grad_index(nb.key.face, nb.key.i, nb.key.j, s);
    // The gradient is defined in the owner's axes; rot maps ours onto the owner's.
    Some((g + 16 - 4 * nb.rot as usize) & 15)
}

/// The octave-`w` lattice cell around finest unit (face, i, j).
pub fn octave_cell(face: u8, i: u32, j: u32, w: u32, s: OctaveSeed) -> OctaveCell {
    assert!((1..=32).contains(&w));
    let level = (32 - w) as u8;
    let ix = high_index(i, w) as i64 - 1;
    let iy = high_index(j, w) as i64 - 1;
    let mut grad = [0usize; 4];
    let mut missing = None;
    for (k, g) in grad.iter_mut().enumerate() {
        match corner_grad(face, level, ix + (k & 1) as i64, iy + (k >> 1) as i64, s) {
            Some(v) => *g = v,
            None => missing = Some(k),
        }
    }
    OctaveCell {
        ix,
        iy,
        grad,
        missing,
    }
}

/// Gradient vectors and anchors of the four corners. Real corners use their
/// gradient and their own position; the missing corner of a cube-corner cell
/// uses (-g_x.x, -g_y.y) anchored at the cube corner (1/2, 1/2), where g_x is
/// the corner off-face in x only (index k ^ 2) and g_y the one off in y only
/// (index k ^ 1).
pub fn corner_vectors(c: &OctaveCell) -> ([[f32; 2]; 4], [[f32; 2]; 4]) {
    let mut g = [[0f32; 2]; 4];
    let mut anchor = [[0f32; 2]; 4];
    for k in 0..4 {
        if c.missing == Some(k) {
            g[k] = [-GRAD16[c.grad[k ^ 2]][0], -GRAD16[c.grad[k ^ 1]][1]];
            anchor[k] = [0.5, 0.5];
        } else {
            g[k] = GRAD16[c.grad[k]];
            anchor[k] = [(k & 1) as f32, (k >> 1) as f32];
        }
    }
    (g, anchor)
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
/// boundary, face-edge and derivative probes.
pub fn gnoise_ref(face: u8, i: u32, j: u32, sub: [f64; 2], w: u32, s: OctaveSeed) -> Sample<f64> {
    assert!((1..=32).contains(&w));
    let size = (1u64 << w) as f64;
    let mask = (1u64 << w) - 1;
    let half = 1u64 << (w - 1);
    let fx = (((i as u64 & mask) ^ half) as f64 + sub[0]) / size;
    let fy = (((j as u64 & mask) ^ half) as f64 + sub[1]) / size;
    let cell = octave_cell(face, i, j, w, s);
    let (g32, a32) = corner_vectors(&cell);
    let g = g32.map(|v| [v[0] as f64, v[1] as f64]);
    let v: [f64; 4] = std::array::from_fn(|k| {
        g[k][0] * (fx - a32[k][0] as f64) + g[k][1] * (fy - a32[k][1] as f64)
    });
    let r = gradient_mix_f64(g, v, fx, fy);
    let n = NORM as f64;
    Sample {
        v: r.0 * n,
        d_di: r.1 * n / size,
        d_dj: r.2 * n / size,
    }
}

fn gradient_mix_f64(g: [[f64; 2]; 4], v: [f64; 4], fx: f64, fy: f64) -> (f64, f64, f64) {
    let [ga, gb, gc, gd] = g;
    let [va, vb, vc, vd] = v;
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

/// In-cell fraction on the dual lattice in f32: ((c mod 2^w) xor 2^(w-1)) / 2^w
/// plus sub / 2^w; exact for w <= 24, top 24 bits of the remainder above.
#[inline]
pub fn fraction_f32(c: u32, w: u32, sub: f32) -> f32 {
    let inv = f32::from_bits((127 - w) << 23); // 2^-w, exact
    let rem = (if w >= 32 { c } else { c & ((1u32 << w) - 1) }) ^ (1u32 << (w - 1));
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
    let fx = fraction_f32(p.i, w, p.sub[0]);
    let fy = fraction_f32(p.j, w, p.sub[1]);
    let cell = octave_cell(p.face, p.i, p.j, w, s);
    let (g, an) = corner_vectors(&cell);
    let [ga, gb, gc, gd] = g;
    let dot = |k: usize| g[k][0] * (fx - an[k][0]) + g[k][1] * (fy - an[k][1]);
    let (va, vb, vc, vd) = (dot(0), dot(1), dot(2), dot(3));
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
        self.apply_e(n, E_ABS, E_ONE_MINUS_ABS_SQ)
    }

    /// [`Transform::apply`] with the noise's own expectations E|n| and
    /// E[(1 - |n|)^2] (2D and 3D noise differ; procgen-core-0009).
    #[inline]
    pub fn apply_e(self, n: f64, e_abs: f64, e_sq: f64) -> (f64, f64) {
        let sgn = if n < 0.0 { -1.0 } else { 1.0 };
        match self {
            Transform::Plain => (n, 1.0),
            Transform::Ridged => (e_abs - n.abs(), -sgn),
            Transform::Billow => (n.abs() - e_abs, sgn),
            Transform::RidgedSquared => {
                let a = 1.0 - n.abs();
                (a * a - e_sq, -2.0 * a * sgn)
            }
            Transform::S1Ridged => (0.55 - n.abs(), -sgn),
        }
    }

    /// f32 twin of [`Transform::apply`] (the shader's `noise_transform`).
    #[inline]
    pub fn apply_f32(self, n: f32) -> (f32, f32) {
        self.apply_e_f32(n, E_ABS as f32, E_ONE_MINUS_ABS_SQ as f32)
    }

    /// f32 twin of [`Transform::apply_e`].
    #[inline]
    pub fn apply_e_f32(self, n: f32, ea: f32, eq: f32) -> (f32, f32) {
        let sgn = if n < 0.0 { -1.0 } else { 1.0 };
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
        let s = octave_seed(ls, o.w, stream);
        let n = gnoise_ref(p.face, p.i, p.j, [p.sub[0] as f64, p.sub[1] as f64], o.w, s);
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
        let s = octave_seed(ls, o.w, stream);
        let n = gnoise(p, o.w, s);
        let (t, dt) = o.transform.apply_f32(n.v);
        let a = o.amp * weight;
        acc.v += a * t;
        acc.d_di += a * dt * n.d_di;
        acc.d_dj += a * dt * n.d_dj;
    }
    acc
}
