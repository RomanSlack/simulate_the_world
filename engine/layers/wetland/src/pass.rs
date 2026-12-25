//! The three wetland passes (crate docs). Register in this order: [`Wetland::new`] right
//! after the terrain bridge, [`Wetland::add_ground`] after the surface resolve and before the
//! water passes, [`Wetland::add_plants`] after them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};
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
/// How far a blade reaches past its plant's root (m): the tallest is 2.8 m, bent by the wind.
const REACH_M: f64 = 3.2;

/// Two triangles per quad over rows of two vertices, blade by blade.
fn strip((blades, seg): (u32, u32)) -> impl Iterator<Item = u16> {
    (0..blades * seg).flat_map(move |q| {
        let v = q / seg * (2 * seg + 2) + q % seg * 2;
        [0, 1, 3, 0, 3, 2].map(|c| (v + c) as u16)
    })
}

/// The part of `runs` whose blocks can reach into the view, as (first instance, count) with
/// neighbours joined. `planes`: inward side planes of the camera-relative view.
fn visible(runs: &[Run], planes: &[glam::DVec4; 4], center: impl Fn(&Run) -> DVec3, out: &mut Vec<(u32, u32)>) {
    out.clear();
    for b in runs {
        let c = center(b).extend(1.0);
        if planes.iter().all(|p| p.dot(c) > -(b.radius + REACH_M)) {
            match out.last_mut() {
                Some(l) if l.0 + l.1 == b.first => l.1 += b.count,
                _ => out.push((b.first, b.count)),
            }
        }
    }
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
}

struct Shared {
    geo_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    cut: wgpu::RenderPipeline,
    blades: [wgpu::RenderPipeline; 3],
    /// The same with six vertices per quad, for STW_WETLAND_FAST=0.
    blades0: [wgpu::RenderPipeline; 3],
    fast: bool,
    strips: wgpu::Buffer,
    ground: wgpu::RenderPipeline,
    plants: wgpu::RenderPipeline,
    frame: wgpu::Buffer,
    slots: wgpu::Buffer,
    bases: wgpu::Buffer,
    field_a: wgpu::TextureView,
    field_b: wgpu::TextureView,
    lin: wgpu::Sampler,
    instances: wgpu::Buffer,
    ranges: Cell<[(u32, u32); 3]>,
    /// What of `ranges` is in view this frame.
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
    runs: RefCell<[Vec<Run>; 3]>,
    pending: RefCell<Option<(Placed, mpsc::Receiver<Plants>)>>,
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
        let blades = ["vs_near", "vs_mid", "vs_far"].map(|v| make(v, "fs_blade", true, Greater));
        let blades0 = ["vs_near0", "vs_mid0", "vs_far0"].map(|v| make(v, "fs_blade", true, Greater));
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
            ranges: Default::default(),
            draws: Default::default(),
            blades0,
            fast: std::env::var("STW_WETLAND_FAST").as_deref() != Ok("0"),
            strips: dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("wetland.strips"), contents: bytemuck::cast_slice(&BLADES.into_iter().flat_map(strip).collect::<Vec<u16>>()), usage: wgpu::BufferUsages::INDEX }),
            active: Cell::new(false),
            geo_layout,
            shade_layout,
            atmo_layout,
            cut,
            blades,
            ground,
            plants: shade_plants,
        });
        graph.add_pass(Box::new(GeometryPass { shared: shared.clone(), terrain_depth, reads: Box::leak(Box::new([terrain_depth])), bind: None }));
        Wetland { shared, field, plane, grid: [ATLAS_COLS as i32, rows as i32], placed: Default::default(), runs: Default::default(), pending: Default::default() }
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
        self.shared.ranges.get().map(|r| r.1)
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
        // Blocks of plants outside the view are not drawn.
        let m = f.view_proj.transpose();
        let planes = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis].map(|p| p / p.truncate().length());
        let (de, dn, dh) = (origin.0 - e, origin.1 - n, h0 - hc);
        let center = |b: &Run| {
            // Twin of `from_plane`.
            let (x, y) = (b.at[0] + de, b.at[1] + dn);
            let a = east * x + north * y;
            a + axis * ((b.at[2] + dh - (x * x + y * y) / (2.0 * (rn + hc)) - a.dot(up)) / axis.dot(up))
        };
        let mut draws = self.shared.draws.borrow_mut();
        for ((out, runs), range) in draws.iter_mut().zip(self.runs.borrow().iter()).zip(self.shared.ranges.get()) {
            if self.shared.fast {
                visible(runs, &planes, center, out);
            } else {
                out.clear();
                out.push(range);
            }
        }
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
            *pending = Some((Placed { at: (e, n, hc), h0, origin }, rx));
        }
        let must = self.placed.borrow().as_ref().is_none_or(|p| far(p) > 40.0);
        let Some((_, rx)) = pending.as_ref() else { return };
        let got = if must { rx.recv().ok() } else { rx.try_recv().ok() };
        let Some(p) = got else { return };
        let (at, _) = pending.take().unwrap();
        let mut first = 0usize;
        let mut ranges = [(0u32, 0u32); 3];
        let mut runs = p.runs.clone();
        for ((range, set), runs) in ranges.iter_mut().zip([&p.near, &p.mid, &p.far]).zip(&mut runs) {
            let count = set.len().min(MAX_PLANTS - first);
            if count > 0 {
                gpu.queue.write_buffer(&self.shared.instances, (first * std::mem::size_of::<Plant>()) as u64, bytemuck::cast_slice(&set[..count]));
            }
            for b in runs.iter_mut() {
                b.count = b.count.min((count as u32).saturating_sub(b.first));
                b.first += first as u32;
            }
            *range = (first as u32, count as u32);
            first += count;
        }
        self.shared.ranges.set(ranges);
        *self.runs.borrow_mut() = runs;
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
        for (k, runs) in sh.draws.borrow().iter().enumerate() {
            let len = BLADES[k].0 * BLADES[k].1 * 6;
            r.set_pipeline(if sh.fast { &sh.blades[k] } else { &sh.blades0[k] });
            for &(first, count) in runs.iter().filter(|r| r.1 > 0) {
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
    fn strips_index_every_blade_row() {
        for (blades, seg) in BLADES {
            let v: Vec<u16> = strip((blades, seg)).collect();
            assert_eq!(v.len() as u32, blades * seg * 6);
            assert_eq!(u32::from(*v.iter().max().unwrap()), blades * (2 * seg + 2) - 1);
        }
    }

    #[test]
    fn blocks_behind_the_camera_are_left_out() {
        let proj = DMat4::perspective_infinite_reverse_rh(1.0, 1.5, 0.1);
        let m = proj.transpose();
        let planes = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis].map(|p| p / p.truncate().length());
        let run = |first, z| Run { first, count: 10, at: [0.0, 0.0, z], radius: 11.0 };
        let mut out = vec![];
        // Looking along -z: ahead, ahead, around the camera, far behind, ahead.
        visible(&[run(0, -50.0), run(10, -90.0), run(20, 5.0), run(30, 60.0), run(40, -30.0)], &planes, |b| DVec3::from(b.at), &mut out);
        assert_eq!(out, [(0, 30), (40, 10)]);
    }
}
