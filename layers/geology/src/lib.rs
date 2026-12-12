//! `stw-geology`: what the ground is made of (geology-0001: rock exposure).
//!
//! Spec: `layers/geology/README.md`. Two parts:
//!
//! - [`RockField`]: the rock exposure field built offline by `tools/build_rock.py` from
//!   measured data (HLS June NDVI, terrain's finest slopes, the USGS geologic map of Utah):
//!   per cube-sphere cell the rock fraction, the slope statistics the placement needs and the
//!   lithology, plus per-lithology rock albedo end members.
//! - [`Geology`]: the `geology.rock` pass, which places each cell's rock fraction on the
//!   pixels of that cell (steep first, planet-fixed noise for the edges, prefiltered by the
//!   pixel footprint) and publishes `geology.rock` for the resolve, materials and stands.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3, octave_seed3, split_metres};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rock.spv"));

pub const LAYER_ID: u16 = stw_procgen_core::layer_id("geology").unwrap();
/// Generator version: changing the placement noise re-rolls where the rock sits.
pub const GENERATOR_VERSION: u32 = 1;
/// Same world as terrain (`stw_terrain::height::WORLD_SEED`, "STW_NP01").
pub const WORLD_SEED: u64 = 0x5354_575f_4e50_3031;

pub const ROCK_PASS: &str = "geology.rock";
/// Rgba8Unorm: x rock cover of the pixel (0 to 1, footprint mean), y the cell's rock
/// fraction, z (lithology id | topographic albedo code << 4) / 255 (see [`topo_factor`]),
/// w 1 where the field has data.
pub const ROCK: ResourceId = ResourceId::Shared("geology.rock");

/// Lithology classes (ids are the index; `index.json` "lithology" must match).
pub const LITHOLOGY: [&str; 9] =
    ["none", "unconsolidated", "quartzite-sandstone", "carbonate", "shale-mudstone", "granitic", "volcanic", "metamorphic", "other"];

const PAGE: usize = 64;
const MAX_LEVEL: usize = 32;
const MAX_OCT: usize = 12;
/// Placement noise octaves (`gnoise3` w: cell 2^w lattice units of 2^-8 m): 0.5 m to 32 m (under the 38 m field cell).
const W_FINE: u32 = 7;
const W_COARSE: u32 = 13;
/// Octave amplitude ~ cell^H.
const NOISE_H: f32 = 0.3;
/// Weight of the slope anomaly against the noise (both unit variance).
pub const SLOPE_WEIGHT: f32 = 2.0;
const STREAM_PLACE: u32 = 0;
/// Variance of z = (slope - mu) / max(sigma, 3 deg) over the lidar samples of
/// 6,090 cells with 0.02 < f < 0.98 (std 0.775; layers/geology/tools/cov_twin.py, 2026-12-11).
const Z_VAR: f32 = 0.6;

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
    /// 4096 words per page: f | mu << 8 | sigma << 16 | lith << 24.
    pub cells: Vec<u32>,
    /// Per lithology: rock albedo end member (linear rgb), w 1 where measured.
    pub end_members: [[f32; 4]; 9],
}

/// A decoded cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellValue {
    pub f: f32,
    pub mu_deg: f32,
    pub sigma_deg: f32,
    pub lith: u8,
    /// Topographic albedo factor: terrain's albedo here times k is the flat-equivalent albedo.
    pub k_topo: f32,
}

/// Range of the topographic albedo factor (4-bit code; `index.json` "topographic").
pub const K_MIN: f32 = 0.8;
pub const K_MAX: f32 = 2.0;

/// The factor of a 4-bit code.
pub fn topo_factor(code: u8) -> f32 {
    K_MIN + code as f32 * (K_MAX - K_MIN) / 15.0
}

pub fn decode(w: u32) -> CellValue {
    CellValue {
        f: (w & 255) as f32 / 255.0,
        mu_deg: ((w >> 8) & 255) as f32 * 90.0 / 255.0,
        sigma_deg: ((w >> 16) & 255) as f32 * 45.0 / 255.0,
        lith: ((w >> 24) & 15) as u8,
        k_topo: topo_factor((w >> 28) as u8),
    }
}

impl RockField {
    /// `$STW_GEOLOGY_ROCK`, else `$STW_DATA/derived/geology/rock/v1`.
    pub fn default_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("STW_GEOLOGY_ROCK") {
            return d.into();
        }
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("derived/geology/rock/v1")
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
        let mut levels: Vec<Option<Level>> = vec![None; MAX_LEVEL + 1];
        let mut cells = Vec::new();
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
            }
            let payload = &bytes[20 + 12 * n..];
            cells.extend(payload.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
            levels[level] = Some(Level { face, pi0, pj0, npi, npj, slots });
        }
        Ok(RockField { dir: dir.to_path_buf(), levels, cells, end_members })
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

/// Standard normal CDF (twin of `phi` in rock.slang).
pub fn phi(x: f32) -> f32 {
    let z = x.abs() * std::f32::consts::FRAC_1_SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let y = 1.0 - (((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_7) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-z * z).exp();
    if x >= 0.0 { 0.5 + 0.5 * y } else { 0.5 - 0.5 * y }
}

/// Inverse standard normal CDF (twin of `phi_inv` in rock.slang; Shore 1982).
pub fn phi_inv(p: f32) -> f32 {
    let q = p.clamp(1e-4, 1.0 - 1e-4);
    let a = if q >= 0.5 { q } else { 1.0 - q };
    let x = 5.5556 * (1.0 - ((1.0 - a) / a).powf(0.1186));
    if q >= 0.5 { x } else { -x }
}

/// Standard deviation of one `gnoise3` octave's value (sampled once).
pub fn noise_std() -> f32 {
    let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let s = octave_seed3(&ls, 8, 99);
    let (mut v1, mut v2) = (0.0f64, 0.0f64);
    let n = 16_384u32;
    for i in 0..n {
        let h = stw_procgen_core::pcg4d([i, 0x2545_f491, 3, 17]);
        let p = LatticePoint3 { p: [(h[0] >> 8) as i32, (h[1] >> 8) as i32, (h[2] >> 8) as i32], sub: [0.5, 0.25, 0.75] };
        let x = gnoise3(&p, 8, &s).v as f64;
        v1 += x;
        v2 += x * x;
    }
    let n = n as f64;
    (v2 / n - (v1 / n).powi(2)).sqrt() as f32
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RockFrame {
    inv_view_proj: [[f32; 4]; 4],
    cam: [i32; 4],
    cam_sub: [f32; 4],
    cam_ecef: [f32; 4],
    dims: [u32; 4],
    params: [f32; 4],
    amp: [[f32; 4]; MAX_OCT],
    seed: [[u32; 4]; MAX_OCT],
    off: [[u32; 4]; MAX_OCT],
}

struct Shared {
    pipe: wgpu::ComputePipeline,
    frame: wgpu::Buffer,
    tables: wgpu::Buffer,
    slots: wgpu::Buffer,
    cells: wgpu::Buffer,
    width: u32,
    height: u32,
}

/// The `geology.rock` pass.
pub struct Geology {
    shared: Rc<Shared>,
    octaves: Vec<([f32; 4], [u32; 4], [u32; 4])>,
    pub end_members: [[f32; 4]; 9],
    /// Debug: cover = the cell fraction (no placement).
    pub flat: bool,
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
        let (t, s) = field.gpu_tables();
        let cells: &[u32] = if field.cells.is_empty() { &[0u32; 4] } else { &field.cells };
        let shared = Rc::new(Shared {
            pipe,
            frame: buffer_init(gpu, "geology.frame", &[0u8; std::mem::size_of::<RockFrame>()], B::UNIFORM),
            tables: buffer_init(gpu, "geology.rock_tables", bytemuck::cast_slice(&t), B::STORAGE),
            slots: buffer_init(gpu, "geology.rock_slots", bytemuck::cast_slice(&s), B::STORAGE),
            cells: buffer_init(gpu, "geology.rock_cells", bytemuck::cast_slice(cells), B::STORAGE),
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
        graph.add_pass(Box::new(RockPass { shared: shared.clone(), bind: None }));
        let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
        let sd = noise_std();
        let ws: Vec<u32> = (W_FINE..=W_COARSE).rev().collect();
        let raw: Vec<f32> = ws.iter().map(|&w| ((1u64 << w) as f32 / 256.0).powf(NOISE_H)).collect();
        let norm = raw.iter().map(|a| a * a).sum::<f32>().sqrt();
        let octaves = ws
            .iter()
            .zip(&raw)
            .map(|(&w, a)| {
                let os = octave_seed3(&ls, w, STREAM_PLACE);
                ([a / norm / sd, (1u64 << w) as f32 / 256.0, (a / norm) * (a / norm), 0.0], [os.s[0], os.s[1], os.s[2], w], [os.off.0[0], os.off.0[1], os.off.0[2], 0])
            })
            .collect();
        Geology { shared, octaves, end_members: field.end_members, flat: false }
    }

    /// Writes this frame's inputs. Call before `run_frame`.
    pub fn set_frame(&self, gpu: &GpuContext, cam: &CameraState) {
        let vp = view_proj_rte_f64(cam);
        let (ip, sub) = split_metres(cam.pos.to_array());
        let pix = 2.0 * (cam.fov_y * 0.5).tan() / cam.viewport.y as f64;
        let mut f = RockFrame::zeroed();
        f.inv_view_proj = vp.inverse().as_mat4().to_cols_array_2d();
        f.cam = [ip[0], ip[1], ip[2], self.octaves.len() as i32];
        f.cam_sub = [sub[0] as f32, sub[1] as f32, sub[2] as f32, pix as f32];
        f.cam_ecef = [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, 0.0];
        f.dims = [self.shared.width, self.shared.height, self.flat as u32, 0];
        f.params = [SLOPE_WEIGHT, 3.0, 0.002, Z_VAR];
        for (k, o) in self.octaves.iter().enumerate() {
            f.amp[k] = o.0;
            f.seed[k] = o.1;
            f.off[k] = o.2;
        }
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
        PassDesc { name: ROCK_PASS, kind: PassKind::Compute, reads: &[VIS_DEPTH], writes: &[ROCK], max_dispatches: 1 }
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
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(r.view(ROCK)) },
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The placement keeps the cell fraction: for a Gaussian score with any resolved part,
    /// the mean of Phi((s - t) / sqrt(Vo)) over the cell is f (rule 4), with this crate's
    /// Phi and Phi^-1 approximations, within 0.01.
    #[test]
    fn placement_mean_is_the_fraction() {
        for &f in &[0.02f32, 0.1, 0.3, 0.5, 0.7, 0.9, 0.98] {
            for &vo in &[0.002f32, 0.1, 0.5, 0.9] {
                let v = 1.0f32;
                let t = phi_inv(1.0 - f);
                // s_resolved ~ N(0, v - vo): integrate over it
                let sr = (v - vo).max(0.0).sqrt();
                let mut acc = 0.0f64;
                let mut wsum = 0.0f64;
                for k in -400..=400 {
                    let x = k as f32 / 80.0;
                    let w = (-0.5 * x * x).exp() as f64;
                    acc += w * phi((sr * x - t) / vo.sqrt()) as f64;
                    wsum += w;
                }
                let m = (acc / wsum) as f32;
                assert!((m - f).abs() < 0.01, "f {f} vo {vo}: mean {m}");
            }
        }
    }

    #[test]
    fn phi_and_inverse_agree() {
        for k in 1..100 {
            let p = k as f32 / 100.0;
            assert!((phi(phi_inv(p)) - p).abs() < 0.004, "{p}");
        }
    }

    #[test]
    fn decode_round_trip() {
        let c = decode(255 | (128 << 8) | (64 << 16) | (2 << 24));
        assert_eq!(c.f, 1.0);
        assert!((c.mu_deg - 45.18).abs() < 0.01);
        assert_eq!(c.lith, 2);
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
