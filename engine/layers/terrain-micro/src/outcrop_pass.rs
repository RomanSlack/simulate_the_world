//! `terrain_micro.outcrop`: draws the blocks of [`crate::outcrop`] into terrain's colour, normal
//! and depth before the terrain depth is copied, and from the sun into `terrain_micro.talus_sun`
//! after the loose rock.
//!
//! Tiles come from worker threads (headless runs wait for them). The CPU picks the tiles, a
//! coarser one until all of its parts are there; the GPU culls their pages and writes the draws.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, IVec3};
use stw_planet_shape::{CellKey, cell_metrics, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::outcrop::{MarginFn, OutcropKey, Outcrops, PAGE_IDX, PAGE_VERTS, Page, TILE_LEVEL, frame, pack};
use crate::talus::GroundFn;
use crate::talus_pass::{TALUS_SUN, TalusFrameInput};

pub const OUTCROP_CULL_PASS: &str = "terrain_micro.outcrop_cull";
pub const OUTCROP_PASS: &str = "terrain_micro.outcrop";
pub const OUTCROP_SUN_PASS: &str = "terrain_micro.outcrop_sun";
const ARGS: ResourceId = ResourceId::Shared("terrain_micro.outcrop_args");
const COUNTS: ResourceId = ResourceId::Shared("terrain_micro.outcrop_counts");
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/outcrop.spv"));

/// Pages in the pool (12 bits in a vertex): 100 MB of vertices, 33 MB of indices.
const PAGES: usize = 4096;
/// Tiles asked for per frame.
const BUDGET: usize = 64;
/// Pages uploaded per frame when flying live.
const UPLOAD_PAGES: usize = 64;
/// A blunt edge (m), a small and a middle block, and the pixels each needs to be drawn.
const DETAIL: [(f64, f64); 3] = [(0.07, 1.2), (0.95, 3.5), (3.3, 3.2)];
const FAR_M: f64 = 4500.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPage {
    origin: [i32; 3],
    radius: f32,
    n: [f32; 3],
    count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OutcropFrame {
    vp: [[f32; 4]; 4],
    sun_vp: [[f32; 4]; 4],
    axis: [[f32; 4]; 3],
    cam: [i32; 4],
    cam_sub: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
    plane: [[f32; 4]; 4],
}

struct Tile {
    slots: Vec<u32>,
    blocks: u32,
    tris: u32,
    last: u64,
}

struct State {
    tiles: HashMap<OutcropKey, Option<Tile>>,
    places: HashMap<OutcropKey, (DVec3, bool, f64)>,
    free: Vec<u32>,
    frame: u64,
    listed: u32,
    full: bool,
    /// Shortens every distance while the pool is too small for the view.
    scale: f64,
}

struct Shared {
    cull: wgpu::ComputePipeline,
    pipe: wgpu::RenderPipeline,
    sun_pipe: wgpu::RenderPipeline,
    cull_bind: wgpu::BindGroup,
    bind: wgpu::BindGroup,
    sun_bind: wgpu::BindGroup,
    verts: wgpu::Buffer,
    index: wgpu::Buffer,
    args: wgpu::Buffer,
    counts: wgpu::Buffer,
    state: RefCell<State>,
}

pub struct OutcropGpu {
    shared: Rc<Shared>,
    field: Arc<Outcrops>,
    frame: wgpu::Buffer,
    pages: wgpu::Buffer,
    list: wgpu::Buffer,
    tx: mpsc::Sender<(OutcropKey, Vec<Page>)>,
    rx: mpsc::Receiver<(OutcropKey, Vec<Page>)>,
    /// Its own threads: a long tile must not hold up the main thread's parallel loops.
    workers: rayon::ThreadPool,
    axes: [DVec3; 3],
    anchor: DVec3,
    pub deterministic: bool,
}

/// What one frame's tile choice needs.
struct View<'a> {
    f: &'a TalusFrameInput,
    planes: [DVec4; 4],
    far: [f64; 3],
}

impl OutcropGpu {
    /// Add after `TalusGpu`, whose sun map this draws into.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: GroundFn, margin: MarginFn, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages as B;
        let d = &gpu.device;
        let buffer = |label: &str, size: usize, usage: B| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | B::COPY_DST, mapped_at_creation: false });
        let module = gpu.shader_module(OUTCROP_PASS, SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let attributes = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32x3, offset: 0, shader_location: 0 }];
        let make = |sun: bool| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if sun { OUTCROP_SUN_PASS } else { OUTCROP_PASS }),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(if sun { "vs_outcrop_sun" } else { "vs_outcrop" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attributes })],
                },
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    // away from the sun (reversed depth), so a grazed face does not shade itself
                    bias: wgpu::DepthBiasState { constant: 0, slope_scale: if sun { -1.5 } else { 0.0 }, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: (!sun).then_some(wgpu::FragmentState { module: &module, entry_point: Some("fs_outcrop"), compilation_options: Default::default(), targets: &[t(color), t(normal)] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (pipe, sun_pipe) = (make(false), make(true));
        let cull = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(OUTCROP_CULL_PASS),
            layout: None,
            module: &module,
            entry_point: Some("outcrop_cull"),
            compilation_options: Default::default(),
            cache: None,
        });
        let frame_buf = buffer("terrain_micro.outcrop_frame", std::mem::size_of::<OutcropFrame>(), B::UNIFORM);
        let pages = buffer("terrain_micro.outcrop_pages", PAGES * std::mem::size_of::<GpuPage>(), B::STORAGE);
        let list = buffer("terrain_micro.outcrop_list", PAGES * 4, B::STORAGE);
        let args = buffer("terrain_micro.outcrop_args", 2 * PAGES * 20, B::STORAGE | B::INDIRECT);
        let counts = buffer("terrain_micro.outcrop_counts", 8, B::STORAGE | B::INDIRECT);
        let verts = buffer("terrain_micro.outcrop_verts", PAGES * PAGE_VERTS * 12, B::VERTEX);
        let index = buffer("terrain_micro.outcrop_index", PAGES * PAGE_IDX * 2, B::INDEX);
        graph.import_buffer(ARGS, args.clone());
        graph.import_buffer(COUNTS, counts.clone());
        let bind = |layout: wgpu::BindGroupLayout, buffers: &[&wgpu::Buffer]| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(OUTCROP_PASS),
                layout: &layout,
                entries: &buffers.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>(),
            })
        };
        let state = State { tiles: HashMap::new(), places: HashMap::new(), free: (0..PAGES as u32).rev().collect(), frame: 0, listed: 0, full: false, scale: 1.0 };
        let shared = Rc::new(Shared {
            cull_bind: bind(cull.get_bind_group_layout(0), &[&frame_buf, &pages, &list, &args, &counts]),
            bind: bind(pipe.get_bind_group_layout(0), &[&frame_buf, &pages]),
            sun_bind: bind(sun_pipe.get_bind_group_layout(0), &[&frame_buf, &pages]),
            cull,
            pipe,
            sun_pipe,
            verts,
            index,
            args,
            counts,
            state: RefCell::new(state),
        });
        graph.add_pass(Box::new(CullPass(shared.clone())));
        for sun in [false, true] {
            graph.add_pass(Box::new(DrawPass { shared: shared.clone(), sun }));
        }
        let (tx, rx) = mpsc::channel();
        let (anchor, axes) = frame();
        let workers = rayon::ThreadPoolBuilder::new().num_threads(3).thread_name(|i| format!("outcrop-{i}")).build().expect("outcrop threads");
        OutcropGpu { shared, field: Arc::new(Outcrops::new(ground, margin)), frame: frame_buf, pages, list, tx, rx, workers, axes, anchor, deterministic: true }
    }

    /// The tile's distance, if it can hold rock that is seen or shades what is seen.
    fn near(&self, st: &mut State, v: &View, key: OutcropKey) -> Option<f64> {
        let &mut (centre, any, r) = st.places.entry(key).or_insert_with(|| {
            let (c, any) = self.field.tile_place(key);
            let (ds, dt, _) = cell_metrics(CellKey::new(key.1, TILE_LEVEL[key.0 as usize] as u8, key.2, key.3));
            (c, any, 1.5 * 0.71 * ds.max(dt) + 4.0)
        });
        let rel = centre - v.f.camera;
        let dist = (rel.length() - r).max(0.0);
        let side = v.planes.iter().all(|p| p.truncate().dot(rel) + p.w >= -r);
        (any && dist < v.far[2] && (side || dist < 40.0)).then_some(dist)
    }

    /// Lists the pages of a tile, or of its parts where it is close enough for them. False if
    /// something is still missing.
    fn choose(&self, st: &mut State, v: &View, key: OutcropKey, asked: &mut Vec<(f64, OutcropKey)>, out: &mut Vec<OutcropKey>, keep: &mut Vec<OutcropKey>) -> bool {
        let Some(dist) = self.near(st, v, key) else { return true };
        if key.0 > 0 && dist < v.far[key.0 as usize - 1] {
            let n = 1u32 << (TILE_LEVEL[key.0 as usize - 1] - TILE_LEVEL[key.0 as usize]);
            let mark = out.len();
            let mut all = true;
            for b in 0..n {
                for a in 0..n {
                    all &= self.choose(st, v, (key.0 - 1, key.1, key.2 * n + a, key.3 * n + b), asked, out, keep);
                }
            }
            if all {
                return true;
            }
            keep.extend(out.drain(mark..)); // the parts that are ready wait for the others
        }
        match st.tiles.get(&key) {
            Some(Some(_)) => {
                out.push(key);
                true
            }
            Some(None) => false,
            None => {
                asked.push((dist, key));
                false
            }
        }
    }

    /// `sun_clip`: camera-relative position to the sun map's clip space (`TalusGpu::sun_projection`).
    pub fn set_frame(&self, gpu: &GpuContext, f: &TalusFrameInput, sun_clip: DMat4) {
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        let t0 = std::time::Instant::now();
        st.frame += 1;
        let m = f.view_proj.transpose();
        let planes = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis].map(|p| p / p.truncate().length());
        let v = View { f, planes, far: DETAIL.map(|(size, px)| (size / (px * f.px_angle)).min(FAR_M) / st.scale) };
        let far = v.far[2];
        let up = DVec3::new(f.camera.x, f.camera.y, f.camera.z * 1.006_739_50).normalize();
        let (c, _) = normal_to_key(up, TILE_LEVEL[2] as u8);
        let (ds, dt, _) = cell_metrics(c);
        let (ri, rj) = ((far / ds).ceil() as i64 + 1, (far / dt).ceil() as i64 + 1);
        let max = 1i64 << TILE_LEVEL[2];
        if st.places.len() > 200_000 {
            st.places.clear();
        }
        let (mut asked, mut chosen, mut keep) = (Vec::new(), Vec::new(), Vec::new());
        if f.height_m < far {
            for b in -rj..=rj {
                for a in -ri..=ri {
                    let (i, j) = (c.i as i64 + a, c.j as i64 + b);
                    if i >= 0 && j >= 0 && i < max && j < max {
                        self.choose(st, &v, (2, c.face, i as u32, j as u32), &mut asked, &mut chosen, &mut keep);
                    }
                }
            }
        }
        asked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        asked.truncate(if st.full { 0 } else { BUDGET });
        for &(_, key) in &asked {
            st.tiles.insert(key, None);
            let (field, tx) = (self.field.clone(), self.tx.clone());
            self.workers.spawn(move || {
                let _ = tx.send((key, pack(field.tile(key))));
            });
        }
        let mut ready = Vec::new();
        for _ in 0..if self.deterministic { asked.len() } else { 0 } {
            ready.extend(self.rx.recv());
        }
        // live, about 2 MB of uploads per frame; the rest waits in the channel
        let mut room = UPLOAD_PAGES;
        while room > 0 {
            let Ok(r) = self.rx.try_recv() else { break };
            room = room.saturating_sub(r.1.len().max(1));
            ready.push(r);
        }
        ready.sort_by_key(|r| r.0);
        for (key, pages) in ready {
            if pages.len() > st.free.len() {
                // asked for again once there is room
                st.full = true;
                st.tiles.remove(&key);
                continue;
            }
            let mut tile = Tile { slots: Vec::new(), blocks: 0, tris: 0, last: st.frame };
            for p in &pages {
                let slot = st.free.pop().unwrap();
                let verts: Vec<[u32; 3]> = p.verts.iter().map(|v| [v[0], v[1], v[2] | slot << 20]).collect();
                let mut idx = p.idx.clone();
                idx.resize(idx.len().next_multiple_of(2), 0);
                gpu.queue.write_buffer(&self.shared.verts, slot as u64 * (PAGE_VERTS * 12) as u64, bytemuck::cast_slice(&verts));
                gpu.queue.write_buffer(&self.shared.index, slot as u64 * (PAGE_IDX * 2) as u64, bytemuck::cast_slice(&idx));
                let info = GpuPage { origin: p.origin.to_array(), radius: p.radius, n: p.n.to_array(), count: p.idx.len() as u32 };
                gpu.queue.write_buffer(&self.pages, slot as u64 * std::mem::size_of::<GpuPage>() as u64, bytemuck::bytes_of(&info));
                tile.slots.push(slot);
                tile.blocks += p.blocks;
                tile.tris += p.idx.len() as u32 / 3;
            }
            st.tiles.insert(key, Some(tile));
        }
        let mut list: Vec<u32> = Vec::new();
        let (mut blocks, mut tris) = (0, 0);
        for key in &chosen {
            if let Some(Some(t)) = st.tiles.get_mut(key) {
                t.last = st.frame;
                list.extend(&t.slots);
                (blocks, tris) = (blocks + t.blocks, tris + t.tris);
            }
        }
        st.listed = list.len() as u32;
        // give back what has been out of view for a while, at once when the pool runs low
        for key in &keep {
            if let Some(Some(t)) = st.tiles.get_mut(key) {
                t.last = st.frame;
            }
        }
        if st.full {
            st.scale = (st.scale * 1.04).min(8.0);
        } else if st.free.len() > PAGES / 8 {
            // grows back until an eighth is left, and rests there
            st.scale = (st.scale / 1.01).max(1.0);
        }
        let patience = if st.full || st.free.len() < PAGES / 8 { 2 } else { 600 };
        let (now, free) = (st.frame, &mut st.free);
        st.tiles.retain(|_, t| match t {
            Some(t) if now > t.last + patience => {
                free.extend(&t.slots);
                false
            }
            _ => true,
        });
        st.full &= st.free.len() < PAGES / 16;

        let joint = |v: DVec3| DVec3::new(self.axes[0].dot(v), self.axes[1].dot(v), self.axes[2].dot(v));
        let cam = joint(f.camera - self.anchor);
        let cam9 = (cam * 512.0).floor();
        let camf: IVec3 = cam9.as_ivec3();
        let j = DMat4::from_cols(self.axes[0].extend(0.0), self.axes[1].extend(0.0), self.axes[2].extend(0.0), DVec4::W);
        let sun_vp = sun_clip * j;
        let u = OutcropFrame {
            vp: (f.view_proj * j).as_mat4().to_cols_array_2d(),
            sun_vp: sun_vp.as_mat4().to_cols_array_2d(),
            axis: self.axes.map(|a| a.as_vec3().extend(0.0).to_array()),
            cam: camf.extend(st.listed as i32).to_array(),
            cam_sub: (cam - cam9 / 512.0).as_vec3().extend(far as f32).to_array(),
            sun: joint(f.sun_dir).as_vec3().extend(f.sun_intensity).to_array(),
            sky: f.sky,
            up: joint(f.camera.normalize()).as_vec3().extend(sun_vp.transpose().x_axis.truncate().length() as f32).to_array(),
            plane: planes.map(|p| joint(p.truncate()).extend(p.w).as_vec4().to_array()),
        };
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&u));
        gpu.queue.write_buffer(&self.list, 0, bytemuck::cast_slice(&list));
        gpu.queue.write_buffer(&self.shared.counts, 0, &[0; 8]);
        if std::env::var_os("STW_OUTCROP_LOG").is_some() && (st.frame.is_power_of_two() || st.frame.is_multiple_of(100)) {
            let per = [0u8, 1, 2].map(|d| chosen.iter().filter(|k| k.0 == d).count());
            eprintln!("outcrop: frame {} asked {} tiles {} chosen {per:?} pages {} free {} blocks {blocks} tris {:.2} M before culling, far {:.0?} m, cpu {:.2} ms{}", st.frame, asked.len(), st.tiles.len(),
                list.len(), st.free.len(), tris as f64 / 1e6, v.far, t0.elapsed().as_secs_f64() * 1e3, if st.full { " POOL FULL" } else { "" });
        }
    }
}

struct CullPass(Rc<Shared>);

impl Pass for CullPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: OUTCROP_CULL_PASS, kind: PassKind::Compute, reads: &[], writes: &[ARGS, COUNTS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.0.state.borrow().listed;
        if n > 0 {
            let mut c = ctx.compute();
            c.set_pipeline(&self.0.cull);
            c.set_bind_group(0, &self.0.cull_bind, &[]);
            c.dispatch_workgroups(n.div_ceil(64), 1, 1);
        }
    }
}

struct DrawPass {
    shared: Rc<Shared>,
    sun: bool,
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { OUTCROP_SUN_PASS } else { OUTCROP_PASS },
            kind: PassKind::Raster(if self.sun {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: TALUS_SUN, clear: None }) }
            } else {
                RasterTargets {
                    color: &[
                        ColorTarget { id: ResourceId::Shared("terrain.color"), clear: None },
                        ColorTarget { id: ResourceId::Shared("terrain.normal"), clear: None },
                    ],
                    depth: Some(DepthTarget { id: ResourceId::Shared("terrain.depth"), clear: None }),
                }
            }),
            reads: &[ARGS, COUNTS],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        if s.state.borrow().listed == 0 {
            return;
        }
        let k = self.sun as u64;
        let mut r = ctx.raster();
        r.set_pipeline(if self.sun { &s.sun_pipe } else { &s.pipe });
        r.set_bind_group(0, if self.sun { &s.sun_bind } else { &s.bind }, &[]);
        r.set_vertex_buffer(0, s.verts.slice(..));
        r.set_index_buffer(s.index.slice(..), wgpu::IndexFormat::Uint16);
        r.multi_draw_indexed_indirect_count(&s.args, k * (PAGES * 20) as u64, &s.counts, 4 * k, PAGES as u32);
    }
}

const _: () = assert!(std::mem::size_of::<GpuPage>() == 32 && std::mem::size_of::<OutcropFrame>() % 16 == 0);
