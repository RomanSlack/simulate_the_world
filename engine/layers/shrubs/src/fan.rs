//! Sagebrush and rabbitbrush grown as wood first (ADR 0194). A crown is a set of shoot tips in
//! separate leaning tufts with flat tops. The skeleton is the set split in two again and again on the
//! way there, so every fork leads somewhere, limbs leave low and fan out, and a branch is as thick
//! as the tips it feeds (pipe model). Leaves stand only on the last upright shoots, along the wood.
//! `grow.rs` hangs its leaves on balls instead, in every direction: that reads as moss.

use std::f32::consts::TAU;

use glam::Vec3;

use crate::grow::{Foliage, Grower, Kind, leaf, lerp, pack, wood};

/// Individuals: five ages of sagebrush, two of each; five rabbitbrush.
pub const SAGES: u32 = 10;
pub const RABBITS: u32 = 5;
/// Nominal heights (m), youngest first.
const SAGE_H: [f32; 5] = [0.32, 0.45, 0.60, 0.80, 1.08];
const RABBIT_H: [f32; 5] = [0.36, 0.48, 0.60, 0.74, 0.92];

/// The grown form, on with `STW_SAGE_B2=1`.
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("STW_SAGE_B2").is_ok_and(|v| v != "0"))
}

/// Also stand them at the bushes of the materials' standing steppe: `STW_SAGE_B2_PLACE=1` on top.
pub fn placed() -> bool {
    on() && std::env::var("STW_SAGE_B2_PLACE").is_ok_and(|v| v != "0")
}

/// The individual for a plant of height `h`: the nearest age, one of its twins by hash.
pub fn variant_for(kind: Kind, h: f32, hash: u32) -> u32 {
    let (hs, twins) = if kind == Kind::Sagebrush { (&SAGE_H, 2) } else { (&RABBIT_H, 1) };
    // the hash blurs the border between two ages by a tenth
    let h = h * (0.95 + 0.10 * ((hash >> 8) & 255) as f32 / 255.0);
    let age = (0..5).min_by(|&a, &b| (hs[a] / h).ln().abs().total_cmp(&(hs[b] / h).ln().abs())).unwrap() as u32;
    age * twins + (hash & 1) * (twins - 1)
}

#[derive(Clone, Copy)]
struct Tip {
    p: Vec3,
    /// Centre and radius of its tuft, for the light on its leaves.
    c: Vec3,
    r: f32,
    top: bool,
}

struct Habit {
    kind: Kind,
    fo: Foliage,
    age: f32,
    h: f32,
    /// Tips per stem that leaves the root on its own.
    per_stem: usize,
    /// Radius of a last twig (m) and the exponent of the pipe model.
    twig_r: f32,
    pipe: f32,
    /// Length of the leafy end (m).
    end: f32,
    crook: f32,
    dead: f32,
    shred: f32,
    /// Side shoots on a leafy end.
    side: [u32; 2],
    shoot: [f32; 2],
    base: f32,
}

/// Grows an individual; returns its nominal height and radius.
pub(crate) fn grow_fan(g: &mut Grower, kind: Kind, variant: u32) -> (f32, f32) {
    let mut tips: Vec<Tip> = Vec::new();
    let mut habit;
    let (h, r);
    if kind == Kind::Sagebrush {
        let age = (variant / 2) as f32 / 4.0;
        h = SAGE_H[(variant / 2) as usize];
        r = h * lerp(0.68, 0.72, age);
        let tufts = lerp(4.0, 12.0, age).round() as u32;
        let per = (lerp(62.0, 540.0, age.powf(1.25)) / tufts as f32) as u32;
        let az0 = g.g.r(0.0, TAU);
        for i in 0..tufts {
            let q = (i as f32 + 0.35) / tufts as f32;
            let a = az0 + 2.399_963 * i as f32 + g.g.r(-0.45, 0.45);
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let rt = r * lerp(0.50, 0.32, age) * g.g.r(0.75, 1.25);
            let rr = (q.sqrt() * r * g.g.r(0.80, 1.05)).min(r - 0.55 * rt);
            // a flat top that steps from tuft to tuft
            let top = h * (1.0 - 0.38 * (rr / r).powi(2)) * g.g.r(0.76, 1.04);
            tuft(g, &mut tips, out * rr, top, (out * (0.75 * rr / r) + Vec3::Z).normalize(), rt, (per as f32 * (rt / (r * lerp(0.50, 0.32, age))).powi(2)) as u32, true);
        }
        // low limbs that lean out into the grass
        let low = lerp(5.0, 8.0, age).round() as u32;
        for i in 0..low {
            let a = az0 + 0.7 + (i as f32 + g.g.r(-0.3, 0.3)) * TAU / low as f32;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let rt = r * lerp(0.40, 0.27, age) * g.g.r(0.75, 1.3);
            let (rr, top) = (r * g.g.r(0.55, 0.92), h * g.g.r(0.16, 0.42));
            tuft(g, &mut tips, out * rr, top, (out * 0.9 + Vec3::Z).normalize(), rt, (per as f32 * 0.60) as u32, false);
        }
        habit = Habit {
            kind,
            fo: Foliage { kind: 0, len: [0.009, 0.019], wid: 0.23, out: 0.62, flat: 0.05, per_m: 620.0 },
            age, h,
            per_stem: 0, twig_r: 0.0010, pipe: lerp(0.50, 0.56, age),
            end: lerp(0.09, 0.13, age), crook: lerp(0.07, 0.13, age), dead: lerp(0.02, 0.10, age), shred: 110.0,
            side: [2, 4], shoot: [0.045, 0.10], base: lerp(0.012, 0.035, age),
        };
    } else {
        let age = variant as f32 / 4.0;
        h = RABBIT_H[variant as usize];
        r = h * 0.70;
        let n = lerp(130.0, 260.0, age) as u32;
        let az0 = g.g.r(0.0, TAU);
        let lean = Vec3::new(az0.cos(), az0.sin(), 0.0) * 0.10 * r;
        for i in 0..n {
            // every stem ends on one rounded top, tips a little apart in height
            let q = ((i as f32 + g.g.f()) / n as f32).sqrt();
            let a = 2.399_963 * i as f32 + g.g.r(-0.2, 0.2);
            let z = h * (1.0 - 0.60 * q.powf(2.6)) * g.g.r(0.80, 1.05);
            let p = Vec3::new(a.cos(), a.sin(), 0.0) * (q * r) + lean * (1.0 - q) + Vec3::Z * z;
            tips.push(Tip { p, c: Vec3::Z * 0.30 * h, r, top: q < 0.85 });
        }
        habit = Habit {
            kind,
            fo: Foliage { kind: 1, len: [0.026, 0.050], wid: 0.048, out: 0.42, flat: 0.0, per_m: 230.0 },
            age, h,
            per_stem: 9, twig_r: 0.0011, pipe: 0.46,
            end: 0.17, crook: 0.035, dead: 0.05, shred: 16.0,
            side: [2, 4], shoot: [0.08, 0.16], base: lerp(0.02, 0.06, age),
        };
    }
    if kind == Kind::Sagebrush {
        // two to four stems leave the root crown, a young plant often has one
        let stems = g.g.n(1, 2) + (2.4 * habit.age) as u32;
        habit.per_stem = tips.len() / stems as usize + 1;
    }
    limb(g, &habit, &mut tips, Vec3::new(0.0, 0.0, -0.12), Vec3::Z, 0, false);
    (h, r)
}

/// Shoot tips of one tuft: a flat cap round `axis`, thinner down its flanks.
#[allow(clippy::too_many_arguments)]
fn tuft(g: &mut Grower, tips: &mut Vec<Tip>, at: Vec3, top: f32, axis: Vec3, rt: f32, n: u32, high: bool) {
    let e = axis.any_orthonormal_vector();
    let f = axis.cross(e);
    let head = Vec3::new(at.x, at.y, top);
    let c = head - axis * rt * 0.9;
    let oval = g.g.r(0.75, 1.0);
    for i in 0..n.max(5) {
        let q = (i as f32 + g.g.f()) / n.max(5) as f32;
        let a = 2.399_963 * i as f32 + g.g.r(-0.4, 0.4);
        let flank = g.g.f() < 0.30;
        let rho = if flank { g.g.r(0.80, 1.08) } else { q.sqrt() };
        let mut down = 0.45 * rho.powi(3) + g.g.r(0.0, 0.28);
        if flank {
            down += g.g.r(0.2, 1.1);
        }
        if g.g.f() < 0.10 {
            down -= g.g.r(0.10, 0.35); // a shoot that outgrew the rest
        }
        let mut p = head + (e * a.cos() + f * (a.sin() * oval)) * (rho * rt) - axis * (down * rt);
        p.z = p.z.max(0.05 + 0.05 * g.g.f());
        tips.push(Tip { p, c, r: rt, top: high && !flank });
    }
}

/// The wood from `from` to all of `tips`: some way toward their middle, then a fork.
fn limb(g: &mut Grower, h: &Habit, tips: &mut [Tip], from: Vec3, dir: Vec3, depth: u32, dead: bool) {
    let n = tips.len();
    if n == 1 {
        return end(g, h, &tips[0], from, dir, dead);
    }
    let mean = tips.iter().map(|t| t.p).sum::<Vec3>() / n as f32;
    let way = mean - from;
    let dist = way.length();
    let levels = (n as f32).log2().max(1.0);
    let (mut at, mut along) = (from, dir);
    if n <= h.per_stem {
        // the way left, shared among the forks left; the first forks come close to the ground
        let rooted = from.z < 0.0;
        let early = if n > 30 && 3 * n > h.per_stem { 0.45 } else { 1.0 };
        let mut len = (dist - h.end * 0.9).max(0.0) / (levels + 0.35) * g.g.r(0.70, 1.35) * early;
        if rooted {
            len = 0.12 + if h.kind == Kind::Sagebrush { h.h * g.g.r(0.01, 0.08) } else { 0.02 + len };
        }
        if len > 0.012 {
            let steer = way.normalize_or(Vec3::Z);
            let d = (dir * 0.55 + steer * 0.75 + g.g.sph() * if n > 12 { 0.24 } else { 0.10 }).normalize_or(Vec3::Z);
            let to = from + d * len;
            let pipe = |n: f32| h.twig_r * n.powf(h.pipe);
            let r0 = pipe(n as f32 + 0.6) * if rooted { 1.15 } else { 1.0 };
            let r1 = pipe(n as f32 * 0.8);
            let k = if dead { wood::DEAD } else if h.kind == Kind::Rabbitbrush { wood::GREEN } else if n > 5 { wood::BARK } else { wood::TWIG };
            let parts = if n > 40 { 9 } else if n > 10 { 6 } else { 3 };
            let nodes = g.stem(from, dir * 0.8 + d * 0.4, to, r0, r1, parts, if rooted { 0.06 } else { h.crook }, k);
            if r0 > 0.0035 {
                g.shred(&nodes, r0, r1, h.shred * (r0 / 0.012).min(1.5));
            }
            // dead side branches low on the old wood stay for years
            if n > 14 && !rooted && h.kind == Kind::Sagebrush {
                for _ in 0..g.g.n(0, 1 + (2.4 * h.age) as u32) {
                    let from = nodes[g.g.n(1, parts as u32 - 1) as usize];
                    let out = (d * 0.35 + g.g.sph() * 0.9 + Vec3::new(way.x, way.y, 0.0).normalize_or(Vec3::X) * 0.5 + Vec3::Z * 0.15).normalize_or(Vec3::X);
                    let l = h.h * g.g.r(0.10, 0.30);
                    snag(g, from, out, l, 0.0022 + 0.05 * r1);
                }
            }
            along = (nodes[parts] - nodes[parts - 1]).normalize_or(d);
            at = nodes[parts];
        }
    }
    // the two halves across the widest spread
    let axis = {
        let dev = |a: Vec3| tips.iter().map(|t| (t.p - mean).dot(a).powi(2)).sum::<f32>();
        let mut best = (Vec3::X, -1.0);
        for i in 0..7 {
            let a = i as f32 * TAU / 14.0;
            let v = Vec3::new(a.cos(), a.sin(), 0.0);
            if dev(v) > best.1 {
                best = (v, dev(v));
            }
        }
        if dev(Vec3::Z) > 1.3 * best.1 { Vec3::Z } else { best.0 }
    };
    tips.sort_by(|a, b| a.p.dot(axis).total_cmp(&b.p.dot(axis)));
    let cut = ((n as f32 * g.g.r(0.36, 0.64)).round() as usize).clamp(1, n - 1);
    let (a, b) = tips.split_at_mut(cut);
    for part in [a, b] {
        let m = part.iter().map(|t| t.p).sum::<Vec3>() / part.len() as f32;
        let toward = (m - at).normalize_or(along);
        // limbs leave wide and turn up
        let wide = if depth < 4 { Vec3::new(toward.x, toward.y, 0.0) * 0.45 } else { Vec3::ZERO };
        let mut foot = at;
        if n > h.per_stem {
            foot += Vec3::new(toward.x, toward.y, 0.0) * h.base * g.g.r(0.2, 0.6);
        }
        let dies = dead || (part.len() <= 14 && part.len() >= 3 && g.g.f() < h.dead * 0.30);
        limb(g, h, part, foot, (along * 0.45 + toward * 0.8 + wide).normalize_or(toward), depth + 1, dies);
    }
}

/// A leafy end: the last twig, its side shoots and what stands on it.
fn end(g: &mut Grower, h: &Habit, t: &Tip, from: Vec3, dir: Vec3, dead: bool) {
    let sage = h.kind == Kind::Sagebrush;
    let way = t.p - from;
    let d = way.normalize_or(Vec3::Z);
    let first = g.leaves.len();
    if dead {
        return snag(g, from, d, way.length() * 0.85, 0.0014);
    }
    let twig = if sage { wood::TWIG } else { wood::GREEN };
    let r0 = h.twig_r * 1.15;
    // ends turn up
    let nodes = g.stem(from, dir * 0.5 + d * 0.6, t.p, r0, r0 * 0.6, 4, h.crook * 0.5, twig);
    let last = (nodes[4] - nodes[3]).normalize_or(d);
    let tip = (last * 0.6 + d * 0.3 + Vec3::Z * 0.75).normalize();
    let l = g.g.r(h.shoot[0], h.shoot[1]) * 1.1;
    let q = g.shoot(t.p, tip, l, r0 * 0.6, &h.fo, twig);
    // shoots along the last stretch, whatever the way was
    let near = (h.end * 1.3 / way.length().max(1e-3)).min(1.0);
    let count = g.g.n(h.side[0], h.side[1]);
    for i in 0..count {
        let x = (1.0 - near * (i as f32 + g.g.f()) / count as f32) * 3.999;
        let p = nodes[x as usize].lerp(nodes[x as usize + 1], x.fract());
        let s = g.g.sph();
        let side = (s - d * s.dot(d)).normalize_or(Vec3::X);
        let dd = d * 0.55 + side * if sage { 0.50 } else { 0.34 } + Vec3::Z * 0.60;
        let l = g.g.r(h.shoot[0], h.shoot[1]);
        g.shoot(p, dd, l, r0 * 0.6, &h.fo, twig);
    }
    // the light far away sees which side of its tuft a leaf is on
    for i in first..g.leaves.len() {
        let p = Vec3::from(g.leaves[i].p);
        let own = (p - t.c) / t.r;
        let whole = Vec3::new(p.x, p.y, 1.6 * (p.z - 0.4 * h.h)) / h.h;
        g.leaves[i].pad = pack((own.clamp_length_max(1.0) * 0.7 + whole * 0.5).normalize_or(Vec3::Z));
    }
    if sage {
        if t.top {
            if g.g.f() < 0.22 {
                let l = g.g.r(0.09, 0.19);
                panicle(g, q, tip, l, true);
            }
            if g.g.f() < 0.45 {
                let l = g.g.r(0.10, 0.22);
                panicle(g, q, tip, l, false);
            }
        }
    } else {
        g.cluster(q, 0.021, 20, [0.009, 0.014], 0.30, leaf::RABBIT_FLOWER);
        if g.g.f() < 0.4 {
            g.cluster(q, 0.015, 7, [0.007, 0.011], 0.35, leaf::RABBIT_DRY);
        }
    }
}

/// A bare grey spray, forking twice.
fn snag(g: &mut Grower, p: Vec3, d: Vec3, l: f32, r: f32) {
    let q = p + d * l;
    let nodes = g.stem(p, d, q, r, r * 0.45, 5, 0.10, wood::DEAD);
    for i in 1..5 {
        if g.g.f() < 0.75 {
            let d2 = (d + g.g.sph() * 0.85 + Vec3::Z * 0.15).normalize_or(d);
            let l2 = l * g.g.r(0.18, 0.45);
            let m = g.stem(nodes[i], d2, nodes[i] + d2 * l2, r * 0.5, 0.0006, 3, 0.10, wood::DEAD);
            if g.g.f() < 0.6 {
                let d3 = (d2 + g.g.sph() * 0.9).normalize_or(d2);
                g.stem(m[1], d3, m[1] + d3 * l2 * 0.55, r * 0.3, 0.0005, 2, 0.08, wood::DEAD);
            }
        }
    }
}

/// Sagebrush flowers: a stiff stalk, short branches close to it, small heads along each.
fn panicle(g: &mut Grower, p: Vec3, dir: Vec3, len: f32, dry: bool) {
    let d = (dir * 0.45 + Vec3::Z * 0.8 + g.g.sph() * 0.14).normalize();
    let kind = if dry { wood::STALK_DRY } else { wood::STALK_NEW };
    g.stem(p, d, p + d * len, 0.0013, 0.0006, 3, 0.03, kind);
    let id = g.last;
    let heads = if dry { leaf::SAGE_DRY } else { leaf::SAGE_SPIKE };
    let e = d.any_orthonormal_vector();
    let f = d.cross(e);
    let n = g.g.n(7, 12);
    for i in 0..n {
        let t = 0.25 + 0.75 * (i as f32 + g.g.f()) / n as f32;
        let a = 2.4 * i as f32 + g.g.r(-0.4, 0.4);
        let b = (d * 0.9 + (e * a.cos() + f * a.sin()) * 0.45).normalize();
        let l = len * 0.24 * (1.25 - t) + 0.006;
        let at = p + d * (len * t);
        let s0 = g.segs.len();
        g.stem(at, b, at + b * l, 0.0006, 0.0004, 1, 0.0, kind);
        g.segs[s0..].iter_mut().for_each(|s| s.info = (s.info & 0xffff) | (id << 16));
        for _ in 0..(l * 480.0) as u32 + 2 {
            let s = g.g.sph();
            let q = at + b * (l * g.g.f()) + s * 0.0035;
            let size = g.g.r(0.0030, 0.0052);
            let nn = g.g.sph();
            g.leaf(q, s + b * 0.8, nn, size, size * 0.75, heads);
            let i = g.leaves.len() - 1;
            g.leaves[i].info = (g.leaves[i].info & 0xffff) | (id << 16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taller_plant_gets_an_older_individual() {
        assert!(variant_for(Kind::Sagebrush, 0.30, 0) < 2);
        assert!(variant_for(Kind::Sagebrush, 1.10, 0) >= 8);
        assert!((0..200).all(|i| variant_for(Kind::Sagebrush, 0.2 + 0.006 * i as f32, i * 97) < SAGES));
        assert!((0..200).all(|i| variant_for(Kind::Rabbitbrush, 0.2 + 0.006 * i as f32, i * 97) < RABBITS));
    }
}
