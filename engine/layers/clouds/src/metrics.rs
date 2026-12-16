//! Measurements shared by tests and examples: `clouds.cover_vs_source` per 0.25 deg cell and
//! mean extinction over a volume (zero-mean band-limiting).

use glam::DVec3;
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

use crate::density::{CloudParams, column_cover, density_at};
use crate::noise::CloudNoise;
use crate::snapshot::{GRID_DEG, NLON, Snapshot};

/// Generated column cloud fraction of layer `l` over snapshot cell (i, j) (node at its centre,
/// cell = node +- 0.125 deg), sampled every ~`spacing_m` at footprint `spacing_m`.
/// Returns (mean coverage probability, fraction of samples with probability >= 0.5).
pub fn cell_cover(
    s: &Snapshot,
    noise: &CloudNoise,
    l: usize,
    i: usize,
    j: usize,
    spacing_m: f64,
) -> (f64, f64) {
    let lat_c = 90.0 - GRID_DEG * i as f64;
    let lon_c = GRID_DEG * (j % NLON) as f64;
    let deg_m = 111_195.0; // metres per degree of latitude (sphere), sampling density only
    let n_lat = ((GRID_DEG * deg_m / spacing_m).round() as usize).max(1);
    let mut sum_w = 0.0;
    let mut sum_p = 0.0;
    let mut sum_b = 0.0;
    for a in 0..n_lat {
        let lat = (lat_c - GRID_DEG / 2.0 + GRID_DEG * (a as f64 + 0.5) / n_lat as f64).clamp(-90.0, 90.0);
        let cl = lat.to_radians().cos();
        // At least 4 samples per row: near the poles a cell is narrower than the spacing,
        // and a single central sample would miss the cell's longitude extent (the cell mean
        // of the bilinear interpolant that calibration inverts).
        let n_lon = ((GRID_DEG * deg_m * cl / spacing_m).round() as usize).max(4);
        for b in 0..n_lon {
            let lon = lon_c - GRID_DEG / 2.0 + GRID_DEG * (b as f64 + 0.5) / n_lon as f64;
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            let pos = geodetic_to_ecef(la, lo, 0.0);
            let col = s.column(lat, lon);
            let p = column_cover(pos, l, &col, 0.0, spacing_m, la, lo, noise);
            let w = cl / n_lon as f64;
            sum_w += w;
            sum_p += w * p;
            if p >= 0.5 {
                sum_b += w;
            }
        }
    }
    (sum_p / sum_w, sum_b / sum_w)
}

/// Mean extinction over a lat/lon box and height range, on fixed random points (the same
/// points for every footprint, so differences between footprints are not sampling noise of
/// the point set). `points` are (lat_deg, lon_deg, h) triples.
pub fn mean_extinction(
    s: &Snapshot,
    noise: &CloudNoise,
    p: &CloudParams,
    points: &[(f64, f64, f64)],
    footprint_m: f64,
) -> f64 {
    let mut sum = 0.0;
    for &(lat, lon, h) in points {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let pos: DVec3 = geodetic_to_ecef(la, lo, h);
        let col = s.column(lat, lon);
        sum += density_at(pos, la, lo, h, &col, 0.0, footprint_m, p, noise).sigma_t_per_m as f64;
    }
    sum / points.len() as f64
}
