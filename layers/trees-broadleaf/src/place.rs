//! Where broadleaf trees stand: ecology's community field through procgen-core's
//! jittered placement (ADR 0012: ecology owns placement; this module is the CPU reference
//! of ecology's `ecology.tree` class restricted to the communities this layer draws).
//!
//! Per candidate of a level-22 placement cell (4 candidates, ecology README "Placement
//! classes"):
//! 1. the community: `ids[0]` if `seed % 255 < w0_q8`, else `ids[1]` (integer);
//! 2. survival `survives_q(seed[2], t24)` with `t24 = p 2^24` and
//!    `p = lambda A_cell / 4`, `lambda = -ln(1 - C) / E[A]` (cover-density inversion,
//!    ecology README rule 2), `C` the community's tree cover, `E[A]` the mean crown area of
//!    its broadleaf species mix;
//! 3. the species from the community's integer cumulative weights.
//!
//! PLACEHOLDERS until ecology-0006 publishes the class constants and `t24` pages: the
//! class's placement seed (ecology layer id, stream [`TREE_STREAM`], version 1), the
//! Poisson inversion without the jittered-grid correction table, and `t24` computed in
//! f64 here (CPU only, so deterministic on one machine; a libm ulp could flip a candidate
//! at p's boundary on another).

use glam::DVec3;
use stw_ecology::{CommunityField, NO_DATA, WATER, communities};
use stw_planet_shape::cube::{CellKey, cell_metrics, finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{normal_from_geodetic, WGS84};
use stw_procgen_core::{LayerSeed, ObjectKey, PlacementSpec, candidates, layer_id, survives_q};

use crate::species::{SPECIES, community_species};

/// `ecology.tree` placement level (2.2 m cells) and candidates (ecology README).
pub const TREE_LEVEL: u8 = 22;
pub const TREE_LOG2: u32 = 2;
/// Seed stream of the tree class (PLACEHOLDER, see module docs).
pub const TREE_STREAM: u32 = 1;
pub const PLACEMENT_VERSION: u32 = 1;
pub const WORLD_SEED: u64 = 0;

/// One placed tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub key: ObjectKey,
    /// Base on the ground (ECEF m).
    pub base: DVec3,
    pub species: u8,
    pub height_m: f32,
    /// Appearance seed (variant, rotation): `seed4(object words, trees-broadleaf, 0)`.
    pub look: [u32; 4],
}

/// What a broadleaf community contributes per candidate.
#[derive(Clone, Debug)]
struct Draw {
    /// Survival threshold (24 bits).
    t24: u32,
    /// Cumulative species weights.
    cum: Vec<(u8, u32)>,
}

/// Per community id: `Some` if this layer draws trees there.
fn draws(cell_area_m2: f64) -> Vec<Option<Draw>> {
    communities()
        .iter()
        .map(|c| {
            let mix = community_species(&c.name)?;
            let cover = c.cover_q16[stw_ecology::Stratum::Tree as usize] as f64 / 65536.0;
            if cover <= 0.0 {
                return None;
            }
            let total: u32 = mix.iter().map(|m| m.1).sum();
            let ea: f64 = mix.iter().map(|&(s, w)| SPECIES[s as usize].mean_crown_area() as f64 * w as f64).sum::<f64>() / total as f64;
            let lambda = -(1.0 - cover).ln() / ea;
            let p = (lambda * cell_area_m2 / (1u32 << TREE_LOG2) as f64).min(1.0);
            let mut acc = 0;
            let cum = mix
                .iter()
                .map(|&(s, w)| {
                    acc += w;
                    (s, acc)
                })
                .collect();
            Some(Draw { t24: (p * (1u64 << 24) as f64).round() as u32, cum })
        })
        .collect()
}

/// Expected trees per hectare of each broadleaf community (for reports and tests).
pub fn density_per_ha() -> Vec<(String, f64)> {
    let a = 4.84; // m^2, a level-22 cell near 40 N (only for the report)
    draws(a)
        .iter()
        .zip(communities())
        .filter_map(|(d, c)| d.as_ref().map(|d| (c.name.clone(), d.t24 as f64 / (1u64 << 24) as f64 * 4.0 / a * 1e4)))
        .collect()
}

/// Ground height query: ellipsoidal height (m) at (lat, lon) degrees.
pub trait Ground {
    fn height(&self, lat_deg: f64, lon_deg: f64) -> f64;
}

impl<F: Fn(f64, f64) -> f64> Ground for F {
    fn height(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        self(lat_deg, lon_deg)
    }
}

/// Trees within `radius_m` of (lat, lon), in key order. Stays on the centre's cube face
/// (the Valley View is far from a face edge; cross-face enumeration is open).
pub fn place(field: &CommunityField, lat_deg: f64, lon_deg: f64, radius_m: f64, ground: &dyn Ground) -> Vec<Tree> {
    let n0 = normal_from_geodetic(lat_deg.to_radians(), lon_deg.to_radians());
    let (c21, _) = normal_to_key(n0, 21);
    let (dx, dy, _) = cell_metrics(CellKey::new(c21.face, 22, c21.i << 1, c21.j << 1));
    let table = draws(dx * dy);
    let eco = layer_id("ecology").unwrap();
    let spec = PlacementSpec { layer: eco, level: TREE_LEVEL, log2_count: TREE_LOG2, stream: TREE_STREAM };
    let pls = LayerSeed::placement(WORLD_SEED, eco, PLACEMENT_VERSION);
    let look_seed = LayerSeed::new(WORLD_SEED, crate::LAYER_ID, crate::GENERATOR_VERSION, 5);
    let face = c21.face as u32;
    let r21 = (radius_m / (2.0 * dx)).ceil() as i64 + 1;
    let p0 = WGS84.surface_from_normal(n0);
    let mut out = Vec::new();
    let n_cells = 1i64 << 21;
    for dj in -r21..=r21 {
        for di in -r21..=r21 {
            let (i, j) = (c21.i as i64 + di, c21.j as i64 + dj);
            if i < 1 || j < 1 || i >= n_cells - 1 || j >= n_cells - 1 {
                continue;
            }
            // Level 22 blends the 4 nearest leaves: skip leaf cells with no broadleaf
            // community in their 3 x 3 block.
            let mut any = false;
            for (a, b) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let w = field.stored_state(21, face, (i + a) as u32, (j + b) as u32);
                let st = stw_ecology::CommunityState::from_word(w);
                any |= st.ids.iter().any(|&id| id != NO_DATA && id != WATER && table.get(id as usize).is_some_and(|d| d.is_some()));
            }
            if !any {
                continue;
            }
            for (ci, cj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let cell = stw_procgen_core::CellKey { face: face as u8, level: TREE_LEVEL, i: (i as u32) << 1 | ci, j: (j as u32) << 1 | cj };
                for c in candidates(&pls, &spec, cell) {
                    let st = field.community_at(stw_procgen_core::noise::LatticePoint { face: face as u8, i: c.i, j: c.j, sub: [0.0; 2] }, 32);
                    if !st.has_data() {
                        continue;
                    }
                    let extra = pls.seed4(&c.key.words(), TREE_STREAM + 16);
                    let id = if extra[0] % 255 < st.w0_q8 as u32 { st.ids[0] } else { st.ids[1] };
                    if id == NO_DATA || id == WATER {
                        continue;
                    }
                    let Some(Some(d)) = table.get(id as usize) else { continue };
                    if !survives_q(c.seed[2], d.t24) {
                        continue;
                    }
                    let total = d.cum.last().unwrap().1;
                    let r = extra[1] % total;
                    let species = d.cum.iter().find(|&&(_, acc)| r < acc).unwrap().0;
                    let nrm = finest_to_normal(face as u8, c.i as u64, c.j as u64);
                    let surf = WGS84.surface_from_normal(nrm);
                    if (surf - p0).length() > radius_m {
                        continue;
                    }
                    let (lat, lon) = stw_planet_shape::ellipsoid::geodetic_from_normal(nrm);
                    let h = ground.height(lat.to_degrees(), lon.to_degrees());
                    let look = look_seed.seed4(&c.key.words(), 0);
                    let sp = &SPECIES[species as usize];
                    let u = stw_procgen_core::rand01(look[1]);
                    let height_m = sp.height_m.0 + (sp.height_m.1 - sp.height_m.0) * u;
                    out.push(Tree { key: c.key, base: surf + nrm * h, species, height_m, look });
                }
            }
        }
    }
    out
}
