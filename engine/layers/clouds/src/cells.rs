//! The cumulus population (scout-clouds): which clouds exist, how wide and how tall.
//!
//! The Gaussian coverage field puts 87% of its variance into the 8 and 4 km octaves, so at fair
//! weather cover it makes a few plates several km wide (33 clouds in 40 x 40 km at cover 0.09,
//! 90% of the cloudy area in clouds over 1.6 km). Shallow cumulus counts fall with size as
//! l^-1.70 up to a scale break at 0.4 to 1.25 km and faster above it (Neggers, Jonker and
//! Siebesma 2003, J. Atmos. Sci. 60, 1060). Here clouds are a planet-fixed set of balls with a
//! power-law radius, each a parent with smaller lobes on its rim, stored as a distance to the nearest
//! surface in the free alpha channel of the puff volume and fetched at two scales. Distances
//! are in metres, so height, puffs and skipping need no assumed noise gradient.
//!
//! The cover of the snapshot is kept: the threshold is the quantile of the distance field at the
//! local cover, which the 8 and 4 km octaves modulate (`MESO` of their conditional cover).

use stw_procgen_core::{LayerSeed, pcg4d};

use crate::density::smoothstep;
use crate::noise::{N_CHANNELS, OctaveXf, VOL_N, octave_xf, sample_volume};

/// Period (m) of the two fetches: cloud radii of 375 m to 2 km, and 70 to 375 m.
pub const CELL_PERIOD_M: [f64; 2] = [24_000.0, 4_500.0];
/// Dome of each fetch: top height above the base = sqrt(distance from the edge x this).
pub const CELL_DOME_M: [f64; 2] = [1500.0, 450.0];
/// Share of the mesoscale (8 and 4 km octave) contrast of cover kept.
pub const MESO: f64 = 0.45;
/// Small clouds away from a large one are this much (m) narrower: most small cumulus stand in the
/// neighbourhood of a large one, and scattered crumbs read as noise.
pub const LONE_M: f64 = 90.0;
/// Entries of the threshold table over cover 0 to 1.
pub const THR_N: usize = 257;
/// Stored distance (periods) = q / CELL_Q - CELL_BIAS.
pub const CELL_Q: f64 = 1300.0;
pub const CELL_BIAS: f64 = 0.1;

const PARENTS: u32 = 700;
const LOBES: u32 = 6;
const TAG_CELL: u32 = 0xC500_0000;

fn unit(s: u32) -> f64 {
    f64::from(s) * (1.0 / 4_294_967_296.0)
}

/// The two fetch transforms, applied to the column position (as the coverage octaves).
pub fn transforms(ls: &LayerSeed) -> [OctaveXf; 2] {
    std::array::from_fn(|k| {
        let mut o = octave_xf(ls, TAG_CELL, 0, k as u32, CELL_PERIOD_M[k], CELL_PERIOD_M[k], 3);
        o.inv_period_m = 1.0 / CELL_PERIOD_M[k];
        o
    })
}

/// Balls (centre, radius, in periods): count of parents falls as R^-3 between 1/64 and 1/12
/// of the period, one power steeper than on a plane section.
fn balls(ls: &LayerSeed) -> Vec<[f64; 4]> {
    let base = ls.seed4_cell([TAG_CELL, 0, 1], 0);
    let mut out = Vec::with_capacity((PARENTS * (LOBES + 1)) as usize);
    for i in 0..PARENTS {
        let h = pcg4d([i, 0, base[0], base[1]]).map(unit);
        let u = (f64::from(i) + 0.5) / f64::from(PARENTS);
        let r = 1.0 / (4096.0 + u * (144.0 - 4096.0)).sqrt();
        out.push([h[0], h[1], h[2], 0.72 * r]);
        for k in 1..=LOBES {
            let a = pcg4d([i, k, base[0], base[1]]).map(unit);
            let b = pcg4d([i, k, base[2], base[3]]).map(unit);
            let v = [a[0], a[1], a[2]].map(|x| 2.0 * x - 1.0);
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            let d = r * (0.45 + 0.4 * a[3]) / n;
            out.push([h[0] + d * v[0], h[1] + d * v[1], h[2] + d * v[2], r * (0.28 + 0.27 * b[0])]);
        }
    }
    out
}

/// Writes the distance to the nearest ball surface (positive inside) into channel 3 of a
/// 128^3 RGBA8 volume: integer hashes and f64 basic operations only, bit-identical everywhere.
pub fn fill(ls: &LayerSeed, volume: &mut [u8]) {
    let n = VOL_N as i64;
    for [cx, cy, cz, r] in balls(ls) {
        let reach = r + CELL_BIAS;
        let span = |c: f64| ((c - reach) * n as f64).floor() as i64..=((c + reach) * n as f64).ceil() as i64;
        let d2 = |i: i64, c: f64| ((i as f64 + 0.5) / n as f64 - c).powi(2);
        for z in span(cz) {
            for y in span(cy) {
                let dzy = d2(z, cz) + d2(y, cy);
                if dzy >= reach * reach {
                    continue;
                }
                let row = ((z.rem_euclid(n) * n + y.rem_euclid(n)) * n) as usize;
                for x in span(cx) {
                    let v = reach - (dzy + d2(x, cx)).sqrt();
                    if v > 0.0 {
                        let t = &mut volume[(row + x.rem_euclid(n) as usize) * N_CHANNELS + 3];
                        *t = (*t).max((v * CELL_Q).round().min(255.0) as u8);
                    }
                }
            }
        }
    }
}

/// Distances (m) of the two fetches at column position `x` (m), before the threshold.
pub fn distances(puffs: &[u8], xf: &[OctaveXf; 2], x: [f64; 3]) -> [f64; 2] {
    xf.map(|o| o.amp * (sample_volume(puffs, o.apply(x), [3])[0] / CELL_Q - CELL_BIAS))
}

/// 1 at and inside a large cloud, 0 from 700 m outside it; `a` = distance (m) inside its edge.
pub fn near(a: f64) -> f64 {
    smoothstep(-700.0, 0.0, a)
}

/// Threshold at which a column with distances `a`, `b` (m) is on the edge of a cloud. The small
/// clouds' distance b - t - LONE_M (1 - near(a - t)) falls as t grows, so there is one root.
fn edge_threshold(a: f64, b: f64) -> f64 {
    if b <= a {
        return a;
    }
    let (mut lo, mut hi) = (b - LONE_M, b);
    for _ in 0..16 {
        let t = 0.5 * (lo + hi);
        if b - t - LONE_M * (1.0 - near(a - t)) > 0.0 { lo = t } else { hi = t }
    }
    a.max(lo)
}

/// Quantiles of `edge_threshold`: entry j is exceeded by a fraction j / 256 of
/// the area.
pub fn thresholds(ls: &LayerSeed, puffs: &[u8], xf: &[OctaveXf; 2]) -> Vec<f64> {
    let base = ls.seed4_cell([TAG_CELL, 0, 2], 0);
    let m = 1u32 << 19;
    let mut v: Vec<f64> = (0..m)
        .map(|i| {
            let [a, b] = [0u32, 1].map(|k| {
                let h = pcg4d([i, k, base[0], base[1]]).map(unit);
                xf[k as usize].amp * (sample_volume(puffs, [h[0], h[1], h[2]], [3])[0] / CELL_Q - CELL_BIAS)
            });
            edge_threshold(a, b)
        })
        .collect();
    v.sort_by(|a, b| b.total_cmp(a));
    (0..THR_N).map(|j| v[(j * m as usize / (THR_N - 1)).min(m as usize - 1)]).collect()
}

/// Threshold (m) at cover `p`; below the first entry it keeps rising, so the last clouds shrink away.
pub fn threshold(table: &[f64], p: f64) -> f64 {
    let t = p.clamp(0.0, 1.0) * (THR_N - 1) as f64;
    if t < 1.0 {
        return table[1] + (1.0 / t.max(1e-3) - 1.0) * 80.0;
    }
    let i = (t as usize).min(THR_N - 2);
    table[i] + (table[i + 1] - table[i]) * (t - i as f64)
}

/// Distance (m) inside the dome of a cloud at height `hz`, `s` inside its edge: the parabola's
/// normal distance, never nearer than the outline or the cap (`top`, m above the base).
pub fn dome(s: f64, hz: f64, k: usize, top: f64) -> f64 {
    let slope = 2.0 * hz / CELL_DOME_M[k];
    ((s - 0.5 * hz * slope) / (1.0 + slope * slope).sqrt()).min(s).min(top - hz)
}

#[cfg(test)]
mod tests {
    use crate::{CloudNoise, NP_WORLD_SEED, density::R_COV, layer_seed};

    /// The population covers the share of the planet the snapshot asks for.
    #[test]
    fn population_keeps_the_cover() {
        let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
        for fc in [0.05, 0.1, 0.3, 0.6] {
            let n = 60_000;
            let hit = (0..n)
                .filter(|&i| {
                    // golden-angle spiral over the sphere
                    let z = 1.0 - (2.0 * f64::from(i) + 1.0) / f64::from(n);
                    let (s, c) = (f64::from(i) * 2.399_963_229_728_653).sin_cos();
                    let r = (1.0 - z * z).sqrt();
                    let d = noise.cell_distances(0, [r * c * R_COV, r * s * R_COV, z * R_COV], fc, 0.0, 10.0);
                    d[0].max(d[1]) > 0.0
                })
                .count();
            let got = hit as f64 / f64::from(n);
            println!("cover {fc}: {got:.4}");
            assert!((got / fc - 1.0).abs() < 0.08, "cover {fc}: generated {got}");
        }
    }
}
