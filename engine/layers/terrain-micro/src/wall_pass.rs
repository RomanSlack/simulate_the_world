//! `terrain_micro.wall`: draws the walls of [`crate::wall`] into terrain's colour, normal and depth
//! before the terrain depth is copied, and from the sun into `terrain_micro.talus_sun` after the
//! loose rock, so walls shade the ground, the plants and the talus at their foot.
//!
//! Tiles are meshed on worker threads as they come into view (headless runs wait for them) and
//! uploaded once. Per frame the CPU only culls tiles.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec4};
use rayon::prelude::*;
use stw_planet_shape::{cell_metrics, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::talus::{GroundFn, RockFn};
use crate::talus_pass::{TALUS_SUN, TalusFrameInput};
use crate::wall::{COARSE, FINE, SIDE, WallKey, WallMesh, WallVertex, Walls, tile_reach};

pub const WALL_PASS: &str = "terrain_micro.wall";
pub const WALL_SUN_PASS: &str = "terrain_micro.wall_sun";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wall.spv"));

const SLOTS: usize = 2560;
const TILE_VERTS: usize = SIDE * SIDE;
const TILE_IDX: u32 = ((SIDE - 1) * (SIDE - 1) * 6) as u32;
/// Distance (m) up to which a tile of each level from [`COARSE`] is drawn, at 1080 lines and 45 degrees.
const RANGE: [f64; (FINE - COARSE + 1) as usize] = [3000.0, 1100.0, 380.0, 95.0];
const PX_ANGLE: f64 = 0.000_767;
/// Meshes asked for per frame when flying live.
const BUDGET: usize = 48;
const MOVED_M: f64 = 4.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WallFrame {
    vp: [[f32; 4]; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
    far: [f32; 4],
}

struct Tile {
    slot: u32,
    origin: DVec3,
    radius: f64,
    last: u64,
}

struct State {
    tiles: HashMap<WallKey, Option<Tile>>,
    places: HashMap<WallKey, (DVec3, bool)>,
    /// Tiles to draw, nearest first, for this eye and lens.
    wanted: Vec<(f64, WallKey)>,
    listed: Option<(DVec3, f64)>,
    free: Vec<u32>,
    frame: u64,
    draw: Range<u32>,
    sun_draw: Range<u32>,
}

struct Shared {
    pipe: wgpu::RenderPipeline,
    sun_pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    sun_bind: wgpu::BindGroup,
    index: wgpu::Buffer,
    state: RefCell<State>,
}

pub struct WallGpu {
    shared: Rc<Shared>,
    field: Arc<Walls>,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    verts: wgpu::Buffer,
    tiles: wgpu::Buffer,
    tx: mpsc::Sender<(WallKey, WallMesh)>,
    rx: mpsc::Receiver<(WallKey, WallMesh)>,
    pub deterministic: bool,
}

impl WallGpu {
    /// Add after `TalusGpu`, whose sun map this draws into.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: GroundFn, rock: RockFn, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages as B;
        let d = &gpu.device;
        let buffer = |label: &str, size: usize, usage: B| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | B::COPY_DST, mapped_at_creation: false });
        let module = gpu.shader_module(WALL_PASS, SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let make = |sun: bool| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if sun { WALL_SUN_PASS } else { WALL_PASS }),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some(if sun { "vs_wall_sun" } else { "vs_wall" }), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    // away from the sun (reversed depth), so a face at a low angle to it does not shade itself
                    bias: wgpu::DepthBiasState { constant: 0, slope_scale: if sun { -2.0 } else { 0.0 }, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: (!sun).then_some(wgpu::FragmentState { module: &module, entry_point: Some("fs_wall"), compilation_options: Default::default(), targets: &[t(color), t(normal)] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (pipe, sun_pipe) = (make(false), make(true));
        let mut idx: Vec<u32> = Vec::with_capacity(TILE_IDX as usize);
        for y in 0..SIDE - 1 {
            for x in 0..SIDE - 1 {
                let v = |x: usize, y: usize| (y * SIDE + x) as u32;
                let (a, b, c, d) = (v(x, y), v(x + 1, y), v(x, y + 1), v(x + 1, y + 1));
                // alternate the diagonal, so edges across the lattice do not all fray one way
                idx.extend(if (x + y) & 1 == 0 { [a, b, d, a, d, c] } else { [a, b, c, b, d, c] });
            }
        }
        let index = buffer("terrain_micro.wall_index", idx.len() * 4, B::INDEX);
        gpu.queue.write_buffer(&index, 0, bytemuck::cast_slice(&idx));
        let size = std::mem::size_of::<WallFrame>();
        let (frame, sun_frame) = (buffer("terrain_micro.wall_frame", size, B::UNIFORM), buffer("terrain_micro.wall_sun_frame", size, B::UNIFORM));
        let verts = buffer("terrain_micro.wall_verts", SLOTS * TILE_VERTS * std::mem::size_of::<WallVertex>(), B::STORAGE);
        let tiles = buffer("terrain_micro.wall_tiles", 2 * SLOTS * 16, B::STORAGE);
        let bind = |pipe: &wgpu::RenderPipeline, frame: &wgpu::Buffer| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(WALL_PASS),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[frame, &verts, &tiles].iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>(),
            })
        };
        let state = State { tiles: HashMap::new(), places: HashMap::new(), wanted: Vec::new(), listed: None, free: (0..SLOTS as u32).rev().collect(), frame: 0, draw: 0..0, sun_draw: 0..0 };
        let shared = Rc::new(Shared { bind: bind(&pipe, &frame), sun_bind: bind(&sun_pipe, &sun_frame), pipe, sun_pipe, index, state: RefCell::new(state) });
        graph.add_pass(Box::new(WallPass { shared: shared.clone(), sun: false }));
        graph.add_pass(Box::new(WallPass { shared: shared.clone(), sun: true }));
        let (tx, rx) = mpsc::channel();
        WallGpu { shared, field: Arc::new(Walls::new(ground, rock)), frame, sun_frame, verts, tiles, tx, rx, deterministic: true }
    }

    /// The tiles this eye wants: coarse ones around it, split where they are near.
    fn list(&self, st: &mut State, camera: DVec3, zoom: f64) {
        if st.listed.is_some_and(|(at, z)| (at - camera).length() < MOVED_M && (z - zoom).abs() < 0.02 * zoom) {
            return;
        }
        st.listed = Some((camera, zoom));
        let up = DVec3::new(camera.x, camera.y, camera.z * 1.006_739_50).normalize();
        let (c, _) = normal_to_key(up, COARSE);
        let (ds, dt, _) = cell_metrics(c);
        let far = RANGE[0] * zoom;
        let (ri, rj) = ((far / ds).ceil() as i64, (far / dt).ceil() as i64);
        let max = 1i64 << COARSE;
        let mut level: Vec<WallKey> = Vec::new();
        for a in -ri..=ri {
            for b in -rj..=rj {
                let (i, j) = (c.i as i64 + a, c.j as i64 + b);
                if i >= 0 && j >= 0 && i < max && j < max && (a as f64 * ds).hypot(b as f64 * dt) <= far {
                    level.push((COARSE, c.face, i as u32, j as u32));
                }
            }
        }
        if st.places.len() > 200_000 {
            st.places.clear();
        }
        let mut out = Vec::new();
        for l in COARSE..=FINE {
            let new: Vec<WallKey> = level.iter().filter(|k| !st.places.contains_key(k)).copied().collect();
            let field = &self.field;
            let found: Vec<_> = new.par_iter().map(|k| (*k, field.look(*k))).collect();
            st.places.extend(found);
            let mut next = Vec::new();
            for k in level {
                let (mid, wall) = st.places[&k];
                let dist = ((mid - camera).length() - 1.4 * tile_reach(k)).max(0.0);
                if !wall || dist > far {
                    continue;
                }
                if l < FINE && dist < RANGE[(l + 1 - COARSE) as usize] * zoom {
                    next.extend([(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| (l + 1, k.1, 2 * k.2 + a, 2 * k.3 + b)));
                } else {
                    out.push((dist, k));
                }
            }
            level = next;
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.truncate(SLOTS); // the farthest give way
        st.wanted = out;
    }

    /// `sun_clip`: camera-relative position to the sun map's clip space (`TalusGpu::sun_projection`).
    pub fn set_frame(&self, gpu: &GpuContext, f: &TalusFrameInput, sun_clip: DMat4) {
        let log = std::env::var_os("STW_WALL_LOG").is_some();
        let start = std::time::Instant::now();
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        st.frame += 1;
        let zoom = (PX_ANGLE / f.px_angle).clamp(0.5, 2.0);
        let far = RANGE[0] * zoom;
        if f.height_m > far {
            (st.wanted, st.listed) = (Vec::new(), None);
        } else {
            self.list(st, f.camera, zoom);
        }
        let now = st.frame;
        let mut asked = 0;
        for (_, k) in &st.wanted {
            match st.tiles.get_mut(k) {
                Some(Some(t)) => t.last = now,
                Some(None) => {}
                None if self.deterministic || asked < BUDGET => {
                    asked += 1;
                    st.tiles.insert(*k, None);
                    let (field, tx, key) = (self.field.clone(), self.tx.clone(), *k);
                    rayon::spawn(move || {
                        let _ = tx.send((key, field.tile(key)));
                    });
                }
                None => {}
            }
        }
        let mut ready = Vec::new();
        for _ in 0..if self.deterministic { asked } else { 0 } {
            ready.extend(self.rx.recv());
        }
        ready.extend(self.rx.try_iter().take(BUDGET));
        // room for them: what has not been wanted for longest goes first
        if st.free.len() < ready.len() {
            let mut old: Vec<(u64, WallKey)> = st.tiles.iter().filter_map(|(k, t)| t.as_ref().filter(|t| t.last < now).map(|t| (t.last, *k))).collect();
            old.sort();
            for (_, k) in old.into_iter().take(ready.len() - st.free.len()) {
                if let Some(Some(t)) = st.tiles.remove(&k) {
                    st.free.push(t.slot);
                }
            }
        }
        ready.sort_by_key(|r| r.0);
        for (key, mesh) in ready {
            let Some(slot) = st.free.pop() else {
                st.tiles.remove(&key); // asked for again when there is room
                continue;
            };
            gpu.queue.write_buffer(&self.verts, (slot as usize * TILE_VERTS * std::mem::size_of::<WallVertex>()) as u64, bytemuck::cast_slice(&mesh.verts));
            st.tiles.insert(key, Some(Tile { slot, origin: mesh.origin, radius: mesh.radius + 4.0, last: now }));
        }

        let m = f.view_proj.transpose();
        let planes: Vec<Vec4> = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis]
            .iter()
            .map(|p| (*p / p.truncate().length()).as_vec4())
            .collect();
        let sun_scale = 1.0 / sun_clip.transpose().x_axis.truncate().length(); // metres per clip unit
        let (mut seen, mut shades): (Vec<[f32; 4]>, Vec<[f32; 4]>) = Default::default();
        for (_, k) in &st.wanted {
            let Some(Some(t)) = st.tiles.get(k) else { continue };
            let c = t.origin - f.camera;
            let v = c.as_vec3().extend(t.slot as f32).to_array();
            if planes.iter().all(|p| p.truncate().dot(c.as_vec3()) + p.w >= -t.radius as f32) {
                seen.push(v);
            }
            let uv = sun_clip.transform_point3(c);
            if uv.x.abs().max(uv.y.abs()) < 1.0 + t.radius / sun_scale {
                shades.push(v);
            }
        }
        st.draw = 0..seen.len() as u32;
        st.sun_draw = seen.len() as u32..(seen.len() + shades.len()) as u32;
        let tris = seen.len() * TILE_IDX as usize / 3;
        seen.extend(shades);
        gpu.queue.write_buffer(&self.tiles, 0, bytemuck::cast_slice(&seen));
        let mut u = WallFrame {
            vp: f.view_proj.as_mat4().to_cols_array_2d(),
            sun: f.sun_dir.as_vec3().extend(f.sun_intensity).to_array(),
            sky: f.sky,
            up: f.camera.normalize().as_vec3().extend(f.px_angle as f32).to_array(),
            far: [0.75 * far as f32, 0.97 * far as f32, 0.0, 0.0],
        };
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&u));
        u.vp = sun_clip.as_mat4().to_cols_array_2d();
        gpu.queue.write_buffer(&self.sun_frame, 0, bytemuck::bytes_of(&u));
        if log && st.frame.is_power_of_two() {
            eprintln!("walls: frame {} wanted {} asked {asked} drawn {} ({:.2} M tris) sun {} free {} cpu {:.2} ms", st.frame, st.wanted.len(), st.draw.len(), tris as f64 / 1e6, st.sun_draw.len(), st.free.len(), start.elapsed().as_secs_f64() * 1e3);
        }
    }
}

struct WallPass {
    shared: Rc<Shared>,
    sun: bool,
}

impl Pass for WallPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { WALL_SUN_PASS } else { WALL_PASS },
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
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        let st = s.state.borrow();
        let inst = if self.sun { &st.sun_draw } else { &st.draw };
        let mut r = ctx.raster();
        if inst.is_empty() {
            return;
        }
        r.set_pipeline(if self.sun { &s.sun_pipe } else { &s.pipe });
        r.set_bind_group(0, if self.sun { &s.sun_bind } else { &s.bind }, &[]);
        r.set_index_buffer(s.index.slice(..), wgpu::IndexFormat::Uint32);
        r.draw_indexed(0..TILE_IDX, 0, inst.clone());
    }
}
