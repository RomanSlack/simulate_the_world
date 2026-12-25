//! Shapes, generated once at start-up: [`Shape`] x [`VARIANTS`] x [`LODS`]. A pure function of
//! those three numbers.
//!
//! Coordinates are the object's own: x runs along its axis (0 to 1, times its length), y and z
//! across in radii. The shader turns them into metres, so one log shape serves every log.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, vec3};
use stw_procgen_core::pcg4d;

pub const VARIANTS: usize = 3;
pub const LODS: usize = 3;
pub const SHAPES: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Shape {
    LogSound,
    LogStubbed,
    LogSunken,
    Branch,
    Stump,
    Cone,
    Stone,
    Mound,
    Mushroom,
    Sapling,
    Sprout,
}
pub const ALL: [Shape; SHAPES] = [
    Shape::LogSound,
    Shape::LogStubbed,
    Shape::LogSunken,
    Shape::Branch,
    Shape::Stump,
    Shape::Cone,
    Shape::Stone,
    Shape::Mound,
    Shape::Mushroom,
    Shape::Sapling,
    Shape::Sprout,
];

/// Materials (litter.slang).
pub const BARK: u32 = 0;
pub const WOOD: u32 = 1;
pub const NEEDLES: u32 = 2;
pub const LEAF: u32 = 3;
pub const CAP: u32 = 4;
pub const PALE: u32 = 5;
pub const SOIL: u32 = 6;
pub const HOLE: u32 = 7;
pub const STONE: u32 = 8;
pub const SCALES: u32 = 9;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// x along the axis (0 to 1), y and z in radii, w along the axis in radii.
    pub pos: [f32; 4],
    pub nrm: [i8; 4],
    /// Round the object and along it, or across and along a leaf.
    pub uv: [f32; 2],
    pub mat: u32,
}

#[derive(Default)]
pub struct Mesh {
    pub vtx: Vec<Vertex>,
    pub idx: Vec<u32>,
}

struct Rng(u32, u32, u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.2 += 1;
        (pcg4d([self.0, self.1, self.2, 0x6d65])[0] >> 8) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

impl Mesh {
    fn v(&mut self, pos: [f32; 4], n: Vec3, uv: [f32; 2], mat: u32) -> u32 {
        let n = n.normalize_or(Vec3::Z) * 127.0;
        self.vtx.push(Vertex { pos, nrm: [n.x as i8, n.y as i8, n.z as i8, 0], uv, mat });
        self.vtx.len() as u32 - 1
    }
    /// Joins two rings of `n + 1` vertices.
    fn band(&mut self, a: u32, b: u32, n: u32) {
        for k in 0..n {
            self.idx.extend([a + k, b + k, a + k + 1, a + k + 1, b + k, b + k + 1]);
        }
    }
    /// A tapering side branch from `o` (y, z in radii at x) along `d` (radii), closed to a point.
    fn stub(&mut self, x: f32, o: Vec3, d: Vec3, r: f32, sides: u32, mat: u32) {
        let s = d.normalize().any_orthonormal_vector();
        let t = d.normalize().cross(s);
        let mut rings = [0; 2];
        for (k, (q, w)) in [(0.0, 1.0), (1.0, 0.45)].into_iter().enumerate() {
            rings[k] = self.vtx.len() as u32;
            for j in 0..=sides {
                let a = j as f32 / sides as f32 * TAU;
                let n = s * a.cos() + t * a.sin();
                let p = o + d * q + n * r * w;
                self.v([x, p.y, p.z, p.x], n, [a, q * 4.0], mat);
            }
        }
        self.band(rings[0], rings[1], sides);
        let tip = self.v([x, o.y + d.y, o.z + d.z, o.x + d.x], d, [0.0, 4.5], WOOD);
        for k in 0..sides {
            self.idx.extend([rings[1] + k, tip, rings[1] + k + 1]);
        }
    }
}

pub fn build(shape: Shape, variant: usize, lod: usize) -> Mesh {
    let mut m = Mesh::default();
    let mut g = Rng(shape as u32, variant as u32, 0);
    match shape {
        Shape::LogSound => log(&mut m, &mut g, lod, Wood { flat: 1.0, lump: 0.05, jag: 0.35, stubs: 9, reach: (2.0, 6.0) }),
        Shape::LogStubbed => log(&mut m, &mut g, lod, Wood { flat: 0.92, lump: 0.10, jag: 0.8, stubs: 5, reach: (0.5, 1.8) }),
        Shape::LogSunken => log(&mut m, &mut g, lod, Wood { flat: 0.62, lump: 0.22, jag: 1.4, stubs: 0, reach: (0.0, 0.0) }),
        Shape::Branch => branch(&mut m, &mut g, lod),
        Shape::Stump => stump(&mut m, &mut g, lod),
        Shape::Cone => lathe(&mut m, lod, &cone_profile(lod), SCALES),
        Shape::Stone => stone(&mut m, &mut g, lod),
        Shape::Mound => mound(&mut m, &mut g, lod, variant == 2),
        Shape::Mushroom => mushroom(&mut m, lod, variant),
        Shape::Sapling => sapling(&mut m, &mut g, lod),
        Shape::Sprout => sprout(&mut m, &mut g, lod),
    }
    m
}

struct Wood {
    /// Height over width of the section.
    flat: f32,
    lump: f32,
    /// How far the broken ends are torn, in radii.
    jag: f32,
    stubs: u32,
    reach: (f32, f32),
}

fn log(m: &mut Mesh, g: &mut Rng, lod: usize, w: Wood) {
    let (rings, sides) = [(16, 14), (7, 8), (3, 5)][lod];
    let ph: [f32; 6] = std::array::from_fn(|_| g.range(0.0, TAU));
    let radius = |t: f32, a: f32| 1.0 + w.lump * ((2.0 * a + ph[0] + 5.0 * t).sin() + 0.6 * (3.0 * a + ph[1] - 9.0 * t).sin() + 0.8 * (13.0 * t + ph[2]).sin());
    let torn = |a: f32, end: usize| w.jag * (0.5 * (3.0 * a + ph[3 + end]).sin() + 0.35 * (7.0 * a + ph[4 + end]).sin());
    let mut prev = None;
    for k in 0..=rings {
        let t = k as f32 / rings as f32;
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            let a = (j % sides) as f32 / sides as f32 * TAU;
            let r = radius(t, a);
            let off = if k == 0 { torn(a, 0) } else if k == rings { torn(a, 1) } else { 0.0 };
            // a slow bow keeps long logs from being ruler straight
            let bow = 0.5 * (PI * t).sin() * ph[5].sin();
            let (y, z) = (a.cos() * r + bow, a.sin() * r * w.flat);
            m.v([t, y, z, off], vec3(0.0, a.cos() * w.flat, a.sin()), [j as f32 / sides as f32 * TAU, t], BARK);
        }
        if let Some(p) = prev {
            m.band(p, at, sides);
        }
        prev = Some(at);
    }
    for (end, t) in [(0, 0.0f32), (1, 1.0)] {
        let dir = if end == 0 { -1.0 } else { 1.0 };
        let c = m.v([t, 0.0, 0.0, -dir * 0.35 * w.jag], vec3(dir, 0.0, 0.0), [0.0, 0.0], WOOD);
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            let a = (j % sides) as f32 / sides as f32 * TAU;
            let r = radius(t, a);
            m.v([t, a.cos() * r, a.sin() * r * w.flat, torn(a, end)], vec3(dir, 0.5 * a.cos(), 0.5 * a.sin()), [a.cos(), a.sin()], WOOD);
        }
        for j in 0..sides {
            m.idx.extend([c, at + j, at + j + 1]);
        }
    }
    let stubs = [w.stubs, w.stubs / 2, 0][lod];
    for _ in 0..stubs {
        let (x, a) = (g.range(0.15, 0.97), g.range(-0.5, PI + 0.5));
        let out = vec3(g.range(-0.2, 0.7), a.cos(), a.sin());
        let r = g.range(0.10, 0.22);
        m.stub(x, vec3(0.0, a.cos(), a.sin() * w.flat) * 0.85, out * g.range(w.reach.0, w.reach.1), r, [5, 3, 3][lod], BARK);
    }
}

fn branch(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let (rings, sides) = [(8, 6), (4, 4), (2, 3)][lod];
    let ph: [f32; 4] = std::array::from_fn(|_| g.range(0.0, TAU));
    // crooked: straight pieces between kinks, where side twigs sat
    let ks = [0.12 + 0.03 * ph[0], 0.36 + 0.03 * ph[1], 0.62 + 0.03 * ph[2], 0.80 + 0.02 * ph[3]];
    let turn: [f32; 4] = std::array::from_fn(|k| (11.0 * ph[k]).sin() * [9.0, 12.0, 14.0, 14.0][k]);
    let mid = |t: f32| vec3(0.0, (0..4).map(|k| turn[k] * (t - ks[k]).max(0.0)).sum(), 0.3 * (4.0 * t + ph[2]).sin());
    let mut prev = None;
    for k in 0..=rings {
        let t = k as f32 / rings as f32;
        let at = m.vtx.len() as u32;
        let c = mid(t);
        for j in 0..=sides {
            let a = j as f32 / sides as f32 * TAU;
            let n = vec3(0.0, a.cos(), a.sin());
            m.v([t, c.y + n.y, c.z + n.z, 0.0], n, [a, t], BARK);
        }
        if let Some(p) = prev {
            m.band(p, at, sides);
        }
        prev = Some(at);
    }
    for _ in 0..[4, 2, 0][lod] {
        let (x, a) = (g.range(0.2, 0.9), if g.f() < 0.5 { g.range(-0.3, 0.5) } else { PI - g.range(-0.3, 0.5) });
        m.stub(x, mid(x), vec3(0.9, a.cos(), a.sin()) * g.range(4.0, 11.0), g.range(0.25, 0.45), 3, BARK);
    }
}

fn stump(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let (rings, sides) = [(7, 20), (4, 10), (2, 6)][lod];
    let ph: [f32; 3] = std::array::from_fn(|_| g.range(0.0, TAU));
    let spikes: Vec<f32> = (0..sides).map(|_| g.f().powi(3) * 2.2).collect();
    let mut prev = None;
    for k in 0..=rings {
        let t = k as f32 / rings as f32;
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            let q = j % sides;
            let a = q as f32 / sides as f32 * TAU;
            let flare = (1.0 - t / 0.4).max(0.0).powi(2);
            let r = 1.0 + flare * (0.22 + 0.35 * (5.0 * a + ph[0]).sin().max(0.0)) + 0.06 * (3.0 * a + ph[1]).sin();
            // the foot runs on into the ground, also on the low side of a slope
            let off = if k == rings { spikes[q as usize] - 0.35 } else if k == 0 { -1.2 } else { 0.0 };
            m.v([t, a.cos() * r, a.sin() * r, off], vec3(0.6 * flare, a.cos(), a.sin()), [j as f32 / sides as f32 * TAU, t], BARK);
        }
        if let Some(p) = prev {
            m.band(p, at, sides);
        }
        prev = Some(at);
    }
    // rotten, hollowed top
    let c = m.v([1.0, 0.0, 0.0, -1.1], Vec3::X, [0.0, 0.0], WOOD);
    let at = m.vtx.len() as u32;
    for j in 0..=sides {
        let q = j % sides;
        let a = q as f32 / sides as f32 * TAU;
        m.v([1.0, a.cos() * 0.97, a.sin() * 0.97, spikes[q as usize] - 0.35], vec3(0.6, -a.cos(), -a.sin()), [a.cos(), a.sin()], WOOD);
    }
    for j in 0..sides {
        m.idx.extend([c, at + j, at + j + 1]);
    }
}

/// (x, radius) from tail to tip; overlapping scales as a saw edge near the eye.
fn cone_profile(lod: usize) -> Vec<Vec2> {
    let n = [14, 6, 3][lod];
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let body = (PI * (0.06 + 0.92 * t).powf(0.75)).sin().max(0.05);
            Vec2::new(t, body * if lod == 0 && k % 2 == 1 { 1.0 } else if lod == 0 { 0.80 } else { 0.92 })
        })
        .collect()
}

fn lathe(m: &mut Mesh, lod: usize, prof: &[Vec2], mat: u32) {
    let sides = [12u32, 7, 5][lod];
    let mut prev = None;
    for (k, p) in prof.iter().enumerate() {
        let (a, b) = (prof[k.saturating_sub(1)], prof[(k + 1).min(prof.len() - 1)]);
        let d = b - a;
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            // scales sit in spirals: turn each ring by half a scale
            let t = (j as f32 + 0.5 * (k % 2) as f32) / sides as f32 * TAU;
            m.v([p.x, t.cos() * p.y, t.sin() * p.y, 0.0], vec3(-d.y, t.cos() * d.x, t.sin() * d.x), [t, p.x], mat);
        }
        if let Some(q) = prev {
            m.band(q, at, sides);
        }
        prev = Some(at);
    }
}

fn stone(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let (rings, sides) = [(9, 14), (5, 8), (3, 6)][lod];
    // a cobble is what a dozen worn faces leave of a ball
    let faces: Vec<(Vec3, f32)> = (0..12)
        .map(|_| {
            let (z, a) = (g.range(-1.0, 1.0), g.range(0.0, TAU));
            let s = (1.0 - z * z).sqrt();
            (vec3(z, s * a.cos(), s * a.sin()), g.range(0.66, 0.95))
        })
        .collect();
    let mut prev = None;
    for k in 0..=rings {
        let e = PI * (k as f32 / rings as f32) * 0.70; // the rest is in the ground
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            let a = (j % sides) as f32 / sides as f32 * TAU;
            let d = vec3(e.cos(), e.sin() * a.cos(), e.sin() * a.sin());
            let (mut r, mut n) = (1.0f32, d);
            for (f, w) in &faces {
                let c = d.dot(*f);
                if c > 0.05 && w / c < r {
                    r = w / c;
                    n = (*f * 3.0 + d).normalize();
                }
            }
            let p = d * r;
            m.v([p.x, p.y, p.z, 0.0], n, [j as f32 / sides as f32 * TAU, e], STONE);
        }
        if let Some(p) = prev {
            m.band(at, p, sides);
        }
        prev = Some(at);
    }
}

fn mound(m: &mut Mesh, g: &mut Rng, lod: usize, hole: bool) {
    let (rings, sides) = [(9, 18), (5, 10), (3, 7)][lod];
    let ph: [f32; 3] = std::array::from_fn(|_| g.range(0.0, TAU));
    let top = m.v([if hole { 0.05 } else { 1.0 }, 0.0, 0.0, 0.0], Vec3::X, [0.0, 0.0], if hole { HOLE } else { SOIL });
    let mut prev = None;
    for k in 1..=rings {
        let r = k as f32 / rings as f32;
        let at = m.vtx.len() as u32;
        for j in 0..=sides {
            let a = (j % sides) as f32 / sides as f32 * TAU;
            // fan-shaped, as gophers push the soil to one side
            let edge = 1.0 + 0.18 * (a + ph[0]).sin() + 0.09 * (3.0 * a + ph[1]).sin();
            let crumb = 0.10 * (1.0 - r) * (11.0 * r + 5.0 * a + ph[2]).sin();
            let dip = if hole { 0.95 * (1.0 - (r / 0.34).powi(2)).max(0.0) } else { 0.0 };
            let h = (1.0 - r * r).powf(1.4) + crumb - dip - 0.12 * r;
            let slope = 2.4 * r * (1.0 - r * r).powf(0.4) * 0.45;
            let mat = if hole && r < 0.24 { HOLE } else { SOIL };
            m.v([h, a.cos() * r * edge, a.sin() * r * edge, 0.0], vec3(1.0, a.cos() * slope, a.sin() * slope), [a, r], mat);
        }
        match prev {
            Some(p) => m.band(p, at, sides),
            None => (0..sides).for_each(|j| m.idx.extend([top, at + j, at + j + 1])),
        }
        prev = Some(at);
    }
}

fn mushroom(m: &mut Mesh, lod: usize, variant: usize) {
    lathe(m, lod, &[Vec2::new(0.0, 0.26), Vec2::new(0.3, 0.19), Vec2::new(0.78, 0.17)], PALE);
    lathe(m, lod, &[Vec2::new(0.78, 0.17), Vec2::new(0.70, 0.95)], PALE);
    let open = [0.0, 0.10, -0.10][variant]; // domed, flat or dished cap
    lathe(m, lod, &[Vec2::new(0.70, 0.95), Vec2::new(0.76, 1.0), Vec2::new(0.89 - 0.3 * open, 0.75), Vec2::new(0.97 - open, 0.4), Vec2::new(1.0 - 1.5 * open, 0.001)], CAP);
}

/// A flat blade from `a` (x along the axis, y and z in radii) towards `b`, `w` radii wide.
fn blade(m: &mut Mesh, a: Vec3, b: Vec3, w: f32, sag: f32, segs: u32, mat: u32) {
    let d = b - a;
    let side = vec3(0.0, -d.z, d.y).normalize_or(Vec3::Y);
    let n = side.cross(vec3(d.x, d.y, d.z)).normalize_or(Vec3::X);
    let n = if n.x < 0.0 { -n } else { n };
    let mut prev = None;
    for k in 0..=segs {
        let t = k as f32 / segs as f32;
        let p = a + d * t - Vec3::X * sag * t * t;
        let at = m.vtx.len() as u32;
        for s in [-1.0f32, 1.0] {
            let q = p + side * (s * w);
            m.v([q.x, q.y, q.z, 0.0], n + side * (0.35 * s), [s, t], mat);
        }
        if let Some(p) = prev {
            m.band(p, at, 1);
        }
        prev = Some(at);
    }
}

fn sapling(m: &mut Mesh, g: &mut Rng, lod: usize) {
    // stem: two rings joined by hand, since it runs along the axis itself
    for (x, r) in [(0.0, 0.055), (0.97, 0.012)] {
        for j in 0..=4 {
            let a = j as f32 / 4.0 * TAU;
            m.v([x, a.cos() * r, a.sin() * r, 0.0], vec3(0.0, a.cos(), a.sin()), [a, x], BARK);
        }
    }
    m.band(0, 5, 4);
    // branches climb the stem in loose whorls with single ones between, each a shoot with side
    // shoots near the eye
    let n = [34, 20, 11][lod];
    for k in 0..n {
        let t = 0.07 + 0.87 * ((k as f32 + g.range(-0.6, 0.6)) / n as f32).clamp(0.0, 1.0);
        let len = ((1.0 - t).powf(0.8) * 0.95 + 0.07) * g.range(0.65, 1.1);
        let a = k as f32 * 2.399_963 + g.range(-0.5, 0.5);
        let out = vec3(0.0, a.cos(), a.sin());
        let rise = 0.13 * len * g.range(0.1, 1.3);
        let (from, tip) = (vec3(t, 0.0, 0.0), out * len + Vec3::X * (t + rise));
        let w = 0.085 * (0.5 + 0.5 * len) * [1.0, 1.7, 3.0][lod];
        blade(m, from, tip, w, 0.03, [3, 1, 1][lod], NEEDLES);
        if lod == 0 && len > 0.3 {
            let side = vec3(0.0, -out.z, out.y);
            for (q, s) in [(0.35, 1.0), (0.45, -1.0), (0.65, 0.8), (0.72, -0.8)] {
                let o = from + (tip - from) * q - Vec3::X * 0.03 * q * q;
                blade(m, o, o + (out * 0.75 + side * s) * len * 0.36 * (1.25 - q) + Vec3::X * 0.02, w * 0.8, 0.02, 1, NEEDLES);
            }
        }
    }
    blade(m, vec3(0.88, 0.0, 0.0), vec3(1.0, 0.03, 0.0), 0.035, 0.0, 1, NEEDLES);
}

fn sprout(m: &mut Mesh, g: &mut Rng, lod: usize) {
    for (x, r) in [(0.0, 0.035), (0.98, 0.012)] {
        for j in 0..=3 {
            let a = j as f32 / 3.0 * TAU;
            m.v([x, a.cos() * r, a.sin() * r, 0.0], vec3(0.0, a.cos(), a.sin()), [a, x], BARK);
        }
    }
    m.band(0, 4, 3);
    let n = [46, 22, 9][lod];
    for k in 0..n {
        let t = 0.18 + 0.82 * (k as f32 + 0.5) / n as f32;
        let a = k as f32 * 2.399_963 + g.range(-0.4, 0.4);
        let out = (0.35 + 0.5 * (PI * t).sin()) * g.range(0.6, 1.1);
        let base = vec3(t, a.cos() * (out - 0.14), a.sin() * (out - 0.14));
        let tip = vec3(t + g.range(-0.04, 0.05), a.cos() * (out + 0.10), a.sin() * (out + 0.10));
        blade(m, base, tip, 0.095 * (46.0 / n as f32).sqrt(), 0.03, [2, 1, 1][lod], LEAF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_closed_enough_bounded_and_get_cheaper() {
        for s in ALL {
            for v in 0..VARIANTS {
                let mut last = usize::MAX;
                for lod in 0..LODS {
                    let m = build(s, v, lod);
                    assert!(!m.idx.is_empty() && m.idx.len().is_multiple_of(3) && m.idx.iter().all(|&i| (i as usize) < m.vtx.len()));
                    assert!(m.idx.len() < last, "{s:?} level {lod} is not cheaper");
                    last = m.idx.len();
                    for p in &m.vtx {
                        assert!(p.pos.iter().all(|c| c.is_finite() && c.abs() < 13.0), "{s:?} {:?}", p.pos);
                        assert!((-0.7..=1.2).contains(&p.pos[0]), "{s:?} {:?}", p.pos);
                    }
                }
            }
        }
    }
}
