//! End-to-end landform test, step 2: builds the ground from 30 m heights, as form-sum's pages would.
//!   e2e DATA_DIR
//! `blend` and `take_means_out` are copies of `landforms/mod.rs` (form-sum); run.sh says so when they differ.
//! Writes, per window, level-23 heights: coarse alone | today's noise octaves | landforms with the noise
//! where no landform is | landforms on top of all the noise.
#![allow(dead_code)]
mod site;
mod fields;
mod gens;
use fields::{Source, Tiles};
use gens::ALL;
use site::Site;
use stw_procgen_core::{noise::{gnoise_ref, octave_seed}, seed::LayerSeed};

type Raw = fn(&Site, [u32; 4]) -> f32;
type Weight = fn(&Site) -> f32;
struct Generator { name: &'static str, raw: Raw, weight: Weight }

struct Grid { i0: i64, j0: i64, ni: usize, nj: usize, h: Vec<f32> }
impl Grid {
    fn at(&self, i: i64, j: i64) -> f32 { self.h[(j - self.j0) as usize * self.ni + (i - self.i0) as usize] }
}
impl Source for Grid {
    fn heights(&self, _: u8, i0: i64, j0: i64, n: usize) -> Vec<f32> {
        let n = n as i64;
        assert!(i0 >= self.i0 && j0 >= self.j0 && i0 + n <= self.i0 + self.ni as i64 && j0 + n <= self.j0 + self.nj as i64, "raster too small");
        (0..n * n).map(|k| self.at(i0 + k % n, j0 + k / n)).collect()
    }
    fn rock(&self, _: u8, _: u32, _: u32) -> Option<(f32, u8)> { None } // as terrain-landforms
}

// ---- height.rs of the engine: Catmull-Rom of the page and its octaves
fn cr(t: f64) -> ([f64; 4], [f64; 4]) {
    let (t2, t3) = (t * t, t * t * t);
    ([0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2)],
     [0.5 * (-3.0 * t2 + 4.0 * t - 1.0), 0.5 * (9.0 * t2 - 10.0 * t), 0.5 * (-9.0 * t2 + 8.0 * t + 1.0), 0.5 * (3.0 * t2 - 2.0 * t)])
}
/// Plain height and the octaves for vertex level 23 on a level-19 page.
fn eval(g: &Grid, ls: &LayerSeed, finest: f64, i: u32, j: u32) -> (f64, f64) {
    let one = 8192.0;
    let (x, y) = (f64::from(i) / one - 0.5, f64::from(j) / one - 0.5);
    let ((wx, dx), (wy, dy)) = (cr(x.fract()), cr(y.fract()));
    let (mut h, mut gx, mut gy) = (0.0, 0.0, 0.0);
    for b in 0..4 { for a in 0..4 {
        let q = f64::from(g.at(x as i64 - 1 + a as i64, y as i64 - 1 + b as i64));
        h += wx[a] * wy[b] * q; gx += dx[a] * wy[b] * q; gy += wx[a] * dy[b] * q;
    } }
    let f = (gx.hypot(gy) / (finest * one) / 0.7).clamp(0.1, 1.0);
    let mut n = 0.0;
    for w in 10..=13u32 {
        let lam = finest * f64::from(w).exp2();
        n += f * 0.047 * (lam.min(256.0) / 1.41).powf(1.07) / 0.305 * gnoise_ref(4, i, j, [0.0; 2], w, octave_seed(ls, w, 0)).v;
    }
    (h, n)
}

// ---- landforms/mod.rs
const SUB: usize = 32;
const RIM: usize = 2;
// COPY blend
pub fn blend(gens: &[&Generator], s: &Site, seed: [u32; 4]) -> (f32, f32) {
    let (mut h, mut sum) = (0.0, 0.0);
    for g in gens {
        let w = (g.weight)(s);
        if w > 0.0 {
            h += w * (g.raw)(s, seed);
            sum += w;
        }
    }
    (h / sum.max(1.0) * s.face_fade(), sum.min(1.0))
}
/// Trials of another blend (E2E_BLEND), named by lead 6: A keeps the strength of reliefs that have nothing to do
/// with each other (divides by the root of the sum of squares); B lets the strongest form lead (w^4, then A);
/// D is A with the noise kept where even the strongest weight leaves room. C is today's rule on E2E_GENS.
fn trial(mode: char, gens: &[&Generator], s: &Site, seed: [u32; 4]) -> (f32, f32) {
    if mode == 'C' || mode == '0' { return blend(gens, s, seed); }
    let (mut h, mut sum, mut two, mut top) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for g in gens {
        let w0 = (g.weight)(s);
        if w0 > 0.0 {
            let w = if mode == 'B' { w0.powi(4) } else { w0 };
            h += w * (g.raw)(s, seed); sum += w0; two += w * w; top = top.max(w0);
        }
    }
    (h / two.sqrt().max(1.0) * s.face_fade(), if mode == 'D' { top.min(1.0) } else { sum.min(1.0) })
}
// COPY take_means_out (without rayon)
fn take_means_out(h: &mut [f32], cells: usize) {
    const STEPS: usize = 8;
    let side = cells * SUB;
    let mean: Vec<f32> = (0..cells * cells).map(|c| {
        let row = |y: usize| (c / cells * SUB + y) * side + c % cells * SUB;
        (0..SUB).flat_map(|y| h[row(y)..row(y) + SUB].iter()).sum::<f32>() / (SUB * SUB) as f32
    }).collect();
    let rim = |c: usize| [c % cells, c / cells].iter().any(|&x| x < RIM || x >= cells - RIM);
    let mut k = vec![0.0; cells * cells];
    for step in 0..STEPS {
        let weight = 9.0 / (5.0 + 4.0 * (std::f32::consts::PI * (step as f32 + 0.5) / STEPS as f32).cos());
        let old = k.clone();
        for c in (0..cells * cells).filter(|&c| !rim(c)) {
            let line = |c: usize| (old[c - 1] + 4.0 * old[c] + old[c + 1]) / 6.0;
            k[c] += weight * (mean[c] - (line(c - cells) + 4.0 * line(c) + line(c + cells)) / 6.0);
        }
    }
    h.chunks_mut(side).enumerate().for_each(|(y, h)| {
        let w = |x: usize| {
            let t = ((x % SUB) as f32 + 0.5) / SUB as f32;
            [0.5 * (1.0 - t) * (1.0 - t), 0.5 + t * (1.0 - t), 0.5 * t * t]
        };
        let (cy, wy) = (y / SUB, w(y));
        if cy == 0 || cy == cells - 1 { return; }
        for (x, h) in h.iter_mut().enumerate() {
            let (cx, wx) = (x / SUB, w(x));
            if cx == 0 || cx == cells - 1 { continue; }
            for b in 0..3 { for a in 0..3 { *h -= wy[b] * wx[a] * k[(cy + b - 1) * cells + cx + a - 1]; } }
        }
    });
}
// END COPY

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(format!("{}/windows.txt", a[1])).unwrap();
    let v: Vec<i64> = text.split_whitespace().map(|x| x.parse().unwrap()).collect();
    let read = |s: &str| Grid { i0: v[0], j0: v[1], ni: v[2] as usize, nj: v[3] as usize,
        h: std::fs::read(format!("{}/start{s}.f32", a[1])).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect() };
    let mut starts = ["A", "B"].map(|s| (s, read(s), Tiles::default()));
    let ls = LayerSeed::new(0x5354_575f_4e50_3031, 9, 1, 3); // height.rs: WORLD_SEED, LAYER_ID
    let gens: Vec<Generator> = ALL.iter().filter(|g| std::env::var("E2E_GENS").map_or(true, |v| v.split(',').any(|n| n == g.0))).map(|&(name, raw, weight)| Generator { name, raw, weight }).collect();
    let refs: Vec<&Generator> = gens.iter().collect();
    // window plus margin; the outermost RIM cells get no relief, the score does not read them
    let cells = v[4] as usize + 2 * v[5] as usize;
    // places per level-23 cell: form-sum takes 4 (2 x 2); 1 (the middle) is the quick mode
    let quick = std::env::var("E2E_QUICK").is_ok();
    let mode = std::env::var("E2E_BLEND").map_or('0', |v| v.chars().next().unwrap());
    let (many, first, step) = if quick { (1u32, 256u32, 0u32) } else { (4, 128, 256) };
    let side = cells * SUB;
    let mut files = starts.each_ref().map(|s| std::fs::File::create(format!("{}/out{}{}.f32", a[1], s.0, if quick { "q" } else { "" })).unwrap());
    for (k, w) in v[6..].chunks(2).enumerate() { for ((start, g, tiles), out) in starts.iter_mut().zip(&mut files) {
        let g = &*g;
        let (ci, cj) = (w[0] - v[5], w[1] - v[5]);
        let fields = tiles.window(g, 4, ci * 2, cj * 2, cells * 2);
        let (i0, j0) = ((ci as u32) << 14, (cj as u32) << 14);
        let mid = fields.site(i0 + (cells as u32 / 2 << 14), j0 + (cells as u32 / 2 << 14));
        let finest = f64::from((mid.metric[0][0].hypot(mid.metric[0][1]) * mid.metric[1][0].hypot(mid.metric[1][1])).sqrt()) / 16384.0;
        let t0 = std::time::Instant::now();
        // [height, share, per generator: weight, sum of (w raw)^2]
        let rows = |y0: usize| {
            let (mut h, mut share, mut each) = (vec![], vec![], vec![[0.0f64; 2]; gens.len()]);
            for y in (y0..side).step_by(2) { for x in 0..side {
                let (mut a, mut b) = (0.0, 0.0);
                let rim = |c: usize| c < RIM * SUB || c >= side - RIM * SUB;
                for q in 0..if rim(x) || rim(y) { 0 } else { many } {
                    let (i, j) = (i0 + x as u32 * 512 + first + (q & 1) * step, j0 + y as u32 * 512 + first + (q >> 1) * step);
                    let s = fields.site(i, j);
                    let (kinds, n) = fields.grounds(i, j);
                    for &(ground, part) in &kinds[..n] {
                        let s = Site { ground, ..s };
                        let (v, w) = trial(mode, &refs, &s, ls.state);
                        a += v * part / many as f32; b += w * part / many as f32;
                        if q == 0 && x % 8 == 0 && y / 2 % 4 == 0 { for (e, g) in each.iter_mut().zip(&gens) {
                            let w = (g.weight)(&s);
                            if w > 0.0 { let r = f64::from(w * (g.raw)(&s, ls.state)); e[0] += f64::from(w * part); e[1] += r * r * f64::from(part); }
                        } }
                    }
                }
                h.push(a); share.push(b);
            } }
            (h, share, each)
        };
        let (p, q) = std::thread::scope(|s| { let t = s.spawn(|| rows(1)); (rows(0), t.join().unwrap()) });
        let (mut h, mut share) = (vec![0.0f32; side * side], vec![0.0f32; side * side]);
        for (o, r) in [(0, &p), (1, &q)] { for y in 0..side / 2 {
            h[(2 * y + o) * side..][..side].copy_from_slice(&r.0[y * side..][..side]);
            share[(2 * y + o) * side..][..side].copy_from_slice(&r.1[y * side..][..side]);
        } }
        assert!(h.iter().all(|v| v.is_finite()), "window {k}: not a number");
        take_means_out(&mut h, cells);
        let n = 2.0 * ((side - 2 * RIM * SUB) / 8).pow(2) as f64; // two threads
        let who: Vec<String> = gens.iter().zip(p.2.iter().zip(&q.2)).filter(|(_, (a, b))| a[0] + b[0] > 0.002 * n)
            .map(|(g, (a, b))| format!("{} {:.2}/{:.2}", g.name, (a[0] + b[0]) / n, ((a[1] + b[1]) / n).sqrt())).collect();
        println!("window {k} start {}: share with a landform {:.2}, {:.1} s; weight / rms of w raw, m: {}", start, share.iter().sum::<f32>() / (side - 2 * RIM * SUB).pow(2) as f32, t0.elapsed().as_secs_f32(), who.join(", "));
        let mut four: [Vec<f32>; 4] = Default::default();
        for y in 0..side { for x in 0..side {
            let (z, n) = eval(g, &ls, finest, i0 + x as u32 * 512 + 256, j0 + y as u32 * 512 + 256);
            let c = y * side + x;
            let d = f64::from(h[c]);
            for (o, v) in four.iter_mut().zip([z, z + n, z + n * f64::from(1.0 - share[c]) + d, z + n + d]) { o.push(v as f32); }
        } }
        let bytes: Vec<u8> = four.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::io::Write::write_all(out, &bytes).unwrap(); // kept window by window
    } }
}
