//! Aspen groves as one canopy (proposed ADR 0189). A clone's stems are decided once, from the
//! planet's lattice: near ones are drawn as trees ([`crate::pass`]), farther ones as the crowns
//! and trunks of a canopy layer that the stand shader traces per pixel (trees-conifer's tree
//! map, `spires.slang`). Both read [`block`], so a stem has one place, height and clone at every
//! distance.
//!
//! Stand data: stems, heights and their patchiness are `stw_ecology::stand` (Utah FIA plots, 619
//! stems per ha of 7 m and more at cover 0.62); crown radius 0.349 h^0.69 (FVS Utah, 8,746
//! Wasatch aspens) and crown ratio are docs/research/crown-allometry.md.

use std::sync::{Arc, OnceLock};

use rayon::prelude::*;
use stw_ecology::stand::{self, Site};
use stw_ecology::{CommunityField, CommunityState, clones, communities};
use stw_planet_shape::cube::{CellKey, cell_metrics, finest_to_normal};
use stw_planet_shape::ellipsoid::geodetic_from_normal;
use stw_procgen_core::{LayerSeed, ObjectKey, layer_id};

use crate::pass::dead_stem;
use crate::place::{ASPEN_COVER, ASPEN_H_M, EDGE_M, Ground, MAX_TILT, PLACEMENT_VERSION, TREE_LEVEL, TREE_STREAM, WORLD_SEED, YOUNG_M, aspen_variant};
use crate::species::community_species;

/// `STW_GROVE=1`: groves beyond [`HAND_M`] are the traced canopy, not trees.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| clones::groves_on() && std::env::var("STW_GROVE").is_ok_and(|v| v == "1"))
}

/// A stem is a tree inside the second distance (m) and canopy past the first; between them each
/// stem changes over at its own distance.
pub const HAND_M: [f64; 2] = [210.0, 140.0];
/// Site cells (level 21) per side of a block of stands: a level 16 cell.
pub const BLOCK: u32 = 32;
/// Height of the stems within [`DOME_M`] of open ground, over the clone's (suckers feed the rim,
/// so a clone is tallest in its middle). Both are estimates from photos.
const RIM_HEIGHT: f32 = 0.74;
const DOME_M: f64 = 9.0;

/// One stem of a grove.
#[derive(Clone, Copy, Debug)]
pub struct Stem {
    pub key: ObjectKey,
    /// Finest cube units.
    pub i: u32,
    pub j: u32,
    pub height_m: f32,
    /// Low crown: at the grove's edge, or young.
    pub open: bool,
    /// Appearance words; the last carries the clone's low 16 trait bits.
    pub look: [u32; 4],
}

/// Which communities are aspen groves, by id.
fn aspen_ids() -> &'static [bool] {
    static IDS: OnceLock<Vec<bool>> = OnceLock::new();
    IDS.get_or_init(|| communities().iter().map(|c| community_species(&c.name).is_some_and(|m| m[0].0 == crate::species::QUAKING_ASPEN)).collect())
}

/// Traits of the grove at a point; `None` in glades, on rock and in other communities.
pub fn grove_at(field: &CommunityField, face: u32, i: u32, j: u32, ground: &dyn Ground) -> Option<u32> {
    let aspen = |id: u16| aspen_ids().get(id as usize).is_some_and(|a| *a);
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
}

/// The stems of block (bi, bj), a pure function of the lattice and the data.
pub fn block(field: &CommunityField, face: u32, bi: u32, bj: u32, ground: &dyn Ground) -> Vec<Stem> {
    let aspen = |id: u16| aspen_ids().get(id as usize).is_some_and(|a| *a);
    let (i0, j0) = (bi * BLOCK, bj * BLOCK);
    // A stem blends the leaves next to it, so look one leaf past the border.
    let any = (j0.saturating_sub(1)..=j0 + BLOCK).any(|j| (i0.saturating_sub(1)..=i0 + BLOCK).any(|i| {
        let st = CommunityState::from_word(field.stored_state(21, face, i, j));
        aspen(st.ids[0]) || aspen(st.ids[1])
    }));
    if !any {
        return Vec::new();
    }
    let eco = layer_id("ecology").unwrap();
    let pls = LayerSeed::placement(WORLD_SEED, eco, PLACEMENT_VERSION);
    let look_seed = LayerSeed::new(WORLD_SEED, crate::LAYER_ID, crate::GENERATOR_VERSION, 5);
    let stand_seed = pls.seed4(&[eco as u32, 0, 0, 0, 0], TREE_STREAM + 17)[0];
    let edge_m = cell_metrics(CellKey::new(face as u8, 16, bi, bj)).0 / 64.0; // of a stem cell
    let steps = |m: f64| (m / edge_m * 1024.0) as u32;
    let near_open = |i: u32, j: u32, d: u32| {
        [(d, 0), (0, d)].iter().any(|&(a, b)| {
            grove_at(field, face, i.saturating_add(a), j.saturating_add(b), ground).is_none() || grove_at(field, face, i.saturating_sub(a), j.saturating_sub(b), ground).is_none()
        })
    };
    // Area of a site cell from its level 17 root, never from the camera's cell.
    let area = |si: u32, sj: u32| {
        let (x, y, _) = cell_metrics(CellKey::new(face as u8, 17, si >> 4, sj >> 4));
        (x * y / 256.0) as f32
    };
    let dome = steps(DOME_M);
    let site = |si: u32, sj: u32| {
        let (i, j) = ((si << 11) + 1024, (sj << 11) + 1024);
        let Some(traits) = grove_at(field, face, i, j, ground) else { return Site::default() };
        let mut height_m = ASPEN_H_M.0 + (ASPEN_H_M.1 - ASPEN_H_M.0) * (traits >> 16 & 255) as f32 / 255.0;
        if near_open(i, j, dome) {
            height_m *= RIM_HEIGHT;
        }
        Site { stems_q8: stand::stems_for_cover(ASPEN_COVER as f32, height_m, area(si, sj)), prefer_q8: 0, height_m }
    };
    let reach = steps(EDGE_M);
    stand::stems(&stand::ASPEN, stand_seed, face, [i0 * 2, j0 * 2], [2 * BLOCK as usize; 2], edge_m as f32, &site)
        .into_iter()
        .filter_map(|s| {
            let (i, j) = (s.ci << 10 | (s.jit[0] as u32) << 2, s.cj << 10 | (s.jit[1] as u32) << 2);
            let traits = grove_at(field, face, i, j, ground)?;
            let open = s.height_m < YOUNG_M || near_open(i, j, reach);
            // Index 4: the candidates of this cell are 0 to 3.
            let key = ObjectKey { cell: stw_procgen_core::CellKey { face: face as u8, level: TREE_LEVEL, i: s.ci, j: s.cj }, layer: eco, index: 4 };
            let mut look = look_seed.seed4(&key.words(), 0);
            look[3] = look[3] & !0xffff | traits & 0xffff;
            look[0] = aspen_variant(look[0], open);
            Some(Stem { key, i, j, height_m: s.height_m, open, look })
        })
        .collect()
}

/// Ground height under a stem that can root there: soil on ground up to 40 degrees, dry land.
pub fn rooted(ground: &dyn Ground, face: u8, i: u32, j: u32) -> Option<f64> {
    let (lat, lon) = geodetic_from_normal(finest_to_normal(face, i as u64, j as u64));
    let (la, lo) = (lat.to_degrees(), lon.to_degrees());
    let h = ground.height(la, lo);
    // 1e-4 degree: 11.1 m north, 8.4 m east.
    let (n, e) = ((ground.height(la + 1e-4, lo) - h) / 11.1, (ground.height(la, lo + 1e-4) - h) / 8.4);
    (h.is_finite() && n * n + e * e <= MAX_TILT * MAX_TILT).then_some(h)
}

/// Crown radius of a stem (m), the near mesh's mean at its drawn width (pass.rs `broad`).
pub fn crown_radius(h: f32) -> f32 {
    0.141 * h * (2.407 * h.powf(-0.31)).clamp(0.9, 1.4)
}

/// The canopy's tree in one level 21 cell: the tallest stem there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellTree {
    pub ci: u32,
    pub cj: u32,
    /// Position within the cell, 1 / 256 of it.
    pub jit: [u8; 2],
    pub height_m: f32,
    pub radius_m: f32,
    pub ground: f32,
    /// 0 alive, 1 dead, 2 alive with a low crown.
    pub kind: u8,
    /// Handover hash and variant bits.
    pub fade: u8,
    pub hash: u32,
}

/// (face, i0, j0, n): the canopy of the level 21 cells `[i0, i0 + n) x [j0, j0 + n)`.
pub type GroveFn = Arc<dyn Fn(u8, u32, u32, usize) -> Vec<CellTree> + Send + Sync>;

pub fn cells(field: &CommunityField, face: u8, i0: u32, j0: u32, n: usize, ground: &dyn Ground) -> Vec<CellTree> {
    let (i1, j1) = (i0 + n as u32, j0 + n as u32);
    let (b0, b1) = ([i0 / BLOCK, j0 / BLOCK], [(i1 - 1) / BLOCK, (j1 - 1) / BLOCK]);
    let w = b1[0] - b0[0] + 1;
    (0..w * (b1[1] - b0[1] + 1))
        .into_par_iter()
        .flat_map_iter(|b| {
            let mut stems: Vec<(Stem, f32)> = block(field, face as u32, b0[0] + b % w, b0[1] + b / w, ground)
                .into_iter()
                .filter(|s| (i0..i1).contains(&(s.i >> 11)) && (j0..j1).contains(&(s.j >> 11)))
                .filter_map(|s| rooted(ground, face, s.i, s.j).map(|h| (s, h as f32)))
                .collect();
            stems.sort_by(|(a, _), (b, _)| (a.j >> 11, a.i >> 11).cmp(&(b.j >> 11, b.i >> 11)).then(dead_stem(a.look[3], 1.0).cmp(&dead_stem(b.look[3], 1.0))).then(b.height_m.total_cmp(&a.height_m)).then(a.key.cmp(&b.key)));
            let mut out: Vec<CellTree> = Vec::new();
            let mut extra = 0.0;
            for (s, h) in stems {
                let (ci, cj) = (s.i >> 11, s.j >> 11);
                let r = crown_radius(s.height_m);
                let dead = dead_stem(s.look[3], 1.0);
                if let Some(t) = out.last_mut().filter(|t| (t.ci, t.cj) == (ci, cj)) {
                    // The shorter stems of the cell stand mostly under this crown; what shows of
                    // them beside it (about 0.6) widens it, up to a quarter.
                    if !dead && t.kind != 1 {
                        extra += 0.6 * r * r;
                        t.radius_m = crown_radius(t.height_m) * (1.0 + extra / crown_radius(t.height_m).powi(2)).sqrt().min(1.25);
                    }
                    continue;
                }
                extra = 0.0;
                out.push(CellTree {
                    ci,
                    cj,
                    jit: [(s.i >> 3) as u8, (s.j >> 3) as u8],
                    height_m: s.height_m,
                    radius_m: r,
                    ground: h,
                    kind: if dead { 1 } else { 2 * s.open as u8 },
                    fade: (s.look[3] >> 24) as u8,
                    hash: s.look[1],
                });
            }
            out
        })
        .collect()
}
