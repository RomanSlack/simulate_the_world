//! What a drawn clump hides, measured on the CPU, so that the far canopy is computed from the near
//! blades instead of fitted by hand (rule 4). A port of `blade_vertex` (shaders/grass.slang) for a
//! windless, snowless steppe clump at its full blade count, drawn into a small orthographic depth
//! buffer. Seed heads use the mean covers of `stalk_cover`.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec3};
use stw_procgen_core::pcg4d;

use crate::species::{Profile, SPECIES, Species, species_index};

const CLUMPS: u32 = 16;

fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ground area hidden by one clump (m^2, along the view ray) and the mean pigment it shows, for a
/// view `el` radians above the horizon.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub ground_m2: f32,
    pub refl: [f32; 3],
}

struct Buffer {
    /// Pixel (m).
    d: f32,
    n: [usize; 2],
    lo: [f32; 2],
    px: Vec<(f32, [f32; 3])>,
}

impl Buffer {
    fn dot(&mut self, x: f32, y: f32, depth: f32, c: [f32; 3]) {
        let (i, j) = (((x - self.lo[0]) / self.d) as usize, ((y - self.lo[1]) / self.d) as usize);
        if i < self.n[0] && j < self.n[1] {
            let p = &mut self.px[j * self.n[0] + i];
            if depth > p.0 {
                *p = (depth, c);
            }
        }
    }
}

/// `cure_bias`: the clump's patch, -0.9 to 0.9 (`PATCH_CURE` in the shader), 0 on average.
fn clump(s: &Species, seed: u32, el: f32, cure_bias: f32) -> Seen {
    let (sin, cos) = el.sin_cos();
    let c0 = pcg4d([seed, 0x51, 0x7a, 1]);
    let hs = 0.75 + 0.5 * unit(c0[2]);
    let (y, z) = (c0[0], c0[1]);
    let reach = (s.leaf_m * 1.22).max(s.culm_m * 1.17) * hs + s.base_r_m * hs + 0.06;
    let d = (reach / 500.0).max(0.001);
    let n = [(2.0 * reach / d) as usize, ((2.0 * reach * sin + reach * cos) / d) as usize + 1];
    let mut b = Buffer { d, n, lo: [-reach, -reach * sin], px: vec![(f32::MIN, [0.0; 3]); n[0] * n[1]] };
    let ch = pcg4d([y, z, 0x9b05_688c, 0x1f83_d9ab]);
    let (age, tone, flowered, slump) = (unit(ch[0]), unit(ch[1]), unit(ch[3]), TAU * unit(ch[2]));
    let tussock = 0.85 * (smoothstep(0.15, 0.85, tone) - 0.5);
    let polar = |a: f32| vec3(a.cos(), a.sin(), 0.0);
    // toward the eye, and the screen axes: x to the right, y up
    let (eye, right, top) = (vec3(0.0, -cos, sin), Vec3::X, vec3(0.0, sin, cos));
    for k in 0..s.leaves + s.culms {
        let culm = k >= s.leaves;
        let lane = if culm { 0x8000_0000 | (k - s.leaves) } else { k };
        let h = pcg4d([y, z, lane, 0x6a09_e667]);
        let [r1, r2, r3, r4] = h.map(unit);
        let h2 = pcg4d([h[0], h[1], lane, 0xbb67_ae85]);
        let [r5, r6, r7, r8] = h2.map(unit);
        let [r9, r10, r11, r12] = pcg4d([h[2], h2[3], lane, 0x5be0_cd19]).map(unit);
        let ang = TAU * r1;
        let base = polar(ang) * (s.base_r_m * r2.sqrt() * hs);
        let wind = vec3(0.6, -0.8, 0.0);
        let dir = (polar(ang + (r3 - 0.5) * 1.2) + wind * 0.45 + polar(slump) * (0.25 + 0.5 * age)).normalize_or(Vec3::X);
        let (len, mut w, mut lean, kinked, mut refl);
        let mut long = 1.0;
        if culm {
            w = (s.width_m * 0.45).clamp(0.0011, 0.0028) * (0.8 + 0.4 * r6) * smoothstep(0.0, 0.12, 0.30 + 1.1 * flowered - r12);
            lean = 0.04 + 0.62 * r5 * r5.sqrt();
            let old = r9 < 0.10 + 0.22 * age;
            kinked = r10 < if old { 0.55 } else { 0.07 };
            refl = if old { [0.215, 0.188, 0.142] } else { s.head };
            refl = refl.map(|c| c * (0.75 + 0.5 * r6));
            len = s.culm_m * hs * (0.62 + 0.55 * r4);
        } else {
            w = s.width_m * (0.6 + 0.7 * r6);
            lean = s.lean[0] + (s.lean[1] - s.lean[0]) * r5;
            let share = if s.cured_share < 0.0 { 0.0 } else { (s.cured_share + cure_bias + tussock).clamp(0.0, 1.0) };
            let dead = r9 < 0.06 + 0.42 * age * age;
            kinked = r10 < if dead { 0.30 } else { 0.06 };
            refl = if dead {
                lean = 0.70 + 0.75 * r5.sqrt();
                long = 0.95;
                crate::species::WEATHERED
            } else if r7 < share {
                s.cured
            } else {
                s.green
            };
            refl = refl.map(|c| c * (0.72 + 0.56 * r8));
            len = s.leaf_m * hs * (0.38 + 0.84 * r4) * long;
        }
        w *= hs.min(1.0);
        if w <= 0.0 {
            continue;
        }
        let lean1 = (lean * (1.0 + s.droop) + 0.1).min(2.2);
        let p1 = base + (Vec3::Z * lean.cos() + dir * lean.sin()) * (len * 0.5);
        let p2 = p1 + (Vec3::Z * lean1.cos() + dir * lean1.sin()) * (len * 0.5) + Vec3::Z.cross(dir) * (len * 0.30 * (r11 - 0.5) * (0.4 + r12));
        let head0 = [1.0, 0.84, 0.64, 0.72][s.head_type.min(3) as usize];
        let (tk, fold) = (0.28 + 0.42 * r12, 1.35 + 0.75 * r11);
        let turn = 1.6 * (r9 - 0.5);
        let dk = Vec3::Z * fold.cos() + (dir * turn.cos() + Vec3::Z.cross(dir) * turn.sin()) * fold.sin();
        let bez = |t: f32| base * ((1.0 - t) * (1.0 - t)) + p1 * (2.0 * t * (1.0 - t)) + p2 * (t * t);
        let steps = (len / (0.7 * d)).ceil() as usize;
        for q in 0..steps {
            let t = (q as f32 + 0.5) / steps as f32;
            let mut p = bez(t);
            let mut tg = ((p1 - base) * (1.0 - t) + (p2 - p1) * t).normalize_or(Vec3::Z);
            if kinked && t > tk {
                p = bez(tk) + dk * ((t - tk) * len * 0.9);
                p.z += (0.006 + 0.01 * r8 - p.z).max(0.0);
                tg = dk;
            }
            if p.z < 0.0 {
                continue;
            }
            // the strip's screen width: a flat leaf shows its projection, a rolled one its diameter
            let across = tg.cross(eye).normalize_or(right);
            let mut width = w;
            let mut solid = 1.0;
            if culm && t >= head0 {
                let u = (t - head0) / (1.0 - head0);
                match s.head_type {
                    1 => width = w * 280.0 * 0.0075 * 1.40 * 0.5 * (0.58 + 0.42 * smoothstep(0.0, 0.30, u)) * (1.0 - 0.72 * u * u),
                    2 => (width, solid) = (0.092 * 0.675 * (1.0 - 0.78 * u) * hs, 0.16),
                    _ => (width, solid) = (0.052 * 0.675 * (1.0 - 0.78 * u) * hs, 0.06),
                }
            } else if culm {
                width *= 1.15 - 0.4 * t;
            } else {
                width *= (1.0 - t * t * t).max(0.08);
                if !s.involute {
                    let side = Vec3::Z.cross(dir);
                    let tw = (r8 - 0.5) * 1.5 * t;
                    let side = (side * tw.cos() + tg.cross(side) * tw.sin()).normalize_or(right);
                    width *= side.dot(across).abs();
                }
            }
            // thinner than a pixel: hit as often as it is wide
            let m = width / d;
            let count = (m.floor() + if unit(pcg4d([lane, q as u32, seed, 5])[0]) < m.fract() { 1.0 } else { 0.0 }) as usize;
            for j in 0..count {
                if solid < 1.0 && unit(pcg4d([lane, q as u32, j as u32, seed])[1]) > solid {
                    continue;
                }
                let o = p + across * (((j as f32 + 0.5) / count as f32 - 0.5) * width);
                b.dot(o.dot(right), o.dot(top), o.dot(eye), refl);
            }
        }
    }
    let hit: Vec<_> = b.px.iter().filter(|p| p.0 > f32::MIN).collect();
    let mut refl = [0.0; 3];
    for p in &hit {
        for (r, c) in refl.iter_mut().zip(p.1) {
            *r += c / hit.len() as f32;
        }
    }
    Seen { ground_m2: hit.len() as f32 * d * d / sin, refl }
}

/// Mean over many clumps of a species.
pub fn seen(s: &Species, el: f32, cure_bias: f32) -> Seen {
    let all: Vec<Seen> = (0..CLUMPS).map(|k| clump(s, k, el, cure_bias)).collect();
    let area: f32 = all.iter().map(|a| a.ground_m2).sum();
    let mut refl = [0.0; 3];
    for a in &all {
        for (r, c) in refl.iter_mut().zip(a.refl) {
            *r += c * a.ground_m2 / area;
        }
    }
    Seen { ground_m2: area / CLUMPS as f32, refl }
}

/// Mean over a profile's clumps.
pub fn profile_seen(p: &Profile, el: f32) -> Seen {
    let total: f32 = p.slots.iter().map(|s| s.1).sum();
    let mut out = Seen::default();
    for &(code, share) in p.slots.iter().filter(|s| s.1 > 0.0) {
        let a = seen(&SPECIES[species_index(code)], el, 0.0);
        let g = a.ground_m2 * share / total;
        out.ground_m2 += g;
        for (r, c) in out.refl.iter_mut().zip(a.refl) {
            *r += c * g;
        }
    }
    out.refl = out.refl.map(|c| c / out.ground_m2);
    out
}

/// `Profile::fill` as the canopy uses it (C = 1 - exp(-density (pi r^2 + 2 r h tan) fill)), the mean
/// of the views 10 and 30 degrees above the horizon.
pub fn fill(p: &Profile) -> f32 {
    let total: f32 = p.slots.iter().map(|s| s.1).sum();
    let (mut r, mut h, mut a) = (0.0, 0.0, 0.0);
    for &(code, share) in &p.slots {
        let s = &SPECIES[species_index(code)];
        let (w, c) = (share / total, crate::species::clump_cover(s));
        r += w * s.crown_r_m;
        h += w * c * s.leaf_m * 0.8;
        a += w * c;
    }
    let h = h / a;
    [10f32, 30.0].iter().map(|d| {
        let el = d.to_radians();
        profile_seen(p, el).ground_m2 / (PI * r * r + 2.0 * r * h / el.tan())
    }).sum::<f32>() * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::{PROFILES, profiles_gpu};

    /// Rule 4: the canopy hides as much ground, and shows the same pigment, as the blades it
    /// stands for.
    #[test]
    fn canopy_mean_is_that_of_the_blades() {
        let mut off = vec![];
        for (p, g) in PROFILES.iter().zip(profiles_gpu(0.02)) {
            let f = fill(p);
            let s = profile_seen(p, 30f32.to_radians());
            eprintln!("{}: fill {:.3} table {:.3}; pigment {:.3?} table {:.3?}", p.name, f, p.fill, s.refl, &g.canopy[..3]);
            let worst = s.refl.iter().zip(&g.canopy).map(|(b, c)| (b / c - 1.0).abs()).fold(0.0, f32::max);
            if (f / p.fill - 1.0).abs() > 0.03 || worst > 0.12 {
                off.push(format!("{}: fill {f:.3}, colour {:.3?} against {:.3?}", p.name, s.refl, &g.canopy[..3]));
            }
        }
        for s in SPECIES {
            let v = [10f32, 30., 90.].map(|d| seen(s, d.to_radians(), 0.0));
            eprintln!("{}: hides {:.4} {:.4} {:.4} m2 at 10, 30, 90 deg; pigment {:.3?}", s.code, v[0].ground_m2, v[1].ground_m2, v[2].ground_m2, v[1].refl);
        }
        assert!(off.is_empty(), "{off:#?}");
    }
}
