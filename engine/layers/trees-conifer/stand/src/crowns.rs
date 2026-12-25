//! What each mapped conifer looks like (ADR 0178): its crown is worked out from the light its
//! neighbours leave it, not from a shared profile. For every tree the trees within
//! [`REACH_M`] and the slope itself shade eight compass directions; the crown reaches wide and low
//! toward the open ones, stays short and lifted toward the shaded ones, loses its leader with age
//! and exposure, and leans where the soil creeps. A pure function of the planet-fixed trees, so
//! the traced far crown, the stand and the near instances read one description.

use glam::Vec2;
use stw_procgen_core::noise::pcg3d;

use crate::groups::above;
use crate::map::MapTree;
use crate::near::CONIFERS;

/// Neighbours counted (m), and the cells that holds (cells are at least 3.5 m).
pub const REACH_M: f32 = 12.0;
pub const MARGIN: u32 = 4;
/// Cells per side of the planet-fixed blocks that keep their crown area ([`settle`]): the parent
/// blocks of the groups (ADR 0166), about 36 m.
pub const SIDE: u32 = 8;
/// Crown radius on a dark side over an open one. Twin in shaders/crown_form.slang.
pub const DARK: f32 = 0.42;
/// Widest reach of a crown (m), as before the shaping (the far trace looks one cell to each side
/// of its ray), and the largest radius the map's 8 bits hold.
const MAX_REACH_M: f32 = 4.0;
const MAX_RADIUS_M: f32 = 5.1;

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
    /// The height is the lidar's: what stands there, losses included.
    pub measured: bool,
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

/// Lean of the stem (m per m of height). Twin in shaders/crown_form.slang.
pub const LEAN: [f32; 4] = [0.0, 0.04, 0.09, 0.16];

impl Crown {
    /// Height the crown grew to over the height it stands at (shaders/crown_form.slang, `crown_top`).
    pub fn whole(&self) -> f32 {
        if self.top == BROKEN { 1.0 / (1.0 - self.cut as f32 / 16.0) } else { 1.0 }
    }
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
        *v = ((l[k] + 0.18 * (unit(pcg3d([t.hash, k as u32, 8])[0]) - 0.5)) * 3.0).round().clamp(0.0, 3.0) as u8;
    }
    // Leaders are lost to wind, snow, lightning and beetles: more with age and exposure.
    if u[1] < 0.03 + 0.38 * age * age + 0.22 * exposed * age + 0.25 * rock {
        c.top = if u[2] < 0.5 { ROUND } else if u[2] < 0.8 { BROKEN } else { DEAD_SPIKE };
    } else if age > 0.62 && u[4] < 0.5 {
        c.top = ROUND;
    }
    if c.top >= BROKEN {
        c.cut = (2.0 + 5.0 * u[3]).round() as u8;
    }
    // One in ten is sick; shaded crowns are thin.
    let sick = if unit(pcg3d([t.hash, 23, 9])[1]) < 0.10 { 0.4 } else { 0.0 };
    c.dense = ((0.35 + 0.75 * open.powf(0.6) + 0.3 * (u[5] - 0.5) - sick) * 7.0).round().clamp(1.0, 7.0) as u8;
    // Creeping soil tips stems downslope; anything leans a little.
    let creep = smoothstep(0.45, 1.1, grad.length()) * (1.0 - rock);
    let lean = -grad.normalize_or_zero() * 0.14 * creep * u[4] + Vec2::from_angle(u[5] * std::f32::consts::TAU) * (0.02 + 0.05 * u[3] * u[3] + 0.07 * rock * u[0]);
    c.lean_to = (lean.to_angle() / std::f32::consts::FRAC_PI_4).round().rem_euclid(8.0) as u8 & 7;
    c.lean = LEAN.iter().enumerate().min_by(|a, b| (a.1 - lean.length()).abs().total_cmp(&(b.1 - lean.length()).abs())).unwrap().0 as u8;
    if !snag {
        let sp = &CONIFERS[t.species as usize];
        let median = sp.width.0 * t.height_m.powf(sp.width.1);
        let wide = (0.95 + 0.60 * open) * (0.85 + 0.35 * unit(h2[2])) * (1.0 + 0.25 * age) * (1.0 + 0.12 * rock);
        t.radius_m = median * wide;
        // Both placements made trees on rock shorter already, and a measured height is what stands.
        if !t.site.measured {
            t.height_m *= match c.top {
                ROUND => 0.88,
                BROKEN => 1.0 - c.cut as f32 / 16.0,
                _ => 1.0,
            };
        }
        t.height_m = t.height_m.max(1.5);
        if t.variant != 3 {
            // The near archetype whose live crown starts no higher than this one's lowest side.
            t.variant = [0, 0, 1, 2][*c.light.iter().max().unwrap() as usize];
        }
    }
    t.crown = c;
}

/// Crown radius toward a direction of light step `v`, over the crown's radius.
fn reach(v: u8) -> f32 {
    DARK + (1.0 - DARK) * v as f32 / 3.0
}

/// Mean of the squared reach over the eight directions and the smooth steps between them.
pub(crate) fn reach2(light: &[u8; 8]) -> f32 {
    let e = light.map(reach);
    (0..8).map(|k| (e[k], e[(k + 1) & 7] - e[k])).map(|(a, d)| a * a + a * d + d * d * (13.0 / 35.0)).sum::<f32>() / 8.0
}

/// Gives every block back the crown area its trees were placed with (`asked`, radius squared):
/// the cover is the data's (AGENTS.md rule 4), the neighbours only share it out.
fn settle(trees: &mut [MapTree], asked: &[f32], origin: [u32; 2]) {
    let key = |t: &MapTree| ((origin[0] + t.ci) / SIDE, (origin[1] + t.cj) / SIDE);
    let live = |t: &MapTree| (t.species as usize) < CONIFERS.len();
    let mut sums: std::collections::HashMap<(u32, u32), [f32; 2]> = Default::default();
    for (t, a) in trees.iter().zip(asked).filter(|(t, _)| live(t)) {
        let s = sums.entry(key(t)).or_default();
        s[0] += a;
        s[1] += t.radius_m * t.radius_m * reach2(&t.crown.light) * above(t.height_m);
    }
    for t in trees.iter_mut().filter(|t| live(t)) {
        let [a, s] = sums[&key(t)];
        let widest = reach(*t.crown.light.iter().max().unwrap());
        // A lean moves the widest part (about a third up) off the stem.
        let room = MAX_REACH_M - LEAN[t.crown.lean as usize] * 0.35 * t.height_m;
        t.radius_m = (t.radius_m * (a / s).sqrt()).min(room / widest).min(MAX_RADIUS_M);
    }
}

/// Shapes the trees of an `n` x `n` window; `origin` is the window's first cell,
/// `axes(ci, cj)` gives the cells' steps in metres east and north. The outer [`MARGIN`] cells lack
/// neighbours, and blocks cut by the window's edge are settled wrongly: the caller drops both.
pub fn grow(trees: &mut [MapTree], n: usize, origin: [u32; 2], axes: impl Fn(u32, u32) -> [Vec2; 2] + Sync) {
    let mut at = vec![u32::MAX; n * n];
    for (k, t) in trees.iter().enumerate() {
        at[t.cj as usize * n + t.ci as usize] = k as u32;
    }
    // Every tree reads its neighbours as they were placed, so the order does not matter.
    let asked: Vec<f32> = trees.iter().map(|t| t.radius_m * t.radius_m * above(t.height_m)).collect();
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
    settle(trees, &asked, origin);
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
        grow(&mut t, 11, [0, 0], |_, _| AXES);
        let c = t[11].crown;
        assert!(c.light[0] == 3 && c.light[4] == 0, "{c:?}");
    }

    #[test]
    fn crowded_trees_are_thinner_and_the_edge_reaches_out() {
        let dense = |step: u32| {
            let mut t: Vec<_> = (0..40 * 40).filter(|k| (k % 40) % step == 0 && (k / 40) % step == 0).map(|k| tree(k % 40, k / 40, 12.0)).collect();
            grow(&mut t, 40, [0, 0], |_, _| AXES);
            t.iter().map(|t| t.crown.dense as f32).sum::<f32>() / t.len() as f32
        };
        assert!(dense(5) > dense(1) + 0.5);
        // a stand that ends at column 20: how far its crowns reach east
        let mut t: Vec<_> = (0..40 * 21).map(|k| tree(k % 21, k / 21, 12.0)).collect();
        grow(&mut t, 40, [0, 0], |_, _| AXES);
        let east = |ci: u32| t.iter().filter(|t| t.ci == ci).map(|t| t.radius_m * reach(t.crown.light[0])).sum::<f32>() / 40.0;
        assert!(east(20) > 1.25 * east(18), "{} {}", east(20), east(18));
    }

    #[test]
    fn shaping_keeps_each_blocks_crown_area() {
        // Mixed heights, closed and open: the crown area the placement gave a block of 8 x 8 cells.
        for step in [1, 2] {
            let mut t: Vec<_> = (0..48 * 48).filter(|k| (k % 48) % step == 0).map(|k| tree(k % 48, k / 48, 5.0 + (k * 7 % 13) as f32)).collect();
            for t in &mut t {
                t.radius_m = CONIFERS[2].width.0 * t.height_m.powf(CONIFERS[2].width.1);
            }
            let mut area = [[0.0f32; 2]; 36];
            let block = |t: &MapTree| (t.ci / SIDE + t.cj / SIDE * 6) as usize;
            t.iter().for_each(|t| area[block(t)][0] += t.radius_m * t.radius_m * above(t.height_m));
            grow(&mut t, 48, [0, 0], |_, _| AXES);
            t.iter().for_each(|t| area[block(t)][1] += t.radius_m * t.radius_m * reach2(&t.crown.light) * above(t.height_m));
            for [asked, got] in area {
                assert!((got / asked - 1.0).abs() < 0.05, "step {step}: asked {asked}, got {got}");
            }
        }
    }

    #[test]
    fn every_kind_of_top_occurs() {
        let mut t: Vec<_> = (0..60 * 60).map(|k| tree(k % 60, k / 60, 6.0 + (k % 13) as f32)).collect();
        grow(&mut t, 60, [0, 0], |_, _| AXES);
        let share = |top: u8| t.iter().filter(|t| t.crown.top == top).count() as f32 / t.len() as f32;
        let s = [0, 1, 2, 3].map(share);
        assert!(s[0] > 0.5 && s[0] < 0.9 && s[1..].iter().all(|v| *v > 0.01), "{s:?}");
    }

    /// shaders/crown_form.slang is the crown of both forms. Its text is also C++, so it runs here:
    /// it must read what [`Crown::pack`] wrote, have the area [`settle`] counts, and put the edge
    /// of a near archetype on the edge of the traced crown.
    #[test]
    fn near_and_far_crowns_share_one_envelope() {
        use std::process::Command;
        if Command::new("c++").arg("--version").output().is_err() {
            eprintln!("skipped: no c++ compiler");
            return;
        }
        let crowns: Vec<Crown> = (0..400u32)
            .map(|k| {
                let h = pcg3d([k, 5, 9]);
                Crown { light: std::array::from_fn(|i| (h[0] >> (2 * i) & 3) as u8), top: (k % 4) as u8, cut: if k % 4 >= 2 { (2 + h[1] % 6) as u8 } else { 0 }, dense: 5, lean_to: (h[2] & 7) as u8, lean: (h[2] >> 3 & 3) as u8, age: (h[2] >> 5 & 3) as u8, rock: h[2] >> 7 & 7 == 0 }
            })
            .collect();
        let words: Vec<String> = crowns.iter().map(|c| format!("{}u", c.pack())).collect();
        let code = format!(
            "#include <cmath>\n#include <cstdio>\ntypedef unsigned uint;\n#define float double\n\
             struct float3 {{ float v[3]; float3(float a, float b, float c) : v{{a, b, c}} {{}} float operator[](int i) const {{ return v[i]; }} }};\n\
             struct float4 {{ float v[4]; float4(float a, float b, float c, float d) : v{{a, b, c, d}} {{}} float operator[](int i) const {{ return v[i]; }} }};\n\
             using std::abs; using std::pow; using std::floor;\n\
             static float min(float a, float b) {{ return a < b ? a : b; }}\nstatic float max(float a, float b) {{ return a > b ? a : b; }}\n\
             static float clamp(float x, float a, float b) {{ return min(max(x, a), b); }}\n{}\n\
             static const uint W[] = {{ {} }};\n\
             int main() {{ for (uint n = 0; n < sizeof(W) / 4; n++) {{ uint cr = W[n], kind = n / 4 % 4; double area = 0, off = 0, back = 0; int seen = 0;\n\
             for (int k = 0; k < 180; k++) {{ double az = (k + .5) * 3.14159265358979 / 90, light = crown_light(cr, crown_sector(cos(az), sin(az)));\n\
             double H = 14, R = 1.9, foot = crown_foot(cr, kind, light, .013), P = crown_top(cr), a = OUTLINE[kind][0], b = OUTLINE[kind][1];\n\
             double e = DARK + (1 - DARK) * light; area += e * e / 180;\n\
             for (uint form = 0; form < 4; form++) for (int i = 1; i < 20; i++) {{ double Ha = H * max(P, 1.), Ra = 2.2, z = i / 20. * H;\n\
             if (z < Ha * CROWN_BASE[kind][form] || !crown_leafy(cr, kind, H, light, z)) continue;\n\
             double own = plain_width(kind, form, Ha, Ra, z), want = crown_width(cr, kind, H, R, light, foot, z), last = 0;\n\
             if (own < .25 || want < .25 || want > 3.5 * own) continue; seen++;\n\
             off = max(off, abs(near_radius(cr, kind, form, Ha, Ra, H, R, light, z, own) - want));\n\
             off = max(off, abs(near_radius(0u, kind, form, Ha, Ra, Ha, R, light, z, own) - plain_width(kind, form, Ha, R, z)));\n\
             back = max(back, abs(near_radius(cr, kind, form, Ha, Ra, H, R, light, .9 * Ha, .0015 * Ha) - .0015 * Ha) - 1e-9);\n\
             for (int j = 1; j <= 20; j++) {{ double r = near_radius(cr, kind, form, Ha, Ra, H, R, light, z, own * j / 20); back = max(back, last - r); last = r; }} }} }}\n\
             printf(\"%g %g %g %g %d\\n\", crown_top(cr), area, off, back, seen); }} }}\n",
            include_str!("../shaders/crown_form.slang"),
            words.join(", ")
        );
        let base = std::env::temp_dir().join("stw-crown-form");
        let cpp = base.with_extension("cpp");
        std::fs::write(&cpp, code).unwrap();
        let built = Command::new("c++").arg("-O1").arg(&cpp).arg("-o").arg(&base).output().unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        let out = String::from_utf8(Command::new(&base).output().unwrap().stdout).unwrap();
        assert_eq!(out.lines().count(), crowns.len());
        let (mut worst, mut bias) = ([0.0f32; 3], 0.0);
        for (l, c) in out.lines().zip(&crowns) {
            let v: Vec<f32> = l.split(' ').map(|x| x.parse().unwrap()).collect();
            assert!((v[0].max(1.0) - c.whole()).abs() < 1e-4, "{l}: {c:?}");
            assert!(v[4] > 0.0, "{l}: nothing compared for {c:?}");
            bias += (v[1] / reach2(&c.light) - 1.0) / crowns.len() as f32;
            worst = [worst[0].max((v[1] / reach2(&c.light) - 1.0).abs()), worst[1].max(v[2]), worst[2].max(v[3])];
        }
        eprintln!("crown area off by {:.1} % on average, {:.1} % at most, near edge by {:.4} m, folds {:.4} m", 100.0 * bias, 100.0 * worst[0], worst[1], worst[2]);
        // One crown may differ (the shader turns by the diamond angle, not the true one), cover may not.
        assert!(bias.abs() < 0.01 && worst[0] < 0.12 && worst[1] < 0.02 && worst[2] < 1e-4, "{worst:?}");
    }

    /// What the map's radius corrects in the near trees: an archetype scaled by height alone.
    #[test]
    fn archetypes_alone_miss_the_maps_width() {
        use crate::near::crown_dims;
        let lib = crate::shoots::library();
        let (mut lo, mut hi) = (f32::MAX, 0.0f32);
        for s in 0..CONIFERS.len() {
            for (v, k) in (0..4).flat_map(|v| (0..=40).map(move |k| (v, k))) {
                let h = if v == 3 { 1.8 + 0.12 * k as f32 } else { 5.0 + 0.55 * k as f32 };
                let a = &lib[crate::shoots::archetype_of(s as u32, v, h) as usize].arch;
                let near = a.crown_r.x * h / a.height_m / crown_dims(&CONIFERS[s], v, h).0;
                (lo, hi) = (lo.min(near), hi.max(near));
            }
        }
        eprintln!("near crown over the map's width, unfitted: {lo:.2} to {hi:.2}");
        assert!(lo < 0.95 && hi > 1.1);
    }
}
