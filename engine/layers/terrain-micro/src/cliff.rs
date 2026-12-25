//! Steep rock as fracture-bounded blocks (ADR 0127): pure functions of planet-lattice addresses,
//! the terrain and the rock field.
//!
//! A height field cannot hold an overhang and stretches on a wall. Here a wall is what geology says
//! it is: the blocks between three sets of joints. Two sets of joints and the beds split space,
//! coarse to fine, into blocks that fill it exactly: geology's joint network (`blocks.rs`), the one
//! the rock material draws, so a wall's edges and the clefts in the surface are the same joints. A block is there when its middle lies under the terrain raised by a hashed
//! amount for each block it is part of. So whole masses stand proud or are missing, and ledges,
//! roofs, corners, chimneys and open cracks are the outline of what is left.
//!
//! The terrain stays underneath and closes every gap. On gentle or covered ground the raise turns
//! negative, so blocks sink out of sight and only walls and ribs show them.

use std::sync::Arc;

use glam::{DMat3, DVec2, DVec3, IVec3, Vec3};
use stw_geology::blocks::{Block, Network, pages_hold_blocks};
use stw_geology::joints::opening;
use stw_planet_shape::{cell_metrics, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, CellKey};
use stw_procgen_core::noise::pcg3d;

use crate::talus::{GroundFn, RockFn};

/// Level of a tile (about 19 m) and of its height samples (about 1.2 m).
pub const TILE_LEVEL: u32 = 19;
const GRID: u32 = 23;
const N: i64 = 1 << (GRID - TILE_LEVEL);
/// Samples kept past the tile's edge.
const B: i64 = 6;
const W: i64 = N + 2 * B + 1;
/// Highest raise of the rock over the terrain (m).
pub const RISE_MAX: f64 = 2.6;

/// (face, i, j) at [`TILE_LEVEL`].
pub type CliffKey = (u8, u32, u32);

/// Widest opening (m) per level and joint set.
const WIDTH: [[f64; 3]; 4] = [[1.2, 0.8, 0.4], [0.60, 0.40, 0.20], [0.22, 0.16, 0.08], [0.06, 0.05, 0.03]];
/// How far a block of each level may stand proud of, or behind, its neighbours (m).
const JUMP: [f64; 4] = [0.0, 1.6, 1.4, 0.6];

/// One block in the joint frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Rock {
    /// Where its middle lies (2^-9 m units) and its half size (m).
    pub mid: IVec3,
    pub half: Vec3,
    /// Joints lean and bend, so the block is no box in the ground: a grid of points across it (how
    /// many along each axis, ends included) and where each lies from the middle (m), x fastest.
    pub grid: [u8; 3],
    pub node: Vec<Vec3>,
    /// From each drawn face to the middle of its joint (m): half the opening, per axis below and above.
    pub gap: [[f32; 2]; 3],
    /// Faces (bit 2 axis + upper) that are no joint: a long block is drawn in pieces, and nothing
    /// shows where they meet.
    pub seam: u8,
    pub seed: u32,
    /// Outward surface normal (joint frame) and the middle's height over the terrain along it (m).
    pub n: Vec3,
    pub s: f32,
    /// The raise here (m): what lies at this height is the outer face.
    pub rise: f32,
    /// The weathered face the block ends at: unit normal and distance from the middle (m), in the
    /// block's own square axes, as `half` is.
    pub cut: Vec3,
    pub cut_at: f32,
    pub level: u8,
}

/// Steps of a stored node, per metre, and the most nodes a block has (cliff.slang).
const NODE: f32 = 2048.0;
const NODES: usize = 66;
/// Longest piece of a block (m), and the largest block that has one weathered face.
const PIECE: f64 = 2.4;
const MASS: f64 = 5.0;

impl Rock {
    /// Where the point `loc` (m from the middle along the block's square axes) lies in the ground:
    /// the CPU twin of cliff.slang `ground`.
    pub fn ground(&self, loc: Vec3) -> DVec3 {
        let last = Vec3::from_array(self.grid.map(|g| (g - 1) as f32));
        let t = (0.5 + 0.5 * loc / self.half) * last;
        let c = t.floor().clamp(Vec3::ZERO, last - 1.0);
        let (t, c) = (t - c, c.to_array().map(|x| x as usize));
        let g = self.grid.map(|g| g as usize);
        let w = |a: f32, up: usize| if up == 1 { a } else { 1.0 - a };
        let p: Vec3 = (0..8)
            .map(|k| {
                let up = [k & 1, k >> 1 & 1, k >> 2];
                self.node[c[0] + up[0] + g[0] * (c[1] + up[1] + g[1] * (c[2] + up[2]))] * (w(t.x, up[0]) * w(t.y, up[1]) * w(t.z, up[2]))
            })
            .sum();
        self.mid.as_dvec3() / 512.0 + p.as_dvec3()
    }

    /// The grid as cliff.slang reads it: its counts, then signed 16 bit numbers, x y z of each node.
    pub fn packed(&self) -> [u32; 100] {
        let mut out = [0; 100];
        out[0] = self.grid[0] as u32 | (self.grid[1] as u32) << 8 | (self.grid[2] as u32) << 16 | (self.seam as u32) << 24;
        for (k, x) in self.node.iter().flat_map(|c| c.to_array()).enumerate() {
            out[1 + k / 2] |= ((x * NODE) as i32 as u32 & 0xffff) << (16 * (k & 1));
        }
        out
    }
}

fn u01(h: u32) -> f64 {
    h as f64 / 4_294_967_296.0
}
fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The terrain around a tile in the joint frame, sampled once.
struct Patch {
    origin: DVec3,
    /// Columns: metres per sample step along i, along j, and one metre up.
    inv: DMat3,
    up: DVec3,
    h: Vec<f64>,
    /// Upward share of the smoothed normal, that normal, and the wall weight.
    n: Vec<DVec3>,
    wall: Vec<f64>,
    lo: f64,
    hi: f64,
}

struct Here {
    s: f64,
    n: DVec3,
    wall: f64,
    /// Sample coordinates, 0..N inside the tile.
    at: DVec2,
}

impl Patch {
    fn at(&self, p: DVec3) -> Here {
        let q = self.inv * (p - self.origin);
        let c = |x: f64| (x + B as f64).clamp(0.0, (W - 1) as f64 - 1e-6);
        let (x, y) = (c(q.x), c(q.y));
        let (a, b) = (x as usize, y as usize);
        let (tx, ty) = (x - a as f64, y - b as f64);
        let k = b * W as usize + a;
        let w = [(k, (1.0 - tx) * (1.0 - ty)), (k + 1, tx * (1.0 - ty)), (k + W as usize, (1.0 - tx) * ty), (k + W as usize + 1, tx * ty)];
        let h: f64 = w.iter().map(|&(k, w)| self.h[k] * w).sum();
        let n = w.iter().map(|&(k, w)| self.n[k] * w).sum::<DVec3>().normalize();
        let wall = w.iter().map(|&(k, w)| self.wall[k] * w).sum();
        Here { s: (q.z - h) * n.dot(self.up), n, wall, at: DVec2::new(q.x, q.y) }
    }
}

/// A block of the walk.
#[derive(Clone, Copy)]
struct Cell {
    b: Block,
    /// Sum of the hashed jumps of the blocks it is part of (m).
    jump: f64,
    /// The face of the 6 to 9 m block it is part of: a point and the outward normal, and that
    /// block's hash.
    face: (DVec3, DVec3, u32),
}

/// How far the joints of the levels below can still move a block of each level, and how rough
/// its place is (m).
const LOOSE: [DVec3; 3] = [DVec3::new(18.0, 29.0, 10.0), DVec3::new(7.0, 9.0, 5.0), DVec3::new(2.0, 2.4, 1.6)];

pub struct Cliffs {
    ground: GroundFn,
    rock: RockFn,
    net: Network,
    /// How far blocks of each level stand out ([`JUMP`]).
    jump: [f64; 4],
}

impl Cliffs {
    pub fn new(ground: GroundFn, rock: RockFn) -> Self {
        Cliffs { ground, rock, net: Network::new(), jump: if pages_hold_blocks() { [0.0, 0.0, JUMP[2], JUMP[3]] } else { JUMP } }
    }

    pub fn anchor(&self) -> DVec3 {
        self.net.anchor()
    }

    /// Unit normals of the dip joints, strike joints and beds (ECEF): the axes of every [`Rock`].
    pub fn axes(&self) -> [DVec3; 3] {
        self.net.axes()
    }

    fn joint(&self, v: DVec3) -> DVec3 {
        DVec3::from_array(self.net.axes().map(|a| a.dot(v)))
    }

    /// How much of a wall the ground is here: 0 on slopes that hold soil, 1 on bedrock steeper
    /// than about 50 deg.
    pub fn wall(cos: f64, share: f64, lith: u8) -> f64 {
        // the joints were measured on the quartzite of Mount Olympus; other rock keeps the terrain's look
        if lith != 2 {
            return 0.0;
        }
        ramp(0.82, 0.70, cos) * ramp(0.0, 0.12, share + 0.5 * ramp(0.70, 0.5, cos))
    }

    /// Steepness (upward share of the normal over about 10 m) and ground of a tile's middle.
    pub fn tile_place(&self, key: CliffKey) -> (DVec3, f64, f64) {
        let s = 1u64 << (32 - TILE_LEVEL);
        let (i, j) = (key.1 as u64 * s + s / 2, key.2 as u64 * s + s / 2);
        let (h, n) = (self.ground)(key.0, i, j, 20);
        let (la, lo) = geodetic_from_normal(finest_to_normal(key.0, i, j));
        (geodetic_to_ecef(la, lo, h), n.dot(finest_to_normal(key.0, i, j)), (self.rock)(key.0, i, j).0)
    }

    fn patch(&self, key: CliffKey) -> Option<Patch> {
        let (face, ti, tj) = key;
        let s = 1i64 << (32 - GRID);
        let base = |t: u32| (t as i64) << (32 - TILE_LEVEL);
        let (i0, j0) = (base(ti), base(tj));
        if i0 < B * s || j0 < B * s || i0 + (N + B + 1) * s >= 1 << 32 || j0 + (N + B + 1) * s >= 1 << 32 {
            return None;
        }
        let up_e = finest_to_normal(face, i0 as u64, j0 as u64);
        let place = |i: i64, j: i64| {
            let (la, lo) = geodetic_from_normal(finest_to_normal(face, i as u64, j as u64));
            geodetic_to_ecef(la, lo, 0.0)
        };
        let o = place(i0, j0);
        let (di, dj) = ((place(i0 + N * s, j0) - o) / N as f64, (place(i0, j0 + N * s) - o) / N as f64);
        let (mut h, mut rock) = (Vec::with_capacity((W * W) as usize), Vec::with_capacity((W * W) as usize));
        for y in -B..=N + B {
            for x in -B..=N + B {
                let (i, j) = ((i0 + x * s) as u64, (j0 + y * s) as u64);
                h.push((self.ground)(face, i, j, GRID as u8).0);
                rock.push((self.rock)(face, i, j));
            }
        }
        let up = self.joint(up_e);
        let (ji, jj) = (self.joint(di), self.joint(dj));
        let mut p = Patch {
            origin: self.joint(o - self.anchor()),
            inv: DMat3::from_cols(ji, jj, up).inverse(),
            up,
            n: Vec::with_capacity(h.len()),
            wall: Vec::with_capacity(h.len()),
            lo: f64::MAX,
            hi: f64::MIN,
            h,
        };
        let get = |x: i64, y: i64| p.h[(y.clamp(0, W - 1) * W + x.clamp(0, W - 1)) as usize];
        let mut any = 0.0f64;
        for y in 0..W {
            for x in 0..W {
                // over about 5 m: the wall's lie, not the lie of each stone
                let slope = |a: (i64, i64), b: (i64, i64)| (get(b.0, b.1) - get(a.0, a.1)) / ((b.0 - a.0) + (b.1 - a.1)) as f64;
                let d = |r: i64| (slope(((x - r).max(0), y), ((x + r).min(W - 1), y)), slope((x, (y - r).max(0)), (x, (y + r).min(W - 1))));
                let (a, b) = (d(1), d(2));
                let (gx, gy) = (0.35 * a.0 + 0.65 * b.0, 0.35 * a.1 + 0.65 * b.1);
                let n = (ji + up * gx).cross(jj + up * gy).normalize();
                let (f, l) = rock[(y * W + x) as usize];
                let wall = Self::wall(n.dot(up), f, l);
                if (B - 2..=N + B + 2).contains(&x) && (B - 2..=N + B + 2).contains(&y) {
                    any = any.max(wall);
                }
                p.n.push(n);
                p.wall.push(wall);
            }
        }
        for y in B - 3..=N + B + 3 {
            for x in B - 3..=N + B + 3 {
                p.lo = p.lo.min(p.h[(y * W + x) as usize]);
                p.hi = p.hi.max(p.h[(y * W + x) as usize]);
            }
        }
        (any > 0.05).then_some(p)
    }

    /// Share of a level's jump, -0.5 to 0.5: most blocks are nearly flush, a few stand out or lie back.
    fn jump_share(u: f64) -> f64 {
        let x = 2.0 * u - 1.0;
        0.5 * x * x.abs()
    }

    /// Raise of the terrain at a block (m): negative where the ground is no wall.
    fn rise(wall: f64, jump: f64) -> f64 {
        let full = (1.2 + jump).clamp(-0.3, RISE_MAX);
        full * wall - 1.6 * (1.0 - wall)
    }

    /// The face a 6 to 9 m block weathers back to: near the lie of the wall, and on one of the
    /// joint planes where one lies close to it.
    fn face(c: &Cell, q: DVec3, here: &Here, rise: f64) -> (DVec3, DVec3, u32) {
        let (a, b) = (pcg3d([c.b.h[0], c.b.h[2], 0x78]).map(u01), pcg3d([c.b.h[1], c.b.h[2], 0x7b]).map(u01));
        let mut w = (here.n + 0.55 * (DVec3::from_array(a) - 0.5)).normalize();
        let m = here.n.abs();
        let k = if m.x > m.y.max(m.z) { 0 } else if m.y > m.z { 1 } else { 2 };
        if m[k] > 0.78 && b[0] < 0.65 {
            let mut e = DVec3::ZERO;
            e[k] = here.n[k].signum();
            w = (e + 0.10 * (DVec3::from_array(a) - 0.5)).normalize();
        }
        (q + here.n * (rise - here.s + 0.5 * (b[1] - 0.5)), w, c.b.h[0])
    }

    /// The blocks whose middle lies in the tile.
    pub fn tile(&self, key: CliffKey) -> Vec<Rock> {
        let Some(p) = self.patch(key) else { return Vec::new() };
        // the tile's prism in the joint frame
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        let fwd = p.inv.inverse();
        for k in 0..8 {
            let c = |b: i32, a: f64, z: f64| if k & b != 0 { z } else { a };
            let q = p.origin + fwd * DVec3::new(c(1, -1.0, N as f64 + 1.0), c(2, -1.0, N as f64 + 1.0), c(4, p.lo - 5.0, p.hi + 5.0));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        let mut out = Vec::new();
        self.net.roots(lo, hi, &mut |b| self.walk(&p, Cell { b, jump: 0.0, face: (DVec3::ZERO, DVec3::ZERO, 0) }, lo, hi, &mut out));
        out.sort_by_key(|r| (r.mid.z, r.mid.y, r.mid.x, r.seed));
        out
    }

    /// Where a block's middle lies, and a grid of points across it.
    fn placed(&self, b: &Block, mid: DVec3, half: DVec3, grid: [u8; 3]) -> (DVec3, Vec<DVec3>) {
        let q = self.net.place(b, mid, mid);
        let mut at = Vec::with_capacity(NODES);
        for z in 0..grid[2] {
            for y in 0..grid[1] {
                for x in 0..grid[0] {
                    let t = DVec3::from_array(std::array::from_fn(|a| 2.0 * [x, y, z][a] as f64 / (grid[a] - 1) as f64 - 1.0)) * half;
                    // start from the neighbour before
                    let near = at.last().filter(|_| x > 0).map_or(q + t, |p| *p + DVec3::X * 2.0 * half.x / (grid[0] - 1) as f64);
                    at.push(self.net.place(b, mid + t, near));
                }
            }
        }
        (q, at)
    }

    fn here(p: &Patch, q: DVec3) -> Here {
        let mut here = p.at(q);
        // over a crest or beside a rib the ground is farther than its slope says
        here.s += 2.5 * p.at(q - here.n * here.s).s.max(0.0);
        here
    }

    /// Piece `k` of `n` of a block of the last level, if the wall shows it.
    #[allow(clippy::too_many_arguments)]
    fn piece(&self, p: &Patch, c: &Cell, n: DVec3, k: DVec3, lo: DVec3, hi: DVec3, out: &mut Vec<Rock>) {
        let half = c.b.half() / n;
        let mid = c.b.mid() + (2.0 * k + 1.0 - n) * half;
        let near = self.net.rough(&c.b, &[mid])[0];
        if near.cmplt(lo - 1.5).any() || near.cmpgt(hi + 1.5).any() || p.at(near).s.abs() > half.length() + 5.0 {
            return;
        }
        let q = self.net.place(&c.b, mid, near);
        if q.cmplt(lo).any() || q.cmpgt(hi).any() {
            return;
        }
        let here = Self::here(p, q);
        let inside = here.at.x >= 0.0 && here.at.y >= 0.0 && here.at.x < N as f64 && here.at.y < N as f64;
        let ext = half.dot(here.n.abs());
        if !inside || here.s - ext > RISE_MAX || here.s + ext < -0.1 {
            return;
        }
        let rise = Self::rise(here.wall, c.jump);
        // a long block lies on rock along its whole length, or it is a plank in the air
        let a = if half.x > half.y.max(half.z) { 0 } else if half.y > half.z { 1 } else { 2 };
        let ends = half[a] < 1.2 || [-0.85, 0.85].iter().all(|t| {
            let mut e = DVec3::ZERO;
            e[a] = t * half[a];
            let end = p.at(q + e);
            end.s < 0.6 * (ext - half[a] * here.n[a].abs()) + 0.3 && end.wall > 0.35
        });
        // and does not stick up over a crest
        if !ends || p.at(q + p.up * 0.8 * half.dot(p.up.abs())).s >= 0.6 * ext + 1.2 {
            return;
        }
        let own = pcg3d([c.b.h[0], c.b.h[1], 0x79]).map(u01);
        // most blocks end at the face they share, some a little behind it, and a few keep the
        // corner between their joints
        let (on, w, of) = c.face;
        let mass = w == DVec3::ZERO;
        let (on, w) = if mass { (q + here.n * (rise - here.s), here.n) } else { (on, w) };
        let mut at = (on - q).dot(w).min(rise - here.s + 0.7) - if own[0] < 0.30 { 0.45 * own[1] } else { 0.03 * own[1] };
        if !mass && own[0] > 0.86 && here.s + 0.2 * ext < rise {
            at = 1e3;
        }
        // what is left of it, along the face's normal
        let reach = 0.6 * (half * w).dot(w) / w.abs().max_element();
        if at <= 0.06 - reach {
            return;
        }
        // half of each joint's opening is taken off
        let seam: [[bool; 2]; 3] = std::array::from_fn(|a| [k[a] > 0.0, k[a] + 1.0 < n[a]]);
        let gap: [[f64; 2]; 3] = std::array::from_fn(|a| {
            std::array::from_fn(|s| {
                let j = c.b.joints[a][s];
                if seam[a][s] { 0.0 } else { (0.5 * WIDTH[j.level][a] * opening(j.word, 1.0) as f64).min(0.3 * half[a]) }
            })
        });
        let off = DVec3::from_array(gap.map(|g| 0.5 * (g[0] - g[1])));
        let left = half - DVec3::from_array(gap.map(|g| 0.5 * (g[0] + g[1])));
        // nodes where they are farthest apart, down to a third of a metre
        let mut grid = [2u8; 3];
        loop {
            let step: [f64; 3] = std::array::from_fn(|a| 2.0 * left[a] / (grid[a] - 1) as f64);
            let a = (0..3).fold(0, |m, a| if step[a] > step[m] { a } else { m });
            let mut more = grid;
            more[a] += 1;
            if step[a] < 0.34 || more.iter().map(|g| *g as usize).product::<usize>() > NODES {
                break;
            }
            grid = more;
        }
        let at0 = mid + off;
        let (m, node) = self.placed(&c.b, at0, left, grid);
        // the face, seen from the block's own square axes
        let e: [DVec3; 3] = std::array::from_fn(|a| {
            let mut t = DVec3::ZERO;
            t[a] = 0.5 * left[a];
            (self.net.place(&c.b, at0 + t, m + t) - self.net.place(&c.b, at0 - t, m - t)) / left[a]
        });
        let cut = DVec3::from_array(e.map(|e| e.dot(w)));
        let mid = (m * 512.0).round();
        // the stone: mostly the big block's, sometimes its own (cliff.slang tone)
        let tone = if own[2] < 0.8 { u01(pcg3d([of, 0, 0x7a])[0]) } else { 5.0 * (own[2] - 0.8) };
        out.push(Rock {
            mid: mid.as_ivec3(),
            half: left.as_vec3(),
            grid,
            node: node.iter().map(|x| ((*x - mid / 512.0).as_vec3() * NODE).round().clamp(Vec3::splat(-32767.0), Vec3::splat(32767.0)) / NODE).collect(),
            gap: gap.map(|g| g.map(|g| g as f32)),
            seam: (0..6).map(|b| (seam[b / 2][b % 2] as u8) << b).sum(),
            seed: c.b.h[0] & !7 | (tone * 6.999) as u32,
            n: here.n.as_vec3(),
            s: here.s as f32,
            rise: rise as f32,
            cut: cut.normalize().as_vec3(),
            cut_at: (at / cut.length()) as f32,
            level: c.b.level as u8,
        });
    }

    fn walk(&self, p: &Patch, mut c: Cell, lo: DVec3, hi: DVec3, out: &mut Vec<Rock>) {
        let half = c.b.half();
        // the levels of the old numbering: 1 below the roots
        let l = c.b.level + 1;
        if l < 4 {
            let at = self.net.rough(&c.b, &std::array::from_fn::<_, 8, _>(|k| c.b.mid() + (DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64) * 2.0 - 1.0) * half));
            let (a, b) = at.iter().fold((DVec3::MAX, DVec3::MIN), |r, x| (r.0.min(*x), r.1.max(*x)));
            if (b + LOOSE[c.b.level]).cmplt(lo).any() || (a - LOOSE[c.b.level]).cmpgt(hi).any() {
                return;
            }
        }
        if l == 3 {
            c.face = (DVec3::ZERO, DVec3::ZERO, c.b.h[0]);
            // far inside the mountain, or in the air
            let (s, r) = (p.at(self.net.rough(&c.b, &[c.b.mid()])[0]).s, half.length() + 5.0);
            if s > r || s < -r {
                return;
            }
            // a greater mass follows the ground, piece by piece
            if half.max_element() < MASS {
                let q = self.net.place(&c.b, c.b.mid(), c.b.mid());
                let here = Self::here(p, q);
                let ext = half.dot(here.n.abs());
                // slack: the ground is not flat across a big block; and one of 6 to 9 m that is not
                // well rooted in the ground would hang in the air
                if here.s - ext > RISE_MAX + 3.5 || here.s + ext < -3.6 || here.s > 0.5 * ext + 0.2 {
                    return;
                }
                c.face = Self::face(&c, q, &here, Self::rise(here.wall, c.jump));
            }
        }
        if l == 4 {
            let n = (half * 2.0 / PIECE).ceil().max(DVec3::ONE);
            for z in 0..n.z as u32 {
                for y in 0..n.y as u32 {
                    for x in 0..n.x as u32 {
                        self.piece(p, &c, n, DVec3::new(x as f64, y as f64, z as f64), lo, hi, out);
                    }
                }
            }
            return;
        }
        c.b.split(&mut |b| {
            let share = Self::jump_share(u01(pcg3d([b.h[0], b.h[1], 0x77])[0]));
            self.walk(p, Cell { b, jump: c.jump + self.jump[b.level] * share, face: c.face }, lo, hi, out);
        });
    }
}

/// Rough extent of a tile (m): half its diagonal on a 60 deg slope, plus the raise.
pub fn tile_radius(key: CliffKey) -> f64 {
    let (ds, dt, _) = cell_metrics(CellKey::new(key.0, TILE_LEVEL as u8, key.1, key.2));
    1.6 * 0.75 * ds.max(dt) + 6.0
}

pub type Shared = Arc<Cliffs>;

#[cfg(test)]
mod tests {
    use super::*;

    /// The network's anchor (geodetic degrees, m).
    const ANCHOR: (f64, f64, f64) = (40.6566, -111.7712, 2800.0);

    fn slope(deg: f64) -> Cliffs {
        // a plane through the anchor, falling west
        let o = Network::new().anchor();
        let (la, lo) = (ANCHOR.0.to_radians(), ANCHOR.1.to_radians());
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let up = DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let n = (up * deg.to_radians().cos() - east * deg.to_radians().sin()).normalize();
        Cliffs::new(
            Arc::new(move |f, i, j, _| {
                let (la, lo) = geodetic_from_normal(finest_to_normal(f, i, j));
                let x = (geodetic_to_ecef(la, lo, ANCHOR.2) - o).dot(east);
                (ANCHOR.2 + x * deg.to_radians().tan(), n)
            }),
            Arc::new(|_, _, _| (0.8, 2)),
        )
    }

    fn key() -> CliffKey {
        let o = Network::new().anchor();
        let up = DVec3::new(o.x, o.y, o.z * 1.006_739_50).normalize();
        let k = stw_planet_shape::normal_to_key(up, TILE_LEVEL as u8).0;
        (k.face, k.i, k.j)
    }

    #[test]
    fn wall_is_covered_by_its_own_blocks() {
        let c = slope(65.0);
        let r = c.tile(key());
        assert!(r.len() > 60, "{} blocks", r.len());
        // every block's inside is that block for the surface too, so no two overlap
        let id = |q: DVec3| c.net.at(q, DVec3::Z, 1e-3).id.map(|h| h & !7);
        for (k, a) in r.iter().enumerate() {
            for j in 0..4 {
                let t = Vec3::from_array(pcg3d([k as u32, j, 5]).map(|x| u01(x) as f32 * 1.8 - 0.9));
                assert_eq!(id(a.ground(t * a.half))[a.level as usize], a.seed & !7, "{a:?} at {t}");
            }
        }
        // most of the wall's surface lies inside a block
        let p = c.patch(key()).unwrap();
        let fwd = p.inv.inverse();
        let (mut hit, mut all) = (0, 0);
        for y in 0..60 {
            for x in 0..60 {
                let (gx, gy) = (1.0 + x as f64 * 14.0 / 60.0, 1.0 + y as f64 * 14.0 / 60.0);
                let k = ((gy as i64 + B) * W + gx as i64 + B) as usize;
                let here = id(p.origin + fwd * DVec3::new(gx.floor(), gy.floor(), p.h[k]));
                all += 1;
                hit += r.iter().any(|b| b.seed & !7 == here[b.level as usize]) as u32;
            }
        }
        let f = hit as f64 / all as f64;
        println!("{} blocks, cover {f:.3}", r.len());
        assert!(f > 0.6, "cover {f}");
    }

    #[test]
    fn gentle_ground_has_none() {
        assert!(slope(25.0).tile(key()).is_empty());
    }

    #[test]
    fn deterministic() {
        assert_eq!(slope(60.0).tile(key()), slope(60.0).tile(key()));
    }
}
