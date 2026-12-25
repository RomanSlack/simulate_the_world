//! CPU twin of `shaders/rockblocks.slang` (ADR 0165): the rock as a union of oblique joint blocks,
//! walked cell by cell. Same constants, same integer hashes. Tests hold the staircase to its
//! promises: repeatable, bounded, and with the smooth surface's mean height and light.

use glam::{IVec3, Mat3, Vec3};

/// Block edges over the level's size `s`: strike, down dip, across the beds.
fn shape(s: f32) -> Vec3 {
    Vec3::new(1.0, 1.2 + 1.4 * s / TOP, 0.62)
}
const JITTER: f32 = 0.72;
pub const TOP: f32 = 11.0;
pub const AMP: f32 = 0.30;
const ROOF: f32 = 1.7;

fn hash(a: u32, b: u32, c: u32, s: u32) -> u32 {
    let mut h = a.wrapping_mul(0x8da6_b343) ^ b.wrapping_mul(0xd816_3841) ^ c.wrapping_mul(0xcb1a_b31f) ^ s;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Cell index and bounds along one joint set, in cells.
fn span(v: f32, axis: u32, a: i32, b: i32, seed: u32) -> (i32, f32, f32) {
    let joint = |k: i32| {
        let h = hash(k as u32, (a as u32).wrapping_add(0x2545_f491), (b as u32).wrapping_add(0x6c8e_9cf5), seed.wrapping_add(axis.wrapping_mul(0x9e37_79b9)));
        k as f32 + JITTER * (unit(h) - 0.5)
    };
    let k = (v + 0.5).floor() as i32;
    let p = joint(k);
    if v >= p { (k, p, joint(k + 1)) } else { (k - 1, joint(k - 1), p) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub k: IVec3,
    pub lo: Vec3,
    pub hi: Vec3,
}

/// The block at `v` (cells).
pub fn locate(v: Vec3, seed: u32) -> Cell {
    let (kx, x0, x1) = span(v.x, 0, 0, 0, seed);
    let (kz, z0, z1) = span(v.z, 2, kx, 0, seed);
    let (ky, y0, y1) = span(v.y, 1, kx, kz, seed);
    Cell { k: IVec3::new(kx, ky, kz), lo: Vec3::new(x0, y0, z0), hi: Vec3::new(x1, y1, z1) }
}

fn offset(k: IVec3, seed: u32) -> f32 {
    let own = unit(hash(k.x as u32, k.y as u32, k.z as u32, seed ^ 0x1b87_3593));
    let rib = unit(hash(k.x as u32, k.y.div_euclid(3) as u32, 9, seed.wrapping_add(5)));
    let col = unit(hash(k.x as u32, 3, 7, seed.wrapping_add(11)));
    0.5 * (own - 0.5) + 0.8 * (rib - 0.5) + 1.5 * (col - 0.5) - 1.6 * ((col - 0.86) * 20.0).clamp(0.0, 1.0) + 0.17
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub hit: bool,
    pub t: f32,
    pub axis: usize,
    pub cell: Cell,
}

/// One level of blocks of size `s` (m) under a plane with normal `n` through the origin (joint frame).
pub struct Level {
    pub joints: Mat3, // rows: the three joint normals
    pub s: f32,
    pub amp: f32,
    pub seed: u32,
    /// Height of the origin over the surface.
    pub h0: f32,
    slope: Vec3,
    edges: Mat3,
}

impl Level {
    /// The largest level's joints: the cleft set leans, the cross joints stand near vertical.
    pub fn top_joints() -> Mat3 {
        Mat3::from_cols(Vec3::new(1.0, -0.20, -0.10).normalize(), Vec3::new(0.16, 1.0, 0.90).normalize(), Vec3::Z).transpose()
    }

    pub fn new(joints: Mat3, s: f32, amp: f32, seed: u32, n: Vec3) -> Self {
        let edges = joints.inverse();
        Level { joints, s, amp, seed, h0: 0.0, slope: edges.transpose() * n * s * shape(s), edges }
    }

    /// Area of each set's faces per area of surface, signed by the side they face.
    pub fn areas(&self) -> Vec3 {
        self.slope / (self.s * shape(self.s))
    }

    pub fn solid(&self, c: &Cell) -> bool {
        self.h0 + self.slope.dot(0.5 * (c.lo + c.hi)) < self.amp * offset(c.k, self.seed)
    }

    pub fn walk(&self, x: Vec3, d: Vec3, t0: f32, steps: usize) -> Hit {
        let inv = 1.0 / (self.s * shape(self.s));
        let (v, dv) = (self.joints * x * inv, self.joints * d * inv);
        let eps = 1e-3 * self.s;
        let solid = |c: &Cell| self.solid(c);
        let axis = self.slope.abs().max_position();
        let cell = locate(v + dv * (t0 + eps), self.seed);
        let mut r = Hit { hit: solid(&cell), t: t0, axis, cell };
        // a climbing ray above every possible block has left the rock
        let rise = self.slope.dot(dv);
        let roof = self.top() - self.h0 - self.slope.dot(v);
        for _ in 1..steps {
            if r.hit || rise > 0.0 && rise * r.t > roof {
                break;
            }
            let side = Vec3::select(dv.cmpgt(Vec3::ZERO), r.cell.hi, r.cell.lo);
            let te = ((side - v) / Vec3::select(dv.abs().cmplt(Vec3::splat(1e-6)), Vec3::splat(1e-6), dv)).max(Vec3::splat(r.t));
            r.axis = te.min_position();
            r.t = te[r.axis];
            r.cell = locate(v + dv * (r.t + eps), self.seed);
            r.hit = solid(&r.cell);
        }
        r
    }

    /// Height over the surface no block reaches above.
    pub fn top(&self) -> f32 {
        ROOF * self.amp + 0.5 * (1.0 + JITTER) * self.slope.abs().element_sum()
    }

    /// The block hash that seeds the smaller blocks, and its corner (m).
    pub fn child(&self, c: &Cell) -> (u32, Vec3) {
        (hash(c.k.x as u32, c.k.y as u32, c.k.z as u32, self.seed ^ 0x51ed_270b), self.edges * (c.lo * self.s * shape(self.s)))
    }
}

/// `rb_mean_light`: direct light on the staircase seen from `e`, over the smooth surface's.
pub fn mean_light(l: &Level, e: Vec3, s: Vec3) -> f32 {
    let a = l.areas();
    let sg = Vec3::select(a.cmpge(Vec3::ZERO), Vec3::ONE, Vec3::NEG_ONE);
    let seen = a.abs() * (sg * (l.joints * e)).max(Vec3::ZERO);
    let lit = (sg * (l.joints * s)).max(Vec3::ZERO);
    (seen.dot(lit) / seen.element_sum().max(1e-3) / a.abs().dot(lit).max(1e-3)).clamp(0.3, 1.7)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normals() -> [Vec3; 5] {
        [Vec3::new(0.01, 0.12, 0.99), Vec3::new(0.5, 0.2, 0.8), Vec3::new(-0.6, 0.5, 0.6), Vec3::new(0.1, -0.7, 0.7), Vec3::new(0.95, 0.1, 0.3)].map(|n| n.normalize())
    }

    /// Points on the plane with normal n, from an integer sequence.
    fn points(n: Vec3, count: u32, spread: f32) -> impl Iterator<Item = Vec3> {
        let (a, b) = n.any_orthonormal_pair();
        (0..count).map(move |i| a * (unit(hash(i, 1, 2, 3)) - 0.5) * spread + b * (unit(hash(i, 4, 5, 6)) - 0.5) * spread)
    }

    fn level(n: Vec3) -> Level {
        Level::new(Level::top_joints(), TOP, AMP * TOP, 0x1f3d_5b79, n)
    }

    #[test]
    fn blocks_are_repeatable_and_addressed_by_integers() {
        // two rays into one block find the same block, bounds and child seed
        let l = level(normals()[0]);
        let n = normals()[0];
        let mut same = 0;
        for x in points(n, 2000, 300.0) {
            let h = l.walk(x + n * l.top(), -n, 0.0, 12);
            assert_eq!(h, l.walk(x + n * l.top(), -n, 0.0, 12));
            assert!(h.hit);
            let c = locate(0.5 * (h.cell.lo + h.cell.hi), l.seed);
            assert_eq!(c, h.cell, "a block's centre lies in it");
            same += (l.child(&c) == l.child(&h.cell)) as u32;
        }
        assert_eq!(same, 2000);
        // pinned: a change here moves every block on the planet
        let c = locate(Vec3::new(3.3, -7.1, 12.8), 0x1f3d_5b79);
        assert_eq!((c.k, l.child(&c).0), (IVec3::new(3, -8, 12), 0x2d16_95a5));
    }

    #[test]
    fn staircase_is_bounded_and_keeps_its_mean_height() {
        for n in normals() {
            let l = level(n);
            let (mut sum, mut worst, mut miss) = (0.0f64, 0.0f32, 0);
            let count = 20_000;
            for x in points(n, count, 2000.0) {
                // the shader stops after RB_EYE_STEPS = 10 cells and shows the smooth face
                let h = l.walk(x + n * l.top(), -n, 0.0, 10);
                if !h.hit {
                    miss += 1;
                    continue;
                }
                let y = l.top() - h.t;
                worst = worst.max(y.abs());
                sum += y as f64;
            }
            let mean = sum / (count - miss) as f64;
            eprintln!("n {n:?}: mean {mean:.3} m, largest {worst:.2} m of bound {:.2}, missed {miss}", l.top());
            assert!(miss * 200 < count, "{miss} of {count} rays run out of steps");
            assert!(worst <= l.top() * 1.001);
            assert!(mean.abs() < 0.12 * TOP as f64, "mean height {mean} m at {n:?}");
        }
    }

    /// The far mean of the light is the mean of the walked blocks (ADR 0010).
    #[test]
    fn far_light_is_the_mean_of_the_near_light() {
        let s = Vec3::new(0.778, -0.007, 0.628).normalize();
        for (n, e) in normals().into_iter().zip([Vec3::new(0.14, -0.8, 0.59), Vec3::new(0.3, -0.5, 0.8), Vec3::new(-0.3, 0.1, 0.9), Vec3::new(0.6, -0.5, 0.6), Vec3::new(0.7, -0.6, 0.3)]) {
            let e = e.normalize();
            if n.dot(s) < 0.1 {
                continue;
            }
            let l = level(n);
            let (mut sum, count) = (0.0, 20_000);
            for x in points(n, count, 2000.0) {
                let h = l.walk(x + e * (l.top() / e.dot(n)), -e, 0.0, 24);
                let f = l.joints.row(h.axis) * (l.joints.row(h.axis).dot(e)).signum();
                let p = x + e * (l.top() / e.dot(n) - h.t) + f * 2e-3 * l.s;
                if f.dot(s) > 0.0 && !l.walk(p, s, 0.0, 12).hit {
                    sum += f.dot(s);
                }
            }
            let near = sum / count as f32 / n.dot(s);
            let far = mean_light(&l, e, s);
            eprintln!("n {n:?}: walked {near:.3}, analytic {far:.3}");
            assert!((near - far).abs() < 0.1, "light {near} walked, {far} from afar at {n:?}");
        }
    }

    /// Every pixel decides with its own tangent plane. On a curved face two neighbours must still
    /// agree on a block, or its edge sparkles.
    #[test]
    fn neighbours_agree_on_a_block_where_the_face_curves() {
        for r in [30.0f32, 60.0] {
            let (mut differ, count) = (0, 20_000u32);
            for i in 0..count {
                let at = |a: f32, b: f32| Vec3::new(a, b, 1.0).normalize();
                let (a, b) = (0.8 * unit(hash(i, 1, 1, 1)) - 0.4, 0.8 * unit(hash(i, 2, 2, 2)) - 0.4);
                let plane = |n: Vec3| Level { h0: -r, ..level(n) }; // the sphere |x| = r
                let (n1, n2) = (at(a, b), at(a + 0.2 / r, b));
                let (l1, l2) = (plane(n1), plane(n2));
                let h = l1.walk(n1 * (r + l1.top()), -n1, 0.0, 12);
                differ += (h.hit && !l2.solid(&h.cell)) as u32;
            }
            eprintln!("radius {r} m: {differ} of {count} blocks exist for one of two pixels 0.2 m apart only");
            assert!(differ * 100 < count);
        }
    }
}
