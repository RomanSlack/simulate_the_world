//! Where loose rock lies and how it rests (ADR 0112): pure functions of planet-lattice addresses,
//! the terrain and the rock field.
//!
//! 1. **Supply** (level-21 cells, about 4 m). Stones leave every rock cell too steep to hold them
//!    and run down the terrain on an energy line: they gain the drop, lose friction times the
//!    distance, and stop when nothing is left. Each run is one hashed walk. Small stones meet
//!    more friction than blocks, so they stop near the cliff and the blocks reach the toe: the
//!    downslope sorting, the cones under the gullies and the stones caught on ledges all follow
//!    from the same walk. A cell's result only counts walks that stay within [`REACH`] cells, so it
//!    does not depend on which tile asked.
//! 2. **Size classes** (octaves of the b axis, 2 cm to 9 m), one jittered lattice each.
//! 3. **Settling**, largest class first: a block turns its flat side to the slope, sinks a little,
//!    and leaves the gap its uneven underside leaves. Smaller stones see the larger ones: they stay
//!    under an overhang, lie on a flat top, or are not there. Two of one size do not share a place:
//!    one goes, or leans on the other.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::hash::Hash;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{DMat3, DQuat, DVec3};
use stw_planet_shape::{cell_metrics, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, CellKey};

use crate::block_shape::{ANGULAR, ARCHETYPES, ROUNDED, hash, planes};

/// Size classes: class k holds b axes from `SMALLEST_M` 2^k to twice that.
pub const CLASSES: usize = 9;
pub const SMALLEST_M: f64 = 0.018;
/// Lattice level of class k: `FINE_LEVEL - k` (cells about 1.7 times the class's smallest b axis).
const FINE_LEVEL: u32 = 28;
/// Layers in the order (storey, class): the ground storey has every class, the two above it hold
/// blocks that lie on others of their size, so covered ground piles up.
const STOREYS: [std::ops::Range<u8>; 3] = [0..CLASSES as u8, 2..8, 3..8];
pub const LAYERS: usize = CLASSES + 6 + 5;
/// Lattice cells per tile side.
pub const TILE: u32 = 32;

const GRID: u32 = 21;
const SUPPLY: u32 = 15;
const N: usize = 1 << (GRID - SUPPLY);
/// Longest run of a stone (level-21 cells per axis, about 250 m).
const REACH: i64 = N as i64;

/// Ground height (m, ellipsoidal) and unit normal at a finest-lattice point for a terrain level.
pub type GroundFn = Arc<dyn Fn(u8, u64, u64, u8) -> (f64, DVec3) + Send + Sync>;
/// Rock share [0, 1] and lithology id around a finest-lattice point.
pub type RockFn = Arc<dyn Fn(u8, u64, u64) -> (f64, u8) + Send + Sync>;

/// (layer, face, i, j) of a tile: `TILE` x `TILE` cells of the class's lattice.
pub type TileKey = (u8, u8, u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub centre: DVec3,
    /// Unit axes (long, middle, short) and half axes (m).
    pub axes: DMat3,
    pub half: DVec3,
    pub kind: u16,
    /// Lithology id of the cliff it fell from.
    pub lith: u8,
    pub seed: u32,
    /// Share of its faces weathered long enough for lichen and varnish.
    pub age: f32,
}

struct Heights {
    h: Vec<f32>,
    cos: Vec<f32>,
    rock: Vec<f32>,
    lith: Vec<u8>,
}

/// Cover of small stones and of blocks per level-21 cell, and the lithology.
pub struct Supply {
    small: Vec<f32>,
    big: Vec<f32>,
    lith: Vec<u8>,
    pub peak: f32,
}

type Cell<V> = Arc<OnceLock<Arc<V>>>;
struct Cache<K, V>(Mutex<HashMap<K, Cell<V>>>);

impl<K: Eq + Hash + Copy, V> Cache<K, V> {
    fn new() -> Self {
        Cache(Mutex::new(HashMap::new()))
    }
    fn get(&self, k: K, f: impl FnOnce() -> V) -> Arc<V> {
        let c = self.0.lock().unwrap().entry(k).or_default().clone();
        c.get_or_init(|| Arc::new(f())).clone()
    }
    /// Forgets everything once it holds more than `cap` entries (they are recomputed alike).
    fn trim(&self, cap: usize) {
        let mut m = self.0.lock().unwrap();
        if m.len() > cap {
            m.clear();
        }
    }
}

pub struct Talus {
    ground: GroundFn,
    rock: RockFn,
    planes: Vec<Vec<(DVec3, f64)>>,
    corners: Vec<Vec<DVec3>>,
    heights: Cache<(u8, u32, u32), Heights>,
    supply: Cache<(u8, u32, u32), Supply>,
    tiles: Cache<TileKey, Vec<Block>>,
}

fn unit(h: u32) -> f64 {
    hash(h) as f64 / 4_294_967_296.0
}
fn key3(a: u32, b: u32, c: u32) -> u32 {
    hash(hash(a) ^ hash(b).rotate_left(13) ^ hash(c).rotate_left(7) ^ 0x51a7_e5e5)
}
fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How far a corner can be from the centre: block_shape.rs cuts every solid at 1.45 half axes.
fn reach(b: &Block) -> f64 {
    1.45 * b.half.length()
}
/// Terrain level whose surface a class rests on: what it leaves out of the surface drawn close by
/// (level 28 and finer) is small against the stone. The finest measured pages are level 24.
fn rest_level(class: u8) -> u8 {
    if class < 3 { 28 - class } else { (30 - class).clamp(24, 25) }
}
/// The address `by` finest units from `i`, held on its cube face.
fn beside(i: u64, by: i64) -> u64 {
    (i as i64 + by).clamp(0, u32::MAX as i64) as u64
}
/// Value noise in [0, 1] on the lattice of 2^shift finest units.
fn vnoise(face: u8, i: u64, j: u64, shift: u32, salt: u32) -> f64 {
    let cell = (1u64 << shift) as f64;
    let (a, b) = ((i >> shift) as u32, (j >> shift) as u32);
    let f = |x: u64| {
        let t = (x & ((1 << shift) - 1)) as f64 / cell;
        t * t * (3.0 - 2.0 * t)
    };
    let (x, y) = (f(i), f(j));
    let v = |di: u32, dj: u32| unit(key3(a.wrapping_add(di), b.wrapping_add(dj), salt ^ face as u32));
    (v(0, 0) * (1.0 - x) + v(1, 0) * x) * (1.0 - y) + (v(0, 1) * (1.0 - x) + v(1, 1) * x) * y
}

/// Storey and size class of a layer.
pub fn storey(layer: u8) -> (u8, u8) {
    let mut l = layer;
    for (k, r) in STOREYS.iter().enumerate() {
        if l < r.len() as u8 {
            return (k as u8, r.start + l);
        }
        l -= r.len() as u8;
    }
    panic!("layer {layer}")
}
pub fn size_class(layer: u8) -> u8 {
    storey(layer).1
}
pub fn class_level(layer: u8) -> u32 {
    FINE_LEVEL - size_class(layer) as u32
}
pub fn tile_level(layer: u8) -> u32 {
    class_level(layer) - TILE.ilog2()
}
pub fn class_size(layer: u8) -> f64 {
    SMALLEST_M * (1u32 << size_class(layer)) as f64
}

/// Lattice occupancy per class where the ground is fully covered by a small-stone apron, and by
/// toe blocks. The apron follows the measured Weibull b axis (d50 0.20 m, k 1.3: README), the
/// toe the flat area share per octave of rockfall volumes (N(>V) about V^-0.6).
const APRON: [f64; CLASSES] = [0.90, 0.92, 0.95, 0.95, 0.88, 0.60, 0.26, 0.0, 0.0];
const TOE: [f64; CLASSES] = [0.60, 0.64, 0.70, 0.78, 0.85, 0.80, 0.56, 0.22, 0.05];

#[derive(Clone, Copy)]
struct Slot {
    i: u64,
    j: u64,
    seed: u32,
    d: f64,
}

impl Talus {
    pub fn new(ground: GroundFn, rock: RockFn) -> Self {
        let planes: Vec<Vec<(DVec3, f64)>> = (0..ARCHETYPES).map(|k| planes(k).iter().map(|p| (p.n.as_dvec3(), p.d as f64)).collect()).collect();
        let corners = (0..ARCHETYPES).map(|k| crate::block_shape::corners(k).iter().map(|c| c.as_dvec3()).collect()).collect();
        Talus { ground, rock, planes, corners, heights: Cache::new(), supply: Cache::new(), tiles: Cache::new() }
    }

    /// Drops cached tiles once there are many; content does not change.
    pub fn trim(&self) {
        self.heights.trim(3000);
        self.supply.trim(3000);
        self.tiles.trim(24_000);
    }

    pub fn ground(&self) -> &GroundFn {
        &self.ground
    }

    fn heights(&self, face: u8, ti: u32, tj: u32) -> Arc<Heights> {
        self.heights.get((face, ti, tj), || {
            let mut t = Heights { h: Vec::with_capacity(N * N), cos: Vec::with_capacity(N * N), rock: Vec::with_capacity(N * N), lith: Vec::with_capacity(N * N) };
            let s = 1u64 << (32 - GRID);
            for y in 0..N as u64 {
                for x in 0..N as u64 {
                    let i = (ti as u64 * N as u64 + x) * s + s / 2;
                    let j = (tj as u64 * N as u64 + y) * s + s / 2;
                    let (h, n) = (self.ground)(face, i, j, GRID as u8);
                    let (f, l) = (self.rock)(face, i, j);
                    t.h.push(h as f32);
                    t.cos.push(n.dot(finest_to_normal(face, i, j)) as f32);
                    t.rock.push(f as f32);
                    t.lith.push(l);
                }
            }
            t
        })
    }

    /// The loose-rock cover of supply tile (level 15).
    pub fn supply(&self, face: u8, ti: u32, tj: u32) -> Arc<Supply> {
        self.supply.get((face, ti, tj), || {
            let max = (1u32 << SUPPLY) - 1;
            let t: Vec<Arc<Heights>> = (0..9).map(|k| self.heights(face, (ti + k % 3).saturating_sub(1).min(max), (tj + k / 3).saturating_sub(1).min(max))).collect();
            let w = 3 * N as i64;
            let at = |x: i64, y: i64| (&t[(y as usize / N) * 3 + x as usize / N], (y as usize % N) * N + x as usize % N);
            let (ds, dt, ang) = cell_metrics(CellKey::new(face, SUPPLY as u8, ti, tj));
            let (ds, dt, shear) = (ds / N as f64, dt / N as f64, ang.cos());
            let step = |a: i64, b: i64| {
                let (u, v) = (a as f64 * ds, b as f64 * dt);
                (u * u + v * v + 2.0 * u * v * shear).sqrt()
            };
            let around: Vec<(i64, i64, f64)> = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)].iter().map(|&(a, b)| (a, b, step(a, b))).collect();
            // the nine tiles side by side, and per cell where a stone rolls next: the running sum of
            // its eight neighbours' slopes cubed
            let wu = w as usize;
            let mut flat = Vec::with_capacity(wu * wu);
            for y in 0..w {
                for x in 0..w {
                    let (c, k) = at(x, y);
                    flat.push((c.h[k] as f64, c.cos[k], c.rock[k], c.lith[k]));
                }
            }
            let mut falls = vec![[0f32; 8]; wu * wu];
            for y in 1..w - 1 {
                for x in 1..w - 1 {
                    let k = (y * w + x) as usize;
                    let mut total = 0.0;
                    for (q, &(a, b, l)) in around.iter().enumerate() {
                        let s = ((flat[k].0 - flat[((y + b) * w + x + a) as usize].0) / l).max(0.0);
                        total += s * s * s;
                        falls[k][q] = total as f32;
                    }
                }
            }
            const M: usize = N + 2; // one cell around the tile, so the blur below has no seam
            let mut dep = [vec![0f32; M * M], vec![0f32; M * M]];
            let mut from = vec![0u8; M * M]; // rock type that came down last
            const WALKS: u32 = 3;
            for y in 1..w - 1 {
                for x in 1..w - 1 {
                    let (_, cos, rock, lith) = flat[(y * w + x) as usize];
                    if cos > 0.70 || rock < 0.08 || lith < 2 {
                        continue;
                    }
                    let give = (rock as f64).sqrt() * ramp(0.72, 0.55, cos as f64);
                    let (gx, gy) = (ti as i64 * N as i64 - N as i64 + x, tj as i64 * N as i64 - N as i64 + y);
                    for m in 0..2 * WALKS {
                        let big = (m % 2) as usize;
                        let mut r = key3(gx as u32, gy as u32, m ^ (face as u32) << 8);
                        let mut u = || {
                            r = r.wrapping_add(0x9e37_79b9);
                            unit(r)
                        };
                        // tangent of the friction angle: 26 to 38 deg small, 20 to 32 deg blocks
                        let mu = if big == 1 { 0.36 + 0.26 * u() } else { 0.49 + 0.28 * u() };
                        let (mut px, mut py, mut e) = (x, y, 0.0f64);
                        let mut gone = false;
                        for _ in 0..220 {
                            let k = (py * w + px) as usize;
                            let fall = &falls[k];
                            if fall[7] <= 0.0 {
                                break;
                            }
                            let pick = u() as f32 * fall[7];
                            let q = fall.iter().position(|&f| f >= pick).unwrap_or(7);
                            let (a, b, l) = around[q];
                            // bounces cap the speed a stone can carry onto flatter ground
                            e = (e + flat[k].0 - flat[((py + b) * w + px + a) as usize].0 - mu * l).min(if big == 1 { 7.0 } else { 3.0 });
                            if e < 0.0 {
                                break;
                            }
                            (px, py) = (px + a, py + b);
                            if (px - x).abs() >= REACH - 1 || (py - y).abs() >= REACH - 1 || px < 1 || py < 1 || px >= w - 1 || py >= w - 1 {
                                gone = true;
                                break;
                            }
                        }
                        let (ox, oy) = (px - N as i64 + 1, py - N as i64 + 1);
                        if !gone && (0..M as i64).contains(&ox) && (0..M as i64).contains(&oy) && flat[(py * w + px) as usize].1 > 0.70 {
                            let k = oy as usize * M + ox as usize;
                            dep[big][k] += (give / WALKS as f64) as f32;
                            from[k] = lith;
                        }
                    }
                }
            }
            let mut s = Supply { small: Vec::with_capacity(N * N), big: Vec::with_capacity(N * N), lith: Vec::with_capacity(N * N), peak: 0.0 };
            for y in 0..N as i64 {
                for x in 0..N as i64 {
                    let (c, k) = at(x + N as i64, y + N as i64);
                    let blur = |d: &[f32]| {
                        let mut a = 0.0f64;
                        for (oy, wy) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                            for (ox, wx) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                                a += wx * wy * d[(y as usize + oy) * M + x as usize + ox] as f64;
                            }
                        }
                        a / 16.0
                    };
                    let (f, cos) = (c.rock[k] as f64, c.cos[k] as f64);
                    // fallen rock keeps the rock type of its cliff on ground mapped as loose
                    let came = (0..9).map(|q| from[(y as usize + q / 3) * M + x as usize + q % 3]).max().unwrap_or(0);
                    let lith = if c.lith[k] >= 2 { c.lith[k] } else { came };
                    // talus on mapped rock is bare; on mapped soil part of it is overgrown
                    let bare = ramp(0.0, 0.45, f).max(if c.lith[k] == 1 { 0.45 } else { 0.0 });
                    // bare ground no steeper than loose rock lies: scree, or frost-shattered summits
                    let field = if c.lith[k] < 2 { 0.0 } else { 1.0 } * ramp(0.25, 0.75, f) * ramp(0.74, 0.82, cos);
                    let small = (1.0 - (-3.2 * blur(&dep[0])).exp()) * (0.10 + 0.90 * bare);
                    let big = (1.0 - (-2.4 * blur(&dep[1])).exp()) * (0.30 + 0.70 * bare);
                    let on = if lith >= 2 { 1.0 } else { 0.0 };
                    let small = (on * (small + 0.90 * field * (1.0 - small))) as f32;
                    let big = (on * big) as f32; // blocks only where a wall above can shed them
                    s.peak = s.peak.max(small).max(big);
                    s.small.push(small);
                    s.big.push(big);
                    s.lith.push(lith);
                }
            }
            s
        })
    }

    /// Cover of small stones and of blocks, and lithology, at a finest-lattice point (bilinear).
    pub fn cover(&self, face: u8, i: u64, j: u64) -> (f64, f64, u8) {
        let s = (1u64 << (32 - GRID)) as f64;
        let (x, y) = (i as f64 / s - 0.5, j as f64 / s - 0.5);
        let (x0, y0) = (x.floor().max(0.0), y.floor().max(0.0));
        let (tx, ty) = (x - x0, y - y0);
        let last_cell = (1usize << GRID) - 1;
        let (mut small, mut big, mut lith) = (0.0, 0.0, 0);
        let mut last: Option<((u32, u32), Arc<Supply>)> = None;
        for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            let (cx, cy) = ((x0 as usize + dx).min(last_cell), (y0 as usize + dy).min(last_cell));
            let t = ((cx / N) as u32, (cy / N) as u32);
            if last.as_ref().is_none_or(|l| l.0 != t) {
                last = Some((t, self.supply(face, t.0, t.1)));
            }
            let v = &last.as_ref().unwrap().1;
            let k = (cy % N) * N + cx % N;
            small += w * v.small[k] as f64;
            big += w * v.big[k] as f64;
            lith = lith.max(v.lith[k]);
        }
        (small, big, lith)
    }

    /// The candidate of lattice cell (ci, cj), if there is one.
    fn slot(&self, class: u8, face: u8, ci: u32, cj: u32) -> Option<Slot> {
        let level = class_level(class);
        let seed = key3(ci, cj, class as u32 | (face as u32) << 5);
        let k = size_class(class) as usize;
        let most = APRON[k].max(TOE[k]);
        let roll = unit(seed ^ 0x11);
        if roll > 1.7 * most {
            return None;
        }
        let step = 1u64 << (32 - level);
        let pick = |c: u32, k: u32| c as u64 * step + ((0.08 + 0.84 * unit(seed ^ k)) * step as f64) as u64;
        let (i, j) = (pick(ci, 0x22), pick(cj, 0x33));
        let (small, big, lith) = self.cover(face, i, j);
        if small + big < 0.01 || lith < 2 {
            return None;
        }
        // stones gather in drifts and tongues; blocks more loosely
        let drift = 0.6 * vnoise(face, i, j, 13, 0x77) + 0.4 * vnoise(face, i, j, 11, 0x78);
        let gather = 0.30 + 1.4 * ramp(0.25, 0.75, drift);
        let t = ramp(2.0, 7.0, k as f64);
        let p = (APRON[k] * small * (1.0 - 0.75 * t) + TOE[k] * big * (0.25 + 0.75 * t)).min(most) * gather;
        // piles rise where the ground below them is covered
        let p = match storey(class).0 {
            0 => p,
            1 => p * 1.2 * ramp(0.15, 0.5, small.max(big)),
            _ => p * ramp(0.35, 0.8, small.max(big)),
        };
        (roll < p).then(|| Slot { i, j, seed, d: class_size(class) * 2f64.powf(unit(seed ^ 0x44).powf(1.35)) })
    }

    /// The blocks of a tile, settled.
    pub fn tile(&self, key: TileKey) -> Arc<Vec<Block>> {
        self.tiles.get(key, || self.build(key))
    }

    fn build(&self, (class, face, ti, tj): TileKey) -> Vec<Block> {
        let n = TILE as i64;
        // nothing to look at where no supply cell near the tile has any
        let span = 1u64 << (32 - tile_level(class));
        let (i0, j0) = (ti as u64 * span, tj as u64 * span);
        let sup = 32 - SUPPLY;
        let mut peak = 0f32;
        for a in (i0 >> sup)..=((i0 + span - 1) >> sup) {
            for b in (j0 >> sup)..=((j0 + span - 1) >> sup) {
                peak = peak.max(self.supply(face, a as u32, b as u32).peak);
            }
        }
        if peak < 0.01 {
            return Vec::new();
        }
        let top = 1i64 << class_level(class);
        let mut slots: Vec<Option<Slot>> = Vec::with_capacity(((n + 4) * (n + 4)) as usize);
        for y in -2..n + 2 {
            for x in -2..n + 2 {
                let (ci, cj) = (ti as i64 * n + x, tj as i64 * n + y);
                slots.push(if ci < 0 || cj < 0 || ci >= top || cj >= top { None } else { self.slot(class, face, ci as u32, cj as u32) });
            }
        }
        let step = (1u64 << (32 - class_level(class))) as f64;
        let (ds, dt, ang) = cell_metrics(CellKey::new(face, tile_level(class) as u8, ti, tj));
        let (mu, mv) = (ds / (n as f64 * step), dt / (n as f64 * step));
        let at = |x: i64, y: i64| slots[((y + 2) * (n + 4) + x + 2) as usize];
        // the block of a cell and the cells of those it may lean on, if it keeps its place
        let keeps = |x: i64, y: i64| {
            let s = at(x, y)?;
            let mut leans = Vec::new();
            for k in 0..9 {
                let (a, b) = (x + k % 3 - 1, y + k / 3 - 1);
                let Some(o) = at(a, b) else { continue };
                // of two blocks in one place the lower hash gives way
                if k == 4 || o.seed <= s.seed {
                    continue;
                }
                let (u, v) = ((o.i as f64 - s.i as f64) * mu, (o.j as f64 - s.j as f64) * mv);
                let dist = (u * u + v * v + 2.0 * u * v * ang.cos()).sqrt();
                if dist < 0.45 * (o.d + s.d) {
                    if dist > 0.24 * (o.d + s.d) && unit(s.seed ^ 0x55) < 0.7 {
                        leans.push((a, b));
                    } else {
                        return None;
                    }
                }
            }
            Some((s, leans))
        };
        let mut out = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let Some((s, leans)) = keeps(x, y) else { continue };
                // only a neighbour that is really there holds it up
                let lean = leans.iter().rev().filter_map(|&(a, b)| keeps(a, b)).find(|o| self.settle(class, face, &o.0, None).is_some());
                if let Some(b) = self.settle(class, face, &s, lean.map(|(o, _)| (o.i, o.j, o.d))) {
                    out.push(b);
                }
            }
        }
        out
    }

    fn point(&self, face: u8, i: u64, j: u64, level: u8) -> (DVec3, DVec3, DVec3) {
        let up = finest_to_normal(face, i, j);
        let (h, n) = (self.ground)(face, i, j, level);
        let (lat, lon) = geodetic_from_normal(up);
        (geodetic_to_ecef(lat, lon, h), n, up)
    }

    /// How far above `p` the vertical through it leaves the highest of `blocks` (0: it meets
    /// none), with that face's normal. Blocks that start more than `clear` above are ignored.
    fn top(&self, blocks: &[Block], p: DVec3, up: DVec3, clear: f64) -> (f64, DVec3) {
        let mut best = (0.0, up);
        for o in blocks {
            let rel = p - o.centre;
            let side = rel - up * rel.dot(up);
            if side.length_squared() > reach(o).powi(2) {
                continue;
            }
            let l = |v: DVec3| DVec3::new(o.axes.x_axis.dot(v) / o.half.x, o.axes.y_axis.dot(v) / o.half.y, o.axes.z_axis.dot(v) / o.half.z);
            let (q, d) = (l(rel), l(up));
            let (mut t0, mut t1, mut top) = (f64::MIN, f64::MAX, DVec3::ZERO);
            for &(pn, pd) in &self.planes[o.kind as usize] {
                let (a, c) = (pn.dot(d), pd - pn.dot(q));
                if a > 1e-9 {
                    if c / a < t1 {
                        t1 = c / a;
                        top = pn;
                    }
                } else if a < -1e-9 {
                    t0 = t0.max(c / a);
                } else if c < 0.0 {
                    t1 = f64::MIN;
                }
            }
            if t0 < t1 && t1 > best.0 && t0 < clear {
                best = (t1, (o.axes.x_axis * (top.x / o.half.x) + o.axes.y_axis * (top.y / o.half.y) + o.axes.z_axis * (top.z / o.half.z)).normalize());
            }
        }
        best
    }

    /// Blocks that settle before layer `layer` does (larger ones, and its own class's first
    /// storey) within reach of a block of b axis `d` at (i, j).
    fn below(&self, layer: u8, face: u8, i: u64, j: u64, p: DVec3, d: f64) -> Vec<Block> {
        let (st, k) = storey(layer);
        let mut out = Vec::new();
        for m in 0..LAYERS as u8 {
            let (sm, c) = storey(m);
            if !(c > k && c <= k + 3 || c == k && sm < st) {
                continue;
            }
            let tl = 32 - tile_level(m);
            // the longest block of a class reaches 3.3 class sizes; a finest unit is at least 1.4 mm
            let margin = ((3.3 * class_size(m) + d) / 0.0014) as u64;
            for a in i.saturating_sub(margin) >> tl..=(i + margin).min(u32::MAX as u64) >> tl {
                for b in j.saturating_sub(margin) >> tl..=(j + margin).min(u32::MAX as u64) >> tl {
                    let t = self.tile((m, face, a as u32, b as u32));
                    out.extend(t.iter().filter(|o| (p - o.centre).length_squared() < (reach(o) + d).powi(2)));
                }
            }
        }
        out
    }

    fn settle(&self, layer: u8, face: u8, s: &Slot, lean: Option<(u64, u64, f64)>) -> Option<Block> {
        let u = |k: u32| unit(s.seed.wrapping_add(k.wrapping_mul(0x9e37_79b9)));
        let (floor, class) = storey(layer);
        let level = rest_level(class);
        let (p, mut n, up) = self.point(face, s.i, s.j, level);
        let hold = if class >= 5 { 0.74 } else { 0.68 };
        if n.dot(up) < hold - 0.05 {
            return None;
        }
        if class >= 6 {
            // big blocks roll off crests and brinks: none where the ground falls away around it
            let r = (3.0 * s.d).max(9.0);
            let e = (r / 0.0023) as i64;
            let rise: f64 = [(e, 0), (0, e), (-e, 0), (0, -e)]
                .iter()
                .map(|&(a, b)| (self.point(face, beside(s.i, a), beside(s.j, b), 22).0 - p).dot(up) / 4.0)
                .sum();
            if rise < -0.05 * r {
                return None;
            }
        }
        let lith = self.cover(face, s.i, s.j).2;
        // b axis d; form classes of Sneed and Folk (1958): compact blocks to slabs
        // ice rounded the granite of the valley floors; what fell from a cliff since is angular
        let round = lith == 5 && class < 7 && u(1) < if n.dot(up) > 0.9 { 0.7 } else { 0.12 };
        let slab = if lith == 5 { 0.15 * u(2) } else { u(2) };
        let b = 0.5 * s.d;
        let half = DVec3::new(b / (0.55 + 0.42 * u(3)), b, b * (0.90 - 0.52 * slab - 0.12 * u(4)));
        let kind = if round { ANGULAR + (u(5) * ROUNDED as f64) as usize } else { (u(5) * ANGULAR as f64) as usize };
        let ext = |ax: &DMat3, h: DVec3, d: DVec3| {
            let v = DVec3::new(ax.x_axis.dot(d) * h.x, ax.y_axis.dot(d) * h.y, ax.z_axis.dot(d) * h.z);
            self.corners[kind].iter().map(|c| c.dot(v)).fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)))
        };
        // what it comes to rest on: the ground, or the blocks that were there before it
        let under = self.below(layer, face, s.i, s.j, p, s.d);
        let clear = 1.3 * half.z;
        let (mid, face_up) = self.top(&under, p, up, clear);
        let mut perched = mid > 0.0;
        if perched && (face_up.dot(up) < 0.60 || floor == 0 && u(20) > 0.55) {
            return None;
        }
        let mut base = p + up * mid;
        if perched {
            n = face_up;
        }
        if class >= 4 || floor > 0 {
            // it spans several ground samples and blocks: the plane through them, near the highest
            let r = (0.38 * s.d / 0.0023) as i64; // finest units, about 2.3 mm
            let q: Vec<DVec3> = [(1, 0), (0, 1), (-1, 0), (0, -1)]
                .iter()
                .map(|&(a, b)| {
                    let g = self.point(face, beside(s.i, a * r), beside(s.j, b * r), level).0;
                    let t = self.top(&under, g, up, clear).0;
                    perched |= t > 0.25 * half.z;
                    g + up * t - base
                })
                .collect();
            let m = (q[0] - q[2]).cross(q[1] - q[3]).normalize();
            n = if m.dot(up) < 0.0 { -m } else { m };
            if n.dot(up) < hold - if perched { 0.12 } else { 0.0 } {
                return None;
            }
            base += n * (0.6 * q.iter().map(|v| v.dot(n)).fold(0.0, f64::max).min(0.35 * half.z));
        }
        if floor > 0 && !perched {
            return None; // the second storey needs a first
        }
        // the flat side goes to the slope, the long axis often down it; small stones lie any way
        let fall = (n * n.dot(up) - up).normalize_or(n.any_orthonormal_vector());
        let side = n.cross(fall);
        let a = if u(6) < 0.45 { 0.7 * (u(7) - 0.5) } else { TAU * u(7) };
        let x0 = fall * a.cos() + side * a.sin();
        let free = if class >= 5 { 0.35 } else { 0.62 };
        let tip = if !perched && u(8) < 0.13 { 0.7 + 0.6 * u(9) } else if perched && floor == 0 { 0.12 * u(9) } else { free * u(9) * u(9) };
        let mut turn = DQuat::from_axis_angle(x0 * (TAU * u(10)).cos() + n.cross(x0) * (TAU * u(10)).sin(), tip);
        let mut raise = 0.0;
        if let Some((oi, oj, od)) = lean.filter(|_| !perched) {
            // against a neighbour: up on its shoulder, tipped away from it
            let q = self.point(face, oi, oj, level).0 - p;
            let to = (q - n * q.dot(n)).normalize_or(x0);
            turn = DQuat::from_axis_angle(to.cross(n).normalize_or(x0), -(0.35 + 0.35 * u(11)));
            raise = 0.16 * od;
        }
        let (z, x) = (turn * n, turn * x0);
        let axes = DMat3::from_cols(x, z.cross(x), z);
        let (lo, hi) = ext(&axes, half, n);
        let bury = if perched { 0.06 } else if class >= 6 { 0.20 + 0.26 * u(12) } else if class >= 5 { 0.08 + 0.30 * u(12) } else { 0.10 + 0.32 * u(12) };
        let centre = base + n * (raise - lo - bury * (hi - lo));
        Some(Block { centre, axes, half, kind: kind as u16, lith, seed: s.seed, age: (0.25 + 0.75 * u(13)) as f32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 60 deg cliff 60 m high over a 33 deg apron over flat ground, along +i of face 1.
    fn cliff() -> Talus {
        let o = 1u64 << 31;
        let ground: GroundFn = Arc::new(move |face, i, j, _| {
            let f = |i: u64| {
                let x = (i as f64 - o as f64) * 0.00246; // about metres
                if x < 0.0 { -x * 1.73 } else if x < 90.0 { -0.65 * x } else { -58.5 - 0.05 * (x - 90.0) }
            };
            let p = |i: u64, j: u64| {
                let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
                geodetic_to_ecef(la, lo, f(i))
            };
            let e = 512;
            let n = (p(i + e, j) - p(i - e, j)).cross(p(i, j + e) - p(i, j - e)).normalize();
            let up = finest_to_normal(face, i, j);
            (f(i), if n.dot(up) < 0.0 { -n } else { n })
        });
        let rock: RockFn = Arc::new(move |_, i, _| (if i < o { 1.0 } else { 0.4 }, 2));
        Talus::new(ground, rock)
    }

    fn at(m: f64) -> u64 {
        ((1u64 << 31) as f64 + m / 0.00246) as u64
    }

    #[test]
    fn blocks_outrun_small_stones() {
        let t = cliff();
        let mean = |k: usize| {
            let (mut a, mut b) = (0.0, 0.0);
            for m in 0..220 {
                for v in 0..12 {
                    let c = t.cover(1, at(m as f64), at(v as f64 * 9.0));
                    let c = [c.0, c.1][k];
                    a += c * m as f64;
                    b += c;
                }
            }
            (a / b, b)
        };
        let (small, big) = (mean(0), mean(1));
        assert!(small.1 > 50.0 && big.1 > 50.0, "{small:?} {big:?}");
        assert!(big.0 > small.0 + 15.0, "mean runout small {small:?} big {big:?}");
        assert!(t.cover(1, at(-30.0), at(0.0)).0 < 0.05, "the cliff itself stays clean");
    }

    /// Blocks fall from something: a rocky crest with nothing above it holds frost-shattered
    /// stones, not blocks metres across standing against the sky.
    #[test]
    fn no_great_blocks_on_a_crest() {
        let ground: GroundFn = Arc::new(|face, i, j, _| (2800.0, finest_to_normal(face, i, j)));
        let t = Talus::new(ground, Arc::new(|_, _, _| (1.0, 2)));
        let (small, big, _) = t.cover(1, at(0.0), at(0.0));
        let count = |c: u8| {
            let s = 32 - tile_level(c);
            (0..64u32).map(|k| t.tile((c, 1, (at(0.0) >> s) as u32 + k % 8, (at(0.0) >> s) as u32 + k / 8)).len()).sum::<usize>()
        };
        let side = 8.0 * TILE as f64 * 1.7 * class_size(8);
        let great = count(8);
        assert!(small > 0.5 && big < 0.02 && great <= 2, "small {small:.2} big {big:.2}, blocks over 4.6 m on {side:.0} m square: {great}");
    }

    #[test]
    fn tiles_do_not_depend_on_order_and_blocks_rest_on_the_ground() {
        let (a, b) = (cliff(), cliff());
        let key = |c: u8, m: f64| {
            let s = 32 - tile_level(c);
            (c, 1u8, (at(m) >> s) as u32, (at(3.0) >> s) as u32)
        };
        let ks = [key(6, 70.0), key(5, 60.0), key(4, 40.0), key(3, 40.0)];
        let x: Vec<_> = ks.iter().map(|&k| a.tile(k)).collect();
        let y: Vec<_> = ks.iter().rev().map(|&k| b.tile(k)).collect();
        assert!(x.iter().zip(y.iter().rev()).all(|(p, q)| p == q));
        assert!(x.iter().map(|v| v.len()).sum::<usize>() > 60, "{:?}", x.iter().map(|v| v.len()).collect::<Vec<_>>());
    }

    /// Bare rocky ground at 2800 m, flat, over all of face 1. Every lattice address asked for must exist.
    fn flat() -> Talus {
        let ground: GroundFn = Arc::new(|face, i, j, _| {
            assert!(i < 1 << 32 && j < 1 << 32, "address off the face: {i} {j}");
            (2800.0, finest_to_normal(face, i, j))
        });
        Talus::new(ground, Arc::new(|_, _, _| (1.0, 2)))
    }

    /// A stone that leans has the stone it leans on beside it. It used to stay up on its edge in
    /// the air when that neighbour had itself given way to a third.
    #[test]
    fn leaning_stones_have_something_to_lean_on() {
        let t = flat();
        let (mut up, mut alone, mut count) = (0, 0, 0);
        for c in 3..7u8 {
            let s = 32 - tile_level(c);
            let (ti, tj) = ((at(0.0) >> s) as u32, (at(0.0) >> s) as u32);
            let all: Vec<Block> = (0..25u32).flat_map(|k| t.tile((c, 1, ti + k % 5, tj + k / 5)).to_vec()).collect();
            for b in (0..9u32).flat_map(|k| t.tile((c, 1, ti + 1 + k % 3, tj + 1 + k / 3)).to_vec()) {
                let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(b.centre);
                let n = stw_planet_shape::normal_from_geodetic(lat, lon);
                let low = t.corners[b.kind as usize].iter().map(|c| (b.axes * (*c * b.half)).dot(n)).fold(f64::MAX, f64::min) + h - 2800.0;
                count += 1;
                if low > 0.0 {
                    up += 1;
                    let k = stw_planet_shape::normal_to_key(n, 32).0;
                    let larger = t.below(c, 1, k.i as u64, k.j as u64, b.centre, 2.0 * b.half.y);
                    let beside = !larger.is_empty() || all.iter().any(|o| o.seed != b.seed && o.centre.distance(b.centre) < 1.3 * (o.half.y + b.half.y));
                    alone += !beside as u32;
                }
            }
        }
        assert!(up > 0 && alone == 0, "{alone} of {up} stones clear of the ground touch nothing ({count} stones)");
    }

    /// The search for larger blocks under a stone finds every one whose rock is there, also when
    /// that block belongs to the next tile.
    #[test]
    fn blocks_of_the_next_tile_are_seen() {
        let t = flat();
        let (mut met, mut missed) = (0, 0);
        for m in [4u8, 5, 6] {
            let span = 1u64 << (32 - tile_level(m));
            let edge = (at(0.0) / span + 1) * span;
            let layer = m - 1;
            for k in 0..3000i64 {
                let i = (edge as i64 + (k % 30 - 15) * (0.2 * class_size(m) / 0.0023) as i64) as u64;
                let j = edge + 1000 + (k as u64 / 30) * (0.45 * class_size(m) / 0.0023) as u64;
                let (p, _, up) = t.point(1, i, j, 25);
                let near: Vec<Block> = (0..LAYERS as u8)
                    .filter(|&l| { let (s, c) = storey(l); s == 0 && c > layer && c <= layer + 3 || s == 0 && c == m })
                    .flat_map(|l| {
                        let tl = 32 - tile_level(l);
                        (0..9u64).flat_map(|q| t.tile((l, 1, ((i >> tl) + q % 3 - 1) as u32, ((j >> tl) + q / 3 - 1) as u32)).to_vec()).collect::<Vec<_>>()
                    })
                    .collect();
                let (a, b) = (t.top(&t.below(layer, 1, i, j, p, class_size(layer)), p, up, 10.0).0, t.top(&near, p, up, 10.0).0);
                // the brute list has the ground storey only, so the search may find more, never less
                met += (b > 0.0) as u32;
                missed += (b > a + 1e-6) as u32;
            }
        }
        assert!(met > 500 && missed == 0, "{missed} of {met} blocks above a point at a tile edge were not found");
    }

    /// What lies over a point is found out to the last corner of a block.
    #[test]
    fn a_point_under_a_corner_is_covered() {
        let t = flat();
        let (mut met, mut missed) = (0, 0);
        for kind in 0..ARCHETYPES {
            let b = Block { centre: DVec3::ZERO, axes: DMat3::IDENTITY, half: DVec3::new(1.0, 0.97, 0.85), kind: kind as u16, lith: 2, seed: 0, age: 0.0 };
            // rock only (the corners are those of a coarser mesh, which can stand out of it)
            for c in t.corners[kind].iter().map(|c| *c * b.half * 0.95).filter(|c| t.planes[kind].iter().all(|p| p.0.dot(*c / b.half) < p.1)) {
                met += 1;
                missed += (t.top(&[b], c - DVec3::Z * 3.0, DVec3::Z, 10.0).0 == 0.0) as u32;
            }
        }
        assert!(met > 500 && missed == 0, "{missed} of {met} corners are not there for the stones around them");
    }

    /// Stones are set down on the underside they are drawn with (near the camera: detail level 1),
    /// not on that of a coarser mesh, which reaches lower.
    #[test]
    fn stones_are_set_down_on_the_drawn_underside() {
        let t = flat();
        let gap: Vec<f64> = (0..ARCHETYPES)
            .map(|k| {
                let z: Vec<f64> = crate::block_shape::mesh(k, 1).iter().map(|v| v.p[2] as f64).collect();
                let (lo, hi) = z.iter().fold((0.0, 0.0), |(a, b): (f64, f64), &z| (a.min(z), b.max(z)));
                (lo - t.corners[k].iter().map(|c| c.z).fold(0.0, f64::min)) / (hi - lo)
            })
            .collect();
        let (mean, most) = (gap.iter().sum::<f64>() / gap.len() as f64, gap.iter().fold(0.0, |a: f64, &b| a.max(b)));
        eprintln!("drawn underside above the assumed one, share of the height: mean {mean:.3} most {most:.3}");
        assert!(most < 0.06, "a stone on another is sunk by 0.06 of its height; its underside is {most:.3} higher than assumed (mean {mean:.3})");
    }

    /// At the rim of a cube face every address stays on the face.
    #[test]
    fn tiles_at_the_rim_of_a_face() {
        let t = flat();
        for c in 0..CLASSES as u8 {
            let last = (1u32 << tile_level(c)) - 1;
            for (i, j) in [(0, last / 2), (last, last / 2), (last / 2, 0), (last / 2, last), (0, 0), (last, last)] {
                assert!(t.tile((c, 1, i, j)).iter().all(|b| (b.centre.length() - 6.37e6).abs() < 3e4));
            }
        }
    }

    /// Stones rest on the surface that is drawn: near the camera that is level 28 or finer. Needs
    /// the terrain pages.
    #[test]
    fn stones_rest_on_the_drawn_surface() {
        let Ok(t) = stw_terrain::Terrain::open_default() else {
            eprintln!("no terrain pages: skipped");
            return;
        };
        // height error over the smallest b axis: talus under Twin Peaks, then the Olympus summit
        // with its level-24 pages, where the ground holds blocks
        for (lat, lon) in [(40.6050f64, -111.7215f64), (40.6576, -111.773)] {
            let k = stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32).0;
            let off: Vec<(u8, f64, f64)> = (0..CLASSES as u8)
                .map(|c| {
                    let mut e: Vec<f64> = (0..10_000u64)
                        .filter_map(|n| {
                            let (i, j) = (k.i as u64 + 977 * (n % 100), k.j as u64 + 1231 * (n / 100));
                            let h = |l: u8| t.height_at_key(k.face, i, j, glam::DVec2::ZERO, l);
                            let (h0, n0) = h(rest_level(c));
                            (n0.dot(finest_to_normal(k.face, i, j)) > 0.74).then(|| (h0 - h(29).0).abs() / class_size(c))
                        })
                        .collect();
                    e.sort_by(f64::total_cmp);
                    (c, e[e.len() / 2], e[e.len() * 99 / 100])
                })
                .collect();
            eprintln!("rest level, {lat}: class, median, p99 {off:.3?}");
            // blocks are sunk by 0.06 to 0.20 of their height at least
            assert!(off.iter().all(|o| o.2 < 0.20), "{lat}: class, median and p99 height error over its smallest b axis: {off:.3?}");
        }
    }
}
