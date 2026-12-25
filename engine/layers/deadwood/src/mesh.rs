//! The shapes of dead wood, a pure function of (shape, variant, level of detail).
//!
//! A piece has an axis with a radius at each end. A vertex sits at `at.x` (0 to 1) along the axis,
//! moved by (`at.w`, `at.y`, `at.z`) local radii along the axis, sideways and up, and `rad` radii
//! along `out`. So one shape serves every length and thickness, and the shader can keep a thin
//! branch at least a pixel wide without moving its centre line. For a snag the "radius" is its
//! height.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec3};
use stw_procgen_core::pcg4d;

pub const LODS: usize = 3;
pub const VARIANTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Shape {
    /// Conifer killed a few years ago: boughs and twigs still on.
    SnagTwiggy,
    /// Boughs broken back, few twigs.
    SnagBoughs,
    /// Grey pole with stubs, snapped top.
    SnagPole,
    /// Dead aspen: clean bole, a few thick limbs, snapped.
    SnagAspen,
    /// Lying trunk with its broken boughs.
    LogBoughs,
    /// Lying trunk with short stubs, sound wood.
    LogStubs,
    /// Settled, lumpy, no stubs.
    LogWorn,
    /// A low mound of rotten wood.
    LogSunken,
    /// Root plate of a thrown tree, its axis pointing away from the trunk.
    Plate,
    /// Snapped or rotten stump.
    Stump,
    Branch,
    /// The hollow a root plate left, with its rim of thrown soil.
    Pit,
    /// Dead oak, juniper or maple: short, forked low, limbs twisted.
    SnagGnarled,
}
pub const ALL: [Shape; 13] = [
    Shape::SnagTwiggy,
    Shape::SnagBoughs,
    Shape::SnagPole,
    Shape::SnagAspen,
    Shape::LogBoughs,
    Shape::LogStubs,
    Shape::LogWorn,
    Shape::LogSunken,
    Shape::Plate,
    Shape::Stump,
    Shape::Branch,
    Shape::Pit,
    Shape::SnagGnarled,
];
pub const SHAPES: usize = ALL.len();

/// Share of its height a conifer snag of each variant still stands at: the same numbers as the
/// far spires (`trees-conifer` near.rs `SNAG_TOP`).
pub const SNAG_TOP: [f32; VARIANTS] = [0.95, 0.74, 0.86, 0.6];

/// Materials (deadwood.slang).
pub const STEM: u32 = 0;
pub const LIMB: u32 = 1;
pub const BROKEN: u32 = 2;
pub const SOIL: u32 = 3;
pub const ROOT: u32 = 4;
pub const DRIFT: u32 = 5;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub at: [f32; 4],
    /// Direction of `rad` (axis, side, up); w: rank of the branch, 0 (always drawn) to 127.
    pub out: [i8; 4],
    pub nrm: [i8; 4],
    pub rad: f32,
    /// Turns round the piece; radii along a limb (a stem measures its own length).
    pub uv: [f32; 2],
    /// Radius at the foot of the stem or limb (radii), for the number of bark cells round it.
    pub foot: f32,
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
        (pcg4d([self.0, self.1, self.2, 0x6465_6164])[0] >> 8) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

fn i8n(v: Vec3) -> [i8; 4] {
    let n = v.normalize_or(Vec3::Z) * 127.0;
    [n.x as i8, n.y as i8, n.z as i8, 0]
}

/// Splinters of a break: how far (in radii, along the grain) the wood reaches at angle `a` and
/// relative radius `q`.
struct Break {
    tilt: f32,
    az: f32,
    jag: f32,
    salt: u32,
}
impl Break {
    fn new(g: &mut Rng, jag: f32) -> Self {
        Break { tilt: g.range(0.2, 0.8) * jag, az: g.range(0.0, TAU), jag, salt: (g.f() * 1e6) as u32 }
    }
    fn at(&self, a: f32, q: f32) -> f32 {
        const N: u32 = 19;
        let x = (a / TAU).rem_euclid(1.0) * N as f32;
        let ring = (q * 3.0 + 0.5) as u32;
        let h = |k: u32| (pcg4d([k % N, ring, self.salt, 7])[0] >> 8) as f32 / 16_777_216.0;
        let (k, f) = (x as u32, x.fract());
        let v = h(k) + (h(k + 1) - h(k)) * f;
        // a few long splinters round the rim, the middle torn off between them (a hollow there
        // looks like a pipe)
        self.tilt * q * (a - self.az).cos() + self.jag * (1.5 * v * v * v * (0.45 + 0.55 * q) + 0.22 * (1.0 - q * q))
    }
}

struct StemShape<'a> {
    /// Positions of the rings along the axis (0 to 1).
    xs: &'a [f32],
    sides: usize,
    radius: &'a dyn Fn(f32, f32) -> f32,
    /// Centre line (side, up) at x.
    mid: &'a dyn Fn(f32) -> [f32; 2],
    /// Height over width.
    flat: f32,
    foot: f32,
    /// Breaks at x = first and last ring; their depth is in units of the radius there.
    ends: [Option<Break>; 2],
}

impl Mesh {
    fn band(&mut self, a: u32, b: u32, n: u32) {
        for k in 0..n {
            self.idx.extend([a + k, a + k + 1, b + k + 1, a + k, b + k + 1, b + k]);
        }
    }

    fn stem(&mut self, s: &StemShape) {
        let last = s.xs.len() - 1;
        let mut prev = None;
        for (k, &x) in s.xs.iter().enumerate() {
            let base = self.vtx.len() as u32;
            let [y, z] = (s.mid)(x);
            for j in 0..=s.sides {
                let a = (j % s.sides) as f32 / s.sides as f32 * TAU;
                let r = (s.radius)(x, a);
                let end = if k == 0 { s.ends[0].as_ref().map(|b| -b.at(a, 1.0)) } else if k == last { s.ends[1].as_ref().map(|b| b.at(a, 1.0)) } else { None };
                let dr = ((s.radius)(x, a + 0.05) - (s.radius)(x, a - 0.05)) / 0.1 / r.max(1e-4);
                let out = vec3(0.0, a.cos(), a.sin() * s.flat);
                let nrm = vec3(0.0, a.cos() + dr * a.sin(), (a.sin() - dr * a.cos()) / s.flat.max(0.3));
                self.vtx.push(Vertex { at: [x, y, z, end.unwrap_or(0.0) * r], out: i8n(out), nrm: i8n(nrm), rad: r * out.length(), uv: [j as f32 / s.sides as f32, 0.0], foot: s.foot, mat: STEM });
            }
            if let Some(p) = prev {
                self.band(p, base, s.sides as u32);
            }
            prev = Some(base);
        }
        for (e, b) in s.ends.iter().enumerate() {
            let Some(b) = b else { continue };
            let (x, dir) = if e == 0 { (s.xs[0], -1.0) } else { (s.xs[last], 1.0) };
            let [y, z] = (s.mid)(x);
            let rings = if s.sides >= 16 { 4 } else { 2 };
            let point = |q: f32, a: f32| {
                let r = (s.radius)(x, a);
                vec3(dir * b.at(a, q) * r, a.cos() * q * r, a.sin() * q * r * s.flat)
            };
            let mut prev: Option<u32> = None;
            for i in 0..=rings {
                let q = 1.0 - i as f32 / rings as f32;
                let base = self.vtx.len() as u32;
                for j in 0..=s.sides {
                    let a = (j % s.sides) as f32 / s.sides as f32 * TAU;
                    let p = point(q, a);
                    let (dq, da) = (point((q + 0.1).min(1.0), a) - point((q - 0.1).max(0.0), a), point(q.max(0.15), a + 0.15) - point(q.max(0.15), a - 0.15));
                    let n = dq.cross(da);
                    let n = if n.x * dir < 0.0 { -n } else { n };
                    let o = vec3(0.0, p.y, p.z);
                    self.vtx.push(Vertex { at: [x, y, z, p.x], out: i8n(o), nrm: i8n(n), rad: o.length(), uv: [j as f32 / s.sides as f32, q], foot: s.foot, mat: BROKEN });
                }
                if let Some(p) = prev {
                    if e == 0 { self.band(base, p, s.sides as u32) } else { self.band(p, base, s.sides as u32) }
                }
                prev = Some(base);
            }
        }
    }

    /// A tapering branch: points as (along, side, up) in radii from the axis point `x`.
    #[allow(clippy::too_many_arguments)]
    fn limb(&mut self, x: f32, pts: &[Vec3], r: [f32; 2], sides: usize, rank: f32, mat: u32, foot: f32) {
        let n = pts.len() - 1;
        let mut side = Vec3::ZERO;
        let mut along = 0.0;
        let mut prev = None;
        for (k, p) in pts.iter().enumerate() {
            let d = (pts[(k + 1).min(n)] - pts[k.saturating_sub(1)]).normalize_or(Vec3::X);
            side = if k == 0 { d.any_orthonormal_vector() } else { (side - d * d.dot(side)).normalize_or(d.any_orthonormal_vector()) };
            let up = d.cross(side);
            if k > 0 {
                along += (*p - pts[k - 1]).length();
            }
            let rad = r[0] + (r[1] - r[0]) * k as f32 / n as f32;
            let base = self.vtx.len() as u32;
            for j in 0..=sides {
                let (s, c) = (j as f32 / sides as f32 * TAU).sin_cos();
                let mut o = i8n(side * c + up * s);
                o[3] = (rank * 127.0) as i8;
                self.vtx.push(Vertex { at: [x, p.y, p.z, p.x], out: o, nrm: o, rad, uv: [j as f32 / sides as f32, along], foot, mat });
            }
            if let Some(q) = prev {
                self.band(q, base, sides as u32);
            }
            prev = Some(base);
        }
        // the broken end: a blunt cap
        let base = prev.unwrap();
        let d = (pts[n] - pts[n - 1]).normalize_or(Vec3::X);
        let tip = pts[n] + d * r[1];
        let mut o = i8n(d);
        o[3] = (rank * 127.0) as i8;
        self.vtx.push(Vertex { at: [x, tip.y, tip.z, tip.x], out: o, nrm: o, rad: 0.0, uv: [0.0, along], foot, mat });
        let t = self.vtx.len() as u32 - 1;
        for j in 0..sides as u32 {
            self.idx.extend([base + j, base + j + 1, t]);
        }
    }
}

/// A bent line of `n` segments from `p` along `d`, turning by `bend` per unit length and wandering.
fn line(p: Vec3, d: Vec3, len: f32, bend: Vec3, wander: f32, n: usize, g: &mut Rng) -> Vec<Vec3> {
    let s = len / n as f32;
    let (mut p, mut d) = (p, d.normalize());
    let mut v = vec![p];
    for _ in 0..n {
        d = (d + bend * (1.0 / n as f32) + vec3(g.range(-1.0, 1.0), g.range(-1.0, 1.0), g.range(-1.0, 1.0)) * wander).normalize();
        p += d * s;
        v.push(p);
    }
    v
}

pub fn build(shape: Shape, variant: usize, lod: usize) -> Mesh {
    let mut m = Mesh::default();
    let mut g = Rng(shape as u32, variant as u32, 0);
    match shape {
        Shape::SnagTwiggy => snag(&mut m, &mut g, lod, variant, 0),
        Shape::SnagBoughs => snag(&mut m, &mut g, lod, variant, 1),
        Shape::SnagPole => snag(&mut m, &mut g, lod, variant, 2),
        Shape::SnagAspen => aspen(&mut m, &mut g, lod, variant),
        Shape::LogBoughs => log(&mut m, &mut g, lod, LogForm { flat: 1.0, lump: 0.04, jag: 1.6, drift: false, stubs: 34, reach: (2.0, 12.0) }),
        Shape::LogStubs => log(&mut m, &mut g, lod, LogForm { flat: 0.97, lump: 0.05, jag: 1.8, drift: true, stubs: 14, reach: (0.4, 3.0) }),
        Shape::LogWorn => log(&mut m, &mut g, lod, LogForm { flat: 0.86, lump: 0.10, jag: 1.3, drift: true, stubs: 4, reach: (0.2, 0.9) }),
        Shape::LogSunken => log(&mut m, &mut g, lod, LogForm { flat: 0.55, lump: 0.24, jag: 1.6, drift: true, stubs: 0, reach: (0.0, 0.0) }),
        Shape::Plate => plate(&mut m, &mut g, lod),
        Shape::Stump => stump(&mut m, &mut g, lod, variant),
        Shape::Branch => branch(&mut m, &mut g, lod),
        Shape::Pit => pit(&mut m, &mut g, lod),
        Shape::SnagGnarled => gnarled(&mut m, &mut g, lod, variant),
    }
    m
}

/// Radius at breast height over height of the conifer snags.
const SNAG_R: f32 = 0.0091; // half of trees-conifer's SNAG.dbh_over_h, so the far spires are as thick

fn snag(m: &mut Mesh, g: &mut Rng, lod: usize, variant: usize, stage: usize) {
    let top = SNAG_TOP[variant];
    let (rings, sides) = [(44, 20), (18, 9), (7, 5)][lod];
    let ph: [f32; 5] = std::array::from_fn(|_| g.range(0.0, TAU));
    let bow = g.range(0.004, 0.014);
    let mid = |x: f32| [bow * (2.2 * x * PI + ph[0]).sin() * x, bow * (1.7 * x * PI + ph[1]).sin() * x];
    let bole = |x: f32| SNAG_R * (1.10 * (1.0 - x).max(0.0)).max(0.05).powf(0.85);
    let radius = |x: f32, a: f32| {
        let foot = (-(x + 0.004).max(0.0) / 0.018).exp();
        let rib = 0.5 + 0.5 * (5.0 * a + ph[2] + 1.2 * (2.0 * a + ph[3]).sin()).cos();
        bole(x) * (1.0 + 0.03 * (2.0 * a + ph[3]).cos() + 0.03 * (3.0 * a + ph[4] + 9.0 * x).sin()) + SNAG_R * foot * (0.15 + 0.75 * rib * rib)
    };
    // rings close together in the flare
    let mut xs: Vec<f32> = [-0.05, -0.02].into_iter().chain((0..=rings).map(|k| top * (k as f32 / rings as f32).powf(1.35))).collect();
    if lod == 2 {
        xs.remove(0);
    }
    // whole tops end in a point, snapped ones in splinters as long as the trunk is thick there
    let snapped = top < 0.9 || stage == 2;
    let ends = [None, Some(Break::new(g, if snapped { 2.6 } else { 0.5 }))];
    m.stem(&StemShape { xs: &xs, sides, radius: &radius, mid: &mid, flat: 1.0, foot: SNAG_R, ends });

    let reach = [0.115, 0.085, 0.055][stage];
    let step = [0.021, 0.026, 0.030][stage];
    let mut x = [0.07, 0.10, 0.14][stage];
    let mut az = g.range(0.0, TAU);
    while x < top - 0.012 {
        let n = 2 + (g.f() * 3.2) as usize;
        az += 2.4;
        for k in 0..n {
            let a = az + k as f32 / n as f32 * TAU + g.range(-0.4, 0.4);
            let gone = [0.12, 0.28, 0.22][stage];
            if g.f() < gone {
                continue;
            }
            // longest a third of the way up; most are broken somewhere
            let t = x;
            let full = reach * (1.0 - t).powf(0.7) * (0.55 + 1.6 * t).min(1.0) * g.range(0.7, 1.15);
            let keep = match stage {
                0 => if g.f() < 0.25 { g.range(0.3, 0.8) } else { 1.0 },
                1 => g.range(0.15, 0.9),
                _ => 0.12 + 0.75 * g.f() * g.f(),
            };
            let len = (full * keep).max(0.004);
            let [my, mz] = mid(x);
            let out = vec3(0.0, a.cos(), a.sin());
            let start = vec3(x + g.range(-0.004, 0.004), my, mz) + out * bole(x) * 0.8;
            let rise = 0.35 * t - 0.25 + g.range(-0.2, 0.2);
            let pts = line(start, out + Vec3::X * rise, len, vec3(-0.45 * (1.0 - t) + 0.25 * t, 0.0, 0.0), 0.05, [7, 4, 2][lod], g);
            // whole points: the axis coordinate is `w` here, x stays 0
            let r0 = (0.0007 + 0.017 * full).min(0.45 * bole(x));
            let r1 = r0 * (1.0 - 0.85 * keep.max(0.6)); // short ones are snapped to a sliver, not sawn
            m.limb(0.0, &pts, [r0, r1], [5, 4, 3][lod], 0.0, LIMB, r0);
            if lod == 2 && stage > 0 {
                continue;
            }
            // side twigs in the plane of the bough
            let twigs = ([[13.0, 5.0, 1.0], [13.0, 5.0, 1.0], [2.0, 0.0, 0.0]][lod][stage] * keep * (full / reach).max(0.4)) as usize;
            for q in 0..twigs {
                let f = 0.15 + 0.85 * (q as f32 + g.f()) / twigs as f32;
                let at = f * (pts.len() - 1) as f32;
                let i = (at as usize).min(pts.len() - 2);
                let p = pts[i].lerp(pts[i + 1], at - i as f32);
                let d = (pts[i + 1] - pts[i]).normalize();
                let across = d.cross(Vec3::X).normalize_or(Vec3::Y) * if q % 2 == 0 { 1.0 } else { -1.0 };
                let l = 0.42 * full * (1.15 - f) * g.range(0.4, 1.1);
                let dir = d * 0.75 + across - Vec3::X * g.range(-0.1, 0.45);
                let tw = line(p, dir, l, d * 0.5 - Vec3::X * 0.2, 0.08, [3, 2, 1][lod], g);
                let rank = g.f();
                m.limb(0.0, &tw, [0.00042, 0.00016], 3, rank, LIMB, 0.0004);
                if stage == 0 && lod == 0 {
                    for h in 0..3 {
                        let p = tw[1].lerp(tw[tw.len() - 1], h as f32 / 3.0);
                        let s = if h % 2 == 0 { 1.0 } else { -1.0 };
                        let e = line(p, dir.normalize() + d * s, l * g.range(0.2, 0.45), Vec3::ZERO, 0.05, 1, g);
                        let rank = g.f();
                        m.limb(0.0, &e, [0.0002, 0.0001], 3, rank, LIMB, 0.0002);
                    }
                }
            }
        }
        x += step * g.range(0.7, 1.3);
    }
}

fn aspen(m: &mut Mesh, g: &mut Rng, lod: usize, variant: usize) {
    let top = [0.92, 0.55, 0.72, 0.30][variant];
    let (rings, sides) = [(40, 18), (16, 9), (6, 5)][lod];
    let ph: [f32; 5] = std::array::from_fn(|_| g.range(0.0, TAU));
    let bow = g.range(0.01, 0.03);
    let mid = |x: f32| [bow * (2.0 * x * PI + ph[0]).sin() * x, bow * (1.4 * x * PI + ph[1]).sin() * x];
    let bole = |x: f32| 0.0105 * (1.08 * (1.0 - x)).max(0.08).powf(0.7);
    let radius = |x: f32, a: f32| bole(x) * (1.0 + 0.04 * (2.0 * a + ph[3]).cos() + 0.02 * (3.0 * a + ph[4] + 11.0 * x).sin()) + 0.0105 * 0.45 * (-(x + 0.004).max(0.0) / 0.016).exp();
    let xs: Vec<f32> = [-0.03].into_iter().chain((0..=rings).map(|k| top * (k as f32 / rings as f32).powf(1.25))).collect();
    let ends = [None, Some(Break::new(g, if top > 0.9 { 1.0 } else { 3.2 }))];
    m.stem(&StemShape { xs: &xs, sides, radius: &radius, mid: &mid, flat: 1.0, foot: 0.0105, ends });
    let n = [20, 7, 11, 1][variant];
    for k in 0..n {
        let x = top * (0.40 + 0.58 * (k as f32 + g.f()) / n as f32);
        let a = k as f32 * 2.4 + g.range(-0.4, 0.4);
        let out = vec3(0.0, a.cos(), a.sin());
        let [my, mz] = mid(x);
        let full = 0.16 * (1.0 - x) + 0.03;
        let len = full * g.range(0.08, 1.0);
        let r0 = (0.026 * full).min(0.40 * bole(x));
        let pts = line(vec3(x, my, mz) + out * bole(x) * 0.8, out + Vec3::X * g.range(0.4, 1.0), len, Vec3::X * 0.35, 0.09, [6, 3, 2][lod], g);
        m.limb(0.0, &pts, [r0, r0 * (1.0 - 0.85 * (len / full).max(0.7))], [6, 4, 3][lod], 0.0, LIMB, r0);
        for q in 0..(5.0 * len / full) as usize {
            let i = 1 + q % (pts.len() - 1);
            let d = (pts[i] - pts[i - 1]).normalize();
            let s = d.any_orthonormal_vector() * if q % 2 == 0 { 1.0 } else { -1.0 };
            let l = 0.4 * full * g.range(0.3, 1.0);
            let tw = line(pts[i], d + s, l, Vec3::X * 0.3, 0.1, [3, 2, 1][lod], g);
            let rank = g.f();
            m.limb(0.0, &tw, [0.0006, 0.0002], 3, rank, LIMB, 0.0006);
        }
    }
}

/// Two low strips along a log, heights over the ground (the shader puts them there: how deep a
/// log lies follows its decay); the shader frays the outer edge.
fn drift(m: &mut Mesh, g: &mut Rng, rows: usize) {
    const COLS: usize = 4;
    for s in [1.0f32, -1.0] {
        let ph: [f32; 3] = std::array::from_fn(|_| g.range(0.0, TAU));
        let point = |x: f32, q: f32| {
            let wide = 1.0 + 0.35 * (9.0 * x + ph[0]).sin() + 0.25 * (23.0 * x + ph[1]).sin();
            let high = 0.30 + 0.16 * (13.0 * x + ph[2]).sin();
            vec3(x, s * (0.5 + q * (0.5 + wide)), high * (1.0 - q).powf(1.4) + 0.05 - 0.14 * q * q)
        };
        let mut prev = None;
        for i in 0..=rows {
            let x = 0.02 + 0.96 * i as f32 / rows as f32;
            let base = m.vtx.len() as u32;
            for k in 0..=COLS {
                let q = k as f32 / COLS as f32;
                let p = point(x, q);
                let dq = point(x, (q + 0.1).min(1.0)) - point(x, (q - 0.1).max(0.0));
                let n = vec3(0.0, -dq.z, dq.y) * s;
                m.vtx.push(Vertex { at: [p.x, p.y, p.z, 0.0], out: i8n(Vec3::Z), nrm: i8n(n), rad: 0.0, uv: [p.y, q], foot: 1.0, mat: DRIFT });
            }
            if let Some(p) = prev {
                if s > 0.0 { m.band(base, p, COLS as u32) } else { m.band(p, base, COLS as u32) }
            }
            prev = Some(base);
        }
    }
}

struct LogForm {
    flat: f32,
    lump: f32,
    jag: f32,
    /// Needles and soil drifted against the sides.
    drift: bool,
    stubs: usize,
    reach: (f32, f32),
}

fn log(m: &mut Mesh, g: &mut Rng, lod: usize, f: LogForm) {
    let (rings, sides) = [(40, 20), (12, 9), (4, 5)][lod];
    let ph: [f32; 7] = std::array::from_fn(|_| g.range(0.0, TAU));
    let bow = g.range(0.0, 0.7);
    let mid = |x: f32| [bow * (PI * x).sin() * ph[5].sin() + 0.25 * bow * (3.0 * PI * x + ph[6]).sin(), 0.0];
    let radius = |x: f32, a: f32| {
        1.0 + f.lump * ((2.0 * a + ph[0] + 5.0 * x).sin() + 0.6 * (3.0 * a + ph[1] - 9.0 * x).sin() + 0.7 * (17.0 * x + ph[2]).sin() + 0.5 * (31.0 * x + a + ph[3]).sin()) + 0.02 * (7.0 * a + ph[4]).sin()
    };
    let xs: Vec<f32> = (0..=rings).map(|k| k as f32 / rings as f32).collect();
    let ends = [Some(Break::new(g, f.jag)), Some(Break::new(g, f.jag * 1.2))];
    m.stem(&StemShape { xs: &xs, sides, radius: &radius, mid: &mid, flat: f.flat, foot: 1.0, ends });
    if f.drift && lod < 2 {
        drift(m, g, [40, 12][lod]);
    }
    // in whorls, as they grew; none below, where the trunk lies on them or they broke
    let mut x = 0.03;
    let whorl = 3.4 / f.stubs.max(1) as f32;
    while f.stubs > 0 && x < 0.99 {
        for _ in 0..4 {
            let (a, u) = (g.range(-0.75, PI + 0.75), g.f());
            let len = f.reach.0 + (f.reach.1 - f.reach.0) * u * u;
            let r0 = g.range(0.07, 0.15) + 0.006 * len;
            let rank = g.f();
            if g.f() < 0.15 {
                continue;
            }
            let out = vec3(g.range(0.1, 0.7), a.cos(), a.sin());
            let start = vec3(g.range(-0.3, 0.3), mid(x)[0] + a.cos() * 0.9, a.sin() * 0.9 * f.flat);
            let pts = line(start, out, len + 0.1, vec3(0.1, 0.0, -0.3), 0.06, [5, 3, 1][lod], g);
            m.limb(x, &pts, [r0, r0 * (1.0 - 0.6 * u)], [6, 4, 3][lod], if lod == 2 { rank } else { 0.0 }, LIMB, r0);
            if len > 4.0 && lod < 2 {
                for q in 0..5 {
                    let i = 1 + q % (pts.len() - 1);
                    let d = (pts[i] - pts[i - 1]).normalize();
                    let s = d.cross(Vec3::X).normalize_or(Vec3::Z) * if q % 2 == 0 { 1.0 } else { -1.0 };
                    let l = len * g.range(0.15, 0.4);
                    let tw = line(pts[i], d + s, l, Vec3::ZERO, 0.1, 2, g);
                    let rank = g.f();
                    m.limb(x, &tw, [0.045, 0.015], 3, rank, LIMB, 0.045);
                }
            }
        }
        x += whorl * g.range(0.6, 1.4) * 0.35;
    }
}

/// The disc of roots and soil that a thrown tree lifts: axis away from the trunk, radius 1.
fn plate(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let (rings, sides) = [(9, 30), (5, 16), (3, 9)][lod];
    let ph: [f32; 6] = std::array::from_fn(|_| g.range(0.0, TAU));
    let edge = |a: f32| 0.80 + 0.10 * (3.0 * a + ph[0]).sin() + 0.08 * (5.0 * a + ph[1]).sin() + 0.05 * (11.0 * a + ph[2]).sin();
    for (dir, thick) in [(1.0f32, 0.26f32), (-1.0, 0.13)] {
        let h = |q: f32, a: f32| {
            let lump = 0.05 * (9.0 * q + 3.0 * a + ph[3]).sin() + 0.04 * (17.0 * q - 5.0 * a + ph[4]).sin() + 0.03 * (13.0 * a + 21.0 * q).sin();
            dir * (thick * (1.0 - q.powi(4)) + lump * (1.0 - q * q))
        };
        let point = |q: f32, a: f32| vec3(h(q, a), q * edge(a) * a.cos(), q * edge(a) * a.sin());
        let mut prev: Option<u32> = None;
        for i in 0..=rings {
            let q = i as f32 / rings as f32;
            let base = m.vtx.len() as u32;
            for j in 0..=sides {
                let a = (j % sides) as f32 / sides as f32 * TAU;
                let p = point(q, a);
                let n = (point((q + 0.05).min(1.0), a) - point((q - 0.05).max(0.0), a)).cross(point(q.max(0.1), a + 0.08) - point(q.max(0.1), a - 0.08));
                let n = if n.x * dir < 0.0 { -n } else { n };
                let o = vec3(0.0, p.y, p.z);
                m.vtx.push(Vertex { at: [0.0, 0.0, 0.0, p.x], out: i8n(o), nrm: i8n(n), rad: o.length(), uv: [j as f32 / sides as f32, q], foot: 1.0, mat: SOIL });
            }
            if let Some(p) = prev {
                if dir > 0.0 { m.band(base, p, sides as u32) } else { m.band(p, base, sides as u32) }
            }
            prev = Some(base);
        }
    }
    // roots run out along the plate and snap a little beyond it, some hang free
    // the first dozen are the main roots, thick where they leave the stump
    for k in 0..[44, 22, 10][lod] {
        let main = k < 12;
        let a = k as f32 * 2.4 + g.range(-0.2, 0.2);
        let q = if main { g.range(0.02, 0.12) } else { g.range(0.1, 0.7) };
        let p = vec3(g.range(0.06, 0.24) * if k % 3 == 2 { -0.6 } else { 1.0 }, q * a.cos(), q * a.sin());
        let d = vec3(g.range(-0.25, 0.55), a.cos(), a.sin());
        let d = if main { vec3(d.x * 0.6, d.y, d.z) } else { d };
        let len = if main { g.range(0.75, 1.25) } else { g.range(0.3, 0.9) * (1.15 - 0.5 * q) };
        let pts = line(p, d, len, vec3(g.range(-0.5, 0.3), g.range(-0.6, 0.6), g.range(-0.6, 0.6)), 0.16, [8, 4, 2][lod], g);
        let r = if main { g.range(0.055, 0.11) } else { g.range(0.010, 0.032) };
        m.limb(0.0, &pts, [r, 0.14 * r], [8, 5, 3][lod], 0.0, ROOT, r);
        if lod == 0 {
            for h in 1..4 {
                let i = 2 * h;
                let d = (pts[i] - pts[i - 1]).normalize();
                let e = line(pts[i], d + d.any_orthonormal_vector() * g.range(-1.2, 1.2), len * 0.3, -Vec3::Z * 0.8, 0.25, 4, g);
                let rank = g.f();
                m.limb(0.0, &e, [0.3 * r, 0.003], 3, rank, ROOT, 0.3 * r);
            }
        }
    }
}

/// Axis up, radius 1: the middle lies just over the ground and is dark in the shader, the rim of
/// thrown soil stands up around the side away from the trunk (+y).
fn pit(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let (rings, sides) = [(12, 32), (6, 16), (3, 9)][lod];
    let ph: [f32; 4] = std::array::from_fn(|_| g.range(0.0, TAU));
    let point = |q: f32, a: f32| {
        let edge = 1.0 + 0.10 * (2.0 * a + ph[0]).sin() + 0.08 * (5.0 * a + ph[1]).sin();
        let rim = (-((q - 0.68) / 0.15).powi(2)).exp() * (0.10 + 0.09 * a.sin()) * (1.0 + 0.4 * (7.0 * a + ph[2]).sin());
        let lump = 0.02 * (11.0 * q + 4.0 * a + ph[3]).sin() * (1.0 - q);
        vec3(0.02 + rim + lump - 0.10 * (q - 0.82).max(0.0) / 0.18, edge * q * a.cos(), edge * q * a.sin())
    };
    let mut prev = None;
    for i in 0..=rings {
        let q = i as f32 / rings as f32;
        let base = m.vtx.len() as u32;
        for j in 0..=sides {
            let a = (j % sides) as f32 / sides as f32 * TAU;
            let p = point(q, a);
            let n = (point((q + 0.04).min(1.0), a) - point((q - 0.04).max(0.0), a)).cross(point(q.max(0.1), a + 0.08) - point(q.max(0.1), a - 0.08));
            let o = vec3(0.0, p.y, p.z);
            m.vtx.push(Vertex { at: [0.0, 0.0, 0.0, p.x], out: i8n(o), nrm: i8n(if n.x < 0.0 { -n } else { n }), rad: o.length(), uv: [j as f32 / sides as f32, q], foot: 1.0, mat: SOIL });
        }
        if let Some(p) = prev {
            m.band(base, p, sides as u32);
        }
        prev = Some(base);
    }
}

/// Limb over limb, each bent another way; dead wood of the foothills keeps its thick forks.
fn gnarled(m: &mut Mesh, g: &mut Rng, lod: usize, variant: usize) {
    let stems = [1, 2, 3, 2][variant];
    for s in 0..stems {
        let a = s as f32 * TAU / stems as f32 + g.range(-0.5, 0.5);
        let lean = if stems == 1 { 0.15 } else { g.range(0.3, 0.8) };
        let trunk = line(vec3(-0.04, 0.02 * a.cos(), 0.02 * a.sin()), vec3(1.0, lean * a.cos(), lean * a.sin()), g.range(0.35, 0.55), Vec3::X * 0.4, 0.13, [9, 5, 3][lod], g);
        let r = g.range(0.022, 0.034) / (stems as f32).powf(0.35);
        m.limb(0.0, &trunk, [r, 0.62 * r], [12, 7, 4][lod], 0.0, STEM, r);
        let mut todo = vec![(trunk[trunk.len() - 1], (trunk[trunk.len() - 1] - trunk[trunk.len() - 2]).normalize(), 0.62 * r, 0)];
        let mid = trunk.len() / 2;
        todo.push((trunk[mid], (trunk[mid] - trunk[mid - 1]).normalize(), 0.5 * r, 1));
        while let Some((p, d, r, depth)) = todo.pop() {
            if depth > [4, 3, 2][lod] || r < 0.0008 {
                continue;
            }
            for k in 0..if depth == 0 { 3 } else { 2 } {
                let w = vec3(g.range(-0.5, 1.0), g.range(-1.0, 1.0), g.range(-1.0, 1.0)).normalize_or(Vec3::X);
                let len = (0.30 * 0.72f32.powi(depth)) * g.range(0.5, 1.2);
                let snapped = g.f() < 0.35;
                let len = if snapped { 0.4 * len } else { len };
                let pts = line(p, d + 0.9 * w, len, Vec3::X * 0.5 + w * 0.3, 0.2, [6, 4, 2][lod], g);
                let r1 = r * if snapped { 0.8 } else { 0.55 };
                let rank = if depth < 2 { 0.0 } else { g.f() };
                m.limb(0.0, &pts, [r * if k == 0 { 0.95 } else { 0.75 }, r1], [7, 5, 3][lod].max(3), rank, LIMB, r);
                if !snapped {
                    let n = pts.len();
                    todo.push((pts[n - 1], (pts[n - 1] - pts[n - 2]).normalize(), r1, depth + 1));
                }
            }
        }
    }
}

fn stump(m: &mut Mesh, g: &mut Rng, lod: usize, variant: usize) {
    let (rings, sides) = [(16, 24), (7, 11), (3, 6)][lod];
    let ph: [f32; 4] = std::array::from_fn(|_| g.range(0.0, TAU));
    let radius = |x: f32, a: f32| {
        let flare = (1.0 - x / 0.55).max(0.0).powi(2);
        1.0 + 0.05 * (3.0 * a + ph[0]).sin() + flare * (0.25 + 0.75 * (0.5 + 0.5 * (5.0 * a + ph[1] + (2.0 * a + ph[2]).sin()).cos()).powi(2))
    };
    let xs: Vec<f32> = [-0.25].into_iter().chain((0..=rings).map(|k| k as f32 / rings as f32)).collect();
    let ends = [None, Some(Break::new(g, [2.6, 1.6, 3.4, 0.9][variant]))];
    m.stem(&StemShape { xs: &xs, sides, radius: &radius, mid: &|_| [0.0; 2], flat: 1.0, foot: 1.0, ends });
}

fn branch(m: &mut Mesh, g: &mut Rng, lod: usize) {
    let n = [18, 8, 2][lod];
    // points in radii along an axis of unknown length: bends sideways only
    let ph: [f32; 3] = std::array::from_fn(|_| g.range(0.0, TAU));
    let mid = |x: f32| [2.4 * (3.6 * x + ph[0]).sin() + 0.9 * (9.0 * x + ph[1]).sin(), 0.5 * (5.0 * x + ph[2]).sin()];
    let xs: Vec<f32> = (0..=n).map(|k| k as f32 / n as f32).collect();
    m.stem(&StemShape { xs: &xs, sides: [7, 4, 3][lod], radius: &|x, _| 1.0 + 0.10 * (23.0 * x + ph[1]).sin() + 0.07 * (41.0 * x + ph[2]).sin(), mid: &mid, flat: 1.0, foot: 1.0, ends: [Some(Break::new(g, 2.2)), Some(Break::new(g, 2.6))] });
    for v in &mut m.vtx {
        v.mat = if v.mat == STEM { LIMB } else { v.mat };
    }
    for k in 0..[11, 4, 0][lod] {
        let x = g.range(0.15, 0.95);
        let a = if k % 2 == 0 { g.range(-0.2, 0.6) } else { PI - g.range(-0.2, 0.6) };
        let [y, z] = mid(x);
        let len = g.range(5.0, 22.0);
        let pts = line(vec3(0.0, y, z), vec3(0.9, a.cos(), a.sin()), len, Vec3::ZERO, 0.12, 3, g);
        let rank = g.f();
        m.limb(x, &pts, [g.range(0.25, 0.5), 0.12], 3, rank, LIMB, 0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_closed_indexed_and_lighter_with_distance() {
        let mut total = 0;
        for s in ALL {
            for v in 0..VARIANTS {
                let mut last = usize::MAX;
                for l in 0..LODS {
                    let m = build(s, v, l);
                    assert!(m.idx.iter().all(|&i| (i as usize) < m.vtx.len()));
                    assert!(m.vtx.iter().all(|x| x.at.iter().chain(&x.uv).chain([&x.rad, &x.foot]).all(|f| f.is_finite())));
                    assert!(m.idx.len() < last, "{s:?} {v} {l}");
                    last = m.idx.len();
                    total += m.vtx.len();
                    if v == 0 {
                        println!("{s:?} lod {l}: {} triangles", m.idx.len() / 3);
                    }
                }
            }
        }
        println!("{total} vertices, {} MB", total * std::mem::size_of::<Vertex>() / 1_000_000);
    }

    #[test]
    fn faces_look_outward() {
        // positions of a thick short piece; the area-weighted normal must agree with the shading one
        for s in ALL {
            let m = build(s, 1, 0);
            let long = if (s as u32) < 4 || s == Shape::SnagGnarled { 1.0 } else if s == Shape::Plate || s == Shape::Pit { 0.0 } else { 20.0 };
            let p = |v: &Vertex| Vec3::new(v.at[0] * long + v.at[3], v.at[1], v.at[2]) + Vec3::new(v.out[0] as f32, v.out[1] as f32, v.out[2] as f32) / 127.0 * v.rad;
            let n = |v: &Vertex| Vec3::new(v.nrm[0] as f32, v.nrm[1] as f32, v.nrm[2] as f32);
            let (mut good, mut all) = (0.0, 0.0);
            for t in m.idx.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|k| &m.vtx[t[k] as usize]);
                let f = (p(b) - p(a)).cross(p(c) - p(a));
                all += f.length();
                good += if f.dot(n(a) + n(b) + n(c)) > 0.0 { f.length() } else { 0.0 };
            }
            assert!(good > 0.9 * all, "{s:?}: {:.2} of the area faces its normal", good / all);
        }
    }
}
