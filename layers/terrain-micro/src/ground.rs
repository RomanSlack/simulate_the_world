//! CPU twin of `shaders/micro.slang`'s grain function, line for line (f64 for the
//! continuous values; every discrete choice comes from the same integer hashes, so
//! grain identity agrees bit for bit away from height ties).
//!
//! The ground is `H = T + max(0, max_o w_o h_o) - m(foot)`:
//! - `T`: terrain (the surface terrain draws, read from depth on the GPU);
//! - `h_o`: octave o's grains, integer-keyed on a lattice of cell size d_o in the
//!   region's tangent plane (a point needs the 2 x 2 cells of its quadrant);
//! - `w_o = smoothstep(1 px, 4 px, d_o)`: each octave grows in from 1 px to full
//!   height at 4 px of footprint;
//! - `m(foot)`: the mean of the max term at that footprint, so the detail is zero-mean
//!   on the terrain at every footprint (scale consistency, `tables`).

use crate::recipe::{GroundRecipe, Kind, OctaveConst, octave_consts};

/// Footprint (px) at which an octave starts to appear and where it reaches full weight.
pub const FADE_PX: [f64; 2] = [1.0, 4.0];

pub fn lowbias32(x0: u32) -> u32 {
    let mut x = x0;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

pub fn hash4(a: u32, b: i32, c: i32, d: u32) -> u32 {
    lowbias32(a ^ lowbias32((b as u32) ^ lowbias32((c as u32) ^ lowbias32(d))))
}

pub fn u01(h: u32) -> f64 {
    (h >> 8) as f64 * (1.0 / 16_777_216.0)
}

pub fn rnd(h: u32, k: u32) -> f64 {
    u01(lowbias32(h ^ k.wrapping_mul(0x9E37_79B9)))
}

/// Byte k of a hash in [0, 1].
pub fn b8(h: u32, k: u32) -> f64 {
    ((h >> (8 * k)) & 255) as f64 * (1.0 / 255.0)
}

pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Value noise on an integer lattice (S10 `vnoise`).
pub fn vnoise(p: [f64; 2], seed: u32) -> f64 {
    let i = [p[0].floor(), p[1].floor()];
    let f = [p[0] - i[0], p[1] - i[1]];
    let ii = [i[0] as i32, i[1] as i32];
    let u = [f[0] * f[0] * (3.0 - 2.0 * f[0]), f[1] * f[1] * (3.0 - 2.0 * f[1])];
    let a = rnd(hash4(seed, ii[0], ii[1], 3), 0);
    let b = rnd(hash4(seed, ii[0] + 1, ii[1], 3), 0);
    let c = rnd(hash4(seed, ii[0], ii[1] + 1, 3), 0);
    let d = rnd(hash4(seed, ii[0] + 1, ii[1] + 1, 3), 0);
    mix(mix(a, b, u[0]), mix(c, d, u[0]), u[1])
}

/// Octave seed for a region seed (S10: `seed ^ (o * 0x51ED27)`).
pub fn octave_seed(seed: u32, o: u32) -> u32 {
    seed ^ o.wrapping_mul(0x51ED27)
}

/// The camera's place on octave o's lattice: integer cell and the offset inside it
/// (m), computed in f64 on the CPU so the GPU only adds small camera-relative offsets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OctCam {
    pub cell: [i32; 2],
    pub frac: [f32; 2],
}

impl OctCam {
    /// `xy`: camera position in the region's tangent plane (m).
    pub fn new(xy: [f64; 2], cell: f64) -> Self {
        let c = [(xy[0] / cell).floor(), (xy[1] / cell).floor()];
        OctCam { cell: [c[0] as i32, c[1] as i32], frac: [(xy[0] - c[0] * cell) as f32, (xy[1] - c[1] * cell) as f32] }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grain {
    /// Height above the terrain (m, before the footprint weight).
    pub h: f64,
    /// Identity hash.
    pub id: u32,
    /// Local normalized coordinates.
    pub lq: [f64; 2],
    /// Height scale (m).
    pub hz: f64,
    /// Centre, camera-relative (m).
    pub ctr: [f64; 2],
    /// (cos, sin) of the grain's rotation.
    pub rot: [f64; 2],
}

const FACET_DIRS: [[f64; 2]; 5] = [[1.0, 0.0], [0.309, 0.951], [-0.809, 0.588], [-0.809, -0.588], [0.309, -0.951]];

/// Shape height in units of the grain's height scale; < -1 outside the outline.
pub fn grain_shape(oc: &OctaveConst, gh: u32, h2: u32, q: [f64; 2]) -> f64 {
    let h3 = lowbias32(gh ^ 0x68E3_1DA4);
    let e = mix(oc.elong[0] as f64, oc.elong[1] as f64, b8(h2, 2));
    let v = [q[0], q[1] / e];
    let s = 1.0 - (v[0] * v[0] + v[1] * v[1]);
    if s <= 0.0 {
        return -2.0;
    }
    let mut dome = s.powf(oc.pe as f64);
    let ang = oc.angular as f64;
    if ang > 0.0 {
        // convex block: tilted top face and facet planes (min of planes)
        let h4 = lowbias32(gh ^ 0x2C1B_3C6D);
        let mut hp = 0.92 + 0.3 * ((b8(h3, 0) - 0.5) * v[0] + (b8(h3, 1) - 0.5) * v[1]);
        let nf = if oc.kind == Kind::Rock as u32 { 5 } else { 2 };
        for (k, fd) in FACET_DIRS.iter().enumerate().take(nf) {
            let k = k as u32;
            let g = 0.9 + 1.6 * b8(h4, k & 3);
            let t = 0.85 + 0.3 * b8(h3, (k + 2) & 3);
            hp = hp.min(t + g * 0.25 - g * (v[0] * fd[0] + v[1] * fd[1]));
        }
        dome = mix(dome, (dome * 1.25).min(hp), ang);
    }
    if oc.kind == Kind::Crumb as u32 {
        dome *= 0.85 + 0.15 * (v[0] * (b8(h3, 0) - 0.5) + v[1] * (b8(h3, 1) - 0.5)) * 4.0;
    }
    dome
}

/// Octave `o` at camera-relative point `x`: the highest grain among the 4 quadrant
/// cells x slots, or None. Grains that cannot exceed `thr` (m) are skipped.
pub fn octave_eval(oc: &OctaveConst, seed_o: u32, cam: &OctCam, x: [f64; 2], thr: f64) -> Option<Grain> {
    let cell = oc.cell as f64;
    let frac = [cam.frac[0] as f64, cam.frac[1] as f64];
    let q = [(frac[0] + x[0]) / cell, (frac[1] + x[1]) / cell];
    let fq = [q[0].floor(), q[1].floor()];
    let fr = [q[0] - fq[0], q[1] - fq[1]];
    let ox = if fr[0] < 0.5 { -1 } else { 0 };
    let oy = if fr[1] < 0.5 { -1 } else { 0 };
    let mut best: Option<Grain> = None;
    let mut best_h = thr;
    // bound on the shape (grain_shape): 1.25 for blocks and domes, 1.6 with a crumb's tilt
    let shmax = if oc.kind == Kind::Crumb as u32 { 1.6 } else { 1.3 };
    for j in 0..2 {
        for i in 0..2 {
            let off = [ox + i, oy + j];
            let cc = [cam.cell[0].wrapping_add(fq[0] as i32).wrapping_add(off[0]), cam.cell[1].wrapping_add(fq[1] as i32).wrapping_add(off[1])];
            for s in 0..oc.slots {
                let gh = hash4(seed_o, cc[0], cc[1], s);
                if u01(gh) >= oc.occ as f64 {
                    continue;
                }
                let h1 = lowbias32(gh ^ 0x9E37_79B9);
                let h2 = lowbias32(gh ^ 0x85EB_CA6B);
                let d = oc.d as f64 * (-b8(h2, 0)).exp2(); // log-uniform in [d/2, d]
                let hz = oc.h_ratio as f64 * d;
                let bury = mix(oc.bury[0] as f64, oc.bury[1] as f64, b8(h2, 1));
                if hz * (shmax - bury) <= best_h {
                    continue;
                }
                let a = 0.5 * d;
                let jit = [(h1 & 65535) as f64 * (1.0 / 65536.0), (h1 >> 16) as f64 * (1.0 / 65536.0)];
                let ctr = [(fq[0] + off[0] as f64 + jit[0]) * cell - frac[0], (fq[1] + off[1] as f64 + jit[1]) * cell - frac[1]];
                let rel = [x[0] - ctr[0], x[1] - ctr[1]];
                if rel[0] * rel[0] + rel[1] * rel[1] >= a * a {
                    continue;
                }
                let rv = [b8(h2, 3) - 0.5 + 1e-3, b8(gh, 1) - 0.5];
                let rl = (rv[0] * rv[0] + rv[1] * rv[1]).sqrt();
                let cs = [rv[0] / rl, rv[1] / rl];
                let lq = [(cs[0] * rel[0] + cs[1] * rel[1]) / a, (-cs[1] * rel[0] + cs[0] * rel[1]) / a];
                let sh = grain_shape(oc, gh, h2, lq);
                if sh < -1.0 {
                    continue;
                }
                let h = hz * (sh - bury);
                if h > best_h {
                    best_h = h;
                    best = Some(Grain { h, id: gh, lq, hz, ctr, rot: cs });
                }
            }
        }
    }
    best
}

/// Height (m, before the weight) of one known grain at `x`; the edge value 0 shape
/// outside its outline (finite differences only).
pub fn grain_h(oc: &OctaveConst, g: &Grain, x: [f64; 2]) -> f64 {
    let h2 = lowbias32(g.id ^ 0x85EB_CA6B);
    let d = oc.d as f64 * (-b8(h2, 0)).exp2();
    let bury = mix(oc.bury[0] as f64, oc.bury[1] as f64, b8(h2, 1));
    let rel = [x[0] - g.ctr[0], x[1] - g.ctr[1]];
    let cs = g.rot;
    let a = 0.5 * d;
    let lq = [(cs[0] * rel[0] + cs[1] * rel[1]) / a, (-cs[1] * rel[0] + cs[0] * rel[1]) / a];
    let mut sh = grain_shape(oc, g.id, h2, lq);
    if sh < -1.0 {
        sh = 0.0;
    }
    g.hz * (sh - bury)
}

/// Everything the grain function needs besides the octave table (mirrors the GPU
/// recipe buffer).
#[derive(Clone, Debug)]
pub struct Consts {
    pub oct: Vec<OctaveConst>,
    pub lith: Vec<([f64; 3], f64)>,
    pub rock_sat: f64,
    pub rock_val: f64,
    pub rock_var: f64,
    pub lichen: f64,
    pub matrix: [f64; 3],
}

impl Consts {
    pub fn new(r: &GroundRecipe) -> Self {
        let cum = r.lith_cum();
        Consts {
            oct: octave_consts(r),
            lith: r.lith.iter().zip(cum).map(|(l, c)| (l.rgb, c)).collect(),
            rock_sat: r.rock_sat,
            rock_val: r.rock_val,
            rock_var: r.rock_var,
            lichen: r.lichen,
            matrix: r.matrix_rgb(),
        }
    }
}

/// Albedo of a grain at camera-relative `x` (S10 `grain_albedo` for rock, sand and
/// crumb; lichen keyed on grain-local coordinates instead of world ones).
pub fn grain_albedo(k: &Consts, o: usize, g: &Grain, x: [f64; 2]) -> [f64; 3] {
    let kind = k.oct[o].kind;
    if kind == Kind::Rock as u32 {
        let u = rnd(g.id, 70);
        let mut li = 0;
        for (i, l) in k.lith.iter().enumerate() {
            if u >= l.1 {
                li = i + 1;
            }
        }
        let fresh = k.lith[li.min(k.lith.len() - 1)].0;
        let yl = 0.2126 * fresh[0] + 0.7152 * fresh[1] + 0.0722 * fresh[2];
        let rv = k.rock_var;
        let gain = k.rock_val * (1.0 - 0.5 * rv + rv * rnd(g.id, 71));
        let mut c: [f64; 3] = std::array::from_fn(|i| (yl + (fresh[i] - yl) * k.rock_sat) * gain);
        if k.lichen > 0.0 {
            let sc = g.hz * 1.2;
            let pl = [x[0] - g.ctr[0], x[1] - g.ctr[1]];
            let off = (g.id & 255) as f64;
            let n1 = vnoise([pl[0] / sc + off, pl[1] / sc + off], g.id) * 0.65 + vnoise([pl[0] / (sc * 0.3), pl[1] / (sc * 0.3)], g.id ^ 5) * 0.35;
            let cover = smoothstep(1.0 - k.lichen - 0.06, 1.0 - k.lichen + 0.06, n1);
            let lcol = if rnd(g.id, 72) > 0.5 { [0.30, 0.33, 0.10] } else { [0.035, 0.035, 0.03] };
            c = std::array::from_fn(|i| mix(c[i], lcol[i], cover));
        }
        return c;
    }
    if kind == Kind::Sand as u32 {
        let r = rnd(g.id, 84);
        let m = if r > 0.8 { [0.10, 0.09, 0.08] } else { [0.42, 0.38, 0.32] };
        let s = 0.8 + 0.4 * rnd(g.id, 85);
        return m.map(|v| v * s);
    }
    let s = 0.75 + 0.5 * rnd(g.id, 86);
    k.matrix.map(|v| v * s)
}

/// Octave weights at footprint `foot` (m per pixel).
pub fn weights(k: &Consts, foot: f64) -> Vec<f64> {
    k.oct.iter().map(|o| smoothstep(FADE_PX[0] * foot, FADE_PX[1] * foot, o.d as f64)).collect()
}

/// The surface at one point with the given weights: weighted max height and the top
/// grain, and the albedo the pixel shows there (a grain's colour grows in with its
/// weight over the matrix colour).
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub h: f64,
    pub top: Option<(usize, Grain)>,
    pub albedo: [f64; 3],
}

pub fn point_sample(k: &Consts, seed: u32, cams: &[OctCam], w: &[f64], x: [f64; 2]) -> Sample {
    let mut m = 0.0;
    let mut top = None;
    for (o, oc) in k.oct.iter().enumerate() {
        if w[o] <= 0.0 {
            continue;
        }
        if let Some(g) = octave_eval(oc, octave_seed(seed, o as u32), &cams[o], x, m / w[o])
            && w[o] * g.h > m
        {
            m = w[o] * g.h;
            top = Some((o, g));
        }
    }
    let albedo = match &top {
        Some((o, g)) => {
            let a = grain_albedo(k, *o, g, x);
            std::array::from_fn(|c| mix(k.matrix[c], a[c], w[*o]))
        }
        None => k.matrix,
    };
    Sample { h: m, top, albedo }
}
