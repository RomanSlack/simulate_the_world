//! The height function (spec "How heights are produced", points 1 to 6) in f64: the
//! CPU twin of `cs_generate` in `shaders/terrain.slang`, used as the reference for the
//! GPU and for height queries.
//!
//! `h(point, V) = CR(page_P samples) + sum over w in [33 - V, 32 - P] of amp(w) gnoise_w`
//!
//! - `P` is the data level used: the deepest page level `<= V` holding the point
//!   (clusters choose it once per cluster; see [`Terrain::page_for`]).
//! - `CR` is the Catmull-Rom (C1) interpolant of the page's cell-centre samples.
//! - The octaves are procgen-core's zero-mean gradient noise, only below data
//!   resolution (wavelength at most one data cell), band-limited to at least two
//!   vertex spacings, amplitude from the measured Wasatch spectrum (research 05)
//!   scaled by the data slope.

use glam::{DVec2, DVec3};
use stw_planet_shape::offset::{OffsetAnchor, rel_offset_f64_ecef};
use stw_planet_shape::{CellKey as PsKey, cell_metrics, normal_from_geodetic, normal_to_key};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::{gnoise_ref, octave_seed};

use crate::albedo::AlbedoStore;
use crate::pages::{BORDER, MIN_PAGE_LEVEL, PAGE_CELLS, PageKey, PageRef, PageStore};

pub const A0: f64 = 0.047;
pub const LAMBDA0: f64 = 1.41;
pub const BETA_H: f64 = 1.07;
pub const LAMBDA_CAP: f64 = 256.0;
/// RMS of procgen-core's `gnoise` over random points (measured by the test
/// `height::tests::gnoise_rms`, 10^5 samples: 0.3054).
pub const GNOISE_RMS: f64 = 0.305;
pub const SLOPE_REF: f64 = 0.7;

// Optional study filter for the 2D octaves below the finest rock grid.
// A horizontal displacement pattern stretches down a cliff. Hand the
// steepest faces to the volumetric material as their area ratio grows.
pub(crate) fn slope_filter(level: u8) -> f32 {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if level == 26 && *ENABLED.get_or_init(|| std::env::var("STW_TERRAIN_SLOPE_FILTER").is_ok_and(|v| v == "1")) {
        4.0
    } else {
        0.0
    }
}

/// Where the lidar pages end, and the gain of a trial noise octave with a lattice of two of their cells (2.4 m).
/// 0.6 fits the relief of the 2013 0.5 m lidar, but judged point by point by a second survey it makes heights and
/// slopes worse (docs/research/bands/band-3-1.md). Off; `STW_SURVEY_FILL=1` turns it on for comparison.
pub const SURVEY_LEVEL: u8 = 23;
pub const SURVEY_FILL: f64 = 0.6;

pub fn survey_fill_switch() -> f64 {
    if std::env::var("STW_SURVEY_FILL").is_ok_and(|v| v == "1") { SURVEY_FILL } else { 0.0 }
}

/// procgen layer id of `terrain`, from procgen-core's layer id table (ADR 0015): 9.
pub const LAYER_ID: u16 = stw_procgen_core::layer_id("terrain").unwrap();
pub const GENERATOR_VERSION: u32 = 1;
pub const WORLD_SEED: u64 = 0x5354_575f_4e50_3031; // "STW_NP01"

/// One evaluation: height relative to `h_ref` and its derivatives per finest unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeightSample {
    pub h_rel: f64,
    pub dh_di: f64,
    pub dh_dj: f64,
}

/// Height pages plus the layer seed, and the albedo pages if built (terrain-0011).
pub struct Terrain {
    pub store: PageStore,
    pub ls: LayerSeed,
    pub albedo: Option<AlbedoStore>,
    /// Gain of the octave that fills the band the survey loses ([`SURVEY_FILL`], or 0: off).
    pub survey_fill: f64,
}

/// Catmull-Rom weights and derivatives at t.
pub fn cr_weights(t: f64) -> ([f64; 4], [f64; 4]) {
    let (t2, t3) = (t * t, t * t * t);
    (
        [
            0.5 * (-t3 + 2.0 * t2 - t),
            0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
            0.5 * (-3.0 * t3 + 4.0 * t2 + t),
            0.5 * (t3 - t2),
        ],
        [
            0.5 * (-3.0 * t2 + 4.0 * t - 1.0),
            0.5 * (9.0 * t2 - 10.0 * t),
            0.5 * (-9.0 * t2 + 8.0 * t + 1.0),
            0.5 * (3.0 * t2 - 2.0 * t),
        ],
    )
}

/// Octave amplitude (metres of gnoise amplitude) for wavelength 2^w finest units.
pub fn octave_amp(w: u32, finest_m: f64, slope_factor: f64) -> f64 {
    let lam = finest_m * (w as f64).exp2();
    slope_factor * A0 * (lam.min(LAMBDA_CAP) / LAMBDA0).powf(BETA_H) / GNOISE_RMS
}

/// Mean length of one finest unit at the centre of a page (the per-page constant both
/// CPU and GPU use for octave wavelengths in metres).
pub fn page_finest_m(key: PageKey) -> f64 {
    let c = PAGE_CELLS / 2;
    let k = PsKey::new(key.face, key.level, key.pi * PAGE_CELLS + c, key.pj * PAGE_CELLS + c);
    let (ds, dt, _) = cell_metrics(k);
    (ds * dt).sqrt() / (1u64 << (32 - key.level)) as f64
}

/// The one refinement noise call, CPU twin of `refine_noise` in `shaders/terrain.slang`.
/// Today 2D per-face gnoise; ADR 0009 (pending) swaps it for planet-fixed 3D noise at
/// the canonicalized vertex, changing only this function and its shader twin.
pub fn refine_noise(ls: &LayerSeed, face: u8, i: u32, j: u32, sub: DVec2, w: u32) -> stw_procgen_core::noise::Sample<f64> {
    gnoise_ref(face, i, j, [sub.x, sub.y], w, octave_seed(ls, w, 0))
}

impl Terrain {
    /// Height pages from [`PageStore::default_dir`]; albedo pages from
    /// [`AlbedoStore::default_dir`] if present (else `None`: neutral grey, as before terrain-0011).
    pub fn open_default() -> Result<Self, String> {
        Self::open_for_day(None)
    }

    /// As [`Terrain::open_default`], with the albedo set of world day of year `doy`
    /// ([`AlbedoStore::dir_for_day`], terrain-0016); `None` is the default (fall) set.
    pub fn open_for_day(doy: Option<u32>) -> Result<Self, String> {
        let dir = match doy {
            Some(d) => AlbedoStore::dir_for_day(d).map(|(p, _, _)| p).unwrap_or_else(AlbedoStore::default_dir),
            None => AlbedoStore::default_dir(),
        };
        Ok(Terrain {
            store: PageStore::open(&PageStore::default_dir())?,
            ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3),
            albedo: AlbedoStore::open(&dir).map_err(|e| eprintln!("stw-terrain: WARNING neutral grey ground, albedo pages not loaded: {e}")).ok(),
            survey_fill: survey_fill_switch(),
        })
    }

    /// The data page a cluster (or point) at vertex level `v` uses: the deepest
    /// page level `<= v` that holds the point.
    pub fn page_for(&self, face: u8, i: u64, j: u64, v: u8) -> PageKey {
        let max = v.max(MIN_PAGE_LEVEL);
        self.store
            .deepest(face, i.min((1 << 32) - 1), j.min((1 << 32) - 1), max)
            .expect("the global pages cover every face")
    }

    /// Gain of the octave with a lattice of two cells of `page`: [`Terrain::survey_fill`] where the
    /// survey ends, 0 on every other page.
    pub fn fill(&self, page: PageKey) -> f64 {
        let child = |q: u32| PageKey { level: page.level + 1, face: page.face, pi: 2 * page.pi + (q & 1), pj: 2 * page.pj + (q >> 1) };
        let ends = page.level == SURVEY_LEVEL && (!self.store.levels.contains_key(&(SURVEY_LEVEL + 1)) || (0..4).all(|q| self.store.get(child(q)).is_none()));
        if ends { self.survey_fill } else { 0.0 }
    }

    /// Height relative to `h_ref` at finest-unit point (face, i + sub, j + sub) for
    /// vertex level `v`, using `page` (level P <= v). Mirrors `cs_generate`.
    #[allow(clippy::too_many_arguments)]
    pub fn eval(&self, page: &PageRef, finest_m: f64, face: u8, i: u64, j: u64, sub: DVec2, v: u8, h_ref: f64) -> HeightSample {
        self.eval_fill(page, finest_m, face, i, j, sub, v, h_ref, self.fill(page.key))
    }

    /// [`Terrain::eval`] with the gain of the two-cell octave given (0 at `v` = the page's level: the data alone).
    #[allow(clippy::too_many_arguments)]
    pub fn eval_fill(&self, page: &PageRef, finest_m: f64, face: u8, i: u64, j: u64, sub: DVec2, v: u8, h_ref: f64, fill: f64) -> HeightSample {
        let p = page.key.level as u32;
        let sh = 32 - p;
        let cell_units = (1u64 << sh) as f64;
        let origin = |c: u32| ((c as i64 * PAGE_CELLS as i64 - BORDER as i64) << sh) as f64;
        let x = (i as f64 - origin(page.key.pi) + sub.x) / cell_units - 0.5;
        let y = (j as f64 - origin(page.key.pj) + sub.y) / cell_units - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (wx, dwx) = cr_weights(x - x0);
        let (wy, dwy) = cr_weights(y - y0);
        let (mut hq, mut dqx, mut dqy) = (0.0, 0.0, 0.0);
        for (b, (&wyb, &dwyb)) in wy.iter().zip(&dwy).enumerate() {
            let (mut r, mut dr) = (0.0, 0.0);
            for (a, (&wxa, &dwxa)) in wx.iter().zip(&dwx).enumerate() {
                let q = page.q_at(x0 as i64 - 1 + a as i64, y0 as i64 - 1 + b as i64);
                r += wxa * q;
                dr += dwxa * q;
            }
            hq += wyb * r;
            dqx += wyb * dr;
            dqy += dwyb * r;
        }
        let scale = page.dir.scale as f64;
        let mut s = HeightSample {
            h_rel: (page.dir.offset as f64 - h_ref) + scale * hq,
            dh_di: scale * dqx / cell_units,
            dh_dj: scale * dqy / cell_units,
        };
        if (v as u32) > p || fill > 0.0 {
            let cell_p = finest_m * cell_units;
            let slope = (dqx * dqx + dqy * dqy).sqrt() * scale / cell_p;
            let f = (slope / SLOPE_REF).clamp(0.1, 1.0) / (1.0 + slope_filter(page.key.level) as f64 * slope * slope);
            let (iu, ju) = (i.min(u32::MAX as u64) as u32, j.min(u32::MAX as u64) as u32);
            for w in (33 - v as u32)..=(32 - p + u32::from(fill > 0.0)) {
                let amp = octave_amp(w, finest_m, f) * if w == 33 - p { fill } else { 1.0 };
                let n = refine_noise(&self.ls, face, iu, ju, sub, w);
                s.h_rel += amp * n.v;
                s.dh_di += amp * n.d_di;
                s.dh_dj += amp * n.d_dj;
            }
        }
        s
    }

    /// Unit surface normal (ECEF) at a vertex of level `v` from the analytic
    /// derivatives and rel_offset tangents over +-half a vertex spacing (the
    /// shader's construction, in f64).
    pub fn normal(face: u8, i: u64, j: u64, v: u8, h: f64, s: &HeightSample) -> DVec3 {
        let step = (1u64 << (32 - v)) as f64;
        let a = OffsetAnchor::enu(face, i.min((1 << 32) - 1), j.min((1 << 32) - 1), h);
        let hs = 0.5 * step;
        let ea = rel_offset_f64_ecef(&a, 0, 0, DVec2::new(hs, 0.0), 0.0) - rel_offset_f64_ecef(&a, 0, 0, DVec2::new(-hs, 0.0), 0.0);
        let eb = rel_offset_f64_ecef(&a, 0, 0, DVec2::new(0.0, hs), 0.0) - rel_offset_f64_ecef(&a, 0, 0, DVec2::new(0.0, -hs), 0.0);
        let up = ea.cross(eb).normalize();
        (ea + up * (s.dh_di * step)).cross(eb + up * (s.dh_dj * step)).normalize()
    }

    /// Ellipsoidal height and normal at (lat, lon) degrees for level `level` (the
    /// surface clusters of vertex level `level` sample; CPU contract `height_at`).
    pub fn height_at(&self, lat: f64, lon: f64, level: u8) -> (f64, DVec3) {
        let n = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let (k, frac) = normal_to_key(n, 32);
        let (i, j) = (k.i as u64, k.j as u64);
        self.height_at_key(k.face, i, j, frac, level)
    }

    /// `height_at` on the finest-unit lattice: (face, I + sub, J + sub).
    pub fn height_at_key(&self, face: u8, i: u64, j: u64, sub: DVec2, level: u8) -> (f64, DVec3) {
        let key = self.page_for(face, i, j, level);
        let page = self.store.get(key).unwrap();
        let s = self.eval(&page, page_finest_m(key), face, i, j, sub, level, 0.0);
        (s.h_rel, Self::normal(face, i, j, level, s.h_rel, &s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_procgen_core::noise::gnoise;
    use stw_procgen_core::noise::LatticePoint;

    #[test]
    fn gnoise_rms() {
        // GNOISE_RMS calibrates the octave amplitudes; this keeps it honest.
        let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
        let mut acc = 0.0f64;
        let n = 100_000u32;
        let mut h = 0x9e37_79b9u32;
        for k in 0..n {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let i = h;
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let j = h;
            let w = 8 + (k % 16);
            let p = LatticePoint { face: 4, i, j, sub: [0.0, 0.0] };
            let v = gnoise(&p, w, octave_seed(&ls, w, 0)).v as f64;
            acc += v * v;
        }
        let rms = (acc / n as f64).sqrt();
        assert!((rms - GNOISE_RMS).abs() < 0.02 * GNOISE_RMS, "gnoise rms {rms}");
    }

    /// The Python page converter has its own cell -> lat/lon mapping; its check points
    /// (index.json `mapping_checks`) must match planet-shape's to well under a sample.
    /// Skipped when the pages have not been built.
    #[test]
    fn converter_mapping_matches_planet_shape() {
        let Ok(store) = crate::PageStore::open(&crate::PageStore::default_dir()) else {
            eprintln!("pages not built, skipped");
            return;
        };
        for c in store.index["mapping_checks"].as_array().unwrap() {
            let level = c["level"].as_u64().unwrap() as u32;
            let sh = 32 - level;
            let centre = |x: u64| (x << sh) + (1u64 << (sh - 1));
            let n = stw_planet_shape::finest_to_normal(c["face"].as_u64().unwrap() as u8, centre(c["i"].as_u64().unwrap()), centre(c["j"].as_u64().unwrap()));
            let (lat, lon) = stw_planet_shape::geodetic_from_normal(n);
            let dlat = (lat.to_degrees() - c["lat"].as_f64().unwrap()).abs();
            let dlon = (lon.to_degrees() - c["lon"].as_f64().unwrap()).abs();
            assert!(dlat < 1e-9 && dlon < 1e-9, "{c}: {dlat:e} {dlon:e} deg");
        }
    }

    #[test]
    fn cr_weights_partition() {
        for t in [0.0, 0.25, 0.5, 0.99] {
            let (w, dw) = cr_weights(t);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-15);
            assert!(dw.iter().sum::<f64>().abs() < 1e-15);
        }
    }
}
