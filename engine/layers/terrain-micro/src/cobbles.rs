//! Stones on soil between 2 mm and 0.5 m: how much ground each size covers, from the soil survey,
//! and a CPU twin of the stones of `soil_gen.slang` (swarm/soil ed76b52a) to check it.
//!
//! The survey counts stones in the fine earth by volume; on a cut through a mixed body the area
//! share equals the volume share (Delesse), and where the survey also counted the surface the two
//! agree: 17 % of the ground against 14.6 % of the volume (75 to 250 mm, 41 soils on colluvium).
//! Not wired: the note docs/research/bands/band-30-10cm.md says which lines change.
//!
//! `rustc --edition 2024 -O --test layers/terrain-micro/src/cobbles.rs`
#![allow(dead_code)]

/// Finest unit, m (`soil_gen.slang` UNIT).
pub const UNIT: f32 = 1.0 / 2048.0;
/// Largest class: cells of 2^9 units, 0.25 m, stones of 0.14 to 0.25 m.
pub const TOP_K: u32 = 9;
/// Cover per class at full stoniness, 250, 125, 62, 31, 16, 8, 4 mm. Before: no 250 mm class.
pub const OLD: Rule = Rule { cover: [0.0, 0.06, 0.10, 0.20, 0.32, 0.36, 0.30], relative: false };
/// The two largest from the survey, the small ones lowered so that all stones together cover the
/// same share of the ground (so the mean colour stays).
pub const NEW: Rule = Rule { cover: [0.15, 0.15, 0.10, 0.16, 0.26, 0.29, 0.24], relative: true };
/// `relative`: a stone sinks over the last seventh of its own chance, not of 1. With the absolute
/// margin every stone of a class with a chance under 1/7 is sunk, and the large ones never show.
#[derive(Clone, Copy, Debug)]
pub struct Rule { pub cover: [f32; 7], pub relative: bool }
/// Height over size; the two largest stand lower, as counted boulders do.
pub fn height_ratio(k: u32) -> f32 { if k >= 8 { 0.42 } else { 0.50 } }

fn mix(mut x: u32) -> u32 {
    x ^= x >> 16; x = x.wrapping_mul(0x7feb_352d); x ^= x >> 15; x = x.wrapping_mul(0x846c_a68b); x ^ (x >> 16)
}
fn hash(c: [i32; 2], salt: u32) -> u32 { mix(salt ^ mix(c[0] as u32 ^ mix(c[1] as u32 ^ 0x9E37_79B9))) }
fn u(h: u32) -> f32 { (h >> 8) as f32 / 16_777_216.0 }
fn b(h: u32, k: u32) -> f32 { ((h >> (8 * k)) & 255) as f32 / 255.0 }
fn sat(x: f32) -> f32 { x.clamp(0.0, 1.0) }
fn cell(p: [i32; 2], k: u32) -> ([i32; 2], [f32; 2]) {
    let m = (1 << k) - 1;
    let f = |v: i32| ((v & m) as f32 + 0.5) / (1u32 << k) as f32;
    ([p[0] >> k, p[1] >> k], [f(p[0]), f(p[1])])
}
/// `s_noise`.
pub fn noise(p: [i32; 2], k: u32, salt: u32) -> f32 {
    let (c, f) = cell(p, k);
    let w = f.map(|f| f * f * f * (f * (f * 6.0 - 15.0) + 10.0));
    let v: [f32; 4] = std::array::from_fn(|i| {
        let o = [i as i32 & 1, i as i32 >> 1];
        let h = hash([c[0] + o[0], c[1] + o[1]], salt);
        (b(h, 0) * 2.0 - 1.0) * (f[0] - o[0] as f32) + (b(h, 1) * 2.0 - 1.0) * (f[1] - o[1] as f32)
    });
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    1.4 * l(l(v[0], v[1], w[0]), l(v[2], v[3], w[0]), w[1])
}
pub fn keep(s: f32, t: f32) -> f32 { let x = sat((s / t - 1.2) / 1.4); x * x * (3.0 - 2.0 * x) }

/// `s_grains`: height of the highest stone of one class over `bed` and its id, or None.
pub fn grains(p0: [i32; 2], k: u32, salt: u32, cover: f32, hr: f32, round: f32, bury: f32, bed: f32, relative: bool) -> Option<(f32, u32)> {
    let [x, y] = p0;
    let p = match k % 3 { 1 => [(4 * x + 3 * y) * 51 >> 8, (4 * y - 3 * x) * 51 >> 8], 2 => [(3 * x - 4 * y) * 51 >> 8, (3 * y + 4 * x) * 51 >> 8], _ => p0 };
    let (c, f) = cell(p, k);
    let d0 = (1u32 << k) as f32 * UNIT;
    let want = -(1.0 - cover.min(0.9)).ln() / 0.30;
    let slots = (want.ceil() as i32).clamp(1, 3);
    let occ = (want / slots as f32).min(1.0);
    let o0 = f.map(|f| if f < 0.5 { -1 } else { 0 });
    let mut best: Option<(f32, u32)> = None;
    for i in 0..4 * slots {
        let o = [o0[0] + (i & 1), o0[1] + ((i >> 1) & 1)];
        let h = hash([c[0] + o[0], c[1] + o[1]], salt.wrapping_add((i as u32 >> 2).wrapping_mul(0x51ED27)));
        if u(h) >= occ { continue; }
        let (h1, h2) = (mix(h ^ 0x2C1B_3C6D), mix(h ^ 0x68E3_1DA4));
        let s = b(h1, 0) * b(h1, 0) * 0.5 + 0.5 * b(h1, 1);
        let size = 0.55 + 0.45 * s;
        let r = [f[0] - o[0] as f32 - (h2 & 65535) as f32 / 65536.0, f[1] - o[1] as f32 - (h2 >> 16) as f32 / 65536.0].map(|v| v / (0.5 * size));
        let a = [b(h1, 2) - 0.4987, b(h1, 3) - 0.5];
        let l = a[0].hypot(a[1]);
        let a = [a[0] / l, a[1] / l];
        let v = [r[0] * a[0] + r[1] * a[1], (r[1] * a[0] - r[0] * a[1]) / (0.55 + 0.40 * b(h, 0))];
        let rr = v[0] * v[0] + v[1] * v[1];
        if rr >= 1.0 { continue; }
        let (h3, h4) = (mix(h ^ 0x85EB_CA6B), mix(h ^ 0x1B56_C4E9));
        let dome = (1.0 - rr).sqrt();
        let mut cut = 0.80 + 0.5 * ((b(h3, 0) - 0.5) * v[0] + (b(h3, 1) - 0.5) * v[1]);
        for n in 0..5u32 {
            let az = 1.2566 * (n as f32 + 0.8 * b(mix(h3.wrapping_add(n)), 0));
            let q = mix(h4.wrapping_add(n));
            let face = 0.30 + (0.9 + 1.5 * b(q, 1)) * (0.58 + 0.30 * b(q, 2) - v[0] * az.cos() - v[1] * az.sin());
            let j = sat(0.5 + (cut - face) / 0.36);
            cut = cut + (face - cut) * j - 0.18 * j * (1.0 - j);
        }
        let mut sh = cut.min(dome * 1.15);
        sh += (dome * 0.92 - sh) * round;
        if k >= 5 {
            let q = [p[0] + (h1 & 8191) as i32, p[1] + (h1 & 8191) as i32];
            sh += 0.12 * noise(q, k - 2, h2) + 0.03 * noise(q, k - 4, h2);
        }
        sh -= 1.3 * (1.0 - sat((occ - u(h)) * 7.0 / if relative { occ } else { 1.0 }));
        let z = bed + d0 * size * hr * (sh - bury * (0.5 + b(h3, 2)));
        if best.is_none_or(|b| z > b.0) { best = Some((z, h | 1)); }
    }
    best
}

/// One place: height (m), and the class (index into the cover table) of the stone on top.
#[derive(Clone, Copy, Debug)]
pub struct Ground { pub h: f32, pub class: Option<usize> }

/// The bed (tilt noise only) and the stones on it; `t` texel in m, `stony` 0 to 1.
pub fn ground(p: [i32; 2], t: f32, stony: f32, worn: f32, rule: &Rule, seed: u32) -> Ground {
    let n = |k: u32, s: u32| noise(p, k, seed ^ s);
    let (n4m, n1m, n50) = (n(13, 0x11), n(11, 0x12), n(10, 0x13));
    let (n25, n12, n6) = (n(9, 0x14) * keep(0.25, t), n(8, 0x15) * keep(0.125, t), n(7, 0x16) * keep(0.0625, t));
    let n3 = n(6, 0x17) * keep(0.03125, t);
    let loose = 1.0 - sat(0.45 + 0.9 * n1m + 0.7 * n50 - 0.5 * 0.39);
    let bed = 0.030 * n4m + 0.020 * n1m + 0.013 * n50 + 0.0085 * n25 + (0.40 + 0.60 * loose) * (0.0090 * n12 + 0.0065 * n6 + 0.0042 * n3);
    let bed = bed.clamp(-0.055, 0.045);
    let lag = stony * sat(0.50 + 1.3 * n4m + 0.9 * n1m + 0.6 * n50 + 0.6 * n25 + 0.5 * stony).max(0.25);
    let mut g = Ground { h: bed, class: None };
    for (i, &c) in rule.cover.iter().enumerate() {
        let k = TOP_K - i as u32;
        let d = (1u32 << k) as f32 * UNIT;
        let (c, kp) = (c * lag, keep(0.7 * d, t));
        if c <= 0.002 || kp <= 0.0 { continue; }
        // the 250 mm class takes a salt of its own, so the stones that were there stay
        let salt = if i == 0 { 0xA0F1 } else { 0xA001 + (i as u32 - 1) * 0x101 };
        if let Some((z, _)) = grains(p, k, seed ^ salt, c * kp, height_ratio(k), worn, 0.30, bed, rule.relative) && z > g.h {
            g.h += (z - g.h) * kp;
            g.class = Some(i);
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: usize = 1024;
    /// Stony colluvium: survey fragments 38 % by volume, `stony` 0.62 in soil_map.py.
    const STONY: f32 = 0.62;

    fn patch(rule: &Rule, seed: u32, step: i32) -> Vec<Ground> {
        (0..N * N).map(|c| ground([(c % N) as i32 * step - 40_000, (c / N) as i32 * step + 90_000], step as f32 * UNIT, STONY, 0.2, rule, seed)).collect()
    }
    /// RMS per octave as in landforms/site.rs `stats::octaves`; entry k: wavelengths 2^k 1.6 to 3.1 cm.
    fn octaves(h: &[f32]) -> Vec<f32> {
        let (mut a, mut m, mut out) = (h.to_vec(), N, vec![]);
        while m >= 4 {
            let k = m / 2;
            let c: Vec<f32> = (0..k * k).map(|c| { let (x, y) = (c % k * 2, c / k * 2); (a[y * m + x] + a[y * m + x + 1] + a[(y + 1) * m + x] + a[(y + 1) * m + x + 1]) / 4.0 }).collect();
            let e: f64 = (0..m * m).map(|i| f64::from(a[i] - c[i / m / 2 * k + i % m / 2]).powi(2)).sum();
            out.push((e / (m * m) as f64).sqrt() as f32);
            (a, m) = (c, k);
        }
        out
    }
    struct Seen { share: [f32; 7], rms: Vec<f32>, mean: f32, top: f32 }
    /// Cover in % by class, RMS per octave in mm, mean height in mm, highest point in m.
    fn see(rule: &Rule, step: i32, seeds: u32) -> Seen {
        let runs: Vec<Seen> = std::thread::scope(|sc| {
            let j: Vec<_> = (0..seeds).map(|s| sc.spawn(move || {
                let g = patch(rule, 0x1234_5678 ^ mix(s + 1), step);
                let h: Vec<f32> = g.iter().map(|q| q.h).collect();
                let mut share = [0f32; 7];
                for q in &g { if let Some(i) = q.class { share[i] += 100.0 / (N * N) as f32; } }
                Seen { share, rms: octaves(&h).iter().map(|v| v * v).collect(), mean: (h.iter().map(|&h| f64::from(h)).sum::<f64>() / (N * N) as f64) as f32 * 1000.0, top: h.iter().copied().fold(0.0, f32::max) }
            })).collect();
            j.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let n = seeds as f32;
        Seen {
            share: std::array::from_fn(|i| runs.iter().map(|r| r.share[i]).sum::<f32>() / n),
            rms: (0..9).map(|k| (runs.iter().map(|r| r.rms[k]).sum::<f32>() / n).sqrt() * 1000.0).collect(),
            mean: runs.iter().map(|r| r.mean).sum::<f32>() / n,
            top: runs.iter().map(|r| r.top).fold(0.0, f32::max),
        }
    }

    #[test]
    fn print_both() {
        for (n, r) in [("bed", &Rule { cover: [0.0; 7], relative: true }), ("old", &OLD), ("old, relative", &Rule { relative: true, ..OLD }), ("new", &NEW)] {
            let (s, f) = (see(r, 16, 4), see(r, 2, 4));
            println!("{n}: cover % 250..4 mm {:.1?} / fine {:.1?} sum {:.1}; rms mm from 1.6-3.1 cm up {:.2?}; mean {:.1} mm top {:.3} m", s.share, f.share, f.share.iter().sum::<f32>(), s.rms, s.mean, s.top);
        }
    }
}
