//! Feeds `stw-deadwood` with the trees the broadleaf pass has placed and the dead ones of the
//! conifers' map. On with `--trees`; `STW_DEADWOOD=0` leaves it out.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use stw_deadwood::{Deadwood, DeadwoodFrame, Kind, Stem, pass::Snag, place::REACH_M};
use stw_planet_shape::{cube::normal_to_key, ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::Terrain;
use stw_trees_broadleaf::{TreesBroadleaf, pass::TreeFrameInput};
use stw_trees_conifer_stand::{near::CONIFERS, shoots::Shoots};

/// Trees are gathered again when the camera has moved this many finest units (36 m).
const GATHER: u32 = 14;

pub struct DeadWood {
    pass: Deadwood,
    stems: Arc<Vec<Stem>>,
    generation: u64,
    at: Option<(u8, u32, u32, usize)>,
}

impl DeadWood {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, terrain: Arc<Terrain>) -> Self {
        let ground = move |face: u8, i: u64, j: u64| Some(terrain.elevation_at_key(face, i, j, DVec2::ZERO, 26));
        Self { pass: Deadwood::new(gpu, graph, Arc::new(ground)), stems: Arc::default(), generation: 0, at: None }
    }

    pub fn set_deterministic(&self, on: bool) {
        self.pass.set_deterministic(on);
    }

    /// After the trees' own `set_frame`.
    pub fn set_frame(&mut self, gpu: &GpuContext, trees: &TreesBroadleaf, frame: &TreeFrameInput) {
        let key = |p: DVec3| {
            let (lat, lon, _) = ecef_to_geodetic(p);
            normal_to_key(normal_from_geodetic(lat, lon), 32).0
        };
        let c = key(frame.camera_ecef);
        let at = Some((c.face, c.i >> GATHER, c.j >> GATHER, trees.stats().placed));
        if self.at != at {
            self.at = at;
            self.generation += 1;
            let broad = &stw_trees_broadleaf::species::SPECIES;
            let near = trees.near_plants(frame.camera_ecef, REACH_M + 100.0).into_iter().filter_map(|(p, species, crown, stem)| {
                let symbol = broad.get(species).map_or_else(|| CONIFERS.get(species - broad.len()).map_or("SNAG", |s| s.symbol), |s| s.symbol);
                let k = key(p);
                let units = |m: f32| (m * 458.0).round() as u32;
                Some(Stem { i: k.i, j: k.j, crown_r: units(crown), stem_r: units(stem), kind: Kind::of(symbol)? }).filter(|_| k.face == c.face)
            });
            self.stems = Arc::new(near.collect());
        }
        let (enu, snags) = trees
            .with_extra(|enu, list| {
                let dead = list.iter().filter_map(|t| Shoots::snag(t).map(|(variant, height_m)| Snag { rel: t.rel, height_m, variant, seed: t.seed }));
                (enu, dead.collect::<Vec<_>>())
            })
            .unwrap_or_default();
        let sun_proj = trees.sun_projection(frame.camera_ecef, frame.sun_dir);
        let near_proj = trees.near_projection(frame.camera_ecef, &frame.view_proj, frame.sun_dir);
        self.pass.set_frame(gpu, &DeadwoodFrame { trees: frame, sun_proj, near_proj, stems: &self.stems, stems_gen: self.generation, snag_enu: enu, snags: &snags });
    }
}
