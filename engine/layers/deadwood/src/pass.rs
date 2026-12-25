//! `deadwood.sun`, `deadwood.sun_near` and `deadwood.draw`: the pieces near the camera, on the
//! trees' two sun maps, surface and depth. Culling and level of detail are chosen on the CPU, one
//! short list of numbers a frame; the pieces themselves stay on the GPU until the camera has moved
//! about 18 m.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::{DMat3, DVec3, DVec4, Vec3, Vec4};
use stw_planet_shape::{cube::normal_to_key, ecef_to_geodetic, normal_from_geodetic, offset::OffsetAnchor};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, vis::VIS_DEPTH};
use stw_trees_broadleaf::pass::{NEAR_HALF_M, SUN_DEPTH, SUN_NEAR, SURFACE, SURFACE_FORMAT, TreeFrameInput, tree_shadows};
use wgpu::util::DeviceExt;

use crate::mesh::{ALL, LODS, SHAPES, Shape, VARIANTS, Vertex, build};
use crate::place::{Ground, Item, Kind, Stem, place};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/deadwood.spv"));
pub const PASS_NAME: &str = "deadwood.draw";
pub const PASS_SUN: &str = "deadwood.sun";
pub const PASS_SUN_NEAR: &str = "deadwood.sun_near";

/// The camera's view, the trees' sun map and their fine sun map (ADR 0135).
const VIEWS: usize = 3;

const MAX_LYING: usize = 1 << 16;
const MAX_SNAGS: usize = 1 << 13;
const MAX_LIST: usize = 1 << 17;
const MESHES: usize = SHAPES * VARIANTS * LODS;
/// Placed again when the camera has moved this many finest units (about 18 m).
const SNAP: u64 = 8192;
const APPLY_AFTER_FRAMES: u64 = 4;
/// Half a window step, and what the camera flies while the next window is placed (m).
const FAR_M: f32 = 40.0;
/// Lying wood casts up to here (m), give or take a fifth by piece: a log's shadow is about two
/// pixels wide there.
const LYING_CASTS_M: f32 = 120.0;
/// Half the side of the trees' sun map (m).
const SUN_MAP_M: f32 = 256.0;
/// Half the side of their fine sun map and one of its texels (m).
const FINE_MAP_M: f32 = NEAR_HALF_M as f32;
const FINE_TEXEL_M: f32 = FINE_MAP_M / 1024.0;
/// Least radius (m) of wood in the two maps: about a texel wide in the fine one.
const LEAST_R: [f32; 2] = [0.10, 0.55 * FINE_TEXEL_M];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    anchor: [f32; 4],
    enu: [[f32; 4]; 3],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    snow: [f32; 4],
}

/// A dead tree of the conifers' map, standing.
#[derive(Clone, Copy, Debug)]
pub struct Snag {
    /// Stem base relative to the camera in [`DeadwoodFrame::snag_enu`] (m).
    pub rel: [f32; 3],
    /// Height it had alive (m); it stands at `mesh::SNAG_TOP[variant]` of it.
    pub height_m: f32,
    pub variant: u32,
    pub seed: u32,
}

pub struct DeadwoodFrame<'a> {
    pub trees: &'a TreeFrameInput,
    /// The trees' orthographic sun projection.
    pub sun_proj: glam::DMat4,
    /// The same for their fine sun map (`TreesBroadleaf::near_projection`), zero without one.
    pub near_proj: glam::DMat4,
    /// Standing trees within [`crate::place::REACH_M`] + 60 m, any order, and a number that
    /// changes with them.
    pub stems: &'a Arc<Vec<Stem>>,
    pub stems_gen: u64,
    pub snag_enu: DMat3,
    pub snags: &'a [Snag],
}

type Key = (u8, u64, u64, u64);
struct Built {
    key: Key,
    off: OffsetAnchor,
    items: Vec<Item>,
    blocks: Vec<Block>,
}

struct Shared {
    ground: Arc<dyn Ground>,
    frames: [wgpu::Buffer; VIEWS],
    items: wgpu::Buffer,
    list: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// First index, index count, base vertex per mesh.
    ranges: Vec<(u32, u32, i32)>,
    pipes: [Option<wgpu::RenderPipeline>; 2],
    /// Mesh and instance range of each draw: view, sun map, fine sun map.
    draws: [Vec<(usize, std::ops::Range<u32>)>; VIEWS],
    current: Option<Built>,
    pending: Option<(u64, mpsc::Receiver<Built>)>,
    frame: u64,
    deterministic: bool,
}

pub struct Deadwood {
    shared: Rc<RefCell<Shared>>,
}

/// Pieces of one 40 m square and the ball around them.
struct Block {
    items: std::ops::Range<usize>,
    mid: Vec3,
    r: f32,
    reach: f32,
    /// Has standing pieces, which cast over the whole sun map.
    stands: bool,
}

/// The plane of a sun map of the trees, for culling: map x and y (-1 to 1) of a point relative to
/// the camera, in the pieces' axes.
struct SunPlane {
    rows: [Vec4; 2],
    half: f32,
}

impl SunPlane {
    /// `None` for a projection of zeros (no such map).
    fn new(proj: &glam::DMat4, to_local: DMat3, half: f32) -> Option<Self> {
        let row = |i: usize| (to_local * DVec3::new(proj.x_axis[i], proj.y_axis[i], proj.z_axis[i])).extend(proj.w_axis[i]).as_vec4();
        (proj.w_axis.w != 0.0).then(|| Self { rows: [row(0), row(1)], half })
    }

    /// Whether a ball can cast into the map.
    fn holds(&self, mid: Vec3, r: f32) -> bool {
        self.rows.iter().all(|a| a.dot(mid.extend(1.0)).abs() <= 1.0 + r / self.half)
    }
}

fn stands(shape: usize) -> bool {
    shape < Shape::LogBoughs as usize || shape == Shape::SnagGnarled as usize
}

/// Radius (m) of the ball around a piece, boughs included.
fn radius_of(it: &Item) -> f32 {
    let (len, thick, shape) = (it.pos[3], it.axis[3].max(it.side[3]), it.shape());
    let boughs = if shape == Shape::SnagGnarled as usize {
        0.6 * len
    } else if shape < Shape::LogBoughs as usize {
        0.13 * len
    } else if shape == Shape::LogBoughs as usize {
        12.0 * thick
    } else {
        3.5 * thick
    };
    0.5 * len + boughs
}

fn build_at(ground: &dyn Ground, stems: &[Stem], key: Key) -> Built {
    let (off, mut items) = place(ground, stems, key.0, key.1, key.2);
    // A piece is drawn up to its own reach only; the camera is at most FAR_M from the anchor.
    let far = |i: &Item| (Vec3::from_slice(&i.pos) + Vec3::from_slice(&i.axis) * 0.5 * i.pos[3]).length();
    items.retain(|i| far(i) < i.info[3] as f32 + FAR_M);
    if items.len() > MAX_LYING {
        eprintln!("deadwood: {} pieces, only the nearest {MAX_LYING} are drawn", items.len());
        items.sort_by(|a, b| far(a).total_cmp(&far(b)));
        items.truncate(MAX_LYING);
    }
    // Neighbours together, so that set_frame can pass over whole blocks.
    let cell = |i: &Item| ((i.pos[1] / 40.0).floor() as i32, (i.pos[0] / 40.0).floor() as i32);
    items.sort_by_key(cell);
    let mut blocks = Vec::new();
    for b in items.chunk_by(|a, b| cell(a) == cell(b)) {
        let from = blocks.last().map_or(0, |b: &Block| b.items.end);
        let (lo, hi) = b.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), i| {
            let (a, r) = (Vec3::from_slice(&i.pos), radius_of(i));
            let m = a + Vec3::from_slice(&i.axis) * 0.5 * i.pos[3];
            (lo.min(m - r), hi.max(m + r))
        });
        blocks.push(Block { items: from..from + b.len(), mid: 0.5 * (lo + hi), r: 0.5 * (hi - lo).length(), reach: b.iter().map(|i| i.info[3]).max().unwrap_or(0) as f32, stands: b.iter().any(|i| stands(i.shape())) });
    }
    Built { key, off, items, blocks }
}

fn pipeline(gpu: &GpuContext, module: &wgpu::ShaderModule, sun: bool) -> wgpu::RenderPipeline {
    let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Float32, 4 => Float32x2, 5 => Float32, 6 => Uint32];
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if sun { PASS_SUN } else { PASS_NAME }),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("wood_vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: (!sun).then_some(wgpu::FragmentState {
            module,
            entry_point: Some("wood_fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: SURFACE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Deadwood {
    /// Adds the passes. Register after the trees and before grass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: Arc<dyn Ground>) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module("stw-deadwood", SPIRV);
        let (mut vtx, mut idx, mut ranges) = (Vec::<Vertex>::new(), Vec::<u32>::new(), Vec::new());
        for s in ALL {
            for v in 0..VARIANTS {
                for lod in 0..LODS {
                    let m = build(s, v, lod);
                    ranges.push((idx.len() as u32, m.idx.len() as u32, vtx.len() as i32));
                    vtx.extend(m.vtx);
                    idx.extend(m.idx);
                }
            }
        }
        use wgpu::BufferUsages as U;
        let init = |label: &str, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let empty = |label: &str, size: usize, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | U::COPY_DST, mapped_at_creation: false });
        let sun = tree_shadows();
        let shared = Rc::new(RefCell::new(Shared {
            ground,
            frames: std::array::from_fn(|_| empty("deadwood.frame", std::mem::size_of::<FrameU>(), U::UNIFORM)),
            items: empty("deadwood.items", (MAX_LYING + MAX_SNAGS) * std::mem::size_of::<Item>(), U::STORAGE),
            list: empty("deadwood.list", MAX_LIST * 4, U::STORAGE),
            vertices: init("deadwood.vertices", bytemuck::cast_slice(&vtx), U::VERTEX),
            indices: init("deadwood.indices", bytemuck::cast_slice(&idx), U::INDEX),
            ranges,
            pipes: [Some(pipeline(gpu, &module, false)), sun.then(|| pipeline(gpu, &module, true))],
            draws: Default::default(),
            current: None,
            pending: None,
            frame: 0,
            deterministic: true,
        }));
        if sun {
            graph.add_pass(Box::new(WoodPass { view: 1, shared: shared.clone(), bind: None }));
            graph.add_pass(Box::new(WoodPass { view: 2, shared: shared.clone(), bind: None }));
        }
        graph.add_pass(Box::new(WoodPass { view: 0, shared: shared.clone(), bind: None }));
        Self { shared }
    }

    /// Off (live flight): a finished background placement is applied as soon as it is there.
    pub fn set_deterministic(&self, on: bool) {
        self.shared.borrow_mut().deterministic = on;
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &DeadwoodFrame) {
        let s = &mut *self.shared.borrow_mut();
        s.frame += 1;
        let cam = f.trees.camera_ecef;
        let (lat, lon, _) = ecef_to_geodetic(cam);
        let (k, _) = normal_to_key(normal_from_geodetic(lat, lon), 32);
        let snap = |x: u32| (x as u64 / SNAP) * SNAP + SNAP / 2;
        let want: Key = (k.face, snap(k.i), snap(k.j), f.stems_gen);
        let ready = match &s.pending {
            Some((started, rx)) if s.deterministic => (s.frame >= started + APPLY_AFTER_FRAMES).then(|| rx.recv().ok()).flatten(),
            Some((_, rx)) => rx.try_recv().ok(),
            None if s.current.is_none() => {
                let t = std::time::Instant::now();
                let b = build_at(&*s.ground, f.stems, want);
                eprintln!("deadwood: {} pieces under {} standing trees, {:.0} ms", b.items.len(), f.stems.len(), t.elapsed().as_secs_f64() * 1e3);
                Some(b)
            }
            None => None,
        };
        if let Some(b) = ready {
            gpu.queue.write_buffer(&s.items, 0, bytemuck::cast_slice(&b.items));
            s.current = Some(b);
            s.pending = None;
        }
        let Some(cur) = &s.current else { return };
        if cur.key != want && s.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            let (ground, stems) = (s.ground.clone(), f.stems.clone());
            std::thread::spawn(move || {
                let _ = tx.send(build_at(&*ground, &stems, want));
            });
            s.pending = Some((s.frame, rx));
        }

        // Everything below in the pieces' own axes, relative to the camera.
        let enu = cur.off.basis;
        let to_local = enu.transpose();
        let anchor = (to_local * (cur.off.origin() - cam)).as_vec3();
        let turn = (to_local * f.snag_enu).as_mat3();
        let snags: Vec<Item> = f.snags.iter().take(MAX_SNAGS).map(|t| snag_item(t, turn, anchor)).collect();
        if !snags.is_empty() {
            gpu.queue.write_buffer(&s.items, (MAX_LYING * std::mem::size_of::<Item>()) as u64, bytemuck::cast_slice(&snags));
        }

        let row = |m: &glam::DMat4, i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let m = f.trees.view_proj;
        let planes: [Vec3; 4] = [row(&m, 3) + row(&m, 0), row(&m, 3) - row(&m, 0), row(&m, 3) + row(&m, 1), row(&m, 3) - row(&m, 1)].map(|p| (to_local * p.truncate()).normalize().as_vec3());
        let px = f.trees.px_angle as f32;
        let snow = f.trees.snow_depth_m;
        let mut lists: [Vec<Vec<u32>>; VIEWS] = std::array::from_fn(|_| vec![Vec::new(); MESHES]);
        let has_sun = s.pipes[1].is_some();
        let sun_map = SunPlane::new(&f.sun_proj, to_local, SUN_MAP_M).filter(|_| has_sun);
        let fine_map = SunPlane::new(&f.near_proj, to_local, FINE_MAP_M).filter(|_| has_sun);
        let mut add = |index: usize, it: &Item| {
            let (start, len) = (Vec3::from_slice(&it.pos), it.pos[3]);
            let axis = Vec3::from_slice(&it.axis);
            let thick = it.axis[3].max(it.side[3]);
            let shape = it.shape();
            let snag = stands(shape);
            let flat = shape == Shape::Plate as usize || shape == Shape::Pit as usize;
            let mid = start + axis * 0.5 * len + anchor;
            let d = mid.length().max(0.3);
            // whole pieces go one by one between 3/4 of their reach and all of it
            let reach = it.info[3] as f32;
            let u = (it.info[1].wrapping_mul(2_654_435_769) >> 8) as f32 / 16_777_216.0;
            let t = ((d / reach - 0.75) * 4.0).clamp(0.0, 1.0);
            if reach > 0.0 && u >= 1.0 - t * t * (3.0 - 2.0 * t) {
                return;
            }
            // under the snow
            if shape == Shape::Pit as usize && snow > 0.05 {
                return;
            }
            if !snag && !flat && (axis.z * len).max(0.0) + 1.6 * thick < snow {
                return;
            }
            let r = radius_of(it);
            let width = if snag { len / 30.0 } else if flat { thick } else { 2.0 * thick };
            // by pixels or texels across
            let lod = |size: f32| if size > 34.0 { 0 } else if size > 6.0 { 1 } else { 2 };
            if planes.iter().all(|n| n.dot(mid) >= -r) {
                let size = width / (d - 0.5 * len).max(0.25 * d).max(0.3) / px;
                lists[0][it.info[0] as usize * LODS + lod(size)].push(index as u32);
            }
            if shape == Shape::Pit as usize {
                return;
            }
            // Near the camera the resolve reads the fine map alone: everything that is drawn casts.
            if fine_map.as_ref().is_some_and(|m| m.holds(mid, r)) {
                lists[2][it.info[0] as usize * LODS + lod(width / FINE_TEXEL_M)].push(index as u32);
            }
            // the sun map has 25 cm texels: nothing thin
            if (snag || thick > 0.09 && d < LYING_CASTS_M * (0.8 + 0.4 * u)) && sun_map.as_ref().is_some_and(|m| m.holds(mid, r)) {
                lists[1][it.info[0] as usize * LODS + if d < 60.0 { 1 } else { 2 }].push(index as u32);
            }
        };
        for b in &cur.blocks {
            let mid = b.mid + anchor;
            let seen = planes.iter().all(|n| n.dot(mid) >= -b.r);
            let casts = (b.stands || mid.length() < 1.2 * LYING_CASTS_M + b.r) && sun_map.as_ref().is_some_and(|m| m.holds(mid, b.r))
                || fine_map.as_ref().is_some_and(|m| m.holds(mid, b.r));
            if mid.length() < b.reach + b.r && (seen || casts) {
                b.items.clone().for_each(|k| add(k, &cur.items[k]));
            }
        }
        snags.iter().enumerate().for_each(|(k, it)| add(MAX_LYING + k, it));
        let mut all: Vec<u32> = Vec::new();
        for (draws, lists) in s.draws.iter_mut().zip(&lists) {
            draws.clear();
            for (mesh, l) in lists.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                let n = l.len().min(MAX_LIST - all.len());
                draws.push((mesh, all.len() as u32..(all.len() + n) as u32));
                all.extend_from_slice(&l[..n]);
            }
        }
        if !all.is_empty() {
            gpu.queue.write_buffer(&s.list, 0, bytemuck::cast_slice(&all));
        }
        let v4 = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        let t = f.trees;
        let sun = (to_local * t.sun_dir).as_vec3();
        let u = FrameU {
            view_proj: t.view_proj.as_mat4().to_cols_array_2d(),
            anchor: anchor.extend(px).to_array(),
            enu: [v4(enu.x_axis), v4(enu.y_axis), v4(enu.z_axis)],
            sun: sun.extend(snow).to_array(),
            sun_w: [t.sun_w[0], t.sun_w[1], t.sun_w[2], 0.0],
            sky_w: [t.sky_w[0], t.sky_w[1], t.sky_w[2], 1.0 - (-snow / 0.028).exp()],
            snow: t.plant_snow,
        };
        gpu.queue.write_buffer(&s.frames[0], 0, bytemuck::bytes_of(&u));
        for ((proj, least), frame) in [f.sun_proj, f.near_proj].iter().zip(LEAST_R).zip(&s.frames[1..]) {
            let u = FrameU { view_proj: proj.as_mat4().to_cols_array_2d(), sun_w: [0.0, 0.0, 0.0, least], ..u };
            gpu.queue.write_buffer(frame, 0, bytemuck::bytes_of(&u));
        }
    }
}

/// How long a tree of the map has been dead follows its seed; those whose top has snapped are the
/// older ones.
fn snag_item(t: &Snag, turn: glam::Mat3, anchor: Vec3) -> Item {
    let v = t.variant as usize % VARIANTS;
    let u = (t.seed >> 8 & 0xffff) as f32 / 65_536.0;
    let w = (t.seed & 255) as f32 / 256.0;
    let old = if v == 1 || v == 3 { 0.35 } else { 0.0 };
    let (shape, decay) = match u + old {
        x if x < 0.40 => (Shape::SnagTwiggy, 0.05 + 0.15 * w),
        x if x < 0.80 => (Shape::SnagBoughs, 0.18 + 0.20 * w),
        _ => (Shape::SnagPole, 0.32 + 0.25 * w),
    };
    let a = w * std::f32::consts::TAU;
    let base = turn * Vec3::from_array(t.rel) - anchor;
    Item {
        pos: base.extend(t.height_m).to_array(),
        axis: [0.0, 0.0, 1.0, t.height_m],
        side: [a.cos(), a.sin(), 0.0, t.height_m],
        info: [(shape as usize * VARIANTS + v) as u32, t.seed, (decay * 255.0) as u32 | (Kind::SpruceFir as u32) << 8, 0],
    }
}

struct WoodPass {
    /// Index into `Shared::draws`.
    view: usize,
    shared: Rc<RefCell<Shared>>,
    bind: Option<wgpu::BindGroup>,
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }];

impl Pass for WoodPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: [PASS_NAME, PASS_SUN, PASS_SUN_NEAR][self.view],
            kind: PassKind::Raster(if self.view > 0 {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: [SUN_DEPTH, SUN_NEAR][self.view - 1], clear: None }) }
            } else {
                RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        let Some(pipe) = &s.pipes[self.view.min(1)] else { return };
        let bind = self.bind.get_or_insert_with(|| {
            let e: Vec<_> = [&s.frames[self.view], &s.items, &s.list].iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
            ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_NAME), layout: &pipe.get_bind_group_layout(0), entries: &e })
        });
        let mut e = ctx.raster();
        e.set_pipeline(pipe);
        e.set_bind_group(0, &*bind, &[]);
        e.set_vertex_buffer(0, s.vertices.slice(..));
        e.set_index_buffer(s.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (mesh, inst) in &s.draws[self.view] {
            let (first, n, base) = s.ranges[*mesh];
            e.draw_indexed(first..first + n, base, inst.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fine map lies ahead of the camera, not around it: what stands in it casts, what stands
    /// behind it or is asked of a missing map does not.
    #[test]
    fn fine_map_culls_around_its_own_centre() {
        // a map from above, 16.8 m ahead of the camera along x, as TreesBroadleaf::near_projection
        let half = NEAR_HALF_M;
        let proj = glam::DMat4::from_cols((DVec3::X / half).extend(-0.6), (DVec3::Y / half).extend(0.0), (DVec3::Z / 1024.0).extend(0.5), DVec4::W).transpose();
        let map = SunPlane::new(&proj, DMat3::IDENTITY, FINE_MAP_M).unwrap();
        assert!(map.holds(Vec3::new(40.0, 0.0, 0.0), 0.5));
        assert!(!map.holds(Vec3::new(-16.0, 0.0, 0.0), 0.5));
        assert!(map.holds(Vec3::new(-16.0, 0.0, 0.0), 6.0));
        // the same point in axes turned a quarter about the vertical
        let turned = SunPlane::new(&proj, DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2), FINE_MAP_M).unwrap();
        assert!(turned.holds(Vec3::new(0.0, 40.0, 0.0), 0.5));
        assert!(!turned.holds(Vec3::new(0.0, -16.0, 0.0), 0.5));
        assert!(SunPlane::new(&glam::DMat4::ZERO, DMat3::IDENTITY, FINE_MAP_M).is_none());
    }
}
