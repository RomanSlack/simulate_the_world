//! Alpine ground cover: glacier-polished slabs, talus, turf and lasting snow above the closed
//! forest (ADR 0107).
//!
//! [`bake`] turns terrain heights into eight landform weights on a planar grid whose anchor is a
//! fixed lat/lon lattice point, so the field is a function of (anchor, terrain) alone and never
//! of the camera. `shaders/alpine.slang` adds the planet-fixed detail below 4 m and shades it.

use std::sync::{Arc, Mutex};

use rayon::prelude::*;

/// Grid cells per side.
pub const N: usize = 2048;
/// Cell size, metres.
pub const STEP_M: f64 = 4.0;
/// Mip levels (4 m to 128 m, area means).
pub const MIPS: u32 = 6;
/// Anchor lattice, degrees. The grid reaches 4.1 km from an anchor at most 1.8 km away.
pub const ANCHOR_DEG: f64 = 1.0 / 40.0;
/// The distant ring: 32 m cells over 33 km, 11 to 16 km of reach, so a peak keeps its ground when
/// the camera flies away from it. Drawn only; plants read the 4 m grid.
pub const FAR_N: usize = 1024;
pub const FAR_STEP_M: f64 = 32.0;
pub const FAR_ANCHOR_DEG: f64 = 1.0 / 10.0;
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
/// `at` reads the height of a cell; blocks past the edge of the grid count too, so a basin keeps
/// its ice whichever anchor the camera is near.
fn highest_near(at: &(dyn Fn(i64, i64) -> f32 + Sync), n: usize, b: usize, step_m: f64) -> (Vec<f32>, usize) {
    let (m, r) = (n / b, (ICE_REACH_M / (step_m * b as f64)).ceil() as i32);
    // four by four samples of a block
    let (w, s) = (m + 2 * r as usize, (b / 4).max(1));
    let top: Vec<f32> = (0..w * w)
        .into_par_iter()
        .map(|k| {
            let c = |i: usize, q: usize| ((i as i64 - r as i64) * b as i64) + (q * s + s / 2) as i64;
            let q = b / s;
            (0..q * q).map(|c4| at(c(k % w, c4 % q), c(k / w, c4 / q))).fold(f32::MIN, f32::max)
        })
        .collect();
    let near = (0..(m * m) as i32)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (k % m as i32, k / m as i32);
            let mut v = f32::MIN;
            for j in 0..=2 * r {
                for i in 0..=2 * r {
                    if (i - r).pow(2) + (j - r).pow(2) <= r * r {
                        v = v.max(top[(y + j) as usize * w + (x + i) as usize]);
                    }
                }
            }
            v
        })
        .collect();
    (near, m)
}

/// Metres per degree of latitude and longitude on the WGS84 ellipsoid at 3,000 m, the plane the
/// shader measures the grid in. A sphere is 0.3 % off to the east: 12 m at the edge of the grid.
fn grid_deg_m(lat: f64) -> (f64, f64) {
    let (s, c) = lat.to_radians().sin_cos();
    let (a, e2) = (6_378_137.0, 0.006_694_38);
    let w = 1.0 - e2 * s * s;
    let k = std::f64::consts::PI / 180.0;
    ((a * (1.0 - e2) / w.powf(1.5) + 3_000.0) * k, (a / w.sqrt() + 3_000.0) * c * k)
}

/// Cells from one anchor to the next, north and east. Whole numbers, so the grids of all anchors
/// share one planet lattice and a tree does not depend on which anchor the camera is near (rule
/// 3); multiples of 16, so the 32 m and 64 m blocks line up as well. The count east is fixed for
/// a band of 5 degrees of latitude (37.5 to 42.5 N here): cells are 4 m within 4 %.
fn cells_between(a: (i32, i32), lattice_deg: f64, step_m: f64) -> (i64, i64) {
    let (north, east) = grid_deg_m((a.0 as f64 * lattice_deg / 5.0).round() * 5.0);
    let c = |deg_m: f64| ((lattice_deg * deg_m / step_m / 16.0).round() as i64).max(1) * 16;
    (c(north), c(east))
}

/// True cell size north and east of the grid round anchor `a`, metres.
pub fn cell_m(a: (i32, i32), lattice_deg: f64, step_m: f64) -> (f64, f64) {
    let (cn, ce) = cells_between(a, lattice_deg, step_m);
    let (north, east) = grid_deg_m(a.0 as f64 * lattice_deg);
    (lattice_deg / cn as f64 * north, lattice_deg / ce as f64 * east)
}

/// Two RGBA8 layers with [`MIPS`] mips each, layer-major:
/// layer 0 = rock score, talus, snow persistence, wetness;
/// layer 1 = zone weight, ice flow direction east and north (0.5 + 0.5 x), plant cover.
/// `None` where nothing within the grid reaches the alpine zone. `height(lat, lon)` in degrees
/// returns ellipsoidal metres; `plants(lat, lon)` the plant cover the 30 m July albedo
/// shows ([`plant_share`]); `water(lat, lon)` the level of a lake there. The grid
/// lies round point `a` of a lattice of `lattice_deg`; `step_m` is the nominal cell: what is smaller than a cell takes its mean.
pub fn bake(height: &(dyn Fn(f64, f64) -> f32 + Sync), plants: &(dyn Fn(f64, f64) -> f32 + Sync), water: &(dyn Fn(f64, f64) -> Option<f64> + Sync), a: (i32, i32), lattice_deg: f64, n: usize, step_m: f64) -> Option<Vec<u8>> {
    let cells = |metres: f64| (metres / step_m).round() as usize;
    let ((cn, ce), (north_m, east_m)) = (cells_between(a, lattice_deg, step_m), cell_m(a, lattice_deg, step_m));
    // cell coordinates from the planet's origin, exact in f64
    let (x0, y0) = ((a.1 as i64 * ce - n as i64 / 2) as f64, (a.0 as i64 * cn - n as i64 / 2) as f64);
    let at = |x: f64, y: f64| ((y0 + y) * (lattice_deg / cn as f64), (x0 + x) * (lattice_deg / ce as f64));
    let high = (0..64 * 64).into_par_iter().any(|k| {
        let c = |i: usize| (i as f64 + 0.5) / 64.0 * n as f64;
        let (la, lo) = at(c(k % 64), c(k / 64));
        height(la, lo) > ZONE_M.0
    });
    if !high {
        return None;
    }
    let h: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (la, lo) = at((k % n) as f64 + 0.5, (k / n) as f64 + 0.5);
            height(la, lo)
        })
        .collect();
    let wide = |m: f64| cells(m).min(n / 4);
    let valley = blur(&blur(&h, n, wide(600.0)), n, wide(400.0));
    let (h12, h40, h120) = (blur(&h, n, cells(12.0)), blur(&blur(&h, n, cells(32.0)), n, cells(20.0)), blur(&blur(&h, n, cells(96.0)), n, cells(64.0)));
    let grad = |f: &[f32], x: usize, y: usize, r: usize| {
        let (x0, x1, y0, y1) = (x.saturating_sub(r), (x + r).min(n - 1), y.saturating_sub(r), (y + r).min(n - 1));
        ((f[y * n + x1] - f[y * n + x0]) / ((x1 - x0) as f32 * east_m as f32), (f[y1 * n + x] - f[y0 * n + x]) / ((y1 - y0) as f32 * north_m as f32))
    };
    let deg = |g: (f32, f32)| g.0.hypot(g.1).atan().to_degrees();
    // a wall loses some of its angle over a 64 m span
    let coarse_grid = step_m > 8.0;
    let steep = if coarse_grid { (33.0, 45.0) } else { (37.0, 50.0) };
    let cliff: Vec<f32> = (0..n * n).into_par_iter().map(|k| smooth(steep.0, steep.1, deg(grad(&h, k % n, k / n, 1)))).collect();
    // 30 m data: one read per 32 m, then smoothed
    let p = cells(32.0);
    let coarse: Vec<f32> = (0..(n / p) * (n / p))
        .into_par_iter()
        .map(|k| {
            let c = |i: usize| (i as f64 + 0.5) * p as f64;
            let (la, lo) = at(c(k % (n / p)), c(k / (n / p)));
            plants(la, lo)
        })
        .collect();
    let sward = blur(&(0..n * n).map(|k| coarse[(k / n / p) * (n / p) + k % n / p]).collect::<Vec<_>>(), n, cells(20.0));
    // Bedrock breaks the surface at the grid's own scale; turf and scree lie smooth.
    let bend: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, y) = ((k % n).clamp(1, n - 2), (k / n).clamp(1, n - 2));
            let c = y * n + x;
            (h[c] - 0.25 * (h[c - 1] + h[c + 1] + h[c - n] + h[c + n])).abs()
        })
        .collect();
    let rough = blur(&bend, n, 2);
    let b = cells(64.0).max(8);
    let inside = |v: i64| (0..n as i64).contains(&v);
    let cell = |x: i64, y: i64| {
        if inside(x) && inside(y) {
            return h[y as usize * n + x as usize];
        }
        let (la, lo) = at(x as f64 + 0.5, y as f64 + 0.5);
        height(la, lo)
    };
    let (near, m) = highest_near(&cell, n, b, step_m);
    let source = |x: usize, y: usize| {
        let c = |v: usize| ((v as f32 + 0.5) / b as f32 - 0.5).clamp(0.0, (m - 1) as f32);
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
            let g = grad(&h40, x, y, cells(8.0).max(1));
            let slope = deg(g);
            let len = g.0.hypot(g.1).max(1e-4);
            // cliffs uphill feed the talus
            let mut above = 0.0f32;
            for step in [5.0f32, 11.0, 19.0, 30.0, 44.0] {
                let q = |c: usize, d: f32| (c as f32 + d / len * step * (4.0 / step_m as f32)).round().clamp(0.0, (n - 1) as f32) as usize;
                above = above.max(cliff[q(y, g.1) * n + q(x, g.0)] * (1.0 - step / 60.0));
            }
            let band = smooth(17.0, 27.0, slope) * (1.0 - smooth(38.0, 46.0, slope));
            // 32 m cells do not see the roughness: bare ground is taken as half bedrock
            let broken = if coarse_grid { 0.7 * (1.0 - sward[k]) } else { smooth(0.06, 0.28, rough[k]) };
            let rock = 0.32 + 0.24 * t12.clamp(-1.0, 1.0) + 0.16 * (t40 / 2.5).clamp(-1.0, 1.0) + 0.24 * broken + 0.45 * cliff[k] - 0.24 * band * (1.0 - broken);
            let talus = band * (0.42 + 0.58 * above) + 0.30 * above * (1.0 - band);
            let north = (-g.1 / len) * smooth(8.0, 25.0, slope);
            let snow = 0.42 * (-t40 / 3.5).clamp(-0.6, 1.0) + 0.25 * (-t120 / 12.0).clamp(-0.6, 1.0)
                + 0.18 * north + 0.18 * above + 0.12 * smooth(2_900.0, 3_300.0, h[k])
                // the melt climbs: basin floors near 2,700 m are clear weeks before the cirques
                - 0.28 * (1.0 - smooth(2_680.0, 2_980.0, h[k]))
                // it slides off walls, by the slope over some ten metres and not by each ledge
                - 0.7 * smooth(42.0, 54.0, deg(grad(&h12, x, y, cells(8.0).max(1))));
            let wet = (1.0 - smooth(5.0, 17.0, slope)) * smooth(0.8, -1.2, t40);
            let f = grad(&h120, x, y, cells(32.0));
            // ice followed the valley, not the slope between two bars: on 234 floor points of the
            // 1 m lidar at Lake Blanche the slope over 100 m is random (axis resultant 0.18), over
            // 450 m it is one direction (0.70) and the grooves agree (lane rock-till)
            let i = grad(&valley, x, y, cells(200.0));
            let il = i.0.hypot(i.1).max(1e-6);
            // floors, and the scree that cliffs drop on them; other steep ground keeps its forest
            let open = (1.0 - smooth(24.0, 34.0, deg(f))).max((2.0 * above).min(1.0));
            let scoured = smooth(ICE_FLOOR_M.0, ICE_FLOOR_M.1, h[k]) * open * source(x, y);
            // lake beds and the wave-washed rim keep their stones
            let (la, lo) = at(x as f64 + 0.5, y as f64 + 0.5);
            // (ground far below the level inside the padded mask is the slope under the outlet)
            let dry = water(la, lo).map_or(1.0, |w| if h[k] < w as f32 - 1.05 { 1.0 } else { smooth(0.0, 0.5, h[k] - w as f32) });
            let zone = smooth(ZONE_M.0, ZONE_M.1, h[k]).max(scoured) * dry;
            [rock, talus, snow.max(0.0), wet, zone, 0.5 - 0.5 * i.0 / il, 0.5 - 0.5 * i.1 / il, sward[k]]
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

/// The baked landform field at one anchor, with the CPU twin of the shader's mix.
pub struct Field {
    pub anchor: (i32, i32),
    /// [`bake`]'s texture; `None` below the zone.
    pub data: Option<Vec<u8>>,
    pub n: usize,
}

/// What the alpine ground is at a point (shares of 1; `w` is the zone's own weight).
#[derive(Clone, Copy, Debug, Default)]
pub struct Mix {
    pub w: f32,
    pub slab: f32,
    pub talus: f32,
    pub snow: f32,
    /// 0 dry turf, 1 wet meadow.
    pub lush: f32,
}

impl Mix {
    /// Share of ground that carries no plants.
    pub fn bare(&self) -> f32 {
        self.w * (self.slab + self.talus + self.snow).min(1.0)
    }
}

/// Years with the most July snow of 2016 to 2026 (2019: 3.9 km2 on 15 July; 2023: the largest patches).
const SNOW_RICH: [i32; 2] = [2019, 2023];

/// Snow score that must be exceeded for snow to lie on a day of the year: broad fields in June,
/// hollows under cliffs in July, nothing in September, building up again from October to New
/// Year. The summer knots give the snow area of the median year 2016 to 2026 above 2,900 m
/// (Sentinel-2, docs/research/snowline-wasatch.md of lane scout-snowline: 8.6 km2
/// on 15 June, 1.2 on 1 July, 0.04 on 15 July). `SNOW_RICH` years melt later: their knots are set by
/// eye on photos of 21 July 2023, not fitted. Periodic, so no day jumps within a year.
pub fn snow_threshold(day: f64, year: i32) -> f32 {
    const MEDIAN: [(f64, f64); 9] = [(1.0, 0.44), (105.0, 0.44), (166.0, 0.70), (182.0, 0.97), (196.0, 1.11), (213.0, 1.14), (241.0, 1.18), (274.0, 1.18), (366.0, 0.44)];
    const RICH: [(f64, f64); 9] = [(1.0, 0.44), (105.0, 0.44), (166.0, 0.70), (182.0, 0.82), (196.0, 0.95), (213.0, 1.06), (241.0, 1.18), (274.0, 1.18), (366.0, 0.44)];
    let year = if SNOW_RICH.contains(&year) { RICH } else { MEDIAN };
    let d = (day - 1.0).rem_euclid(365.0) + 1.0;
    let k = year.windows(2).position(|w| d < w[1].0).unwrap();
    let ((d0, v0), (d1, v1)) = (year[k], year[k + 1]);
    (v0 + (v1 - v0) * (d - d0) / (d1 - d0)) as f32
}

/// `alp_hash` of the shader.
fn mix3(a: [u32; 3], seed: u32) -> u32 {
    let mut h = a[0].wrapping_mul(73_856_093) ^ a[1].wrapping_mul(19_349_663) ^ a[2].wrapping_mul(83_492_791) ^ seed.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

/// Value noise of `alp_noise` (shaders/alpine.slang) at an ECEF point in 2^-8 m units.
fn noise(q: [i32; 3], w: u32, seed: u32) -> f32 {
    let f = q.map(|v| (v & ((1 << w) - 1)) as f32 / (1u32 << w) as f32);
    let u = f.map(|f| f * f * f * (f * (f * 6.0 - 15.0) + 10.0));
    let c = q.map(|v| v >> w);
    let v = |k: i32| {
        let a = [c[0] + (k & 1), c[1] + (k >> 1 & 1), c[2] + (k >> 2)].map(|x| x as u32);
        unit(mix3(a, seed)) * 2.0 - 1.0
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x = |k: i32| mix(v(k), v(k + 1), u[0]);
    mix(mix(x(0), x(2), u[1]), mix(x(4), x(6), u[1]), u[2])
}

/// Joint attitudes: unit normal over spacing (1/m), ECEF. Two steep sets and gently dipping
/// sheeting. Constants of the planet (ENU at 40.58 N, 111.62 W), so their lines never move.
pub fn joints() -> [[f64; 3]; 3] {
    let ((sa, ca), (so, co)) = (40.58f64.to_radians().sin_cos(), (-111.62f64).to_radians().sin_cos());
    let (e, n, u) = ([-so, co, 0.0], [-sa * co, -sa * so, ca], [ca * co, ca * so, sa]);
    [(68.0f64, 86.0f64, 3.4), (152.0, 82.0, 5.3), (20.0, 17.0, 1.5)].map(|(az, dip, m)| {
        let ((s, c), (sd, cd)) = (az.to_radians().sin_cos(), dip.to_radians().sin_cos());
        std::array::from_fn(|k| ((e[k] * s + n[k] * c) * sd + u[k] * cd) / m)
    })
}

/// Mapped area of thin, nearly level beds: centre (lat, lon degrees) and radius (m). The Oquirrh
/// Formation of Mount Timpanogos and Provo Peak, "gray to tan sandstone with interbedded gray to
/// black, thin- to thick-bedded limestone" (Macrostrat units at 40.391 N, 111.646 W and 40.33 N,
/// 111.58 W; at 40.45 N another formation is mapped, so the circle ends at 40.437 N).
pub const BEDS: (f64, f64, f64) = (40.32, -111.60, 13_000.0);
/// Dip of those beds (degrees) and its azimuth: level within 2 degrees on photos toward the south
/// and the west (ADR 0205), so an estimate.
pub const BEDS_DIP: (f64, f64) = (1.5, 90.0);

/// `bed_share` of the shader.
pub fn bed_share(lat: f64, lon: f64) -> f32 {
    let (north, east) = grid_deg_m(BEDS.0);
    1.0 - smooth(0.92, 1.0, (((lat - BEDS.0) * north).hypot((lon - BEDS.1) * east) / BEDS.2) as f32)
}

/// `alp_blocks` of the shader at a footprint under a decimetre.
fn blocks(ecef: [f64; 3], bend: f32) -> f32 {
    let x = joints().map(|j| (j[0] * ecef[0] + j[1] * ecef[1] + j[2] * ecef[2]).rem_euclid(1024.0));
    [(0.25, 256, 0.24), (1.0, 1024, 0.20)]
        .iter()
        .enumerate()
        .map(|(e, &(z, m, amp))| {
            let id = x.map(|x| ((x * z + 0.2 * bend as f64).floor() as i32).rem_euclid(m) as u32);
            (unit(mix3(id, 91 + e as u32)) - 0.5) * amp
        })
        .sum()
}

impl Field {
    /// The field of an anchor, baked once per process and shared (the last four are kept).
    pub fn shared(height: &(dyn Fn(f64, f64) -> f32 + Sync), plants: &(dyn Fn(f64, f64) -> f32 + Sync), water: &(dyn Fn(f64, f64) -> Option<f64> + Sync), a: (i32, i32)) -> Arc<Field> {
        static KEPT: Mutex<Vec<Arc<Field>>> = Mutex::new(Vec::new());
        let mut kept = KEPT.lock().unwrap();
        if let Some(f) = kept.iter().find(|f| f.anchor == a) {
            return f.clone();
        }
        let f = Arc::new(Field { anchor: a, data: bake(height, plants, water, a, ANCHOR_DEG, N, STEP_M), n: N });
        if kept.len() == 4 {
            kept.remove(0);
        }
        kept.push(f.clone());
        f
    }

    /// Bilinear texel values of both layers at (lat, lon) degrees; `None` outside or below.
    fn texel(&self, lat: f64, lon: f64) -> Option<[f32; 8]> {
        let d = self.data.as_ref()?;
        let (la, lo) = anchor_deg(self.anchor);
        let n = self.n;
        let (cn, ce) = cells_between(self.anchor, ANCHOR_DEG, STEP_M);
        let g = |deg: f64, cells: i64| deg / ANCHOR_DEG * cells as f64 + n as f64 / 2.0 - 0.5;
        let (x, y) = (g(lon - lo, ce), g(lat - la, cn));
        if x < 0.0 || y < 0.0 || x >= (n - 1) as f64 || y >= (n - 1) as f64 {
            return None;
        }
        let (ix, iy, tx, ty) = (x as usize, y as usize, x.fract() as f32, y.fract() as f32);
        let layer: usize = d.len() / 2;
        Some(std::array::from_fn(|c| {
            let v = |i: usize, j: usize| d[(c / 4) * layer + ((iy + j) * n + ix + i) * 4 + c % 4] as f32 / 255.0;
            (v(0, 0) * (1.0 - tx) + v(1, 0) * tx) * (1.0 - ty) + (v(0, 1) * (1.0 - tx) + v(1, 1) * tx) * ty
        }))
    }

    /// How much of the ground within about 15 m is bedrock by its relief (0 to 1).
    pub fn stone(&self, lat: f64, lon: f64) -> f32 {
        let (dy, dx) = (12.0 / M_PER_DEG, 12.0 / (M_PER_DEG * lat.to_radians().cos()));
        let at = |y: f64, x: f64| self.texel(lat + y * dy, lon + x * dx).map_or(0.0, |t| smooth(0.34, 0.52, t[0]));
        (at(0.0, 0.0) + at(1.0, 0.0) + at(-1.0, 0.0) + at(0.0, 1.0) + at(0.0, -1.0)) / 5.0
    }

    /// The mix at a ground point: `ecef` metres, `nu` the cosine of the slope. Same thresholds
    /// as `alpine_ground` at a footprint under a decimetre.
    pub fn mix(&self, lat: f64, lon: f64, ecef: [f64; 3], nu: f32, snow_at: f32) -> Mix {
        let Some(t) = self.texel(lat, lon) else { return Mix::default() };
        if t[4] < 0.004 {
            return Mix::default();
        }
        let q = ecef.map(|v| (v * 256.0).floor() as i32);
        let (n13, n11, n9, n7, n5) = (noise(q, 13, 1), noise(q, 11, 2), noise(q, 9, 3), noise(q, 7, 4), noise(q, 5, 5));
        let brk = 0.24 * n13 + 0.34 * n11 + 0.40 * n9 + 0.22 * n7 + 0.08 * n5;
        let green = t[7];
        let soft = 0.035;
        let rock = t[0] + 0.14 * brk + blocks(ecef, n13) - 0.30 - 0.44 * green + 0.22 * (1.0 - smooth(0.60, 0.78, nu));
        let whole = smooth(-soft, soft, rock);
        let rubble = whole * bed_share(lat, lon) * smooth(0.76, 0.84, nu);
        let slab = whole - rubble;
        let foot = smooth(-0.13, -0.03, rock) * smooth(-0.15, 0.25, n9 + 0.5 * n11);
        let talus = (smooth(-soft, soft, t[1] + 0.24 * brk - 0.28 - 0.40 * green).max(foot) * (1.0 - slab)).max(rubble * (1.0 - smooth(0.30, 0.55, green)));
        let snow = smooth(-0.03, 0.03, t[2] + 0.045 * n13 + 0.022 * n11 + 0.008 * n9 - snow_at) * smooth(0.36, 0.52, nu);
        let lush = (0.10 + 0.60 * green + 0.45 * t[3] + 0.35 * n11 + 0.25 * n9).clamp(0.0, 1.0);
        Mix { w: t[4], slab, talus, snow, lush }
    }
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
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fir,
    Spruce,
    Willow,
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

/// Plant cover (0 to 1) of a 30 m July albedo: red reflectance falls from 0.18 on bare quartzite
/// to 0.06 under full meadow or forest (same data as [`wood_share`]).
pub fn plant_share(rgb: [f32; 3]) -> f32 {
    ((0.18 - rgb[0]) / 0.12).clamp(0.0, 1.0)
}

/// Crown cover (0 to 1) of a 30 m July albedo. Around Cecret Lake (HLS July composite, 2.2 km,
/// medians): spruce and fir r .049 g .050 b .026; lush meadow .051 .064 .031 (as dark in red,
/// greener); open woodland over quartzite .086 .083 .048; bare quartzite .164 .137 .091. Water is
/// dark and blue. A pixel mixes crowns (green 0.055) with what lies between them, and the mix
/// alone is ambiguous: woodland over slab has the colour of a meadow. `stone` (0 to 1,
/// [`Field::stone`]) says which it is: turf (green 0.084) or slab and scree (0.135).
pub fn wood_share([r, g, b]: [f32; 3], stone: f32) -> f32 {
    let green = g / r.max(1e-3);
    let between = 0.084 + 0.051 * stone;
    ((between - g) / (between - 0.055)).clamp(0.0, 1.0) * (1.0 - smooth(1.0, 1.22, green)) * (1.0 - smooth(0.72, 0.90, b / g.max(1e-3)))
}

/// Trees of the islands within `radius_m` of (lat, lon) degrees: a function of the lattice cell
/// and the ground only. `height` as in [`bake`]; `wood(lat, lon)` is the crown cover the July
/// albedo shows ([`wood_share`]); `wet(lat, lon, h)` is standing water.
pub fn islands(height: &(dyn Fn(f64, f64) -> f64 + Sync), wood: &(dyn Fn(f64, f64) -> f32 + Sync), wet: &(dyn Fn(f64, f64, f64) -> bool + Sync), lat: f64, lon: f64, radius_m: f64) -> Vec<IslandTree> {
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
                let (dy, dx) = ((la - lat) * M_PER_DEG, (lo - lon) * M_PER_DEG * coslat);
                if dx * dx + dy * dy > radius_m * radius_m {
                    continue;
                }
                // from here on the island's own latitude, so nothing depends on the query point
                let coslat = la.to_radians().cos();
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
                // The 30 m albedo says how much crown there is; the ground says where in it.
                let cover = wood(la, lo);
                let odds = 0.04 + 0.95 * cover + 0.22 * convex + 0.40 * (patch(i, j, 9, 104) - 0.5) + 0.35 * (patch(i, j, 3, 105) - 0.5) - 0.10 * limit;
                if slope > 43.0 || unit(hs) > odds.clamp(0.0, 0.95) {
                    continue;
                }
                let n = 2 + (6.0 * cover) as i32 + (hash(i, j, 106) % (4 + (10.0 * cover) as u32)) as i32;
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
                    out.push(IslandTree { lat: tla, lon: tlo, h, height_m, seed, kind: if hash(i, j, 108) % 5 < 2 { Kind::Spruce } else { Kind::Fir } });
                }
            }
            out
        })
        .collect()
}

/// Willow lattice, degrees (about 4.4 m): at most one thicket stem group per cell.
const WILLOW_LAT: f64 = 1.0 / 25_000.0;
const WILLOW_LON: f64 = 1.0 / 19_000.0;

/// Knee to head high willow on wet turf (trees-broadleaf `shore` owns the belt at the water), within `radius_m` of
/// (lat, lon) degrees. `mix(lat, lon, h, slope cosine)` is [`Field::mix`] there.
pub fn willows(
    height: &(dyn Fn(f64, f64) -> f64 + Sync),
    mix: &(dyn Fn(f64, f64, f64, f32) -> Mix + Sync),
    wet: &(dyn Fn(f64, f64, f64) -> bool + Sync),
    lat: f64,
    lon: f64,
    radius_m: f64,
) -> Vec<IslandTree> {
    let coslat = lat.to_radians().cos();
    let (ri, rj) = ((radius_m / M_PER_DEG / WILLOW_LAT).ceil() as i32, (radius_m / (M_PER_DEG * coslat) / WILLOW_LON).ceil() as i32);
    let (i0, j0) = ((lat / WILLOW_LAT).floor() as i32, (lon / WILLOW_LON).floor() as i32);
    (i0 - ri..=i0 + ri)
        .into_par_iter()
        .flat_map_iter(|i| {
            (j0 - rj..=j0 + rj).filter_map(move |j| {
                // stands of tens of metres, broken every few: most cells stop here
                let stand = 0.65 * patch(i, j, 11, 401) + 0.35 * patch(i, j, 3, 402);
                if stand < 0.45 {
                    return None;
                }
                let (la, lo) = ((i as f64 + unit(hash(i, j, 403)) as f64) * WILLOW_LAT, (j as f64 + unit(hash(i, j, 404)) as f64) * WILLOW_LON);
                let (dy, dx) = ((la - lat) * M_PER_DEG, (lo - lon) * M_PER_DEG * coslat);
                if dx * dx + dy * dy > radius_m * radius_m {
                    return None;
                }
                let h = height(la, lo);
                if !(ZONE_M.0 as f64..TREELINE_M.1 as f64).contains(&h) || wet(la, lo, h) {
                    return None;
                }
                let own = la.to_radians().cos();
                let (dn, de) = (6.0 / M_PER_DEG, 6.0 / (M_PER_DEG * own));
                let slope = (height(la, lo + de) - height(la, lo - de)).hypot(height(la + dn, lo) - height(la - dn, lo)) / 12.0;
                let m = mix(la, lo, h, (1.0 / (1.0 + slope * slope).sqrt()) as f32);
                let odds = (1.0 - m.bare()) * 0.55 * smooth(0.62, 0.95, m.lush) * smooth(0.45, 0.62, stand);
                let seed = hash(i, j, 405);
                (unit(seed) < odds).then(|| IslandTree { lat: la, lon: lo, h, height_m: 0.6 + 1.5 * unit(hash(i, j, 406)) * stand, seed, kind: Kind::Willow })
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_metres_match_the_ellipsoid() {
        // 4 km out, the reach of the grid: under half a texel from the plane the shader measures in
        let (la, lo) = (40.575f64, -111.625f64);
        let p = |a: f64, b: f64| stw_planet_shape::geodetic_to_ecef(a.to_radians(), b.to_radians(), 3_000.0);
        let (north, east) = grid_deg_m(la);
        let (o, n, e) = (p(la, lo), p(la + 4_000.0 / north, lo), p(la, lo + 4_000.0 / east));
        assert!((n.distance(o) - 4_000.0).abs() < 2.0, "north {}", n.distance(o));
        assert!((e.distance(o) - 4_000.0).abs() < 2.0, "east {}", e.distance(o));
    }

    #[test]
    fn neighbouring_anchors_read_the_same_ground() {
        // Rough hills; the grids of three anchors overlap by more than half.
        let f = |lat: f64, lon: f64| {
            let (y, x) = ((lat - 40.6) * M_PER_DEG, (lon + 111.7) * 84_400.0);
            (3_050.0 + 60.0 * (x / 210.0).sin() * (y / 170.0).cos() + 0.4 * (1.9 * x).sin() * (2.3 * y).sin()) as f32
        };
        let plants = |lat: f64, lon: f64| ((lat * 9_000.0).sin() * (lon * 7_000.0).cos()) as f32 * 0.5 + 0.5;
        let field = |a: (i32, i32)| Field { anchor: a, data: bake(&f, &plants, &|_, _| None, a, ANCHOR_DEG, 1_536, STEP_M), n: 1_536 };
        let a = anchor(40.6, -111.7);
        let (home, north, east) = (field(a), field((a.0 + 1, a.1)), field((a.0, a.1 + 1)));
        let mut worst = 0.0f32;
        for k in 0..2_000 {
            let (u, v) = (unit(hash(k, 1, 7)) as f64, unit(hash(k, 2, 7)) as f64);
            // 1.0 to 1.7 km towards the neighbour, off the edges of both grids
            let (n, e) = ((40.609 + 0.006 * u, -111.705 + 0.01 * v), (40.597 + 0.006 * u, -111.692 + 0.008 * v));
            for (p, other) in [(n, &north), (e, &east)] {
                let (s, t) = (home.texel(p.0, p.1).unwrap(), other.texel(p.0, p.1).unwrap());
                for c in 0..8 {
                    worst = worst.max((s[c] - t[c]).abs());
                }
            }
        }
        // one step of the 8 bits, where a sum of another order rounds the other way
        assert!(worst < 0.0045, "{worst}");
    }

    #[test]
    fn level_beds_stay_on_timpanogos() {
        for (name, la, lo) in [("Olympus", 40.656, -111.770), ("Blanche", 40.633, -111.718), ("Cecret", 40.570, -111.622), ("Mirror Lake", 40.704, -110.888), ("home", 40.7012, -111.8588)] {
            assert_eq!(bed_share(la, lo), 0.0, "{name}");
        }
        for (name, la, lo) in [("summit", 40.3908, -111.6459), ("basin", 40.4013, -111.6453), ("Emerald Lake", 40.3853, -111.6380)] {
            assert_eq!(bed_share(la, lo), 1.0, "{name}");
        }
    }

    #[test]
    fn bedded_rock_is_wall_when_steep_and_rubble_when_level() {
        // the same bare rock texel everywhere: score 0.9, no scree of its own, no snow, no plants
        let mix = |la: f64, lo: f64, nu: f32| {
            let n = 64;
            let texels = |c: [u8; 4]| c.repeat(n * n);
            let f = Field { anchor: anchor(la, lo), data: Some([texels([230, 0, 0, 0]), texels([255, 128, 128, 0])].concat()), n };
            let (la, lo) = anchor_deg(f.anchor);
            f.mix(la, lo, stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), 3_200.0).to_array(), nu, 2.0)
        };
        let (blanche, timp) = ((40.633, -111.718), (40.391, -111.646));
        for nu in [1.0, 0.5] {
            let m = mix(blanche.0, blanche.1, nu);
            assert!(m.slab > 0.99 && m.talus < 0.01, "{m:?}");
        }
        let (level, wall) = (mix(timp.0, timp.1, 1.0), mix(timp.0, timp.1, 0.5));
        assert!(level.slab < 0.01 && level.talus > 0.99, "{level:?}");
        assert!(wall.slab > 0.99 && wall.talus < 0.01, "{wall:?}");
    }

    #[test]
    fn a_peak_beyond_the_grid_still_feeds_its_basin() {
        // A 2,700 m basin 550 m north of the anchor, a 3,100 m wall 1.0 km further: 14 m beyond
        // the edge of the small grid, inside the large one. A 2,800 m bench in the south, too low to
        // hold ice, keeps both grids in the alpine zone.
        let a = anchor(40.6, -111.7);
        let (lat, lon) = anchor_deg(a);
        let p = lat + 550.0 / M_PER_DEG;
        let f = move |la: f64, _: f64| if (la - p) * M_PER_DEG > 1_000.0 { 3_100.0 } else if (la - p) * M_PER_DEG < -900.0 { 2_800.0 } else { 2_700.0 };
        let zone = |n: usize| Field { anchor: a, data: bake(&f, &|_, _| 1.0, &|_, _| None, a, ANCHOR_DEG, n, STEP_M), n }.texel(p, lon).map_or(0.0, |t| t[4]);
        let (small, large) = (zone(768), zone(1_536));
        assert!(large > 0.9 && (small - large).abs() < 0.01, "small grid {small}, large grid {large}");
    }

    #[test]
    fn low_ground_has_no_field() {
        assert!(bake(&|_, _| 1_300.0, &|_, _| 1.0, &|_, _| None, anchor(40.7, -111.86), ANCHOR_DEG, 64, STEP_M).is_none());
    }

    #[test]
    fn the_distant_ring_keeps_the_means_of_the_near_grid() {
        // Ridges 200 m high, 2 km apart, half covered by plants and so with some decimetres of
        // roughness from cell to cell: both grids over the same 2 km around the anchor.
        let (lat0, lon0) = (40.6, -111.7);
        let f = |lat: f64, lon: f64| {
            let (y, x) = ((lat - lat0) * M_PER_DEG, (lon - lon0) * 84_400.0);
            (3_050.0 + 100.0 * (x / 320.0).sin() * (y / 390.0).cos() + 0.4 * (1.9 * x).sin() * (2.3 * y).sin()) as f32
        };
        let mean = |a: (i32, i32), lattice: f64, n: usize, step: f64, cut: usize| -> [f64; 8] {
            let b = bake(&f, &|_, _| 0.5, &|_, _| None, a, lattice, n, step).unwrap();
            let layer: usize = (0..MIPS).map(|m| 4 * (n >> m) * (n >> m)).sum();
            let (lo, hi) = (n / 2 - cut, n / 2 + cut);
            std::array::from_fn(|c| {
                let sum: f64 = (lo..hi).flat_map(|y| (lo..hi).map(move |x| (y, x))).map(|(y, x)| b[c / 4 * layer + (y * n + x) * 4 + c % 4] as f64).sum();
                sum / (255.0 * ((hi - lo) * (hi - lo)) as f64)
            })
        };
        let (a, b) = (mean((1_624, -4_468), ANCHOR_DEG, 1_024, STEP_M, 256), mean((406, -1_117), FAR_ANCHOR_DEG, 256, FAR_STEP_M, 32));
        for c in 0..8 {
            assert!((a[c] - b[c]).abs() < 0.08, "channel {c}: near {:.3} far {:.3}", a[c], b[c]);
        }
    }

    #[test]
    fn valley_ice_reaches_below_the_alpine_zone_only_under_high_ground() {
        // A flat basin floor at 2,690 m with a peak 1 km north of the anchor.
        let a = anchor(40.6, -111.7);
        let (lat0, _) = anchor_deg(a);
        let basin = |peak: f32| move |lat: f64, _: f64| if (lat - lat0) * M_PER_DEG > 1_000.0 { peak } else { 2_690.0 };
        let zone = |peak: f32, water: Option<f64>| {
            let n = 640;
            let b = bake(&basin(peak), &|_, _| 1.0, &|_, _| water, a, ANCHOR_DEG, n, STEP_M)?;
            let layer: usize = (0..MIPS).map(|m| 4 * (n >> m) * (n >> m)).sum();
            Some(b[layer + (n / 2 * n + n / 2) * 4])
        };
        assert!(zone(3_130.0, None).unwrap() > 250);
        assert_eq!(zone(3_130.0, Some(2_690.5)), Some(0), "a lake bed");
        assert!(zone(3_130.0, Some(2_689.0)).unwrap() > 250);
        assert!(zone(2_800.0, None).unwrap() < 5);
        assert!(zone(2_751.0, None).is_none());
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
        let b = bake(&f, &|_, _| 1.0, &|_, _| None, anchor(40.575, -111.625), ANCHOR_DEG, n, STEP_M).unwrap();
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
        let a = islands(&f, &|_, _| 0.6, &dry, 40.572, -111.62, 400.0);
        let b = islands(&f, &|_, _| 0.6, &dry, 40.573, -111.62, 400.0);
        assert!(a.len() > 200, "{}", a.len());
        let near = |t: &&IslandTree| (t.lat - 40.5725).abs() * M_PER_DEG < 150.0 && (t.lon + 111.62).abs() * M_PER_DEG < 150.0;
        let (x, y): (Vec<_>, Vec<_>) = (a.iter().filter(near).collect(), b.iter().filter(near).collect());
        assert_eq!(x, y);
        let tall = |h0: f64| islands(&move |_, _| h0, &|_, _| 1.0, &dry, 40.57, -111.62, 10.0).len();
        assert_eq!(tall(3_400.0), 0);
    }

    #[test]
    fn snow_season_has_no_jump() {
        for d in 1..=365 {
            for year in [2020, 2023] {
                let step = snow_threshold(d as f64 + 1.0, year) - snow_threshold(d as f64, year);
                assert!(step.abs() < 0.02, "day {d} of {year}: {step}");
            }
        }
        let at = |d: f64| snow_threshold(d, 2020);
        assert!(at(330.0) < at(241.0) && at(166.0) < at(202.0) && snow_threshold(196.0, 2023) < at(196.0));
    }

    #[test]
    fn crown_cover_tells_forest_from_meadow_rock_and_water() {
        assert!(wood_share([0.049, 0.050, 0.026], 0.0) > 0.9);
        assert!(wood_share([0.051, 0.064, 0.031], 0.0) < 0.15);
        // one colour, two places: open woodland over quartzite, and the meadow of photo ab081
        assert!((0.5..0.75).contains(&wood_share([0.086, 0.083, 0.048], 1.0)));
        assert!(wood_share([0.080, 0.080, 0.046], 0.0) < 0.2);
        assert_eq!(wood_share([0.164, 0.137, 0.091], 1.0), 0.0);
        assert_eq!(wood_share([0.040, 0.060, 0.055], 0.0), 0.0);
    }

    #[test]
    fn willows_stand_on_wet_turf_only() {
        let flat = |_: f64, _: f64| 2_950.0;
        let dry = |_: f64, _: f64, _: f64| false;
        let grow = |slab: f32, lush: f32| willows(&flat, &move |_, _, _, _| Mix { w: 1.0, slab, lush, ..Default::default() }, &dry, 40.572, -111.62, 200.0).len();
        assert!(grow(0.0, 1.0) > 300, "{}", grow(0.0, 1.0));
        assert_eq!(grow(1.0, 1.0), 0);
        assert_eq!(grow(0.0, 0.3), 0);
    }
}
