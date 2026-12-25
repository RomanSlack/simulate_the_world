//! Do the conifer's forms agree (hard rule 4)? CPU twins of the near instances
//! (`shoots.slang`, single quads per shoot), the tree map's spires (`spires.slang` and the mapped
//! branch of `stand.slang`) and, from the crate root, the statistical stand. All in terrain's
//! shade units, seen without perspective. Table: docs/research/agree-conifers-2026-12-25.md.

use std::sync::Arc;

use glam::{Vec2, Vec3};
use stw_procgen_core::noise::pcg3d;

use crate::map::{MapTree, RockAt, pack};
use crate::near::{CONIFERS, NearPlacement, SNAG_TOP, SNAG, TIP_SLOPE, crown_dims, outline};
use crate::shoots::{SpecU, Tree, archetype_of, library, specs};
use crate::*;

type Rgb = [f32; 3];
const Y: Rgb = [0.2126, 0.7152, 0.0722];
fn lum(c: Rgb) -> f32 {
    c[0] * Y[0] + c[1] * Y[1] + c[2] * Y[2]
}
fn rgb(f: impl FnMut(usize) -> f32) -> Rgb {
    std::array::from_fn(f)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = sat((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

/// Sun and sky of the frame: terrain's direct weight and sky weight, and the direction to the sun.
#[derive(Clone, Copy)]
struct Sky {
    s: Rgb,
    k: Rgb,
    l: Vec3,
}

/// Clear sky with the sun at `el` degrees, `az` degrees round from the camera's side (0: behind
/// the camera). Sky over sun rises as the sun sinks (rounded from the atmosphere's June values).
fn sky(el: f32, az: f32) -> Sky {
    let k = if el < 30.0 { [0.12, 0.18, 0.34] } else { [0.09, 0.13, 0.22] };
    let (e, a) = (el.to_radians(), az.to_radians());
    Sky { s: [1.0, 0.96, 0.90], k, l: Vec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin()) }
}

/// Snow share held by the plants (`plant_snow.x`, calm and fresh).
#[derive(Clone, Copy)]
struct View {
    v: Vec3,
    /// Pixel footprint at the tree (m).
    foot: f32,
    /// Within the sun map (the near crowns then take less of their own depth as shade).
    sun_map: f32,
    snow: f32,
}

/// A picture without perspective: metres across and up the image plane.
struct Img {
    right: Vec3,
    up: Vec3,
    v: Vec3,
    lo: Vec2,
    n: [usize; 2],
    d: f32,
    z: Vec<f32>,
    c: Vec<Rgb>,
}

impl Img {
    fn new(v: Vec3, lo: Vec2, hi: Vec2, d: f32) -> Self {
        let right = Vec3::Z.cross(v).normalize();
        let n = [((hi.x - lo.x) / d) as usize, ((hi.y - lo.y) / d) as usize];
        Img { right, up: v.cross(right), v, lo, n, d, z: vec![f32::MIN; n[0] * n[1]], c: vec![[0.0; 3]; n[0] * n[1]] }
    }
    fn plane(&self, p: Vec3) -> Vec2 {
        Vec2::new(p.dot(self.right), p.dot(self.up))
    }
    fn cell(&self, x: usize, y: usize) -> Vec2 {
        self.lo + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * self.d
    }
    /// Visits the cells of a box; `f` gives depth and colour.
    fn fill(&mut self, a: Vec2, b: Vec2, mut f: impl FnMut(Vec2) -> Option<(f32, Rgb)>) {
        let r = |v: f32, lo: f32, n: usize| (((v - lo) / self.d).floor().max(0.0) as usize).min(n);
        let (x0, x1) = (r(a.x, self.lo.x, self.n[0]), r(b.x + self.d, self.lo.x, self.n[0]));
        let (y0, y1) = (r(a.y, self.lo.y, self.n[1]), r(b.y + self.d, self.lo.y, self.n[1]));
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some((z, c)) = f(self.cell(x, y)) {
                    let k = y * self.n[0] + x;
                    if z > self.z[k] {
                        (self.z[k], self.c[k]) = (z, c);
                    }
                }
            }
        }
    }
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
fn h01(x: u32) -> f32 {
    (hash(x) >> 8) as f32 / 16_777_216.0
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}
fn yaw(v: Vec3, r: [f32; 2]) -> Vec3 {
    Vec3::new(v.x * r[0] - v.y * r[1], v.x * r[1] + v.y * r[0], v.z)
}
fn cell_hash(p: Vec3, seed: u32) -> f32 {
    let q = p.floor();
    h01((q.x as i32 as u32).wrapping_mul(73_856_093) ^ (q.y as i32 as u32).wrapping_mul(19_349_663) ^ (q.z as i32 as u32).wrapping_mul(83_492_791) ^ seed)
}
fn unoct(x: u32, y: u32) -> Vec3 {
    let f = [x, y].map(|v| v as f32 / 255.0 * 2.0 - 1.0);
    let mut n = Vec3::new(f[0], f[1], 1.0 - f[0].abs() - f[1].abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

struct Lit {
    sun: f32,
    sky: f32,
    soft: f32,
}

/// `shoots_fs` for the whole-shoot quad (`spray`) and bare twigs.
#[allow(clippy::too_many_arguments)]
fn shoot_shade(s: &SpecU, spray: bool, kind: u32, mut n: Vec3, side: Vec3, x: f32, t: f32, tint: Rgb, i: &Lit, w: &View, k: &Sky) -> Rgb {
    let (v, l) = (w.v, k.l);
    let (rho, tau, rough, gloss, wrap): (Rgb, Rgb, f32, f32, f32);
    if spray {
        let top = n.dot(v) >= 0.0;
        rho = rgb(|c| if top { s.refl[c] } else { s.under[c] } * tint[c]);
        tau = rgb(|c| s.trans[c] * tint[c]);
        n = if top { n } else { -n };
        if s.cone[3] > 0.5 {
            let f = side.cross(v.cross(side)).normalize();
            let nf = (f + side * if x > 0.0 { 0.85 } else { -0.85 }).normalize();
            n = n.lerp(nf, 0.2).normalize();
        }
        (rough, gloss, wrap) = (0.62, 0.6, 0.35);
    } else {
        n = (n * sat(1.0 - 0.9 * x * x).sqrt() + side * (0.95 * x)).normalize();
        let base = rgb(|c| match kind {
            1 => s.twig[c],
            0 => lerp(s.twig[c], s.bark[c], 0.4),
            3 => lerp(s.bark[c], [0.20, 0.19, 0.175][c], 0.7),
            _ => s.bark[c],
        });
        rho = rgb(|c| base[c] * tint[c]);
        tau = [0.0; 3];
        (rough, gloss, wrap) = (0.8, 0.4, 0.0);
    }
    let _ = t;
    let nl = n.dot(l);
    let nls = sat((nl + wrap) / ((1.0 + wrap) * (1.0 + wrap)));
    let h = (l + v).normalize();
    let a2 = rough * rough;
    let nh = sat(n.dot(h));
    let den = nh * nh * (a2 - 1.0) + 1.0;
    let m = sat(1.0 - h.dot(v));
    let spec = gloss * 0.13 * a2 * (0.04 + 0.96 * m.powi(5)) / (den * den * lerp(sat(n.dot(v)), 1.0, 0.5 * rough) * lerp(sat(nl), 1.0, 0.5 * rough) + 1e-3);
    let sheen = gloss * 0.016 * (1.0 + 2.0 * (1.0 - sat(n.dot(v))).powi(3));
    let ground = [lerp(0.075, 0.81, w.snow), lerp(0.060, 0.84, w.snow), lerp(0.035, 0.86, w.snow)];
    let cap = if w.snow > 0.0 { smooth(0.25, 0.75, w.snow * (0.55 + 0.6 * n.z.abs()) * (0.35 + 0.65 * i.sky) + 0.1 * (tint[1] - 1.0)) } else { 0.0 };
    rgb(|c| {
        let white = [0.83, 0.89, 0.95][c];
        let mut direct = k.s[c] * i.sun * (rho[c] * nls + tau[c] * sat(-nl + 0.2 * wrap) + spec.min(0.10) * sat(nl));
        let around = rho[c] * (0.62 + 0.38 * n.z) + tau[c] * (0.62 - 0.38 * n.z);
        let mut sk = k.k[c] * i.sky * (around + sheen * (0.6 + 0.4 * n.z));
        sk += ground[c] * (k.s[c] * l.z.max(0.0) + k.k[c]) * (0.5 - 0.5 * n.z) * rho[c] * (0.2 + 0.8 * i.sky);
        direct += k.s[c] * sat(l.z + 0.25) * i.soft * (s.refl[c] + s.trans[c]) * rho[c] * 0.35;
        direct = lerp(direct, k.s[c] * i.sun * white * sat(0.35 * l.z + 0.65 * nl.abs()), cap);
        sk = lerp(sk, k.k[c] * white * (0.25 + 0.75 * i.sky) * 0.85, cap);
        direct + sk
    })
}

/// Draws a near instance of tree `t` with its base at `at`: `Shoots::tree`'s far branch,
/// `shoots_vs` with one quad per shoot, and the stem.
fn draw_near(img: &mut Img, t: &MapTree, at: Vec3, w: &View, k: &Sky, specs: &[SpecU]) {
    let id = archetype_of(t.species as u32, t.variant as u32, t.height_m);
    let tree: &Tree = &library()[id as usize];
    let s = &specs[tree.arch.species as usize];
    let scale = t.height_m / tree.arch.height_m;
    let seed = t.hash;
    let (sin, cos) = ((t.hash & 0xff) as f32 / 256.0 * std::f32::consts::TAU).sin_cos();
    let rot = [cos, sin];
    let full = tree.shoots.len() as f32;
    let want = (full * (0.058 * 0.030 / (w.foot * w.foot) / 2.5).min(1.0)).clamp(24.0f32.min(full), full);
    let l = yaw(k.l, [cos, -sin]);
    // A fair sample of the shoots: a stride that shares no factor with their number.
    let mut stride = (full * 0.618) as usize | 1;
    let gcd = |mut a: usize, mut b: usize| {
        while b > 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    while gcd(stride, tree.shoots.len()) != 1 {
        stride += 2;
    }
    for r in 0..want.ceil() as usize {
        let rec = tree.shoots[r * stride % tree.shoots.len()];
        let band = (0.2 * want).min(full - want);
        let grow = sat((want - r as f32) / band.max(1e-3));
        let area = full / (want - band * 2.0 / 3.0);
        let lp = tree.corner + tree.edge * Vec3::new((rec.a & 65535) as f32, (rec.a >> 16) as f32, (rec.b & 65535) as f32) / 65535.0;
        let axis = unoct(rec.b >> 16 & 255, rec.b >> 24);
        let u0 = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }.cross(axis).normalize();
        let v0 = axis.cross(u0);
        let roll = (rec.c & 255) as f32 * (std::f32::consts::TAU / 256.0);
        let up = u0 * roll.cos() + v0 * roll.sin();
        let right = axis.cross(up);
        let kind = rec.c >> 16 & 15;
        if kind == 4 {
            continue;
        }
        let radius = 0.0006 * 1.3f32.powi((rec.c >> 20 & 15) as i32);
        let h = hash(rec.c ^ rec.a.wrapping_mul(2_654_435_761) ^ seed);
        let leafy = kind <= 1;
        let (axis, up, right) = (yaw(axis, rot), yaw(up, rot), yaw(right, rot));
        let base = yaw(lp * scale, rot) + at;
        let slen = (rec.c >> 8 & 255) as f32 * 0.0006 * scale;
        let (e0, el, ew, n, taper);
        if leafy {
            let nl = s.refl[3];
            let len = slen + 0.55 * nl;
            let all = len * (1.1 * nl + 0.002) * area * grow * grow;
            el = (len * grow).max(all.sqrt()).max(1e-5);
            n = (up + right * ((h01(h.wrapping_add(2)) - 0.5) * 1.5)).normalize();
            ew = all / el * lerp(0.62, 1.0, n.dot(w.v).abs());
            e0 = base + axis * (0.5 * slen - 0.5 * el);
            taper = 0.55;
        } else {
            el = slen;
            ew = (2.0 * radius * scale.sqrt() * area.min(6.0) * grow).max(0.55 * w.foot);
            e0 = base;
            taper = 0.9;
            n = Vec3::ZERO;
        }
        let side = axis.cross(w.v);
        let side = if side.length() > 1e-3 { side.normalize() } else { right };
        let n = if leafy { n } else { let c = side.cross(axis).normalize(); if c.dot(w.v) < 0.0 { -c } else { c } };
        let dp: [f32; 3] = std::array::from_fn(|c| (rec.d >> (10 * c) & 31) as f32 / 8.0 * scale);
        let dn: [f32; 3] = std::array::from_fn(|c| (rec.d >> (10 * c + 5) & 31) as f32 / 8.0 * scale);
        let depth: f32 = (0..3).map(|c| if l[c] >= 0.0 { dp[c] } else { dn[c] } * l[c] * l[c]).sum();
        let clear = (-depth * lerp(1.0, 0.30, w.sun_map)).exp();
        let fleck = 0.6 * cell_hash(lp * scale * 6.0, seed) + 0.4 * h01(h.wrapping_add(3));
        let crisp = sat(1.5 - w.foot * 60.0);
        let sun = lerp(clear, smooth(-0.18, 0.18, clear - (0.08 + 0.84 * fleck)), 0.35 + 0.55 * crisp);
        let e = |d: f32| (-0.8 * d).exp();
        let i = Lit { sun, sky: 0.42 * e(dp[2]) + 0.125 * (e(dp[0]) + e(dn[0]) + e(dp[1]) + e(dn[1])) + 0.08 * e(dn[2]), soft: (-0.4 * depth).exp() * (1.0 - 0.7 * sun) };
        let hb = cell_hash(lp * 0.7, seed.wrapping_add(5)) - 0.5;
        let hl = h01(h.wrapping_add(7)) - 0.5;
        let warm = (h01(seed ^ 0x51f3) - 0.5) * 0.34 + hb * 0.22 + hl * 0.22 + if kind == 1 { 0.30 } else { 0.0 };
        let tint = if leafy {
            let g = (0.84 + 0.32 * h01(seed ^ 0x9a21)) * (1.0 + 0.3 * hl + 0.25 * hb);
            [(1.0 + warm) * g, (1.0 + 0.45 * warm) * g, (1.0 - 0.45 * warm) * g]
        } else {
            [0.8 + 0.4 * h01(h.wrapping_add(13)); 3]
        };
        let shade = [-0.5f32, 0.5].map(|x| shoot_shade(s, leafy, kind, n, side, x, 0.5, tint, &i, w, k));
        let e2 = axis - w.v * axis.dot(w.v);
        let ee = e2.length_squared().max(1e-6);
        let (p0, pe, ps) = (img.plane(e0), img.plane(e2), img.plane(side));
        let (q0, zs) = (e0.dot(w.v), axis.dot(w.v));
        let tip = p0 + pe * el;
        let pad = ps.abs() * 0.5 * ew;
        img.fill(p0.min(tip) - pad, p0.max(tip) + pad, |q| {
            let d = q - p0;
            let t = d.dot(pe) / (el * ee);
            let x = d.dot(ps) / (0.5 * ew * lerp(1.0, taper, t));
            ((0.0..=1.0).contains(&t) && x.abs() <= 1.0).then(|| (q0 + t * el * zs, shade[(x > 0.0) as usize]))
        });
    }
    // The stem and the thick boughs, at the coarsest level (`wood_fs` without its close detail).
    let m = &tree.arch.bark[2];
    let top = tree.arch.height_m;
    for f in m.indices.chunks(3) {
        let p = [0, 1, 2].map(|c| yaw(Vec3::from(m.vertices[f[c] as usize].pos) * scale, rot) + at);
        let ng = yaw([0, 1, 2].map(|c| Vec3::from(m.vertices[f[c] as usize].nrm)).iter().sum::<Vec3>(), rot).normalize();
        let r = m.vertices[f[0] as usize].meta as u16 as f32 * 0.001 * scale;
        let z = (p[0].z + p[1].z + p[2].z) / 3.0 - at.z;
        let along = sat(z / top.max(1.0));
        let open = lerp(0.46, 0.26, smooth(0.08, 0.45, along)) + 0.5 * smooth(0.75, 1.0, along);
        let old = smooth(0.03, 0.10, r);
        let g = lerp(0.72, 1.0, old) * (0.86 + 0.28 * h01(seed.wrapping_add(3)));
        let c = rgb(|c| {
            let rho = s.bark[c] * g;
            let ground = lerp([0.075, 0.060, 0.035][c], 0.84, w.snow) * (k.s[c] * k.l.z.max(0.0) + k.k[c]) * (0.5 - 0.5 * ng.z);
            k.s[c] * sat(ng.dot(k.l)) * rho + k.k[c] * rho * open * (0.62 + 0.38 * ng.z) + ground * rho * 0.55
                + k.s[c] * sat(k.l.z + 0.15) * rho * [0.030, 0.036, 0.022][c] * (0.6 + 0.4 * ng.dot(k.l))
        });
        let q = p.map(|p| img.plane(p));
        let det = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        if ng.dot(w.v) <= 0.0 || det.abs() < 1e-9 {
            continue;
        }
        let zz = p.map(|p| p.dot(w.v));
        img.fill(q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]), |x| {
            let b1 = (x - q[0]).perp_dot(q[2] - q[0]) / det;
            let b2 = (q[1] - q[0]).perp_dot(x - q[0]) / det;
            (b1 >= 0.0 && b2 >= 0.0 && b1 + b2 <= 1.0).then(|| (zz[0] + b1 * (zz[1] - zz[0]) + b2 * (zz[2] - zz[0]), c))
        });
    }
}

/// A tree as the shader unpacks it, with the axis at `x` (m).
#[derive(Clone, Copy)]
struct Spire {
    x: Vec2,
    zb: f32,
    h: f32,
    r: f32,
    form: usize,
    kind: usize,
    w: [u32; 2],
}

impl Spire {
    fn new(t: &MapTree, at: Vec3) -> Self {
        let w = pack(t);
        Spire { x: at.truncate(), zb: at.z, h: (w[0] >> 16 & 255) as f32 * 0.125, r: (w[0] >> 24) as f32 * 0.02, form: (w[1] >> 24 & 3) as usize, kind: (w[1] >> 29).min(4) as usize, w }
    }
}

struct Hit {
    s: f32,
    t: f32,
    n: Vec3,
    inside: f32,
}

/// One tree of `spire_trace`: from `p` along `d`, `view` as there.
fn spire(t: &Spire, p: Vec3, d: Vec3, view: bool, foot: f32) -> Option<Hit> {
    let dh = d.truncate().length().max(0.04);
    let e = if d.truncate().length() > 1e-4 { d.truncate().normalize() } else { Vec2::X };
    let g = d.z / dh;
    let x = t.x - p.truncate();
    let (a, b) = (x.dot(e), e.x * x.y - e.y * x.x);
    if b.abs() > t.r + 0.1 {
        return None;
    }
    let sp = CONIFERS.get(t.kind).unwrap_or(&SNAG);
    let cb = sp.base[t.form];
    let z = t.zb + t.h - p.z - a * g;
    let down1 = sat(z / (t.h * (1.0 - cb)));
    let kk = (t.r * outline(sp, 1.0 - down1) / z.max(0.05)).min(TIP_SLOPE);
    let ra = kk * z;
    if z <= 0.0 || b.abs() >= ra || z >= t.h * 1.6 + g.abs() * t.r {
        return None;
    }
    let res = 1.0 - smooth(0.35, 1.1, foot);
    let gap = (0.075 * t.h).clamp(0.45, 1.3);
    let down = z / gap + (t.w[1] >> if b > 0.0 { 2 } else { 9 } & 31) as f32 / 32.0;
    let hs = pcg3d([t.w[1], (down.floor() as i32 + 64) as u32, (b > 0.0) as u32]);
    let ragged = (0.50 + 0.50 * down.fract()) * (0.45 + 0.80 * unit(hs[0]).sqrt());
    let dead = t.kind == 4;
    let rs = if dead { ra.min(0.012 * z + 0.10 + if hs[1] > 0xb000_0000 { 0.6 * ra } else { 0.0 } * res) } else { ra * lerp(0.84, ragged, res) };
    if b.abs() >= rs {
        return None;
    }
    let aa = 1.0 - kk * kk * g * g;
    let bb = kk * kk * z * g;
    let disc = (bb * bb - aa * (b * b - ra * ra)).max(0.0);
    let u = if aa > 0.05 { (if view { 1.0 } else { -1.0 } * disc.sqrt() - bb) / aa } else { 0.0 };
    let s = a + u;
    let tt = (p.z + s * g - t.zb) / t.h;
    if s <= 0.0 || tt >= if dead { SNAG_TOP[t.form] } else { 1.0 } || tt <= if dead { 0.0 } else { cb } {
        return None;
    }
    let rad = e * u - x + e * a;
    let mut n = (rad / rad.length().max(1e-3)).extend(kk);
    let az = rad.y.atan2(rad.x) * (5.5 / std::f32::consts::PI) + 5.5;
    let bin = az.floor() as i32;
    let hb = pcg3d([t.w[1], (bin + 8) as u32, 3]);
    let fall = (1.0 - tt) * t.h / (gap * (0.7 + 0.8 * unit(hb[1]))) + unit(hb[0]) + 0.7 * (az.fract() - 0.5).abs();
    let deep = unit(pcg3d([t.w[1], (fall.floor() as i32 + 64) as u32, (bin + 16) as u32])[0]);
    let side = (az.fract() - 0.5) * 1.6;
    n = Vec3::new(n.x - res * side * n.y, n.y + res * side * n.x, n.z);
    Some(Hit { s, t: tt, n, inside: lerp(0.6, lerp(0.6, fall.fract(), 0.25 + 0.75 * deep), res) })
}

/// The map's needle reflectance and transmittance (`map_rho`, `map_tau`).
fn map_needles() -> (Rgb, Rgb) {
    let rho = anchored_crowns(MIXED.a, cover_from_ndvi(MIXED.ndvi), &MIXED_CONIFER, DOY);
    let tau = crown_transmittance(&MIXED_CONIFER);
    (rgb(|c| rho[c] * pass::NEEDLE_LIT[c]), rgb(|c| tau[c] * pass::NEEDLE_LIT[c]))
}

/// The mapped crown's radiance (`stand_main`, `if (c.hit > 0.5)`).
#[allow(clippy::too_many_arguments)]
fn spire_shade(t: &Spire, c: &Hit, lit: f32, open: f32, alb: Rgb, w: &View, k: &Sky, needles: &(Rgb, Rgb)) -> Rgb {
    let hs = pcg3d([t.w[1], (c.t * 24.0) as u32, 5]);
    let jt = Vec3::from(hs.map(unit)) - 0.5;
    let nc = (c.n + 0.4 * jt + Vec3::new(0.0, 0.0, 0.9 * c.inside - 0.35)).normalize();
    let ndc = nc.dot(k.l);
    let value = 0.72 + 0.08 * (t.w[1] >> 26 & 7) as f32;
    let hue = [[1.0, 1.0, 0.9], [1.02, 1.0, 1.25], [0.85, 0.92, 1.0], [0.88, 0.95, 1.12], [1.0; 3]][t.kind];
    let load = 0.5 * w.snow * smooth(-0.2, 0.6, nc.z);
    let tall = smooth(3.0, 11.0, t.h);
    let depth = lerp(0.45, 1.0, c.inside) * lerp(lerp(0.8, 0.45, tall), 1.0, smooth(0.05, 0.75, c.t));
    rgb(|i| {
        let (mut rho, mut tau) = (needles.0[i] * hue[i] * value, needles.1[i] * value);
        if t.kind == 4 {
            (rho, tau) = ([0.14, 0.125, 0.11][i] * value, 0.0);
        }
        rho = lerp(rho, 0.85, load);
        tau *= 1.0 - 0.5 * w.snow;
        let fill = alb[i] * (k.s[i] * k.l.z.max(0.0) + k.k[i]);
        0.82 * k.s[i] * lit * depth * (rho * ndc.max(0.0) + tau * (-ndc).max(0.0)) + rho * depth.sqrt() * open * (k.k[i] * (0.63 + 0.42 * nc.z) + fill * 0.4)
    })
}

/// `sky_open`: the nine cells round the point, taken as the trees within 7 m.
fn sky_open(trees: &[Spire], p: Vec3, own: usize) -> f32 {
    let sum: f32 = trees.iter().enumerate().filter(|(k, t)| *k != own && t.x.distance_squared(p.truncate()) < 49.0).map(|(_, t)| {
        let d = t.x.distance(p.truncate());
        t.r / (t.r + 0.6 * d) * smooth(7.0, 3.0, d) * smooth(0.0, 6.0, t.zb + t.h - p.z)
    }).sum();
    (-0.8 * sum).exp()
}

struct June {
    a: Rgb,
    ndvi: f32,
}
/// June medians (terrain-0017 index): mesic mixed conifer (7) and mesic-wet spruce-fir (31).
const MIXED: June = June { a: [0.0319, 0.0458, 0.0192], ndvi: 0.75 };
const SPRUCE: June = June { a: [0.0425, 0.0532, 0.0232], ndvi: 0.602 };
const DOY: f32 = 173.0;

/// What a picture holds: share of crown, its mean colour, the pixel mean, share under half the
/// bare ground's luminance.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    cover: f32,
    crown: Rgb,
    mean: Rgb,
    dark: f32,
}

fn seen(img: &Img, ground: impl Fn(Vec2) -> Rgb, bare: f32) -> Seen {
    let mut s = Seen::default();
    let n = img.z.len() as f32;
    for y in 0..img.n[1] {
        for x in 0..img.n[0] {
            let k = y * img.n[0] + x;
            let hit = img.z[k] > f32::MIN;
            let c = if hit { img.c[k] } else { ground(img.cell(x, y)) };
            s.cover += hit as u32 as f32 / n;
            for i in 0..3 {
                s.mean[i] += c[i] / n;
                s.crown[i] += if hit { c[i] / n } else { 0.0 };
            }
            s.dark += (lum(c) < 0.5 * bare) as u32 as f32 / n;
        }
    }
    s.crown = s.crown.map(|c| c / s.cover.max(1e-6));
    s
}

fn tree(species: u8, variant: u8, h: f32, k: u32) -> MapTree {
    let r = pcg3d([k, species as u32, variant as u32]);
    let height_m = h;
    MapTree { ci: 0, cj: 0, jit: [128, 128], height_m, radius_m: crown_dims(CONIFERS.get(species as usize).unwrap_or(&SNAG), variant as u32, h).0, species, variant, fade: 0, hash: r[0], ground: 0.0 }
}

/// One tree against the sky, both forms, mean of `n` seeds: silhouette (m^2) and crown colour.
fn one_tree(species: u8, variant: u8, h: f32, w: &View, k: &Sky) -> [(f32, Rgb); 2] {
    let specs = specs();
    let needles = map_needles();
    let mut out = [(0.0, [0.0; 3]); 2];
    const N: u32 = 8;
    for seed in 0..N {
        let t = tree(species, variant, h, seed);
        let half = Vec2::new(0.25 * h + 2.0, 1.1 * h + 2.0);
        let mut near = Img::new(w.v, -half, half, 0.05);
        draw_near(&mut near, &t, Vec3::ZERO, w, k, &specs);
        let sp = Spire::new(&t, Vec3::ZERO);
        let mut far = Img::new(w.v, -half, half, 0.05);
        let (r, u) = (far.right, far.up);
        far.fill(-half, half, |q| {
            // The ground point behind the pixel: far enough down the ray that all of the tree is before it.
            let p = r * q.x + u * q.y - w.v * 100.0;
            spire(&sp, p, w.v, true, w.foot).map(|c| (c.s, spire_shade(&sp, &c, 1.0, 1.0, MIXED.a, w, k, &needles)))
        });
        for (o, img) in out.iter_mut().zip([&near, &far]) {
            let s = seen(img, |_| [0.0; 3], 0.0);
            let area = s.cover * img.z.len() as f32 * 0.0025 / N as f32;
            o.0 += area;
            for c in 0..3 {
                o.1[c] += s.crown[c] * area;
            }
        }
    }
    out.map(|(a, c)| (a, c.map(|x| x / a.max(1e-6))))
}

/// A real piece of the tree map on a slope that rises away from the camera (-x), and its trees.
struct Stand {
    trees: Vec<(MapTree, Vec3)>,
    slope: f32,
    side: f32,
    alb: Rgb,
}

const CELL: f32 = 4.4;

impl Stand {
    fn new(cover: f32, group: f32, alb: Rgb, slope: f32, rock: bool) -> Self {
        use stw_ecology::pages::PageSet;
        const O: u32 = 1_300_000;
        const N: usize = 56;
        let sh = 32 - crate::map::TREE_LEVEL;
        let page = |c: u32| c / 2 / 64;
        let keys: Vec<_> = (page(O - 64)..=page(O + 200)).flat_map(|i| (page(O - 64)..=page(O + 200)).map(move |j| (2u32, i, j))).collect();
        let state = PageSet { level: 20, words: 1, data: vec![0; keys.len() * 64 * 64], keys };
        let field = stw_ecology::CommunityField { state: [(20, state)].into(), cover: Default::default(), cover_table: Vec::new() };
        let (octaves, crown_seed) = crate::pass::seeds();
        let mut forms = vec![[0.0f32; 4]; crate::pass::FORM_STRIDE];
        (forms[0][3], forms[7]) = (cover, [1.0, group, 0.0, 1.0]);
        let height = move |x: f64, y: f64| 2_650.0 - slope as f64 * CELL as f64 * x + 1.5 * (y / 9.0).sin() + 0.8 * (x / 7.0 + y / 5.0).sin();
        let p = NearPlacement {
            field: Arc::new(field),
            forms,
            octaves,
            crown_seed,
            height_key: Arc::new(move |_, i, j| height((i >> sh) as f64 - O as f64, (j >> sh) as f64 - O as f64)),
            albedo: Arc::new(|_| None),
            rock: rock.then(|| Arc::new(move |_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(cover), margin: Some(-2.0) })) as crate::map::RockFn),
            taken: None,
        };
        let w = p.trees(2, O, O, N);
        let side = N as f32 * CELL;
        let trees = w.trees.iter().map(|t| {
            let c = [t.ci as f32 + (t.jit[0] as f32 + 0.5) / 256.0, t.cj as f32 + (t.jit[1] as f32 + 0.5) / 256.0].map(|v| v * CELL - 0.5 * side);
            (*t, Vec3::new(c[0], c[1], -slope * c[0]))
        }).collect();
        Stand { trees, slope, side, alb }
    }
    fn normal(&self) -> Vec3 {
        Vec3::new(self.slope, 0.0, 1.0).normalize()
    }
    /// The middle of the stand, seen from `w.v`, as spires (`near` false) or near instances over
    /// the same shaded ground. `shade_near`: near crowns take their neighbours' shade too.
    fn see(&self, w: &View, k: &Sky, near: bool) -> Seen {
        let n = self.normal();
        let needles = map_needles();
        let trees: Vec<Spire> = self.trees.iter().map(|(t, at)| Spire::new(t, *at)).collect();
        let step = 0.4f32;
        let mut img = Img::new(w.v, Vec2::ZERO, Vec2::ONE, step);
        // The window: the ground square 90 m wide round the middle.
        let q = 45.0f32.min(0.25 * self.side);
        let corner = [(-q, -q), (-q, q), (q, -q), (q, q)].map(|(x, y)| img.plane(Vec3::new(x, y, -self.slope * x)));
        let (lo, hi) = corner.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        img = Img::new(w.v, lo, hi, if near { 0.1 } else { step });
        let on_ground = |c: Vec2| {
            let o = img_point(w.v, c);
            o - w.v * (o.dot(n) / w.v.dot(n))
        };
        let bare = rgb(|c| self.alb[c] * (k.s[c] * n.dot(k.l).max(0.0) + k.k[c] * (0.6 + 0.4 * n.z)));
        let sunny = k.l.dot(n) > 0.0;
        let shadow = |p: Vec3, own: usize| sunny && trees.iter().enumerate().any(|(j, t)| j != own && t.x.distance_squared(p.truncate()) < 1.7e4 && spire(t, p, k.l, false, w.foot).is_some());
        let ground = |c: Vec2| {
            let p = on_ground(c);
            let lit = !shadow(p + Vec3::Z * 0.2, usize::MAX) as u32 as f32;
            let sdir = rgb(|c| k.s[c] * n.dot(k.l).max(0.0));
            let ds = lum(sdir) / lum(rgb(|c| sdir[c] + k.k[c] * (0.6 + 0.4 * n.z)));
            let keep = lit * ds + sky_open(&trees, p, usize::MAX) * (1.0 - ds);
            bare.map(|b| b * keep)
        };
        if near {
            let specs = specs();
            for (t, at) in &self.trees {
                draw_near(&mut img, t, *at, w, k, &specs);
            }
        } else {
            img.fill(lo, hi, |c| {
                let p = on_ground(c);
                let (j, h) = trees.iter().enumerate().filter_map(|(j, t)| spire(t, p, w.v, true, w.foot).map(|h| (j, h))).max_by(|a, b| a.1.s.total_cmp(&b.1.s))?;
                let at = p + w.v * (h.s / w.v.truncate().length().max(0.04));
                let lit = !shadow(at, j) as u32 as f32;
                Some((h.s, spire_shade(&trees[j], &h, lit, sky_open(&trees, at, j), self.alb, w, k, &needles)))
            });
        }
        seen(&img, ground, lum(bare))
    }
}

fn img_point(v: Vec3, c: Vec2) -> Vec3 {
    let r = Vec3::Z.cross(v).normalize();
    r * c.x + v.cross(r) * c.y
}

/// The statistical stand's pixel mean for community albedo `j` at cover `c` ([`stand_radiance`]).
fn stand_mean(j: &June, c: f32, f: &Form, rho: Rgb, n: Vec3, w: &View, k: &Sky) -> Rgb {
    let z0 = ref_noon_zenith(TABLE_LAT_DEG.to_radians(), DOY);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let tau = crown_transmittance(f);
    rgb(|i| stand_radiance(j.a[i], rho[i], tau[i], c, clump_occupancy(c), f, w.v, k.l, n, Vec3::Z, Light { s: k.s[i], k: k.k[i], vis: 1.0 }, l0).0)
}

fn view(el_deg: f32, foot: f32) -> View {
    let e = el_deg.to_radians();
    View { v: Vec3::new(e.cos(), 0.0, e.sin()), foot, sun_map: 0.0, snow: 0.0 }
}

fn row(c: Rgb) -> String {
    format!("{:.4} {:.4} {:.4}", c[0], c[1], c[2])
}

/// The table of the report. `cargo test --release -p stw-trees-conifer-stand agree::table -- --ignored --nocapture`
#[test]
#[ignore = "prints the table"]
fn table() {
    let (rho, tau) = map_needles();
    println!("map needles rho {} tau {}", row(rho), row(tau));
    println!("ONE TREE  species h | sun el az | near m2 rgb | spire m2 rgb | spire / near: area lum r/g b/g");
    for (s, sp) in CONIFERS.iter().chain([&SNAG]).enumerate() {
        for (h, var) in [(5.0, 3), (12.0, 1), (18.0, 0)] {
            for (el, az) in [(20.0, 20.0), (20.0, 160.0), (45.0, 20.0), (45.0, 90.0), (45.0, 160.0), (65.0, 20.0), (65.0, 160.0)] {
                let [n, f] = one_tree(s as u8, var, h, &view(8.0, 0.385), &sky(el, az));
                let q = |c: Rgb, i: usize| c[i] / c[1];
                println!("{:16} {h:4} | {el} {az:3} | {:5.1} {} | {:5.1} {} | {:.2} {:.2} {:.2} {:.2}", sp.name, n.0, row(n.1), f.0, row(f.1), f.0 / n.0, lum(f.1) / lum(n.1), q(f.1, 0) / q(n.1, 0), q(f.1, 2) / q(n.1, 2));
            }
        }
    }
    println!("SNOW (full load)");
    for s in 0..4 {
        let w = View { snow: 1.0, ..view(8.0, 0.385) };
        let [n, f] = one_tree(s, 1, 12.0, &w, &sky(45.0, 20.0));
        println!("{s} near {} spire {} lum {:.2}", row(n.1), row(f.1), lum(f.1) / lum(n.1));
    }
    println!("STANDS  what | view | sun | trees/ha | cover crown mean dark");
    for (name, j, form, group) in [("mixed", &MIXED, &MIXED_CONIFER, 0.0), ("spruce", &SPRUCE, &SPRUCE_FIR, 1.0)] {
        let own = cover_from_ndvi(j.ndvi);
        let rho = if own >= CLOSED_COVER { anchored_crowns(j.a, own, form, DOY) } else { anchored_crowns(MIXED.a, cover_from_ndvi(MIXED.ndvi), form, DOY) };
        let c = unmix_cover(j.a, rho, form, DOY);
        println!("{name}: June cover {c:.2}, crowns {}", row(rho));
        for slope in [0.0f32, 0.577] {
            let st = Stand::new(c, group, j.a, slope, false);
            let ha = st.trees.len() as f32 / (st.side * st.side) * 1e4;
            for (vel, el, az) in [(25.0, 20.0, 20.0), (25.0, 45.0, 20.0), (25.0, 45.0, 90.0), (25.0, 45.0, 160.0), (25.0, 65.0, 20.0), (2.0, 45.0, 20.0), (2.0, 45.0, 90.0), (89.0, 65.0, 20.0)] {
                if slope == 0.0 && vel < 5.0 {
                    continue;
                }
                let (w, k) = (view(vel, 0.385), sky(el, az));
                let (a, b) = (st.see(&w, &k, true), st.see(&w, &k, false));
                let far = View { foot: 3.0, ..w };
                let b2 = st.see(&far, &k, false);
                let m = stand_mean(j, c, form, rho, st.normal(), &w, &k);
                let n = st.normal();
                let bare = rgb(|i| j.a[i] * (k.s[i] * n.dot(k.l).max(0.0) + k.k[i] * (0.6 + 0.4 * n.z)));
                println!("{name} slope {slope} view {vel} sun {el} {az} | {ha:.0}/ha | near {:.2} [{}] mean {} dark {:.2} | spire {:.2} [{}] mean {} dark {:.2} | spire 3 m {:.2} mean {} | stand mean {} | bare {} | lum: spire/near crown {:.2} mean {:.2}, spire/stand {:.2}", a.cover, row(a.crown), row(a.mean), a.dark, b.cover, row(b.crown), row(b.mean), b.dark, b2.cover, row(b2.mean), row(m), row(bare), lum(b.crown) / lum(a.crown), lum(b.mean) / lum(a.mean), lum(b.mean) / lum(m));
            }
        }
    }
}

/// Under an overcast sky, and in sun from behind and beside the camera, a spire is as bright and as
/// blue as the near tree it takes over from at 360 m (rule 4). With `NEEDLE_LIT` blue 0.27 and
/// a sky term of 0.42 + 0.28 n.up, spires had a third of the blue and were too dark under cloud.
/// Against the sun they are still darker; that depends on the near needles' scattered light.
#[test]
fn spires_take_over_the_near_crowns_colour() {
    let cloud = Sky { s: [0.0; 3], k: [1.0; 3], l: Vec3::Z };
    let mut bad = Vec::new();
    for s in 0..4u8 {
        for (what, k) in [("cloud", cloud), ("sun behind", sky(45.0, 20.0)), ("sun beside", sky(45.0, 90.0))] {
            let [n, f] = one_tree(s, 1, 12.0, &view(8.0, 0.385), &k);
            let (y, b) = (lum(f.1) / lum(n.1), f.1[2] / f.1[1] / (n.1[2] / n.1[1]));
            println!("{:16} {what:10} spire over near: luminance {y:.2}, blue over green {b:.2}", CONIFERS[s as usize].name);
            let limit = if what == "cloud" { 0.75..=1.3 } else { 0.65..=1.5 };
            if !limit.contains(&y) || !(0.5..=1.4).contains(&b) {
                bad.push(format!("{} {what}: {y:.2} {b:.2}", CONIFERS[s as usize].name));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// The twin above is a copy by hand: it must be read again when these lines change.
#[test]
fn the_twin_copies_the_shader() {
    let (stand, shoots) = (include_str!("../shaders/stand.slang"), include_str!("../shaders/shoots.slang"));
    for line in ["open * (sky_k * (0.63 + 0.42 * nc.z) + fill * 0.4)", "0.82 * F.sun_w.rgb * vis * lit", "lerp(0.45, 1.0, c.inside) * lerp(lerp(0.8, 0.45, tall), 1.0, smoothstep(0.05, 0.75, c.t))", "0.72 + 0.08 * float((c.w.y >> 26u) & 7u)"] {
        assert!(stand.contains(line), "stand.slang no longer has: {line}");
    }
    for line in ["i.light.z * w * rho * 0.35 * (0.4 + 0.6 * own)", "rho * (0.62 + 0.38 * n.z) + tau * (0.62 - 0.38 * n.z)", "float soft = exp(-0.4 * depth) * (1.0 - 0.7 * sun)"] {
        assert!(shoots.contains(line), "shoots.slang no longer has: {line}");
    }
}
