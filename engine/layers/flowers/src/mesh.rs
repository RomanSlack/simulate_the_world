//! Plant geometry, generated once at start-up: every species in [`VARIANTS`] forms at [`LODS`]
//! levels of detail, in metres, root at the origin, z up. A pure function of (species,
//! variant, level): integer hashes choose, continuous values shape (AGENTS rule 3).

use std::cell::Cell;
use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3, vec3};
use stw_procgen_core::pcg4d;

use crate::forms::ferns::{Fern, frond, fronds, leaflets};
use crate::forms::penstemon_paintbrush;
use crate::species::{ACCENT, CENTRE, Form, LEAF, PETAL, SPECIES, STEM, Species};

/// Variants in flower, and all of them: the last is the first without its flowers.
pub const FLOWERING: usize = 3;
pub const VARIANTS: usize = FLOWERING + 1;
pub const LODS: usize = 4;
/// Mean height of a bracken canopy (docs/research/species/ferns.md).
const CANOPY_MM: u32 = 850;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    /// Unit normal, w: openness (ambient light reaching this point, 0..127).
    pub nrm: [i8; 4],
    /// Across (-1..1) and along (0..1) the organ.
    pub uv: [f32; 2],
    /// Material slot | per-organ random byte << 8.
    pub mat: u32,
}

#[derive(Default)]
pub struct Mesh {
    pub vtx: Vec<Vertex>,
    pub idx: Vec<u32>,
}

struct Rng([u32; 3], Cell<u32>);
impl Rng {
    fn f(&self) -> f32 {
        self.1.set(self.1.get() + 1);
        (pcg4d([self.0[0], self.0[1], self.0[2], self.1.get()])[0] >> 8) as f32 / 16_777_216.0
    }
    fn range(&self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    /// Starts the numbers of one organ (kind, stem, place on it). A level draws more or fewer
    /// numbers for detail; without this the next organ took other ones and moved (rule 4).
    fn organ(&self, kind: u32, k: usize, i: usize) {
        self.1.set(kind << 28 | (k as u32) << 20 | (i as u32) << 10);
    }
}

/// Right-handed frame: `t` along the organ, `n` its upper face, `s` across.
#[derive(Clone, Copy)]
struct Frame {
    o: Vec3,
    t: Vec3,
    n: Vec3,
}
impl Frame {
    fn new(o: Vec3, t: Vec3, n: Vec3) -> Self {
        let t = t.normalize_or(Vec3::Z);
        let n = (n - t * n.dot(t)).try_normalize().unwrap_or_else(|| t.any_orthonormal_vector());
        Self { o, t, n }
    }
    fn s(&self) -> Vec3 {
        self.t.cross(self.n)
    }
}

/// A thin organ: a strip `len` long whose half width is `hw * shape(v)`.
#[derive(Clone, Copy)]
struct Blade {
    len: f32,
    hw: f32,
    /// Total bend toward -n over the length (rad).
    droop: f32,
    /// Rise of the edges over the half width: the V fold and the round cup.
    fold: f32,
    cup: f32,
    /// Backward sweep of the edges at the base, in lengths (arrow-shaped bases).
    sweep: f32,
    /// Edge ripple over the half width.
    wave: f32,
    slot: u32,
    ao: [f32; 2],
}
impl Default for Blade {
    fn default() -> Self {
        Self { len: 0.1, hw: 0.01, droop: 0.3, fold: 0.15, cup: 0.0, sweep: 0.0, wave: 0.0, slot: LEAF, ao: [0.6, 1.0] }
    }
}

struct B {
    m: Mesh,
    r: Rng,
    lod: usize,
    /// Size factors of flower and leaf organs that keep a level's projected areas at the
    /// finest level's ([`build`]).
    gain: [f32; 2],
}

const UP: Vec3 = Vec3::Z;

fn polar(az: f32, el: f32) -> Vec3 {
    vec3(az.cos() * el.cos(), az.sin() * el.cos(), el.sin())
}

impl B {
    fn pick<T: Copy>(&self, x: [T; LODS]) -> T {
        x[self.lod]
    }

    /// Smooth grid of `nu` x `nv` cells over u in -1..1, v in 0..1.
    fn grid(&mut self, nu: usize, nv: usize, slot: u32, ao: impl Fn(f32, f32) -> f32, f: impl Fn(f32, f32) -> Vec3) {
        let base = self.m.vtx.len() as u32;
        let mat = slot | (((self.r.f() * 255.0) as u32) << 8);
        for j in 0..=nv {
            for i in 0..=nu {
                let (u, v) = (i as f32 / nu as f32 * 2.0 - 1.0, j as f32 / nv as f32);
                let e = 0.02;
                let du = f(u + e, v) - f(u - e, v);
                let (v0, v1) = ((v - e).max(0.004), (v + e).min(0.98));
                let dv = f(u * 0.96, v1) - f(u * 0.96, v0);
                let n = du.cross(dv).try_normalize().unwrap_or(UP);
                let q = |x: f32| (x * 127.0).round() as i8;
                self.m.vtx.push(Vertex { pos: f(u, v).to_array(), nrm: [q(n.x), q(n.y), q(n.z), q(ao(u, v).clamp(0.0, 1.0))], uv: [u, v], mat });
            }
        }
        let w = nu as u32 + 1;
        for j in 0..nv as u32 {
            for i in 0..nu as u32 {
                let a = base + j * w + i;
                self.m.idx.extend([a, a + 1, a + w, a + w, a + 1, a + w + 1]);
            }
        }
    }

    fn blade(&mut self, fr: Frame, b: Blade, nu: usize, nv: usize, shape: impl Fn(f32) -> f32) {
        let (s, ph) = (fr.s(), self.r.f() * TAU);
        let mut b = b;
        if b.slot == PETAL || b.slot == ACCENT {
            b.len *= self.gain[0];
            b.hw *= self.gain[0];
        } else if b.slot == LEAF {
            b.hw *= self.gain[1].powf(0.6);
            b.len *= self.gain[1].powf(0.4);
        }
        self.grid(nu, nv, b.slot, |_, v| b.ao[0] + (b.ao[1] - b.ao[0]) * v, |u, v| {
            // centreline: constant curvature
            let a = b.droop * v;
            let (along, down) = if b.droop.abs() < 1e-3 { (v, 0.0) } else { (a.sin() / b.droop, (1.0 - a.cos()) / b.droop) };
            let n = fr.n * a.cos() + fr.t * a.sin();
            // one quad has no vertex at its widest point: give it the mean width
            let w = b.hw * if nv == 1 { 0.7 * shape(0.5) } else { shape(v) };
            let lift = w * (b.fold * u.abs() + b.cup * u * u + b.wave * u * u * (v * 17.0 + ph + u).sin());
            let back = b.sweep * b.len * u * u * (1.0 - v).powi(3);
            fr.o + (fr.t * along - fr.n * down) * b.len - fr.t * back + s * (u * w) + n * lift
        });
    }

    /// Tube along a quadratic Bezier.
    fn tube(&mut self, p: [Vec3; 3], r0: f32, r1: f32, slot: u32, ao: [f32; 2]) {
        let (sides, segs) = (self.pick([7, 5, 3, 2]), self.pick([7, 4, 2, 1]));
        let at = move |v: f32| p[0] * ((1.0 - v) * (1.0 - v)) + p[1] * (2.0 * v * (1.0 - v)) + p[2] * (v * v);
        let side = (p[2] - p[0]).normalize_or(UP).any_orthonormal_vector();
        self.grid(sides, segs, slot, move |_, v| ao[0] + (ao[1] - ao[0]) * v, move |u, v| {
            let t = ((p[1] - p[0]) * (1.0 - v) + (p[2] - p[1]) * v).normalize_or(UP);
            let a = (side - t * side.dot(t)).normalize_or(Vec3::X);
            let th = -u * PI;
            at(v) + (a * th.cos() + t.cross(a) * th.sin()) * (r0 + (r1 - r0) * v)
        });
    }

    /// A stem from the crown: control points, leaning outward.
    fn stem(&mut self, az: f32, lean: f32, h: f32, r: f32) -> [Vec3; 3] {
        let out = polar(az, 0.0);
        let base = out * (0.012 * (1.0 + lean * 4.0));
        let p = [base, base + UP * (h * 0.55) + out * (h * lean * 0.25), base + UP * h + out * (h * lean)];
        if self.lod < 3 {
            self.tube(p, r, r * 0.7, STEM, [0.35, 0.95]);
        }
        p
    }

    /// Leaflets fanned from one point (lupine, geranium, columbine).
    #[allow(clippy::too_many_arguments)]
    fn palmate(&mut self, o: Vec3, up: Vec3, n: usize, len: f32, hw: f32, full: f32, cup: f32, seg: (usize, usize), ao: f32, shape: impl Fn(f32) -> f32 + Copy) {
        let fr = Frame::new(o, up.any_orthonormal_vector(), up);
        let turn = self.r.f() * TAU;
        for k in 0..n {
            let a = turn + (k as f32 / (n as f32 - if full < 6.0 { 1.0 } else { 0.0 }) - 0.5) * full;
            let dir = fr.t * a.cos() + fr.s() * a.sin();
            let t = dir * cup.cos() + up * cup.sin();
            let l = len * self.r.range(0.88, 1.1);
            self.blade(Frame::new(o, t, up), Blade { len: l, hw, droop: 0.5, fold: 0.35, ao: [ao * 0.8, ao], ..Default::default() }, seg.0, seg.1, shape);
        }
    }

    // -------------------------------------------------------------- flowers

    /// A composite head: rays around a domed disc, bracts beneath.
    fn head(&mut self, o: Vec3, dir: Vec3, d: f32, rays: u32, disc: f32) {
        let fr = Frame::new(o, dir, Vec3::X);
        let (a0, b0) = (fr.n, fr.s());
        let (rd, rr) = (d * 0.5 * disc, d * 0.5 * if self.lod == 3 { self.gain[0] } else { 1.0 });
        if self.lod == 3 {
            // the ray disc as a six-sided shallow cone
            self.grid(6, 1, PETAL, |_, _| 1.0, |u, v| {
                let th = u * PI;
                o + (a0 * th.cos() + b0 * th.sin()) * (rr * 0.88 * v.max(0.01)) + fr.t * (d * 0.02 * (1.0 - v))
            });
            return;
        }
        let n = if self.lod == 2 { (rays / 2).max(6) } else { rays };
        let wide = PI * rr / n as f32 * self.pick([1.0, 1.0, 1.12, 1.0]);
        let lift = self.r.range(-0.12, 0.22);
        for k in 0..n {
            let th = k as f32 / n as f32 * TAU + self.r.range(-0.07, 0.07);
            let out = a0 * th.cos() + b0 * th.sin();
            let el = lift + self.r.range(-0.16, 0.12);
            let t = out * el.cos() + fr.t * el.sin();
            let len = (rr - rd * 0.7) * self.r.range(0.9, 1.06);
            let b = Blade { len, hw: wide * 0.60, droop: self.r.range(0.05, 0.5), fold: -0.10, cup: 0.14, slot: PETAL, ao: [0.75, 1.0], wave: 0.05, ..Default::default() };
            let (nu, nv) = self.pick([(4, 7), (2, 3), (1, 2), (1, 1)]);
            self.blade(Frame::new(o + out * (rd * 0.7) - fr.t * (d * 0.004), t, fr.t), b, nu, nv, |v| (0.34 + 0.95 * v.powf(0.7)).min(1.0) * (1.0 - ((v - 0.72) / 0.28).max(0.0).powi(2) * 0.86));
        }
        let (nu, nv) = self.pick([(22, 8), (10, 3), (6, 1), (4, 1)]);
        let h = rd * 0.55;
        self.grid(nu, nv, CENTRE, |_, v| 0.75 + 0.25 * (1.0 - v), |u, v| {
            let th = u * PI;
            let q = 1.0 - v; // 0 at the apex, wound so the dome faces out
            let r = rd * (1.0 - q).max(0.001);
            o + (a0 * th.cos() + b0 * th.sin()) * r + fr.t * (h * (1.0 - (1.0 - q).powi(2)).max(0.0))
        });
        if self.lod < 2 {
            let n = self.pick([14, 7, 0, 0]);
            for k in 0..n {
                let th = k as f32 / n as f32 * TAU;
                let out = a0 * th.cos() + b0 * th.sin();
                let b = Blade { len: rd * self.r.range(1.1, 1.5), hw: rd * 0.24, droop: -0.5, slot: ACCENT, ao: [0.4, 0.6], ..Default::default() };
                self.blade(Frame::new(o - fr.t * (d * 0.10), out + fr.t * 0.35, fr.t), b, 1, 3, |v| 1.0 - v * v);
            }
        }
    }

    /// A pea flower (lupine): standing banner, two wings closed over the keel.
    fn pea(&mut self, fr: Frame, s: f32) {
        if self.lod >= 2 {
            // the pale banner patch is about a fifth of what shows
            let slot = if self.r.f() < 0.20 { ACCENT } else { PETAL };
            let b = Blade { len: s, hw: s * 0.42, droop: 0.3, cup: 0.5, slot, ao: [0.6, 1.0], ..Default::default() };
            self.blade(fr, b, 1, 1, |_| 1.0);
            return;
        }
        let (nu, nv) = self.pick([(4, 5), (2, 2), (1, 1), (1, 1)]);
        let round = |v: f32| (4.0 * v * (1.0 - v)).max(0.02).powf(0.55).max(if v < 0.2 { 0.35 } else { 0.0 });
        let banner = Frame::new(fr.o, fr.t * 0.45 + fr.n, fr.n * 0.45 - fr.t);
        self.blade(banner, Blade { len: s * 0.92, hw: s * 0.40, droop: 0.9, fold: -0.45, slot: ACCENT, ao: [0.6, 1.0], ..Default::default() }, nu, nv, round);
        for sgn in [-1.0f32, 1.0] {
            let n = (fr.s() * sgn + fr.n * 0.25).normalize();
            let w = Frame::new(fr.o + fr.s() * (sgn * s * 0.10), fr.t + fr.n * 0.08, n);
            self.blade(w, Blade { len: s, hw: s * 0.27, droop: 0.55, cup: -0.55, fold: 0.0, slot: PETAL, ao: [0.6, 1.0], ..Default::default() }, nu, nv, round);
        }
    }

    /// Open cup of `n` broad petals.
    fn cup(&mut self, o: Vec3, dir: Vec3, n: u32, d: f32, open: f32, stamens: usize) {
        let fr = Frame::new(o, dir, vec3(0.3, 0.9, 0.1));
        let turn = self.r.f() * TAU;
        let len = d * 0.5 / open.cos().max(0.35);
        for k in 0..n {
            let th = turn + (k as f32 + self.r.range(-0.05, 0.05)) / n as f32 * TAU;
            let out = fr.n * th.cos() + fr.s() * th.sin();
            let t = out * open.cos() + fr.t * open.sin();
            let b = Blade { len, hw: PI * d * 0.5 / n as f32 * 0.88, droop: self.r.range(0.25, 0.6), cup: 0.30, fold: 0.0, wave: 0.05, slot: PETAL, ao: [0.6, 1.0], ..Default::default() };
            let (nu, nv) = self.pick([(8, 9), (4, 4), (2, 2), (1, 1)]);
            self.blade(Frame::new(o + out * (d * 0.015), t, fr.t * open.cos() - out * open.sin()), b, nu, nv, |v| (0.16 + 0.95 * v.powf(0.75)).min(1.0) * (1.0 - ((v - 0.66) / 0.34).max(0.0).powi(3) * 0.93));
        }
        if self.lod < 2 {
            for k in 0..stamens {
                let th = k as f32 * 2.399;
                let r = d * 0.10 * ((k as f32 + 0.5) / stamens as f32).sqrt();
                let p = o + (fr.n * th.cos() + fr.s() * th.sin()) * r;
                let tip = p + fr.t * (d * self.r.range(0.14, 0.22)) + (p - o) * 0.6;
                self.anther(p, tip, d * 0.012);
            }
        }
    }

    fn anther(&mut self, p: Vec3, tip: Vec3, r: f32) {
        let l = self.lod;
        if l > 0 {
            self.lod = 2;
        } else {
            self.lod = 1;
        }
        self.tube([p, (p + tip) * 0.5, tip], r * 0.4, r * 0.4, CENTRE, [0.6, 0.9]);
        let d = (tip - p).normalize_or(UP);
        self.tube([tip - d * r, tip + d * r, tip + d * (r * 4.0)], r * 1.1, r * 0.8, CENTRE, [1.0, 1.0]);
        self.lod = l;
    }
}

/// Oval leaf outline with its widest point at `at`.
fn oval(v: f32, at: f32) -> f32 {
    let p = at.ln() / 0.5f32.ln();
    (PI * v.clamp(0.0, 1.0).powf(1.0 / p)).sin().max(0.0).powf(0.8)
}

fn lerp3(p: [Vec3; 3], v: f32) -> Vec3 {
    p[0] * ((1.0 - v) * (1.0 - v)) + p[1] * (2.0 * v * (1.0 - v)) + p[2] * (v * v)
}

/// The plant. Coarser levels are sized so their flower and leaf areas seen from 35 degrees
/// match the finest level's: a hillside keeps its colour through every hand-off (rule 4).
pub fn build(species: usize, variant: usize, lod: usize) -> Mesh {
    if variant == FLOWERING {
        let mut m = build(species, 0, lod);
        let leafy = |i: u32| !matches!(m.vtx[i as usize].mat & 255, PETAL | CENTRE | ACCENT);
        m.idx = m.idx.chunks_exact(3).filter(|t| leafy(t[0])).flatten().copied().collect();
        return m;
    }
    let mut gain = [1.0; 2];
    if lod > 0 {
        let el = 35f32.to_radians();
        let want = projected(&build_with(species, variant, 0, [1.0; 2]), el);
        for _ in 0..8 {
            let have = projected(&build_with(species, variant, lod, gain), el);
            gain[0] = (gain[0] * (want[0] / have[0].max(1e-7)).sqrt()).clamp(0.3, 4.0);
            gain[1] = (gain[1] * (want[1] / have[1].max(1e-7)).powf(0.8)).clamp(0.3, 10.0);
        }
    }
    build_with(species, variant, lod, gain)
}

fn build_with(species: usize, variant: usize, lod: usize, gain: [f32; 2]) -> Mesh {
    let s = &SPECIES[species];
    let mut b = B { m: Mesh::default(), r: Rng([species as u32, variant as u32, 0x666c_6f77], Cell::new(0)), lod, gain };
    match s.form {
        Form::Composite => composite(&mut b, s, variant),
        Form::Lupine => raceme(&mut b, s),
        Form::Penstemon => raceme(&mut b, s),
        Form::Mallow => raceme(&mut b, s),
        Form::Paintbrush => paintbrush(&mut b, s),
        Form::Sego => sego(&mut b, s),
        Form::Columbine => columbine(&mut b, s),
        Form::Geranium => geranium(&mut b, s),
        Form::Umbel => umbel(&mut b, s),
        Form::Fern => fern(&mut b, variant),
    }
    b.m
}

fn composite(b: &mut B, s: &Species, variant: usize) {
    let basal = s.leaves <= 16;
    let keep = b.pick([1usize, 1, 1, 3]);
    let wide = b.pick([1.0, 1.0, 1.0, 1.7]);
    if basal {
        for k in 0..s.leaves as usize {
            b.r.organ(1, k, 0);
            let az = k as f32 * 2.399 + b.r.range(-0.3, 0.3);
            let el = b.r.range(0.55, 1.25);
            let (len, hw) = (s.leaf_m[0] * b.r.range(0.7, 1.12), s.leaf_m[1] * 0.5 * b.r.range(0.8, 1.1));
            let pet = len * b.r.range(0.35, 0.6);
            let (droop, wave) = (b.r.range(0.5, 1.3), b.r.range(0.03, 0.14));
            if k % keep != 0 {
                continue;
            }
            let out = polar(az, el);
            let o = polar(az, 0.0) * 0.015;
            let tip = o + out * pet;
            if b.lod < 3 {
                b.tube([o, o + out * (pet * 0.5) + UP * 0.01, tip], 0.0035, 0.0025, STEM, [0.3, 0.5]);
            }
            let arrow = s.code == "BASA3";
            let (nu, nv) = b.pick([(8, 12), (4, 6), (2, 3), (1, 2)]);
            let bl = Blade { len, hw: hw * wide, droop, fold: 0.22, wave, sweep: if arrow { 0.17 } else { 0.0 }, slot: LEAF, ao: [0.5, 0.95], ..Default::default() };
            let fr = Frame::new(tip, out, UP);
            if arrow {
                b.blade(fr, bl, nu, nv, |v| (v * 14.0 + 0.10).min(1.0) * (1.0 - v.powf(1.7)).max(0.0).powf(0.85));
            } else {
                b.blade(fr, bl, nu, nv, |v| oval(v, 0.42));
            }
        }
    }
    // every level keeps all heads (they carry the colour); leaves are thinned instead
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.399 + b.r.range(-0.4, 0.4);
        let h = s.stem_m * b.r.range(0.72, 1.12);
        let p = b.stem(az, 0.18 + 0.35 * (k as f32 / s.stems as f32), h, if basal { 0.0032 } else { 0.0016 });
        b.r.organ(3, k, 0);
        // heads face up and lean toward the south-east morning sun
        let dir = (p[2] - p[1]).normalize_or(UP) + vec3(0.45, -0.35, 0.35) + vec3(b.r.range(-0.5, 0.5), b.r.range(-0.5, 0.5), 0.0);
        let d = s.head_m * b.r.range(0.84, 1.1);
        // leafy groundsel: one plant in three is in flower
        if s.code != "SETR" || variant == 0 {
            b.head(p[2], dir, d, s.parts, if basal { 0.25 } else { 0.32 });
        }
        let n = if basal { 2 } else { (s.leaves / s.stems.min(6)) as usize };
        for i in 0..n {
            b.r.organ(4, k, i);
            let v = 0.12 + 0.7 * i as f32 / n as f32;
            let a = az + i as f32 * 2.0 + b.r.f();
            let len = if basal { s.leaf_m[0] * 0.28 } else { s.leaf_m[0] } * b.r.range(0.7, 1.1);
            if i % keep != 0 {
                continue;
            }
            let bl = Blade { len, hw: if basal { len * 0.10 } else { s.leaf_m[1] * 0.5 } * wide, droop: 0.7, slot: LEAF, ao: [0.6, 0.9], ..Default::default() };
            let (nu, nv) = b.pick([(4, 6), (2, 3), (1, 2), (1, 1)]);
            b.blade(Frame::new(lerp3(p, v), polar(a, 0.6), UP), bl, nu, nv, |v| oval(v, 0.35).max(0.15 * (1.0 - v)));
        }
    }
}

/// Lupine, penstemon and globemallow: flowers in whorls up the stem.
fn raceme(b: &mut B, s: &Species) {
    let lean = 0.28;
    let keep = b.pick([1usize, 1, 2, 4]);
    let wide = b.pick([1.0, 1.0, 1.35, 2.0]);
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.399 + b.r.range(-0.5, 0.5);
        let h = s.stem_m * b.r.range(0.72, 1.12);
        let p = b.stem(az, lean * (0.3 + k as f32 / s.stems as f32), h, 0.0021);
        let axis = (p[2] - p[1]).normalize_or(UP);
        let v0 = 1.0 - (s.head_m / h).min(0.7);
        // leaves along the stem
        let nl = (s.leaves / s.stems).max(3) as usize;
        for i in 0..nl {
            b.r.organ(4, k, i);
            let v = 0.12 + (v0 - 0.10) * (i as f32 + 0.5) / nl as f32;
            let a = az + i as f32 * 2.399 + b.r.f();
            let o = lerp3(p, v);
            if i % keep != 0 {
                continue;
            }
            match s.form {
                Form::Lupine => {
                    let pet = b.r.range(0.03, 0.07) * (1.3 - v);
                    let q = o + polar(a, 0.65) * pet;
                    if b.lod < 2 {
                        b.tube([o, o + polar(a, 0.9) * (pet * 0.5), q], 0.0009, 0.0007, STEM, [0.5, 0.7]);
                    }
                    let up = UP + polar(a, 0.0) * 0.45;
                    let (n, seg) = b.pick([(8, (2, 5)), (7, (2, 2)), (5, (1, 1)), (3, (1, 1))]);
                    b.palmate(q, up.normalize(), n, s.leaf_m[0], s.leaf_m[1] * 0.5 * b.pick([1.0, 1.0, 1.5, 2.6]), TAU * 0.999, 0.35, seg, 0.5 + 0.4 * v, |v| oval(v, 0.62).max(0.12));
                }
                Form::Penstemon => {
                    for sgn in [0.0, PI] {
                        let bl = Blade { len: s.leaf_m[0] * (1.25 - 0.7 * v), hw: s.leaf_m[1] * 0.5 * wide, droop: 0.8, slot: LEAF, ao: [0.5, 0.95], ..Default::default() };
                        let (nu, nv) = b.pick([(4, 7), (2, 3), (1, 2), (1, 1)]);
                        b.blade(Frame::new(o, polar(a + sgn, 0.7), UP), bl, nu, nv, |v| oval(v, 0.33).max(0.45 * (1.0 - v)));
                    }
                }
                _ => {
                    let q = o + polar(a, 0.5) * 0.02;
                    let (n, seg) = b.pick([(5, (2, 4)), (3, (2, 2)), (3, (1, 1)), (1, (1, 1))]);
                    b.palmate(q, (UP + polar(a, 0.0) * 0.7).normalize(), n, s.leaf_m[0], s.leaf_m[1] * 0.22 * wide, 4.4, 0.2, seg, 0.5 + 0.4 * v, |v| (0.3 + v).min(1.0) * (1.0 - v.powi(4) * 0.8));
                }
            }
        }
        if b.lod == 3 {
            // the raceme as a tapering five-sided spike
            let (o, l) = (lerp3(p, v0), s.head_m);
            let side = axis.any_orthonormal_vector();
            let r = s.head_m * 0.08 * b.gain[0];
            b.grid(5, 2, PETAL, |_, v| 0.7 + 0.3 * v, |u, v| {
                let th = -u * PI;
                o + axis * (l * v) + (side * th.cos() + axis.cross(side) * th.sin()) * (r * (1.0 - 0.75 * v))
            });
            continue;
        }
        if let Some(kind) = penstemon_paintbrush::kind(s.code) {
            // measured whorls (docs/research/species/penstemon-paintbrush.md)
            let keep = b.pick([1usize, 1, 2, 1]);
            for f in penstemon_paintbrush::flowers(kind, b.r.0, 0, k as u32).into_iter().step_by(keep) {
                let o = lerp3(p, 1.0 - f.below_tip_m / h);
                let out = polar(az + f.az, f.el);
                if b.lod == 0 {
                    b.tube([o, o + out * (f.stalk_m * 0.5), o + out * f.stalk_m], 0.0006, 0.0006, STEM, [0.6, 0.7]);
                }
                penstemon_flower(b, Frame::new(o + out * f.stalk_m, out, UP), f.len_m);
            }
            continue;
        }
        let nf = b.pick([s.parts, s.parts, s.parts / 2, 0]);
        for i in 0..nf {
            b.r.organ(5, k, i as usize);
            let q = (i as f32 + 0.5) / nf as f32;
            // lupine and penstemon flowers stand in separate whorls, with stem showing between
            let ring = match s.form {
                Form::Lupine | Form::Penstemon => ((i / 5) as f32 + 0.5 + b.r.range(-0.08, 0.08)) / nf.div_ceil(5) as f32,
                _ => q,
            };
            let v = v0 + (1.0 - v0) * ring;
            let o = lerp3(p, v);
            // young flowers and buds at the top are smaller
            let size = 1.0 - 0.72 * (q - 0.45).max(0.0) / 0.55;
            match s.form {
                Form::Lupine => {
                    let a = i as f32 * TAU / 5.0 + (i / 5) as f32 * 0.6 + b.r.range(-0.15, 0.15);
                    let out = polar(a, 0.35 + 0.5 * q);
                    let st = o + out * (0.009 * size);
                    if b.lod == 0 {
                        b.tube([o, o + out * (0.005 * size), st], 0.0006, 0.0006, STEM, [0.6, 0.7]);
                    }
                    b.pea(Frame::new(st, out, UP), 0.0125 * size * b.pick([1.0, 1.0, 1.3, 1.0]));
                }
                Form::Penstemon => {
                    let a = az + b.r.range(-1.5, 1.5);
                    let out = polar(a, 0.05 + 0.3 * q);
                    penstemon_flower(b, Frame::new(o, out, UP), 0.024 * (0.55 + 0.45 * size));
                }
                _ => {
                    let a = i as f32 * 2.399;
                    let out = polar(a, 0.45 + 0.4 * q);
                    b.cup(o + out * 0.008, out, 5, 0.022 * size, 0.55, 5);
                }
            }
        }
    }
}

fn penstemon_flower(b: &mut B, fr: Frame, l: f32) {
    let (a, c) = (fr.n, fr.s());
    let (nu, nv) = b.pick([(10, 6), (6, 3), (3, 1), (3, 1)]);
    let r = |v: f32| l * (0.07 + 0.17 * v.powf(1.4));
    let o = fr.o;
    b.grid(nu, nv, ACCENT, |_, v| 0.7 + 0.2 * v, |u, v| {
        let th = -u * PI;
        o + fr.t * (l * 0.74 * v) - a * (l * 0.10 * v * v) + (a * th.cos() + c * th.sin()) * r(v)
    });
    if b.lod > 1 {
        let bl = Blade { len: l * 0.4, hw: l * 0.3, droop: 0.2, slot: PETAL, ..Default::default() };
        b.blade(Frame::new(o + fr.t * (l * 0.7) - a * (l * 0.3), a, fr.t), Blade { len: l * 0.6, ..bl }, 1, 1, |_| 0.8);
        return;
    }
    // two upper and three lower lobes
    for th in [0.5f32, -0.5, PI, PI - 1.05, PI + 1.05] {
        let rim = a * th.cos() + c * th.sin();
        let lower = th.abs() > 1.0;
        let p = o + fr.t * (l * 0.73) - a * (l * 0.10) + rim * (r(1.0) * 0.96);
        let t = rim * 0.9 + fr.t * if lower { 0.75 } else { 0.35 };
        let bl = Blade { len: l * if lower { 0.33 } else { 0.27 }, hw: l * 0.125, droop: 0.9, cup: 0.2, slot: PETAL, ao: [0.8, 1.0], ..Default::default() };
        let (nu, nv) = b.pick([(4, 4), (2, 2), (1, 1), (1, 1)]);
        b.blade(Frame::new(p, t, fr.t - rim * 0.4), bl, nu, nv, |v| (0.75 + v).min(1.0) * (1.0 - v.powi(4) * 0.8));
    }
}

fn paintbrush(b: &mut B, s: &Species) {
    let keep = b.pick([1usize, 1, 2, 5]);
    let wide = b.pick([1.0, 1.0, 1.5, 2.4]);
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.399 + b.r.range(-0.5, 0.5);
        let h = s.stem_m * b.r.range(0.7, 1.15);
        let p = b.stem(az, 0.08 + 0.22 * k as f32 / s.stems as f32, h, 0.0017);
        let axis = (p[2] - p[1]).normalize_or(UP);
        let v0 = 1.0 - s.head_m / h;
        for i in 0..s.leaves as usize {
            b.r.organ(4, k, i);
            let v = 0.08 + (v0 - 0.08) * i as f32 / s.leaves as f32;
            let a = az + i as f32 * 2.399;
            if i % keep != 0 {
                continue;
            }
            let bl = Blade { len: s.leaf_m[0] * b.r.range(0.7, 1.1), hw: s.leaf_m[1] * 0.5 * wide, droop: 0.5, slot: LEAF, ao: [0.6, 0.95], ..Default::default() };
            let (nu, nv) = b.pick([(2, 5), (2, 2), (1, 1), (1, 1)]);
            b.blade(Frame::new(lerp3(p, v), polar(a, 0.85), UP), bl, nu, nv, |v| oval(v, 0.3).max(0.4 * (1.0 - v)));
        }
        if let Some(kind) = penstemon_paintbrush::kind(s.code) {
            // measured bracts (docs/research/species/penstemon-paintbrush.md)
            let all = penstemon_paintbrush::bracts(kind, b.r.0, 0, k as u32);
            let step = b.pick([1, 1, 2, (all.len() / 6).max(1)]);
            let (nu, nv) = b.pick([(2, 6), (2, 3), (1, 1), (1, 1)]);
            let hw = b.pick([1.0, 1.0, 2.2, 3.0]);
            for x in all.into_iter().step_by(step) {
                let o = lerp3(p, 1.0 - x.below_tip_m / h);
                let fr = Frame::new(o, polar(az + x.az, x.el), axis);
                let bract = Blade { len: x.len_m, hw: x.half_width_m * hw, droop: -0.35, cup: 0.5, slot: PETAL, ao: [0.55, 1.0], ..Default::default() };
                b.blade(fr, bract, nu, nv, |v| (0.55 + v).min(1.0) * (1.0 - v.powi(5) * 0.9));
                if b.lod > 1 {
                    continue;
                }
                // side lobes part from the blade: accent colour, as they have no green foot
                for i in 0..x.side_lobes {
                    let a = x.lobe_angle * if i < 2 { 1.0 } else { 1.7 } * if i % 2 == 0 { 1.0 } else { -1.0 };
                    let from = x.lobe_from * if i < 2 { 1.0 } else { 0.7 };
                    let t = fr.t * a.cos() + fr.s() * a.sin();
                    let lobe = Blade { len: x.len_m * (1.0 - from), hw: x.half_width_m * 0.45, slot: ACCENT, ..bract };
                    b.blade(Frame::new(o + fr.t * (x.len_m * from), t, fr.n), lobe, nu, nv, |v| 1.0 - v.powi(4) * 0.9);
                }
                if b.lod == 0 {
                    // the coloured calyx above its bract, and the beak standing out of it
                    let up = (fr.t + axis * 0.35).normalize();
                    let calyx = Blade { len: x.calyx_m, hw: 0.0022, cup: 0.9, ..bract };
                    b.blade(Frame::new(o, up, axis), calyx, nu, nv, |v| 1.0 - v.powi(4) * 0.6);
                    if x.beak_m > 0.001 {
                        let (e, tip) = (o + up * (x.calyx_m * 0.8), o + up * (x.calyx_m + x.beak_m));
                        b.tube([e, (e + tip) * 0.5, tip], 0.0012, 0.0006, CENTRE, [0.6, 1.0]);
                    }
                }
            }
            continue;
        }
        let n = b.pick([s.parts, s.parts, s.parts / 2, 6]);
        for i in 0..n {
            b.r.organ(5, k, i as usize);
            let q = (i as f32 + 0.5) / n as f32;
            let a = i as f32 * 2.399 + b.r.range(-0.2, 0.2);
            let o = lerp3(p, v0 + (1.0 - v0) * q * 0.96);
            let out = polar(a, 0.55 + 0.75 * q * q);
            let len = 0.027 * (1.0 - 0.25 * q) * b.r.range(0.85, 1.1);
            let (nu, nv) = b.pick([(2, 6), (2, 3), (1, 1), (1, 1)]);
            // three-lobed bract: a broad middle lobe and two narrow side lobes
            let lobes: &[f32] = if b.lod < 2 { &[0.0, 0.42, -0.42] } else { &[0.0] };
            let fr = Frame::new(o, out, axis);
            for &l in lobes {
                let t = fr.t * l.cos() + fr.s() * l.sin();
                let mid = l == 0.0;
                let bl = Blade { len: len * if mid { 1.0 } else { 0.85 }, hw: if mid { 0.0036 } else { 0.0015 } * b.pick([1.0, 1.0, 2.2, 3.0]), droop: -0.35, cup: 0.5, slot: PETAL, ao: [0.55, 1.0], ..Default::default() };
                b.blade(Frame::new(o, t, fr.n), bl, nu, nv, |v| (0.55 + v).min(1.0) * (1.0 - v.powi(5) * 0.9));
            }
            // the green-yellow corolla beak past the bract
            if b.lod == 0 && q > 0.2 {
                b.tube([o, o + out * (len * 0.6) + axis * 0.002, o + (out + axis * 0.35) * (len * 1.12)], 0.0012, 0.0006, CENTRE, [0.6, 1.0]);
            }
        }
    }
}

fn sego(b: &mut B, s: &Species) {
    for k in 0..s.leaves as usize {
        let az = k as f32 * 2.2 + b.r.f();
        let bl = Blade { len: s.leaf_m[0] * b.r.range(0.7, 1.2), hw: s.leaf_m[1] * 0.5 * b.pick([1.0, 1.0, 1.6, 3.0]), droop: 1.6, fold: 0.9, slot: LEAF, ao: [0.4, 0.9], ..Default::default() };
        let (nu, nv) = b.pick([(2, 9), (2, 5), (1, 3), (1, 1)]);
        b.blade(Frame::new(Vec3::ZERO, polar(az, 1.15), UP), bl, nu, nv, |v| 1.0 - 0.9 * v);
    }
    let heads = 1 + (b.r.f() * 2.2) as usize;
    let p = b.stem(b.r.f() * TAU, 0.10, s.stem_m * b.r.range(0.8, 1.15), 0.0017);
    for k in 0..heads {
        b.r.organ(2, k, 0);
        let a = b.r.f() * TAU;
        let (o, dir) = if k == 0 { (p[2], UP + polar(a, 0.0) * 0.25) } else {
            let q = lerp3(p, 0.75);
            let e = q + polar(a, 1.0) * b.r.range(0.05, 0.09);
            if b.lod < 3 {
                b.tube([q, q + polar(a, 0.7) * 0.03, e], 0.0013, 0.0011, STEM, [0.7, 0.9]);
            }
            (e, UP + polar(a, 0.0) * 0.5)
        };
        b.r.organ(3, k, 0);
        let d = s.head_m * b.r.range(0.88, 1.1);
        b.cup(o, dir, 3, d, 0.72, 6);
        if b.lod < 2 {
            // three narrow sepals between the petals
            let fr = Frame::new(o, dir, vec3(0.3, 0.9, 0.1));
            for i in 0..3 {
                let th = i as f32 * TAU / 3.0 + 0.5;
                let out = fr.n * th.cos() + fr.s() * th.sin();
                b.blade(Frame::new(o, out + fr.t * 0.7, fr.t), Blade { len: d * 0.52, hw: d * 0.055, droop: 0.4, slot: STEM, ao: [0.6, 0.9], ..Default::default() }, 2, 4, |v| 1.0 - v * v * 0.95);
            }
        }
    }
}

/// Stem leaves of a columbine, per stem (forms/geranium_columbine.rs).
const STEM_LEAVES: usize = 2;

/// A columbine leaf, twice in threes: three stalked groups of three lobed leaflets.
/// `key`: its own number on the plant.
#[allow(clippy::too_many_arguments)]
fn columbine_leaf(b: &mut B, s: &Species, key: usize, base: Vec3, az: f32, el: f32, l: f32, size: f32) {
    let hub = base + polar(az, el) * l;
    if b.lod < 2 {
        b.tube([base, (base + hub) * 0.5 + UP * 0.01, hub], 0.0013, 0.0009, STEM, [0.3, 0.6]);
    }
    let side = |m: usize| [0.0f32, 1.0, -1.0][m];
    let len = s.leaf_m[0] * size;
    for g in 0..3 {
        let group = az + side(g) * 0.95;
        let fork = hub + polar(group, 0.25) * (l * 0.78 * if g == 0 { 0.50 } else { 0.42 });
        if b.lod < 2 {
            b.tube([hub, (hub + fork) * 0.5, fork], 0.0008, 0.0006, STEM, [0.5, 0.6]);
        }
        for m in 0..b.pick([3, 3, 3, 1]) {
            b.r.organ(4, key, 3 * g + m);
            let a = group + side(m) * 1.05;
            let up = (UP + polar(a, 0.0) * b.r.range(0.0, 0.5)).normalize();
            let o = fork + polar(a, 0.1) * (len * if m == 0 { 0.45 } else { 0.10 });
            let (lobes, wide, seg) = b.pick([(3, 0.25, (3, 4)), (3, 0.25, (2, 2)), (1, 0.55, (1, 1)), (1, 1.1, (1, 1))]);
            for k in 0..lobes {
                let t = polar(a + (k as f32 - (lobes as f32 - 1.0) * 0.5) * 0.55, 0.05);
                let bl = Blade { len: len * b.r.range(0.88, 1.06), hw: s.leaf_m[1] * size * wide, droop: 0.4, fold: 0.15, ao: [0.55, 0.75], ..Default::default() };
                b.blade(Frame::new(o, t, up), bl, seg.0, seg.1, |v| (0.18 + v * 1.15).min(1.0) * (1.0 - v.powi(6) * 0.75));
            }
        }
    }
}

fn columbine(b: &mut B, s: &Species) {
    // yellow and western columbine hang their flowers, stamens far out of the mouth
    let nod = matches!(s.code, "AQFL" | "AQFO");
    for k in 0..(s.leaves as usize).saturating_sub(STEM_LEAVES * s.stems as usize) {
        b.r.organ(1, k, 0);
        let az = k as f32 * 2.399 + b.r.f() * 0.5;
        let (el, l) = (b.r.range(0.75, 1.35), b.r.range(0.08, 0.19));
        columbine_leaf(b, s, k, Vec3::ZERO, az, el, l, 1.0);
    }
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.399 + b.r.range(-0.5, 0.5);
        let p = b.stem(az, 0.12 + 0.30 * k as f32 / s.stems as f32, s.stem_m * b.r.range(0.72, 1.15), 0.0012);
        for (j, (v, size)) in [(0.40, 0.75), (0.65, 0.5)].into_iter().enumerate() {
            let key = 128 + STEM_LEAVES * k + j;
            b.r.organ(1, key, 0);
            let (a, l) = (az + v * 9.0, 0.13 * size * b.r.range(0.7, 1.2));
            columbine_leaf(b, s, key, lerp3(p, v), a, b.r.range(0.4, 0.9), l, size);
        }
        b.r.organ(3, k, 0);
        let face = az + b.r.range(-0.8, 0.8);
        let dir = polar(face, if nod { -b.r.range(0.6, 1.45) } else { b.r.range(0.45, 1.15) });
        let d = s.head_m * b.r.range(0.88, 1.1); // before the stalk, whose tube draws a number on two levels only
        // a hanging flower sits on a hooked stalk
        let c = if nod { p[2] + polar(face, 0.0) * 0.024 - UP * 0.004 } else { p[2] };
        if nod && b.lod < 2 {
            b.tube([p[2], p[2] + polar(face, 0.0) * 0.012 + UP * 0.018, c], 0.0008, 0.0007, STEM, [0.8, 0.9]);
        }
        let fr = Frame::new(c, dir, vec3(0.2, 0.5, 0.8));
        let ring = |th: f32| fr.n * th.cos() + fr.s() * th.sin();
        for i in 0..5 {
            let th = i as f32 * TAU / 5.0;
            // the sepals spread flat behind the cup
            let out = ring(th);
            let (nu, nv) = b.pick([(6, 8), (3, 4), (2, 2), (1, 2)]);
            let bl = Blade { len: d * 0.56, hw: d * 0.165, droop: 0.35, cup: 0.18, fold: 0.1, slot: ACCENT, ao: [0.7, 1.0], wave: 0.05, ..Default::default() };
            b.blade(Frame::new(c, out + fr.t * 0.12, fr.t), bl, nu, nv, |v| oval(v, 0.45).max(0.25 * (1.0 - v)));
            // petal blades form the cup between them, each with a spur behind
            let th = th + TAU / 10.0;
            let out = ring(th);
            let o = c + out * (d * 0.05) + fr.t * (d * 0.02);
            let bl = Blade { len: d * 0.27, hw: d * 0.100, droop: 0.5, cup: 0.45, fold: 0.0, slot: PETAL, ao: [0.75, 1.0], ..Default::default() };
            b.blade(Frame::new(o, out * 0.75 + fr.t, fr.t - out * 0.75), bl, nu.min(4), nv.min(6), |v| (0.5 + 0.9 * v).min(1.0) * (1.0 - v.powi(4) * 0.8));
            if b.lod < 3 {
                let e = c - fr.t * (d * 0.62) + out * (d * 0.26);
                b.tube([o, c - fr.t * (d * 0.3) + out * (d * 0.10), e], d * 0.035, d * 0.008, ACCENT, [0.8, 0.9]);
            }
        }
        if b.lod < 2 {
            for i in 0..b.pick([22, 9, 0, 0]) {
                let th = i as f32 * 2.399;
                let q = c + ring(th) * (d * 0.045 * ((i as f32 + 0.5) / 22.0).sqrt());
                b.anther(q, q + fr.t * (d * (b.r.range(0.16, 0.25) + if nod { 0.28 } else { 0.0 })), d * 0.010);
            }
        }
    }
}

fn geranium(b: &mut B, s: &Species) {
    for k in 0..s.leaves as usize {
        b.r.organ(1, k, 0);
        let az = k as f32 * 2.399 + b.r.f() * 0.5;
        let l = b.r.range(0.08, 0.26);
        let q = polar(az, b.r.range(0.7, 1.25)) * l;
        if b.lod < 3 {
            b.tube([Vec3::ZERO, q * 0.5 + UP * 0.01, q], 0.0014, 0.0011, STEM, [0.3, 0.6]);
        }
        b.r.organ(4, k, 0);
        let up = (UP + polar(az, 0.0) * 0.5).normalize();
        let (n, seg) = b.pick([(5, (6, 7)), (5, (2, 3)), (3, (1, 1)), (2, (1, 1))]);
        b.palmate(q, up, n, s.leaf_m[0], s.leaf_m[1] * 0.5 * b.pick([1.0, 1.0, 1.5, 2.4]), 5.0, 0.15, seg, 0.7, |v| (0.10 + v * 1.25).min(1.0) * (1.0 - ((v - 0.6) / 0.4).max(0.0) * 0.8));
    }
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.399 + b.r.range(-0.5, 0.5);
        let p = b.stem(az, 0.12 + 0.30 * k as f32 / s.stems as f32, s.stem_m * b.r.range(0.7, 1.15), 0.0013);
        if s.code != "THFE" {
            let o = p[0] * 0.144 + p[1] * 0.471 + p[2] * 0.385; // 0.62 of the way up
            for a in [az + 1.2, az + 1.2 + PI] {
                let (n, seg) = b.pick([(5, (6, 7)), (5, (2, 3)), (3, (1, 1)), (2, (1, 1))]);
                b.palmate(o + polar(a, 0.6) * 0.02, (UP + polar(a, 0.0) * 0.6).normalize(), n, s.leaf_m[0] * 0.62, s.leaf_m[1] * 0.31 * b.pick([1.0, 1.0, 1.5, 2.4]), 5.0, 0.15, seg, 0.8, |v| (0.10 + v * 1.25).min(1.0) * (1.0 - ((v - 0.6) / 0.4).max(0.0) * 0.8));
            }
        }
        for i in 0..2 {
            b.r.organ(5, k, i);
            let a = az + i as f32 * 2.6 + b.r.f();
            let o = p[2] + polar(a, 0.9) * b.r.range(0.012, 0.035);
            if b.lod < 2 {
                b.tube([p[2], (p[2] + o) * 0.5, o], 0.0008, 0.0007, STEM, [0.8, 0.9]);
            }
            // buds, half open and full flowers, facing every way but down
            b.r.organ(6, k, i);
            let age = b.r.f();
            b.cup(o, UP * b.r.range(0.25, 1.0) + polar(a, 0.0) * b.r.range(0.3, 1.1), 5, s.head_m * (0.55 + 0.6 * age), 0.75 - 0.5 * age, 10);
        }
    }
}

/// Cow parsnip: a stout stem, broad three-part leaves, a flat head of small white umbels.
fn umbel(b: &mut B, s: &Species) {
    // a shallow dome seen as flowers, not as a plate: its rim is ragged
    fn dome(b: &mut B, o: Vec3, d: Vec3, r: f32, sides: usize) {
        let r = r * b.gain[0];
        let (x, ph) = (d.any_orthonormal_vector(), b.r.f() * TAU);
        let y = d.cross(x);
        b.grid(sides, 1, PETAL, |_, v| 1.0 - 0.3 * v, |u, v| {
            let th = u * PI;
            let e = r * v * (0.86 + 0.14 * (th * 5.0 + ph).sin());
            o + (x * th.cos() - y * th.sin()) * e + d * (r * 0.35 * (1.0 - v * v))
        });
    }
    let lobed = b.lod < 2;
    for k in 0..s.stems as usize {
        b.r.organ(2, k, 0);
        let az = k as f32 * 2.6 + b.r.f();
        let h = s.stem_m * b.r.range(0.62, 1.1);
        let p = b.stem(az, 0.06 + 0.16 * k as f32, h, 0.0065);
        for i in 0..s.leaves as usize {
            b.r.organ(4, k, i);
            let v = 0.05 + 0.62 * i as f32 / s.leaves as f32;
            let a = az + i as f32 * 2.399 + b.r.f() * 0.6;
            let q = lerp3(p, v) + polar(a, 0.75) * (0.20 * (1.1 - v));
            if b.lod < 3 {
                b.tube([lerp3(p, v), lerp3(p, v + 0.02) + polar(a, 0.9) * 0.07, q], 0.0042, 0.0028, STEM, [0.4, 0.6]);
            }
            b.r.organ(6, k, i);
            let (n, seg) = b.pick([(3, (8, 12)), (3, (4, 6)), (3, (1, 2)), (2, (1, 1))]);
            b.palmate(q, (UP + polar(a, 0.0) * 0.55).normalize(), n, s.leaf_m[0] * (1.15 - 0.6 * v), s.leaf_m[1] * 0.5, 2.6, 0.08, seg, 0.6 + 0.3 * v, move |v| {
                let teeth = if lobed { 0.74 + 0.26 * (v * 10.5).sin().abs() } else { 0.9 };
                (0.18 + v * 2.2).min(1.0) * (1.0 - v.powi(3)).max(0.0) * teeth
            });
        }
        let r = s.head_m * 0.5 * if k == 0 { 1.0 } else { 0.72 };
        if b.lod == 3 {
            dome(b, p[2] + UP * (r * 0.4), UP, r * 0.8, 5);
            continue;
        }
        for i in 0..s.parts as usize {
            let q = ((i as f32 + 0.5) / s.parts as f32).sqrt();
            let out = polar(i as f32 * 2.399, 0.0) * (r * q);
            let o = p[2] + out + UP * (r * (0.55 - 0.22 * q * q));
            if b.lod < 2 {
                b.tube([p[2], p[2] + out * 0.35 + UP * (r * 0.3), o], 0.0011, 0.0008, STEM, [0.7, 0.8]);
            }
            let up = (UP + out * (0.5 / r)).normalize();
            if b.lod == 0 {
                for j in 0..14 {
                    let e = polar(j as f32 * 2.399, 0.0) * (r * 0.19 * ((j as f32 + 0.5) / 14.0).sqrt());
                    dome(b, o + e, up, r * 0.050, 5);
                }
            } else {
                dome(b, o, up, r * 0.18, 5);
            }
        }
    }
}

/// Bracken: the measured fronds of `forms::ferns`, drawn as leaflets near and whole pinnae far.
fn fern(b: &mut B, variant: usize) {
    let addr = [variant as u32, 0, 0];
    let cut = b.pick([2, 2, 1, 1]);
    let (nu, nv) = b.pick([(2, 3), (1, 1), (2, 4), (1, 1)]);
    for n in 0..fronds(Fern::Bracken, addr, 0) {
        let f = frond(Fern::Bracken, addr, n, 0, CANOPY_MM);
        let foot = vec3(f.foot[0], f.foot[1], 0.0);
        let top = foot + UP * f.stalk_m;
        if b.lod < 3 {
            b.tube([foot, (foot + top) * 0.5, top], 0.0030, 0.0022, STEM, [0.4, 0.8]);
        }
        for l in leaflets(&f, cut) {
            let (along, across) = (Vec3::from(l.along), Vec3::from(l.across));
            let bl = Blade { len: l.len, hw: l.half_w, droop: 0.2, fold: 0.12, ao: [0.7, 0.95], ..Default::default() };
            // a leaflet has parallel sides, a whole pinna tapers
            b.blade(Frame::new(l.base.into(), along, across.cross(along)), bl, nu, nv, |v| if cut == 2 { 1.0 - 0.9 * v * v * v } else { 1.35 * (1.02 - v).powf(0.8) });
        }
    }
}

/// Projected areas (m^2) of the flower and of the leaf and stem parts of a mesh, seen from
/// `el` radians above the horizon with self-occlusion: a small orthographic depth buffer.
/// The far drifts use these, so they hold the near plants' colour (rule 4).
pub fn projected(m: &Mesh, el: f32) -> [f32; 2] {
    const N: usize = 160;
    let q = Quat::from_rotation_x(-(std::f32::consts::FRAC_PI_2 - el));
    let pts: Vec<Vec3> = m.vtx.iter().map(|v| q * Vec3::from(v.pos)).collect();
    let lo = pts.iter().fold(Vec3::MAX, |a, &p| a.min(p));
    let hi = pts.iter().fold(Vec3::MIN, |a, &p| a.max(p));
    let px = ((hi.x - lo.x).max(hi.y - lo.y) / N as f32).max(1e-6);
    let mut z = vec![(f32::MIN, 0u8); N * N];
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| (pts[i as usize] - lo) / px);
        let slot = m.vtx[t[0] as usize].mat & 255;
        let kind = if slot == PETAL || slot == CENTRE || slot == ACCENT { 1 } else { 2 };
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-9 {
            continue;
        }
        let r = |f: fn(f32, f32) -> f32, k: usize| f(f(a[k], b[k]), c[k]).clamp(0.0, N as f32);
        let (x0, x1, y0, y1) = (r(f32::min, 0), r(f32::max, 0), r(f32::min, 1), r(f32::max, 1));
        for y in y0.floor() as usize..(y1.ceil() as usize).min(N) {
            for x in x0.floor() as usize..(x1.ceil() as usize).min(N) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b.x - fx) * (c.y - fy) - (c.x - fx) * (b.y - fy)) / area;
                let w1 = ((c.x - fx) * (a.y - fy) - (a.x - fx) * (c.y - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let d = w0 * a.z + w1 * b.z + w2 * c.z;
                    if d > z[y * N + x].0 {
                        z[y * N + x] = (d, kind);
                    }
                }
            }
        }
    }
    let n = |k: u8| z.iter().filter(|p| p.1 == k).count() as f32 * px * px;
    [n(1), n(2)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_are_finite_sized_and_lighter_with_distance() {
        for (i, s) in SPECIES.iter().enumerate() {
            let mut last = usize::MAX;
            let mut fine = [0.0; 2];
            for lod in 0..LODS {
                let m = build(i, 1, lod);
                let tris = m.idx.len() / 3;
                assert!(tris > 0 && tris < last, "{} lod {lod}: {tris} (coarser {last})", s.code);
                last = tris;
                assert!(m.idx.iter().all(|&k| (k as usize) < m.vtx.len()));
                let top = m.vtx.iter().fold(0f32, |a, v| a.max(v.pos[2]));
                assert!(m.vtx.iter().all(|v| v.pos.iter().all(|x| x.is_finite())));
                assert!(top > 0.5 * s.stem_m && top < 1.6 * s.stem_m, "{} {top}", s.code);
                let [f, g] = projected(&m, 0.6);
                if lod == 0 {
                    fine = [f, g];
                }
                assert!(fine[0] == 0.0 || (f / fine[0] - 1.0).abs() < 0.25, "{} lod {lod}: flower area {f} vs {}", s.code, fine[0]);
                assert!((g / fine[1] - 1.0).abs() < 0.45, "{} lod {lod}: leaf area {g} vs {}", s.code, fine[1]);
                println!("{} lod {lod}: {tris} tris, flower {:.1} cm2, green {:.1} cm2", s.code, f * 1e4, g * 1e4);
            }
        }
    }

    /// Rule 4: a plant changes detail with its level, not shape: its flowers stay where they were.
    #[test]
    fn levels_keep_the_flowers_in_place() {
        let mut bad = Vec::new();
        for (i, s) in SPECIES.iter().enumerate() {
            for v in [i % FLOWERING] {
                let at = |lod| {
                    let m = build(i, v, lod);
                    let f = |x: &&Vertex| [PETAL, CENTRE, ACCENT].contains(&(x.mat & 255));
                    m.vtx.iter().filter(f).map(|x| Vec3::from(x.pos)).collect::<Vec<_>>()
                };
                let fine = at(0);
                for lod in 1..LODS {
                    let c = at(lod);
                    if c.is_empty() {
                        continue;
                    }
                    let near = |p: Vec3| fine.iter().map(|q| p.distance_squared(*q)).fold(f32::MAX, f32::min).sqrt();
                    let step = (c.len() / 200).max(1);
                    let mut d: Vec<f32> = c.iter().step_by(step).map(|&p| near(p)).collect();
                    d.sort_by(f32::total_cmp);
                    let (mid, most) = (d[d.len() / 2], d[d.len() * 9 / 10]);
                    println!("{} variant {v} lod {lod}: flowers off by {:.1} cm (median), {:.1} cm (9 of 10)", s.code, mid * 100.0, most * 100.0);
                    if most > 0.03 {
                        bad.push((s.code, v, lod, most));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "flowers jump between levels (m): {bad:?}");
    }

    #[test]
    fn deterministic() {
        let (a, b) = (build(2, 1, 1), build(2, 1, 1));
        assert_eq!(bytemuck::cast_slice::<_, u8>(&a.vtx), bytemuck::cast_slice::<_, u8>(&b.vtx));
        assert_ne!(build(2, 0, 1).vtx[9].pos, a.vtx[9].pos);
    }
}
