//! One conifer drawn by the near shoots, by the traced spire and by the closed-form stand: height,
//! width, silhouette, colour and shade on both sides of each hand-over (hard rule 4).
//!
//! A PORT: `shoots.slang` (one quad per shoot, spray and wood), `spires.slang` (`spire_trace`,
//! `sky_open`) and the mapped-tree shading of `stand.slang`, written again here for one CPU ray.
//! Numbers that lanes tune are read out of the shader and Rust sources. Left out: stem and limb
//! tubes, wind, snow, the specular of wood. Light: sun and sky weights apart, so any sky can be
//! mixed afterwards (`CLEAR`, `CLOUD`).
use glam::{Vec2, Vec3};
use stw_procgen_core::noise::pcg3d;
use stw_trees_conifer_stand::near::{CONIFERS, crown_dims, outline, TIP_SLOPE};
use stw_trees_conifer_stand::shoots::{Tree, grow};
use stw_trees_conifer_stand::{MIXED_CONIFER, crown_reflectance, crown_transmittance};

const SHOOTS_RS: &str = include_str!("../src/shoots.rs");
const PASS_RS: &str = include_str!("../src/pass.rs");
const STAND: &str = include_str!("../shaders/stand.slang");

/// Radians per pixel at 60 degrees over 1080 lines (shoots.rs, `near`).
const PX: f32 = 0.00107;
/// Sky over sun weight: a clear day, and none of the sun under a closed deck.
const CLEAR: [f32; 2] = [1.0, 0.15];
const CLOUD: [f32; 2] = [0.0, 1.0];
/// Albedo of the forest around the tree (light off the ground in the spire's shading).
const ALB: Vec3 = Vec3::new(0.05, 0.06, 0.035);
const Y: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

fn floats(s: &str) -> Vec<f32> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|t| t.parse().ok()).collect()
}
fn after<'a>(src: &'a str, key: &str, end: &str) -> &'a str {
    let a = src.find(key).unwrap_or_else(|| panic!("{key} moved: adapt this port")) + key.len();
    &src[a..a + src[a..].find(end).unwrap()]
}

/// shoots.rs `specs()`: refl, under, trans, len, width, per m, angle, comb, bark, twig, cone, round.
fn specs() -> Vec<Vec<f32>> {
    let v: Vec<Vec<f32>> = SHOOTS_RS.lines().filter(|l| l.trim_start().starts_with("s([")).map(|l| floats(&l.replace("s(", ""))).collect();
    assert!(v.len() == 5 && v.iter().all(|r| r.len() == 24), "specs() changed shape");
    v
}
fn v3(v: &[f32]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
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
fn cell_hash(p: Vec3, seed: u32) -> f32 {
    let q = p.floor();
    h01((q.x as i32 as u32).wrapping_mul(73_856_093) ^ (q.y as i32 as u32).wrapping_mul(19_349_663) ^ (q.z as i32 as u32).wrapping_mul(83_492_791) ^ seed)
}
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn unoct(x: u32, y: u32) -> Vec3 {
    let f = Vec2::new(x as f32, y as f32) / 255.0 * 2.0 - 1.0;
    let mut n = Vec3::new(f.x, f.y, 1.0 - f.x.abs() - f.y.abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

/// A pixel: depth toward the eye, radiance per unit sun weight and per unit sky weight.
#[derive(Clone, Copy)]
struct Px {
    z: f32,
    sun: Vec3,
    sky: Vec3,
}
struct Img {
    n: [usize; 2],
    lo: Vec2,
    res: f32,
    px: Vec<Px>,
}
/// The view: v toward the eye, r right, u up in the image.
#[derive(Clone, Copy)]
struct View {
    v: Vec3,
    r: Vec3,
    u: Vec3,
}
impl View {
    fn new(elev_deg: f32) -> Self {
        let (s, c) = elev_deg.to_radians().sin_cos();
        let v = Vec3::new(0.0, -c, s);
        View { v, r: Vec3::X, u: v.cross(Vec3::X).normalize() * if v.cross(Vec3::X).z < 0.0 { -1.0 } else { 1.0 } }
    }
}
impl Img {
    fn new(half_w: f32, u0: f32, u1: f32, res: f32) -> Self {
        let n = [(2.0 * half_w / res) as usize, ((u1 - u0) / res) as usize];
        Img { n, lo: Vec2::new(-half_w, u0), res, px: vec![Px { z: -1e9, sun: Vec3::ZERO, sky: Vec3::ZERO }; n[0] * n[1]] }
    }
    fn at(&self, i: usize, j: usize) -> Vec2 {
        self.lo + (Vec2::new(i as f32, j as f32) + 0.5) * self.res
    }
    fn drawn(&self) -> impl Iterator<Item = (Vec2, &Px)> {
        self.px.iter().enumerate().filter(|(_, p)| p.z > -1e8).map(|(k, p)| (self.at(k % self.n[0], k / self.n[0]), p))
    }
    fn stats(&self) -> Stats {
        let mut xs: Vec<f32> = self.drawn().map(|(c, _)| c.x.abs()).collect();
        let mut ys: Vec<f32> = self.drawn().map(|(c, _)| c.y).collect();
        let n = xs.len().max(1) as f32;
        xs.sort_by(f32::total_cmp);
        ys.sort_by(f32::total_cmp);
        let q = |v: &[f32], t: f32| v.get(((v.len() as f32 - 1.0) * t) as usize).copied().unwrap_or(0.0);
        let sun = self.drawn().map(|(_, p)| p.sun).sum::<Vec3>() / n;
        let sky = self.drawn().map(|(_, p)| p.sky).sum::<Vec3>() / n;
        let mut l: Vec<f32> = self.drawn().map(|(_, p)| p.sun.dot(Y)).collect();
        l.sort_by(f32::total_cmp);
        let lit = q(&l, 0.95);
        Stats { area: n * self.res * self.res, half_w: q(&xs, 0.98), top: q(&ys, 0.998), low: q(&ys, 0.005), sun, sky, dark: l.iter().filter(|v| **v < 0.3 * lit).count() as f32 / n }
    }
}
#[derive(Clone, Copy, Debug)]
struct Stats {
    area: f32,
    half_w: f32,
    top: f32,
    low: f32,
    sun: Vec3,
    sky: Vec3,
    /// Share of the crown's pixels with under 0.3 of the sun its lit ones have.
    dark: f32,
}
impl Stats {
    fn light(&self, w: [f32; 2]) -> Vec3 {
        self.sun * w[0] + self.sky * w[1]
    }
}

/// shoots.slang with one quad per shoot, `d` m away.
#[allow(clippy::too_many_arguments)]
fn draw_shoots(img: &mut Img, t: &Tree, s: &[f32], round: bool, at: Vec3, seed: u32, d: f32, vw: View, l: Vec3, sun_map: bool) {
    let px = PX * d;
    let full = t.shoots.len() as f32;
    let k = (full * ((0.058 * 0.030) / (px * px) / 2.5).min(1.0)).clamp(24.0f32.min(full), full);
    let (refl, under, trans, needle) = (v3(&s[0..]), v3(&s[3..]), v3(&s[6..]), s[9]);
    let (bark, twig) = (v3(&s[14..]), v3(&s[17..]));
    // A seeded order of the whole tree's shoots: a prefix is a fair sample (as `library` shuffles).
    let mut order: Vec<u32> = (0..t.shoots.len() as u32).collect();
    order.sort_by_key(|i| hash(i ^ 0x5bd1));
    for (rank, i) in order.iter().take(k.ceil() as usize).enumerate() {
        let rec = t.shoots[*i as usize];
        let rank = rank as f32;
        let band = (0.2 * k).min(full - k);
        let grow = ((k - rank) / band.max(1e-3)).clamp(0.0, 1.0);
        let area = full / (k - band * 2.0 / 3.0);
        let lp = t.corner + t.edge * Vec3::new((rec.a & 65_535) as f32, (rec.a >> 16) as f32, (rec.b & 65_535) as f32) / 65_535.0;
        let axis = unoct(rec.b >> 16 & 255, rec.b >> 24);
        let u0 = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }.cross(axis).normalize();
        let v0 = axis.cross(u0);
        let roll = (rec.c & 255) as f32 * std::f32::consts::TAU / 256.0;
        let up = u0 * roll.cos() + v0 * roll.sin();
        let right = axis.cross(up);
        let slen = (rec.c >> 8 & 255) as f32 * 0.0006;
        let kind = rec.c >> 16 & 15;
        let radius = 0.0006 * 1.3f32.powi((rec.c >> 20 & 15) as i32);
        let id = hash(rec.c ^ rec.a.wrapping_mul(2_654_435_761) ^ seed);
        let leafy = kind <= 1;
        if kind == 4 {
            continue; // cones: single quads leave them out
        }
        let (mut e0, mut el, mut ew, mut n, taper) = (lp, slen, 2.0 * radius, up, if leafy { 0.55 } else { 0.9 });
        if leafy {
            let fan = 1.1 * needle + 0.002;
            el = slen + 0.55 * needle;
            let all = el * fan * area * grow * grow;
            el = (el * grow).max(all.sqrt()).max(1e-5);
            ew = all / el;
            e0 = lp + axis * (0.5 * slen - 0.5 * el);
            n = (up + right * ((h01(id.wrapping_add(2)) - 0.5) * 1.5)).normalize();
        } else {
            ew = ew * area.min(6.0) * grow;
        }
        let side = axis.cross(vw.v);
        let side = if side.length() > 1e-3 { side.normalize() } else { right };
        if leafy {
            ew *= mix(0.62, 1.0, n.dot(vw.v).abs());
        }
        let w = ew.max(if leafy { 0.0 } else { 0.55 * px });
        // Light at the shoot.
        let ax = |k: u32| (rec.d >> (5 * k) & 31) as f32 / 8.0;
        let (dp, dn) = (Vec3::new(ax(0), ax(2), ax(4)), Vec3::new(ax(1), ax(3), ax(5)));
        let to = Vec3::new(if l.x >= 0.0 { dp.x } else { dn.x }, if l.y >= 0.0 { dp.y } else { dn.y }, if l.z >= 0.0 { dp.z } else { dn.z });
        let depth = to.dot(l * l);
        let clear = (-depth * if sun_map { 0.30 } else { 1.0 }).exp();
        let fleck = 0.6 * cell_hash(lp * 6.0, seed) + 0.4 * h01(id.wrapping_add(3));
        let crisp = (1.5 - px * 60.0).clamp(0.0, 1.0);
        let lit = sstep(-0.18, 0.18, clear - (0.08 + 0.84 * fleck));
        let sun = mix(clear, lit, 0.35 + 0.55 * crisp);
        let e = |x: f32| (-0.8 * x).exp();
        let sky = 0.42 * e(dp.z) + 0.125 * (e(dp.x) + e(dn.x) + e(dp.y) + e(dn.y)) + 0.08 * e(dn.z);
        let soft = (-0.4 * depth).exp() * (1.0 - 0.7 * sun);
        let (ht, vt) = (h01(seed ^ 0x51f3) - 0.5, h01(seed ^ 0x9a21));
        let (hb, hl) = (cell_hash(lp * 0.7, seed.wrapping_add(5)) - 0.5, h01(id.wrapping_add(7)) - 0.5);
        let warm = ht * 0.34 + hb * 0.22 + hl * 0.22 + if kind == 1 { 0.30 } else { 0.0 };
        let tint = if leafy { Vec3::new(1.0 + warm, 1.0 + 0.45 * warm, 1.0 - 0.45 * warm) * (0.84 + 0.32 * vt) * (1.0 + 0.3 * hl + 0.25 * hb) } else { Vec3::splat(0.8 + 0.4 * h01(id.wrapping_add(13))) };
        let near = (w / px * 0.5 - 0.6).clamp(0.0, 1.0);
        let nw = if leafy { n } else { let c = side.cross(axis); if c.dot(vw.v) < 0.0 { -c } else { c } };
        let base = at + e0;
        let (a, b) = (Vec2::new(base.dot(vw.r), base.dot(vw.u)), Vec2::new((base + axis * el).dot(vw.r), (base + axis * el).dot(vw.u)));
        let sd = Vec2::new(side.dot(vw.r), side.dot(vw.u));
        let z = (base + axis * (0.5 * el)).dot(vw.v);
        let ab = b - a;
        let l2 = ab.length_squared().max(1e-9);
        let (lo, hi) = (a.min(b) - 0.5 * w - img.lo, a.max(b) + 0.5 * w - img.lo);
        for j in (lo.y / img.res).max(0.0) as usize..((hi.y / img.res).max(0.0) as usize + 1).min(img.n[1]) {
            for i in (lo.x / img.res).max(0.0) as usize..((hi.x / img.res).max(0.0) as usize + 1).min(img.n[0]) {
                let p = img.at(i, j) - a;
                let tt = p.dot(ab) / l2;
                if !(0.0..1.0).contains(&tt) {
                    continue;
                }
                let x = (p - ab * tt).dot(sd) / (0.5 * w * mix(1.0, taper, tt)).max(1e-6);
                let c = &mut img.px[j * img.n[0] + i];
                if x.abs() >= 1.0 || z <= c.z {
                    continue;
                }
                // shoots_fs
                let (mut rho, tau, mut n);
                let (rough, gloss, wrap): (f32, f32, f32) = if leafy { (0.62, 0.6, 0.35) } else { (0.8, 0.4, 0.0) };
                if leafy {
                    let top = nw.dot(vw.v) >= 0.0;
                    rho = if top { refl } else { under } * tint;
                    tau = trans * tint;
                    n = if top { nw } else { -nw };
                    if round {
                        let f = side.cross(vw.v.cross(side)).normalize();
                        let nf = (f + side * if x > 0.0 { 0.85 } else { -0.85 }).normalize();
                        n = n.lerp(nf, 0.2).normalize();
                        rho *= 1.0 + near * 0.9 * (1.0 - sstep(0.06, 0.16, (x.abs() - 0.5).abs()));
                    }
                } else {
                    tau = Vec3::ZERO;
                    n = (nw * (1.0 - 0.9 * x * x).max(0.0).sqrt() + side * (0.95 * x)).normalize();
                    rho = if kind == 3 { bark.lerp(Vec3::new(0.20, 0.19, 0.175), 0.7) } else { bark } * tint * (1.0 - 0.25 * near * (tt * 9.0 + x).rem_euclid(1.0));
                    let _ = twig;
                }
                let nl = n.dot(l);
                let nls = ((nl + wrap) / ((1.0 + wrap) * (1.0 + wrap))).clamp(0.0, 1.0);
                let h = (l + vw.v).normalize();
                let a2 = rough * rough;
                let nh = n.dot(h).clamp(0.0, 1.0);
                let den = nh * nh * (a2 - 1.0) + 1.0;
                let sch = { let m = (1.0 - h.dot(vw.v)).clamp(0.0, 1.0); 0.04 + 0.96 * m.powi(5) };
                let spec = gloss * 0.13 * a2 * sch / (den * den * mix(n.dot(vw.v).clamp(0.0, 1.0), 1.0, 0.5 * rough) * mix(nl.clamp(0.0, 1.0), 1.0, 0.5 * rough) + 1e-3);
                let around = rho * (0.62 + 0.38 * n.z) + tau * (0.62 - 0.38 * n.z);
                let sheen = gloss * 0.016 * (1.0 + 2.0 * (1.0 - n.dot(vw.v).clamp(0.0, 1.0)).powi(3));
                let g = Vec3::new(0.075, 0.060, 0.035) * (0.5 - 0.5 * n.z) * rho * (0.2 + 0.8 * sky);
                c.z = z;
                let own = if leafy { trial()[0] } else { 1.0 };
                c.sun = sun * own * (rho * nls + tau * (-nl + 0.2 * wrap).clamp(0.0, 1.0) + Vec3::splat(spec.min(0.10) * nl.clamp(0.0, 1.0)))
                    + (l.z + 0.25).clamp(0.0, 1.0) * soft * (refl + trans) * rho * 0.35 * (0.4 + 0.6 * own)
                    + g * l.z.max(0.0);
                c.sky = sky * (0.45 + 0.55 * own) * (around + Vec3::splat(sheen * (0.6 + 0.4 * n.z))) + g;
            }
        }
    }
}

/// A tree of the map: foot, height, crown radius, kind, variant and the second word.
#[derive(Clone, Copy)]
struct Spire {
    at: Vec3,
    h: f32,
    r: f32,
    kind: usize,
    form: u32,
    wy: u32,
}
struct Hit {
    s: f32,
    t: f32,
    n: Vec3,
    inside: f32,
    k: usize,
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// `spire_trace` over a list of trees: from `o` along `d`; `view` the hit nearest the eye, else any.
fn spire(trees: &[Spire], o: Vec3, d: Vec3, view: bool, foot: f32, me: usize) -> Option<Hit> {
    let dh = Vec2::new(d.x, d.y).length().max(0.04);
    let e = Vec2::new(d.x, d.y).normalize_or(Vec2::X);
    let g = d.z / dh;
    let smax = if g > 0.0 { (240.0 / g).min(130.0) } else { 130.0 };
    let mut best: Option<Hit> = None;
    for (k, t) in trees.iter().enumerate().filter(|(k, _)| *k != me) {
        let x = Vec2::new(t.at.x - o.x, t.at.y - o.y);
        let (a, b) = (x.dot(e), e.x * x.y - e.y * x.x);
        if b.abs() > t.r || a < -t.r || a > smax + t.r {
            continue;
        }
        let sp = &CONIFERS[t.kind];
        let (zb, hh, r) = (t.at.z, t.h, t.r);
        let cb = sp.base[t.form as usize];
        let zz = zb + hh - o.z - a * g;
        let down1 = (zz / (hh * (1.0 - cb))).clamp(0.0, 1.0);
        let kk = (r * outline(sp, (1.0 - down1).max(0.02)) / zz.max(0.05)).min(TIP_SLOPE);
        let ra = kk * zz;
        if !(zz > 0.0 && b.abs() < ra && zz < hh * 1.6 + g.abs() * r) {
            continue;
        }
        let res = 1.0 - sstep(0.35, 1.1, foot);
        let gap = (0.075 * hh).clamp(0.45, 1.3);
        let down = zz / gap + (t.wy >> if b > 0.0 { 2 } else { 9 } & 31) as f32 / 32.0;
        let hs = pcg3d([t.wy, (down.floor() as i32 + 64) as u32, (b > 0.0) as u32]);
        let ragged = (0.50 + 0.50 * down.fract()) * (0.45 + 0.80 * unit(hs[0]).sqrt());
        if b.abs() >= ra * mix(0.84, ragged, res) {
            continue;
        }
        let aa = 1.0 - kk * kk * g * g;
        let bb = kk * kk * zz * g;
        let disc = (bb * bb - aa * (b * b - ra * ra)).max(0.0);
        let u = if aa > 0.05 { (if view { 1.0 } else { -1.0 } * disc.sqrt() - bb) / aa } else { 0.0 };
        let s = a + u;
        let tt = (o.z + s * g - zb) / hh;
        if s > 0.0 && tt < 1.0 && tt > cb && best.as_ref().is_none_or(|h| s > h.s) {
            let rad = e * u - x + e * a;
            let rl = rad.length().max(1e-3);
            let mut n = Vec3::new(rad.x / rl, rad.y / rl, kk);
            let az = rad.y.atan2(rad.x) * (5.5 / std::f32::consts::PI) + 5.5;
            let bin = az.floor();
            let hb = pcg3d([t.wy, (bin as i32 + 8) as u32, 3]);
            let fall = (1.0 - tt) * hh / (gap * (0.7 + 0.8 * unit(hb[1]))) + unit(hb[0]) + 0.7 * (az.fract() - 0.5).abs();
            let deep = unit(pcg3d([t.wy, (fall.floor() as i32 + 64) as u32, (bin as i32 + 16) as u32])[0]);
            let side = (az.fract() - 0.5) * 1.6;
            let inside = mix(0.6, mix(0.6, fall.fract(), 0.25 + 0.75 * deep), res);
            n += res * side * Vec3::new(-n.y, n.x, 0.0);
            best = Some(Hit { s, t: tt, n, inside, k });
        }
    }
    best
}

/// `sky_open` over a list.
fn sky_open(trees: &[Spire], p: Vec3, me: usize) -> f32 {
    let sum: f32 = trees
        .iter()
        .enumerate()
        .filter(|(k, _)| *k != me)
        .map(|(_, t)| {
            let x = Vec2::new(t.at.x - p.x, t.at.y - p.y).length();
            t.r / (t.r + 0.6 * x) * (1.0 - sstep(3.0, 7.0, x)) * sstep(0.0, 6.0, t.at.z + t.h - p.z)
        })
        .sum();
    (-0.8 * sum).exp()
}

/// `STW_XC_TRIAL=own,sky,blue`: changes tried on the port only. The shoot's own shade of a single quad
/// (1 today), gain on the spires' sky light (1) and on the blue of `NEEDLE_LIT` (1).
fn trial() -> [f32; 3] {
    static T: std::sync::OnceLock<[f32; 3]> = std::sync::OnceLock::new();
    *T.get_or_init(|| std::env::var("STW_XC_TRIAL").ok().map_or([1.0; 3], |v| { let v = floats(&v); [v[0], v[1], v[2]] }))
}

/// Reflectance and transmittance of the mapped trees (pass.rs), and the hue of each species.
fn map_optics() -> (Vec3, Vec3) {
    let k = v3(&floats(after(PASS_RS, "const NEEDLE_LIT: [f32; 3] = [", "]"))) * Vec3::new(1.0, 1.0, trial()[2]);
    (Vec3::from(needle_rho()) * k, Vec3::from(crown_transmittance(&MIXED_CONIFER)) * k)
}
fn hue(kind: usize) -> Vec3 {
    let v = floats(&after(STAND, "float3 hue = ", ";").replace("float3", " ").replace("0u", " ").replace("1u", " ").replace("2u", " "));
    assert_eq!(v.len(), 12, "hue moved: {v:?}");
    v3(&v[3 * kind..])
}

/// Mapped-tree shading (stand.slang): the trees `list` seen along `vw`, `d` m away. Returns with
/// the image the share of crown pixels a neighbour shades and their mean sky left by neighbours.
fn draw_spires(img: &mut Img, list: &[Spire], d: f32, vw: View, l: Vec3, (rho0, tau0): (Vec3, Vec3)) -> [f32; 2] {
    let foot = PX * d;
    let gain = floats(after(STAND, "float3 sun = ", " * F.sun_w"))[0];
    let (mut n, mut shade, mut opened) = (0.0f32, 0.0, 0.0);
    for j in 0..img.n[1] {
        for i in 0..img.n[0] {
            let c = img.at(i, j);
            // The pixel's ray from the ground (z = 0).
            let q = vw.r * c.x + vw.u * c.y;
            let o = q - vw.v * (q.z / vw.v.z);
            let Some(h) = spire(list, o, vw.v, true, foot, usize::MAX) else { continue };
            let t = &list[h.k];
            let p = o + vw.v * (h.s / Vec2::new(vw.v.x, vw.v.y).length().max(0.04));
            let lit = if l.z > 0.02 && spire(list, p, l, false, foot, h.k).is_some() { 0.0 } else { 1.0 };
            let open = sky_open(list, p, h.k);
            let hs = pcg3d([t.wy, (h.t * 24.0) as u32, 5]);
            let jt = Vec3::new(unit(hs[0]), unit(hs[1]), unit(hs[2])) - 0.5;
            let nc = (h.n + 0.4 * jt + Vec3::Z * (0.9 * h.inside - 0.35)).normalize();
            let ndc = nc.dot(l);
            let value = 0.72 + 0.08 * (t.wy >> 26 & 7) as f32;
            let (rho, tau) = (rho0 * hue(t.kind) * value, tau0 * value);
            let tall = sstep(3.0, 11.0, t.h);
            let depth = mix(0.45, 1.0, h.inside) * mix(mix(0.8, 0.45, tall), 1.0, sstep(0.05, 0.75, h.t));
            let amb = rho * depth.sqrt() * open;
            img.px[j * img.n[0] + i] = Px {
                z: p.dot(vw.v),
                sun: gain * lit * depth * (rho * ndc.max(0.0) + tau * (-ndc).max(0.0)) + amb * ALB * l.z.max(0.0) * 0.4,
                sky: trial()[1] * amb * (Vec3::splat(0.42 + 0.28 * nc.z) + ALB * 0.4),
            };
            n += 1.0;
            shade += 1.0 - lit;
            opened += open;
        }
    }
    [shade / n.max(1.0), opened / n.max(1.0)]
}

/// Crown reflectance of the mixed conifer communities as the pass builds it from the June table
/// (`$STW_DATA`), else the form's.
fn needle_rho() -> [f32; 3] {
    static R: std::sync::OnceLock<[f32; 3]> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        let Some((forms, _)) = june() else { return crown_reflectance(&MIXED_CONIFER) };
        let c = stw_ecology::table::communities().iter().find(|c| !c.nonvegetated && stw_trees_conifer_stand::form_of(&c.name).0.name == MIXED_CONIFER.name).unwrap();
        let r = forms[c.id as usize * stw_trees_conifer_stand::pass::FORM_STRIDE + 1];
        eprintln!("needle_rho from the June table: {:?} (the form's own {:?})", &r[..3], crown_reflectance(&MIXED_CONIFER));
        [r[0], r[1], r[2]]
    })
}
/// The forms table and each community's June albedo.
#[allow(clippy::type_complexity)]
fn june() -> Option<(Vec<[f32; 4]>, Vec<(u16, [f32; 3])>)> {
    use stw_trees_conifer_stand::{JuneCommunity, pass};
    let root = std::env::var_os("STW_DATA").map_or("/data/stw".into(), std::path::PathBuf::from);
    let text = std::fs::read_to_string(root.join("derived/terrain/albedo/v5-june/index.json")).ok()?;
    let index: serde_json::Value = serde_json::from_str(&text).unwrap();
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let rows: Vec<JuneCommunity> = index["metrics"]["community_june_hls"].as_array()?.iter().map(|r| JuneCommunity { id: r["id"].as_u64().unwrap() as u16, ndvi_p50: f(&r["ndvi_p10_p50_p90"][1]), median_rgb: [0, 1, 2].map(|c| f(&r["median_rgb"][c])) }).collect();
    let alb = rows.iter().map(|r| (r.id, r.median_rgb)).collect();
    Some((pass::forms_table(&|_| false, &rows, f(&index["centre_doy"]), true), alb))
}

fn sun(elev: f32, az: f32) -> Vec3 {
    // az 0: behind the camera, 180: behind the tree
    let ((se, ce), (sa, ca)) = (elev.to_radians().sin_cos(), az.to_radians().sin_cos());
    Vec3::new(ce * sa, -ce * ca, se)
}
fn word(k: u32) -> u32 {
    let h = hash(k.wrapping_mul(7_919) ^ 0x1234);
    (h & 0xffff) | ((h >> 16 & 7) << 26)
}
fn mean(v: &[Stats]) -> Stats {
    let n = v.len() as f32;
    let f = |g: &dyn Fn(&Stats) -> f32| v.iter().map(g).sum::<f32>() / n;
    let w = |g: &dyn Fn(&Stats) -> Vec3| v.iter().map(|s| g(s) * s.area).sum::<Vec3>() / v.iter().map(|s| s.area).sum::<f32>();
    Stats { area: f(&|s| s.area), half_w: f(&|s| s.half_w), top: f(&|s| s.top), low: f(&|s| s.low), sun: w(&|s| s.sun), sky: w(&|s| s.sky), dark: f(&|s| s.dark) }
}

/// One tree of `species`, h m tall, near and as a spire, over 12 tints and three sun azimuths.
fn pair(species: usize, h: f32, d: f32, elev: f32, optics: (Vec3, Vec3)) -> (Stats, Stats) {
    let sp = &CONIFERS[species];
    let vw = View::new(elev);
    let r = crown_dims(sp, 1, h).0;
    let t = grow(species as u8, 1, h);
    let s = &specs()[species];
    let (mut near, mut far) = (vec![], vec![]);
    let up = vw.u.z;
    for k in 0..6u32 {
        let l = sun(45.0, [20.0, 90.0, 160.0][k as usize % 3]);
        let mut a = Img::new(r + 1.5, -r - 1.0, h * up + r + 1.0, 0.05);
        draw_shoots(&mut a, &t, s, s[23] > 0.5, Vec3::ZERO, hash(k + 77), d, vw, l, false);
        near.push(a.stats());
        let mut b = Img::new(r + 1.5, -r - 1.0, h * up + r + 1.0, 0.05);
        draw_spires(&mut b, &[Spire { at: Vec3::ZERO, h, r, kind: species, form: 1, wy: word(k) }], d, vw, l, optics);
        far.push(b.stats());
    }
    (mean(&near), mean(&far))
}

/// The 420 to 300 m hand-over, tree by tree.
#[test]
#[ignore = "prints a table"]
fn shoots_against_spires() {
    println!("species h elev | silhouette m2 shoots / spire | half width | top | low | dark share | sun rgb near / far ratio, Y | cloud rgb ratio, Y");
    for (sp, tree) in CONIFERS.iter().enumerate() {
        for (h, elev) in [(10.0, 8.0), (17.0, 8.0), (10.0, 45.0)] {
            let (n, f) = pair(sp, h, 360.0, elev, map_optics());
            let c = |w| { let q = n.light(w) / f.light(w); format!("{:.2} {:.2} {:.2}, {:.2}", q.x, q.y, q.z, n.light(w).dot(Y) / f.light(w).dot(Y)) };
            println!("{:16} {h:4} {elev:3} | {:.2} / {:.2} | {:.2} / {:.2} | {:.2} / {:.2} | {:.2} / {:.2} | {:.2} / {:.2} | {} | {}", tree.name, n.area, f.area, n.half_w, f.half_w, n.top, f.top, n.low, f.low, n.dark, f.dark, c(CLEAR), c(CLOUD));
            println!("{:23} | factor the spire needs: sun {:.2?} sky {:.2?}", "", (n.sun / f.sun).to_array(), (n.sky / f.sky).to_array());
        }
    }
}

/// One quad per shoot from 25 m out: the same tree at every distance.
#[test]
#[ignore = "prints a table"]
fn thinned_shoots_keep_the_crown() {
    for (sp, tree) in CONIFERS.iter().enumerate() {
        let base = pair(sp, 10.0, 25.0, 8.0, map_optics()).0;
        for d in [60.0, 120.0, 200.0, 300.0, 420.0] {
            let n = pair(sp, 10.0, d, 8.0, map_optics()).0;
            println!("{:16} {d:4} m over 25 m: silhouette {:.2}, half width {:.2} ({:.2} m), top {:.2}, Y sun {:.2}, Y cloud {:.2}, dark {:.2} / {:.2}", tree.name, n.area / base.area, n.half_w / base.half_w, base.half_w, n.top / base.top, n.light(CLEAR).dot(Y) / base.light(CLEAR).dot(Y), n.light(CLOUD).dot(Y) / base.light(CLOUD).dot(Y), n.dark, base.dark);
        }
    }
}

/// A patch of one species, near and as spires: what neighbours take from the light.
fn patch(species: usize, cover: f32, h: f32) -> Vec<Spire> {
    let r = crown_dims(&CONIFERS[species], 1, h).0;
    let share = (-(1.0 - cover).ln() / (std::f32::consts::PI * r * r / (4.3 * 4.3))).min(1.0);
    let mut v = vec![];
    for j in -14i32..14 {
        for i in -14i32..14 {
            let q = pcg3d([i as u32, j as u32, 99]);
            if unit(q[0]) < share {
                v.push(Spire { at: Vec3::new((i as f32 + unit(q[1])) * 4.3, (j as f32 + unit(q[2])) * 4.3, 0.0), h, r, kind: species, form: 1, wy: word(q[0]) });
            }
        }
    }
    v
}

#[test]
#[ignore = "prints a table"]
fn neighbours_shade_near_trees_too() {
    let vw = View::new(20.0);
    for (sp, tree) in CONIFERS.iter().enumerate() {
        let t = grow(sp as u8, 1, 10.0);
        let s = &specs()[sp];
        for cover in [0.2, 0.5] {
            let list = patch(sp, cover, 10.0);
            for elev in [25.0, 50.0] {
                let l = sun(elev, 60.0);
                let mut a = Img::new(20.0, -6.0, 12.0, 0.1);
                for (k, q) in list.iter().enumerate() {
                    draw_shoots(&mut a, &t, s, s[23] > 0.5, q.at, hash(k as u32 + 7), 360.0, vw, l, false);
                }
                let mut b = Img::new(20.0, -6.0, 12.0, 0.1);
                let [shade, open] = draw_spires(&mut b, &list, 360.0, vw, l, map_optics());
                let (n, f) = (a.stats(), b.stats());
                let tot = a.px.len() as f32 * 0.01;
                println!("{:16} cover {cover} sun {elev}: crowns fill {:.2} / {:.2}, dark {:.2} / {:.2}, Y sun near / far {:.2}, cloud {:.2} | spires: neighbour shades {shade:.2}, sky left {open:.2}", tree.name, n.area / tot, f.area / tot, n.dark, f.dark, n.light(CLEAR).dot(Y) / f.light(CLEAR).dot(Y), n.light(CLOUD).dot(Y) / f.light(CLOUD).dot(Y));
            }
        }
    }
}

/// The map's edge (footprint 3.5 to 6 m, 3.3 to 5.6 km): traced trees over the measured albedo
/// against the closed form that solves its ground so that the mean keeps that albedo.
#[test]
#[ignore = "prints a table"]
fn mapped_trees_keep_the_stands_mean() {
    use stw_trees_conifer_stand::{Light, SPRUCE_FIR, pass::FORM_STRIDE, ref_light, ref_noon_zenith, stand_radiance, terrain_term};
    let Some((forms, alb)) = june() else {
        eprintln!("no June albedo index: skipped");
        return;
    };
    let _ = ref_light(0.3);
    let up = Vec3::Z;
    for c in stw_ecology::table::communities() {
        let f = stw_trees_conifer_stand::form_of(&c.name).0;
        let Some((_, a)) = alb.iter().find(|(id, _)| *id == c.id) else { continue };
        if c.nonvegetated || (f.name != MIXED_CONIFER.name && f.name != SPRUCE_FIR.name) {
            continue;
        }
        let row = c.id as usize * FORM_STRIDE;
        let cover = forms[row][3];
        let species = if f.name == SPRUCE_FIR.name { 2 } else { 0 };
        let vw = View::new(20.0);
        let list = patch(species, cover.clamp(0.02, 0.9), 10.0);
        for (name, w, az) in [("front", CLEAR, 20.0), ("side", CLEAR, 90.0), ("back", CLEAR, 160.0), ("cloud", CLOUD, 90.0)] {
            let l = sun(45.0, az);
            let l0 = { let z = ref_noon_zenith(40.65f32.to_radians(), 170.0); Vec3::new(0.0, -z.sin(), z.cos()) };
            let mut img = Img::new(20.0, -6.0, 6.0, 0.2);
            draw_spires(&mut img, &list, 3_300.0, vw, l, map_optics());
            // Ground pixels: the terrain's shade at the measured albedo, less the trees' shade.
            let a = Vec3::from(*a);
            let tgap = w[0] * l.z + w[1];
            let ds = w[0] * l.z / tgap;
            let mut sum = Vec3::ZERO;
            let mut crowns = 0.0;
            for j in 0..img.n[1] {
                for i in 0..img.n[0] {
                    let p = img.px[j * img.n[0] + i];
                    if p.z > -1e8 {
                        sum += p.sun * w[0] + p.sky * w[1];
                        crowns += 1.0;
                    } else {
                        let q = vw.r * img.at(i, j).x + vw.u * img.at(i, j).y;
                        let o = q - vw.v * (q.z / vw.v.z);
                        let lit = spire(&list, o + Vec3::Z * 0.2, l, false, PX * 3_300.0, usize::MAX).is_none() as u32 as f32;
                        sum += a * tgap * (lit * ds + sky_open(&list, o, usize::MAX) * (1.0 - ds));
                    }
                }
            }
            let n = img.px.len() as f32;
            let map = sum / n;
            let far = Vec3::from(std::array::from_fn::<f32, 3, _>(|k| {
                let lt = Light { s: w[0], k: w[1], vis: 1.0 };
                let phi = stw_trees_conifer_stand::clump_occupancy(cover);
                stand_radiance(a[k], forms[row + 1][k], forms[row + 2][k], cover, phi, &f, vw.v, l, up, up, lt, l0).0
            }));
            let bare = a * terrain_term(Light { s: w[0], k: w[1], vis: 1.0 }, l, up, up);
            let q = map / far;
            println!("{:2} {:44} {name:5} cover {cover:.2} seen {:.2} | map / stand rgb {:.2} {:.2} {:.2}, Y {:.2} | stand / bare {:.2}", c.id, c.name.chars().take(44).collect::<String>(), crowns / n, q.x, q.y, q.z, map.dot(Y) / far.dot(Y), far.dot(Y) / bare.dot(Y));
        }
    }
}

/// Leaf shading of `shoots_fs` for a needle or a whole-shoot spray: radiance per sun and per sky
/// weight with sun past the crown `sun`, sky access `sky` and the shoot's own sun `own`.
#[allow(clippy::too_many_arguments)]
fn leaf(s: &[f32], needle: bool, n: Vec3, side: Vec3, v: Vec3, l: Vec3, x: f32, y: f32, wide_px: f32, sun: f32, sky: f32, own: f32) -> [Vec3; 2] {
    let (refl, under, trans) = (v3(&s[0..]), v3(&s[3..]), v3(&s[6..]));
    let near = (wide_px * 0.5 - 0.6).clamp(0.0, 1.0);
    let top = n.dot(v) >= 0.0;
    let mut rho = if top { refl } else { under };
    let mut n = if top { n } else { -n };
    if s[23] > 0.5 {
        let f = side.cross(v.cross(side)).normalize();
        let nf = (f + side * if x > 0.0 { 0.85 } else { -0.85 }).normalize();
        n = n.lerp(nf, if needle { mix(0.45, 1.0, near) } else { 0.2 }).normalize();
        rho *= 1.0 + near * 0.9 * (1.0 - sstep(0.06, 0.16, (x.abs() - 0.5).abs()));
    } else if needle {
        let groove = 1.0 - sstep(0.0, 0.22, x.abs());
        if top {
            rho *= 1.0 - 0.28 * near * groove;
        } else {
            rho = rho.lerp(Vec3::new(0.14, 0.17, 0.155), 0.8 * near * (1.0 - sstep(0.14, 0.24, (x.abs() - 0.48).abs())));
        }
        n = (n + side * (near * 0.55 * if top { x * x.abs() - x.signum() * 0.5 * groove } else { x })).normalize();
    }
    let (rough, gloss, wrap): (f32, f32, f32) = if needle { (0.38, 1.0, 0.0) } else { (0.62, 0.6, 0.35) };
    if needle {
        rho *= Vec3::new(1.25, 1.12, 0.9).lerp(Vec3::ONE, sstep(0.0, 0.25, y));
    }
    let nl = n.dot(l);
    let nls = ((nl + wrap) / ((1.0 + wrap) * (1.0 + wrap))).clamp(0.0, 1.0);
    let h = (l + v).normalize();
    let (a2, nh, nv) = (rough * rough, n.dot(h).clamp(0.0, 1.0), n.dot(v).clamp(0.0, 1.0));
    let den = nh * nh * (a2 - 1.0) + 1.0;
    let spec = gloss * 0.13 * a2 * (0.04 + 0.96 * (1.0 - h.dot(v)).clamp(0.0, 1.0).powi(5)) / (den * den * mix(nv, 1.0, 0.5 * rough) * mix(nl.clamp(0.0, 1.0), 1.0, 0.5 * rough) + 1e-3);
    let soft = 1.0 - 0.7 * sun;
    let g = Vec3::new(0.075, 0.060, 0.035) * (0.5 - 0.5 * n.z) * rho * (0.2 + 0.8 * sky);
    let around = rho * (0.62 + 0.38 * n.z) + trans * (0.62 - 0.38 * n.z);
    let sheen = gloss * 0.016 * (1.0 + 2.0 * (1.0 - nv).powi(3));
    [
        sun * own * (rho * nls + trans * (-nl + 0.2 * wrap).clamp(0.0, 1.0) + Vec3::splat(spec.min(0.10) * nl.clamp(0.0, 1.0)))
            + (l.z + 0.25).clamp(0.0, 1.0) * soft * (refl + trans) * rho * 0.35 * (0.4 + 0.6 * own)
            + g * l.z.max(0.0),
        sky * (0.45 + 0.55 * own) * (around + Vec3::splat(sheen * (0.6 + 0.4 * n.z))) + g,
    ]
}

/// The 17 to 24 m change: a lit outer shoot with the needles drawn at 20 m, and as one quad.
#[test]
#[ignore = "prints a table"]
fn a_shoot_with_needles_against_its_quad() {
    const RES: f32 = 0.0005;
    let px = PX * 20.0;
    for (tree, s) in CONIFERS.iter().zip(&specs()) {
        let (needle, width, per_m, angle, comb) = (s[9], s[10], s[11], s[12], s[13]);
        let slen = 0.058f32;
        let wide = width.max(1.2 * px * 20.0 / 20.0);
        let drawn = (slen * per_m * width / wide).clamp(3.0, 110.0);
        let quads = [1u32, 4, 7, 11, 17, 27, 43, 69, 111];
        let total = *quads.iter().skip(1).find(|q| **q as f32 >= drawn + 1.0).unwrap_or(&111) - 1;
        let have = per_m * slen;
        let widen = (have / (drawn.min(total as f32) - 0.5).max(1.0)).max(1.0);
        let (mut a, mut q) = ([0.0f32; 1], [0.0f32; 1]);
        let mut col = [[Vec3::ZERO; 2]; 2];
        for k in 0..60u32 {
            let r3 = |c: u32| { let h = pcg3d([k, c, 17]); (Vec3::new(unit(h[0]), unit(h[1]), unit(h[2])) * 2.0 - 1.0).normalize() };
            // Boughs lie flat, their upper side up; seen from 8 degrees above.
            let axis = (r3(1) * Vec3::new(1.0, 1.0, 0.3)).normalize();
            let v = { let w = r3(2); Vec3::new(w.x, w.y, 0.0).normalize() * 0.99 + Vec3::Z * 0.14 }.normalize();
            let l = { let w = r3(3); (Vec3::new(w.x, w.y, 0.0).normalize() + Vec3::Z).normalize() };
            let right = axis.cross(Vec3::Z).normalize();
            let up = right.cross(axis);
            let (vr, vu) = (v.cross(Vec3::Z).normalize(), v.cross(Vec3::Z).normalize().cross(v));
            let n = 400usize;
            let mut img = vec![(-1e9f32, [Vec3::ZERO; 2]); n * n];
            let mut quad = |base: Vec3, d: Vec3, el: f32, w: f32, taper: f32, side: Vec3, f: &dyn Fn(f32, f32) -> [Vec3; 2]| {
                let (p0, p1) = (Vec2::new(base.dot(vr), base.dot(vu)), Vec2::new((base + d * el).dot(vr), (base + d * el).dot(vu)));
                let (sd, ab) = (Vec2::new(side.dot(vr), side.dot(vu)), p1 - p0);
                let half = n as f32 * RES * 0.5;
                let (lo, hi) = ((p0.min(p1) - 0.5 * w + half) / RES, (p0.max(p1) + 0.5 * w + half) / RES);
                for j in lo.y.max(0.0) as usize..(hi.y.max(0.0) as usize + 1).min(n) {
                    for i in lo.x.max(0.0) as usize..(hi.x.max(0.0) as usize + 1).min(n) {
                        let p = (Vec2::new(i as f32, j as f32) + 0.5) * RES - half - p0;
                        let t = p.dot(ab) / ab.length_squared().max(1e-12);
                        let x = (p - ab * t).dot(sd) / (0.5 * w * mix(1.0, taper, t)).max(1e-7);
                        let z = (base + d * (t * el)).dot(v);
                        if (0.0..1.0).contains(&t) && x.abs() < 1.0 && z > img[j * n + i].0 {
                            img[j * n + i] = (z, f(x, t));
                        }
                    }
                }
            };
            let base = -axis * 0.5 * slen;
            for j in 0..total {
                let r = hash(k.wrapping_mul(977) ^ j.wrapping_mul(1_640_531_527));
                let in_lod = (drawn - j as f32).clamp(0.0, 1.0) * (have - j as f32).clamp(0.0, 1.0);
                if in_lod <= 0.0 {
                    continue;
                }
                let t = ((j + 1).reverse_bits() as f32 / 4_294_967_296.0 + 0.618 * (k & 7) as f32).fract();
                let phi = j as f32 * 2.399_963 + std::f32::consts::TAU * h01(k + 1);
                let under = comb * (0.55 + 0.45 * (h01(r.wrapping_add(9)) >= 0.25) as u32 as f32);
                let cs = (Vec2::new(phi.cos() * (1.0 + 0.5 * comb), mix(phi.sin(), phi.sin().abs() * 0.9 + 0.18, under)) + 1e-4).normalize();
                let radial = right * cs.x + up * cs.y;
                let open = angle * (0.82 + 0.36 * h01(r));
                let ed = (axis * open.cos() + radial * open.sin() + 0.12 * (Vec3::new(h01(r.wrapping_add(1)), h01(r.wrapping_add(2)), h01(r.wrapping_add(3))) - 0.5)).normalize();
                let el = needle * (0.72 + 0.42 * h01(r.wrapping_add(4)));
                let nn = (up * (0.55 + 0.45 * comb) + radial * 0.6 - ed * up.dot(ed) * 0.6).normalize();
                let nn = (nn - ed * nn.dot(ed)).normalize();
                let side = ed.cross(v).normalize_or(right);
                let w = width * widen * in_lod * if s[23] > 0.5 { 1.0 } else { mix(0.45, 1.0, nn.dot(v).abs()) };
                let side0 = radial.dot(l);
                let inner = [(-0.95 * (1.0 - 0.75 * side0)).exp(), (-0.55 * (0.35 - side0).clamp(0.0, 1.0)).exp()];
                quad(base + axis * (t * slen) + radial * 0.0008, ed, el, w, if s[23] > 0.5 { 0.45 } else { 0.72 }, side, &|x, y| leaf(s, true, nn, side, v, l, x, y, w / px, 0.8, 0.7, mix(inner[0], inner[1], y)));
            }
            let c = img.iter().filter(|p| p.0 > -1e8);
            a[0] += c.clone().count() as f32 * RES * RES;
            for (_, p) in c {
                col[0][0] += p[0] * RES * RES;
                col[0][1] += p[1] * RES * RES;
            }
            let nq = (up + right * ((h01(k + 2) - 0.5) * 1.5)).normalize();
            let side = axis.cross(v).normalize_or(right);
            let el = slen + 0.55 * needle;
            let w = (1.1 * needle + 0.002) * mix(0.62, 1.0, nq.dot(v).abs());
            let seen = (axis * el - v * (axis * el).dot(v)).length();
            let area = seen * w * 0.5 * 1.55;
            q[0] += area;
            for x in [-0.8f32, -0.5, -0.2, 0.2, 0.5, 0.8] {
                let p = leaf(s, false, nq, side, v, l, x, 0.5, w / px, 0.8, 0.7, 1.0);
                col[1][0] += p[0] * area / 6.0;
                col[1][1] += p[1] * area / 6.0;
            }
        }
        let y = |c: [Vec3; 2], w: [f32; 2], a: f32| (c[0] * w[0] + c[1] * w[1]).dot(Y) / a;
        let ratio = |w| y(col[1], w, q[0]) / y(col[0], w, a[0]);
        println!("{:16} {drawn:.1} needles {:.0} mm wide | silhouette quad / needles {:.2} | Y sun {:.2}, cloud {:.2} | area x Y sun {:.2}", tree.name, width * widen * 1e3, q[0] / a[0], ratio(CLEAR), ratio(CLOUD), ratio(CLEAR) * q[0] / a[0]);
    }
}

/// The 420 to 300 m hand-over keeps a tree's height, width and silhouette. Colour does not hold
/// yet: `shoots_against_spires` prints by how much.
#[test]
fn a_tree_keeps_its_shape_when_shoots_become_a_spire() {
    for (sp, tree) in CONIFERS.iter().enumerate() {
        let (n, f) = pair(sp, 10.0, 360.0, 8.0, (Vec3::ONE, Vec3::ONE));
        let (top, wide, area) = (n.top / f.top, n.half_w / f.half_w, n.area / f.area);
        println!("{:16} top {top:.2} half width {wide:.2} silhouette {area:.2}", tree.name);
        assert!((top - 1.0).abs() < 0.08 && (wide - 1.0).abs() < 0.25 && (area - 1.0).abs() < 0.22, "{}: top {top:.2}, half width {wide:.2}, silhouette {area:.2} of the spire's", tree.name);
    }
}
