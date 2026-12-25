//! `litter.cull` and `litter.draw`, and the litter field as a texture for the ground pass.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::DVec3;
use stw_core_coords::CameraState;
use stw_planet_shape::{cube::normal_to_key, offset::OffsetAnchor};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};
use wgpu::util::DeviceExt;

use crate::field::{Field, LAYERS, N, Plant, SHIFT, window_at};
use crate::mesh::{ALL, LODS, SHAPES, Shape, VARIANTS, Vertex, build};
use crate::place::{Ground, Item, Scene, place, unit_to_local};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/litter.spv"));
pub const PASS_CULL: &str = "litter.cull";
pub const PASS_DRAW: &str = "litter.draw";
/// ADR 0101: the near-vegetation surface, owned by grass, shared by flowers and litter.
const SURFACE: ResourceId = ResourceId::Shared("app.surface_ldr");
const NEAR_VEGETATION: ResourceId = ResourceId::Shared("grass.surface");
const VISIBLE: ResourceId = ResourceId::Shared("litter.visible");
const ARGS: ResourceId = ResourceId::Shared("litter.args");

const MAX_ITEMS: usize = 65_536;
/// List capacity per level of detail (shader CAP, CAP_AT, CAP_ALL).
const CAP: [u64; LODS] = [512, 4096, 16384];
const CAP_AT: [u64; LODS] = [0, 512, 4608];
const CAP_ALL: u64 = 20992;
const MESHES: usize = SHAPES * VARIANTS * LODS;
/// Meshes of lying wood, which also draw a shaded strip of ground each.
const WOOD: usize = (Shape::Branch as usize + 1) * VARIANTS * LODS;
/// The objects are placed again when the camera has moved this many finest units (about 9 m).
const SNAP: u64 = 4096;
const APPLY_AFTER_FRAMES: u64 = 2;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameGpu {
    view_proj: [[f32; 4]; 4],
    anchor: [f32; 4],
    basis: [[f32; 4]; 3],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    count: [u32; 4],
}

/// Uniform of the ground pass (`shaders/litter_app.slang`, `LitterView`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewGpu {
    /// Anchor minus camera (ECEF, m); w: 1 when the field is ready.
    anchor: [f32; 4],
    /// Local axes in ECEF; w: height of the camera modulo 700 m, finest units per metre, 0.
    basis: [[f32; 4]; 3],
    /// Local metres to finest units, row by row.
    l2f: [f32; 4],
    /// Texels per side, texel shift, first texel's corner minus the anchor (finest units).
    window: [i32; 4],
    cell0: [u32; 4],
}

/// Per-frame inputs from the app.
#[derive(Clone)]
pub struct LitterFrame<'a> {
    pub cam: &'a CameraState,
    /// Unit vector to the sun (ECEF), and terrain's forward-shade weights, as grass.
    pub sun: DVec3,
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    pub day_of_year: u32,
    pub leaf_off: bool,
    pub snow_m: f32,
    /// The plants standing within about 380 m on the camera's cube face, in any order, and a
    /// number that changes when they do.
    pub plants: &'a Arc<Vec<Plant>>,
    pub plants_gen: u64,
}

/// Camera height above the ground (m) past which no new surroundings are laid out.
const HIGHEST_M: f64 = 400.0;

type Key = (u8, u64, u64, u32, bool, u64);
struct Built {
    key: Key,
    off: OffsetAnchor,
    items: Vec<Item>,
    field: Arc<Field>,
}

struct Shared {
    ground: Arc<dyn Ground + Send + Sync>,
    frame_buf: wgpu::Buffer,
    view_buf: wgpu::Buffer,
    items: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Per mesh, then per strip: index count, first index, base vertex.
    ranges: Vec<[u32; 3]>,
    field: wgpu::Texture,
    current: Option<Built>,
    pending: Option<(u64, mpsc::Receiver<Built>)>,
    frame: u64,
    deterministic: bool,
    /// Logs, stumps and branches too; off when the deadwood layer draws them.
    wood: bool,
}

pub struct Litter {
    shared: Rc<RefCell<Shared>>,
}

fn build_at(ground: &dyn Ground, plants: &[Plant], key: Key, wood: bool) -> Built {
    let (face, i0, j0, day, leaf_off, _) = key;
    let field = Arc::new(Field::build(face, window_at(i0 as u32, j0 as u32), plants, day));
    let (off, mut items) = place(&Scene { field: &field, plants, ground, day, leaf_off, wood }, i0, j0);
    items.truncate(MAX_ITEMS);
    Built { key, off, items, field }
}

/// Share of broadleaf litter that the herb layer hides on a day of the year: herbs stand above
/// the litter from green-up in May until the first hard frosts of September. The inventory's
/// litter cover is of the ground surface and does not count them. 0.75 is an estimate.
fn herbs(day: u32) -> f32 {
    let d = day as f32;
    0.75 * ((d - 125.0) / 25.0).clamp(0.0, 1.0) * (1.0 - (d - 245.0) / 25.0).clamp(0.0, 1.0)
}

impl Litter {
    /// Adds the passes. Register after grass, whose `grass.surface` they share.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: Arc<dyn Ground + Send + Sync>, wood: bool) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module("stw-ground-litter", SPIRV);
        let (mut vtx, mut idx, mut ranges) = (Vec::<Vertex>::new(), Vec::<u32>::new(), Vec::new());
        for s in ALL {
            for v in 0..VARIANTS {
                for lod in 0..LODS {
                    let m = build(s, v, lod);
                    ranges.push([m.idx.len() as u32, idx.len() as u32, vtx.len() as u32]);
                    vtx.extend(m.vtx);
                    idx.extend(m.idx);
                }
            }
        }
        // the strip: one quad per piece, drawn from the same lists
        ranges.extend([[6, idx.len() as u32, 0]; WOOD]);
        idx.extend(0..6);
        let init = |label: &str, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let empty = |label: &str, size: usize, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage, mapped_at_creation: false });
        use wgpu::BufferUsages as U;
        graph.import_buffer(VISIBLE, empty("litter.visible", SHAPES * VARIANTS * CAP_ALL as usize * 4, U::STORAGE));
        graph.import_buffer(ARGS, empty("litter.args", (MESHES + WOOD) * 20, U::STORAGE | U::INDIRECT | U::COPY_DST));
        let field = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("litter.field"),
            size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: LAYERS as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shared = Rc::new(RefCell::new(Shared {
            ground,
            frame_buf: empty("litter.frame", std::mem::size_of::<FrameGpu>(), U::UNIFORM | U::COPY_DST),
            view_buf: empty("litter.view", std::mem::size_of::<ViewGpu>(), U::UNIFORM | U::COPY_DST),
            items: empty("litter.items", MAX_ITEMS * std::mem::size_of::<Item>(), U::STORAGE | U::COPY_DST),
            vertices: init("litter.vertices", bytemuck::cast_slice(&vtx), U::VERTEX),
            indices: init("litter.indices", bytemuck::cast_slice(&idx), U::INDEX),
            ranges,
            field,
            current: None,
            pending: None,
            frame: 0,
            deterministic: true,
            wood,
        }));
        graph.add_pass(Box::new(CullPass::new(gpu, &module, &shared)));
        graph.add_pass(Box::new(DrawPass::new(gpu, &module, &shared)));
        for p in [PASS_CULL, PASS_DRAW] {
            graph.set_timing_group(p, "litter");
        }
        Self { shared }
    }

    /// As `Grass::set_deterministic`: off applies background builds as soon as they are ready.
    pub fn set_deterministic(&self, on: bool) {
        self.shared.borrow_mut().deterministic = on;
    }

    /// The litter field (a 2D array of [`LAYERS`]) and the uniform that places it.
    pub fn field_view(&self) -> wgpu::TextureView {
        self.shared.borrow().field.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    }
    pub fn view_buffer(&self) -> wgpu::Buffer {
        self.shared.borrow().view_buf.clone()
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &LitterFrame) {
        let s = &mut *self.shared.borrow_mut();
        s.frame += 1;
        let cam = f.cam;
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(cam.pos);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let snap = |x: u32| (x as u64 / SNAP) * SNAP + SNAP / 2;
        let want: Key = (k.face, snap(k.i), snap(k.j), f.day_of_year, f.leaf_off, f.plants_gen);
        if s.current.is_none() {
            let b = build_at(&*s.ground, f.plants, want, s.wood);
            eprintln!("stw: ground litter: {} plants drop it, {} objects near the camera", f.plants.len(), b.items.len());
            s.apply(gpu, b);
        }
        let done = s.pending.as_ref().and_then(|(started, rx)| if s.deterministic { (s.frame >= started + APPLY_AFTER_FRAMES).then(|| rx.recv().ok()).flatten() } else { rx.try_recv().ok() });
        if let Some(b) = done {
            s.pending = None;
            s.apply(gpu, b);
        }
        // from high above nothing of it is drawn: no work for each step of a flight
        let high = s.ground.height(k.face, k.i as u64, k.j as u64).is_some_and(|g| h - g > HIGHEST_M);
        if s.current.as_ref().is_some_and(|c| c.key != want) && s.pending.is_none() && !high {
            let (tx, rx) = mpsc::channel();
            let (ground, plants, wood) = (s.ground.clone(), f.plants.clone(), s.wood);
            std::thread::spawn(move || {
                let _ = tx.send(build_at(&*ground, &plants, want, wood));
            });
            s.pending = Some((s.frame, rx));
        }
        let cur = s.current.as_ref().unwrap();
        let (_, i0, j0, ..) = cur.key;
        let b = cur.off.basis;
        let col = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let rel = cur.off.origin() - cam.pos;
        let ppr = cam.viewport.y as f64 / (2.0 * (cam.fov_y * 0.5).tan());
        let m = unit_to_local(&cur.off).inverse();
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
        let basis = |w: [f64; 3]| [col(b.x_axis, w[0]), col(b.y_axis, w[1]), col(b.z_axis, w[2])];
        let fg = FrameGpu {
            view_proj: stw_core_coords::view_proj_rte_f64(cam).as_mat4().to_cols_array_2d(),
            anchor: col(rel, ppr),
            basis: basis([0.0; 3]),
            sun: col(f.sun, f.snow_m as f64),
            sun_w: rgb(f.sun_w),
            sky_w: rgb(f.sky_w),
            count: [cur.items.len() as u32, 0, 0, 0],
        };
        let at = |c: i64, x: u64| ((c << SHIFT) - x as i64) as i32;
        let vg = ViewGpu {
            anchor: col(rel, 1.0),
            basis: basis([h.rem_euclid(700.0), m.determinant().abs().sqrt(), herbs(f.day_of_year) as f64]),
            l2f: [m.x_axis.x, m.y_axis.x, m.x_axis.y, m.y_axis.y].map(|v| v as f32),
            window: [N as i32, SHIFT as i32, at(cur.field.ci, i0), at(cur.field.cj, j0)],
            cell0: [i0 as u32, j0 as u32, 0, 0],
        };
        gpu.queue.write_buffer(&s.frame_buf, 0, bytemuck::bytes_of(&fg));
        gpu.queue.write_buffer(&s.view_buf, 0, bytemuck::bytes_of(&vg));
    }
}

impl Shared {
    fn apply(&mut self, gpu: &GpuContext, b: Built) {
        gpu.queue.write_buffer(&self.items, 0, bytemuck::cast_slice(&b.items));
        gpu.queue.write_texture(
            self.field.as_image_copy(),
            bytemuck::cast_slice(&b.field.texels),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(N as u32 * 4), rows_per_image: Some(N as u32) },
            self.field.size(),
        );
        self.current = Some(b);
    }
    fn count(&self) -> u32 {
        self.current.as_ref().map_or(0, |c| c.items.len() as u32)
    }
}

fn buf(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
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

impl Pass for CullPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_CULL, kind: PassKind::Compute, reads: &[], writes: &[VISIBLE, ARGS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.count() == 0 {
            return;
        }
        let args: Vec<u32> = s.ranges.iter().flat_map(|r| [r[0], 0, r[1], r[2], 0]).collect();
        ctx.gpu.queue.write_buffer(ctx.resources.buffer(ARGS), 0, bytemuck::cast_slice(&args));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_CULL),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[buf(0, &s.frame_buf), buf(1, &s.items), buf(2, ctx.resources.buffer(VISIBLE)), buf(3, ctx.resources.buffer(ARGS))],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(s.count().div_ceil(64), 1, 1);
    }
}

const TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: NEAR_VEGETATION, clear: None }];

struct DrawPass {
    shared: Rc<RefCell<Shared>>,
    items: wgpu::RenderPipeline,
    under: wgpu::RenderPipeline,
    bind: Option<(u64, [wgpu::BindGroup; 2], Vec<[wgpu::BindGroup; 2]>)>,
}

impl DrawPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        // coverage-blended; alpha of grass.surface keeps the grass canopy's coverage
        let targets = [wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureFormat::Rgba16Float]
            .map(|format| Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR }));
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Snorm8x4, 2 => Float32x2, 3 => Uint32];
        let layout = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })];
        let make = |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], depth: bool| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: None,
                vertex: wgpu::VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(depth),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: m, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            shared: shared.clone(),
            items: make(PASS_DRAW, "item_vs", "item_fs", &layout, true),
            under: make("litter.under", "under_vs", "under_fs", &[], false),
            bind: None,
        }
    }
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_DRAW,
            kind: PassKind::Raster(RasterTargets { color: TARGETS, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: &[VISIBLE, ARGS],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.count() == 0 {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let d = &ctx.gpu.device;
            let pipes = [&self.items, &self.under];
            let frame = pipes.map(|p| {
                d.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_DRAW), layout: &p.get_bind_group_layout(0), entries: &[buf(0, &s.frame_buf), buf(1, &s.items)] })
            });
            let lists = (0..MESHES)
                .map(|m| {
                    let at = (m / LODS) as u64 * CAP_ALL + CAP_AT[m % LODS];
                    let b = wgpu::BufferBinding { buffer: ctx.resources.buffer(VISIBLE), offset: at * 4, size: std::num::NonZeroU64::new(CAP[m % LODS] * 4) };
                    pipes.map(|p| {
                        d.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("litter.list"),
                            layout: &p.get_bind_group_layout(1),
                            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(b.clone()) }],
                        })
                    })
                })
                .collect();
            self.bind = Some((ctx.generation, frame, lists));
        }
        let args = ctx.resources.buffer(ARGS).clone();
        let (_, frame, lists) = self.bind.as_ref().unwrap();
        let mut e = ctx.raster();
        e.set_vertex_buffer(0, s.vertices.slice(..));
        e.set_index_buffer(s.indices.slice(..), wgpu::IndexFormat::Uint32);
        // first the shade on the ground, then the wood that casts it
        e.set_pipeline(&self.under);
        e.set_bind_group(0, &frame[1], &[]);
        for (m, l) in lists.iter().enumerate().take(WOOD) {
            e.set_bind_group(1, &l[1], &[]);
            e.draw_indexed_indirect(&args, (MESHES + m) as u64 * 20);
        }
        e.set_pipeline(&self.items);
        e.set_bind_group(0, &frame[0], &[]);
        for (m, l) in lists.iter().enumerate() {
            e.set_bind_group(1, &l[0], &[]);
            e.draw_indexed_indirect(&args, m as u64 * 20);
        }
    }
}
