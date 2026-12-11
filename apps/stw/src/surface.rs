//! The terrain distance query the flight camera needs (speed model `v = k d`, near
//! plane), outside the terrain crate. Cluster selection itself runs on the GPU
//! (terrain-0003, `TerrainGpu::prepare_gpu`, see engine.rs).

use std::sync::Arc;

use glam::DVec3;
use stw_flight_camera::{DistanceSource, SurfaceQuery};
use stw_terrain::Terrain;

/// Distance from a point to the terrain, for the flight camera: ellipsoidal height of
/// the point minus terrain's `height_at` at the same latitude and longitude (vertex
/// level 20, about 10 m cells). A vertical height, so not 1-Lipschitz at cliffs
/// (flight-camera spec); good enough for the speed model and the near plane at M2.
pub struct TerrainSurface(pub Arc<Terrain>);

pub const SURFACE_LEVEL: u8 = 20;

impl SurfaceQuery for TerrainSurface {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(p);
        let ground = self.0.height_at(lat.to_degrees(), lon.to_degrees(), SURFACE_LEVEL).0;
        Some((h - ground, DistanceSource::Terrain))
    }
}
