//! Inputs of the Slang `cloud_density` (shaders/clouds.slang), packed on the CPU.
//!
//! Precision scheme (spec Decision 2, "sampled in ECEF with per-octave offsets reduced on the
//! CPU"): the shader gets positions as f32 offsets `o` from an anchor A (the camera). For
//! every octave the anchor's own coordinate `frac(R X_A / P + o_k)` is reduced on the CPU in
//! f64, so the shader only adds `R (x - X_A) / P`, a small number. Height above the ellipsoid
//! is `h_A + dh(o)` with dh from the normal-section sphere of the anchor (Euler radius in the
//! direction of o), exact for a sphere and to third order for the ellipsoid. Latitude and
//! longitude for the snapshot lookup use Bowring's formula on the f32 absolute position
//! (sub-metre error, irrelevant on a 28 km grid).
//!
//! Buffers:
//! * `params` (u32 words, floats as bits): see `PARAM_*` offsets below;
//! * `volume`: 128^3 u32, RGBA8 texels (channel c in byte c), then the 128^3 puff texels;
//! * `tables` (f32): cdf ranges r[0..5] at 0, the 5 CDF tables at 8, inv CDF of D_0 after,
//!   then the cumulus thresholds (`inv_cdf_cu`);
//! * `window` (f32): a rectangle of snapshot nodes, 31 floats per node:
//!   per layer (cover_lod0, cover, offset1, offset2, base, top, wp, ice, wind_u, wind_v) x 3,
//!   then land.

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;

use crate::density::{CloudParams, R_COV, east_north};
use crate::noise::{CDF_N, CloudNoise, OctaveXf, VOL_N};
use crate::snapshot::{N_LAYERS, NLAT, NLON, Snapshot};

pub const PARAM_OCTAVES: usize = 32;
pub const OCTAVE_WORDS: usize = 15;
pub const N_COVER_OCTAVES: usize = 12;
pub const N_EROSION_OCTAVES: usize = 9;
/// clouds-0012 billow octaves, 8 per layer (`CloudNoise::billow_octave`).
pub const N_BILLOW_OCTAVES: usize = 24;
/// ADR 0098 puff fetches, 3 for each of the low and middle layers, then the 3 channel means.
pub const N_PUFF_OCTAVES: usize = 6;
pub const PARAM_PUFF_MEAN: usize =
    PARAM_OCTAVES + (N_COVER_OCTAVES + N_EROSION_OCTAVES + N_BILLOW_OCTAVES + N_PUFF_OCTAVES) * OCTAVE_WORDS;
/// ADR 0169: per plume size, the anchor's cell (i32 x 3) and place in it (f32 x 3).
pub const PARAM_THERMAL: usize = PARAM_PUFF_MEAN + 3;
pub const PARAM_WORDS: usize = PARAM_THERMAL + 20;
/// Whole uint4 of the uniform parameter block of the texture backend (`CL_PARAM_VEC4` in
/// clouds_common.slang, clouds-0011).
pub const PARAM_VEC4: usize = PARAM_WORDS.div_ceil(4);
pub const NODE_FLOATS: usize = 31;
pub const TABLE_CDF: usize = 8;
pub const TABLE_INV: usize = TABLE_CDF + 5 * CDF_N;
pub const TABLE_INV_CU: usize = TABLE_INV + CDF_N;
pub const TABLE_INV_GROUP: usize = TABLE_INV_CU + CDF_N;

pub struct GpuInputs {
    pub params: Vec<u32>,
    pub volume: Vec<u32>,
    pub tables: Vec<f32>,
    pub window: Vec<f32>,
}

fn f(x: f64) -> u32 {
    (x as f32).to_bits()
}

fn octave_words(o: &OctaveXf, x_anchor: DVec3) -> [u32; OCTAVE_WORDS] {
    let y = o.apply(x_anchor.to_array());
    let red = y.map(|v| v - v.floor());
    let mut w = [0u32; OCTAVE_WORDS];
    for i in 0..3 {
        for j in 0..3 {
            w[i * 3 + j] = f(o.rot[i][j]);
        }
    }
    w[9] = f(o.inv_period_m);
    w[10] = f(red[0]);
    w[11] = f(red[1]);
    w[12] = f(red[2]);
    w[13] = f(o.amp);
    w[14] = o.channel as u32;
    w
}

/// The per-frame parameter words of the Slang density (`params` above): anchor, local frame,
/// time since the snapshot, the window (unused by the texture backend), droplet radii, noise
/// channel means and every octave's transform with its anchor phase reduced in f64.
pub fn param_words(
    anchor: DVec3,
    dt_s: f64,
    window: (usize, usize, usize, usize),
    p: &CloudParams,
    noise: &CloudNoise,
) -> Vec<u32> {
    let (lat, lon, _) = WGS84.ecef_to_geodetic(anchor);
    let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
    let (e, n) = east_north(lat, lon);
    let mut params = vec![0u32; PARAM_WORDS];
    let a = anchor.as_vec3();
    params[0..3].copy_from_slice(&[a.x.to_bits(), a.y.to_bits(), a.z.to_bits()]);
    params[3..6].copy_from_slice(&[f(up.x), f(up.y), f(up.z)]);
    params[6..9].copy_from_slice(&[f(e.x), f(e.y), f(e.z)]);
    params[9..12].copy_from_slice(&[f(n.x), f(n.y), f(n.z)]);
    // Q of the anchor for cl_height (clouds_common.slang); word 14 is free.
    params[12] = f((anchor.x * anchor.x + anchor.y * anchor.y) / (WGS84.a * WGS84.a) + (anchor.z * anchor.z) / (WGS84.b * WGS84.b) - 1.0);
    params[13] = f(if p.thermals { 1.0 } else { 0.0 });
    params[15] = f(dt_s);
    let (i0, j0, nh, nw) = window;
    assert!(i0 + nh <= NLAT && j0 + nw <= NLON);
    params[16..20].copy_from_slice(&[i0 as u32, j0 as u32, nh as u32, nw as u32]);
    params[20] = f(p.r_eff_liquid_um[0] as f64 * 1e-6);
    params[21] = f(p.r_eff_liquid_um[1] as f64 * 1e-6);
    params[22] = f(p.r_eff_ice_um as f64 * 1e-6);
    for c in 0..4 {
        params[23 + c] = f(noise.channel_mean[c]);
    }
    params[27] = f(if p.fine_shapes { 1.0 } else { 0.0 });
    params[28] = p.deck_fraction.to_bits();
    let x_cov_a = anchor / anchor.length() * R_COV;
    let mut at = PARAM_OCTAVES;
    for l in 0..N_LAYERS {
        for o in &noise.cover[l] {
            params[at..at + OCTAVE_WORDS].copy_from_slice(&octave_words(o, x_cov_a));
            at += OCTAVE_WORDS;
        }
    }
    for l in 0..N_LAYERS {
        for o in &noise.erosion[l] {
            params[at..at + OCTAVE_WORDS].copy_from_slice(&octave_words(o, anchor));
            at += OCTAVE_WORDS;
        }
    }
    for l in 0..N_LAYERS {
        for j in 0..crate::noise::CU_BILLOW_LAMBDA_M.len() {
            params[at..at + OCTAVE_WORDS].copy_from_slice(&octave_words(&noise.billow_octave(l, j), anchor));
            at += OCTAVE_WORDS;
        }
    }
    for o in noise.puff.iter().flatten() {
        params[at..at + OCTAVE_WORDS].copy_from_slice(&octave_words(o, anchor));
        at += OCTAVE_WORDS;
    }
    for c in 0..3 {
        params[at + c] = f(noise.puff_mean[c]);
    }
    for (k, size) in crate::thermals::SIZES.iter().enumerate() {
        let y = crate::thermals::cells(noise, k, size, x_cov_a.to_array());
        for i in 0..3 {
            params[PARAM_THERMAL + 6 * k + i] = y[i].floor() as i64 as u32;
            params[PARAM_THERMAL + 6 * k + 3 + i] = f(y[i] - y[i].floor());
        }
    }
    for (k, t) in crate::thermals::tune().iter().enumerate() {
        params[PARAM_THERMAL + 12 + k] = f(*t);
    }
    params
}

/// The `tables` buffer: CDF ranges, the 5 CDF tables, the inverse CDF of D_0 and the cumulus thresholds.
pub fn table_floats(noise: &CloudNoise) -> Vec<f32> {
    let mut tables = vec![0f32; TABLE_INV_GROUP + CDF_N];
    for s_ in 0..5 {
        tables[s_] = noise.cdf[s_].r as f32;
        for j in 0..CDF_N {
            tables[TABLE_CDF + s_ * CDF_N + j] = noise.cdf[s_].v[j] as f32;
        }
    }
    for j in 0..CDF_N {
        tables[TABLE_INV + j] = noise.inv_cdf0[j] as f32;
        tables[TABLE_INV_CU + j] = noise.inv_cdf_cu[j] as f32;
        tables[TABLE_INV_GROUP + j] = noise.inv_cdf_group[j] as f32;
    }
    tables
}

impl GpuInputs {
    /// `window`: (first row, first column, rows, columns) of snapshot nodes to upload; points
    /// must stay inside it (no wrap).
    pub fn new(
        anchor: DVec3,
        dt_s: f64,
        window: (usize, usize, usize, usize),
        p: &CloudParams,
        s: &Snapshot,
        noise: &CloudNoise,
    ) -> GpuInputs {
        let params = param_words(anchor, dt_s, window, p, noise);
        let (i0, j0, nh, nw) = window;
        let n3 = VOL_N * VOL_N * VOL_N;
        let texel = |t: &[u8], i: usize| u32::from_le_bytes(t[4 * i..4 * i + 4].try_into().unwrap());
        let volume = (0..n3).map(|i| texel(&noise.texels, i)).chain((0..n3).map(|i| texel(&noise.puffs, i))).collect();
        let tables = table_floats(noise);
        let mut win = Vec::with_capacity(nh * nw * NODE_FLOATS);
        for i in i0..i0 + nh {
            for j in j0..j0 + nw {
                let k = i * NLON + j;
                for g in &s.layers {
                    win.extend([
                        g.cover_lod0[k],
                        g.cover[k],
                        g.noise_offset[0][k],
                        g.noise_offset[1][k],
                        g.base_m[k],
                        g.top_m[k],
                        g.water_path_g_m2[k],
                        g.ice_fraction[k],
                        g.wind_u[k],
                        g.wind_v[k],
                    ]);
                }
                win.push(s.land[k]);
            }
        }
        GpuInputs {
            params,
            volume,
            tables,
            window: win,
        }
    }
}

#[cfg(test)]
mod param_block_tests {
    #[test]
    fn uniform_block_size_matches_shader() {
        let src = include_str!("../shaders/clouds_common.slang");
        let want = format!("static const uint CL_PARAM_VEC4 = {}u;", super::PARAM_VEC4);
        assert!(src.contains(&want), "clouds_common.slang must declare `{want}`");
    }
}
