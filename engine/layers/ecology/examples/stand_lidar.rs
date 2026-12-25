//! Stands against lidar on real ground: `tools/stand_lidar.py export DIR`, then
//! `cargo run --release --example stand_lidar -- DIR`. Prints the statistics of the lidar's tree
//! tops, of the rule trees-conifer's map.rs had at 1cb062b3 (its landform terms on the lidar
//! ground; no rock field), and of `stand`, and writes a map of each as DIR/<tile>-<name>.ppm.

use stw_ecology::stand::pattern::*;
use stw_ecology::stand::*;
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3, octave_seed3};
use stw_procgen_core::{LayerSeed, rand01};

const M: usize = 1056;
const N: usize = 240;
const CELL: f32 = 4.4;
const I0: u32 = 16 * 60_000;
const J0: u32 = 16 * 70_000;

struct Tile {
    canopy: Vec<f32>,
    ground: Vec<f32>,
    /// Share of canopy over 3 m per 35 m block.
    cover: Vec<f32>,
}

impl Tile {
    fn load(path: &str) -> Tile {
        let b = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let f: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let (h, w) = (f[0].to_bits() as usize, f[1].to_bits() as usize);
        let crop = |a: &[f32]| (0..M).flat_map(|y| a[y * w..y * w + M].to_vec()).collect::<Vec<f32>>();
        let canopy = crop(&f[2..2 + w * h]);
        let mut cover = vec![0.0; 900];
        for (k, _) in canopy.iter().enumerate().filter(|(_, v)| **v >= 3.0) {
            cover[block((k % M) as f32) + 30 * block((k / M) as f32)] += 1.0 / (35.2 * 35.2);
        }
        Tile { canopy, ground: crop(&f[2 + w * h..]), cover }
    }
    fn cover(&self, x: usize, y: usize) -> f32 {
        self.cover[y / 8 * 30 + x / 8]
    }
    fn ground(&self, x: i64, y: i64) -> f32 {
        let c = |v: i64| ((v.clamp(0, N as i64 - 1) as f32 + 0.5) * CELL) as usize;
        self.ground[c(y) * M + c(x)]
    }
}

fn block(v: f32) -> usize {
    ((v / 35.2) as usize).min(29)
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The tree map's bands before stands (trees-conifer `map.rs` at 1cb062b3): how well a cell suits
/// trees (hollows, ledges, shade, noise) and the cut its cover sets.
fn bands(t: &Tile) -> Vec<[f32; 2]> {
    let ls = LayerSeed::new(0, 27, 1, 5);
    let octaves: Vec<_> = (12..=14).map(|w| (w, octave_seed3(&ls, w, 3))).collect();
    let one = |k: usize| {
        let (x, y) = ((k % N) as i64, (k / N) as i64);
        let cover = t.cover(x as usize, y as usize);
        let g = t.ground(x, y);
        let diff = |r: i64| [(t.ground(x + r, y) - t.ground(x - r, y)) / (2.0 * r as f32 * CELL), (t.ground(x, y + r) - t.ground(x, y - r)) / (2.0 * r as f32 * CELL)];
        let (near, far) = (diff(1), diff(7));
        let deg = |v: [f32; 2]| v[0].hypot(v[1]).atan().to_degrees();
        let cos = 1.0 / (1.0 + far[0] * far[0] + far[1] * far[1]).sqrt();
        let hollow = |r: i64, scale: f32| {
            let v: Vec<f32> = (-r..=r).flat_map(|b| (-r..=r).map(move |a| (a, b))).map(|(a, b)| t.ground(x + a, y + b)).collect();
            ((v.iter().sum::<f32>() / v.len() as f32 - g) * cos / scale).clamp(-1.5, 1.5)
        };
        let ledge = ((deg(far) - deg(near)) / 12.0).clamp(-1.5, 1.5);
        let p = LatticePoint3::from_metres([x as f64 * 4.4 + 1000.0, y as f64 * 4.4 + 3000.0, g as f64]);
        let noise = octaves.iter().map(|(w, s)| gnoise3(&p, *w, s).v).sum::<f32>();
        let suit = (0.8 * hollow(7, 2.5) + 0.7 * hollow(24, 9.0) + 0.35 * hollow(2, 0.5) + 0.45 * ledge + 0.4 * far[1].clamp(-1.0, 1.0) + 0.75 * noise) / 1.35
            - ((deg(near) - 50.0) / 7.0).clamp(0.0, 3.0);
        [suit, (1.0 - 2.0 * (cover / 0.48).min(0.97)).clamp(-0.9999, 0.9999).atanh() / 0.851]
    };
    (0..N * N).map(one).collect()
}

fn before(t: &Tile, bands: &[[f32; 2]]) -> Vec<Pt> {
    let mut out = Vec::new();
    for (k, &[suit, cut]) in bands.iter().enumerate() {
        let (x, y) = (k % N, k / N);
        let h = pcg3d([(I0 + x as u32) ^ 77, (J0 + y as u32) ^ 99, 4]);
        let h2 = pcg3d([h[0] ^ 5, h[1] ^ 6, h[2] ^ 7]);
        if rand01(h[0]) > 0.97 || t.cover(x, y) < 0.01 || rand01(h[2]) >= step(cut - 0.35, cut + 0.35, suit) {
            continue;
        }
        let u = rand01(h2[2]);
        let age = 0.22 + 0.70 * u.powf(1.4) + if u > 0.93 { 0.40 } else { 0.0 };
        let tall = 19.0 * (1.0 - 0.6 * step(2_750.0, 3_250.0, t.ground(x as i64, y as i64)));
        let height = (tall * (0.42 + 0.58 * step(-0.2, 1.5, suit - cut)) * age).clamp(1.8, 28.0);
        out.push(Pt { x: (x as f32 + rand01(h2[0])) * CELL, y: (y as f32 + rand01(h2[1])) * CELL, h: height });
    }
    out
}

/// Stands, with `mix` of the cover gathered into the bands (its mean kept).
fn after(t: &Tile, bands: &[[f32; 2]], mix: f32) -> Vec<Pt> {
    let site = |ci: u32, cj: u32| {
        let (x, y) = (ci.wrapping_sub(I0) as usize, cj.wrapping_sub(J0) as usize);
        if x >= N || y >= N {
            return Site::default();
        }
        let cover = t.cover(x, y);
        let [suit, cut] = bands[y * N + x];
        let banded = cover / (cover / 0.48).clamp(1e-3, 0.97) * step(cut - 0.35, cut + 0.35, suit);
        let height_m = 8.0 + 24.0 * cover * step(1_950.0, 2_600.0, t.ground(x as i64, y as i64));
        Site { stems_q8: stems_for_cover(cover + (banded - cover) * mix, height_m, CELL * CELL), prefer_q8: 0, height_m }
    };
    let at = |c: u32, o: u32, j: u8| ((c - 2 * o) as f32 + (j as f32 + 0.5) / 256.0) * CELL / 2.0;
    let v = stems(&CONIFER, 1234, 4, [2 * I0, 2 * J0], [2 * N; 2], CELL / 2.0, &site);
    v.iter().map(|s| Pt { x: at(s.ci, I0, s.jit[0]), y: at(s.cj, J0, s.jit[1]), h: s.height_m }).collect()
}

fn report(name: &str, canopy: &[f32], t: &Tile, path: &str) {
    const E: [f32; 11] = [0.0, 3.0, 4.0, 5.0, 7.0, 10.0, 15.0, 25.0, 40.0, 60.0, 100.0];
    let p = tree_tops(canopy, M, M, 5.0);
    let s = M as f32;
    let tall: Vec<Pt> = p.iter().copied().filter(|q| q.h >= 14.0).collect();
    let small: Vec<Pt> = p.iter().copied().filter(|q| q.h < 8.0).collect();
    let row = |label: &str, v: Vec<f64>| println!("  {label:18}{}", v.iter().map(|x| format!("{x:7.2}")).collect::<String>());
    let cover = canopy.iter().filter(|v| **v >= 3.0).count() as f32 / canopy.len() as f32;
    println!(" {name}: {} tops, cover {cover:.3}, height quantiles {:.1?}", p.len(), height_quantiles(&p, &[0.1, 0.25, 0.5, 0.75, 0.9, 0.99]));
    row("bins from (m)", E[..10].iter().map(|v| *v as f64).collect());
    row("pairs, all", pair_correlation(&p, &p, s, s, &E));
    row("pairs, tall", pair_correlation(&tall, &tall, s, s, &E));
    row("pairs, small", pair_correlation(&small, &small, s, s, &E));
    row("tall to small", pair_correlation(&tall, &small, s, s, &E));
    row("height likeness", height_correlation(&p, s, s, &E));
    row("counts 10 to 80 m", [10.0, 20.0, 40.0, 80.0].map(|q| count_dispersion(&p, s, s, q)).to_vec());
    row("clump shares", clump_shares(&p, s, s, 6.0).to_vec());
    row("nearest, all tall", vec![clark_evans(&p, s, s, 40.0), clark_evans(&tall, s, s, 60.0)]);
    let mut o = format!("P6\n{M} {M}\n255\n").into_bytes();
    for (k, v) in canopy.iter().enumerate() {
        let g = |dx: usize, dy: usize| t.ground[(k / M + dy).min(M - 1) * M + (k % M + dx).min(M - 1)];
        let (a, b) = (g(1, 0) - g(0, 0), g(0, 1) - g(0, 0));
        let light = ((0.7 + 0.5 * a + 0.5 * b) / (1.0 + a * a + b * b).sqrt() / 1.2).clamp(0.0, 1.0) * 170.0 + 40.0;
        let q = ((v - 3.0) / 22.0).clamp(0.0, 1.0);
        o.extend(if *v >= 3.0 { [40.0 + 210.0 * q, 110.0 - 30.0 * q, 40.0] } else { [light; 3] }.map(|c| c as u8));
    }
    std::fs::write(path, o).unwrap();
}

fn main() {
    let dir = std::env::args().nth(1).expect("directory of tools/stand_lidar.py export");
    for n in ["433_4501", "434_4501", "435_4500", "435_4501"] {
        println!("{n}");
        let t = Tile::load(&format!("{dir}/{n}.bin"));
        let out = |s: &str| format!("{dir}/{n}-{s}.ppm");
        report("lidar", &t.canopy, &t, &out("lidar"));
        let bands = bands(&t);
        report("before", &canopy(&before(&t, &bands), M, M), &t, &out("before"));
        for (name, mix) in [("after", 0.0), ("after-half", 0.5), ("after-banded", 1.0)] {
            report(name, &canopy(&after(&t, &bands, mix), M, M), &t, &out(name));
        }
    }
}
