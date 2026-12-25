//! Steep rock as fracture-bounded blocks (ADR 0127): pure functions of planet-lattice addresses,
//! the terrain and the rock field.
//!
//! A height field cannot hold an overhang and stretches on a wall. Here a wall is what geology says
//! it is: the blocks between three sets of joints. Two sets of joints and the beds split space,
//! coarse to fine, into boxes that fill it exactly (the integer walk of scout-fracture's joint
//! network, `geology/src/joints.rs`, with the same hashes, so geometry and drawn cracks can share
//! one set of planes). A block is there when its middle lies under the terrain raised by a hashed
//! amount for each block it is part of. So whole masses stand proud or are missing, and ledges,
//! roofs, corners, chimneys and open cracks are the outline of what is left.
//!
//! The terrain stays underneath and closes every gap. On gentle or covered ground the raise turns
//! negative, so blocks sink out of sight and only walls and ribs show them.

use std::sync::Arc;

use glam::{DMat3, DVec2, DVec3, IVec3, Vec3};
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

/// Nominal spacing (m) per level and joint set, and widest opening (m): joints.rs `TABLE`.
const SPACING: [[f64; 3]; 4] = [[64.0, 128.0, 32.0], [20.0, 40.0, 8.0], [6.0, 9.0, 2.5], [1.6, 2.4, 0.7]];
const WIDTH: [[f64; 3]; 4] = [[1.2, 0.8, 0.4], [0.60, 0.40, 0.20], [0.22, 0.16, 0.08], [0.06, 0.05, 0.03]];
/// How far a block of each level may stand proud of, or behind, its neighbours (m).
const JUMP: [f64; 4] = [0.0, 1.6, 1.4, 0.6];

/// Anchor of the joint frame and bed attitude (dip, dip azimuth): geology's anchor and the
/// measured beds of the Mount Olympus quartzite (scout-fracture: 1 m lidar facets 52.7 toward
/// 340.1; UGS M-285DM averages 48.4 toward 338.0).
const ANCHOR: (f64, f64, f64) = (40.6566, -111.7712, 2800.0);
const BED: (f64, f64) = (52.7, 340.1);

/// Joint frame: anchor (ECEF) and unit normals of the dip joints, strike joints and beds (rows).
pub fn frame() -> (DVec3, [DVec3; 3]) {
    let (la, lo) = (ANCHOR.0.to_radians(), ANCHOR.1.to_radians());
    let up = DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
    let north = up.cross(east);
    let (dip, az) = (BED.0.to_radians(), BED.1.to_radians());
    let toward = east * az.sin() + north * az.cos();
    let bed = up * dip.cos() + toward * dip.sin();
    let along = up.cross(toward).normalize();
    (geodetic_to_ecef(la, lo, ANCHOR.2), [along, bed.cross(along), bed])
}

/// One block in the joint frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rock {
    /// Middle (2^-9 m units) and half size (m), before the bend.
    pub mid: IVec3,
    pub half: Vec3,
    pub seed: u32,
    /// Outward surface normal (joint frame) and the middle's height over the terrain along it (m).
    pub n: Vec3,
    pub s: f32,
    /// The raise here (m): what lies at this height is the outer face.
    pub rise: f32,
    /// The weathered face the block ends at: unit normal and distance from the middle (m).
    pub cut: Vec3,
    pub cut_at: f32,
    /// How far the joints of its mass stand off square: dip joints along the strike joints' normal
    /// and along the beds' normal, strike joints along the dip joints' normal.
    pub skew: Vec3,
    pub level: u8,
}

fn u01(h: u32) -> f64 {
    h as f64 / 4_294_967_296.0
}
fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Vector value noise in [-1, 1] on cells of 2^w units of 2^-8 m (cliff.slang `vnoise3`).
fn vnoise3(p: DVec3, w: u32, salt: u32) -> DVec3 {
    let u = p * 256.0;
    let f = u.floor();
    let (c, size) = (f.as_ivec3(), (1u32 << w) as f64);
    let cell = c >> w as i32;
    let t = ((c & ((1 << w) - 1)).as_dvec3() + (u - f)) / size;
    let t = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let mut out = DVec3::ZERO;
    for k in 0..8 {
        let o = IVec3::new(k & 1, (k >> 1) & 1, k >> 2);
        let h = pcg3d([(cell.x + o.x) as u32 ^ salt, (cell.y + o.y) as u32, (cell.z + o.z) as u32]);
        let wt = |a: f64, o: i32| if o == 1 { a } else { 1.0 - a };
        let g = wt(t.x, o.x) * wt(t.y, o.y) * wt(t.z, o.z);
        out += DVec3::new((h[0] >> 8) as f64, (h[1] >> 8) as f64, (h[2] >> 8) as f64) * (g / 8_388_608.0);
    }
    out - DVec3::ONE
}

/// The planes are not flat: how far a point at `p` (m, joint frame) is bent (cliff.slang `bend`).
pub fn bend(p: DVec3) -> DVec3 {
    vnoise3(p, 13, 0x71) * 1.7 + vnoise3(p, 11, 0x72) * 0.60 + vnoise3(p, 9, 0x79) * 0.07
}

/// Opening of a joint as a share of the widest: joints.rs `opening` without the pinch.
fn opening(word: u32) -> f64 {
    let u = ((word >> 12) & 0xfff) as f64 / 4096.0;
    let x = 1.0 - u * (1.0 - 0.035_897);
    1.0 / (64.0 * x * x.sqrt().sqrt())
}
fn jitter(word: u32) -> i64 {
    (((word >> 24) * 154) >> 8) as i64 - 76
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

/// A box of the walk, 2^-12 m units, with half of each joint's opening taken off (m).
#[derive(Clone, Copy)]
struct Cell {
    lo: [i64; 3],
    hi: [i64; 3],
    gap: [[f64; 2]; 3],
    h: [u32; 3],
    /// Sum of the hashed jumps of the blocks it is part of (m).
    jump: f64,
    /// The face of the 6 to 9 m block it is part of: a point and the outward normal, and that
    /// block's hash.
    face: (DVec3, DVec3, u32),
}

impl Cell {
    fn mid(&self) -> DVec3 {
        DVec3::from_array(std::array::from_fn(|a| (self.lo[a] + self.hi[a]) as f64 / 8192.0))
    }
    fn half(&self) -> DVec3 {
        DVec3::from_array(std::array::from_fn(|a| (self.hi[a] - self.lo[a]) as f64 / 8192.0))
    }
}

pub struct Cliffs {
    ground: GroundFn,
    rock: RockFn,
    anchor: DVec3,
    axes: [DVec3; 3],
}

impl Cliffs {
    pub fn new(ground: GroundFn, rock: RockFn) -> Self {
        let (anchor, axes) = frame();
        Cliffs { ground, rock, anchor, axes }
    }

    pub fn anchor(&self) -> DVec3 {
        self.anchor
    }

    fn joint(&self, v: DVec3) -> DVec3 {
        DVec3::new(self.axes[0].dot(v), self.axes[1].dot(v), self.axes[2].dot(v))
    }

    /// How much of a wall the ground is here: 0 on slopes that hold soil, 1 on bedrock steeper
    /// than about 50 deg.
    pub fn wall(cos: f64, share: f64, lith: u8) -> f64 {
        if lith < 2 {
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
            origin: self.joint(o - self.anchor),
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
        let full = (0.85 + jump).clamp(-0.3, RISE_MAX);
        full * wall - 1.6 * (1.0 - wall)
    }

    /// The face a 6 to 9 m block weathers back to: near the lie of the wall, and on one of the
    /// joint planes where one lies close to it.
    fn face(c: &Cell, q: DVec3, here: &Here, rise: f64) -> (DVec3, DVec3, u32) {
        let (a, b) = (pcg3d([c.h[0], c.h[2], 0x78]).map(u01), pcg3d([c.h[1], c.h[2], 0x7b]).map(u01));
        let mut w = (here.n + 0.55 * (DVec3::from_array(a) - 0.5)).normalize();
        let m = here.n.abs();
        let k = if m.x > m.y.max(m.z) { 0 } else if m.y > m.z { 1 } else { 2 };
        if m[k] > 0.78 && b[0] < 0.65 {
            let mut e = DVec3::ZERO;
            e[k] = here.n[k].signum();
            w = (e + 0.10 * (DVec3::from_array(a) - 0.5)).normalize();
        }
        (q + here.n * (rise - here.s + 0.5 * (b[1] - 0.5)), w, c.h[0])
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
        (lo, hi) = (lo - 2.5, hi + 2.5); // the bend
        let mut out = Vec::new();
        self.roots(lo, hi, &mut |c| self.walk(&p, c, 1, lo, hi, &mut out));
        out.sort_by_key(|r| (r.mid.z, r.mid.y, r.mid.x, r.seed));
        out
    }

    /// The first level: joints.rs `root`, every cell that meets [lo, hi].
    fn roots(&self, lo: DVec3, hi: DVec3, f: &mut impl FnMut(Cell)) {
        const BITS: [u32; 3] = [14, 15, 13];
        const SALT: [u32; 3] = [0x2545_f491, 0x9e37_79b9, 0x6c8e_9cf5];
        // slabs of one axis that meet the range: (plane number, lo, hi in 2^-12 m, gaps)
        let slabs = |key: u32, a: usize| {
            let b = BITS[a];
            let shift = pcg3d([key, SALT[a], 0x51])[0] & ((1 << b) - 1);
            let to = |m: f64| ((m * 256.0).floor() as i32 as u32).wrapping_add(shift) ^ 0x8000_0000;
            let word = |k: u32| pcg3d([k ^ key, SALT[a], 0x52])[0];
            let plane = |k: u32| {
                let c = ((k as i64) << b) + jitter(word(k)) * (1 << (b - 8));
                (((c - 0x8000_0000) - shift as i64) * 16, WIDTH[0][a] * opening(word(k)))
            };
            let (k0, k1) = ((to(lo[a]) >> b).wrapping_sub(1), (to(hi[a]) >> b) + 1);
            (k0..=k1)
                .filter_map(|k| {
                    let ((x, wx), (y, wy)) = (plane(k), plane(k + 1));
                    (y as f64 / 4096.0 > lo[a] && (x as f64 / 4096.0) < hi[a]).then_some((k, x, y, [0.5 * wx, 0.5 * wy]))
                })
                .collect::<Vec<_>>()
        };
        for (k0, x0, x1, gx) in slabs(0, 0) {
            let key = pcg3d([k0, 0, 0x53])[0];
            for (k1, y0, y1, gy) in slabs(key, 1) {
                let key = pcg3d([k1, key, 0x54])[0];
                for (k2, z0, z1, gz) in slabs(key, 2) {
                    f(Cell { lo: [x0, y0, z0], hi: [x1, y1, z1], gap: [gx, gy, gz], h: pcg3d([k2, key, 0x55]), jump: 0.0, face: (DVec3::ZERO, DVec3::ZERO, 0) });
                }
            }
        }
    }

    fn walk(&self, p: &Patch, mut c: Cell, l: usize, lo: DVec3, hi: DVec3, out: &mut Vec<Rock>) {
        let (mid, half) = (c.mid(), c.half());
        if (mid + half).cmplt(lo).any() || (mid - half).cmpgt(hi).any() {
            return;
        }
        if l >= 3 {
            let q = mid + bend(mid);
            let mut here = p.at(q);
            // over a crest or beside a rib the ground is farther than its slope says
            here.s += 2.5 * p.at(q - here.n * here.s).s.max(0.0);
            let ext = half.dot(here.n.abs());
            // slack: the ground is not flat across a big block
            let slack = if l == 3 { 3.5 } else { 0.0 };
            if here.s - ext > RISE_MAX + slack || here.s + ext < -0.1 - slack {
                return;
            }
            // a block of 6 to 9 m that is not well rooted in the ground would hang in the air
            if l == 3 && here.s > 0.5 * ext + 0.2 {
                return;
            }
            let rise = Self::rise(here.wall, c.jump);
            if l == 3 {
                c.face = Self::face(&c, q, &here, rise);
            }
            // half of the calm blocks' share again stays in one piece (joints.rs: 40% are calm)
            let calm = (c.h[2] >> 24) < 128;
            let whole = l == 3 && calm && half.max_element() < 2.8 && ext < 1.4 && here.s - 0.35 * ext < rise && here.s + ext > 0.0;
            // a block sits in the rock, and a long one lies on it from end to end, or it is a box
            // stuck on the wall or a plank in the air
            let rooted = here.s < 0.5 * ext + 0.25
                && (0..3).filter(|&k| half[k] > 1.2).all(|k| {
                    [-0.85, 0.85].iter().all(|t| {
                        let mut e = DVec3::ZERO;
                        e[k] = t * half[k];
                        let end = p.at(q + e);
                        end.s < 0.6 * (ext - half[k] * here.n[k].abs()) + 0.3 && end.wall > 0.35
                    })
                });
            // and does not stick up over a crest
            let top = p.at(q + p.up * 0.8 * half.dot(p.up.abs()));
            let rooted = rooted && top.s < 0.6 * ext + 1.2;
            if l == 4 && !rooted {
                return;
            }
            let whole = whole && rooted;
            if l == 4 || whole {
                let inside = here.at.x >= 0.0 && here.at.y >= 0.0 && here.at.x < N as f64 && here.at.y < N as f64;
                let own = pcg3d([c.h[0], c.h[1], 0x79]).map(u01);
                // most blocks end at the face they share, some a little behind it, and a few keep
                // the corner between their joints
                let (on, w, of) = c.face;
                let mut at = (on - q).dot(w).min(rise - here.s + 0.7) - if own[0] < 0.30 { 0.45 * own[1] } else { 0.03 * own[1] };
                if l == 4 && own[0] > 0.86 && here.s + 0.2 * ext < rise {
                    at = 1e3;
                }
                // what is left of it, along the face's normal
                let reach = 0.6 * (half * w).dot(w) / w.abs().max_element();
                if inside && at > 0.06 - reach && here.s + ext > -0.1 {
                    let g: [f64; 3] = std::array::from_fn(|a| (c.gap[a][0] + c.gap[a][1]).min(0.5 * half[a]));
                    let off: [f64; 3] = std::array::from_fn(|a| 0.5 * (c.gap[a][0] - c.gap[a][1]).clamp(-0.5 * half[a], 0.5 * half[a]));
                    let m = mid + DVec3::from_array(off);
                    // the stone: mostly the big block's, sometimes its own (cliff.slang tone)
                    let tone = if own[2] < 0.8 { u01(pcg3d([of, 0, 0x7a])[0]) } else { 5.0 * (own[2] - 0.8) };
                    out.push(Rock {
                        mid: (m * 512.0).round().as_ivec3(),
                        half: (half - DVec3::from_array(g) * 0.5).as_vec3(),
                        seed: c.h[0] & !7 | (tone * 6.999) as u32,
                        n: here.n.as_vec3(),
                        s: here.s as f32,
                        rise: rise as f32,
                        cut: w.as_vec3(),
                        cut_at: at as f32,
                        // the mass's joints lean, and each block's a little differently
                        skew: Vec3::new(0.7, 0.5, 0.7) * (DVec3::from_array(pcg3d([of, 0, 0x7d]).map(u01)).as_vec3() - 0.5)
                            + 0.16 * (DVec3::from_array(pcg3d([c.h[0], c.h[1], 0x7e]).map(u01)).as_vec3() - 0.5),
                        level: l as u8 - 1,
                    });
                }
                return;
            }
        }
        self.split(c, l, &mut |c| self.walk(p, c, l + 1, lo, hi, out));
    }

    /// One level down: joints.rs `split` along the three axes.
    fn split(&self, c: Cell, l: usize, f: &mut impl FnMut(Cell)) {
        let salt = (l as u32) << 8;
        let rnd = pcg3d([c.h[0], c.h[1], salt]);
        let whole = (c.h[2] >> 16) & 255 < 70;
        // the joints of one axis: positions from lo (2^-12 m) and openings
        let cuts = |a: usize, rnd: u32, h: [u32; 3]| {
            let di = (c.hi[a] - c.lo[a]) as u64;
            let s = (SPACING[l][a] * 4096.0) as u64;
            // within a mass every other joint of a set can be missing, so blocks differ in length and thickness
            let one = l == 3 && (c.h[2] >> (5 * a)) & 31 < 16;
            let m = if whole { 1 } else { ((di + (((rnd as u64 & 255) * (s >> 4)) >> 4)) / s).clamp(1, 4) };
            let m = if one { m.div_ceil(2) } else { m };
            let mut v = vec![(c.lo[a], c.gap[a][0])];
            for k in 1..m {
                let w = h[k as usize - 1];
                v.push((c.lo[a] + (di as i64 * (256 * k as i64 + jitter(w))) / (256 * m as i64), 0.5 * WIDTH[l][a] * opening(w)));
            }
            v.push((c.hi[a], c.gap[a][1]));
            v
        };
        let xs = cuts(0, rnd[0], pcg3d([c.h[0], salt, 1]));
        for a in 0..xs.len() - 1 {
            let a_ = a as u32;
            let ys = cuts(1, rnd[1] ^ (a_ * 0x55), pcg3d([c.h[0], salt | a_, 2]));
            for b in 0..ys.len() - 1 {
                let b_ = b as u32;
                let zs = cuts(2, rnd[2] ^ ((a_ | b_ << 2) * 0x35), pcg3d([c.h[0], salt | a_ | b_ << 2, 3]));
                for k in 0..zs.len() - 1 {
                    let h = pcg3d([c.h[0], salt | a_ | b_ << 2 | (k as u32) << 4, 4]);
                    f(Cell {
                        lo: [xs[a].0, ys[b].0, zs[k].0],
                        hi: [xs[a + 1].0, ys[b + 1].0, zs[k + 1].0],
                        gap: [[xs[a].1, xs[a + 1].1], [ys[b].1, ys[b + 1].1], [zs[k].1, zs[k + 1].1]],
                        h,
                        jump: c.jump + JUMP[l] * Self::jump_share(u01(pcg3d([h[0], h[1], 0x77])[0])),
                        face: c.face,
                    });
                }
            }
        }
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

    fn slope(deg: f64) -> Cliffs {
        // a plane through the anchor, falling west
        let (o, _) = frame();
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
        let (o, _) = frame();
        let up = DVec3::new(o.x, o.y, o.z * 1.006_739_50).normalize();
        let k = stw_planet_shape::normal_to_key(up, TILE_LEVEL as u8).0;
        (k.face, k.i, k.j)
    }

    #[test]
    fn wall_is_covered_and_blocks_do_not_overlap() {
        let c = slope(65.0);
        let r = c.tile(key());
        assert!(r.len() > 100, "{} blocks", r.len());
        for (i, a) in r.iter().enumerate() {
            for b in &r[i + 1..] {
                let d = (a.mid - b.mid).as_vec3().abs() / 512.0 - a.half - b.half;
                assert!(d.max_element() > -0.005, "overlap {a:?} {b:?}");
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
                let q = p.origin + fwd * DVec3::new(gx.floor(), gy.floor(), p.h[k]);
                let q = q - bend(q);
                all += 1;
                hit += r.iter().any(|b| ((q - b.mid.as_dvec3() / 512.0).abs() - b.half.as_dvec3()).max_element() < 0.05) as u32;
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
