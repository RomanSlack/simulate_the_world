//! Where snow lies inside a measured 1 km cell (snow-ice-0013): a rank field from the terrain.
//!
//! SNODAS says how much of a cell is covered (F); this says which part. Every ground cell gets a
//! score from wind shelter, hollows, run-out below cliffs and the day's direct sun, plus the
//! coarse octaves of the cover noise so open flats still break up. The score is turned into a
//! normal rank z within about 1 km, so "covered where z > probit(1 - F)" covers exactly the
//! share F there (rule 4), whatever the score is made of.
//!
//! - Wind: Sx, the largest upwind slope within a search distance (Winstral et al. 2002), 200 m
//!   (the best fit in the glacier study of J. Glaciol. S0022143020000921).
//! - Hollows: height below the neighbourhood mean at 15, 45 and 135 m.
//! - Sun: direct beam over the day with cast shadows, relative to flat open ground.
//!
//! Three nested grids share one anchor on a fixed lat/lon lattice; mips keep the mean rank and the
//! standard deviation they average away, so any footprint gets its expected cover in closed form.

use rayon::prelude::*;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3};

use crate::{GNOISE3_RMS, Octaves, SLOPE_FULL_DEG, SLOPE_START_DEG};

/// Cells per side and cell sizes (m) of the three grids: 6, 18 and 55 km wide.
pub const N: usize = 1536;
pub const CELL_M: [f64; 3] = [4.0, 12.0, 36.0];
/// Finest noise octave (w, 2^(w - 8) m) baked into each grid; the shader adds the finer ones.
pub const BAKED_W: [u32; 3] = [12, 14, 15];
pub const MIPS: u32 = 8;
/// Anchor lattice (degrees): at most 1.4 km from the camera, inside the finest grid's 3 km.
pub const ANCHOR_DEG: f64 = 1.0 / 40.0;
/// Rank blocks are cut between fixed parallels and meridians, a whole number per anchor step, so
/// ground keeps its rank when the grid moves: about this wide (m). Quantiles kept per block.
const BLOCK_M: f64 = 1000.0;
const Q: usize = 33;
/// Encoding: rank z = (r - 0.5) x Z_SPAN, lost standard deviation = g x S_SPAN.
pub const Z_SPAN: f32 = 7.0;
pub const S_SPAN: f32 = 1.5;
const M_PER_DEG: f64 = 111_195.0;
/// Slope (tangent) of the 45 m mean surface up to which ground is an open flat, and from which it
/// is not: 2 and 5 degrees.
const FLAT_SLOPE: [f32; 2] = [0.035, 0.087];
/// Upwind search distance (m).
const SX_M: f32 = 200.0;

/// Ground height (ellipsoidal m) at latitude, longitude (degrees) for a cell size (m).
pub type Ground = dyn Fn(f64, f64, f64) -> f32 + Send + Sync;

#[derive(Clone, Debug, PartialEq)]
pub struct Season {
    /// Drift winds: downwind bearing (degrees) and share.
    pub winds: Vec<(f32, f32)>,
    /// Solar declination (radians).
    pub decl: f64,
    /// 0 midwinter (wind decides) to 1 late melt (sun and depth decide).
    pub melt: f32,
}

impl Season {
    pub fn new(day_of_year: f64, winds: Vec<(f32, f32)>) -> Self {
        let decl = -(23.44f64.to_radians()) * (std::f64::consts::TAU * (day_of_year + 10.0) / 365.25).cos();
        // Wasatch snowpack: peak near 1 April, gone from open slopes by late June; the new
        // season starts in October.
        let t = ((day_of_year - 75.0) / 75.0).clamp(0.0, 1.0) as f32;
        // The sun's say fades over 40 autumn days: no reshuffle of the field in one step.
        let a = ((305.0 - day_of_year) / 40.0).clamp(0.0, 1.0) as f32;
        let melt = t * t * (3.0 - 2.0 * t) * a * a * (3.0 - 2.0 * a);
        // No measured storm wind: the Wasatch storm wind, from the west-northwest (assumption).
        Season { winds: if winds.is_empty() { vec![(115.0, 1.0)] } else { winds }, decl, melt }
    }
}

pub fn anchor(lat_deg: f64, lon_deg: f64) -> (i32, i32) {
    ((lat_deg / ANCHOR_DEG).round() as i32, (lon_deg / ANCHOR_DEG).round() as i32)
}

pub fn anchor_deg(a: (i32, i32)) -> (f64, f64) {
    (a.0 as f64 * ANCHOR_DEG, a.1 as f64 * ANCHOR_DEG)
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// Inverse of `crate::phi`.
pub fn probit(p: f32) -> f32 {
    (2.0 * p.clamp(0.001, 0.999) - 1.0).atanh() / 0.851
}

/// Box mean of radius `r` cells, edges clamped.
fn blur(src: &[f32], n: usize, r: usize) -> Vec<f32> {
    let line = |get: &dyn Fn(usize) -> f32| -> Vec<f32> {
        let mut sum: f64 = (0..=2 * r).map(|k| get(k.saturating_sub(r).min(n - 1)) as f64).sum();
        (0..n)
            .map(|i| {
                let v = sum / (2 * r + 1) as f64;
                sum += get((i + r + 1).min(n - 1)) as f64 - get(i.saturating_sub(r)) as f64;
                v as f32
            })
            .collect()
    };
    let rows: Vec<f32> = (0..n).into_par_iter().flat_map_iter(|y| line(&|x| src[y * n + x])).collect();
    let cols: Vec<f32> = (0..n).into_par_iter().flat_map_iter(|x| line(&|y| rows[y * n + x])).collect();
    (0..n * n).into_par_iter().map(|k| cols[(k % n) * n + k / n]).collect()
}

struct Grid<'a> {
    h: &'a [f32],
    n: usize,
    cell: f32,
}

impl Grid<'_> {
    fn at(&self, x: f32, y: f32) -> f32 {
        let c = |v: f32| (v.round().max(0.0) as usize).min(self.n - 1);
        self.h[c(y) * self.n + c(x)]
    }

    /// Slope (d/d east, d/d north).
    fn grad(&self, x: usize, y: usize) -> (f32, f32) {
        let n = self.n;
        let (x0, x1, y0, y1) = (x.saturating_sub(1), (x + 1).min(n - 1), y.saturating_sub(1), (y + 1).min(n - 1));
        ((self.h[y * n + x1] - self.h[y * n + x0]) / ((x1 - x0) as f32 * self.cell), (self.h[y1 * n + x] - self.h[y0 * n + x]) / ((y1 - y0) as f32 * self.cell))
    }

    /// Winstral's Sx: the largest slope up to the ground upwind, three azimuths 20 deg apart.
    fn sx(&self, x: usize, y: usize, toward_deg: f32) -> f32 {
        let h0 = self.h[y * self.n + x];
        let mut sum = 0.0;
        for da in [-20.0f32, 0.0, 20.0] {
            let (s, c) = (toward_deg + 180.0 + da).to_radians().sin_cos();
            let (mut best, mut d) = (f32::MIN, self.cell.max(6.0));
            while d <= SX_M.max(1.5 * self.cell) {
                best = best.max((self.at(x as f32 + s * d / self.cell, y as f32 + c * d / self.cell) - h0) / d);
                d *= 1.6;
            }
            sum += best;
        }
        sum / 3.0
    }

    /// Direct beam over the day relative to flat open ground.
    fn dose(&self, x: usize, y: usize, suns: &[([f32; 3], f32)]) -> f32 {
        let (gx, gy) = self.grad(x, y);
        let inv = (1.0 + gx * gx + gy * gy).sqrt().recip();
        let h0 = self.h[y * self.n + x];
        let (mut got, mut flat) = (0.0, 0.0);
        for (s, w) in suns {
            flat += w * s[2];
            let c = (s[2] - gx * s[0] - gy * s[1]) * inv;
            if c <= 0.0 {
                continue;
            }
            let mut lit = 1.0f32;
            let mut d = 2.5f32; // cells
            while d < 120.0 && lit > 0.0 {
                let up = self.at(x as f32 + s[0] * d, y as f32 + s[1] * d) - h0;
                // Penumbra and slope error: soft over about 3 degrees.
                lit = lit.min(((s[2] * d * self.cell - up) / (0.05 * d * self.cell) + 0.5).clamp(0.0, 1.0));
                d *= 1.7;
            }
            got += w * c * lit;
        }
        got / flat.max(1e-6)
    }
}

fn suns(lat: f64, decl: f64) -> Vec<([f32; 3], f32)> {
    (-7..=7)
        .filter_map(|k| {
            let ha = f64::from(k) * std::f64::consts::PI / 12.0;
            let up = lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos();
            let east = -decl.cos() * ha.sin();
            let north = lat.cos() * decl.sin() - lat.sin() * decl.cos() * ha.cos();
            (up > 0.03).then(|| ([east as f32, north as f32, up as f32], 0.75f64.powf(1.0 / up) as f32))
        })
        .collect()
}

/// One grid before encoding, row 0 = south.
pub struct Level {
    pub n: usize,
    pub cell_m: f64,
    /// Normal rank: large where snow comes first and stays longest.
    pub z: Vec<f32>,
    /// 0 up to SLOPE_START_DEG, 1 from SLOPE_FULL_DEG.
    pub steep: Vec<f32>,
    /// Direct sun over the day, flat open ground = 1.
    pub dose: Vec<f32>,
}

pub fn bake_level(ground: &Ground, a: (i32, i32), n: usize, cell_m: f64, baked_w: u32, season: &Season) -> Level {
    let (lat0, lon0) = anchor_deg(a);
    let cos0 = lat0.to_radians().cos();
    let at = |k: usize| {
        let (x, y) = (((k % n) as f64 + 0.5 - n as f64 / 2.0) * cell_m, ((k / n) as f64 + 0.5 - n as f64 / 2.0) * cell_m);
        (lat0 + y / M_PER_DEG, lon0 + x / (M_PER_DEG * cos0))
    };
    let h: Vec<f32> = (0..n * n).into_par_iter().map(|k| { let (la, lo) = at(k); ground(la, lo, cell_m) }).collect();
    let g = Grid { h: &h, n, cell: cell_m as f32 };
    let tpi: Vec<(f32, Vec<f32>)> = [15.0f64, 45.0, 135.0]
        .into_iter()
        .filter(|r| *r >= cell_m)
        .map(|r| (r as f32, blur(&h, n, (r / cell_m).round().max(1.0) as usize)))
        .collect();
    // Sun and shelter vary slowly: every second cell, then interpolated.
    let m = n / 2;
    let sun = suns(lat0.to_radians(), season.decl);
    let half: Vec<(f32, f32)> = (0..m * m)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (2 * (k % m), 2 * (k / m));
            let share: f32 = season.winds.iter().map(|w| w.1).sum::<f32>().max(1e-6);
            let sx = season.winds.iter().map(|w| w.1 * g.sx(x, y, w.0).clamp(-0.6, 0.6)).sum::<f32>() / share;
            (g.dose(x, y, &sun), sx)
        })
        .collect();
    let coarse = |k: usize| -> (f32, f32) {
        let (fx, fy) = ((k % n) as f32 * 0.5, (k / n) as f32 * 0.5);
        let (x0, y0) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let p = |i: usize, j: usize| half[(y0 + j).min(m - 1) * m + (x0 + i).min(m - 1)];
        let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        mix(mix(p(0, 0), p(1, 0), tx), mix(p(0, 1), p(1, 1), tx), ty)
    };
    let steep: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (gx, gy) = g.grad(k % n, k / n);
            let c = (1.0 + gx * gx + gy * gy).sqrt().recip();
            ramp(SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos(), c)
        })
        .collect();
    let oct = Octaves::new();
    let used: Vec<usize> = (0..oct.w.len()).filter(|&i| oct.w[i] >= baked_w).collect();
    let rms = used.iter().map(|&i| oct.amp[i] * oct.amp[i]).sum::<f32>().sqrt() * GNOISE3_RMS;
    let melt = season.melt;
    // Open flats: the ground 45 m around tilts less than about 3 degrees.
    let wide = Grid { h: &tpi.iter().find(|t| t.0 == 45.0).unwrap().1, n, cell: cell_m as f32 };
    let flat = |x: usize, y: usize| {
        let (gx, gy) = wide.grad(x, y);
        1.0 - ramp(FLAT_SLOPE[0], FLAT_SLOPE[1], gx.hypot(gy))
    };
    let score: Vec<[f32; 3]> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (k % n, k / n);
            let (dose, sx) = coarse(k);
            let hollow: f32 = tpi.iter().map(|(r, mean)| ((mean[k] - h[k]) / (0.1 * r)).clamp(-1.5, 1.5)).sum::<f32>() * 0.6;
            // Snow shed by a cliff lies below it.
            let (gx, gy) = g.grad(x, y);
            let s = gx.hypot(gy).max(1e-4);
            let above = [12.0f32, 24.0, 42.0]
                .iter()
                .map(|d| {
                    let d = d / g.cell;
                    let c = |v: f32| (v.round().max(0.0) as usize).min(n - 1);
                    steep[c(y as f32 + gy / s * d) * n + c(x as f32 + gx / s * d)]
                })
                .fold(0.0, f32::max)
                * ramp(0.15, 0.5, s);
            let (la, lo) = at(k);
            let p = LatticePoint3::from_metres(ecef(la, lo, h[k] as f64));
            // Snow lies where the noise is low, as in the cover without this field: flats keep their patches.
            let noise = used.iter().map(|&i| oct.amp[i] * gnoise3(&p, oct.w[i], &oct.seed[i]).v).sum::<f32>() / rms;
            let v = (1.0 - 0.45 * melt) * (sx / 0.22 + hollow) + 0.7 * above - (0.25 + 1.0 * melt) * (dose - 1.0) / 0.3 - 0.55 * noise;
            [v, dose, noise]
        })
        .collect();
    let v: Vec<f32> = score.iter().map(|s| s[0]).collect();
    let block = |step_m: f64| step_m / (step_m / BLOCK_M).round().max(1.0) / cell_m;
    // Cliffs and flats stay out of the ranking, so the rest covers its share by itself.
    let out: Vec<f32> = (0..n * n).into_par_iter().map(|k| steep[k].max(flat(k % n, k / n))).collect();
    let mut z = ranks(&v, &out, n, [block(ANCHOR_DEG * M_PER_DEG * cos0), block(ANCHOR_DEG * M_PER_DEG)]);
    // On flats no terrain decides, and ranking the noise alone within 1 km only moves the patches of
    // the plain cover: keep its noise, so flats look the same with and without this field.
    z.par_iter_mut().enumerate().for_each(|(k, z)| *z += (-score[k][2] - *z) * flat(k % n, k / n));
    Level { n, cell_m, z, steep, dose: score.iter().map(|s| s[1]).collect() }
}

/// WGS84 position (m) of a geodetic point.
pub fn ecef(lat_deg: f64, lon_deg: f64, h: f64) -> [f64; 3] {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    let e2 = 0.006_694_379_990_14;
    let v = 6_378_137.0 / (1.0 - e2 * la.sin().powi(2)).sqrt();
    [(v + h) * la.cos() * lo.cos(), (v + h) * la.cos() * lo.sin(), (v * (1.0 - e2) + h) * la.sin()]
}

/// Normal rank of each value among the ranked cells around it (`out` below 0.5: no cliff, no
/// flat): quantiles per block (`side` cells east and north, one corner on the grid centre),
/// blended between the four nearest block centres.
fn ranks(v: &[f32], out: &[f32], n: usize, side: [f64; 2]) -> Vec<f32> {
    let c0 = n as f64 / 2.0;
    // Whole blocks on either side of the centre; the strip outside joins the last one.
    let half = side.map(|s| (c0 / s).floor().max(1.0));
    let b = half.map(|h| 2 * h as usize);
    let table: Vec<[f32; Q]> = (0..b[0] * b[1])
        .into_par_iter()
        .map(|k| {
            let span = |i: usize, a: usize| {
                let e = |i: usize| (c0 + (i as f64 - half[a]) * side[a]).round() as usize;
                let hi = if i + 1 == b[a] { n } else { e(i + 1) };
                (if i == 0 { 0 } else { e(i) })..hi.min(n)
            };
            let mut s: Vec<f32> = Vec::new();
            let mut all: Vec<f32> = Vec::new();
            let step = 1 + side[0] as usize / 160;
            for y in span(k / b[0], 1).step_by(step) {
                for x in span(k % b[0], 0).step_by(step) {
                    all.push(v[y * n + x]);
                    if out[y * n + x] < 0.5 {
                        s.push(v[y * n + x]);
                    }
                }
            }
            let mut s = if s.len() * 5 > all.len() { s } else { all };
            s.sort_unstable_by(f32::total_cmp);
            std::array::from_fn(|q| s[(q * (s.len() - 1) + (Q - 1) / 2) / (Q - 1)])
        })
        .collect();
    let cdf = |t: &[f32; Q], x: f32| -> f32 {
        let i = t.partition_point(|q| *q <= x);
        if i == 0 {
            return 0.0;
        }
        if i >= Q {
            return 1.0;
        }
        (i as f32 - 1.0 + (x - t[i - 1]) / (t[i] - t[i - 1]).max(1e-6)) / (Q - 1) as f32
    };
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let c = |i: usize, a: usize| ((i as f64 + 0.5 - c0) / side[a] + half[a] - 0.5).clamp(0.0, b[a] as f64 - 1.0) as f32;
            let (fx, fy) = (c(k % n, 0), c(k / n, 1));
            let (x0, y0) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let r = |i: usize, j: usize| cdf(&table[(y0 + j).min(b[1] - 1) * b[0] + (x0 + i).min(b[0] - 1)], v[k]);
            let p = (r(0, 0) * (1.0 - tx) + r(1, 0) * tx) * (1.0 - ty) + (r(0, 1) * (1.0 - tx) + r(1, 1) * tx) * ty;
            probit(p)
        })
        .collect()
}

/// RGBA8 mips, finest first: r rank mean, g rank deviation lost inside the texel, b steep share,
/// a sun dose / 2.
pub fn encode(l: &Level, mips: u32) -> Vec<Vec<u8>> {
    let mut m: Vec<[f32; 4]> = (0..l.n * l.n).map(|k| [l.z[k], 0.0, l.steep[k], l.dose[k]]).collect();
    let mut w = l.n;
    let mut out = Vec::new();
    for _ in 0..mips {
        out.push(
            m.iter()
                .flat_map(|t| [t[0] / Z_SPAN + 0.5, t[1].sqrt() / S_SPAN, t[2], 0.5 * t[3]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
                .collect(),
        );
        // g carries the variance while averaging: E[var] + var of the means.
        let half = w / 2;
        m = (0..half * half)
            .into_par_iter()
            .map(|k| {
                let (x, y) = (k % half * 2, k / half * 2);
                let c = [m[y * w + x], m[y * w + x + 1], m[(y + 1) * w + x], m[(y + 1) * w + x + 1]];
                let mean = |f: &dyn Fn(&[f32; 4]) -> f32| c.iter().map(f).sum::<f32>() / 4.0;
                let z = mean(&|t| t[0]);
                [z, (mean(&|t| t[1] + t[0] * t[0]) - z * z).max(0.0), mean(&|t| t[2]), mean(&|t| t[3])]
            })
            .collect();
        w = half;
    }
    out
}

/// Expected cover of a footprint: rank mean `z`, deviation `sd` unresolved in it (CPU twin of the
/// shader). The floor keeps a drift's edge soft, as thin snow lets the ground through.
pub fn cover(f: f32, z: f32, sd: f32) -> f32 {
    if f >= 0.995 {
        return 1.0;
    }
    if f <= 0.0 {
        return 0.0;
    }
    crate::phi((z + probit(f)) / (sd * sd + EDGE_SD * EDGE_SD).sqrt())
}
pub const EDGE_SD: f32 = 0.03;

/// Snow spectral albedo factor for light-absorbing dust: exp(-u sqrt(kappa load)), the form of
/// Kokhanovsky et al. 2018 (The Cryosphere 12, 2371), kappa by an Angstrom law with exponent 3
/// (desert dust, estimate) at 630 / 550 / 445 nm. `load` is dust times grain absorption length,
/// scaled so 0.1 takes green down by 27%.
pub fn dust(load: f32) -> [f32; 3] {
    DUST_KAPPA.map(|k| (-(k * load.max(0.0)).sqrt()).exp())
}
/// Dust load (see [`dust`]) of settled snow in midwinter and at the end of melt: the Wasatch gets
/// spring dust storms from the Great Basin (estimates; optics has the measured spectra).
pub const DUST_WINTER: f32 = 0.004;
pub const DUST_MELT: f32 = 0.10;
pub const DUST_KAPPA: [f32; 3] = [0.665, 1.0, 1.888];

#[cfg(test)]
mod tests {
    use super::*;

    const A: (i32, i32) = (1624, -4468);

    /// Ridges 600 m apart running north-south, a spur system on them, flat to the west.
    fn hills(la: f64, lo: f64, _: f64) -> f32 {
        let (a, o) = anchor_deg(A);
        let (x, y) = ((lo - o) * M_PER_DEG * a.to_radians().cos(), (la - a) * M_PER_DEG);
        let relief = ((x + 500.0) / 400.0).clamp(0.0, 1.0);
        (2500.0 + relief * (110.0 * (x / 95.0).sin() + 40.0 * (y / 60.0).sin())) as f32
    }

    fn level(season: &Season, cell: f64, n: usize) -> Level {
        bake_level(&hills, A, n, cell, BAKED_W[0], season)
    }

    #[test]
    fn covers_the_measured_share_at_every_mip() {
        let s = Season::new(35.0, vec![(90.0, 1.0)]);
        // The ranked ground holds its share: hills everywhere, and hills beside a plain counted
        // from the foot of the ramp (its windward side gets less, the hills behind it more).
        let only = bake_level(&|la, lo, c| hills(la, lo + 0.05, c), A, 512, 4.0, BAKED_W[0], &s);
        let l = level(&s, 4.0, 512);
        for (g, x0) in [(&only, 0.0), (&l, 524.0)] {
            let open: Vec<usize> = (0..g.z.len()).filter(|&k| g.steep[k] < 0.5 && (k % g.n) as f64 * g.cell_m >= x0).collect();
            for f in [0.1f32, 0.3, 0.5, 0.7, 0.9] {
                let mean = open.iter().map(|&k| cover(f, g.z[k], 0.0)).sum::<f32>() / open.len() as f32;
                eprintln!("share: from {x0} m, F {f}: {mean}");
                assert!((mean - f).abs() < 0.03, "F {f}: {mean}");
            }
        }
        // Coarser footprints agree with the fine field over the same ground.
        let m = encode(&l, 6);
        for f in [0.2f32, 0.5, 0.8] {
            let means: Vec<f32> = m
                .iter()
                .map(|t| t.chunks_exact(4).map(|c| cover(f, (c[0] as f32 / 255.0 - 0.5) * Z_SPAN, c[1] as f32 / 255.0 * S_SPAN)).sum::<f32>() / (t.len() / 4) as f32)
                .collect();
            // The closure takes the ranks inside a texel as normal. Lee and windward sides in one
            // 128 m texel are two humps, which costs up to 0.026 there (measured on these hills).
            assert!(means[..5].iter().all(|v| (v - means[0]).abs() < 0.015) && (means[5] - means[0]).abs() < 0.03, "F {f}: {means:?}");
        }
    }

    /// Mean rank over cells picked by slope aspect (gx: rises to the east) on the ridges.
    fn mean_where(l: &Level, pick: impl Fn(f64, f64) -> bool) -> f32 {
        let v: Vec<f32> = (0..l.z.len())
            .filter(|&k| {
                let (x, y) = (((k % l.n) as f64 + 0.5 - l.n as f64 / 2.0) * l.cell_m, ((k / l.n) as f64 + 0.5 - l.n as f64 / 2.0) * l.cell_m);
                x > 0.0 && pick(x, y)
            })
            .map(|k| l.z[k])
            .collect();
        v.iter().sum::<f32>() / v.len() as f32
    }

    #[test]
    fn wind_loads_the_lee_and_strips_crests_in_winter() {
        // Wind blows toward the east: the east faces (falling east, cos < 0) are the lee.
        let l = level(&Season::new(35.0, vec![(90.0, 1.0)]), 4.0, 512);
        let lee = mean_where(&l, |x, _| (x / 95.0).cos() < -0.5);
        let windward = mean_where(&l, |x, _| (x / 95.0).cos() > 0.5);
        let crest = mean_where(&l, |x, _| (x / 95.0).sin() > 0.9);
        let gully = mean_where(&l, |x, _| (x / 95.0).sin() < -0.9);
        assert!(lee > windward + 0.5, "lee {lee} windward {windward}");
        assert!(gully > crest + 1.0, "gully {gully} crest {crest}");
    }

    #[test]
    fn late_snow_lies_on_the_shaded_side() {
        let s = Season::new(150.0, vec![(90.0, 1.0)]);
        assert_eq!(s.melt, 1.0);
        assert!((s.decl.to_degrees() - 21.8).abs() < 0.8);
        let l = level(&s, 4.0, 512);
        // North faces fall to the north: cos(y / 60) < 0.
        let north = mean_where(&l, |_, y| (y / 60.0).cos() < -0.5);
        let south = mean_where(&l, |_, y| (y / 60.0).cos() > 0.5);
        assert!(north > south + 0.25, "north {north} south {south}");
    }

    /// The 12 m grid tells the same story as the 4 m one: no swap of snow and ground between them.
    #[test]
    fn grids_agree_where_they_overlap() {
        let s = Season::new(35.0, vec![(90.0, 1.0)]);
        let (a, b) = (bake_level(&hills, A, 768, 4.0, BAKED_W[0], &s), bake_level(&hills, A, 256, 12.0, BAKED_W[1], &s));
        let pairs: Vec<(f32, f32)> = (20 * 256..236 * 256)
            .filter(|k| (20..236).contains(&(k % 256)))
            .map(|k| {
                let (x, y) = (k % 256 * 3, k / 256 * 3);
                ((0..9).map(|i| a.z[(y + i / 3) * 768 + x + i % 3]).sum::<f32>() / 9.0, b.z[k])
            })
            .collect();
        let n = pairs.len() as f32;
        let (ma, mb) = (pairs.iter().map(|p| p.0).sum::<f32>() / n, pairs.iter().map(|p| p.1).sum::<f32>() / n);
        let c = |f: &dyn Fn(&(f32, f32)) -> f32| pairs.iter().map(f).sum::<f32>() / n;
        let r = c(&|p| (p.0 - ma) * (p.1 - mb)) / (c(&|p| (p.0 - ma).powi(2)) * c(&|p| (p.1 - mb).powi(2))).sqrt();
        assert!(r > 0.85, "correlation {r}");
    }

    /// Ground keeps its rank when the camera crosses an anchor line and the grid jumps.
    #[test]
    fn ranks_do_not_move_with_the_anchor() {
        let s = Season::new(35.0, vec![(90.0, 1.0)]);
        // 12 m cells: one anchor step is 231.65 cells north, so read the second grid between rows.
        let (n, cell) = (768, 12.0);
        let (a, b) = (bake_level(&hills, A, n, cell, BAKED_W[1], &s), bake_level(&hills, (A.0 + 1, A.1), n, cell, BAKED_W[1], &s));
        let step = ANCHOR_DEG * M_PER_DEG / cell;
        let (mut sum, mut flips, mut count) = (0.0, 0, 0);
        for y in 300..700 {
            let row = y as f64 - step;
            let (r, t) = (row.floor() as usize, row.fract() as f32);
            for x in 100..668 {
                let zb = b.z[r * n + x] * (1.0 - t) + b.z[(r + 1) * n + x] * t;
                let d = (cover(0.5, a.z[y * n + x], 0.0) - cover(0.5, zb, 0.0)).abs();
                sum += d;
                flips += i32::from(d > 0.5);
                count += 1;
            }
        }
        let (mean, share) = (sum / count as f32, flips as f32 / count as f32);
        eprintln!("anchor step: cover changes {mean} on average, {share} flips");
        assert!(mean < 0.02 && share < 0.01, "mean {mean} flips {share}");
    }

    #[test]
    fn the_season_turns_without_a_jump() {
        let m = |d: f64| Season::new(d, Vec::new()).melt;
        assert!((0..366).all(|d| (m(f64::from(d)) - m(f64::from(d + 1).min(365.0))).abs() < 0.05));
        assert!(m(170.0) == 1.0 && m(320.0) == 0.0);
    }

    #[test]
    fn dust_reddens() {
        let d = dust(0.1);
        assert!(d[0] > d[1] && d[1] > d[2] && (d[1] - 0.73).abs() < 0.01, "{d:?}");
        assert_eq!(dust(0.0), [1.0; 3]);
    }

    /// Valley floor: the field must not move the patches of the cover without it.
    #[test]
    fn flats_keep_the_plain_cover() {
        let a = anchor(40.701214, -111.858794);
        let l = bake_level(&|_, _, _| 1312.0, a, 256, 4.0, BAKED_W[0], &Season::new(341.0, Vec::new()));
        let oct = Octaves::new();
        let all = oct.amp.iter().map(|a| a * a).sum::<f32>();
        let coarse = (0..oct.w.len()).filter(|&i| oct.w[i] >= BAKED_W[0]).map(|i| oct.amp[i] * oct.amp[i]).sum::<f32>();
        let (la0, lo0) = anchor_deg(a);
        let (mut old, mut new, mut diff) = (0.0, 0.0, 0.0);
        for (k, z) in l.z.iter().enumerate() {
            let (x, y) = (((k % 256) as f64 - 127.5) * 4.0, ((k / 256) as f64 - 127.5) * 4.0);
            let p = LatticePoint3::from_metres(ecef(la0 + y / M_PER_DEG, lo0 + x / (M_PER_DEG * la0.to_radians().cos()), 1312.0));
            let fine = (0..oct.w.len()).filter(|&i| oct.w[i] < BAKED_W[0]).map(|i| oct.amp[i] * gnoise3(&p, oct.w[i], &oct.seed[i]).v).sum::<f32>();
            let c = cover(0.37, (coarse / all).sqrt() * z - fine / GNOISE3_RMS / all.sqrt(), 0.0);
            let (zn, keep) = oct.z(&p, 0.02);
            let o = crate::cover_fine(0.37, zn, keep, 1.0);
            old += o;
            new += c;
            diff += (o - c).abs();
        }
        let n = l.z.len() as f32;
        eprintln!("flat, F 0.37: cover without the field {}, with it {}, mean difference {}", old / n, new / n, diff / n);
        assert!((old - new).abs() / n < 0.02 && diff / n < 0.03);
    }
}
