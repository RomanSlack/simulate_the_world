//! Bare rock as the blocks between its joints (ADR 0177): pure functions of integer cell
//! addresses, the terrain and the rock field.
//!
//! Three sets of planes (the beds and two joint sets, at the attitude measured on Mount Olympus)
//! split space into cells of about 12 m, each of those into cells of about 3 m, and broken ones
//! into cells of about 0.8 m. Neighbours share the plane between them, so cells fill space and the
//! gap at a joint is what both sides give up. A cell becomes a block by cutting it with the ground:
//! its outer face lies near the terrain under it, raised by a hashed amount per size, and where a
//! joint plane lies close to the slope the face breaks along that plane. So a block never reaches
//! farther out than its lift, a low neighbour leaves a ledge, and an outcrop sinks into the soil
//! where the field's rock ends. The solids are exact ([`crate::block_shape`]'s plane cutter).

use std::sync::Arc;

use glam::{DMat3, DVec2, DVec3, IVec3, Vec3};
use stw_geology::joint_net::{self, Net};
use stw_planet_shape::{finest_to_normal, geodetic_from_normal, geodetic_to_ecef};
use stw_procgen_core::noise::pcg3d;

use crate::block_shape::Solid;
use crate::talus::GroundFn;

/// Degrees inside bare rock (negative: soil) and lithology at a finest-lattice point.
pub type MarginFn = Arc<dyn Fn(u8, u64, u64) -> (f64, u8) + Send + Sync>;

/// (detail, face, i, j): detail 0 is the finest.
pub type OutcropKey = (u8, u8, u32, u32);
/// Lattice level of a tile per detail (19, 38 and 153 m).
pub const TILE_LEVEL: [u32; 3] = [19, 18, 16];

/// Height samples: 1.2 m.
const GRID: u32 = 23;
/// Samples kept past the tile's edge.
const B: i64 = 8;

/// Cell sizes (m) across the dip joints, the strike joints and the beds.
pub const ROOT: [f64; 3] = [12.0, 13.0, 8.5];
const MID: [f64; 3] = [3.3, 3.6, 2.4];
const SMALL: [f64; 3] = [1.0, 1.1, 0.7];
/// Mean height of the rock over the terrain it replaces, and the most a face may stand out (m).
pub const LIFT: f64 = 0.75;
pub const LIFT_MAX: f64 = 2.4;
/// Where the field has no rock the blocks are this far under the ground (m).
const BURIED: f64 = -1.4;

/// Anchor of the joint frame and bed attitude (dip, dip azimuth): geology's measured values.
const ANCHOR: (f64, f64, f64) = (40.6566, -111.7712, 2800.0);
const BED: (f64, f64) = (52.7, 340.1);

/// What a face is: the outer face, a joint plane, a chip or the hidden underside.
pub const OUTER: f32 = 0.0;
pub const JOINT: f32 = 1.0;
pub const CHIP: f32 = 2.0;
pub const UNDER: f32 = 3.0;

/// Joint frame: anchor (ECEF) and unit normals of the dip joints, strike joints and beds.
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

fn u01(h: u32) -> f64 {
    h as f64 / 4_294_967_296.0
}
fn rnd(a: u32, b: u32, c: u32) -> [f64; 3] {
    pcg3d([a, b, c]).map(u01)
}
fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise in [-1, 1] on cells of `size` m.
fn noise(p: DVec3, size: f64, salt: u32) -> f64 {
    let q = p / size;
    let (c, t) = (q.floor().as_ivec3(), q - q.floor());
    let t = t * t * (3.0 - 2.0 * t);
    let mut v = 0.0;
    for k in 0..8 {
        let o = IVec3::new(k & 1, (k >> 1) & 1, k >> 2);
        let g = c + o;
        let w = |a: f64, o: i32| if o == 1 { a } else { 1.0 - a };
        v += w(t.x, o.x) * w(t.y, o.y) * w(t.z, o.z) * u01(pcg3d([g.x as u32 ^ salt, g.y as u32, g.z as u32])[0]);
    }
    2.0 * v - 1.0
}

/// A plane shared by two cells: unit normal towards the upper one, offset, and half the gap (m).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Joint {
    n: DVec3,
    d: f64,
    gap: f64,
}

/// What lies between three pairs of joints (joint frame, m).
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    side: [[Joint; 2]; 3],
    lo: DVec3,
    hi: DVec3,
    h: [u32; 3],
    /// The network block it is, with `STW_OUTCROP_NET=1`.
    net: Option<joint_net::Cell>,
}

impl Cell {
    pub fn mid(&self) -> DVec3 {
        0.5 * (self.lo + self.hi)
    }

    /// Whether p (joint frame) lies between this cell's joints.
    pub fn holds(&self, p: DVec3) -> bool {
        self.sides().iter().all(|s| p.dot(s[0].n) >= s[0].d && p.dot(s[1].n) < s[1].d)
    }

    /// One size down. The joints of a set inside share a skew, so they do not meet the others at
    /// right angles, and lean a little each; the counts vary, so blocks differ;
    /// beds are split first, then the dip joints within a bed, then the strike joints.
    fn split(&self, size: [f64; 3], lean: f64, gap: f64, salt: u32) -> Vec<Cell> {
        let skew = [0u32, 1, 2].map(|a| rnd(self.h[0], self.h[2], salt ^ 0x20 ^ a).map(|u| 0.80 * (u - 0.5)));
        let mut out = vec![*self];
        for (step, a) in [2usize, 0, 1].into_iter().enumerate() {
            let mut next = Vec::new();
            for c in &out {
                let len = c.hi[a] - c.lo[a];
                let r = rnd(c.h[0], c.h[1], salt ^ step as u32);
                let m = ((len / size[a] * (0.55 + 0.8 * r[0])).round() as u32).clamp(1, 5);
                let mid = c.mid();
                let mut last = c.side[a][0];
                let mut from = c.lo[a];
                for k in 1..=m {
                    let mut piece = *c;
                    piece.h = pcg3d([c.h[0], c.h[2] ^ salt, (step as u32) << 8 | k]);
                    piece.side[a][0] = last;
                    piece.lo[a] = from;
                    if k < m {
                        let (u, v) = (rnd(c.h[0], k, salt ^ 0x40 ^ step as u32), rnd(c.h[1], k, salt ^ 0x80 ^ step as u32));
                        let at = c.lo[a] + len * (k as f64 + 0.44 * (u[0] - 0.5)) / m as f64;
                        let mut n = DVec3::ZERO;
                        n[a] = 1.0;
                        n[(a + 1) % 3] = skew[a][0] + lean * 2.0 * (u[1] - 0.5);
                        n[(a + 2) % 3] = skew[a][1] + lean * 2.0 * (u[2] - 0.5);
                        let n = n.normalize();
                        let mut on = mid;
                        on[a] = at;
                        last = Joint { n, d: on.dot(n), gap: gap * (0.12 + 0.88 * v[0] * v[0] * v[0]) };
                        piece.side[a][1] = last;
                        piece.hi[a] = at;
                        from = at;
                    }
                    next.push(piece);
                }
            }
            out = next;
        }
        out
    }
}

/// The 12 m cells that meet [lo, hi] (joint frame, m).
pub fn roots(lo: DVec3, hi: DVec3, f: &mut impl FnMut(Cell)) {
    // plane k of an axis: mostly where its number says, a little moved within each bed
    let plane = |a: usize, k: i32, key: u32| {
        let (g, l) = (rnd(k as u32, a as u32, 0x51), rnd(k as u32, key, 0x52 + a as u32));
        let mut n = DVec3::ZERO;
        n[a] = 1.0;
        let gap = 0.05 + 0.42 * g[1].powi(5) + 0.10 * l[1] * l[1];
        Joint { n, d: ROOT[a] * (k as f64 + 0.42 * (g[0] - 0.5) + if a == 2 { 0.0 } else { 0.40 * (l[0] - 0.5) }), gap }
    };
    let slabs = |a: usize, key: u32| {
        let (k0, k1) = ((lo[a] / ROOT[a]).floor() as i32 - 1, (hi[a] / ROOT[a]).ceil() as i32 + 1);
        (k0..k1).map(move |k| (k, [plane(a, k, key), plane(a, k + 1, key)])).filter(move |(_, s)| s[1].d > lo[a] && s[0].d < hi[a])
    };
    for (kz, z) in slabs(2, 0) {
        let bed = pcg3d([kz as u32, 0, 0x61])[0];
        for (kx, x) in slabs(0, bed) {
            let row = pcg3d([kx as u32, bed, 0x62])[0];
            for (ky, y) in slabs(1, row) {
                f(Cell { side: [x, y, z], lo: DVec3::new(x[0].d, y[0].d, z[0].d), hi: DVec3::new(x[1].d, y[1].d, z[1].d), h: pcg3d([ky as u32, row, 0x63]), net: None });
            }
        }
    }
}

/// The joint network's planes, shared with the drawn cracks (geology `joint_net`).
fn net() -> &'static Net {
    static NET: std::sync::OnceLock<Net> = std::sync::OnceLock::new();
    NET.get_or_init(Net::new)
}

impl Cell {
    /// A block of the network. Its planes are only worked out where they are needed ([`Cell::sides`]).
    fn of_net(c: &joint_net::Cell) -> Cell {
        let half = 0.5 * c.metres();
        let mid = net().place(c, half);
        let none = Joint { n: DVec3::ZERO, d: 0.0, gap: 0.0 };
        Cell { side: [[none; 2]; 3], lo: mid - half, hi: mid + half, h: c.h, net: Some(*c) }
    }

    /// The six joints. In the network each bent side is taken as a plane, and the opening follows the
    /// joint's own hash word, so both neighbours open alike.
    fn sides(&self) -> [[Joint; 2]; 3] {
        let Some(c) = &self.net else { return self.side };
        let planes = net().planes(c);
        std::array::from_fn(|a| {
            std::array::from_fn(|s| {
                let (joint, (n, d)) = (c.side[a][s], planes[a][s]);
                let u = rnd(joint.word, joint.level as u32, 0x53);
                let gap = match joint.level {
                    0 | 1 => 0.05 + 0.42 * u[0].powi(5) + 0.10 * u[1] * u[1],
                    2 => 0.20 * (0.12 + 0.88 * u[0].powi(3)),
                    _ => 0.035 * (0.12 + 0.88 * u[0].powi(3)),
                };
                let up = if s == 0 { -1.0 } else { 1.0 };
                Joint { n: n * up, d: d * up, gap }
            })
        })
    }

    /// One size down in the network.
    fn net_parts(c: &joint_net::Cell) -> Vec<Cell> {
        let mut out = Vec::new();
        c.split(&mut |k| out.push(Cell::of_net(&k)));
        out
    }

    /// The small blocks a broken one falls into.
    fn parts(&self) -> Vec<Cell> {
        match &self.net {
            Some(c) => Cell::net_parts(c),
            None => self.split(SMALL, 0.05, 0.035, 0x200),
        }
    }
}

/// The network's 20 m blocks that meet [lo, hi], in place of [`roots`].
fn net_roots(lo: DVec3, hi: DVec3, f: &mut impl FnMut(Cell)) {
    joint_net::roots(lo, hi, &mut |c| Cell::net_parts(&c).into_iter().for_each(&mut *f));
}

/// The terrain around a tile in the joint frame, sampled once on the global 1.2 m lattice.
struct Patch {
    origin: DVec3,
    /// To metres per sample step along i and j, and one metre up.
    inv: DMat3,
    fwd: DMat3,
    up: DVec3,
    n: i64,
    w: i64,
    h: Vec<f64>,
    normal: Vec<DVec3>,
    /// Bare rock at the sample: about -1.5 (soil) to 1.5.
    bare: Vec<f64>,
    lo: f64,
    hi: f64,
}

/// The ground under a point: height of the point over it along its normal, normal, bareness.
struct Here {
    s: f64,
    n: DVec3,
    bare: f64,
    at: DVec2,
}

impl Patch {
    fn at(&self, p: DVec3) -> Here {
        let q = self.inv * (p - self.origin);
        let c = |x: f64| (x + B as f64).clamp(0.0, (self.w - 1) as f64 - 1e-6);
        let (x, y) = (c(q.x), c(q.y));
        let (a, b) = (x as usize, y as usize);
        let (tx, ty) = (x - a as f64, y - b as f64);
        let k = b * self.w as usize + a;
        let w = [(k, (1.0 - tx) * (1.0 - ty)), (k + 1, tx * (1.0 - ty)), (k + self.w as usize, (1.0 - tx) * ty), (k + self.w as usize + 1, tx * ty)];
        let h: f64 = w.iter().map(|&(k, w)| self.h[k] * w).sum();
        let n = w.iter().map(|&(k, w)| self.normal[k] * w).sum::<DVec3>().normalize();
        let bare = w.iter().map(|&(k, w)| self.bare[k] * w).sum();
        Here { s: (q.z - h) * n.dot(self.up), n, bare, at: DVec2::new(q.x, q.y) }
    }

    /// The point of the ground nearest to p, about.
    fn foot(&self, p: DVec3) -> (DVec3, Here) {
        let a = self.at(p);
        let f = p - a.n * a.s;
        let b = self.at(f);
        let f = f - b.n * b.s;
        let c = self.at(f);
        (f, Here { s: (p - f).dot(c.n), ..c })
    }
}

/// One block: a closed convex solid in metres from `origin` (joint frame).
#[derive(Clone)]
pub struct Block {
    pub origin: DVec3,
    pub(crate) solid: Solid,
    /// The ground's normal here, its offset, and how high rock stands hereabouts (m).
    pub n: Vec3,
    pub foot: f32,
    pub top: f32,
    pub seed: u32,
}

pub struct Outcrops {
    ground: GroundFn,
    margin: MarginFn,
    anchor: DVec3,
    axes: [DVec3; 3],
    /// Block planes from the shared joint network; `STW_OUTCROP_NET=1`.
    net: bool,
}

impl Outcrops {
    pub fn new(ground: GroundFn, margin: MarginFn) -> Self {
        let (anchor, axes) = frame();
        Outcrops { ground, margin, anchor, axes, net: std::env::var("STW_OUTCROP_NET").as_deref() == Ok("1") }
    }

    pub fn joint(&self, v: DVec3) -> DVec3 {
        DVec3::new(self.axes[0].dot(v), self.axes[1].dot(v), self.axes[2].dot(v))
    }

    /// Middle of a tile on the ground (ECEF), and whether rock may lie in it.
    pub fn tile_place(&self, key: OutcropKey) -> (DVec3, bool) {
        let level = TILE_LEVEL[key.0 as usize];
        let s = 1u64 << (32 - level);
        let (i, j) = (key.2 as u64 * s, key.3 as u64 * s);
        let (h, _) = (self.ground)(key.1, i + s / 2, j + s / 2, level.max(18) as u8);
        let (la, lo) = geodetic_from_normal(finest_to_normal(key.1, i + s / 2, j + s / 2));
        let n = 1u64 << (19 - level.min(19)).min(3);
        let any = (0..=n).any(|b| (0..=n).any(|a| (self.margin)(key.1, i + a * s / n, j + b * s / n).0 > -9.0));
        (geodetic_to_ecef(la, lo, h), any)
    }

    fn patch(&self, key: OutcropKey) -> Option<Patch> {
        let (face, level) = (key.1, TILE_LEVEL[key.0 as usize]);
        let n = 1i64 << (GRID - level);
        let w = n + 2 * B + 1;
        let s = 1i64 << (32 - GRID);
        let (i0, j0) = ((key.2 as i64) << (32 - level), (key.3 as i64) << (32 - level));
        if i0 < B * s || j0 < B * s || i0 + (n + B + 1) * s >= 1 << 32 || j0 + (n + B + 1) * s >= 1 << 32 {
            return None;
        }
        let place = |i: i64, j: i64| {
            let (la, lo) = geodetic_from_normal(finest_to_normal(face, i as u64, j as u64));
            geodetic_to_ecef(la, lo, 0.0)
        };
        let o = place(i0, j0);
        let (di, dj) = (self.joint(place(i0 + n * s, j0) - o) / n as f64, self.joint(place(i0, j0 + n * s) - o) / n as f64);
        let up = self.joint(finest_to_normal(face, (i0 + n * s / 2) as u64, (j0 + n * s / 2) as u64));
        // the rock field first: most tiles have none
        let mut bare = Vec::with_capacity((w * w) as usize);
        let mut any = f64::MIN;
        for y in -B..=n + B {
            for x in -B..=n + B {
                let (v, lith) = (self.margin)(face, (i0 + x * s) as u64, (j0 + y * s) as u64);
                let v = if matches!(lith, 2 | 3 | 5) { v } else { -30.0 }; // the others have no rock colour (rock_unmix)
                any = any.max(v);
                bare.push(v);
            }
        }
        if any < -9.0 {
            return None;
        }
        let mut h = Vec::with_capacity(bare.len());
        for y in -B..=n + B {
            for x in -B..=n + B {
                h.push((self.ground)(face, (i0 + x * s) as u64, (j0 + y * s) as u64, GRID as u8).0);
            }
        }
        let (lo, hi) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        let get = |x: i64, y: i64| h[(y.clamp(0, w - 1) * w + x.clamp(0, w - 1)) as usize];
        let mut normal = Vec::with_capacity(h.len());
        for y in 0..w {
            for x in 0..w {
                // over about 5 m: the lie of the face, not of each stone
                let d = |r: i64| {
                    let (a, b, c, e) = ((x - r).max(0), (x + r).min(w - 1), (y - r).max(0), (y + r).min(w - 1));
                    DVec2::new((get(b, y) - get(a, y)) / (b - a) as f64, (get(x, e) - get(x, c)) / (e - c) as f64)
                };
                let g = 0.4 * d(1) + 0.6 * d(2);
                let k = (y * w + x) as usize;
                let m = (di + up * g.x).cross(dj + up * g.y).normalize();
                let m = if m.dot(up) < 0.0 { -m } else { m };
                // no soil on a wall (rock.slang), a soft edge of a few degrees on the rest
                let wall = 1.0 - ramp(0.42, 0.64, m.dot(up));
                bare[k] = ((bare[k] + 24.0 * wall) / 6.0).clamp(-1.5, 1.5);
                normal.push(m);
            }
        }
        let fwd = DMat3::from_cols(di, dj, up);
        Some(Patch { origin: self.joint(o - self.anchor), inv: fwd.inverse(), fwd, up, n, w, h, normal, bare, lo, hi })
    }

    /// The 3 m cells whose foot lies in the tile and that may reach its surface.
    fn cells(&self, p: &Patch, f: &mut impl FnMut(&Cell, &Cell, DVec3, Here)) {
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        for k in 0..8 {
            let c = |b: i32, a: f64, z: f64| if k & b != 0 { z } else { a };
            let q = p.origin + p.fwd * DVec3::new(c(1, -1.0, p.n as f64 + 1.0), c(2, -1.0, p.n as f64 + 1.0), c(4, p.lo - 4.0, p.hi + 4.0));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        let mut each = |root: Cell| {
            let here = p.at(root.mid());
            let (half, pad) = match &root.net {
                // a network root is as large as its joints make it
                Some(_) => (0.5 * (root.hi - root.lo).length() + 4.0, 0.5 * (root.hi - root.lo).length()),
                None => (0.5 * DVec3::from_array(ROOT).length() + 4.0, 9.0),
            };
            let (e, n) = (here.at, p.n as f64);
            // a root this far off, or beside the tile, has no cell in it
            if here.s.abs() > 1.6 * half || e.x < -pad || e.y < -pad || e.x > n + pad || e.y > n + pad {
                return;
            }
            // calm roots stay in a few large slabs, broken ones fall into small blocks
            let r = rnd(root.h[0], root.h[1], 0x73);
            let size = (1.9 - 1.15 * Self::busy(root.mid(), r[1])) * (0.8 + 0.5 * r[2]);
            let cells = match &root.net {
                Some(c) => Cell::net_parts(c),
                None => root.split(MID.map(|m| m * size), 0.03, 0.20, 0x100),
            };
            for c in cells {
                let m = c.mid();
                let ext = 0.5 * (c.hi - c.lo).length();
                if p.at(m).s.abs() > 1.5 * ext + LIFT_MAX {
                    continue;
                }
                let (foot, here) = p.foot(m);
                // beside a sharp crest the search for the nearest ground can end in the air
                let inside = p.at(foot).s.abs() < 0.25 && here.at.x >= 0.0 && here.at.y >= 0.0 && here.at.x < n && here.at.y < n;
                if inside && here.s.abs() < ext + LIFT_MAX {
                    f(&root, &c, foot, here);
                }
            }
        };
        if self.net { net_roots(lo, hi, &mut each) } else { roots(lo, hi, &mut each) }
    }

    /// The blocks of a tile. Detail 0 breaks the edges of the solids too; detail 2 leaves the
    /// 3 m blocks in one piece.
    pub fn tile(&self, key: OutcropKey) -> Vec<Block> {
        let Some(p) = self.patch(key) else { return Vec::new() };
        let mut out = Vec::new();
        self.cells(&p, &mut |root, c, foot, here| Self::block(&p, key.0, root, c, foot, &here, &mut out));
        out
    }

    /// How broken the rock is, in zones of 40 m: 0 to 1.
    fn busy(p: DVec3, own: f64) -> f64 {
        ramp(-0.25, 0.35, noise(p, 40.0, 0x92) + 0.5 * (own - 0.5))
    }

    /// Where the rock stays a smooth wall, 0 to 1: about a third of it, in bands that run along the beds.
    fn quiet(p: DVec3) -> f64 {
        ramp(0.08, 0.26, noise(DVec3::new(0.25 * p.x, 0.25 * p.y, p.z), 26.0, 0x93))
    }

    /// Cuts one 3 m cell with the ground, and into its 0.8 m parts where the rock is broken.
    fn block(p: &Patch, detail: u8, root: &Cell, c: &Cell, foot: DVec3, here: &Here, out: &mut Vec<Block>) {
        let n = here.n;
        let (a, b, r) = (rnd(c.h[0], c.h[1], 0x71), rnd(c.h[0], c.h[2], 0x72), rnd(root.h[0], root.h[1], 0x73));
        // masses of 25 m and single roots stand proud; a calm root keeps its blocks in line
        let mass = noise(foot, 25.0, 0x91);
        let busy = Self::busy(root.mid(), r[1]);
        let top = LIFT + 0.45 * mass + 0.5 * (r[0] - 0.5);
        let mut lift = top + (0.25 + 0.9 * busy) * (a[0] - 0.5);
        // a block has fallen out: a notch with a ledge
        if a[1] < 0.05 + 0.10 * busy {
            lift -= 0.7 + 0.6 * a[2];
        }
        let t0 = n.cross(if n.z.abs() < 0.8 { DVec3::Z } else { DVec3::X }).normalize();
        let t1 = n.cross(t0);
        // gullies stay open: over 7 m the ground rises on both sides
        let hollow = -[t0, -t0, t1, -t1].iter().map(|t| p.at(foot + *t * 7.0).s).sum::<f64>() / 4.0;
        let still = Self::quiet(foot).max(ramp(0.7, 1.8, hollow));
        let bare = ramp(-0.5, 0.6, here.bare - 3.0 * still + 0.55 * (b[0] - 0.5));
        let mut lift = (BURIED + (lift - BURIED) * bare).min(LIFT_MAX - 0.6);
        if lift < -0.6 {
            return;
        }
        // the ground on four sides
        let ext = 0.5 * (c.hi - c.lo);
        let around = [t0, -t0, t1, -t1].map(|t| {
            let (f, h) = p.foot(foot + t * 0.62 * ext.dot(t.abs()));
            (f, h.n)
        });
        // over a hollow the ground comes up through the face: raise it
        let poke = around.iter().map(|(f, _)| (*f - foot).dot(n)).sum::<f64>() / 4.0;
        lift += (0.8 * poke).clamp(0.0, 0.6);
        // the outer face: the lie of the ground, or the joint plane closest to it
        let m = n.abs();
        let k = if m.x > m.y.max(m.z) { 0 } else if m.y > m.z { 1 } else { 2 };
        let tilt = DVec3::from_array(rnd(c.h[1], c.h[2], 0x74)) - 0.5;
        let face = if m[k] > 0.80 && b[1] < 0.60 {
            let mut e = DVec3::ZERO;
            e[k] = n[k].signum();
            (e + 0.10 * tilt).normalize()
        } else {
            (n + (0.12 + 0.30 * busy) * tilt).normalize()
        };
        let mut outer = vec![(face, foot + n * lift), (n, foot + n * (lift + 0.55))];
        // over a crest the ground falls away on the far side: so does the block
        for (f, m) in around {
            let q = f + m * (lift + 0.25);
            if (foot + n * lift - q).dot(m) < -0.02 {
                outer.push((m, q));
            }
        }
        let broken = detail < 2 && a[2] < 0.03 + 0.24 * busy;
        let base = foot.dot(n);
        let mut one = |c: &Cell, drop: f64, small: bool| {
            let origin = (c.mid() * 512.0).round() / 512.0;
            // the network's blocks can be longer
            let reach = if c.net.is_some() { (0.75 * (c.hi - c.lo).max_element() as f32).max(9.0) } else { 9.0 };
            let mut s = Solid::cube(reach);
            for j in &c.sides() {
                s.cut(-j[0].n.as_vec3(), -(j[0].d + j[0].gap - origin.dot(j[0].n)) as f32, JOINT);
                s.cut(j[1].n.as_vec3(), (j[1].d - j[1].gap - origin.dot(j[1].n)) as f32, JOINT);
            }
            for (w, q) in &outer {
                s.cut(w.as_vec3(), ((*q - origin).dot(*w) - drop) as f32, OUTER);
            }
            if s.faces.len() < 4 {
                return;
            }
            let (nf, ground) = (n.as_vec3(), (base - origin.dot(n)) as f32);
            let (high, low) = (s.support(nf) - ground, -s.support(-nf) - ground);
            // under the ground, a sliver, or hanging in the air
            let size = (c.hi - c.lo).min_element() as f32;
            if high < 0.03 || high - low < 0.30 * size || (!small && low > 0.25) {
                return;
            }
            // the back of a block stays in the rock: some corner of it is under the ground
            let corners = || s.faces.iter().flat_map(|f| &f.2).map(|v| p.at(origin + v.as_dvec3()).s);
            // and so is its middle, or nearly: no planks, no plates lying on the face
            let middle = corners().sum::<f64>() / corners().count() as f64;
            if !small && (!corners().any(|h| h < -0.05) || middle > 0.35 * size as f64) || corners().any(|h| h > LIFT_MAX + 0.8) {
                return;
            }
            s.cut(-nf, 1.6 - ground, UNDER);
            Self::weather(&mut s, c, nf, ground, size, small);
            if detail == 0 {
                Self::blunt(&mut s, c, nf, ground, size);
            }
            // what the corners cut away to nothing is no block
            if volume(&s) > 0.004 {
                out.push(Block { origin, solid: s, n: nf, foot: ground, top: top as f32, seed: c.h[0] });
            }
        };
        if !broken {
            return one(c, 0.0, false);
        }
        for s in c.parts() {
            let u = rnd(s.h[0], s.h[1], 0x75);
            let drop = 0.22 * u[0] * u[0] + if u[1] < 0.14 { 0.35 + 0.5 * u[2] } else { 0.0 };
            one(&s, drop, true);
        }
    }

    /// Broken corners: one or two planes across what sticks out, now and then a large wedge.
    fn weather(s: &mut Solid, c: &Cell, n: Vec3, ground: f32, size: f32, small: bool) {
        for k in 0..if small { 1 } else { 3 } {
            let (u, v) = (rnd(c.h[0], k, 0x81), rnd(c.h[1], k, 0x82));
            let side = Vec3::new(u[0] as f32 - 0.5, u[1] as f32 - 0.5, u[2] as f32 - 0.5).normalize_or(n);
            let side = (side - n * side.dot(n)).normalize_or(n);
            let w = (side + n * (0.35 + 1.1 * v[0] as f32)).normalize();
            let deep = if v[2] < 0.25 { 0.35 + 0.35 * v[1] as f32 } else { 0.06 + 0.30 * (v[1] * v[1]) as f32 };
            let d = s.support(w) - size * deep;
            // never down to the ground
            if d > ground * w.dot(n) + 0.05 {
                s.cut(w, d, CHIP);
            }
        }
    }

    /// Near the eye every edge in the open is blunt.
    fn blunt(s: &mut Solid, c: &Cell, n: Vec3, ground: f32, size: f32) {
        for (k, (a, b, n0, n1)) in s.edges().into_iter().enumerate() {
            let up = 0.5 * (a + b).dot(n) - ground;
            if up < -0.1 || a.distance(b) < 0.12 || n0.dot(n1) > 0.90 {
                continue;
            }
            let u = rnd(c.h[0], k as u32, 0x83);
            let wide = (size * 0.045).min(0.09) * (0.3 + 1.4 * (u[0] * u[0]) as f32);
            let w = (n0 * (1.0 + 0.8 * (u[1] as f32 - 0.5)) + n1).normalize();
            s.cut(w, a.dot(w).max(b.dot(w)) - wide, CHIP);
        }
    }
}

fn volume(s: &Solid) -> f32 {
    s.faces.iter().flat_map(|f| (1..f.2.len() - 1).map(move |k| f.2[0].dot(f.2[k].cross(f.2[k + 1])) / 6.0)).sum()
}

/// Most vertices and indices of a page.
pub const PAGE_VERTS: usize = 2048;
pub const PAGE_IDX: usize = 4096;

/// A few dozen neighbouring blocks as one mesh: the unit of culling.
pub struct Page {
    /// 2^-9 m, joint frame.
    pub origin: IVec3,
    pub radius: f32,
    pub n: Vec3,
    /// x | y << 16, z | sky << 16 | tone << 24 | fresh << 27, normal (octahedral, 10 + 10 bits; the
    /// page's slot goes above). Positions are 2^-9 m from the origin.
    pub verts: Vec<[u32; 3]>,
    pub idx: Vec<u16>,
    pub blocks: u32,
}

fn octahedral(n: Vec3) -> u32 {
    let m = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let s = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
    let (x, y) = if m.z >= 0.0 { (m.x, m.y) } else { ((1.0 - m.y.abs()) * s(m.x), (1.0 - m.x.abs()) * s(m.y)) };
    let q = |v: f32| ((v * 0.5 + 0.5) * 1023.0).round() as u32;
    q(x) | q(y) << 10
}

/// Polygons of a block on the 2^-9 m grid around its origin, corners shared exactly.
pub fn polygons(b: &Block) -> Vec<(Vec3, f32, Vec<IVec3>)> {
    let mut seen: Vec<(Vec3, IVec3)> = Vec::new();
    let mut out = Vec::new();
    for (n, tag, poly) in &b.solid.faces {
        let mut v: Vec<IVec3> = Vec::with_capacity(poly.len());
        for p in poly {
            let q = match seen.iter().find(|q| q.0.distance_squared(*p) < 1.6e-5) {
                Some(q) => q.1,
                None => {
                    let q = (*p * 512.0).round().as_ivec3();
                    seen.push((*p, q));
                    q
                }
            };
            if v.last() != Some(&q) {
                v.push(q);
            }
        }
        while v.len() > 1 && v[0] == v[v.len() - 1] {
            v.pop();
        }
        if v.len() >= 3 {
            out.push((*n, *tag, v));
        }
    }
    out
}

/// Groups blocks into pages and packs their meshes.
pub fn pack(blocks: Vec<Block>) -> Vec<Page> {
    type Meshed = (Block, Vec<(Vec3, f32, Vec<IVec3>)>);
    let all: Vec<Meshed> = blocks.into_iter().map(|b| (polygons(&b), b)).map(|(p, b)| (b, p)).collect();
    let (mut parts, mut out) = (vec![all], Vec::new());
    while let Some(mut part) = parts.pop() {
        if part.is_empty() {
            continue;
        }
        let verts: usize = part.iter().flat_map(|b| &b.1).map(|f| f.2.len()).sum();
        let idx: usize = part.iter().flat_map(|b| &b.1).map(|f| 3 * (f.2.len() - 2)).sum();
        let (lo, hi) = part.iter().fold((DVec3::MAX, DVec3::MIN), |(a, b), x| (a.min(x.0.origin), b.max(x.0.origin)));
        if part.len() > 1 && (verts > PAGE_VERTS || idx > PAGE_IDX || (hi - lo).max_element() > 48.0) {
            let e = hi - lo;
            let k = if e.x > e.y.max(e.z) { 0 } else if e.y > e.z { 1 } else { 2 };
            part.sort_by(|a, b| a.0.origin[k].total_cmp(&b.0.origin[k]).then(a.0.seed.cmp(&b.0.seed)));
            let rest = part.split_off(part.len() / 2);
            parts.push(rest);
            parts.push(part);
            continue;
        }
        let origin = (0.5 * (lo + hi) * 512.0).round().as_ivec3();
        let mut page = Page { origin, radius: 0.0, n: part.iter().map(|b| b.0.n).sum::<Vec3>().normalize_or(Vec3::Z), verts: Vec::with_capacity(verts), idx: Vec::with_capacity(idx), blocks: part.len() as u32 };
        for (b, polys) in &part {
            let shift = (b.origin * 512.0).round().as_ivec3() - origin;
            let tone = b.seed >> 29;
            for (n, tag, poly) in polys {
                let first = page.verts.len() as u16;
                let oct = octahedral(*n);
                for q in poly {
                    // how much sky a point sees between its neighbours: less the deeper it lies
                    let h = q.as_vec3().dot(b.n) / 512.0 - b.foot;
                    let open = 0.25 + 0.75 * ((h - b.top + 0.1).min(0.0) / 0.8).exp();
                    let p = *q + shift;
                    page.radius = page.radius.max(p.as_vec3().length() / 512.0);
                    let u = |v: i32| (v.clamp(-32768, 32767) as i16 as u16) as u32;
                    page.verts.push([u(p.x) | u(p.y) << 16, u(p.z) | ((open * 255.0) as u32) << 16 | tone << 24 | ((*tag == CHIP) as u32) << 27, oct]);
                }
                for k in 1..poly.len() as u16 - 1 {
                    page.idx.extend([first, first + k, first + k + 1]);
                }
            }
        }
        out.push(page);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn local() -> (DVec3, DVec3, DVec3) {
        let (la, lo) = (ANCHOR.0.to_radians(), ANCHOR.1.to_radians());
        (DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()), DVec3::new(-lo.sin(), lo.cos(), 0.0), frame().0)
    }

    /// A rolling slope through the anchor, falling west; rock where the field says so.
    fn slope(deg: f64, margin: MarginFn) -> Outcrops {
        let (_, east, o) = local();
        Outcrops::new(
            Arc::new(move |f, i, j, _| {
                let (la, lo) = geodetic_from_normal(finest_to_normal(f, i, j));
                let q = geodetic_to_ecef(la, lo, ANCHOR.2) - o;
                (ANCHOR.2 + q.dot(east) * deg.to_radians().tan() + 1.5 * (q.dot(east) / 9.0).sin(), DVec3::Z)
            }),
            margin,
        )
    }
    fn all_rock() -> MarginFn {
        Arc::new(|_, _, _| (15.0, 2))
    }
    fn key(detail: u8) -> OutcropKey {
        let up = local().0;
        let k = stw_planet_shape::normal_to_key(up, TILE_LEVEL[detail as usize] as u8).0;
        (detail, k.face, k.i, k.j)
    }

    #[test]
    fn solids_are_closed() {
        for detail in 0..3 {
            let blocks = slope(50.0, all_rock()).tile(key(detail));
            assert!(blocks.len() > 40, "{} blocks", blocks.len());
            let mut bad = 0;
            for b in &blocks {
                let mut edges: HashMap<([i32; 3], [i32; 3]), i32> = HashMap::new();
                let mut volume = 0.0;
                for (_, _, p) in polygons(b) {
                    for k in 0..p.len() {
                        let (a, z) = (p[k].to_array(), p[(k + 1) % p.len()].to_array());
                        *edges.entry((a, z)).or_default() += 1;
                        *edges.entry((z, a)).or_default() -= 1;
                    }
                    for k in 1..p.len() - 1 {
                        let v = |q: IVec3| q.as_dvec3() / 512.0;
                        volume += v(p[0]).dot(v(p[k]).cross(v(p[k + 1]))) / 6.0;
                    }
                }
                assert!(volume > 0.0, "volume {volume}");
                bad += edges.values().any(|&e| e != 0) as usize;
            }
            println!("detail {detail}: {} blocks, {bad} with an open edge", blocks.len());
            // corners less than 4 mm apart are merged, which can leave a hair on a face beside them
            assert!(bad * 100 <= blocks.len(), "{bad} of {} open", blocks.len());
        }
    }

    /// On the network's planes neighbours fit flat sides to a bent joint each for itself: how
    /// often a point lies in no block or in two.
    #[test]
    fn net_cells_nearly_fill_space() {
        let (_, axes) = frame();
        assert!((0..3).all(|a| axes[a].distance(net().axes[a]) < 1e-9) && frame().0.distance(net().anchor) < 1e-3);
        let (mut mid, mut small) = (Vec::new(), Vec::new());
        // sides lean and bend past the straight box
        let near = |c: &Cell| (0..3).all(|a| c.lo[a] < 13.0 && c.hi[a] > -13.0);
        net_roots(DVec3::splat(-14.0), DVec3::splat(14.0), &mut |r| {
            if near(&r) {
                mid.extend(Cell::net_parts(r.net.as_ref().unwrap()).into_iter().filter(near));
            }
        });
        for c in &mid {
            small.extend(c.parts().into_iter().filter(near));
        }
        for (name, cells) in [("6 m", &mid), ("1.6 m", &small)] {
            let mut n = [0u32; 3];
            let cells: Vec<Cell> = cells.iter().map(|c| Cell { side: c.sides(), net: None, ..*c }).collect();
            for k in 0..4000u32 {
                let p = 20.0 * (DVec3::from_array(rnd(k, 1, 2)) - 0.5);
                n[cells.iter().filter(|c| c.holds(p)).count().min(2)] += 1;
            }
            println!("{name} blocks: of 4000 points {} in none, {} in one, {} in two or more", n[0], n[1], n[2]);
            assert!(n[1] > 3200);
        }
    }

    #[test]
    fn cells_fill_space_once() {
        let mut cells = Vec::new();
        roots(DVec3::splat(-14.0), DVec3::splat(14.0), &mut |r| {
            for c in r.split(MID, 0.03, 0.20, 0x100) {
                cells.extend(c.split(SMALL, 0.05, 0.035, 0x200));
            }
        });
        let mut wrong = 0;
        for k in 0..4000u32 {
            let p = 20.0 * (DVec3::from_array(rnd(k, 1, 2)) - 0.5);
            wrong += (cells.iter().filter(|c| c.holds(p)).count() != 1) as u32;
        }
        assert!(wrong <= 8, "{wrong} of 4000 points lie in no cell or in two");
    }

    /// A block belongs to one tile, and is the same whichever detail of tile makes it.
    #[test]
    fn tiles_agree_across_borders() {
        let o = slope(50.0, all_rock());
        let big = key(1);
        let four: Vec<Block> = (0..4).flat_map(|k| o.tile((0, big.1, 2 * big.2 + (k & 1), 2 * big.3 + (k >> 1)))).collect();
        let one = o.tile(big);
        let set = |b: &[Block]| {
            let mut v: Vec<_> = b.iter().map(|b| ((b.origin * 512.0).round().as_ivec3().to_array(), b.seed)).collect();
            v.sort();
            v
        };
        let (a, b) = (set(&one), set(&four));
        assert!(b.windows(2).all(|w| w[0] != w[1]), "a block in two tiles");
        let shared = a.iter().filter(|x| b.binary_search(x).is_ok()).count();
        println!("{} blocks in one tile, {} in its quarters, {shared} the same", a.len(), b.len());
        assert!(shared as f64 > 0.985 * a.len().max(b.len()) as f64);
    }

    /// Rock stands where the field has it and nowhere else, and never far out of the ground.
    #[test]
    fn cover_equals_the_mask() {
        // bare rock on every second strip of 2^14 units (38 m)
        let o = slope(38.0, Arc::new(|_, i, _| (if (i >> 14) & 1 == 0 { 14.0 } else { -14.0 }, 2)));
        let k = key(2);
        let p = o.patch(k).unwrap();
        let blocks = o.tile(k);
        let (mut rock, mut hit, mut all, mut stray, mut quiet, mut far) = (0, 0, 0, 0, 0, 0.0f32);
        for b in &blocks {
            far = far.max(b.solid.support(b.n) - b.foot);
        }
        for y in 0..60 {
            for x in 0..60 {
                let (gx, gy) = (4.0 + x as f64 * 2.0, 4.0 + y as f64 * 2.0);
                let q = p.origin + p.fwd * DVec3::new(gx, gy, p.h[((gy as i64 + B) * p.w + gx as i64 + B) as usize]);
                let here = p.at(q);
                if Outcrops::quiet(q) > 0.02 {
                    quiet += 1;
                    continue;
                }
                let covered = blocks.iter().any(|b| {
                    let l = (q + here.n * 0.05 - b.origin).as_vec3();
                    l.length() < 9.0 && b.solid.faces.iter().all(|f| l.dot(f.0) <= f.2[0].dot(f.0) + 0.25)
                });
                // finest units into the 38 m strip; the ground nearest to the sample may be a step away
                let i = ((k.2 as i64) << 16) + (gx * 512.0) as i64;
                let (on, x) = ((i >> 14) & 1 == 0, i & 16383);
                rock += on as u32;
                all += covered as u32;
                hit += (on && covered) as u32;
                stray += (!on && covered && x > 1717 && x < 16384 - 1717) as u32;
            }
        }
        println!("{quiet} of 3600 points in quiet bands; rock {rock} of the others, covered {all}, {hit} of them on rock, {stray} farther than 4 m outside, highest {far:.2} m");
        // whole blocks end an outcrop, so its edge moves by part of a block; open joints and notches show the ground
        assert!((0.80..1.10).contains(&(all as f64 / rock as f64)));
        assert!(hit as f64 > 0.80 * rock as f64 && stray * 100 <= rock);
        assert!(far < LIFT_MAX as f32 + 0.8);
    }

    #[test]
    fn deterministic_and_packed() {
        let o = slope(50.0, all_rock());
        let (a, b) = (pack(o.tile(key(0))), pack(o.tile(key(0))));
        assert!(!a.is_empty() && a.len() == b.len());
        for (x, y) in a.iter().zip(&b) {
            assert!(x.verts == y.verts && x.idx == y.idx && x.origin == y.origin);
            assert!(x.verts.len() <= PAGE_VERTS && x.idx.len() <= PAGE_IDX && x.radius < 63.0);
        }
        let tris: usize = a.iter().map(|p| p.idx.len() / 3).sum();
        let n: u32 = a.iter().map(|p| p.blocks).sum();
        println!("{n} blocks, {} triangles each, {} pages", tris / n as usize, a.len());
    }
}
