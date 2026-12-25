//! 3D integer-lattice gradient noise in planet-fixed coordinates
//! (procgen-core-0009): the surface noise with no cube-face seams.
//!
//! Why 3D: a field that is C1 in cube-face parameters is not C1 on the
//! sphere, because lines of constant parameter bend by up to 30 degrees where
//! they cross a cube edge (measured in procgen-core-0007; README, Noise). A
//! smooth 3D field restricted to the surface is smooth on the surface, whatever
//! the parametrization, so the normal kink across edges is zero by
//! construction, cube corners need no special case, and wavelengths are the
//! same number of metres everywhere (no 1.8x cell-size range, no shear).
//!
//! * Position: a point in planet-fixed (ECEF) axes, as integer finest units of
//!   2^-8 m (3.9 mm) in i32 (|x| < 2^31 units = 8,389 km from the centre) plus
//!   a sub-unit offset. Surface fields pass the base-surface point under the
//!   vertex (README, Noise). Internally a coordinate is offset binary,
//!   c = x + 2^31 as u32, so every lattice operation is the unsigned one of the
//!   2D code.
//! * Octave `w` has a wavelength of S = 2^w finest units (w in 1..=32). Each
//!   octave's lattice is shifted by its own random integer vector `off` (from
//!   the octave seed): c' = c + off mod 2^32. Then the 2D dual-lattice
//!   arithmetic applies to c': high corner index (c' >> w) + bit (w - 1),
//!   in-cell fraction ((c' mod S) xor S/2) / S, exact integer operations.
//!   Indices are taken mod 2^(32 - w), so the wrap of c' is seamless.
//! * Gradients: the 12 cube-edge directions (+-1, +-1, 0)/sqrt 2 and
//!   permutations (Perlin 2002), picked by
//!   `((pcg3d(ix ^ s0, iy ^ s1, iz ^ s2).x >> 8) * 12) >> 24`, exact integer
//!   arithmetic on every device (bias of the selection under 1e-7).
//! * Value: quintic-faded trilinear gradient noise scaled by `NORM3`;
//!   derivatives d/dx, d/dy, d/dz per finest unit in ECEF axes. A surface
//!   field's surface gradient is the tangential part of that vector.
//!
//! `gnoise3_ref` is the f64 reference; `gnoise3` is the f32 path the shader
//! mirrors operation for operation (it may differ from it by FMA contraction).

use crate::noise::{OctaveSeed, OctaveSpec, fraction_f32, high_index, pcg3d};
use crate::seed::LayerSeed;

/// Finest 3D unit in metres (2^-8 m).
pub const UNIT3_M: f64 = 1.0 / 256.0;

/// Gradient directions: the 12 cube edges, unit length, as f32 literals that
/// the shader repeats verbatim (`GRAD12` in procgen.slang).
pub const GRAD12: [[f32; 3]; 12] = {
    const S: f32 = 0.707_106_77;
    [
        [S, S, 0.0],
        [-S, S, 0.0],
        [S, -S, 0.0],
        [-S, -S, 0.0],
        [S, 0.0, S],
        [-S, 0.0, S],
        [S, 0.0, -S],
        [-S, 0.0, -S],
        [0.0, S, S],
        [0.0, -S, S],
        [0.0, S, -S],
        [0.0, -S, -S],
    ]
};

/// Output scale: chosen so the rms on random points equals the 2D noise's
/// (procgen-core-0009, `examples/measure_expectations.rs -- 3d`), so amplitude
/// tables mean the same metres in 2D and 3D. Peak |n| is 1.17 (`tests/hash_quality.rs`).
pub const NORM3: f32 = 1.597;

/// Domain tag of 3D octave seeds (bit 17 of key word 0; 2D uses bit 16).
pub const NOISE3_TAG: u32 = 2 << 16;

/// E|n| of [`gnoise3_ref`], measured with `examples/measure_expectations.rs
/// -- 1000000000 3d` (10^9 independent samples, 2026-12-10): 0.248626 +-
/// 0.000006 (1 s.e.); rms 0.304935 (2D: 0.305008). Depends on GRAD12, the
/// fade and NORM3: change any of them and re-measure (tests/zero_mean.rs
/// fails).
pub const E3_ABS: f64 = 0.248_626;
/// E[(1 - |n|)^2] of [`gnoise3_ref`], same measurement: 0.595734 +- 0.000008.
pub const E3_ONE_MINUS_ABS_SQ: f64 = 0.595_734;

/// A point in planet-fixed axes: finest units (2^-8 m) plus a sub-unit offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticePoint3 {
    pub p: [i32; 3],
    pub sub: [f32; 3],
}

impl LatticePoint3 {
    /// From planet-fixed metres: p = floor(x / UNIT3_M), sub = the remainder
    /// (f32, so about 1e-7 units of rounding).
    pub fn from_metres(x: [f64; 3]) -> LatticePoint3 {
        let (p, sub) = split_metres(x);
        LatticePoint3 {
            p,
            sub: sub.map(|s| s as f32),
        }
    }
}

/// Integer finest units and the f64 remainder in [0, 1) of a point in metres. Beyond the i32
/// range (a camera from 2,000 km up, along an axis) the units wrap mod 2^32, as the field does.
pub fn split_metres(x: [f64; 3]) -> ([i32; 3], [f64; 3]) {
    let u = x.map(|m| m / UNIT3_M);
    let p = u.map(|c| c.floor());
    (
        p.map(|c| c as i64 as i32),
        [u[0] - p[0], u[1] - p[1], u[2] - p[2]],
    )
}

/// Offset-binary lattice coordinate: x + 2^31 as u32.
#[inline]
pub fn lattice_coord(x: i32) -> u32 {
    (x as u32) ^ 0x8000_0000
}

/// Per-octave hash seed and lattice offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OctaveSeed3 {
    /// XORed into the lattice indices before `pcg3d`.
    pub s: [u32; 3],
    /// Added (wrapping) to the offset-binary coordinates: every octave's
    /// lattice is shifted by its own random integer vector, so no plane is a
    /// lattice-aligned plane of more than one octave (without it, x = 0 and
    /// x = +-y, which contains the S2 cube edges, were mid-cell or diagonal
    /// planes of every octave). Possible in 3D because there is no seam.
    pub off: OctaveSeed,
}

/// Seed of 3D octave `w` for a layer and stream (`ls` a 3-word layer seed):
/// one `seed4` (words 0 to 2 the hash seed) and one `pcg3d` of word 3 for the
/// lattice offset.
pub fn octave_seed3(ls: &LayerSeed, w: u32, stream: u32) -> OctaveSeed3 {
    let s = ls.seed4_cell([NOISE3_TAG | w, 0, 0], stream);
    OctaveSeed3 {
        s: [s[0], s[1], s[2]],
        off: OctaveSeed(pcg3d([s[3], s[3] ^ 0x9e37_79b9, s[3] ^ 0x7f4a_7c15])),
    }
}

/// Gradient index (0..12) of lattice point (ix, iy, iz).
#[inline]
pub fn grad3_index(ix: u32, iy: u32, iz: u32, s: &OctaveSeed3) -> usize {
    let h = pcg3d([ix ^ s.s[0], iy ^ s.s[1], iz ^ s.s[2]])[0];
    (((h >> 8) * 12) >> 24) as usize
}

/// Shifted lattice coordinates of octave `w`: offset binary plus the octave's
/// offset, wrapping mod 2^32 (indices are taken mod 2^(32 - w), so the wrap
/// is seamless; the field repeats every 2^32 units = 16,777 km, more than the
/// planet's diameter).
#[inline]
pub fn shifted(c: [u32; 3], s: &OctaveSeed3) -> [u32; 3] {
    [
        c[0].wrapping_add(s.off.0[0]),
        c[1].wrapping_add(s.off.0[1]),
        c[2].wrapping_add(s.off.0[2]),
    ]
}

/// Gradient indices of the 8 corners of the octave-`w` cell around shifted
/// coordinates `c`, corner k = dx + 2 dy + 4 dz.
pub fn cell_grads3(c: [u32; 3], w: u32, s: &OctaveSeed3) -> [usize; 8] {
    let mask = u32::MAX >> (w - 1) >> 1; // 2^(32 - w) - 1
    let lo = c.map(|x| high_index(x, w).wrapping_sub(1));
    std::array::from_fn(|k| {
        grad3_index(
            lo[0].wrapping_add((k & 1) as u32) & mask,
            lo[1].wrapping_add((k >> 1 & 1) as u32) & mask,
            lo[2].wrapping_add((k >> 2) as u32) & mask,
            s,
        )
    })
}

/// Noise value and derivatives per finest unit along ECEF x, y, z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample3<T> {
    pub v: T,
    pub d: [T; 3],
}

/// Trilinear quintic interpolation of the 8 corner terms with derivatives
/// (shared structure of the f64 and f32 paths; the shader repeats it).
macro_rules! mix3 {
    ($t:ty, $g:expr, $f:expr, $fade:expr, $dfade:expr) => {{
        let g: [[$t; 3]; 8] = $g;
        let f: [$t; 3] = $f;
        let v: [$t; 8] = std::array::from_fn(|k| {
            g[k][0] * (f[0] - (k & 1) as $t)
                + g[k][1] * (f[1] - (k >> 1 & 1) as $t)
                + g[k][2] * (f[2] - (k >> 2) as $t)
        });
        let u = [$fade(f[0]), $fade(f[1]), $fade(f[2])];
        let du = [$dfade(f[0]), $dfade(f[1]), $dfade(f[2])];
        let lerp = |a: $t, b: $t, t: $t| a + (b - a) * t;
        let x00 = lerp(v[0], v[1], u[0]);
        let x10 = lerp(v[2], v[3], u[0]);
        let x01 = lerp(v[4], v[5], u[0]);
        let x11 = lerp(v[6], v[7], u[0]);
        let y0 = lerp(x00, x10, u[1]);
        let y1 = lerp(x01, x11, u[1]);
        let val = lerp(y0, y1, u[2]);
        let gi = |c: usize| {
            lerp(
                lerp(
                    lerp(g[0][c], g[1][c], u[0]),
                    lerp(g[2][c], g[3][c], u[0]),
                    u[1],
                ),
                lerp(
                    lerp(g[4][c], g[5][c], u[0]),
                    lerp(g[6][c], g[7][c], u[0]),
                    u[1],
                ),
                u[2],
            )
        };
        let dx = gi(0)
            + du[0]
                * lerp(
                    lerp(v[1] - v[0], v[3] - v[2], u[1]),
                    lerp(v[5] - v[4], v[7] - v[6], u[1]),
                    u[2],
                );
        let dy = gi(1) + du[1] * lerp(x10 - x00, x11 - x01, u[2]);
        let dz = gi(2) + du[2] * (y1 - y0);
        (val, [dx, dy, dz])
    }};
}

/// f64 reference. `c` are offset-binary lattice coordinates
/// ([`lattice_coord`]); `sub` may be any offset that keeps the point in the
/// lattice cell of `c` (tests use that for boundary probes).
pub fn gnoise3_ref(c: [u32; 3], sub: [f64; 3], w: u32, s: &OctaveSeed3) -> Sample3<f64> {
    assert!((1..=32).contains(&w));
    let c = shifted(c, s);
    let size = (1u64 << w) as f64;
    let mask = (1u64 << w) - 1;
    let half = 1u64 << (w - 1);
    let f: [f64; 3] =
        std::array::from_fn(|k| (((c[k] as u64 & mask) ^ half) as f64 + sub[k]) / size);
    let gi = cell_grads3(c, w, s);
    let g: [[f64; 3]; 8] = std::array::from_fn(|k| GRAD12[gi[k]].map(|x| x as f64));
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let dfade = |t: f64| 30.0 * t * t * (t * (t - 2.0) + 1.0);
    let (v, d) = mix3!(f64, g, f, fade, dfade);
    let n = NORM3 as f64;
    Sample3 {
        v: v * n,
        d: d.map(|x| x * n / size),
    }
}

/// f32 noise, the shader's algorithm.
pub fn gnoise3(p: &LatticePoint3, w: u32, s: &OctaveSeed3) -> Sample3<f32> {
    assert!((1..=32).contains(&w));
    let c = shifted(p.p.map(lattice_coord), s);
    let f: [f32; 3] = std::array::from_fn(|k| fraction_f32(c[k], w, p.sub[k]));
    let gi = cell_grads3(c, w, s);
    let g: [[f32; 3]; 8] = std::array::from_fn(|k| GRAD12[gi[k]]);
    // Symmetric quintic fade, as in 2D (see noise.rs).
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
    let (v, d) = mix3!(f32, g, f, fade, dfade);
    let inv = f32::from_bits((127 - w) << 23);
    Sample3 {
        v: v * NORM3,
        d: d.map(|x| x * NORM3 * inv),
    }
}

/// Fractal sum over `table` at `p` (f64 reference), with the band-limit and
/// morph rules of [`crate::noise::fbm_ref`]; `vertex_spacing_w` is in 3D
/// finest units. Transforms subtract the 3D expectations.
pub fn fbm3_ref(
    p: &LatticePoint3,
    table: &[OctaveSpec],
    vertex_spacing_w: u32,
    morph: f32,
    ls: &LayerSeed,
    stream: u32,
) -> Sample3<f64> {
    let c = p.p.map(lattice_coord);
    let sub = p.sub.map(|x| x as f64);
    let mut acc = Sample3 {
        v: 0.0,
        d: [0.0; 3],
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
        let n = gnoise3_ref(c, sub, o.w, &octave_seed3(ls, o.w, stream));
        let (t, dt) = o.transform.apply_e(n.v, E3_ABS, E3_ONE_MINUS_ABS_SQ);
        let a = o.amp as f64 * weight;
        acc.v += a * t;
        for k in 0..3 {
            acc.d[k] += a * dt * n.d[k];
        }
    }
    acc
}

/// f32 fractal sum (the shader's algorithm), same rules as [`fbm3_ref`].
pub fn fbm3(
    p: &LatticePoint3,
    table: &[OctaveSpec],
    vertex_spacing_w: u32,
    morph: f32,
    ls: &LayerSeed,
    stream: u32,
) -> Sample3<f32> {
    let mut acc = Sample3 {
        v: 0.0f32,
        d: [0.0; 3],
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
        let n = gnoise3(p, o.w, &octave_seed3(ls, o.w, stream));
        let (t, dt) = o
            .transform
            .apply_e_f32(n.v, E3_ABS as f32, E3_ONE_MINUS_ABS_SQ as f32);
        let a = o.amp * weight;
        acc.v += a * t;
        for k in 0..3 {
            acc.d[k] += a * dt * n.d[k];
        }
    }
    acc
}
