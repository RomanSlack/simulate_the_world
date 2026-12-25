//! The joint network ([`crate::joints`]) as solid blocks: the same tree, walked from the block to
//! its place instead of from a point to its block. `joints` bends a point into the network's own
//! coordinates, where every block is a box of integers; [`Network::place`] goes back, so a wall
//! drawn from these boxes breaks along the very joints the surface material draws.
//!
//! One set of planes for three users: the surface (`jn_eval`), wall blocks as geometry
//! (terrain-micro `cliff.rs`) and loose stones (size, axes and hash of the block they came from).

use glam::DVec3;
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, split_metres};

use crate::joints::{self, JointIn, JointOut, LEVELS, TABLE};

/// The network's seed (rockface.slang `j.seed`).
pub const SEED: u32 = 1;
const UNIT: f64 = 1.0 / 4096.0;
/// Bits of the first level's lattice (2^-8 m) and its salts, per set.
pub const ROOT_BITS: [u32; 3] = [14, 15, 13];
pub const ROOT_SALT: [u32; 3] = [0x2545_f491, 0x9e37_79b9, 0x6c8e_9cf5];
/// How far the 32 m and the 2 m noise bend each set's planes (m).
pub const BEND: [[f64; 2]; 3] = [[2.2, 0.05], [2.6, 0.06], [0.9, 0.03]];

/// Whether the terrain pages already hold the relief of the 64 and 20 m blocks (terrain ADR 0092's
/// `rock1` page sets, chosen with `STW_TERRAIN_PAGES`). Then neither the surface material nor the
/// wall blocks add a height at those levels; their joints stay.
pub fn pages_hold_blocks() -> bool {
    std::env::var("STW_TERRAIN_PAGES").is_ok_and(|p| p.contains("rock1"))
}

/// One split along `a`, whose joints lean along `b`: ranges before the split (m).
#[derive(Clone, Copy, Debug, Default)]
struct Lean {
    a: usize,
    b: usize,
    lo: [f64; 2],
    d: [f64; 2],
    lean: f64,
    stray: [f64; 2],
}

/// A joint a block ends at: the level that made it and its hash word (opening, step).
#[derive(Clone, Copy, Debug, Default)]
pub struct Joint {
    pub level: usize,
    pub word: u32,
}

/// One block of the network, a box in the network's coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub level: usize,
    /// Corners, 2^-12 m.
    pub lo: [i64; 3],
    pub hi: [i64; 3],
    /// Hash; the first word is the block's id in [`JointOut::id`].
    pub h: [u32; 3],
    /// The joints below and above, per set.
    pub joints: [[Joint; 2]; 3],
    calm: u32,
    leans: [Lean; 9],
    n: usize,
}

impl Block {
    pub fn mid(&self) -> DVec3 {
        DVec3::from_array(std::array::from_fn(|a| (self.lo[a] + self.hi[a]) as f64 * 0.5 * UNIT))
    }
    pub fn half(&self) -> DVec3 {
        DVec3::from_array(std::array::from_fn(|a| (self.hi[a] - self.lo[a]) as f64 * 0.5 * UNIT))
    }

    fn cut(&self, l: usize, a: usize, b: usize, h: [u32; 3], rnd: u32, f: &mut dyn FnMut(usize, Block)) {
        let di = (self.hi[a] - self.lo[a]) as u32;
        let m = joints::parts(l, a, di, rnd, self.calm);
        let mut c = *self;
        if m > 1 {
            let d = di as f64 * UNIT;
            let sp = d / m as f64;
            c.leans[c.n] = Lean {
                a,
                b,
                lo: [self.lo[a] as f64 * UNIT, self.lo[b] as f64 * UNIT],
                d: [d, (self.hi[b] - self.lo[b]) as f64 * UNIT],
                lean: joints::lean(rnd) as f64 * sp,
                stray: TABLE[l].stray.map(|k| k as f64 * sp),
            };
            c.n += 1;
        }
        let at = |k: u32| self.lo[a] + joints::joint_at(di, m, k, h[k as usize - 1]) as i64;
        for k in 0..m {
            let mut c = c;
            if k > 0 {
                c.lo[a] = at(k);
                c.joints[a][0] = Joint { level: l, word: h[k as usize - 1] };
            }
            if k + 1 < m {
                c.hi[a] = at(k + 1);
                c.joints[a][1] = Joint { level: l, word: h[k as usize] };
            }
            f(k as usize, c);
        }
    }

    /// The blocks of the next level inside this one.
    pub fn split(&self, f: &mut dyn FnMut(Block)) {
        let l = self.level + 1;
        let salt = (l as u32) << 8;
        let (h, rnd) = (self.h[0], pcg3d([self.h[0], self.h[1], salt]));
        self.cut(l, 0, 1, pcg3d([h, salt, 1]), rnd[0], &mut |a, x| {
            let a = a as u32;
            x.cut(l, 1, 0, pcg3d([h, salt | a, 2]), rnd[1] ^ (a * 0x55), &mut |b, y| {
                let ab = a | (b as u32) << 2;
                y.cut(l, 2, 1, pcg3d([h, salt | ab, 3]), rnd[2] ^ (ab * 0x35), &mut |c, mut z| {
                    z.level = l;
                    z.h = pcg3d([h, salt | ab | (c as u32) << 4, 4]);
                    z.calm += joints::quiet(z.h) as u32;
                    f(z);
                });
            });
        });
    }
}

/// The network laid into the ground at its anchor. Points are metres from the anchor along the
/// three joint normals (dip joints, strike joints, beds).
pub struct Network {
    anchor: DVec3,
    axes: [DVec3; 3],
    /// Seeds of the 32 m, 2 m and 8 m noise that bend the planes, as the material binds them.
    seeds: [OctaveSeed3; 3],
}

impl Default for Network {
    fn default() -> Self {
        Self::new()
    }
}

impl Network {
    pub fn new() -> Self {
        let (anchor, axes) = crate::block_frame();
        let q = stw_materials::quartzite_seeds();
        // quartzite.slang QZ_SLOT_CRMASK, QZ_SLOT_JMASK_A, QZ_SLOT_WARP
        let seeds = [19usize, 2, 0].map(|k| {
            let (s, o) = (q[2 * k], q[2 * k + 1]);
            OctaveSeed3 { s: [s[0], s[1], s[2]], off: stw_procgen_core::noise::OctaveSeed([o[0], o[1], o[2]]) }
        });
        Network { anchor, axes, seeds }
    }

    pub fn anchor(&self) -> DVec3 {
        self.anchor
    }
    /// Unit normals of the three sets (ECEF).
    pub fn axes(&self) -> [DVec3; 3] {
        self.axes
    }

    /// The 32 m, 2 m and 8 m noise at `p`: value and gradient per metre (ECEF).
    fn noise(&self, p: DVec3) -> [(f32, glam::Vec3); 3] {
        let e = self.anchor + self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z;
        let q = LatticePoint3::from_metres(e.to_array());
        std::array::from_fn(|k| {
            let s = gnoise3(&q, [13, 9, 11][k], &self.seeds[k]);
            (s.v, glam::Vec3::from_array(s.d) * 256.0)
        })
    }

    /// The blocks of the first level that can reach [lo, hi].
    pub fn roots(&self, lo: DVec3, hi: DVec3, f: &mut dyn FnMut(Block)) {
        // planes are bent by up to 3 m, and joints lean by up to a third of their spacing
        let far = DVec3::new(16.0, 28.0, 7.0);
        let (lo, hi) = (lo - far, hi + far);
        let slabs = |key: u32, a: usize| {
            let (b, salt) = (ROOT_BITS[a], ROOT_SALT[a]);
            let shift = pcg3d([key, salt, 0x51])[0] & ((1 << b) - 1);
            let to = |m: f64| ((m * 256.0).floor() as i32 as u32).wrapping_add(shift) ^ 0x8000_0000;
            let word = |k: u32| pcg3d([k ^ key, salt, 0x52])[0];
            let plane = |k: u32| (((k as i64) << b) + joints::jitter(word(k)) as i64 * (1 << (b - 8)) - 0x8000_0000 - shift as i64) * 16;
            ((to(lo[a]) >> b) - 1..=(to(hi[a]) >> b) + 1)
                .map(|k| (k, plane(k), plane(k + 1), [word(k), word(k + 1)].map(|word| Joint { level: 0, word })))
                .filter(|s| s.2 as f64 * UNIT > lo[a] && (s.1 as f64 * UNIT) < hi[a])
                .collect::<Vec<_>>()
        };
        for x in slabs(SEED, 0) {
            let key = pcg3d([x.0, SEED, 0x53])[0];
            for y in slabs(key, 1) {
                let key = pcg3d([y.0, key, 0x54])[0];
                for z in slabs(key, 2) {
                    let h = pcg3d([z.0, key, 0x55]);
                    f(Block { level: 0, lo: [x.1, y.1, z.1], hi: [x.2, y.2, z.2], h, joints: [x.3, y.3, z.3], calm: joints::quiet(h) as u32, leans: Default::default(), n: 0 });
                }
            }
        }
    }

    /// Where the point `u` (m) of a block's box lies in the ground: undoes `joints`' bend, lean,
    /// bow and stray, youngest first. The noises are taken at the answer, so it is found by
    /// iteration from `near`; a millimetre is left.
    pub fn place(&self, b: &Block, u: DVec3, near: DVec3) -> DVec3 {
        let (mut p, mut last, mut relax) = (near, f64::MAX, 1.0);
        for _ in 0..40 {
            let step = self.step(b, u, p) - p;
            let size = step.abs().max_element();
            p += step * relax;
            if size < 2e-3 {
                break;
            }
            // where the noise is steep the plain step swings past the answer
            if size > 0.6 * last {
                relax = f64::max(0.6 * relax, 0.15);
            }
            last = size;
        }
        p
    }

    /// `place` for many points of a block at once, with the noises of its middle: off by up to
    /// about 5 m at the ends of a 64 m block, 1 m for one of 6 m. For culling.
    pub fn rough(&self, b: &Block, u: &[DVec3]) -> Vec<DVec3> {
        let q = self.step(b, b.mid(), b.mid());
        let n = self.noise(q).map(|n| n.0 as f64);
        u.iter().map(|&u| Self::undo(b, u, n)).collect()
    }

    /// One step of `place`: the answer with the noises of `p`.
    fn step(&self, b: &Block, u: DVec3, p: DVec3) -> DVec3 {
        Self::undo(b, u, self.noise(p).map(|n| n.0 as f64))
    }

    fn undo(b: &Block, u: DVec3, [bend, wiggle, pinch]: [f64; 3]) -> DVec3 {
        let mut v = u;
        for l in b.leans[..b.n].iter().rev() {
            let y = 2.0 * (v[l.b] - l.lo[1]) / l.d[1] - 1.0;
            let k = 4.0 * (l.lean * y + l.stray[0] * pinch + l.stray[1] * wiggle) / l.d[0];
            // t + k t (1 - t) = s
            let s = (v[l.a] - l.lo[0]) / l.d[0];
            let t = 2.0 * s / (1.0 + k + ((1.0 + k) * (1.0 + k) - 4.0 * k * s).max(0.0).sqrt());
            v[l.a] = l.lo[0] + l.d[0] * t;
        }
        DVec3::from_array(std::array::from_fn(|a| v[a] - bend * BEND[a][0] - wiggle * BEND[a][1]))
    }

    /// The surface's own answer at `p`, for a surface of normal `n` seen at footprint `fp` (m):
    /// ids, distance to the nearest joint and block frame per level.
    pub fn at(&self, p: DVec3, n: DVec3, fp: f32) -> JointOut {
        let (q, sub) = split_metres(p.to_array());
        let up = self.anchor.normalize();
        let [bend, wiggle, pinch] = self.noise(p);
        joints::joints(&JointIn {
            p: q,
            sub: DVec3::from_array(sub).as_vec3(),
            frame: self.axes.map(|v| v.as_vec3()),
            n: n.as_vec3(),
            fall: (n * n.dot(up) - up).normalize_or_zero().as_vec3(),
            sun: up.as_vec3(),
            fp,
            skew: glam::Vec3::ZERO,
            bend,
            wiggle,
            pinch,
            seed: SEED,
            levels: LEVELS,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rnd(k: u32, s: u32) -> DVec3 {
        DVec3::from_array(pcg3d([k, s, 77]).map(|x| x as f64 / 4_294_967_296.0))
    }

    /// Every block's inside, placed in the ground, is that block for the surface, at each level;
    /// and its faces are joints there.
    #[test]
    fn boxes_are_the_blocks_the_surface_draws() {
        let net = Network::new();
        let (mut points, mut wrong, mut off, mut worst) = (0, 0, 0, 0.0f64);
        for k in 0..240 {
            let c = (rnd(k, 1) - 0.5) * 3000.0;
            let mut all = vec![];
            net.roots(c, c, &mut |b| all.push(b));
            // one random way down the tree
            for start in 0..all.len().min(6) {
                let mut b = all[start];
                for l in 0..4 {
                    if l > 0 {
                        let mut kids = vec![];
                        b.split(&mut |c| kids.push(c));
                        b = kids[pcg3d([k, l, start as u32])[0] as usize % kids.len()];
                    }
                    for j in 0..4 {
                        let mut t = rnd(k * 64 + start as u32, 9 + 4 * l + j) * 1.96 - 0.98;
                        let q = net.place(&b, b.mid() + t * b.half(), b.mid());
                        let o = net.at(q, DVec3::Z, 1e-4);
                        points += 1;
                        wrong += (o.id[l as usize] != b.h[0]) as u32;
                        // and out to one of its faces
                        t[j as usize % 3] = if j & 1 == 0 { 1.0 } else { -1.0 };
                        let q = net.place(&b, b.mid() + t * b.half(), b.mid());
                        let o = net.at(q, DVec3::Z, 1e-4);
                        let near = o.near[..4].iter().fold(f32::MAX, |a, b| a.min(*b));
                        worst = worst.max(near as f64);
                        off += (near > 0.02) as u32;
                    }
                }
            }
        }
        println!("{points} points: {wrong} in another block; {off} faces over 2 cm off their joint, worst {:.1} mm", worst * 1e3);
        assert!(points > 1000 && wrong * 500 < points, "{wrong} of {points}");
        assert!(off * 500 < points, "{off} of {points}");
    }
}
