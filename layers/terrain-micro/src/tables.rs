//! Statistics and scale-consistency tables (AGENTS.md rule 4), one row per level of
//! detail, measured by sampling the same grain function the GPU evaluates
//! (`ground::point_sample`, `grain_normal`, `sun_visibility`).
//!
//! Level l draws the octaves of the first l groups as geometry (`ground::Schedule`);
//! the finer octaves F are statistics: a pixel whose ray reaches the matrix between
//! drawn grains shows F's mean albedo `E_F` and F's mean Lambert factors (sky
//! `K_sky_F`, sun `K_sun_F(el)`: the mean of the shading over F's true normals over
//! the flat shading; F's own shadows are left out, S10 mode 2).
//!
//! Normalization: the far field (level 0, nothing drawn) must show the base albedo
//! with flat shading, because the base is what the ground looks like from afar (a
//! measured albedo already includes its roughness). Every level is normalized so that
//! the area means of albedo, sky-lit shading and sun-lit shading equal the flat base:
//! `1 / A_l` (rgb), `1 / Sky_l` and `1 / Sun_l(el)`. Common random numbers: every
//! level uses the same sample points.
//!
//! Mean height: the geometry is offset by `m_all`, the mean height with every octave
//! drawn, at every level (it must not move with the footprint, or silhouettes would
//! crawl as the camera descends). The mean height of the drawn ground at level l is
//! then `m_l - m_all`, which is always a fraction of a pixel (test
//! `mean_height_bias_is_sub_pixel`).

use rayon::prelude::*;

use crate::ground::{Consts, OctCam, Schedule, grain_normal, point_sample, sun_visibility};

/// Sun elevations (rad) the sun factors are tabulated at: 8 bins uniform in elevation.
pub const SUN_BINS: usize = 8;
pub fn sun_el(i: usize) -> f64 {
    std::f64::consts::FRAC_PI_2 * (i as f64 + 0.5) / SUN_BINS as f64
}
/// GPU rows per level.
pub const ROWS_PER_LEVEL: usize = 6;

#[derive(Clone, Debug)]
pub struct Level {
    /// Mean height of the drawn grains (max over the geometric octaves) (m).
    pub mean_h: f64,
    /// Mean albedo of the level as drawn (grains, and `e_f` on the matrix).
    pub mean_albedo: [f64; 3],
    /// Luma-weighted mean of the sky factor `0.6 + 0.4 n.up` as drawn.
    pub sky: f64,
    /// Luma-weighted mean sun shading as drawn over flat shading, per sun bin.
    pub sun: [f64; SUN_BINS],
    /// Statistics-only octaves: mean albedo and Lambert factors.
    pub e_f: [f64; 3],
    pub k_sky_f: f64,
    pub k_sun_f: [f64; SUN_BINS],
}

#[derive(Clone, Debug)]
pub struct Tables {
    /// Mean height with every octave drawn: the geometry's constant offset (m).
    pub m_all: f64,
    /// One per level, 0 (nothing drawn) to the number of groups (everything drawn).
    pub levels: Vec<Level>,
    /// Area-mean albedo with every octave drawn (what the far field should show).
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

pub fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn sun_dir(i: usize) -> [f64; 3] {
    let e = sun_el(i);
    [e.cos(), 0.0, e.sin()]
}

/// Statistics of octaves `begin..` alone (weights 1) on a flat base: mean albedo, and
/// luma-weighted mean Lambert factors over their true normals (finite differences of
/// the max surface at a twentieth of the finest grain).
fn statistics(k: &Consts, sch: &Schedule, seed: u32, begin: usize, pts: &[[f64; 2]]) -> ([f64; 3], f64, [f64; SUN_BINS]) {
    if begin >= k.oct.len() {
        return (k.matrix, 1.0, [1.0; SUN_BINS]);
    }
    let cams = vec![OctCam::default(); k.oct.len()];
    let w = sch.weights_from(begin);
    let e = 0.05 * k.oct.last().unwrap().d as f64;
    let per: Vec<([f64; 3], f64, f64, [f64; SUN_BINS])> = pts
        .par_iter()
        .map(|&p| {
            let s = point_sample(k, seed, &cams, &w, p);
            let h = |x: [f64; 2]| point_sample(k, seed, &cams, &w, x).h;
            let dx = (h([p[0] + e, p[1]]) - h([p[0] - e, p[1]])) / (2.0 * e);
            let dy = (h([p[0], p[1] + e]) - h([p[0], p[1] - e])) / (2.0 * e);
            let l = (dx * dx + dy * dy + 1.0).sqrt();
            let n = [-dx / l, -dy / l, 1.0 / l];
            let y = luma(s.albedo);
            let sun = std::array::from_fn(|i| {
                let d = sun_dir(i);
                y * (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]).max(0.0) / d[2]
            });
            (s.albedo, y, y * (0.6 + 0.4 * n[2]), sun)
        })
        .collect();
    let n = pts.len() as f64;
    let alb = std::array::from_fn(|c| per.iter().map(|r| r.0[c]).sum::<f64>() / n);
    let ysum: f64 = per.iter().map(|r| r.1).sum();
    let sky = per.iter().map(|r| r.2).sum::<f64>() / ysum;
    let sun = std::array::from_fn(|i| per.iter().map(|r| r.3[i]).sum::<f64>() / ysum);
    (alb, sky, sun)
}

/// Per sample point: albedo, height, luma, luma x sky factor, luma x sun factor per bin.
type PointStats = ([f64; 3], f64, f64, f64, [f64; SUN_BINS]);

/// One level measured on `pts`: octaves `0..end` drawn, the rest statistics.
pub fn level_stats(k: &Consts, sch: &Schedule, seed: u32, end: usize, pts: &[[f64; 2]]) -> Level {
    let (e_f, k_sky_f, k_sun_f) = statistics(k, sch, seed, end, pts);
    let cams = vec![OctCam::default(); k.oct.len()];
    let w = sch.weights_upto(end);
    // per point: albedo, height, sky factor, sun factor per bin (each times luma)
    let per: Vec<PointStats> = pts
        .par_iter()
        .map(|&p| {
            let s = point_sample(k, seed, &cams, &w, p);
            match s.top {
                Some((o, g)) => {
                    let oc = &k.oct[o];
                    let n = grain_normal(oc, &g, p, 1e-3 * oc.d as f64);
                    let y = luma(s.albedo);
                    let sun = std::array::from_fn(|i| {
                        let d = sun_dir(i);
                        let ndl = (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]).max(0.0);
                        let v = if ndl > 0.0 { sun_visibility(k, seed, &cams, 0..end, p, s.h, d) } else { 0.0 };
                        y * ndl * v / d[2]
                    });
                    (s.albedo, s.h, y, y * (0.6 + 0.4 * n[2]), sun)
                }
                None => {
                    let y = luma(e_f);
                    let sun = std::array::from_fn(|i| y * k_sun_f[i] * sun_visibility(k, seed, &cams, 0..end, p, 0.0, sun_dir(i)));
                    (e_f, 0.0, y, y * k_sky_f, sun)
                }
            }
        })
        .collect();
    let n = pts.len() as f64;
    let ysum: f64 = per.iter().map(|r| r.2).sum();
    Level {
        mean_h: per.iter().map(|r| r.1).sum::<f64>() / n,
        mean_albedo: std::array::from_fn(|c| per.iter().map(|r| r.0[c]).sum::<f64>() / n),
        sky: per.iter().map(|r| r.3).sum::<f64>() / ysum,
        sun: std::array::from_fn(|i| per.iter().map(|r| r.4[i]).sum::<f64>() / ysum),
        e_f,
        k_sky_f,
        k_sun_f,
    }
}

impl Tables {
    /// From `n` sample points (shared by every level).
    pub fn build(k: &Consts, n: usize) -> Self {
        let sch = Schedule::new(k);
        let pts = sample_points(n, 1);
        let levels = (0..=sch.groups.len()).map(|l| level_stats(k, &sch, 0, sch.geom_end(l), &pts)).collect();
        let (m_all, far) = means(k, 0, &vec![1.0; k.oct.len()], &pts);
        Tables { m_all, levels, far_albedo: far, samples: n }
    }

    /// GPU layout: row 0 (m_all, number of groups, 0, 0); then per level 6 rows:
    /// (1 / (A_l x Sky_l) rgb, Sky_l), (E_F x K_sky_F rgb, K_sky_F),
    /// (K_sun_F / K_sky_F x Sky_l / Sun_l) per sun bin (2 rows), Sky_l / Sun_l per sun bin (2 rows).
    pub fn gpu_rows(&self) -> Vec<[f32; 4]> {
        let mut v = vec![[self.m_all as f32, (self.levels.len() - 1) as f32, 0.0, 0.0]];
        for l in &self.levels {
            let a = l.mean_albedo;
            v.push([(1.0 / (a[0] * l.sky)) as f32, (1.0 / (a[1] * l.sky)) as f32, (1.0 / (a[2] * l.sky)) as f32, l.sky as f32]);
            v.push([(l.e_f[0] * l.k_sky_f) as f32, (l.e_f[1] * l.k_sky_f) as f32, (l.e_f[2] * l.k_sky_f) as f32, l.k_sky_f as f32]);
            let m: [f32; SUN_BINS] = std::array::from_fn(|i| (l.k_sun_f[i] / l.k_sky_f * l.sky / l.sun[i]) as f32);
            let g: [f32; SUN_BINS] = std::array::from_fn(|i| (l.sky / l.sun[i]) as f32);
            v.push([m[0], m[1], m[2], m[3]]);
            v.push([m[4], m[5], m[6], m[7]]);
            v.push([g[0], g[1], g[2], g[3]]);
            v.push([g[4], g[5], g[6], g[7]]);
        }
        v
    }
}
