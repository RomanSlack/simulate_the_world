//! What each mapped conifer looks like (ADR 0178): its crown is worked out from the light its
//! neighbours leave it, not from a shared profile. For every tree the trees within
//! [`REACH_M`] and the slope itself shade eight compass directions; the crown reaches wide and low
//! toward the open ones, stays short and lifted toward the shaded ones, loses its leader with age
//! and exposure, and leans where the soil creeps. A pure function of the planet-fixed trees, so
//! the traced far crown, the stand and the near instances read one description.

use glam::Vec2;
use stw_procgen_core::noise::pcg3d;

use crate::map::MapTree;
use crate::near::CONIFERS;

/// Neighbours counted (m), and the cells that holds (cells are at least 3.5 m).
pub const REACH_M: f32 = 12.0;
pub const MARGIN: u32 = 4;

/// Shape of the crown's top.
pub const POINTED: u8 = 0;
pub const ROUND: u8 = 1;
pub const BROKEN: u8 = 2;
pub const DEAD_SPIKE: u8 = 3;

/// Ground under a tree, as the shape needs it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Site {
    /// Rise of the ground per metre east and north over about 60 m.
    pub grad: [f32; 2],
    /// Rooted in bare rock (rest class 1).
    pub rock: bool,
}

/// The crown in 32 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crown {
    /// Light from east, north-east, ... south-east (counterclockwise), 0 to 3.
    pub light: [u8; 8],
    pub top: u8,
    /// Share of the crown lost at the top, in 1 / 16.
    pub cut: u8,
    /// Foliage density, 0 thin and sick to 7 full.
    pub dense: u8,
    /// Lean: compass direction (as `light`) and step of [`LEAN`].
    pub lean_to: u8,
    pub lean: u8,
    /// 0 young to 3 old: blunter, coarser boughs.
    pub age: u8,
    pub rock: bool,
}

/// Lean of the stem (m per m of height). Twin in shaders/spires.slang.
pub const LEAN: [f32; 4] = [0.0, 0.04, 0.09, 0.16];

impl Crown {
    pub fn pack(&self) -> u32 {
        let l = self.light.iter().enumerate().fold(0, |a, (k, v)| a | (*v as u32 & 3) << (2 * k));
        l | (self.top as u32) << 16 | (self.cut as u32) << 18 | (self.dense as u32) << 21 | (self.lean_to as u32) << 24 | (self.lean as u32) << 27 | (self.age as u32) << 29 | (self.rock as u32) << 31
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Unit vector of compass direction `k` (east, north).
fn compass(k: usize) -> Vec2 {
    Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4)
}

/// Light left in each direction: `near` holds the neighbours' offsets (m) and how far their tops
/// stand over the middle of this crown (m).
fn light(near: &[(Vec2, f32)], grad: Vec2) -> [f32; 8] {
    std::array::from_fn(|k| {
        let dir = compass(k);
        let mut shade = 0.8 * smoothstep(0.6, 2.2, grad.dot(dir));
        for (o, rise) in near {
            let d = o.length();
            // within about 65 degrees of this direction
            let toward = ((o.dot(dir) / d.max(0.1) - 0.42) / 0.58).max(0.0);
            shade += 1.3 * toward * smoothstep(0.3, 2.2, rise / (d - 1.0).max(0.6));
        }
        (-1.1 * shade).exp()
    })
}

/// Shapes one tree from its neighbours: sets `crown`, `radius_m` (toward the open side),
/// `height_m` where the top is lost, and the near instances' `variant`.
fn shape(t: &mut MapTree, near: &[(Vec2, f32)]) {
    let grad = Vec2::from(t.site.grad);
    let l = light(near, grad);
    let open = l.iter().sum::<f32>() / 8.0;
    let h = pcg3d([t.hash, 17, 5]);
    let h2 = pcg3d([t.hash, 91, 6]);
    let u = [h[0], h[1], h[2], h2[0], h2[1], h2[2]].map(unit);
    let rock = t.site.rock as u32 as f32;
    let snag = t.species as usize >= CONIFERS.len();
    let age = (0.15 + 0.75 * u[0] * (0.6 + 0.6 * t.height_m / 14.0) + 0.25 * rock).clamp(0.0, 1.0);
    let exposed = smoothstep(0.55, 0.95, open);
    let mut c = Crown { rock: t.site.rock, age: (age * 3.99) as u8, ..Default::default() };
    for (k, v) in c.light.iter_mut().enumerate() {
        *v = ((l[k] + (0.18 + 0.5 * rock) * (unit(pcg3d([t.hash, k as u32, 8])[0]) - 0.5)) * 3.0).round().clamp(0.0, 3.0) as u8;
    }
    // Leaders are lost to wind, snow, lightning and beetles: more with age and exposure.
    if u[1] < 0.03 + 0.38 * age * age + 0.22 * exposed * age + 0.25 * rock {
        c.top = if u[2] < 0.5 { ROUND } else if u[2] < 0.8 { BROKEN } else { DEAD_SPIKE };
    } else if age > 0.62 && u[4] < 0.3 {
        c.top = ROUND;
    }
    if c.top >= BROKEN {
        c.cut = (2.0 + 5.0 * u[3]).round() as u8;
    }
    // One in ten is sick; shaded crowns are thin.
    let sick = if unit(pcg3d([t.hash, 23, 9])[1]) < 0.10 { 0.4 } else { 0.0 };
    c.dense = ((0.52 + 0.6 * open.powf(0.6) + 0.3 * (u[5] - 0.5) - sick) * 7.0).round().clamp(1.0, 7.0) as u8;
    // Creeping soil tips stems downslope; anything leans a little.
    let creep = smoothstep(0.45, 1.1, grad.length()) * (1.0 - rock);
    let lean = -grad.normalize_or_zero() * 0.14 * creep * u[4] + Vec2::from_angle(u[5] * std::f32::consts::TAU) * (0.02 + 0.05 * u[3] * u[3] + 0.07 * rock * u[0]);
    c.lean_to = (lean.to_angle() / std::f32::consts::FRAC_PI_4).round().rem_euclid(8.0) as u8 & 7;
    c.lean = LEAN.iter().enumerate().min_by(|a, b| (a.1 - lean.length()).abs().total_cmp(&(b.1 - lean.length()).abs())).unwrap().0 as u8;
    if !snag {
        let sp = &CONIFERS[t.species as usize];
        let median = sp.width.0 * t.height_m.powf(sp.width.1);
        let wide = (0.95 + 0.60 * open) * (0.85 + 0.35 * unit(h2[2])) * (1.0 + 0.25 * age) * (1.0 + (0.7 * unit(h[0].rotate_left(11)) - 0.5) * rock);
        // A lean moves the widest part, a third up, off the stem; the trace looks 4 m around it.
        t.radius_m = (median * wide).min(4.0 - LEAN[c.lean as usize] * 0.35 * t.height_m);
        t.height_m *= match c.top {
            ROUND => 0.88,
            BROKEN => 1.0 - c.cut as f32 / 16.0,
            _ => 1.0,
        };
        t.height_m = t.height_m.max(1.5);
        if t.variant != 3 {
            // the archetype whose width is nearest to the crown's mean over the directions
            let mean = wide * (0.42 + 0.58 * open);
            t.variant = if mean < 0.88 { 0 } else if mean < 1.2 { 1 } else { 2 };
        }
    }
    t.crown = c;
}

/// Shapes the trees of an `n` x `n` window; `axes(ci, cj)` gives the cells' steps in metres east
/// and north. The outer [`MARGIN`] cells lack neighbours and must be dropped by the caller.
pub fn grow(trees: &mut [MapTree], n: usize, axes: impl Fn(u32, u32) -> [Vec2; 2] + Sync) {
    let mut at = vec![u32::MAX; n * n];
    for (k, t) in trees.iter().enumerate() {
        at[t.cj as usize * n + t.ci as usize] = k as u32;
    }
    // Every tree reads its neighbours as they were placed, so the order does not matter.
    let placed: Vec<(MapTree, f32)> = trees.iter().map(|t| (*t, t.ground + t.height_m)).collect();
    let threads = std::env::var("RAYON_NUM_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(6usize).clamp(1, 16);
    let chunk = trees.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for part in trees.chunks_mut(chunk) {
            let (at, placed, axes) = (&at, &placed, &axes);
            s.spawn(move || {
                let mut near = Vec::new();
                for t in part {
                    let [ai, aj] = axes(t.ci, t.cj);
                    let middle = t.ground + 0.35 * t.height_m;
                    near.clear();
                    let m = MARGIN as i64;
                    for y in (t.cj as i64 - m).max(0)..(t.cj as i64 + m + 1).min(n as i64) {
                        for x in (t.ci as i64 - m).max(0)..(t.ci as i64 + m + 1).min(n as i64) {
                            let k = at[y as usize * n + x as usize];
                            if k != u32::MAX && (x, y) != (t.ci as i64, t.cj as i64) {
                                let (q, top) = &placed[k as usize];
                                let d = |a: u32, b: u32, ja: u8, jb: u8| a as f32 - b as f32 + (ja as f32 - jb as f32) / 256.0;
                                let o = ai * d(q.ci, t.ci, q.jit[0], t.jit[0]) + aj * d(q.cj, t.cj, q.jit[1], t.jit[1]);
                                if o.length() < REACH_M {
                                    // a standing dead tree shades little
                                    let dead = q.species as usize >= CONIFERS.len();
                                    near.push((o, (top - middle) * if dead { 0.4 } else { 1.0 }));
                                }
                            }
                        }
                    }
                    shape(t, &near);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(ci: u32, cj: u32, height_m: f32) -> MapTree {
        MapTree { ci, cj, jit: [128, 128], height_m, radius_m: 1.5, species: 2, variant: 1, fade: 0, hash: ci * 71 + cj * 1_237 + 5, ground: 0.0, site: Site::default(), crown: Crown::default() }
    }
    const AXES: [Vec2; 2] = [Vec2::new(4.2, 0.0), Vec2::new(0.0, 4.2)];

    #[test]
    fn a_crown_reaches_toward_the_light() {
        // a wall of tall trees on the west side
        let mut t: Vec<_> = (0..11).map(|j| tree(4, j, 18.0)).chain([tree(5, 5, 9.0)]).collect();
        grow(&mut t, 11, |_, _| AXES);
        let c = t[11].crown;
        assert!(c.light[0] == 3 && c.light[4] == 0, "{c:?}");
    }

    #[test]
    fn crowded_trees_are_slimmer_and_thinner_than_open_ones() {
        let mean = |step: u32| {
            let mut t: Vec<_> = (0..40 * 40).filter(|k| (k % 40) % step == 0 && (k / 40) % step == 0).map(|k| tree(k % 40, k / 40, 12.0)).collect();
            grow(&mut t, 40, |_, _| AXES);
            let n = t.len() as f32;
            (t.iter().map(|t| t.radius_m).sum::<f32>() / n, t.iter().map(|t| t.crown.dense as f32).sum::<f32>() / n)
        };
        let (crowded, open) = (mean(1), mean(5));
        assert!(open.0 > 1.25 * crowded.0 && open.1 > crowded.1 + 0.5, "{crowded:?} {open:?}");
    }

    #[test]
    fn every_kind_of_top_occurs() {
        let mut t: Vec<_> = (0..60 * 60).map(|k| tree(k % 60, k / 60, 6.0 + (k % 13) as f32)).collect();
        grow(&mut t, 60, |_, _| AXES);
        let share = |top: u8| t.iter().filter(|t| t.crown.top == top).count() as f32 / t.len() as f32;
        let s = [0, 1, 2, 3].map(share);
        assert!(s[0] > 0.5 && s[0] < 0.9 && s[1..].iter().all(|v| *v > 0.01), "{s:?}");
    }
}
