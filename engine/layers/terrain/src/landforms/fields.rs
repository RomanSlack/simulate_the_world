//! Fills [`Site`] from the height pages and the geology field (ADR 0351, proposed).
//!
//! Everything is a pure function of the pages and the integer address, so two windows that share
//! a place agree on it. Slope and curvature are local. Drainage is not: it is routed in
//! planet-fixed tiles of [`TILE`] level-19 cells, each with [`MARGIN`] cells around it, and
//! neighbouring tiles are blended over 2 x [`BAND`] cells. Contributing areas longer than the
//! margin (about 9 km) are therefore lower bounds: "a river", not how large.
//!
//! Drainage follows `drainage.rs` of the slope cover (ADR 0104): depressions filled by priority
//! flood (Barnes et al. 2014), area shared among all lower neighbours (Freeman 1991).
//!
//! Needs only `std`: `rustc --edition 2024 -O --test fields.rs`.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{Ground, Site};
#[cfg(feature = "in_crate")]
use super::site::{Ground, Site};

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Level of the cells the fields are made on (about 17 m).
pub const LEVEL: u32 = 19;
const SHIFT: u32 = 32 - LEVEL;
pub const TILE: i64 = 512;
pub const MARGIN: i64 = 512;
/// Tiles blend from this many cells before their edge to as many behind it.
pub const BAND: i64 = 32;
/// Cells per side a tile gives values for, and works on.
const OUT: usize = (TILE + 2 * BAND) as usize;
const WORK: usize = (TILE + 2 * MARGIN) as usize;

/// A channel begins between these contributing areas, m2 (estimate).
const CHANNEL: [f32; 2] = [3e4, 3e5];
/// Steep ground: 0 below the first, 1 above the second (tan 37 and tan 43 degrees).
const STEEP: [f32; 2] = [0.7536, 0.9325];
/// Debris reach: full to the first distance, none past the second, m.
const REACH: [f32; 2] = [400.0, 600.0];

/// The data under the fields.
pub trait Source {
    /// Mean heights of n x n level-19 cells from (i0, j0), ellipsoidal metres, rows along j.
    fn heights(&self, face: u8, i0: i64, j0: i64, n: usize) -> Vec<f32>;
    /// Level-18 cell: share of bare rock and lithology (index into `stw_geology::LITHOLOGY`).
    fn rock(&self, face: u8, ci: u32, cj: u32) -> Option<(f32, u8)>;
    /// The mapped kind of ground of a level-18 cell ([`GroundMap::at`]), if there is a map.
    fn unit(&self, _face: u8, _ci: u32, _cj: u32) -> Option<Ground> {
        None
    }
    /// Sea level above the ellipsoid, m. Default: foot of Mount Olympus, as geology's `bonneville.rs`.
    fn geoid(&self, _face: u8, _i: u32, _j: u32) -> f32 {
        -17.1
    }
}

/// The geologic map of Utah as written by `tools/ground_map.py`: runs of level-18 cells, face 4.
pub struct GroundMap {
    i0: u32,
    j0: u32,
    w: u32,
    h: u32,
    rows: Vec<u32>,
    runs: Vec<u32>,
}

impl GroundMap {
    /// `$STW_GROUND_MAP`, else `$STW_DATA/derived/geology/ground/v1/utah.ground`. Says so when it is
    /// missing: without it there is no till, no lake bed and no sand anywhere.
    pub fn open() -> Option<GroundMap> {
        let path = std::env::var("STW_GROUND_MAP").unwrap_or_else(|_| {
            format!("{}/derived/geology/ground/v1/utah.ground", std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into()))
        });
        let map = std::fs::read(&path).ok().and_then(|b| GroundMap::read(&b));
        if map.is_none() {
            eprintln!("stw-terrain: no ground map at {path}: moraines, fans, dunes and playas will be missing");
        }
        map
    }
    pub fn read(bytes: &[u8]) -> Option<GroundMap> {
        let body = bytes.strip_prefix(b"STWGRD01")?;
        let v: Vec<u32> = body.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let [18, i0, j0, w, h, n] = *v.first_chunk::<6>()? else { return None };
        let (a, b) = (6 + h as usize + 1, 6 + h as usize + 1 + n as usize);
        (v.len() == b).then(|| GroundMap { i0, j0, w, h, rows: v[6..a].to_vec(), runs: v[a..b].to_vec() })
    }
    /// `None` on water and off the map.
    pub fn at(&self, face: u8, ci: u32, cj: u32) -> Option<Ground> {
        let (x, y) = (ci.wrapping_sub(self.i0), cj.wrapping_sub(self.j0));
        if face != 4 || x >= self.w || y >= self.h {
            return None;
        }
        let row = &self.runs[self.rows[y as usize] as usize..self.rows[y as usize + 1] as usize];
        let code = row[row.partition_point(|r| r >> 8 <= x) - 1] & 255;
        KINDS.get((code as usize).checked_sub(1)?).copied()
    }
}

const F: usize = 14;
/// elev, grad e n, second derivatives ee en, log2 area, above channel, cliff above, rock, metric, nn.
type Cell = ([f32; F], u8);

/// The fields of n x n level-19 cells, and one cell around them.
pub struct Fields {
    face: u8,
    i0: i64,
    j0: i64,
    n: usize,
    cells: Vec<Cell>,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Unit geodetic normal of a level-32 address; the same mapping as `stw_planet_shape::cube`.
fn normal(face: u8, i: f64, j: f64) -> [f64; 3] {
    let uv = |x: f64| {
        let s = x / 4_294_967_296.0;
        if s >= 0.5 { (4.0 * s * s - 1.0) / 3.0 } else { (1.0 - 4.0 * (1.0 - s) * (1.0 - s)) / 3.0 }
    };
    let (u, v) = (uv(i), uv(j));
    let a = 1.0 / (1.0 + u * u + v * v).sqrt();
    let (b, c) = (u * a, v * a);
    match face {
        0 => [a, b, c],
        1 => [-b, a, c],
        2 => [-b, -c, a],
        3 => [-a, -c, -b],
        4 => [c, -a, -b],
        _ => [c, b, -a],
    }
}

/// Metres (east, north) per level-19 cell along i and along j, at a level-19 cell's middle.
fn metric(face: u8, ci: i64, cj: i64) -> [[f64; 2]; 2] {
    let c = f64::from(1u32 << SHIFT);
    let (x, y) = ((ci as f64 + 0.5) * c, (cj as f64 + 0.5) * c);
    let n = normal(face, x, y);
    let r = n[0].hypot(n[1]).max(1e-9);
    let (e, b) = ([-n[1] / r, n[0] / r, 0.0], [-n[2] * n[0] / r, -n[2] * n[1] / r, r]);
    // radii of curvature of WGS84 along the parallel and the meridian
    let w = 1.0 - 0.006_694_379_990_14 * n[2] * n[2];
    let (pv, me) = (6_378_137.0 / w.sqrt(), 6_378_137.0 * (1.0 - 0.006_694_379_990_14) / (w * w.sqrt()));
    let along = |p: [f64; 3], q: [f64; 3]| {
        let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let dot = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
        [dot(e) * pv / 2.0, dot(b) * me / 2.0]
    };
    [along(normal(face, x + c, y), normal(face, x - c, y)), along(normal(face, x, y + c), normal(face, x, y - c))]
}

/// Gradient (east, north) and second derivatives (east-east, east-north, north-north) from a 3 x 3
/// grid of heights (rows along j) by Evans' least-squares quadratic.
fn shape(z: [[f32; 3]; 3], m: [[f64; 2]; 2]) -> ([f32; 2], [f32; 3]) {
    let z = z.map(|r| r.map(|v| f64::from(v - z[1][1])));
    let col = |x: usize| z[0][x] + z[1][x] + z[2][x];
    let row = |y: usize| z[y][0] + z[y][1] + z[y][2];
    let (gi, gj) = ((col(2) - col(0)) / 6.0, (row(2) - row(0)) / 6.0);
    let hii = (col(2) + col(0) - 2.0 * col(1)) / 3.0;
    let hjj = (row(2) + row(0) - 2.0 * row(1)) / 3.0;
    let hij = (z[2][2] + z[0][0] - z[2][0] - z[0][2]) / 4.0;
    let [[a, b], [c, d]] = m;
    let det = a * d - b * c;
    // rows of the inverse: d(i, j) per metre east, north
    let (e, n) = ([d / det, -b / det], [-c / det, a / det]);
    let g = [e[0] * gi + e[1] * gj, n[0] * gi + n[1] * gj];
    let q = |u: [f64; 2], v: [f64; 2]| u[0] * v[0] * hii + (u[0] * v[1] + u[1] * v[0]) * hij + u[1] * v[1] * hjj;
    (g.map(|v| v as f32), [q(e, e) as f32, q(e, n) as f32, q(n, n) as f32])
}

/// Curvature along and across the fall, and the mixed derivative (twist) down the fall and along
/// (-down.y, down.x). Turned after interpolating, else a plunging crest between two cells answers
/// with the directions of its flanks (form-crests). On level ground the fall has no direction:
/// there both curvatures go to their mean, without a step.
fn turned(g: [f32; 2], [ee, en, nn]: [f32; 3]) -> ([f32; 2], f32) {
    let (s2, k) = (g[0] * g[0] + g[1] * g[1], 0.02 * 0.02);
    let mean = 0.5 * (ee + nn) * k;
    let along = (g[0] * g[0] * ee + 2.0 * g[0] * g[1] * en + g[1] * g[1] * nn + mean) / (s2 + k);
    let across = (g[1] * g[1] * ee - 2.0 * g[0] * g[1] * en + g[0] * g[0] * nn + mean) / (s2 + k);
    let twist = ((g[0] * g[0] - g[1] * g[1]) * en + g[0] * g[1] * (nn - ee)) / (s2 + k);
    ([along, across], twist)
}

/// The neighbours of a cell of an n x n grid and their distances, m.
pub(crate) fn around(c: usize, n: usize, len: [f32; 2]) -> impl Iterator<Item = (usize, f32)> {
    let (x, y, m, diag) = ((c % n) as i64, (c / n) as i64, n as i64, len[0].hypot(len[1]));
    let nb = [(1i64, 0i64, len[0]), (-1, 0, len[0]), (0, 1, len[1]), (0, -1, len[1]), (1, 1, diag), (1, -1, diag), (-1, 1, diag), (-1, -1, diag)];
    nb.into_iter().filter_map(move |(dx, dy, l)| {
        let (a, b) = (x + dx, y + dy);
        (a >= 0 && b >= 0 && a < m && b < m).then_some(((b * m + a) as usize, l))
    })
}

/// Heights with every hollow filled to its lip, in 0.1 mm, and the cells from the lowest up.
pub(crate) fn flood(h: &[f32], n: usize) -> (Vec<i64>, Vec<usize>) {
    // Heights as integer 0.1 mm keep the heap's order exact.
    let q = |v: f32| (f64::from(v) * 1e4) as i64;
    let mut z = vec![i64::MAX; n * n];
    let mut heap = BinaryHeap::new();
    for c in 0..n * n {
        let (x, y) = (c % n, c / n);
        if x == 0 || y == 0 || x == n - 1 || y == n - 1 {
            z[c] = q(h[c]);
            heap.push(Reverse((z[c], c)));
        }
    }
    let mut order = Vec::with_capacity(n * n);
    while let Some(Reverse((zc, c))) = heap.pop() {
        order.push(c);
        for (k, _) in around(c, n, [1.0, 1.0]) {
            if z[k] == i64::MAX {
                z[k] = q(h[k]).max(zc + 1);
                heap.push(Reverse((z[k], k)));
            }
        }
    }
    (z, order)
}

/// Contributing area (cells) and height above the channel the water reaches (m), on an n x n
/// grid. `len` is the cell's size along i and j, m.
fn drain(h: &[f32], n: usize, len: [f32; 2]) -> (Vec<f32>, Vec<f32>) {
    let (z, order) = flood(h, n);
    // Shares of the water a cell passes to each lower neighbour.
    let shares = |c: usize| {
        let (mut w, mut k, mut sum) = ([(0usize, 0.0f32); 8], 0, 0.0);
        for (a, l) in around(c, n, len) {
            if z[a] < z[c] {
                let s = (z[c] - z[a]) as f32 / l;
                w[k] = (a, s * s.sqrt().sqrt()); // slope^1.25
                sum += w[k].1;
                k += 1;
            }
        }
        for e in &mut w[..k] {
            e.1 /= sum;
        }
        (w, k)
    };
    let mut area = vec![1.0f32; n * n];
    for &c in order.iter().rev() {
        let (w, k) = shares(c);
        for &(a, s) in &w[..k] {
            area[a] += area[c] * s;
        }
    }
    // Height of the channel water arrives at: the mean over where it goes, so divides stay smooth.
    let mut base = vec![0.0f32; n * n];
    let (lo, hi) = ((CHANNEL[0] / (len[0] * len[1])).log2(), (CHANNEL[1] / (len[0] * len[1])).log2());
    for &c in &order {
        let (w, k) = shares(c);
        let on = if k == 0 { 1.0 } else { smooth(lo, hi, area[c].log2()) };
        let down: f32 = w[..k].iter().map(|&(a, s)| base[a] * s).sum();
        base[c] = on * h[c] + (1.0 - on) * down;
    }
    let above = (0..n * n).map(|c| (h[c] - base[c]).max(0.0)).collect();
    (area, above)
}

/// Height of steep ground above each cell of an n x n grid within reach, m.
fn cliffs(h: &[f32], g: &[[f32; 2]], n: usize, m: [[f32; 2]; 2]) -> Vec<f32> {
    let mut out = vec![0.0f32; n * n];
    let r = |v: [f32; 2]| (REACH[1] / v[0].hypot(v[1])).ceil() as i64;
    let (ri, rj) = (r(m[0]), r(m[1]));
    for (c, gc) in g.iter().enumerate() {
        let steep = smooth(STEEP[0], STEEP[1], gc[0].hypot(gc[1]));
        if steep == 0.0 {
            continue;
        }
        let (x, y) = ((c % n) as i64, (c / n) as i64);
        for b in (y - rj).max(0)..=(y + rj).min(n as i64 - 1) {
            for a in (x - ri).max(0)..=(x + ri).min(n as i64 - 1) {
                let k = b as usize * n + a as usize;
                let up = h[c] - h[k];
                if up * steep <= out[k] {
                    continue;
                }
                let (di, dj) = ((x - a) as f32, (y - b) as f32);
                let d = [di * m[0][0] + dj * m[1][0], di * m[0][1] + dj * m[1][1]];
                let l = d[0].hypot(d[1]).max(1.0);
                // Debris does not climb: ground that falls toward the cliff lies across a valley.
                let toward = (d[0] * g[k][0] + d[1] * g[k][1]) / l;
                let v = up * steep * (1.0 - smooth(REACH[0], REACH[1], l)) * smooth(-0.25, 0.0, toward);
                out[k] = out[k].max(v);
            }
        }
    }
    out
}

/// Lithologies of `stw_geology::LITHOLOGY` as ground, for places the ground map does not cover.
fn bedrock(lith: u8) -> Ground {
    match lith {
        3 => Ground::Limestone,
        4 => Ground::Shale,
        5 => Ground::Granite,
        2 | 6 | 7 => Ground::Quartzite,
        _ => Ground::Colluvium,
    }
}

/// What lies at the surface, from what is mapped. Bedrock counts where at least a tenth of the
/// cell is bare; below that the slope is mantled. A map at 1:500,000 knows no floodplains and no
/// slope: loose ground beside a river is alluvium, and too steep to be laid by water it is colluvium.
fn ground(mapped: Ground, rock: f32, slope: f32, by_river: bool) -> Ground {
    use Ground::*;
    let bed = matches!(mapped, Quartzite | Granite | Limestone | Shale);
    if bed && rock >= 0.1 {
        mapped
    } else if by_river && slope < 0.1 {
        Alluvium
    } else if bed || (slope > 0.25 && matches!(mapped, Alluvium | LakeBeds | Playa)) {
        Colluvium
    } else {
        mapped
    }
}

/// Floodplain: less than 4 m above or below a stream over 3 km2 and near it. The width grows with
/// the root of the area, 50 m to either side at 3 km2 and 300 m from 100 km2 on (estimate).
fn riverside(h: &[f32], area: &[f32], n: usize, len: [f32; 2]) -> Vec<bool> {
    let mut out = vec![false; n * n];
    let m2 = len[0] * len[1];
    for c in (0..n * n).filter(|&c| area[c] * m2 > 3e6) {
        let r = 300.0 * (area[c] * m2 / 1e8).min(1.0).sqrt();
        let (ri, rj) = ((r / len[0]) as i64, (r / len[1]) as i64);
        let (x, y) = ((c % n) as i64, (c / n) as i64);
        for b in (y - rj).max(0)..=(y + rj).min(n as i64 - 1) {
            for a in (x - ri).max(0)..=(x + ri).min(n as i64 - 1) {
                let (d, k) = (((a - x) as f32 * len[0]).hypot((b - y) as f32 * len[1]), b as usize * n + a as usize);
                out[k] |= d < r && (h[k] - h[c]).abs() < 4.0;
            }
        }
    }
    out
}

const KINDS: [Ground; 10] = [
    Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
    Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand,
];

/// The values of tile (ti, tj): OUT x OUT cells from BAND cells before its corner.
fn tile(src: &impl Source, face: u8, ti: i64, tj: i64) -> Vec<Cell> {
    let (i0, j0) = (ti * TILE - MARGIN, tj * TILE - MARGIN);
    let h = src.heights(face, i0, j0, WORK);
    let mid = metric(face, ti * TILE + TILE / 2, tj * TILE + TILE / 2);
    let len = mid.map(|v| v[0].hypot(v[1]) as f32);
    let (area, above) = drain(&h, WORK, len);
    let river = riverside(&h, &area, WORK, len);
    let cell_m2 = (mid[0][0] * mid[1][1] - mid[0][1] * mid[1][0]).abs() as f32;

    // Slope and curvature with about level-18 support: 1-2-1 over level 19, then the 3 x 3 fit.
    let at = |x: usize, y: usize| {
        let r = |y: usize| 0.25 * (h[y * WORK + x - 1] + h[y * WORK + x + 1]) + 0.5 * h[y * WORK + x];
        0.25 * (r(y - 1) + r(y + 1)) + 0.5 * r(y)
    };
    let form = |x: usize, y: usize, m: [[f64; 2]; 2]| {
        shape(std::array::from_fn(|b| std::array::from_fn(|a| at(x + a - 1, y + b - 1))), m)
    };

    // Steep ground above, on level-18 cells: the tile and the reach around it.
    let pad = (REACH[1] / (2.0 * len[0].min(len[1]))).ceil() as usize + 2;
    let nc = OUT / 2 + 2 * pad;
    let c0 = (MARGIN - BAND) as usize - 2 * pad;
    let m18 = mid.map(|v| v.map(|x| 2.0 * x as f32));
    let (mut hc, mut gc) = (Vec::with_capacity(nc * nc), Vec::with_capacity(nc * nc));
    for y in 0..nc {
        for x in 0..nc {
            let (a, b) = (c0 + 2 * x, c0 + 2 * y);
            hc.push(0.25 * (h[b * WORK + a] + h[b * WORK + a + 1] + h[(b + 1) * WORK + a] + h[(b + 1) * WORK + a + 1]));
            let g: [[f32; 2]; 4] = std::array::from_fn(|k| form(a + k % 2, b + k / 2, mid).0);
            gc.push([0, 1].map(|k| 0.25 * (g[0][k] + g[1][k] + g[2][k] + g[3][k])));
        }
    }
    let cl = cliffs(&hc, &gc, nc, m18);

    // Bare rock and lithology of the level-18 cells under the tile, one around.
    let (r0i, r0j) = ((ti * TILE - BAND) / 2 - 1, (tj * TILE - BAND) / 2 - 1);
    let nr = OUT / 2 + 2;
    let top = (1i64 << (LEVEL - 1)) - 1;
    let cell18 = |k: usize| ((r0i + (k % nr) as i64).clamp(0, top) as u32, (r0j + (k / nr) as i64).clamp(0, top) as u32);
    let rk: Vec<Option<(f32, u8)>> = (0..nr * nr).map(|k| src.rock(face, cell18(k).0, cell18(k).1)).collect();
    let unit: Vec<Option<Ground>> = (0..nr * nr).map(|k| src.unit(face, cell18(k).0, cell18(k).1)).collect();

    let sea = src.geoid(face, ((ti * TILE + TILE / 2) << SHIFT) as u32, ((tj * TILE + TILE / 2) << SHIFT) as u32);
    let mut out = Vec::with_capacity(OUT * OUT);
    for y in 0..OUT {
        for x in 0..OUT {
            let (wx, wy) = (x + (MARGIN - BAND) as usize, y + (MARGIN - BAND) as usize);
            let k = wy * WORK + wx;
            let m = metric(face, i0 + wx as i64, j0 + wy as i64);
            let (g, c) = form(wx, wy, m);
            let slope = g[0].hypot(g[1]);
            // Level-18 values at this level-19 cell's middle: 3/4 and 1/4 of the nearest two.
            let near = |v: usize| (v / 2, if v % 2 == 0 { v / 2 - 1 } else { v / 2 + 1 });
            let four = |x: usize, y: usize| {
                let ((a, a1), (b, b1)) = (near(x), near(y));
                [(a, b, 0.5625f32), (a1, b, 0.1875), (a, b1, 0.1875), (a1, b1, 0.0625)]
            };
            let cliff: f32 = four(x + 2 * pad, y + 2 * pad).iter().map(|&(a, b, w)| cl[b * nc + a] * w).sum();
            // Outside the rock field: from slope and unit, fitted to that field in three windows
            // (docs/research/landforms/fields.md).
            let guess = |u: Option<Ground>| match u {
                Some(Ground::Quartzite | Ground::Granite | Ground::Limestone | Ground::Shale) | None => 0.65 * smooth(0.5, 1.1, slope),
                _ => 0.15 * smooth(0.6, 1.0, slope),
            };
            let four_r = four(x + 2, y + 2);
            let rock: f32 = four_r.iter().map(|&(a, b, w)| { let k = b * nr + a; rk[k].map_or_else(|| guess(unit[k]), |r| r.0) * w }).sum();
            let q = four_r[0].1 * nr + four_r[0].0;
            // no map at all: limestone and sandstone make most of these ranges (estimate)
            let mapped = unit[q].or(rk[q].map(|r| bedrock(r.1))).unwrap_or(if slope > 0.35 { Ground::Limestone } else { Ground::Alluvium });
            let (a, elev) = (area[k] * cell_m2, h[k] - sea);
            let kind = ground(mapped, rock, slope, river[k]);
            let m = m.map(|v| v.map(|x| 2.0 * x as f32));
            out.push((
                [elev, g[0], g[1], c[0], c[1], a.log2(), above[k], cliff, rock, m[0][0], m[0][1], m[1][0], m[1][1], c[2]],
                KINDS.iter().position(|v| *v == kind).unwrap_or(5) as u8,
            ));
        }
    }
    out
}

/// The tiles that speak for cell `c` along one axis, and the share of the second.
fn owners(c: i64) -> (i64, i64, f32) {
    let (t, x) = (c.div_euclid(TILE), c.rem_euclid(TILE));
    if x < BAND {
        (t - 1, t, smooth(-(BAND as f32), BAND as f32, x as f32 + 0.5))
    } else if x >= TILE - BAND {
        (t, t + 1, smooth(-(BAND as f32), BAND as f32, (x - TILE) as f32 + 0.5))
    } else {
        (t, t, 0.0)
    }
}

/// Finished tiles, for making many windows. 24 MB each.
#[derive(Default)]
pub struct Tiles(HashMap<(u8, i64, i64), Vec<Cell>>);

impl Tiles {
    /// The fields of a window; makes the tiles that are still missing, four at a time.
    pub fn window(&mut self, src: &(impl Source + Sync), face: u8, i0: i64, j0: i64, n: usize) -> Fields {
        let span = |o: i64| owners(o - 1).0..=owners(o + n as i64).1;
        let todo: Vec<(i64, i64)> = span(j0).flat_map(|j| span(i0).map(move |i| (i, j)))
            .filter(|&(i, j)| !self.0.contains_key(&(face, i, j))).collect();
        for four in todo.chunks(4) {
            std::thread::scope(|s| {
                let work: Vec<_> = four.iter().map(|&(i, j)| ((face, i, j), s.spawn(move || tile(src, face, i, j)))).collect();
                self.0.extend(work.into_iter().map(|(k, w)| (k, w.join().expect("tile"))));
            });
        }
        Fields::cut(self, face, i0, j0, n)
    }
}

impl Fields {
    /// The fields of n x n level-19 cells from (i0, j0). Work goes by whole tiles, about a second
    /// each on one core: make one window for many pages, or keep the tiles ([`Tiles`]).
    pub fn new(src: &(impl Source + Sync), face: u8, i0: i64, j0: i64, n: usize) -> Fields {
        let mut t = Tiles::default();
        t.window(src, face, i0, j0, n)
    }

    /// From tiles that are all there.
    fn cut(tiles: &Tiles, face: u8, i0: i64, j0: i64, n: usize) -> Fields {
        let side = n + 2;
        let (a, b) = (i0 - 1, j0 - 1);
        let get = |ti: i64, tj: i64, ci: i64, cj: i64| {
            let t = &tiles.0[&(face, ti, tj)];
            t[(cj - tj * TILE + BAND) as usize * OUT + (ci - ti * TILE + BAND) as usize]
        };
        let cells = (0..side * side)
            .map(|k| {
                let (ci, cj) = (a + (k % side) as i64, b + (k / side) as i64);
                let ((i, i1, u), (j, j1, v)) = (owners(ci), owners(cj));
                if i == i1 && j == j1 {
                    return get(i, j, ci, cj);
                }
                let (mut f, mut best) = ([0.0; F], (0.0, 0));
                for (ti, tj, w) in [(i, j, (1.0 - u) * (1.0 - v)), (i1, j, u * (1.0 - v)), (i, j1, (1.0 - u) * v), (i1, j1, u * v)] {
                    if w > 0.0 {
                        let c = get(ti, tj, ci, cj);
                        (0..F).for_each(|q| f[q] += w * c.0[q]);
                        if w > best.0 {
                            best = (w, c.1);
                        }
                    }
                }
                (f, best.1)
            })
            .collect();
        Fields { face, i0, j0, n, cells }
    }

    /// The four cells around a place and their shares.
    fn corners(&self, i: u32, j: u32) -> [(&Cell, f32); 4] {
        let side = self.n + 2;
        let one = f64::from(1u32 << SHIFT);
        let f = |v: u32, o: i64| {
            let x = (f64::from(v) / one - 0.5 - (o - 1) as f64).clamp(0.0, side as f64 - 1.001);
            (x as usize, x.fract() as f32)
        };
        let ((x, u), (y, v)) = (f(i, self.i0), f(j, self.j0));
        let c = |a: usize, b: usize| &self.cells[(y + b) * side + x + a];
        [(c(0, 0), (1.0 - u) * (1.0 - v)), (c(1, 0), u * (1.0 - v)), (c(0, 1), (1.0 - u) * v), (c(1, 1), u * v)]
    }

    /// What is known about a level-32 address inside the window, without steps except in `ground`,
    /// which is the kind with the largest share (see [`Fields::grounds`]).
    pub fn site(&self, i: u32, j: u32) -> Site {
        let mut f = [0.0f32; F];
        for (c, w) in self.corners(i, j) {
            (0..F).for_each(|q| f[q] += w * c.0[q]);
        }
        let (g, n) = self.grounds(i, j);
        let ground = g[..n].iter().fold(g[0], |a, b| if b.1 > a.1 { *b } else { a }).0;
        let (curv, twist) = turned([f[1], f[2]], [f[3], f[4], f[13]]);
        Site {
            face: self.face, i, j, metric: [[f[9], f[10]], [f[11], f[12]]], elev: f[0], grad: [f[1], f[2]],
            curv, area: f[5].exp2(), above_channel: f[6], cliff_above: f[7], ground, rock: f[8], twist,
        }
    }

    /// The kinds of ground around a place with their shares (sum 1, continuous) and how many.
    /// Blend a landform over them and no height steps where the map changes.
    pub fn grounds(&self, i: u32, j: u32) -> ([(Ground, f32); 4], usize) {
        let (mut out, mut n) = ([(Ground::Colluvium, 0.0); 4], 0);
        for (c, w) in self.corners(i, j) {
            let g = KINDS[c.1 as usize];
            if let Some(e) = out[..n].iter_mut().find(|e| e.0 == g) {
                e.1 += w;
            } else {
                out[n] = (g, w);
                n += 1;
            }
        }
        (out, n)
    }
}

/// The engine's pages. `rock` answers for a level-18 cell, from `stw_geology::RockField::word`.
#[cfg(feature = "in_crate")]
pub struct Pages<'a, R> {
    pub store: &'a crate::pages::PageStore,
    pub rock: R,
    /// [`GroundMap::open`].
    pub ground: Option<&'a GroundMap>,
}

#[cfg(feature = "in_crate")]
impl<R: Fn(u8, u32, u32) -> Option<(f32, u8)>> Source for Pages<'_, R> {
    fn heights(&self, face: u8, i0: i64, j0: i64, n: usize) -> Vec<f32> {
        use crate::pages::{PAGE_CELLS, PageKey};
        let (p, side, top) = (self.store, i64::from(PAGE_CELLS), (1i64 << LEVEL) - 1);
        let mut out = vec![0.0f32; n * n];
        let mut last: Option<(i64, i64, Option<PageKey>)> = None;
        for y in 0..n {
            for x in 0..n {
                let (ci, cj) = ((i0 + x as i64).clamp(0, top), (j0 + y as i64).clamp(0, top));
                let key = match last {
                    Some((a, b, k)) if a == ci / side && b == cj / side => k,
                    _ => p.deepest(face, (ci as u64) << SHIFT, (cj as u64) << SHIFT, LEVEL as u8),
                };
                last = Some((ci / side, cj / side, key));
                let Some(key) = key else { continue };
                let page = p.get(key).expect("deepest page exists");
                let s = 1.0 / f64::from(1u32 << (LEVEL as u8 - key.level));
                let at = |c: i64, o: u32| (c as f64 + 0.5) * s - 0.5 - f64::from(o * PAGE_CELLS) + 2.0;
                let (u, v) = (at(ci, key.pi), at(cj, key.pj));
                let (a, b, fu, fv) = (u.floor() as i64, v.floor() as i64, u.fract(), v.fract());
                let row = |b: i64| page.h_at(a, b) * (1.0 - fu) + page.h_at(a + 1, b) * fu;
                out[y * n + x] = (row(b) * (1.0 - fv) + row(b + 1) * fv) as f32;
            }
        }
        out
    }
    fn rock(&self, face: u8, ci: u32, cj: u32) -> Option<(f32, u8)> {
        (self.rock)(face, ci, cj)
    }
    fn unit(&self, face: u8, ci: u32, cj: u32) -> Option<Ground> {
        self.ground?.at(face, ci, cj)
    }
    fn geoid(&self, face: u8, i: u32, j: u32) -> f32 {
        let n = stw_planet_shape::cube::finest_to_normal(face, u64::from(i), u64::from(j));
        let (lat, lon) = stw_planet_shape::ellipsoid::geodetic_from_normal(n);
        stw_planet_shape::geoid::global_grid().map_or(-17.1, |g| g.n_bicubic(lat.to_degrees(), lon.to_degrees()) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hills 300 m high and 1.6 km apart on a plane, from integer cells only.
    struct Hills;
    impl Source for Hills {
        fn heights(&self, _: u8, i0: i64, j0: i64, n: usize) -> Vec<f32> {
            (0..n * n).map(|k| {
                let (x, y) = ((i0 + (k % n) as i64) as f32, (j0 + (k / n) as i64).rem_euclid(1 << 14) as f32);
                let x = x.rem_euclid(16384.0);
                1500.0 + 0.3 * x + 0.9 * y + 150.0 * (x * 0.0654).sin() * (y * 0.0571).cos()
            }).collect()
        }
        fn rock(&self, _: u8, ci: u32, cj: u32) -> Option<(f32, u8)> { Some(((ci / 40 % 2) as f32 * 0.5, (cj / 50 % 5) as u8 + 1)) }
    }

    /// Page sets as files, read without the crate.
    struct Files { h: HashMap<(u32, u32, u32), usize>, hb: Vec<u8>, r: HashMap<(u32, u32), usize>, rb: Vec<u8>, nr: usize, map: GroundMap }
    fn u(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
    impl Files {
        fn open(heights: &str, rock: &str, map: &str) -> Files {
            let (hb, rb) = (std::fs::read(heights).unwrap(), std::fs::read(rock).unwrap());
            assert_eq!(u(&hb, 8), LEVEL);
            let h = (0..u(&hb, 12) as usize).map(|k| { let o = 20 + 28 * k; ((u(&hb, o), u(&hb, o + 4), u(&hb, o + 8)), k) }).collect();
            let nr = u(&rb, 12) as usize;
            let r = (0..nr).map(|k| { let o = 20 + 12 * k; ((u(&rb, o + 4), u(&rb, o + 8)), k) }).collect();
            Files { h, hb, r, rb, nr, map: GroundMap::read(&std::fs::read(map).unwrap()).unwrap() }
        }
    }
    impl Source for Files {
        fn heights(&self, face: u8, i0: i64, j0: i64, n: usize) -> Vec<f32> {
            let start = 20 + 28 * self.h.len();
            (0..n * n).map(|k| {
                let (ci, cj) = (i0 + (k % n) as i64, j0 + (k / n) as i64);
                let Some(&p) = self.h.get(&(u32::from(face), (ci / 64) as u32, (cj / 64) as u32)) else { return 0.0 };
                let f = |o: usize| f32::from_bits(u(&self.hb, 20 + 28 * p + o));
                let o = start + 2 * (p * 68 * 68 + (cj % 64 + 2) as usize * 68 + (ci % 64 + 2) as usize);
                f(12) + f(16) * f32::from(u16::from_le_bytes([self.hb[o], self.hb[o + 1]]))
            }).collect()
        }
        fn rock(&self, _: u8, ci: u32, cj: u32) -> Option<(f32, u8)> {
            let p = *self.r.get(&(ci / 64, cj / 64))?;
            let w = u(&self.rb, 20 + 12 * self.nr + 4 * (p * 4096 + (cj % 64 * 64 + ci % 64) as usize));
            let lith = (w >> 24 & 15) as u8;
            (lith > 0).then_some(((w & 255) as f32 / 255.0, lith))
        }
        fn unit(&self, face: u8, ci: u32, cj: u32) -> Option<Ground> { self.map.at(face, ci, cj) }
    }

    /// The parts of a Site that must not step.
    fn numbers(s: &Site) -> [f32; 9] {
        [s.elev, s.grad[0] * 100.0, s.grad[1] * 100.0, s.curv[0] * 1e3, s.curv[1] * 1e3, s.area.log2(), s.above_channel, s.cliff_above, s.rock * 10.0]
    }

    const I: i64 = 91 * TILE;
    const J: i64 = 300 * TILE;

    #[test]
    fn windows_agree_and_nothing_steps() {
        // two windows across a corner of four tiles
        let a = Fields::new(&Hills, 4, I - 60, J - 60, 120);
        let b = Fields::new(&Hills, 4, I - 40, J - 50, 100);
        for k in 0..4000i64 {
            let (i, j) = (((I - 38) << SHIFT) + k * 151, ((J - 45) << SHIFT) + k * 170);
            let (s, t) = (a.site(i as u32, j as u32), b.site(i as u32, j as u32));
            assert_eq!(numbers(&s).map(f32::to_bits), numbers(&t).map(f32::to_bits), "place {i} {j}");
            assert_eq!(s.ground, t.ground);
        }
        // every edge between two cells' interpolation areas (the cell middles): 2 mm on either side
        let half = 1i64 << (SHIFT - 1);
        for c in -55..55 {
            let j = ((J + 7 + c / 3) << SHIFT) + 1234;
            let m = ((I + c) << SHIFT) + half;
            let (p, q) = (a.site((m - 1) as u32, j as u32), a.site((m + 1) as u32, j as u32));
            for (x, y) in numbers(&p).iter().zip(numbers(&q)) {
                assert!((x - y).abs() < 0.05, "cell {c}: {:?} {:?}", numbers(&p), numbers(&q));
            }
            let sum: f32 = a.grounds(m as u32, j as u32).0.iter().map(|g| g.1).sum();
            assert!((sum - 1.0).abs() < 1e-5);
        }
        // the edge between two tiles is no rougher than any other column
        let rough = |c: i64| (-50..50).map(|o: i64| {
            let at = |c: i64| a.site((((I + c) << SHIFT) + half) as u32, (((J + o) << SHIFT) + half) as u32);
            let (p, q) = (at(c), at(c + 1));
            (p.area / q.area).log2().abs() + (p.above_channel - q.above_channel).abs() / 10.0
        }).sum::<f32>();
        let all = (-50..50).map(rough).sum::<f32>() / 100.0;
        assert!(rough(-1) < 1.5 * all, "{} {all}", rough(-1));
    }

    #[test]
    fn slope_and_curvature_of_known_surfaces() {
        let m = [[30.0, 4.0], [-3.0, 36.0]];
        let grid = |f: &dyn Fn(f64, f64) -> f64| std::array::from_fn(|b| std::array::from_fn(|a| {
            let (i, j) = (a as f64 - 1.0, b as f64 - 1.0);
            f(i * m[0][0] + j * m[1][0], i * m[0][1] + j * m[1][1]) as f32
        }));
        let near = |a: f32, b: f32| assert!((a - b).abs() < 2e-4, "{a} {b}");
        // rises east at 0.5, a hollow across the fall (1/250 m), rounded along it (1/500 m)
        let (g, h) = shape(grid(&|x, y| 0.5 * x + y * y / 500.0 - x * x / 1000.0 + x * y / 800.0), m);
        let (c, t) = turned(g, h);
        near(g[0], 0.5); near(g[1], 0.0); near(c[0], -0.002); near(c[1], 0.004);
        // down is west, so across is south: d2z/dx dy keeps its sign
        near(t, 0.00125);
        // halfway between two cells on the flanks of a crest that plunges north: across it, not along
        let crest = |x0: f64| shape(grid(&|x, y| -0.01 * (x + x0) * (x + x0) - 0.2 * y), m);
        let ((g, p), (h, q)) = (crest(-8.0), crest(8.0));
        let mid = |a: f32, b: f32| 0.5 * (a + b);
        let (c, _) = turned([mid(g[0], h[0]), mid(g[1], h[1])], std::array::from_fn(|k| mid(p[k], q[k])));
        near(c[0], -0.01 * 0.0004 / 0.0404); near(c[1], -0.02 * 0.0402 / 0.0404);
        // the metric at 40.6 N 111.8 W: level-18 cells there are 30 to 40 m
        let t = metric(4, 91 << 9, 300 << 9);
        let area = (t[0][0] * t[1][1] - t[0][1] * t[1][0]).abs() * 4.0;
        assert!((700.0..1700.0).contains(&area), "{area}");
    }

    #[test]
    fn water_gathers_and_debris_stays_on_its_side() {
        // V valley along x that falls toward x = 0
        let n = 256;
        let h: Vec<f32> = (0..n * n).map(|c| ((c / n) as f32 - 128.0).abs() * 8.0 + (c % n) as f32).collect();
        let (a, up) = drain(&h, n, [16.0, 16.0]);
        assert!(a[128 * n + 2] > 0.5 * (n * n) as f32, "outlet {}", a[128 * n + 2]);
        assert!(up[128 * n + 60] < 0.5, "channel {}", up[128 * n + 60]);
        assert!((up[90 * n + 60] - 38.0 * 8.0).abs() < 40.0, "slope {}", up[90 * n + 60]);
        // a wall of slope 1.5, 300 m high, above a floor; across the floor a slope of 0.6 up again
        let z = |x: i64| match x { ..=39 => 960.0, 40..=49 => 960.0 - 48.0 * (x - 39) as f32, 50..=59 => 480.0, _ => 480.0 + 19.2 * (x - 59) as f32 };
        let n = 100;
        let h: Vec<f32> = (0..n * n).map(|c| z((c % n) as i64)).collect();
        let g: Vec<[f32; 2]> = (0..n * n).map(|c| { let x = (c % n) as i64; [(z(x + 1) - z(x - 1)) / 64.0, 0.0] }).collect();
        let c = cliffs(&h, &g, n, [[32.0, 0.0], [0.0, 32.0]]);
        let at = |x: usize| c[50 * n + x];
        assert!(at(51) > 380.0, "foot {}", at(51));
        assert_eq!(at(61), 0.0); // the far side
        assert_eq!(at(75), 0.0); // beyond reach
        assert_eq!(at(20), 0.0); // the plateau
    }

    #[test]
    fn the_map_reads_back() {
        // two rows of five cells from (10, 20): 1 1 0 0 8 / 5 5 5 5 5
        let words = [18u32, 10, 20, 5, 2, 4, 0, 3, 4, 1, 2 << 8, 4 << 8 | 8, 5];
        let b: Vec<u8> = b"STWGRD01".iter().copied().chain(words.iter().flat_map(|w| w.to_le_bytes())).collect();
        let m = GroundMap::read(&b).unwrap();
        let row = |j: u32| (9..16).map(|i| m.at(4, i, j)).collect::<Vec<_>>();
        let (q, t) = (Some(Ground::Quartzite), Some(Ground::Till));
        assert_eq!(row(20), [None, q, q, None, None, Some(Ground::LakeBeds), None]);
        assert_eq!(row(21), [None, t, t, t, t, t, None]);
        assert_eq!(m.at(3, 11, 20), None);
        assert!(GroundMap::read(&b[..b.len() - 4]).is_none());
    }

    /// Fields at the addresses in `POINTS` ("name i j" per line, face 4), from the page files
    /// `HEIGHTS` (level 19), `ROCK` (level 18) and `GROUND` (`tools/ground_map.py`). One line of numbers each.
    #[test]
    #[ignore]
    fn points() {
        let env = |k: &str| std::env::var(k).unwrap();
        let src = Files::open(&env("HEIGHTS"), &env("ROCK"), &env("GROUND"));
        let text = std::fs::read_to_string(env("POINTS")).unwrap();
        let mut done = Tiles::default();
        for l in text.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let (i, j): (u32, u32) = (w[1].parse().unwrap(), w[2].parse().unwrap());
            let key = (i64::from(i >> SHIFT) / 64, i64::from(j >> SHIFT) / 64);
            let f = done.window(&src, 4, key.0 * 64, key.1 * 64, 64);
            let (s, (g, n)) = (f.site(i, j), f.grounds(i, j));
            println!("ROW {} {:.1} {:.3} {:.0} {:.5} {:.5} {:.0} {:.1} {:.1} {:?} {:.3} {:?}", w[0], s.elev, s.slope(), s.aspect().to_degrees().rem_euclid(360.0),
                s.curv[0], s.curv[1], s.area, s.above_channel, s.cliff_above, s.ground, s.rock, &g[..n]);
        }
    }
}
