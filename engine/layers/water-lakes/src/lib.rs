//! `stw-water-lakes`: standing inland water (layers/water-lakes/README.md).
//!
//! - [`Region`]: the water raster of the Salt Lake showcase region written by
//!   `water-build` (`$STW_DATA/derived/water-lakes/v1/`): body id, coverage (fraction of
//!   the texel's terrain samples below the body's level and connected to it), signed
//!   shore distance and 16-direction fetch. Built from terrain v4's own heights, so the
//!   bed and the water share one datum chain (Decision 2).
//! - [`LakeBody`]: the body table (level, seasonal anomaly, optics, bed provenance).
//! - CPU contract: [`Lakes::water_at`], [`Lakes::shore_signed_distance_m`], [`Lakes::fetch_m`].
//! - [`waves`]: explicit wind waves (fetch-limited spectrum, 3 FFT cascades), CPU reference.
//! - [`pass`]: the `water.surface` pass (statistical Cox-Munk glint, sky reflection and
//!   upwelling from `stw-ocean`'s shared water optics) for lake pixels.

pub mod mirror;
pub mod pass;
pub mod wave_pass;
pub mod waves;

use std::path::{Path, PathBuf};

/// ADR 0015 layer id (unregistered until the table gets a water-lakes row; used only to
/// separate this layer's hash streams).
pub const LAYER_ID: u16 = 21;
/// Natural Present world seed (same constant as `stw-clouds` and `stw-snow-ice`).
pub const NP_WORLD_SEED: u64 = 0x4e50_3139_3931_2030;

/// Region raster file format version (directory `v1`).
pub const FORMAT: &str = "stw.water-lakes.region/1";
/// Shore distance units of the signed distance raster (m).
pub const SHORE_UNIT_M: f64 = 10.0;
/// Fetch units (m) of the u16 fetch raster.
pub const FETCH_UNIT_M: f64 = 4.0;
/// Fetch directions (toward which the wind blows, from north, clockwise).
pub const FETCH_DIRS: usize = 16;
/// Steps [`Region::join_basins`] may take away from the open lake (about 1 km).
pub const JOIN_TEXELS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterKind {
    SalineLake,
    FreshLake,
    Pond,
    Marsh,
}

impl WaterKind {
    pub fn code(self) -> u32 {
        match self {
            WaterKind::SalineLake => 1,
            WaterKind::FreshLake => 2,
            WaterKind::Pond => 3,
            WaterKind::Marsh => 4,
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "SalineLake" => WaterKind::SalineLake,
            "FreshLake" => WaterKind::FreshLake,
            "Pond" => WaterKind::Pond,
            "Marsh" => WaterKind::Marsh,
            _ => return None,
        })
    }
}

/// Smooth level field of a body (ellipsoidal metres on a lat/lon lattice): the level in
/// its gauge datum taken through the bed's datum chain (`tools/level_grid.py`).
#[derive(Clone, Debug)]
pub struct LevelGrid {
    pub north: f64,
    pub west: f64,
    pub step_deg: f64,
    pub rows: usize,
    pub cols: usize,
    pub h: Vec<f64>,
}

impl LevelGrid {
    /// Bilinear, clamped to the lattice.
    pub fn at(&self, lat: f64, lon: f64) -> f64 {
        let y = ((self.north - lat) / self.step_deg).clamp(0.0, (self.rows - 1) as f64);
        let x = ((lon - self.west) / self.step_deg).clamp(0.0, (self.cols - 1) as f64);
        let (x0, y0) = (x.floor().min((self.cols - 2) as f64), y.floor().min((self.rows - 2) as f64));
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as usize, y0 as usize);
        let g = |i: usize, j: usize| self.h[j * self.cols + i];
        let a = g(x0, y0) * (1.0 - fx) + g(x0 + 1, y0) * fx;
        let b = g(x0, y0 + 1) * (1.0 - fx) + g(x0 + 1, y0 + 1) * fx;
        a * (1.0 - fy) + b * fy
    }

    pub fn from_json(v: &serde_json::Value) -> Result<Self, String> {
        let f = |k: &str| v[k].as_f64().ok_or(format!("level grid: no {k}"));
        let rows = f("rows")? as usize;
        let cols = f("cols")? as usize;
        let h: Vec<f64> = v["h_ellipsoidal_m"].as_array().ok_or("level grid: no h")?.iter().flat_map(|r| r.as_array().into_iter().flatten().filter_map(|x| x.as_f64())).collect();
        if h.len() != rows * cols || rows < 2 || cols < 2 {
            return Err(format!("level grid: {} values for {rows} x {cols}", h.len()));
        }
        Ok(LevelGrid { north: f("north")?, west: f("west")?, step_deg: f("step_deg")?, rows, cols, h })
    }
}

/// One row of the body table (README "Outputs").
#[derive(Clone, Debug)]
pub struct LakeBody {
    pub id: u8,
    pub kind: WaterKind,
    pub name: String,
    /// Annual-mean level, ellipsoidal metres (terrain's frame), where `grid` is `None`.
    pub level_m: f64,
    /// Level field for large bodies (geoid and datum offsets vary across them).
    pub grid: Option<LevelGrid>,
    /// Seasonal cycle added to the level (m), January first.
    pub monthly_anomaly_m: [f64; 12],
    pub salinity_g_per_l: f32,
    pub n_water: f32,
    /// Key into `iop_sets.json`.
    pub iop_set: String,
    /// Synthesized bed where the data bed is not a measured bed (flattened DEM water,
    /// no bathymetry): depth = min(max_depth, shore distance x bed_slope).
    pub max_depth_m: f32,
    pub bed_slope: f32,
    pub provenance: String,
}

impl LakeBody {
    /// Ellipsoidal water-surface height at (lat, lon) in month `m` (1..=12).
    pub fn surface_h(&self, lat: f64, lon: f64, month: u32) -> f64 {
        let base = self.grid.as_ref().map_or(self.level_m, |g| g.at(lat, lon));
        base + self.monthly_anomaly_m[(month.clamp(1, 12) - 1) as usize]
    }

    /// Ground `depth_m` under the level that is not lake bed but the slope below a tarn's
    /// outlet. The lidar surface of a tarn is its water on the survey day, so real bed never
    /// lies far under the surveyed level. Tarns are the bodies with a steep synthesized bed
    /// (Utah Lake's flat one may lie deeper). Twin of the discard in `lakes.slang`.
    pub fn is_spill(&self, depth_m: f64, month: u32) -> bool {
        let anomaly = self.monthly_anomaly_m[(month.clamp(1, 12) - 1) as usize];
        self.grid.is_none() && self.bed_slope > 0.05 && depth_m > anomaly.max(0.0) + 0.35
    }
}

/// The water raster of one region (lat/lon, `step_deg` texels, rows north to south).
#[derive(Clone, Debug)]
pub struct Region {
    pub north: f64,
    pub west: f64,
    pub step_deg: f64,
    pub rows: usize,
    pub cols: usize,
    /// Month the coverage was built for (the level's seasonal anomaly).
    pub month: u32,
    /// Body id per texel (0: none), dilated one texel around every body texel so the
    /// per-pixel shoreline test has a domain.
    pub body: Vec<u8>,
    /// Water fraction per texel (u8, connected-component aware).
    pub coverage: Vec<u8>,
    pub shore_unit_m: f64,
    /// Signed distance to the shore (negative in water), in shore_unit_m increments.
    pub shore: Vec<i16>,
    /// Fetch per texel of the half-resolution grid (`fetch_rows` x `fetch_cols`) and
    /// direction, units of [`FETCH_UNIT_M`]; 0 off water.
    pub fetch: std::sync::Arc<Vec<u16>>,
    pub fetch_rows: usize,
    pub fetch_cols: usize,
    pub bodies: Vec<LakeBody>,
}

pub fn default_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("STW_WATER_LAKES") {
        return PathBuf::from(d);
    }
    let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
    data.join("derived/water-lakes/v3")
}

fn read_bytes(dir: &Path, name: &str, len: usize) -> Result<Vec<u8>, String> {
    let v = std::fs::read(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
    if v.len() != len {
        return Err(format!("{}: cut short or damaged, {} bytes, expected {len}", dir.join(name).display(), v.len()));
    }
    Ok(v)
}

impl Region {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let path = dir.join("region.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let j: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if j["format"].as_str() != Some(FORMAT) {
            return Err(format!("region.json: format {:?}, expected {FORMAT}", j["format"]));
        }
        let f = |k: &str| j[k].as_f64().ok_or(format!("region.json: no {k}"));
        let (rows, cols) = (f("rows")? as usize, f("cols")? as usize);
        let (frows, fcols) = (f("fetch_rows")? as usize, f("fetch_cols")? as usize);
        let n = rows * cols;
        let shore = read_bytes(dir, "shore.i16", 2 * n)?.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        let fetch = std::sync::Arc::new(read_bytes(dir, "fetch.u16", 2 * frows * fcols * FETCH_DIRS)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect());
        let mut bodies = Vec::new();
        for b in j["bodies"].as_array().ok_or("region.json: no bodies")? {
            bodies.push(body_from_json(b, dir)?);
        }
        Ok(Region {
            north: f("north")?,
            west: f("west")?,
            step_deg: f("step_deg")?,
            rows,
            cols,
            month: f("month")? as u32,
            body: read_bytes(dir, "body.u8", n)?,
            coverage: read_bytes(dir, "coverage.u8", n)?,
            shore_unit_m: j["shore_unit_m"].as_f64().unwrap_or(SHORE_UNIT_M),
            shore,
            fetch,
            fetch_rows: frows,
            fetch_cols: fcols,
            bodies,
        })
    }

    /// Texel (column, row) holding (lat, lon), if inside.
    pub fn texel(&self, lat: f64, lon: f64) -> Option<(usize, usize)> {
        let y = (self.north - lat) / self.step_deg;
        let x = (lon - self.west) / self.step_deg;
        if x < 0.0 || y < 0.0 || x >= self.cols as f64 || y >= self.rows as f64 {
            return None;
        }
        Some((x as usize, y as usize))
    }

    pub fn body(&self, id: u8) -> Option<&LakeBody> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// Gives a lake with a level grid the low ground behind narrow banks. The builder floods
    /// only what touches the open lake, but ground under the level behind a road bank or a beach
    /// ridge is wet too, and the per-pixel shoreline would flood it up to the texel borders, in
    /// 90 m stairs. Texels next to water join, by up to [`JOIN_TEXELS`] steps from it, with the
    /// share of their 3 x 3 samples that lies under the level. `height`: ellipsoidal metres at
    /// (lat, lon). Returns the number of texels joined.
    pub fn join_basins(&mut self, height: impl Fn(f64, f64) -> f64 + Sync) -> usize {
        use rayon::prelude::*;
        let (cols, rows) = (self.cols, self.rows);
        let around = |k: usize| {
            let (x, y) = (k % cols, k / cols);
            (y.saturating_sub(1)..=(y + 1).min(rows - 1)).flat_map(move |b| (x.saturating_sub(1)..=(x + 1).min(cols - 1)).map(move |a| b * cols + a))
        };
        let mut joined = 0;
        for lake in self.bodies.iter().filter(|b| b.grid.is_some()) {
            let mut seen = vec![false; cols * rows];
            let mut front: Vec<usize> = (0..cols * rows).filter(|&k| self.body[k] == lake.id && self.coverage[k] > 0).collect();
            for _ in 0..JOIN_TEXELS {
                let mut next: Vec<usize> = Vec::new();
                for &k in &front {
                    for n in around(k) {
                        if !seen[n] && self.coverage[n] == 0 && (self.body[n] == 0 || self.body[n] == lake.id) {
                            seen[n] = true;
                            next.push(n);
                        }
                    }
                }
                let wet: Vec<usize> = next
                    .par_iter()
                    .map(|&k| {
                        (0..9)
                            .filter(|s| {
                                let lat = self.north - ((k / cols) as f64 + ((s / 3) as f64 + 0.5) / 3.0) * self.step_deg;
                                let lon = self.west + ((k % cols) as f64 + ((s % 3) as f64 + 0.5) / 3.0) * self.step_deg;
                                height(lat, lon) < lake.surface_h(lat, lon, self.month)
                            })
                            .count()
                    })
                    .collect();
                front.clear();
                for (&k, &w) in next.iter().zip(&wet).filter(|(_, w)| **w > 0) {
                    self.coverage[k] = (w * 255 / 9) as u8;
                    front.push(k);
                }
                for &k in &front {
                    for n in around(k) {
                        if self.body[n] == 0 {
                            self.body[n] = lake.id;
                        }
                    }
                }
                joined += front.len();
            }
        }
        joined
    }
}

pub fn body_from_json(b: &serde_json::Value, dir: &Path) -> Result<LakeBody, String> {
    let s = |k: &str| b[k].as_str().map(str::to_string).ok_or(format!("body: no {k}"));
    let f = |k: &str| b[k].as_f64().ok_or(format!("body {:?}: no {k}", b["name"]));
    let anomaly: Vec<f64> = b["monthly_anomaly_m"].as_array().ok_or("body: no monthly_anomaly_m")?.iter().filter_map(|x| x.as_f64()).collect();
    let grid = match b["level_grid"].as_str() {
        Some(file) => {
            let t = std::fs::read_to_string(dir.join(file)).map_err(|e| format!("{}: {e}", dir.join(file).display()))?;
            let named = |e: String| format!("{}: {e}", dir.join(file).display());
            Some(LevelGrid::from_json(&serde_json::from_str(&t).map_err(|e| named(e.to_string()))?).map_err(named)?)
        }
        None => None,
    };
    Ok(LakeBody {
        id: f("id")? as u8,
        kind: WaterKind::parse(&s("kind")?).ok_or("body: bad kind")?,
        name: s("name")?,
        level_m: f("level_m")?,
        grid,
        monthly_anomaly_m: std::array::from_fn(|i| anomaly.get(i).copied().unwrap_or(0.0)),
        salinity_g_per_l: f("salinity_g_per_l")? as f32,
        n_water: f("n_water")? as f32,
        iop_set: s("iop_set")?,
        max_depth_m: f("max_depth_m")? as f32,
        bed_slope: f("bed_slope")? as f32,
        provenance: s("provenance")?,
    })
}

/// A water sample (README "Outputs").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSample {
    pub body: u8,
    pub surface_h_ellipsoidal: f64,
    pub depth_m: f32,
    pub coverage: f32,
}

/// The CPU contract over a [`Region`] and the terrain it was built from.
pub struct Lakes {
    pub region: Region,
}

impl Lakes {
    /// Water at (lat, lon) for a bed at ellipsoidal height `bed_h` (terrain's `height_at`)
    /// in month `month`: `None` off every body or where the bed is above the level.
    /// Depth is the synthesized bed's where the data bed is flattened DEM water.
    pub fn water_at(&self, lat: f64, lon: f64, month: u32, bed_h: f64) -> Option<WaterSample> {
        let r = &self.region;
        let (x, y) = r.texel(lat, lon)?;
        let k = y * r.cols + x;
        let b = r.body(r.body[k])?;
        let s = b.surface_h(lat, lon, month);
        if bed_h >= s || b.is_spill(s - bed_h, month) {
            return None;
        }
        let shore_m = (-(r.shore[k] as f64) * r.shore_unit_m).max(0.0);
        let synth = (shore_m as f32 * b.bed_slope).min(b.max_depth_m);
        Some(WaterSample { body: b.id, surface_h_ellipsoidal: s, depth_m: ((s - bed_h) as f32).max(synth), coverage: r.coverage[k] as f32 / 255.0 })
    }

    /// Signed distance to the shoreline (m, negative in water), at texel resolution.
    pub fn shore_signed_distance_m(&self, lat: f64, lon: f64) -> f32 {
        let r = &self.region;
        r.texel(lat, lon).map_or(f32::MAX, |(x, y)| (r.shore[y * r.cols + x] as f64 * r.shore_unit_m) as f32)
    }

    /// Fetch (m) for a wind blowing toward `wind_dir_rad` (from north, clockwise), linear
    /// between the two nearest of the 16 directions; 0 off water.
    pub fn fetch_m(&self, lat: f64, lon: f64, wind_dir_rad: f32) -> f32 {
        let r = &self.region;
        let y = ((r.north - lat) / (2.0 * r.step_deg)).floor();
        let x = ((lon - r.west) / (2.0 * r.step_deg)).floor();
        if x < 0.0 || y < 0.0 || x >= r.fetch_cols as f64 || y >= r.fetch_rows as f64 {
            return 0.0;
        }
        let base = (y as usize * r.fetch_cols + x as usize) * FETCH_DIRS;
        let d = (wind_dir_rad as f64).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * FETCH_DIRS as f64;
        let (i0, t) = (d.floor() as usize % FETCH_DIRS, d.fract());
        let i1 = (i0 + 1) % FETCH_DIRS;
        ((r.fetch[base + i0] as f64 * (1.0 - t) + r.fetch[base + i1] as f64 * t) * FETCH_UNIT_M) as f32
    }
}

/// Band optics of an IOP set as engine R, G, B: deep-water Rrs (1/sr) and k = a + bb (1/m)
/// averaged over Landsat OLI bands B4, B3, B2 (water-lakes-0009; ADR 0034 discusses the
/// convention), precomputed in `iop_spectra.json` by `tools/iop_spectra.py`.
pub fn band_optics(set: &str) -> Result<([f32; 3], [f32; 3]), String> {
    let j: serde_json::Value = serde_json::from_str(include_str!("../iop_spectra.json")).map_err(|e| e.to_string())?;
    let s = &j["sets"][set];
    let vec = |k: &str| -> Result<Vec<f64>, String> { Ok(s[k].as_array().ok_or(format!("iop set {set}: no {k}"))?.iter().filter_map(|x| x.as_f64()).collect()) };
    // water-lakes-0009: OLI-band values as R, G, B (B4, B3, B2), the convention of terrain's
    // measured albedo (ADR 0016), precomputed by tools/iop_spectra.py.
    let (rrs, k) = (vec("rrs_rgb_oli")?, vec("k_rgb_oli")?);
    let three = |v: Vec<f64>| -> Result<[f32; 3], String> { Ok(<[f64; 3]>::try_from(v).map_err(|_| format!("iop set {set}: not 3 channels"))?.map(|x| x as f32)) };
    Ok((three(rrs)?, three(k)?))
}

/// Wind over the lakes (water-lakes-0005): June hourly climatology per lake from
/// `wind_june.json` (`tools/wind_clim.py`: ERA5 lake cell for the Great Salt Lake, the KPVU
/// station for Utah Lake, an ERA5 mountain cell for the tarns), and the fetch-limited
/// slope variance factor from the Elfouhaily et al. 1997 spectrum.
pub mod wind {
    use crate::LakeBody;

    /// Climatology key of a body (tarns by their IOP set; anything else not listed falls
    /// back to the valley-floor station, UNVERIFIED for it).
    pub fn lake_key(b: &LakeBody) -> &'static str {
        match (b.name.as_str(), b.iop_set.as_str()) {
            ("Great Salt Lake", _) => "gsl",
            (_, "alpine_tarn") => "tarns",
            _ => "utah",
        }
    }

    /// June median 10 m wind (speed m/s, azimuth it blows TOWARD in radians clockwise from
    /// north) for lake `key` at `utc_hour` (0..24, fractional), linear between the hours.
    /// The table is June only: other months use it too (UNVERIFIED for them).
    pub fn june_wind(key: &str, utc_hour: f64) -> (f64, f64) {
        thread_local! {
            static TABLE: serde_json::Value = serde_json::from_str(include_str!("../wind_june.json")).expect("wind_june.json");
        }
        TABLE.with(|t| {
            let hours = t["lakes"][key]["hours"].as_array().expect("wind_june.json lake");
            let local = (utc_hour - 6.0).rem_euclid(24.0); // the table is in MDT (UTC-6)
            let (h0, f) = (local.floor() as usize % 24, local.fract());
            let get = |h: usize| {
                let r = &hours[h % 24];
                let sp = r["use_ms"].as_f64().unwrap_or(0.0);
                let to = (r["use_from_deg"].as_f64().unwrap_or(0.0) + 180.0).to_radians();
                (sp * to.sin(), sp * to.cos())
            };
            let (a, b) = (get(h0), get(h0 + 1));
            let (e, n) = (a.0 * (1.0 - f) + b.0 * f, a.1 * (1.0 - f) + b.1 * f);
            // Speed interpolates linearly; the direction is the vector's.
            let sp = (get(h0).0.hypot(get(h0).1)) * (1.0 - f) + get(h0 + 1).0.hypot(get(h0 + 1).1) * f;
            (sp, e.atan2(n))
        })
    }

    /// Share of the cell's 10 m wind that reaches the water. A tarn a few hundred metres wide
    /// lies wholly in the wake of its forest and moraines, which reaches about 50 canopy
    /// heights (Markfort et al. 2010, Water Resour. Res. 46, W03530, wind sheltering of small
    /// lakes); 0.45 inside it is an estimate. Open lakes keep the measured wind.
    pub fn shelter(key: &str) -> f64 {
        if key == "tarns" { 0.45 } else { 1.0 }
    }

    /// Ripples need a threshold wind (Kahma and Donelan 1988, J. Fluid Mech. 192: growth starts
    /// near 1 to 2 m/s at 10 m). Cox-Munk's intercept (0.003 at zero wind) is ocean swell and
    /// background, absent on a calm lake, which mirrors.
    pub fn calm(u10: f64) -> f64 {
        let t = ((u10 - 0.6) / 1.8).clamp(0.0, 1.0);
        0.03 + 0.97 * t * t * (3.0 - 2.0 * t)
    }

    /// Inverse wave age from fetch (Kahma and Calkoen 1992 as used by Elfouhaily et al. 1997,
    /// eq. 37): Omega = 0.84 tanh((g X / U^2 / 2.2e4)^0.4)^-0.75.
    pub fn inverse_wave_age(u10: f64, fetch_m: f64) -> f64 {
        let xt = 9.81 * fetch_m.max(1.0) / (u10 * u10).max(1e-6);
        0.84 * (xt / 2.2e4).powf(0.4).tanh().powf(-0.75)
    }

    /// Fetch-limited slope variance factor: the Elfouhaily spectrum's total mean square slope
    /// at the fetch's wave age over the fully developed one (0.84). Cox-Munk's total times this
    /// factor is the lake's slope variance (0.64 at 2.6 m/s and 1 km, 0.84 at 10 km).
    pub fn fetch_factor(u10: f64, fetch_m: f64) -> f64 {
        use stw_ocean::spectrum::{mss_band, K_MAX, K_MIN};
        if u10 < 0.2 {
            return 1.0;
        }
        let (a, b) = mss_band(u10, 0.84, K_MIN, K_MAX);
        let (c, d) = mss_band(u10, inverse_wave_age(u10, fetch_m), K_MIN, K_MAX);
        ((c + d) / (a + b)).clamp(0.0, 1.0)
    }
}
