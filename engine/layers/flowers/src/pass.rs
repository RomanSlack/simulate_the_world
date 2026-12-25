//! The three passes and their per-frame state.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::DVec3;
use rayon::prelude::*;
use stw_core_coords::CameraState;
use stw_ecology::CommunityField;
use stw_planet_shape::{cube::normal_to_key, offset::OffsetAnchor};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};
use stw_terrain::{Terrain, gpu::NORMAL};
use stw_water_lakes::Region;
use wgpu::util::DeviceExt;

use crate::community::{self, Bake, COMMUNITIES, Far, PATCHES};
use crate::mesh::{LODS, Mesh, VARIANTS, Vertex, build_form, projected};
use crate::place::{EDGE, MEADOW_LAYERS, build_meadow_window, Plant, WINDOW, WINDOW_LAYERS, WINDOW_SHIFT, Window, build_window, place, salt, threshold, unit_to_local};
use crate::species::{SLOTS, SPECIES};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flowers.spv"));
pub const PASS_CULL: &str = "flowers.cull";
pub const PASS_DRIFT: &str = "flowers.drift";
pub const PASS_DRAW: &str = "flowers.draw";
/// ADR 0101: the near-vegetation surface, owned by grass, shared by flowers.
const SURFACE: ResourceId = ResourceId::Shared("app.surface_ldr");
const NEAR_VEGETATION: ResourceId = ResourceId::Shared("grass.surface");
const VISIBLE: ResourceId = ResourceId::Shared("flowers.visible");
const ARGS: ResourceId = ResourceId::Shared("flowers.args");

/// Plants are drawn whole inside R0 and handed to the drifts by R1 (m).
const R0_M: f32 = 34.0;
const R1_M: f32 = 58.0;
/// Drifts fade out over this range (inside the 9 km bloom window).
const FAR_M: [f32; 2] = [3200.0, 4200.0];
/// Room for every candidate cell within reach (about 180,000), so none is ever cut.
const MAX_PLANTS: usize = 262_144;
/// List capacity per mesh and level (shader CAP, CAP_AT, CAP_ALL).
const CAP: [u64; LODS] = [256, 2048, 8192, 32768];
const CAP_AT: [u64; LODS] = [0, 256, 2304, 10496];
const CAP_ALL: u64 = 43264;
/// Anchor snap (finest units, about 9 m) and bloom window snap (texels).
const SNAP: u64 = 4096;
const WINDOW_SNAP: i64 = 32;
/// Forbs bend under a few centimetres of wet snow: none are drawn above this depth.
const SNOWED_IN_M: f32 = 0.05;
const TREES: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
const APPLY_AFTER_FRAMES: u64 = 2;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    anchor_rel: [f32; 4],
    basis: [[f32; 4]; 3],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    l2f: [f32; 4],
    window: [i32; 4],
    cell0: [u32; 4],
    lod: [f32; 4],
    wind: [f32; 4],
    wind_field: stw_wind::FieldRows,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SpeciesGpu {
    rgbt: [[f32; 4]; SLOTS],
    drift: [f32; 4],
    flower: [f32; 4],
    green: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CommunityGpu {
    members: [u32; 4],
    /// Leaf area index, height (m).
    stand: [f32; 4],
}

/// The meadow communities on the GPU (ADR 0195).
struct MeadowGpu {
    far: Far,
    communities: wgpu::Buffer,
    table: wgpu::Buffer,
    /// Sine of the sun's elevation the table was made for.
    mu: f32,
    patches: wgpu::Texture,
}

/// Per-frame inputs from the app.
#[derive(Clone, Copy, Debug)]
pub struct FlowerFrame<'a> {
    pub cam: &'a CameraState,
    pub sun: DVec3,
    /// Terrain's forward-shade weights, as grass.
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Day of year of the world clock (ADR 0039).
    pub day_of_year: u32,
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
    /// Snow lying on open ground (m).
    pub snow_depth_m: f32,
}

type Key = (u8, u64, u64, u32);
struct Built {
    key: Key,
    off: OffsetAnchor,
    plants: Vec<Plant>,
    /// Species with a plant here; whether anything blooms in the window at all.
    here: Vec<bool>,
    blooms: bool,
    /// The bloom window when it was rebuilt for this anchor.
    window: Arc<Window>,
    new_window: bool,
}

struct Shared {
    terrain: Arc<Terrain>,
    field: Arc<CommunityField>,
    lakes: Option<Arc<Region>>,
    frame_buf: wgpu::Buffer,
    species: wgpu::Buffer,
    plants: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Per mesh: index count, first index, base vertex.
    ranges: Vec<[u32; 3]>,
    bloom: wgpu::Texture,
    sampler: wgpu::Sampler,
    current: Option<Built>,
    pending: Option<(Key, u64, mpsc::Receiver<Built>)>,
    frame: u64,
    deterministic: bool,
    /// Snow deeper than [`SNOWED_IN_M`] lies on the plants.
    snowed_in: bool,
    /// `trees_broadleaf.surface` exists: the tint stays off its pixels.
    trees: bool,
    no_trees: wgpu::Texture,
    meadow: Option<MeadowGpu>,
}

pub struct Flowers {
    shared: Rc<RefCell<Shared>>,
}

fn build_at(t: &Terrain, field: &CommunityField, lakes: Option<&Region>, key: Key, old: Option<Arc<Window>>, old_doy: u32, meadow: bool) -> Built {
    let (face, i0, j0, doy) = key;
    let snap = |x: u64| (x as i64 >> WINDOW_SHIFT).div_euclid(WINDOW_SNAP) * WINDOW_SNAP - WINDOW as i64 / 2 + WINDOW_SNAP / 2;
    let want = (face, snap(i0), snap(j0));
    let (window, new_window) = match old.filter(|w| (w.face, w.ci, w.cj) == want && old_doy == doy) {
        Some(w) => (w, false),
        None => (Arc::new(if meadow { build_meadow_window } else { build_window }(t, field, doy as f32, want)), true),
    };
    let (off, mut plants) = place(t, &window, lakes, (face, i0, j0), R1_M as f64 + 9.0);
    if plants.len() > MAX_PLANTS {
        eprintln!("stw: WARNING flowers: {} plants, room for {MAX_PLANTS}", plants.len());
        plants.truncate(MAX_PLANTS);
    }
    let here = (0..SPECIES.len()).map(|k| plants.iter().any(|p| p.info[0] == k as u32)).collect();
    let blooms = window.texels.iter().any(|t| *t != [0; 4]);
    Built { key, off, plants, here, blooms, window, new_window }
}

impl Flowers {
    /// Adds the passes. Register after grass (whose `grass.surface` they share).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, terrain: Arc<Terrain>, field: Arc<CommunityField>, trees: bool) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module("stw-flowers", SPIRV);
        let herbs = community::enabled();
        let (mut vtx, mut idx, mut ranges, mut table) = (Vec::<Vertex>::new(), Vec::<u32>::new(), Vec::new(), Vec::new());
        let meshes: Vec<Vec<Vec<Mesh>>> = (0..SPECIES.len()).into_par_iter().map(|k| (0..VARIANTS).map(|v| (0..LODS).map(|l| build_form(k, v, l, herbs)).collect()).collect()).collect();
        for (k, s) in SPECIES.iter().enumerate() {
            let (mut flower, mut green) = ([0f32; 4], [0f32; 4]);
            for v in 0..VARIANTS {
                for lod in 0..LODS {
                    let m = &meshes[k][v][lod];
                    ranges.push([m.idx.len() as u32, idx.len() as u32, vtx.len() as u32]);
                    if lod == LODS - 1 {
                        for (e, el) in [10f32, 35., 80.].iter().enumerate() {
                            // mean plant scale squared: 0.99 (scale 0.50 to 1.42)
                            let [f, g] = projected(m, el.to_radians());
                            flower[e] += f / VARIANTS as f32;
                            green[e] += g / VARIANTS as f32;
                        }
                    }
                    vtx.extend_from_slice(&m.vtx);
                    idx.extend_from_slice(&m.idx);
                }
            }
            flower[3] = s.stem_m;
            green[3] = salt(k) as f32;
            table.push(SpeciesGpu { rgbt: s.rgbt, drift: [s.density, threshold(s.drift_share), EDGE, s.form as u32 as f32], flower, green });
        }
        let init = |label: &str, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let empty = |label: &str, size: u64, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        use wgpu::BufferUsages as U;
        let groups = (SPECIES.len() * VARIANTS) as u64;
        graph.import_buffer(VISIBLE, empty("flowers.visible", groups * CAP_ALL * 4, U::STORAGE));
        graph.import_buffer(ARGS, empty("flowers.args", ranges.len() as u64 * 20, U::STORAGE | U::INDIRECT | U::COPY_DST));
        let bloom = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("flowers.bloom"),
            size: wgpu::Extent3d { width: WINDOW, height: WINDOW, depth_or_array_layers: if herbs { MEADOW_LAYERS } else { WINDOW_LAYERS } as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let meadow = herbs.then(|| {
            let level: Vec<Vec<&Mesh>> = meshes.iter().map(|s| s.iter().map(|v| &v[community::FAR_LOD]).collect()).collect();
            let bake = Bake::new(&level, community::FAR_STRIDE);
            let table: Vec<CommunityGpu> = COMMUNITIES
                .iter()
                .zip(&bake.stand)
                .map(|(c, s)| CommunityGpu { members: std::array::from_fn(|k| crate::species::index(c.members[k].0) as u32), stand: *s })
                .collect();
            MeadowGpu {
                communities: init("flowers.communities", bytemuck::cast_slice(&table), U::STORAGE),
                table: empty("flowers.far_table", (COMMUNITIES.len() * community::ELEVATIONS.len() * community::PHASES * community::ROWS * 16) as u64, U::STORAGE | U::COPY_DST),
                mu: f32::NAN,
                far: bake.far(),
                patches: d.create_texture(&wgpu::TextureDescriptor {
                    label: Some("flowers.patches"),
                    size: wgpu::Extent3d { width: PATCHES, height: PATCHES, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R8Uint,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }),
            }
        });
        // one empty texel: reads outside it are zero, "no tree"
        let no_trees = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("flowers.no_trees"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shared = Rc::new(RefCell::new(Shared {
            terrain,
            field,
            lakes: None,
            frame_buf: empty("flowers.frame", std::mem::size_of::<FrameGpu>() as u64, U::UNIFORM | U::COPY_DST),
            species: init("flowers.species", bytemuck::cast_slice(&table), U::STORAGE),
            plants: empty("flowers.plants", (MAX_PLANTS * std::mem::size_of::<Plant>()) as u64, U::STORAGE | U::COPY_DST),
            vertices: init("flowers.vertices", bytemuck::cast_slice(&vtx), U::VERTEX),
            indices: init("flowers.indices", bytemuck::cast_slice(&idx), U::INDEX),
            ranges,
            bloom,
            sampler: d.create_sampler(&wgpu::SamplerDescriptor { label: Some("flowers.linear"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            current: None,
            pending: None,
            frame: 0,
            deterministic: true,
            snowed_in: false,
            trees,
            no_trees,
            meadow,
        }));
        graph.add_pass(Box::new(CullPass::new(gpu, &module, &shared)));
        graph.add_pass(Box::new(DriftPass::new(gpu, &module, &shared)));
        graph.add_pass(Box::new(DrawPass::new(gpu, &module, &shared)));
        for p in [PASS_CULL, PASS_DRIFT, PASS_DRAW] {
            graph.set_timing_group(p, "flowers");
        }
        Self { shared }
    }

    /// Lakes: no flowers root in open water.
    pub fn set_lakes(&self, lakes: Arc<Region>) {
        self.shared.borrow_mut().lakes = Some(lakes);
    }

    /// As `Grass::set_deterministic`: off applies background builds as soon as they are ready.
    pub fn set_deterministic(&self, on: bool) {
        self.shared.borrow_mut().deterministic = on;
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &FlowerFrame) {
        let s = &mut *self.shared.borrow_mut();
        s.frame += 1;
        s.snowed_in = f.snow_depth_m > SNOWED_IN_M;
        let cam = f.cam;
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam.pos);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let snap = |x: u32| (x as u64 / SNAP) * SNAP + SNAP / 2;
        let want: Key = (k.face, snap(k.i), snap(k.j), f.day_of_year);
        if s.current.is_none() {
            let b = build_at(&s.terrain, &s.field, s.lakes.as_deref(), want, None, 0, s.meadow.is_some());
            s.apply(gpu, b);
        }
        let done = s.pending.as_ref().and_then(|(_, started, rx)| match s.deterministic {
            true => (s.frame >= started + APPLY_AFTER_FRAMES).then(|| rx.recv().ok()),
            false => match rx.try_recv() {
                Ok(b) => Some(Some(b)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
            },
        });
        if let Some(b) = done {
            s.pending = None;
            match b {
                Some(b) => s.apply(gpu, b),
                None => eprintln!("stw: WARNING flowers: a background build failed, trying again"),
            }
        }
        let cur = s.current.as_ref().unwrap();
        if cur.key != want && s.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            let (t, field, lakes, old, doy) = (s.terrain.clone(), s.field.clone(), s.lakes.clone(), cur.window.clone(), cur.key.3);
            let meadow = s.meadow.is_some();
            std::thread::spawn(move || {
                let _ = tx.send(build_at(&t, &field, lakes.as_deref(), want, Some(old), doy, meadow));
            });
            s.pending = Some((want, s.frame, rx));
        }
        let cur = s.current.as_ref().unwrap();
        // the far form is the near plants under today's sun
        if let Some(m) = &mut s.meadow {
            let mu = cur.off.basis.z_axis.dot(f.sun) as f32;
            if (mu - m.mu).abs() > 0.002 || m.mu.is_nan() {
                m.mu = mu;
                gpu.queue.write_buffer(&m.table, 0, bytemuck::cast_slice(&m.far.at(mu)));
            }
        }
        let (_, i0, j0, _) = cur.key;
        let basis = cur.off.basis;
        let r = cur.off.origin() - cam.pos;
        let vp = stw_core_coords::view_proj_rte_f64(cam);
        let col = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let ppr = cam.viewport.y as f64 / (2.0 * (cam.fov_y * 0.5).tan());
        let m = unit_to_local(&cur.off).inverse();
        let at = |c: i64, x: u64| ((c << WINDOW_SHIFT) - x as i64) as i32;
        let fg = FrameGpu {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            anchor_rel: col(r, ppr),
            basis: [col(basis.x_axis, 0.0), col(basis.y_axis, 0.0), col(basis.z_axis, 0.0)],
            sun: col(f.sun, 0.0),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
            l2f: [m.x_axis.x as f32, m.y_axis.x as f32, m.x_axis.y as f32, m.y_axis.y as f32],
            window: [WINDOW as i32, WINDOW_SHIFT as i32, at(cur.window.ci, i0), at(cur.window.cj, j0)],
            cell0: [i0 as u32, j0 as u32, cur.plants.len() as u32, SPECIES.len() as u32],
            // STW_FLOWERS_FAR=1: the far tint right up to the camera, to compare it with the plants
            // (tools/handoff.sh)
            lod: if std::env::var_os("STW_FLOWERS_FAR").is_some() { [0.0, 0.01, FAR_M[0], FAR_M[1]] } else { [R0_M, R1_M, FAR_M[0], FAR_M[1]] },
            wind: [s.meadow.is_some() as u32 as f32, 0.0, 0.0, 0.0],
            wind_field: f.wind_field,
        };
        gpu.queue.write_buffer(&s.frame_buf, 0, bytemuck::bytes_of(&fg));
    }
}

impl Shared {
    fn apply(&mut self, gpu: &GpuContext, b: Built) {
        gpu.queue.write_buffer(&self.plants, 0, bytemuck::cast_slice(&b.plants));
        if b.new_window {
            gpu.queue.write_texture(
                self.bloom.as_image_copy(),
                bytemuck::cast_slice(&b.window.texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WINDOW * 4), rows_per_image: Some(WINDOW) },
                self.bloom.size(),
            );
            if let (Some(m), Some(w)) = (&self.meadow, &b.window.meadow) {
                gpu.queue.write_texture(
                    m.patches.as_image_copy(),
                    &w.patches,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(PATCHES), rows_per_image: Some(PATCHES) },
                    m.patches.size(),
                );
            }
        }
        if self.current.is_none() {
            eprintln!("stw: flowers: {} plants near the camera on day {}", b.plants.len(), b.key.3);
        }
        self.current = Some(b);
    }
    fn active(&self) -> bool {
        !self.snowed_in && self.current.as_ref().is_some_and(|c| !c.plants.is_empty())
    }
}

struct CullPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl CullPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_CULL),
            layout: None,
            module: m,
            entry_point: Some("cull_cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

fn buf(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}
fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

impl Pass for CullPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_CULL, kind: PassKind::Compute, reads: &[], writes: &[VISIBLE, ARGS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if !s.active() {
            return;
        }
        // instance counts start from zero each frame
        let args: Vec<u32> = s.ranges.iter().flat_map(|r| [r[0], 0, r[1], r[2], 0]).collect();
        ctx.gpu.queue.write_buffer(ctx.resources.buffer(ARGS), 0, bytemuck::cast_slice(&args));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_CULL),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[buf(0, &s.frame_buf), buf(2, &s.plants), buf(3, ctx.resources.buffer(VISIBLE)), buf(4, ctx.resources.buffer(ARGS))],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let n = s.current.as_ref().unwrap().plants.len() as u32;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(n.div_ceil(64), 1, 1);
    }
}

const TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: NEAR_VEGETATION, clear: None }];
const DRAW_TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: NEAR_VEGETATION, clear: None }, ColorTarget { id: MOTION, clear: None }];

/// Coverage-blended. `canopy`: also add to the canopy's coverage, the alpha of grass.surface
/// (plants leave it alone).
fn targets(canopy: bool) -> [Option<wgpu::ColorTargetState>; 2] {
    let surface = if canopy { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::COLOR };
    [(stw_terrain::gpu::COLOR_FORMAT, wgpu::ColorWrites::COLOR), (wgpu::TextureFormat::Rgba16Float, surface)]
        .map(|(format, write_mask)| Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask }))
}

struct DriftPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl DriftPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_DRIFT),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: m, entry_point: Some(if shared.borrow().meadow.is_some() { "meadow_fs" } else { "drift_fs" }), compilation_options: Default::default(), targets: &targets(true) }),
            multiview_mask: None,
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

impl Pass for DriftPass {
    fn desc(&self) -> PassDesc {
        // vis.depth is only sampled; declared written to keep the order after grass.draw
        PassDesc { name: PASS_DRIFT, kind: PassKind::Raster(RasterTargets { color: TARGETS, depth: None }), reads: if self.shared.borrow().trees { &[VIS_DEPTH, NORMAL, TREES] } else { &[VIS_DEPTH, NORMAL] }, writes: &[VIS_DEPTH], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.snowed_in || s.current.as_ref().is_none_or(|c| !c.blooms) {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bloom = s.bloom.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
            let none = s.no_trees.create_view(&Default::default());
            let patches = s.meadow.as_ref().map(|m| m.patches.create_view(&Default::default()));
            let mut entries = vec![
                    buf(0, &s.frame_buf),
                    tv(5, &depth),
                    tv(6, &bloom),
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&s.sampler) },
                    tv(8, r.view(NORMAL)),
                    tv(9, if s.trees { r.view(TREES) } else { &none }),
            ];
            match (&s.meadow, &patches) {
                (Some(m), Some(p)) => entries.extend([buf(10, &m.communities), buf(11, &m.table), tv(12, p)]),
                _ => entries.push(buf(1, &s.species)),
            }
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_DRIFT), layout: &self.pipeline.get_bind_group_layout(0), entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

struct DrawPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup, Vec<wgpu::BindGroup>)>,
}

impl DrawPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let [ldr, surf] = targets(false);
        let motion = Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2, 3 => Uint32];
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_DRAW),
            layout: None,
            vertex: wgpu::VertexState {
                module: m,
                entry_point: Some(if shared.borrow().meadow.is_some() { "herb_vs" } else { "plant_vs" }),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: m, entry_point: Some(if shared.borrow().meadow.is_some() { "herb_fs" } else { "plant_fs" }), compilation_options: Default::default(), targets: &[ldr, surf, motion] }),
            multiview_mask: None,
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_DRAW,
            kind: PassKind::Raster(RasterTargets { color: DRAW_TARGETS, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: &[VISIBLE, ARGS],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if !s.active() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let d = &ctx.gpu.device;
            let mut entries = vec![buf(0, &s.frame_buf), buf(1, &s.species), buf(2, &s.plants)];
            entries.extend(s.meadow.as_ref().map(|m| buf(10, &m.communities)));
            let bg = d.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_DRAW), layout: &self.pipeline.get_bind_group_layout(0), entries: &entries });
            let layout = self.pipeline.get_bind_group_layout(1);
            let lists = (0..s.ranges.len())
                .map(|m| {
                    let (group, lod) = (m / LODS, m % LODS);
                    let slice = wgpu::BufferBinding { buffer: ctx.resources.buffer(VISIBLE), offset: (group as u64 * CAP_ALL + CAP_AT[lod]) * 4, size: std::num::NonZeroU64::new(CAP[lod] * 4) };
                    d.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("flowers.list"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(slice) }] })
                })
                .collect();
            self.bind = Some((ctx.generation, bg, lists));
        }
        let args = ctx.resources.buffer(ARGS).clone();
        let b = self.bind.as_ref().unwrap();
        // only species in bloom hereabouts
        let here = &s.current.as_ref().unwrap().here;
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &b.1, &[]);
        e.set_vertex_buffer(0, s.vertices.slice(..));
        e.set_index_buffer(s.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (m, list) in b.2.iter().enumerate() {
            if here[m / (LODS * VARIANTS)] {
                e.set_bind_group(1, list, &[]);
                e.draw_indexed_indirect(&args, m as u64 * 20);
            }
        }
    }
}
