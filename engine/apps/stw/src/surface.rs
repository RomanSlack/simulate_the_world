//! The terrain distance query the flight camera needs (speed model `v = k d`, near
//! plane), outside the terrain crate. Cluster selection itself runs on the GPU
//! (terrain-0003, `TerrainGpu::prepare_gpu`, see engine.rs).

use std::sync::Arc;

use glam::DVec3;
use stw_flight_camera::{DistanceSource, SurfaceQuery};
use stw_terrain::Terrain;

/// Distance from a point to the terrain, for the flight camera: ellipsoidal height of
/// the point minus terrain's `height_at` at the same latitude and longitude. A vertical
/// height, so not 1-Lipschitz at cliffs (flight-camera spec, contract request 3).
pub struct TerrainSurface(pub Arc<Terrain>);

/// Vertex level of the query: 32, the finest level the GPU selection draws (level-29
/// clusters of 8 x 8 cells of about 2.4 mm), so the distance is to the surface that is
/// on screen next to the camera. render-core-0009 used level 20 (cells of about 10 m):
/// on the Twin Peaks summit that interpolant lies below the drawn lidar rock, so a
/// camera "0.6 m above the ground" was inside the hill and looked out through the far
/// slopes (render-core-0010).
pub const SURFACE_LEVEL: u8 = 32;

impl SurfaceQuery for TerrainSurface {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(p);
        let ground = self.0.height_at(lat.to_degrees(), lon.to_degrees(), SURFACE_LEVEL).0;
        Some((h - ground, DistanceSource::Terrain))
    }
}

/// Puts every tree of a placement on the ground terrain draws. The tree map knows a 4 m grid of
/// ground, enough to choose a place; a stem between its nodes would float or drown on rock.
pub fn stand(x: &mut stw_trees_broadleaf::pass::ExtraTrees, terrain: Arc<Terrain>) {
    let place = x.place.clone();
    x.place = Arc::new(move |lat, lon, r| {
        let mut trees = place(lat, lon, r);
        for t in &mut trees {
            let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(t.base);
            t.base = stw_planet_shape::geodetic_to_ecef(la, lo, terrain.height_at(la.to_degrees(), lo.to_degrees(), stw_terrain::STAND_LEVEL).0);
        }
        trees
    });
}
