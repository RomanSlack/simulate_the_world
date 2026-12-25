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
//!
//! **clouds-0012, fine footprints** (only with `CloudParams::fine_shapes`; weight w = octave_weight(1 km, footprint): 1 below 250 m,
//! 0 above 500 m): the stratiform value above is blended toward a shape model, sigma_t =
//! (1 - w k) strat + w k fine, k = `cumulus_weight` for low and mid layers (land, broken
//! cover), k = 1 for the high layer:
//!
//! ```text
//! e        = sum_k a_k n_k(x_cov - d) - thr(f)      resolved coverage excess (> 0 in cloudy columns)
//! s        = e / CU_GRAD + B(x - d)                   ~ distance from the cloud's edge (m), plus billows
//! cumulus: inside where base(s) < h - z0 < min(sqrt(s S0), z1 - z0); sigma = sigma_1 ((h - z0) / 1 km)^(2/3)
//! sheet:   inside where |h - zc| < min(hh, s / 4);   sigma = tau_L / 500 m
//! ```
//!
//! The column cloud fraction (s > 0 without billows) stays f; the cumulus optical depth comes
//! from adiabatic liquid water (`CU_LWC1_KG_M3`), not from the snapshot's water path, so the
//! fine and coarse footprints do not have the same mean optical depth (README Open question 12).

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

// clouds-0012: cumulus shape for convective layers (see `cumulus_sigma`).
/// Mean horizontal gradient of the resolved coverage sum (noise units per metre), measured
/// by `valley_view noisestats` (mean 3.37e-4, rms 3.78e-4): turns a coverage excess into an
/// approximate distance from the cloud's edge.
pub const CU_GRAD: f64 = 3.4e-4;
/// Dome: top height above the base = CU_ASPECT sqrt(s CU_S0) at distance s from the edge
/// (vertical sides at the edge, rounded top; 1 km tall at s = 625 m).
pub const CU_S0_M: f64 = 1600.0;
pub const CU_ASPECT: f64 = 1.0;
/// clouds-0015: the dome no longer stops flat at the layer top (big clouds were mesas from
/// above). It saturates smoothly (power-4 smooth min) toward a per-cloud cap that grows from
/// CU_TOP_MIN to CU_TOP_MAX of the layer depth as the distance from the edge s0 grows over
/// CU_TOP_GROW_M (bigger clouds are deeper), and the billow displacement also moves the top
/// surface vertically (CU_TOP_BILLOW of it, faded in over the upper part of the dome), so
/// tops are turrets. Headroom above the cap keeps most turrets below the layer top.
pub const CU_TOP_MIN: f64 = 0.6;
pub const CU_TOP_MAX: f64 = 0.85;
pub const CU_TOP_GROW_M: f64 = 2000.0;
pub const CU_TOP_BILLOW: f64 = 0.6;
/// Share of the fine billow octaves (below 200 m) in the vertical top push.
pub const CU_TOP_FINE: f64 = 0.3;
/// The upward push fades in over this distance inside the coverage outline.
pub const CU_TOP_LIFT_IN_M: f64 = 150.0;
/// Base edges curl up by half the shortfall of s below this distance.
pub const CU_BASE_ROUND_M: f64 = 120.0;
/// Liquid water content 1 km above the base: adiabatic gradient about 1.2 g/m^3/km near
/// 550 hPa and -5 C times an adiabatic fraction 0.5 (fair-weather cumulus; Pruppacher and
/// Klett 1997 range, value UNVERIFIED for this day). Extinction grows as (z - base)^(2/3)
/// (adiabatic LWC with fixed droplet number: sigma ~ LWC^(2/3)).
pub const CU_LWC1_KG_M3: f64 = 0.6e-3;
pub const RHO_ICE: f64 = 917.0;

/// Versioned density parameters (spec Outputs). A change is a world change.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudParams {
    pub version: u32,
    /// Fraction of the imposed cloud deck retained during an event.
    pub deck_fraction: f32,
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
    /// clouds-0012: cumulus domes and high-layer sheets at footprints below 500 m. Off by
    /// default: their mean extinction is not yet calibrated to the snapshot (README Open
    /// question 12a; fine/coarse ratio 2.4 in `band_limiting_preserves_mean_extinction`), so
    /// only the Valley View profile, which never sees the coarse representation, enables them.
    pub fine_shapes: bool,
}

impl Default for CloudParams {
    fn default() -> Self {
        CloudParams {
            deck_fraction: 1.,
            version: 6, // Area-normalized ice sheets with shear-aligned streaks.
            snapshot: String::new(),
            r_eff_liquid_um: [8.5, 11.8],
            r_eff_ice_um: 30.0,
            ice_g: 0.75,
            ms_octaves: [0.5, 0.5, 0.5],
            ms_octave_count: 3,
            noise_periods_m: [128_000.0, 16_000.0, 12_800.0, 3_200.0],
            fine_shapes: false,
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

/// Weight of the cumulus shape for layer `l` (clouds-0012; provisional type rule until
/// convective indicators are ingested, README open question 4): low and mid layers over land
/// (land fraction above 0.6, faded from 0.3) with broken cover. High layers, ocean and near-overcast layers keep the stratiform profile.
pub fn cumulus_weight(l: usize, cover: f64, land: f64) -> f64 {
    if l >= 2 {
        return 0.0;
    }
    smoothstep(0.3, 0.6, land) * (1.0 - smoothstep(0.6, 0.9, cover))
}

/// Cumulus extinction at height `hz` above the layer base, for a column with coverage excess
/// `e` and billow displacement `billow_m`, layer thickness `thick`, footprint `fp`, droplet
/// radius `r_liq` (m). Distance from the edge s = e / CU_GRAD + billows (weaker near the base,
/// limiting lateral flare); inside where base(s) < hz < top(s); soft edge over max(25 m, 1.5 fp).
pub fn cumulus_sigma(e: f64, billow_m: f64, billow_coarse_m: f64, hz: f64, thick: f64, fp: f64, r_liq: f64) -> f64 {
    // Inward billow pushes reach at most half the coverage depth plus 60 m (clouds-0012): the
    // ridged octaves can sum to -1 to -2 km where several troughs coincide, which bored
    // see-through tunnels into thick towers; now only the outer shell is carved.
    let s0 = e / CU_GRAD;
    let s = s0 + billow_m.max(-(0.5 * s0.max(0.0) + 60.0)) * (0.35 + 0.65 * smoothstep(0.0, 400.0, hz));
    if s <= 0.0 {
        return 0.0;
    }
    // sqrt softened at the edge (slope at most 4; see clouds_common.slang).
    let dome = CU_ASPECT * (((s + 25.0) * CU_S0_M).sqrt() - (25.0 * CU_S0_M).sqrt());
    let cap = thick * (CU_TOP_MIN + (CU_TOP_MAX - CU_TOP_MIN) * smoothstep(0.0, CU_TOP_GROW_M, s0));
    let top0 = dome * cap / (dome.powi(4) + cap.powi(4)).sqrt().sqrt();
    let wv = smoothstep(0.3, 0.9, hz / top0.max(1.0));
    let bv = billow_coarse_m + CU_TOP_FINE * (billow_m - billow_coarse_m);
    // Lift only inside the macro outline (s0 from coverage alone): a lift at the edge pinched off
    // spiky islands beside the big clouds (gallery 1194).
    let bv = if bv > 0.0 { bv * smoothstep(0.0, CU_TOP_LIFT_IN_M, s0) } else { bv };
    let top = (top0 + CU_TOP_BILLOW * wv * bv.max(-0.4 * top0)).min(thick);
    // As in clouds_common.slang, only lift inside the weather layer.
    let lift = smoothstep(-510.0, 650.0, -billow_coarse_m - 2.6 * (billow_m - billow_coarse_m));
    let base = 0.5 * (CU_BASE_ROUND_M - s).max(0.0) + 460.0_f64.min(0.42 * top0) * lift;
    let m = (top - hz).min(hz - base);
    let edge = smoothstep(0.0, (1.5 * fp).max(8.0), m);
    if edge <= 0.0 {
        return 0.0;
    }
    let sig1 = 1.5 * CU_LWC1_KG_M3 / (RHO_WATER * r_liq);
    sig1 * ((hz - base).max(20.0) / 1000.0).powf(2.0 / 3.0) * edge
}

/// Nominal thickness (m) of the ice sheet at the margin.
pub const SHEET_T_M: f64 = 500.0;

/// A tapered ice lens inside the lowest 2 km of the high layer. Both
/// smooth ramps together remove one ramp width from the path integral.
pub fn sheet_sigma(e: f64, lift_m: f64, h: f64, z0: f64, z1: f64, fp: f64, tau: f64) -> f64 {
    let hh = 0.5 * (z1 - z0).min(2000.0);
    if hh <= 0.0 {
        return 0.0;
    }
    let half = (0.84 * hh).min(0.5 * SHEET_T_M + 0.56 * hh * smoothstep(0.0, 0.8, e));
    let center = z0 + hh + lift_m.clamp(half - hh, hh - half);
    let ramp = (1.5 * fp).max(100.0).min(half);
    let mask = smoothstep(-0.05, 0.05, e);
    tau * mask * smoothstep(0.0, ramp, half - (h - center).abs()) / (2.0 * half - ramp)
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

/// How the cloud pattern has moved `dt_s` after the snapshot: seconds of each column's own wind,
/// and the angle (rad) the whole pattern has turned eastward about Earth's axis.
/// Neighbouring columns have different winds, so wind x time alone tears the pattern into streaks
/// within a day. The first two hours are the wind's; then it eases off (3 h in all) and a rigid
/// turn, which cannot shear, carries the clouds on.
pub fn drift(dt_s: f64) -> (f64, f64) {
    const FREE_S: f64 = 7200.0;
    const EASE_S: f64 = 3600.0;
    /// 10 m/s eastward at 45 degrees latitude.
    const TURN_RAD_S: f64 = 2.22e-6;
    let over = (dt_s.abs() - FREE_S).max(0.0);
    let own = (dt_s.abs().min(FREE_S) + EASE_S * (over / EASE_S).tanh()) * dt_s.signum();
    (own, TURN_RAD_S * (dt_s - own))
}

/// `v` turned eastward by `angle` about Earth's axis.
pub fn turn(v: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    DVec3::new(c * v.x - s * v.y, s * v.x + c * v.y, v.z)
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

// Match cl_deck_shear. The low and middle samples describe wind at
// layer centres. Limit the inferred difference for overlapping layers.
fn deck_shear(col: &CloudColumn, l: usize, e: DVec3, n: DVec3) -> DVec3 {
    let [low, mid, _] = &col.layers;
    let dz = 0.5 * ((mid.base_m - low.base_m) + (mid.top_m - low.top_m));
    if low.top_m <= low.base_m || mid.top_m <= mid.base_m || dz <= 0.0 {
        return DVec3::ZERO;
    }
    let c = &col.layers[l];
    let dv = e * (mid.wind_u - low.wind_u) + n * (mid.wind_v - low.wind_v);
    dv * ((c.top_m - c.base_m) / dz.max(1.0)).min(1.0)
}

/// Leading edge of the Wasatch rain override at the observer (ADR 0077).
/// Matches cl_front for layer zero at full detail, before shaft extinction.
pub fn front_rain_edge(pos: DVec3, col: &CloudColumn, elapsed: f64, noise: &CloudNoise) -> f32 {
    use crate::snapshot::{EAST_FRONT_LAT, EAST_FRONT_LON};
    let (lat, lon, h) = WGS84.ecef_to_geodetic(pos);
    let (e, n) = east_north(lat, lon);
    let (lat0, lon0) = (EAST_FRONT_LAT.to_radians(), f64::from(EAST_FRONT_LON).to_radians());
    let (east, north) = east_north(lat0, lon0);
    let origin = WGS84.geodetic_to_ecef(lat0, lon0, 0.);
    let along = (pos - origin).dot(north).abs();
    let flank = smoothstep(10000., 36000., along);
    let [low, shelf, _] = &col.layers;
    if low.top_m <= low.base_m || shelf.water_path_g_m2 <= 0. { return 0.; }
    let (own_s, angle) = drift(elapsed);
    let drift = (e * shelf.wind_u + n * shelf.wind_v) * own_s;
    let sample = |ch, metres: f64| noise.sample(ch, ((pos - drift) / (16. * metres)).to_array());
    let mut center = pos.dot(east) + 13. * elapsed;
    center += (26000. + 12000. * flank) * sample(0, 56000.) * smoothstep(0., 54000., along);
    center += 14000. * sample(1, 26000.) * flank;
    let drop = (low.top_m - h).max(0.);
    let fall = (drop / (low.top_m - low.base_m)).min(1.);
    let air = pos.normalize() * R_COV - drift + deck_shear(col, 1, e, n) * (0.5 * drop / 5.8 * fall);
    let fold: f64 = noise.cover[0][..2].iter().map(|o| o.amp * noise.sample(o.channel, o.apply(turn(air, -angle).to_array()))).sum();
    smoothstep(-1800., 1600., center + (3700. + 3100. * flank) * fold) as f32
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
    // Everything below only looks the noise up, so work in the frame that turns with it.
    let (dt_s, angle) = drift(dt_s);
    let pos = turn(pos, -angle);
    let (e, n) = east_north(lat, lon - angle);
    let dir = pos / pos.length();
    let mut sigma = 0.0;
    let mut ice = 0.0;
    let r_liq = (p.r_eff_liquid_um[1] as f64 + (p.r_eff_liquid_um[0] as f64 - p.r_eff_liquid_um[1] as f64) * col.land) * 1e-6;
    let w_fine = if p.fine_shapes { crate::noise::octave_weight(crate::noise::COVER_LAMBDA_M[3], footprint_m) } else { 0.0 };
    for l in 0..N_LAYERS {
        let c = &col.layers[l];
        if (c.cover <= 0.0 && c.cover_lod0 <= 0.0) || c.top_m <= c.base_m {
            continue;
        }
        let mut c = *c;
        if l == 2 && p.fine_shapes {
            // Same depth bound as the sheets up close (cl_layer_sigma).
            c.top_m = c.top_m.min(c.base_m + (2.0 * footprint_m).max(2000.0));
        }
        let c = &c;
        let hn = (h - c.base_m) / (c.top_m - c.base_m);
        let prof = profile(hn);
        if prof <= 0.0 {
            continue;
        }
        let tau = layer_tau(c, col.land, p);
        if tau <= 0.0 {
            continue;
        }
        let d = (e * c.wind_u + n * c.wind_v) * dt_s;
        let x_cov = dir * R_COV - d;
        let mixed = if l < 2 && p.fine_shapes { smoothstep(0.08, 0.32, c.ice_fraction) } else { 0.0 };
        let cold = mixed * crate::noise::octave_weight(500.0, footprint_m);
        let wcu = if l == 2 { w_fine } else { cumulus_weight(l, c.cover, col.land) * w_fine * (1.0 - mixed) };
        let mut bend = 0.0;
        let shift = if l == 2 && p.fine_shapes && footprint_m < 4000.0 {
            let lower = &col.layers[1];
            let shear = e * (c.wind_u - lower.wind_u) + n * (c.wind_v - lower.wind_v);
            let span = (c.top_m - c.base_m).min(2000.0);
            let z = ((h - c.base_m) / span).clamp(0.0, 1.0) - 0.5;
            let travel = shear * (3000.0 * z);
            let drift = travel / (1.0 + 24.0 * z * z + travel.length_squared() / (3800.0 * 3800.0)).sqrt();
            if wcu > 0.0 {
                let oct = noise.billow_octave(l, 0);
                bend = noise.sample(oct.channel, oct.apply((pos - d).to_array()));
                drift + 0.32 * wcu * bend * dir.cross(drift)
            } else {
                drift
            }
        } else {
            DVec3::ZERO
        };
        let mut strat = 0.0;
        let sigma_l = tau / ((c.top_m - c.base_m) * PROFILE_INTEGRAL);
        if wcu < 1.0 && cold < 1.0 {
            let cov = noise.coverage(l, (x_cov - shift).to_array(), c.cover_lod0 * prof, c.cover * prof, c.noise_offset, footprint_m);
            if cov > 0.0 {
                strat = sigma_l * cov * noise.erosion(l, (pos - d - shift).to_array(), footprint_m);
            }
        }
        if cold > 0.0 {
            let shear = deck_shear(col, l, e, n);
            let adv = d + shear * if l == 0 { 0.0 } else { 90.0 * (hn - 0.5) };
            let slip = shear * (0.25 * dt_s);
            let ex = noise.coverage_excess(l, (dir * R_COV - adv).to_array(), c.cover, c.noise_offset);
            let b = noise.erosion(l, (pos - adv + slip).to_array(), footprint_m) - 1.0;
            let mask = smoothstep(-0.12, 0.12, ex + 0.6 * b);
            let (billow, coarse) = noise.billow_split(l, (pos - adv - slip).to_array(), footprint_m);
            let relief = (coarse + 0.55 * (billow - coarse)) / (c.top_m - c.base_m).max(1200.);
            let depth = smoothstep(0.08, 1.18, ex);
            let cap = (0.49 + 0.38 * depth + (0.64 + 0.79 * depth) * relief).clamp(0.38, 1.);
            // Keep both ramps inside the cap. Each removes half its width from the integral.
            let base = (0.16 * (1. - depth) - 0.55 * relief - 0.20 * b).clamp(0., (cap - 0.235).min(0.22));
            let rim = smoothstep(base, base + 0.15, hn) * (1. - smoothstep(cap - 0.085, cap, hn));
            let gain = PROFILE_INTEGRAL / (cap - base - 0.1175);
            strat += cold * (sigma_l * mask * rim * gain * (1.0 + 2.0 * b).max(0.05) - strat);
        }
        let mut cu = 0.0;
        if wcu > 0.0 {
            let ex = noise.coverage_excess(l, (x_cov - shift).to_array(), c.cover, c.noise_offset);
            if l == 2 {
                cu = sheet_sigma(ex, 400.0 * bend, h, c.base_m, c.top_m, footprint_m, tau);
                if cu > 0.0 {
                    // Shear advects successive heights across a common pattern.
                    let center = c.base_m + 0.5 * (c.top_m - c.base_m).min(2000.0);
                    let air = pos - d - shift - dir * (h - center);
                    let streak = noise.erosion(l, air.to_array(), footprint_m) - 1.0;
                    cu *= (1.0 + 5.0 * streak).clamp(0.03, 1.97);
                }
            } else if ex > -0.25 {
                // Below the largest billow push (652 m = 0.222 in e).
                let (b, bc) = noise.billow_split(l, (pos - d - shift).to_array(), footprint_m);
                cu = cumulus_sigma(ex, b, bc, h - c.base_m, c.top_m - c.base_m, footprint_m, r_liq);
            }
        }
        let v_s = strat * (1.0 - wcu);
        sigma += v_s + cu * wcu;
        ice += v_s * c.ice_fraction + if l == 2 { cu * wcu * c.ice_fraction } else { 0.0 };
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
    let (dt_s, angle) = drift(dt_s);
    let pos = turn(pos, -angle);
    let (e, n) = east_north(lat, lon - angle);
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

#[cfg(test)]
mod tests {
    use super::cumulus_sigma;

    #[test]
    fn valleys_between_billow_lobes_lift_the_cloud_base() {
        let sigma = |billow, height| cumulus_sigma(0.55, billow, billow, height, 2000.0, 2.0, 1e-5);
        assert_eq!(sigma(350.0, -1.0), 0.0);
        assert!(sigma(350.0, 70.0) > 0.0);
        assert_eq!(sigma(-350.0, 70.0), 0.0);
        assert!(sigma(-350.0, 440.0) > 0.0);
        assert_eq!(sigma(350.0, 2001.0), 0.0);
    }
}
