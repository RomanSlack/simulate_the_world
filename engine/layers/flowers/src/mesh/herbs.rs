//! Leafy herbs (ADR 0195): the plants that make the green of a real meadow. Stout stems or
//! rosettes with large bent leaves, each at its own angle, and the flowers above them.

use std::f32::consts::PI;

use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Outline {
    Oval,
    /// Widest near the base: arrow and triangle shaped leaves.
    Triangle,
    Lance,
}

/// Leaves along a stem, or in a rosette when `rosette`.
struct Leafy {
    rosette: bool,
    stems: usize,
    /// Leaves per stem (or per rosette).
    leaves: usize,
    opposite: bool,
    /// Blade length and width (m), and the size of the top leaf over the lowest.
    leaf: [f32; 2],
    top: f32,
    outline: Outline,
    /// Leaf stalk over the blade length, its rise above the horizon (rad), bend of the blade.
    stalk: f32,
    rise: [f32; 2],
    droop: [f32; 2],
    fold: f32,
    wave: f32,
    teeth: f32,
    lean: f32,
    stem_r: f32,
}

fn spec(code: &str) -> Option<Leafy> {
    let l = Leafy { rosette: false, stems: 6, leaves: 12, opposite: false, leaf: [0.1, 0.04], top: 0.45, outline: Outline::Oval, stalk: 0.25, rise: [0.35, 0.95], droop: [0.4, 1.3], fold: 0.22, wave: 0.06, teeth: 0.0, lean: 0.20, stem_r: 0.0032 };
    Some(match code {
        "BASA3" => Leafy { rosette: true, stems: 9, leaves: 22, leaf: [0.27, 0.13], outline: Outline::Triangle, stalk: 0.65, rise: [0.65, 1.30], droop: [0.4, 1.2], fold: 0.30, wave: 0.12, ..l },
        "WYAM" => Leafy { rosette: true, stems: 5, leaves: 16, leaf: [0.36, 0.125], stalk: 0.25, rise: [0.75, 1.35], droop: [0.2, 0.9], fold: 0.28, wave: 0.08, ..l },
        "SETR" => Leafy { stems: 7, leaves: 15, leaf: [0.135, 0.062], outline: Outline::Triangle, teeth: 0.16, ..l },
        "MECI3" => Leafy { stems: 8, leaves: 14, leaf: [0.125, 0.052], lean: 0.32, stalk: 0.15, ..l },
        "AGUR" => Leafy { stems: 7, leaves: 16, opposite: true, leaf: [0.078, 0.052], outline: Outline::Triangle, teeth: 0.20, stalk: 0.35, top: 0.5, rise: [0.1, 0.6], ..l },
        "HEMU3" => Leafy { stems: 9, leaves: 14, opposite: true, leaf: [0.080, 0.021], outline: Outline::Lance, stalk: 0.05, top: 0.6, rise: [0.4, 1.0], stem_r: 0.0018, ..l },
        "VECA2" => Leafy { stems: 1, leaves: 14, leaf: [0.30, 0.155], stalk: 0.0, rise: [0.65, 1.15], droop: [0.4, 1.0], fold: 0.35, wave: 0.03, lean: 0.06, stem_r: 0.011, ..l },
        _ => return None,
    })
}

/// Builds the plant; false when the species has no leafy form.
pub fn build(b: &mut B, s: &Species, variant: usize) -> bool {
    let Some(l) = spec(s.code) else { return false };
    // plants of few leaves keep most of them: a leaf widened to stand for four is another plant
    let few = if l.rosette { l.leaves } else { l.leaves * l.stems } <= 24;
    let keep = b.pick(if few { [1usize, 1, 1, 1] } else { [1, 1, 2, 3] });
    let leaf = |b: &mut B, o: Vec3, az: f32, size: f32, ao: [f32; 2], n: usize| {
        // every leaf draws from its own place in the sequence, so all levels share one plant
        b.r.1.set(0x10000 + n as u32 * 64);
        let (rise, droop) = (b.r.range(l.rise[0], l.rise[1]), b.r.range(l.droop[0], l.droop[1]));
        let len = l.leaf[0] * size * b.r.range(0.82, 1.18);
        let (tw, hw) = (b.r.range(-0.5, 0.5), l.leaf[1] * 0.5 * size * b.r.range(0.85, 1.12));
        if n % 64 % keep != 0 {
            return;
        }
        let out = polar(az, rise);
        let tip = o + out * (len * l.stalk);
        if l.stalk > 0.1 && b.lod < if l.rosette { 3 } else { 2 } {
            let r = if l.rosette { 0.0034 } else { 0.0010 };
            b.tube([o, o + out * (len * l.stalk * 0.5) + UP * (len * 0.03), tip], r, r * 0.75, STEM, [ao[0] * 0.8, ao[0]]);
        }
        // the blade rolls a little about its own axis: no two leaves catch the light alike
        let side = out.cross(UP).normalize_or(Vec3::X);
        let up = (UP + side * tw).normalize();
        let bl = Blade { len, hw, droop, fold: l.fold, wave: l.wave, sweep: if l.outline == Outline::Triangle && l.rosette { 0.17 } else { 0.0 }, slot: LEAF, ao, ..Default::default() };
        let (nu, nv) = b.pick([(6, 12), (4, 6), (2, 3), (1, 2)]);
        let teeth = if b.lod == 0 { l.teeth } else { 0.0 };
        b.blade(Frame::new(tip, out, up), bl, nu, nv, |v| {
            let w = match l.outline {
                Outline::Oval => oval(v, 0.42),
                Outline::Lance => oval(v, 0.35),
                Outline::Triangle => (v * 9.0 + 0.10).min(1.0) * (1.0 - v.powf(1.5)).max(0.0).powf(0.85),
            };
            w * (1.0 - teeth * (v * 9.0 * PI).cos().abs())
        });
    };
    if l.rosette {
        for k in 0..l.leaves {
            let az = k as f32 * 2.399 + b.r.range(-0.3, 0.3);
            // outer leaves are the old, large ones
            let size = 1.08 - 0.45 * k as f32 / l.leaves as f32;
            let o = polar(az, 0.0) * (0.045 * (1.0 - k as f32 / l.leaves as f32));
            leaf(b, o, az, size, [0.45, 0.95], k);
        }
    }
    for k in 0..l.stems {
        b.r.1.set(0x40000 + k as u32 * 256);
        let az = k as f32 * 2.399 + b.r.range(-0.5, 0.5);
        let h = s.stem_m * b.r.range(0.74, 1.12);
        let p = b.stem(az, l.lean * (0.25 + k as f32 / l.stems as f32), h, l.stem_r);
        if !l.rosette {
            let n = if l.opposite { l.leaves / 2 } else { l.leaves };
            let turn = b.r.f() * TAU;
            for i in 0..n {
                b.r.1.set(0x20000 + (k * 64 + i) as u32 * 16);
                let q = (i as f32 + 0.5) / n as f32;
                let v = 0.06 + 0.86 * q;
                // largest at a third of the height, smaller up to the flowers
                let size = (1.0 - (1.0 - l.top) * ((q - 0.3) / 0.7).max(0.0)) * (0.7 + 0.3 * (q / 0.3).min(1.0));
                let o = lerp3(p, v);
                let ao = [0.45 + 0.35 * q, 0.65 + 0.35 * q];
                if l.opposite {
                    // each pair stands across the pair below
                    let a = turn + i as f32 * PI * 0.5 + b.r.range(-0.3, 0.3);
                    leaf(b, o, a, size, ao, (k + 1) * 64 + i * 2);
                    leaf(b, o, a + PI, size, ao, (k + 1) * 64 + i * 2 + 1);
                } else {
                    leaf(b, o, turn + i as f32 * 2.399 + b.r.range(-0.3, 0.3), size, ao, (k + 1) * 64 + i);
                }
            }
        }
        b.r.1.set(0x80000 + k as u32 * 8192);
        flowers(b, s, variant, k, p, h);
    }
    true
}

fn flowers(b: &mut B, s: &Species, variant: usize, k: usize, p: [Vec3; 3], h: f32) {
    let axis = (p[2] - p[1]).normalize_or(UP);
    match s.code {
        "AGUR" => spike(b, p[2] - axis * (s.head_m * 0.2), axis, s.head_m * b.r.range(0.7, 1.35), [0.011, 0.010, 0.010], s.parts as usize),
        "VECA2" => {
            // most hellebores of a stand never flower: one form in three does
            if variant == 0 {
                spike(b, p[2] - axis * 0.10, axis, s.head_m * b.r.range(0.85, 1.15), [0.008, 0.045, 0.015], s.parts as usize);
            }
        }
        "MECI3" => {
            // nodding clusters of narrow bells on the upper stem
            let n = b.pick([9, 9, 6, 3]);
            for i in 0..n {
                let a = i as f32 * 2.399 + b.r.range(-0.4, 0.4);
                let o = lerp3(p, 1.0 - 0.10 * b.r.f()) + polar(a, 0.2) * b.r.range(0.008, 0.028);
                let t = (polar(a, 0.0) * 0.6 - UP * b.r.range(0.3, 1.0)).normalize();
                penstemon_flower(b, Frame::new(o, t, polar(a, 0.6)), 0.017 * b.pick([1.0, 1.0, 1.2, 1.6]));
            }
        }
        "SETR" => {
            // a flat-topped cluster of small heads
            if variant == 0 {
                for i in 0..b.pick([9, 9, 6, 4]) {
                    let a = i as f32 * 2.399;
                    let o = p[2] + polar(a, 0.5) * (0.055 * ((i as f32 + 0.5) / 9.0).sqrt());
                    b.head(o, UP + polar(a, 0.0) * 0.5, s.head_m * b.r.range(0.85, 1.1), s.parts, 0.34);
                }
            }
        }
        _ => {
            let dir = axis + vec3(0.45, -0.35, 0.35) + vec3(b.r.range(-0.5, 0.5), b.r.range(-0.5, 0.5), 0.0);
            let d = s.head_m * b.r.range(0.84, 1.1);
            b.head(p[2], dir, d, s.parts, if s.leaves <= 16 { 0.25 } else { 0.32 });
            if s.code == "HEMU3" {
                // side branches carry more heads
                for i in 0..2 {
                    let a = k as f32 * 2.0 + i as f32 * 2.8 + b.r.f();
                    let q = lerp3(p, 0.80);
                    let e = q + polar(a, 1.0) * (h * b.r.range(0.14, 0.24));
                    if b.lod < 2 {
                        b.tube([q, q + polar(a, 0.6) * 0.03, e], 0.0012, 0.0009, STEM, [0.7, 0.9]);
                    }
                    let d = s.head_m * b.r.range(0.7, 1.0);
                    b.head(e, dir + polar(a, 0.3) * 0.5, d, s.parts, 0.32);
                }
            }
        }
    }
}

/// A spike of `n` small flowers around an axis. `size`: core radius, how far out the flowers of
/// the lower whorls stand, flower length (m). Whorls leave gaps, so it never reads as a cone.
fn spike(b: &mut B, o: Vec3, axis: Vec3, len: f32, [r, spread, size]: [f32; 3], n: usize) {
    let side = axis.any_orthonormal_vector();
    let cross = axis.cross(side);
    let ph = b.r.f() * TAU;
    if b.lod == 3 {
        // lumps of flowers with waists between them
        let r = (r + spread * 0.7 + size * 0.3) * b.gain[0].min(1.8);
        b.grid(4, 6, PETAL, |_, v| 0.50 + 0.25 * v, |u, v| {
            let th = -u * PI;
            let row = (v * 6.0).round() as i32;
            let lump = if row % 2 == 0 { 0.30 } else { 1.0 + 0.35 * (th * 2.0 + ph + row as f32).sin() };
            o + axis * (len * v) + (side * th.cos() + cross * th.sin()) * (r * lump * (1.0 - 0.72 * v * v))
        });
        return;
    }
    let (nu, nv) = b.pick([(8, 14), (5, 7), (3, 3), (4, 2)]);
    b.grid(nu, nv, ACCENT, |_, v| 0.6 + 0.3 * v, |u, v| {
        let th = -u * PI;
        o + axis * (len * v) + (side * th.cos() + cross * th.sin()) * (r * (1.0 - 0.75 * v * v))
    });
    let n = b.pick([n, n, n / 2, 0]);
    for i in 0..n {
        let q = (i as f32 + b.r.f()) / n as f32;
        let whorl = ((q * 7.0).floor() + 0.5 + b.r.range(-0.28, 0.28)) / 7.0;
        let a = i as f32 * 2.399 + b.r.range(-0.2, 0.2);
        let out = side * a.cos() + cross * a.sin();
        let taper = 1.0 - 0.75 * q * q;
        let e = o + axis * (len * whorl) + out * ((r + spread * b.r.range(0.0, 1.0)) * taper);
        let l = size * b.r.range(0.7, 1.25) * (1.0 - 0.35 * q);
        let t = (out + axis * b.r.range(0.1, 0.9)).normalize();
        let bl = Blade { len: l, hw: l * 0.28 * b.pick([1.0, 1.0, 1.4, 1.0]), droop: 0.5, cup: 0.4, slot: if b.r.f() < 0.72 { PETAL } else { ACCENT }, ao: [0.6, 1.0], ..Default::default() };
        let (nu, nv) = b.pick([(2, 3), (1, 2), (1, 1), (1, 1)]);
        b.blade(Frame::new(e, t, axis), bl, nu, nv, |v| (0.45 + v).min(1.0) * (1.0 - v.powi(4) * 0.7));
    }
}
