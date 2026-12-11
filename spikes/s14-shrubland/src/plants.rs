//! Plant library: big sagebrush and Gambel oak ramet variants, built deterministically from
//! integer seeds (procgen-core `seed4`), turned into render primitives (leaf quads with an
//! analytic outline, wood cylinders), BVHs, and every coarser level derived from the level
//! below it.
//!
//! LOD chain per variant (ADR 0010; nothing hand-tuned):
//!   L0   every leaf and wood segment (tight BVH).
//!   L0m  the same prims with leaf bounds inflated 2x, used inside the L0 -> L1 morph range
//!        where leaves are kept by `hash < keep(d)` and scaled by 1/sqrt(keep) (area kept,
//!        Cook, Halstead, Planck and Ryu 2007, "Stochastic simplification of aggregate detail").
//!   L1   leaves with hash < 1/4, pre-scaled 2x (the end state of the morph).
//!   L2   one GORT-style crown: an ellipsoid of turbid medium. Envelope from the leaf position
//!        quantiles, element projection function G(mu) and scattering table from the actual
//!        leaf and wood normals, and one scalar (clumping Omega) fitted so the crown's
//!        directional effective opaque area matches ray casting through L1.
//!   L3   stand material (measure.rs bake), baked from brute-force L0 tiles (e03).

use rayon::prelude::*;
use stw_procgen_core::{WorldSeeds, rand01};

pub const WORLD_SEED: u64 = 0x5714_5714_0000_0001;
/// Appearance layer id for shrub morphology seeds (ecology rule 6: plant layers seed
/// morphology with their own layer id). Placeholder until `shrubs` has an id.
pub const LAYER_SHRUBS: u16 = 41;
pub const NVAR: usize = 16;

pub const KIND_SAGE_LEAF: u32 = 0;
pub const KIND_OAK_LEAF: u32 = 1;
pub const KIND_WOOD: u32 = 2;

/// GPU primitive, 12 words. Leaf: a = petiole base, b = midrib vector (full length),
/// c = across vector (full width), outline from (u, v) in [0,1] x [-0.5, 0.5].
/// Wood: a = p0, b = p1, c.x = radius.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug)]
pub struct Prim {
    pub a: [f32; 3],
    pub kind: u32,
    pub b: [f32; 3],
    pub h: f32, // stochastic-simplification hash in [0,1)
    pub c: [f32; 3],
    pub alb: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug, Default)]
pub struct Node {
    pub min: [f32; 3],
    pub a: u32, // internal: left child (right = a + 1); leaf: first prim
    pub max: [f32; 3],
    pub n: u32, // 0 = internal, else prim count
}

#[derive(Clone, Copy, Debug)]
pub enum Species {
    Sage,
    Oak,
}

pub struct Variant {
    pub species: Species,
    pub height: f32,
    pub prims: [Vec<Prim>; 3], // L0, L0m (same prims, inflated bounds), L1
    pub nodes: [Vec<Node>; 3],
    pub bmin: [f32; 3],
    pub bmax: [f32; 3],
    pub leaves: usize,
    pub wood: usize,
    pub leaf_area: f64,
    /// L2 crown: centre, horizontal and vertical semi-axes, clumping, sigma scale
    /// (sigma_t(mu) = sig * Gn(mu), 1/m), and the fit residuals per direction.
    pub ell_c: [f32; 3],
    pub ell_a: f32,
    pub ell_b: f32,
    pub omega: f32,
    pub sig: f32,
    pub fit: Vec<(f32, f32, f32)>, // (view zenith deg, A_eff L1 m2, A_eff L2 m2)
}

// ---- small vector helpers ---------------------------------------------------------------

pub fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}
pub fn nrm(a: [f32; 3]) -> [f32; 3] {
    mul(a, 1.0 / len(a).max(1e-20))
}
fn perp(d: [f32; 3]) -> [f32; 3] {
    let t = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    nrm(cross(d, t))
}
fn rot_about(v: [f32; 3], axis: [f32; 3], ang: f32) -> [f32; 3] {
    // Rodrigues
    let (s, c) = ang.sin_cos();
    add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(axis, v) * (1.0 - c)))
}

/// Deterministic random stream from procgen-core seeds: `seed4(words, layer, stream)`.
pub struct Rng {
    words: Vec<u32>,
    stream: u32,
    buf: [u32; 4],
    k: usize,
    seeds: WorldSeeds,
}
impl Rng {
    pub fn new(words: &[u32]) -> Rng {
        Rng {
            words: words.to_vec(),
            stream: 0,
            buf: [0; 4],
            k: 4,
            seeds: WorldSeeds { world_seed: WORLD_SEED, generator_version: vec![], placement_version: vec![] },
        }
    }
    pub fn u32(&mut self) -> u32 {
        if self.k == 4 {
            self.buf = self.seeds.seed4(&self.words, LAYER_SHRUBS, self.stream);
            self.stream += 1;
            self.k = 0;
        }
        self.k += 1;
        self.buf[self.k - 1]
    }
    pub fn f(&mut self) -> f32 {
        rand01(self.u32())
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

// ---- leaf outlines (mirrored exactly in trace.wgsl) ---------------------------------------

/// Big sagebrush persistent leaf: narrowly cuneate, three teeth at the tip.
pub fn sage_inside(u: f32, v: f32) -> bool {
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let hw = 0.5 * (0.18 + 0.82 * (u / 0.82).min(1.0));
    let tip = 0.82 + 0.18 * (0.5 + 0.5 * (6.0 * std::f32::consts::PI * v).cos());
    v.abs() <= hw && u <= tip
}
/// Gambel oak leaf: short petiole, obovate lamina, 3.5 deep lobes per side.
pub fn oak_inside(u: f32, v: f32) -> bool {
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    if u < 0.08 {
        return v.abs() <= 0.02;
    }
    let w = (u - 0.08) / 0.92;
    let env = 0.5 * (std::f32::consts::PI * w).sin().powf(0.7) * (0.6 + 0.4 * w);
    let sinus = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * 3.5 * w).cos();
    v.abs() <= env * (1.0 - 0.55 * sinus).max(0.08)
}
fn outline_frac(f: fn(f32, f32) -> bool) -> f64 {
    let n = 400;
    let mut c = 0usize;
    for i in 0..n {
        for j in 0..n {
            let u = (i as f32 + 0.5) / n as f32;
            let v = (j as f32 + 0.5) / n as f32 - 0.5;
            if f(u, v) {
                c += 1;
            }
        }
    }
    c as f64 / (n * n) as f64
}

// ---- species generators -----------------------------------------------------------------

struct Builder {
    prims: Vec<Prim>,
    rng: Rng,
}
impl Builder {
    fn wood(&mut self, p0: [f32; 3], p1: [f32; 3], r: f32) {
        let h = self.rng.f();
        self.prims.push(Prim { a: p0, kind: KIND_WOOD, b: p1, h, c: [r, 0.0, 0.0], alb: 1.0 });
    }
    fn leaf(&mut self, kind: u32, base: [f32; 3], axis: [f32; 3], normal_hint: [f32; 3], l: f32, w: f32, alb: f32) {
        let ax = nrm(axis);
        let across = nrm(cross(ax, normal_hint));
        let h = self.rng.f();
        self.prims.push(Prim { a: base, kind, b: mul(ax, l), h, c: mul(across, w), alb });
    }
}

/// Parameters (sources in README, "Plant data"). Lengths in m.
pub struct SageP {
    pub height: (f32, f32),
    pub width_ratio: (f32, f32), // crown diameter / height
    pub stems: (u32, u32),
    pub leaf_len: (f32, f32),
    pub leaf_w_ratio: f32, // tip width / length
    pub crown_lai: f32,    // leaf area / crown projected area
}
pub const SAGE: SageP = SageP {
    height: (0.6, 1.2),
    width_ratio: (1.3, 1.9),
    stems: (4, 7),
    leaf_len: (0.010, 0.025),
    leaf_w_ratio: 0.33,
    crown_lai: 2.5,
};

/// Recursive branching; segments of depth >= `leaf_depth` are returned in `tips` (they carry
/// leaves: sagebrush short shoots grow from axillary buds along the younger long shoots).
#[allow(clippy::too_many_arguments)]
fn grow_branch(b: &mut Builder, p: [f32; 3], dir: [f32; 3], l: f32, r: f32, depth: u32, max_depth: u32, leaf_depth: u32, tips: &mut Vec<([f32; 3], [f32; 3])>, up: f32, spread: (f32, f32)) {
    let end = add(p, mul(dir, l));
    b.wood(p, end, r);
    if depth >= leaf_depth {
        tips.push((p, end));
    }
    if depth == max_depth {
        return;
    }
    let nchild = if b.rng.f() < 0.5 { 2 } else { 3 };
    let phase = b.rng.f() * std::f32::consts::TAU;
    for k in 0..nchild {
        let az = phase + k as f32 * std::f32::consts::TAU / nchild as f32 + b.rng.range(-0.4, 0.4);
        let tilt = b.rng.range(spread.0, spread.1);
        let ax = rot_about(perp(dir), dir, az);
        let mut nd = rot_about(dir, ax, tilt);
        nd = nrm(add(nd, [0.0, 0.0, up]));
        let at = if k == 0 { 1.0 } else { b.rng.range(0.55, 0.95) };
        let start = add(p, mul(dir, l * at));
        let cl = l * b.rng.range(0.62, 0.8);
        grow_branch(b, start, nd, cl, r * 0.68, depth + 1, max_depth, leaf_depth, tips, up, spread);
    }
}

/// Scale the wood skeleton (all prims so far) to a target envelope: height h, radius rad.
fn scale_pt(q: [f32; 3], sc: (f32, f32)) -> [f32; 3] {
    [q[0] * sc.0, q[1] * sc.0, q[2] * sc.1]
}

fn fit_envelope(prims: &mut [Prim], h: f32, rad: f32) -> (f32, f32) {
    let (mut zmax, mut rmax) = (1e-6f32, 1e-6f32);
    for p in prims.iter() {
        for q in [p.a, p.b] {
            zmax = zmax.max(q[2]);
            rmax = rmax.max((q[0] * q[0] + q[1] * q[1]).sqrt());
        }
    }
    let (sz, sr) = (h / zmax, rad / rmax);
    for p in prims.iter_mut() {
        for q in [&mut p.a, &mut p.b] {
            q[0] *= sr;
            q[1] *= sr;
            q[2] *= sz;
        }
        p.c[0] *= sr.min(sz).sqrt(); // radii shrink gently with the envelope
    }
    (sr, sz)
}

pub fn grow_sage(v: u32) -> Vec<Prim> {
    let p = &SAGE;
    let mut b = Builder { prims: vec![], rng: Rng::new(&[1, v]) };
    let h = b.rng.range(p.height.0, p.height.1);
    let rad = 0.5 * h * b.rng.range(p.width_ratio.0, p.width_ratio.1);
    // short trunk dividing near the ground into several ascending stems
    let ht = h * b.rng.range(0.06, 0.14);
    b.wood([0.0, 0.0, 0.0], [0.0, 0.0, ht], 0.025);
    let ns = p.stems.0 + b.rng.u32() % (p.stems.1 - p.stems.0 + 1);
    let mut tips = vec![];
    let phase = b.rng.f() * std::f32::consts::TAU;
    for k in 0..ns {
        let az = phase + k as f32 * std::f32::consts::TAU / ns as f32 + b.rng.range(-0.3, 0.3);
        let el = b.rng.range(0.85, 1.25); // 49 to 72 deg from horizontal
        let d = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
        grow_branch(&mut b, [0.0, 0.0, ht], d, 0.42, 0.014, 0, 4, 2, &mut tips, 0.35, (0.35, 0.6));
    }
    let sc = fit_envelope(&mut b.prims, h * 0.93, rad * 0.93);
    let term: Vec<([f32; 3], [f32; 3])> = tips.iter().map(|&(a0, b0)| (scale_pt(a0, sc), scale_pt(b0, sc))).collect();
    // leaf area target from crown LAI
    let target_area = p.crown_lai * std::f32::consts::PI * rad * rad;
    let frac = outline_frac(sage_inside) as f32;
    let mean_l = 0.5 * (p.leaf_len.0 + p.leaf_len.1);
    let leaf_a = frac * mean_l * mean_l * p.leaf_w_ratio * 1.08; // E[l^2] for uniform l
    let nleaf = (target_area / leaf_a) as usize;
    // fascicles of 10 leaves spaced evenly along all leaf-bearing segments
    let ltot: f32 = term.iter().map(|(a0, b0)| len(sub(*b0, *a0))).sum();
    let spacing = ltot / (nleaf as f32 / 10.0).max(1.0);
    for (a0, b0) in term {
        let axis = nrm(sub(b0, a0));
        let x = len(sub(b0, a0)) / spacing;
        let nf = x as usize + (b.rng.f() < x.fract()) as usize;
        for f in 0..nf {
            let t = 0.05 + (f as f32 + b.rng.f()) / nf as f32;
            let base0 = add(a0, mul(sub(b0, a0), t));
            // short shoot: a 1.5 cm rosette axis leaning out and up from the long shoot
            let sdir = nrm(add(add(perp(axis), [0.0, 0.0, 0.8]), mul(axis, 0.5)));
            let sdir = rot_about(sdir, axis, b.rng.f() * std::f32::consts::TAU);
            for q in 0..10 {
                let base = add(base0, mul(sdir, 0.015 * q as f32 / 10.0));
                // leaves ascending: 20 to 85 deg elevation, any azimuth, random roll
                let az = b.rng.f() * std::f32::consts::TAU;
                let el = b.rng.range(0.35, 1.48);
                let mut d = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
                d = nrm(add(d, mul(axis, 0.35)));
                let roll = b.rng.f() * std::f32::consts::TAU;
                let nh = rot_about(perp(d), d, roll);
                let l = b.rng.range(p.leaf_len.0, p.leaf_len.1);
                let alb = b.rng.range(0.9, 1.1);
                b.leaf(KIND_SAGE_LEAF, base, d, nh, l, l * p.leaf_w_ratio, alb);
            }
        }
    }
    b.prims
}

pub struct OakP {
    pub heights: [f32; 4], // height classes of the variant library
    pub leaf_len: (f32, f32),
    pub leaf_w_ratio: f32,
    /// leaf area of a ramet of height 3 m (stand LAI / stem density), scaled with (h/3)^2
    pub leaf_area_3m: f32,
}
/// Stand LAI 3.5 (UNVERIFIED estimate, no Gambel oak LAI found) over 3.0 stems/m2
/// (Chalmers et al. 2015 clump mean) gives 1.17 m2 per 3 m ramet.
pub const OAK: OakP = OakP { heights: [1.5, 2.5, 3.5, 5.0], leaf_len: (0.07, 0.13), leaf_w_ratio: 0.6, leaf_area_3m: 1.17 };

pub fn grow_oak(v: u32) -> Vec<Prim> {
    let p = &OAK;
    let mut b = Builder { prims: vec![], rng: Rng::new(&[2, v]) };
    let h = p.heights[(v as usize / 4) % 4] * b.rng.range(0.92, 1.08);
    let rad = h * b.rng.range(0.15, 0.25); // narrow ramets inside a thicket (0.58 m spacing)
    let lean = [b.rng.range(-0.08, 0.08), b.rng.range(-0.08, 0.08), 1.0];
    let hb = h * b.rng.range(0.35, 0.5);
    let r0 = 0.008 * h + 0.006; // stems 2 to 10 cm in diameter
    let top = mul(nrm(lean), hb);
    b.wood([0.0, 0.0, 0.0], top, r0);
    let mut tips = vec![];
    let nl = 3 + b.rng.u32() % 3;
    let phase = b.rng.f() * std::f32::consts::TAU;
    for k in 0..nl {
        let az = phase + k as f32 * std::f32::consts::TAU / nl as f32 + b.rng.range(-0.4, 0.4);
        let el = b.rng.range(0.75, 1.15);
        let d = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
        let start = mul(top, b.rng.range(0.7, 1.0));
        grow_branch(&mut b, start, d, 0.5, r0 * 0.5, 0, 3, 3, &mut tips, 0.25, (0.3, 0.7));
    }
    // leader
    grow_branch(&mut b, top, [0.0, 0.0, 1.0], 0.6, r0 * 0.6, 1, 3, 3, &mut tips, 0.3, (0.25, 0.5));
    let sc = fit_envelope(&mut b.prims, h * 0.95, rad);
    let term: Vec<([f32; 3], [f32; 3])> = tips.iter().map(|&(a0, b0)| (scale_pt(a0, sc), scale_pt(b0, sc))).collect();
    let target_area = p.leaf_area_3m * (h / 3.0).powi(2);
    let frac = outline_frac(oak_inside) as f32;
    let mean_l = 0.5 * (p.leaf_len.0 + p.leaf_len.1);
    let leaf_a = frac * mean_l * mean_l * p.leaf_w_ratio * 1.03;
    let nleaf = (target_area / leaf_a) as usize;
    let per_twig = (nleaf / term.len().max(1)).max(1);
    for (a0, b0) in term {
        let axis = nrm(sub(b0, a0));
        // leaves clustered near shoot tips, blades held near horizontal (sun leaves)
        for k in 0..per_twig {
            let t = 0.45 + 0.6 * (k as f32 + b.rng.f()) / per_twig as f32;
            let base = add(a0, mul(sub(b0, a0), t));
            let az = b.rng.f() * std::f32::consts::TAU;
            let el = b.rng.range(-0.35, 0.5);
            let mut d = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
            d = nrm(add(d, mul(axis, 0.3)));
            // blade normal close to vertical: across vector horizontal-ish
            let tilt = b.rng.range(-0.5, 0.5);
            let across0 = nrm(cross([0.0, 0.0, 1.0], d));
            let nh0 = nrm(cross(d, across0));
            let nh = rot_about(nh0, d, tilt);
            let l = b.rng.range(p.leaf_len.0, p.leaf_len.1);
            let alb = b.rng.range(0.9, 1.1);
            b.leaf(KIND_OAK_LEAF, base, d, nh, l, l * p.leaf_w_ratio, alb);
        }
    }
    b.prims
}

// ---- geometry: bounds, intersection, BVH ------------------------------------------------

pub fn leaf_normal(p: &Prim) -> [f32; 3] {
    nrm(cross(p.b, p.c))
}

pub fn prim_aabb(p: &Prim, inflate: f32) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let mut ext = |q: [f32; 3]| {
        for k in 0..3 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    };
    if p.kind == KIND_WOOD {
        let r = p.c[0];
        for q in [p.a, p.b] {
            ext(sub(q, [r, r, r]));
            ext(add(q, [r, r, r]));
        }
    } else {
        // leaf scaled by `inflate` about its centre
        let cen = add(p.a, mul(p.b, 0.5));
        let e1 = mul(p.b, inflate);
        let e2 = mul(p.c, inflate * 0.5);
        let o = sub(cen, mul(e1, 0.5));
        for q in [add(o, e2), sub(o, e2), add(add(o, e1), e2), sub(add(o, e1), e2)] {
            ext(q);
        }
    }
    (lo, hi)
}

pub fn prim_area(p: &Prim, frac: [f64; 2]) -> f64 {
    if p.kind == KIND_WOOD {
        0.0
    } else {
        len(p.b) as f64 * len(p.c) as f64 * frac[p.kind as usize]
    }
}

/// Ray vs primitive (local frame). Leaf scale s about its centre (1 for L0/L1).
pub fn hit_prim(p: &Prim, o: [f32; 3], d: [f32; 3], tmax: f32, s: f32) -> Option<f32> {
    if p.kind == KIND_WOOD {
        let ab = sub(p.b, p.a);
        let ao = sub(o, p.a);
        let ab2 = dot(ab, ab);
        let dd = d;
        let a = dot(dd, dd) - dot(dd, ab).powi(2) / ab2;
        let bq = dot(dd, ao) - dot(dd, ab) * dot(ao, ab) / ab2;
        let c = dot(ao, ao) - dot(ao, ab).powi(2) / ab2 - p.c[0] * p.c[0];
        let disc = bq * bq - a * c;
        if disc < 0.0 || a < 1e-12 {
            return None;
        }
        let t = (-bq - disc.sqrt()) / a;
        if t <= 1e-5 || t >= tmax {
            return None;
        }
        let y = dot(add(ao, mul(dd, t)), ab) / ab2;
        if (0.0..=1.0).contains(&y) { Some(t) } else { None }
    } else {
        let cen = add(p.a, mul(p.b, 0.5));
        let e1 = mul(p.b, s);
        let e2 = mul(p.c, s);
        let org = sub(cen, mul(e1, 0.5));
        let n = cross(e1, e2);
        let dn = dot(d, n);
        if dn.abs() < 1e-14 {
            return None;
        }
        let t = dot(sub(org, o), n) / dn;
        if t <= 1e-5 || t >= tmax {
            return None;
        }
        let q = sub(add(o, mul(d, t)), org);
        let u = dot(q, e1) / dot(e1, e1);
        let v = dot(q, e2) / dot(e2, e2);
        let inside = if p.kind == KIND_SAGE_LEAF { sage_inside(u, v) } else { oak_inside(u, v) };
        if inside { Some(t) } else { None }
    }
}

pub fn build_bvh(prims: &mut [Prim], inflate: f32) -> Vec<Node> {
    let n = prims.len();
    let boxes: Vec<([f32; 3], [f32; 3])> = prims.iter().map(|p| prim_aabb(p, inflate)).collect();
    let mut idx: Vec<u32> = (0..n as u32).collect();
    let mut nodes = vec![Node::default()];
    fn bounds(ix: &[u32], boxes: &[([f32; 3], [f32; 3])]) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for &i in ix {
            let (a, b) = boxes[i as usize];
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        (lo, hi)
    }
    fn area(lo: [f32; 3], hi: [f32; 3]) -> f32 {
        let d = sub(hi, lo);
        if d[0] < 0.0 {
            return 0.0;
        }
        2.0 * (d[0] * d[1] + d[1] * d[2] + d[2] * d[0])
    }
    // iterative build: (node index, range)
    let mut stack = vec![(0usize, 0usize, n)];
    while let Some((ni, s, e)) = stack.pop() {
        let (lo, hi) = bounds(&idx[s..e], &boxes);
        nodes[ni].min = lo;
        nodes[ni].max = hi;
        let cnt = e - s;
        if cnt <= 4 {
            nodes[ni].a = s as u32;
            nodes[ni].n = cnt as u32;
            continue;
        }
        // binned SAH on centroids
        let mut clo = [f32::MAX; 3];
        let mut chi = [f32::MIN; 3];
        for &i in &idx[s..e] {
            let (a, b) = boxes[i as usize];
            for k in 0..3 {
                let c = 0.5 * (a[k] + b[k]);
                clo[k] = clo[k].min(c);
                chi[k] = chi[k].max(c);
            }
        }
        const NB: usize = 12;
        let mut best = (f32::MAX, 0usize, 0usize);
        for ax in 0..3 {
            let ext = chi[ax] - clo[ax];
            if ext < 1e-9 {
                continue;
            }
            let mut bc = [0usize; NB];
            let mut bb = [([f32::MAX; 3], [f32::MIN; 3]); NB];
            for &i in &idx[s..e] {
                let (a, b) = boxes[i as usize];
                let c = 0.5 * (a[ax] + b[ax]);
                let k = (((c - clo[ax]) / ext) * NB as f32).min(NB as f32 - 1.0) as usize;
                bc[k] += 1;
                for q in 0..3 {
                    bb[k].0[q] = bb[k].0[q].min(a[q]);
                    bb[k].1[q] = bb[k].1[q].max(b[q]);
                }
            }
            for split in 1..NB {
                let (mut l, mut r) = (([f32::MAX; 3], [f32::MIN; 3]), ([f32::MAX; 3], [f32::MIN; 3]));
                let (mut nl, mut nr) = (0, 0);
                for k in 0..NB {
                    let tgt = if k < split { &mut l } else { &mut r };
                    if bc[k] == 0 {
                        continue;
                    }
                    for q in 0..3 {
                        tgt.0[q] = tgt.0[q].min(bb[k].0[q]);
                        tgt.1[q] = tgt.1[q].max(bb[k].1[q]);
                    }
                    if k < split {
                        nl += bc[k];
                    } else {
                        nr += bc[k];
                    }
                }
                if nl == 0 || nr == 0 {
                    continue;
                }
                let cost = area(l.0, l.1) * nl as f32 + area(r.0, r.1) * nr as f32;
                if cost < best.0 {
                    best = (cost, ax, split);
                }
            }
        }
        let mid;
        if best.0 == f32::MAX {
            mid = s + cnt / 2;
        } else {
            let (ax, split) = (best.1, best.2);
            let ext = chi[ax] - clo[ax];
            let slice = &mut idx[s..e];
            let mut i = 0;
            let mut j = slice.len();
            while i < j {
                let (a, b) = boxes[slice[i] as usize];
                let c = 0.5 * (a[ax] + b[ax]);
                let k = (((c - clo[ax]) / ext) * NB as f32).min(NB as f32 - 1.0) as usize;
                if k < split {
                    i += 1;
                } else {
                    j -= 1;
                    slice.swap(i, j);
                }
            }
            mid = if i == 0 || i == slice.len() { s + cnt / 2 } else { s + i };
        }
        let l = nodes.len();
        nodes.push(Node::default());
        nodes.push(Node::default());
        nodes[ni].a = l as u32;
        nodes[ni].n = 0;
        stack.push((l, s, mid));
        stack.push((l + 1, mid, e));
    }
    let sorted: Vec<Prim> = idx.iter().map(|&i| prims[i as usize]).collect();
    prims.copy_from_slice(&sorted);
    nodes
}

fn aabb_hit(lo: [f32; 3], hi: [f32; 3], o: [f32; 3], inv: [f32; 3], tmax: f32) -> bool {
    let mut t0 = 0.0f32;
    let mut t1 = tmax;
    for k in 0..3 {
        let a = (lo[k] - o[k]) * inv[k];
        let b = (hi[k] - o[k]) * inv[k];
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    t0 <= t1
}

/// Nearest hit in a variant's BVH (CPU mirror of the shader), scale s and keep threshold.
pub fn trace_bvh(nodes: &[Node], prims: &[Prim], o: [f32; 3], d: [f32; 3], mut tmax: f32, s: f32, keep: f32) -> Option<(f32, u32)> {
    let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
    let mut st = [0u32; 64];
    let mut sp = 1;
    let mut best = None;
    while sp > 0 {
        sp -= 1;
        let nd = nodes[st[sp] as usize];
        if !aabb_hit(nd.min, nd.max, o, inv, tmax) {
            continue;
        }
        if nd.n > 0 {
            for i in nd.a..nd.a + nd.n {
                let p = &prims[i as usize];
                if p.kind != KIND_WOOD && p.h >= keep {
                    continue;
                }
                if let Some(t) = hit_prim(p, o, d, tmax, s) {
                    tmax = t;
                    best = Some((t, i));
                }
            }
        } else {
            st[sp] = nd.a;
            st[sp + 1] = nd.a + 1;
            sp += 2;
        }
    }
    best
}

// ---- element optics tables (species level, from the actual L0 elements) ------------------

pub const NMU: usize = 16; // cos bins over [-1, 1]
pub const NPHI: usize = 16; // relative azimuth bins over [0, pi]

/// Per species: Gn[mu'] = element projected area per unit one-sided leaf area (leaves + wood),
/// leaf fraction of it, and the area scattering tables
/// S[c][mu'][mu][dphi], c = 0 leaf reflection, 1 leaf transmission, 2 wood reflection,
/// in units of 1/sr per unit one-sided leaf area (sigma_s = density * (rho S0 + tau S1 + rho_w S2)).
pub struct Optics {
    pub gn: Vec<f32>,
    pub leaf_frac: Vec<f32>,
    pub s: Vec<f32>,
}

pub fn mu_of(i: usize) -> f32 {
    (i as f32 + 0.5) / NMU as f32 * 2.0 - 1.0
}

pub fn optics_table(vars: &[&Variant], frac: [f64; 2]) -> Optics {
    // element list: (normal, area, two_sided)
    let mut el: Vec<([f32; 3], f32, bool)> = vec![];
    let mut leaf_area = 0.0f64;
    for v in vars {
        for p in &v.prims[0] {
            if p.kind == KIND_WOOD {
                let ax = nrm(sub(p.b, p.a));
                let l = len(sub(p.b, p.a));
                let a = std::f32::consts::TAU * p.c[0] * l;
                let e1 = perp(ax);
                let e2 = cross(ax, e1);
                for k in 0..8 {
                    let ang = k as f32 * std::f32::consts::TAU / 8.0;
                    let n = add(mul(e1, ang.cos()), mul(e2, ang.sin()));
                    el.push((n, a / 8.0, false));
                }
            } else {
                let a = prim_area(p, frac) as f32;
                leaf_area += a as f64;
                el.push((leaf_normal(p), a, true));
            }
        }
    }
    // subsample to keep the table build cheap
    let stride = (el.len() / 30_000).max(1);
    let el: Vec<_> = el.into_iter().step_by(stride).collect();
    let tot_leaf: f32 = el.iter().filter(|e| e.2).map(|e| e.1).sum();
    let naz = 12;
    let dirs = |mu: f32, phi: f32| {
        let s = (1.0 - mu * mu).max(0.0).sqrt();
        [s * phi.cos(), s * phi.sin(), mu]
    };
    let mut gn = vec![0.0; NMU];
    let mut lf = vec![0.0; NMU];
    for i in 0..NMU {
        let w = dirs(mu_of(i), 0.0);
        let (mut gl, mut gw) = (0.0f64, 0.0f64);
        for (n, a, two) in &el {
            for k in 0..naz {
                let rn = rot_about(*n, [0.0, 0.0, 1.0], k as f32 * std::f32::consts::TAU / naz as f32);
                let c = dot(rn, w);
                if *two {
                    gl += (*a * c.abs()) as f64;
                } else {
                    gw += (*a * c.max(0.0)) as f64;
                }
            }
        }
        gn[i] = ((gl + gw) / naz as f64 / tot_leaf as f64) as f32;
        lf[i] = (gl / (gl + gw)) as f32;
    }
    let s: Vec<f32> = (0..3 * NMU * NMU * NPHI)
        .into_par_iter()
        .map(|ix| {
            let c = ix / (NMU * NMU * NPHI);
            let r = ix % (NMU * NMU * NPHI);
            let (i, j, k) = (r / (NMU * NPHI), (r / NPHI) % NMU, r % NPHI);
            let wi = dirs(mu_of(i), 0.0); // propagation direction of incoming light
            let phi = (k as f32 + 0.5) / NPHI as f32 * std::f32::consts::PI;
            let wo = dirs(mu_of(j), phi);
            let mut acc = 0.0f64;
            for (n, a, two) in &el {
                if (c < 2) != *two {
                    continue;
                }
                for q in 0..naz {
                    let rn = rot_about(*n, [0.0, 0.0, 1.0], q as f32 * std::f32::consts::TAU / naz as f32);
                    let ci = dot(rn, wi);
                    let co = dot(rn, wo);
                    let refl = ci * co < 0.0;
                    let val = match c {
                        0 if refl => ci.abs() * co.abs(),
                        1 if !refl => ci.abs() * co.abs(),
                        // one-sided wood: lit if light travels into the outward normal (ci < 0),
                        // reflected light leaves along the normal (co > 0)
                        2 if ci < 0.0 && co > 0.0 => ci.abs() * co,
                        _ => 0.0,
                    };
                    acc += (*a * val) as f64;
                }
            }
            (acc / naz as f64 / std::f64::consts::PI / tot_leaf as f64) as f32
        })
        .collect();
    let _ = leaf_area;
    Optics { gn, leaf_frac: lf, s }
}

// ---- L2 crown fit -----------------------------------------------------------------------

/// Effective opaque projected area of a variant seen along direction w (unit), by casting a
/// grid of parallel rays through level `lvl` (prims set) with leaf scale s and keep.
fn aeff_geom(v: &Variant, lvl: usize, s: f32, keep: f32, w: [f32; 3], n: usize) -> f32 {
    let e1 = perp(w);
    let e2 = cross(w, e1);
    let c = mul(add(v.bmin, v.bmax), 0.5);
    let r = len(sub(v.bmax, v.bmin)) * 0.5 + 0.05;
    let step = 2.0 * r / n as f32;
    let hits: usize = (0..n * n)
        .into_par_iter()
        .filter(|&ix| {
            let (i, j) = (ix / n, ix % n);
            // stratified jitter from integer hash (deterministic)
            let hsh = stw_procgen_core::pcg4d([ix as u32, 77, 3, 9]);
            let x = -r + (i as f32 + rand01(hsh[0])) * step;
            let y = -r + (j as f32 + rand01(hsh[1])) * step;
            let o = add(add(sub(c, mul(w, 2.0 * r)), mul(e1, x)), mul(e2, y));
            trace_bvh(&v.nodes[lvl], &v.prims[lvl], o, w, 4.0 * r, s, keep).is_some()
        })
        .count();
    hits as f32 * step * step
}

fn gn_at(o: &Optics, mu: f32) -> f32 {
    let x = ((mu + 1.0) * 0.5 * NMU as f32 - 0.5).clamp(0.0, NMU as f32 - 1.0);
    let i = (x as usize).min(NMU - 2);
    let f = x - i as f32;
    o.gn[i] * (1.0 - f) + o.gn[i + 1] * f
}

/// Effective opaque area of the L2 ellipsoid (semi-axes a, a, b) of extinction sig*Gn(mu).
fn aeff_ell(a: f32, b: f32, sig: f32, opt: &Optics, w: [f32; 3], n: usize) -> f32 {
    let e1 = perp(w);
    let e2 = cross(w, e1);
    let r = a.max(b) * 1.01;
    let step = 2.0 * r / n as f32;
    let st = sig * gn_at(opt, w[2]);
    let mut acc = 0.0f32;
    for i in 0..n {
        for j in 0..n {
            let x = -r + (i as f32 + 0.5) * step;
            let y = -r + (j as f32 + 0.5) * step;
            let o = add(add(mul(w, -2.0 * r), mul(e1, x)), mul(e2, y));
            if let Some((t0, t1)) = ray_ellipsoid(o, w, a, b) {
                acc += 1.0 - (-st * (t1 - t0)).exp();
            }
        }
    }
    acc * step * step
}

pub fn ray_ellipsoid(o: [f32; 3], d: [f32; 3], a: f32, b: f32) -> Option<(f32, f32)> {
    let s = [1.0 / a, 1.0 / a, 1.0 / b];
    let os = [o[0] * s[0], o[1] * s[1], o[2] * s[2]];
    let ds = [d[0] * s[0], d[1] * s[1], d[2] * s[2]];
    let qa = dot(ds, ds);
    let qb = dot(os, ds);
    let qc = dot(os, os) - 1.0;
    let disc = qb * qb - qa * qc;
    if disc <= 0.0 {
        return None;
    }
    let sq = disc.sqrt();
    Some(((-qb - sq) / qa, (-qb + sq) / qa))
}

pub const FIT_ZEN: [f32; 6] = [0.0, 30.0, 50.0, 65.0, 78.0, 90.0];

/// Derive the L2 crown of a variant from its L1 geometry.
pub fn fit_crown(v: &mut Variant, opt: &Optics) {
    // envelope: centre and semi-axes from leaf-position quantiles (P95 radius, P2..P98 height)
    let pts: Vec<[f32; 3]> = v.prims[0].iter().filter(|p| p.kind != KIND_WOOD).map(|p| add(p.a, mul(p.b, 0.5))).collect();
    let mut zs: Vec<f32> = pts.iter().map(|p| p[2]).collect();
    zs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |v: &Vec<f32>, f: f32| v[((v.len() - 1) as f32 * f) as usize];
    let (z0, z1) = (q(&zs, 0.02), q(&zs, 0.98));
    let cz = 0.5 * (z0 + z1);
    let cx = pts.iter().map(|p| p[0]).sum::<f32>() / pts.len() as f32;
    let cy = pts.iter().map(|p| p[1]).sum::<f32>() / pts.len() as f32;
    let mut rs: Vec<f32> = pts.iter().map(|p| ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt()).collect();
    rs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let a = q(&rs, 0.95) * 1.04;
    let b = 0.5 * (z1 - z0) * 1.04;
    v.ell_c = [cx, cy, cz];
    v.ell_a = a;
    v.ell_b = b;
    // reference: L1 effective areas per view zenith (two azimuths averaged)
    let mut refs = vec![];
    for &zd in &FIT_ZEN {
        let th = zd.to_radians();
        let mut acc = 0.0;
        for az in [0.3f32, 1.9, 3.5] {
            // rays travel downward (toward -z) at zenith th
            let w = [th.sin() * az.cos(), th.sin() * az.sin(), -th.cos()];
            acc += aeff_geom(v, 2, 1.0, 2.0, w, 160);
        }
        refs.push(acc / 3.0);
    }
    // fit: envelope scale factors (sa, sb) on a small grid and, for each, the extinction
    // scale (clumping Omega) by golden section, minimizing log errors of A_eff over directions
    let leaf_area = v.leaf_area as f32;
    let a0 = a;
    let b0 = b;
    let fit1 = |a: f32, b: f32, n: usize| -> (f32, f32) {
        let vol = 4.0 / 3.0 * std::f32::consts::PI * a * a * b;
        let base = leaf_area / vol; // sigma for Omega = 1
        let err = |om: f32| -> f32 {
            let mut e = 0.0;
            for (k, &zd) in FIT_ZEN.iter().enumerate() {
                let th = zd.to_radians();
                let w = [th.sin(), 0.0, -th.cos()];
                let m = aeff_ell(a, b, base * om, opt, w, n);
                e += (m / refs[k]).ln().powi(2);
            }
            e
        };
        let (mut lo, mut hi) = (0.02f32, 4.0f32);
        for _ in 0..28 {
            let m1 = lo + (hi - lo) * 0.382;
            let m2 = lo + (hi - lo) * 0.618;
            if err(m1) < err(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let om = 0.5 * (lo + hi);
        (om, err(om))
    };
    let mut best = (f32::MAX, 1.0f32, 1.0f32, 1.0f32);
    for sa in [0.9f32, 1.0, 1.1, 1.2, 1.35] {
        for sb in [0.9f32, 1.1, 1.35, 1.65, 2.0, 2.5] {
            let (om, e) = fit1(a0 * sa, b0 * sb, 40);
            if e < best.0 {
                best = (e, sa, sb, om);
            }
        }
    }
    let (a, b) = (a0 * best.1, b0 * best.2);
    let (om, _) = fit1(a, b, 64);
    v.ell_a = a;
    v.ell_b = b;
    v.omega = om;
    v.sig = leaf_area / (4.0 / 3.0 * std::f32::consts::PI * a * a * b) * om;
    v.fit = FIT_ZEN
        .iter()
        .enumerate()
        .map(|(k, &zd)| {
            let th = zd.to_radians();
            (zd, refs[k], aeff_ell(a, b, v.sig, opt, [th.sin(), 0.0, -th.cos()], 64))
        })
        .collect();
}

// ---- library ----------------------------------------------------------------------------

pub struct Library {
    pub vars: Vec<Variant>, // 0..NVAR sage, NVAR..2 NVAR oak
    pub optics: [Optics; 2],
    pub frac: [f64; 2],
}

pub fn make_variant(species: Species, v: u32, frac: [f64; 2]) -> Variant {
    let p0 = match species {
        Species::Sage => grow_sage(v),
        Species::Oak => grow_oak(v),
    };
    let leaves = p0.iter().filter(|p| p.kind != KIND_WOOD).count();
    let wood = p0.len() - leaves;
    let leaf_area: f64 = p0.iter().map(|p| prim_area(p, frac)).sum();
    let mut l0 = p0.clone();
    let n0 = build_bvh(&mut l0, 1.0);
    let mut l0m = p0.clone();
    let n0m = build_bvh(&mut l0m, 2.0);
    // L1: keep h < 1/4, scale 2x about the leaf centre (area x4 = 1/keep)
    let mut l1: Vec<Prim> = p0
        .iter()
        .filter(|p| p.kind == KIND_WOOD || p.h < 0.25)
        .map(|p| {
            let mut q = *p;
            if q.kind != KIND_WOOD {
                let cen = add(q.a, mul(q.b, 0.5));
                q.b = mul(q.b, 2.0);
                q.c = mul(q.c, 2.0);
                q.a = sub(cen, mul(q.b, 0.5));
            }
            q
        })
        .collect();
    let n1 = build_bvh(&mut l1, 1.0);
    let (bmin, bmax) = (n0m[0].min, n0m[0].max);
    let height = bmax[2];
    Variant {
        species,
        height,
        prims: [l0, l0m, l1],
        nodes: [n0, n0m, n1],
        bmin,
        bmax,
        leaves,
        wood,
        leaf_area,
        ell_c: [0.0; 3],
        ell_a: 0.0,
        ell_b: 0.0,
        omega: 0.0,
        sig: 0.0,
        fit: vec![],
    }
}

pub fn build_library() -> Library {
    let frac = [outline_frac(sage_inside), outline_frac(oak_inside)];
    let mut vars: Vec<Variant> = (0..2 * NVAR as u32)
        .into_par_iter()
        .map(|i| if (i as usize) < NVAR { make_variant(Species::Sage, i, frac) } else { make_variant(Species::Oak, i - NVAR as u32, frac) })
        .collect();
    let opt_s = optics_table(&vars[..NVAR].iter().collect::<Vec<_>>(), frac);
    let opt_o = optics_table(&vars[NVAR..].iter().collect::<Vec<_>>(), frac);
    vars.par_iter_mut().enumerate().for_each(|(i, v)| {
        let o = if i < NVAR { &opt_s } else { &opt_o };
        fit_crown(v, o);
    });
    Library { vars, optics: [opt_s, opt_o], frac }
}
