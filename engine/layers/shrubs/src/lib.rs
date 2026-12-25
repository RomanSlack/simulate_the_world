//! `stw-shrubs`: woody plants from 0.5 m to about 6 m that are not trees (layer README).
//!
//! shrubs-0002 / shrubs-0004: one compute pass, `shrubs.surface`, per pixel of `vis.depth`:
//!
//! 1. the shrub canopy share s of the pixel's 38 m cell, bilinear between cell centres, from
//!    data-pipeline-0015's lidar cover (`tools/build_cover.py`): the 0.5 to 3 m share
//!    everywhere, plus the 3 to 6 m share where ecology's community is an oak, maple or
//!    mahogany thicket (ADR 0031, proposed). Outside the lidar box, ecology's shrub strata;
//! 2. thicket patches: planet-fixed fBm (ADR 0009, 2 to 64 m) plus a terrain shift (drainages
//!    and the aspect within the cell) thresholded so the patches cover s / c_in of the cell,
//!    c_in the canopy cover inside a patch; octaves under the footprint blend to that share
//!    (ADR 0010), so far views get the cell's expected cover, never a hashed swap;
//! 3. crowns where they resolve (radius over about 1 to 2 px): a jittered planet-fixed 3D
//!    lattice (2.4 m), one spheroid crown per cell, sized so the crowns cover c_in, shaded
//!    by the spheroid normal with a mean-1 texture (the patch's mean tone is kept), and
//!    their cast shadows on the ground between them;
//! 4. rule 4: the ground between the shrubs is solved from terrain's albedo so the cell's
//!    mean at the albedo's reference geometry is terrain's (canopy at the measured NEON REDB
//!    canopy reflectance, data-pipeline-0013).
//!
//! Output rgb is radiance in terrain shade units with `light.sun_vis` applied, a the weight
//! the resolve mixes it with over the rest (before the conifer stand).

pub mod near;
pub mod pass;

pub use pass::{PASS_NAME, SHRUBS_SURFACE, ShrubFrameInput, Shrubs};

use std::path::{Path, PathBuf};

/// ADR 0015 layer id of `shrubs` (procgen-core's table).
pub const LAYER_ID: u16 = 26;
/// Generator version of the clump noise and crown lattice (bump when their look changes).
pub const GENERATOR_VERSION: u32 = 1;
/// Natural Present world seed (same constant as the stand, clouds and snow-ice).
pub const NP_WORLD_SEED: u64 = 0x4e50_3139_3931_2030;

/// Crown lattice cell (m). Gambel oak clones: 1.6 to 5.5 stems per m^2 (Chalmers et al.
/// 2015), so a 2 m cell (a power of two of the 2^-8 m lattice units) holds one crown of
/// several stems; crown diameter 2.8 m at the
/// thicket's inside cover (computed below).
pub const CROWN_CELL_M: f32 = 2.0;
/// Canopy cover inside a thicket patch: oak clones 97.7% inside the clone (S14, computed from
/// the stem density); 0.92 leaves the deep gaps between crowns that the vv014 photo shows.
/// UNVERIFIED against the 1 m CHM (shrubs-0004 next step).
pub const THICKET_COVER_IN: f32 = 0.92;
/// Clump octaves w: wavelength 2^(w - 8) m, 2 to 64 m (clones 7 to 18 m across, 28 to 107 m
/// apart, Chalmers et al. 2015).
pub const OCT_W: std::ops::RangeInclusive<u32> = 9..=14;
/// Amplitude grows as wavelength^OCT_EXPONENT. Four 1 km NEON REDB canopy height tiles (1 m,
/// 2026-07, canopy over 0.5 m) fit 0.35 when the noise carries the whole pattern (squared log
/// error over 4 to 64 m bands 1.0, against 1.7 at 0 and 7.4 at -0.35). Here the terrain shift
/// below adds coarse clumping of its own, so the noise is flat (ADR 0122, UNVERIFIED as a sum).
pub const OCT_EXPONENT: f32 = 0.0;
/// RMS of procgen-core's gnoise3 (the stand's measured value).
pub const GNOISE3_RMS: f32 = 0.3046;
/// Patch edge half-width in units of the normalized noise.
pub const EDGE_HALF_WIDTH: f32 = 0.35;
/// Terrain shift of the patch threshold (noise standard deviations): concavity as depth over
/// ring spacing (12 m near, 4 px far), times this per 1 m at 12 m, so the patches run down
/// the drainages as stringers at every range; and the aspect within the cell (north faces
/// denser; the cell mean already carries the measured aspect effect, rule 4).
pub const TOPO_CONCAVITY: f32 = 1.2;
pub const TOPO_ASPECT: f32 = 2.0;
pub const CONCAVITY_SPACING_M: f32 = 12.0;
/// Crowns are drawn one by one from this radius in pixels (statistics below, blended).
pub const CROWN_RESOLVE_PX: [f32; 2] = [0.8, 1.6];
/// Sagebrush and rabbitbrush steppe: canopy cover of a sagebrush community where the lidar box
/// has less (the 2013 survey saw a city there), its clump share and the mean crown height (m).
/// Wyoming and basin big sagebrush stands hold 10 to 25% shrub cover (LANDFIRE BpS 11250).
pub const SAGE_COVER: f32 = 0.16;
pub const SAGE_OCC: f32 = 0.62;
pub const SAGE_H_M: f32 = 0.85;
/// Distance over which crowns pass from leaves (`shrubs.near`) to `shrubs.surface` (m).
pub const NEAR_FADE_M: [f32; 2] = [160.0, 110.0];
pub const SAGE_FADE_M: [f32; 2] = [90.0, 60.0];
/// Foothill zone (ADR 0095): full below the first height (ellipsoidal m), none above the second.
/// There the 3 to 6 m class is shrub canopy in every community and the canopy closes further
/// than the lidar measured, 1 - (1 - s)^(1 + ZONE_CLOSE).
pub const ZONE_M: [f32; 2] = [2150.0, 2450.0];
/// Below this (m) a sagebrush community is steppe whatever the lidar holds: the valley floor's
/// measured canopy is the city's street trees.
pub const FLOOR_M: f32 = 1480.0;
pub const ZONE_CLOSE: f32 = 0.8;
/// Steppe sagebrush as single plants, near and far. Off (train F3): torn black band where the near
/// crowns end, leaves too broad, pale at low sun. While off, the valley floor keeps bare grass.
pub const SAGE_ON: bool = false;
/// Ground reflectance bounds of the solved gap, relative to terrain's albedo.
pub const GAP_RATIO: [f32; 2] = [0.4, 1.8];
/// Soft ceiling of an opening's luminance on oak slopes, and how far its hue turns to cured
/// grass (ADR 0122). Whole cured steppe from above is 0.099 / 0.075 / 0.043 (optics lane).
pub const OPEN_Y_MAX: f32 = 0.105;
pub const OPEN_STRAW: f32 = 0.55;

/// Share of the foothill grass that is cured on a day of the year: green-up in March and April,
/// curing from late May to early July (cheatgrass and bunchgrass, UNVERIFIED dates).
pub fn grass_cured(day: u32) -> f32 {
    let s = |a: f32, b: f32| {
        let t = ((day as f32 - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    if day < 120 { 1.0 - s(75.0, 110.0) } else { s(148.0, 188.0) }
}

/// Canopy reflectance bounds relative to the measured canopy when the gap clamps.
pub const CANOPY_RATIO: [f32; 2] = [0.5, 2.0];

/// Measured canopy reflectance (Sentinel-2 B4 / B3 / B2 as linear r, g, b), NEON REDB
/// DP3.30006.002, 2026-07 flight, all canopy pixels per community (layer README table).
pub const THICKET_RGB: [f32; 3] = [0.025, 0.050, 0.024];
pub const MAHOGANY_RGB: [f32; 3] = [0.029, 0.054, 0.026];
/// PLACEHOLDER (shrubs-0007): sagebrush canopy, S14's leaf (splib07a 0.243 / 0.241 / 0.173)
/// times 0.5 for the canopy's own shade. Replace with measured bench canopy reflectance.
pub const SAGE_RGB: [f32; 3] = [0.12, 0.12, 0.087];

/// Mean height (m) of a lidar height class, for the crown height.
pub const H_SHRUB_LOW_M: f32 = 1.3; // 0.5 to 2 m
pub const H_2_3_M: f32 = 2.5;
pub const H_3_6_M: f32 = 4.5;
/// Over 6 m in thicket communities: bigtooth maple and box elder to about 10 m (UNVERIFIED
/// class mean, to be read from the CHM's distribution).
pub const H_GT6_M: f32 = 9.0;

/// The shrub form of an ecology community (by its BpS name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShrubForm {
    /// No shrub stratum drawn by this layer.
    None,
    /// Gambel oak and bigtooth maple: clonal thickets; the 3 to 6 m class is shrub canopy.
    Thicket,
    /// Curl-leaf mountain mahogany: thickets on rocky ground, same rule.
    Mahogany,
    /// Sagebrush and other shrublands: the 0.5 to 3 m class only.
    Sage,
}

pub fn form_of(name: &str) -> ShrubForm {
    let has = |s: &str| name.contains(s);
    if has("Gambel Oak") || has("Maple") {
        ShrubForm::Thicket
    } else if has("Mahogany") {
        ShrubForm::Mahogany
    } else if has("Sagebrush") || has("Shrubland") || has("Shrub Steppe") || has("Greasewood") || has("Salt Desert") || has("Semi-Desert") {
        ShrubForm::Sage
    } else {
        ShrubForm::None
    }
}

/// Communities whose woody canopy this layer draws in full (the stand leaves them, ADR 0031).
pub fn draws_canopy(name: &str) -> bool {
    matches!(form_of(name), ShrubForm::Thicket | ShrubForm::Mahogany)
}

/// float4 rows per community in the forms table.
pub const FORM_STRIDE: usize = 2;

/// Per community id ([`FORM_STRIDE`] rows): (thicket 1 / 0, fallback cover, shrub form code,
/// 0), (canopy reflectance rgb, 0). Fallback cover (outside the lidar box): ecology's shrub
/// strata 1 - (1 - tall)(1 - shrub), with the tree stratum for thickets (their "trees" are
/// oak and maple). Form code: 0 none, 1 thicket, 2 mahogany, 3 sage.
pub fn forms_table() -> Vec<[f32; 4]> {
    let comms = stw_ecology::table::communities();
    let n = comms.iter().map(|c| c.id as usize + 1).max().unwrap_or(0);
    let table = stw_ecology::table::cover_table();
    let mut out = vec![[0.0f32; 4]; n * FORM_STRIDE];
    for c in comms {
        if c.nonvegetated {
            continue;
        }
        let form = form_of(&c.name);
        let (code, rgb) = match form {
            ShrubForm::None => continue,
            ShrubForm::Thicket => (1.0, THICKET_RGB),
            ShrubForm::Mahogany => (2.0, MAHOGANY_RGB),
            ShrubForm::Sage => (3.0, SAGE_RGB),
        };
        let thicket = matches!(form, ShrubForm::Thicket | ShrubForm::Mahogany);
        let cover = table.get(c.id as usize).map_or(0.0, |q| fallback_cover(q, thicket));
        let i = c.id as usize * FORM_STRIDE;
        out[i] = [thicket as u32 as f32, cover, code, 0.0];
        out[i + 1] = [rgb[0], rgb[1], rgb[2], 0.0];
    }
    out
}

/// First row of [`ref_table`] in the shader's `forms` buffer (community ids have 10 bits).
pub const REF_AT: usize = 1024 * FORM_STRIDE;
/// Its axes: sqrt(1 - cover) from 0 to 1, and log2(crown radius / half height) from -3.5 to 2.5.
pub const REF_COVERS: usize = 64;
pub const REF_SHAPES: usize = 32;

/// `veg_view` at the albedo's reference geometry, where eye, ground normal and vertical are one
/// and the sun stands 20 degrees off it: light factor on the ground, then direct (leaves 0.35)
/// and sky light per visible crown. Cover and crown shape are all it depends on there; the mean
/// over the sun's azimuth takes out what the 12 point disc adds.
pub fn ref_stand(cover: f32, shape: f32) -> [f32; 3] {
    let (c, s) = (cover.clamp(1e-3, 0.995) as f64, shape as f64);
    let la = -(1.0 - c).ln();
    let cos_ref = 0.9397f64;
    let sin_ref = (1.0 - cos_ref * cos_ref).sqrt();
    let cl = cos_ref * s / (sin_ref * sin_ref + (cos_ref * s).powi(2)).sqrt();
    let sl = (1.0 - cl * cl).sqrt();
    let secs = 1.0 + 1.0 / cl;
    let t = (sl / cl / secs).min(1.0).acos();
    let kg = (-la * (secs - (t - t.sin() * t.cos()) * secs / std::f64::consts::PI)).exp().min(1.0 - c);
    let dg: f64 = [(0.8873, 0.493), (0.5, 0.444), (0.1127, 0.063)].iter().map(|&(m, w): &(f64, f64)| w * (-la * (m * m * s * s + 1.0 - m * m).sqrt() / (m * s)).exp()).sum();
    let dg = dg.max(1e-20).powf(0.95 - 0.3 * ((s - 0.33) / 0.42).clamp(0.0, 1.0));
    let blockers = |z: f64, c: f64, s: f64| {
        let q = (1.0 - z * z).max(0.0).sqrt();
        0.5 * (if z >= s { 2.0 * q } else { (1.0 + c * q - z * s) / c }) * q
    };
    let span = (5.0 / la).powf(2.0 / 3.0).min(2.0);
    let cd = 0.5 * s / (0.25 * s * s + 0.75).sqrt();
    let (mut seen, mut dir, mut sky) = (0.0, 0.0, 0.0);
    for (gu, wu) in [(-0.8611363f64, 0.34785485f64), (-0.33998104, 0.65214515), (0.33998104, 0.65214515), (0.8611363, 0.34785485)] {
        for (gw, ww) in [(-0.7745967f64, 0.5555556f64), (0.0, 0.8888889), (0.7745967, 0.5555556)] {
            let u = 1.0 - span * 0.5 * (1.0 - gu);
            let hw = (1.0 - u * u).max(0.0).sqrt();
            let w = hw * gw;
            let disc = u * u + w * w;
            let z = (1.0 - disc).max(0.0).sqrt();
            let pv = (-la * disc).exp() * wu * ww * hw;
            let pj = pv * (-la * (blockers(z, cl, sl) - disc).max(0.0)).exp();
            let len = (disc + z * z * s * s).sqrt().max(1e-9);
            let across = disc.sqrt() * sin_ref / len;
            let c: f64 = (0..64).map(|k| z * s * cos_ref / len + across * ((k as f64 + 0.5) * std::f64::consts::PI / 32.0).cos()).map(|c| if c > 0.0 { c } else { -0.35 * c }).sum::<f64>() / 64.0;
            seen += pv;
            dir += pj * c;
            sky += pv * 0.5 * (1.0 + z * s / len) * (-la * (blockers(z, cd, (1.0 - cd * cd).sqrt()) - disc).max(0.0)).exp();
        }
    }
    [(0.85 * kg / (1.0 - c) + 0.15 * dg) as f32, (dir / seen) as f32, (sky / seen) as f32]
}

/// [`ref_stand`] on [`REF_COVERS`] x [`REF_SHAPES`] nodes.
pub fn ref_table() -> Vec<[f32; 4]> {
    (0..REF_COVERS * REF_SHAPES)
        .map(|k| {
            let x = (k / REF_SHAPES) as f32 / (REF_COVERS - 1) as f32;
            let r = ref_stand(1.0 - x * x, 2f32.powf(-3.5 + 6.0 * (k % REF_SHAPES) as f32 / (REF_SHAPES - 1) as f32));
            [r[0], r[1], r[2], 0.0]
        })
        .collect()
}

/// Ecology's cover strata (q16: tree, tall shrub, shrub, ...) to this layer's canopy share.
pub fn fallback_cover(q16: &[u16], thicket: bool) -> f32 {
    let q = |s: usize| q16.get(s).copied().unwrap_or(0) as f32 / 65536.0;
    let shrub = 1.0 - (1.0 - q(1)) * (1.0 - q(2));
    if thicket { 1.0 - (1.0 - q(0)) * (1.0 - shrub) } else { shrub }
}

/// Canopy share of a cell from its lidar texel (r 0.5-3 m, g 3-6 m, b over 6 m, shares) and
/// the community's thicket weight: thicket communities give this layer all their woody canopy
/// (the stand leaves them), others the 0.5 to 3 m share only. CPU twin of the shader's s_lidar.
pub fn canopy_share(r: f32, g: f32, b: f32, thicket: f32) -> f32 {
    (r + (g + b) * thicket).min(1.0)
}

/// Lidar class heights (m), the shader's H_CLASS: 0.5-2, 2-3, 3-6, over 6.
pub const H_CLASS: [f32; 4] = [H_SHRUB_LOW_M, H_2_3_M, H_3_6_M, H_GT6_M];

/// Class shares of the drawn canopy (normalised) from a texel: (0.5-2, 2-3, 3-6, over 6).
pub fn class_shares(r: f32, g: f32, b: f32, h23: f32, thicket: f32) -> [f32; 4] {
    let q = [(r - h23).max(0.0), h23, g * thicket, b * thicket];
    let t: f32 = q.iter().sum::<f32>().max(1e-4);
    q.map(|x| x / t)
}

/// Mean crown height and the shadow-weighted height E[h^2] / E[h] (m); twin of hbar, hshadow.
pub fn crown_heights(q: [f32; 4]) -> (f32, f32) {
    let hbar: f32 = (0..4).map(|k| q[k] * H_CLASS[k]).sum();
    let h2: f32 = (0..4).map(|k| q[k] * H_CLASS[k] * H_CLASS[k]).sum();
    (hbar, h2 / hbar.max(0.1))
}

/// Jittered-lattice correction (the stand's `lattice_m`): the mean crown count m per cell
/// whose Boolean coverage 1 - exp(-target) a jittered lattice with keep probability pe gives.
pub fn lattice_m(target: f32, pe: f32) -> f32 {
    let a = 0.4 * pe;
    if a < 1e-4 { target } else { (-1.0 + (1.0 + 4.0 * a * target).sqrt()) / (2.0 * a) }
}

/// What the cell and community give a point: the shader's cover block, CPU twin for `near`.
pub struct Site {
    pub sage: bool,
    pub occ_mean: f32,
    pub c_in: f32,
    /// Existence factor of a crown inside a patch.
    pub keep: f32,
    /// Cumulative height class shares and the mean crown height (m).
    pub cum: [f32; 3],
    pub hbar: f32,
    /// Mean crown radius (m).
    pub rc: f32,
}

impl Site {
    /// Forms rows 0 of the two communities, the first one's weight, the lidar cell, the height.
    pub fn of(f: [[f32; 4]; 2], w0: f32, cv: Option<[f32; 4]>, h_m: f32) -> Option<Site> {
        let w = [w0, 1.0 - w0];
        let sum = |g: &dyn Fn(&[f32; 4]) -> f32| w[0] * g(&f[0]) + w[1] * g(&f[1]);
        let any = sum(&|r| (r[2] > 0.5) as u32 as f32);
        let thicket = sum(&|r| r[0]);
        let sage = sum(&|r| (r[2] > 2.5) as u32 as f32);
        let t = ((h_m - ZONE_M[0]) / (ZONE_M[1] - ZONE_M[0])).clamp(0.0, 1.0);
        let vw = cv.is_some() as u32 as f32;
        let [r, g, b, h23] = cv.unwrap_or_default();
        let zone = (1.0 - t * t * (3.0 - 2.0 * t)) * if vw > 0.0 { 1.0 } else { thicket };
        let thk = thicket / any.max(1e-3);
        let tall = thk.max(zone);
        let sl = 1.0 - (1.0 - (r + g * tall + b * thk).min(0.98)).powf(1.0 + ZONE_CLOSE * zone);
        let s = if cv.is_some() { sl } else { 1.0 - (1.0 - sum(&|r| r[1] * r[0]).min(0.98)).powf(1.0 + ZONE_CLOSE * zone) };
        let floor = sage > 0.5 && h_m < FLOOR_M;
        if !SAGE_ON && floor {
            return None;
        }
        if SAGE_ON && (s < SAGE_COVER * sage || floor) {
            // open sagebrush steppe: measured cover below the community's
            return Some(Site { sage: true, occ_mean: SAGE_OCC, c_in: SAGE_COVER / SAGE_OCC, keep: 1.0, cum: [1.0; 3], hbar: SAGE_H_M, rc: 0.5 });
        }
        if s <= 0.005 {
            return None;
        }
        let dense = thk.max(zone);
        let occ_mean = (s.sqrt() + (s / THICKET_COVER_IN - s.sqrt()) * dense).clamp(s, 1.0);
        let c_in = (s / occ_mean).min(0.995);
        let q = if cv.is_some() { [(r - h23).max(0.0), h23, g * tall, b * thk] } else { [1.0 - thicket, 0.0, thicket, 0.0] };
        let tq = q.iter().sum::<f32>().max(1e-4);
        let q = q.map(|x| x / tq);
        Some(Site { sage: false, occ_mean, c_in, keep: 1.0, cum: [q[0], q[0] + q[1], q[0] + q[1] + q[2]], hbar: (0..4).map(|k| q[k] * H_CLASS[k]).sum(), rc: crown_radius_cells(c_in) * CROWN_CELL_M })
    }
}

/// One lattice crown: height, radius and colour factor; twin of the shader's `crowns_along`.
pub struct Crown {
    pub h: f32,
    pub r: f32,
    pub tint: [f32; 3],
    pub sage: bool,
}

impl Crown {
    /// Cell, its two hashes, the lattice seed, the site, the patch probability and margin z - zt.
    pub fn of(c: [i32; 3], hs: [u32; 3], h2: [u32; 3], seed: [u32; 3], site: &Site, pp: f32, margin: f32) -> Crown {
        let u24 = |x: u32| (x >> 8) as f32 / 16_777_216.0;
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let step = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let k: [u32; 3] = std::array::from_fn(|i| ((c[i] + (h2[i] & 7) as i32) >> 3) as u32 ^ [seed[1], seed[2], seed[0]][i]);
        let cl = stw_procgen_core::noise::pcg3d(k);
        let vary = 0.75 + 0.5 * (hs[1] & 1023) as f32 / 1023.0;
        let tone = u24(cl[1]);
        let lum = (0.80 + 0.40 * u24(cl[2])) * (0.86 + 0.28 * ((hs[1] >> 10) & 1023) as f32 / 1023.0);
        if site.sage {
            let h = SAGE_H_M * (0.55 + 0.9 * u24(hs[2]));
            return Crown { h, r: h * (0.55 + 0.25 * vary), tint: [lum; 3], sage: true };
        }
        let uh = if ((h2[1] >> 3) & 255) < 170 { u24(cl[0]) } else { u24(hs[2]) };
        let i = (0..3).find(|&i| uh < site.cum[i]).unwrap_or(3);
        let h = H_CLASS[i] * vary * mix(0.45, 1.0, step(0.3, 0.9, pp)) * mix(0.70, 1.20, step(0.0, 1.6, margin));
        let r = (site.rc * (h / site.hbar.max(0.5)).sqrt()).min(1.4 * CROWN_CELL_M);
        Crown { h, r, tint: [lum * (0.90 + 0.20 * tone), lum * (0.98 + 0.04 * tone), lum * (1.04 - 0.10 * tone)], sage: false }
    }
}

/// Share of the ground whose canopy is this layer's in the foothill zone; twin of the shader's.
pub fn shrub_owns(ecef: glam::DVec3, tall_share: f32) -> f32 {
    use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};
    let (oct, _) = pass::seeds();
    let sd = oct[1].2;
    let p = LatticePoint3::from_metres(ecef.to_array());
    let z: f32 = (0..3u32)
        .map(|o| gnoise3(&p, 13 + o, &OctaveSeed3 { s: sd.s.map(|x| x.wrapping_add((o + 1).wrapping_mul(0x9e37_79b9))), off: sd.off }).v)
        .sum::<f32>()
        / GNOISE3_RMS
        / 3f32.sqrt();
    let p = 1.0 - (1.3 * tall_share).clamp(0.02, 0.98);
    let zt = (2.0 * p - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851;
    1.0 - 0.5 * ((0.851 * (z - zt) / 0.1).tanh() + 1.0)
}

/// Crown radius (in cells) that covers `c_in` of the plane with one crown per cell.
pub fn crown_radius_cells(c_in: f32) -> f32 {
    let m = lattice_m(-(1.0 - c_in.min(0.995)).ln(), 1.0);
    (m / std::f32::consts::PI).sqrt()
}

/// Ground between the shrubs, solved so the cell's mean at the albedo's reference geometry is
/// terrain's albedo `a` (rule 4): a = s A + (1 - s) a_gap k_ref, k_ref the ground's mean
/// light at the reference relative to open ground (cast shadows of the shrubs). Returns
/// (a_gap, canopy reflectance used): the gap within [`GAP_RATIO`] x a; where that clamps the
/// canopy takes the rest within [`CANOPY_RATIO`]. CPU twin of `solve_gap` in the shader.
pub fn solve_gap(a: f32, s: f32, canopy: f32, k_ref: f32) -> (f32, f32) {
    if s < 1e-4 {
        return (a, canopy);
    }
    let k = k_ref.max(0.05);
    let open = 1.0 - s;
    let gap = if open > 1e-3 { ((a - s * canopy) / (open * k)).clamp(GAP_RATIO[0] * a, GAP_RATIO[1] * a) } else { a };
    let c = ((a - open * k * gap) / s).clamp(CANOPY_RATIO[0] * canopy, CANOPY_RATIO[1] * canopy);
    (gap, c)
}

/// Sunlit share of the ground between crowns (Boolean model): a ground point not under a
/// crown is shadowed by the crowns whose shadows reach it; for spheroid crowns of cover
/// c_in the shadow area beyond the crown's own footprint is (1 / cos(theta) - 1) of it.
pub fn gap_sunlit(c_in: f32, cos_sun: f32) -> f32 {
    let k = (1.0 / cos_sun.max(0.15) - 1.0).max(0.0);
    (1.0 - c_in.min(0.995)).powf(k)
}

/// The per-cell lidar placement statistics (`tools/build_cover.py`, data-pipeline-0015).
pub struct ShrubCover {
    pub face: u32,
    pub ci0: u32,
    pub cj0: u32,
    pub ni: u32,
    pub nj: u32,
    /// RGBA8 per cell (little-endian u32: r low byte), row-major j then i; `tools/build_cover.py`.
    pub texels: Vec<u32>,
}

impl ShrubCover {
    pub fn default_dir() -> PathBuf {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        std::env::var_os("STW_SHRUBS_COVER").map(PathBuf::from).unwrap_or_else(|| data.join("derived/shrubs/cover/v2"))
    }

    pub fn open(dir: &Path) -> Result<Self, String> {
        let idx: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("index.json")).map_err(|e| format!("{}: {e}", dir.display()))?)
            .map_err(|e| e.to_string())?;
        if idx["format"].as_str() != Some("stw-shrubs-cover/2") || idx["level"].as_u64() != Some(18) {
            return Err(format!("{}: not stw-shrubs-cover/2 at level 18", dir.display()));
        }
        let g = |k: &str| idx[k].as_u64().map(|v| v as u32).ok_or(format!("index.json: no {k}"));
        let (face, ci0, cj0, ni, nj) = (g("face")?, g("ci0")?, g("cj0")?, g("ni")?, g("nj")?);
        let bytes = std::fs::read(dir.join("cover.bin")).map_err(|e| format!("cover.bin: {e}"))?;
        if bytes.len() != (ni * nj * 4) as usize {
            return Err(format!("cover.bin: {} bytes, expected {}", bytes.len(), ni * nj * 4));
        }
        let texels = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(Self { face, ci0, cj0, ni, nj, texels })
    }

    /// Whether a point of the foothill zone is this layer's woody canopy rather than a conifer
    /// grove (ADR 0095; the app drops near conifers there). CPU twin of `zone * shrub_owns` in
    /// the shader at full resolution, with the cover of the point's own cell.
    pub fn owns(&self, ecef: glam::DVec3) -> bool {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(ecef);
        let (key, _) = stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 18);
        let Some([r, g, b, _]) = self.cell(key.face as u32, key.i, key.j) else { return false };
        let t = ((h as f32 - ZONE_M[0]) / (ZONE_M[1] - ZONE_M[0])).clamp(0.0, 1.0);
        let zone = 1.0 - t * t * (3.0 - 2.0 * t);
        zone * shrub_owns(ecef, b / (r + g + b).max(0.02)) > 0.5
    }

    /// Texel of level-18 cell (ci, cj) on `face` as shares (0.5-3 m, 3-6 m, over 6 m, 2-3 m);
    /// None outside the grid or without data.
    pub fn cell(&self, face: u32, ci: u32, cj: u32) -> Option<[f32; 4]> {
        if face != self.face || ci < self.ci0 || cj < self.cj0 || ci - self.ci0 >= self.ni || cj - self.cj0 >= self.nj {
            return None;
        }
        let t = self.texels[((cj - self.cj0) * self.ni + (ci - self.ci0)) as usize];
        (t != 0).then(|| [(t & 255) as f32 / 255.0, ((t >> 8) & 255) as f32 / 255.0, ((t >> 16) & 255) as f32 / 255.0, ((t >> 24) & 127) as f32 / 127.0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_by_name() {
        assert_eq!(form_of("Rocky Mountain Gambel Oak-Mixed Montane Shrubland"), ShrubForm::Thicket);
        assert_eq!(form_of("Rocky Mountain Bigtooth Maple Ravine Woodland"), ShrubForm::Thicket);
        assert_eq!(form_of("Inter-Mountain Basins Curl-leaf Mountain Mahogany Woodland and Shrubland"), ShrubForm::Mahogany);
        assert_eq!(form_of("Inter-Mountain Basins Montane Sagebrush Steppe"), ShrubForm::Sage);
        assert_eq!(form_of("Rocky Mountain Subalpine Mesic-Wet Spruce-Fir Forest and Woodland"), ShrubForm::None);
        let t = forms_table();
        assert!(t.chunks(FORM_STRIDE).filter(|r| r[0][2] == 1.0).count() >= 2, "oak and maple thickets in the table");
    }

    #[test]
    fn crown_radius_covers_c_in() {
        // The jittered lattice with this radius covers c_in (the stand's lattice_m fit).
        let r = crown_radius_cells(THICKET_COVER_IN);
        assert!(r > 0.6 && r < 0.8, "{r}");
        let m = std::f32::consts::PI * r * r;
        let cover = 1.0 - (-(m + 0.4 * m * m)).exp();
        assert!((cover - THICKET_COVER_IN).abs() < 1e-3, "{cover}");
    }

    #[test]
    fn gap_solve_keeps_the_mean() {
        for &(a, s, k) in &[(0.06f32, 0.46f32, 0.85f32), (0.04, 0.9, 0.7), (0.1, 0.1, 1.0), (0.02, 0.6, 0.8)] {
            let (gap, c) = solve_gap(a, s, THICKET_RGB[1], k);
            let mean = s * c + (1.0 - s) * k * gap;
            assert!((mean - a).abs() < 1e-5 || gap <= GAP_RATIO[0] * a + 1e-6 || c >= CANOPY_RATIO[1] * THICKET_RGB[1] - 1e-6, "{a} {s} {k}: {mean}");
        }
    }

    #[test]
    fn heights_from_classes() {
        let q = class_shares(0.2, 0.26, 0.10, 0.14, 1.0);
        assert!((q.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        let (hbar, hs) = crown_heights(q);
        assert!(hbar > 3.0 && hbar < 6.0 && hs > hbar, "{hbar} {hs}");
        assert!((canopy_share(0.2, 0.26, 0.1, 1.0) - 0.56).abs() < 1e-6);
        assert!((canopy_share(0.2, 0.26, 0.1, 0.0) - 0.2).abs() < 1e-6);
    }

    /// One sage crown in four is a rabbitbrush (`hs.y >> 30`). Its brightness must not follow
    /// from that choice: with shared bits every rabbitbrush was in the darkest quarter.
    #[test]
    fn rabbitbrush_is_not_darker_than_sagebrush() {
        let site = Site { sage: true, occ_mean: 1.0, c_in: 0.2, keep: 1.0, rc: 1.0, hbar: 1.0, cum: [1.0; 3] };
        let (mut sum, mut n) = ([0f64; 2], [0u32; 2]);
        for i in 0..40_000 {
            let hs = stw_procgen_core::noise::pcg3d([i, 7, 11]);
            let h2 = stw_procgen_core::noise::pcg3d(hs);
            let rabbit = (hs[1] >> 30 == 0) as usize;
            sum[rabbit] += Crown::of([i as i32, 0, 0], hs, h2, [1, 2, 3], &site, 1.0, 1.0).tint[0] as f64;
            n[rabbit] += 1;
        }
        let ratio = (sum[1] / n[1] as f64) / (sum[0] / n[0] as f64);
        assert!((ratio - 1.0).abs() < 0.01, "rabbitbrush {ratio:.3} times as bright as sagebrush");
        // The shader's twin reads the same bits.
        let src = include_str!("../shaders/shrubs.slang");
        assert!(src.contains("float((hs.y >> 10u) & 1023u) / 1023.0") && src.contains("(hs.y >> 30u) == 0u"));
    }

    #[test]
    fn gap_sunlit_limits() {
        assert!((gap_sunlit(0.5, 1.0) - 1.0).abs() < 1e-6);
        assert!(gap_sunlit(0.92, 0.5) < 0.1);
    }

    /// The shader repeats these constants: near and far crowns must agree on them.
    #[test]
    fn shader_constants_match() {
        let src = include_str!("../shaders/shrubs.slang");
        let get = |name: &str| -> Vec<f32> {
            let line = src.lines().find(|l| l.starts_with("static const") && l.contains(&format!(" {name} = "))).unwrap_or_else(|| panic!("{name} not in shrubs.slang"));
            let v = line.split_once('=').unwrap().1.split(';').next().unwrap();
            v.replace("float2(", "").replace("float4(", "").replace(')', "").split(',').map(|x| x.trim().parse().unwrap()).collect()
        };
        assert!(src.contains(&format!("static const bool SAGE_ON = {SAGE_ON};")));
        assert_eq!(get("SAGE_COVER"), [SAGE_COVER]);
        assert_eq!(get("SAGE_OCC"), [SAGE_OCC]);
        assert_eq!(get("SAGE_H_M"), [SAGE_H_M]);
        assert_eq!(get("NEAR_FADE_M"), NEAR_FADE_M);
        assert_eq!(get("SAGE_FADE_M"), SAGE_FADE_M);
        assert_eq!(get("ZONE_M"), ZONE_M);
        assert_eq!(get("ZONE_CLOSE"), [ZONE_CLOSE]);
        assert_eq!(get("FLOOR_M"), [FLOOR_M]);
        assert_eq!(get("H_CLASS"), H_CLASS);
        assert_eq!(get("OPEN_Y_MAX"), [OPEN_Y_MAX]);
        assert_eq!(get("OPEN_STRAW"), [OPEN_STRAW]);
        for (name, v) in [("REF_AT", REF_AT), ("REF_COVERS", REF_COVERS), ("REF_SHAPES", REF_SHAPES)] {
            assert!(src.contains(&format!("static const uint {name} = {v}u;")), "{name}");
        }
        assert!(forms_table().len() <= REF_AT);
    }

    /// Against the shader's full `veg_view` at the reference geometry, mean of 24 sun azimuths
    /// (evaluated outside the crate), and the table read between its nodes against `ref_stand`.
    #[test]
    fn ref_stand_is_veg_view() {
        for (cover, shape, want) in [(0.1, 0.6, [0.9316, 0.5086, 0.7552]), (0.3, 1.0, [0.8757, 0.6522, 0.8309]), (0.6, 2.0, [0.8309, 0.8222, 0.9337]), (0.9, 0.6, [0.2996, 0.6851, 0.7709]), (0.99, 3.5, [0.6251, 0.9285, 0.9939])] {
            let got = ref_stand(cover, shape);
            for k in 0..3 {
                assert!((got[k] - want[k]).abs() < 3e-3, "cover {cover} shape {shape} [{k}]: {} for {}", got[k], want[k]);
            }
        }
        let t = ref_table();
        let mut worst = 0f32;
        for k in 0..2000u32 {
            let (cover, shape) = (0.005 + 0.99 * ((k * 7919) % 2000) as f32 / 2000.0, 2f32.powf(-3.0 + 5.0 * k as f32 / 2000.0));
            let (x, y) = ((1.0 - cover).sqrt() * (REF_COVERS - 1) as f32, (shape.log2() + 3.5) / 6.0 * (REF_SHAPES - 1) as f32);
            let (i, j) = (x as usize, y as usize);
            let (u, v) = (x - i as f32, y - j as f32);
            let at = |i: usize, j: usize, c: usize| t[i * REF_SHAPES + j][c];
            let want = ref_stand(cover, shape);
            for c in 0..3 {
                let got = (at(i, j, c) * (1.0 - u) + at(i + 1, j, c) * u) * (1.0 - v) + (at(i, j + 1, c) * (1.0 - u) + at(i + 1, j + 1, c) * u) * v;
                worst = worst.max((got - want[c]).abs());
            }
        }
        assert!(worst < 8e-3, "table error {worst}");
    }

    #[test]
    fn grass_cures_once_a_year() {
        assert_eq!((grass_cured(20), grass_cured(115), grass_cured(140), grass_cured(200), grass_cured(360)), (1.0, 0.0, 0.0, 1.0, 1.0));
        assert!((0.1..0.4).contains(&grass_cured(163)) && (0.6..0.95).contains(&grass_cured(177)));
    }

    #[test]
    fn site_rules() {
        let sage = [1.0, 0.2, 3.0, 0.0];
        let s = Site::of([[0.0, 0.2, 3.0, 0.0], sage], 1.0, None, 1300.0);
        assert_eq!(s.is_some(), SAGE_ON, "sage steppe outside the lidar box");
        assert!(s.is_none_or(|s| s.sage && (s.occ_mean * s.c_in - SAGE_COVER).abs() < 1e-6));
        // foothill zone: a conifer community's 3 to 6 m canopy is thicket; above it, it is not
        let conifer = [[0.0; 4]; 2];
        let cell = Some([0.2, 0.26, 0.1, 0.1]);
        let low = Site::of(conifer, 1.0, cell, 1600.0).expect("thicket");
        let high = Site::of(conifer, 1.0, cell, 2600.0).expect("low shrubs");
        assert!(!low.sage && low.hbar > high.hbar && low.occ_mean * low.c_in > high.occ_mean * high.c_in);
        assert!(Site::of(conifer, 1.0, None, 1600.0).is_none());
    }

    #[test]
    fn near_handover_covers_every_crown_once() {
        for sage in [false, true] {
            assert_eq!(near::near_fade(sage, 1.0), 1.0);
            assert_eq!(near::near_fade(sage, 500.0), 0.0);
        }
        for i in 0..1000u32 {
            let u = near::near_u(stw_procgen_core::noise::pcg3d([i, 7, 9]));
            assert!((0.0..1.0).contains(&u));
        }
    }
}
