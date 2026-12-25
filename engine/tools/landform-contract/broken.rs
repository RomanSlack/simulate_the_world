//! Generators that each break one rule, and one that breaks none: the contract must tell them apart.
use crate::contract::{Gen, Rule, Rule::*};
use crate::site::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
const L: u32 = 20;
/// Jittered bumps, 8 m cells, 0.4 m high.
fn raw(s: &Site, seed: [u32; 4]) -> f32 { bumps(s, seed, 1.0) }
fn bumps(s: &Site, seed: [u32; 4], reach: f32) -> f32 {
    let mut h = 0.0;
    for (i, j) in s.around(L) {
        let r = hash(seed, s.face, L, i, j, 54 * 256);
        let d = s.from_cell(L, i, j);
        let (x, y) = (d[0] + (unit(r[0]) - 0.5) * 3.0, d[1] + (unit(r[1]) - 0.5) * 3.0);
        let q = 1.0 - (x * x + y * y) / (25.0 * reach);
        if q > 0.0 { h += 0.4 * q * q * (unit(r[2]) - 0.5); }
    }
    h
}
fn w(s: &Site) -> f32 { ((s.slope() - 0.1) * 4.0).clamp(0.0, 1.0) }
fn dh(v: f32) -> Relief { Relief { dh: v, ..Default::default() } }
fn good(s: &Site, k: [u32; 4]) -> Relief { dh(zero_mean(s, |p| raw(p, k) * (1.0 + p.slope()))) }
fn state(s: &Site, k: [u32; 4]) -> Relief { static N: AtomicU32 = AtomicU32::new(0); dh(good(s, k).dh + 1e-6 * (N.fetch_add(1, Relaxed) % 7) as f32) }
fn build(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * if cfg!(debug_assertions) { 1.000001 } else { 1.0 }) }
fn edge18(s: &Site, k: [u32; 4]) -> Relief { let (i, j) = s.cell(18); dh(good(s, k).dh + 0.02 * (unit(hash(k, s.face, 18, i, j, 1)[0]) - 0.5)) }
fn cut_off(s: &Site, k: [u32; 4]) -> Relief { dh(zero_mean(s, |p| bumps(p, k, 6.0))) }
fn lifted(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh + 0.05 * s.face_fade()) }
fn held(s: &Site, _: [u32; 4]) -> Relief { let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t); let [u, v] = s.uv(18); let f = (s.elev / 9.0).sin() * s.face_fade(); dh(f - f * k(u) * k(v)) }
fn seam(s: &Site, k: [u32; 4]) -> Relief { dh(raw(s, k)) }
fn level(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * s.grad[0] / s.slope()) }
fn dry(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * (s.area.ln() * 0.01)) }
fn steep(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * (1.0 + (s.slope() * 1e33).min(f32::INFINITY) * 0.0)) }
fn decides(s: &Site, k: [u32; 4]) -> Relief { dh(zero_mean(s, |p| raw(p, k)) * if s.curv[1] > 0.001 { 1.5 } else { 1.0 }) }
fn step_area(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * (1.0 + (s.area.log2() * 0.5).floor() * 0.1)) }
fn phase(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh * (1.0 + (s.elev * 40.0).sin())) }
fn absolute(s: &Site, k: [u32; 4]) -> Relief { dh(good(s, k).dh + 0.1 * s.face_fade() * (s.metric[0][0] * (s.i >> 14) as f32 * 0.5).sin()) }
fn edge_panic(s: &Site, k: [u32; 4]) -> Relief { let (i, _) = s.cell(20); if i == 0 { panic!("attempt to subtract with overflow") } good(s, k) }
fn no_seed(s: &Site, _: [u32; 4]) -> Relief { good(s, [1, 2, 3, 4]) }
fn no_face(s: &Site, k: [u32; 4]) -> Relief { good(&Site { face: 0, ..*s }, k) }
fn over(s: &Site) -> f32 { s.slope() * 2.0 }
fn sharp(s: &Site) -> f32 { if s.slope() > 0.4 { 1.0 } else { 0.0 } }
pub const CASES: [(&str, Gen, &[Rule]); 22] = [
    ("good", (good, w), &[]), ("state", (state, w), &[SameBits]), ("build", (build, w), &[]), ("edge18", (edge18, w), &[CellEdge]),
    ("cut_off", (cut_off, w), &[Jump]), ("lifted", (lifted, w), &[ZeroMean]), ("held", (held, w), &[ZeroMean]), ("seam", (seam, w), &[FaceEdge]),
    ("level", (level, w), &[Finite]), ("dry", (dry, w), &[Finite]), ("steep", (steep, w), &[Finite]), ("decides", (decides, w), &[FloatDecides]),
    ("step_area", (step_area, w), &[FloatDecides]), ("phase", (phase, w), &[SmallChange, Ulp]), ("absolute", (absolute, w), &[Ulp]),
    ("edge_panic", (edge_panic, w), &[Panic]), ("no_seed", (no_seed, w), &[Address]), ("no_face", (no_face, w), &[Address]),
    ("over", (good, over), &[Finite]), ("sharp", (good, sharp), &[FloatDecides, Jump]),
    ("debris", (debris, w), &[Jump, FloatDecides]), ("stones", (stones, w), &[FloatDecides]),
];
fn debris(s: &Site, k: [u32; 4]) -> Relief { Relief { loose: if s.elev % 3.0 > 1.5 { 0.2 } else { 0.0 }, ..good(s, k) } }
fn stones(s: &Site, k: [u32; 4]) -> Relief { Relief { d50: if s.slope() > 0.5 { 0.3 } else { 0.1 }, ..good(s, k) } }
