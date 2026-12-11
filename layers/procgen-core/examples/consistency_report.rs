//! procgen-core-0009: spike S7's gated metric `terrain/consistency_height_bias`
//! (spikes/s7-consistency, contract.rs) on cube-sphere nodes, for the 2D face
//! noise and the 3D planet-fixed noise with identical octave sets.
//!
//! Per parent level L: N random nodes on random faces. Each node is drawn as
//! S1 draws it: 9 x 9 vertices (8 x 8 cells), and its four children as one
//! 17 x 17 grid over the same footprint; octaves included by the band-limit
//! rule (wavelength >= 2 vertex spacings, last octave at full weight: S1's
//! hard cutoff, no morph). Heights are linearly interpolated on S1's triangle
//! diagonal at 64 x 64 points. Metric: |mean over nodes of (children - parent)
//! mean height| / parent cell size (m), per level; S7's gate is 1%.
//!
//! Terrain: S1's amplitude table, 900 m x 2^-|o - 3|, octave o at 2D w =
//! 26 - o (131 km / 2^o, as S1's 131 km root) and 3D w = 25 - o, zero-mean
//! ridged for o in 2..=7 (S7's `zm` variant), plain otherwise. Sphere of
//! 6,371 km under the S2 quadratic projection.
//!
//! `cargo run --release -p stw-procgen-core --example consistency_report -- [nodes]`

use stw_procgen_core::LayerSeed;
use stw_procgen_core::key::FACE_AXES;
use stw_procgen_core::noise::*;
use stw_procgen_core::noise3::*;

const MF: f64 = 4_294_967_296.0;
const R: f64 = 6_371_000.0;

fn st_to_uv(s: f64) -> f64 {
    if s >= 0.5 {
        (4.0 * s * s - 1.0) / 3.0
    } else {
        (1.0 - 4.0 * (1.0 - s) * (1.0 - s)) / 3.0
    }
}
fn dir_at(face: u8, x: f64, y: f64) -> [f64; 3] {
    let ax = FACE_AXES[face as usize].map(|v| v.map(|c| c as f64));
    let (u, v) = (st_to_uv(x / MF), st_to_uv(y / MF));
    let q: [f64; 3] = std::array::from_fn(|k| ax[0][k] + u * ax[1][k] + v * ax[2][k]);
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    q.map(|c| c / l)
}

fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

struct Gen {
    ls: LayerSeed,
    table2: Vec<OctaveSpec>,
    table3: Vec<OctaveSpec>,
}

impl Gen {
    /// Height at finest vertex (face, I, J) of a surface drawn with vertex
    /// spacing 2^vs units.
    fn h(&self, three: bool, face: u8, ii: u64, jj: u64, vs: u32) -> f64 {
        if three {
            let p = dir_at(face, ii as f64, jj as f64).map(|c| c * R);
            let (pi, sub) = split_metres(p);
            let c = pi.map(lattice_coord);
            let mut acc = 0.0;
            for o in &self.table3 {
                // 3D w = 2D w - 1: the same octaves as the 2D rule w >= vs + 1.
                if o.w < vs {
                    continue;
                }
                let n = gnoise3_ref(c, sub, o.w, &octave_seed3(&self.ls, o.w, 0));
                acc += o.amp as f64 * o.transform.apply_e(n.v, E3_ABS, E3_ONE_MINUS_ABS_SQ).0;
            }
            acc
        } else {
            let (i, si) = if ii >= 1 << 32 {
                (u32::MAX, 1.0)
            } else {
                (ii as u32, 0.0)
            };
            let (j, sj) = if jj >= 1 << 32 {
                (u32::MAX, 1.0)
            } else {
                (jj as u32, 0.0)
            };
            let mut acc = 0.0;
            for o in &self.table2 {
                if o.w < vs + 1 {
                    continue;
                }
                let n = gnoise_ref(face, i, j, [si, sj], o.w, octave_seed(&self.ls, o.w, 0));
                acc += o.amp as f64 * o.transform.apply(n.v).0;
            }
            acc
        }
    }

    /// Mean of the linear interpolant over 64 x 64 points of a node drawn
    /// with `n` cells per side (vertex spacing 2^vs units).
    fn mesh_mean(&self, three: bool, face: u8, i0: u64, j0: u64, n: usize, vs: u32) -> f64 {
        let w = n + 1;
        let mut hs = vec![0.0; w * w];
        for b in 0..w {
            for a in 0..w {
                hs[b * w + a] = self.h(
                    three,
                    face,
                    i0 + ((a as u64) << vs),
                    j0 + ((b as u64) << vs),
                    vs,
                );
            }
        }
        let mut sum = 0.0;
        for q in 0..64 {
            for p in 0..64 {
                let (x, y) = (
                    (p as f64 + 0.5) / 64.0 * n as f64,
                    (q as f64 + 0.5) / 64.0 * n as f64,
                );
                let (a, b) = (x.floor() as usize, y.floor() as usize);
                let (fx, fy) = (x - a as f64, y - b as f64);
                let h = |da: usize, db: usize| hs[(b + db) * w + a + da];
                // S1's diagonal (0,0)-(1,1).
                sum += if fx >= fy {
                    h(0, 0) + fx * (h(1, 0) - h(0, 0)) + fy * (h(1, 1) - h(1, 0))
                } else {
                    h(0, 0) + fy * (h(0, 1) - h(0, 0)) + fx * (h(1, 1) - h(0, 1))
                };
            }
        }
        sum / 4096.0
    }
}

fn main() {
    let nodes: usize = std::env::args()
        .nth(1)
        .map(|a| a.parse().unwrap())
        .unwrap_or(2_000);
    let amp = |o: u32| 900.0 * (-(o as f64 - 3.0).abs()).exp2();
    let tf = |o: u32| {
        if (2..=7).contains(&o) {
            Transform::Ridged
        } else {
            Transform::Plain
        }
    };
    let g = Gen {
        ls: LayerSeed::new(0x4e50_3139_3931_2030, 21, 1, 3),
        table2: (0..24)
            .map(|o| OctaveSpec {
                w: 26 - o,
                amp: amp(o) as f32,
                transform: tf(o),
            })
            .collect(),
        table3: (0..24)
            .map(|o| OctaveSpec {
                w: 25 - o,
                amp: amp(o) as f32,
                transform: tf(o),
            })
            .collect(),
    };
    println!("level | parent cell (m) | 2D bias % of cell | 3D bias % of cell | (s.e. 2D, 3D)");
    let (mut worst2, mut worst3) = (0f64, 0f64);
    for level in 6..=22u32 {
        let size_w = 32 - level;
        let vs_parent = size_w - 3;
        let per: Vec<(f64, f64, f64)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..12)
                .map(|t| {
                    let g = &g;
                    sc.spawn(move || {
                        (0..nodes)
                            .filter(|n| n % 12 == t)
                            .map(|n| {
                                let r = mix64(n as u64 ^ (level as u64) << 48);
                                let face = (r % 6) as u8;
                                let side = 1u64 << level;
                                let i = (mix64(r) % side) << size_w;
                                let j = (mix64(r ^ 1) % side) << size_w;
                                let mut d = [0.0; 2];
                                for (k, three) in [false, true].into_iter().enumerate() {
                                    let parent = g.mesh_mean(three, face, i, j, 8, vs_parent);
                                    let kids = g.mesh_mean(three, face, i, j, 16, vs_parent - 1);
                                    d[k] = kids - parent;
                                }
                                // parent cell size in metres at the node centre
                                let c = (1u64 << size_w) as f64 / 2.0;
                                let p0 = dir_at(face, i as f64 + c, j as f64 + c);
                                let p1 = dir_at(
                                    face,
                                    i as f64 + c + (1u64 << vs_parent) as f64,
                                    j as f64 + c,
                                );
                                let cell = R
                                    * ((p1[0] - p0[0]).powi(2)
                                        + (p1[1] - p0[1]).powi(2)
                                        + (p1[2] - p0[2]).powi(2))
                                    .sqrt();
                                (d[0] / cell, d[1] / cell, cell)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let n = per.len() as f64;
        let stat = |k: usize| {
            let v: Vec<f64> = per.iter().map(|p| if k == 0 { p.0 } else { p.1 }).collect();
            let m = v.iter().sum::<f64>() / n;
            let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n).sqrt();
            (m * 100.0, sd / n.sqrt() * 100.0)
        };
        let (m2, e2) = stat(0);
        let (m3, e3) = stat(1);
        let cell = per.iter().map(|p| p.2).sum::<f64>() / n;
        worst2 = worst2.max(m2.abs());
        worst3 = worst3.max(m3.abs());
        println!("{level:5} | {cell:15.2} | {m2:+17.3} | {m3:+17.3} | ({e2:.3}, {e3:.3})");
    }
    println!(
        "terrain/consistency_height_bias max over levels 6..22: 2D {worst2:.3}%, 3D {worst3:.3}% (gate 1%)"
    );
}
