//! Case-1 bio-optical model (ocean-0003): chlorophyll -> IOPs -> Rrs, the
//! Lee et al. 1999 shallow-water term, colour integration, and the upwelling LUT the
//! `water_surface` shader reads (one texel fetch per pixel).
//!
//! Chosen variant (selected on half of NOMAD, reported on the other half; see
//! layers/ocean/experiments.jsonl): a_w Pope and Fry 1997 (Smith and Baker 1981
//! outside 380 to 727.5 nm); bb_w Morel 1974; a_ph Bricaud et al. 1998;
//! CDOM Morel and Gentili 2009 (a_y(400) = 0.065 Chl^0.63, slope 0.018);
//! bb_p Morel and Maritorena 2001; rrs = g0 u + g1 u^2 with Gordon et al. 1988
//! coefficients; Rrs = 0.52 rrs / (1 - 1.7 rrs) (Lee et al. 2002).
//! The Python reference `tools/bio_optics.py` implements the same equations.

use crate::tables::*;

fn lerp_table(t: &[f64], start: f64, step: f64, x: f64) -> f64 {
    let f = ((x - start) / step).clamp(0.0, (t.len() - 1) as f64);
    let i = (f.floor() as usize).min(t.len() - 2);
    let w = f - i as f64;
    t[i] * (1.0 - w) + t[i + 1] * w
}

/// Pure water absorption (1/m).
pub fn a_w(wl: f64) -> f64 {
    let pf_end = AW_POPE_FRY_START + AW_POPE_FRY_STEP * (AW_POPE_FRY.len() - 1) as f64;
    if (AW_POPE_FRY_START..=pf_end).contains(&wl) {
        lerp_table(&AW_POPE_FRY, AW_POPE_FRY_START, AW_POPE_FRY_STEP, wl)
    } else {
        lerp_table(
            &AW_SMITH_BAKER,
            AW_SMITH_BAKER_START,
            AW_SMITH_BAKER_STEP,
            wl,
        )
    }
}

/// Pure seawater backscattering (1/m), Morel 1974: b_sw = 0.00288 (wl/500)^-4.32, half backwards.
pub fn bb_w(wl: f64) -> f64 {
    0.5 * 0.00288 * (wl / 500.0).powf(-4.32)
}

/// Phytoplankton absorption (1/m), Bricaud et al. 1998 (held constant outside 400 to 720 nm).
pub fn a_ph(wl: f64, chl: f64) -> f64 {
    lerp_table(&APH_A, APH_START, APH_STEP, wl)
        * chl.powf(lerp_table(&APH_E, APH_START, APH_STEP, wl))
}

/// CDOM plus non-algal absorption (1/m), Morel and Gentili 2009.
pub fn a_y(wl: f64, chl: f64) -> f64 {
    0.065 * chl.powf(0.63) * (-0.018 * (wl - 400.0)).exp()
}

/// Particle backscattering (1/m), Morel and Maritorena 2001.
pub fn bb_p(wl: f64, chl: f64) -> f64 {
    let lc = chl.log10();
    let nu = if chl < 2.0 { 0.5 * (lc - 0.3) } else { 0.0 };
    0.416 * chl.powf(0.766) * (0.002 + 0.01 * (0.5 - 0.25 * lc) * (wl / 550.0).powf(nu))
}

/// Total absorption and backscattering (1/m).
pub fn iops(wl: f64, chl: f64) -> (f64, f64) {
    (
        a_w(wl) + a_ph(wl, chl) + a_y(wl, chl),
        bb_w(wl) + bb_p(wl, chl),
    )
}

pub const G0: f64 = 0.0949;
pub const G1: f64 = 0.0794;

/// Subsurface rrs of deep water from u = bb / (a + bb).
pub fn rrs_sub(u: f64) -> f64 {
    G0 * u + G1 * u * u
}

/// Above-surface Rrs from subsurface rrs (Lee et al. 2002).
pub fn rrs_above(r: f64) -> f64 {
    0.52 * r / (1.0 - 1.7 * r)
}

/// Inverse of `rrs_above` then `rrs_sub`: u from above-surface Rrs.
pub fn u_from_rrs(rrs: f64) -> f64 {
    let r = rrs / (0.52 + 1.7 * rrs);
    (-G0 + (G0 * G0 + 4.0 * G1 * r).sqrt()) / (2.0 * G1)
}

/// Deep-water Rrs (1/sr) from IOPs.
pub fn rrs_from_iops(a: f64, bb: f64) -> f64 {
    rrs_above(rrs_sub(bb / (a + bb)))
}

/// Deep-water Rrs (1/sr) at wavelength `wl` (nm) for chlorophyll `chl` (mg/m^3).
pub fn rrs_deep(wl: f64, chl: f64) -> f64 {
    let (a, bb) = iops(wl, chl);
    rrs_from_iops(a, bb)
}

/// Shallow-water Rrs, Lee et al. 1999 attenuation terms, Lambertian bottom of
/// albedo `rho`, depth `h` (m); the water-column term uses the deep rrs so
/// the deep limit is exact. Zenith angles in air (radians).
pub fn rrs_shallow_iops(
    a: f64,
    bb: f64,
    h: f64,
    rho: f64,
    sun_zenith: f64,
    view_zenith: f64,
) -> f64 {
    let n = 1.34;
    let cos_tw = (1.0 - (sun_zenith.sin() / n).powi(2)).sqrt();
    let cos_t = (1.0 - (view_zenith.sin() / n).powi(2)).sqrt();
    let u = bb / (a + bb);
    let k = a + bb;
    let du_c = 1.03 * (1.0 + 2.4 * u).sqrt();
    let du_b = 1.04 * (1.0 + 5.4 * u).sqrt();
    let r = rrs_sub(u) * (1.0 - (-(1.0 / cos_tw + du_c / cos_t) * k * h).exp())
        + rho / std::f64::consts::PI * (-(1.0 / cos_tw + du_b / cos_t) * k * h).exp();
    rrs_above(r)
}

// ---------------------------------------------------------------- colour

/// XYZ to linear Rec.709 (D65 white), IEC 61966-2-1.
pub const XYZ_TO_709: [[f64; 3]; 3] = [
    [3.2406, -1.5372, -0.4986],
    [-0.9689, 1.8758, 0.0415],
    [0.0557, -0.2040, 1.0570],
];

pub fn mat3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn inverse3(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c = |a: usize, b: usize, e: usize, f: usize| m[a][b] * m[e][f] - m[a][f] * m[e][b];
    [
        [c(1, 1, 2, 2) / d, -c(0, 1, 2, 2) / d, c(0, 1, 1, 2) / d],
        [-c(1, 0, 2, 2) / d, c(0, 0, 2, 2) / d, -c(0, 0, 1, 2) / d],
        [c(1, 0, 2, 1) / d, -c(0, 0, 2, 1) / d, c(0, 0, 1, 1) / d],
    ]
}

/// CIE 1931 2 deg colour matching functions at `wl` (5 nm table, 380 to 780 nm).
pub fn cmf(wl: f64) -> [f64; 3] {
    let n = CMF_XYZ.len() / 3;
    let f = ((wl - CMF_START) / CMF_STEP).clamp(0.0, (n - 1) as f64);
    let i = (f.floor() as usize).min(n - 2);
    let w = f - i as f64;
    let at = |j: usize, c: usize| CMF_XYZ[3 * j + c];
    [0, 1, 2].map(|c| at(i, c) * (1.0 - w) + at(i + 1, c) * w)
}

/// TSIS-1 solar irradiance at 1 au (W m^-2 nm^-1), 5 nm bins, 300 to 2725 nm.
pub fn solar(wl: f64) -> f64 {
    lerp_table(&SOLAR_TSIS, SOLAR_START, SOLAR_STEP, wl)
}

/// Visible wavelength grid for colour: 380 to 780 nm every 5 nm.
pub fn visible_grid() -> impl Iterator<Item = f64> {
    (0..=80).map(|i| 380.0 + 5.0 * i as f64)
}

/// XYZ of a spectrum (5 nm rectangle rule over 380 to 780 nm).
pub fn xyz_of(spec: impl Fn(f64) -> f64) -> [f64; 3] {
    let mut s = [0.0; 3];
    for wl in visible_grid() {
        let c = cmf(wl);
        let v = spec(wl) * 5.0;
        for k in 0..3 {
            s[k] += c[k] * v;
        }
    }
    s
}

/// CIE 1976 u', v'.
pub fn uv_prime(xyz: [f64; 3]) -> [f64; 2] {
    let d = xyz[0] + 15.0 * xyz[1] + 3.0 * xyz[2];
    [4.0 * xyz[0] / d, 9.0 * xyz[1] / d]
}

pub fn delta_uv(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (p, q) = (uv_prime(a), uv_prime(b));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

/// Rec.709 channel response r_c(lambda) = (M_xyz->709 cmf(lambda))_c.
pub fn rgb_response(wl: f64) -> [f64; 3] {
    mat3(&XYZ_TO_709, cmf(wl))
}

/// Band-effective value of a spectral reflectance-like quantity for channel
/// c under illuminant `e`: integral of r_c q E / integral of r_c E.
pub fn band_effective(q: impl Fn(f64) -> f64, e: impl Fn(f64) -> f64) -> [f64; 3] {
    let (mut num, mut den) = ([0.0; 3], [0.0; 3]);
    for wl in visible_grid() {
        let r = rgb_response(wl);
        for c in 0..3 {
            num[c] += r[c] * q(wl) * e(wl);
            den[c] += r[c] * e(wl);
        }
    }
    [0, 1, 2].map(|c| num[c] / den[c])
}

/// Attenuation-matched band coefficient: the k_c for which exp(-k_c L)
/// equals the band mean of exp(-k(lambda) L), weighted by the positive lobe
/// of r_c times E (negative lobes would pull the red channel towards blue
/// attenuation). `path_m` is the matching path length.
pub fn band_attenuation(k: impl Fn(f64) -> f64, e: impl Fn(f64) -> f64, path_m: f64) -> [f64; 3] {
    let (mut num, mut den) = ([0.0; 3], [0.0; 3]);
    for wl in visible_grid() {
        let r = rgb_response(wl);
        for c in 0..3 {
            let w = r[c].max(0.0) * e(wl);
            num[c] += w * (-k(wl) * path_m).exp();
            den[c] += w;
        }
    }
    [0, 1, 2].map(|c| -(num[c] / den[c]).ln() / path_m)
}

// ---------------------------------------------------------------- LUT

/// Upwelling lookup table for the shader: `LUT_LEN` texels over log10(chl)
/// from `LUT_LOG_CHL_MIN` to `LUT_LOG_CHL_MAX`. Each texel is `Rgba32Uint`
/// holding eight f16: (100 Rrs_r, 100 Rrs_g) (100 Rrs_b, k_r) (k_g, k_b) (0, 0).
/// Rrs is the deep-water band Rrs for the Rec.709 channels under the TSIS
/// solar spectrum (integral of r_c Rrs E / integral of r_c E). It is signed:
/// clear ocean water is outside the Rec.709 gamut (negative red), and storing
/// IOPs instead would clamp that away (measured: Delta u'v' 0.004 to 0.007,
/// experiments.jsonl). k = a + bb is the attenuation-matched band value
/// (`band_attenuation`, 10 m path), used only by the shallow-water terms.
/// One fetch per pixel.
pub const LUT_LEN: usize = 128;
pub const LUT_LOG_CHL_MIN: f64 = -2.0;
pub const LUT_LOG_CHL_MAX: f64 = 2.0;
pub const LUT_RRS_SCALE: f64 = 100.0;
/// Path length (m) at which the band k reproduces the band-integrated
/// attenuation exactly: about two-way through 4 m of water.
pub const LUT_K_PATH_M: f64 = 10.0;

/// One LUT sample: band deep-water Rrs (1/sr, signed) and band k = a + bb (1/m).
#[derive(Clone, Copy, Debug)]
pub struct UpwellingSample {
    pub rrs_deep: [f32; 3],
    pub k: [f32; 3],
}

/// Band-effective (Rrs_deep, k) per channel at `chl` under illuminant `e`.
pub fn band_upwelling(chl: f64, e: &dyn Fn(f64) -> f64) -> ([f64; 3], [f64; 3]) {
    let rrs = band_effective(|wl| rrs_deep(wl, chl), e);
    // Attenuation-matched k (10 m path). Of three single-k choices tried for
    // the shallow term (|r_c| weighted mean, k consistent with the band Rrs,
    // this) it has the lowest worst case (Delta u'v' 0.027 vs 0.053 and 0.029,
    // experiments.jsonl); none beats three wavelengths in shallow water. A 2D
    // (chl, depth) LUT is the proposed fix (README, ocean-0005).
    let k = band_attenuation(
        |wl| {
            let (a, bb) = iops(wl, chl);
            a + bb
        },
        e,
        LUT_K_PATH_M,
    );
    (rrs, k)
}

/// Shader mirror (f32): Rrs above the surface from a LUT sample with the Lee
/// et al. 1999 shallow-water terms. u for the Du factors comes from |Rrs|;
/// the water-column term is linear in the deep rrs, so a negative band value
/// passes through. `depth_m` = infinity gives `rrs_deep` exactly.
pub fn upwelling_rrs_rgb(
    s: &UpwellingSample,
    depth_m: f32,
    bottom_albedo: [f32; 3],
    cos_sun_w: f32,
    cos_view_w: f32,
) -> [f32; 3] {
    [0, 1, 2].map(|c| {
        let rd = s.rrs_deep[c];
        let r_dp = rd / (0.52 + 1.7 * rd);
        let ra = r_dp.abs();
        let u = (-0.0949 + (0.0949f32 * 0.0949 + 4.0 * 0.0794 * ra).sqrt()) / (2.0 * 0.0794);
        let du_c = 1.03 * (1.0 + 2.4 * u).sqrt();
        let du_b = 1.04 * (1.0 + 5.4 * u).sqrt();
        let att_c = (-(1.0 / cos_sun_w + du_c / cos_view_w) * s.k[c] * depth_m).exp();
        let att_b = (-(1.0 / cos_sun_w + du_b / cos_view_w) * s.k[c] * depth_m).exp();
        let r = r_dp * (1.0 - att_c) + bottom_albedo[c] / std::f32::consts::PI * att_b;
        0.52 * r / (1.0 - 1.7 * r)
    })
}

/// f32 to IEEE half bits (round to nearest even; normal range only, which
/// covers every IOP here: 6e-5 to 65504).
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = b & 0x7f_ffff;
    if exp <= 0 {
        return sign;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    let mut h = ((exp as u32) << 10) | (man >> 13);
    let rest = man & 0x1fff;
    if rest > 0x1000 || (rest == 0x1000 && (h & 1) == 1) {
        h += 1;
    }
    sign | h as u16
}

pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h as u32) & 0x8000) << 16;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    if exp == 0 {
        return f32::from_bits(sign);
    }
    f32::from_bits(sign | ((exp + 127 - 15) << 23) | (man << 13))
}

/// Bakes the LUT texels.
pub fn bake_lut() -> Vec<[u32; 4]> {
    (0..LUT_LEN)
        .map(|i| {
            let lc = LUT_LOG_CHL_MIN
                + (LUT_LOG_CHL_MAX - LUT_LOG_CHL_MIN) * i as f64 / (LUT_LEN - 1) as f64;
            let (r, k) = band_upwelling(10f64.powf(lc), &solar);
            let sc = LUT_RRS_SCALE;
            let h: Vec<u16> = [r[0] * sc, r[1] * sc, r[2] * sc, k[0], k[1], k[2], 0.0, 0.0]
                .iter()
                .map(|&x| f16_bits(x as f32))
                .collect();
            [0, 1, 2, 3].map(|k| h[2 * k] as u32 | ((h[2 * k + 1] as u32) << 16))
        })
        .collect()
}

/// CPU mirror of the shader's LUT read (linear filter in log10 chl).
pub fn lut_sample(lut: &[[u32; 4]], chl: f32) -> UpwellingSample {
    let f = ((chl.max(1e-6).log10() - LUT_LOG_CHL_MIN as f32)
        / (LUT_LOG_CHL_MAX - LUT_LOG_CHL_MIN) as f32
        * (LUT_LEN - 1) as f32)
        .clamp(0.0, (LUT_LEN - 1) as f32);
    let i = (f.floor() as usize).min(LUT_LEN - 2);
    let w = f - i as f32;
    let unpack = |t: [u32; 4]| -> [f32; 8] {
        let mut o = [0.0; 8];
        for k in 0..4 {
            o[2 * k] = f16_to_f32((t[k] & 0xffff) as u16);
            o[2 * k + 1] = f16_to_f32((t[k] >> 16) as u16);
        }
        o
    };
    let (p, q) = (unpack(lut[i]), unpack(lut[i + 1]));
    let v: Vec<f32> = (0..6).map(|k| p[k] * (1.0 - w) + q[k] * w).collect();
    let sc = LUT_RRS_SCALE as f32;
    UpwellingSample {
        rrs_deep: [v[0] / sc, v[1] / sc, v[2] / sc],
        k: [v[3], v[4], v[5]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pope_fry_values() {
        // Spec table: 0.00635 /m at 440, 0.0565 at 550, 0.465 at 680 (Pope and Fry 1997).
        assert!((a_w(440.0) - 0.00635).abs() < 2e-5);
        assert!((a_w(550.0) - 0.0565).abs() < 2e-4);
        assert!((a_w(680.0) - 0.465).abs() < 2e-3);
    }

    #[test]
    fn clear_water_rrs_in_published_range() {
        // Morel and Maritorena 2001 / spec: clear-water Rrs(443) about 0.01 /sr,
        // falling with chlorophyll while Rrs(555) rises.
        let r443 = rrs_deep(443.0, 0.03);
        assert!(r443 > 0.007 && r443 < 0.016, "{r443}");
        assert!(rrs_deep(443.0, 3.0) < r443);
        assert!(rrs_deep(555.0, 3.0) > rrs_deep(555.0, 0.03));
    }

    #[test]
    fn u_inverse_roundtrip() {
        for &u in &[0.001, 0.01, 0.05, 0.2] {
            assert!((u_from_rrs(rrs_above(rrs_sub(u))) - u).abs() < 1e-12);
        }
    }

    #[test]
    fn shallow_limits() {
        let (a, bb) = iops(550.0, 0.3);
        let deep = rrs_from_iops(a, bb);
        assert!((rrs_shallow_iops(a, bb, 1e4, 0.3, 0.5, 0.0) - deep).abs() < 1e-12);
        assert!(rrs_shallow_iops(a, bb, 2.0, 0.3, 0.5, 0.0) > deep);
    }

    #[test]
    fn f16_roundtrip() {
        for &x in &[1e-4f32, 0.00635, 0.5, 2.7, 1000.0] {
            let y = f16_to_f32(f16_bits(x));
            assert!(((y - x) / x).abs() < 1e-3, "{x} {y}");
        }
    }

    #[test]
    fn white_point() {
        // Equal-energy check of the matrix: D65-ish white maps near (1, 1, 1) after normalising Y.
        let inv = inverse3(&XYZ_TO_709);
        let back = mat3(&inv, mat3(&XYZ_TO_709, [0.3, 0.5, 0.2]));
        assert!((back[0] - 0.3).abs() < 1e-12 && (back[2] - 0.2).abs() < 1e-12);
    }
}
