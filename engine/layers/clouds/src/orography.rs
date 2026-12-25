//! Ridge forcing of cumulus (ADR 0098): the first thermals of the afternoon rise over heated crests, so
//! the coverage field of the convective low layer is raised by the terrain's height over its
//! surroundings. `$STW_DATA/derived/clouds/orography.f16` (pipeline/clouds/orography.py) holds that
//! height in km on a plane tangent at 40.7 N, 111.5 W, 1 km per texel. Without the file there is no
//! forcing.

use glam::DVec3;

use crate::snapshot::f16_to_f32;

pub const N: usize = 1024;
pub const STEP_M: f64 = 1000.0;
/// Coverage excess (noise units) per km of height over the surroundings, at full convection.
pub const RIDGE_GAIN: f64 = 0.4;
const LAT0_DEG: f64 = 40.7;
const LON0_DEG: f64 = -111.5;

/// The map as raw f16 texels, row 0 south, column 0 west.
#[derive(Clone, Debug, PartialEq)]
pub struct Orography(pub Vec<u8>);

impl Orography {
    /// `None`, with a line that says why, when the map is missing or has the wrong size: such a
    /// machine shows other clouds over the ridges than one that has it.
    pub fn load() -> Option<Orography> {
        let root = std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into());
        let path = std::path::Path::new(&root).join("derived/clouds/orography.f16");
        let why = match std::fs::read(&path) {
            Ok(b) if b.len() == N * N * 2 => return Some(Orography(b)),
            Ok(b) => format!("{} bytes instead of {}", b.len(), N * N * 2),
            Err(e) => e.to_string(),
        };
        eprintln!("clouds: no ridge forcing, so clouds over the mountains differ from a machine that has it: {}: {why} (pipeline/clouds/orography.py)", path.display());
        None
    }

    /// Height over the surroundings (km) below an ECEF position (cloud_field.slang `cl_ridge`).
    pub fn at(&self, pos: DVec3) -> f64 {
        let (e, n) = crate::density::east_north(LAT0_DEG.to_radians(), LON0_DEG.to_radians());
        if pos.dot(e.cross(n)) <= 0.0 {
            return 0.0;
        }
        let origin = stw_planet_shape::ellipsoid::WGS84.geodetic_to_ecef(LAT0_DEG.to_radians(), LON0_DEG.to_radians(), 0.0);
        let at = |v: f64| (v / STEP_M + 0.5 * N as f64 - 0.5).clamp(0.0, (N - 1) as f64 - 1e-6);
        let (x, y) = (at(pos.dot(e)), at((pos - origin).dot(n)));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f64, y - j as f64);
        let t = |i: usize, j: usize| {
            let k = 2 * (j * N + i);
            f64::from(f16_to_f32(u16::from_le_bytes([self.0[k], self.0[k + 1]])))
        };
        let row = |j: usize| t(i, j) + (t(i + 1, j) - t(i, j)) * fx;
        row(j) + (row(j + 1) - row(j)) * fy
    }
}
