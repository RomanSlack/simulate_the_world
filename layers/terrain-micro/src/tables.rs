//! Scale-consistency tables (AGENTS.md rule 4): for each footprint, the mean height and
//! the mean albedo of the ground as it is drawn at that footprint, measured by sampling
//! the same grain function the GPU evaluates (`ground::point_sample`).
//!
//! The pass subtracts the mean height, so the detail is zero-mean on the terrain at
//! every footprint (the B2 view, with no detail, and the B4 view, with every octave,
//! have the same mean ground), and multiplies the albedo by `1 / mean`, so the
//! published albedo ratio has mean 1 at every footprint (the far field shows the
//! ground's area-mean colour, and each octave's colours grow in around it).
//!
//! Common random numbers: every footprint uses the same sample points, so the table is
//! smooth in the footprint and introduces no pops of its own.

use rayon::prelude::*;

use crate::ground::{Consts, OctCam, point_sample, weights};

/// log2 of the footprint (m per pixel) of entry 0, entries per factor 2, count.
pub const LOG2_FOOT0: f64 = -16.0;
pub const PER_OCTAVE: f64 = 4.0;
pub const ENTRIES: usize = 73; // 2^-16 m (15 um) to 2^2 m per pixel

/// Footprint of table entry `i`.
pub fn foot_of(i: usize) -> f64 {
    (LOG2_FOOT0 + i as f64 / PER_OCTAVE).exp2()
}

#[derive(Clone, Debug)]
pub struct Tables {
    /// Mean of `max(0, max_o w_o h_o)` (m).
    pub mean_h: Vec<f64>,
    /// Mean albedo of the drawn surface (linear, per channel).
    pub mean_albedo: Vec<[f64; 3]>,
    /// Area-mean albedo with every octave resolved (what the far field should show).
    pub far_albedo: [f64; 3],
    pub samples: usize,
}

/// Sample points: uniform in a 64 m square (4,096 cells of the coarsest octave).
pub fn sample_points(n: usize, seed: u64) -> Vec<[f64; 2]> {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut u = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    };
    (0..n).map(|_| [64.0 * u(), 64.0 * u()]).collect()
}

/// Mean height and albedo over `pts` at the given weights.
pub fn means(k: &Consts, seed: u32, w: &[f64], pts: &[[f64; 2]]) -> (f64, [f64; 3]) {
    let cams = vec![OctCam::default(); k.oct.len()];
    let (mut h, mut a) = (0.0, [0.0; 3]);
    for &p in pts {
        let s = point_sample(k, seed, &cams, w, p);
        h += s.h;
        for (ac, sc) in a.iter_mut().zip(s.albedo) {
            *ac += sc;
        }
    }
    let n = pts.len() as f64;
    (h / n, a.map(|v| v / n))
}

impl Tables {
    pub fn build(k: &Consts, n: usize) -> Self {
        let pts = sample_points(n, 1);
        let rows: Vec<(f64, [f64; 3])> = (0..ENTRIES).into_par_iter().map(|i| means(k, 0, &weights(k, foot_of(i)), &pts)).collect();
        let (_, far) = means(k, 0, &vec![1.0; k.oct.len()], &pts);
        Tables { mean_h: rows.iter().map(|r| r.0).collect(), mean_albedo: rows.iter().map(|r| r.1).collect(), far_albedo: far, samples: n }
    }

    /// Linear interpolation in log2 footprint, clamped (as the GPU reads it).
    pub fn lookup(&self, foot: f64) -> (f64, [f64; 3]) {
        let x = ((foot.log2() - LOG2_FOOT0) * PER_OCTAVE).clamp(0.0, (ENTRIES - 1) as f64);
        let i = (x.floor() as usize).min(ENTRIES - 2);
        let t = x - i as f64;
        let h = self.mean_h[i] + (self.mean_h[i + 1] - self.mean_h[i]) * t;
        let a = std::array::from_fn(|c| self.mean_albedo[i][c] + (self.mean_albedo[i + 1][c] - self.mean_albedo[i][c]) * t);
        (h, a)
    }

    /// GPU layout: per entry (mean height, 1 / mean albedo rgb).
    pub fn gpu_rows(&self) -> Vec<[f32; 4]> {
        (0..ENTRIES)
            .map(|i| {
                let a = self.mean_albedo[i];
                [self.mean_h[i] as f32, (1.0 / a[0]) as f32, (1.0 / a[1]) as f32, (1.0 / a[2]) as f32]
            })
            .collect()
    }
}
