//! `terrain_micro.cliff`: draws the wall blocks of [`crate::cliff`] into terrain's colour, normal
//! and depth before the terrain depth is copied, and from the sun into `terrain_micro.talus_sun`
//! after the loose rock, so walls and talus shade each other.
//!
//! Tiles are cut on worker threads as they come into view (headless runs wait for them). Per frame
//! the CPU picks each visible block's grid by its size on screen; the vertex shader does the rest.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, IVec3, Vec3, Vec4};
use stw_planet_shape::{cell_metrics, normal_to_key};
use stw_procgen_core::noise::pcg3d;
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::cliff::{CliffKey, Cliffs, Rock, TILE_LEVEL, frame, tile_radius};
use crate::talus::{GroundFn, RockFn};
use crate::talus_pass::{TALUS_SUN, TalusFrameInput};

pub const CLIFF_PASS: &str = "terrain_micro.cliff";
pub const CLIFF_SUN_PASS: &str = "terrain_micro.cliff_sun";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cliff.spv"));

const PAGE: usize = 128;
const PAGES: usize = 8192;
const PICKS: usize = 400_000;
/// Blades of a plant and how far plants are drawn (m): cliff.slang.
const BLADES: u32 = 40;
const PLANTS_M: f32 = 45.0;
/// Quads per face edge (cliff.slang `LOD_N`).
const LOD_N: [u32; 6] = [48, 20, 10, 4, 2, 1];
/// Smallest size on screen (px) for each grid.
const LOD_PX: [f32; 5] = [500.0, 170.0, 64.0, 26.0, 9.0];
/// A 2 m block is this many pixels where the blocks have sunk into the terrain.
const PX_GONE: f64 = 4.0;
const FAR_M: f64 = 700.0;
const BUDGET: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuRock {
    mid: [i32; 3],
    seed: u32,
    half: [f32; 3],
    s: f32,
    n: [f32; 3],
    rise: f32,
    cut: [f32; 3],
    cut_at: f32,
    skew: [f32; 3],
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CliffFrame {
    vp: [[f32; 4]; 4],
    axis: [[f32; 4]; 3],
    cam: [i32; 4],
    cam_sub: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
}

struct Tile {
    pages: Vec<u32>,
    rocks: Arc<Vec<Rock>>,
    last: u64,
}

/// Where a tile is: origin, upward share of the ground's normal, rock share.
type Place = (DVec3, f64, f64);

struct State {
    tiles: HashMap<CliffKey, Option<Tile>>,
    places: HashMap<CliffKey, Place>,
    free: Vec<u32>,
    frame: u64,
    draws: Vec<(usize, Range<u32>)>,
    sun_draws: Vec<(usize, Range<u32>)>,
    plants: Range<u32>,
}

struct Shared {
    pipe: wgpu::RenderPipeline,
    sun_pipe: wgpu::RenderPipeline,
    plant_pipe: wgpu::RenderPipeline,
    plant_bind: wgpu::BindGroup,
    bind: wgpu::BindGroup,
    sun_bind: wgpu::BindGroup,
    index: wgpu::Buffer,
    /// Per grid: indices and first vertex.
    lods: Vec<(Range<u32>, i32)>,
    state: RefCell<State>,
}

pub struct CliffGpu {
    shared: Rc<Shared>,
    field: Arc<Cliffs>,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    rocks: wgpu::Buffer,
    pick: wgpu::Buffer,
    tx: mpsc::Sender<(CliffKey, Vec<Rock>)>,
    rx: mpsc::Receiver<(CliffKey, Vec<Rock>)>,
    axes: [DVec3; 3],
    pub deterministic: bool,
}

fn grids() -> (Vec<u32>, Vec<(Range<u32>, i32)>) {
    let (mut idx, mut lods, mut base) = (Vec::new(), Vec::new(), 0);
    for n in LOD_N {
        let first = idx.len() as u32;
        for f in 0..6 {
            for y in 0..n {
                for x in 0..n {
                    let v = |x: u32, y: u32| f * (n + 1) * (n + 1) + y * (n + 1) + x;
                    let (a, b, c, d) = (v(x, y), v(x + 1, y), v(x, y + 1), v(x + 1, y + 1));
                    // the faces with odd numbers are seen from the other side
                    idx.extend(if f & 1 == 0 { [a, b, d, a, d, c] } else { [a, d, b, a, c, d] });
                }
            }
        }
        lods.push((first..idx.len() as u32, base));
        base += (6 * (n + 1) * (n + 1)) as i32;
    }
    (idx, lods)
}

impl CliffGpu {
    /// Add after `TalusGpu`, whose sun map this draws into.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: GroundFn, rock: RockFn, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages as B;
        let d = &gpu.device;
        let buffer = |label: &str, size: usize, usage: B| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | B::COPY_DST, mapped_at_creation: false });
        let module = gpu.shader_module(CLIFF_PASS, SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let make = |sun: bool, vs: &str, fs: &str| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if sun { CLIFF_SUN_PASS } else { CLIFF_PASS }),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { cull_mode: (vs == "vs_cliff").then_some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    // away from the sun (reversed depth), so a face at a low angle to it does not shade itself
                    bias: wgpu::DepthBiasState { constant: 0, slope_scale: if sun { -2.0 } else { 0.0 }, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: (!sun).then_some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[t(color), t(normal)] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (pipe, sun_pipe, plant_pipe) = (make(false, "vs_cliff", "fs_cliff"), make(true, "vs_cliff_sun", ""), make(false, "vs_plant", "fs_plant"));
        let (idx, lods) = grids();
        let index = buffer("terrain_micro.cliff_index", idx.len() * 4, B::INDEX);
        gpu.queue.write_buffer(&index, 0, bytemuck::cast_slice(&idx));
        let size = std::mem::size_of::<CliffFrame>();
        let (frame_buf, sun_frame) = (buffer("terrain_micro.cliff_frame", size, B::UNIFORM), buffer("terrain_micro.cliff_sun_frame", size, B::UNIFORM));
        let rocks = buffer("terrain_micro.cliff_rocks", PAGES * PAGE * std::mem::size_of::<GpuRock>(), B::STORAGE);
        let pick = buffer("terrain_micro.cliff_pick", PICKS * 4, B::STORAGE);
        let bind = |pipe: &wgpu::RenderPipeline, frame: &wgpu::Buffer| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(CLIFF_PASS),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[frame, &rocks, &pick].iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>(),
            })
        };
        let state = State { tiles: HashMap::new(), places: HashMap::new(), free: (0..PAGES as u32).rev().collect(), frame: 0, draws: Vec::new(), sun_draws: Vec::new(), plants: 0..0 };
        let shared = Rc::new(Shared { bind: bind(&pipe, &frame_buf), sun_bind: bind(&sun_pipe, &sun_frame), plant_bind: bind(&plant_pipe, &frame_buf), plant_pipe, pipe, sun_pipe, index, lods, state: RefCell::new(state) });
        graph.add_pass(Box::new(CliffPass { shared: shared.clone(), sun: false }));
        graph.add_pass(Box::new(CliffPass { shared: shared.clone(), sun: true }));
        let (tx, rx) = mpsc::channel();
        CliffGpu { shared, field: Arc::new(Cliffs::new(ground, rock)), frame: frame_buf, sun_frame, rocks, pick, tx, rx, axes: frame().1, deterministic: true }
    }

    /// Tiles steep enough to hold a wall, nearest first.
    fn wanted(&self, st: &mut State, camera: DVec3, far: f64) -> Vec<(f64, CliffKey, DVec3)> {
        let up = DVec3::new(camera.x, camera.y, camera.z * 1.006_739_50).normalize();
        let (c, _) = normal_to_key(up, TILE_LEVEL as u8);
        let (ds, dt, _) = cell_metrics(c);
        let (ri, rj) = ((far / ds).ceil() as i64, (far / dt).ceil() as i64);
        let max = 1i64 << TILE_LEVEL;
        let mut out = Vec::new();
        if st.places.len() > 60_000 {
            st.places.clear();
        }
        for a in -ri..=ri {
            for b in -rj..=rj {
                let (i, j) = (c.i as i64 + a, c.j as i64 + b);
                if i < 0 || j < 0 || i >= max || j >= max || (a as f64 * ds).hypot(b as f64 * dt) > far {
                    continue;
                }
                let key = (c.face, i as u32, j as u32);
                let (origin, cos, share) = *st.places.entry(key).or_insert_with(|| self.field.tile_place(key));
                if cos > 0.90 || (share <= 0.0 && cos > 0.75) {
                    continue;
                }
                let dist = (origin - camera).length();
                if dist < far {
                    out.push((dist, key, origin));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// `sun_clip`: camera-relative position to the sun map's clip space (`TalusGpu::sun_projection`).
    pub fn set_frame(&self, gpu: &GpuContext, f: &TalusFrameInput, sun_clip: DMat4) {
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        st.frame += 1;
        let far = (2.0 / (PX_GONE * f.px_angle)).min(FAR_M);
        let wanted = if f.height_m > far { Vec::new() } else { self.wanted(st, f.camera, far) };
        let mut asked = 0;
        for w in &wanted {
            if asked < BUDGET && !st.tiles.contains_key(&w.1) {
                asked += 1;
                st.tiles.insert(w.1, None);
                let (field, tx, key) = (self.field.clone(), self.tx.clone(), w.1);
                rayon::spawn(move || {
                    let _ = tx.send((key, field.tile(key)));
                });
            }
        }
        let mut ready = Vec::new();
        for _ in 0..if self.deterministic { asked } else { 0 } {
            ready.extend(self.rx.recv());
        }
        ready.extend(self.rx.try_iter().take(BUDGET));
        ready.sort_by_key(|r| r.0);
        for (key, rocks) in ready {
            let mut pages = Vec::new();
            for chunk in rocks.chunks(PAGE) {
                let Some(page) = st.free.pop() else { break };
                let data: Vec<GpuRock> = chunk
                    .iter()
                    .map(|r| GpuRock { mid: r.mid.to_array(), seed: r.seed, half: r.half.to_array(), s: r.s, n: r.n.to_array(), rise: r.rise, cut: r.cut.to_array(), cut_at: r.cut_at, skew: r.skew.to_array(), pad: 0 })
                    .collect();
                gpu.queue.write_buffer(&self.rocks, (page as usize * PAGE * std::mem::size_of::<GpuRock>()) as u64, bytemuck::cast_slice(&data));
                pages.push(page);
            }
            st.tiles.insert(key, Some(Tile { pages, rocks: Arc::new(rocks), last: st.frame }));
        }
        let (now, free) = (st.frame, &mut st.free);
        for w in &wanted {
            if let Some(Some(t)) = st.tiles.get_mut(&w.1) {
                t.last = now;
            }
        }
        let patience = if free.len() < PAGES / 8 { 2 } else { 600 };
        st.tiles.retain(|_, t| match t {
            Some(t) if now > t.last + patience => {
                free.extend(&t.pages);
                false
            }
            _ => true,
        });

        // the camera and the clip planes in the joint frame
        let joint = |v: DVec3| DVec3::new(self.axes[0].dot(v), self.axes[1].dot(v), self.axes[2].dot(v));
        let cam = joint(f.camera - self.field.anchor());
        let cam9 = (cam * 512.0).floor();
        let j = DMat4::from_cols(self.axes[0].extend(0.0), self.axes[1].extend(0.0), self.axes[2].extend(0.0), DVec4::W);
        let (vp, svp) = (f.view_proj * j, sun_clip * j);
        let m = vp.transpose();
        let planes: Vec<Vec4> = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis]
            .iter()
            .map(|p| (*p / p.truncate().length()).as_vec4())
            .collect();
        let sm = svp.as_mat4();
        let sun_scale = 1.0 / sm.transpose().x_axis.truncate().length(); // metres per clip unit
        let camf: IVec3 = cam9.as_ivec3();
        let mut lists: [Vec<u32>; 6] = Default::default();
        let mut sun_lists: [Vec<u32>; 6] = Default::default();
        let mut plants: Vec<u32> = Vec::new();
        for w in &wanted {
            let Some(Some(t)) = st.tiles.get(&w.1) else { continue };
            let c = joint(w.2 - f.camera).as_vec3();
            let r = tile_radius(w.1) as f32;
            let seen = planes.iter().all(|p| p.truncate().dot(c) + p.w >= -r);
            let uv = sm.transform_point3(c);
            let shades = uv.x.abs().max(uv.y.abs()) < 1.0 + r / sun_scale;
            if !seen && !shades {
                continue;
            }
            for (page, chunk) in t.pages.iter().zip(t.rocks.chunks(PAGE)) {
                for (k, rock) in chunk.iter().enumerate() {
                    let p: Vec3 = (rock.mid - camf).as_vec3() / 512.0;
                    let r = rock.half.length() + 2.0;
                    let dist = (p.length() - rock.half.max_element()).max(0.3);
                    let px = 2.0 * rock.half.max_element() / (dist * f.px_angle as f32);
                    let lod = LOD_PX.iter().position(|&x| px > x).unwrap_or(5);
                    let id = *page * PAGE as u32 + k as u32;
                    if seen && planes.iter().all(|q| q.truncate().dot(p) + q.w >= -r) {
                        lists[lod].push(id);
                        // four blocks in ten have a plant in the crack above it
                        let h = pcg3d([rock.seed, 0, 0x61]);
                        if dist < PLANTS_M && rock.half.max_element() > 0.4 && (h[0] >> 24) < 100 {
                            plants.push(id);
                        }
                    }
                    if shades {
                        let uv = sm.transform_point3(p);
                        if uv.x.abs().max(uv.y.abs()) < 1.0 + r / sun_scale {
                            sun_lists[(lod + 1).clamp(2, 5)].push(id);
                        }
                    }
                }
            }
        }
        let mut picks: Vec<u32> = Vec::new();
        let mut draws = |lists: &[Vec<u32>; 6]| {
            let mut v = Vec::new();
            for (l, list) in lists.iter().enumerate() {
                let n = list.len().min(PICKS - picks.len());
                if n > 0 {
                    v.push((l, picks.len() as u32..(picks.len() + n) as u32));
                    picks.extend(&list[..n]);
                }
            }
            v
        };
        st.draws = draws(&lists);
        st.sun_draws = draws(&sun_lists);
        plants.truncate(PICKS - picks.len());
        st.plants = picks.len() as u32..(picks.len() + plants.len()) as u32;
        picks.extend(&plants);
        gpu.queue.write_buffer(&self.pick, 0, bytemuck::cast_slice(&picks));
        let sub = (cam - cam9 / 512.0).as_vec3();
        let up = joint(f.camera.normalize()).as_vec3();
        let axis = self.axes.map(|a| a.as_vec3().extend(0.0).to_array());
        let mut u = CliffFrame {
            vp: vp.as_mat4().to_cols_array_2d(),
            axis,
            cam: camf.extend(0).to_array(),
            cam_sub: sub.extend(f.px_angle as f32).to_array(),
            sun: joint(f.sun_dir).as_vec3().extend(f.sun_intensity).to_array(),
            sky: f.sky,
            up: up.extend(far as f32).to_array(),
        };
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&u));
        u.vp = sm.to_cols_array_2d();
        gpu.queue.write_buffer(&self.sun_frame, 0, bytemuck::bytes_of(&u));
        if std::env::var_os("STW_CLIFF_LOG").is_some() && (st.frame.is_power_of_two() || st.frame.is_multiple_of(100)) {
            let tris: u64 = lists.iter().zip(LOD_N).map(|(l, n)| l.len() as u64 * (12 * n * n) as u64).sum();
            let held: usize = st.tiles.values().flatten().map(|t| t.rocks.len()).sum();
            eprintln!("cliffs: frame {} wanted {} plants {} asked {asked} tiles {} blocks {held} free pages {} drawn {:?} tris {:.2} M sun {:?}", st.frame, wanted.len(), plants.len(), st.tiles.len(), st.free.len(), lists.each_ref().map(Vec::len), tris as f64 / 1e6, sun_lists.each_ref().map(Vec::len));
        }
    }
}

struct CliffPass {
    shared: Rc<Shared>,
    sun: bool,
}

impl Pass for CliffPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { CLIFF_SUN_PASS } else { CLIFF_PASS },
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
            reads: &[],
            writes: &[],
            max_dispatches: LOD_N.len() as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        let st = s.state.borrow();
        let mut r = ctx.raster();
        r.set_pipeline(if self.sun { &s.sun_pipe } else { &s.pipe });
        r.set_bind_group(0, if self.sun { &s.sun_bind } else { &s.bind }, &[]);
        r.set_index_buffer(s.index.slice(..), wgpu::IndexFormat::Uint32);
        for (lod, inst) in if self.sun { &st.sun_draws } else { &st.draws } {
            let (idx, base) = &s.lods[*lod];
            r.draw_indexed(idx.clone(), *base, inst.clone());
        }
        if !self.sun && !st.plants.is_empty() {
            r.set_pipeline(&s.plant_pipe);
            r.set_bind_group(0, &s.plant_bind, &[]);
            r.draw(0..15 * BLADES, st.plants.clone());
        }
    }
}

const _: () = assert!(std::mem::size_of::<GpuRock>() == 80);
