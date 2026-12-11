//! The cloud density function `sigma_t(p, t)` (spec Decision 2), f64 CPU reference, and the
//! packing of its inputs for the Slang implementation (`shaders/clouds.slang`).
//!
//! Per layer L in {low, mid, high} with snapshot column (cover f, base z0, top z1, in-cloud
//! water path W, ice fraction phi, wind (u, v)), at ellipsoidal height h:
//!
//! ```text
//! hn       = (h - z0) / (z1 - z0)                    (outside [0, 1]: no contribution)
//! c(hn)    = smoothstep(0, 0.1, hn) (1 - smoothstep(0.5, 1, hn))   coverage profile: flat base,
//!            domed top (a cloudy column holds cloud at height hn with probability c)
//! p        = coverage(L, x_cov - d, f c(hn), footprint)          see noise.rs: P(cloudy) = f c
//! tau_L    = 1.5 W (1 - phi) / (rho_w r_liq) + 1.5 W phi / (rho_ice r_ice)     (Stephens 1978)
//! sigma_L  = tau_L / ((z1 - z0) C),  C = integral of c = 0.7
//! m        = 1 + sum_j w_j a_j n_j(x - d)                         erosion, mean 1, always > 0
//! sigma_t  = sum_L sigma_L p m
//! ```
//!
//! where x is the ECEF position, x_cov = R_COV x / |x| its column point on a fixed sphere (so
//! coverage is 2D per column, the S9 fix), d = (t - t_snapshot) (u e + v n) the advection by the
//! layer wind (e, n: local east and north), and r_liq = lerp(ocean, land, land fraction).
//! Expected values: over cloudy columns the mean optical depth of layer L is exactly tau_L
//! (E[p] = f c and E[m] = 1), and the column cloud fraction is exactly f; both hold at every
//! footprint.

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;

use crate::noise::CloudNoise;
use crate::snapshot::{CloudColumn, N_LAYERS, Snapshot};

/// Radius of the sphere the coverage noise is sampled on (any fixed value; only the direction
/// of the position matters).
pub const R_COV: f64 = 6_371_000.0;
pub const PROFILE_BASE: f64 = 0.1;
pub const PROFILE_TOP: f64 = 0.5;
/// Integral of the coverage profile over [0, 1]: (1 + PROFILE_TOP - PROFILE_BASE) / 2.
pub const PROFILE_INTEGRAL: f64 = 0.7;
pub const RHO_WATER: f64 = 1000.0;
pub const RHO_ICE: f64 = 917.0;

/// Versioned density parameters (spec Outputs). A change is a world change.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudParams {
    pub version: u32,
    /// Snapshot id, e.g. "era5-2012-06-25T18".
    pub snapshot: String,
    /// Liquid droplet effective radius, land and ocean (Han, Rossow and Lacis 1994).
    pub r_eff_liquid_um: [f32; 2],
    /// Ice effective radius. Provisional 30 um (typical cirrus effective radii 20 to 40 um;
    /// to be replaced by a temperature-dependent value with the slab tests, clouds-0008).
    pub r_eff_ice_um: f32,
    pub ice_g: f32,
    /// Multiple-scattering parameters, fitted in clouds-0008 (S9: the octave model is to be
    /// replaced; kept for the contract until then).
    pub ms_octaves: [f32; 3],
    pub ms_octave_count: u32,
    /// Tiling period of the noise volume for the coarsest coverage and erosion octaves (m);
    /// informational, the octave tables live in `noise.rs`.
    pub noise_periods_m: [f32; 4],
}

impl Default for CloudParams {
    fn default() -> Self {
        CloudParams {
            version: 1,
            snapshot: String::new(),
            r_eff_liquid_um: [8.5, 11.8],
            r_eff_ice_um: 30.0,
            ice_g: 0.75,
            ms_octaves: [0.5, 0.5, 0.5],
            ms_octave_count: 3,
            noise_periods_m: [128_000.0, 16_000.0, 12_800.0, 3_200.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CloudSample {
    pub sigma_t_per_m: f32,
    pub ice_fraction: f32,
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Coverage profile c(hn) (fraction of cloudy columns holding cloud at normalized height hn).
pub fn profile(hn: f64) -> f64 {
    if !(0.0..=1.0).contains(&hn) {
        return 0.0;
    }
    smoothstep(0.0, PROFILE_BASE, hn) * (1.0 - smoothstep(PROFILE_TOP, 1.0, hn))
}

/// Layer optical depth of a fully cloudy column.
pub fn layer_tau(l: &crate::snapshot::LayerColumn, land: f64, p: &CloudParams) -> f64 {
    let r_liq = (p.r_eff_liquid_um[1] as f64
        + (p.r_eff_liquid_um[0] as f64 - p.r_eff_liquid_um[1] as f64) * land)
        * 1e-6;
    let r_ice = p.r_eff_ice_um as f64 * 1e-6;
    let w = l.water_path_g_m2 * 1e-3;
    1.5 * w * ((1.0 - l.ice_fraction) / (RHO_WATER * r_liq) + l.ice_fraction / (RHO_ICE * r_ice))
}

/// Snapshot columns at a point (spec `cloud_column`).
pub fn cloud_column(pos: DVec3, s: &Snapshot) -> CloudColumn {
    let (lat, lon, _) = WGS84.ecef_to_geodetic(pos);
    s.column(lat.to_degrees(), lon.to_degrees())
}

/// East and north unit vectors at geodetic (lat, lon) radians.
pub fn east_north(lat: f64, lon: f64) -> (DVec3, DVec3) {
    let (sl, cl) = lat.sin_cos();
    let (so, co) = lon.sin_cos();
    (
        DVec3::new(-so, co, 0.0),
        DVec3::new(-sl * co, -sl * so, cl),
    )
}

/// Reference density (f64 positions). `dt_s` = sim time minus the snapshot's valid time,
/// seconds (callers form it from integer `SimTime` ticks).
pub fn cloud_density(
    pos: DVec3,
    dt_s: f64,
    footprint_m: f64,
    p: &CloudParams,
    s: &Snapshot,
    noise: &CloudNoise,
) -> CloudSample {
    let (lat, lon, h) = WGS84.ecef_to_geodetic(pos);
    let col = s.column(lat.to_degrees(), lon.to_degrees());
    density_at(pos, lat, lon, h, &col, dt_s, footprint_m, p, noise)
}

/// Density given the geodetic position and column (shared by `cloud_density` and callers that
/// evaluate many heights of one column).
#[allow(clippy::too_many_arguments)]
pub fn density_at(
    pos: DVec3,
    lat: f64,
    lon: f64,
    h: f64,
    col: &CloudColumn,
    dt_s: f64,
    footprint_m: f64,
    p: &CloudParams,
    noise: &CloudNoise,
) -> CloudSample {
    let (e, n) = east_north(lat, lon);
    let dir = pos / pos.length();
    let mut sigma = 0.0;
    let mut ice = 0.0;
    for l in 0..N_LAYERS {
        let c = &col.layers[l];
        if (c.cover <= 0.0 && c.cover_lod0 <= 0.0) || c.top_m <= c.base_m {
            continue;
        }
        let hn = (h - c.base_m) / (c.top_m - c.base_m);
        let prof = profile(hn);
        if prof <= 0.0 {
            continue;
        }
        let tau = layer_tau(c, col.land, p);
        if tau <= 0.0 {
            continue;
        }
        let sigma_l = tau / ((c.top_m - c.base_m) * PROFILE_INTEGRAL);
        let d = (e * c.wind_u + n * c.wind_v) * dt_s;
        let x_cov = dir * R_COV - d;
        let cov = noise.coverage(
            l,
            x_cov.to_array(),
            c.cover_lod0 * prof,
            c.cover * prof,
            c.noise_offset,
            footprint_m,
        );
        if cov <= 0.0 {
            continue;
        }
        let m = noise.erosion(l, (pos - d).to_array(), footprint_m);
        let v = sigma_l * cov * m;
        sigma += v;
        ice += v * c.ice_fraction;
    }
    CloudSample {
        sigma_t_per_m: sigma as f32,
        ice_fraction: if sigma > 0.0 { (ice / sigma) as f32 } else { 0.0 },
    }
}

/// Column cloud fraction of layer `l` at a point (coverage at the profile core, c = 1): the
/// quantity `clouds.cover_vs_source` aggregates.
#[allow(clippy::too_many_arguments)]
pub fn column_cover(
    pos: DVec3,
    l: usize,
    col: &CloudColumn,
    dt_s: f64,
    footprint_m: f64,
    lat: f64,
    lon: f64,
    noise: &CloudNoise,
) -> f64 {
    let c = &col.layers[l];
    let (e, n) = east_north(lat, lon);
    let d = (e * c.wind_u + n * c.wind_v) * dt_s;
    let x_cov = pos / pos.length() * R_COV - d;
    noise.coverage(
        l,
        x_cov.to_array(),
        c.cover_lod0,
        c.cover,
        c.noise_offset,
        footprint_m,
    )
}
