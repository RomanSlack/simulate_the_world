//! Floodplains and low river terraces: old bends with their scroll bars, filled channels and levees,
//! and terrace risers rounded by age. Sources and measurements: docs/research/landforms/rivers.md.
//!
//! The live channel, its banks and its wet oxbows belong to ADR 0114 (`water-rivers::planform`,
//! `wetland`). This file draws only the dry, older loops of the same river: same width, published
//! bend radius. Where the wet field is at hand, [`raw_by_river`] lays the ridges along the live bank.
#![allow(clippy::approx_constant, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::type_complexity)]
#![allow(dead_code)]

use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 15 * 256;
/// Bankfull width, m: 2 x `planform::HALF_WIDTH`.
const WIDTH: f32 = 22.0;
/// Level whose cells (256 to 300 m) each hold [`LOBES`] old bends.
const BEND: u32 = 15;
const LOBES: u32 = 3;
/// No bend reaches farther than this from its root, m: less than one [`BEND`] cell.
const REACH: f32 = 230.0;
/// Soil creep since the oldest loops, kappa x t in m2: measured on the Bear River, 0.4 to 5.
const KT_OLD: f32 = 5.0;
/// Crest to swale of a fresh scroll, m.
const SCROLL: f32 = 0.26;
/// Terrace risers: height of one step, m (estimate: taller ones are in the survey).
const RISER: f32 = 1.5;
/// Wavelength of which the coarse page holds half the power, m (`held.rs` of band-30-10): level 19.
const HALF: f32 = 80.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Share of a wave that the page below does not hold yet (twin of `held::lacks`).
fn lacks(wave: f32) -> f32 { let r = wave / HALF; 1.0 / (1.0 + (r * r) * (r * r)).sqrt() }

/// Two values of gradient noise, about -1 to 1, on the cells of `level`.
fn noise(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> [f32; 2] {
    let ((ci, cj), [u, v]) = (s.cell(level), s.uv(level));
    let q = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let mut o = [0.0; 2];
    for k in 0..4u32 {
        let (a, b) = (k & 1, k >> 1);
        let h = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + stream);
        let (x, y) = (u - a as f32, v - b as f32);
        let w = q(1.0 - x.abs()) * q(1.0 - y.abs());
        for c in 0..2 { o[c] += 1.6 * w * (x * (2.0 * unit(h[2 * c]) - 1.0) + y * (2.0 * unit(h[2 * c + 1]) - 1.0)); }
    }
    o
}

/// Ridges and swales, mean about 0, along `r` metres of growth with one ridge per `wave`.
fn scrolls(r: f32, wave: f32, key: [u32; 4]) -> f32 {
    let x = r / wave;
    let n = x.floor();
    let tall = 0.35 + 0.65 * unit(hash(key, 0, 0, n as i32 as u32, 0, STREAM + 9)[0]);
    let s = (std::f32::consts::PI * (x - n)).sin();
    tall * s * s - 0.34
}

/// One old bend. Its bank lines are the circles |d - k r dir| = r: they share a root at the neck and
/// spread toward the apex, as a bend that grows and moves outward leaves them.
struct Bend { over: u32, cover: f32, h: f32, levee: f32 }

fn bend(d: [f32; 2], a: [u32; 4], b: [u32; 4], broken: f32) -> Option<Bend> {
    let d2 = d[0] * d[0] + d[1] * d[1];
    if d2 > REACH * REACH { return None; }
    let k = 0.45 + 0.2 * unit(a[2]);
    // Radius of the bend 1.6 to 4.6 widths, most of them 2 to 3 (Williams 1986).
    let radius = WIDTH * (1.6 + 3.0 * unit(b[0]) * unit(b[1]));
    // Bends point across the valley, to either side, up to 60 degrees off.
    let t = 2.1 * (unit(a[3]) - 0.5) + if a[3] & 1 == 0 { 0.0 } else { std::f32::consts::PI };
    let along = d[0] * t.cos() + d[1] * t.sin();
    let r = ((k * k * along * along + (1.0 - k * k) * d2).sqrt() - k * along).max(0.0) / (1.0 - k * k);
    // Cosine of the angle from the apex, seen from the middle of the circle, and metres per unit of r.
    let turn = if r > 0.5 { ((along + k * r) / r - 2.0 * k).clamp(-1.0, 1.0) } else { 0.0 };
    let _ = turn;
    let face = if r > 0.5 { ((along - k * r) / r).clamp(-1.0, 1.0) } else { 0.0 };
    let q = (r - radius) * (1.0 + k * face);
    // The younger bend lies over the older one, and creep has had less time to smooth it.
    let age = 1.0 - unit(b[2]);
    let kt = KT_OLD * age;
    let w = WIDTH * (1.0 - 0.3 * age);
    let wave = WIDTH * (0.28 + 0.24 * unit(b[3]));
    let depth = (0.3 + 0.5 * unit(b[1].rotate_left(16))) * (1.0 - 0.6 * age) * lacks(2.0 * w);
    // Both limbs silt up toward the neck.
    let open = smooth(-0.9, -0.3, face);
    let far = 1.0 - smooth(0.75 * REACH, REACH, d2.sqrt());
    let g = std::f32::consts::TAU / (wave * (1.0 + 0.5 * k));
    let ridge = SCROLL * lacks(wave * 1.5) * (-kt * g * g).exp() * (0.75 + 0.9 * broken).clamp(0.2, 1.4) * smooth(0.0, 12.0, r);
    let levee = 0.35 * depth;
    let bar = if q < 4.0 { ridge * scrolls(r, wave, b) * (1.0 - smooth(-4.0, 4.0, q)) } else { 0.0 };
    Some(Bend {
        over: b[2],
        cover: open * far * (1.0 - smooth(0.62 * w, w, q)),
        h: bar + levee * (q.min(0.0) / 12.0).exp() - (depth + levee) * smooth(0.0, 0.38 * w, q),
        levee: open * far * levee * (-(q - w).max(0.0) / 12.0).exp(),
    })
}

/// The dry floodplain: younger bends over older ones, and small hummocks.
fn plain(s: &Site, seed: [u32; 4]) -> f32 {
    let (n17, n19) = (noise(s, seed, 17, 1), noise(s, seed, 19, 2));
    let shift = [13.0 * n17[0] + 3.0 * n19[0], 13.0 * n17[1] + 3.0 * n19[1]];
    let mut found: [Option<Bend>; 9 * LOBES as usize] = [const { None }; 9 * LOBES as usize];
    let mut n = 0;
    for (ci, cj) in s.around(BEND) {
        let c = s.from_cell(BEND, ci, cj);
        for l in 0..LOBES {
            let a = hash(seed, s.face, BEND, ci, cj, STREAM + 16 + 2 * l);
            let m = |k: usize| 7.6 * ((unit(a[0]) - 0.5) * s.metric[0][k] + (unit(a[1]) - 0.5) * s.metric[1][k]);
            let d = [c[0] - m(0) + shift[0], c[1] - m(1) + shift[1]];
            if d[0] * d[0] + d[1] * d[1] > REACH * REACH { continue; }
            let b = hash(seed, s.face, BEND, ci, cj, STREAM + 17 + 2 * l);
            found[n] = bend(d, a, b, n19[1]);
            n += 1;
        }
    }
    let found = &found[..n];
    let mut h = 0.0;
    for b in found.iter().flatten() {
        let mut seen = 1.0;
        for o in found.iter().flatten() { if o.over > b.over { seen *= 1.0 - o.cover; } }
        h += seen * (b.h * b.cover + b.levee * (1.0 - b.cover));
    }
    h + 0.055 * noise(s, seed, 21, 3)[0] + 0.05 * noise(s, seed, 22, 4)[0]
}

/// Error function to 5e-4 (Abramowitz and Stegun 7.1.27).
fn erf(x: f32) -> f32 {
    let a = x.abs();
    let p = 1.0 + a * (0.278393 + a * (0.230389 + a * (0.000972 + a * 0.078108)));
    (1.0 - 1.0 / (p * p * p * p)).copysign(x)
}

/// Creep since a riser at this height over the river was cut, m2: 1.1 m2 per thousand years (Hanks 1984)
/// times an age that grows with height (estimate), at most that of the Bonneville shore.
fn riser_kt(step: f32) -> f32 { (3.0 + 3.0 * step).min(16.0) }

/// What the riser flight adds to an even slope: treads flatter, risers steeper, nothing at mid-tread.
fn risers(s: &Site) -> f32 {
    let slope = s.slope();
    let on = smooth(0.03, 0.06, slope) * (1.0 - smooth(0.2, 0.3, slope)) * smooth(1.0, 2.0, s.above_channel) * (1.0 - smooth(14.0, 20.0, s.above_channel));
    if on <= 0.0 { return 0.0; }
    let step = (s.above_channel / RISER).floor();
    let x = (s.above_channel - (step + 0.5) * RISER) / slope;
    let half = 0.5 * RISER / slope;
    let e = 2.0 * riser_kt(step).sqrt();
    // A profile that reaches the middle of both treads, so steps of any age join.
    let steep = 0.5 * RISER * erf(x / e) / erf(half / e);
    on * lacks(4.0 * e) * (steep - slope * x)
}

/// 1 on level ground, 0 where it is too steep for a floodplain.
fn level(s: &Site) -> f32 { 1.0 - smooth(0.02, 0.06, s.slope()) }

/// Height before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let l = level(s);
    (if l > 0.0 { l * plain(s, seed) } else { 0.0 }) + risers(s)
}

/// How much of the ground here is floodplain or low terrace.
pub fn weight(s: &Site) -> f32 {
    let g = match s.ground { Ground::Alluvium => 1.0, Ground::LakeBeds => 0.35, _ => 0.0 };
    let low = 1.0 - smooth(5.0, 12.0, s.above_channel);
    let terrace = 1.0 - smooth(14.0, 20.0, s.above_channel);
    g * (1.0 - s.rock) * (level(s) * low).max(smooth(0.03, 0.06, s.slope()) * (1.0 - smooth(0.2, 0.3, s.slope())) * terrace)
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

/// The live river at this place, straight from `wetland::field::Wet` (same names and signs).
#[derive(Clone, Copy, Debug)]
pub struct River { pub sd: f32, pub run: f32, pub still: f32 }

/// [`raw`] beside the live river of ADR 0114: its newest scrolls follow the inner bank, a levee stands
/// on the outer one, and nothing is added to the bank, the channel or a wet oxbow.
pub fn raw_by_river(s: &Site, river: River, seed: [u32; 4]) -> f32 {
    let inner = smooth(13.0, 24.0, river.run);
    let cover = inner * (1.0 - smooth(45.0, 75.0, river.sd));
    let n = noise(s, seed, 19, 2);
    let bar = SCROLL * lacks(0.5 * WIDTH) * (0.75 + 0.9 * n[1]).clamp(0.2, 1.4) * scrolls(river.sd + 2.0 * n[0], 0.5 * WIDTH, seed);
    let levee = 0.25 * (1.0 - inner) * (-river.sd.max(0.0) / 18.0).exp();
    let dry = smooth(0.0, 10.0, river.sd) * smooth(0.0, 8.0, river.still);
    dry * (raw(s, seed) * (1.0 - cover) + level(s) * (bar * cover + levee))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    fn at(x: f64, y: f64) -> Site { Site { above_channel: 2.0, ..Site::flat(x, y, [0.0006, 0.0008], Ground::Alluvium) } }
    fn grid(x0: f64, y0: f64, n: usize, f: impl Fn(f64, f64) -> f32) -> Vec<f32> {
        (0..n * n).map(|c| f(x0 + (c % n) as f64 + 0.5, y0 + (c / n) as f64 + 0.5)).collect()
    }
    /// Takes out the bilinear surface through the 32 m block means, as the lidar script did.
    fn residual(h: &[f32], n: usize) -> Vec<f32> {
        let k = n / 32;
        let mut m = vec![0.0f32; k * k];
        for c in 0..n * n { m[c / n / 32 * k + c % n / 32] += h[c] / 1024.0; }
        let g = |i: i32, j: i32| {
            // Odd reflection past the rim, as np.pad(mode="reflect", reflect_type="odd").
            let f = |v: i32| -> (usize, Option<usize>) { let e = k as i32 - 1;
                if v < 0 { (0, Some((-v) as usize)) } else if v > e { (e as usize, Some((2 * e - v) as usize)) } else { (v as usize, None) } };
            let row = |j: usize| match f(i) { (a, None) => m[j * k + a], (a, Some(b)) => 2.0 * m[j * k + a] - m[j * k + b] };
            match f(j) { (a, None) => row(a), (a, Some(b)) => 2.0 * row(a) - row(b) }
        };
        (0..n * n).map(|c| {
            let (x, y) = (((c % n) as f32 + 0.5) / 32.0 - 0.5, ((c / n) as f32 + 0.5) / 32.0 - 0.5);
            let (i, j) = (x.floor(), y.floor());
            let (u, v, i, j) = (x - i, y - j, i as i32, j as i32);
            h[c] - ((g(i, j) * (1.0 - u) + g(i + 1, j) * u) * (1.0 - v) + (g(i, j + 1) * (1.0 - u) + g(i + 1, j + 1) * u) * v)
        }).collect()
    }
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); 0.5 * (v[(v.len() - 1) / 2] + v[v.len() / 2]) }

    #[test]
    fn mean_is_kept_edges_join_bits_repeat() {
        for c in 0..12 {
            let f = |x: f64, y: f64| relief(&at(f64::from(c) * 320.0 + x, 96.0 + y), SEED).dh;
            let m: f32 = (0..1024).map(|k| f(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5)).sum::<f32>() / 1024.0;
            assert!(m.abs() < 0.01, "cell {c}: mean {m}");
            assert!((f(31.999, 9.0) - f(32.001, 9.0)).abs() < 0.002);
            assert_eq!(f(3.0, 5.0).to_bits(), f(3.0, 5.0).to_bits());
        }
    }
    #[test]
    fn no_steps() {
        // Over 900 m, so across cells of every level: 5 cm along the ground never climb more than 35 degrees.
        for l in 0..4 { let mut last = f32::NAN; for k in 0..18_000 {
            let h = raw(&at(f64::from(k) * 0.05 + 7.0, f64::from(l) * 777.0 + f64::from(k) * 0.013), SEED);
            assert!(last.is_nan() || (h - last).abs() < 0.036, "line {l}, {} m: {last} to {h}", f64::from(k) * 0.05);
            last = h;
        } }
    }
    /// Bear River, Utah (USGS 3DEP 1 m, UT_Northern_QL2_2018), km square 495/4596, which the split rule
    /// calls test: slope quantiles in degrees and octaves in m of the residual. (E, N, size).
    const TEST: [((u32, u32, u32), [f32; 6], [f32; 5]); 7] = [
        ((495850, 4596815, 64), [0.61, 1.04, 1.75, 2.73, 3.88, 5.87], [0.025, 0.035, 0.040, 0.050, 0.042]),
        ((495800, 4596600, 96), [0.58, 0.99, 1.70, 2.74, 4.17, 8.22], [0.029, 0.046, 0.055, 0.068, 0.073]),
        ((495446, 4596850, 64), [0.55, 0.97, 1.68, 2.62, 3.88, 7.41], [0.026, 0.039, 0.061, 0.059, 0.051]),
        ((495590, 4596610, 96), [0.52, 0.87, 1.45, 2.29, 3.36, 6.16], [0.021, 0.036, 0.060, 0.082, 0.093]),
        ((495235, 4596625, 64), [0.51, 0.87, 1.48, 2.40, 3.76, 6.99], [0.026, 0.040, 0.052, 0.057, 0.044]),
        ((495610, 4596940, 96), [0.55, 0.92, 1.47, 2.19, 3.22, 6.52], [0.022, 0.032, 0.049, 0.077, 0.084]),
        ((495120, 4596900, 96), [0.26, 0.46, 0.73, 1.16, 1.88, 7.40], [0.017, 0.022, 0.028, 0.033, 0.036]),
    ];
    /// Margin 1.5, set before the first run: single lidar windows differ that much from their own median.
    #[test]
    fn like_the_bear_river() {
        let w: Vec<([f32; 6], Vec<f32>)> = (0..30).map(|k| {
            let h = residual(&grid(f64::from(k % 6) * 416.0, f64::from(k / 6) * 416.0, 96, |x, y| relief(&at(x, y), SEED).dh), 96);
            (stats::slopes(&h, 96, 1.0), stats::octaves(&h, 96))
        }).collect();
        let mut bad = vec![];
        for q in 0..6 {
            let (a, b) = (median(w.iter().map(|v| v.0[q]).collect()), median(TEST.iter().map(|t| t.1[q]).collect()));
            println!("slope q{q}: ours {a:.2} lidar {b:.2} ratio {:.2}", a / b);
            if !(1.0 / 1.5..1.5).contains(&(a / b)) { bad.push(format!("slope {q}: {:.2}", a / b)); }
        }
        for o in 0..5 {
            let (a, b) = (median(w.iter().map(|v| v.1[o]).collect()), median(TEST.iter().map(|t| t.2[o]).collect()));
            println!("octave {} m: ours {a:.4} lidar {b:.4} ratio {:.2}", 1 << o, a / b);
            if !(1.0 / 1.5..1.5).contains(&(a / b)) { bad.push(format!("octave {o}: {:.2}", a / b)); }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
    #[test]
    fn risers_have_the_angle_of_their_age() {
        // Along a 5 degree slope: the steepest place of step k against H / (2 sqrt(pi kt)) plus nothing else.
        let g = 0.0875f32;
        let z = |x: f32| { let mut s = at(0.0, 0.0); s.grad = [g, 0.0]; s.above_channel = 3.0 + g * x; s.above_channel + risers(&s) };
        for step in [2.0f32, 4.0, 6.0] {
            let x = ((step + 0.5) * RISER - 3.0) / g;
            let got = (z(x + 0.1) - z(x - 0.1)) / 0.2;
            let e = 2.0 * riser_kt(step).sqrt();
            let want = RISER / (std::f32::consts::PI.sqrt() * e) / erf(0.5 * RISER / g / e);
            assert!((got - want).abs() < 0.02, "step {step}: {got} for {want}");
            assert!((z(x + 0.5 * RISER / g) - (step + 1.0) * RISER).abs() < 1e-3);
        }
    }
    #[test]
    fn quiet_in_the_water_and_off_the_plain() {
        let s = at(500.0, 500.0);
        for (sd, still) in [(-3.0, 50.0), (0.0, 50.0), (20.0, -1.0)] { assert_eq!(raw_by_river(&s, River { sd, run: 30.0, still }, SEED), 0.0); }
        assert_eq!(weight(&Site { ground: Ground::Quartzite, ..s }), 0.0);
        assert_eq!(weight(&Site { grad: [0.4, 0.0], ..s }), 0.0);
        assert_eq!(weight(&s), 1.0);
    }
    /// `DUMP=file`: 512 x 512 m at 1 m of raw, then of relief, f32, for the hillshade and the cell means.
    #[test]
    fn dump() {
        let Ok(p) = std::env::var("DUMP") else { return };
        let t = std::time::Instant::now();
        let mut h = grid(0.0, 0.0, 512, |x, y| raw(&at(x, y), SEED));
        println!("{} ns per raw call", t.elapsed().as_nanos() / (512 * 512));
        h.extend(grid(0.0, 0.0, 512, |x, y| relief(&at(x, y), SEED).dh));
        std::fs::write(p, h.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
}
