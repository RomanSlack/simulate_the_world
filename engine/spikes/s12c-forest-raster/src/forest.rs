//! Forest library: tree variants grown by S5b, turned into render primitives (needles and
//! wood), BVHs for the brute-force reference and the geometry LODs, and every coarser
//! level prefiltered from the level below it.
//!
//! LOD chain (all derived, nothing hand-tuned):
//!   G0  full geometry: every needle (flat strip 20 mm x 1.4 mm) and every wood segment.
//!   G1  stochastic simplification of G0 (Cook et al. 2007): keep needles with hash < 1/4,
//!       widen them 4x (area preserved).
//!   G2  same from G1: keep hash < 1/16, widened 16x.
//!   V   voxel mip pyramid, 5 cm to 1.6 m. Level 0 is measured from G0 by casting 8 x 8
//!       axis-parallel rays through each voxel (transmittance, so clumping inside a voxel
//!       is kept); every coarser level is the exact transmittance prefilter of the level
//!       below for axis-aligned rays (product along the axis, mean across it).
//!   F   far-field stand material (BRF table), baked by rendering V (see gpu.rs `bake`).

use crate::growth::{self, Cfg, Stand, hash4, mix64};
use rayon::prelude::*;

pub const S0: f32 = 0.05; // finest voxel, m
pub const NMIP: usize = 6; // 0.05 .. 1.6 m
pub const CELL: f32 = 2.5; // placement cell, m
pub const SURVIVAL: f32 = 0.78; // fraction of cells holding a tree -> 1,248 stems/ha
pub const NEEDLE_KEEP: [f32; 3] = [1.0, 0.25, 0.0625];

// Optical properties, linear Rec.709 reflectance / transmittance. See README "Optics" for
// sources; these are order-of-magnitude values for green conifer needles, bark and litter.
pub const RHO_NEEDLE: [f32; 3] = [0.040, 0.085, 0.032];
pub const TAU_NEEDLE: [f32; 3] = [0.012, 0.045, 0.008];
pub const RHO_WOOD: [f32; 3] = [0.16, 0.13, 0.11];
pub const RHO_GROUND: [f32; 3] = [0.12, 0.10, 0.075];

/// GPU primitive, 12 words. kind 0 = needle quad (o, e1 along needle, e2 across, e1 _|_ e2),
/// kind 1 = wood cylinder (p0, p1, r).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug)]
pub struct Prim {
    pub a: [f32; 3],
    pub kind: u32,
    pub b: [f32; 3],
    pub h: f32, // stochastic-simplification hash in [0,1)
    pub c: [f32; 3],
    pub alb: f32, // albedo factor (needle age)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug, Default)]
pub struct Node {
    pub min: [f32; 3],
    pub a: u32, // internal: left child (right = a + 1); leaf: first prim
    pub max: [f32; 3],
    pub n: u32, // 0 = internal, else prim count
}

pub struct Variant {
    pub prims: [Vec<Prim>; 3],
    pub nodes: [Vec<Node>; 3],
    pub bmin: [f32; 3],
    pub bmax: [f32; 3],
    pub height: f32,
    pub needles: usize,
    pub wood: usize,
    pub needle_area: f64,
}

pub struct Volume {
    /// per mip: dims and texels (sigma_x, sigma_y, sigma_z in 1/m, wood area fraction, mean needle albedo factor)
    pub dims: Vec<[usize; 3]>,
    pub data: Vec<Vec<[f32; 5]>>,
    pub origin: [f32; 3], // local position of texel (0,0,0) corner
}

pub struct Library {
    pub variants: Vec<Variant>,
    pub vols: Vec<Volume>,
    /// common slot size in mip-0 texels (incl. padding) and slot dims
    pub phase: Vec<[f32; 4]>, // [mu_l 16][mu_v 32][dphi 16]: needle R, needle T, wood R, G_needle
    pub grow_secs: f64,
}

pub const PH_L: usize = 16;
pub const PH_V: usize = 32;
pub const PH_P: usize = 16;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn nrm(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn f3(a: [f64; 3]) -> [f32; 3] {
    [a[0] as f32, a[1] as f32, a[2] as f32]
}
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Grow the stand and turn its inner 3 x 3 trees into variants.
pub fn grow_variants() -> (Vec<growth::Tree>, growth::Species, u16, f64) {
    let years = 80u16;
    let ev = growth::square_stand(12, 5, 2_500_000, years);
    // S5c final growth (shade, fol); its "star" switch is render only and does not apply to
    // S12's explicit needles
    let cfg = Cfg::parse("needles,ret,shade,fol");
    let mut s = Stand::with_cfg(ev.seed, &ev.members, cfg);
    let t0 = std::time::Instant::now();
    for _ in 0..years {
        s.step();
    }
    let secs = t0.elapsed().as_secs_f64();
    eprintln!("grew 5x5 stand to {years} y in {secs:.1} s, hash {}", s.hash());
    let mut inner = Vec::new();
    for j in 1..4 {
        for i in 1..4 {
            inner.push(s.trees[j * 5 + i].clone());
        }
    }
    (inner, s.sp.clone(), s.year, secs)
}

pub fn tree_prims(t: &growth::Tree, sp: &growth::Species, year: u16) -> (Vec<Prim>, usize, usize, f64) {
    let base = t.nodes[0].pos;
    let w = |p: [i32; 3]| [(p[0] - base[0]) as f64 / 1e6, (p[1] - base[1]) as f64 / 1e6, (p[2] - base[2]) as f64 / 1e6];
    let mut out = Vec::new();
    let mut wood = 0;
    for nd in &t.nodes[1..] {
        let a = w(t.nodes[nd.parent as usize].pos);
        let b = w(nd.pos);
        let r = (nd.radius as f64).max(0.0008);
        if dot(sub(b, a), sub(b, a)) < 1e-10 {
            continue;
        }
        let hw = unit(hash4(t.key, nd.pos[0] as u32 as u64, ((nd.pos[1] as u32 as u64) << 32) | nd.pos[2] as u32 as u64, 0x77)) as f32;
        out.push(Prim { a: f3(a), kind: 1, b: f3(b), h: hw, c: [r as f32, 0.0, 0.0], alb: 1.0 });
        wood += 1;
    }
    let mut hmax: f64 = 0.01;
    for nd in &t.nodes {
        hmax = hmax.max(w(nd.pos)[2]);
    }
    let mut needles = 0;
    let mut area = 0.0;
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        if year.saturating_sub(nd.born) >= sp.needle_years || nd.dead {
            continue;
        }
        let a = w(t.nodes[nd.parent as usize].pos);
        let b = w(nd.pos);
        let d = sub(b, a);
        let len = dot(d, d).sqrt();
        if len < 1e-4 {
            continue;
        }
        let f = [d[0] / len, d[1] / len, d[2] / len];
        let mut h = [-f[1], f[0], 0.0];
        let hl = (h[0] * h[0] + h[1] * h[1]).sqrt();
        h = if hl < 1e-6 { [1.0, 0.0, 0.0] } else { [h[0] / hl, h[1] / hl, 0.0] };
        let mut u = cross(f, h);
        if u[2] < 0.0 {
            u = [-u[0], -u[1], -u[2]];
        }
        let age = year.saturating_sub(nd.born) as f64;
        let alb = (1.0 - 0.25 * age / sp.needle_years as f64) as f32;
        let rel = (b[2] / hmax).clamp(0.0, 1.0);
        let count = (len * sp.needles_per_m).round() as u64;
        let key = mix64(t.key ^ i as u64);
        let sun = rel > 0.6 || f[2] > 0.7;
        let nl = sp.needle_len_m * if sun { 0.85 } else { 1.0 };
        let nw = sp.needle_w_m;
        for k in 0..count {
            // Same phyllotaxis as S5b render.rs `needles` (golden-angle spiral; sun shoots
            // curve needles upward, shade shoots twist them into two flat ranks).
            let hsh = hash4(key, k, 0x6e, 0);
            let s = (k as f64 + 0.5) / count as f64;
            let p = [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s];
            let phi = (k as u32).wrapping_mul(1_640_531_527).wrapping_add(hsh as u32 >> 8);
            let (sf, cf) = growth::sincos_bam(phi);
            let mut rad = [h[0] * cf + u[0] * sf, h[1] * cf + u[1] * sf, h[2] * cf + u[2] * sf];
            if sun {
                rad = [rad[0] * 0.6, rad[1] * 0.6, rad[2] * 0.6 + 0.55];
            } else {
                let side = if cf >= 0.0 { 1.0 } else { -1.0 };
                rad = [h[0] * side + u[0] * 0.25, h[1] * side + u[1] * 0.25, h[2] * side + u[2] * 0.25];
            }
            let fwd = 0.45 + 0.2 * ((hsh >> 40) & 0xff) as f64 / 255.0;
            let dir = nrm([rad[0] + f[0] * fwd, rad[1] + f[1] * fwd, rad[2] + f[2] * fwd]);
            let lk = nl * (0.8 + 0.4 * ((hsh >> 16) & 0xff) as f64 / 255.0);
            // flat needle: width axis horizontal-ish (flat face up), _|_ to the needle
            let mut wd = cross(dir, [0.0, 0.0, 1.0]);
            if dot(wd, wd) < 1e-6 {
                wd = h;
            }
            let wd = nrm(wd);
            let o = [p[0] - wd[0] * nw * 0.5, p[1] - wd[1] * nw * 0.5, p[2] - wd[2] * nw * 0.5];
            let hs = unit(hash4(key, k, 0x51, 1)) as f32;
            out.push(Prim { a: f3(o), kind: 0, b: f3([dir[0] * lk, dir[1] * lk, dir[2] * lk]), h: hs, c: f3([wd[0] * nw, wd[1] * nw, wd[2] * nw]), alb });
            needles += 1;
            area += lk * nw;
        }
    }
    (out, needles, wood, area)
}

/// Stochastic simplification (Cook, Halstead, Planck, Ryu 2007): keep needles whose hash is
/// under `keep` and widen them by 1/keep about their centre line, so expected area holds.
pub fn simplify(p: &[Prim], keep: f32) -> Vec<Prim> {
    let s = 1.0 / keep;
    p.iter()
        .filter(|q| q.kind == 1 || q.h < keep)
        .map(|q| {
            if q.kind == 1 {
                return *q;
            }
            let mut r = *q;
            for i in 0..3 {
                r.a[i] = q.a[i] - q.c[i] * 0.5 * (s - 1.0);
                r.c[i] = q.c[i] * s;
            }
            r
        })
        .collect()
}

pub fn prim_aabb(p: &Prim) -> ([f32; 3], [f32; 3]) {
    let mut mn = [f32::MAX; 3];
    let mut mx = [f32::MIN; 3];
    if p.kind == 0 {
        for (s1, s2) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            for i in 0..3 {
                let v = p.a[i] + p.b[i] * s1 + p.c[i] * s2;
                mn[i] = mn[i].min(v);
                mx[i] = mx[i].max(v);
            }
        }
    } else {
        let r = p.c[0];
        for i in 0..3 {
            mn[i] = p.a[i].min(p.b[i]) - r;
            mx[i] = p.a[i].max(p.b[i]) + r;
        }
    }
    (mn, mx)
}

pub fn prim_area(p: &Prim) -> f64 {
    let l = |v: [f32; 3]| ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) as f64).sqrt();
    if p.kind == 0 {
        l(p.b) * l(p.c)
    } else {
        let d = [p.b[0] - p.a[0], p.b[1] - p.a[1], p.b[2] - p.a[2]];
        2.0 * std::f64::consts::PI * p.c[0] as f64 * l(d)
    }
}

// ------------------------------------------------------------------ BVH (binned SAH)

pub fn build_bvh(prims: &mut Vec<Prim>) -> Vec<Node> {
    let n = prims.len();
    let boxes: Vec<([f32; 3], [f32; 3])> = prims.iter().map(prim_aabb).collect();
    let cent: Vec<[f32; 3]> = boxes.iter().map(|(a, b)| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5]).collect();
    let mut idx: Vec<u32> = (0..n as u32).collect();
    let mut nodes = vec![Node::default()];
    // stack of (node index, start, end)
    let mut stack = vec![(0usize, 0usize, n)];
    while let Some((ni, s, e)) = stack.pop() {
        let mut mn = [f32::MAX; 3];
        let mut mx = [f32::MIN; 3];
        let mut cmn = [f32::MAX; 3];
        let mut cmx = [f32::MIN; 3];
        for &i in &idx[s..e] {
            let (a, b) = boxes[i as usize];
            let c = cent[i as usize];
            for k in 0..3 {
                mn[k] = mn[k].min(a[k]);
                mx[k] = mx[k].max(b[k]);
                cmn[k] = cmn[k].min(c[k]);
                cmx[k] = cmx[k].max(c[k]);
            }
        }
        nodes[ni].min = mn;
        nodes[ni].max = mx;
        let cnt = e - s;
        if cnt <= 4 {
            nodes[ni].a = s as u32;
            nodes[ni].n = cnt as u32;
            continue;
        }
        const NB: usize = 12;
        let area = |a: [f32; 3], b: [f32; 3]| {
            let d = [(b[0] - a[0]).max(0.0), (b[1] - a[1]).max(0.0), (b[2] - a[2]).max(0.0)];
            d[0] * d[1] + d[1] * d[2] + d[2] * d[0]
        };
        let mut best = (f32::MAX, 0usize, 0usize);
        for ax in 0..3 {
            let ext = cmx[ax] - cmn[ax];
            if ext <= 1e-9 {
                continue;
            }
            let mut bc = [0usize; NB];
            let mut bmn = [[f32::MAX; 3]; NB];
            let mut bmx = [[f32::MIN; 3]; NB];
            for &i in &idx[s..e] {
                let b = (((cent[i as usize][ax] - cmn[ax]) / ext * NB as f32) as usize).min(NB - 1);
                bc[b] += 1;
                let (a, c) = boxes[i as usize];
                for k in 0..3 {
                    bmn[b][k] = bmn[b][k].min(a[k]);
                    bmx[b][k] = bmx[b][k].max(c[k]);
                }
            }
            for split in 1..NB {
                let (mut l0, mut l1, mut lc) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                let (mut r0, mut r1, mut rc) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                for b in 0..NB {
                    if bc[b] == 0 {
                        continue;
                    }
                    if b < split {
                        lc += bc[b];
                        for k in 0..3 {
                            l0[k] = l0[k].min(bmn[b][k]);
                            l1[k] = l1[k].max(bmx[b][k]);
                        }
                    } else {
                        rc += bc[b];
                        for k in 0..3 {
                            r0[k] = r0[k].min(bmn[b][k]);
                            r1[k] = r1[k].max(bmx[b][k]);
                        }
                    }
                }
                if lc == 0 || rc == 0 {
                    continue;
                }
                let cost = area(l0, l1) * lc as f32 + area(r0, r1) * rc as f32;
                if cost < best.0 {
                    best = (cost, ax, split);
                }
            }
        }
        let mid = if best.0 == f32::MAX {
            s + cnt / 2
        } else {
            let (ax, split) = (best.1, best.2);
            let ext = cmx[ax] - cmn[ax];
            let slice = &mut idx[s..e];
            let mut i = 0;
            let mut j = slice.len();
            while i < j {
                let b = (((cent[slice[i] as usize][ax] - cmn[ax]) / ext * NB as f32) as usize).min(NB - 1);
                if b < split {
                    i += 1;
                } else {
                    j -= 1;
                    slice.swap(i, j);
                }
            }
            s + i
        };
        let mid = if mid == s || mid == e { s + cnt / 2 } else { mid };
        let l = nodes.len();
        nodes.push(Node::default());
        nodes.push(Node::default());
        nodes[ni].a = l as u32;
        nodes[ni].n = 0;
        stack.push((l, s, mid));
        stack.push((l + 1, mid, e));
    }
    let reordered: Vec<Prim> = idx.iter().map(|&i| prims[i as usize]).collect();
    *prims = reordered;
    nodes
}

// ------------------------------------------------------------------ ray vs prim (CPU)

/// Distance along the ray to the prim, if hit within (tmin, tmax). `inside` counts a ray
/// that starts inside a cylinder as blocked at tmin.
pub fn hit_prim(p: &Prim, o: [f32; 3], d: [f32; 3], tmin: f32, tmax: f32) -> Option<f32> {
    let v = |x: [f32; 3]| [x[0] as f64, x[1] as f64, x[2] as f64];
    let (o, d) = (v(o), v(d));
    if p.kind == 0 {
        let e1 = v(p.b);
        let e2 = v(p.c);
        let n = cross(e1, e2);
        let den = dot(d, n);
        if den.abs() < 1e-14 {
            return None;
        }
        let t = dot(sub(v(p.a), o), n) / den;
        if t <= tmin as f64 || t >= tmax as f64 {
            return None;
        }
        let q = sub([o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t], v(p.a));
        let uu = dot(q, e1) / dot(e1, e1);
        let vv = dot(q, e2) / dot(e2, e2);
        if (0.0..=1.0).contains(&uu) && (0.0..=1.0).contains(&vv) { Some(t as f32) } else { None }
    } else {
        let pa = v(p.a);
        let ba = sub(v(p.b), pa);
        let r = p.c[0] as f64;
        let oc = sub(o, pa);
        let baba = dot(ba, ba);
        let bard = dot(ba, d);
        let baoc = dot(ba, oc);
        let k2 = baba - bard * bard;
        let k1 = baba * dot(oc, d) - baoc * bard;
        let k0 = baba * dot(oc, oc) - baoc * baoc - r * r * baba;
        if k0 < 0.0 && baoc > 0.0 && baoc < baba {
            return Some(tmin); // starts inside
        }
        if k2.abs() < 1e-14 {
            return None;
        }
        let h = k1 * k1 - k2 * k0;
        if h < 0.0 {
            return None;
        }
        let t = (-k1 - h.sqrt()) / k2;
        let y = baoc + t * bard;
        if t > tmin as f64 && t < tmax as f64 && y > 0.0 && y < baba { Some(t as f32) } else { None }
    }
}

// ------------------------------------------------------------------ voxel prefilter

pub fn voxelize(prims: &[Prim], bmin: [f32; 3], bmax: [f32; 3]) -> Volume {
    let s = S0;
    let origin = [(bmin[0] / s).floor() * s, (bmin[1] / s).floor() * s, 0.0f32];
    let dims = [
        (((bmax[0] - origin[0]) / s).ceil() as usize).max(1),
        (((bmax[1] - origin[1]) / s).ceil() as usize).max(1),
        (((bmax[2] - origin[2]) / s).ceil() as usize).max(1),
    ];
    let nvox = dims[0] * dims[1] * dims[2];
    // bin prims into voxels
    let mut pairs: Vec<(u32, u32)> = prims
        .par_iter()
        .enumerate()
        .flat_map_iter(|(pi, p)| {
            let (mn, mx) = prim_aabb(p);
            let lo: Vec<usize> = (0..3).map(|k| (((mn[k] - origin[k]) / s).floor().max(0.0) as usize).min(dims[k] - 1)).collect();
            let hi: Vec<usize> = (0..3).map(|k| (((mx[k] - origin[k]) / s).floor().max(0.0) as usize).min(dims[k] - 1)).collect();
            let mut v = Vec::new();
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        v.push(((x + dims[0] * (y + dims[1] * z)) as u32, pi as u32));
                    }
                }
            }
            v.into_iter()
        })
        .collect();
    pairs.par_sort_unstable();
    // ranges per voxel
    let mut starts: Vec<(u32, usize, usize)> = Vec::new();
    let mut i = 0;
    while i < pairs.len() {
        let v = pairs[i].0;
        let mut j = i;
        while j < pairs.len() && pairs[j].0 == v {
            j += 1;
        }
        starts.push((v, i, j));
        i = j;
    }
    const M: usize = 8;
    let res: Vec<(u32, [f32; 5])> = starts
        .par_iter()
        .map(|&(v, a, b)| {
            let vi = v as usize;
            let x = vi % dims[0];
            let y = (vi / dims[0]) % dims[1];
            let z = vi / (dims[0] * dims[1]);
            let c0 = [origin[0] + x as f32 * s, origin[1] + y as f32 * s, origin[2] + z as f32 * s];
            let list = &pairs[a..b];
            let mut sig = [0f32; 3];
            for ax in 0..3 {
                let (u, w) = ((ax + 1) % 3, (ax + 2) % 3);
                let mut d = [0f32; 3];
                d[ax] = 1.0;
                let mut open = 0;
                for iu in 0..M {
                    for iw in 0..M {
                        let mut o = c0;
                        o[u] += (iu as f32 + 0.5) / M as f32 * s;
                        o[w] += (iw as f32 + 0.5) / M as f32 * s;
                        let blocked = list.iter().any(|&(_, pi)| hit_prim(&prims[pi as usize], o, d, 0.0, s).is_some());
                        if !blocked {
                            open += 1;
                        }
                    }
                }
                let t = (open as f32 / (M * M) as f32).max(1.0 / 128.0);
                sig[ax] = -t.ln() / s;
            }
            // wood share of the mean projected area in this voxel (area split evenly over a prim's
            // voxels). Mean projected area is surface / 4 for convex bodies: a cylinder's 2 pi r L
            // gives pi r L / 2, a flat two-sided needle strip of one-sided area w L gives w L / 2,
            // so wood is weighted by half its lateral area (experiments e04).
            let (mut aw, mut at, mut al) = (0.0f64, 0.0f64, 0.0f64);
            for &(_, pi) in list {
                let p = &prims[pi as usize];
                let ar = if p.kind == 1 { 0.5 * prim_area(p) } else { prim_area(p) };
                at += ar;
                if p.kind == 1 {
                    aw += ar;
                } else {
                    al += ar * p.alb as f64;
                }
            }
            let wf = if at > 0.0 { (aw / at) as f32 } else { 0.0 };
            let alb = if at - aw > 0.0 { (al / (at - aw)) as f32 } else { 1.0 };
            (v, [sig[0], sig[1], sig[2], wf, alb])
        })
        .collect();
    let mut l0 = vec![[0f32, 0.0, 0.0, 0.0, 1.0]; nvox];
    for (v, d) in res {
        l0[v as usize] = d;
    }
    // mip chain: exact transmittance prefilter for axis-aligned rays
    let mut all_dims = vec![dims];
    let mut data = vec![l0];
    for m in 1..NMIP {
        let pd = all_dims[m - 1];
        let pv = &data[m - 1];
        let ps = s * (1 << (m - 1)) as f32;
        let nd = [pd[0].div_ceil(2), pd[1].div_ceil(2), pd[2].div_ceil(2)];
        let get = |x: usize, y: usize, z: usize| -> [f32; 5] {
            if x >= pd[0] || y >= pd[1] || z >= pd[2] { [0.0, 0.0, 0.0, 0.0, 1.0] } else { pv[x + pd[0] * (y + pd[1] * z)] }
        };
        let mut out = vec![[0f32, 0.0, 0.0, 0.0, 1.0]; nd[0] * nd[1] * nd[2]];
        out.par_iter_mut().enumerate().for_each(|(i, o)| {
            let x = i % nd[0];
            let y = (i / nd[0]) % nd[1];
            let z = i / (nd[0] * nd[1]);
            let mut ch = [[0f32; 5]; 8];
            for k in 0..8 {
                ch[k] = get(2 * x + (k & 1), 2 * y + ((k >> 1) & 1), 2 * z + (k >> 2));
            }
            for ax in 0..3 {
                let mut tsum = 0.0;
                for a in 0..2 {
                    for b in 0..2 {
                        // two children along `ax`, at perpendicular position (a, b)
                        let mut idx = [[0usize; 3]; 2];
                        for (c, id) in idx.iter_mut().enumerate() {
                            let mut q = [0usize; 3];
                            q[ax] = c;
                            q[(ax + 1) % 3] = a;
                            q[(ax + 2) % 3] = b;
                            *id = q;
                        }
                        let k0 = idx[0][0] | (idx[0][1] << 1) | (idx[0][2] << 2);
                        let k1 = idx[1][0] | (idx[1][1] << 1) | (idx[1][2] << 2);
                        tsum += (-(ch[k0][ax] + ch[k1][ax]) * ps).exp();
                    }
                }
                let t = (tsum / 4.0).max(1e-6);
                o[ax] = -t.ln() / (2.0 * ps);
            }
            let (mut wsum, mut ssum, mut asum, mut nsum) = (0.0, 0.0, 0.0, 0.0);
            for c in &ch {
                let sg = c[0] + c[1] + c[2];
                wsum += c[3] * sg;
                ssum += sg;
                asum += c[4] * sg * (1.0 - c[3]);
                nsum += sg * (1.0 - c[3]);
            }
            o[3] = if ssum > 0.0 { wsum / ssum } else { 0.0 };
            o[4] = if nsum > 0.0 { asum / nsum } else { 1.0 };
        });
        all_dims.push(nd);
        data.push(out);
    }
    Volume { dims: all_dims, data, origin }
}

// ------------------------------------------------------------------ phase table

/// Azimuth-averaged bi-Lambertian area scattering function of the actual needle and wood
/// facets, per unit projected area seen from v: Gn(l, v) = sum a |n.l||n.v| / (pi sum a |n.v|),
/// split into same-side (reflection) and opposite-side (transmission) parts.
pub fn phase_table(vars: &[Variant]) -> Vec<[f32; 4]> {
    // facet samples: (normal, area, kind)
    let mut fac: Vec<([f64; 3], f64, u32)> = Vec::new();
    for (vi, v) in vars.iter().enumerate() {
        for (i, p) in v.prims[0].iter().enumerate() {
            let hsel = mix64((vi as u64) << 40 ^ i as u64);
            // subsample (1/256 needles, 1/16 wood) with area weights scaled back up
            if p.kind == 0 {
                if hsel % 256 != 0 {
                    continue;
                }
                let n = nrm(cross([p.b[0] as f64, p.b[1] as f64, p.b[2] as f64], [p.c[0] as f64, p.c[1] as f64, p.c[2] as f64]));
                fac.push((n, prim_area(p) * 256.0, 0));
            } else {
                if hsel % 16 != 0 {
                    continue;
                }
                let ax = nrm([(p.b[0] - p.a[0]) as f64, (p.b[1] - p.a[1]) as f64, (p.b[2] - p.a[2]) as f64]);
                let mut h = cross(ax, [0.0, 0.0, 1.0]);
                if dot(h, h) < 1e-6 {
                    h = [1.0, 0.0, 0.0];
                }
                let h = nrm(h);
                let u = cross(ax, h);
                let ar = prim_area(p) / 8.0 * 16.0;
                for k in 0..8 {
                    let a = k as f64 * std::f64::consts::PI / 4.0;
                    let n = [h[0] * a.cos() + u[0] * a.sin(), h[1] * a.cos() + u[1] * a.sin(), h[2] * a.cos() + u[2] * a.sin()];
                    fac.push((n, ar, 1));
                }
            }
        }
    }
    eprintln!("phase table: {} facet samples", fac.len());
    let naz = 12;
    let pi = std::f64::consts::PI;
    (0..PH_L * PH_V * PH_P)
        .into_par_iter()
        .map(|i| {
            let il = i % PH_L;
            let iv = (i / PH_L) % PH_V;
            let ip = i / (PH_L * PH_V);
            let mul = (il as f64 + 0.5) / PH_L as f64;
            let muv = (iv as f64 + 0.5) / PH_V as f64 * 2.0 - 1.0;
            let dphi = (ip as f64 + 0.5) / PH_P as f64 * pi;
            let (sl, sv) = ((1.0 - mul * mul).max(0.0).sqrt(), (1.0 - muv * muv).max(0.0).sqrt());
            let mut acc = [0.0f64; 6]; // nR, nT, nG, wR, wG, -
            for k in 0..naz {
                let a0 = (k as f64 + 0.5) / naz as f64 * 2.0 * pi;
                let l = [sl * a0.cos(), sl * a0.sin(), mul];
                let v = [sv * (a0 + dphi).cos(), sv * (a0 + dphi).sin(), muv];
                for (n, ar, kind) in &fac {
                    let nl = dot(*n, l);
                    let nv = dot(*n, v);
                    let g = nv.abs() * ar;
                    let s = nl.abs() * nv.abs() * ar / pi;
                    if *kind == 0 {
                        acc[2] += g;
                        if nl * nv > 0.0 {
                            acc[0] += s;
                        } else {
                            acc[1] += s;
                        }
                    } else {
                        acc[4] += g;
                        if nl * nv > 0.0 {
                            acc[3] += s;
                        }
                    }
                }
            }
            // G of needles (projected area per unit one-sided area) for info
            let an: f64 = fac.iter().filter(|f| f.2 == 0).map(|f| f.1).sum::<f64>() * naz as f64;
            [(acc[0] / acc[2]) as f32, (acc[1] / acc[2]) as f32, (acc[3] / acc[4].max(1e-30)) as f32, (acc[2] / an) as f32]
        })
        .collect()
}

// ------------------------------------------------------------------ library

pub fn build_library() -> Library {
    let (trees, sp, year, grow_secs) = grow_variants();
    let mut variants: Vec<Variant> = trees
        .par_iter()
        .map(|t| {
            let (p0, needles, wood, area) = tree_prims(t, &sp, year);
            let mut bmin = [f32::MAX; 3];
            let mut bmax = [f32::MIN; 3];
            for p in &p0 {
                let (a, b) = prim_aabb(p);
                for k in 0..3 {
                    bmin[k] = bmin[k].min(a[k]);
                    bmax[k] = bmax[k].max(b[k]);
                }
            }
            bmin[2] = bmin[2].max(0.0);
            let mut levels = [p0.clone(), simplify(&p0, NEEDLE_KEEP[1]), simplify(&p0, NEEDLE_KEEP[2])];
            let nodes = [build_bvh(&mut levels[0]), build_bvh(&mut levels[1]), build_bvh(&mut levels[2])];
            // simplified levels can be slightly wider than G0
            for l in 1..3 {
                for k in 0..3 {
                    bmin[k] = bmin[k].min(nodes[l][0].min[k]);
                    bmax[k] = bmax[k].max(nodes[l][0].max[k]);
                }
            }
            bmin[2] = bmin[2].max(0.0);
            Variant { height: bmax[2], prims: levels, nodes, bmin, bmax, needles, wood, needle_area: area }
        })
        .collect();
    variants.sort_by_key(|_| 0); // keep stand order (deterministic)
    let vols: Vec<Volume> = variants.iter().map(|v| voxelize(&v.prims[0], v.bmin, v.bmax)).collect();
    let phase = phase_table(&variants);
    Library { variants, vols, phase, grow_secs }
}

// ------------------------------------------------------------------ placement

/// Tree in placement cell (i, j): the planar stand-in for ObjectKey { cell (level-22 cell
/// in the engine), layer, candidate 0 }. Integer hashing only for every discrete choice.
#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub exists: bool,
    pub pos: [f32; 2],
    pub variant: u32,
    pub rot: f32,
    pub scale: f32,
    pub key: u32,
}

pub fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28).wrapping_add(4))) ^ s).wrapping_mul(277803737);
    (w >> 22) ^ w
}
pub fn cell_hash(i: i32, j: i32, salt: u32) -> u32 {
    pcg(pcg(pcg(i as u32 ^ 0x9e37_79b9).wrapping_add(j as u32)) ^ salt)
}
fn u01(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

pub fn inst(i: i32, j: i32, nvar: u32) -> Inst {
    let h0 = cell_hash(i, j, 0x5a17);
    let exists = (h0 >> 8) < (SURVIVAL * 16_777_216.0) as u32;
    let jx = (u01(cell_hash(i, j, 1)) - 0.5) * 0.6;
    let jy = (u01(cell_hash(i, j, 2)) - 0.5) * 0.6;
    let variant = cell_hash(i, j, 3) % nvar;
    let rot = u01(cell_hash(i, j, 4)) * std::f32::consts::TAU;
    let scale = 0.85 + 0.3 * u01(cell_hash(i, j, 5));
    Inst { exists, pos: [(i as f32 + 0.5 + jx) * CELL, (j as f32 + 0.5 + jy) * CELL], variant, rot, scale, key: cell_hash(i, j, 6) }
}

// ------------------------------------------------------------------ cache I/O

fn wvec<T: bytemuck::Pod>(out: &mut Vec<u8>, v: &[T]) {
    out.extend((v.len() as u64).to_le_bytes());
    out.extend(bytemuck::cast_slice(v));
}
fn rvec<T: bytemuck::Pod>(b: &[u8], at: &mut usize) -> Vec<T> {
    let n = u64::from_le_bytes(b[*at..*at + 8].try_into().unwrap()) as usize;
    *at += 8;
    let sz = n * std::mem::size_of::<T>();
    let v = bytemuck::pod_collect_to_vec(&b[*at..*at + sz]);
    *at += sz;
    v
}

impl Library {
    pub fn save(&self, path: &std::path::Path) {
        let mut o = Vec::new();
        wvec(&mut o, &[self.variants.len() as u64]);
        wvec(&mut o, &[self.grow_secs]);
        for v in &self.variants {
            for l in 0..3 {
                wvec(&mut o, &v.prims[l]);
                wvec(&mut o, &v.nodes[l]);
            }
            wvec(&mut o, &[v.bmin[0], v.bmin[1], v.bmin[2], v.bmax[0], v.bmax[1], v.bmax[2], v.height]);
            wvec(&mut o, &[v.needles as u64, v.wood as u64]);
            wvec(&mut o, &[v.needle_area]);
        }
        for vol in &self.vols {
            wvec(&mut o, &vol.origin);
            for m in 0..NMIP {
                wvec(&mut o, &[vol.dims[m][0] as u64, vol.dims[m][1] as u64, vol.dims[m][2] as u64]);
                wvec(&mut o, &vol.data[m]);
            }
        }
        wvec(&mut o, &self.phase);
        std::fs::write(path, o).unwrap();
    }
    pub fn load(path: &std::path::Path) -> Option<Library> {
        let b = std::fs::read(path).ok()?;
        let mut at = 0;
        let n = rvec::<u64>(&b, &mut at)[0] as usize;
        let grow_secs = rvec::<f64>(&b, &mut at)[0];
        let mut variants = Vec::new();
        for _ in 0..n {
            let mut prims: [Vec<Prim>; 3] = Default::default();
            let mut nodes: [Vec<Node>; 3] = Default::default();
            for l in 0..3 {
                prims[l] = rvec(&b, &mut at);
                nodes[l] = rvec(&b, &mut at);
            }
            let bb: Vec<f32> = rvec(&b, &mut at);
            let c: Vec<u64> = rvec(&b, &mut at);
            let a: Vec<f64> = rvec(&b, &mut at);
            variants.push(Variant { prims, nodes, bmin: [bb[0], bb[1], bb[2]], bmax: [bb[3], bb[4], bb[5]], height: bb[6], needles: c[0] as usize, wood: c[1] as usize, needle_area: a[0] });
        }
        let mut vols = Vec::new();
        for _ in 0..n {
            let o: Vec<f32> = rvec(&b, &mut at);
            let mut dims = Vec::new();
            let mut data = Vec::new();
            for _ in 0..NMIP {
                let d: Vec<u64> = rvec(&b, &mut at);
                dims.push([d[0] as usize, d[1] as usize, d[2] as usize]);
                data.push(rvec(&b, &mut at));
            }
            vols.push(Volume { dims, data, origin: [o[0], o[1], o[2]] });
        }
        let phase = rvec(&b, &mut at);
        Some(Library { variants, vols, phase, grow_secs })
    }
}
