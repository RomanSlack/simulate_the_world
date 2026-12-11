//! Placement: big sagebrush steppe with Gambel oak clones, from real cell keys and
//! procgen-core's refinement-stable placement. Every plant is an `ObjectKey` at its class's
//! fixed placement level; every discrete decision (exists, species, variant, which LOD rank)
//! is an integer hash. The trace shader reproduces the clone test bit for bit (community at a
//! ground point) from the same placement seed state.
//!
//! Local frame: flat tangent plane, x east, y north, z up, metres. Local (0, 0) is the corner
//! of a level-18 cell, so local position = (finest units - base) * UNIT.

use crate::plants::{Library, NVAR, Rng};
use rayon::prelude::*;
use stw_procgen_core::placement::{PlacementSpec, candidate, survives_q};
use stw_procgen_core::{CellKey, LayerSeed, ObjectKey, rand01};

/// Finest unit (level 32 cell), mean size (ADR 0006: 2.1 mm).
pub const UNIT: f64 = 0.0021;
pub const FACE: u8 = 2;
/// Base level-24 cell of the local origin (multiple of 64 so it is a level-18 corner).
pub const BASE24: (u32, u32) = (5_000_000 / 64 * 64, 9_000_000 / 64 * 64);
/// Placeholder layer id of ecology's shrub placement class.
pub const LAYER_ECO_SHRUB: u16 = 40;
pub const SHRUB_SPEC: PlacementSpec = PlacementSpec { layer: LAYER_ECO_SHRUB, level: 24, log2_count: 0, stream: 0 };
pub const CLONE_SPEC: PlacementSpec = PlacementSpec { layer: LAYER_ECO_SHRUB, level: 18, log2_count: 0, stream: 1 };
pub const C24: f64 = UNIT * 256.0; // 0.5376 m
pub const C18: f64 = UNIT * 16384.0; // 34.4 m

/// Existence thresholds (24-bit, p = t / 2^24).
/// Sagebrush: 25% cover target (mountain big sagebrush 15 to 40%, FEIS ARTTRIV). Measured
/// realized cover is printed by `s14 lib`; p tuned once against it is a placement input, not
/// an LOD constant.
pub const P_SAGE: f64 = 0.10;
/// Gambel oak ramets: 3.0 stems/m2 inside clumps (Chalmers et al. 2015).
pub const P_OAK: f64 = 3.0 * C24 * C24;
/// Clones: one candidate per 34 m cell, kept with p = 0.35: mean spacing about 58 m
/// (clumps 28 to 107 m apart, Chalmers et al. 2015).
pub const P_CLONE: f64 = 0.35;

pub fn q24(p: f64) -> u32 {
    (p * 16_777_216.0) as u32
}

pub fn placement_seed() -> LayerSeed {
    LayerSeed::placement(crate::plants::WORLD_SEED, LAYER_ECO_SHRUB, 0)
}

#[derive(Clone, Copy, Debug)]
pub struct Clone {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub h: f32,
}

/// Clone of level-18 cell (ci, cj) in local cell coordinates, if it exists.
/// Mirrored in trace.wgsl `clone_at`.
pub fn clone_at(pls: &LayerSeed, ci: i64, cj: i64) -> Option<Clone> {
    let i = (BASE24.0 / 64) as i64 + ci;
    let j = (BASE24.1 / 64) as i64 + cj;
    let key = ObjectKey { cell: CellKey::new(FACE, 18, i as u32, j as u32), layer: LAYER_ECO_SHRUB, index: 0 };
    let c = candidate(pls, &CLONE_SPEC, key);
    if !survives_q(c.seed[2], q24(P_CLONE)) {
        return None;
    }
    let bi = (BASE24.0 as u64) << 8;
    let bj = (BASE24.1 as u64) << 8;
    let x = (c.i as i64 - bi as i64) as f64 * UNIT;
    let y = (c.j as i64 - bj as i64) as f64 * UNIT;
    // attributes from one more pcg4d round of the candidate seed
    let a = stw_procgen_core::pcg4d(c.seed);
    // clump diameter 7.2 to 18 m (Chalmers et al. 2015); mean stem height 2.3 to 4 m in
    // stands (Clary and Tiedemann 1986): clone height 1.5 to 4.5 m.
    let r = 3.6 + 5.4 * rand01(a[0]);
    let h = 1.5 + 3.0 * rand01(a[1]);
    Some(Clone { x: x as f32, y: y as f32, r, h })
}

pub struct CloneCache {
    pub ci0: i64,
    pub cj0: i64,
    pub n: (usize, usize),
    pub cells: Vec<Option<Clone>>,
}
impl CloneCache {
    pub fn new(pls: &LayerSeed, x0: f64, y0: f64, x1: f64, y1: f64) -> CloneCache {
        let ci0 = (x0 / C18).floor() as i64 - 1;
        let cj0 = (y0 / C18).floor() as i64 - 1;
        let ci1 = (x1 / C18).floor() as i64 + 1;
        let cj1 = (y1 / C18).floor() as i64 + 1;
        let n = ((ci1 - ci0 + 1) as usize, (cj1 - cj0 + 1) as usize);
        let cells = (0..n.0 * n.1).into_par_iter().map(|k| clone_at(pls, ci0 + (k % n.0) as i64, cj0 + (k / n.0) as i64)).collect();
        CloneCache { ci0, cj0, n, cells }
    }
    /// The clone containing (x, y), if any (nearest centre wins).
    pub fn at(&self, x: f64, y: f64, margin: f32) -> Option<Clone> {
        let ci = (x / C18).floor() as i64;
        let cj = (y / C18).floor() as i64;
        let mut best: Option<(f32, Clone)> = None;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (a, b) = (ci + di - self.ci0, cj + dj - self.cj0);
                if a < 0 || b < 0 || a >= self.n.0 as i64 || b >= self.n.1 as i64 {
                    continue;
                }
                if let Some(c) = self.cells[b as usize * self.n.0 + a as usize] {
                    let d = ((x as f32 - c.x).powi(2) + (y as f32 - c.y).powi(2)).sqrt();
                    if d < c.r + margin && best.is_none_or(|(bd, _)| d - c.r < bd) {
                        best = Some((d - c.r, c));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// GPU instance, 8 words.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug)]
pub struct Inst {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub scale: f32,
    pub var: u32,
    pub rank: u32, // placement LOD-rank seed word (procgen-core seed[3])
    pub tint: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Community {
    Mixed,      // sagebrush matrix with oak clones (the landscape)
    SageOnly,   // goniometer tiles
    OakOnly(f32), // goniometer tiles: one infinite clone of this height
}

pub fn make_inst(lib: &Library, key: ObjectKey, x: f64, y: f64, cand_seed: [u32; 4], oak: Option<f32>) -> Inst {
    let mut r = Rng::new(&key.words());
    let yaw = r.f() * std::f32::consts::TAU;
    let tint = 0.92 + 0.16 * r.f();
    match oak {
        None => {
            let v = r.u32() % NVAR as u32;
            let scale = 0.85 + 0.3 * r.f();
            Inst { pos: [x as f32, y as f32, 0.0], yaw, scale, var: v, rank: cand_seed[3], tint }
        }
        Some(hc) => {
            // ramet height: clone height with +-25% spread; pick the nearest height class
            let target = hc * (0.75 + 0.5 * r.f());
            let hs = crate::plants::OAK.heights;
            let mut cls = 0;
            for k in 1..4 {
                if (hs[k] - target).abs() < (hs[cls] - target).abs() {
                    cls = k;
                }
            }
            let v = NVAR as u32 + cls as u32 * 4 + r.u32() % 4;
            let scale = target / lib.vars[v as usize].height.max(0.1);
            Inst { pos: [x as f32, y as f32, 0.0], yaw, scale, var: v, rank: cand_seed[3], tint }
        }
    }
}

/// All plants whose cell lies in [x0,x1] x [y0,y1] and pass `keep(x, y)`.
pub fn gen_region(lib: &Library, pls: &LayerSeed, com: Community, x0: f64, y0: f64, x1: f64, y1: f64, keep: &(dyn Fn(f64, f64) -> bool + Sync)) -> Vec<Inst> {
    let cc = CloneCache::new(pls, x0, y0, x1, y1);
    let i0 = (x0 / C24).floor() as i64;
    let j0 = (y0 / C24).floor() as i64;
    let i1 = (x1 / C24).floor() as i64;
    let j1 = (y1 / C24).floor() as i64;
    let bi = BASE24.0 as i64;
    let bj = BASE24.1 as i64;
    let (ts, to) = (q24(P_SAGE), q24(P_OAK));
    (j0..=j1)
        .into_par_iter()
        .flat_map_iter(|j| {
            let cc = &cc;
            (i0..=i1).filter_map(move |i| {
                let key = ObjectKey { cell: CellKey::new(FACE, 24, (bi + i) as u32, (bj + j) as u32), layer: LAYER_ECO_SHRUB, index: 0 };
                let c = candidate(pls, &SHRUB_SPEC, key);
                let x = (c.i as i64 - (bi << 8)) as f64 * UNIT;
                let y = (c.j as i64 - (bj << 8)) as f64 * UNIT;
                if !keep(x, y) {
                    return None;
                }
                let oak = match com {
                    Community::SageOnly => None,
                    Community::OakOnly(h) => Some(h),
                    Community::Mixed => {
                        if let Some(cl) = cc.at(x, y, 0.0) {
                            Some(cl.h)
                        } else {
                            if cc.at(x, y, 0.8).is_some() {
                                return None; // sagebrush kept out of the oak margin
                            }
                            None
                        }
                    }
                };
                let alive = match oak {
                    None => survives_q(c.seed[2], ts),
                    Some(_) => survives_q(c.seed[2], to),
                };
                if !alive {
                    return None;
                }
                Some(make_inst(lib, key, x, y, c.seed, oak))
            })
        })
        .collect()
}

/// Uniform 2-D grid over the instances (crown discs), for the trace DDA.
pub struct Grid {
    pub origin: [f32; 2],
    pub cell: f32,
    pub n: [u32; 2],
    pub start: Vec<u32>, // n0*n1 + 1 prefix offsets
    pub items: Vec<u32>,
}

pub fn inst_radius(lib: &Library, it: &Inst) -> f32 {
    let v = &lib.vars[it.var as usize];
    let r = [v.bmin[0].abs(), v.bmin[1].abs(), v.bmax[0].abs(), v.bmax[1].abs()];
    let m = r.iter().cloned().fold(0.0f32, f32::max);
    m * std::f32::consts::SQRT_2 * it.scale
}

pub fn build_grid(lib: &Library, inst: &[Inst], cell: f32) -> Grid {
    if inst.is_empty() {
        return Grid { origin: [0.0, 0.0], cell, n: [1, 1], start: vec![0, 0], items: vec![] };
    }
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    let rads: Vec<f32> = inst.iter().map(|it| inst_radius(lib, it)).collect();
    for (it, r) in inst.iter().zip(&rads) {
        for k in 0..2 {
            lo[k] = lo[k].min(it.pos[k] - r);
            hi[k] = hi[k].max(it.pos[k] + r);
        }
    }
    let n = [((hi[0] - lo[0]) / cell).ceil().max(1.0) as u32, ((hi[1] - lo[1]) / cell).ceil().max(1.0) as u32];
    let ncell = (n[0] * n[1]) as usize;
    let mut cnt = vec![0u32; ncell + 1];
    let span = |it: &Inst, r: f32| {
        let a0 = (((it.pos[0] - r - lo[0]) / cell) as i64).clamp(0, n[0] as i64 - 1) as u32;
        let a1 = (((it.pos[0] + r - lo[0]) / cell) as i64).clamp(0, n[0] as i64 - 1) as u32;
        let b0 = (((it.pos[1] - r - lo[1]) / cell) as i64).clamp(0, n[1] as i64 - 1) as u32;
        let b1 = (((it.pos[1] + r - lo[1]) / cell) as i64).clamp(0, n[1] as i64 - 1) as u32;
        (a0, a1, b0, b1)
    };
    for (it, &r) in inst.iter().zip(&rads) {
        let (a0, a1, b0, b1) = span(it, r);
        for b in b0..=b1 {
            for a in a0..=a1 {
                cnt[(b * n[0] + a) as usize + 1] += 1;
            }
        }
    }
    for k in 1..=ncell {
        cnt[k] += cnt[k - 1];
    }
    let mut fill = cnt.clone();
    let mut items = vec![0u32; cnt[ncell] as usize];
    for (idx, (it, &r)) in inst.iter().zip(&rads).enumerate() {
        let (a0, a1, b0, b1) = span(it, r);
        for b in b0..=b1 {
            for a in a0..=a1 {
                let c = (b * n[0] + a) as usize;
                items[fill[c] as usize] = idx as u32;
                fill[c] += 1;
            }
        }
    }
    Grid { origin: lo, cell, n, start: cnt, items }
}
