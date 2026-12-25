//! Independence of the hashes where the world uses them: neighbouring cells, axes, levels,
//! layers, versions and streams (a visible repeat or line-up of two layers starts here), and
//! the bounds and block means of the noise that other layers rely on.

mod common;
use common::*;
use stw_procgen_core::noise::*;
use stw_procgen_core::noise3::{GRAD12, NORM3, grad3_index, octave_seed3};
use stw_procgen_core::placement::*;
use stw_procgen_core::{CellKey, LayerSeed, ObjectKey, pcg4d};

const SIDE: u32 = 256;
/// Steps between compared cells: both axes, the diagonals, powers of two.
const STEPS: [(u32, u32); 9] = [
    (1, 0),
    (0, 1),
    (1, 1),
    (1, u32::MAX),
    (2, 0),
    (0, 8),
    (16, 0),
    (64, 0),
    (0, 128),
];

/// Chi-square of the joint distribution of two values below `n`, in standard deviations
/// from its expectation (independent and uniform: about -3 to 3).
fn chi(n: usize, pairs: impl Iterator<Item = (usize, usize)>) -> f64 {
    let mut h = vec![0u32; n * n];
    let mut total = 0u32;
    for (a, b) in pairs {
        h[a * n + b] += 1;
        total += 1;
    }
    let e = total as f64 / (n * n) as f64;
    let x: f64 = h.iter().map(|&c| (c as f64 - e).powi(2) / e).sum();
    let df = (n * n - 1) as f64;
    (x - df) / (2.0 * df).sqrt()
}

fn block() -> impl Iterator<Item = (u32, u32)> {
    (0..SIDE * SIDE).map(|k| (k % SIDE, k / SIDE))
}

/// Worst chi-square over all nibbles of all four words of two related seeds.
fn worst_nibble(a: impl Fn(u32, u32) -> [u32; 4], b: impl Fn(u32, u32) -> [u32; 4]) -> f64 {
    let pairs: Vec<([u32; 4], [u32; 4])> = block().map(|(x, y)| (a(x, y), b(x, y))).collect();
    let mut worst = 0f64;
    for word in 0..4 {
        for shift in (0..32).step_by(4) {
            let z = chi(
                16,
                pairs.iter().map(|(p, q)| {
                    (
                        (p[word] >> shift & 15) as usize,
                        (q[word] >> shift & 15) as usize,
                    )
                }),
            );
            worst = worst.max(z.abs());
        }
    }
    worst
}

#[test]
fn related_seeds_are_independent_in_every_bit() {
    let cell = |level: u8, i: u32, j: u32| CellKey::new(4, level, i, j).words();
    let at = |x: u32, y: u32| (1_200_000u32.wrapping_add(x), 2_300_000u32.wrapping_add(y));
    let ls = LayerSeed::new(GOLDEN_WORLD, 24, 1, 3);
    let base = |x: u32, y: u32| {
        let (i, j) = at(x, y);
        ls.seed4_cell(cell(22, i, j), 0)
    };
    let mut worst = 0f64;
    let mut check = |name: &str, z: f64| {
        println!("{name}: worst nibble {z:.1} sd");
        worst = worst.max(z);
    };
    for (dx, dy) in STEPS {
        let z = worst_nibble(base, |x, y| base(x.wrapping_add(dx), y.wrapping_add(dy)));
        check(&format!("cell + ({}, {})", dx as i32, dy as i32), z);
    }
    let other = |l: LayerSeed, stream: u32| {
        move |x: u32, y: u32| {
            let (i, j) = at(x, y);
            l.seed4_cell(cell(22, i, j), stream)
        }
    };
    check("stream + 1", worst_nibble(base, other(ls, 1)));
    check(
        "layer + 1",
        worst_nibble(base, other(LayerSeed::new(GOLDEN_WORLD, 25, 1, 3), 0)),
    );
    check(
        "version + 1",
        worst_nibble(base, other(LayerSeed::new(GOLDEN_WORLD, 24, 2, 3), 0)),
    );
    check(
        "world + 1",
        worst_nibble(base, other(LayerSeed::new(GOLDEN_WORLD + 1, 24, 1, 3), 0)),
    );
    check(
        "same i, j one level down",
        worst_nibble(base, |x, y| {
            ls.seed4_cell(cell(23, at(x, y).0, at(x, y).1), 0)
        }),
    );
    check(
        "i and j swapped",
        worst_nibble(base, |x, y| {
            ls.seed4_cell(cell(22, at(x, y).1, at(x, y).0), 0)
        }),
    );
    check(
        "first child",
        worst_nibble(base, |x, y| {
            ls.seed4_cell(
                CellKey::new(4, 22, at(x, y).0, at(x, y).1).child(0).words(),
                0,
            )
        }),
    );
    assert!(worst < 6.0, "{worst}");
}

#[test]
fn placed_neighbours_are_independent() {
    // Jitter, survival and rank of candidate n against candidate n of the neighbouring cells
    // and against the next candidate of the same cell.
    let spec = PlacementSpec {
        layer: 24,
        level: 22,
        log2_count: 2,
        stream: 1,
    };
    let pls = LayerSeed::placement(GOLDEN_WORLD, spec.layer, 1);
    let words = |x: u32, y: u32, index: u32| {
        let cell = CellKey::new(4, 22, 1_200_000 + x, 2_300_000 + y);
        let c = candidate(
            &pls,
            &spec,
            ObjectKey {
                cell,
                layer: spec.layer,
                index,
            },
        );
        // offset inside the sub-cell: 9 bits per axis, its top nibble
        [
            (c.i & 511) >> 5,
            (c.j & 511) >> 5,
            c.seed[2] >> 28,
            c.seed[3] >> 28,
        ]
    };
    let all: Vec<[u32; 4]> = (0..(SIDE + 1) * (SIDE + 1))
        .map(|k| words(k % (SIDE + 1), k / (SIDE + 1), 0))
        .collect();
    let at = |x: u32, y: u32| all[(y * (SIDE + 1) + x) as usize];
    let mut worst = 0f64;
    for p in 0..4 {
        for q in 0..4 {
            for (dx, dy) in [(1, 0), (0, 1), (1, 1)] {
                worst = worst.max(
                    chi(
                        16,
                        block()
                            .map(|(x, y)| (at(x, y)[p] as usize, at(x + dx, y + dy)[q] as usize)),
                    )
                    .abs(),
                );
            }
            worst = worst.max(
                chi(
                    16,
                    block().map(|(x, y)| (at(x, y)[p] as usize, words(x, y, 1)[q] as usize)),
                )
                .abs(),
            );
        }
    }
    println!("placement: worst pair of neighbouring candidates {worst:.1} sd");
    assert!(worst < 6.0, "{worst}");
}

#[test]
fn lattice_gradients_are_independent() {
    let ls = LayerSeed::new(GOLDEN_WORLD, 9, 1, 3);
    let mut worst = 0f64;
    for w in [3, 9, 14] {
        let s = octave_seed(&ls, w, 0);
        let s3 = octave_seed3(&ls, w, 0);
        let g =
            |x: u32, y: u32| grad_index(4, 5_000u32.wrapping_add(x), 9_000u32.wrapping_add(y), s);
        let g3 = |x: u32, y: u32, z: u32| {
            grad3_index(
                5_000u32.wrapping_add(x),
                9_000u32.wrapping_add(y),
                700 + z,
                &s3,
            )
        };
        for (dx, dy) in STEPS {
            let to = |x: u32, y: u32| (x.wrapping_add(dx), y.wrapping_add(dy));
            worst = worst.max(
                chi(
                    16,
                    block().map(|(x, y)| (g(x, y), g(to(x, y).0, to(x, y).1))),
                )
                .abs(),
            );
            for dz in [0, 1] {
                worst = worst.max(
                    chi(
                        12,
                        block().map(|(x, y)| (g3(x, y, 0), g3(to(x, y).0, to(x, y).1, dz))),
                    )
                    .abs(),
                );
            }
        }
        // the same lattice point one octave up
        let up = octave_seed3(&ls, w + 1, 0);
        worst = worst.max(
            chi(
                12,
                block().map(|(x, y)| (g3(x, y, 0), grad3_index(5_000 + x, 9_000 + y, 700, &up))),
            )
            .abs(),
        );
    }
    println!("lattice gradients: worst pair {worst:.1} sd");
    assert!(worst < 6.0, "{worst}");
}

/// One bare `pcg3d` or `pcg4d` round (no `seed4`) leaves its lowest bits patterned from cell
/// to cell; from bit 4 up it is clean. Layers that hash raw cells must not take `& 3` or
/// `% n` of it. If the control stops failing, the warning in seed.rs can go.
#[test]
fn a_bare_pcg_is_clean_from_bit_4_only() {
    let a = |x: u32, y: u32| pcg4d([1_000u32.wrapping_add(x), 3_000u32.wrapping_add(y), 77, 9])[0];
    let b = |x: u32, y: u32| pcg3d([1_000u32.wrapping_add(x), 3_000u32.wrapping_add(y), 77])[0];
    let z = |h: &dyn Fn(u32, u32) -> u32, shift: u32| {
        STEPS
            .iter()
            .map(|&(dx, dy)| {
                chi(
                    16,
                    block().map(|(x, y)| {
                        (
                            (h(x, y) >> shift & 15) as usize,
                            (h(x.wrapping_add(dx), y.wrapping_add(dy)) >> shift & 15) as usize,
                        )
                    }),
                )
                .abs()
            })
            .fold(0.0, f64::max)
    };
    for h in [&a as &dyn Fn(u32, u32) -> u32, &b] {
        let clean = (4..32).step_by(4).map(|s| z(h, s)).fold(0.0, f64::max);
        let low = z(h, 0);
        println!("bare pcg: bits 4 to 31 {clean:.1} sd, bits 0 to 3 {low:.0} sd");
        assert!(clean < 6.0, "{clean}");
        assert!(low > 50.0, "{low}");
    }
}

/// A cell corner: offset from it, its weight, the gradient of that weight.
type Corner<const D: usize> = ([f64; D], f64, [f64; D]);

/// Largest |value| and |gradient| (per lattice cell) any gradients can give, on a grid of
/// in-cell points: the maximum over the gradient of each corner separately.
fn sup<const D: usize>(
    grads: &[[f64; D]],
    norm: f64,
    steps: usize,
    dirs: &[[f64; D]],
) -> (f64, f64) {
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let dfade = |t: f64| 30.0 * t * t * (1.0 - t) * (1.0 - t);
    let (mut v, mut g) = (0f64, 0f64);
    for n in 0..(steps + 1).pow(D as u32) {
        let f: [f64; D] = std::array::from_fn(|k| {
            (n / (steps + 1).pow(k as u32) % (steps + 1)) as f64 / steps as f64
        });
        let corners: Vec<Corner<D>> = (0..1usize << D)
            .map(|c| {
                let hi = |k: usize| c >> k & 1 == 1;
                let w1 = |k: usize| if hi(k) { fade(f[k]) } else { 1.0 - fade(f[k]) };
                let r = std::array::from_fn(|k| f[k] - hi(k) as u32 as f64);
                let dw = std::array::from_fn(|k| {
                    (0..D)
                        .map(|m| {
                            if m == k {
                                dfade(f[k]) * if hi(k) { 1.0 } else { -1.0 }
                            } else {
                                w1(m)
                            }
                        })
                        .product()
                });
                (r, (0..D).map(w1).product(), dw)
            })
            .collect();
        let dot = |a: &[f64; D], b: &[f64; D]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let best = |score: &dyn Fn(&[f64; D], &Corner<D>) -> f64| {
            corners
                .iter()
                .map(|c| grads.iter().map(|g| score(g, c)).fold(f64::MIN, f64::max))
                .sum::<f64>()
                * norm
        };
        v = v.max(best(&|g, c| c.1 * dot(g, &c.0)));
        for d in dirs {
            g = g.max(best(&|g, c| c.1 * dot(g, d) + dot(g, &c.0) * dot(&c.2, d)));
        }
    }
    (v, g)
}

#[test]
fn noise_bounds_hold() {
    // terrain's node bounds take |n| <= 1 and |grad n| <= 3.5 per lattice cell from the 2D
    // noise (terrain::select::NOISE_GRAD_MAX, found by sampling).
    let g2 = GRAD16.map(|g| g.map(f64::from));
    let (v, g) = sup(&g2, NORM as f64, 40, &g2);
    println!("2D noise: sup |n| {v:.4}, sup |grad n| per cell {g:.3}");
    assert!(v <= 1.0 + 1e-6 && g < 3.0, "{v} {g}");
    let g3 = GRAD12.map(|g| g.map(f64::from));
    let (v, _) = sup(&g3, NORM3 as f64, 25, &[]);
    println!("3D noise: sup |n| {v:.4}");
    assert!((1.16..1.18).contains(&v), "{v}");
}

/// Hard rule 4 for the band limit: a coarse view drops the octaves finer than its vertices.
/// The mean of the full sum over a block is then the coarse value, without bias, for every
/// transform; what is left is the dropped octaves' own block mean.
#[test]
fn band_limited_sum_is_the_block_mean() {
    let ls = LayerSeed::new(GOLDEN_WORLD, 11, 1, 3);
    let vs = 12u32; // coarse vertices 2^12 units apart
    for transform in [
        Transform::Plain,
        Transform::Ridged,
        Transform::Billow,
        Transform::RidgedSquared,
    ] {
        // equal slope: amplitude halves with the wavelength
        let table: Vec<OctaveSpec> = (6..=15)
            .map(|w| OctaveSpec {
                w,
                amp: 2f32.powi(w as i32 - 15),
                transform,
            })
            .collect();
        let dropped: f64 = table
            .iter()
            .filter(|o| o.w <= vs)
            .map(|o| (o.amp as f64).powi(2))
            .sum::<f64>()
            .sqrt();
        let mut rng = Rng::new(0xb10c);
        let (mut sum, mut sq, blocks, n) = (0f64, 0f64, 800, 8);
        for _ in 0..blocks {
            let (i, j) = (rng.next() as u32 >> 1, rng.next() as u32 >> 1);
            let mut d = 0.0;
            for k in 0..n * n {
                let step =
                    |a: u32| ((a as f64 + rng.f64()) / n as f64 * (1u32 << vs) as f64) as u32;
                let at = [k % n, k / n].map(step);
                let p = LatticePoint {
                    face: 4,
                    i: i + at[0],
                    j: j + at[1],
                    sub: [0.0; 2],
                };
                d += fbm_ref(&p, &table, 0, 1.0, &ls, 0).v - fbm_ref(&p, &table, vs, 1.0, &ls, 0).v;
            }
            d /= (n * n) as f64;
            sum += d;
            sq += d * d;
        }
        let (mean, rms) = (
            sum / blocks as f64 / dropped,
            (sq / blocks as f64).sqrt() / dropped,
        );
        println!(
            "{transform:?}: block mean minus coarse value, of the dropped amplitude: bias {mean:+.4}, rms {rms:.3}"
        );
        assert!(mean.abs() < 0.02, "{transform:?} {mean}");
        assert!(rms < 0.2, "{transform:?} {rms}");
    }
}

#[test]
fn full_view_shows_every_object_whole() {
    // keep = 1 + band is the full view: at keep = 1 the last `band` of the ranks still fades.
    let band = 0.2;
    let ranks = [0, 1 << 31, u32::MAX];
    assert!(
        ranks
            .iter()
            .all(|&s| lod_weight(s, 1.0 + band, band) == 1.0)
    );
    assert!(lod_weight(u32::MAX, 1.0, band) < 1e-6);
}
