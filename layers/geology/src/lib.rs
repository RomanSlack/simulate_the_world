//! `stw-geology`: what the ground is made of (geology-0001: rock exposure).
//!
//! Spec: `layers/geology/README.md`. Two parts:
//!
//! - [`RockField`]: the rock exposure field built offline by `tools/build_rock.py` from
//!   measured data (HLS June NDVI, terrain's finest slopes, the USGS geologic map of Utah):
//!   per cube-sphere cell the rock fraction and lithology, a 16 x 16 rock margin of the cell
//!   (2.4 m sub-cells, 4 bits: the cliff bands and ribs of the 1.2 m lidar), plus per-lithology
//!   rock albedo end members.
//! - [`Geology`]: the `geology.rock` pass, which reads each pixel's rock cover from the margins,
//!   prefiltered by the pixel footprint (near: the zero contour of the bilinear margin with
//!   planet-fixed edge noise; then box means of the margin signs; the cell fraction past one
//!   cell), and publishes `geology.rock` for the resolve, materials and stands.

pub mod niche;
pub use niche::{NicheFrame, niche_frame, niche_mean, qz_niche};

use std::path::{Path, PathBuf};
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rock.spv"));
/// The qz_niche test kernel (`shaders/niche_check.slang`, entry `niche_check_main`).
pub const NICHE_CHECK_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/niche_check.spv"));

pub const ROCK_PASS: &str = "geology.rock";
/// The quartzite material on rock pixels (writes `ROCK_ALBEDO`, `ROCK_NORMAL`).
pub const MATERIAL_PASS: &str = "geology.rock_material";
/// The decoupled octaves' half-resolution pass (materials-0008), timed with the material.
pub const COARSE_PASS: &str = "geology.rock_coarse";
/// terrain's shading normal (ADR 0028), the base under the quartzite normal (published by
/// stw-terrain as `gpu::NORMAL`; named here so geology does not depend on the terrain crate)
const TERRAIN_NORMAL: ResourceId = ResourceId::Shared("terrain.normal");
/// Rgba8Unorm: x rock cover of the pixel (0 to 1, footprint mean), y the cell's rock
/// fraction, z (lithology id | topographic albedo code << 4 | rest class << 7) / 255 (see [`topo_factor`]),
/// w 1 where the field has data.
/// u32 words per rock mask: a 4-bit margin per sub-cell of 16 x 16 (32 words), then the
/// cell's edge offset (f32 degrees added to the margin near, so the contour covers f).
pub const MASK_WORDS: usize = 33;

pub const ROCK: ResourceId = ResourceId::Shared("geology.rock");
/// Rgba16Float: the rock's albedo ratio (quartzite material, area mean 1), w 1 where
/// evaluated (rock cover > 0 on quartzite; elsewhere rgb 1, w 0).
pub const ROCK_ALBEDO: ResourceId = ResourceId::Shared("geology.rock_albedo");
/// Rgba16Float: the rock's shading normal (ECEF axes) where `ROCK_ALBEDO`.w is 1.
pub const ROCK_NORMAL: ResourceId = ResourceId::Shared("geology.rock_normal");
/// Rgba16Float: the rest's albedo ratio (ADR 0025 decision 8: shrub, grass and soil patches,
/// mean 1 over the rest), written by the rock pass wherever `ROCK`'s cell fraction is above 0
/// when [`Geology::rest`] is set (prototype, off by default); read it only then.
pub const REST_ALBEDO: ResourceId = ResourceId::Shared("geology.rest_albedo");
/// Rgba16Float, internal: the quartzite's coarse octave shares at half resolution, six tiles
/// (rock.slang `qzc_*`), written by `geology.rock_coarse` for `geology.rock_material`.
pub const QZ_COARSE: ResourceId = ResourceId::Shared("geology.qz_coarse");

/// Regional attitude of the quartzite beds and joints (Mount Olympus, Wasatch Range):
/// anchor (geodetic lat, lon in degrees, height in m) and azimuths in degrees from north.
/// Joint set A strikes along the cliff faces: the lidar's cliff samples (slope > 50 deg,
/// 1.5 km around the summit, 1.54 M samples of level 23) face north and south-southwest,
/// axial mean downslope azimuth 17.9 deg (resultant 0.40), so the faces strike 108 deg.
/// Set B is at right angles. The bed dip (30 deg to the north) is provisional: not yet
/// measured (lidar ledges or the geologic map's attitudes, geology-0001 log).
const ATTITUDE_ANCHOR: (f64, f64, f64) = (40.6566, -111.7712, 2800.0);
const JOINT_A_NORMAL_AZ: f64 = 17.9;
const BED_DIP: (f64, f64) = (30.0, 17.9); // dip, dip azimuth
/// Spacings (m) of the beds and joint sets, as quartzite.slang QZ_BED, QZ_JA, QZ_JB; the
/// camera phases are reduced modulo 64 spacings in f64.
const SPACING_BED: f64 = 1.5;
const SPACING_JA: f64 = 2.0;
const SPACING_JB: f64 = 3.5;

/// Lithology classes (ids are the index; `index.json` "lithology" must match).
pub const LITHOLOGY: [&str; 9] =
    ["none", "unconsolidated", "quartzite-sandstone", "carbonate", "shale-mudstone", "granitic", "volcanic", "metamorphic", "other"];

const PAGE: usize = 64;
const MAX_LEVEL: usize = 32;
/// One level of the field: dense page grid over one face.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub face: u32,
    pub pi0: u32,
    pub pj0: u32,
    pub npi: u32,
    pub npj: u32,
    /// Page index per grid position (row-major over npi), `u32::MAX` = none.
    pub slots: Vec<u32>,
}

/// The rock exposure field in memory.
pub struct RockField {
    pub dir: PathBuf,
    pub levels: Vec<Option<Level>>,
    /// 4096 words per page: f | page-local mask index << 8 (0xFFFF none) | (lith | k code << 4 | rest class << 7) << 24.
    pub cells: Vec<u32>,
    /// Per page slot: first word of its masks in `masks` (`u32::MAX` none).
    pub mask_base: Vec<u32>,
    /// Rock margins, [`MASK_WORDS`] each: the 4-bit code u of sub-cell (x, y) of the cell is
    /// nibble (y * 16 + x) & 7 of word (y * 16 + x) >> 3; the margin q - t is (u - 7.5) x 2 deg
    /// and u >= 8 is rock. Word 32 is the edge offset (f32 degrees).
    pub masks: Vec<u32>,
    /// Per page slot: first word of its lidar cover page in `cover` (`u32::MAX` none).
    pub cover_base: Vec<u32>,
    /// Lidar cover (ADR 0025 decisions 7 and 8), 2048 words per page: the u16 code of cell
    /// (ci, cj) of the page is half (cj * 64 + ci) & 1 of word (cj * 64 + ci) >> 1. Low byte:
    /// 0 not measured, else tree cover (code - 1) / 254; high byte: shrub share of the ground / 255.
    pub cover: Vec<u32>,
    /// Per lithology: rock albedo end member (linear rgb), w 1 where measured. Slot 0 (lithology
    /// "none", no rock) holds the conifer canopy end member of rest class 1.
    pub end_members: [[f32; 4]; 9],
}

/// A decoded cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellValue {
    pub f: f32,
    /// Page-local rock mask index, if the cell has one (0 < f < 1 on lidar).
    pub mask: Option<u16>,
    pub lith: u8,
    /// Topographic albedo factor: terrain's albedo here times k is the flat-equivalent albedo.
    pub k_topo: f32,
    /// Rest class 1: the non-rock part is conifer crowns over rock ground (ADR 0025).
    pub stand_on_rock: bool,
}

/// Range of the topographic albedo factor (4-bit code; `index.json` "topographic").
pub const K_MIN: f32 = 0.76;
pub const K_MAX: f32 = 1.96;

/// The factor of a 4-bit code.
pub fn topo_factor(code: u8) -> f32 {
    K_MIN + code as f32 * (K_MAX - K_MIN) / 15.0
}

pub fn decode(w: u32) -> CellValue {
    CellValue {
        f: (w & 255) as f32 / 255.0,
        mask: Some(((w >> 8) & 0xFFFF) as u16).filter(|&m| m != 0xFFFF),
        lith: ((w >> 24) & 15) as u8,
        k_topo: topo_factor(((w >> 28) & 7) as u8),
        stand_on_rock: (w >> 31) & 1 == 1,
    }
}

impl RockField {
    /// `$STW_GEOLOGY_ROCK`, else `$STW_DATA/derived/geology/rock/v2`.
    pub fn default_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("STW_GEOLOGY_ROCK") {
            return d.into();
        }
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("derived/geology/rock/v2")
    }

    pub fn open(dir: &Path) -> Result<Self, String> {
        let idx: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("index.json")).map_err(|e| format!("{}: {e}", dir.display()))?)
            .map_err(|e| e.to_string())?;
        let names: Vec<&str> = idx["lithology"].as_array().ok_or("index.json: no lithology")?.iter().filter_map(|v| v.as_str()).collect();
        if names != LITHOLOGY {
            return Err(format!("index.json lithology {names:?} != {LITHOLOGY:?}"));
        }
        let mut end_members = [[0.2, 0.2, 0.2, 0.0]; 9];
        if let Some(e) = idx["end_members"].as_object() {
            for (k, name) in LITHOLOGY.iter().enumerate() {
                if let Some(rgb) = e.get(*name).and_then(|v| v["rgb"].as_array()) {
                    let c: Vec<f32> = rgb.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
                    if c.len() == 3 {
                        end_members[k] = [c[0], c[1], c[2], 1.0];
                    }
                }
            }
        }
        // slot 0 (lithology "none" has no rock): the conifer canopy end member of rest class 1
        if let Some(rgb) = idx["conifer_canopy_rgb"].as_array() {
            let c: Vec<f32> = rgb.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
            if c.len() == 3 {
                end_members[0] = [c[0], c[1], c[2], 1.0];
            }
        }
        let mut levels: Vec<Option<Level>> = vec![None; MAX_LEVEL + 1];
        let mut cells = Vec::new();
        let mut slot_of = std::collections::HashMap::new();
        for l in idx["levels"].as_array().ok_or("index.json: no levels")? {
            let file = l["file"].as_str().ok_or("level without file")?;
            let bytes = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
            if bytes.len() < 20 || &bytes[..8] != b"STWRPG01" {
                return Err(format!("{file}: bad header"));
            }
            let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
            let (level, n, page) = (u(8) as usize, u(12) as usize, u(16) as usize);
            if page != PAGE || level > MAX_LEVEL || bytes.len() != 20 + 12 * n + n * PAGE * PAGE * 4 {
                return Err(format!("{file}: bad size"));
            }
            let keys: Vec<[u32; 3]> = (0..n).map(|k| [u(20 + 12 * k), u(24 + 12 * k), u(28 + 12 * k)]).collect();
            if keys.is_empty() {
                continue;
            }
            let face = keys[0][0];
            if keys.iter().any(|k| k[0] != face) {
                return Err(format!("{file}: pages on more than one face (one face per level for now)"));
            }
            let pi0 = keys.iter().map(|k| k[1]).min().unwrap();
            let pj0 = keys.iter().map(|k| k[2]).min().unwrap();
            let npi = keys.iter().map(|k| k[1]).max().unwrap() - pi0 + 1;
            let npj = keys.iter().map(|k| k[2]).max().unwrap() - pj0 + 1;
            let mut slots = vec![u32::MAX; (npi * npj) as usize];
            let base = (cells.len() / (PAGE * PAGE)) as u32;
            for (k, key) in keys.iter().enumerate() {
                slots[((key[2] - pj0) * npi + (key[1] - pi0)) as usize] = base + k as u32;
                slot_of.insert((level, key[0], key[1], key[2]), base + k as u32);
            }
            let payload = &bytes[20 + 12 * n..];
            cells.extend(payload.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
            levels[level] = Some(Level { face, pi0, pj0, npi, npj, slots });
        }
        let mut mask_base = vec![u32::MAX; cells.len() / (PAGE * PAGE)];
        let mut masks = Vec::new();
        if let Some(file) = idx["masks"]["file"].as_str() {
            let bytes = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
            if bytes.len() < 24 || &bytes[..8] != b"STWRMK02" {
                return Err(format!("{file}: bad header"));
            }
            let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
            let (level, n, words) = (u(8) as usize, u(12) as usize, u(16) as usize);
            if words != MASK_WORDS {
                return Err(format!("{file}: {words} words per mask, expected {MASK_WORDS}"));
            }
            let mut off = 24 + 16 * n;
            for k in 0..n {
                let e = 24 + 16 * k;
                let (face, pi, pj, count) = (u(e), u(e + 4), u(e + 8), u(e + 12) as usize);
                if off + count * MASK_WORDS * 4 > bytes.len() {
                    return Err(format!("{file}: bad size"));
                }
                if let Some(&slot) = slot_of.get(&(level, face, pi, pj)) {
                    mask_base[slot as usize] = masks.len() as u32;
                    masks.extend(bytes[off..off + count * MASK_WORDS * 4].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
                }
                off += count * MASK_WORDS * 4;
            }
        }
        let mut cover_base = vec![u32::MAX; cells.len() / (PAGE * PAGE)];
        let mut cover = Vec::new();
        if let Some(file) = idx["cover"]["file"].as_str() {
            let bytes = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
            if bytes.len() < 12 || &bytes[..8] != b"STWRCV02" {
                return Err(format!("{file}: bad header"));
            }
            let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
            let n = u(8) as usize;
            if bytes.len() != 12 + 16 * n + n * 2 * PAGE * PAGE {
                return Err(format!("{file}: bad size"));
            }
            for k in 0..n {
                let e = 12 + 16 * k;
                let key = (u(e) as usize, u(e + 4), u(e + 8), u(e + 12));
                if let Some(&slot) = slot_of.get(&key) {
                    let off = 12 + 16 * n + k * 2 * PAGE * PAGE;
                    cover_base[slot as usize] = cover.len() as u32;
                    cover.extend(bytes[off..off + 2 * PAGE * PAGE].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
                }
            }
        }
        Ok(RockField { dir: dir.to_path_buf(), levels, cells, mask_base, masks, cover_base, cover, end_members })
    }

    /// The word of cell (ci, cj) at `level` on `face`, if present.
    pub fn word(&self, level: usize, face: u32, ci: u32, cj: u32) -> Option<u32> {
        let l = self.levels.get(level)?.as_ref()?;
        if l.face != face {
            return None;
        }
        let (pi, pj) = ((ci as usize / PAGE) as u32, (cj as usize / PAGE) as u32);
        if pi < l.pi0 || pj < l.pj0 || pi - l.pi0 >= l.npi || pj - l.pj0 >= l.npj {
            return None;
        }
        let s = l.slots[((pj - l.pj0) * l.npi + (pi - l.pi0)) as usize];
        (s != u32::MAX).then(|| self.cells[s as usize * PAGE * PAGE + (cj as usize % PAGE) * PAGE + ci as usize % PAGE])
    }

    /// Lidar tree cover of cell (ci, cj) at `level` (ADR 0025 decision 7) and the shrub share
    /// of its ground (decision 8), if measured.
    pub fn cover(&self, level: usize, face: u32, ci: u32, cj: u32) -> Option<(f32, f32)> {
        let l = self.levels.get(level)?.as_ref()?;
        if l.face != face {
            return None;
        }
        let (pi, pj) = ((ci as usize / PAGE) as u32, (cj as usize / PAGE) as u32);
        if pi < l.pi0 || pj < l.pj0 || pi - l.pi0 >= l.npi || pj - l.pj0 >= l.npj {
            return None;
        }
        let s = l.slots[((pj - l.pj0) * l.npi + (pi - l.pi0)) as usize];
        let b = *self.cover_base.get(s as usize)?;
        if b == u32::MAX {
            return None;
        }
        let k = (cj as usize % PAGE) * PAGE + ci as usize % PAGE;
        let code = (self.cover[b as usize + k / 2] >> (16 * (k % 2))) & 0xFFFF;
        (code & 255 > 0).then(|| ((code & 255) as f32 - 1.0) / 254.0).map(|t| (t, (code >> 8) as f32 / 255.0))
    }

    /// GPU tables: per level 0..=32 (face, pi0, pj0, npi, npj, slot_base) and the slots.
    pub fn gpu_tables(&self) -> (Vec<u32>, Vec<u32>) {
        let mut t = vec![0u32; (MAX_LEVEL + 1) * 6];
        let mut slots = Vec::new();
        for (k, l) in self.levels.iter().enumerate() {
            if let Some(l) = l {
                t[k * 6..k * 6 + 6].copy_from_slice(&[l.face, l.pi0, l.pj0, l.npi, l.npj, slots.len() as u32]);
                slots.extend_from_slice(&l.slots);
            }
        }
        if slots.is_empty() {
            slots.push(u32::MAX);
        }
        (t, slots)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RockFrame {
    inv_view_proj: [[f32; 4]; 4],
    /// xyz camera ECEF (f32, for the cell lookup), w radians per pixel
    cam_ecef: [f32; 4],
    dims: [u32; 4],
    /// Camera's finest key (f64, see [`cube_key_f64`]): face, integer i, j, 1 if valid.
    cam_key: [u32; 4],
    /// Fractions of the camera's i, j key units.
    cam_frac: [f32; 4],
    /// d(i, j) / d(position) at the camera, key units per metre (ECEF axes).
    jac_i: [f32; 4],
    jac_j: [f32; 4],
    /// Camera ECEF in 2^-8 m units (floor) and its fraction: materials' lattice.
    cam_q: [i32; 4],
    cam_sub: [f32; 4],
    /// Bed and joint normals (ECEF), w the camera's phase (m) modulo 64 spacings.
    n_bed: [f32; 4],
    n_ja: [f32; 4],
    n_jb: [f32; 4],
    /// Vertical at the anchor (streaks).
    up0: [f32; 4],
    /// Camera minus anchor (m).
    anchor_rel: [f32; 4],
    /// Anchor in 2^-8 m units.
    anchor_q: [i32; 4],
    /// x: 1 evaluates the quartzite material.
    mat_on: [u32; 4],
    /// Sun direction (ECEF, unit) and terrain's sun and sky weights (luminance in w): the
    /// stair compensation of the quartzite material.
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
}

/// ECEF of geodetic (lat, lon in degrees, height in m), WGS84.
fn geodetic_ecef(lat: f64, lon: f64, h: f64) -> glam::DVec3 {
    let (a, e2) = (6378137.0, 6.69437999014e-3);
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let n = a / (1.0 - e2 * la.sin().powi(2)).sqrt();
    glam::DVec3::new((n + h) * la.cos() * lo.cos(), (n + h) * la.cos() * lo.sin(), (n * (1.0 - e2) + h) * la.sin())
}

/// The regional attitude in ECEF: anchor, vertical, bed normal, joint normals A and B.
fn attitude() -> [glam::DVec3; 5] {
    let (lat, lon, h) = ATTITUDE_ANCHOR;
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let up = glam::DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    let east = glam::DVec3::new(-lo.sin(), lo.cos(), 0.0);
    let north = up.cross(east);
    let horiz = |az: f64| east * az.to_radians().sin() + north * az.to_radians().cos();
    let (dip, dip_az) = BED_DIP;
    let n_bed = (up * dip.to_radians().cos() + horiz(dip_az) * dip.to_radians().sin()).normalize();
    [geodetic_ecef(lat, lon, h), up, n_bed, horiz(JOINT_A_NORMAL_AZ), horiz(JOINT_A_NORMAL_AZ + 90.0)]
}

/// Face and finest-unit (i, j) of the geodetic normal at ECEF `x`, in f64 (rock.slang's
/// `cube_key`; S2 quadratic projection, planet-shape cube.rs).
pub fn cube_key_f64(x: glam::DVec3) -> (u32, f64, f64) {
    let p = glam::DVec3::new(x.x, x.y, x.z * 1.00673950).normalize();
    let a = p.abs();
    let axis = if a.x > a.y { if a.x > a.z { 0 } else { 2 } } else if a.y > a.z { 1 } else { 2 };
    let face = if p[axis] < 0.0 { axis + 3 } else { axis } as u32;
    let (u, v) = match face {
        0 => (p.y / p.x, p.z / p.x),
        1 => (-p.x / p.y, p.z / p.y),
        2 => (-p.x / p.z, -p.y / p.z),
        3 => (p.z / p.x, p.y / p.x),
        4 => (p.z / p.y, -p.x / p.y),
        _ => (-p.y / p.z, -p.x / p.z),
    };
    let st = |u: f64| if u >= 0.0 { 0.5 * (1.0 + 3.0 * u).sqrt() } else { 1.0 - 0.5 * (1.0 - 3.0 * u).sqrt() };
    (face, st(u) * 4294967296.0, st(v) * 4294967296.0)
}

struct Shared {
    pipe: wgpu::ComputePipeline,
    pipe_mat: wgpu::ComputePipeline,
    pipe_cs: wgpu::ComputePipeline,
    frame: wgpu::Buffer,
    tables: wgpu::Buffer,
    slots: wgpu::Buffer,
    cells: wgpu::Buffer,
    mask_base: wgpu::Buffer,
    masks: wgpu::Buffer,
    cover_base: wgpu::Buffer,
    cover: wgpu::Buffer,
    qz_seeds: wgpu::Buffer,
    width: u32,
    height: u32,
}

/// The `geology.rock` pass.
pub struct Geology {
    shared: Rc<Shared>,
    pub end_members: [[f32; 4]; 9],
    /// Debug: cover = the cell fraction (no placement).
    pub flat: bool,
    /// The quartzite material on rock (`geology.rock_albedo`, `geology.rock_normal`).
    pub material: bool,
    /// The rest mosaic (`geology.rest_albedo`, ADR 0025 decision 8), a prototype: off unless
    /// `STW_REST=1`. Off, the texture is neither written nor read (consumers test this flag).
    pub rest: bool,
    /// Decoupled octaves (materials-0008): the smooth octaves at half resolution. On unless
    /// `STW_QZ_SPLIT=0` (A/B).
    pub split: bool,
}

fn buffer_init(gpu: &GpuContext, label: &str, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (data.len() as u64).max(16).next_multiple_of(4), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    gpu.queue.write_buffer(&b, 0, data);
    b
}

impl Geology {
    /// Uploads `field`, imports `geology.rock` and registers the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: &RockField) -> Self {
        use wgpu::BufferUsages as B;
        let module = gpu.shader_module("geology", SPIRV);
        let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(ROCK_PASS),
            layout: None,
            module: &module,
            entry_point: Some("rock_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let pipe_mat = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(MATERIAL_PASS),
            layout: None,
            module: &module,
            entry_point: Some("rock_material_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let pipe_cs = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(COARSE_PASS),
            layout: None,
            module: &module,
            entry_point: Some("rock_coarse_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let (t, s) = field.gpu_tables();
        let nonempty = |v: &[u32]| -> Vec<u32> { if v.is_empty() { vec![u32::MAX; 4] } else { v.to_vec() } };
        let cells = nonempty(&field.cells);
        let mask_base = nonempty(&field.mask_base);
        let masks = nonempty(&field.masks);
        let cover_base = nonempty(&field.cover_base);
        let cover = nonempty(&field.cover);
        let shared = Rc::new(Shared {
            pipe,
            pipe_mat,
            pipe_cs,
            frame: buffer_init(gpu, "geology.frame", &[0u8; std::mem::size_of::<RockFrame>()], B::UNIFORM),
            tables: buffer_init(gpu, "geology.rock_tables", bytemuck::cast_slice(&t), B::STORAGE),
            slots: buffer_init(gpu, "geology.rock_slots", bytemuck::cast_slice(&s), B::STORAGE),
            cells: buffer_init(gpu, "geology.rock_cells", bytemuck::cast_slice(&cells), B::STORAGE),
            mask_base: buffer_init(gpu, "geology.rock_mask_base", bytemuck::cast_slice(&mask_base), B::STORAGE),
            masks: buffer_init(gpu, "geology.rock_masks", bytemuck::cast_slice(&masks), B::STORAGE),
            cover_base: buffer_init(gpu, "geology.rock_cover_base", bytemuck::cast_slice(&cover_base), B::STORAGE),
            cover: buffer_init(gpu, "geology.rock_cover", bytemuck::cast_slice(&cover), B::STORAGE),
            qz_seeds: buffer_init(gpu, "geology.qz_seeds", bytemuck::cast_slice(&stw_materials::quartzite_seeds()), B::STORAGE),
            width,
            height,
        });
        graph.import_texture(
            ROCK,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("geology.rock"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        for (id, label) in [(ROCK_ALBEDO, "geology.rock_albedo"), (ROCK_NORMAL, "geology.rock_normal"), (REST_ALBEDO, "geology.rest_albedo")] {
            graph.import_texture(
                id,
                gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }),
            );
        }
        let (hw, hh) = (width.div_ceil(2), height.div_ceil(2));
        graph.import_texture(
            QZ_COARSE,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("geology.qz_coarse"),
                size: wgpu::Extent3d { width: 3 * hw, height: 2 * hh, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        let split = std::env::var("STW_QZ_SPLIT").map_or(true, |v| v != "0");
        graph.add_pass(Box::new(RockPass { shared: shared.clone(), bind: None }));
        if split {
            graph.add_pass(Box::new(CoarsePass { shared: shared.clone(), bind: None }));
        }
        graph.add_pass(Box::new(MaterialPass { shared: shared.clone(), bind: None }));
        Geology { shared, end_members: field.end_members, flat: false, material: true, rest: std::env::var("STW_REST").is_ok_and(|v| v == "1"), split }
    }

    /// Writes this frame's inputs. Call before `run_frame`.
    pub fn set_frame(&self, gpu: &GpuContext, cam: &CameraState, sun: [f32; 3], sun_w: [f32; 3], sky_w: [f32; 3]) {
        let vp = view_proj_rte_f64(cam);
        let pix = 2.0 * (cam.fov_y * 0.5).tan() / cam.viewport.y as f64;
        let mut f = RockFrame::zeroed();
        f.inv_view_proj = vp.inverse().as_mat4().to_cols_array_2d();
        f.cam_ecef = [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, pix as f32];
        f.dims = [self.shared.width, self.shared.height, self.flat as u32, 0];
        // Near pixels take their key from the camera's f64 key plus the Jacobian times their
        // camera-relative position: the f32 ECEF sum in the shader quantises to about 0.5 m,
        // which drew the rock edges as pixel blocks at 100 to 300 m (2026-12-12).
        let (face, ki, kj) = cube_key_f64(cam.pos);
        let mut jac = [[0.0f32; 4]; 2];
        let mut ok = true;
        for (k, e) in [glam::DVec3::X, glam::DVec3::Y, glam::DVec3::Z].into_iter().enumerate() {
            let (fa, ia, ja) = cube_key_f64(cam.pos + e);
            let (fb, ib, jb) = cube_key_f64(cam.pos - e);
            ok &= fa == face && fb == face;
            jac[0][k] = (0.5 * (ia - ib)) as f32;
            jac[1][k] = (0.5 * (ja - jb)) as f32;
        }
        f.cam_key = [face, ki.floor() as u32, kj.floor() as u32, ok as u32];
        f.cam_frac = [ki.fract() as f32, kj.fract() as f32, 0.0, 0.0];
        f.jac_i = jac[0];
        f.jac_j = jac[1];
        // quartzite material: the lattice and the attitude's phases at the camera, in f64
        let q = cam.pos * 256.0;
        let qf = q.floor();
        f.cam_q = [qf.x as i32, qf.y as i32, qf.z as i32, 0];
        f.cam_sub = [(q.x - qf.x) as f32, (q.y - qf.y) as f32, (q.z - qf.z) as f32, 0.0];
        let [anchor, up, n_bed, n_ja, n_jb] = attitude();
        let rel = cam.pos - anchor;
        let phase = |n: glam::DVec3, sp: f64| -> [f32; 4] { [n.x as f32, n.y as f32, n.z as f32, n.dot(rel).rem_euclid(64.0 * sp) as f32] };
        f.n_bed = phase(n_bed, SPACING_BED);
        f.n_ja = phase(n_ja, SPACING_JA);
        f.n_jb = phase(n_jb, SPACING_JB);
        f.up0 = [up.x as f32, up.y as f32, up.z as f32, 0.0];
        f.anchor_rel = [rel.x as f32, rel.y as f32, rel.z as f32, 0.0];
        let aq = (anchor * 256.0).floor();
        f.anchor_q = [aq.x as i32, aq.y as i32, aq.z as i32, 0];
        // STW_QZ_OFF: A/B term switches for the quartzite material (QZ_OFF_* bits), 0 normally
        let off = std::env::var("STW_QZ_OFF").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        f.mat_on = [self.material as u32, off, self.rest as u32, self.split as u32];
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        f.sun = [sun[0], sun[1], sun[2], 0.0];
        f.sun_w = [sun_w[0], sun_w[1], sun_w[2], lum(sun_w)];
        f.sky_w = [sky_w[0], sky_w[1], sky_w[2], lum(sky_w)];
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&f));
    }
}

struct RockPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

fn b(binding: u32, buf: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: buf.as_entire_binding() }
}

impl Pass for RockPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: ROCK_PASS, kind: PassKind::Compute, reads: &[VIS_DEPTH, TERRAIN_NORMAL], writes: &[ROCK, REST_ALBEDO], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(ROCK_PASS),
                layout: &sh.pipe.get_bind_group_layout(0),
                entries: &[
                    b(0, &sh.frame),
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&dv) },
                    b(2, &sh.tables),
                    b(3, &sh.slots),
                    b(4, &sh.cells),
                    b(6, &sh.mask_base),
                    b(7, &sh.masks),
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(r.view(ROCK)) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(r.view(TERRAIN_NORMAL)) },
                    b(13, &sh.cover_base),
                    wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(r.view(REST_ALBEDO)) },
                    b(14, &sh.cover),
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipe);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}

struct MaterialPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

struct CoarsePass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for CoarsePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: COARSE_PASS, kind: PassKind::Compute, reads: &[VIS_DEPTH, ROCK, TERRAIN_NORMAL], writes: &[QZ_COARSE], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(COARSE_PASS),
                layout: &sh.pipe_cs.get_bind_group_layout(0),
                entries: &[
                    b(0, &sh.frame),
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&dv) },
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(r.view(ROCK)) },
                    b(11, &sh.qz_seeds),
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(r.view(TERRAIN_NORMAL)) },
                    wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(r.view(QZ_COARSE)) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipe_cs);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(2).div_ceil(8), sh.height.div_ceil(2).div_ceil(8), 1);
    }
}

impl Pass for MaterialPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: MATERIAL_PASS,
            kind: PassKind::Compute,
            reads: &[VIS_DEPTH, ROCK, TERRAIN_NORMAL, QZ_COARSE],
            writes: &[ROCK_ALBEDO, ROCK_NORMAL],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let entries = [
                b(0, &sh.frame),
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&dv) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(r.view(ROCK_ALBEDO)) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(r.view(ROCK_NORMAL)) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(r.view(ROCK)) },
                b(11, &sh.qz_seeds),
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(r.view(TERRAIN_NORMAL)) },
                // read only when split (mat_on.w), bound always (the layout has it)
                wgpu::BindGroupEntry { binding: 17, resource: wgpu::BindingResource::TextureView(r.view(QZ_COARSE)) },
            ];
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(MATERIAL_PASS), layout: &sh.pipe_mat.get_bind_group_layout(0), entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipe_mat);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CPU twin of rock.slang's rest mosaic (ADR 0025 decision 8), for its area mean.
    fn hash3(a: u32, b: u32, c: u32) -> u32 {
        let mut h = a.wrapping_mul(0x8da6b343) ^ b.wrapping_mul(0xd8163841) ^ c.wrapping_mul(0xcb1ab31f);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b3c6d);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297a2d39);
        h ^= h >> 15;
        h
    }
    fn rest_value3(key: [u32; 3], level: u32) -> [f32; 3] {
        let sh = 32 - level;
        let (gx, gy) = (key[1] >> sh, key[2] >> sh);
        let t = |v: u32| {
            let t = ((v >> (sh - 8)) & 255) as f32 / 256.0;
            t * t * (3.0 - 2.0 * t)
        };
        let (tx, ty) = (t(key[1]), t(key[2]));
        let fl = (key[0] | (level << 3)) ^ 0x100;
        let h = [hash3(fl, gx, gy), hash3(fl, gx.wrapping_add(1), gy), hash3(fl, gx, gy.wrapping_add(1)), hash3(fl, gx.wrapping_add(1), gy.wrapping_add(1))];
        std::array::from_fn(|c| {
            let v = |k: usize| ((h[k] >> [22, 12, 2][c]) & 1023) as f32;
            let a = v(0) + (v(1) - v(0)) * tx;
            let b = v(2) + (v(3) - v(2)) * tx;
            (a + (b - a) * ty) / 511.5 - 1.0
        })
    }
    const SHRUB: [f32; 3] = [0.039, 0.048, 0.026];
    const GRASS: [f32; 3] = [0.142, 0.104, 0.082];
    const SOIL: [f32; 3] = [0.20, 0.17, 0.13];
    const GRASS_SHARE: f32 = 0.65;
    fn rest_mean(s: f32, ch: usize) -> f32 {
        s * SHRUB[ch] + (1.0 - s) * (GRASS_SHARE * GRASS[ch] + (1.0 - GRASS_SHARE) * SOIL[ch])
    }
    fn rest_tone(face: u32, g: (i32, i32), s: f32, ch: usize) -> f32 {
        let h = hash3(face ^ 0x5bd1e995, g.0 as u32, g.1 as u32);
        let u = (h >> 8) as f32 / 16777216.0;
        let j = 0.85 + 0.3 * (h & 255) as f32 / 255.0;
        let cut = s + (1.0 - s) * GRASS_SHARE;
        j * if u < s { SHRUB[ch] } else if u < cut { GRASS[ch] } else { SOIL[ch] }
    }
    /// The ratio at footprints under half a patch (alpha = beta = 1), all three channels.
    fn rest_ratio_near(key: [u32; 3], fp: f32, s: f32) -> [f32; 3] {
        let nz = rest_value3(key, 19);
        let sc = (s + nz[2] * s.min(1.0 - s)).clamp(0.0, 1.0);
        let sh = 32 - 21;
        let amp = 0.6 * (1u32 << sh) as f32;
        let w = ((nz[0] * amp) as i32, (nz[1] * amp) as i32);
        let q = ((key[1] as i32).wrapping_add(w.0), (key[2] as i32).wrapping_add(w.1));
        let g = (q.0 >> sh, q.1 >> sh);
        let m = (1u32 << sh) - 1;
        let fr = ((q.0 as u32 & m) as f32 / (m + 1) as f32, (q.1 as u32 & m) as f32 / (m + 1) as f32);
        let dm = (fr.0.min(1.0 - fr.0) * 4.77, fr.1.min(1.0 - fr.1) * 4.77);
        let a = ((0.5 - dm.0 / fp).clamp(0.0, 1.0), (0.5 - dm.1 / fp).clamp(0.0, 1.0));
        let nb = (if fr.0 < 0.5 { -1 } else { 1 }, if fr.1 < 0.5 { -1 } else { 1 });
        std::array::from_fn(|ch| {
            let t = (1.0 - a.0 - a.1) * rest_tone(key[0], g, sc, ch)
                + a.0 * rest_tone(key[0], (g.0 + nb.0, g.1), sc, ch)
                + a.1 * rest_tone(key[0], (g.0, g.1 + nb.1), sc, ch);
            t / rest_mean(s, ch)
        })
    }

    /// The rest mosaic keeps the rest's measured colour as its area mean (rule 4), and its
    /// shrub share is the requested one, at several shares.
    #[test]
    fn rest_mosaic_mean() {
        let mut x = 0x2545f491u32;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for s in [0.1f32, 0.35, 0.7] {
            let n = 400_000;
            let mut acc = [0f64; 3];
            let mut shrub = 0u32;
            for _ in 0..n {
                // a 25 km x 25 km area of face 2 (2^22 finest units per level-10 cell, about 9.8 km)
                let key = [2u32, 0x6000_0000 + (rnd() & 0x00ff_ffff) * 2, 0x3000_0000 + (rnd() & 0x00ff_ffff) * 2];
                let r = rest_ratio_near(key, 0.3, s);
                for ch in 0..3 {
                    acc[ch] += r[ch] as f64;
                }
                // shrub tones are at most 0.045 in B4, grass and soil at least 0.12
                if r[0] * rest_mean(s, 0) < 0.07 {
                    shrub += 1;
                }
            }
            for (ch, a) in acc.iter().enumerate() {
                let m = a / n as f64;
                assert!((m - 1.0).abs() < 0.02, "share {s} channel {ch}: mean ratio {m}");
            }
            let sh = shrub as f64 / n as f64;
            assert!((sh - s as f64).abs() < 0.03, "share {s}: shrub area {sh}");
        }
    }

    /// Lidar cover codes (ADR 0025 decisions 7 and 8): u16 k of the page, low byte 0 not
    /// measured, else tree cover (code - 1) / 254, high byte the shrub share x 255; pages
    /// without a cover page read as not measured.
    #[test]
    fn cover_decode() {
        let mut bytes = vec![0u8; 4 * PAGE * PAGE];
        bytes[2 * (3 * PAGE + 5)] = 1; // cover 0
        bytes[2 * (3 * PAGE + 5) + 1] = 255; // shrub share 1
        bytes[2 * (3 * PAGE + 6)] = 128; // cover 127 / 254
        bytes[2 * (3 * PAGE + 6) + 1] = 51; // shrub share 0.2
        bytes[2 * (3 * PAGE + 4) + 1] = 99; // shrub byte without a measured cover: not measured
        bytes[2 * PAGE * PAGE + 7] = 255; // second page slot has no cover page
        let words: Vec<u32> = bytes[..2 * PAGE * PAGE].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let field = RockField {
            dir: PathBuf::new(),
            levels: {
                let mut v = vec![None; MAX_LEVEL + 1];
                v[18] = Some(Level { face: 4, pi0: 10, pj0: 20, npi: 2, npj: 1, slots: vec![0, 1] });
                v
            },
            cells: vec![0; 2 * PAGE * PAGE],
            mask_base: vec![u32::MAX; 2],
            masks: Vec::new(),
            cover_base: vec![0, u32::MAX],
            cover: words,
            end_members: [[0.0; 4]; 9],
        };
        let (ci, cj) = (10 * PAGE as u32, 20 * PAGE as u32 + 3);
        assert_eq!(field.cover(18, 4, ci + 5, cj), Some((0.0, 1.0)));
        assert_eq!(field.cover(18, 4, ci + 6, cj), Some((127.0 / 254.0, 0.2)));
        assert_eq!(field.cover(18, 4, ci + 4, cj), None);
        assert_eq!(field.cover(18, 4, ci + PAGE as u32 + 7, 20 * PAGE as u32), None);
        assert_eq!(field.cover(18, 3, ci + 5, cj), None);
    }

    #[test]
    fn near_key_linearisation() {
        // Olympus west face, 1.5 km offsets: the linearised key is within 0.4 m of the exact one
        let lat: f64 = 40.657f64.to_radians();
        let lon: f64 = (-111.781f64).to_radians();
        let (a, e2) = (6378137.0, 6.69437999014e-3);
        let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        let h = 2500.0;
        let c = glam::DVec3::new((n + h) * lat.cos() * lon.cos(), (n + h) * lat.cos() * lon.sin(), (n * (1.0 - e2) + h) * lat.sin());
        let (face, i0, j0) = cube_key_f64(c);
        let d = |e: glam::DVec3| {
            let (fa, ia, ja) = cube_key_f64(c + e);
            let (fb, ib, jb) = cube_key_f64(c - e);
            assert_eq!((fa, fb), (face, face));
            (0.5 * (ia - ib), 0.5 * (ja - jb))
        };
        let (jx, jy, jz) = (d(glam::DVec3::X), d(glam::DVec3::Y), d(glam::DVec3::Z));
        let per_m = (jx.0 * jx.0 + jy.0 * jy.0 + jz.0 * jz.0).sqrt();
        for p in [glam::DVec3::new(1500.0, 0.0, 0.0), glam::DVec3::new(0.0, -1000.0, 1000.0), glam::DVec3::new(-800.0, 800.0, -800.0)] {
            let (_, i, j) = cube_key_f64(c + p);
            let li = i0 + jx.0 * p.x + jy.0 * p.y + jz.0 * p.z;
            let lj = j0 + jx.1 * p.x + jy.1 * p.y + jz.1 * p.z;
            let err_m = (li - i).hypot(lj - j) / per_m;
            assert!(err_m < 0.4, "linearised key off by {err_m} m at {p}");
        }
    }

    #[test]
    fn decode_round_trip() {
        let c = decode(255 | (0x0102 << 8) | (2 << 24));
        assert_eq!(c.f, 1.0);
        assert_eq!(c.mask, Some(0x0102));
        assert_eq!(decode(0xFFFF << 8).mask, None);
        assert_eq!(c.lith, 2);
        assert!(!c.stand_on_rock);
        let c1 = decode((2 | 3 << 4 | 1 << 7) << 24);
        assert!(c1.stand_on_rock);
        assert_eq!(c1.lith, 2);
        assert!((c1.k_topo - 1.0).abs() < 1e-6);
    }

    /// The built field (if present): Mount Olympus's west face is quartzite with rock.
    #[test]
    fn olympus_face_is_quartzite_rock() {
        let dir = RockField::default_dir();
        let Ok(field) = RockField::open(&dir) else {
            eprintln!("no rock field at {}: skipped", dir.display());
            return;
        };
        // level-18 cell of 40.6565 N, 111.7795 W (the face below the summit), face 4
        let (ci, cj) = latlon_cell(40.6565, -111.7795, 18);
        let mut fsum = 0.0;
        let mut quartz = 0;
        for dj in -4..=4i64 {
            for di in -4..=4i64 {
                let w = field.word(18, 4, (ci + di) as u32, (cj + dj) as u32).expect("cell");
                let c = decode(w);
                fsum += c.f;
                quartz += (c.lith == 2) as u32;
            }
        }
        assert!(quartz >= 40, "quartzite cells {quartz} of 81");
        assert!(fsum / 81.0 > 0.15, "mean rock fraction {}", fsum / 81.0);
    }

    /// Cell (i, j) of geodetic (lat, lon) on face 4 (port of build_pages.latlon_to_cell).
    fn latlon_cell(lat: f64, lon: f64, level: u32) -> (i64, i64) {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let (x, y, z) = (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let (u, v) = (z / y, -x / y);
        let st = |u: f64| if u >= 0.0 { 0.5 * (1.0 + 3.0 * u).sqrt() } else { 1.0 - 0.5 * (1.0 - 3.0 * u).sqrt() };
        let n = (1u64 << level) as f64;
        ((st(u) * n) as i64, (st(v) * n) as i64)
    }
}
