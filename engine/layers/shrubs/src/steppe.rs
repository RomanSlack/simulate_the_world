//! `shrubs.steppe`: sagebrush, rabbitbrush, bitterbrush, snowberry and serviceberry as grown
//! plants from arm's length to 300 m (ADR 0126). `grow.rs` grows a few individuals per species
//! once; every plant on the ground is one of them, turned and scaled. The steppe crowns of the
//! layer's lattice (`Site`, `Crown`) are these plants, so `shrubs.surface` draws the same ones
//! farther out. Levels: the first k leaves in hash order at sqrt(full / k) times their size and
//! the k thickest pieces of wood, so a plant keeps its leaf area, shape and colour as it recedes.
//! Output as `shrubs.near`: into `trees_broadleaf.surface` and `vis.depth`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, DVec4, Vec3};
use rayon::prelude::*;
use stw_ecology::{CommunityField, field::W_WATER};
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic, normal_to_key};
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};

use crate::grow::{GRID, KINDS, Kind, Leaf, Plant, Seg, VARIANTS, grow, leaf};
use crate::near::{HeightFn, NearInput, Raster, TREES_SUN, TREES_SURFACE, ground_within, near_u, up_of};
use crate::*;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/steppe.spv"));
pub const STEPPE_PASS: &str = "shrubs.steppe";
pub const SUN_PASS: &str = "shrubs.steppe_sun";

/// Leaves drawn per squared pixel of plant height.
const LEAVES_PER_PX2: f32 = 0.8;
const MIN_LEAVES: f32 = 22.0;
/// Plants with a leaf longer than this many pixels get cut leaf shapes.
const SHAPE_PX: f32 = 3.0;
const LEVELS: usize = 12;
const MAX_PLANTS: usize = 1 << 16;
/// Plants within this distance cast into the trees' sun depth map (25 cm texels, 256 m).
const CASTER_M: f32 = 200.0;
/// Community id of a cell without data (ecology's state word).
const NODATA: u32 = 1023;
const CASTER_LEAVES: [f32; 2] = [110.0, 26.0];
/// The placement re-runs when the camera has moved this far (m).
const REPLACE_M: f64 = 32.0;
const APPLY_AFTER_FRAMES: u64 = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Inst {
    /// Base relative to the camera (ECEF m), height scale.
    pub pos: [f32; 4],
    /// Ground vertical (ECEF), radial scale.
    pub up: [f32; 4],
    /// Colour factor; w leaves of the plant at this size.
    pub tint: [f32; 4],
    /// Yaw (cos, sin), leaves drawn, wood pieces drawn.
    pub rot: [f32; 4],
    /// Hash; individual; 1: cut leaf shapes; bits of the closure around it.
    pub id: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Frame {
    view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    wind_field: stw_wind::FieldRows,
    /// Per leaf type: share present, share turned.
    season: [[f32; 4]; 16],
}

/// GPU row per individual: radius, height, density at texel 1, kind; first leaf, leaves, first wood, pieces.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Arch {
    size: [f32; 4],
    range: [u32; 4],
}

/// One plant of the ground: base (ECEF), kind, height, radius, colour, hash, handover hash.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub base: DVec3,
    pub up: Vec3,
    pub kind: Kind,
    pub h: f32,
    pub r: f32,
    pub tint: [f32; 3],
    pub seed: u32,
    pub u: f32,
    /// Farther out the march of `materials` draws it (over GROWN_M), not `shrubs.surface`.
    pub marched: bool,
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn noise_cdf(z: f32) -> f32 {
    0.5 * ((0.851 * z).tanh() + 1.0)
}
fn phi_inv(p: f32) -> f32 {
    (2.0 * p - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851
}

/// Species of a steppe crown (`rabbit`: the 1 in 16 that is rabbitbrush); the rest
/// changes with height (ellipsoidal m) and moisture (hollows positive, about -1 to 1).
/// LANDFIRE BpS 11250 and 11260 (basin and montane big sagebrush steppe): bitterbrush joins on
/// the benches, snowberry and serviceberry in the montane belt and in moist hollows.
pub fn species(rabbit: bool, u: f32, h_m: f32, moist: f32) -> Kind {
    if rabbit {
        return Kind::Rabbitbrush;
    }
    let bench = step(1420.0, 1600.0, h_m);
    let mont = step(1650.0, 2050.0, h_m);
    let wet = moist.clamp(-1.0, 1.0);
    let bitter = 0.03 + 0.22 * bench * (1.0 - 0.6 * mont) * (1.0 - 0.5 * wet.max(0.0));
    let snow = (0.03 * bench + 0.24 * mont) * (1.0 + 1.2 * wet).max(0.1);
    let serv = (0.03 * bench + 0.08 * mont) * (1.0 + 1.5 * wet).max(0.1);
    if u < bitter {
        Kind::Bitterbrush
    } else if u < bitter + snow {
        Kind::Snowberry
    } else if u < bitter + snow + serv {
        Kind::Serviceberry
    } else {
        Kind::Sagebrush
    }
}

/// Height and radius of a species where the lattice has a sagebrush crown (h, r), at a height above
/// the ellipsoid. Medians of Utah DWR's range trend sites (2006 to 2012, 86 sites of the Wasatch and
/// Oquirrh winter range): sagebrush 0.60 m tall on the benches, 0.80 m on deep floor soils;
/// bitterbrush 0.88 of its height and 1.35 of its width, browsed low.
fn size_of(kind: Kind, h: f32, r: f32, h_m: f32) -> (f32, f32) {
    let bench = step(FLOOR_M - 60.0, FLOOR_M + 60.0, h_m);
    let (h, r) = (h * (0.94 - 0.24 * bench), r * (0.94 - 0.14 * bench));
    match kind {
        Kind::Sagebrush => (h, r),
        Kind::Rabbitbrush => (1.03 * h, r),
        Kind::Bitterbrush => (0.88 * h, 1.35 * r),
        Kind::Snowberry => (0.68 * h, 1.15 * r),
        Kind::Serviceberry => (2.3 * h, 1.45 * r),
    }
}

/// Distances (m) over which the sagebrush of the standing steppe hands over from these plants to
/// the march of `materials`, plant by plant. Not nearer: the march only paints the ground, and the far
/// grass wisps are drawn over it until 180 to 285 m (grass.slang FAR_R0, FAR_R1). With 160 to 220 m a
/// bare rusty strip stood there (view-home, 2026-12-25).
pub const GROWN_M: [f32; 2] = [240.0, 300.0];
/// Rabbitbrush among them, as on the crown lattice.
const RABBIT_SHARE: f32 = 1.0 / 16.0;

/// Whether the march draws a sagebrush of number `u` at this distance along the ground, so that
/// this layer does not (steppe.slang, `march`).
fn far_form_draws(u: f32, away: f32) -> bool {
    u < step(GROWN_M[0], GROWN_M[1], away)
}

/// `STW_SAGE_PLACE=1`: sagebrush grows where the standing steppe of `materials` has it (ADR 0103),
/// not on the crown lattice, so near and far are one population.
pub fn on_steppe() -> bool {
    std::env::var("STW_SAGE_PLACE").is_ok_and(|v| v != "0")
}

/// The standing steppe of `materials`: its cover map, and 1 - cos of the slope at a node (face, I, J).
pub struct Standing {
    pub cover: Arc<stw_ecology::landcover::LandCover>,
    pub tilt: Box<dyn Fn(u8, u64, u64) -> f32 + Send + Sync>,
}

/// Species come in drifts of 8 to 30 m, [0, 1].
fn drift_at(base: DVec3, oct: &OctaveSeed3) -> f32 {
    let lp = LatticePoint3::from_metres(base.to_array());
    noise_cdf(gnoise3(&lp, 12, &OctaveSeed3 { s: oct.s.map(|v| v ^ 0x9e37), off: oct.off }).v / GNOISE3_RMS)
}

/// The draw of a species: its own hash, pulled together by the drift.
fn drawn(hash: f32, drift: f32) -> f32 {
    let us = (0.55 * hash + 0.45 * drift).clamp(0.0, 1.0);
    if us < 0.5 { us * us * 2.0 } else { 1.0 - (1.0 - us) * (1.0 - us) * 2.0 } // near uniform again
}

pub struct SteppePlacement {
    /// Set: the sagebrush of the standing steppe, instead of the crown lattice's.
    pub standing: OnceLock<Standing>,
    pub cover: ShrubCover,
    pub field: Arc<CommunityField>,
    pub height: HeightFn,
    forms: Vec<[f32; 4]>,
    /// `landcover::shares` per community: what the materials' standing steppe is made from.
    shares: Vec<[f32; 4]>,
    /// Its community pages (level 18, the whole valley), for ground outside `field`'s crop.
    wide: Option<stw_ecology::PageSet>,
}

impl SteppePlacement {
    pub fn new(cover: ShrubCover, field: Arc<CommunityField>, height: HeightFn) -> Self {
        let shares = stw_ecology::table::communities().iter().map(|c| stw_ecology::landcover::shares(&c.name)).collect();
        let wide = CommunityField::default_dir().join("S18.pages");
        let wide = stw_ecology::PageSet::read(&wide).map_err(|e| eprintln!("shrubs.steppe: no plants outside the community crop: {}: {e}", wide.display())).ok();
        Self { standing: OnceLock::new(), cover, field, height, forms: forms_table(), shares, wide }
    }

    /// Steppe plants within `radius` of `centre`: the lattice's steppe crowns, and in cells it
    /// leaves empty young plants (steppe) or shrubs of the openings (between oak mottes).
    pub fn place(&self, centre: DVec3, radius: f64) -> Vec<Spot> {
        let sp = CONCAVITY_SPACING_M as f64;
        let ras = Raster::build(&self.height, centre, radius + sp + 8.0);
        let (oct, seed) = pass::seeds();
        let var_all: f32 = oct.iter().map(|o| o.1 * o.1).sum();
        let cell = CROWN_CELL_M as f64;
        let up0 = up_of(centre);
        let mut cells: Vec<[i32; 3]> = Vec::new();
        for p in &ras.pos {
            let d = *p - centre;
            if (d - up0 * d.dot(up0)).length_squared() <= radius * radius {
                let c = (*p / cell).floor();
                cells.extend((0..27).map(|k| [c.x as i32 + k % 3 - 1, c.y as i32 + (k / 3) % 3 - 1, c.z as i32 + k / 9 - 1]));
            }
        }
        cells.par_sort_unstable();
        cells.dedup();
        let u24 = |x: u32| (x >> 8) as f32 / 16_777_216.0;
        let plant = |c: [i32; 3]| -> Option<Spot> {
            let cu = c.map(|v| v as u32);
            let hs = pcg3d([cu[0] ^ seed[0], cu[1] ^ seed[1], cu[2] ^ seed[2]]);
            let h2 = pcg3d([hs[0] ^ seed[2], hs[1] ^ seed[0], hs[2] ^ seed[1]]);
            let q = DVec3::new(c[0] as f64 + u24(h2[0]) as f64, c[1] as f64 + u24(h2[1]) as f64, c[2] as f64 + u24(h2[2]) as f64) * cell;
            let (g, n) = ras.at(q)?;
            if (q - g).dot(n).abs() >= 0.5 * cell {
                return None;
            }
            let (lat, lon, hh) = ecef_to_geodetic(g);
            let up = normal_from_geodetic(lat, lon);
            let (key, _) = normal_to_key(up, 32);
            let mut wd = self.field.state_word(key.face as u32, key.i, key.j, 20);
            if wd & 1023 == NODATA {
                wd = self.wide.as_ref().and_then(|w| w.cell(key.face as u32, key.i >> 14, key.j >> 14)).map_or(wd, |c| c[0]);
            }
            let (id0, id1) = (wd & 1023, (wd >> 10) & 1023);
            if id0 >= W_WATER {
                return None;
            }
            let w0 = ((wd >> 20) & 255) as f32 / 255.0;
            let f0 = self.forms[id0 as usize * FORM_STRIDE];
            let f1 = if id1 < W_WATER { self.forms[id1 as usize * FORM_STRIDE] } else { f0 };
            let cv = self.cover.cell(key.face as u32, key.i >> 14, key.j >> 14);
            let site = Site::of_with([f0, f1], w0, cv, hh as f32, true).or_else(|| {
                // Open ground the layer has no shrubs for (greasewood, salt desert, grassland): at
                // the share the materials' steppe draws past 300 m, against its sagebrush at 0.50.
                let of = |id: u32| self.shares.get(id as usize).copied().unwrap_or([0.0; 4]);
                let [shrub, steppe] = [0, 3].map(|k| of(id0)[k] * w0 + of(id1)[k] * (1.0 - w0));
                let gentle = 1.0 - step(0.05, 0.10, 1.0 - n.dot(up) as f32);
                let keep = ((0.85 * shrub / steppe.max(1e-3) + 0.03) / 0.455).min(1.0) * gentle;
                (steppe > 0.5 && keep > 0.0).then_some(Site { sage: true, occ_mean: SAGE_OCC, c_in: SAGE_COVER / SAGE_OCC, keep, cum: [1.0; 3], hbar: SAGE_H_M, rc: 0.5 })
            })?;
            if site.sage && self.standing.get().is_some() {
                return None; // `bushes`
            }
            let e = DVec3::Z.cross(up).normalize();
            let no = up.cross(e);
            let ring: Option<Vec<DVec3>> = (0..8)
                .map(|k| {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    ras.at(g + (e * a.cos() + no * a.sin()) * sp).map(|r| r.0)
                })
                .collect();
            let ring = ring?;
            let mean = ring.iter().fold(DVec3::ZERO, |a, b| a + *b) / 8.0;
            let r2 = ring.iter().map(|p| (*p - g).length_squared()).sum::<f64>() / 8.0;
            let conc = n.dot(mean - g) * sp * sp / r2.max(1.0);
            let nr = (ring[4] - ring[0]).cross(ring[6] - ring[2]).normalize();
            let nr = if nr.dot(n) < 0.0 { -nr } else { nr };
            let south = -(DVec3::Z - up * up.z).normalize();
            let ins = lat.tan() * (n - nr).dot(south);
            let tshift = (TOPO_CONCAVITY as f64 * conc).clamp(-2.0, 2.0) as f32 - TOPO_ASPECT * ins as f32;
            let tshift = if site.sage { 0.0 } else { tshift };
            let base = q - (q - g).dot(n) * n;
            let lp = LatticePoint3::from_metres(base.to_array());
            let z: f32 = oct.iter().map(|(w, a, sd)| a * gnoise3(&lp, *w, sd).v).sum::<f32>() / GNOISE3_RMS / var_all.sqrt();
            let zt = if site.occ_mean < 0.999 { phi_inv(1.0 - site.occ_mean) - tshift } else { -10.0 };
            let pp = noise_cdf((z - zt) / EDGE_HALF_WIDTH);
            let here = u24(hs[0]) < pp * site.keep;
            if here && !site.sage {
                return None; // oak, maple, mahogany: shrubs.near and shrubs.surface
            }
            let h3 = pcg3d([h2[0] ^ 0x5361_6765, h2[1], hs[2]]);
            // rabbitbrush: 1 plant in 16 (3% at the DWR sites, 6 to 18% of the cover in AIM plots)
            // species come in drifts of 8 to 30 m
            let drift = drift_at(base, &oct[2].2);
            let us = drawn(u24(h3[0]), drift);
            let moist = (0.8 * conc as f32).clamp(-1.0, 1.0) - 0.35 * (ins as f32 * 8.0).clamp(-1.0, 1.0);
            let lum = (0.86 + 0.28 * u24(h3[1])) * (0.90 + 0.20 * drift);
            let warm = 0.10 * (u24(h3[2]) - 0.5);
            let tint = [lum * (1.0 + warm), lum, lum * (1.0 - warm)];
            let (kind, h, r) = if here {
                let cr = Crown::of(c, hs, h2, seed, &site, pp, z - zt);
                let kind = species(hs[1] >> 28 == 0, us, hh as f32, moist);
                let (h, r) = size_of(kind, cr.h, cr.r, hh as f32);
                (kind, h, r)
            } else if site.sage {
                // seedlings and young plants
                if u24(h3[0]) > 0.38 * site.keep {
                    return None;
                }
                let k = 0.16 + 0.30 * u24(h3[1]).powi(2);
                (if hs[1] >> 28 == 0 { Kind::Rabbitbrush } else { Kind::Sagebrush }, k, k * (0.55 + 0.3 * u24(h3[2])))
            } else {
                // openings of the oak belt: snowberry at the edge of the mottes, sage beyond
                let edge = step(0.03, 0.45, pp);
                if u24(h3[0]) > 0.30 + 0.35 * edge {
                    return None;
                }
                let u = u24(h3[1]);
                let kind = if u < 0.55 * edge + 0.08 {
                    Kind::Snowberry
                } else if u < 0.55 * edge + 0.16 {
                    Kind::Serviceberry
                } else if u < 0.55 * edge + 0.30 {
                    Kind::Bitterbrush
                } else {
                    species(hs[1] >> 28 == 0, us, hh as f32, moist)
                };
                let h = SAGE_H_M * (0.45 + 0.75 * u24(hs[2]));
                let (h, r) = size_of(kind, h, h * 0.66, hh as f32);
                (kind, h, r)
            };
            Some(Spot { base, up: up.as_vec3(), kind, h, r, tint, seed: hs[1] ^ h2[2] ^ h3[0], u: near_u(h2), marched: false })
        };
        let mut out: Vec<Spot> = cells.into_par_iter().filter_map(plant).collect();
        if let Some(st) = self.standing.get() {
            self.bushes(st, &ras, centre, &oct[2].2, &mut out);
        }
        // nearest first: whatever a full instance buffer drops is the farthest
        out.sort_by(|a, b| (a.base - centre).length_squared().total_cmp(&(b.base - centre).length_squared()));
        out
    }

    /// The sagebrush the materials pass would march here, as plants to grow in its place. Places,
    /// heights and radii are the march's; species come from height and drift as on the lattice.
    fn bushes(&self, st: &Standing, ras: &Raster, centre: DVec3, oct: &OctaveSeed3, out: &mut Vec<Spot>) {
        use stw_planet_shape::{cube, geodetic_from_normal, geodetic_to_ecef};
        let up = up_of(centre);
        let face = cube::face_of(up);
        if face as u32 != st.cover.face {
            return;
        }
        let e = DVec3::Z.cross(up).normalize();
        let n = up.cross(e);
        let ij = |x: DVec3| stw_materials::lattice_ij(face, x);
        // metres per unit, as `steppe_frame` of materials has it
        let (de, dn) = ((ij(centre + e * 50.0) - ij(centre - e * 50.0)) / 100.0, (ij(centre + n * 50.0) - ij(centre - n * 50.0)) / 100.0);
        let inv = glam::DMat2::from_cols(de, dn).inverse();
        let unit = 0.5 * (inv.x_axis.length() + inv.y_axis.length());
        let density = |i: u32, j: u32| stw_materials::steppe::densities(&st.cover, i, j, (st.tilt)(face, i as u64, j as u64));
        let u24 = |x: u32| (x >> 8) as f32 / 16_777_216.0;
        // `bushes` measures in units, and a cell is not quite square: look a little farther
        let r = GROWN_M[1] as f64 + REPLACE_M;
        for b in stw_materials::steppe::bushes(ij(centre).to_array(), unit, 1.15 * r, density) {
            let (lat, lon) = geodetic_from_normal(cube::st_to_normal(face, b.ij[0] / 4_294_967_296.0, b.ij[1] / 4_294_967_296.0));
            let Some((base, _)) = ras.at(geodetic_to_ecef(lat, lon, 0.0)) else { continue };
            let (_, _, hh) = ecef_to_geodetic(base);
            let h3 = pcg3d([b.seed, 0x6661_6e00, 1]);
            let kind = species(u24(h3[0]) < RABBIT_SHARE, drawn(u24(h3[2]), drift_at(base, oct)), hh as f32, 0.0);
            let t = b.tone - 0.5; // the tone of the marched plant, about its mean
            let tint = [1.0 + 0.29 * t, 1.0 + 0.23 * t, 1.0 + 0.19 * t];
            out.push(Spot { base, up: up_of(base).as_vec3(), kind, h: b.h, r: b.r, tint, seed: h3[1], u: b.u, marched: true });
        }
    }
}

/// Share of each leaf type present and turned on a day of the year, Salt Lake Valley benches.
/// Bloom: sagebrush August to October, rabbitbrush August to October, bitterbrush May to June,
/// snowberry June, berries August to November, serviceberry late April to May, fruit July and
/// August (USFS Fire Effects Information System).
pub fn season(day: f32) -> [[f32; 4]; 16] {
    let up = |a: f32, b: f32| step(a, b, day);
    let win = |a: f32, b: f32, c: f32, d: f32| up(a, b) * (1.0 - up(c, d));
    let mut s = [[0.0f32; 4]; 16];
    s[0] = [1.0 - 0.25 * up(200.0, 250.0) - 0.25 * (1.0 - up(80.0, 130.0)), 0.0, 0.0, 0.0];
    s[1] = [0.12 + 0.88 * win(95.0, 140.0, 300.0, 335.0), up(275.0, 310.0), 0.0, 0.0];
    s[2] = [0.25 + 0.75 * win(90.0, 130.0, 290.0, 330.0), up(265.0, 300.0) * 0.7, 0.0, 0.0];
    s[3] = [win(105.0, 135.0, 285.0, 315.0), up(255.0, 290.0), 0.0, 0.0];
    s[4] = [win(110.0, 140.0, 278.0, 300.0), up(250.0, 280.0), 0.0, 0.0];
    s[leaf::SAGE_SPIKE as usize] = [up(205.0, 240.0), up(280.0, 310.0), 0.0, 0.0];
    s[leaf::SAGE_DRY as usize] = [0.22 + 0.78 * (1.0 - up(90.0, 160.0)), 0.0, 0.0, 0.0];
    s[leaf::RABBIT_FLOWER as usize] = [win(225.0, 250.0, 285.0, 305.0), up(275.0, 295.0), 0.0, 0.0];
    s[leaf::RABBIT_DRY as usize] = [up(285.0, 305.0) + (1.0 - up(60.0, 190.0)) * 0.8, 0.0, 0.0, 0.0];
    s[leaf::BITTER_FLOWER as usize] = [win(118.0, 135.0, 155.0, 172.0), 0.0, 0.0, 0.0];
    s[leaf::SNOW_FLOWER as usize] = [win(148.0, 165.0, 190.0, 205.0), 0.0, 0.0, 0.0];
    s[leaf::SNOW_BERRY as usize] = [win(210.0, 235.0, 310.0, 340.0), 0.0, 0.0, 0.0];
    s[leaf::SERVICE_FLOWER as usize] = [win(108.0, 122.0, 142.0, 155.0), 0.0, 0.0, 0.0];
    s[leaf::SERVICE_BERRY as usize] = [win(165.0, 190.0, 235.0, 250.0), step(180.0, 210.0, day), 0.0, 0.0];
    s[leaf::SHRED as usize] = [1.0, 0.0, 0.0, 0.0];
    s[leaf::LITTER as usize] = [1.0, 0.0, 0.0, 0.0];
    s
}

struct State {
    pinned: bool,
    frame: u64,
    pending: Option<(u64, DVec3, std::sync::mpsc::Receiver<Vec<Spot>>)>,
    centre: DVec3,
    list: Vec<Spot>,
    /// (wood, cut shapes, indices, first vertex, instances)
    draws: Vec<(bool, bool, std::ops::Range<u32>, i32, std::ops::Range<u32>)>,
    casters: Vec<(bool, bool, std::ops::Range<u32>, i32, std::ops::Range<u32>)>,
}

struct Pipes {
    /// Whole leaves, cut leaves, wood.
    leaf: wgpu::RenderPipeline,
    shape: Option<wgpu::RenderPipeline>,
    wood: wgpu::RenderPipeline,
}

struct Shared {
    cam: Pipes,
    sun: Option<Pipes>,
    layout: wgpu::BindGroupLayout,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    archs: wgpu::Buffer,
    leaves: wgpu::Buffer,
    segs: wgpu::Buffer,
    grid: wgpu::TextureView,
    sampler: wgpu::Sampler,
    inst: wgpu::Buffer,
    /// Two triangles per leaf or piece of wood, for the longest of the plants.
    quads: wgpu::Buffer,
    lib: Vec<Lib>,
    state: RefCell<State>,
}

struct Lib {
    kind: Kind,
    h: f32,
    r: f32,
    leaf: [u32; 2],
    seg: [u32; 2],
    /// Radii of the wood, thickest first.
    radii: Vec<f32>,
    leaf_len: f32,
}

pub struct SteppeShrubs {
    shared: Rc<Shared>,
    place: Arc<SteppePlacement>,
}

impl SteppeShrubs {
    /// `sun_map`: the trees publish their sun depth map, and the plants cast into it.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, place: SteppePlacement, sun_map: bool) -> Self {
        let dev = &gpu.device;
        let t0 = std::time::Instant::now();
        let jobs: Vec<(Kind, u32)> = KINDS.iter().flat_map(|k| (0..VARIANTS[*k as usize]).map(move |v| (*k, v))).collect();
        let plants: Vec<Plant> = std::thread::scope(|s| {
            let hs: Vec<_> = jobs.iter().map(|&(k, v)| s.spawn(move || grow(k, v))).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let (mut leaves, mut segs, mut archs, mut lib) = (Vec::<Leaf>::new(), Vec::<Seg>::new(), Vec::new(), Vec::new());
        let slices = plants.len();
        let mut texels: Vec<u8> = Vec::with_capacity(slices * GRID.pow(3));
        for p in &plants {
            let peak = p.grid.iter().fold(1e-3f32, |a, b| a.max(*b));
            let leaf = [leaves.len() as u32, p.leaves.len() as u32];
            let seg = [segs.len() as u32, p.segs.len() as u32];
            archs.push(Arch { size: [p.r, p.h, peak, p.kind as u32 as f32], range: [leaf[0], leaf[1], seg[0], seg[1]] });
            if std::env::var_os("STW_STEPPE_STATS").is_some() {
                let area: f32 = p.leaves.iter().filter(|l| (l.info & 15) < 5).map(|l| (l.size & 0xffff) as f32 * (l.size >> 16) as f32 / 6.4e7 * 0.62).sum();
                eprintln!("  {:?}: {} leaves, {} wood pieces, leaf area index {:.2}", p.kind, p.leaves.len(), p.segs.len(), area / (std::f32::consts::PI * p.r * p.r));
            }
            leaves.extend_from_slice(&p.leaves);
            segs.extend_from_slice(&p.segs);
            texels.extend(p.grid.iter().map(|x| (x / peak * 255.0).round() as u8));
            let own: Vec<f32> = p.leaves.iter().filter(|l| (l.info & 15) < 5).map(|l| (l.size & 0xffff) as f32 / 8000.0).collect();
            lib.push(Lib { kind: p.kind, h: p.h, r: p.r, leaf, seg, radii: p.segs.iter().map(|s| s.ra).collect(), leaf_len: own.iter().sum::<f32>() / own.len() as f32 });
        }
        eprintln!("shrubs.steppe: {} plants grown, {} leaves, {} wood pieces, {:.1} MB, {:.0} ms", slices, leaves.len(), segs.len(), (leaves.len() * 32 + segs.len() * 48) as f64 / 1e6, t0.elapsed().as_secs_f64() * 1e3);
        let longest = lib.iter().map(|l| l.leaf[1].max(l.seg[1])).max().unwrap_or(0);
        let quads: Vec<u32> = (0..longest).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|c| 4 * q + c)).collect();
        let store = |label: &str, data: &[u8], usage: wgpu::BufferUsages| {
            let b = dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: data.len() as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            gpu.queue.write_buffer(&b, 0, data);
            b
        };
        let size = wgpu::Extent3d { width: GRID as u32, height: GRID as u32, depth_or_array_layers: (GRID * slices) as u32 };
        let tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("shrubs.steppe.density"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            tex.as_image_copy(),
            &texels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(GRID as u32), rows_per_image: Some(GRID as u32) },
            size,
        );
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let vis = wgpu::ShaderStages::VERTEX;
        let buf_entry = |binding, ty, visibility| wgpu::BindGroupLayoutEntry { binding, visibility, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(STEPPE_PASS),
            entries: &[
                buf_entry(0, wgpu::BufferBindingType::Uniform, wgpu::ShaderStages::VERTEX_FRAGMENT),
                buf_entry(1, ro, vis),
                buf_entry(2, ro, vis),
                buf_entry(3, ro, vis),
                wgpu::BindGroupLayoutEntry { binding: 4, visibility: vis, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(STEPPE_PASS), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let module = gpu.shader_module(STEPPE_PASS, SPIRV);
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Uint32x4];
        let mk = |vs: &str, fs: Option<&str>, sun: bool| dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(STEPPE_PASS),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Greater), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: fs.map(|entry| wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: if sun { &[] } else { &[
                    Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ] },
            }),
            multiview_mask: None,
            cache: None,
        });
        let cam = Pipes { leaf: mk("leaf_vs", Some("leaf_fs"), false), shape: Some(mk("leaf_vs", Some("shape_fs"), false)), wood: mk("wood_vs", Some("wood_fs"), false) };
        let sun = sun_map.then(|| Pipes { leaf: mk("leaf_vs", None, true), shape: None, wood: mk("wood_vs", None, true) });
        let buf = |label, size, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        let uni = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let shared = Rc::new(Shared {
            cam,
            sun,
            layout,
            frame: buf("shrubs.steppe.frame", std::mem::size_of::<Frame>() as u64, uni),
            sun_frame: buf("shrubs.steppe.sun_frame", std::mem::size_of::<Frame>() as u64, uni),
            archs: store("shrubs.steppe.archs", bytemuck::cast_slice(&archs), wgpu::BufferUsages::STORAGE),
            leaves: store("shrubs.steppe.leaves", bytemuck::cast_slice(&leaves), wgpu::BufferUsages::STORAGE),
            segs: store("shrubs.steppe.wood", bytemuck::cast_slice(&segs), wgpu::BufferUsages::STORAGE),
            quads: store("shrubs.steppe.quads", bytemuck::cast_slice(&quads), wgpu::BufferUsages::INDEX),
            grid: tex.create_view(&Default::default()),
            sampler,
            inst: buf("shrubs.steppe.instances", (2 * MAX_PLANTS * std::mem::size_of::<Inst>()) as u64, wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST),
            lib,
            state: RefCell::new(State { pinned: false, frame: 0, pending: None, centre: DVec3::ZERO, list: Vec::new(), draws: Vec::new(), casters: Vec::new() }),
        });
        if sun_map {
            graph.add_pass(Box::new(SteppePass { shared: shared.clone(), sun: true, bind: None }));
        }
        graph.add_pass(Box::new(SteppePass { shared: shared.clone(), sun: false, bind: None }));
        Self { shared, place: Arc::new(place) }
    }

    /// Sagebrush from now on stands where the standing steppe of `materials` has it. Before the first frame.
    pub fn stand_on(&self, st: Standing) {
        let _ = self.place.standing.set(st);
    }

    /// Whether [`Self::stand_on`] was called: the plants then end at [`GROWN_M`].
    pub fn on_steppe(&self) -> bool {
        self.place.standing.get().is_some()
    }

    /// Draws these plants instead of the placement's (the review sheet, examples/steppe_sheet.rs).
    pub fn pin(&self, list: Vec<Spot>) {
        let mut st = self.shared.state.borrow_mut();
        st.list = list;
        st.pinned = true;
    }

    /// `day`: day of the year (flowers, leaf fall). None draws nothing (snow on the ground).
    pub fn set_frame(&self, gpu: &GpuContext, f: &NearInput, day: Option<f32>) {
        let sh = &self.shared;
        let mut st = sh.state.borrow_mut();
        let outer = SAGE_FADE_M[0] as f64;
        let (lat, lon, h) = ecef_to_geodetic(f.camera_ecef);
        st.draws.clear();
        st.casters.clear();
        let Some(day) = day else { return };
        if !st.pinned && h - (self.place.height)(lat.to_degrees(), lon.to_degrees()) > outer && !ground_within(&self.place.height, f.camera_ecef, outer) {
            return;
        }
        // Centres snap to a planet-fixed grid, so the set drawn depends on the pose only.
        let centre = (f.camera_ecef / REPLACE_M).round() * REPLACE_M;
        st.frame += 1;
        let now = st.frame;
        let r = outer + REPLACE_M;
        if let Some((_, c, rx)) = st.pending.take_if(|p| now >= p.0 + APPLY_AFTER_FRAMES) {
            st.list = rx.recv().expect("shrubs.steppe placement");
            st.centre = c;
        }
        if st.pinned {
            st.centre = centre;
        } else if (centre - st.centre).length() > 4.0 * REPLACE_M {
            let t0 = std::time::Instant::now();
            st.pending = None;
            st.list = self.place.place(centre, r);
            st.centre = centre;
            let n = KINDS.map(|k| st.list.iter().filter(|s| s.kind == k).count());
            eprintln!("shrubs.steppe: {} plants {n:?} placed in {:.0} ms", st.list.len(), t0.elapsed().as_secs_f64() * 1e3);
        } else if centre != st.centre && st.pending.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = self.place.clone();
            std::thread::spawn(move || {
                let _ = tx.send(p.place(centre, r));
            });
            st.pending = Some((now, centre, rx));
        }
        let m = f.view_proj;
        let row = |i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| p / p.truncate().length());
        let na = sh.lib.len();
        // instances per individual and level of leaves (whole, cut) and wood, camera and sun
        let slot = |arch: usize, pass: usize, level: usize| (pass * na + arch) * LEVELS + level;
        let mut lists: Vec<Vec<Inst>> = vec![Vec::new(); 5 * na * LEVELS];
        let first: Vec<usize> = KINDS.iter().map(|k| sh.lib.iter().position(|l| l.kind == *k).unwrap()).collect();
        let level = |n: f32, k: f32| ((n / (k + 1.0).min(n)).log2().floor().max(0.0) as usize).min(LEVELS - 1);
        let cam_up = up_of(f.camera_ecef);
        let mut count = 0;
        for s in &st.list {
            let rel = s.base - f.camera_ecef;
            let dist = rel.length();
            let ki = s.kind as usize;
            let arch = first[ki] + ((s.seed >> 8) % VARIANTS[ki]) as usize;
            let l = &sh.lib[arch];
            let (sz, sr) = (s.h / l.h, s.r / l.r);
            let n = l.leaf[1] as f32;
            let full = (n * sr * sr * sz.clamp(0.5, 1.0)).min(n);
            let yaw = (s.seed & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
            let mut i = Inst {
                pos: [rel.x as f32, rel.y as f32, rel.z as f32, sz],
                up: [s.up.x, s.up.y, s.up.z, sr],
                tint: [s.tint[0], s.tint[1], s.tint[2], full],
                rot: [yaw.cos(), yaw.sin(), 0.0, 0.0],
                id: [s.seed, arch as u32, 0, 0],
            };
            let bound = (s.h.max(2.0 * s.r) * 0.8) as f64;
            let c = rel + s.up.as_dvec3() * 0.5 * s.h as f64;
            if f.sun_proj.is_some() && (dist as f32) < CASTER_M {
                let k = (CASTER_LEAVES[0] + (CASTER_LEAVES[1] - CASTER_LEAVES[0]) * step(30.0, 80.0, dist as f32)).min(full);
                let mut j = i;
                j.rot[2] = k;
                j.rot[3] = (l.radii.partition_point(|r| *r > 0.006) as f32).min(48.0);
                lists[slot(arch, 3, level(n, k))].push(j);
                if (dist as f32) < 40.0 {
                    lists[slot(arch, 4, level(l.seg[1] as f32, j.rot[3]))].push(j);
                }
                count += 1;
            }
            let gone = if s.marched {
                // the march measures along the ground, and so must this
                far_form_draws(s.u, (rel - cam_up * rel.dot(cam_up)).length() as f32)
            } else {
                s.u >= 1.0 - step(SAGE_FADE_M[1], SAGE_FADE_M[0], dist as f32)
            };
            if gone || planes.iter().any(|p| p.truncate().dot(c) + p.w < -bound) || count >= MAX_PLANTS {
                continue;
            }
            count += 1;
            let ppm = (1.0 / c.length().max(0.3) / f.px_angle) as f32; // pixels per metre
            let px = s.h.max(s.r) * ppm;
            let k = (px * px * LEAVES_PER_PX2).max(MIN_LEAVES).min(full);
            i.rot[2] = k;
            // wood down to a third of a pixel across
            i.rot[3] = (l.radii.partition_point(|r| *r * sr * ppm > 0.17) as f32).max(4.0);
            let cut = l.leaf_len * ppm > SHAPE_PX;
            i.id[2] = cut as u32;
            lists[slot(arch, cut as usize, level(n, k))].push(i);
            lists[slot(arch, 2, level(l.seg[1] as f32, i.rot[3]))].push(i);
        }
        let mut all: Vec<Inst> = Vec::new();
        for (b, list) in lists.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            let list = &list[..list.len().min(2 * MAX_PLANTS - all.len())];
            let (pass, arch, lv) = (b / (na * LEVELS), b / LEVELS % na, b % LEVELS);
            let l = &sh.lib[arch];
            let wood = pass == 2 || pass == 4;
            let [start, n] = if wood { l.seg } else { l.leaf };
            let n = ((n >> lv) + 1).min(n);
            let inst = all.len() as u32..(all.len() + list.len()) as u32;
            all.extend_from_slice(list);
            let d = (wood, pass == 1, 0..6 * n, 4 * start as i32, inst);
            if pass >= 3 { st.casters.push(d) } else { st.draws.push(d) }
        }
        if !all.is_empty() {
            gpu.queue.write_buffer(&sh.inst, 0, bytemuck::cast_slice(&all));
        }
        let v = |a: DVec3, w: f32| [a.x as f32, a.y as f32, a.z as f32, w];
        let u = Frame {
            view_proj: m.as_mat4().to_cols_array_2d(),
            sun: v(f.sun_dir, f.px_angle as f32),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], na as f32],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
            wind_field: f.wind_field,
            season: season(day),
        };
        gpu.queue.write_buffer(&sh.frame, 0, bytemuck::bytes_of(&u));
        if let Some(p) = f.sun_proj {
            let mut c = Frame { view_proj: p.as_mat4().to_cols_array_2d(), ..u };
            c.sky_w[3] = 1.0;
            gpu.queue.write_buffer(&sh.sun_frame, 0, bytemuck::bytes_of(&c));
        }
    }
}

struct SteppePass {
    shared: Rc<Shared>,
    sun: bool,
    bind: Option<wgpu::BindGroup>,
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: TREES_SURFACE, clear: None }, ColorTarget { id: MOTION, clear: None }];

impl Pass for SteppePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { SUN_PASS } else { STEPPE_PASS },
            kind: PassKind::Raster(if self.sun {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: TREES_SUN, clear: None }) }
            } else {
                RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 5 * LEVELS as u32 * VARIANTS.iter().sum::<u32>(),
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let bind = self.bind.get_or_insert_with(|| {
            ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(STEPPE_PASS),
                layout: &sh.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: (if self.sun { &sh.sun_frame } else { &sh.frame }).as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: sh.archs.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: sh.leaves.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: sh.segs.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&sh.grid) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                ],
            })
        });
        let st = sh.state.borrow();
        let pipes = if self.sun { sh.sun.as_ref().unwrap() } else { &sh.cam };
        let mut e = ctx.raster();
        e.set_bind_group(0, &*bind, &[]);
        e.set_vertex_buffer(0, sh.inst.slice(..));
        e.set_index_buffer(sh.quads.slice(..), wgpu::IndexFormat::Uint32);
        for (wood, cut, index, base, inst) in if self.sun { &st.casters } else { &st.draws } {
            e.set_pipeline(if *wood { &pipes.wood } else if *cut { pipes.shape.as_ref().unwrap_or(&pipes.leaf) } else { &pipes.leaf });
            e.draw_indexed(index.clone(), *base, inst.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_planet_shape::geodetic_to_ecef;

    /// Two centres give the same plants where they overlap, nearest first. Needs the cover and
    /// community data; skipped without them.
    #[test]
    fn placement_does_not_depend_on_the_centre() {
        let (Ok(cover), Ok(field)) = (ShrubCover::open(&ShrubCover::default_dir()), CommunityField::load(&CommunityField::default_dir().join("wasatch"))) else {
            eprintln!("skipped: no cover or community data");
            return;
        };
        let height: HeightFn = Arc::new(|lat, lon| 1312.0 + 2.0 * (lat * 9000.0).sin() + 1.5 * (lon * 7000.0).cos());
        let p = SteppePlacement::new(cover, Arc::new(field), height);
        let c = geodetic_to_ecef(40.701214f64.to_radians(), (-111.858794f64).to_radians(), 1312.0); // valley floor steppe
        let e = DVec3::Z.cross(up_of(c)).normalize();
        let (a, b) = (p.place(c, 60.0), p.place(c + e * 32.0, 60.0));
        assert!(a.windows(2).all(|w| (w[0].base - c).length() <= (w[1].base - c).length()));
        let mut seen = 0;
        for s in a.iter().filter(|s| (s.base - c).length() < 25.0) {
            let t = b.iter().find(|t| t.base == s.base).expect("same plant from both centres");
            assert!(t.kind == s.kind && t.h == s.h && t.r == s.r && t.seed == s.seed && t.u == s.u);
            seen += 1;
        }
        assert!(seen > 20, "{seen} plants compared");
        // vv001: greasewood, no sagebrush community, but the far steppe has shrubs there
        assert!(p.place(geodetic_to_ecef(40.604731f64.to_radians(), (-111.93496f64).to_radians(), 1312.0), 60.0).len() > 20);
    }

    /// With `Standing` set the sagebrush here is the materials' own, plant for plant, from any centre.
    #[test]
    fn grown_bushes_are_the_marched_ones() {
        let cover = ShrubCover { face: 9, ci0: 0, cj0: 0, ni: 0, nj: 0, texels: Vec::new() }; // no crown lattice here
        let c = geodetic_to_ecef(40.701214f64.to_radians(), (-111.858794f64).to_radians(), 1312.0);
        let face = stw_planet_shape::cube::face_of(up_of(c));
        let at = stw_materials::lattice_ij(face, c);
        let origin = [at.x, at.y].map(|v| (v / 16384.0) as u32 - 32);
        let land = Arc::new(stw_ecology::landcover::LandCover { face: face as u32, origin, size: [64, 64], rgba: [115, 40, 13, 255].repeat(64 * 64) });
        let p = SteppePlacement::new(cover, Arc::new(CommunityField::default()), Arc::new(|_, _| 1312.0));
        assert!(p.standing.set(Standing { cover: land.clone(), tilt: Box::new(|_, _, _| 0.0) }).is_ok());
        let e = DVec3::Z.cross(up_of(c)).normalize();
        let bushes = |l: Vec<Spot>| l.into_iter().filter(|s| s.marched).collect::<Vec<_>>();
        let (a, b) = (bushes(p.place(c, 60.0)), bushes(p.place(c + e * 32.0, 60.0)));
        let unit = 60.0 / (stw_materials::lattice_ij(face, c + e * 60.0) - at).length();
        let marched = |r: f64| stw_materials::steppe::bushes([at.x, at.y], unit, r, |i, j| stw_materials::steppe::densities(&land, i, j, 0.0));
        let near: Vec<_> = a.iter().filter(|s| (s.base - c).length() < 25.0).collect();
        assert!(near.len() > 20, "{} grown", near.len());
        let want = marched(40.0);
        for s in near {
            let t = b.iter().find(|t| t.seed == s.seed && t.u == s.u).expect("same plant from both centres");
            assert!(want.iter().any(|w| w.h == s.h && w.u == s.u), "no marched plant for {s:?}");
            assert!((t.base - s.base).length() < 0.01 && t.kind == s.kind && t.h == s.h && (t.r - s.r).abs() < 1e-3);
        }
        assert!(marched(15.0).iter().all(|w| a.iter().any(|s| s.h == w.h && s.u == w.u)), "a marched plant is not grown");
    }

    /// Near ones all grown, far ones all marched.
    #[test]
    fn hand_over_is_complete_at_both_ends() {
        for u in (0..65_536u32).step_by(255).map(|k| k as f32 / 65_536.0) {
            assert!(!far_form_draws(u, 0.0) && !far_form_draws(u, GROWN_M[0]) && far_form_draws(u, GROWN_M[1]));
        }
    }

    /// Flowers and berries keep to their season.
    #[test]
    fn bloom_follows_the_calendar() {
        let share = |day: f32, k: u32| season(day)[k as usize][0];
        assert!(share(260.0, leaf::RABBIT_FLOWER) > 0.9 && share(170.0, leaf::RABBIT_FLOWER) == 0.0);
        assert!(share(145.0, leaf::BITTER_FLOWER) > 0.9 && share(200.0, leaf::BITTER_FLOWER) == 0.0);
        assert!((1..=365).all(|d| season(d as f32).iter().all(|s| (0.0..=1.0).contains(&s[0]))));
    }
}
