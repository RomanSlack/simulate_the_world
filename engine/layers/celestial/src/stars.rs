//! Stars: catalogue records, propagation to the simulation epoch, and
//! photometry in the engine's radiometric convention (task `celestial-0005`).
//!
//! **Propagation** is a port of ERFA `eraPmsafe` / `eraStarpm` (BSD-3-Clause,
//! derived from IAU SOFA): rigorous linear space motion with light-time and
//! the relativistic Doppler correction, so it reproduces ERFA to rounding.
//! Catalogue entries without a radial velocity use 0 km/s (the Hipparcos and
//! Tycho-2 catalogues carry none). That drops perspective acceleration, which
//! for the fastest nearby stars is under 1 arcsec over 35 years.
//!
//! **Photometry**: a star of Johnson V and B-V is drawn as a blackbody whose
//! synthetic B-V equals the catalogue value ("colour temperature"), scaled so
//! its synthetic V equals the catalogue V; its Rec.709 irradiance is that
//! spectrum through `spectral::integrate_rec709`. Synthetic photometry uses the
//! Bessell (1990, PASP 102, 1181) B and V passbands (photon counting). The zero
//! points are fixed by the Sun: the TSIS-1 spectrum must give V = -26.76
//! (Willmer 2018, ApJS 236, 47) and B-V = 0.653 (Ramirez et al. 2012, ApJ 752,
//! 5). Error of the blackbody shape, measured on the Sun (TSIS-1 vs a 0.653
//! colour-temperature blackbody at the same V): see `tests/stars.rs`.

use std::sync::OnceLock;

use glam::DVec3;

use crate::solar::sun_spectral_irradiance;
use crate::spectral::integrate_rec709;

// ---------------------------------------------------------------- catalogue

/// Which catalogue a star came from.
pub const SOURCE_HIPPARCOS: u8 = 1;
pub const SOURCE_TYCHO2: u8 = 2;
pub const SOURCE_SKY2000: u8 = 3;

/// One catalogue star, as written by `tools/build_stars.py`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatalogStar {
    /// HIP number, or TYC1*100000+TYC2 with TYC3 in `source` high bits for Tycho-2.
    pub id: u32,
    pub source: u8,
    /// ICRS right ascension and declination at `epoch_jd` (radians).
    pub ra: f64,
    pub dec: f64,
    /// Catalogue epoch (JD, TT).
    pub epoch_jd: f64,
    /// Proper motion in RA times cos(dec), and in Dec (mas/yr).
    pub pm_ra_cosdec_mas: f64,
    pub pm_dec_mas: f64,
    /// Parallax (mas; may be zero or negative in the catalogue).
    pub parallax_mas: f64,
    /// Radial velocity (km/s; 0 when unknown).
    pub rv_kms: f64,
    /// Johnson V and B-V (mag).
    pub v: f32,
    pub bv: f32,
}

const MAGIC: &[u8; 8] = b"STWSTARS";
const RECORD: usize = 72;

/// Parse a star file (`$STW_DATA/derived/celestial/stars_*.bin`): magic,
/// u32 version (1), u32 count, then `count` little-endian 72-byte records:
/// u32 id, u8 source, 3 pad, f64 ra, dec, epoch_jd, pm_ra_cosdec, pm_dec,
/// parallax, rv, f32 v, bv.
pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<CatalogStar>, String> {
    if bytes.len() < 16 || &bytes[..8] != MAGIC {
        return Err("not a STWSTARS file".into());
    }
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let f64_at = |o: usize| f64::from_le_bytes(bytes[o..o + 8].try_into().unwrap());
    let f32_at = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    if u32_at(8) != 1 {
        return Err(format!("unsupported version {}", u32_at(8)));
    }
    let n = u32_at(12) as usize;
    if bytes.len() != 16 + n * RECORD {
        return Err(format!("cut short or damaged, {} bytes, the header asks for {}", bytes.len(), 16 + n * RECORD));
    }
    Ok((0..n)
        .map(|i| {
            let o = 16 + i * RECORD;
            CatalogStar {
                id: u32_at(o),
                source: bytes[o + 4],
                ra: f64_at(o + 8),
                dec: f64_at(o + 16),
                epoch_jd: f64_at(o + 24),
                pm_ra_cosdec_mas: f64_at(o + 32),
                pm_dec_mas: f64_at(o + 40),
                parallax_mas: f64_at(o + 48),
                rv_kms: f64_at(o + 56),
                v: f32_at(o + 64),
                bv: f32_at(o + 68),
            }
        })
        .collect())
}

// ---------------------------------------------------------------- propagation

const DAYSEC: f64 = 86_400.0;
const DJY: f64 = 365.25;
const DAU: f64 = 149_597_870.7e3;
/// Speed of light (au/day), ERFA_DC.
const DC: f64 = DAYSEC / (DAU / 299_792_458.0);
const DR2AS: f64 = 206_264.806_247_096_36;
const MAS: f64 = std::f64::consts::PI / (180.0 * 3600.0 * 1000.0);

type Pv = [DVec3; 2];

fn s2pv(theta: f64, phi: f64, r: f64, td: f64, pd: f64, rd: f64) -> Pv {
    let (st, ct) = theta.sin_cos();
    let (sp, cp) = phi.sin_cos();
    let rcp = r * cp;
    let x = rcp * ct;
    let y = rcp * st;
    let rpd = r * pd;
    let w = rpd * sp - cp * rd;
    [
        DVec3::new(x, y, r * sp),
        DVec3::new(-y * td - w * ct, x * td - w * st, rpd * cp + sp * rd),
    ]
}

/// eraStarpv: catalogue coordinates to space motion (au, au/day). `pmr` is
/// dRA/dt (rad/yr), `pmd` dDec/dt (rad/yr), `px` arcsec, `rv` km/s.
fn starpv(ra: f64, dec: f64, pmr: f64, pmd: f64, px: f64, rv: f64) -> Pv {
    const PXMIN: f64 = 1e-7;
    const VMAX: f64 = 0.5;
    const IMAX: usize = 100;
    let w = if px >= PXMIN { px } else { PXMIN };
    let r = DR2AS / w;
    let rd = DAYSEC * rv * 1e3 / DAU;
    let mut pv = s2pv(ra, dec, r, pmr / DJY, pmd / DJY, rd);
    if pv[1].length() / DC > VMAX {
        pv[1] = DVec3::ZERO;
    }
    let x = pv[0].normalize();
    let vsr = x.dot(pv[1]);
    let usr = x * vsr;
    let ust = pv[1] - usr;
    let vst = ust.length();
    let betsr = vsr / DC;
    let betst = vst / DC;
    let (mut bett, mut betr) = (betst, betsr);
    let (mut d, mut del) = (0.0, 0.0);
    let (mut od, mut odel, mut odd, mut oddel) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..IMAX {
        d = 1.0 + betr;
        let w = betr * betr + bett * bett;
        del = -w / ((1.0 - w).sqrt() + 1.0);
        betr = d * betsr + del;
        bett = d * betst;
        if i > 0 {
            let dd = (d - od).abs();
            let ddel = (del - odel).abs();
            if i > 1 && dd >= odd && ddel >= oddel {
                break;
            }
            odd = dd;
            oddel = ddel;
        }
        od = d;
        odel = del;
    }
    let ut = ust * d;
    let ur = x * (DC * (d * betsr + del));
    pv[1] = ur + ut;
    pv
}

/// eraStarpm position part: the star's direction at epoch `ep2` (JD) given
/// catalogue data at `ep1` (JD). Returns (ra, dec) in radians.
/// Keeps ERFA's argument list so the port can be read against the original.
#[allow(clippy::too_many_arguments)]
fn starpm(
    ra: f64,
    dec: f64,
    pmr: f64,
    pmd: f64,
    px: f64,
    rv: f64,
    ep1: f64,
    ep2: f64,
) -> (f64, f64) {
    let pv1 = starpv(ra, dec, pmr, pmd, px, rv);
    let tl1 = pv1[0].length() / DC;
    let dt = ep2 - ep1;
    let p = pv1[0] + pv1[1] * (dt + tl1);
    let r2 = p.dot(p);
    let rdv = p.dot(pv1[1]);
    let v2 = pv1[1].dot(pv1[1]);
    let c2mv2 = DC * DC - v2;
    let tl2 = (-rdv + (rdv * rdv + c2mv2 * r2).sqrt()) / c2mv2;
    let p2 = pv1[0] + pv1[1] * (dt + (tl1 - tl2));
    (
        p2.y.atan2(p2.x).rem_euclid(std::f64::consts::TAU),
        p2.z.atan2(p2.x.hypot(p2.y)),
    )
}

/// Angular separation of two (ra, dec) points (radians), eraSeps.
fn seps(al: f64, ap: f64, bl: f64, bp: f64) -> f64 {
    let a = crate::earth::radec_to_unit(al, ap);
    let b = crate::earth::radec_to_unit(bl, bp);
    a.cross(b).length().atan2(a.dot(b))
}

impl CatalogStar {
    /// ICRS (ra, dec) at `epoch_jd` (JD TT), eraPmsafe semantics (parallax
    /// floored so that zero, negative or tiny parallaxes stay well behaved).
    pub fn radec_at(&self, epoch_jd: f64) -> (f64, f64) {
        const PXMIN: f64 = 5e-7;
        const F: f64 = 326.0;
        let pmr = self.pm_ra_cosdec_mas * MAS / self.dec.cos();
        let pmd = self.pm_dec_mas * MAS;
        let pm = seps(self.ra, self.dec, self.ra + pmr, self.dec + pmd) * F;
        let px = (self.parallax_mas * 1e-3).max(pm).max(PXMIN);
        starpm(
            self.ra,
            self.dec,
            pmr,
            pmd,
            px,
            self.rv_kms,
            self.epoch_jd,
            epoch_jd,
        )
    }

    /// ICRS unit vector at `epoch_jd`.
    pub fn dir_at(&self, epoch_jd: f64) -> DVec3 {
        let (ra, dec) = self.radec_at(epoch_jd);
        crate::earth::radec_to_unit(ra, dec)
    }

    /// Irradiance at the top of the atmosphere per Rec.709 channel (W m^-2).
    pub fn irradiance_rec709(&self) -> [f64; 3] {
        star_irradiance_rec709(self.v as f64, self.bv as f64)
    }
}

// ---------------------------------------------------------------- photometry

/// Bessell 1990 V passband (nm, relative response), via the SVO filter
/// service (Generic/Bessell.V).
#[rustfmt::skip]
const BESSELL_V: [(f64, f64); 24] = [
    (470.0, 0.000), (480.0, 0.030), (490.0, 0.163), (500.0, 0.458), (510.0, 0.780), (520.0, 0.967),
    (530.0, 1.000), (540.0, 0.973), (550.0, 0.898), (560.0, 0.792), (570.0, 0.684), (580.0, 0.574),
    (590.0, 0.461), (600.0, 0.359), (610.0, 0.270), (620.0, 0.197), (630.0, 0.135), (640.0, 0.081),
    (650.0, 0.045), (660.0, 0.025), (670.0, 0.017), (680.0, 0.013), (690.0, 0.009), (700.0, 0.000),
];

/// Bessell 1990 B passband (Generic/Bessell.B).
#[rustfmt::skip]
const BESSELL_B: [(f64, f64); 21] = [
    (360.0, 0.000), (370.0, 0.030), (380.0, 0.134), (390.0, 0.567), (400.0, 0.920), (410.0, 0.978),
    (420.0, 1.000), (430.0, 0.978), (440.0, 0.935), (450.0, 0.853), (460.0, 0.740), (470.0, 0.640),
    (480.0, 0.536), (490.0, 0.424), (500.0, 0.325), (510.0, 0.235), (520.0, 0.150), (530.0, 0.095),
    (540.0, 0.043), (550.0, 0.009), (560.0, 0.000),
];

/// Johnson V of the Sun (Willmer 2018) and B-V (Ramirez et al. 2012).
pub const SUN_V: f64 = -26.76;
pub const SUN_BV: f64 = 0.653;

fn passband(table: &[(f64, f64)], l: f64) -> f64 {
    if l <= table[0].0 || l >= table[table.len() - 1].0 {
        return 0.0;
    }
    let j = table.iter().position(|r| r.0 > l).unwrap();
    let (l0, s0) = table[j - 1];
    let (l1, s1) = table[j];
    s0 + (s1 - s0) * (l - l0) / (l1 - l0)
}

/// Photon-weighted mean spectral irradiance through a passband (W m^-2 nm^-1),
/// 0.5 nm steps.
fn band_mean(table: &[(f64, f64)], f: &impl Fn(f64) -> f64) -> f64 {
    let (mut num, mut den) = (0.0, 0.0);
    let (lo, hi) = (table[0].0, table[table.len() - 1].0);
    let n = ((hi - lo) * 2.0) as usize;
    for i in 0..n {
        let l = lo + (i as f64 + 0.5) * 0.5;
        let w = passband(table, l) * l;
        num += f(l) * w;
        den += w;
    }
    num / den
}

/// Synthetic (V, B-V) of a spectrum in W m^-2 nm^-1, on the zero points fixed
/// by the Sun.
pub fn synthetic_v_bv(f: impl Fn(f64) -> f64) -> (f64, f64) {
    let z = zero_points();
    let v = -2.5 * band_mean(&BESSELL_V, &f).log10() + z.0;
    let b = -2.5 * band_mean(&BESSELL_B, &f).log10() + z.1;
    (v, b - v)
}

fn zero_points() -> (f64, f64) {
    static ZP: OnceLock<(f64, f64)> = OnceLock::new();
    *ZP.get_or_init(|| {
        let fv = band_mean(&BESSELL_V, &sun_spectral_irradiance);
        let fb = band_mean(&BESSELL_B, &sun_spectral_irradiance);
        let zv = SUN_V + 2.5 * fv.log10();
        let zb = SUN_V + SUN_BV + 2.5 * fb.log10();
        (zv, zb)
    })
}

/// Planck spectral radiance shape at temperature `t` (arbitrary scale), per nm.
pub fn planck(l_nm: f64, t: f64) -> f64 {
    const C2: f64 = 1.438_776_877e7; // h c / k in nm K
    let l = l_nm * 1e-3; // um, keeps the numbers near 1
    1.0 / (l.powi(5) * ((C2 / (l_nm * t)).exp_m1()))
}

/// Colour table: for B-V from -0.5 to 3.0 in 0.01 steps, the blackbody
/// temperature with that synthetic B-V and the Rec.709 irradiance of a V = 0
/// star with that colour.
struct ColourTable {
    temps: Vec<f64>,
    rgb_v0: Vec<[f64; 3]>,
}

const BV_MIN: f64 = -0.5;
const BV_STEP: f64 = 0.01;
const BV_N: usize = 351;

fn colour_table() -> &'static ColourTable {
    static T: OnceLock<ColourTable> = OnceLock::new();
    T.get_or_init(|| {
        let bv_of = |t: f64| synthetic_v_bv(|l| planck(l, t)).1;
        let mut temps = Vec::with_capacity(BV_N);
        let mut rgb_v0 = Vec::with_capacity(BV_N);
        for i in 0..BV_N {
            let target = BV_MIN + i as f64 * BV_STEP;
            // B-V falls monotonically with T; bisect in ln T over 1,000 K..10^6 K.
            let (mut lo, mut hi) = (1_000f64.ln(), 1e6f64.ln());
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if bv_of(mid.exp()) > target {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let t = (0.5 * (lo + hi)).exp();
            let (v, _) = synthetic_v_bv(|l| planck(l, t));
            let scale = 10f64.powf(0.4 * v); // makes synthetic V = 0
            temps.push(t);
            rgb_v0.push(integrate_rec709(|l| planck(l, t) * scale));
        }
        ColourTable { temps, rgb_v0 }
    })
}

fn colour_lookup(bv: f64) -> (usize, f64) {
    let x = ((bv - BV_MIN) / BV_STEP).clamp(0.0, (BV_N - 1) as f64);
    let i = (x as usize).min(BV_N - 2);
    (i, x - i as f64)
}

/// Colour temperature (K) of a blackbody with synthetic B-V = `bv` (clamped
/// to -0.5..3.0; bluer than about B-V -0.35 the blackbody limit is reached).
pub fn colour_temperature(bv: f64) -> f64 {
    let t = colour_table();
    let (i, f) = colour_lookup(bv);
    t.temps[i] * (1.0 - f) + t.temps[i + 1] * f
}

/// Top-of-atmosphere irradiance per linear Rec.709 channel (W m^-2) of a
/// star with Johnson V and B-V. Blackbodies redder than B-V of about 2.9 fall
/// outside the Rec.709 gamut (negative blue); channels are clamped at zero.
pub fn star_irradiance_rec709(v: f64, bv: f64) -> [f64; 3] {
    let t = colour_table();
    let (i, f) = colour_lookup(bv);
    let s = 10f64.powf(-0.4 * v);
    [0, 1, 2].map(|c| ((t.rgb_v0[i][c] * (1.0 - f) + t.rgb_v0[i + 1][c] * f) * s).max(0.0))
}

// ---------------------------------------------------------------- HEALPix

/// HEALPix nested pixel index of unit vector `d` at `order` (nside = 2^order;
/// Gorski et al. 2005, ApJ 622, 759). The Milky Way map is order 8 in ICRS.
pub fn healpix_nest(order: u32, d: DVec3) -> u64 {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let nside = 1i64 << order;
    let ns = nside as f64;
    let z = d.z.clamp(-1.0, 1.0);
    let za = z.abs();
    let tt = d.y.atan2(d.x).rem_euclid(TAU) / FRAC_PI_2; // [0, 4)
    let (face, ix, iy);
    if za <= 2.0 / 3.0 {
        let t1 = ns * (0.5 + tt);
        let t2 = ns * (z * 0.75);
        let jp = (t1 - t2) as i64;
        let jm = (t1 + t2) as i64;
        let (ifp, ifm) = (jp >> order, jm >> order);
        face = if ifp == ifm {
            ifp | 4
        } else if ifp < ifm {
            ifp
        } else {
            ifm + 8
        };
        ix = jm & (nside - 1);
        iy = nside - (jp & (nside - 1)) - 1;
    } else {
        let ntt = (tt as i64).min(3);
        let tp = tt - ntt as f64;
        let tmp = ns * (3.0 * (1.0 - za)).sqrt();
        let jp = ((tp * tmp) as i64).min(nside - 1);
        let jm = (((1.0 - tp) * tmp) as i64).min(nside - 1);
        if z >= 0.0 {
            face = ntt;
            ix = nside - jm - 1;
            iy = nside - jp - 1;
        } else {
            face = ntt + 8;
            ix = jp;
            iy = jm;
        }
    }
    let spread = |v: i64| {
        let mut out = 0u64;
        for b in 0..order {
            out |= (((v as u64) >> b) & 1) << (2 * b);
        }
        out
    };
    ((face as u64) << (2 * order)) + spread(ix) + (spread(iy) << 1)
}

// ---------------------------------------------------------------- frames

/// IAU 2006 precession angles (Capitaine et al. 2003, A&A 412, 567, eq. 40;
/// IERS Conventions 2010 eq. 5.40 family): zeta_A, z_A, theta_A (radians) at
/// `t` Julian centuries TT from J2000.
fn precession_angles(t: f64) -> (f64, f64, f64) {
    let a = crate::earth::ARCSEC;
    let p = |c: [f64; 6]| c.iter().rev().fold(0.0, |acc, k| acc * t + k) * a;
    (
        p([
            2.650_545,
            2_306.083_227,
            0.298_849_9,
            0.018_018_28,
            -0.000_005_971,
            -0.000_000_317_3,
        ]),
        p([
            -2.650_545,
            2_306.077_181,
            1.092_734_8,
            0.018_268_37,
            -0.000_028_596,
            -0.000_000_290_4,
        ]),
        p([
            0.0,
            2_004.191_903,
            -0.429_493_4,
            -0.041_822_64,
            -0.000_007_089,
            -0.000_000_127_4,
        ]),
    )
}

/// Rotation from ICRS (frame bias of 23 mas ignored) to the true equator and
/// equinox of date: N(dpsi, deps) * P(t). Column-vector convention.
pub fn icrs_to_tod(t_centuries: f64, dpsi: f64, eps_mean: f64, eps_true: f64) -> glam::DMat3 {
    use glam::DMat3;
    let (zeta, z, theta) = precession_angles(t_centuries);
    let rz = |a: f64| DMat3::from_rotation_z(-a); // R3(a) in the IAU passive sense
    let ry = |a: f64| DMat3::from_rotation_y(-a);
    let rx = |a: f64| DMat3::from_rotation_x(-a);
    let p = rz(-z) * ry(theta) * rz(-zeta);
    let n = rx(-eps_true) * rz(-dpsi) * rx(eps_mean);
    n * p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_that_was_cut_short_says_so() {
        let mut b = MAGIC.to_vec();
        b.extend([1u32, 2].iter().flat_map(|v| v.to_le_bytes()));
        b.resize(16 + 2 * RECORD, 0);
        assert_eq!(parse_catalog(&b).map(|s| s.len()), Ok(2));
        assert!(parse_catalog(&b[..16 + RECORD]).err().unwrap().contains("cut short"));
    }

    #[test]
    fn healpix_matches_healpy() {
        // healpy 1.20.1 vec2pix(256, x, y, z, nest=True).
        #[rustfmt::skip]
        let cases: [([f64; 3], u64); 18] = [
            ([0.003033931306655539, 0.736797110260639, -0.676107102146101], 546117),
            ([-0.6323984977372046, -0.322856227729208, -0.7041562300201517], 694464),
            ([0.042087685075105526, 0.9378646231969613, -0.3444395089426308], 337206),
            ([-0.7153653745955425, 0.5647545804432578, 0.4114664563462483], 73358),
            ([0.11251663010909582, -0.9931591773409472, -0.031222690664738276], 485498),
            ([0.4397684526343243, -0.8501947872232488, -0.289434849052471], 781212),
            ([-0.6457060961328479, -0.4379615088444376, -0.625502481360051], 695401),
            ([-0.17846471749248885, -0.9621565782328234, 0.2059248978963709], 516195),
            ([0.061992342737848004, -0.07392795442362761, -0.9953349220220354], 721489),
            ([-0.9748101118994784, -0.08776654078450971, 0.20504214214947925], 444308),
            ([-0.8147480753327208, -0.25438825162287537, -0.5210299330920287], 702681),
            ([-0.518673443823403, 0.6803098518682638, -0.517838164027481], 641564),
            ([0.0, 0.0, 1.0], 65535),
            ([0.0, 0.0, -1.0], 524288),
            ([1.0, 0.0, 0.0], 289450),
            ([0.6, 0.8, 0.0], 371093),
            ([0.30000000000000043, 0.2000000000000003, 0.9327379053088813], 59232),
            ([0.10000000000000063, -0.20000000000000126, -0.9746794344808961], 723730),
        ];
        for (v, want) in cases {
            assert_eq!(healpix_nest(8, DVec3::from_array(v)), want, "{v:?}");
        }
    }

    #[test]
    fn sun_zero_points_round_trip() {
        let (v, bv) = synthetic_v_bv(sun_spectral_irradiance);
        assert!((v - SUN_V).abs() < 1e-9 && (bv - SUN_BV).abs() < 1e-9);
    }

    #[test]
    fn colour_temperature_is_monotonic_and_plausible() {
        let mut last = f64::INFINITY;
        for i in 0..BV_N {
            // Non-increasing: bluer than the blackbody limit (T -> infinity)
            // the bisection saturates at its 10^6 K bound.
            let t = colour_table().temps[i];
            assert!(t <= last);
            last = t;
        }
        // A blackbody with the B-V of an A0 star is hotter than the star's
        // effective temperature (about 9,600 K): its visible slope is steeper.
        // Measured: 13,950 K. The Sun's colour gives about 5,740 K.
        let t0 = colour_temperature(0.0);
        let ts = colour_temperature(SUN_BV);
        assert!((12_000.0..16_000.0).contains(&t0), "{t0}");
        assert!((5_200.0..6_500.0).contains(&ts), "{ts}");
    }
}
