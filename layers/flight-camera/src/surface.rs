//! Nearest-surface distance query (spec "Inputs") and stand-in surfaces used
//! until `terrain` and the hero-object query exist.
//!
//! Contract asked of providers: return the distance from `p` to the nearest
//! surface, or a lower bound of it. Such a function is 1-Lipschitz (it changes
//! by at most |step| when the camera moves by |step|), which is what lets the
//! interactive camera guarantee d >= 10 um without a second query per frame.
//! A vertical "height above the heightfield" is NOT 1-Lipschitz at cliffs.

use crate::state::DistanceSource;
use crate::{Ecef, PlanetShape};
use glam::DVec3;
use std::sync::Arc;

pub trait SurfaceQuery {
    /// Metres, f64. `None` when nothing resident can answer; the camera then
    /// falls back to height above the planet's reference surface.
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)>;
}

/// Height above the planet's reference surface (the spec's fallback).
pub struct PlanetHeight(pub Arc<dyn PlanetShape>);

impl SurfaceQuery for PlanetHeight {
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)> {
        Some((self.0.height(p), DistanceSource::Ellipsoid))
    }
}

/// Stand-in terrain: the planet surface raised by a constant elevation
/// (e.g. 1,300 m for the Salt Lake Valley floor, 3,453 m for the Twin Peaks
/// summit). Exact distance for a sphere, so 1-Lipschitz.
pub struct FlatTerrain {
    pub planet: Arc<dyn PlanetShape>,
    pub elevation_m: f64,
}

impl SurfaceQuery for FlatTerrain {
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)> {
        Some((
            self.planet.height(p) - self.elevation_m,
            DistanceSource::Terrain,
        ))
    }
}

/// Stand-in for the Wasatch front: a vertical cliff along a north-south line.
/// East of the edge the ground is at `top_m`, west of it at `floor_m`. The
/// query is vertical height above that ground, like a coarse heightfield
/// lookup, so it steps by (top - floor) at the edge: the worst case for the
/// distance filter. It is not 1-Lipschitz across the cliff face (do not fly
/// into the face with it).
pub struct CliffProfile {
    pub planet: Arc<dyn PlanetShape>,
    /// ECEF of a point on the edge line, on the reference surface.
    pub edge: Ecef,
    /// Unit east vector at `edge`.
    pub east: DVec3,
    pub top_m: f64,
    pub floor_m: f64,
}

impl CliffProfile {
    /// The `stand-in/wasatch-cliff` surface: edge at 40.60 N 111.80 W, top
    /// 3,000 m, valley floor 1,300 m (a 1.7 km drop, inside the spec's
    /// "1.5 to 2 km within a few hundred metres", made vertical).
    pub fn wasatch(planet: Arc<dyn PlanetShape>) -> Self {
        use crate::dmath::DEG;
        let edge = planet.geodetic_to_ecef(40.60 * DEG, -111.80 * DEG, 0.0);
        let east = planet.enu_basis(edge).x_axis;
        CliffProfile {
            planet,
            edge,
            east,
            top_m: 3000.0,
            floor_m: 1300.0,
        }
    }

    /// Signed offset east of the edge line, metres.
    pub fn east_of_edge(&self, p: Ecef) -> f64 {
        (p - self.edge).dot(self.east)
    }
}

impl SurfaceQuery for CliffProfile {
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)> {
        let ground = if self.east_of_edge(p) >= 0.0 {
            self.top_m
        } else {
            self.floor_m
        };
        Some((self.planet.height(p) - ground, DistanceSource::Terrain))
    }
}

/// Resolve a named surface: `planet` (height above the reference surface),
/// `stand-in/flat:<elevation_m>`, or `stand-in/wasatch-cliff`.
pub fn by_name(name: &str, planet: Arc<dyn PlanetShape>) -> Option<Box<dyn SurfaceQuery>> {
    if name == "planet" {
        return Some(Box::new(PlanetHeight(planet)));
    }
    if name == "stand-in/wasatch-cliff" {
        return Some(Box::new(CliffProfile::wasatch(planet)));
    }
    let h = name.strip_prefix("stand-in/flat:")?.parse::<f64>().ok()?;
    Some(Box::new(FlatTerrain {
        planet,
        elevation_m: h,
    }))
}
