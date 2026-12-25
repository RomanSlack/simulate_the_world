//! The crown light table for `leaves.slang` (proposed ADR 0188): the Monte Carlo of
//! `stw_materials::crown_light` brought to each crown's own optical radius. Layout: see
//! `shaders/crown_light.slang`.

use glam::{Vec3, Vec4};
use stw_materials::crown_light as cl;

use crate::crown::{Crown, Leaf, TAU_STEP};

const CELLS: usize = 64;
const STRIDE: usize = 200;
/// Photons per generated crown, generated crowns per optical radius.
const PHOTONS: usize = 60_000;
const CROWNS: u64 = 8;
const SEED: u64 = 0x188;

fn lerp8(a: &[f32; 8], b: &[f32; 8], t: f32) -> [f32; 8] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Sky seen past the leaves of the nearest 1.4 m, from the six stored depths.
fn local_access(l: &Leaf) -> f32 {
    let t = |w: u32, s: u32| (-0.8 * ((w >> s) & 255) as f32 * TAU_STEP).exp();
    let (c, d) = (l.0[2], l.0[3]);
    0.44 * t(d, 16) + 0.12 * (t(c, 16) + t(c, 24) + t(d, 0) + t(d, 8)) + 0.08 * t(d, 24)
}

/// `on` (STW_CROWN_LIGHT): 0 leaves the shader on its old terms, 1 to 3 are the variants of ADR 0188.
pub fn table(crowns: &[Crown], on: f32) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; CELLS + STRIDE * crowns.len()];
    if on <= 0.0 {
        return out;
    }
    out[0][0] = on;
    let k = &cl::BROAD;
    for (i, row) in cl::hot(k, PHOTONS, 9, SEED).iter().flatten().enumerate() {
        out[1 + i] = *row;
    }
    let traced: Vec<[Vec<[f32; 8]>; 2]> =
        cl::RADII.iter().map(|&r| [false, true].map(|dome| cl::pack(&cl::field(k, r, dome, PHOTONS, CROWNS, SEED), dome))).collect();
    for (ci, c) in crowns.iter().enumerate() {
        let a = &c.arch;
        // k_ext holds a clumping factor of 0.7; the traced radii count leaf area x 0.5.
        let r = a.k_ext / 0.7 * (a.crown_r.x * a.crown_r.y * a.crown_r.z).cbrt();
        let x = (r / cl::RADII[0]).log2().clamp(0.0, cl::RADII.len() as f32 - 1.001);
        let (lo, t) = (x as usize, x.fract());
        // Mean local access of the leaves in each dome cell, so that the shader's ratio to it has mean 1.
        let mut mean = [[1e-3f32, 1e-3]; cl::N_RHO * cl::N_MU];
        for l in &c.leaves {
            let q = |v: u32| (v & 65535) as f32 / 65535.0;
            let p = c.origin + c.extent * Vec3::new(q(l.0[0]), q(l.0[0] >> 16), q(l.0[1]));
            let s = (p - a.crown_c) / a.crown_r;
            let rho = s.length();
            let i = (0..cl::N_RHO).min_by(|&i, &j| (cl::RHO_AT[i] - rho).abs().total_cmp(&(cl::RHO_AT[j] - rho).abs())).unwrap();
            let j = (((s.z / rho.max(1e-5) + 1.0) * 4.0) as usize).min(7);
            let m = &mut mean[i * cl::N_MU + j];
            m[0] += local_access(l);
            m[1] += 1.0;
        }
        let base = CELLS + STRIDE * ci;
        for cell in 0..cl::N_RHO * cl::N_MU {
            for (dome, (at, rows)) in [(base, 2), (base + 80, 3)].into_iter().enumerate() {
                let v = lerp8(&traced[lo][dome][cell], &traced[lo + 1][dome][cell], t);
                out[at + cell * rows] = [v[0], v[1], v[2], v[6]];
                out[at + cell * rows + 1] = [v[3], v[4], v[5], v[7]];
            }
            out[base + 80 + cell * 3 + 2] = Vec4::splat(mean[cell][0] / mean[cell][1]).to_array();
        }
    }
    // An empty cell would be 0 / 0.
    assert!(out.iter().flatten().all(|v| v.is_finite()), "crown light table");
    out
}
