//! trees-conifer-0015: the **stand shader**. Woody stands (conifer, aspen, maple, oak, mountain
//! mahogany, riparian) seen from about 1 to 30 km, where a crown is under a few pixels, drawn
//! as a view- and light-dependent shading of the terrain pixel instead of as trees.
//!
//! Method (Bruneton and Neyret 2012, "Real-time realistic rendering and lighting of forests",
//! Computer Graphics Forum 31(2), section 6, the "shader-map"; after Strahler and Jupp 1990 and
//! Li and Strahler 1992): a pixel holds four parts, sunlit ground, shadowed ground, sunlit
//! crowns and shadowed crowns. With crowns as spheroids on a Boolean (Poisson) point process,
//! a vertical scaling makes them spheres and a rotation makes the slope horizontal; the
//! fractions then follow in closed form:
//!
//! - visible ground `Gv = exp(-lambda A sec(theta_v))`,
//! - visible and sunlit ground `kg = exp(-lambda A (sec(theta_v) + sec(theta_l) - O))`, `O` the
//!   overlap of the sun and view shadows of one crown (the LiSparse form, Wanner, Li and Strahler
//!   1995; Lucht et al. 2000), which gives the canopy hotspot,
//! - sunlit crowns: the visible crown area times the Lambert-sphere phase term and the chance
//!   that a visible crown point is not shaded by other crowns (conditional on being seen, so
//!   the hotspot holds for crowns too).
//!
//! Bruneton and Neyret replace the closed forms with tables measured on their tree models; this
//! first version keeps the closed forms (rule 9 of ADR 0010: the tables, when they come, are
//! renders of this layer's trees, trees-conifer-0008).
//!
//! Colour (rule 4, mean preservation): the crown body reflectance is derived from leaf optics
//! (semi-infinite canopy of single-scattering albedo omega: R = (1 - g) / (1 + g), g =
//! sqrt(1 - omega)); the ground reflectance under and between crowns is **solved** from the
//! terrain's measured albedo so that the stand at the albedo's own geometry (nadir view, sun at
//! the composite's noon zenith, diffuse share [`REF_DIFFUSE`], level ground) returns exactly that
//! albedo. Away
//! from that geometry the stand is darker or brighter as the physics says (shadows seen from the
//! side, hotspot with the sun behind the camera, crowns lit on north slopes).
//!
//! Clumping: crowns are clumped into stands and gaps by planet-fixed noise (ADR 0009) thresholded
//! at the clump occupancy `phi`; the cover inside clumps is `c / phi`, so the mean cover is the
//! ecology field's. The threshold is prefiltered by footprint exactly as snow-ice does it (ADR
//! 0010): unresolved octaves blend the clump membership toward its mean `phi`, and the pixel
//! radiance is the occupancy-weighted mixture of the in-clump stand and the gap.
//!
//! Layer boundary: this is ADR 0010 Amendment 1 point 3's stand material with its per-stand
//! texture, owned for now by trees-conifer (owner open in the ADR). It reads ecology's
//! community field through ecology's published Slang module and writes one shared texture,
//! `trees_conifer.stand`, which the app's material resolve mixes over terrain's shade.

pub mod near;
pub mod pass;

pub use pass::{FOREST_SURFACE, PASS_NAME, Stand, StandFrameInput};

use glam::Vec3;

/// ADR 0015 layer id of trees-conifer.
pub const LAYER_ID: u16 = 27;
/// Generator version of the clump noise (bump when its look changes).
pub const GENERATOR_VERSION: u32 = 1;
/// Natural Present world seed (same constant as `stw-clouds` and `stw-snow-ice`).
pub const NP_WORLD_SEED: u64 = 0x4e50_3139_3931_2030;

/// Diffuse share of the horizontal irradiance assumed for the measured albedo's geometry
/// (clear sky, sun 20 to 45 degrees from zenith: 0.1 to 0.2 in the visible; computed range,
/// UNVERIFIED for the composite's days).
pub const REF_DIFFUSE: f32 = 0.15;
/// Sun zenith of the measured albedo's geometry. MODIS NBAR is reported at the local solar
/// noon zenith of the composite (Schaaf et al. 2002), so the reference is noon of the albedo
/// set's window centre (terrain's `centre_doy`: 274 for the fall set v1, 173 for v2-june) at the
/// point's latitude: |latitude - declination|. Not the render date: the albedo was measured then.
pub fn ref_noon_zenith(lat_rad: f32, centre_doy: f32) -> f32 {
    (lat_rad - solar_declination(centre_doy)).abs()
}

/// Solar declination (rad) on day of year `doy` (Cooper 1969; within about 1 degree).
pub fn solar_declination(doy: f32) -> f32 {
    23.44f32.to_radians() * (std::f32::consts::TAU * (284.0 + doy) / 365.0).sin()
}
/// Highest cover inside a clump (a closed canopy still has gaps between crowns).
pub const MAX_CLUMP_COVER: f32 = 0.9;
/// Clump noise octaves: wavelength 2^(w - 8) m, 8 m (groups of crowns) to 256 m (stand
/// patches). Single crowns are the explicit crown term's ([`CROWN_CELL_M`]). The first cut ran
/// 16 to 512 m and read as camouflage blotches against vv014 (experiments.jsonl).
pub const OCT_W: std::ops::RangeInclusive<u32> = 11..=16;
/// Highest clump octave where cover is unmixed per pixel (trees-conifer-0018): 32 m, the
/// albedo's 30 m HLS pixel. Above it the measured cover map is the pattern; the 64 to 256 m
/// octaves only invented tan and dark blotches over it (gallery 1029).
pub const PIXEL_CLUMP_MAX_W: u32 = 13;
/// Amplitude grows as wavelength^OCT_EXPONENT (fBm; first cut, UNVERIFIED: to be fitted to the
/// stand-size spectrum of the reference photos).
pub const OCT_EXPONENT: f32 = 0.5;
/// Crown lattice cell (m, a power of two): crowns are jittered points of a planet-fixed 3D
/// lattice, at most one per cell area on the terrain plane; crowns of 1.8 to 4 m radius.
pub const CROWN_CELL_M: f32 = 4.0;
/// Crown radius in pixels over which the explicit crown term fades in (below: statistics only;
/// a crown under a pixel cannot be drawn without aliasing, ADR 0010).
pub const CROWN_RESOLVE_PX: [f32; 2] = [0.7, 2.0];

/// Spire crowns (trees-conifer-0032): exponent p of a conifer crown's profile
/// r(t) = R (1 - t)^p over the crown length, the mean of the near archetypes' species
/// (`near::CONIFERS`: 0.85, 1.0, 1.35, 1.1), so a distant crown has the envelope of the
/// instance that replaces it.
pub const SPIRE_PROFILE: f32 = 1.05;
/// Side-view width of a conifer's needle mass over its top-view radius: the near archetypes
/// splatted at 1 to 3 km (eval/spire_eval.py, L0) draw width / height 0.24 where their
/// envelope is 0.33 to 0.40, because the outer branch tips do not fill a pixel.
pub const SPIRE_NARROW: f32 = 0.7;
/// Half extent of a spire along the view in the terrain plane, in lattice cells, at most: the
/// view test visits one block of 27 cells per half (`crown_test`), each reaching one cell
/// around its point. Taller projections are shortened and widened, keeping their area.
pub const SPIRE_REACH_VIEW: f32 = 1.0;
/// The same for the shadow test along the sun: one block.
pub const SPIRE_REACH_SUN: f32 = 1.0;

/// Silhouette of an explicit crown seen along direction `w` (view or sun), in the plane
/// perpendicular to `w` (CPU twin of `spire_dims` / `spire_hit` in `shaders/stand.slang`).
/// The crown is a solid of revolution about the local up: a spire r(t) = R (1 - t)^p for
/// needle share `s` = 1, a spheroid for `s` = 0, blended between; its projection is the side
/// profile over the crown length plus the base disc foreshortened by `cz` = |w . up|. Scaled
/// uniformly so its area is pi rho^2: the crown term's Boolean cover is unchanged (rule 4).
#[derive(Clone, Copy, Debug)]
pub struct Spire {
    /// Base radius (across) and half height (along the projected up), metres.
    pub r: f32,
    pub hy: f32,
    /// |w . up|: the base disc's foreshortening.
    pub cz: f32,
    /// Needle share (1 spire, 0 spheroid).
    pub s: f32,
}

/// Profile radius at relative height t (0 base, 1 top) over the base radius.
pub fn spire_profile(t: f32, s: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let round = (4.0 * t * (1.0 - t)).sqrt();
    let spire = (1.0 - t).powf(SPIRE_PROFILE);
    round + (spire - round) * s
}

/// Dimensions of the silhouette (see [`Spire`]): crown radius `r` and half length `b` of the
/// stand form, needle share `s`, `wz` = w . up, area-equivalent radius `rho` (rv or rl),
/// `cos_p` = w . n (the plane's foreshortening along w), the lattice cell and the reach in
/// cells ([`SPIRE_REACH_VIEW`], [`SPIRE_REACH_SUN`]).
pub fn spire_dims(r: f32, b: f32, s: f32, wz: f32, rho: f32, cos_p: f32, cell: f32, reach_cells: f32) -> Spire {
    let cz = wz.abs().min(1.0);
    let su = (1.0 - cz * cz).max(0.0).sqrt();
    let rr = r * (1.0 + (SPIRE_NARROW - 1.0) * s);
    let hy = (b * su).max(1e-3);
    // area at unit scale: side profile (spire 2 / (p + 1), spheroid pi / 2 of 2 R 2 hy... ) plus
    // the half base disc below the profile
    let side = 4.0 * rr * hy * (std::f32::consts::FRAC_PI_4 + (1.0 / (SPIRE_PROFILE + 1.0) - std::f32::consts::FRAC_PI_4) * s);
    let base = 0.5 * std::f32::consts::PI * rr * rr * cz;
    let k = rho * (std::f32::consts::PI / (side + base)).sqrt();
    let (mut rx, mut h) = (rr * k, hy * k);
    // reach along the view in the plane: (h + rx cz) / cos_p
    let reach = reach_cells * cell * cos_p.max(0.05);
    if h + rx * cz > reach && h > 1e-4 {
        // shorten, widen across to keep the area (side ~ rx h)
        h *= (reach / (h + rx * cz)).max(0.1);
        // widen: solve rx for the area with the new h
        let a = 0.5 * std::f32::consts::PI * cz;
        let bq = 4.0 * h * (std::f32::consts::FRAC_PI_4 + (1.0 / (SPIRE_PROFILE + 1.0) - std::f32::consts::FRAC_PI_4) * s);
        let target = std::f32::consts::PI * rho * rho;
        rx = if a > 1e-6 { (-bq + (bq * bq + 4.0 * a * target).sqrt()) / (2.0 * a) } else { target / bq.max(1e-6) };
    }
    Spire { r: rx, hy: h, cz, s }
}

/// Whether the point (x across, y along the projected up, from the crown centre) lies in the
/// silhouette; returns (x / profile radius, t) when it does.
pub fn spire_hit(sp: &Spire, x: f32, y: f32) -> Option<(f32, f32)> {
    let t = (y + sp.hy) / (2.0 * sp.hy);
    if (0.0..=1.0).contains(&t) {
        let w = sp.r * spire_profile(t, sp.s);
        if x.abs() < w {
            return Some((x / w.max(1e-6), t));
        }
    }
    let yb = (y + sp.hy) / (sp.r * sp.cz).max(1e-6);
    if y < -sp.hy + 1e-6 || t < 0.5 {
        if x * x / (sp.r * sp.r) + yb * yb < 1.0 {
            return Some(((x / sp.r).clamp(-1.0, 1.0), t.max(0.0)));
        }
    }
    None
}

/// Radii of the explicit crown term (CPU twin of the shader's crown block): the stand's
/// fractions drawn as crowns. Crowns are kept with probability `pe` per lattice cell, the areal
/// density `lam` per m2 matching the Boolean model of the nadir cover `c_in` with crowns of
/// radius `r` (capped at one per cell). The view ellipses (projections of the crowns along the
/// view, radius `rv` across, `rv / cos` along) cover 1 - gv of the plane; the shadow ellipses
/// leave kg / gv of the visible ground lit (independent placement: Boolean model). Returns
/// (pe, rv, rl, tm), tm the membership threshold of clump occupancy `occ` ([`member_threshold`]).
/// The Boolean relation is corrected for the lattice's regularity ([`lattice_m`]).
pub fn crown_radii(c_in: f32, r: f32, gv: f32, kg: f32, cos_v: f32, cos_l: f32) -> (f32, f32, f32) {
    let cell2 = CROWN_CELL_M * CROWN_CELL_M;
    let lam = (-(1.0 - c_in.min(0.999)).ln() / (std::f32::consts::PI * r * r)).min(1.0 / cell2);
    let pe = lam * cell2;
    let cv = cos_v.max(0.05);
    let rv = (lattice_m(-(gv.max(1e-4)).ln(), pe) * cv / (std::f32::consts::PI * lam)).sqrt().min(CROWN_CELL_M * cv);
    let rl = if cos_l > 0.05 && kg > 1e-4 {
        (lattice_m(-((kg / gv.max(1e-4)).clamp(1e-4, 1.0)).ln(), pe) * cos_l / (std::f32::consts::PI * lam)).sqrt().min(CROWN_CELL_M * cos_l)
    } else {
        0.0
    };
    (pe, rv, rl)
}

/// Share of the plane the drawn crowns cover: view ellipses of radius `rv` (`rv / cos_v` along
/// the view) at `pe` per cell, members kept with `tm` ([`member_threshold`]); the Boolean
/// model with the lattice's regularity ([`lattice_m`]). CPU twin of `drawn_share` in
/// `shaders/stand.slang`.
pub fn drawn_share(pe: f32, rv: f32, cos_v: f32, tm: f32) -> f32 {
    let m = pe * tm * std::f32::consts::PI * rv * rv / (cos_v.max(0.05) * CROWN_CELL_M * CROWN_CELL_M);
    1.0 - (-(m + 0.4 * pe * tm * m * m)).exp()
}

/// Radiance of a ground pixel between member crowns (trees-conifer-0020). Thinning the crowns
/// by membership is not linear in their cover (Boolean model; oblique views see more member
/// crowns than occ x the stand's), so the ground takes up the difference: with drawn shares
/// `s1` (whole stand) and `s` (members), crown mean `c`, the stand's ground `g` and the open gap,
/// the pixel's mean luminance equals the clump blend's, occ [s1 c + (1 - s1) g] + (1 - occ) gap.
/// The ground keeps its own colour (the blend of g and gap) and only its luminance moves, by a
/// factor in [0.25, 4]: per channel the difference turned sparse ground magenta (vv014 A/B).
/// CPU twin of the ground in `shaders/stand.slang`.
pub fn member_ground(occ: f32, s1: f32, s: f32, c: [f32; 3], g: [f32; 3], gap: [f32; 3]) -> [f32; 3] {
    let y = |v: [f32; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    let wg = occ * (1.0 - s1);
    let base: [f32; 3] = std::array::from_fn(|k| (wg * g[k] + (1.0 - occ) * gap[k]) / (wg + 1.0 - occ).max(1e-4));
    let target = (occ * s1 * y(c) + wg * y(g) + (1.0 - occ) * y(gap) - s * y(c)) / (1.0 - s).max(1e-4);
    let k = (target / y(base).max(1e-6)).clamp(0.25, 4.0);
    base.map(|v| v * k)
}

/// Per-crown membership where crowns resolve (trees-conifer-0020): a crown in a clump's soft
/// edge is drawn whole or not at all, kept when its hash is under this threshold. Thinning the
/// crowns of density lam (nadir cover `c_in`, radius `r`, at most one per cell) by t leaves the
/// Boolean cover 1 - exp(-lam t pi r^2); t is chosen so that equals `occ` x `c_in`, the clump
/// blend's mean (rule 4; plain thinning by occ would overcover the edge: 0.68 for 0.45 at
/// c_in 0.9, occ 0.5). CPU twin of `member_threshold` in `shaders/stand.slang`.
pub fn member_threshold(occ: f32, c_in: f32, r: f32) -> f32 {
    let m = (-(1.0 - c_in.min(0.999)).ln()).min(std::f32::consts::PI * r * r / (CROWN_CELL_M * CROWN_CELL_M));
    if m < 1e-6 {
        return occ.clamp(0.0, 1.0);
    }
    (-(1.0 - occ.clamp(0.0, 1.0) * c_in.min(0.999)).ln() / m).min(1.0)
}

/// Boolean-model parameter m (cover 1 - exp(-m)) to draw on the jittered lattice: a jittered
/// lattice is more regular than Poisson points and covers more, measured (Monte Carlo, 4,000
/// points per case, pe 0.25 to 1, m 0.1 to 2.5) as an effective m' = m + 0.4 pe m^2 (within 0.03
/// of cover). Returns the m whose m' is `target`.
pub fn lattice_m(target: f32, pe: f32) -> f32 {
    let a = 0.4 * pe;
    if a < 1e-4 { target } else { (-1.0 + (1.0 + 4.0 * a * target).sqrt()) / (2.0 * a) }
}

/// Terrain control of the stands (shader step 3b): weight of the slope's relative equinox-noon
/// insolation ([`aspect_insolation`]) in the clump threshold (noise standard deviations per
/// unit; a 30 degree north face at 40.7 N, -0.43, moves the threshold by 1.3). Ecology:
/// Wasatch vegetation zones sit several hundred feet lower on north aspects (ecology README,
/// research 03). Set to 3 from the owner view and vv014 at the solved pose (gallery 1026, 1029, trees-conifer-0018; was 1.5).
pub const TOPO_INSOLATION: f32 = 3.0;

/// Aspect part of a slope's equinox-noon irradiance relative to level ground: tan(lat) n.south
/// (`south`: horizontal unit vector toward the equator side, i.e. geographic south). The
/// steepness part (cos slope - 1) is left out so the term averages to zero over aspects: with
/// it every steep slope read as shaded and the stands thickened on all mountains, darkening
/// the Wasatch front 25% at the owner view (trees-conifer-0017).
pub fn aspect_insolation(n: Vec3, south: Vec3, lat_rad: f32) -> f32 {
    lat_rad.clamp(-1.4, 1.4).tan() * n.dot(south)
}
/// The aspect term within a 30 m cell: normal `n` against the cell's plane `n30`. Used where
/// the measured June cover sets the stand, whose 30 m albedo already carries the cell's aspect
/// (rule 4); zero mean over the cell when `n30` is the cell's mean normal.
pub fn aspect_within(n: Vec3, n30: Vec3, south: Vec3, lat_rad: f32) -> f32 {
    aspect_insolation(n, south, lat_rad) - aspect_insolation(n30, south, lat_rad)
}
/// Ground spacing (m) of the concavity measure (gullies and draws a few crowns wide); 3 m of
/// depth below the neighbours' mean counts as one noise standard deviation (first cut).
pub const TOPO_SPACING_M: f32 = 30.0;
/// Slopes (degrees) over which stands fade out: Wasatch conifers stand on talus and ledges to
/// about 40 degrees; steeper ground is cliff (first cut, UNVERIFIED).
pub const CLIFF_SLOPE_DEG: [f32; 2] = [42.0, 55.0];

/// Half width of the clump edge in normalized noise units: 0.4 reads as density following the
/// terrain, 0.08 (the first cut) as camouflage blotches at 10 km (gallery 1026, 1029).
pub const EDGE_HALF_WIDTH: f32 = 0.4;
/// RMS of `gnoise3` values (snow-ice measured it: `layers/snow-ice/tests/cover.rs`).
pub const GNOISE3_RMS: f32 = 0.3046;
/// Sky visibility of an isolated crown's visible surface (upper half sees sky, lower half the
/// ground; computed for a sphere above a plane, rounded).
pub const CROWN_SKY: f32 = 0.55;

/// Woody growth forms drawn by the stand shader. Sizes are stand-grown means; sources in
/// `FORMS` comments; all UNVERIFIED as Wasatch stand means unless cited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub name: &'static str,
    /// Crown radius (m).
    pub r: f32,
    /// Crown half length (m), vertical semi-axis of the spheroid.
    pub b: f32,
    /// Crown centre height above ground (m).
    pub hc: f32,
    /// Leaf (needle) reflectance and transmittance in terrain's albedo bands (MODIS 1 / 4 / 3:
    /// 620-670, 545-565, 459-479 nm).
    pub leaf_r: [f32; 3],
    pub leaf_t: [f32; 3],
}

// Leaf optics: PROSPECT-D (Feret et al. 2017, Remote Sens. Environ. 193: 204-215; `prosail`
// 2.0.5), averaged over terrain's albedo bands; script `tools/leaf_optics.py`. Modelled, not
// measured for these species (no open Douglas fir, white fir, Gambel oak or bigtooth maple
// spectra with transmittance found; ECOSTRESS holds reflectance only).
// Needles: N 2.3, chlorophyll 45 ug/cm2, carotenoids 11, water 0.035 cm, dry matter 0.025 g/cm2
// (conifer needle ranges: Malenovsky et al. 2006, Norway spruce; LMA 200-300 g/m2).
const NEEDLE_R: [f32; 3] = [0.0631, 0.1652, 0.0437];
const NEEDLE_T: [f32; 3] = [0.0109, 0.0605, 0.0007];
// Broadleaves: N 1.6, chlorophyll 40, carotenoids 9, water 0.012, dry matter 0.006 (LOPEX93 and
// ANGERS medians for deciduous leaves, Feret et al. 2017).
const LEAF_R: [f32; 3] = [0.0523, 0.1391, 0.0419];
const LEAF_T: [f32; 3] = [0.0284, 0.1197, 0.0034];

/// Spruce-fir: AF and ES, 14 to 30 m, crown 50 to 70% of height, crown diameter 4 m stand-grown
/// (trees-conifer README, Silvics, Bechtold 2004).
pub const SPRUCE_FIR: Form = Form { name: "spruce-fir", r: 2.0, b: 6.0, hc: 10.0, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };
/// Douglas fir and white fir: 20 to 37 m, crown width / height 0.29 to 0.31 at DBH 30 cm (Bechtold 2004 with FVS).
pub const MIXED_CONIFER: Form = Form { name: "mixed conifer", r: 2.8, b: 7.0, hc: 13.0, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };
/// Limber, ponderosa, lodgepole pine.
pub const PINE: Form = Form { name: "pine", r: 2.5, b: 4.0, hc: 11.0, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };
/// Aspen with conifers (seral mix): between the two.
pub const ASPEN_CONIFER: Form = Form { name: "aspen-conifer", r: 2.3, b: 5.0, hc: 10.0, leaf_r: [0.05, 0.10, 0.04], leaf_t: [0.03, 0.075, 0.015] };
/// Quaking aspen: 12 to 15 m, narrow rounded crowns.
pub const ASPEN: Form = Form { name: "aspen", r: 2.2, b: 4.0, hc: 9.0, leaf_r: LEAF_R, leaf_t: LEAF_T };
/// Bigtooth maple ravine woodland: 5 to 10 m, clonal.
pub const MAPLE: Form = Form { name: "maple", r: 2.5, b: 2.5, hc: 4.5, leaf_r: LEAF_R, leaf_t: LEAF_T };
/// Gambel oak mottes, 2 to 5 m (trees-broadleaf README).
pub const OAK: Form = Form { name: "oak", r: 2.0, b: 1.8, hc: 2.2, leaf_r: LEAF_R, leaf_t: LEAF_T };
/// Curl-leaf mountain mahogany: 3 to 6 m, evergreen, small dark leaves.
pub const MAHOGANY: Form = Form { name: "mahogany", r: 1.8, b: 1.5, hc: 2.5, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };
/// Pinyon and juniper: 4 to 8 m, dense round crowns.
pub const PINYON_JUNIPER: Form = Form { name: "pinyon-juniper", r: 2.0, b: 2.0, hc: 3.0, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };
/// Riparian cottonwood and box elder galleries (trees-broadleaf README).
pub const RIPARIAN: Form = Form { name: "riparian", r: 4.0, b: 5.0, hc: 10.0, leaf_r: LEAF_R, leaf_t: LEAF_T };
/// Scattered trees in steppe, meadow and alpine communities (small Douglas fir, juniper).
pub const SCATTERED: Form = Form { name: "scattered", r: 2.0, b: 3.0, hc: 5.0, leaf_r: NEEDLE_R, leaf_t: NEEDLE_T };

/// Growth form of a community, from its LANDFIRE BpS name, and whether its shrub strata are
/// woody thickets tall enough to shade (oak, maple, mahogany) and count as crowns.
/// Share of a community's canopy that is deciduous (leaf-off in winter; ADR 0038 point 4):
/// riparian (cottonwood, box elder, willow), aspen, Gambel oak and bigtooth maple 1, aspen with
/// mixed conifer one half; conifers, pinyon-juniper, mountain mahogany (evergreen) and the
/// scattered shrubland 0.
pub fn deciduous_share(name: &str) -> f32 {
    let has = |s: &str| name.contains(s);
    if has("Aspen-Mixed Conifer") {
        0.5
    } else if has("Riparian") || has("Aspen") || has("Gambel Oak") || has("Maple") {
        1.0
    } else {
        0.0
    }
}

pub fn form_of(name: &str) -> (Form, bool) {
    let has = |s: &str| name.contains(s);
    if has("Riparian") {
        (RIPARIAN, false)
    } else if has("Aspen-Mixed Conifer") {
        (ASPEN_CONIFER, false)
    } else if has("Aspen") {
        (ASPEN, false)
    } else if has("Spruce-Fir") || has("Subalpine Limber") || has("Bristlecone") {
        (SPRUCE_FIR, false)
    } else if has("Mixed Conifer") || has("Douglas") {
        (MIXED_CONIFER, false)
    } else if has("Pine") {
        (PINE, false)
    } else if has("Gambel Oak") {
        (OAK, true)
    } else if has("Maple") {
        (MAPLE, true)
    } else if has("Mahogany") {
        (MAHOGANY, true)
    } else if has("Pinyon") || has("Juniper") {
        (PINYON_JUNIPER, false)
    } else {
        (SCATTERED, false)
    }
}

/// Body reflectance of a deep foliage volume of single-scattering albedo omega = rho + tau
/// (isotropic scatterers, two-stream: R = (1 - g) / (1 + g), g = sqrt(1 - omega)).
pub fn crown_reflectance(f: &Form) -> [f32; 3] {
    std::array::from_fn(|c| {
        let g = (1.0 - (f.leaf_r[c] + f.leaf_t[c])).max(0.0).sqrt();
        (1.0 - g) / (1.0 + g)
    })
}

/// Projected leaf (needle) area a sunbeam crosses on its way through one crown, m^2 per m^2.
/// Assumed, not measured: conifer crown LAI is about 4 to 8 per unit crown projection
/// (Jarvis and Leverenz 1983 give 5 to 10 for whole spruce stands), half of that projects on a
/// beam (G = 0.5), and a beam that reaches the far side crosses about half the crown depth.
pub const CROWN_PATH_LAI: f32 = 2.0;

/// Light a sunlit crown passes to its shaded side, per unit normal irradiance: single forward
/// scattering, t (1 - e^-L) e^-L/2 with L = [`CROWN_PATH_LAI`] (the beam is intercepted, a
/// share t goes on forward, and leaves through about half the path). The unscattered beam is
/// left out on purpose: it keeps its direction, so it lights what lies behind the crown, not
/// the crown as seen from elsewhere.
pub fn crown_transmittance(f: &Form) -> [f32; 3] {
    let l = CROWN_PATH_LAI;
    std::array::from_fn(|c| f.leaf_t[c] * (1.0 - (-l).exp()) * (-0.5 * l).exp())
}

/// Woody cover (fraction of ground, top view) of a community from its stratum cover (Q16):
/// trees, plus tall shrub and shrub where those are thickets (independent overlay).
pub fn woody_cover(cover_q16: &[u16; 8], thicket: bool) -> f32 {
    let q = |s: usize| cover_q16[s] as f32 / 65536.0;
    let tree = q(0);
    if thicket {
        let shrub = 1.0 - (1.0 - q(1)) * (1.0 - q(2));
        1.0 - (1.0 - tree) * (1.0 - shrub)
    } else {
        tree
    }
}

/// One community's June reflectance statistics from terrain's albedo set (terrain-0017,
/// `index.json` `metrics.community_june_hls`: HLS 30 m pixels inside the community's pure cells).
#[derive(Clone, Copy, Debug)]
pub struct JuneCommunity {
    pub id: u16,
    pub ndvi_p50: f32,
    pub median_rgb: [f32; 3],
}

/// NDVI of the open matrix between crowns in June: grass, forbs, sagebrush and soil (the
/// sagebrush steppe and big sagebrush communities' June p50, 0.27 and 0.26).
pub const NDVI_OPEN: f32 = 0.25;
/// NDVI of closed canopy in June (maple, aspen and mesic mixed conifer p50 0.75 to 0.78,
/// p90 0.80 to 0.85).
pub const NDVI_CLOSED: f32 = 0.80;
/// Cover never reaches 1 in a 500 m mean (gaps, rock, trails).
pub const MAX_JUNE_COVER: f32 = 0.95;

/// Woody cover from a community's median June NDVI: linear mixing of open matrix and closed
/// canopy (Gutman and Ignatov 1998 fractional vegetation cover, with the end members measured
/// in this table). Gambel oak shrubland (p50 0.35) gives 0.18, patchy oak (0.63) 0.68, maple
/// (0.78) 0.95, mesic mixed conifer (0.75) 0.91.
pub fn cover_from_ndvi(ndvi: f32) -> f32 {
    ((ndvi - NDVI_OPEN) / (NDVI_CLOSED - NDVI_OPEN)).clamp(0.0, MAX_JUNE_COVER)
}

/// Plausible reflectance of the ground the rule-4 solve leaves between crowns (rgb): from
/// shaded litter (low) to 1.6x the open matrix ([`OPEN_MATRIX_RGB`]; high). Above it the gaps
/// read cream or snow-like (gallery 1025, lead review).
pub const GAP_RANGE: [[f32; 3]; 2] = [[0.015, 0.015, 0.008], [0.157, 0.142, 0.083]];

/// Ground reflectance (rgb) the rule-4 solve gives a community at the reference geometry
/// (level ground, nadir view, noon sun at latitude `lat_rad` on day `centre_doy`), for its
/// albedo `a`, woody cover `c` and form; and whether any channel needed the common factor.
pub fn reference_gap(a: [f32; 3], c: f32, f: &Form, lat_rad: f32, centre_doy: f32) -> ([f32; 3], bool) {
    reference_gap_with(a, crown_reflectance(f), c, f, lat_rad, centre_doy)
}

/// [`reference_gap`] with crowns of reflectance `rho` (a community's fitted crowns).
pub fn reference_gap_with(a: [f32; 3], rho: [f32; 3], c: f32, f: &Form, lat_rad: f32, centre_doy: f32) -> ([f32; 3], bool) {
    let z0 = ref_noon_zenith(lat_rad, centre_doy);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let tau = crown_transmittance(f);
    let up = Vec3::Z;
    let mut clamped = false;
    let rg = std::array::from_fn(|ch| {
        let (_, rg, cl) = stand_radiance(a[ch], rho[ch], tau[ch], c, clump_occupancy(c), f, up, l0, up, up, ref_light(z0), l0);
        clamped |= cl;
        rg
    });
    (rg, clamped)
}

/// Reflectance of the open matrix between crowns on the mountain: June median of the Montane
/// Sagebrush Steppe-Mountain Big Sagebrush community (terrain-0017 table, id 6: grass, forbs
/// and big sagebrush). The valley steppe (id 0, 0.138/0.111/0.071) read cream between stands.
pub const OPEN_MATRIX_RGB: [f32; 3] = [0.098, 0.089, 0.052];

/// Latitude of the June table's area (terrain-0017 AOI, Wasatch front) for the reference sun.
pub const TABLE_LAT_DEG: f32 = 40.65;

/// Crown body reflectance (rgb) fitted to a community's June albedo `a` at cover `c`: the value
/// for which the rule-4 solve at the reference leaves the open-matrix colour
/// ([`OPEN_MATRIX_RGB`]) in the gaps. Leaf optics alone ([`crown_reflectance`]) are a lower
/// bound (no bark, branches or litter seen through the crown): with them closed maple and
/// conifer communities (albedo red 0.03 to 0.04 at cover 0.9) needed gaps of 0.4 to 1.4.
/// Bisection in [0.005, 0.5]; at cover below 0.05 the leaf optics stay (the fit is ill posed).
pub fn fit_crown_reflectance(a: [f32; 3], c: f32, f: &Form, centre_doy: f32) -> [f32; 3] {
    let leaf = crown_reflectance(f);
    if c < 0.05 {
        return leaf;
    }
    let z0 = ref_noon_zenith(TABLE_LAT_DEG.to_radians(), centre_doy);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let tau = crown_transmittance(f);
    let up = Vec3::Z;
    std::array::from_fn(|ch| {
        let gap = |rho: f32| {
            // Unclamped solve: ground reflectance as a function of the crown reflectance.
            let phi = clump_occupancy(c);
            let c_in = (c / phi.max(1e-6)).min(MAX_CLUMP_COVER);
            let r0 = ref_light(z0);
            let f0 = fractions(c_in, f, up, l0, up, up);
            let (qg, qc, qt) = stand_terms(&f0, r0, l0, up, up, a[ch]);
            let rt0 = terrain_term(r0, l0, up, up);
            (a[ch] * rt0 - phi * (rho * qc + tau[ch] * qt)) / (phi * qg + (1.0 - phi) * rt0).max(1e-6)
        };
        let (mut lo, mut hi) = (0.005f32, 0.5f32);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if gap(mid) > OPEN_MATRIX_RGB[ch] { lo = mid } else { hi = mid }
        }
        0.5 * (lo + hi)
    })
}

/// Woody cover unmixed from a community's albedo `a` with the form's crowns of reflectance
/// `rho`: the cover at which the rule-4 solve at the reference leaves the open-matrix colour
/// ([`OPEN_MATRIX_RGB`]) in the gaps, red and green averaged (the channels with crown / matrix
/// contrast). Bisection in [0, [`MAX_JUNE_COVER`]]; 0 where the albedo is at least the matrix.
pub fn unmix_cover(a: [f32; 3], rho: [f32; 3], f: &Form, centre_doy: f32) -> f32 {
    let z0 = ref_noon_zenith(TABLE_LAT_DEG.to_radians(), centre_doy);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let tau = crown_transmittance(f);
    let up = Vec3::Z;
    let gap = |c: f32| -> f32 {
        let phi = clump_occupancy(c);
        let c_in = (c / phi.max(1e-6)).min(MAX_CLUMP_COVER);
        let r0 = ref_light(z0);
        let f0 = fractions(c_in, f, up, l0, up, up);
        let rt0 = terrain_term(r0, l0, up, up);
        (0..2)
            .map(|ch| {
                let (qg, qc, qt) = stand_terms(&f0, r0, l0, up, up, a[ch]);
                (a[ch] * rt0 - phi * (rho[ch] * qc + tau[ch] * qt)) / (phi * qg + (1.0 - phi) * rt0).max(1e-6) / OPEN_MATRIX_RGB[ch]
            })
            .sum::<f32>()
            * 0.5
    };
    if gap(0.0) >= 1.0 {
        return 0.0;
    }
    let (mut lo, mut hi) = (0.0f32, MAX_JUNE_COVER);
    if gap(hi) < 1.0 {
        return hi;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if gap(mid) < 1.0 { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}

/// Reference albedo (rgb) of a stand of cover `c` with crowns `rho` and the open matrix
/// ([`OPEN_MATRIX_RGB`]) as ground: the forward model the rule-4 solve inverts (level ground,
/// nadir, noon sun of `centre_doy` at [`TABLE_LAT_DEG`]). The canopy fill depends on the
/// albedo itself, so it is iterated to a fixed point.
pub fn reference_albedo(c: f32, rho: [f32; 3], f: &Form, centre_doy: f32) -> [f32; 3] {
    let z0 = ref_noon_zenith(TABLE_LAT_DEG.to_radians(), centre_doy);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let tau = crown_transmittance(f);
    let up = Vec3::Z;
    let phi = clump_occupancy(c);
    let c_in = (c / phi.max(1e-6)).min(MAX_CLUMP_COVER);
    let r0 = ref_light(z0);
    let f0 = fractions(c_in, f, up, l0, up, up);
    let rt0 = terrain_term(r0, l0, up, up);
    std::array::from_fn(|ch| {
        let m = OPEN_MATRIX_RGB[ch];
        let mut a = m;
        for _ in 0..8 {
            let (qg, qc, qt) = stand_terms(&f0, r0, l0, up, up, a);
            a = (phi * (m * qg + rho[ch] * qc + tau[ch] * qt) + (1.0 - phi) * m * rt0) / rt0;
        }
        a
    })
}

/// Stand on rock (ADR 0025 rest class 1, trees-conifer-0024): the cover at which crowns of
/// reflectance `rho` over rock ground `a_r` average to the canopy end member `a_c` at the
/// reference geometry, matched on the cover table's luminance (red and green over the
/// matrix). Bisection, 10 steps, as `rock_stand_cover` in `shaders/stand.slang` (the canopy
/// fill there uses `a_c`, as here).
pub fn rock_stand_cover(rho: [f32; 3], tau: [f32; 3], f: &Form, a_c: [f32; 3], a_r: [f32; 3], lat_rad: f32, centre_doy: f32) -> f32 {
    let z0 = ref_noon_zenith(lat_rad, centre_doy);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let up = Vec3::Z;
    let r0 = ref_light(z0);
    let rt0 = terrain_term(r0, l0, up, up);
    let y = |a: [f32; 3]| a[0] / OPEN_MATRIX_RGB[0] + a[1] / OPEN_MATRIX_RGB[1];
    let target = y(a_c);
    let (mut lo, mut hi) = (0.0f32, MAX_JUNE_COVER);
    for _ in 0..10 {
        let c = 0.5 * (lo + hi);
        let a = rock_stand_albedo(c, rho, tau, f, a_c, a_r, r0, l0, rt0);
        if y(a) > target { lo = c } else { hi = c }
    }
    0.5 * (lo + hi)
}

/// Mean albedo of crowns over rock ground at cover `c` (reference light `r0` from `l0`).
#[allow(clippy::too_many_arguments)]
pub fn rock_stand_albedo(c: f32, rho: [f32; 3], tau: [f32; 3], f: &Form, a_c: [f32; 3], a_r: [f32; 3], r0: Light, l0: Vec3, rt0: f32) -> [f32; 3] {
    let up = Vec3::Z;
    // On rock no clumps (ADR 0025 amendment): the lidar mask places rock and crowns.
    let phi = 1.0;
    let c_in = c.min(MAX_CLUMP_COVER);
    let f0 = fractions(c_in, f, up, l0, up, up);
    std::array::from_fn(|ch| {
        let (qg, qc, qt) = stand_terms(&f0, r0, l0, up, up, a_c[ch]);
        (phi * (a_r[ch] * qg + rho[ch] * qc + tau[ch] * qt) + (1.0 - phi) * a_r[ch] * rt0) / rt0
    })
}

/// Entries of the per-community cover table ([`cover_table`]).
pub const COVER_TABLE_N: usize = 16;

/// Per-pixel unmixing table of a community: the reference albedo, red and green over the
/// matrix and averaged, at covers k / (N - 1) x [`MAX_JUNE_COVER`]. Made non-increasing (a
/// pixel's cover is the first entry at or below its own value; brighter than the matrix is 0).
pub fn cover_table(rho: [f32; 3], f: &Form, centre_doy: f32) -> [f32; COVER_TABLE_N] {
    let mut t = [0.0; COVER_TABLE_N];
    let mut last = f32::INFINITY;
    for (k, v) in t.iter_mut().enumerate() {
        let c = k as f32 / (COVER_TABLE_N - 1) as f32 * MAX_JUNE_COVER;
        let a = reference_albedo(c, rho, f, centre_doy);
        let y = 0.5 * (a[0] / OPEN_MATRIX_RGB[0] + a[1] / OPEN_MATRIX_RGB[1]);
        last = last.min(y);
        *v = last;
    }
    t
}

/// Cover of one pixel from its albedo `a` by the community's [`cover_table`]: 0 where the pixel
/// is at least as bright as the matrix (the residual stays in the ground: rock or soil),
/// linear between entries, at most [`MAX_JUNE_COVER`]. GPU twin in shaders/stand.slang.
pub fn pixel_cover(a: [f32; 3], t: &[f32; COVER_TABLE_N]) -> f32 {
    let y = 0.5 * (a[0] / OPEN_MATRIX_RGB[0] + a[1] / OPEN_MATRIX_RGB[1]);
    if y >= t[0] {
        return 0.0;
    }
    for k in 1..COVER_TABLE_N {
        if y >= t[k] {
            let u = (t[k - 1] - y) / (t[k - 1] - t[k]).max(1e-9);
            return (k as f32 - 1.0 + u) / (COVER_TABLE_N - 1) as f32 * MAX_JUNE_COVER;
        }
    }
    MAX_JUNE_COVER
}

/// Crown reflectance (rgb) anchored on a closed community's June median colour `anchor` at its
/// cover `anchor_cover`: per channel, the reflectance for which the forward model
/// ([`reference_albedo`]) reproduces the anchor. Anchors (trees-conifer-0018): mesic montane
/// mixed conifer for needle-leaf forms, bigtooth maple ravine woodland for broadleaf ones, both
/// over 97% of pixels at NDVI 0.5 or more; maple comes out lighter and yellower (June g/r 1.54
/// vs 1.44). Leaf optics alone gave crowns red 0.02 and too little cover on bright green
/// broadleaf slopes (vv014 at the solved pose, gallery 1029). Bisection in [0.005, 0.5].
pub fn anchored_crowns(anchor: [f32; 3], anchor_cover: f32, f: &Form, centre_doy: f32) -> [f32; 3] {
    let mut rho = crown_reflectance(f);
    for ch in 0..3 {
        let (mut lo, mut hi) = (0.005f32, 0.5f32);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            let mut r = rho;
            r[ch] = mid;
            if reference_albedo(anchor_cover, r, f, centre_doy)[ch] < anchor[ch] { lo = mid } else { hi = mid }
        }
        rho[ch] = 0.5 * (lo + hi);
    }
    rho
}

/// NDVI cover ([`cover_from_ndvi`]) from which a community counts as closed and anchors its
/// own crowns ([`anchored_crowns`]).
pub const CLOSED_COVER: f32 = 0.85;

/// Whether a form is needle-leaf (its crowns anchor on conifer, [`anchored_crowns`]).
/// Needle share of a form's crowns (trees-conifer-0034): 1 conifer spires, 0 rounded broadleaf
/// crowns, 0.5 the aspen-conifer seral mix.
pub fn needle_share(f: &Form) -> f32 {
    if is_needle(f) {
        1.0
    } else if f.name == ASPEN_CONIFER.name {
        0.5
    } else {
        0.0
    }
}

pub fn is_needle(f: &Form) -> bool {
    f.leaf_r == NEEDLE_R
}

/// Whether a gap reflectance lies in [`GAP_RANGE`].
pub fn gap_plausible(rg: [f32; 3]) -> bool {
    (0..3).all(|c| rg[c] >= GAP_RANGE[0][c] && rg[c] <= GAP_RANGE[1][c])
}

/// Clump occupancy for a mean cover `c`: sqrt(c), at least c / [`MAX_CLUMP_COVER`]. Sparse
/// woodland is more clumped than closed forest (first cut, UNVERIFIED: the dark-stand fraction
/// of the photos measures it).
pub fn clump_occupancy(c: f32) -> f32 {
    c.sqrt().max(c / MAX_CLUMP_COVER).min(1.0)
}

/// The four-part fractions of one stand (no clumping) for unit vectors `v` (surface to
/// camera), `l` (to the sun), `n` (ground normal) and `up` (local vertical). CPU twin of
/// `stand_fractions` in `shaders/stand.slang`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fractions {
    /// Visible ground.
    pub gv: f32,
    /// Visible and sunlit ground.
    pub kg: f32,
    /// Direct-sun term of the crowns per unit normal irradiance: visible crown area x the
    /// Lambert sphere's mean cos over it (2/3 Phi(xi)) x the chance it is not shaded by others.
    pub kc_dir: f32,
    /// Sky term of the crowns: visible crown area x crown sky visibility.
    pub kc_sky: f32,
    /// Sky visibility of the visible ground (ambient occlusion by crowns).
    pub dg: f32,
    /// Canopy-fill term of the crowns: visible crown area x the share of a crown's surroundings
    /// that is other canopy and ground rather than sky (1 - crown sky visibility).
    pub kc_fill: f32,
    /// Transmission term of the crowns per unit normal irradiance: visible crown area x the
    /// sphere's mean cos of the sun on its far side (2/3 Phi(pi - xi)) x the chance the crown is
    /// sunlit; times the crown transmittance it lights the shaded side seen against the sun.
    pub kc_tr: f32,
}

/// Cover per unit of sloped surface from the map-view cover `c` (what the satellites measure):
/// crowns stand per horizontal area, so a surface of slope cos `cos_slope` holds cos as many
/// per m2 (Boolean model, the crown count per horizontal area kept). [`fractions`] and the
/// crown lattice count per surface area. cos floored at 0.2 like the fractions' `ndz`.
pub fn surface_cover(c: f32, cos_slope: f32) -> f32 {
    1.0 - (1.0 - c.min(0.999)).powf(cos_slope.max(0.2))
}

/// `cover`: per unit of the surface `n` ([`surface_cover`] of the map-view cover).
pub fn fractions(cover: f32, f: &Form, v: Vec3, l: Vec3, n: Vec3, up: Vec3) -> Fractions {
    if cover <= 0.0 {
        return Fractions { gv: 1.0, kg: if l.dot(n) > 0.0 { 1.0 } else { 0.0 }, kc_dir: 0.0, kc_sky: 0.0, dg: 1.0, kc_fill: 0.0, kc_tr: 0.0 };
    }
    // Scale the vertical by s = r / b: spheroids become spheres of radius r. Directions
    // transform with S, normals with S^-1.
    let s = f.r / f.b;
    let sc = |d: Vec3, k: f32| (d + up * (d.dot(up) * (k - 1.0))).normalize();
    let v2 = sc(v, s);
    let l2 = sc(l, s);
    let n2 = sc(n, 1.0 / s);
    let ndz = n.dot(up).max(0.2);
    let la = -(1.0 - cover.min(0.999)).ln() * n2.dot(up).max(0.05) / ndz; // lambda' A
    let cv = v2.dot(n2).max(0.05);
    let cl = l2.dot(n2);
    let gv = (-la / cv).exp();
    let (kg, sec_l, o) = if cl > 0.0 {
        let cl = cl.max(0.05);
        let (sv, sl) = (1.0 / cv, 1.0 / cl);
        let (tv, tl) = ((sv * sv - 1.0).max(0.0).sqrt(), (sl * sl - 1.0).max(0.0).sqrt());
        let sin_prod = ((1.0 - cv * cv) * (1.0 - cl * cl)).max(1e-12).sqrt();
        let cphi = ((v2.dot(l2) - cv * cl) / sin_prod).clamp(-1.0, 1.0);
        let sphi = (1.0 - cphi * cphi).max(0.0).sqrt();
        let d2 = (tv * tv + tl * tl - 2.0 * tv * tl * cphi).max(0.0);
        let h_r = f.hc / f.b * n2.dot(up).max(0.05);
        let ct = (h_r * (d2 + (tv * tl * sphi).powi(2)).sqrt() / (sv + sl)).clamp(-1.0, 1.0);
        let t = ct.acos();
        let o = (t - t.sin() * ct) * (sv + sl) / std::f32::consts::PI;
        ((-la * (sv + sl - o)).exp(), sl, o)
    } else {
        (0.0, 20.0, 0.0)
    };
    let xi = v.dot(l).clamp(-1.0, 1.0).acos();
    let phase = (xi.sin() + (std::f32::consts::PI - xi) * xi.cos()) / std::f32::consts::PI;
    let mutual = mutual_lit(la, 1.0 / cv, sec_l, o);
    let kc_dir = (1.0 - gv) * mutual * (2.0 / 3.0) * phase;
    let kc_sky = (1.0 - gv) * CROWN_SKY * (-0.5 * la).exp();
    let kc_fill = (1.0 - gv) * (1.0 - CROWN_SKY * (-0.5 * la).exp());
    let dg = (-1.6 * la).exp();
    let xt = std::f32::consts::PI - xi;
    let phase_tr = (xt.sin() + (std::f32::consts::PI - xt) * xt.cos()) / std::f32::consts::PI;
    let kc_tr = if cl > 0.0 { (1.0 - gv) * mutual * (2.0 / 3.0) * phase_tr } else { 0.0 };
    Fractions { gv, kg: kg.min(gv), kc_dir, kc_sky, dg, kc_fill, kc_tr }
}

/// Chance that a visible crown point is sunlit through the other crowns: crown surface at
/// relative depth t below the canopy top (0 to 1) is seen with probability exp(-lambda A sv t)
/// and lit with exp(-lambda A (sv + sl - O) t) jointly (the same overlap O as the ground, so the
/// crowns show the hotspot); the mean over the visible depth profile is the ratio of the two
/// integrals (the layered-canopy argument of Kuusk 1985 and Li and Strahler 1992).
pub fn mutual_lit(la: f32, sv: f32, sl: f32, o: f32) -> f32 {
    let e = |x: f32| if x < 1e-4 { 1.0 - 0.5 * x } else { (1.0 - (-x).exp()) / x };
    let joint = la * (sv + sl - o).max(sv);
    (e(joint) / e(la * sv)).min(1.0)
}

/// Lighting of one channel in terrain's units: direct weight `s` (per unit normal irradiance),
/// sky weight `k`, sun visibility `vis`.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub s: f32,
    pub k: f32,
    pub vis: f32,
}

/// Terrain's own shading of unit albedo (the resolve's `den` with sun visibility).
pub fn terrain_term(lt: Light, l: Vec3, n: Vec3, up: Vec3) -> f32 {
    lt.s * l.dot(n).max(0.0) * lt.vis + lt.k * (0.6 + 0.4 * n.dot(up))
}

/// Stand radiance terms per unit ground and per unit crown reflectance.
/// Returns (ground, crown reflected, crown transmitted) per unit reflectance / transmittance.
pub fn stand_terms(fr: &Fractions, lt: Light, l: Vec3, n: Vec3, up: Vec3, a: f32) -> (f32, f32, f32) {
    let sky = lt.k * (0.6 + 0.4 * n.dot(up));
    let fill = canopy_fill(lt, l, up, a);
    let g = fr.kg * lt.s * l.dot(n).max(0.0) * lt.vis + fr.gv * fr.dg * sky + fr.gv * (1.0 - fr.dg) * fill;
    let c = fr.kc_dir * lt.s * lt.vis + fr.kc_sky * lt.k + fr.kc_fill * fill;
    (g, c, fr.kc_tr * lt.s * lt.vis)
}

/// One bounce inside the stand: the part of an element's surroundings that is not sky is other
/// crowns and ground, lit like the stand as a whole, so it sends the stand's albedo `a` times
/// the horizontal irradiance (direct with its visibility, plus sky). This is the light that
/// fills canopy shadows green-yellow instead of sky blue (first order of the canopy multiple
/// scattering, Kuusk 1985), with the measured albedo standing in for the stand's reflectance.
pub fn canopy_fill(lt: Light, l: Vec3, up: Vec3, a: f32) -> f32 {
    a * (lt.s * l.dot(up).max(0.0) * lt.vis + lt.k)
}

/// Reference lighting of the measured albedo: horizontal irradiance 1, diffuse share
/// [`REF_DIFFUSE`], sun at zenith `z0` ([`ref_noon_zenith`]; normal irradiance (1 - d) / cos).
pub fn ref_light(z0: f32) -> Light {
    let mu0 = z0.cos();
    Light { s: (1.0 - REF_DIFFUSE) / mu0, k: REF_DIFFUSE, vis: 1.0 }
}

/// One channel of the clumped stand: radiance for terrain albedo `a`, crown reflectance `rho_c`
/// and transmittance `tau_c` ([`crown_transmittance`]),
/// mean woody cover `c`, clump membership `occ` (its mean is [`clump_occupancy`]), the
/// current light and the reference sun direction `l0` (nadir view `up`). Returns
/// (radiance, ground reflectance used, ground clamped: a common factor then carries the mean).
#[allow(clippy::too_many_arguments)]
pub fn stand_radiance(a: f32, rho_c: f32, tau_c: f32, c: f32, occ: f32, f: &Form, v: Vec3, l: Vec3, n: Vec3, up: Vec3, lt: Light, l0: Vec3) -> (f32, f32, bool) {
    let phi = clump_occupancy(c);
    let c_in = (c / phi.max(1e-6)).min(MAX_CLUMP_COVER);
    let r0 = ref_light(l0.dot(up).clamp(-1.0, 1.0).acos());
    // The reference is level ground: terrain's albedo is a community mean fitted to 500 m
    // MODIS pixels without a slope term (terrain-0011), not a per-slope reflectance.
    let f0 = fractions(c_in, f, up, l0, up, up);
    let (qg, qc, qt) = stand_terms(&f0, r0, l0, up, up, a);
    let qc = qc + tau_c / rho_c.max(1e-6) * qt; // crown light per unit rho_c, transmission included
    let rt0 = terrain_term(r0, l0, up, up);
    // Measured albedo = stand at the reference geometry, averaged over the clump pattern: the
    // solve uses the area-mean occupancy phi (the albedo is a 500 m mean), the radiance below
    // the local membership `occ`, so clumps read dark and gaps bright around the same mean.
    let den = phi * qg + (1.0 - phi) * rt0;
    let rg_raw = (a * rt0 - phi * rho_c * qc) / den.max(1e-6);
    let rg = rg_raw.clamp(GROUND_MIN, GROUND_MAX);
    let clamped = rg != rg_raw;
    // Where the ground cannot carry the measured mean within its bounds, a common factor on
    // ground and crowns does (the mean holds, the crown / ground contrast stays the model's).
    let k = a * rt0 / (rg * den + phi * rho_c * qc).max(1e-9);
    let (rg, rho) = (rg * k, rho_c * k);
    let fr = fractions(surface_cover(c_in, n.dot(up)), f, v, l, n, up);
    let (tg, tc, tt) = stand_terms(&fr, lt, l, n, up, a);
    let lin = rg * tg + rho * (tc + tau_c / rho_c.max(1e-6) * tt);
    let tt0 = terrain_term(lt, l, n, up);
    let lgap = rg * tt0;
    // Rule 4 at this geometry too: the stand's clump-mean radiance equals the bare terrain's
    // (albedo x Lambert, what the coarser level shows), so the stand adds texture, not a
    // directional mean shift the terrain does not have (owner view, 10 km, grazing: the crowns
    // alone made the range 25 to 38% darker). One factor on ground and crowns.
    let kv = view_mean_factor(a * tt0, phi * lin + (1.0 - phi) * lgap);
    ((occ * lin + (1.0 - occ) * lgap) * kv, rg * kv, clamped)
}

/// Factor that brings the stand's clump-mean radiance `stand` to the bare terrain's `terrain`,
/// bounded to [`VIEW_MEAN_BOUNDS`] (where the terrain is unlit and the stand not, or the reverse).
pub fn view_mean_factor(terrain: f32, stand: f32) -> f32 {
    (terrain / stand.max(1e-9)).clamp(VIEW_MEAN_BOUNDS[0], VIEW_MEAN_BOUNDS[1])
}

/// Bounds of [`view_mean_factor`].
pub const VIEW_MEAN_BOUNDS: [f32; 2] = [0.25, 4.0];

/// Bounds of the solved ground reflectance under and between crowns (dark wet soil to bright
/// limestone and dry grass). Bounded per channel, so where the albedo is brighter than dark
/// crowns plus bright ground can make, the common factor takes over (debug mode 4 shows where).
pub const GROUND_MIN: f32 = 0.01;
pub const GROUND_MAX: f32 = 0.6;
