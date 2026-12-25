//! `water-build`: the water raster of the Salt Lake showcase region (water-lakes-0003),
//! from terrain v4's own heights so the bed and the water share one datum chain.
//!
//! ```text
//! water-build [--month M] [--out DIR] [--sub N]
//! water-build --tarn-source REGION --body 3,4,5 --out DIR [--month M]
//! ```
//! Writes `DIR/m{MM}/` (default `$STW_DATA/derived/water-lakes/v1/m06`): `region.json`
//! (box, body table, report), `body.u8`, `coverage.u8`, `shore.i16`, `fetch.u16`, and
//! copies the Great Salt Lake level grid (`tools/level_grid.py`, built first) next to them.
//!
//! Bodies:
//! - Great Salt Lake: 4,207.0 ft NGVD29 annual mean (README Decision 1) plus the month's
//!   measured anomaly, through VERTCON, GEOID18 and NAD83(2011) -> ITRF2014 @2020.0
//!   (`level_grid.py`), the chain terrain's lidar heights went through. Flood fill from
//!   one seed per bay over the terrain samples below the level (connected only).
//! - Utah Lake: the level of its flattened DEM water surface (median in a 2 km box at the
//!   seed) + 0.15 m; fill limited to the lake box and to 1.5 m below the level, so the
//!   outlet channel (the Jordan River) is not flooded downstream. Provenance: today's
//!   level, not the natural one (README Open question 6).
//! - Tarns over the Wasatch lidar (`TARN_BOX`, valley-view-0005; was a 5 km disc around
//!   Broads Fork Twin Peaks): hydro-flattened lidar surfaces (3 x 3 height range under 2 cm
//!   over at least 1,000 m^2) at 4 m sampling, above `TARN_MIN_LEVEL_M`; level = the flat
//!   surface + 0.05 m. Named from OpenStreetMap (`TARN_NAMES`, within 250 m of the centroid);
//!   OSM bodies named "... Reservoir" are constructed and left out (un-humaning). Lakes where
//!   v4 has no lidar (Red Pine, White Pine, Desolation) are not found (see `find_tarns`). Each tarn
//!   reports the area below its level within one texel of its shore outside its flat surface
//!   (`spill_m2`: what the per-pixel shoreline test would flood); tarn texels are dilated by one like the lakes'.
//!   The 2-sample edge ring below the level joins the tarn. Beds synthesized.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use stw_terrain::Terrain;
use stw_water_lakes::{FETCH_DIRS, FETCH_UNIT_M, FORMAT, LevelGrid, SHORE_UNIT_M};

/// Region box (S, N, W, E), degrees: the Great Salt Lake, Utah Lake and the Wasatch tarns.
const BOX: (f64, f64, f64, f64) = (39.95, 42.05, -113.85, -111.55);
/// Texel: 3 arcsec (about 93 m N-S, 70 m E-W at 41 N).
const STEP: f64 = 1.0 / 1200.0;
/// Terrain level sampled for the coverage (Copernicus native level in v4 pages).
const LEVEL_MAIN: u8 = 19;
/// Terrain level for tarn detection (4 m class lattice under the lidar).
const LEVEL_TARN: u8 = 22;
const FT: f64 = 1200.0 / 3937.0;
/// Great Salt Lake monthly level anomaly, ft (README Decision 1, measured 1991 to 2020
/// south arm). February, April and September are interpolated (not in the README table).
/// Snowmelt level of the tarns above their autumn lidar surface, by month. UNVERIFIED: set from
/// the shore in the July 2023 Cecret Lake photos (bench/alpine).
const TARN_ANOMALY_M: [f64; 12] = [0.0, 0.0, 0.0, 0.0, 0.3, 0.7, 0.6, 0.3, 0.1, 0.0, 0.0, 0.0];
const GSL_ANOMALY_FT: [f64; 12] = [-0.19, 0.15, 0.49, 0.70, 0.88, 0.83, 0.40, -0.19, -0.55, -0.85, -0.86, -0.73];
const GSL_SEEDS: [(&str, f64, f64); 4] = [
    ("Gilbert Bay", 41.00, -112.45),
    ("Gunnison Bay", 41.45, -112.75),
    ("Farmington Bay", 40.98, -112.05),
    ("Bear River Bay", 41.38, -112.25),
];
const UTAH_SEED: (f64, f64) = (40.22, -111.80);
const UTAH_BOX: (f64, f64, f64, f64) = (39.98, 40.38, -111.96, -111.62);
/// Broads Fork Twin Peaks summit (approximate; distances reported from here).
const TWIN_PEAKS: (f64, f64) = (40.5946, -111.7251);
/// Tarn search box (S, N, W, E), degrees: the Wasatch inside the region box and the lidar
/// (terrain v4 1 m lidar ends near 111.59 W; east of it the 30 m data is not 2 cm flat).
const TARN_BOX: (f64, f64, f64, f64) = (40.45, 40.80, -111.85, -111.55);
/// Lowest tarn level (ellipsoidal m): mountain lakes only, not valley ponds.
const TARN_MIN_LEVEL_M: f32 = 2_200.0;
/// OpenStreetMap `natural=water` names in `TARN_BOX` (Overpass, 2026-12-12; ODbL): name,
/// centroid lat, lon, OSM `water` tag.
const TARN_NAMES: [(&str, f64, f64, &str); 36] = [
    ("Alpine Lake", 40.68163, -111.58434, "lake"), ("Beaver Pond", 40.64878, -111.64846, "pond"),
    ("Bloods Lake", 40.60137, -111.55128, ""), ("Cecret Lake", 40.57080, -111.62211, ""),
    ("Desolation Lake", 40.65949, -111.60256, ""), ("Dog Lake (Mill D)", 40.66719, -111.63961, ""),
    ("Dog Lake (Brighton)", 40.58717, -111.58451, "lake"), ("Dry Lake", 40.64161, -111.59216, "pond"),
    ("Forest Lake", 40.51129, -111.58584, "lake"), ("Lackawaxen Lake", 40.59176, -111.55503, "lake"),
    ("Lake Blanche", 40.60579, -111.69335, "reservoir"), ("Lake Catherine", 40.58089, -111.59330, "lake"),
    ("Lake Flora", 40.57230, -111.62955, ""), ("Lake Florence", 40.60524, -111.69652, "reservoir"),
    ("Lake Hardy", 40.52447, -111.73351, "lake"), ("Lake Lillian", 40.60350, -111.69761, "reservoir"),
    ("Lake Martha", 40.58543, -111.59190, "lake"), ("Lake Mary", 40.58914, -111.59015, "reservoir"),
    ("Lake Salamander", 40.70135, -111.60692, "lake"), ("Lake Solitude", 40.60385, -111.59998, "pond"),
    ("Lawry's Lake", 40.69360, -111.75119, "lake"), ("Pittsburg Lake", 40.55849, -111.61668, ""),
    ("Red Pine Lake (Mill D)", 40.66776, -111.59597, "lake"), ("Red Pine Lake", 40.54306, -111.69348, "reservoir"),
    ("Silver Glance Lake", 40.53155, -111.67074, "lake"), ("Silver Lake (Brighton)", 40.60390, -111.58818, "lake"),
    ("Silver Lake (American Fork)", 40.52172, -111.67265, "lake"), ("Upper Red Pine Lake", 40.53915, -111.68846, ""),
    ("White Pine Lake", 40.54142, -111.67957, "lake"), ("Willow Lake", 40.63701, -111.59726, ""),
    ("Twin Lakes Reservoir", 40.59708, -111.59991, "reservoir"), ("Silver Lake Flat Reservoir", 40.50327, -111.65701, "reservoir"),
    ("Upper Bells Canyon Reservoir", 40.53992, -111.74893, "reservoir"), ("Lower Bells Canyon Reservoir", 40.56492, -111.79566, "reservoir"),
    ("Tibble Fork Reservoir", 40.48278, -111.64303, "reservoir"), ("Pinebrook Pond", 40.74563, -111.57040, "pond"),
];
const TARN_STEP_M: f64 = 4.0;
const TARN_FLAT_M: f64 = 0.02;
const TARN_MIN_AREA_M2: f64 = 1_000.0;

const M_PER_DEG: f64 = 111_195.0;

struct Grid {
    rows: usize,
    cols: usize,
    north: f64,
    west: f64,
    step: f64,
}

impl Grid {
    fn latlon(&self, x: usize, y: usize) -> (f64, f64) {
        (self.north - (y as f64 + 0.5) * self.step, self.west + (x as f64 + 0.5) * self.step)
    }
    fn at(&self, lat: f64, lon: f64) -> Option<(usize, usize)> {
        let (x, y) = ((lon - self.west) / self.step, (self.north - lat) / self.step);
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.cols && (y as usize) < self.rows).then_some((x as usize, y as usize))
    }
}

fn sample(t: &Terrain, g: &Grid, level: u8) -> Vec<f32> {
    (0..g.rows)
        .into_par_iter()
        .flat_map_iter(|y| {
            (0..g.cols).map(move |x| {
                let (lat, lon) = g.latlon(x, y);
                t.height_at(lat, lon, level).0 as f32
            })
        })
        .collect()
}

/// 4-connected flood fill over `ok`, from `seeds`; marks `out` with `id`. Returns the count.
fn fill(g: &Grid, ok: &dyn Fn(usize, usize) -> bool, seeds: &[(usize, usize)], out: &mut [u8], id: u8) -> usize {
    let mut q = VecDeque::new();
    for &(x, y) in seeds {
        if ok(x, y) && out[y * g.cols + x] == 0 {
            out[y * g.cols + x] = id;
            q.push_back((x, y));
        }
    }
    let mut n = q.len();
    while let Some((x, y)) = q.pop_front() {
        let nb = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
        for (a, b) in nb {
            if a < g.cols && b < g.rows && out[b * g.cols + a] == 0 && ok(a, b) {
                out[b * g.cols + a] = id;
                q.push_back((a, b));
                n += 1;
            }
        }
    }
    n
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

struct Tarn {
    level: f64,
    lat: f64,
    lon: f64,
    area_m2: f64,
    mask: Vec<(f64, f64)>,
    name: Option<&'static str>,
    osm_water: &'static str,
    spill_m2: f64,
    spill_dilated_m2: f64,
    /// Area of one detection sample (m^2).
    cell_m2: f64,
}

/// Hydro-flattened mountain water surfaces over the Wasatch lidar (4 m, `LEVEL_TARN`).
/// Lakes where v4 has no lidar (x44y449: Red Pine, White Pine; x44y451 and up, east of
/// 450 km: Desolation, Brighton's Silver Lake) are not found: Copernicus GLO-30 is not
/// flattened over them (0.6 to 0.8 m median 3 x 3 range at level 19), so they wait for those
/// lidar tiles in the terrain pages.
fn find_tarns(t: &Terrain) -> Vec<Tarn> {
    let mut out = find_flat(t, LEVEL_TARN, TARN_STEP_M, TARN_FLAT_M, TARN_MIN_AREA_M2, 0.05);
    out.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
    out
}

fn find_flat(t: &Terrain, level_tarn: u8, step_m: f64, flat_m: f64, min_area_m2: f64, margin_m: f64) -> Vec<Tarn> {
    let (s, nn, w, e) = TARN_BOX;
    let coslat = (0.5 * (s + nn)).to_radians().cos();
    let dlat = step_m / M_PER_DEG;
    let dlon = step_m / (M_PER_DEG * coslat);
    let rows = ((nn - s) / dlat) as usize;
    let cols = ((e - w) / dlon) as usize;
    let g = Grid { rows, cols, north: nn, west: w, step: dlat };
    let t0 = Instant::now();
    let h: Vec<f32> = (0..rows)
        .into_par_iter()
        .flat_map_iter(|y| {
            (0..cols).map(move |x| {
                let lat = g.north - (y as f64 + 0.5) * dlat;
                let lon = g.west + (x as f64 + 0.5) * dlon;
                t.height_at(lat, lon, level_tarn).0 as f32
            })
        })
        .collect();
    eprintln!("  tarn search (level {level_tarn}): {cols} x {rows} samples at {step_m} m in {:.1} s", t0.elapsed().as_secs_f64());
    let flat = |x: usize, y: usize| {
        if x == 0 || y == 0 || x + 1 >= cols || y + 1 >= rows || h[y * cols + x] < TARN_MIN_LEVEL_M {
            return false;
        }
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for b in y - 1..=y + 1 {
            for a in x - 1..=x + 1 {
                lo = lo.min(h[b * cols + a]);
                hi = hi.max(h[b * cols + a]);
            }
        }
        ((hi - lo) as f64) < flat_m
    };
    let n = cols; // row stride below
    let mut lab = vec![0u8; rows * cols];
    let mut out = Vec::new();
    for y in 0..rows {
        for x in 0..cols {
            if lab[y * n + x] != 0 || !flat(x, y) {
                continue;
            }
            // Fill this component (label 1 temporarily, then 2 when done).
            let h0 = h[y * n + x];
            let ok = |a: usize, b: usize| flat(a, b) && (h[b * n + a] - h0).abs() < 0.05;
            let mut q = VecDeque::from([(x, y)]);
            lab[y * n + x] = 1;
            let mut cells = vec![(x, y)];
            while let Some((cx, cy)) = q.pop_front() {
                for (a, b) in [(cx.wrapping_sub(1), cy), (cx + 1, cy), (cx, cy.wrapping_sub(1)), (cx, cy + 1)] {
                    if a < cols && b < rows && lab[b * n + a] == 0 && ok(a, b) {
                        lab[b * n + a] = 1;
                        q.push_back((a, b));
                        cells.push((a, b));
                    }
                }
            }
            if (cells.len() as f64 * step_m * step_m) < min_area_m2 {
                continue;
            }
            let level = median(cells.iter().map(|&(a, b)| h[b * n + a]).collect()) as f64 + margin_m;
            // The edge ring: water samples within 2 samples of the flat surface fail the 3 x 3
            // test (their window touches the shore) but are below the level; they belong to it.
            let core = cells.clone();
            for &(cx, cy) in &core {
                for b in cy.saturating_sub(2)..(cy + 3).min(rows) {
                    for a in cx.saturating_sub(2)..(cx + 3).min(cols) {
                        if lab[b * n + a] == 0 && (h[b * n + a] as f64) < level {
                            lab[b * n + a] = 1;
                            cells.push((a, b));
                        }
                    }
                }
            }
            let area = cells.len() as f64 * step_m * step_m;
            let ll: Vec<(f64, f64)> = cells.iter().map(|&(a, b)| (g.north - (b as f64 + 0.5) * dlat, g.west + (a as f64 + 0.5) * dlon)).collect();
            let (sl, so) = ll.iter().fold((0.0, 0.0), |(a, b), &(p, q)| (a + p, b + q));
            let k = ll.len() as f64;
            let (clat, clon) = (sl / k, so / k);
            let named = TARN_NAMES
                .iter()
                .map(|&(nm, la, lo, wt)| (nm, wt, ((la - clat) * M_PER_DEG).hypot((lo - clon) * M_PER_DEG * coslat)))
                .filter(|&(_, _, d)| d < 250.0)
                .min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((nm, _, _)) = named
                && nm.contains("Reservoir")
            {
                eprintln!("  skipped {nm} (constructed): {area:.0} m^2 at {clat:.5} {clon:.5}");
                continue;
            }
            // Spill: samples below the level but off the flat surface inside the region texels
            // that hold the tarn (`spill_m2`) and inside those dilated by one texel (`spill_dilated_m2`):
            // what the per-pixel shoreline test (bed below level) would flood there.
            let texel_of = |a: usize, b: usize| {
                let (la, lo) = (g.north - (b as f64 + 0.5) * dlat, g.west + (a as f64 + 0.5) * dlon);
                (((lo + 180.0) / STEP).floor() as i64, ((90.0 - la) / STEP).floor() as i64)
            };
            let mut t0 = std::collections::HashSet::new();
            for &(a, b) in &cells {
                t0.insert(texel_of(a, b));
            }
            let t1: std::collections::HashSet<(i64, i64)> = t0.iter().flat_map(|&(u, v)| (-1..=1).flat_map(move |du| (-1..=1).map(move |dv| (u + du, v + dv)))).collect();
            let r = (2.0 * STEP * M_PER_DEG / step_m).ceil() as usize;
            let (x0, x1) = cells.iter().fold((usize::MAX, 0), |(a, b), &(cx, _)| (a.min(cx), b.max(cx)));
            let (y0, y1) = cells.iter().fold((usize::MAX, 0), |(a, b), &(_, cy)| (a.min(cy), b.max(cy)));
            let (mut spill, mut spill_d) = (0usize, 0usize);
            for b in y0.saturating_sub(r)..(y1 + r + 1).min(rows) {
                for a in x0.saturating_sub(r)..(x1 + r + 1).min(cols) {
                    if lab[b * n + a] != 1 && (h[b * n + a] as f64) < level {
                        let tx = texel_of(a, b);
                        spill += t0.contains(&tx) as usize;
                        spill_d += t1.contains(&tx) as usize;
                    }
                }
            }
            for &(a, b) in &cells {
                lab[b * n + a] = 2;
            }
            out.push(Tarn {
                level, lat: clat, lon: clon, area_m2: area, mask: ll,
                name: named.map(|v| v.0), osm_water: named.map_or("", |v| v.1),
                spill_m2: spill as f64 * step_m * step_m,
                spill_dilated_m2: spill_d as f64 * step_m * step_m,
                cell_m2: step_m * step_m,
            });
        }
    }
    out
}

fn bearing_km(lat: f64, lon: f64) -> (f64, f64) {
    let (plat, plon) = TWIN_PEAKS;
    let dn = (lat - plat) * M_PER_DEG;
    let de = (lon - plon) * M_PER_DEG * plat.to_radians().cos();
    ((dn * dn + de * de).sqrt() / 1000.0, de.atan2(dn).to_degrees().rem_euclid(360.0))
}

/// Anisotropic two-pass chamfer distance (m) to the nearest texel where `src` holds.
fn chamfer(g: &Grid, src: &[bool]) -> Vec<f32> {
    let dy = (g.step * M_PER_DEG) as f32;
    let mut d = vec![f32::MAX; g.rows * g.cols];
    for (i, &s) in src.iter().enumerate() {
        if s {
            d[i] = 0.0;
        }
    }
    let dx_row: Vec<f32> = (0..g.rows).map(|y| (g.step * M_PER_DEG * g.latlon(0, y).0.to_radians().cos()) as f32).collect();
    for pass in 0..2 {
        let ys: Vec<usize> = if pass == 0 { (0..g.rows).collect() } else { (0..g.rows).rev().collect() };
        for &y in &ys {
            let dx = dx_row[y];
            let dd = (dx * dx + dy * dy).sqrt();
            let xs: Vec<usize> = if pass == 0 { (0..g.cols).collect() } else { (0..g.cols).rev().collect() };
            let (sx, sy): (isize, isize) = if pass == 0 { (-1, -1) } else { (1, 1) };
            for &x in &xs {
                let mut best = d[y * g.cols + x];
                let mut try_ = |a: isize, b: isize, w: f32| {
                    if a >= 0 && b >= 0 && (a as usize) < g.cols && (b as usize) < g.rows {
                        best = best.min(d[b as usize * g.cols + a as usize] + w);
                    }
                };
                let (xi, yi) = (x as isize, y as isize);
                try_(xi + sx, yi, dx);
                try_(xi, yi + sy, dy);
                try_(xi + sx, yi + sy, dd);
                try_(xi - sx, yi + sy, dd);
                d[y * g.cols + x] = best;
            }
        }
    }
    d
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let month: u32 = val("--month").map_or(6, |m| m.parse().expect("--month 1..12"));
    let sub: usize = val("--sub").map_or(3, |m| m.parse().expect("--sub N"));
    let root = val("--out").map(PathBuf::from).unwrap_or_else(stw_water_lakes::default_dir);
    let out = root.join(format!("m{month:02}"));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let terrain = Terrain::open_default()?;
    if let Some(src) = val("--tarn-source") {
        let ids = val("--body").ok_or("missing --body")?.split(',')
            .map(|s| s.trim().parse::<u8>().map_err(|_| "invalid body"))
            .collect::<Result<Vec<_>, _>>()?;
        let source = PathBuf::from(src).join(format!("m{month:02}"));
        if source.canonicalize().map_err(|e| e.to_string())? == out.canonicalize().map_err(|e| e.to_string())? {
            return Err("use a separate --out for the local raster".into());
        }
        let j = std::fs::read_to_string(source.join("region.json")).map_err(|e| e.to_string())?;
        return local_tarn(&terrain, &out, &serde_json::from_str(&j).map_err(|e| e.to_string())?, &ids);
    }
    let level_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("gsl_level_grid.json")).map_err(|e| format!("gsl_level_grid.json (run tools/level_grid.py first): {e}"))?).map_err(|e| e.to_string())?;
    let gsl_grid = LevelGrid::from_json(&level_json)?;
    let gsl_anom = GSL_ANOMALY_FT[(month - 1) as usize] * FT;

    let (s, n, w, e) = BOX;
    // Padded east and south to multiples of 256 texels, so the area-mean pyramid halves
    // exactly for 8 levels (odd sizes fold three children into edge parents).
    let _ = s;
    let pad = |x: f64| ((x / STEP).round() as usize).div_ceil(256) * 256;
    let tex = Grid { rows: pad(n - s), cols: pad(e - w), north: n, west: w, step: STEP };
    let fine = Grid { rows: tex.rows * sub, cols: tex.cols * sub, north: n, west: w, step: STEP / sub as f64 };
    eprintln!("water-build: month {month}, {} x {} texels, {} x {} samples at level {LEVEL_MAIN}", tex.cols, tex.rows, fine.cols, fine.rows);
    let h = sample(&terrain, &fine, LEVEL_MAIN);
    eprintln!("  sampled in {:.1} s", t0.elapsed().as_secs_f64());

    let mut lab = vec![0u8; fine.rows * fine.cols];
    let mut report = serde_json::Map::new();
    // 1: Great Salt Lake.
    let gsl_level: Vec<f32> = (0..fine.rows)
        .into_par_iter()
        .flat_map_iter(|y| {
            let g = &gsl_grid;
            let f = &fine;
            (0..f.cols).map(move |x| {
                let (lat, lon) = f.latlon(x, y);
                (g.at(lat, lon) + gsl_anom) as f32
            })
        })
        .collect();
    let mut seeds = Vec::new();
    let mut seed_rep = Vec::new();
    for (name, lat, lon) in GSL_SEEDS {
        let (x, y) = fine.at(lat, lon).unwrap();
        let k = y * fine.cols + x;
        seed_rep.push(serde_json::json!({"name": name, "lat": lat, "lon": lon, "bed_m": h[k], "level_m": gsl_level[k], "depth_m": gsl_level[k] - h[k]}));
        seeds.push((x, y));
    }
    let ok_gsl = |x: usize, y: usize| h[y * fine.cols + x] < gsl_level[y * fine.cols + x];
    let n_gsl = fill(&fine, &ok_gsl, &seeds, &mut lab, 1);
    report.insert("gsl_seeds".into(), serde_json::json!(seed_rep));
    eprintln!("  Great Salt Lake: {n_gsl} samples; seeds {seed_rep:?}");

    // 2: Utah Lake.
    let (ux, uy) = fine.at(UTAH_SEED.0, UTAH_SEED.1).unwrap();
    let r = (1000.0 / (fine.step * M_PER_DEG)) as usize;
    let mut box_h = Vec::new();
    for y in uy - r..=uy + r {
        for x in ux - r..=ux + r {
            box_h.push(h[y * fine.cols + x]);
        }
    }
    let utah_flat = median(box_h) as f64;
    let utah_level = utah_flat + 0.15;
    let ok_utah = |x: usize, y: usize| {
        let (lat, lon) = fine.latlon(x, y);
        let hh = h[y * fine.cols + x] as f64;
        lat > UTAH_BOX.0 && lat < UTAH_BOX.1 && lon > UTAH_BOX.2 && lon < UTAH_BOX.3 && hh < utah_level && hh > utah_level - 1.5
    };
    let n_utah = fill(&fine, &ok_utah, &[(ux, uy)], &mut lab, 2);
    eprintln!("  Utah Lake: flat {utah_flat:.3} m, {n_utah} samples");

    // 3..: tarns.
    let tarns = find_tarns(&terrain);
    eprintln!("  tarns: {}", tarns.len());

    // Texel coverage and body ids.
    let mut body = vec![0u8; tex.rows * tex.cols];
    let mut cov_count = vec![0u32; tex.rows * tex.cols];
    let mut owner = vec![0u8; tex.rows * tex.cols];
    for y in 0..fine.rows {
        for x in 0..fine.cols {
            let l = lab[y * fine.cols + x];
            if l != 0 {
                let k = (y / sub) * tex.cols + x / sub;
                cov_count[k] += 1;
                owner[k] = l;
            }
        }
    }
    let per = (sub * sub) as f64;
    let mut cov: Vec<f64> = cov_count.iter().map(|&c| c as f64 / per).collect();
    // Tarns: coverage from their 4 m masks (each sample is 16 m^2 of the texel's area).
    let mut tarn_rep = Vec::new();
    for (i, tn) in tarns.iter().enumerate() {
        let id = 3 + i as u8;
        for &(lat, lon) in &tn.mask {
            if let Some((x, y)) = tex.at(lat, lon) {
                let k = y * tex.cols + x;
                let area = (tex.step * M_PER_DEG) * (tex.step * M_PER_DEG * lat.to_radians().cos());
                cov[k] += tn.cell_m2 / area;
                owner[k] = id;
            }
        }
        let (d, b) = bearing_km(tn.lat, tn.lon);
        tarn_rep.push(serde_json::json!({"id": id, "name": tn.name, "lat": tn.lat, "lon": tn.lon, "area_m2": tn.area_m2, "level_m": tn.level, "spill_m2": tn.spill_m2, "spill_dilated_m2": tn.spill_dilated_m2, "dist_km": d, "bearing_deg": b}));
        eprintln!("  tarn {id} {}: {:.5} {:.5} area {:.0} m^2 level {:.2} m spill {:.0} m^2 ({:.0} dilated), {d:.2} km at {b:.0} deg from Twin Peaks", tn.name.unwrap_or("(unnamed)"), tn.lat, tn.lon, tn.area_m2, tn.level, tn.spill_m2, tn.spill_dilated_m2);
    }
    let coverage: Vec<u8> = cov.iter().map(|&c| (c.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    for y in 0..tex.rows {
        for x in 0..tex.cols {
            let k = y * tex.cols + x;
            // A texel next to a tarn may hold ground below its level (the outlet,
            // `spill_dilated_m2`): lakes.slang drops that spill per pixel.
            if owner[k] == 0 {
                continue;
            }
            for b in y.saturating_sub(1)..=(y + 1).min(tex.rows - 1) {
                for a in x.saturating_sub(1)..=(x + 1).min(tex.cols - 1) {
                    if body[b * tex.cols + a] == 0 || owner[b * tex.cols + a] == owner[k] {
                        body[b * tex.cols + a] = owner[k];
                    }
                }
            }
        }
    }
    for k in 0..body.len() {
        if owner[k] != 0 {
            body[k] = owner[k];
        }
    }

    // Areas (exact over samples) and the coverage pyramid check.
    let area_of = |id: u8| -> f64 {
        let mut a = 0.0;
        for y in 0..fine.rows {
            let lat = fine.latlon(0, y).0;
            let cell = (fine.step * M_PER_DEG).powi(2) * lat.to_radians().cos();
            a += lab[y * fine.cols..(y + 1) * fine.cols].iter().filter(|&&l| l == id).count() as f64 * cell;
        }
        a / 1e6
    };
    let gsl_km2 = area_of(1);
    let utah_km2 = area_of(2);
    let cov_km2 = |pred: &dyn Fn(u8) -> bool| -> f64 {
        let mut a = 0.0;
        for y in 0..tex.rows {
            let lat = tex.latlon(0, y).0;
            let cell = (tex.step * M_PER_DEG).powi(2) * lat.to_radians().cos();
            for x in 0..tex.cols {
                let k = y * tex.cols + x;
                if pred(owner[k]) {
                    a += coverage[k] as f64 / 255.0 * cell;
                }
            }
        }
        a / 1e6
    };
    let gsl_cov_km2 = cov_km2(&|o| o == 1);
    eprintln!("  areas: Great Salt Lake {gsl_km2:.1} km^2 (texel coverage {gsl_cov_km2:.1}), Utah Lake {utah_km2:.1} km^2");

    // Signed shore distance (texel grid; water = coverage >= 0.5).
    let wet: Vec<bool> = coverage.iter().map(|&c| c >= 128).collect();
    let dry: Vec<bool> = wet.iter().map(|w| !w).collect();
    let d_to_dry = chamfer(&tex, &dry);
    let d_to_wet = chamfer(&tex, &wet);
    let shore: Vec<i16> = (0..wet.len())
        .map(|k| {
            let d = if wet[k] { -(d_to_dry[k] as f64) } else { d_to_wet[k] as f64 };
            (d / SHORE_UNIT_M).round().clamp(-32767.0, 32767.0) as i16
        })
        .collect();

    let (frows, fcols, fetch) = fetch_map(&tex, &wet);

    // Body table.
    let mut bodies = vec![
        serde_json::json!({
            "id": 1, "kind": "SalineLake", "name": "Great Salt Lake",
            "level_m": gsl_grid.at(41.0, -112.5), "level_grid": "../gsl_level_grid.json",
            "level_ngvd29_ft": 4207.0,
            "monthly_anomaly_m": GSL_ANOMALY_FT.map(|f| f * FT),
            "salinity_g_per_l": 150.0, "n_water": 1.361, "iop_set": "gsl_open",
            "max_depth_m": 12.0, "bed_slope": 5.0e-4,
            "provenance": "level: README Decision 1 (Wurtsbaugh et al. 2017) through VERTCON + GEOID18 + ITRF2014@2020.0 (tools/level_grid.py; NGVD29 to NAVD88 offset still to be checked against the USGS corrections file, water-lakes-0002); bed: terrain v4 (Copernicus GLO-30, hydro-flattened at the 2011 to 2015 level and lowered 1.2 m), so depth under the flattened water is synthesized: min(12 m, 5e-4 x shore distance); anomalies for Feb, Apr, Sep interpolated"
        }),
        serde_json::json!({
            "id": 2, "kind": "FreshLake", "name": "Utah Lake",
            "level_m": utah_level, "monthly_anomaly_m": ([0.0f64; 12]),
            "salinity_g_per_l": 1.0, "n_water": 1.333, "iop_set": "utah_lake_turbid_today",
            "max_depth_m": 4.0, "bed_slope": 1.0e-3,
            "provenance": "level: flattened DEM water surface + 0.15 m (today's level, not the natural one: README Open question 6); salinity about 1 g/L UNVERIFIED; bed synthesized min(4 m, 1e-3 x shore distance); colour: utah_lake_turbid_today fitted to HLS June (water-lakes-0009), today's turbid lake, not the reconstructed clear state (lead decision 2026-12-12)"
        }),
    ];
    for (i, tn) in tarns.iter().enumerate() {
        bodies.push(serde_json::json!({
            "id": 3 + i, "kind": "FreshLake", "name": tn.name.map_or_else(|| format!("tarn {} (unnamed)", i + 1), |n| n.to_string()),
            "level_m": tn.level, "monthly_anomaly_m": TARN_ANOMALY_M,
            "salinity_g_per_l": 0.02, "n_water": 1.333, "iop_set": "alpine_tarn",
            "max_depth_m": 10.0, "bed_slope": 0.15,
            "provenance": format!("level: hydro-flattened lidar surface + 0.05 m; bed synthesized min(10 m, 0.15 x shore distance); depth UNVERIFIED; name: OpenStreetMap (ODbL){}", if tn.osm_water == "reservoir" { "; OSM tags it water=reservoir (a small dam raised a natural tarn; today's extent, not the natural one)" } else { "" })
        }));
    }
    report.insert("gsl_area_km2".into(), gsl_km2.into());
    report.insert("gsl_area_from_texel_coverage_km2".into(), gsl_cov_km2.into());
    report.insert("utah_area_km2".into(), utah_km2.into());
    report.insert("utah_flat_m".into(), utah_flat.into());
    report.insert("tarns".into(), serde_json::json!(tarn_rep));
    report.insert("seconds".into(), t0.elapsed().as_secs_f64().into());
    let header = serde_json::json!({
        "format": FORMAT, "month": month, "north": n, "west": w, "step_deg": STEP,
        "rows": tex.rows, "cols": tex.cols, "fetch_rows": frows, "fetch_cols": fcols,
        "terrain_pages": stw_terrain::pages::PageStore::default_dir(), "terrain_level": LEVEL_MAIN, "subsamples": sub * sub,
        "bodies": bodies, "report": report,
    });
    let wr = |name: &str, b: &[u8]| std::fs::write(out.join(name), b).map_err(|e| format!("{name}: {e}"));
    wr("body.u8", &body)?;
    wr("coverage.u8", &coverage)?;
    wr("shore.i16", &shore.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
    wr("fetch.u16", &fetch.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
    wr("region.json", serde_json::to_string_pretty(&header).unwrap().as_bytes())?;
    eprintln!("water-build: wrote {} in {:.1} s", out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

fn fetch_map(tex: &Grid, wet: &[bool]) -> (usize, usize, Vec<u16>) {
    // Fetch at half resolution: upwind distance to the shore over `wet`, 16 directions.
    let (frows, fcols) = (tex.rows / 2, tex.cols / 2);
    let fetch: Vec<u16> = (0..frows)
        .into_par_iter()
        .flat_map_iter(|fy| {
            (0..fcols).flat_map(move |fx| {
                let (x0, y0) = (2 * fx + 1, 2 * fy + 1);
                let here = wet[y0 * tex.cols + x0];
                let lat = tex.latlon(x0, y0).0;
                let mx = tex.step * M_PER_DEG * lat.to_radians().cos();
                let my = tex.step * M_PER_DEG;
                (0..FETCH_DIRS).map(move |d| {
                    if !here {
                        return 0u16;
                    }
                    // Wind blowing toward azimuth a: the fetch lies upwind, toward a + 180.
                    let a = (d as f64 / FETCH_DIRS as f64) * std::f64::consts::TAU + std::f64::consts::PI;
                    let (ue, un) = (a.sin(), a.cos());
                    let step_m = 0.5 * mx.min(my);
                    let mut s = 0.0;
                    loop {
                        s += step_m;
                        let px = x0 as f64 + 0.5 + ue * s / mx;
                        let py = y0 as f64 + 0.5 - un * s / my;
                        if px < 0.0 || py < 0.0 || px >= tex.cols as f64 || py >= tex.rows as f64 || !wet[py as usize * tex.cols + px as usize] || s > 250_000.0 {
                            break;
                        }
                    }
                    (s / FETCH_UNIT_M).round().clamp(1.0, 65535.0) as u16
                })
            })
        })
        .collect();

    (frows, fcols, fetch)
}

// Standalone inspection region. Reuse the detected level and optics, then
// flood only the connected basin so adjacent valleys cannot become lakes.
fn local_tarn(t: &Terrain, out: &std::path::Path, src: &serde_json::Value, ids: &[u8]) -> Result<(), String> {
    let find = |a: &serde_json::Value, id| a.as_array().and_then(|v| v.iter().find(|b| b["id"] == id)).cloned().ok_or("unknown tarn");
    let mut tarns = Vec::new();
    let mut bodies = Vec::new();
    let mut seeds = Vec::new();
    for &id in ids {
        let tn = find(&src["report"]["tarns"], id)?;
        let body = find(&src["bodies"], id)?;
        let lat = tn["lat"].as_f64().ok_or("no latitude")?;
        let lon = tn["lon"].as_f64().ok_or("no longitude")?;
        let level = body["level_m"].as_f64().ok_or("no level")?;
        seeds.push((id, lat, lon, level));
        tarns.push(tn);
        bodies.push(body);
    }
    let step = 2.0 / M_PER_DEG;
    // Keep the first lake's sample and half-resolution fetch lattices.
    let centre = |values: Vec<f64>| {
        let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        values[0] + ((0.5 * (lo + hi) - values[0]) / (2.0 * step)).round() * (2.0 * step)
    };
    let lat = centre(seeds.iter().map(|s| s.1).collect());
    let lon = centre(seeds.iter().map(|s| s.2).collect());
    let g = Grid { rows: 512, cols: 512, north: lat + 256.0 * step, west: lon - 256.0 * step, step };
    let h = sample(t, &g, LEVEL_TARN);
    let mut owner = vec![0; h.len()];
    let mut count = 0;
    for (id, lat, lon, level) in seeds {
        let seed = g.at(lat, lon).ok_or("tarns too far apart for local raster")?;
        let ok = |x, y| (h[y * g.cols + x] as f64 - level + 0.05).abs() < 0.051;
        let cells = fill(&g, &ok, &[seed], &mut owner, id);
        if cells == 0 { return Err(format!("tarn {id} centroid outside unclaimed flattened surface")); }
        eprintln!("local tarn {id}: {cells} water cells");
        count += cells;
    }
    let wet: Vec<_> = owner.iter().map(|&v| v != 0).collect();
    // Extend each body's level into its own shoreline fringe. A closer
    // shoreline wins when the 12 m margins overlap.
    let mut water = vec![f32::MAX; h.len()];
    for &id in ids {
        let mask: Vec<_> = owner.iter().zip(&wet).map(|(&b, &w)| w && b == id).collect();
        for (i, d) in chamfer(&g, &mask).into_iter().enumerate() {
            if d < water[i] {
                water[i] = d;
                if d <= 12.0 && !wet[i] { owner[i] = id; }
            }
        }
    }
    if water.iter().enumerate().any(|(i, &d)| d <= 12.0 && (i % g.cols == 0 || i % g.cols == g.cols - 1 || i < g.cols || i >= h.len() - g.cols)) {
        return Err("shoreline clipped by local raster".into());
    }
    let land = chamfer(&g, &wet.iter().map(|v| !v).collect::<Vec<_>>());
    let (fr, fc, fetch) = fetch_map(&g, &wet);
    let unit = 0.25;
    let shore: Vec<_> = water.iter().zip(&land).flat_map(|(a,b)| (((a - b) / unit).round() as i16).to_le_bytes()).collect();
    let header = serde_json::json!({
        "format": FORMAT, "month": src["month"], "north": g.north, "west": g.west, "step_deg": step,
        "rows": g.rows, "cols": g.cols, "fetch_rows": fr, "fetch_cols": fc, "shore_unit_m": unit,
        "bodies": bodies, "report": {"tarns": tarns, "water_cells": count},
    });
    let wr = |name: &str, b: &[u8]| std::fs::write(out.join(name), b).map_err(|e| e.to_string());
    wr("body.u8", &owner)?;
    wr("coverage.u8", &wet.iter().map(|v| if *v {255} else {0}).collect::<Vec<_>>())?;
    wr("shore.i16", &shore)?;
    wr("fetch.u16", &fetch.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())?;
    eprintln!("local region: {count} water cells, {} wet fetch samples", fetch.chunks_exact(FETCH_DIRS).filter(|v| v[0] > 0).count());
    wr("region.json", serde_json::to_string_pretty(&header).unwrap().as_bytes())
}
