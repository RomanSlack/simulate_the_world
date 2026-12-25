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
//! Aspen stems instead come from ecology's stands (`stw_ecology::stand`): counts and heights by
//! same-age patches, fitted to inventory plots, cut at the clone's outline.
//!
//! PLACEHOLDERS until ecology-0006 publishes the class constants and `t24` pages: the
//! class's placement seed (ecology layer id, stream [`TREE_STREAM`], version 1), the
//! Poisson inversion without the jittered-grid correction table, and `t24` computed in
//! f64 here (CPU only, so deterministic on one machine; a libm ulp could flip a candidate
//! at p's boundary on another).

use glam::DVec3;
use rayon::prelude::*;
use stw_ecology::stand::{self, Site};
use stw_ecology::{CommunityField, NO_DATA, WATER, clones, communities};
use stw_planet_shape::cube::{CellKey, cell_metrics, finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{normal_from_geodetic, WGS84};
use stw_procgen_core::{LayerSeed, ObjectKey, PlacementSpec, candidates, layer_id, survives_q};

use crate::crown::{ASPEN_OPEN, VARIANTS};
use crate::species::{BIGTOOTH_MAPLE, BOX_ELDER, CHOKECHERRY, COYOTE_WILLOW, FREMONT_COTTONWOOD, NARROWLEAF_COTTONWOOD, PEACHLEAF_WILLOW, QUAKING_ASPEN, SPECIES, community_species};

/// `ecology.tree` placement level (2.2 m cells) and candidates (ecology README).
pub const TREE_LEVEL: u8 = 22;
pub const TREE_LOG2: u32 = 2;
/// Seed stream of the tree class (PLACEHOLDER, see module docs).
pub const TREE_STREAM: u32 = 1;
pub const PLACEMENT_VERSION: u32 = 1;
pub const WORLD_SEED: u64 = 0;

/// Clonal genets (Gambel oak mottes): the `ecology.clone` class of the ecology README
/// (level 18, about 35 m cells, one candidate), done here as a PLACEHOLDER until ecology
/// implements it. A genet exists with probability [`GENET_P`]; its ramets fill a disc of
/// radius [`GENET_R_M`] around it. Stems of a clonal community stand only inside genets,
/// at a density raised by 1 / (area share inside genets), so the community's mean cover
/// is unchanged (rule 4).
pub const GENET_LEVEL: u8 = 18;
pub const GENET_STREAM: u32 = TREE_STREAM + 2;
pub const GENET_P: f64 = 0.6;
pub const GENET_R_M: (f64, f64) = (6.0, 18.0);
/// Cover inside a motte is capped here (gaps between ramet clumps).
pub const GENET_MAX_COVER: f64 = 0.9;

/// Riparian groves: cottonwoods recruit in cohorts on scoured, moist bars, so mature trees
/// stand in galleries with open bank between them (Scott, Friedman and Auble 1996, "Fluvial
/// process and the establishment of bottomland trees"). A grove is a disc (level 16, about
/// 140 m cells); the mapped riparian strip cuts it to the creek.
/// Cover inside and outside is a judged landscape (ADR 0094): galleries are closed, and
/// the mean is above the LANDFIRE class midpoint of 0.135.
pub const GROVE_LEVEL: u8 = 16;
pub const GROVE_STREAM: u32 = TREE_STREAM + 3;
pub const GROVE_P: f64 = 0.8;
pub const GROVE_R_M: (f64, f64) = (30.0, 75.0);
pub const GROVE_COVER: f64 = 0.62;
pub const OPEN_COVER: f64 = 0.035;
/// Saplings and shrub willows per candidate, inside groves and between them.
const UNDER_P: (f64, f64) = (0.032, 0.006);
/// Understorey mix (per mille) and height range (m).
const UNDER: &[(u8, u32, (f32, f32))] =
    &[(COYOTE_WILLOW, 520, (1.5, 4.0)), (BOX_ELDER, 220, (1.5, 6.0)), (PEACHLEAF_WILLOW, 140, (1.5, 5.0)), (FREMONT_COTTONWOOD, 120, (2.0, 8.0))];

/// Of the two cottonwoods, how many of a thousand are narrowleaf at a height (m) above sea level:
/// 302 records of the Wasatch Front, crossing near 1,430 m
/// (docs/research/species/narrowleaf-cottonwood.md).
pub fn narrowleaf_per_mille(elev_m: i32) -> u32 {
    const T: [(i32, i32); 7] = [(1250, 130), (1300, 220), (1400, 410), (1500, 800), (1700, 840), (1900, 920), (2050, 980)];
    let e = elev_m.clamp(T[0].0, T[6].0);
    let k = T.iter().rposition(|t| t.0 <= e).unwrap_or(0).min(5);
    let (a, b) = (T[k], T[k + 1]);
    (a.1 + (b.1 - a.1) * (e - a.0) / (b.0 - a.0)) as u32
}

/// Narrowleaf cottonwoods on canyon streams (m). 2013 lidar: 8.5 to 11.3 m at three stems in the
/// gullies of vv014; canopy median 9 to 10 m and p90 13 to 14 m on Red Butte Creek
/// (riparian-belts.md, swarm/scout-riparian).
const CANYON_COTTONWOOD_M: (f32, f32) = (8.0, 14.0);

/// Under aspens: root suckers of the clone and chokecherry (FIA understory: aspen 16%,
/// chokecherry 5% of understory cover), per candidate and by mix.
const ASPEN_UNDER_P: f64 = 0.028;
const ASPEN_UNDER: &[(u8, u32, (f32, f32))] = &[(QUAKING_ASPEN, 640, (1.0, 4.0)), (CHOKECHERRY, 360, (0.6, 2.2))];

/// Crown cover inside an aspen grove (closed stands: 0.6 to 0.8, Shepperd et al. 2006), and
/// the range of mean stem height over clones (m). Stems of a clone are about even aged.
pub const ASPEN_COVER: f64 = 0.78;
pub const ASPEN_H_M: (f32, f32) = (8.5, 16.5);

/// Steepest ground (tangent) under mountain species: 40 degrees. An estimate; the far canopy
/// ends at the same slope (aspen_far.slang).
const MAX_TILT: f64 = 0.84;

/// Aspens this near the grove's edge (m), or lower than this (m), carry open-grown crowns.
const EDGE_M: f64 = 6.0;
const YOUNG_M: f32 = 8.0;

/// Appearance word with its variant (the remainder by [`VARIANTS`]) moved to the open-grown
/// crowns or to the others.
fn aspen_variant(word: u32, open: bool) -> u32 {
    let v = (word >> 8) % if open { ASPEN_OPEN } else { VARIANTS - ASPEN_OPEN };
    (word - word % VARIANTS).min(u32::MAX - 2 * VARIANTS) + if open { v } else { ASPEN_OPEN + v }
}

/// Site cells (level 21) per side of a block of stands worked out at once: a level 16 cell.
const STAND_BLOCK: usize = 32;

/// Single maples over the thicket that `shrubs` draws in the same community (ADR 0031): a
/// small choice, not a measurement, so the two layers do not both fill the ravine.
pub const MAPLE_COVER: f64 = 0.06;

/// Distance (m) within which every aspen stem is drawn. Beyond it a grove shows the share
/// [`clone_keep`] of its stems. The camera is at most
/// [`ANCHOR_REACH_M`] from the centre of a placement.
pub const CLONE_THIN_M: f64 = 230.0;
pub const ANCHOR_REACH_M: f64 = 460.0;

/// Least share of a grove's stems drawn: fewer stand as loose dots along a ridge line.
pub const CLONE_KEEP_MIN: f64 = 0.35;

pub fn clone_keep(distance_m: f64) -> f32 {
    (CLONE_THIN_M / distance_m.max(CLONE_THIN_M)).max(CLONE_KEEP_MIN) as f32
}

/// Rank of a stem in [0, 1) from its appearance seed: stems under the kept share are drawn.
pub fn clone_rank(seed: u32) -> f32 {
    (seed >> 16) as f32 / 65536.0
}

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
    /// Clonal: stems only inside genets (and `t24` is the inside threshold).
    clonal: bool,
    /// Riparian and aspen: threshold between groves, and understorey shares above both thresholds.
    open: Option<(u32, [u32; 2])>,
    /// Aspen: closed groves by clone (ecology `clones`), glades between them.
    aspen: bool,
    /// Cumulative species weights.
    cum: Vec<(u8, u32)>,
}

fn q24(p: f64) -> u32 {
    (p * (1u64 << 24) as f64).round() as u32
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
            let clonal = mix.iter().all(|&(s, _)| SPECIES[s as usize].stem_spread > 0.0);
            let cover = if clonal { (cover / genet_share(cell_area_m2)).min(GENET_MAX_COVER) } else { cover };
            let threshold = |cover: f64| {
                let lambda = -(1.0 - cover).ln() / ea;
                q24((lambda * cell_area_m2 / (1u32 << TREE_LOG2) as f64).min(1.0))
            };
            let aspen = mix[0].0 == QUAKING_ASPEN;
            let riparian = c.name.contains("Riparian");
            let open = if aspen {
                Some((0, [q24(ASPEN_UNDER_P), 0]))
            } else {
                riparian.then(|| (threshold(OPEN_COVER), [q24(UNDER_P.0), q24(UNDER_P.1)]))
            };
            let maple = mix[0].0 == BIGTOOTH_MAPLE;
            let cover = if riparian { GROVE_COVER } else if aspen { ASPEN_COVER } else if maple { MAPLE_COVER } else { cover };
            let mut acc = 0;
            let cum = mix
                .iter()
                .map(|&(s, w)| {
                    acc += w;
                    (s, acc)
                })
                .collect();
            Some(Draw { t24: threshold(cover), clonal, open, aspen, cum })
        })
        .collect()
}

/// Expected share of the ground inside genets (Poisson discs: 1 - exp(-n E[pi r^2])).
pub fn genet_share(tree_cell_area_m2: f64) -> f64 {
    let a18 = tree_cell_area_m2 * 256.0; // 16 x 16 level-22 cells
    let (r0, r1) = GENET_R_M;
    let er2 = (r1.powi(3) - r0.powi(3)) / (3.0 * (r1 - r0));
    1.0 - (-GENET_P * std::f64::consts::PI * er2 / a18).exp()
}

/// Genets near a finest-lattice point: is (i, j) inside one? Integer test on the lattice
/// (`unit_m`: one lattice step in metres, fixed per placement run).
pub fn in_genet(pls: &LayerSeed, face: u8, i: u32, j: u32, unit_m: f64) -> bool {
    in_disc(pls, face, i, j, unit_m, (GENET_LEVEL, GENET_STREAM, GENET_P, GENET_R_M))
}

/// Same test for riparian groves.
pub fn in_grove(pls: &LayerSeed, face: u8, i: u32, j: u32, unit_m: f64) -> bool {
    in_disc(pls, face, i, j, unit_m, (GROVE_LEVEL, GROVE_STREAM, GROVE_P, GROVE_R_M))
}

fn in_disc(pls: &LayerSeed, face: u8, i: u32, j: u32, unit_m: f64, (level, stream, p, r_m): (u8, u32, f64, (f64, f64))) -> bool {
    let eco = layer_id("ecology").unwrap();
    let spec = PlacementSpec { layer: eco, level, log2_count: 0, stream };
    let t24 = (p * (1u64 << 24) as f64) as u32;
    let shift = 32 - level as u32;
    let (gi, gj) = ((i >> shift) as i64, (j >> shift) as i64);
    let n = 1i64 << level;
    for dj in -1..=1 {
        for di in -1..=1 {
            let (ci, cj) = (gi + di, gj + dj);
            if ci < 0 || cj < 0 || ci >= n || cj >= n {
                continue;
            }
            let cell = stw_procgen_core::CellKey { face, level, i: ci as u32, j: cj as u32 };
            for g in candidates(pls, &spec, cell) {
                if !survives_q(g.seed[2], t24) {
                    continue;
                }
                let r_m = r_m.0 + (r_m.1 - r_m.0) * stw_procgen_core::rand01(g.seed[3]) as f64;
                let r = (r_m / unit_m) as i64;
                let (dx, dy) = (i as i64 - g.i as i64, j as i64 - g.j as i64);
                if dx * dx + dy * dy <= r * r {
                    return true;
                }
            }
        }
    }
    false
}

/// Expected trees per hectare of each broadleaf community, inside genets and groves (for
/// reports and tests).
pub fn density_per_ha() -> Vec<(String, f64)> {
    let a = 4.84; // m^2, a level-22 cell near 40 N (only for the report)
    draws(a)
        .iter()
        .zip(communities())
        .filter_map(|(d, c)| d.as_ref().map(|d| (c.name.clone(), d.t24 as f64 / (1u64 << 24) as f64 * 4.0 / a * 1e4)))
        .collect()
}

/// Ground height query: ellipsoidal height (m) at (lat, lon) degrees.
pub trait Ground: Sync {
    fn height(&self, lat_deg: f64, lon_deg: f64) -> f64;
    /// Can a tree root at finest units (i, j) of a face? `false` on mapped rock.
    fn soil(&self, _face: u32, _i: u32, _j: u32) -> bool {
        true
    }
}

impl<F: Fn(f64, f64) -> f64 + Sync> Ground for F {
    fn height(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        self(lat_deg, lon_deg)
    }
}

/// Key, lattice position, species, understorey height range, appearance seed.
type Picked = (ObjectKey, u32, u32, u8, Option<(f32, f32)>, [u32; 4]);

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
    let r21 = (radius_m / (2.0 * dx)).ceil() as i64 + 3;
    // No community survives above this threshold: reject most candidates before the
    // community lookup (the result is the same).
    let t_max = table.iter().flatten().map(|d| d.t24 + d.open.map_or(0, |o| o.1[0])).max().unwrap_or(0);
    // One finest-lattice step (level 32) in metres here.
    let unit_m = dx / 1024.0;
    let p0 = WGS84.surface_from_normal(n0);
    let n_cells = 1i64 << 21;
    // Whole blocks of the planet's lattice (level 16 cells), the same wherever the camera is.
    let block = STAND_BLOCK as i64;
    let side = (2 * r21 as usize + 1 + STAND_BLOCK - 1).next_multiple_of(STAND_BLOCK);
    let (i0, j0) = ((c21.i as i64 - r21).div_euclid(block) * block, (c21.j as i64 - r21).div_euclid(block) * block);
    let broadleaf = |w: u32| {
        let st = stw_ecology::CommunityState::from_word(w);
        st.ids.iter().any(|&id| id != NO_DATA && id != WATER && table.get(id as usize).is_some_and(|d| d.is_some()))
    };
    // Leaf cells holding a broadleaf community, then dilated by one cell: level 22 blends
    // the 4 nearest leaves.
    let flags: Vec<bool> = (0..side)
        .into_par_iter()
        .flat_map_iter(|y| {
            let j = j0 + y as i64;
            (0..side).map(move |x| {
                let i = i0 + x as i64;
                i >= 0 && j >= 0 && i < n_cells && j < n_cells && broadleaf(field.stored_state(21, face, i as u32, j as u32))
            })
        })
        .collect();
    let near = |x: usize, y: usize| {
        let (x0, x1, y0, y1) = (x.saturating_sub(1), (x + 1).min(side - 1), y.saturating_sub(1), (y + 1).min(side - 1));
        (y0..=y1).any(|yy| (x0..=x1).any(|xx| flags[yy * side + xx]))
    };
    // The community pair of a point: is it aspen's side of the crisp edge, and which clone?
    let aspen = |id: u16| matches!(table.get(id as usize), Some(Some(d)) if d.aspen);
    let grove_at = |i: u32, j: u32| {
        let st = field.community_at(stw_procgen_core::noise::LatticePoint { face: face as u8, i, j, sub: [0.0; 2] }, 32);
        if !st.has_data() {
            return None;
        }
        let share = aspen(st.ids[0]) as u32 * st.w0_q8 as u32 + aspen(st.ids[1]) as u32 * (255 - st.w0_q8 as u32);
        if share == 0 || !clones::aspen_edge(face, i, j, share) {
            return None;
        }
        let k = clones::clone_at(face, i, j);
        (k.grove && ground.soil(face, i, j)).then_some(k.traits)
    };
    let stand_seed = pls.seed4(&[eco as u32, 0, 0, 0, 0], TREE_STREAM + 17)[0];
    let blocks = side.div_ceil(STAND_BLOCK);
    let mut picked: Vec<Picked> = (0..blocks * blocks)
        .into_par_iter()
        .flat_map_iter(|b| {
            let (x0, y0) = (b % blocks * STAND_BLOCK, b / blocks * STAND_BLOCK);
            let (x1, y1) = ((x0 + STAND_BLOCK).min(side), (y0 + STAND_BLOCK).min(side));
            let holds = |x: usize, y: usize| {
                let (i, j) = (i0 + x as i64, j0 + y as i64);
                i >= 0 && j >= 0 && i < n_cells && j < n_cells && {
                    let st = stw_ecology::CommunityState::from_word(field.stored_state(21, face, i as u32, j as u32));
                    aspen(st.ids[0]) || aspen(st.ids[1])
                }
            };
            // A stem blends the leaves next to it, so a block looks one leaf past its border.
            let any = (y0.saturating_sub(1)..(y1 + 1).min(side)).any(|y| (x0.saturating_sub(1)..(x1 + 1).min(side)).any(|x| flags[y * side + x] && holds(x, y)));
            let inside = i0 + x0 as i64 >= 0 && j0 + y0 as i64 >= 0 && i0 + x1 as i64 <= n_cells && j0 + y1 as i64 <= n_cells;
            // Edge of a stem cell (m), from the block itself.
            let edge_m = if inside { cell_metrics(CellKey::new(face as u8, 16, (i0 + x0 as i64) as u32 >> 5, (j0 + y0 as i64) as u32 >> 5)).0 / 64.0 } else { dx };
            let stems = if any && inside {
                // Area of a site cell from its level 17 root, never from the camera's cell: the
                // stem count of a clone must not change as the camera moves.
                let root = std::cell::Cell::new((u32::MAX, u32::MAX, 0.0f32));
                let area = |si: u32, sj: u32| {
                    let (ri, rj) = (si >> 4, sj >> 4);
                    if (root.get().0, root.get().1) != (ri, rj) {
                        let (rx, ry, _) = cell_metrics(CellKey::new(face as u8, 17, ri, rj));
                        root.set((ri, rj, (rx * ry / 256.0) as f32));
                    }
                    root.get().2
                };
                let site = |si: u32, sj: u32| match grove_at((si << 11) + 1024, (sj << 11) + 1024) {
                    Some(traits) => {
                        let height_m = ASPEN_H_M.0 + (ASPEN_H_M.1 - ASPEN_H_M.0) * (traits >> 16 & 255) as f32 / 255.0;
                        Site { stems_q8: stand::stems_for_cover(ASPEN_COVER as f32, height_m, area(si, sj)), prefer_q8: 0, height_m }
                    }
                    None => Site::default(),
                };
                let corner = [(i0 + x0 as i64) as u32 * 2, (j0 + y0 as i64) as u32 * 2];
                stand::stems(&stand::ASPEN, stand_seed, face, corner, [2 * (x1 - x0), 2 * (y1 - y0)], edge_m as f32, &site)
            } else {
                Vec::new()
            };
            let reach = (EDGE_M / edge_m * 1024.0) as u32;
            stems.into_iter().filter_map(move |s| {
                let (i, j) = (s.ci << 10 | (s.jit[0] as u32) << 2, s.cj << 10 | (s.jit[1] as u32) << 2);
                let traits = grove_at(i, j)?;
                let open = s.height_m < YOUNG_M
                    || [(reach, 0), (0, reach)].iter().any(|&(a, b)| grove_at(i.saturating_add(a), j.saturating_add(b)).is_none() || grove_at(i.saturating_sub(a), j.saturating_sub(b)).is_none());
                // Index 4: the candidates of this cell are 0 to 3.
                let key = ObjectKey { cell: stw_procgen_core::CellKey { face: face as u8, level: TREE_LEVEL, i: s.ci, j: s.cj }, layer: eco, index: 4 };
                let mut look = look_seed.seed4(&key.words(), 0);
                look[3] = look[3] & !0xffff | traits & 0xffff;
                look[0] = aspen_variant(look[0], open);
                Some((key, i, j, QUAKING_ASPEN, Some((s.height_m, s.height_m)), look))
            })
        })
        .collect();
    picked.par_extend((1..side - 1)
        .into_par_iter()
        .flat_map_iter(|y| {
            let mut row = Vec::new();
            for x in 1..side - 1 {
                if !near(x, y) {
                    continue;
                }
                let (i, j) = ((i0 + x as i64) as u32, (j0 + y as i64) as u32);
                for (ci, cj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let cell = stw_procgen_core::CellKey { face: face as u8, level: TREE_LEVEL, i: i << 1 | ci, j: j << 1 | cj };
                    for c in candidates(&pls, &spec, cell) {
                        if !survives_q(c.seed[2], t_max) {
                            continue;
                        }
                        let st = field.community_at(stw_procgen_core::noise::LatticePoint { face: face as u8, i: c.i, j: c.j, sub: [0.0; 2] }, 32);
                        if !st.has_data() {
                            continue;
                        }
                        let extra = pls.seed4(&c.key.words(), TREE_STREAM + 16);
                        let mut id = if extra[0] % 255 < st.w0_q8 as u32 { st.ids[0] } else { st.ids[1] };
                        // Aspen clones end at a crisp edge, not in a mixed ecotone.
                        let share = aspen(st.ids[0]) as u32 * st.w0_q8 as u32 + aspen(st.ids[1]) as u32 * (255 - st.w0_q8 as u32);
                        let mut clone = None;
                        if share > 0 {
                            let edge = clones::aspen_edge(face, c.i, c.j, share);
                            if edge != aspen(id) {
                                id = if aspen(st.ids[0]) == edge { st.ids[0] } else { st.ids[1] };
                            }
                            // The appearance seed carries the clone's phenology and hue.
                            if edge {
                                let k = clones::clone_at(face, c.i, c.j);
                                if !k.grove || !ground.soil(face, c.i, c.j) {
                                    continue;
                                }
                                clone = Some(k.traits);
                            } else if aspen(id) {
                                continue;
                            }
                        }
                        if id == NO_DATA || id == WATER {
                            continue;
                        }
                        let Some(Some(d)) = table.get(id as usize) else { continue };
                        let (tree, under) = match d.open {
                            Some((_, u)) if d.aspen || in_grove(&pls, face as u8, c.i, c.j, unit_m) => (d.t24, u[0]),
                            Some((t, u)) => (t, u[1]),
                            None => (d.t24, 0),
                        };
                        if !survives_q(c.seed[2], tree + under) {
                            continue;
                        }
                        if !survives_q(c.seed[2], tree) {
                            let list = if d.aspen { ASPEN_UNDER } else { UNDER };
                            let mut left = extra[1] % 1000;
                            let mut k = 0;
                            while left >= list[k].1 {
                                left -= list[k].1;
                                k += 1;
                            }
                            let mut look = look_seed.seed4(&c.key.words(), 0);
                            if let Some(traits) = clone {
                                look[3] = look[3] & !0xffff | traits & 0xffff;
                                look[0] = aspen_variant(look[0], true);
                            }
                            row.push((c.key, c.i, c.j, list[k].0, Some(list[k].2), look));
                            continue;
                        }
                        if d.aspen {
                            continue; // drawn by the stands above
                        }
                        if d.clonal && !in_genet(&pls, face as u8, c.i, c.j, unit_m) {
                            continue;
                        }
                        let total = d.cum.last().unwrap().1;
                        let r = extra[1] % total;
                        let species = d.cum.iter().find(|&&(_, acc)| r < acc).unwrap().0;
                        let canyon = d.cum[0].0 == NARROWLEAF_COTTONWOOD && species == NARROWLEAF_COTTONWOOD;
                        row.push((c.key, c.i, c.j, species, canyon.then_some(CANYON_COTTONWOOD_M), look_seed.seed4(&c.key.words(), 0)));
                    }
                }
            }
            row
        }));
    picked
        .into_par_iter()
        .filter_map(|(key, ci, cj, species, young, look)| {
            let nrm = finest_to_normal(face as u8, ci as u64, cj as u64);
            let surf = WGS84.surface_from_normal(nrm);
            let away = (surf - p0).length();
            if away > radius_m || species == QUAKING_ASPEN && clone_rank(look[3]) >= clone_keep(away - ANCHOR_REACH_M) {
                return None;
            }
            let (lat, lon) = stw_planet_shape::ellipsoid::geodetic_from_normal(nrm);
            let (la, lo) = (lat.to_degrees(), lon.to_degrees());
            let h = ground.height(la, lo);
            if !h.is_finite() {
                return None; // water
            }
            // Height above sea level: the ground's is ellipsoidal, about 16 m lower here.
            let sea_m = h as f32 + 16.0;
            let roll = ((look[2] ^ look[0].rotate_left(9)).wrapping_mul(0x9e37_79b9) >> 8) % 1000;
            let species = match species {
                // Which of the two cottonwoods.
                FREMONT_COTTONWOOD | NARROWLEAF_COTTONWOOD if roll < narrowleaf_per_mille(sea_m as i32) => NARROWLEAF_COTTONWOOD,
                FREMONT_COTTONWOOD | NARROWLEAF_COTTONWOOD => FREMONT_COTTONWOOD,
                // Peachleaf willow ends at 1,710 m in Utah (FEIS, salamy); thinning out over 120 m.
                PEACHLEAF_WILLOW if sea_m > 1_590.0 + 0.12 * roll as f32 => COYOTE_WILLOW,
                s => s,
            };
            if species >= QUAKING_ASPEN {
                // Mountain species root in soil, not on faces. 1e-4 degree: 11.1 m, 8.4 m east.
                let (n, e) = ((ground.height(la + 1e-4, lo) - h) / 11.1, (ground.height(la, lo + 1e-4) - h) / 8.4);
                if n * n + e * e > MAX_TILT * MAX_TILT {
                    return None;
                }
            }
            let sp = &SPECIES[species as usize];
            let u = stw_procgen_core::rand01(look[1]);
            // One riparian tree in four is a younger cohort.
            let (h0, h1) = young.unwrap_or(sp.height_m);
            let cohort = if young.is_none() && sp.stem_spread == 0.0 && look[0] >> 30 == 0 { 0.62 } else { 1.0 };
            let height_m = (h0 + (h1 - h0) * u) * cohort;
            Some(Tree { key, base: surf + nrm * h, species, height_m, look })
        })
        .collect()
}
