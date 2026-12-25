//! CPU twin of `shaders/include/crust.slang` (ADR 0146): lichen, moss and water streaks on old
//! surfaces, operation for operation in f32. The causes, sources and units are written there.

use glam::{Vec3, Vec4};
use stw_procgen_core::noise::{OctaveSeed, pcg3d};
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};

pub const BARK: u32 = 16;
pub const WOOD: u32 = 17;
pub const DARK: Vec3 = Vec3::new(0.090, 0.081, 0.067);
pub const GREEN: Vec3 = Vec3::new(0.235, 0.222, 0.150);
pub const YELLOW: Vec3 = Vec3::new(0.250, 0.245, 0.090);
pub const ORANGE: Vec3 = Vec3::new(0.230, 0.128, 0.067);
pub const MOSS: Vec3 = Vec3::new(0.062, 0.066, 0.022);
pub const RUN: Vec3 = Vec3::new(0.070, 0.061, 0.050);
const OPAQUE: f32 = 0.92;
const LACE: f32 = 0.72;
/// Standard deviation of gnoise3.
const STD: f32 = 0.305;

/// Expected area share of each guild, and of dark water streaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub dark: f32,
    pub green: f32,
    pub yellow: f32,
    pub orange: f32,
    pub moss: f32,
    pub run: f32,
}

fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = saturate((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}
fn weight(s: f32, fp: f32) -> f32 {
    let t = saturate(0.5 * s / fp.max(1e-5) - 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Heat load of a slope (McCune and Keon 2002, eq. 3), 0 north-east wall to about 1 facing south-west.
pub fn heat(n: Vec3, up: Vec3) -> f32 {
    let cs = n.dot(up);
    let (sl, cl) = (up.z, (1.0 - up.z * up.z).max(1e-6).sqrt());
    let east = Vec3::new(-up.y, up.x, 0.0) / cl;
    let north = up.cross(east);
    let to_ne = std::f32::consts::FRAC_1_SQRT_2 * (n.dot(north) + n.dot(east)) * if sl < 0.0 { -1.0 } else { 1.0 };
    let ss = saturate(1.0 - cs * cs).sqrt();
    saturate(0.339 + 0.808 * cl * cs - 0.196 * sl.abs() * ss - 0.482 * to_ne)
}

pub fn site(host: u32, n: Vec3, up: Vec3, high: f32, damp: f32, age: f32) -> Site {
    let cool = 1.0 - heat(n, up);
    let top = saturate(n.dot(up));
    let wall = saturate(1.35 - 1.6 * top);
    let acid = if host == 3 { 0.0 } else { 1.0 };
    let mut s = Site {
        dark: 0.13 + 0.13 * cool,
        green: 0.04 + 0.12 * cool + 0.10 * top * top,
        yellow: acid * (0.001 + 0.055 * high * top),
        orange: (0.0001 + 0.004 * (1.0 - acid)) * (0.4 + 1.2 * top),
        moss: 0.003 + 0.012 * cool * cool + damp * damp * (0.12 + 0.30 * cool),
        run: wall * (0.05 + 0.05 * cool + 0.12 * damp),
    };
    match host {
        4 => s = Site { dark: s.dark * 0.6, green: s.green * 0.6, ..s },
        5 => s = Site { dark: s.dark * 0.9, green: s.green * 0.6, ..s },
        BARK => s = Site { dark: 0.05, green: 0.06 + 0.12 * cool, yellow: 0.0, orange: 0.004, run: 0.0, ..s },
        WOOD => s = Site { dark: 0.04, green: 0.03 + 0.05 * cool, yellow: 0.0, orange: 0.002, run: 0.0, ..s },
        _ => {}
    }
    s.green *= (1.0 - 0.5 * damp) * (1.0 - 0.3 * high);
    Site { dark: s.dark * age, green: s.green * age, yellow: s.yellow * age * age, orange: s.orange * age, moss: s.moss * age, run: s.run * lerp(0.3, 1.0, age) }
}

struct Mix {
    c: f32,
    cum: Vec3,
    mean: Vec3,
}

fn mix(s: &Site, lush: f32) -> Mix {
    let (green, moss) = (0.25 * s.green, 0.15 * s.moss);
    let sum = (green + s.yellow + s.orange + moss).max(1e-5);
    let x = green / sum;
    let y = x + s.yellow / sum;
    Mix { c: (0.55 * sum * lush).min(0.62), cum: Vec3::new(x, y, y + s.orange / sum), mean: (GREEN * green + YELLOW * s.yellow + ORANGE * s.orange + MOSS * moss) / sum }
}

/// Share of a pixel over the level that the share `c` reaches: `g` the resolved field, `sr` and
/// `su` the standard deviations of its resolved and hidden parts.
fn over(g: f32, sr: f32, su: f32, c: f32) -> f32 {
    let c = c.clamp(1e-4, 0.999);
    let at = (sr * sr + su * su).sqrt() * (c / (1.0 - c)).ln() / 1.702;
    1.0 / (1.0 + (-1.702 * (g + at) / su).exp())
}

/// The same as a sheet with a thin margin: half its cover lies under a second, smaller level.
fn sheet(g: f32, sr: f32, su: f32, c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    let d = 0.6 * c.min(1.0 - c);
    0.5 * (over(g, sr, su, c - d) + over(g, sr, su, c + d))
}

/// Threshold at which a lattice covers the share `c`.
fn threshold(c: f32) -> f32 {
    0.8021 * c.max(0.0).powf(0.4) - 0.1135 * c + 1.2270 * c * c
}

/// The thallus over a point: depth inside its edge (m), radius (m), kind, tone; and the direction
/// away from its middle.
fn cell(q: &LatticePoint3, warp: Vec3, w: u32, salt: u32, t: f32) -> ([f32; 4], Vec3) {
    let size = (1u32 << w) as f32;
    let mask = u32::MAX >> w;
    let u = Vec3::from_array(q.sub) + warp * size;
    let fl = u.floor().to_array();
    let c: [u32; 3] = std::array::from_fn(|k| q.p[k].wrapping_add(fl[k] as i32) as u32);
    let c = c.map(|x| x.wrapping_sub(1 << (w - 1)));
    let f = Vec3::from_array(std::array::from_fn(|k| ((c[k] & ((1 << w) - 1)) as f32 + (u[k] - fl[k])) / size));
    let key = [0x3c6e_f372u32, 0xa54f_f53a, 0x510e_527f].map(|k| k.wrapping_add(salt));
    let (mut best, mut dir) = ([-10.0f32, 1.0, 0.0, 0.0], Vec3::ZERO);
    for k in 0..8u32 {
        let o = [k & 1, (k >> 1) & 1, k >> 2];
        let h = pcg3d(std::array::from_fn(|a| ((c[a] >> w).wrapping_add(o[a]) & mask) ^ key[a]));
        let low = |a: usize| (h[a] & 0xffff) as f32 / 65536.0;
        let d = f - Vec3::from_array(std::array::from_fn(|a| o[a] as f32 + (0.8 / 65536.0) * ((h[a] >> 16) as f32 + 0.5) - 0.4));
        let grown = saturate((t - low(0)) * (1.0 / 0.35));
        let r = 0.6 * grown.sqrt();
        let l = d.length();
        if r - l > best[0] && grown > 0.0 {
            best = [r - l, r, low(1), low(2)];
            dir = d / l.max(1e-4);
        }
    }
    best[0] *= size / 256.0;
    best[1] *= size / 256.0;
    (best, dir)
}

#[allow(clippy::too_many_arguments)] // the shader's signature
fn rosettes(col: Vec3, tilt: &mut Vec3, q: &LatticePoint3, warp: Vec3, w: u32, m: &Mix, n: Vec3, fp: f32, fine: f32) -> Vec3 {
    let res = weight(0.6 * (1u32 << w) as f32 / 256.0, fp);
    let far = col.lerp(m.mean, OPAQUE * m.c);
    if res <= 0.0 || m.c <= 0.0 {
        return far;
    }
    let (th, dir) = cell(q, warp, w, w.wrapping_mul(0x9e37_79b9), threshold(m.c));
    let a = saturate(th[0] / fp + 0.5);
    let step = |at: f32, half: f32| smoothstep(at - half, at + half, th[2]);
    let inner = saturate(th[0] / (0.14 * th[1]).max(1e-4));
    let rim = weight(0.14 * th[1], fp);
    let mut k = GREEN * (0.80 + 0.40 * th[3]) * lerp(1.0, 1.15 - 0.20 * inner, rim);
    k = k.lerp(YELLOW * lerp(1.0, 0.25 + 0.92 * smoothstep(0.7, 1.0, inner), rim), step(m.cum.x, 0.01));
    k = k.lerp(ORANGE * (0.85 + 0.30 * th[3]), step(m.cum.y, 0.002));
    let moss = step(m.cum.z, 0.002);
    k = k.lerp(MOSS * (0.70 + 0.60 * th[3]), moss);
    *tilt += res * a * saturate(1.0 - th[0] / th[1].max(1e-4)) * (0.10 + 0.70 * moss) * (dir - n * dir.dot(n));
    k *= 1.0 + 0.55 * fine;
    far.lerp(col.lerp(k, OPAQUE * a), res)
}

/// Water runs at a point whose down-slope axis is divided by 8.
pub fn run(qs: &LatticePoint3, fp: f32) -> f32 {
    let (w0, w1) = (weight(0.5, fp), weight(2.0, fp));
    let a = OctaveSeed3 { s: [0x1f83_d9ab, 0x5be0_cd19, 0x428a_2f98], off: OctaveSeed([0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5]) };
    let b = OctaveSeed3 { s: [0x3956_c25b, 0x59f1_11f1, 0x923f_82a4], off: OctaveSeed([0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01]) };
    let mut r = 0.0;
    if w1 > 0.0 {
        r += w1 * gnoise3(qs, 9, &a).v;
    }
    if w0 > 0.0 {
        r += 0.6 * w0 * gnoise3(qs, 7, &b).v;
    }
    r
}

fn octave(q: &LatticePoint3, w: u32, fp: f32, salt: u32) -> (f32, Vec3) {
    let res = weight((1u32 << w) as f32 / 256.0, fp);
    if res <= 0.0 {
        return (0.0, Vec3::ZERO);
    }
    let o = OctaveSeed3 { s: [0x6a09_e667, 0xbb67_ae85, 0x9b05_688c].map(|x: u32| x ^ salt), off: OctaveSeed([0x2431_85be, 0x550c_7dc3, 0x72be_5d74].map(|x: u32| x.wrapping_add(salt))) };
    let g = gnoise3(q, w, &o);
    (res * g.v, Vec3::from_array(g.d) * res)
}

/// The surface colour under its crusts, and the relief they add to the normal.
#[allow(clippy::too_many_arguments)] // the shader's signature
pub fn crust(col: Vec3, s: &Site, q: &LatticePoint3, n: Vec3, fp: f32, lush: f32, run: f32) -> (Vec3, Vec3) {
    let (a, _) = octave(q, 7, fp, 0x1b87_3593);
    let (b, bg) = octave(q, 5, fp, 0xcc9e_2d51);
    let (c, cg) = octave(q, 3, fp, 0x85eb_ca6b);
    let (d, dg) = octave(q, 1, fp, 0xc2b2_ae35);
    let w = Vec4::new(weight(0.5, fp), weight(0.125, fp), weight(0.03125, fp), weight(0.007_812_5, fp));
    let v = Vec4::new(1.0, 0.81, 0.7225, 0.4225);
    let sr = STD * v.dot(w * w).sqrt();
    let su = STD * (v.dot(1.0 - w * w) + 0.09).sqrt();
    let g = Vec4::new(a, 0.9 * b, 0.85 * c, 0.65 * d);
    let tint = 0.9 * a - b;
    let fine = 0.7 * c + 0.5 * d;

    let (w1, w0) = (weight(2.0, fp), weight(0.5, fp));
    let rr = STD * (w1 * w1 + 0.36 * w0 * w0 + 0.09 * w.x * w.x).sqrt();
    let ru = STD * (1.36 - w1 * w1 - 0.36 * w0 * w0 + 0.12).sqrt();
    let mut col = col.lerp(RUN, 0.75 * over(run + 0.3 * a, rr, ru, s.run));

    let green = sheet(g.dot(Vec4::new(-1.0, 1.0, -1.0, 1.0)), sr, su, 0.75 * s.green * lush);
    col = col.lerp(GREEN * (1.0 + 0.55 * fine), LACE * green);
    let dark = sheet(g.element_sum(), sr, su, s.dark * lush);
    col = col.lerp(DARK * (1.0 + 0.55 * fine + 0.7 * tint * Vec3::new(1.3, 1.0, 0.7)), OPAQUE * dark);
    let moss = over(g.dot(Vec4::new(1.0, -1.0, -1.0, 1.0)), sr, su, 0.85 * s.moss * lush);
    col = col.lerp(MOSS * (1.0 + 0.9 * fine), OPAQUE * moss);
    let relief = bg * 32.0 * 0.30 + cg * 8.0 * 0.35;
    let mut tilt = -moss * (relief - n * relief.dot(n));

    let orange = (s.orange * (6.0 * a - 1.67 * w.x * w.x).exp()).min(0.3);
    let kinds = |k: f32| mix(&Site { orange: k * orange, ..*s }, lush);
    let warp = cg * 8.0 * 0.05;
    col = rosettes(col, &mut tilt, q, warp * 0.6 + dg * 2.0 * 0.12, 3, &kinds(1.8), n, fp, fine);
    col = rosettes(col, &mut tilt, q, bg * 32.0 * 0.10 + warp, 5, &kinds(0.2), n, fp, fine);
    (col, tilt)
}

/// The mean of [`crust`] over a surface whose bare mean is `bare`: what coarser levels carry.
pub fn mean(s: &Site, bare: Vec3) -> Vec3 {
    let c = bare.lerp(RUN, 0.75 * s.run).lerp(GREEN, LACE * 0.75 * s.green).lerp(DARK, OPAQUE * s.dark).lerp(MOSS, OPAQUE * 0.85 * s.moss);
    let m = mix(s, 1.0);
    c.lerp(m.mean, OPAQUE * m.c).lerp(m.mean, OPAQUE * m.c)
}
