//! CPU twin of `shaders/thicket.slang`: one field for where brush ends, near and far
//! (docs/research/rivals-brush-2026-12-25.md).

use crate::GNOISE3_RMS;
use crate::near::{noise_cdf, phi_inv};
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};

/// Clone cell in 2^-8 m units: 12 m. The ground cuts a lattice of cells into pieces of about
/// L^2 / 1.46 = 99 m2; oak clones measured 110 m2 (Chalmers and Nadkarni 2015, cover-pattern.md).
pub const CELL: i32 = 3072;
/// Half width of a border (m): with the crowns' own scatter it falls from 80 to 20% cover in about
/// 4.7 m (cover-pattern.md, median of 1,100 to 2,000 borders).
pub const EDGE_M: f32 = 1.6;
/// Deepest a point can be, in edges.
pub const REACH: f32 = 2.5;
/// How fast a clone comes in as the share passes its hash: full within 1 / GROWTH.
pub const GROWTH: f32 = 12.0;
/// Variance share of the 32 and 64 m octaves, which gather clones into thickets.
pub const COARSE: f32 = 0.35;
/// Largest additive weight of a clone (m).
pub const WEIGHT_M: f32 = 2.5;

/// `STW_SHRUBS_FIELD=1`: this field in `shrubs.surface` and `NearPlacement::place`; else the noise alone.
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("STW_SHRUBS_FIELD").as_deref() == Ok("1"))
}

/// Depth in a thicket, in the units of `noise_cdf` (0 at the border), at a point of the ground.
/// `oct`: the patch noise's octaves (`pass::seeds`), `foot`: metres a pixel, 0 for the plants themselves.
pub fn field(lp: &LatticePoint3, oct: &[(u32, f32, OctaveSeed3)], seed: [u32; 3], foot: f32, zt: f32) -> f32 {
    let (mut y, mut kept) = (0.0, 0.0);
    for (w, _, sd) in &oct[4..6] {
        let mk = ((2f32.powi(*w as i32 - 8) / foot.max(1e-6) - 2.0) * 0.5).clamp(0.0, 1.0);
        kept += 0.5 * mk * mk;
        y += mk * gnoise3(lp, *w, sd).v;
    }
    let z = ((0.5 * COARSE).sqrt() / GNOISE3_RMS * y - zt) / (1.0 - COARSE * kept).sqrt();
    let hold = noise_cdf(z);
    let lam = CELL as f32 / 256.0;
    let far = ((2.0 * lam / foot.max(1e-6) - 1.0) * 0.5).clamp(0.0, 1.0);
    let c = lp.p.map(|v| v.div_euclid(CELL));
    let q: [f32; 3] = std::array::from_fn(|i| ((lp.p[i] - c[i] * CELL) as f32 + lp.sub[i]) / 256.0);
    let u = |x: u32| (x >> 8) as f32 / 16_777_216.0;
    let reach = REACH * EDGE_M;
    let (mut a, mut d) = (1e9f32, 1e9f32);
    for k in 0..27 {
        let o = [k % 3 - 1, (k / 3) % 3 - 1, k / 9 - 1];
        let h = pcg3d(std::array::from_fn(|i| (c[i] + o[i]) as u32 ^ [seed[1], seed[0], seed[2]][i]));
        let g = pcg3d(std::array::from_fn(|i| h[i] ^ seed[i]));
        let l = (0..3).map(|i| (q[i] - (o[i] as f32 + u(h[i])) * lam).powi(2)).sum::<f32>().sqrt();
        let w = l - WEIGHT_M * u(g[1]);
        let v = (reach * GROWTH * (hold - u(g[0]))).clamp(-reach, reach);
        a = a.min(w - v);
        d = d.min(w + v);
    }
    let far = far * EDGE_M / (EDGE_M * EDGE_M + 0.0625 * foot * foot).sqrt();
    z + ((d - a) * 0.5 / EDGE_M - z) * far
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::seeds;
    use glam::DVec3;

    fn ground(e: f64, n: f64) -> LatticePoint3 {
        let up = stw_planet_shape::normal_from_geodetic(40.62f64.to_radians(), (-111.79f64).to_radians());
        let c = stw_planet_shape::geodetic_to_ecef(40.62f64.to_radians(), (-111.79f64).to_radians(), 1700.0);
        let east = DVec3::Z.cross(up).normalize();
        LatticePoint3::from_metres((c + east * e + up.cross(east) * n).to_array())
    }

    #[test]
    fn shader_constants_match() {
        let src = include_str!("../shaders/thicket.slang");
        for (name, v) in [("CELL", CELL as f32), ("EDGE_M", EDGE_M), ("REACH", REACH), ("GROWTH", GROWTH), ("COARSE", COARSE), ("WEIGHT_M", WEIGHT_M)] {
            let line = src.lines().find(|l| l.contains(&format!(" THICKET_{name} = "))).unwrap_or_else(|| panic!("no {name}"));
            let x: f32 = line.split_once("= ").unwrap().1.split(';').next().unwrap().parse().unwrap();
            assert_eq!(x, v, "{name}");
        }
    }

    /// The thickets hold the share of the ground they are asked for, at every footprint, so the
    /// far form's mean is the near form's.
    #[test]
    fn the_field_holds_its_share_at_every_distance() {
        let (oct, seed) = seeds();
        for share in [0.1f32, 0.3, 0.5, 0.7, 0.9] {
            let mean = |foot: f32| {
                let n = 220;
                (0..n * n).map(|k| noise_cdf(field(&ground((k % n) as f64 * 7.3, (k / n) as f64 * 7.3), &oct, seed, foot, phi_inv(1.0 - share)))).sum::<f32>() / (n * n) as f32
            };
            let m = [0.0f32, 1.0, 4.0, 10.0, 20.0].map(mean);
            eprintln!("share {share}: {m:.3?} at 0, 1, 4, 10, 20 m a pixel");
            assert!(m.iter().all(|x| (x - share).abs() < 0.03), "{share}: {m:?}");
        }
    }

    /// No seams: neighbouring points and neighbouring thresholds give neighbouring memberships. Steps of a
    /// few percent stay where a clone enters the 27 cells.
    #[test]
    fn the_field_is_continuous() {
        let (oct, seed) = seeds();
        let mut worst = [0f32; 2];
        for k in 0..120_000 {
            let (e, n, zt) = ((k % 300) as f64 * 3.7, (k / 300) as f64 * 5.3, (k % 17) as f32 * 0.2 - 1.6);
            let f = |de: f64, dz: f32| noise_cdf(field(&ground(e + de, n), &oct, seed, 0.0, zt + dz));
            let x = f(0.0, 0.0);
            worst[0] = worst[0].max((f(0.05, 0.0) - x).abs());
            worst[1] = worst[1].max((f(0.0, 0.002) - x).abs());
        }
        eprintln!("largest step over 5 cm {:.4}, over 0.002 of the threshold {:.4}", worst[0], worst[1]);
        assert!(worst[0] < 0.05 && worst[1] < 0.05, "{worst:?}");
    }
}
