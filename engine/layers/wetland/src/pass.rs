//! The three wetland passes (crate docs). Register in this order: [`Wetland::new`] right
//! after the terrain bridge, [`Wetland::add_ground`] after the surface resolve and before the
//! water passes, [`Wetland::add_plants`] after them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};
use stw_water_rivers::planform::Plane;

use crate::field::{N, TILE_M, WetField};
use crate::plants::{self, MAX_PLANTS, Plant, Plants, Run};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wetland.spv"));
pub const GEOMETRY: &str = "wetland.geometry";
pub const GROUND: &str = "wetland.ground";
pub const PLANTS: &str = "wetland.plants";
const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
const SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
const G_ALBEDO: ResourceId = ResourceId::Shared("wetland.albedo");
const G_NORMAL: ResourceId = ResourceId::Shared("wetland.normal");
const G_DEPTH: ResourceId = ResourceId::Shared("wetland.depth");
const ATLAS_COLS: usize = 32;
/// Blades and segments per plant of vs_near, vs_mid and vs_far.
const BLADES: [(u32, u32); 3] = [(11, 7), (9, 3), (5, 2)];

/// Two triangles per quad between rows of two vertices, blade by blade: a row is computed
/// once instead of three times.
fn strip((blades, seg): (u32, u32)) -> impl Iterator<Item = u16> {
    (0..blades * seg).flat_map(move |q| {
        let v = q / seg * (2 * seg + 2) + q % seg * 2;
        [0, 1, 3, 0, 3, 2].map(|c| (v + c) as u16)
    })
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    sun: [f32; 4],
    up: [f32; 4],
    east: [f32; 4],
    north: [f32; 4],
    axis: [f32; 4],
    cam_q: [f32; 4],
    tile: [i32; 4],
    grid: [i32; 4],
    wind: [f32; 4],
    sun_q: [f32; 4],
    lake: [f32; 4],
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct WetlandFrame {
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection.
    pub view_proj: DMat4,
    pub px_angle: f64,
    pub sun_dir: DVec3,
    pub sun_vis: bool,
    pub pre_exposure: f64,
    pub time_s: f64,
    /// Wind near the ground, ECEF m/s.
    pub wind: DVec3,
    /// Great Salt Lake level (ellipsoidal m) at the camera, and 1 km east and north of it.
    pub lake: Option<[f64; 3]>,
}

struct Placed {
    /// Plane position the plants were chosen around and their base height reference.
    at: (f64, f64, f64),
    h0: f64,
    /// 256 m tile origin their positions count from.
    origin: (f64, f64),
    /// The near, mid and far plants by tile.
    runs: [Vec<Run>; 3],
}

struct Shared {
    geo_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    cut: wgpu::RenderPipeline,
    blades: [wgpu::RenderPipeline; 3],
    /// Triangles of the three plant meshes, one after the other.
    strips: wgpu::Buffer,
    /// `STW_WETLAND_FAST=0`: no shared vertices, and the shaders do work that cannot show.
    fast: bool,
    ground: wgpu::RenderPipeline,
    plants: wgpu::RenderPipeline,
    frame: wgpu::Buffer,
    slots: wgpu::Buffer,
    bases: wgpu::Buffer,
    field_a: wgpu::TextureView,
    field_b: wgpu::TextureView,
    lin: wgpu::Sampler,
    instances: wgpu::Buffer,
    /// This frame's (first plant, count) draws, near, mid and far.
    draws: RefCell<[Vec<(u32, u32)>; 3]>,
    /// The camera can see wet ground this frame.
    active: Cell<bool>,
}

pub struct Wetland {
    shared: Rc<Shared>,
    field: Arc<WetField>,
    plane: Plane,
    grid: [i32; 2],
    placed: RefCell<Option<Placed>>,
    pending: RefCell<Option<(Placed, mpsc::Receiver<Plants>)>>,
    /// Draw only the plants in view (`STW_WETLAND_CULL=0`: all of them).
    cull: bool,
}

const GEO_COLOR: &[ColorTarget] = &[
    ColorTarget { id: G_ALBEDO, clear: Some(wgpu::Color::TRANSPARENT) },
    ColorTarget { id: G_NORMAL, clear: Some(wgpu::Color::TRANSPARENT) },
    ColorTarget { id: G_DEPTH, clear: Some(wgpu::Color::TRANSPARENT) },
];

fn tex_entry(binding: u32, filterable: bool, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}

impl Wetland {
    /// Uploads the field and registers `wetland.geometry`. `terrain_depth`: the terrain's own
    /// depth, already copied to `vis.depth`.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, w: u32, h: u32, field: Arc<WetField>, plane: Plane, terrain_depth: ResourceId) -> Self {
        use wgpu::util::DeviceExt;
        let dev = &gpu.device;
        for (id, format) in [(G_ALBEDO, wgpu::TextureFormat::Rgba16Float), (G_NORMAL, wgpu::TextureFormat::Rgba16Float), (G_DEPTH, wgpu::TextureFormat::R32Float)] {
            graph.import_texture(
                id,
                dev.create_texture(&wgpu::TextureDescriptor {
                    label: Some(id.name()),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }),
            );
        }
        let all = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let frag = wgpu::ShaderStages::FRAGMENT;
        let buffer = |binding, uniform: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: all,
            ty: wgpu::BindingType::Buffer {
                ty: if uniform { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: true } },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let sampler = wgpu::BindGroupLayoutEntry { binding: 6, visibility: all, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None };
        let field_entries = [buffer(0, true), tex_entry(1, false, frag), buffer(2, false), buffer(3, false), tex_entry(4, true, all), tex_entry(5, true, all), sampler];
        let mut geo = field_entries.to_vec();
        geo.push(buffer(7, false));
        let mut shade = field_entries.to_vec();
        shade.extend([tex_entry(8, false, frag), tex_entry(9, false, frag), tex_entry(10, false, frag), tex_entry(11, false, frag)]);
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("wetland"), entries });
        let geo_layout = layout(&geo);
        let shade_layout = layout(&shade);
        let atmo_layout = stw_atmosphere::sky_pass::consumer_layout(dev);
        let pl = |sets: &[Option<&wgpu::BindGroupLayout>]| dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("wetland"), bind_group_layouts: sets, ..Default::default() });
        let geo_pl = pl(&[Some(&geo_layout)]);
        let shade_pl = pl(&[Some(&shade_layout), Some(&atmo_layout)]);
        let module = gpu.shader_module("wetland", SPIRV);
        let make = |vs: &str, fs: &str, geometry: bool, compare: wgpu::CompareFunction| {
            let plain = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
            let gbuf = [plain(wgpu::TextureFormat::Rgba16Float), plain(wgpu::TextureFormat::Rgba16Float), plain(wgpu::TextureFormat::R32Float)];
            // Premultiplied over color.hdr; its alpha (rod channel, ADR 0013) is kept.
            let over = [Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })];
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(if geometry { &geo_pl } else { &shade_pl }),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: geometry.then(|| wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: if geometry { &gbuf } else { &over } }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction::{Always, Greater};
        let cut = make("vs_full", "fs_cut", true, Always);
        let fast = std::env::var("STW_WETLAND_FAST").as_deref() != Ok("0");
        let blades = if fast { ["vs_near", "vs_mid", "vs_far"] } else { ["vs_near0", "vs_mid0", "vs_far0"] }.map(|v| make(v, "fs_blade", true, Greater));
        let ground = make("vs_full", "fs_ground", false, Always);
        let shade_plants = make("vs_full", "fs_plants", false, Always);

        // Field atlas.
        let tiles = field.base.len();
        let rows = tiles.div_ceil(ATLAS_COLS).max(1);
        let atlas = |label, data: &[[half::f16; 4]]| {
            let (aw, ah) = (ATLAS_COLS * N, rows * N);
            let mut img = vec![[half::f16::ZERO; 4]; aw * ah];
            for t in 0..tiles {
                for y in 0..N {
                    let to = (t / ATLAS_COLS * N + y) * aw + t % ATLAS_COLS * N;
                    img[to..to + N].copy_from_slice(&data[(t * N + y) * N..][..N]);
                }
            }
            let bytes: Vec<u16> = img.iter().flatten().map(|v| v.to_bits()).collect();
            dev.create_texture_with_data(
                &gpu.queue,
                &wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: aw as u32, height: ah as u32, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                Default::default(),
                bytemuck::cast_slice(&bytes),
            )
            .create_view(&Default::default())
        };
        let store = |label, data: &[u8]| dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: data, usage: wgpu::BufferUsages::STORAGE });
        let bases = if tiles == 0 { vec![0.0] } else { field.base.clone() };
        let shared = Rc::new(Shared {
            slots: store("wetland.slots", bytemuck::cast_slice(&field.slots)),
            bases: store("wetland.bases", bytemuck::cast_slice(&bases)),
            field_a: atlas("wetland.field_a", &field.a),
            field_b: atlas("wetland.field_b", &field.b),
            lin: dev.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            frame: dev.create_buffer(&wgpu::BufferDescriptor { label: Some("wetland.frame"), size: std::mem::size_of::<FrameU>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            instances: dev.create_buffer(&wgpu::BufferDescriptor { label: Some("wetland.plants"), size: (MAX_PLANTS * std::mem::size_of::<Plant>()) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            draws: Default::default(),
            active: Cell::new(false),
            geo_layout,
            shade_layout,
            atmo_layout,
            cut,
            blades,
            strips: dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("wetland.strips"), contents: bytemuck::cast_slice(&BLADES.into_iter().flat_map(strip).collect::<Vec<u16>>()), usage: wgpu::BufferUsages::INDEX }),
            fast,
            ground,
            plants: shade_plants,
        });
        graph.add_pass(Box::new(GeometryPass { shared: shared.clone(), terrain_depth, reads: Box::leak(Box::new([terrain_depth])), bind: None }));
        Wetland { shared, field, plane, grid: [ATLAS_COLS as i32, rows as i32], placed: Default::default(), pending: Default::default(), cull: std::env::var("STW_WETLAND_CULL").as_deref() != Ok("0") }
    }

    fn add_shade(&self, graph: &mut FrameGraph, name: &'static str) {
        let mut reads = vec![VIS_DEPTH, SUN_VIS, G_ALBEDO, G_NORMAL, G_DEPTH];
        reads.extend_from_slice(stw_atmosphere::sky_pass::CONSUMER_READS);
        graph.add_pass(Box::new(ShadePass { shared: self.shared.clone(), name, reads: Box::leak(reads.into_boxed_slice()), bind: None }));
    }
    pub fn add_ground(&self, graph: &mut FrameGraph) {
        self.add_shade(graph, GROUND);
    }
    pub fn add_plants(&self, graph: &mut FrameGraph) {
        self.add_shade(graph, PLANTS);
    }

    /// Plants drawn this frame, near to far.
    pub fn drawn(&self) -> [u32; 3] {
        self.shared.draws.borrow().each_ref().map(|d| d.iter().map(|r| r.1).sum())
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &WetlandFrame) {
        let c = f.camera_ecef;
        let (lat, lon, hc) = stw_planet_shape::ecef_to_geodetic(c);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        let Plane { anchor, east, north } = self.plane;
        let axis = east.cross(north);
        let (e, n) = self.plane.project(c);
        // Beyond 30 km nothing of this layer is a pixel wide.
        let d = c - anchor;
        self.shared.active.set(!self.field.base.is_empty() && hc < 30_000.0 && d.length() < 90_000.0);
        if !self.shared.active.get() {
            return;
        }
        self.place(gpu, e, n, hc);
        let tile = ((e / TILE_M).floor(), (n / TILE_M).floor());
        let rn = 6_378_137.0 / (1.0 - 0.006_694_379_990_14 * lat.sin().powi(2)).sqrt();
        let v = |a: DVec3, w: f64| [a.x as f32, a.y as f32, a.z as f32, w as f32];
        let sin_el = f.sun_dir.dot(up);
        let (se, sn) = (f.sun_dir.dot(east), f.sun_dir.dot(north));
        let sl = se.hypot(sn).max(1e-6);
        let (h0, origin) = self.placed.borrow().as_ref().map_or((0.0, (0.0, 0.0)), |p| (p.h0, p.origin));
        let u = FrameU {
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            cam: v(c, f.pre_exposure),
            sun: v(f.sun_dir, f.sun_vis as u32 as f64),
            up: v(up, rn + hc),
            east: v(east, f.px_angle),
            north: v(north, f.time_s.rem_euclid(2048.0)),
            axis: v(axis, sin_el),
            cam_q: [(e - tile.0 * TILE_M) as f32, (n - tile.1 * TILE_M) as f32, hc as f32, (h0 - hc) as f32],
            tile: [tile.0 as i32, tile.1 as i32, self.field.i0, self.field.j0],
            grid: [self.field.cols as i32, self.field.rows as i32, self.grid[0], self.grid[1]],
            wind: [f.wind.dot(east) as f32, f.wind.dot(north) as f32, (origin.0 - tile.0 * TILE_M) as f32, (origin.1 - tile.1 * TILE_M) as f32],
            sun_q: [(se / sl) as f32, (sn / sl) as f32, (sl / sin_el.max(0.02)) as f32, self.shared.fast as u32 as f32],
            lake: f.lake.map_or([0.0; 4], |l| [(l[0] - hc) as f32, ((l[1] - l[0]) / 1000.0) as f32, ((l[2] - l[0]) / 1000.0) as f32, 1.0]),
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
        // The plants in view (`place`: wetland.slang from_plane).
        let m = f.view_proj;
        let planes = [m.row(3) + m.row(0), m.row(3) - m.row(0), m.row(3) + m.row(1), m.row(3) - m.row(1)].map(|p: DVec4| p / p.truncate().length());
        let place = |q: [f32; 3]| {
            let (x, y) = (origin.0 + f64::from(q[0]) - e, origin.1 + f64::from(q[1]) - n);
            let a = x * east + y * north;
            a + (f64::from(q[2]) + h0 - hc - (x * x + y * y) / (2.0 * (rn + hc)) - a.dot(up)) / axis.dot(up) * axis
        };
        let placed = self.placed.borrow();
        *self.shared.draws.borrow_mut() = std::array::from_fn(|k| {
            let runs = placed.as_ref().map_or(&[][..], |p| &p.runs[k]);
            if self.cull {
                return plants::in_view(runs, place, [east, north, up], &planes);
            }
            runs.first().map(|r| (r.first, runs.iter().map(|r| r.count).sum())).into_iter().collect()
        });
    }

    /// Chooses the plants around the camera: at once the first time and after a jump, on a
    /// worker thread while moving.
    fn place(&self, gpu: &GpuContext, e: f64, n: f64, hc: f64) {
        let origin = ((e / TILE_M).floor() * TILE_M, (n / TILE_M).floor() * TILE_M);
        let far = |p: &Placed| (p.at.0 - e).hypot(p.at.1 - n).hypot(p.at.2 - hc);
        let mut pending = self.pending.borrow_mut();
        let stale = self.placed.borrow().as_ref().is_none_or(|p| far(p) > plants::STEP_M);
        if stale && pending.is_none() {
            let (field, h0) = (self.field.clone(), hc.floor());
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(plants::build(&field, e, n, h0, hc));
            });
            *pending = Some((Placed { at: (e, n, hc), h0, origin, runs: Default::default() }, rx));
        }
        let must = self.placed.borrow().as_ref().is_none_or(|p| far(p) > 40.0);
        let Some((_, rx)) = pending.as_ref() else { return };
        let got = if must { rx.recv().ok() } else { rx.try_recv().ok() };
        let Some(p) = got else { return };
        let (mut at, _) = pending.take().unwrap();
        let mut first = 0usize;
        for set in [&p.near, &p.mid, &p.far] {
            if !set.is_empty() {
                gpu.queue.write_buffer(&self.shared.instances, (first * std::mem::size_of::<Plant>()) as u64, bytemuck::cast_slice(set));
            }
            first += set.len();
        }
        if p.dropped > 0 {
            eprintln!("stw: WARNING wetland: {} plants, {MAX_PLANTS} fit; the farthest are not drawn", first + p.dropped);
        }
        at.runs = p.runs;
        *self.placed.borrow_mut() = Some(at);
    }
}

fn field_binds<'a>(sh: &'a Shared, depth: &'a wgpu::TextureView) -> Vec<wgpu::BindGroupEntry<'a>> {
    let tv = wgpu::BindingResource::TextureView;
    let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    vec![
        e(0, sh.frame.as_entire_binding()),
        e(1, tv(depth)),
        e(2, sh.slots.as_entire_binding()),
        e(3, sh.bases.as_entire_binding()),
        e(4, tv(&sh.field_a)),
        e(5, tv(&sh.field_b)),
        e(6, wgpu::BindingResource::Sampler(&sh.lin)),
    ]
}

fn depth_only(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

struct GeometryPass {
    shared: Rc<Shared>,
    terrain_depth: ResourceId,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for GeometryPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: GEOMETRY,
            kind: PassKind::Raster(RasterTargets { color: GEO_COLOR, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: self.reads,
            writes: &[],
            max_dispatches: 4,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = depth_only(ctx.resources.texture(self.terrain_depth));
            let mut entries = field_binds(sh, &depth);
            entries.push(wgpu::BindGroupEntry { binding: 7, resource: sh.instances.as_entire_binding() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(GEOMETRY), layout: &sh.geo_layout, entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        if !sh.active.get() {
            return;
        }
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.set_pipeline(&sh.cut);
        r.draw(0..3, 0..1);
        r.set_index_buffer(sh.strips.slice(..), wgpu::IndexFormat::Uint16);
        let mut at = 0;
        for ((pipe, draws), (blades, seg)) in sh.blades.iter().zip(sh.draws.borrow().iter()).zip(BLADES) {
            let len = blades * seg * 6;
            r.set_pipeline(pipe);
            for &(first, count) in draws {
                if sh.fast {
                    r.draw_indexed(at..at + len, 0, first..first + count);
                } else {
                    r.draw(0..len, first..first + count);
                }
            }
            at += len;
        }
    }
}

struct ShadePass {
    shared: Rc<Shared>,
    name: &'static str,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Pass for ShadePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: self.name, kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }), reads: self.reads, writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let depth = depth_only(res.texture(VIS_DEPTH));
            let mut entries = field_binds(sh, &depth);
            for (binding, id) in [(8, G_ALBEDO), (9, G_NORMAL), (10, G_DEPTH), (11, SUN_VIS)] {
                entries.push(wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(res.view(id)) });
            }
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(self.name), layout: &sh.shade_layout, entries: &entries });
            let atmo = stw_atmosphere::sky_pass::consumer_bind_group(ctx.gpu, res, &sh.atmo_layout);
            self.bind = Some((ctx.generation, bg, atmo));
        }
        let mut r = ctx.raster();
        if !sh.active.get() {
            return;
        }
        let (_, bg, atmo) = self.bind.as_ref().unwrap();
        r.set_pipeline(if self.name == GROUND { &sh.ground } else { &sh.plants });
        r.set_bind_group(0, bg, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_use_every_vertex_of_a_plant() {
        for (blades, seg) in BLADES {
            let v: Vec<u16> = strip((blades, seg)).collect();
            assert_eq!(v.len() as u32, blades * seg * 6);
            let used: std::collections::BTreeSet<u16> = v.into_iter().collect();
            assert!(used.into_iter().map(u32::from).eq(0..blades * (2 * seg + 2)));
        }
    }
}
