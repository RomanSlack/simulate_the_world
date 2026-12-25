//! Feeds `stw-ground-litter` with the trees the broadleaf pass has placed (its own species and
//! the near conifers). On by default (`STW_LITTER=0` turns it off); needs trees and grass.

use std::sync::{Arc, OnceLock};

use glam::{DVec2, DVec3};
use stw_core_coords::CameraState;
use stw_ground_litter::{Ground, Litter, LitterFrame, Plant, shed_of};
use stw_planet_shape::{cube::{finest_to_normal, normal_to_key}, ecef_to_geodetic, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::Terrain;
use stw_trees_broadleaf::TreesBroadleaf;
use stw_water_rivers::Rivers;

/// Plants are gathered again when the camera has moved this many finest units (36 m).
const GATHER: u32 = 14;
/// Half the field's window plus the longest litter throw plus one gather step (m).
const RADIUS_M: f64 = 380.0;

pub struct GroundLitter {
    litter: Litter,
    land: Arc<Land>,
    plants: Arc<Vec<Plant>>,
    generation: u64,
    /// Gather cell, and how many trees stood there when it was read.
    at: Option<(u8, u32, u32, usize)>,
}

struct Land {
    terrain: Arc<Terrain>,
    lakes: Option<crate::alpine::LakeLevelFn>,
    rivers: OnceLock<Arc<Rivers>>,
}

impl Ground for Land {
    fn height(&self, face: u8, i: u64, j: u64) -> Option<f64> {
        Some(self.terrain.height_at_key(face, i, j, DVec2::ZERO, 26).0)
    }

    fn wet(&self, face: u8, i: u64, j: u64, h: f64) -> bool {
        let (lat, lon) = geodetic_from_normal(finest_to_normal(face, i, j));
        self.lakes.as_ref().is_some_and(|level| level(lat.to_degrees(), lon.to_degrees()).is_some_and(|w| h < w))
            || self.rivers.get().is_some_and(|r| r.distance_to_water_m(geodetic_to_ecef(lat, lon, h), 1.0) < 0.0)
    }
}

impl GroundLitter {
    /// `wood`: also lay logs, stumps and branches (without the deadwood layer).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, terrain: Arc<Terrain>, lakes: Option<crate::alpine::LakeLevelFn>, wood: bool) -> Self {
        let land = Arc::new(Land { terrain, lakes, rivers: OnceLock::new() });
        Self { litter: Litter::new(gpu, graph, land.clone(), wood), land, plants: Arc::default(), generation: 0, at: None }
    }

    pub fn set_deterministic(&self, on: bool) {
        self.litter.set_deterministic(on);
    }

    /// Nothing lies in their wetted channel. Before the first frame.
    pub fn set_rivers(&self, r: Arc<Rivers>) {
        let _ = self.land.rivers.set(r);
    }

    pub fn bindings(&self) -> (wgpu::TextureView, wgpu::Buffer) {
        (self.litter.field_view(), self.litter.view_buffer())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_frame(&mut self, gpu: &GpuContext, trees: &TreesBroadleaf, cam: &CameraState, sun: DVec3, sun_w: [f32; 3], sky_w: [f32; 3], day_of_year: u32, snow_m: f32) {
        let key = |p: DVec3| {
            let (lat, lon, _) = ecef_to_geodetic(p);
            normal_to_key(normal_from_geodetic(lat, lon), 32).0
        };
        let c = key(cam.pos);
        let at = Some((c.face, c.i >> GATHER, c.j >> GATHER, trees.stats().placed));
        if self.at != at {
            self.at = at;
            self.generation += 1;
            let near = trees.near_plants(cam.pos, RADIUS_M).into_iter().filter_map(|(p, species, crown, stem)| {
                let broad = &stw_trees_broadleaf::species::SPECIES;
                // past the conifers comes the snag, which sheds nothing
                let symbol = broad.get(species).map(|s| s.symbol).or_else(|| stw_trees_conifer_stand::near::CONIFERS.get(species - broad.len()).map(|s| s.symbol))?;
                let k = key(p);
                let units = |m: f32| (m * 458.0).round() as u32;
                Some(Plant { i: k.i, j: k.j, crown_r: units(crown), stem_r: units(stem), shed: shed_of(symbol)? }).filter(|_| k.face == c.face)
            });
            self.plants = Arc::new(near.collect());
        }
        self.litter.set_frame(gpu, &LitterFrame { cam, sun, sun_w, sky_w, day_of_year, leaf_off: stw_trees_broadleaf::pass::leaf_off(day_of_year), snow_m, plants: &self.plants, plants_gen: self.generation });
    }
}
