//! Gambel oak and maple clumps as grown plants (ADR 0180): a few multi-stem forms, once per run,
//! from integer hashes. Ramets rise together from a small root patch, crooked and leaning out;
//! boughs carry tufts of shoots on the canopy's skin; every shoot ends in a rosette of leaves
//! (Gambel oak sets its leaves at the twig tips). The inside stays bare wood and shade.
//!
//! One form is [`STRIDE`] records: wood, leaves, rosettes, tufts. Each group is ordered so that
//! its first k records are spread over the whole clump: a level of detail is a prefix.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use stw_procgen_core::noise::pcg3d;

pub const FORMS: usize = 8;
/// Records per form; the shader repeats these (`tests::shader_constants_match`).
pub const WOOD: usize = 96;
pub const TUFTS: usize = 64;
pub const ROSETTES: usize = 512;
pub const LEAVES: usize = 4096;
pub const STRIDE: usize = WOOD + LEAVES + ROSETTES + TUFTS;
/// The first tufts are wide domes in the middle of the clump: the shade behind the shell.
const CORES: usize = 2;
/// Voxels of the leaf area grid along each side of the box [`BOX_R`] radii wide.
const GRID: usize = 18;
const BOX_R: f32 = 1.35;
const BOX_H: f32 = 1.25;
/// Largest optical depth the light bytes hold.
pub const TAU_MAX: f32 = 8.0;

/// Wood: `a` first node and its radius, `b` second node and its radius (float bits).
/// Others: `a` centre (leaf: stalk) and size (m); `b` normal, direction, light, look.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Elem {
    pub a: [f32; 4],
    pub b: [u32; 4],
}

/// Nominal height, radius, foot of the foliage (share of the height), ramets, share of the
/// tufts on the sides, leaf length (m).
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub h: f32,
    pub r: f32,
    pub base: f32,
    stems: usize,
    sides: f32,
    leaf: f32,
}

/// 0 to 2: tall thicket inside, 3 and 4: middle height, 5: low brush, 6 and 7: the rim of a
/// clone, leafy to the ground.
pub const SPECS: [Spec; FORMS] = [
    Spec { h: 4.6, r: 1.75, base: 0.45, stems: 7, sides: 0.28, leaf: 0.112 },
    Spec { h: 4.6, r: 1.70, base: 0.52, stems: 5, sides: 0.24, leaf: 0.112 },
    Spec { h: 4.4, r: 1.80, base: 0.36, stems: 8, sides: 0.32, leaf: 0.112 },
    Spec { h: 2.8, r: 1.50, base: 0.24, stems: 8, sides: 0.34, leaf: 0.104 },
    Spec { h: 2.8, r: 1.45, base: 0.14, stems: 7, sides: 0.40, leaf: 0.104 },
    Spec { h: 1.3, r: 1.05, base: 0.04, stems: 9, sides: 0.42, leaf: 0.086 },
    Spec { h: 2.8, r: 1.60, base: 0.03, stems: 8, sides: 0.50, leaf: 0.104 },
    Spec { h: 2.3, r: 1.55, base: 0.03, stems: 6, sides: 0.50, leaf: 0.100 },
];

fn rnd(form: usize, i: usize, k: u32) -> Vec3 {
    let h = pcg3d([form as u32 ^ 0x5bd1_e995, i as u32, k]);
    Vec3::from_array(h.map(|x| (x >> 8) as f32 / 16_777_216.0))
}
fn sphere(a: f32, b: f32) -> Vec3 {
    let z = 2.0 * a - 1.0;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let t = std::f32::consts::TAU * b;
    Vec3::new(r * t.cos(), r * t.sin(), z)
}
pub fn snorm10(v: Vec3) -> u32 {
    let q = |x: f32| ((x.clamp(-1.0, 1.0) * 511.0).round() as i32 & 1023) as u32;
    q(v.x) | q(v.y) << 10 | q(v.z) << 20
}

/// Leaf area per volume on a grid, for the light inside the clump.
struct Density {
    lo: Vec3,
    cell: Vec3,
    v: Vec<f32>,
}

impl Density {
    fn at(&self, p: Vec3) -> f32 {
        let q = (p - self.lo) / self.cell;
        if q.min_element() < 0.0 || q.max_element() >= GRID as f32 {
            return 0.0;
        }
        let i = q.as_uvec3();
        self.v[(i.z as usize * GRID + i.y as usize) * GRID + i.x as usize]
    }
    /// Optical depth from `p` along `d` (leaves at random: half their area).
    fn depth(&self, p: Vec3, d: Vec3) -> f32 {
        let step = 0.8 * self.cell.min_element();
        (0..64).map(|k| self.at(p + d * (step * (k as f32 + 1.0)))).sum::<f32>() * 0.5 * step
    }
    /// Light at `p`: optical depth toward a direction d as max(m + b.d, 0) in four bytes, and
    /// the share of the sky seen.
    fn light(&self, p: Vec3) -> (u32, f32) {
        let s = 1.0 / 3f32.sqrt();
        let dirs = (0..14).map(|i| match i {
            0..6 => Vec3::from_array(std::array::from_fn(|a| if a == i / 2 { 1.0 - 2.0 * (i % 2) as f32 } else { 0.0 })),
            _ => Vec3::from_array(std::array::from_fn(|a| if (i - 6) >> a & 1 == 0 { s } else { -s })),
        });
        let (mut m, mut b, mut sky, mut w) = (0.0, Vec3::ZERO, 0.0, 0.0);
        for d in dirs {
            let t = self.depth(p, d).min(TAU_MAX);
            m += t / 14.0;
            b += d * (t * 3.0 / 14.0);
            let up = (d.z + 0.15).max(0.0);
            sky += up * (-t).exp();
            w += up;
        }
        let q = |x: f32| ((x / TAU_MAX).clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        (u32::from_le_bytes([q(m), q(b.x), q(b.y), q(b.z)]), sky / w)
    }
}

/// The records of one form.
pub fn grow(form: usize) -> Vec<Elem> {
    let s = SPECS[form];
    let golden = 2.399_963_f32;
    // tufts: on top of the canopy and down its sides, the top uneven, some shoots well above it
    let own = TUFTS - CORES;
    let on_side = (s.sides * own as f32) as usize;
    let mut tufts: Vec<(Vec3, Vec3, f32)> = Vec::with_capacity(TUFTS);
    for k in 0..CORES {
        let z = [0.60, 0.42][k];
        tufts.push((Vec3::new(0.0, 0.0, (s.base + (1.0 - s.base) * z) * s.h - 0.1 * s.h), Vec3::Z, [0.70, 0.84][k] * s.r));
    }
    for i in 0..own {
        let k = (i * 37 + 11) % own; // spread the prefix
        let h = rnd(form, k, 1);
        let g = rnd(form, k, 2);
        let a = golden * k as f32 + 1.1 * (h.x - 0.5) + rnd(form, 0, 9).x * 6.0;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        // the outline is no circle: two or three lobes
        let lobe = 1.0 + 0.16 * (2.0 * a + 6.0 * rnd(form, 1, 9).x).sin() + 0.10 * (3.0 * a + 6.0 * rnd(form, 2, 9).x).sin();
        let (p, n) = if k >= on_side {
            let rho = ((k - on_side) as f32 + 0.5) / (own - on_side) as f32;
            let rho = rho.sqrt() * 0.93;
            let tall = if g.x < 0.16 { 1.04 + 0.10 * g.y } else { 0.80 + 0.20 * h.y };
            let z = s.h * tall * (1.0 - 0.52 * rho.powf(2.2)); // a dome: valleys where two clumps meet
            (out * (rho * lobe * s.r) + Vec3::Z * z, out * rho * 0.9 + Vec3::Z * 0.9)
        } else {
            let f = (k as f32 + 0.5) / on_side as f32;
            let z = s.h * (s.base + (0.62 - s.base).max(0.1) * (0.15 + 0.85 * f));
            let rho = 0.80 + 0.26 * h.z;
            (out * (rho * lobe * s.r) + Vec3::Z * z, out + Vec3::Z * 0.30)
        };
        let n = (n.normalize() + 0.45 * sphere(g.y, g.z)).normalize();
        tufts.push((p, n, (0.21 + 0.17 * h.z) * s.r / 1.5 * if g.x < 0.16 && k >= on_side { 0.75 } else { 1.0 }));
    }
    // shoots, and the leaves at their tips
    let per = ROSETTES / TUFTS;
    let mut shoots: Vec<(Vec3, Vec3, f32)> = Vec::with_capacity(ROSETTES);
    for j in 0..per {
        for (t, (c, n, r)) in tufts.iter().enumerate() {
            let h = rnd(form, j * TUFTS + t, 3);
            let d = (*n * 0.85 + sphere(h.x, h.y)).normalize();
            let r = if t < CORES { 0.8 * r } else { *r };
            let p = *c + d * r * (0.62 + 0.55 * h.z);
            shoots.push((Vec3::new(p.x, p.y, p.z.max(0.05)), (d + Vec3::Z * 0.35).normalize(), s.leaf * (2.0 + 0.6 * h.z)));
        }
    }
    let each = LEAVES / ROSETTES;
    let mut leaves: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::with_capacity(LEAVES);
    for l in 0..each {
        for (i, (c, d, _)) in shoots.iter().enumerate() {
            let h = rnd(form, i * each + l, 4);
            let g = rnd(form, i * each + l, 5);
            let e = d.cross(if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalize();
            let f = d.cross(e);
            let a = golden * l as f32 + 6.283 * rnd(form, i, 6).x + 0.7 * (h.x - 0.5);
            let side = e * a.cos() + f * a.sin();
            let along = (side + *d * (0.55 - 0.9 * h.y) - Vec3::Z * 0.15).normalize();
            let n = *d + Vec3::Z * 0.45 + 0.75 * sphere(g.x, g.y);
            let n = (n - along * n.dot(along)).normalize_or(e);
            leaves.push((*c - *d * (0.12 * h.z) + side * 0.012, n, along, s.leaf * (0.72 + 0.5 * g.z)));
        }
    }
    let lo = Vec3::new(-BOX_R * s.r, -BOX_R * s.r, 0.0);
    let cell = Vec3::new(2.0 * BOX_R * s.r, 2.0 * BOX_R * s.r, BOX_H * s.h) / GRID as f32;
    let mut den = Density { lo, cell, v: vec![0.0; GRID.pow(3)] };
    for (p, _, along, len) in &leaves {
        let q = ((*p + *along * 0.5 * *len - lo) / cell).clamp(Vec3::ZERO, Vec3::splat(GRID as f32 - 0.01)).as_uvec3();
        den.v[(q.z as usize * GRID + q.y as usize) * GRID + q.x as usize] += LEAF_FILL * len * len / cell.element_product();
    }
    let record = |p: Vec3, size: f32, n: Vec3, along: Vec3, probe: Vec3, key: usize| {
        let (light, sky) = den.light(probe);
        let h = rnd(form, key, 7);
        let b8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
        Elem { a: [p.x, p.y, p.z, size], b: [snorm10(n), snorm10(along), light, b8(sky) | b8(h.x) << 8 | b8(h.y) << 16 | b8(h.z) << 24] }
    };
    let mut out = wood(form, &s, &tufts);
    out.extend(leaves.iter().enumerate().map(|(i, (p, n, a, len))| record(*p, *len, *n, *a, *p + *a * 0.5 * *len, i)));
    out.extend(shoots.iter().enumerate().map(|(i, (p, d, size))| record(*p, *size, *d, sphere(rnd(form, i, 8).x, rnd(form, i, 8).y), *p + *d * 0.05, 10_000 + i)));
    out.extend(tufts.iter().enumerate().map(|(i, (p, n, r))| record(*p, *r, *n, Vec3::X, *p + *n * (0.45 * *r), 20_000 + i)));
    assert_eq!(out.len(), STRIDE);
    out
}

/// Area of a lobed blade over its length squared (width 0.65, two thirds of its box).
pub const LEAF_FILL: f32 = 0.65 * 0.66;

/// Ramets of five crooked pieces each, then boughs from them to the tufts.
fn wood(form: usize, s: &Spec, tufts: &[(Vec3, Vec3, f32)]) -> Vec<Elem> {
    const PIECES: usize = 5;
    let seg = |a: Vec3, ra: f32, b: Vec3, rb: f32| Elem { a: [a.x, a.y, a.z, ra], b: [b.x, b.y, b.z, rb].map(f32::to_bits) };
    let mut nodes: Vec<Vec<(Vec3, f32)>> = Vec::new();
    for k in 0..s.stems {
        let (h, g) = (rnd(form, k, 10), rnd(form, k, 11));
        let a = 2.399_963 * k as f32 + 1.2 * (h.x - 0.5);
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let reach = ((k as f32 + 0.6) / s.stems as f32).sqrt() * 0.78 * s.r;
        let top = s.h * (0.74 + 0.14 * h.y) * (1.0 - 0.25 * (reach / s.r).powi(2));
        // 3 to 12 cm across at the foot (a 3 m ramet is about 6 cm)
        let foot = (0.0105 * s.h * (0.55 + 0.95 * g.x)).clamp(0.012, 0.06);
        nodes.push((0..=PIECES).map(|j| {
            let t = j as f32 / PIECES as f32;
            let crook = (rnd(form, k * 8 + j, 12) - Vec3::splat(0.5)) * Vec3::new(1.0, 1.0, 0.3) * (0.115 * s.h * (std::f32::consts::PI * t).sin().max(0.25 * t));
            let p = out * (reach * (0.22 + 0.78 * t.powf(1.25))) + Vec3::Z * (top * t - 0.12 * (1.0 - t)) + crook;
            (p, foot * (1.0 - 0.72 * t))
        }).collect());
    }
    let mut out: Vec<Elem> = nodes.iter().flat_map(|n| n.windows(2).map(|w| seg(w[0].0, w[0].1, w[1].0, w[1].1))).collect();
    for (c, n, r) in &tufts[CORES..] {
        if out.len() == WOOD {
            break;
        }
        // from the node that is lower than the tuft and nearest to it
        let near = nodes.iter().flatten().skip(1).min_by(|x, y| {
            let cost = |p: &(Vec3, f32)| (p.0 - *c).length() + 2.0 * (p.0.z - c.z + 0.12 * s.h).max(0.0);
            cost(x).total_cmp(&cost(y))
        }).unwrap();
        out.push(seg(near.0, (0.55 * near.1).min(0.012 * s.h / 2.8), *c + *n * (0.3 * r), 0.004));
    }
    out.resize(WOOD, Elem::default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_are_clumps_with_a_bare_inside() {
        for f in 0..FORMS {
            let (s, e) = (SPECS[f], grow(f));
            assert_eq!(bytemuck::cast_slice::<_, u8>(&e), bytemuck::cast_slice::<_, u8>(&grow(f)));
            let leaves = &e[WOOD..WOOD + LEAVES];
            let area: f32 = leaves.iter().map(|l| LEAF_FILL * l.a[3] * l.a[3]).sum();
            let lai = area / (std::f32::consts::PI * s.r * s.r);
            assert!((1.6..6.0).contains(&lai), "form {f}: leaf area index {lai}");
            // the leaves reach the height and the radius the placement asks for, and little more
            let top = leaves.iter().map(|l| l.a[2]).fold(0.0, f32::max) / s.h;
            let wide = leaves.iter().map(|l| l.a[0].hypot(l.a[1])).fold(0.0, f32::max) / s.r;
            assert!((0.95..1.3).contains(&top) && (0.95..1.6).contains(&wide), "form {f}: {top} {wide}");
            // less sky inside than on top
            let sky = |lo: f32, hi: f32| {
                let v: Vec<f32> = leaves.iter().filter(|l| (lo..hi).contains(&(l.a[2] / s.h))).map(|l| (l.b[3] & 255) as f32 / 255.0).collect();
                v.iter().sum::<f32>() / v.len().max(1) as f32
            };
            assert!(sky(0.8, 2.0) > 1.4 * sky(0.0, 0.6), "form {f}: {} {}", sky(0.8, 2.0), sky(0.0, 0.6));
            for w in &e[..WOOD] {
                assert!(w.a[3] <= 0.0601, "ramets are 3 to 12 cm across");
            }
        }
    }

    #[test]
    fn shader_constants_match() {
        let src = include_str!("../shaders/oak.slang");
        for (n, v) in [("WOOD", WOOD), ("LEAVES", LEAVES), ("ROSETTES", ROSETTES), ("TUFTS", TUFTS)] {
            assert!(src.contains(&format!("static const uint {n} = {v}u;")), "{n}");
        }
    }
}
