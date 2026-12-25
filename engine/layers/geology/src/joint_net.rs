//! One set of joint planes for everything that shows broken rock (ADR 0127, scout-fracture): drawn
//! cracks, relief steps and real blocks take their planes from here, so they fall on the same line.
//!
//! This is the integer walk of the joint network (`joints.rs` / `joints.slang`, lanes
//! scout-fracture and terrain-b): the same frame, seed, hashes, spacings and split counts. The
//! drawing walks it for one point; geometry needs the other two directions, which live here:
//! every block that meets a box ([`roots`], [`Cell::split`]), and where a point of a block lies in
//! the rock ([`Net::place`]), bend and lean of the planes included. What exists is integer
//! arithmetic on hashes; only the bend is a float.
//!
//! Coordinates are metres in the joint frame from the anchor: across the dip joints, across the
//! strike joints, across the beds. Not in the frame yet: other attitudes than Olympus'.

use glam::{DMat3, DVec3};
use stw_procgen_core::noise::{OctaveSeed, pcg3d};
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};

/// Seed of the first hash. A walk from another seed is another rock: no plane is shared.
pub const SEED: u32 = 1;
/// Sizes that can be addressed: 64, 20, 6, 1.6, 0.4 and 0.1 m.
pub const LEVELS: usize = 6;
/// Nominal spacing (m) per level: dip joints, strike joints, beds.
pub const SPACING: [[f32; 3]; LEVELS] =
    [[64.0, 128.0, 32.0], [20.0, 40.0, 8.0], [6.0, 9.0, 2.5], [1.6, 2.4, 0.7], [0.42, 0.6, 0.2], [0.11, 0.15, 0.06]];
/// Chance (of 256) that a set leaves a block of this level whole, before the quiet share.
const KEEP: [u32; LEVELS] = [0, 56, 80, 76, 84, 90];
/// How far a level's joints stray with the 8 m and the 2 m noise, in spacings (terrain-b).
const STRAY: [[f64; 2]; LEVELS] = [[0.0; 2], [0.05, 0.0], [0.07, 0.02], [0.0, 0.05], [0.0; 2], [0.0; 2]];
/// Bend of the first level's planes with the 32 m and the 2 m noise (m).
const BEND: [[f64; 2]; 3] = [[2.2, 0.05], [2.6, 0.06], [0.9, 0.03]];
/// Bits of the first level's lattice, 2^-8 m units, and the axes' salts.
const BITS: [u32; 3] = [14, 15, 13];
const SALT: [u32; 3] = [0x2545_f491, 0x9e37_79b9, 0x6c8e_9cf5];
/// Block sizes are integers of 2^-12 m.
const UNIT: f64 = 1.0 / 4096.0;
/// The axis a set's joints lean along.
const ALONG: [usize; 3] = [1, 0, 1];

/// Offset of a joint from its even spacing, in 1/256 of the spacing: at most 0.3.
fn jitter(word: u32) -> i32 {
    (((word >> 24) * 154) >> 8) as i32 - 76
}

/// A joint: its hash word (opening and step, as `joints.rs` reads them) and the level it belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joint {
    pub word: u32,
    pub level: u8,
}

/// How one level cut a block along one axis, and which piece this is. `m` 1: not cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cut {
    size: u32,
    m: u32,
    lo: u32,
    lean: u32,
    /// Size of the block along [`ALONG`] at that moment.
    across: u32,
}

/// The joints that cut a block along one axis: pieces, places from its low side (2^-12 m), words.
struct Set {
    m: u32,
    at: [u32; 5],
    word: [u32; 3],
    lean: u32,
}

/// One block of the network. Equal blocks are the same rock wherever they were found from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 0 is the 64 m block.
    pub level: usize,
    /// Its three hash words: `id[level]` of the drawing is the first.
    pub h: [u32; 3],
    /// Size between its joints, 2^-12 m, before the bend.
    pub size: [u32; 3],
    /// The joints on its low and high side, per axis.
    pub side: [[Joint; 2]; 3],
    calm: u32,
    /// Low corner of the 64 m block, 2^-12 m.
    root: [i64; 3],
    cuts: [[Cut; 3]; LEVELS - 1],
}

impl Cell {
    fn child(&self, level: usize) -> Cell {
        Cell { level, ..*self }
    }

    /// How axis `a` of this block is cut, once the axes before it are cut into pieces `x` and `y`.
    fn set(&self, l: usize, a: usize, x: u32, y: u32) -> Set {
        let xy = x | y << 2;
        let salt = (l as u32) << 8;
        let rnd = pcg3d([self.h[0], self.h[1], salt])[a] ^ [0, x * 0x55, xy * 0x35][a];
        let word = pcg3d([self.h[0], salt | [0, x, xy][a], a as u32 + 1]);
        let di = self.size[a];
        let s = (SPACING[l][a] * 4096.0) as u32;
        let whole = (rnd >> 16) & 255 < KEEP[l] + 28 * self.calm.min(3);
        let m = if whole { 1 } else { ((di + (((rnd & 255) * (s >> 4)) >> 4)) / s).clamp(1, 4) };
        let mut at = [di; 5];
        at[0] = 0;
        for k in 1..m as usize {
            at[k] = (di * (256 * k as i32 + jitter(word[k - 1])) as u32) / (256 * m);
        }
        Set { m, at, word, lean: (rnd >> 8) & 255 }
    }

    /// Becomes piece `k` of the cut `s`.
    fn cut(&mut self, l: usize, a: usize, s: &Set, k: usize) {
        self.cuts[l - 1][a] = Cut { size: self.size[a], m: s.m, lo: s.at[k], lean: s.lean, across: self.size[ALONG[a]] };
        self.size[a] = s.at[k + 1] - s.at[k];
        if k > 0 {
            self.side[a][0] = Joint { word: s.word[k - 1], level: l as u8 };
        }
        if k + 1 < s.m as usize {
            self.side[a][1] = Joint { word: s.word[k], level: l as u8 };
        }
    }

    fn finish(mut self, parent: &Cell, l: usize, piece: [u32; 3]) -> Cell {
        self.h = pcg3d([parent.h[0], (l as u32) << 8 | piece[0] | piece[1] << 2 | piece[2] << 4, 4]);
        self.calm = parent.calm + quiet(self.h);
        self
    }

    /// The blocks one size down. Together they fill this one.
    pub fn split(&self, f: &mut impl FnMut(Cell)) {
        let l = self.level + 1;
        let sx = self.set(l, 0, 0, 0);
        for x in 0..sx.m {
            let mut cx = self.child(l);
            cx.cut(l, 0, &sx, x as usize);
            let sy = self.set(l, 1, x, 0);
            for y in 0..sy.m {
                let mut cy = cx;
                cy.cut(l, 1, &sy, y as usize);
                let sz = self.set(l, 2, x, y);
                for z in 0..sz.m {
                    let mut c = cy;
                    c.cut(l, 2, &sz, z as usize);
                    f(c.finish(self, l, [x, y, z]));
                }
            }
        }
    }

    /// Size (m) between the joints.
    pub fn metres(&self) -> DVec3 {
        DVec3::from_array(self.size.map(|d| d as f64 * UNIT))
    }
}

/// Two blocks in five are quiet slabs.
fn quiet(h: [u32; 3]) -> u32 {
    ((h[2] >> 24) < 102) as u32
}

/// Joint `k` of the first level (offset binary, wrapping), 2^-12 m from the anchor, and its word.
fn plane(key: u32, a: usize, k: u32) -> (i64, u32) {
    let b = BITS[a];
    let word = pcg3d([k ^ key, SALT[a], 0x52])[0];
    let c = ((k as i64) << b) + jitter(word) as i64 * (1 << (b - 8));
    ((c - 0x8000_0000 - shift(key, a) as i64) * 16, word)
}
fn shift(key: u32, a: usize) -> u32 {
    pcg3d([key, SALT[a], 0x51])[0] & ((1 << BITS[a]) - 1)
}
/// Lattice cell of a coordinate (m, bent).
fn index(key: u32, a: usize, m: f64) -> u32 {
    (((m * 256.0).floor() as i32 as u32).wrapping_add(shift(key, a)) ^ 0x8000_0000) >> BITS[a]
}

fn root(k: [u32; 3], keys: [u32; 3]) -> Cell {
    let p: [[(i64, u32); 2]; 3] = std::array::from_fn(|a| [plane(keys[a], a, k[a]), plane(keys[a], a, k[a].wrapping_add(1))]);
    let h = pcg3d([k[2], keys[2], 0x55]);
    Cell {
        level: 0,
        h,
        size: p.map(|p| (p[1].0 - p[0].0) as u32),
        side: p.map(|p| p.map(|(_, word)| Joint { word, level: 0 })),
        calm: quiet(h),
        root: p.map(|p| p[0].0),
        cuts: Default::default(),
    }
}

/// The 64 m blocks that can meet the box [lo, hi] (m, joint frame), whatever the bend.
pub fn roots(lo: DVec3, hi: DVec3, f: &mut impl FnMut(Cell)) {
    let reach = |a: usize| BEND[a][0] * 1.2 + BEND[a][1] * 1.2; // gradient noise peaks at about 1.1
    let slabs = |key: u32, a: usize| {
        let (l, h) = (lo[a] - reach(a), hi[a] + reach(a));
        // a joint can stand 0.3 spacings off its lattice line, so look one further on both sides
        (index(key, a, l).wrapping_sub(1)..=index(key, a, h).wrapping_add(1))
            .filter(move |&k| plane(key, a, k.wrapping_add(1)).0 as f64 * UNIT > l && (plane(key, a, k).0 as f64 * UNIT) < h)
    };
    for x in slabs(SEED, 0) {
        let k1 = pcg3d([x, SEED, 0x53])[0];
        for y in slabs(k1, 1) {
            let k2 = pcg3d([y, k1, 0x54])[0];
            for z in slabs(k2, 2) {
                f(root([x, y, z], [SEED, k1, k2]));
            }
        }
    }
}

/// The noises that bend the planes at a point: 32 m, 8 m and 2 m.
#[derive(Clone, Copy, Debug, Default)]
struct Noises {
    n32: f64,
    n8: f64,
    n2: f64,
}

/// The walk from the 64 m block down to the one that holds p, with the noises at p.
fn walk(p: DVec3, level: usize, n: &Noises) -> (Cell, DVec3) {
    let mut key = SEED;
    let (mut k, mut keys) = ([0; 3], [0; 3]);
    let bent = DVec3::from_array(std::array::from_fn(|a| p[a] + BEND[a][0] * n.n32 + BEND[a][1] * n.n2));
    for a in 0..3 {
        keys[a] = key;
        k[a] = index(key, a, bent[a]);
        if bent[a] < plane(key, a, k[a]).0 as f64 * UNIT {
            k[a] = k[a].wrapping_sub(1);
        } else if bent[a] >= plane(key, a, k[a].wrapping_add(1)).0 as f64 * UNIT {
            k[a] = k[a].wrapping_add(1);
        }
        key = pcg3d([k[a], key, 0x53 + a as u32])[0];
    }
    let mut c = root(k, keys);
    let mut f = DVec3::from_array(std::array::from_fn(|a| bent[a] - c.root[a] as f64 * UNIT));
    for l in 1..=level {
        let parent = c;
        c = c.child(l);
        let mut piece = [0; 3];
        for a in 0..3 {
            let s = parent.set(l, a, piece[0], piece[1]);
            if s.m > 1 {
                let cut = Cut { size: c.size[a], m: s.m, lo: 0, lean: s.lean, across: c.size[ALONG[a]] };
                let t = f[a] / (cut.size as f64 * UNIT);
                f[a] += cut.off(l, f[ALONG[a]], n) * 4.0 * t * (1.0 - t);
            }
            let k = (1..s.m as usize).filter(|&k| f[a] >= s.at[k] as f64 * UNIT).count();
            c.cut(l, a, &s, k);
            f[a] -= s.at[k] as f64 * UNIT;
            piece[a] = k as u32;
        }
        c = c.finish(&parent, l, piece);
    }
    (c, f)
}

/// The network at its place on the planet.
#[derive(Clone, Copy, Debug)]
pub struct Net {
    /// Anchor (ECEF, m) and the joint frame's axes in ECEF.
    pub anchor: DVec3,
    pub axes: [DVec3; 3],
    seeds: [OctaveSeed3; 3],
}

impl Net {
    /// Mount Olympus' attitude (`BED_DIP`), the frame of rock.slang's `block_frame` and `cam_j`.
    pub fn new() -> Self {
        let [anchor, up, bed, ..] = crate::attitude();
        let strike = up.cross(bed).normalize();
        let s = stw_materials::quartzite_seeds();
        // rockface.slang: QZ_SLOT_CRMASK (32 m), QZ_SLOT_WARP (8 m), QZ_SLOT_JMASK_A (2 m)
        let seeds = [19usize, 0, 2].map(|k| {
            let w = |v: [u32; 4]| [v[0], v[1], v[2]];
            OctaveSeed3 { s: w(s[2 * k]), off: OctaveSeed(w(s[2 * k + 1])) }
        });
        Net { anchor, axes: [strike, bed.cross(strike), bed], seeds }
    }

    /// A direction (ECEF) in the joint frame. A point: its difference to the anchor.
    pub fn joint(&self, v: DVec3) -> DVec3 {
        DVec3::from_array(self.axes.map(|a| a.dot(v)))
    }

    fn noises(&self, p: DVec3) -> Noises {
        let x = self.anchor + DMat3::from_cols(self.axes[0], self.axes[1], self.axes[2]) * p;
        let q = LatticePoint3::from_metres(x.to_array());
        let n = |w: u32, k: usize| gnoise3(&q, w, &self.seeds[k]).v as f64;
        Noises { n32: n(13, 0), n8: n(11, 1), n2: n(9, 2) }
    }

    /// The block of `level` that holds p, and where in it p lies (m from its low corner, planes
    /// straightened). The CPU twin of the drawing's walk.
    pub fn locate(&self, p: DVec3, level: usize) -> (Cell, DVec3) {
        walk(p, level, &self.noises(p))
    }

    /// Where the point `f` (m from the block's low corner, as [`Net::locate`] gives it) lies in the rock
    /// (m, joint frame), to 0.1 mm: the inverse of the walk. Points of a side lie on the drawn joint.
    pub fn place(&self, c: &Cell, f: DVec3) -> DVec3 {
        self.place_near(c, f, c.straight(f, &Noises::default()))
    }

    fn place_near(&self, c: &Cell, f: DVec3, guess: DVec3) -> DVec3 {
        let step = |p: DVec3| c.straight(f, &self.noises(p));
        // two plain steps, then Newton's: where joints lean and stray at once plain steps overshoot
        let mut p = step(step(guess));
        for _ in 0..8 {
            let miss = |p: DVec3| p - step(p);
            let m = miss(p);
            if m.abs().max_element() < 1e-4 {
                break;
            }
            let e = 1e-3;
            let j = DMat3::from_cols(miss(p + DVec3::X * e) - m, miss(p + DVec3::Y * e) - m, miss(p + DVec3::Z * e) - m) * (1.0 / e);
            p -= j.inverse() * m;
        }
        p
    }

    /// The block's six sides as planes, low and high per axis: outward normal and distance from the
    /// origin (m, joint frame), each through the corners of its bent side.
    pub fn planes(&self, c: &Cell) -> [[(DVec3, f64); 2]; 3] {
        let d = c.metres();
        let mid = self.place(c, 0.5 * d);
        let corner: [DVec3; 8] = std::array::from_fn(|k| {
            let e = DVec3::from_array(std::array::from_fn(|a| (k >> a & 1) as f64 * d[a]));
            self.place_near(c, e, mid + e - 0.5 * d)
        });
        std::array::from_fn(|a| {
            [0usize, 1].map(|s| {
                let (u, v) = (1 << ((a + 1) % 3), 1 << ((a + 2) % 3));
                let q = [0, u, v, u | v].map(|k| corner[k | s << a]);
                let n = (q[3] - q[0]).cross(q[2] - q[1]).normalize() * (2.0 * s as f64 - 1.0);
                (n, 0.25 * q.iter().map(|q| q.dot(n)).sum::<f64>())
            })
        })
    }
}

impl Default for Net {
    fn default() -> Self {
        Self::new()
    }
}

impl Cut {
    /// How far this cut's joints lean and stray (m) where the other axis is at `y`.
    fn off(&self, l: usize, y: f64, n: &Noises) -> f64 {
        let sp = self.size as f64 * UNIT / self.m as f64;
        let lean = (self.lean as f64 / 255.0 - 0.5) * 0.6 * sp;
        lean * (2.0 * y / (self.across as f64 * UNIT) - 1.0) + (STRAY[l][0] * n.n8 + STRAY[l][1] * n.n2) * sp
    }
}

impl Cell {
    /// Undoes the walk with the noises held at `n`.
    fn straight(&self, mut f: DVec3, n: &Noises) -> DVec3 {
        for l in (1..=self.level).rev() {
            for a in (0..3).rev() {
                let c = &self.cuts[l - 1][a];
                if c.m < 2 {
                    continue;
                }
                // g = f + off * 4 t (1 - t), t = f / d, solved for f
                let g = f[a] + c.lo as f64 * UNIT;
                let (d, k) = (c.size as f64 * UNIT, 4.0 * c.off(l, f[ALONG[a]], n));
                let s = d + k;
                f[a] = d * 2.0 * g / (s + (s * s - 4.0 * k * g).max(0.0).sqrt());
            }
        }
        DVec3::from_array(std::array::from_fn(|a| f[a] + self.root[a] as f64 * UNIT - BEND[a][0] * n.n32 - BEND[a][1] * n.n2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point (m, joint frame, unbent) and the hashes of its 64, 20, 6 and 1.6 m blocks.
    const PINS: [([f64; 3], [u32; 4]); 4] = [
        ([12.3, -40.7, 5.1], [4222659349, 2918476627, 1225959863, 4060736924]),
        ([-733.2, 1204.9, 88.8], [3767463842, 598334953, 3359288067, 1801525991]),
        ([4021.6, -3777.1, -612.4], [1210553347, 3156576596, 3356845054, 90056571]),
        ([-0.4, 0.2, -0.9], [4222659349, 2865973632, 2032517580, 3602498988]),
    ];

    fn points(count: u32, size: f64) -> impl Iterator<Item = DVec3> {
        (0..count).map(move |k| DVec3::from_array(pcg3d([k, 77, 5]).map(|x| (x as f64 / 4294967296.0 - 0.5) * size)))
    }

    /// Every block of `level` that can meet the box.
    fn blocks(lo: DVec3, hi: DVec3, level: usize) -> Vec<Cell> {
        let mut out = vec![];
        roots(lo, hi, &mut |c| out.push(c));
        for _ in 0..level {
            let mut next = vec![];
            out.iter().for_each(|c| c.split(&mut |c| next.push(c)));
            out = next;
        }
        out
    }

    /// The names the drawing gives (`joints.rs` id[0..4] at swarm/terrain-b e73e04da, its test's
    /// frame): a change here moves every crack and every block on the mountain.
    #[test]
    fn names_are_the_drawing_s() {
        for (p, ids) in PINS {
            let names = [0, 1, 2, 3].map(|l| walk(DVec3::from_array(p), l, &Noises::default()).0.h[0]);
            assert_eq!(names, ids, "at {p:?}");
        }
    }

    /// Geometry finds the blocks the pixel finds.
    #[test]
    fn a_point_s_block_is_among_the_blocks_of_its_box() {
        let net = Net::new();
        for p in points(12, 4000.0) {
            let (lo, hi) = (p - 4.0, p + 4.0);
            let all = blocks(lo, hi, 3);
            for q in points(200, 8.0) {
                let (c, _) = net.locate(p + q, 3);
                assert!(all.contains(&c), "{c:?}");
            }
        }
    }

    #[test]
    fn blocks_fill_their_parent() {
        for c in blocks(DVec3::splat(-40.0), DVec3::splat(40.0), 1) {
            let volume = |c: &Cell| c.size.iter().map(|&d| d as u128).product::<u128>();
            let mut sum = 0;
            c.split(&mut |k| sum += volume(&k));
            assert_eq!(sum, volume(&c));
        }
    }

    /// A block's side is the drawn joint: a point placed on it is one the walk finds on it.
    #[test]
    fn placing_undoes_the_walk() {
        let net = Net::new();
        for l in 0..4 {
            let mut off: Vec<f64> = points(4000, 6000.0).map(|p| { let (c, f) = net.locate(p, l); net.place(&c, f).distance(p) }).collect();
            off.sort_by(f64::total_cmp);
            let bad = off.iter().filter(|&&d| d > 1e-3).count();
            println!("level {l}: way back from the walk {:.6} m (median), {:.6} (99 %), {:.3} (most), {bad} of 4000 over 1 mm", off[2000], off[3960], off[3999]);
            // the drawing folds there: another point has the same place in the same block
            let folds = points(4000, 6000.0).filter(|&p| { let (c, f) = net.locate(p, l); let q = net.place(&c, f); let (d, g) = net.locate(q, l); q.distance(p) > 1e-3 && d == c && g.distance(f) < 1e-3 }).count();
            println!("  of them {folds} folds");
            assert!(bad <= 40);
        }
    }

    /// Sides are bent a little; as flat planes they stay close to the drawn joint.
    #[test]
    fn planes_stay_on_the_joints() {
        let net = Net::new();
        for l in 1..4 {
            let mut off = vec![];
            for p in points(400, 6000.0) {
                let (c, _) = net.locate(p, l);
                let (d, planes) = (c.metres(), net.planes(&c));
                for (k, q) in points(30, 1.0).enumerate() {
                    let (a, s) = (k % 3, k / 3 % 2);
                    let mut f = (q + 0.5) * d;
                    f[a] = s as f64 * d[a];
                    let (n, at) = planes[a][s];
                    off.push((net.place(&c, f).dot(n) - at).abs());
                }
            }
            off.sort_by(f64::total_cmp);
            let at = |q: f64| off[(q * (off.len() - 1) as f64) as usize];
            println!("level {l}: a flat side is off its bent joint by {:.3} m (median), {:.3} (90 %), {:.3} (99 %)", at(0.5), at(0.9), at(0.99));
            assert!(at(0.5) < 0.35);
        }
    }
}
