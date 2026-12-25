//! Feeds `stw-ground-litter` with the trees the broadleaf pass has placed (its own species and
//! the near conifers). On by default (`STW_LITTER=0` turns it off); needs trees and grass.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use stw_core_coords::CameraState;
use stw_ground_litter::{Litter, LitterFrame, Plant, shed_of};
use stw_planet_shape::{cube::normal_to_key, ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext};
use stw_shrubs::near::NearShrubs;
use stw_terrain::Terrain;
use stw_trees_broadleaf::TreesBroadleaf;

/// Plants are gathered again when the camera has moved this many finest units (36 m).
const GATHER: u32 = 14;
/// Half the field's window plus the longest litter throw plus one gather step (m).
const RADIUS_M: f64 = 380.0;

pub struct GroundLitter {
    litter: Litter,
    plants: Arc<Vec<Plant>>,
    generation: u64,
    /// Gather cell, and how many trees stood there when it was read.
    at: Option<(u8, u32, u32, usize, [i64; 3])>,
}

impl GroundLitter {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, terrain: Arc<Terrain>) -> Self {
        let ground = move |face: u8, i: u64, j: u64| Some(terrain.height_at_key(face, i, j, DVec2::ZERO, 26).0);
        Self { litter: Litter::new(gpu, graph, Arc::new(ground)), plants: Arc::default(), generation: 0, at: None }
    }

    pub fn bindings(&self) -> (wgpu::TextureView, wgpu::Buffer) {
        (self.litter.field_view(), self.litter.view_buffer())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_frame(&mut self, gpu: &GpuContext, trees: &TreesBroadleaf, oaks: Option<&NearShrubs>, cam: &CameraState, sun: DVec3, sun_w: [f32; 3], sky_w: [f32; 3], day_of_year: u32, snow_m: f32) {
        let key = |p: DVec3| {
            let (lat, lon, _) = ecef_to_geodetic(p);
            normal_to_key(normal_from_geodetic(lat, lon), 32).0
        };
        let c = key(cam.pos);
        let at = Some((c.face, c.i >> GATHER, c.j >> GATHER, trees.stats().placed, oaks.map_or([0; 3], |o| o.centre().to_array().map(|x| x as i64))));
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
            // The brush sheds oak leaves (its lattice does not say which crown is a maple), as far as
            // its crowns shade the sun map: beyond, the shrub layer shades its own floor.
            let brush = oaks.into_iter().flat_map(NearShrubs::oaks).filter(|(p, _)| p.distance(cam.pos) < 50.0).filter_map(|(p, crown)| {
                let k = key(p);
                Some(Plant { i: k.i, j: k.j, crown_r: (crown * 458.0).round() as u32, stem_r: 20, shed: shed_of("QUGA")? }).filter(|_| k.face == c.face)
            });
            self.plants = Arc::new(near.chain(brush).collect());
        }
        self.litter.set_frame(gpu, &LitterFrame { cam, sun, sun_w, sky_w, day_of_year, leaf_off: stw_trees_broadleaf::pass::leaf_off(day_of_year), snow_m, plants: &self.plants, plants_gen: self.generation });
    }
}
