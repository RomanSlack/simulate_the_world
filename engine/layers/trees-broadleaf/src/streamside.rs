//! Streamside plants of canyon creeks (proposed ADR 0129).
//!
//! The ecology field maps riparian communities on 30 m cells, wider than the whole plant
//! belt of a canyon creek and offset from it. Here the belt follows the water itself: every
//! candidate knows its distance to the water's edge and its height above the water beside it
//! (`water-rivers`, the same channel the water is drawn in), and each species takes the band
//! of both where it is found. Order from the water outward on Wasatch creeks (Padgett,
//! Youngblood and Winward 1989, USDA FS R4-Ecol-89-01; FEIS species reviews):
//!
//! 1. willow and redosier dogwood root at the water line and lean over it;
//! 2. thinleaf alder and water birch on the wet bank;
//! 3. narrowleaf cottonwood and box elder on the first terrace, closing the canopy;
//! 4. bigtooth maple and chokecherry at the foot of the slopes.
//!
//! Under them, ferns, thimbleberry and cow parsnip ([`herbs`]). Scoured bars stay open.

use std::sync::Arc;

use glam::DVec3;
use rayon::prelude::*;
use stw_planet_shape::cube::{CellKey, cell_metrics, finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{WGS84, geodetic_from_normal, normal_from_geodetic};
use stw_procgen_core::{LayerSeed, PlacementSpec, candidates, layer_id, rand01, survives_q};
use stw_water_rivers::{Rivers, canyon_h_m};

use crate::place::{Ground, PLACEMENT_VERSION, Tree, WORLD_SEED, in_disc};
use crate::species::*;

/// Woody plants: 2.2 m cells, 4 candidates. Herbs: 1.1 m cells, 4 candidates.
const WOODY_LEVEL: u8 = 22;
const HERB_LEVEL: u8 = 23;
const STREAM: u32 = 40;
/// Belt width from the water's edge (m), under the river grid's 32 m padding.
pub const BELT_M: f64 = 28.0;
/// Herbs are placed within this radius of the anchor: they are drawn to [`HERB_FAR_M`], and
/// the camera is at most [`crate::place::ANCHOR_REACH_M`] from the anchor.
pub const HERB_RADIUS_M: f64 = 580.0;
/// Herbs thin out from the first distance to none at the second (m).
pub const HERB_FAR_M: (f64, f64) = (45.0, 115.0);

/// Where a plant grows: ground cover at its best site and trapezoids (rise from, full from,
/// full to, gone at) over the distance to the water (m) and the height above it (m), and the
/// elevation band it fades out over (ellipsoidal m).
struct Niche {
    species: u8,
    cover: f64,
    dist: [f64; 4],
    above: [f64; 4],
    top: [f64; 2],
    height: (f32, f32),
    /// Kept share on scoured bars.
    bar: f64,
}

const WOODY: [Niche; 8] = [
    Niche { species: REDOSIER_DOGWOOD, cover: 0.55, dist: [-0.7, 0.1, 3.0, 9.0], above: [-0.6, 0.0, 1.3, 2.6], top: [2400.0, 2700.0], height: (1.0, 2.6), bar: 0.12 },
    Niche { species: COYOTE_WILLOW, cover: 0.20, dist: [-0.8, 0.0, 2.0, 6.0], above: [-0.6, 0.0, 0.8, 1.6], top: [3000.0, 3300.0], height: (1.5, 3.6), bar: 0.55 },
    Niche { species: THINLEAF_ALDER, cover: 0.34, dist: [-0.3, 0.6, 5.0, 12.0], above: [-0.3, 0.2, 1.8, 3.2], top: [2600.0, 2850.0], height: (3.0, 7.0), bar: 0.1 },
    Niche { species: WATER_BIRCH, cover: 0.34, dist: [0.0, 1.0, 8.0, 16.0], above: [-0.1, 0.3, 2.2, 3.8], top: [2350.0, 2600.0], height: (4.5, 9.0), bar: 0.05 },
    Niche { species: NARROWLEAF_COTTONWOOD, cover: 0.42, dist: [1.0, 3.0, 20.0, 28.0], above: [0.2, 0.6, 4.0, 6.5], top: [2200.0, 2450.0], height: (11.0, 19.0), bar: 0.05 },
    Niche { species: BOX_ELDER, cover: 0.12, dist: [2.0, 5.0, 22.0, 28.0], above: [0.4, 1.0, 5.0, 8.0], top: [1900.0, 2150.0], height: (5.0, 11.0), bar: 0.1 },
    Niche { species: BIGTOOTH_MAPLE, cover: 0.24, dist: [4.0, 9.0, 24.0, 28.0], above: [1.0, 2.0, 9.0, 14.0], top: [2100.0, 2350.0], height: (4.0, 9.0), bar: 0.2 },
    Niche { species: CHOKECHERRY, cover: 0.12, dist: [2.0, 5.0, 24.0, 28.0], above: [0.6, 1.2, 8.0, 12.0], top: [2350.0, 2600.0], height: (1.4, 4.0), bar: 0.2 },
];

const HERBS: [Niche; 3] = [
    Niche { species: LADY_FERN, cover: 0.42, dist: [-0.1, 0.4, 7.0, 16.0], above: [0.0, 0.2, 1.6, 3.5], top: [2900.0, 3200.0], height: (0.45, 1.0), bar: 0.15 },
    Niche { species: THIMBLEBERRY, cover: 0.34, dist: [0.8, 2.0, 18.0, 28.0], above: [0.3, 0.7, 5.0, 9.0], top: [2700.0, 2950.0], height: (0.5, 1.2), bar: 0.1 },
    Niche { species: COW_PARSNIP, cover: 0.20, dist: [0.1, 0.8, 9.0, 18.0], above: [0.1, 0.3, 2.0, 4.0], top: [2800.0, 3050.0], height: (0.9, 1.8), bar: 0.2 },
];

fn trapezoid(x: f64, [a, b, c, d]: [f64; 4]) -> f64 {
    ((x - a) / (b - a)).min((d - x) / (d - c)).clamp(0.0, 1.0)
}

impl Niche {
    /// Plants per square metre at a site.
    fn density(&self, dist: f64, above: f64, h: f64, bar: bool) -> f64 {
        let s = trapezoid(dist, self.dist) * trapezoid(above, self.above) * ((self.top[1] - h) / (self.top[1] - self.top[0])).clamp(0.0, 1.0);
        let cover = self.cover * s * if bar { self.bar } else { 1.0 };
        let (a, b) = (self.height.0 as f64, self.height.1 as f64);
        let k = 0.5 * SPECIES[self.species as usize].crown_w_over_h as f64;
        -(1.0 - cover).ln() / (std::f64::consts::PI * k * k * (a * a + a * b + b * b) / 3.0)
    }
}

/// The belt of the canyon creeks.
#[derive(Clone)]
pub struct Streamside {
    pub rivers: Arc<Rivers>,
}

impl Streamside {
    /// Distance to the water's edge and the water's height, inside the belt of a canyon creek.
    pub fn at(&self, p: DVec3) -> Option<(f64, f64)> {
        let (e, n) = self.rivers.plane(p);
        self.rivers.near_channel_plane(e, n).filter(|c| c.distance_m < BELT_M && c.surface_h > canyon_h_m()).map(|c| (c.distance_m, c.surface_h))
    }

    /// Whether the belt holds this ground point: upland woody plants leave it (as in `place.rs`).
    pub fn owns(&self, p: DVec3) -> bool {
        let h = stw_planet_shape::ecef_to_geodetic(p).2;
        self.at(p).is_some_and(|(d, water)| d < 1.5 || h - water < crate::place::BANK_M)
    }

    /// Level-21 cells touched by the belt within `radius_m` of a point, sorted.
    fn cells(&self, p0: DVec3, face: u8, radius_m: f64) -> Vec<(u32, u32)> {
        let (e0, n0) = self.rivers.plane(p0);
        let (anchor, east, north) = self.rivers.plane_frame();
        let up = east.cross(north);
        let mut cells: Vec<(u32, u32)> = self
            .rivers
            .segments
            .par_iter()
            .filter(|s| s.b[0] as f64 > canyon_h_m() && (s.a[0] as f64 - e0).hypot(s.a[1] as f64 - n0) < radius_m + 100.0)
            .flat_map_iter(|s| {
                let [ea, na, eb, nb] = s.a.map(|v| v as f64);
                let len = (eb - ea).hypot(nb - na).max(1e-6);
                let (dx, dy) = ((eb - ea) / len, (nb - na) / len);
                let half = s.b[2] as f64 + BELT_M;
                // 2 m steps miss no 4.4 m cell.
                let (along, across) = (((len + 2.0 * half) / 2.0).ceil() as i32, (half / 2.0).ceil() as i32);
                let h = s.b[0] as f64;
                (0..=along).flat_map(move |a| {
                    (-across..=across).filter_map(move |c| {
                        let (t, o) = (a as f64 * 2.0 - half, c as f64 * 2.0);
                        let (e, n) = (ea + dx * t - dy * o, na + dy * t + dx * o);
                        // The plane is seen along the anchor's vertical: rise to the water's height.
                        let mut q = anchor + east * e + north * n;
                        for _ in 0..2 {
                            q += up * (h - stw_planet_shape::ecef_to_geodetic(q).2);
                        }
                        let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(q);
                        let (k, _) = normal_to_key(normal_from_geodetic(la, lo), 21);
                        (k.face == face).then_some((k.j, k.i))
                    })
                })
            })
            .collect();
        cells.par_sort_unstable();
        cells.dedup();
        cells
    }

    /// Woody plants of the belt within `radius_m` of (lat, lon) and its herbs near by, in key order.
    pub fn place(&self, lat_deg: f64, lon_deg: f64, radius_m: f64, ground: &dyn Ground) -> Vec<Tree> {
        let n0 = normal_from_geodetic(lat_deg.to_radians(), lon_deg.to_radians());
        let (c21, _) = normal_to_key(n0, 21);
        let p0 = WGS84.surface_from_normal(n0);
        let cells = self.cells(p0, c21.face, radius_m);
        let mut out = self.class(&cells, p0, c21, radius_m, WOODY_LEVEL, &WOODY, ground);
        out.extend(self.class(&cells, p0, c21, radius_m.min(HERB_RADIUS_M), HERB_LEVEL, &HERBS, ground));
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn class(&self, cells: &[(u32, u32)], p0: DVec3, c21: CellKey, radius_m: f64, level: u8, niches: &[Niche], ground: &dyn Ground) -> Vec<Tree> {
        let eco = layer_id("ecology").unwrap();
        let spec = PlacementSpec { layer: eco, level, log2_count: 2, stream: STREAM + level as u32 };
        let pls = LayerSeed::placement(WORLD_SEED, eco, PLACEMENT_VERSION);
        let look_seed = LayerSeed::new(WORLD_SEED, crate::LAYER_ID, crate::GENERATOR_VERSION, 5);
        let sub = 1u32 << (level - 21);
        let (dx, dy, _) = cell_metrics(CellKey::new(c21.face, level, c21.i * sub, c21.j * sub));
        let area = dx * dy / 4.0;
        let unit_m = dx / (1u64 << (32 - level)) as f64;
        cells
            .par_iter()
            .flat_map_iter(|&(cj, ci)| {
                let (pls, spec, look_seed) = (&pls, &spec, &look_seed);
                (0..sub * sub).flat_map(move |k| {
                    let cell = stw_procgen_core::CellKey { face: c21.face, level, i: ci * sub + k % sub, j: cj * sub + k / sub };
                    candidates(pls, spec, cell).filter_map(move |c| {
                        let nrm = finest_to_normal(c21.face, c.i as u64, c.j as u64);
                        let surf = WGS84.surface_from_normal(nrm);
                        if (surf - p0).length() > radius_m {
                            return None;
                        }
                        let (dist, water_h) = self.at(surf + nrm * 1700.0)?;
                        let (dist, water_h) = self.at(surf + nrm * water_h).unwrap_or((dist, water_h));
                        // Cheapest test first: the densest this candidate could be.
                        let bar = dist < 7.0 && in_disc(pls, c21.face, c.i, c.j, unit_m, (19, STREAM + 1, 0.42, (4.0, 9.5)));
                        let best: f64 = niches.iter().map(|n| n.density(dist, 0.5 * (n.above[1] + n.above[2]), water_h, bar)).sum();
                        let q24 = |p: f64| (p.min(1.0) * (1u64 << 24) as f64).round() as u32;
                        if !survives_q(c.seed[2], q24(best * area)) {
                            return None;
                        }
                        let (lat, lon) = geodetic_from_normal(nrm);
                        let h = ground.height(lat.to_degrees(), lon.to_degrees());
                        if !h.is_finite() {
                            return None; // open water: NaN would pass every threshold below
                        }
                        let mut acc = 0.0;
                        let n = niches.iter().enumerate().find_map(|(i, n)| {
                            // Species keep company with their own kind: patches a few metres across.
                            let patch = in_disc(pls, c21.face, c.i, c.j, unit_m, (19, STREAM + 2 + i as u32 + level as u32 * 16, 0.55, (4.0, 10.0)));
                            acc += n.density(dist, h - water_h, water_h, bar) * area * if patch { 1.0 } else { 0.28 };
                            survives_q(c.seed[2], q24(acc)).then_some(n)
                        })?;
                        let look = look_seed.seed4(&c.key.words(), 0);
                        let u = rand01(look[1]);
                        let height_m = n.height.0 + (n.height.1 - n.height.0) * u;
                        Some(Tree { key: c.key, base: surf + nrm * h, species: n.species, height_m, look })
                    })
                })
            })
            .collect()
    }
}
