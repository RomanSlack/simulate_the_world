//! Stands (`src/stand`): exact counts, windows that agree, and point-pattern statistics against
//! the 2013 lidar of Mount Olympus and Utah inventory plots, beside the rule they replace.

mod common;
use stw_ecology::stand::pattern::*;
use stw_ecology::stand::quota::{DEPTH, LEAVES, ROOT_LEVEL, SIDE};
use stw_ecology::stand::*;
use stw_procgen_core::{pcg4d, rand01};

const FACE: u32 = 4;
const SEED: u32 = 1234;
/// Site cell of the map's corner (a root corner), and its size.
const I0: u32 = 16 * 60_000;
const J0: u32 = 16 * 70_000;
const N: usize = 240;
const CELL_M: f32 = 4.4;
const SIDE_M: f32 = N as f32 * CELL_M;
const EDGES: [f32; 8] = [5.0, 7.0, 10.0, 15.0, 25.0, 40.0, 60.0, 100.0];

/// Measured on the same square (tree tops of 5 m and more in the 1 m lidar canopy raster, found
/// by `tree_tops`): pair correlation of all, of trees over 14 m, of trees under 8 m, of tall
/// around small, and the height correlation of pairs, by distance bin.
const LIDAR: [[f64; 7]; 5] = [
    [1.23, 1.22, 1.16, 1.09, 1.07, 1.03, 1.02],
    [1.81, 1.82, 1.71, 1.54, 1.44, 1.34, 1.27],
    [2.87, 2.28, 1.95, 1.64, 1.52, 1.42, 1.32],
    [0.29, 0.45, 0.53, 0.60, 0.67, 0.70, 0.76],
    [0.58, 0.47, 0.42, 0.35, 0.28, 0.23, 0.19],
];

/// Cover (0 to 1) and ground height (m) of the 35 m block of a site cell.
fn blocks() -> Vec<(f32, f32)> {
    include_str!("data/olympus_435_4501.csv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .flat_map(|l| l.split(','))
        .map(|c| {
            let (a, b) = c.split_once(':').unwrap();
            (a.parse::<f32>().unwrap() / 100.0, b.parse().unwrap())
        })
        .collect()
}

fn site_at(b: &[(f32, f32)], ci: u32, cj: u32) -> Site {
    let (x, y) = (ci.wrapping_sub(I0) as usize, cj.wrapping_sub(J0) as usize);
    if x >= N || y >= N {
        return Site::default();
    }
    let (cover, ground) = b[y / 8 * 30 + x / 8];
    let t = ((ground - 1950.0) / 650.0).clamp(0.0, 1.0);
    let height_m = 8.0 + 24.0 * cover * t * t * (3.0 - 2.0 * t);
    Site { stems_q8: stems_for_cover(cover, height_m, CELL_M * CELL_M), prefer_q8: 0, height_m }
}

fn points(v: &[Stem]) -> Vec<Pt> {
    let at = |c: u32, o: u32, j: u8| ((c - 2 * o) as f32 + (j as f32 + 0.5) / 256.0) * CELL_M / 2.0;
    v.iter().map(|s| Pt { x: at(s.ci, I0, s.jit[0]), y: at(s.cj, J0, s.jit[1]), h: s.height_m }).collect()
}

/// The rule this replaces: each 4.4 m cell holds a tree or not by itself, and draws its own size
/// (sizes of trees-conifer's map.rs at 1cb062b3; its landform terms are left out here, the lidar
/// tool has them).
fn sprinkled(b: &[(f32, f32)]) -> Vec<Pt> {
    let mut out = Vec::new();
    for k in 0..N * N {
        let (x, y) = (k % N, k / N);
        let (cover, _) = b[y / 8 * 30 + x / 8];
        let h = pcg4d([x as u32, y as u32, 5, 6]);
        let u = pcg4d([h[0], 1, 2, 3]).map(rand01);
        if u[0] < cover / 0.48 {
            let age = 0.22 + 0.70 * u[1].powf(1.4) + if u[1] > 0.93 { 0.40 } else { 0.0 };
            out.push(Pt { x: (x as f32 + u[2]) * CELL_M, y: (y as f32 + u[3]) * CELL_M, h: 17.0 * age });
        }
    }
    out
}

/// What the lidar would see of a stem map, in the order of [`LIDAR`].
fn measure(p: &[Pt]) -> [Vec<f64>; 5] {
    let m = SIDE_M as usize;
    let t = tree_tops(&canopy(p, m, m), m, m, 5.0);
    let tall: Vec<Pt> = t.iter().copied().filter(|q| q.h >= 14.0).collect();
    let small: Vec<Pt> = t.iter().copied().filter(|q| q.h < 8.0).collect();
    let g = |a: &[Pt], b: &[Pt]| pair_correlation(a, b, SIDE_M, SIDE_M, &EDGES);
    [g(&t, &t), g(&tall, &tall), g(&small, &small), g(&tall, &small), height_correlation(&t, SIDE_M, SIDE_M, &EDGES)]
}

/// Mean distance of a statistic from the lidar's.
fn miss(got: &[f64], want: &[f64]) -> f64 {
    got.iter().zip(want).map(|(a, b)| (a - b).abs()).sum::<f64>() / want.len() as f64
}

#[test]
fn stands_match_the_measured_pattern_and_sprinkled_trees_do_not() {
    let b = blocks();
    let new = points(&stems(&CONIFER, SEED, FACE, [2 * I0, 2 * J0], [2 * N; 2], CELL_M / 2.0, &|i, j| site_at(&b, i, j)));
    let old = sprinkled(&b);
    let (a, o) = (measure(&new), measure(&old));
    let names = ["pairs, all", "pairs, tall", "pairs, small", "tall to small", "height likeness"];
    let limit = [0.10, 0.20, 0.35, 0.15, 0.12];
    println!("{:>16}  distance bins (m) {EDGES:?}", "");
    for k in 0..5 {
        let f = |v: &[f64]| v.iter().map(|x| format!("{x:6.2}")).collect::<String>();
        println!("{:>16}  lidar {}\n{:>16} before {}  miss {:.2}\n{:>16}  after {}  miss {:.2}", names[k], f(&LIDAR[k]), "", f(&o[k]), miss(&o[k], &LIDAR[k]), "", f(&a[k]), miss(&a[k], &LIDAR[k]));
        assert!(miss(&a[k], &LIDAR[k]) < limit[k], "{} is off", names[k]);
    }
    // The faults the owner sees: sizes unrelated to the neighbours', small trees around tall ones.
    assert!(o[4][1] < 0.15 && a[4][1] > 0.35, "height likeness at 7 to 10 m: {} then {}", o[4][1], a[4][1]);
    assert!(o[3][1] > 0.8 && a[3][1] < 0.6, "small around tall at 7 to 10 m: {} then {}", o[3][1], a[3][1]);

    // Utah spruce-fir plots since 2000 (398): variance over mean of the subplot counts of trees of
    // 12.7 cm and more 2.5; 401 such trees per hectare in the median plot.
    let grown = |p: &[Pt]| p.iter().copied().filter(|q| q.h >= 6.5).collect::<Vec<_>>();
    let (d_old, d_new) = (plot_dispersion(&grown(&old), SIDE_M, SIDE_M), plot_dispersion(&grown(&new), SIDE_M, SIDE_M));
    let per_ha = grown(&new).len() as f32 / SIDE_M / SIDE_M * 1e4;
    println!("inventory subplots, variance over mean: measured 2.5, before {d_old:.2}, after {d_new:.2}; stems over 6.5 m {per_ha:.0} per ha");
    assert!((d_new - 2.5).abs() < 0.6 && d_old < 1.5);
    let cover = |p: &[Pt]| canopy(p, 1056, 1056).iter().filter(|v| **v >= 3.0).count() as f32 / 1056.0 / 1056.0;
    let want = b.iter().map(|v| v.0).sum::<f32>() / 900.0;
    println!("cover over 3 m: lidar {want:.3}, after {:.3}", cover(&new));
    assert!((cover(&new) - want).abs() < 0.04);
}

#[test]
fn self_thinning_young_patches_stand_closer() {
    // One closed stand; count stems by the size of their patch, per site cell of that size.
    let site = |_: u32, _: u32| Site { stems_q8: stems_for_cover(0.6, 14.0, 19.4), prefer_q8: 0, height_m: 14.0 };
    let (mut stems_in, mut cells) = ([0u32; 2], [0u32; 2]);
    for r in 0..900u32 {
        let (i, j) = (I0 / 16 + r % 30, J0 / 16 + r / 30);
        let root = root(&CONIFER, SEED, FACE, i, j, &site);
        for k in 0..256u32 {
            let c = |a: u32, b: u32| ((a << 4) + b) << 11 | 1024;
            let z = cohort(&CONIFER, SEED, FACE, c(i, k % 16), c(j, k / 16))[0];
            if z.abs() > 128 {
                let n = root.counts.at(DEPTH - 1, k as usize % 16, k as usize / 16);
                stems_in[(z > 0) as usize] += n;
                cells[(z > 0) as usize] += 1;
            }
        }
    }
    let ratio = (stems_in[0] as f64 / cells[0] as f64) / (stems_in[1] as f64 / cells[1] as f64);
    println!("stems per area, patches under 0.7 over patches above 1.4 of the usual height: {ratio:.2}");
    assert!(ratio > 1.7, "{ratio}");
}

#[test]
fn windows_and_counts_agree_exactly() {
    let b = blocks();
    let site = |i: u32, j: u32| site_at(&b, i, j);
    let all = stems(&CONIFER, SEED, FACE, [2 * I0, 2 * J0], [2 * N; 2], 2.2, &site);
    // a window across root corners, at an odd offset
    let (i0, j0, n) = (2 * I0 + 87, 2 * J0 + 143, 101u32);
    let part = stems(&CONIFER, SEED, FACE, [i0, j0], [n as usize; 2], 2.2, &site);
    let same: Vec<Stem> = all.iter().copied().filter(|s| (i0..i0 + n).contains(&s.ci) && (j0..j0 + n).contains(&s.cj)).collect();
    assert!(part.len() > 500);
    assert_eq!(part, same);
    // counts of every level, from the roots alone, against the stems
    let mut total = 0;
    for r in 0..15 * 15u32 {
        let (i, j) = (I0 / 16 + r % 15, J0 / 16 + r / 15);
        let c = root(&CONIFER, SEED, FACE, i, j, &site).counts;
        total += c.at(0, 0, 0);
        for d in 0..=DEPTH {
            let sh = DEPTH - d;
            let mut n = vec![0u32; 1 << (2 * d)];
            for s in all.iter().filter(|s| s.ci >> DEPTH == i && s.cj >> DEPTH == j) {
                n[((((s.cj & (SIDE as u32 - 1)) >> sh) << d) + ((s.ci & (SIDE as u32 - 1)) >> sh)) as usize] += 1;
            }
            for (k, v) in n.iter().enumerate() {
                assert_eq!(c.at(d, k & ((1 << d) - 1), k >> d), *v, "root {i},{j} depth {d} cell {k}");
            }
        }
    }
    assert_eq!(total as usize, all.len());
    println!("{total} stems: the counts of levels {ROOT_LEVEL} to {STEM_LEVEL} agree");
}

#[test]
fn the_cells_do_not_show() {
    let site = |_: u32, _: u32| Site { stems_q8: 200, prefer_q8: 0, height_m: 14.0 };
    // stems of 1,600 roots by their cell inside the root
    let mut n = vec![0u32; LEAVES];
    for r in 0..1600u32 {
        let c = root(&CONIFER, SEED, FACE, 1000 + r % 40, 2000 + r / 40, &site).counts;
        for (k, v) in n.iter_mut().enumerate() {
            *v += c.at(DEPTH, k % SIDE, k / SIDE);
        }
    }
    let mean = n.iter().sum::<u32>() as f64 / LEAVES as f64;
    let rim: Vec<f64> = (0..LEAVES).filter(|k| k % SIDE == 0 || k % SIDE == SIDE - 1 || k / SIDE == 0 || k / SIDE == SIDE - 1).map(|k| n[k] as f64).collect();
    let rim = rim.iter().sum::<f64>() / rim.len() as f64 / mean;
    println!("density on the rim of a root over the mean: {rim:.3}");
    assert!((rim - 1.0).abs() < 0.03);
}

#[test]
fn aspen_stems_gather_and_are_one_height_in_a_plot() {
    // 360 Utah aspen plots since 2000: subplot variance over mean 3.3, spread of height within a
    // plot 0.22 of its mean, 483 stems of 12.7 cm and more per hectare in the median plot.
    let site = |_: u32, _: u32| Site { stems_q8: stems_for_cover(0.62, 14.0, CELL_M * CELL_M), prefer_q8: 0, height_m: 14.0 };
    let p = points(&stems(&ASPEN, SEED, FACE, [2 * I0, 2 * J0], [2 * N; 2], CELL_M / 2.0, &site));
    let p: Vec<Pt> = p.into_iter().filter(|q| q.h >= 7.0).collect();
    let g = Grid::new(&p, SIDE_M, SIDE_M, 10.0);
    let (mut spread, mut plots) = (0.0, 0);
    for k in 0..900 {
        let mut h = Vec::new();
        g.near(50.0 + (k % 30) as f32 * 32.0, 50.0 + (k / 30) as f32 * 32.0, 14.6, |q, _| h.push(p[q].h));
        if h.len() >= 8 {
            let m = h.iter().sum::<f32>() / h.len() as f32;
            spread += (h.iter().map(|v| (v - m).powi(2)).sum::<f32>() / h.len() as f32).sqrt() / m;
            plots += 1;
        }
    }
    let (spread, d) = (spread / plots as f32, plot_dispersion(&p, SIDE_M, SIDE_M));
    println!("aspen: {:.0} stems per ha, variance over mean {d:.2} (3.3), spread of height {spread:.2} (0.22)", p.len() as f32 / SIDE_M / SIDE_M * 1e4);
    assert!((d - 3.3).abs() < 0.8 && (spread - 0.22).abs() < 0.05);
}

#[test]
fn placement_is_pinned() {
    // A change here moves every tree in the world: raise the caller's placement version with it.
    let site = |_: u32, _: u32| Site { stems_q8: 200, prefer_q8: 0, height_m: 14.0 };
    let v = stems(&CONIFER, SEED, FACE, [32_000, 64_000], [64; 2], 2.2, &site);
    let h = v.iter().fold([0u32; 4], |a, s| pcg4d([a[0] ^ s.ci, a[1] ^ s.cj, a[2] ^ s.hash, a[3]]));
    assert_eq!((v.len(), h[0]), PINNED);
}
const PINNED: (usize, u32) = (1010, 923_980_024);
