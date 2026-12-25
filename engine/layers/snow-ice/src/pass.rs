//! `snow_ice.cover`: one compute pass after the terrain bridge (reads `vis.depth`) that
//! writes `snow_ice.surface` (Rgba16Float, render size): rgb = cover x snow albedo x
//! terrain's Lambert weights (terrain shade units, no sun visibility), a = cover. The
//! material resolve mixes it over terrain's shade and applies `light.sun_vis` to both.

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::field::SnowField;
use crate::lay;
use crate::{DRIFT_CELL_M, DRIFT_FADE_M, DRIFT_N, MOUND_DEPTH, TAIL_DEPTH, TAIL_K, TAIL_MAX_M, INTERCEPT_DAYS, RELIEF_A_M, RELIEF_H, RELIEF_LATTICE_OFFSET, RELIEF_W_MAX, ALBEDO_AGED, ALBEDO_FRESH, AGE_TAU_DAYS, GNOISE3_RMS, NORMAL_SPAN_PX, Octaves, SHED, SLOPE_FULL_DEG, SLOPE_START_DEG, THRESHOLD_HALF_WIDTH};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/snow.spv"));
pub const PASS_NAME: &str = "snow_ice.cover";
/// Published output (README "Outputs").
pub const SURFACE: ResourceId = ResourceId::Shared("snow_ice.surface");
/// ADR 0038: per-pixel snow albedo inputs for the stand and grass (r ground cover before
/// canopy hiding, g snow albedo green, b depth / 4 m, a fresh-interception share).
pub const GROUND: ResourceId = ResourceId::Shared("snow_ice.ground");
pub const MAX_OCT: usize = 12;
/// `grass.emergent` (ADR 0038 amendment 1): grass's grid of emergent tufts (stw_grass::EMERGENT,
/// same layout: EMERGENT_N^2 u32, EMERGENT_CELL_M cells centred on grass's anchor).
pub const GRASS_EMERGENT: ResourceId = ResourceId::Shared("grass.emergent");
pub const EMERGENT_N: u32 = 384;
pub const EMERGENT_CELL_M: f32 = 0.25;

/// Where `grass.emergent` lies this frame (grass's anchor relative to the camera, ECEF, and the
/// anchor's east and north axes).
#[derive(Clone, Copy, Debug)]
pub struct Emergent {
    pub key: (u8, u64, u64),
    pub anchor_rel: [f32; 3],
    pub basis_e: [f32; 3],
    pub basis_n: [f32; 3],
}
/// Blend from the IMS global field into the region field over this many degrees inside the box.
pub const EDGE_DEG: f32 = 0.1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SnowFrame {
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    cam_units: [i32; 4],
    cam_frac: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    region: [f32; 4],
    region_size: [f32; 4],
    global: [f32; 4],
    alb_fresh: [f32; 4],
    alb_aged: [f32; 4],
    shape: [f32; 4],
    misc: [f32; 4],
    oct: [[u32; 4]; MAX_OCT],
    off: [[u32; 4]; MAX_OCT],
    relief: [f32; 4],
    relief_off: [i32; 4],
    egrid: [f32; 4],
    e_anchor: [f32; 4],
    e_basis_e: [f32; 4],
    e_basis_n: [f32; 4],
    wind: [f32; 4],
    wind2: [f32; 4],
    drift: [f32; 4],
    domain: [f32;4],
    shaded: [f32;4],
    sunny: [f32;4],
    plants: [f32;4],
    bed: [[f32; 4]; 2],
    weather: [f32; 4],
    track_count: [f32;4],
    steps: [[f32; 4]; 64],
    lay_rel: [f32; 4],
    lay_e: [f32; 4],
    lay_n: [f32; 4],
    lay_cell: [f32; 4],
    lay_oct: [f32; 4],
}

/// Emergent-grid cells (dx, dy) whose tuft can reach a point: its mound (radius 1 m) and its
/// tails up to TAIL_MAX_M downwind, 1.1 m either side, for each storm wind (downwind unit
/// (east, north)); deduplicated, padded by one cell. At most MAX_OFFSETS.
pub fn drift_offsets(winds: &[(f32, f32)]) -> Vec<[i32; 2]> {
    let c = EMERGENT_CELL_M;
    let mut v: Vec<[i32; 2]> = Vec::new();
    let r = (1.0 / c).ceil() as i32 + 1;
    for dy in -r..=r {
        for dx in -r..=r {
            v.push([dx, dy]);
        }
    }
    for &(we, wn) in winds {
        let (pe, pn) = (-wn, we);
        let mut along = -1.0f32;
        while along <= TAIL_MAX_M + c {
            let mut across = -1.1f32 - c;
            while across <= 1.1 + c {
                // the tuft lies upwind: x - along w - across p
                let (ox, oy) = (-(along * we + across * pe) / c, -(along * wn + across * pn) / c);
                for (fx, fy) in [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    v.push([(ox + fx).floor() as i32, (oy + fy).floor() as i32]);
                }
                across += 0.5 * c;
            }
            along += 0.5 * c;
        }
    }
    v.sort_unstable();
    v.dedup();
    v.truncate(MAX_OFFSETS);
    v
}
pub const MAX_OFFSETS: usize = 1024;
/// Most offsets one bake group looks up (GROUP_OFFSETS in ../shaders/snow.slang).
pub const GROUP_OFFSETS: usize = 640;

/// `offsets` for every texel of an 8 x 8 bake group, counted from the cell of its first texel.
fn group_offsets(offsets: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let far = (7.0 * DRIFT_CELL_M / EMERGENT_CELL_M).ceil() as i32;
    let mut v: Vec<_> = offsets.iter().flat_map(|o| (0..=far).flat_map(move |y| (0..=far).map(move |x| [o[0] + x, o[1] + y]))).collect();
    v.sort_unstable();
    v.dedup();
    v
}

type BakeKey = ((u8, u64, u64), i32);

/// What the drift map depends on: grass's anchor, and to a centimetre the snow depth, since
/// `grass.emergent` holds what stands out of the snow. By the anchor alone, an observer standing
/// in a storm kept the drifts behind tufts long buried.
fn bake_key(anchor: (u8, u64, u64), depth_m: f32) -> BakeKey {
    (anchor, (depth_m * 100.0).round() as i32)
}

/// Per-frame inputs (all from the app's existing per-frame state).
#[derive(Clone, Copy, Debug)]
pub struct SnowFrameInput {
    pub event: Option<(crate::storm::Snapshot, [f32;4])>,
    pub camera_ecef: DVec3,
    /// Camera-relative clip to position (the resolve's matrix).
    pub inv_view_proj: Mat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights (the resolve's `sun_w`, `sky_w`).
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Sub-data cover detail (false: the measured field only, for A/B).
    pub detail: bool,
    /// grass.emergent this frame (None: no grass, or not yet anchored): mounds and drift tails.
    pub emergent: Option<Emergent>,
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    /// Region and global view of the field, and how often `set_field` replaced them.
    maps: std::cell::RefCell<(wgpu::TextureView, wgpu::TextureView, u64)>,
    sampler: wgpu::Sampler,
    /// grass.emergent is in the graph; else a 1-element stand-in buffer.
    grass: bool,
    emergent_stand_in: wgpu::Buffer,
    relief: wgpu::ComputePipeline,
    bake: wgpu::ComputePipeline,
    drift_view: wgpu::TextureView,
    offsets: wgpu::Buffer,
    /// [`bake_key`] the drift map was baked for; set_frame asks for a bake when it changes.
    baked: std::cell::RefCell<Option<BakeKey>>,
    bake_now: std::cell::Cell<bool>,
    lay_view: wgpu::TextureView,
    /// What the near bed was last drawn from (`bed_inputs`); it is drawn again when that changes.
    bed_held: std::cell::RefCell<Option<SnowFrame>>,
    bed_now: std::cell::Cell<bool>,
    /// STW_SNOW_LEAN=0 brings back the work that cannot show (A/B).
    lean: bool,
    width: u32,
    height: u32,
}

pub struct SnowIce {
    shared: Rc<Shared>,
    pub field: SnowField,
    octaves: Octaves,
    tracks: crate::tracks::Tracks,
    bed: [[f32; 4]; 2],
    weather: [f32; 4],
    lay: std::cell::RefCell<LayField>,
}

/// Source texels of texel `i` of `n` in a level below one of `pn`.
fn span(i: usize, n: usize, pn: usize) -> std::ops::Range<usize> {
    let lo = (2 * i).min(pn - 1);
    let hi = if i + 1 == n { pn } else { (2 * i + 2).min(pn) };
    lo..hi
}

/// Area-mean mip chain of an image with `ch` u8 channels, wgpu sizes (max(1, w >> k));
/// on odd sizes the last texel of a row or column also averages the third child, so every
/// source texel is counted once.
fn mips(w: usize, h: usize, ch: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let mut v = vec![0u8; nw * nh * ch];
        for j in 0..nh {
            for i in 0..nw {
                for c in 0..ch {
                    let (mut s, mut n) = (0u32, 0u32);
                    for y in span(j, nh, ph) {
                        for x in span(i, nw, pw) {
                            s += p[(y * pw + x) * ch + c] as u32;
                            n += 1;
                        }
                    }
                    v[(j * nw + i) * ch + c] = ((s + n / 2) / n) as u8;
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

/// Mip chain of the region field. Snow age is averaged over the snow only: 255 ("no snow")
/// is not an age, and as a number it made day-old snow beside bare ground read a month old.
/// Texels without snow take the age of the nearest snow above them in the chain, so the
/// bilinear filter never meets the sentinel. Snow of unknown age counts as 12 days (as the
/// shader has it outside the region). Depth is averaged as depth, not as the stored sqrt,
/// which lost half the snow of a half-covered cell.
fn region_mips(w: usize, h: usize, region: &[[u8; 4]]) -> Vec<(usize, usize, Vec<u8>)> {
    const UNKNOWN: f32 = 48.0;
    let mut out = mips(w, h, 4, region.as_flattened());
    // Per level and texel: snow share, share x age and squared B (depth), area means.
    let first = region.iter().map(|t| {
        let f = t[0] as f32;
        [f, f * if t[3] == 255 { UNKNOWN } else { t[3] as f32 }, (t[2] as f32).powi(2)]
    });
    let mut snow = vec![first.collect::<Vec<_>>()];
    for k in 1..out.len() {
        let ((pw, ph, _), (nw, nh, _)) = (&out[k - 1], &out[k]);
        let mut v = vec![[0f32; 3]; nw * nh];
        for (j, i) in (0..nh * nw).map(|n| (n / nw, n % nw)) {
            let (ys, xs) = (span(j, *nh, *ph), span(i, *nw, *pw));
            let n = (ys.len() * xs.len()) as f32;
            for t in ys.flat_map(|y| xs.clone().map(move |x| y * pw + x)) {
                for c in 0..3 {
                    v[j * nw + i][c] += snow[k - 1][t][c] / n;
                }
            }
        }
        snow.push(v);
    }
    for k in (0..out.len()).rev() {
        let (nw, nh) = (out[k].0, out[k].1);
        for n in 0..nw * nh {
            let [f, fa, b2] = snow[k][n];
            let age = if f > 0.0 {
                (fa / f).round() as u8
            } else if let Some((cw, ch, up)) = out.get(k + 1) {
                up[((n / nw / 2).min(ch - 1) * cw + (n % nw / 2).min(cw - 1)) * 4 + 3]
            } else {
                UNKNOWN as u8
            };
            out[k].2[n * 4 + 2] = b2.sqrt().round() as u8;
            out[k].2[n * 4 + 3] = age;
        }
    }
    out
}

fn upload(gpu: &GpuContext, label: &str, format: wgpu::TextureFormat, ch: usize, levels: &[(usize, usize, Vec<u8>)]) -> wgpu::TextureView {
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: levels[0].0 as u32, height: levels[0].1 as u32, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (mip, (w, h, data)) in levels.iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * ch) as u32), rows_per_image: Some(*h as u32) },
            wgpu::Extent3d { width: *w as u32, height: *h as u32, depth_or_array_layers: 1 },
        );
    }
    t.create_view(&Default::default())
}

/// Anchor, season step and the bits of the storm winds: `set_field` can change the winds alone.
type LayKey = ((i32, i32), i32, Vec<[u32; 2]>);
type LayBaked = (LayKey, Vec<Vec<Vec<u8>>>);

/// The terrain rank field (`crate::lay`) for the anchor nearest the camera and the season. The
/// first bake of a scene blocks (a still must not depend on timing); later ones run on a worker.
struct LayField {
    ground: Option<std::sync::Arc<lay::Ground>>,
    texture: wgpu::Texture,
    held: Option<LayKey>,
    work: Option<std::thread::JoinHandle<LayBaked>>,
    /// The next frame starts a scene: wait for its own field.
    block: bool,
}

/// Days per season step: the sun's path and the melt share move little within one.
const LAY_DAYS: i32 = 8;

fn bake_lay(ground: &lay::Ground, key: LayKey, winds: Vec<(f32, f32)>) -> LayBaked {
    let t0 = std::time::Instant::now();
    let season = lay::Season::new(f64::from(key.1 * LAY_DAYS), winds);
    let grids = (0..3).map(|k| lay::encode(&lay::bake_level(ground, key.0, lay::N, lay::CELL_M[k], lay::BAKED_W[k], &season), lay::MIPS)).collect();
    eprintln!("stw: snow lay field at {:?}, melt {:.2}: {:.1} s", lay::anchor_deg(key.0), season.melt, t0.elapsed().as_secs_f64());
    (key, grids)
}

impl LayField {
    fn upload(&mut self, gpu: &GpuContext, (key, grids): LayBaked) {
        for (layer, mips) in grids.iter().enumerate() {
            for (m, d) in mips.iter().enumerate() {
                let w = lay::N as u32 >> m;
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &self.texture, mip_level: m as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 }, aspect: wgpu::TextureAspect::All },
                    d,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(w) },
                    wgpu::Extent3d { width: w, height: w, depth_or_array_layers: 1 },
                );
            }
        }
        self.held = Some(key);
    }
}

/// A snow field in GPU memory, for `SnowIce::set_field`. May be made on any thread.
pub struct FieldGpu {
    field: SnowField,
    region: wgpu::TextureView,
    global: wgpu::TextureView,
}

impl FieldGpu {
    pub fn new(gpu: &GpuContext, field: SnowField) -> Self {
        let region = upload(gpu, "snow_ice.region", wgpu::TextureFormat::Rgba8Unorm, 4, &region_mips(field.width, field.height, &field.region));
        let global = upload(gpu, "snow_ice.global", wgpu::TextureFormat::R8Unorm, 1, &mips(SnowField::GLOBAL_W, SnowField::GLOBAL_H, 1, &field.global));
        Self { field, region, global }
    }
}

impl SnowIce {
    /// Gives the pass the ground it lies on: from the next frame snow follows wind shelter,
    /// hollows and sun instead of isotropic noise. `STW_SNOW_LAY=0` keeps the old cover (A/B).
    pub fn set_ground(&self, ground: std::sync::Arc<lay::Ground>) {
        if std::env::var("STW_SNOW_LAY").as_deref() != Ok("0") {
            self.lay.borrow_mut().ground = Some(ground);
        }
    }

    /// The field of another date (ADR 0043), drawn from the next frame on.
    pub fn set_field(&mut self, f: FieldGpu) {
        self.field = f.field;
        let mut maps = self.shared.maps.borrow_mut();
        *maps = (f.region, f.global, maps.2 + 1);
        // the drifts lie along the storm wind of the field
        *self.shared.baked.borrow_mut() = None;
        // a still eye would keep the bed of the old date (`set_frame`)
        *self.shared.bed_held.borrow_mut() = None;
    }

    /// Uploads the field (region RGBA8 and global R8 with area-mean mips, about 18 MB),
    /// imports `snow_ice.surface` and adds the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: SnowField, grass: bool) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("snow_ice", SPIRV);
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            module: &module,
            entry_point: Some("snow_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("snow_ice.frame"),
            size: std::mem::size_of::<SnowFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let FieldGpu { field, region, global } = FieldGpu::new(gpu, field);
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("snow_ice.linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let out = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(SURFACE.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(SURFACE, out);
        let ground = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(GROUND.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(GROUND, ground);
        let emergent_stand_in = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("snow_ice.emergent_stand_in"), size: 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let relief = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("snow_ice.bed"),
            layout: None, module: &module, entry_point: Some("bed_cs"),
            compilation_options: Default::default(), cache: None,
        });
        let bake = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("snow_ice.drift_bake"),
            layout: None,
            module: &module,
            entry_point: Some("drift_bake_cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        let dn = if grass { DRIFT_N } else { 1 };
        let drift = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("snow_ice.drift"),
            size: wgpu::Extent3d { width: dn, height: dn, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let drift_view = drift.create_view(&Default::default());
        let offsets = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("snow_ice.drift_offsets"), size: (MAX_OFFSETS * 8) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let lay_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("snow_ice.lay"),
            size: wgpu::Extent3d { width: lay::N as u32, height: lay::N as u32, depth_or_array_layers: 3 },
            mip_level_count: lay::MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let lay_view = lay_tex.create_view(&Default::default());
        let shared = Rc::new(Shared {
            lay_view,
            pipeline,
            uniforms,
            maps: (region, global, 0).into(),
            sampler,
            grass,
            emergent_stand_in,
            relief,
            bake,
            drift_view,
            offsets,
            baked: std::cell::RefCell::new(None),
            bake_now: std::cell::Cell::new(false),
            bed_held: std::cell::RefCell::new(None),
            bed_now: std::cell::Cell::new(false),
            lean: std::env::var("STW_SNOW_LEAN").as_deref() != Ok("0"),
            width,
            height,
        });
        graph.add_pass(Box::new(BedPass { shared: shared.clone(), bind: None }));
        graph.add_pass(Box::new(SnowPass { shared: shared.clone(), bind: None }));
        SnowIce { shared, field, octaves: Octaves::new(), tracks: Default::default(), bed: [[0.; 4]; 2], weather: [0.; 4], lay: LayField { ground: None, texture: lay_tex, held: None, work: None, block: true }.into() }
    }

    /// Snap the sampling grid to a regional tangent frame. The
    /// fractional camera offset is computed before reducing to f32.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_bed(&mut self, cam: DVec3, up: DVec3, facing: DVec3, contact: bool, altitude: f64, depth: f32, event: Option<crate::storm::Snapshot>) -> [[f32;4];2] {
        let wet = event.map_or(0., |q| q.shade[1]);
        let travel = event.map_or(0., |q| q.transport[2]);
        let feet = (contact && depth > 0.008).then_some(cam - up * altitude);
        self.tracks.advance(feet, up, facing, travel.into(), wet);
        let anchor = (up * 256.).round().normalize();
        let east = DVec3::Z.cross(anchor).try_normalize().unwrap_or(DVec3::Y);
        let north = anchor.cross(east);
        let row = |axis: DVec3| {
            let offset = (cam.dot(axis) * 40.).rem_euclid(1.) / 512.;
            (axis / 12.8).as_vec3().extend((0.5 + offset) as f32).to_array()
        };
        self.bed = if depth > 0.001 && altitude < 7. { [row(east), row(north)] } else { [[0.;4];2] };
        self.weather = [depth, wet, travel, altitude as f32];
        self.bed
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &SnowFrameInput) {
        let mut u = SnowFrame::zeroed();
        if let Some((q, domain)) = f.event {
            u.domain = domain;
            u.track_count[1..].copy_from_slice(&q.transport);
            u.shaded = q.shade;
            u.sunny = q.sunny;
            u.plants = [q.plants[0], q.loading_wind[0], q.loading_wind[1], q.plants[3]];
        }
        u.inv_view_proj = f.inv_view_proj.to_cols_array_2d();
        let c = f.camera_ecef;
        u.bed = self.bed;
        u.weather = self.weather;
        if self.bed[0][3] > 0. {
            let axis = |r: [f32;4]| DVec3::new(r[0] as f64,r[1] as f64,r[2] as f64).normalize();
            u.steps = self.tracks.nearby(c, axis(self.bed[0]), axis(self.bed[1]));
            u.track_count[0] = u.steps.iter().take_while(|r| r[3] != 0.).count() as f32;
        }
        u.camera = [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32];
        let units = c * 256.0;
        let fl = units.floor();
        u.cam_units = [fl.x as i32, fl.y as i32, fl.z as i32, i32::from(self.shared.lean)];
        let fr = units - fl;
        u.cam_frac = [fr.x as f32, fr.y as f32, fr.z as f32, f.detail as u32 as f32];
        u.sun = [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, 0.0];
        u.sun_w = [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0];
        u.sky_w = [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0];
        let [s, n, w, e] = self.field.box_deg;
        u.region = [n as f32, w as f32, (1.0 / self.field.res_deg) as f32, EDGE_DEG];
        u.region_size = [self.field.width as f32, self.field.height as f32, s as f32, e as f32];
        u.global = [90.0, -180.0, 20.0, 0.0];
        u.alb_fresh = [ALBEDO_FRESH[0], ALBEDO_FRESH[1], ALBEDO_FRESH[2], AGE_TAU_DAYS];
        u.alb_aged = [ALBEDO_AGED[0], ALBEDO_AGED[1], ALBEDO_AGED[2], 1.0 / GNOISE3_RMS];
        u.shape = [THRESHOLD_HALF_WIDTH, SHED, SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos()];
        let o = &self.octaves;
        let cell_m = (self.field.res_deg * 111_195.0) as f32;
        u.misc = [NORMAL_SPAN_PX, cell_m, 0.05 * 111_195.0, o.w.len().min(MAX_OCT) as f32];
        for i in 0..o.w.len().min(MAX_OCT) {
            let sd = &o.seed[i];
            u.oct[i] = [sd.s[0], sd.s[1], sd.s[2], o.w[i]];
            u.off[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], o.amp[i].to_bits()];
        }
        // STW_SNOW_RELIEF scales the micro-relief amplitude (A/B; 0 turns it off).
        let k = std::env::var("STW_SNOW_RELIEF").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
        u.relief = [RELIEF_A_M * k, RELIEF_H, RELIEF_W_MAX as f32, INTERCEPT_DAYS];
        u.relief_off = RELIEF_LATTICE_OFFSET;
        // Mounds and drift tails behind grass.emergent's tufts, along the storm's drift wind
        // (meta.json "storm_wind", pipeline/snow/storm_wind.py): up to two modes.
        let modes: Vec<(f32, f32)> = self.field.meta["storm_wind"]["modes"]
            .as_array()
            .map(|m| m.iter().filter_map(|x| Some((x["toward_deg"].as_f64()? as f32, x["share"].as_f64()? as f32))).collect())
            .unwrap_or_default();
        self.lay_frame(gpu, c, &modes, &mut u);
        // STW_SNOW_DRIFT=0 turns them off (A/B).
        let drift = std::env::var("STW_SNOW_DRIFT").as_deref() != Ok("0");
        if let (Some(e), true) = (f.emergent, drift && self.shared.grass && !modes.is_empty()) {
            let dir = |deg: f32| (deg.to_radians().sin(), deg.to_radians().cos()); // (east, north)
            let (a, b) = (modes[0], modes.get(1).copied().unwrap_or((0.0, 0.0)));
            let (ae, an) = dir(a.0);
            let (be, bn) = dir(b.0);
            u.egrid = [1.0, EMERGENT_CELL_M, EMERGENT_N as f32, TAIL_K];
            u.e_anchor = [e.anchor_rel[0], e.anchor_rel[1], e.anchor_rel[2], TAIL_MAX_M];
            u.e_basis_e = [e.basis_e[0], e.basis_e[1], e.basis_e[2], TAIL_DEPTH];
            u.e_basis_n = [e.basis_n[0], e.basis_n[1], e.basis_n[2], MOUND_DEPTH];
            u.wind = [ae, an, a.1, b.1];
            u.wind2 = [be, bn, 0.0, 0.0];
            let mut winds = vec![(ae, an)];
            if b.1 > 0.0 {
                winds.push((be, bn));
            }
            let mut offs = drift_offsets(&winds);
            if self.shared.lean {
                offs = group_offsets(&offs);
            }
            u.drift = [DRIFT_N as f32, DRIFT_CELL_M, offs.len() as f32, 0.0];
            let mut baked = self.shared.baked.borrow_mut();
            let key = bake_key(e.key, self.weather[0]);
            if *baked != Some(key) {
                gpu.queue.write_buffer(&self.shared.offsets, 0, bytemuck::cast_slice(&offs));
                *baked = Some(key);
                self.shared.bake_now.set(true);
            }
            // distance fade of the drift shading (m)
            u.wind2[2] = DRIFT_FADE_M[0];
            u.wind2[3] = DRIFT_FADE_M[1];
        }
        // The bed is read only below 7 m, and a still eye over still snow keeps the last one.
        let mut held = self.shared.bed_held.borrow_mut();
        if self.shared.bake_now.get() || !self.shared.lean {
            *held = None; // new drifts under it
        }
        let inputs = bed_inputs(&u);
        let draw = held.as_ref().is_none_or(|h| bytemuck::bytes_of(h) != bytemuck::bytes_of(&inputs));
        self.shared.bed_now.set(self.bed[0][3] > 0. && draw);
        if self.shared.bed_now.get() {
            *held = Some(inputs);
        }
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
    }

    /// A new scene in the same process: its first frame may not show the last place's snow.
    pub fn restart(&self) {
        let mut l = self.lay.borrow_mut();
        l.work = None;
        l.block = true;
    }

    fn lay_frame(&self, gpu: &GpuContext, cam: DVec3, modes: &[(f32, f32)], u: &mut SnowFrame) {
        let mut l = self.lay.borrow_mut();
        let Some(ground) = l.ground.clone() else { return };
        let (lat, lon) = (cam.z.atan2(0.993_305_620_009_86 * cam.x.hypot(cam.y)), cam.y.atan2(cam.x));
        let (_, mo, d, ..) = self.field.instant;
        let day = (275 * mo as i32) / 9 - 2 * i32::from(mo > 2) + d as i32 - 30;
        let want = (lay::anchor(lat.to_degrees(), lon.to_degrees()), day / LAY_DAYS, modes.iter().map(|m| [m.0.to_bits(), m.1.to_bits()]).collect::<Vec<_>>());
        if std::mem::take(&mut l.block) && l.held.as_ref() != Some(&want) {
            let b = bake_lay(&*ground, want, modes.to_vec());
            l.upload(gpu, b);
        } else if l.work.as_ref().is_some_and(|w| w.is_finished()) {
            if let Ok(b) = l.work.take().unwrap().join() {
                l.upload(gpu, b);
            }
        } else if l.work.is_none() && l.held.as_ref() != Some(&want) && cam.length() < 6.45e6 {
            let winds = modes.to_vec();
            l.work = Some(std::thread::spawn(move || bake_lay(&*ground, want, winds)));
        }
        let Some((a, step, _)) = l.held else { return };
        let (la, lo) = lay::anchor_deg(a);
        let (la, lo) = (la.to_radians(), lo.to_radians());
        let up = DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        // Only the horizontal parts of the offset are read, so any height on the vertical does.
        let origin = DVec3::from_array(lay::ecef(la.to_degrees(), lo.to_degrees(), 2000.0));
        let v = |d: DVec3, w: f32| d.as_vec3().extend(w).to_array();
        let melt = lay::Season::new(f64::from(step * LAY_DAYS), Vec::new()).melt;
        u.lay_rel = v(cam - origin, 1.0);
        u.lay_e = v(east, 1.0 / lay::N as f32);
        u.lay_n = v(up.cross(east), melt);
        let [x, y, z] = lay::CELL_M.map(|c| c as f32);
        u.lay_cell = [x, y, z, lay::DUST_WINTER + (lay::DUST_MELT - lay::DUST_WINTER) * melt];
        let [x, y, z] = lay::BAKED_W.map(|w| w as f32);
        u.lay_oct = [x, y, z, 0.0];
    }
}

/// The frame without the fields `bed_cs` (../shaders/bed.slang) never reads and that change
/// with a still eye: the jittered projection, the sun and the light.
fn bed_inputs(u: &SnowFrame) -> SnowFrame {
    SnowFrame { inv_view_proj: [[0.; 4]; 4], sun: [0.; 4], sun_w: [0.; 4], sky_w: [0.; 4], ..*u }
}

const BED: ResourceId = ResourceId::Shared("terrain.snow_bed");

struct BedPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Pass for BedPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "snow_ice.bed", kind: PassKind::Compute, reads: if self.shared.grass { &[GRASS_EMERGENT] } else { &[] }, writes: &[BED], max_dispatches: 2 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let rebuilt = self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation);
        if rebuilt {
            let r = ctx.resources;
            let bb = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("snow_ice.drift_bake"),
                layout: &sh.bake.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 7, resource: if sh.grass { r.binding(GRASS_EMERGENT) } else { sh.emergent_stand_in.as_entire_binding() } },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&sh.drift_view) },
                    wgpu::BindGroupEntry { binding: 10, resource: sh.offsets.as_entire_binding() },
                ],
            });
            let bed = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("snow_ice.bed"),
                layout: &sh.relief.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&sh.drift_view) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(r.view(BED)) },
                ],
            });
            self.bind = Some((ctx.generation, bb, bed));
        }
        let bed_now = sh.bed_now.replace(false) || rebuilt;
        if !bed_now && !sh.bake_now.get() {
            return;
        }
        let mut c = ctx.compute();
        let (_, bb, bed) = self.bind.as_ref().unwrap();
        if sh.bake_now.replace(false) {
            c.set_pipeline(&sh.bake);
            c.set_bind_group(0, bb, &[]);
            c.dispatch_workgroups(DRIFT_N.div_ceil(8), DRIFT_N.div_ceil(8), 1);
        }
        if bed_now {
            c.set_pipeline(&sh.relief);
            c.set_bind_group(0, bed, &[]);
            c.dispatch_workgroups(64,64,1);
        }
    }
}

struct SnowPass {
    shared: Rc<Shared>,
    /// For this graph generation and field.
    bind: Option<((u64, u64), wgpu::BindGroup)>,
}

const TERRAIN_NORMAL: ResourceId = ResourceId::Shared("terrain.normal");
/// Lighting's sun visibility: no glints in shadow.
const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");

impl Pass for SnowPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[VIS_DEPTH, TERRAIN_NORMAL, LIGHT_SUN_VIS, BED], writes: &[SURFACE, GROUND], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let maps = sh.maps.borrow();
        let key = (ctx.generation, maps.2);
        if self.bind.as_ref().is_none_or(|b| b.0 != key) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&maps.0) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&maps.1) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(r.view(SURFACE)) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(r.view(GROUND)) },
                    wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(r.view(BED)) },
                    wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(r.view(TERRAIN_NORMAL)) },
                    wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(r.view(LIGHT_SUN_VIS)) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&sh.drift_view) },
                    wgpu::BindGroupEntry { binding: 20, resource: wgpu::BindingResource::TextureView(&sh.lay_view) },
                ],
            });
            self.bind = Some((key, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_offsets_fit_and_cover_the_tail() {
        // the 2013-02-01 storm: downwind 348 and 110 deg
        let d = |deg: f32| (deg.to_radians().sin(), deg.to_radians().cos());
        let o = drift_offsets(&[d(348.0), d(110.0)]);
        assert!(o.len() < MAX_OFFSETS, "{} offsets", o.len());
        // a tuft 2 m upwind of the point along wind 1 is in the list
        let (we, wn) = d(348.0);
        let c = [(-2.0 * we / EMERGENT_CELL_M).floor() as i32, (-2.0 * wn / EMERGENT_CELL_M).floor() as i32];
        assert!(o.contains(&c));
        // One list serves a whole bake group: every texel finds its own cells in it.
        let g = group_offsets(&o);
        assert!(g.len() <= GROUP_OFFSETS, "{} group offsets", g.len());
        let cell = |t: f32| ((t + 0.5) * DRIFT_CELL_M / EMERGENT_CELL_M).floor() as i32;
        for start in 0..25 {
            let start = start as f32 * 8.0;
            for t in 0..8 {
                let step = cell(start + t as f32) - cell(start);
                assert!(o.iter().all(|c| g.contains(&[c[0] + step, c[1]]) && g.contains(&[c[0], c[1] + step])));
            }
        }
    }

    #[test]
    fn a_still_eye_keeps_the_bed_and_any_change_under_it_redraws() {
        let base = SnowFrame { bed: [[0.1, 0.2, 0.3, 0.5]; 2], ..SnowFrame::zeroed() };
        let same = |b: SnowFrame| bytemuck::bytes_of(&bed_inputs(&base)) == bytemuck::bytes_of(&bed_inputs(&b));
        // Jitter and light move every frame and the bed does not read them.
        assert!(same(SnowFrame { inv_view_proj: [[0.7; 4]; 4], sun: [1.; 4], sun_w: [2.; 4], sky_w: [3.; 4], ..base }));
        // A step, a print, more snow, wind transport or another tuft grid.
        let mut steps = base.steps;
        steps[3][2] = 1e-3;
        for moved in [
            SnowFrame { cam_frac: [0.01, 0., 0., 0.], ..base },
            SnowFrame { cam_units: [1, 0, 0, 0], ..base },
            SnowFrame { bed: [[0.1, 0.2, 0.3, 0.501]; 2], ..base },
            SnowFrame { weather: [0.2, 0., 0., 0.], ..base },
            SnowFrame { track_count: [0., 0., 0.1, 0.], ..base },
            SnowFrame { e_anchor: [0.1; 4], ..base },
            SnowFrame { steps, ..base },
        ] {
            assert!(!same(moved));
        }
    }

    /// The bed is kept for a still eye; the field of another date must not find the old one.
    #[test]
    fn another_date_redraws_the_bed_of_a_still_eye() {
        if std::env::var_os("STW_SKIP_GPU").is_some() {
            return;
        }
        let gpu = GpuContext::headless().unwrap();
        let field = || SnowField {
            key: String::new(),
            instant: (2013, 2, 1, 15, 0),
            box_deg: [40.0, 41.0, -112.0, -111.0],
            res_deg: 0.25,
            width: 4,
            height: 4,
            region: vec![[0; 4]; 16],
            global: vec![0; SnowField::GLOBAL_W * SnowField::GLOBAL_H],
            meta: serde_json::Value::Null,
        };
        let mut graph = FrameGraph::new(&gpu, 2);
        let mut snow = SnowIce::new(&gpu, &mut graph, 64, 64, field(), false);
        let cam = DVec3::X * 6_378_139.0;
        snow.prepare_bed(cam, DVec3::X, DVec3::Z, false, 2.0, 0.3, None);
        let f = SnowFrameInput {
            event: None,
            camera_ecef: cam,
            inv_view_proj: Mat4::IDENTITY,
            px_angle: 1e-3,
            sun_dir: DVec3::X,
            sun_w: [1.0; 3],
            sky_w: [1.0; 3],
            detail: true,
            emergent: None,
        };
        let drawn = |s: &SnowIce| {
            s.set_frame(&gpu, &f);
            s.shared.bed_now.replace(false)
        };
        assert!(drawn(&snow));
        assert!(!drawn(&snow), "a still eye keeps the bed");
        snow.set_field(FieldGpu::new(&gpu, field()));
        assert!(drawn(&snow), "the bed of the old date was kept");
    }

    /// Ten centimetres of storm bury tufts; a millimetre does not cost a bake.
    #[test]
    fn deeper_snow_asks_for_new_drifts() {
        let anchor = (1, 2, 3);
        assert_ne!(bake_key(anchor, 0.28), bake_key(anchor, 0.38));
        assert_eq!(bake_key(anchor, 0.28), bake_key(anchor, 0.281));
        assert_ne!(bake_key(anchor, 0.28), bake_key((1, 2, 4), 0.28));
    }

    #[test]
    fn mips_keep_the_mean() {
        let (w, h) = (5usize, 3usize);
        let base: Vec<u8> = (0..w * h).map(|i| (i * 17 % 256) as u8).collect();
        let m = mips(w, h, 1, &base);
        assert_eq!(m.len(), 3); // 5x3, 2x1, 1x1 (wgpu: floor(log2 5) + 1)
        assert_eq!((m[1].0, m[1].1), (2, 1));
        // A uniform image stays uniform at every level (no edge texel dropped or doubled).
        for (_, _, v) in mips(7, 5, 2, &[77u8; 70]) {
            assert!(v.iter().all(|&x| x == 77));
        }
        assert_eq!(mips(540, 480, 4, &vec![0; 540 * 480 * 4]).len(), 10);
        assert_eq!(mips(7200, 1800, 1, &vec![0; 7200 * 1800]).len(), 13);
    }

    /// Age 255 means "no snow here". Averaged as a number it made one-day-old snow beside bare
    /// ground read a month old, in the mips and in the bilinear filter of level 0.
    #[test]
    fn bare_ground_does_not_age_the_snow_beside_it() {
        let day_old = [255u8, 255, 100, 4];
        let bare = [0u8, 255, 0, 255];
        let base: Vec<[u8; 4]> = (0..64).map(|i| if i % 8 < 5 { day_old } else { bare }).collect();
        for (w, h, v) in region_mips(8, 8, &base) {
            for (i, t) in v.chunks_exact(4).enumerate() {
                assert_eq!(t[3], 4, "{w}x{h} texel {i}");
            }
        }
        // Snow of unknown age keeps the 12 days the shader gives it.
        for (_, _, v) in region_mips(2, 1, &[[255, 255, 0, 255], bare]) {
            assert!(v.chunks_exact(4).all(|t| t[3] == 48));
        }
    }

    /// B stores sqrt(depth / 4 m), so its plain mean lost half the snow of a half-covered cell.
    #[test]
    fn region_mips_keep_the_snow_volume() {
        let deep = [255u8, 255, 180, 4]; // 1.99 m
        let base: Vec<[u8; 4]> = (0..64).map(|i| if (i + i / 8) % 2 == 0 { deep } else { [0, 255, 0, 255] }).collect();
        let depth = |b: u8| (b as f32 / 255.0).powi(2) * 4.0;
        let want = depth(180) / 2.0;
        for (w, h, v) in region_mips(8, 8, &base) {
            let n = (w * h) as f32;
            let mean = v.chunks_exact(4).map(|t| depth(t[2])).sum::<f32>() / n;
            assert!((mean - want).abs() < 0.02, "{w}x{h}: {mean} m, field {want} m");
        }
    }
}
