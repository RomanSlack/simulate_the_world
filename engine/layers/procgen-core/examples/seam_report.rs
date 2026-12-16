//! Data behind gallery 171 (procgen-core-0007): fbm unfolded around a cube
//! corner, before (face-local lattices, the procgen-core-0005 algorithm,
//! re-implemented here) and after (dual lattice with cross-face corners).
//!
//! The picture is face 4's corner (0, 0) with face 4 in the upper right
//! quadrant, its west neighbour unfolded to the left, its south neighbour
//! unfolded below, and the lower left quadrant empty (a cube corner has
//! valence 3). Region: 2^30 finest units square (about 2,300 km), 512 x 512
//! samples; 9 plain octaves, w = 30 down to 22.
//!
//! `cargo run --release -p stw-procgen-core --example seam_report` writes
//! `out/procgen-core/seam_{before,after}.f32` (NaN where no face exists).

use std::io::Write;
use stw_procgen_core::noise::*;
use stw_procgen_core::{CellKey, Dir, LayerSeed};

const L: i64 = 1 << 29;
const PX: i64 = 512;

/// Face and finest unit of an A-frame point (x, y), stepping at most across
/// one edge of face `a`'s corner (0, 0). None for the missing quadrant.
fn unfold(a: u8, x: i64, y: i64) -> Option<(u8, u32, u32)> {
    if x >= 0 && y >= 0 {
        return Some((a, x as u32, y as u32));
    }
    if x < 0 && y < 0 {
        return None;
    }
    let (dir, along, d) = if x < 0 {
        (Dir::W, y as u32, -x - 1)
    } else {
        (Dir::S, x as u32, -y - 1)
    };
    let start = if x < 0 {
        CellKey::new(a, 32, 0, along)
    } else {
        CellKey::new(a, 32, along, 0)
    };
    let nb = start.neighbor(dir);
    let (sx, sy) = dir.rotated(nb.rot).step();
    let i = nb.key.i as i64 + sx * d;
    let j = nb.key.j as i64 + sy * d;
    Some((nb.key.face, i as u32, j as u32))
}

/// procgen-core-0005 noise: face-local origin-aligned lattice, pcg2d hash,
/// per-face octave seeds (kept only to draw the "before" picture).
fn old_gnoise(ls: &LayerSeed, face: u8, i: u32, j: u32, w: u32) -> f64 {
    fn pcg2d(x: u32, y: u32) -> u32 {
        const M: u32 = 1_664_525;
        let mut x = x.wrapping_mul(M).wrapping_add(1_013_904_223);
        let mut y = y.wrapping_mul(M).wrapping_add(1_013_904_223);
        x = x.wrapping_add(y.wrapping_mul(M));
        y = y.wrapping_add(x.wrapping_mul(M));
        x ^= x >> 16;
        y ^= y >> 16;
        x = x.wrapping_add(y.wrapping_mul(M));
        y = y.wrapping_add(x.wrapping_mul(M));
        x ^= x >> 16;
        let _ = y;
        x
    }
    let s = ls.seed4_cell([NOISE_TAG | (face as u32) << 8 | w, 0, 0], 0);
    let size = (1u64 << w) as f64;
    let mask = (1u64 << w) - 1;
    let (ix, iy) = ((i as u64 >> w) as u32, (j as u64 >> w) as u32);
    let fx = (i as u64 & mask) as f64 / size;
    let fy = (j as u64 & mask) as f64 / size;
    let g = |dx: u32, dy: u32| {
        let k = pcg2d(ix.wrapping_add(dx) ^ s[0], iy.wrapping_add(dy) ^ s[1]) >> 28;
        let v = GRAD16[k as usize];
        [v[0] as f64, v[1] as f64]
    };
    let dotg = |gr: [f64; 2], x: f64, y: f64| gr[0] * x + gr[1] * y;
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let va = dotg(g(0, 0), fx, fy);
    let vb = dotg(g(1, 0), fx - 1.0, fy);
    let vc = dotg(g(0, 1), fx, fy - 1.0);
    let vd = dotg(g(1, 1), fx - 1.0, fy - 1.0);
    let (ux, uy) = (fade(fx), fade(fy));
    let x0 = va + (vb - va) * ux;
    let x1 = vc + (vd - vc) * ux;
    (x0 + (x1 - x0) * uy) * NORM as f64
}

fn main() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/procgen-core");
    std::fs::create_dir_all(&out).unwrap();
    let ls = LayerSeed::new(0x4e50_3139_3931_2030, 11, 1, 3);
    let octaves: Vec<(u32, f64)> = (0..9).map(|o| (30 - o, 0.5f64.powi(o as i32))).collect();
    let step = 2 * L / PX;
    for tag in ["before", "after"] {
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(out.join(format!("seam_{tag}.f32"))).unwrap(),
        );
        for py in 0..PX {
            for px in 0..PX {
                let (x, y) = (-L + px * step + step / 2, -L + py * step + step / 2);
                let v = match unfold(4, x, y) {
                    None => f32::NAN,
                    Some((face, i, j)) => octaves
                        .iter()
                        .map(|&(w, a)| {
                            a * if tag == "before" {
                                old_gnoise(&ls, face, i, j, w)
                            } else {
                                gnoise_ref(face, i, j, [0.0; 2], w, octave_seed(&ls, w, 0)).v
                            }
                        })
                        .sum::<f64>() as f32,
                };
                f.write_all(&v.to_le_bytes()).unwrap();
            }
        }
    }
    println!("wrote {}", out.display());
}
