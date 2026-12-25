//! Snow as a thickness in metres on the terrain (ADR 0176, proposed): the mass balance of one
//! winter on three nested height grids, starting from the measured depth of the 1 km cell.
//!
//! 1. Snowfall is moved by wind inside about 1 km, mass kept: more where the ground upwind stands
//!    higher (Winstral's Sx) and in hollows, less on crests; drifts of 16 to 128 m on flats.
//! 2. Slopes hold only so much: what is over the holding depth slides to the lower neighbours,
//!    highest cell first (the mass-conserving scheme of Gruber 2007, Water Resour. Res. 43,
//!    W06412). Walls shed onto the fans below them.
//! 3. In spring the sun and the air take it off again, most where the day's sun is longest; what
//!    slid into a shaded cleft lasts into summer.
//!
//! The cover is not an input but a result: ground roughness r is distributed as P(r < d) =
//! tanh(d / z), the depletion curve fitted to MODIS (snow-ice-0001), and snow shows where the
//! thickness is over it. Texels store the area mean of thickness and cover, so mips are exact.

use rayon::prelude::*;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3};

use crate::lay::{Grid, Ground, M_PER_DEG, N, Season, anchor_deg, blur, ecef, ramp, suns};
use crate::{GNOISE3_RMS, Octaves};

/// Measured snow at latitude, longitude: depth (m) and age (days since the last fall).
pub type Pack<'a> = dyn Fn(f64, f64) -> (f32, f32) + Send + Sync + 'a;

/// Height scale (m) of the ground's own roughness under grass: clods, thatch, small stones
/// (estimate). The rest of the fitted scale is plants standing out of the snow.
pub const Z_GROUND: f32 = 0.015;
/// On rock walls snow lies on ledges about this deep (m, estimate).
pub const Z_LEDGE: f32 = 0.30;
/// Thickness is stored as sqrt(d / D_MAX).
pub const D_MAX: f32 = 8.0;
/// New snow keeps this much on the ledges of a wall (m, area mean), gone with an age of 6 days
/// (estimate; photos of Sundial: about a quarter white after a storm, 3% in May).
const LEDGE_FRESH: f32 = 0.08;
/// Drift octaves on open ground (w, 2^(w - 8) m): 16 to 128 m, and their strength.
const DRIFT_W: std::ops::RangeInclusive<u32> = 12..=15;
const DRIFT: f32 = 0.22;

/// Greatest thickness (m) that stays on a slope: metres at 35 degrees, a dusting past 60. Between
/// the 50 to 55 degree limit of continuous cover (McClung and Schaerer 2006) and the ledges that
/// keep `ledge_m` on every wall. `coarse_deg` makes up for slope lost to the cell size.
pub fn holds(slope_deg: f32, coarse_deg: f32, ledge_m: f32) -> f32 {
    2.5 * (-(slope_deg + coarse_deg - 35.0) / 6.0).exp() + ledge_m * ramp(85.0, 60.0, slope_deg)
}

/// Wasatch snow depth at the peak (about 1 April) and the depth a flat open field could lose by
/// `day`, at a height above sea (m). Shape from SNOTEL peak dates; numbers are estimates.
fn spring(z: f32, day: f64) -> (f32, f32) {
    let up = (z - 1700.0) / 1100.0;
    (((0.4 + 2.2 * up).clamp(0.0, 3.5)), 5.5 * ((day as f32 - 75.0) / 88.0).max(0.0) * (1.0 - 0.42 * up).clamp(0.2, 1.2))
}

/// One grid, row 0 = south.
pub struct Depth {
    pub n: usize,
    pub cell_m: f64,
    /// Snow thickness (m), area mean of the cell.
    pub d: Vec<f32>,
    /// Share of the cell where the snow is over the ground's roughness.
    pub cover: Vec<f32>,
    /// Cosine of the slope.
    pub cos: Vec<f32>,
    /// Direct sun over the day, flat open ground = 1.
    pub dose: Vec<f32>,
}

/// Height scale of the roughness that snow must bury, from bare soil to a wall.
pub fn roughness(cos: f32) -> f32 {
    Z_GROUND + (Z_LEDGE - Z_GROUND) * ramp(0.77, 0.64, cos)
}

pub fn bake(ground: &Ground, pack: &Pack<'_>, a: (i32, i32), n: usize, cell_m: f64, day: f64, season: &Season) -> Depth {
    let (lat0, lon0) = anchor_deg(a);
    let cos0 = lat0.to_radians().cos();
    let at = |k: usize| {
        let (x, y) = (((k % n) as f64 + 0.5 - n as f64 / 2.0) * cell_m, ((k / n) as f64 + 0.5 - n as f64 / 2.0) * cell_m);
        (lat0 + y / M_PER_DEG, lon0 + x / (M_PER_DEG * cos0))
    };
    let h: Vec<f32> = (0..n * n).into_par_iter().map(|k| { let (la, lo) = at(k); ground(la, lo, cell_m) }).collect();
    let g = Grid { h: &h, n, cell: cell_m as f32 };
    let hollows: Vec<(f32, Vec<f32>)> = [15.0f64, 45.0, 135.0]
        .into_iter()
        .filter(|r| *r >= cell_m)
        .map(|r| (r as f32, blur(&h, n, (r / cell_m).round().max(1.0) as usize)))
        .collect();
    let sun = suns(lat0.to_radians(), season.decl);
    let share: f32 = season.winds.iter().map(|w| w.1).sum::<f32>().max(1e-6);
    // Sun and shelter vary slowly: every second cell.
    let m = n / 2;
    let half: Vec<(f32, f32)> = (0..m * m)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (2 * (k % m), 2 * (k / m));
            (g.dose(x, y, &sun), season.winds.iter().map(|w| w.1 * g.sx(x, y, w.0).clamp(-0.5, 0.5)).sum::<f32>() / share)
        })
        .collect();
    let oct = Octaves::new();
    let used: Vec<usize> = (0..oct.w.len()).filter(|&i| DRIFT_W.contains(&oct.w[i])).collect();
    let rms = used.iter().map(|&i| oct.amp[i] * oct.amp[i]).sum::<f32>().sqrt() * GNOISE3_RMS;
    // 1. Wind, as a factor with mean 1 over about 1 km.
    let wind: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let sx = half[(k / n / 2).min(m - 1) * m + (k % n / 2).min(m - 1)].1;
            let hollow: f32 = hollows.iter().map(|(r, mean)| ((mean[k] - h[k]) / (0.1 * r)).clamp(-1.5, 1.5)).sum();
            let (la, lo) = at(k);
            let p = LatticePoint3::from_metres(ecef(la, lo, h[k] as f64));
            let drift = used.iter().map(|&i| oct.amp[i] * gnoise3(&p, oct.w[i], &oct.seed[i]).v).sum::<f32>() / rms;
            (3.0 * sx + 0.35 * hollow - DRIFT * drift).clamp(-2.0, 1.4).exp()
        })
        .collect();
    let km = (500.0 / cell_m).round() as usize;
    let mean = blur(&wind, n, km);
    let measured: Vec<(f32, f32)> = (0..n * n).into_par_iter().map(|k| { let (la, lo) = at(k); pack(la, lo) }).collect();
    let peak = |k: usize| spring(h[k] + 17.0, day);
    let melt = season.melt;
    let mut d: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let d0 = measured[k].0;
            wind[k] / mean[k] * (d0 + melt * (peak(k).0 - d0).max(0.0))
        })
        .collect();
    // 2. Sloughing, highest cell first.
    let cos: Vec<f32> = (0..n * n).into_par_iter().map(|k| { let (x, y) = g.grad(k % n, k / n); (1.0 + x * x + y * y).sqrt().recip() }).collect();
    let coarse = 3.0 * (cell_m as f32 / 4.0).ln();
    let mut order: Vec<u32> = (0..(n * n) as u32).collect();
    order.par_sort_unstable_by(|a, b| h[*b as usize].total_cmp(&h[*a as usize]).then(a.cmp(b)));
    for &k in &order {
        let k = k as usize;
        let (x, y) = (k % n, k / n);
        let over = d[k] - holds(cos[k].acos().to_degrees(), coarse, LEDGE_FRESH * (-measured[k].1 / 6.0).exp());
        if over <= 0.0 || x == 0 || y == 0 || x == n - 1 || y == n - 1 {
            continue;
        }
        let to: [(usize, f32); 8] = [(k - 1, 1.0), (k + 1, 1.0), (k - n, 1.0), (k + n, 1.0), (k - n - 1, 0.5), (k - n + 1, 0.5), (k + n - 1, 0.5), (k + n + 1, 0.5)]
            .map(|(j, w)| { let f = (h[k] - h[j]).max(0.0) * w; (j, f * f) });
        let sum: f32 = to.iter().map(|t| t.1).sum();
        if sum > 0.0 {
            d[k] -= over;
            to.iter().for_each(|t| d[t.0] += over * t.1 / sum);
        }
    }
    let dose: Vec<f32> = (0..n * n).into_par_iter().map(|k| half[(k / n / 2).min(m - 1) * m + (k % n / 2).min(m - 1)].0).collect();
    // 3. Melt: the air takes a third everywhere, the sun the rest.
    if melt > 0.0 {
        // Where snow is measured, no more than takes the peak down to it.
        d.par_iter_mut().enumerate().for_each(|(k, v)| {
            let ((top, could), d0) = (peak(k), measured[k].0);
            let loss = if d0 > 0.01 { could.min((top - d0).max(0.0)) } else { could };
            *v = (*v - melt * loss * (0.35 + 0.65 * dose[k])).max(0.0);
        });|(k, v)| *v = (*v - melt * peak(k).1 * (0.35 + 0.65 * dose[k])).max(0.0));
        let left = blur(&d, n, km);
        d.par_iter_mut().enumerate().for_each(|(k, v)| {
            if measured[k].0 > 0.01 {
                *v *= (measured[k].0 / left[k].max(1e-3)).clamp(0.3, 3.0);
            }
        });
    }
    let cover = (0..n * n).into_par_iter().map(|k| (d[k] / roughness(cos[k])).tanh()).collect();
    Depth { n, cell_m, d, cover, cos, dose }
}

/// RGBA8 mips, finest first: r sqrt(thickness / D_MAX), g cover, b cosine of the slope, a sun
/// dose / 2. Every level is the area mean of thickness and cover.
pub fn encode(l: &Depth, mips: u32) -> Vec<Vec<u8>> {
    let mut m: Vec<[f32; 4]> = (0..l.n * l.n).map(|k| [l.d[k], l.cover[k], l.cos[k], l.dose[k]]).collect();
    let mut w = l.n;
    let mut out = Vec::new();
    for _ in 0..mips {
        out.push(m.iter().flat_map(|t| [(t[0] / D_MAX).sqrt(), t[1], t[2], 0.5 * t[3]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect());
        let half = w / 2;
        m = (0..half * half)
            .into_par_iter()
            .map(|k| {
                let (x, y) = (k % half * 2, k / half * 2);
                let c = [m[y * w + x], m[y * w + x + 1], m[(y + 1) * w + x], m[(y + 1) * w + x + 1]];
                std::array::from_fn(|i| c.iter().map(|t| t[i]).sum::<f32>() / 4.0)
            })
            .collect();
        w = half;
    }
    out
}

const _: () = assert!(N % 2 == 0);

#[cfg(test)]
mod tests {
    use super::*;

    const A: (i32, i32) = (1624, -4468);
    const CELL: f64 = 4.0;

    /// A plain in the west, then a wall of 65 degrees and 200 m facing west, a plateau behind it.
    fn wall(la: f64, lo: f64, _: f64) -> f32 {
        let (a, o) = anchor_deg(A);
        let (x, y) = ((lo - o) * M_PER_DEG * a.to_radians().cos(), (la - a) * M_PER_DEG);
        let face = (x * 65f64.to_radians().tan()).clamp(0.0, 200.0);
        (2300.0 + face - 0.12 * (-x).clamp(0.0, 400.0) + 0.02 * y) as f32
    }

    fn world(day: f64, d: f32, age: f32) -> Depth {
        bake(&wall, &move |_, _| (d, age), A, 512, CELL, day, &Season::new(day, vec![(90.0, 1.0)]))
    }

    fn mean(l: &Depth, v: &[f32], x0: f64, x1: f64) -> f32 {
        let s: Vec<f32> = (0..v.len())
            .filter(|k| {
                let (x, y) = (((k % l.n) as f64 + 0.5 - l.n as f64 / 2.0) * l.cell_m, (k / l.n) as i32);
                (x0..x1).contains(&x) && (40..470).contains(&y)
            })
            .map(|k| v[k])
            .collect();
        s.iter().sum::<f32>() / s.len() as f32
    }

    #[test]
    fn walls_shed_onto_the_fan_below() {
        let l = world(20.0, 0.6, 10.0);
        let (face, foot, plain) = (mean(&l, &l.d, 16.0, 76.0), mean(&l, &l.d, -24.0, 0.0), mean(&l, &l.d, -700.0, -500.0));
        assert!(face < 0.1 && foot > 1.3 * plain, "face {face} foot {foot} plain {plain}");
        assert!(mean(&l, &l.cover, 16.0, 76.0) < 0.3 && mean(&l, &l.cover, -700.0, -500.0) > 0.98);
    }

    #[test]
    fn snow_is_moved_not_made() {
        let l = world(20.0, 0.6, 10.0);
        let total = mean(&l, &l.d, -900.0, 900.0);
        assert!((total - 0.6).abs() < 0.05, "{total}");
    }

    #[test]
    fn a_thin_fall_covers_open_ground() {
        // Valley floor of 2026-12-07: 4.2 cm.
        let l = world(341.0, 0.042, 1.5);
        let c = mean(&l, &l.cover, -900.0, -400.0);
        assert!(c > 0.93, "{c}");
    }

    #[test]
    fn mips_keep_cover_and_thickness() {
        let l = world(20.0, 0.3, 1.5);
        let m = encode(&l, 7);
        let mean = |t: &[u8], c: usize, f: fn(f32) -> f32| t.chunks_exact(4).map(|p| f(f32::from(p[c]) / 255.0)).sum::<f32>() / (t.len() / 4) as f32;
        for t in &m {
            assert!((mean(t, 1, |v| v) - mean(&m[0], 1, |v| v)).abs() < 0.004);
            assert!((mean(t, 0, |v| v * v * D_MAX) - mean(&m[0], 0, |v| v * v * D_MAX)).abs() < 0.01);
        }
    }

    #[test]
    fn june_leaves_little_and_only_where_it_gathered() {
        let l = world(163.0, 0.0, 63.0);
        let share = mean(&l, &l.cover, -900.0, 900.0);
        assert!(share < 0.05, "{share}");
    }

    /// The next grid takes over where the finer one ends, so both must hold the same snow there.
    #[test]
    fn grids_agree_at_the_hand_over() {
        let at = |cell: f64, n: usize| bake(&wall, &|_, _| (0.6, 1.0), A, n, cell, 20.0, &Season::new(20.0, vec![(90.0, 1.0)]));
        let l = [at(4.0, 768), at(12.0, 256)];
        for (name, x0, x1) in [("wall", 12.0, 84.0), ("fan", -60.0, 0.0), ("plain", -900.0, -500.0), ("all", -900.0, 900.0)] {
            let v = |f: &dyn Fn(&Depth) -> f32| (f(&l[0]), f(&l[1]));
            let (d, c) = (v(&|g| band(g, &g.d, x0, x1)), v(&|g| band(g, &g.cover, x0, x1)));
            eprintln!("hand-over {name}: thickness {d:?} cover {c:?}");
            assert!((c.0 - c.1).abs() < 0.10, "{name} cover {c:?}");
            assert!((d.0 - d.1).abs() < 0.10 * d.0.max(0.3), "{name} thickness {d:?}");
        }
    }

    /// Mean over the middle 1 km north-south, x0 to x1 metres east.
    fn band(l: &Depth, v: &[f32], x0: f64, x1: f64) -> f32 {
        let s: Vec<f32> = (0..v.len())
            .filter(|k| {
                let c = |i: usize| (i as f64 + 0.5 - l.n as f64 / 2.0) * l.cell_m;
                (x0..x1).contains(&c(k % l.n)) && c(k / l.n).abs() < 500.0
            })
            .map(|k| v[k])
            .collect();
        s.iter().sum::<f32>() / s.len() as f32
    }
}
