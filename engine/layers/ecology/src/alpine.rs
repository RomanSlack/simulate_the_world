//! Alpine ground cover: glacier-polished slabs, talus, turf and lasting snow above the closed
//! forest (ADR 0107).
//!
//! [`bake`] turns terrain heights into eight landform weights on a planar grid whose anchor is a
//! fixed lat/lon lattice point, so the field is a function of (anchor, terrain) alone and never
//! of the camera. `shaders/alpine.slang` adds the planet-fixed detail below 4 m and shades it.

use rayon::prelude::*;

/// Grid cells per side.
pub const N: usize = 2048;
/// Cell size, metres.
pub const STEP_M: f64 = 4.0;
/// Mip levels (4 m to 128 m, area means).
pub const MIPS: u32 = 6;
/// Anchor lattice, degrees. The grid reaches 4.1 km from an anchor at most 1.8 km away.
pub const ANCHOR_DEG: f64 = 1.0 / 40.0;
/// Ellipsoidal height where the alpine ground starts and where it is complete, metres.
/// Glaciated Wasatch basin floors lie at 2,600 to 3,050 m; Mount Olympus tops out at 2,751 m.
pub const ZONE_M: (f32, f32) = (2_760.0, 2_920.0);
/// The same ground lower down, where valley ice scoured it: basin floors above the first range
/// that have ground above the second range within [`ICE_REACH_M`] (the last glacial snowline of
/// the Wasatch lay near 2,700 to 2,900 m). Lake Blanche (2,686 m, under Sundial Peak) is one;
/// nothing around Mount Olympus reaches the source height.
const ICE_FLOOR_M: (f32, f32) = (2_560.0, 2_660.0);
const ICE_SOURCE_M: (f32, f32) = (2_960.0, 3_060.0);
const ICE_REACH_M: f64 = 1_500.0;

const M_PER_DEG: f64 = 111_195.0;

/// Nearest anchor (integer lattice index) to a point in degrees.
pub fn anchor(lat: f64, lon: f64) -> (i32, i32) {
    ((lat / ANCHOR_DEG).round() as i32, (lon / ANCHOR_DEG).round() as i32)
}

pub fn anchor_deg(a: (i32, i32)) -> (f64, f64) {
    (a.0 as f64 * ANCHOR_DEG, a.1 as f64 * ANCHOR_DEG)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Box mean of radius `r` cells, edges clamped (summed rows, then columns).
fn blur(src: &[f32], n: usize, r: usize) -> Vec<f32> {
    let line = |get: &dyn Fn(usize) -> f32| -> Vec<f32> {
        let mut sum = (0..=2 * r).map(|k| get(k.saturating_sub(r)) as f64).sum::<f64>();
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
    let mut out = vec![0.0; n * n];
    out.par_chunks_mut(n).enumerate().for_each(|(y, o)| (0..n).for_each(|x| o[x] = cols[x * n + y]));
    out
}

/// Highest ground within [`ICE_REACH_M`] of each block of `b` by `b` cells, and the blocks per side.
fn highest_near(h: &[f32], n: usize, b: usize) -> (Vec<f32>, usize) {
    let m = n / b;
    let top: Vec<f32> = (0..m * m)
        .into_par_iter()
        .map(|k| (0..b * b).map(|c| h[(k / m * b + c / b) * n + k % m * b + c % b]).fold(f32::MIN, f32::max))
        .collect();
    let r = (ICE_REACH_M / (STEP_M * b as f64)).ceil() as i32;
    let near = (0..(m * m) as i32)
        .into_par_iter()
        .map(|k| {
            let (x, y, m) = (k % m as i32, k / m as i32, m as i32);
            let mut v = f32::MIN;
            for j in (y - r).max(0)..=(y + r).min(m - 1) {
                for i in (x - r).max(0)..=(x + r).min(m - 1) {
                    if (i - x).pow(2) + (j - y).pow(2) <= r * r {
                        v = v.max(top[(j * m + i) as usize]);
                    }
                }
            }
            v
        })
        .collect();
    (near, m)
}

/// Two RGBA8 layers with [`MIPS`] mips each, layer-major:
/// layer 0 = rock score, talus, snow persistence, wetness;
/// layer 1 = zone weight, ice flow direction east and north (0.5 + 0.5 x), tree-island score.
/// `None` where nothing within the grid reaches the alpine zone. `height(lat, lon)` in degrees
/// returns ellipsoidal metres.
pub fn bake(height: &(dyn Fn(f64, f64) -> f32 + Sync), a: (i32, i32), n: usize) -> Option<Vec<u8>> {
    let (lat0, lon0) = anchor_deg(a);
    let at = |x: f64, y: f64| (lat0 + y / M_PER_DEG, lon0 + x / (M_PER_DEG * lat0.to_radians().cos()));
    let half = n as f64 / 2.0;
    let high = (0..64 * 64).into_par_iter().any(|k| {
        let c = |i: usize| (i as f64 + 0.5) / 64.0 * 2.0 * half * STEP_M - half * STEP_M;
        let (la, lo) = at(c(k % 64), c(k / 64));
        height(la, lo) > ZONE_M.0
    });
    if !high {
        return None;
    }
    let h: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (la, lo) = at((((k % n) as f64) + 0.5 - half) * STEP_M, (((k / n) as f64) + 0.5 - half) * STEP_M);
            height(la, lo)
        })
        .collect();
    let (h12, h40, h120) = (blur(&h, n, 3), blur(&blur(&h, n, 8), n, 5), blur(&blur(&h, n, 24), n, 16));
    let grad = |f: &[f32], x: usize, y: usize, r: usize| {
        let (x0, x1, y0, y1) = (x.saturating_sub(r), (x + r).min(n - 1), y.saturating_sub(r), (y + r).min(n - 1));
        let s = STEP_M as f32;
        ((f[y * n + x1] - f[y * n + x0]) / ((x1 - x0) as f32 * s), (f[y1 * n + x] - f[y0 * n + x]) / ((y1 - y0) as f32 * s))
    };
    let deg = |g: (f32, f32)| g.0.hypot(g.1).atan().to_degrees();
    let cliff: Vec<f32> = (0..n * n).into_par_iter().map(|k| smooth(37.0, 50.0, deg(grad(&h, k % n, k / n, 1)))).collect();
    const B: usize = 16;
    let (near, m) = highest_near(&h, n, B);
    let source = |x: usize, y: usize| {
        let c = |v: usize| ((v as f32 + 0.5) / B as f32 - 0.5).clamp(0.0, (m - 1) as f32);
        let (u, v) = (c(x), c(y));
        let (i, j) = (u as usize, v as usize);
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |i: usize, j: usize| smooth(ICE_SOURCE_M.0, ICE_SOURCE_M.1, near[j.min(m - 1) * m + i.min(m - 1)]);
        (at(i, j) * (1.0 - fu) + at(i + 1, j) * fu) * (1.0 - fv) + (at(i, j + 1) * (1.0 - fu) + at(i + 1, j + 1) * fu) * fv
    };
    let cells: Vec<[u8; 8]> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (k % n, k / n);
            let (t12, t40, t120) = (h[k] - h12[k], h[k] - h40[k], h[k] - h120[k]);
            let g = grad(&h40, x, y, 2);
            let slope = deg(g);
            let len = g.0.hypot(g.1).max(1e-4);
            // cliffs uphill feed the talus
            let mut above = 0.0f32;
            for step in [5.0f32, 11.0, 19.0, 30.0, 44.0] {
                let q = |c: usize, d: f32| (c as f32 + d / len * step).round().clamp(0.0, (n - 1) as f32) as usize;
                above = above.max(cliff[q(y, g.1) * n + q(x, g.0)] * (1.0 - step / 60.0));
            }
            let rock = 0.40 + 0.30 * t12.clamp(-1.0, 1.0) + 0.24 * (t40 / 2.5).clamp(-1.0, 1.0) + 0.55 * cliff[k];
            let band = smooth(17.0, 27.0, slope) * (1.0 - smooth(38.0, 46.0, slope));
            let talus = band * (0.42 + 0.58 * above) + 0.30 * above * (1.0 - band);
            let north = (-g.1 / len) * smooth(8.0, 25.0, slope);
            let snow = 0.42 * (-t40 / 3.5).clamp(-0.6, 1.0) + 0.25 * (-t120 / 12.0).clamp(-0.6, 1.0)
                + 0.18 * north + 0.18 * above + 0.12 * smooth(2_900.0, 3_300.0, h[k]);
            let wet = (1.0 - smooth(5.0, 17.0, slope)) * smooth(0.8, -1.2, t40);
            // Wind and cold air decide where trees hold on: convex, rocky, sheltered from
            // avalanche tracks, thinning out toward 3,300 m.
            let islands = (0.45 + 0.35 * (t40 / 2.0).clamp(-1.0, 1.0) + 0.20 * (t120 / 8.0).clamp(-1.0, 1.0))
                * (1.0 - smooth(3_080.0, 3_330.0, h[k]));
            let f = grad(&h120, x, y, 8);
            let fl = f.0.hypot(f.1).max(1e-4);
            let scoured = smooth(ICE_FLOOR_M.0, ICE_FLOOR_M.1, h[k]) * (1.0 - smooth(24.0, 34.0, deg(f))) * source(x, y);
            let zone = smooth(ZONE_M.0, ZONE_M.1, h[k]).max(scoured);
            [rock, talus, snow.max(0.0), wet, zone, 0.5 - 0.5 * f.0 / fl, 0.5 - 0.5 * f.1 / fl, islands]
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect();
    let mut out = Vec::new();
    for layer in 0..2 {
        let mut m: Vec<[u8; 4]> = cells.iter().map(|c| std::array::from_fn(|i| c[layer * 4 + i])).collect();
        let mut w = n;
        for _ in 0..MIPS {
            out.extend(m.iter().flatten());
            let half = w / 2;
            m = (0..half * half)
                .map(|k| {
                    let (x, y) = (k % half * 2, k / half * 2);
                    std::array::from_fn(|c| {
                        ([(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|&(i, j)| m[(y + j) * w + x + i][c] as u32).sum::<u32>() + 2).div_euclid(4) as u8
                    })
                })
                .collect();
            w = half;
        }
    }
    Some(out)
}

/// One tree of a tree island (treeline spruce and fir grow in clumps around an old centre by
/// layering, taller inside, pruned to mats at the windward edge and toward the upper limit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandTree {
    pub lat: f64,
    pub lon: f64,
    pub h: f64,
    pub height_m: f32,
    pub seed: u32,
    /// Engelmann spruce, else subalpine fir.
    pub spruce: bool,
}

/// Island lattice, degrees (about 22 m by 21 m at 40.6 N): at most one island per cell.
const ISLAND_LAT: f64 = 1.0 / 5_000.0;
const ISLAND_LON: f64 = 1.0 / 4_000.0;
/// Upper limits (ellipsoidal m): where trees start to shorten, and the last mats.
pub const TREELINE_M: (f32, f32) = (3_030.0, 3_300.0);

fn hash(a: i32, b: i32, c: u32) -> u32 {
    let mut h = (a as u32).wrapping_mul(73_856_093) ^ (b as u32).wrapping_mul(19_349_663) ^ c.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Smooth noise in [0, 1] over `n` by `n` lattice cells.
fn patch(i: i32, j: i32, n: i32, seed: u32) -> f32 {
    let (ci, cj) = (i.div_euclid(n), j.div_euclid(n));
    let s = |k: i32| smooth(0.0, 1.0, k.rem_euclid(n) as f32 / n as f32);
    let (u, v) = (s(i), s(j));
    let c = |a: i32, b: i32| unit(hash(ci + a, cj + b, seed));
    (c(0, 0) * (1.0 - u) + c(1, 0) * u) * (1.0 - v) + (c(0, 1) * (1.0 - u) + c(1, 1) * u) * v
}

/// Trees of the islands within `radius_m` of (lat, lon) degrees: a function of the lattice cell
/// and the ground only. `height` as in [`bake`]; `wet(lat, lon, h)` is standing water.
pub fn islands(height: &(dyn Fn(f64, f64) -> f64 + Sync), wet: &(dyn Fn(f64, f64, f64) -> bool + Sync), lat: f64, lon: f64, radius_m: f64) -> Vec<IslandTree> {
    let coslat = lat.to_radians().cos();
    let (ri, rj) = ((radius_m / M_PER_DEG / ISLAND_LAT).ceil() as i32, (radius_m / (M_PER_DEG * coslat) / ISLAND_LON).ceil() as i32);
    let (i0, j0) = ((lat / ISLAND_LAT).floor() as i32, (lon / ISLAND_LON).floor() as i32);
    (i0 - ri..=i0 + ri)
        .into_par_iter()
        .flat_map_iter(|i| {
            let mut out = Vec::new();
            for j in j0 - rj..=j0 + rj {
                let hs = hash(i, j, 101);
                let (la, lo) = ((i as f64 + 0.15 + 0.7 * unit(hash(i, j, 102)) as f64) * ISLAND_LAT, (j as f64 + 0.15 + 0.7 * unit(hash(i, j, 103)) as f64) * ISLAND_LON);
                let coslat = la.to_radians().cos(); // the tree's own latitude, not the window's
                let (dy, dx) = ((la - lat) * M_PER_DEG, (lo - lon) * M_PER_DEG * coslat);
                if dx * dx + dy * dy > radius_m * radius_m {
                    continue;
                }
                let h0 = height(la, lo);
                if !(ZONE_M.0 as f64..TREELINE_M.1 as f64).contains(&h0) {
                    continue;
                }
                let ring = |r: f64| -> [f64; 8] {
                    std::array::from_fn(|k| {
                        let (s, c) = (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                        height(la + r * s / M_PER_DEG, lo + r * c / (M_PER_DEG * coslat))
                    })
                };
                let (near, far) = (ring(8.0), ring(35.0));
                let mean = |r: &[f64; 8]| r.iter().sum::<f64>() / 8.0;
                let slope = ((near[0] - near[4]).hypot(near[2] - near[6]) / 16.0).atan().to_degrees() as f32;
                let convex = ((h0 - mean(&far)) / 2.0).clamp(-1.0, 1.0) as f32;
                let limit = smooth(TREELINE_M.0, TREELINE_M.1, h0 as f32);
                // Knolls and ribs hold trees; hollows keep snow too long, chutes slide.
                let odds = 0.30 + 0.30 * convex + 0.75 * (patch(i, j, 9, 104) - 0.5) + 0.35 * (patch(i, j, 3, 105) - 0.5) - 0.22 * limit;
                if slope > 43.0 || unit(hs) > odds.clamp(0.0, 0.85) {
                    continue;
                }
                let n = 2 + (hash(i, j, 106) % 9) as i32;
                let top = (15.0 * (1.0 - limit) + 1.1) * (0.62 + 0.5 * unit(hash(i, j, 107)));
                let spread = 1.6 + 0.55 * (n as f64).sqrt() * (0.7 + top as f64 / 14.0);
                for k in 0..n {
                    let (a, r) = (std::f64::consts::TAU * unit(hash(i, j, 200 + k as u32)) as f64, (k as f64 / n as f64).sqrt());
                    let (s, c) = a.sin_cos();
                    let (tla, tlo) = (la + spread * r * s / M_PER_DEG, lo + spread * r * c / (M_PER_DEG * coslat));
                    let h = height(tla, tlo);
                    if wet(tla, tlo, h) || near.iter().all(|v| (v - h).abs() < 0.04) {
                        continue;
                    }
                    let seed = hash(i, j, 300 + k as u32);
                    let height_m = (top * (1.0 - 0.62 * r as f32) * (0.75 + 0.5 * unit(seed))).max(0.5);
                    out.push(IslandTree { lat: tla, lon: tlo, h, height_m, seed, spruce: hash(i, j, 108) % 5 < 2 });
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_ground_has_no_field() {
        assert!(bake(&|_, _| 1_300.0, anchor(40.7, -111.86), 64).is_none());
    }

    #[test]
    fn valley_ice_reaches_below_the_alpine_zone_only_under_high_ground() {
        // A flat basin floor at 2,690 m with a peak 1 km north of the anchor.
        let a = anchor(40.6, -111.7);
        let (lat0, _) = anchor_deg(a);
        let basin = |peak: f32| move |lat: f64, _: f64| if (lat - lat0) * M_PER_DEG > 1_000.0 { peak } else { 2_690.0 };
        let zone = |peak: f32| {
            let n = 640;
            let b = bake(&basin(peak), a, n)?;
            let layer: usize = (0..MIPS).map(|m| 4 * (n >> m) * (n >> m)).sum();
            Some(b[layer + (n / 2 * n + n / 2) * 4])
        };
        assert!(zone(3_130.0).unwrap() > 250);
        assert!(zone(2_800.0).unwrap() < 5);
        assert!(zone(2_751.0).is_none());
    }

    #[test]
    fn cliffs_are_rock_with_talus_below_and_flats_are_not() {
        // A 60 degree wall 80 m high facing south over a 30 degree apron and a flat floor.
        let (lat0, _) = anchor_deg(anchor(40.575, -111.625));
        let f = |lat: f64, _lon: f64| {
            let y = (lat - lat0) * M_PER_DEG;
            (3_000.0 + if y < 0.0 { 0.0 } else if y < 80.0 { 0.577 * y } else { 46.2 + 1.73 * (y - 80.0).min(46.0) }) as f32
        };
        let n = 128;
        let b = bake(&f, anchor(40.575, -111.625), n).unwrap();
        let at = |y: f64, c: usize| b[(((y / STEP_M) as usize + n / 2) * n + n / 2) * 4 + c];
        assert!(at(102.0, 0) > 170, "wall rock {}", at(102.0, 0));
        assert!(at(48.0, 1) > 150, "apron talus {}", at(48.0, 1));
        assert!(at(-120.0 + 256.0 - 256.0 + 20.0, 1) < 60);
        assert_eq!(b.len(), 2 * (0..MIPS).map(|m| 4 * (n >> m) * (n >> m)).sum::<usize>());
    }

    #[test]
    fn islands_agree_where_windows_overlap_and_stop_at_the_treeline() {
        let f = |lat: f64, _: f64| 2_900.0 + (lat - 40.57) * M_PER_DEG * 0.4;
        let dry = |_: f64, _: f64, _: f64| false;
        let a = islands(&f, &dry, 40.572, -111.62, 400.0);
        let b = islands(&f, &dry, 40.573, -111.62, 400.0);
        assert!(a.len() > 200, "{}", a.len());
        let near = |t: &&IslandTree| (t.lat - 40.5725).abs() * M_PER_DEG < 150.0 && (t.lon + 111.62).abs() * M_PER_DEG < 150.0;
        let (x, y): (Vec<_>, Vec<_>) = (a.iter().filter(near).collect(), b.iter().filter(near).collect());
        assert_eq!(x, y);
        let tall = |h0: f64| islands(&move |_, _| h0, &dry, 40.57, -111.62, 10.0).len();
        assert_eq!(tall(3_400.0), 0);
    }
}
