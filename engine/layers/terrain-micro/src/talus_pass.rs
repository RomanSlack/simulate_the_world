//! `terrain_micro.talus`: draws the blocks of [`crate::talus`] into terrain's colour, normal and
//! depth before the terrain depth is copied, and once more from the sun into
//! `terrain_micro.talus_sun` for the shadows they cast on the ground and on each other.
//!
//! Tiles of every size class within the distance where that class still covers a few pixels are
//! settled on worker threads as they come into view. Live runs show them when ready; headless
//! runs wait for the tiles they asked for, so a frame does not depend on timing.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, Vec3};
use stw_planet_shape::{cell_metrics, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::block_shape::{ARCHETYPES, LOD_TRIS, mesh};
use crate::talus::{Block, LAYERS, GroundFn, RockFn, Talus, TileKey, class_size, size_class, tile_level};

pub const TALUS_PASS: &str = "terrain_micro.talus";
pub const TALUS_SUN_PASS: &str = "terrain_micro.talus_sun";
pub const TALUS_SUN: ResourceId = ResourceId::Shared("terrain_micro.talus_sun");
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/talus.spv"));

/// Blocks per draw page, and pages in the pool.
const PAGE: usize = 64;
const PAGES: usize = 20_480;
const SHADOW_N: u32 = 2048;
/// Blocks are gone below this many pixels across (`px_gone` in talus.slang). Those from 0.6 m
/// stay longer: they make the texture of a talus slope seen from across a valley.
fn px_gone(layer: u8) -> f64 {
    if size_class(layer) >= 5 { 1.3 } else { 2.5 }
}
const FAR_M: f64 = 3500.0;
/// New tiles requested per frame.
const BUDGET: usize = 96;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuBlock {
    p: [f32; 3],
    seed: u32,
    q: [f32; 4],
    half: [f32; 3],
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TalusFrame {
    vp: [[f32; 4]; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
}

/// Up to `PAGE` neighbouring blocks: the unit of culling and of mesh detail.
struct Page {
    slot: u32,
    count: u32,
    centre: DVec3,
    radius: f64,
}

struct Tile {
    pages: Vec<Page>,
    last: u64,
}

/// The tiles of one layer around where the camera was when they were listed.
struct Around {
    at: DVec3,
    far: f64, // tiles up to here are listed
    tiles: Vec<(TileKey, DVec3, f64)>, // centre on the ground, radius
}

struct Draw {
    lod: usize,
    first: u32,
    count: u32,
}

struct State {
    tiles: BTreeMap<TileKey, Option<Tile>>, // None: asked for
    free: Vec<u32>,
    frame: u64,
    draws: Vec<Draw>,
    sun_draws: Vec<Draw>,
    full: bool,
    around: Vec<Around>,
    bare: HashSet<TileKey>, // tiles known to hold no block: not listed again
    offsets: Vec<[f32; 4]>, // per page: its centre from the camera
    cpu_ms: (f64, f64, u32), // sum, longest, frames
}

struct Shared {
    pipe: wgpu::RenderPipeline,
    sun_pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    sun_bind: wgpu::BindGroup,
    state: RefCell<State>,
}

type Settled = (TileKey, Arc<Vec<Block>>);

/// Threads that settle tiles. Rayon's shared pool serves whatever was queued first, so every
/// parallel loop of the frame would wait there until the workers had taken all queued tiles.
fn workers() -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new().num_threads(rayon::current_num_threads()).thread_name(|k| format!("talus-{k}")).build().expect("talus threads")
}

fn ask(workers: &rayon::ThreadPool, field: &Arc<Talus>, tx: &mpsc::Sender<Settled>, key: TileKey) {
    let (field, tx) = (field.clone(), tx.clone());
    workers.spawn(move || {
        let _ = tx.send((key, field.tile(key)));
    });
}

/// What the app knows about the frame.
pub struct TalusFrameInput {
    pub camera: DVec3,
    /// Camera-relative position to clip.
    pub view_proj: DMat4,
    pub px_angle: f64,
    pub height_m: f64,
    pub sun_dir: DVec3,
    /// Terrain's `Look`: sun intensity, sky rgb and ambient.
    pub sun_intensity: f32,
    pub sky: [f32; 4],
}

/// The blocks near the camera and their two passes.
pub struct TalusGpu {
    shared: Rc<Shared>,
    field: Arc<Talus>,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    blocks: wgpu::Buffer,
    pages: wgpu::Buffer,
    workers: rayon::ThreadPool,
    tx: mpsc::Sender<Settled>,
    rx: mpsc::Receiver<Settled>,
    pub deterministic: bool,
}

fn buffer(gpu: &GpuContext, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

impl TalusGpu {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, ground: GroundFn, rock: RockFn, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages as B;
        let d = &gpu.device;
        let module = gpu.shader_module(TALUS_PASS, SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let make = |sun: bool| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if sun { TALUS_SUN_PASS } else { TALUS_PASS }),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some(if sun { "vs_talus_sun" } else { "vs_talus" }), compilation_options: Default::default(), buffers: &[] },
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
                    module: &module,
                    entry_point: Some("fs_talus"),
                    compilation_options: Default::default(),
                    targets: &[t(color), t(normal)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (pipe, sun_pipe) = (make(false), make(true));
        let verts: Vec<_> = (0..ARCHETYPES).flat_map(|k| (0..LOD_TRIS.len()).flat_map(move |l| mesh(k, l))).collect();
        let vbuf = buffer(gpu, "terrain_micro.talus_verts", std::mem::size_of_val(&verts[..]) as u64, B::STORAGE);
        gpu.queue.write_buffer(&vbuf, 0, bytemuck::cast_slice(&verts));
        let frame = buffer(gpu, "terrain_micro.talus_frame", std::mem::size_of::<TalusFrame>() as u64, B::UNIFORM);
        let sun_frame = buffer(gpu, "terrain_micro.talus_sun_frame", std::mem::size_of::<TalusFrame>() as u64, B::UNIFORM);
        let blocks = buffer(gpu, "terrain_micro.talus_blocks", (PAGES * PAGE * std::mem::size_of::<GpuBlock>()) as u64, B::STORAGE);
        let pages = buffer(gpu, "terrain_micro.talus_pages", (PAGES * 16) as u64, B::STORAGE);
        let bind = |pipe: &wgpu::RenderPipeline, frame: &wgpu::Buffer| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(TALUS_PASS),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[frame, &blocks, &vbuf, &pages].iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>(),
            })
        };
        graph.import_texture(TALUS_SUN, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(TALUS_SUN.name()),
            size: wgpu::Extent3d { width: SHADOW_N, height: SHADOW_N, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        let state = State { tiles: BTreeMap::new(), free: (0..PAGES as u32).rev().collect(), frame: 0, draws: Vec::new(), sun_draws: Vec::new(), full: false, around: Vec::new(), bare: HashSet::new(), offsets: vec![[0.0; 4]; PAGES], cpu_ms: (0.0, 0.0, 0) };
        let shared = Rc::new(Shared { bind: bind(&pipe, &frame), sun_bind: bind(&sun_pipe, &sun_frame), pipe, sun_pipe, state: RefCell::new(state) });
        graph.add_pass(Box::new(TalusPass { shared: shared.clone(), sun: false }));
        graph.add_pass(Box::new(TalusPass { shared: shared.clone(), sun: true }));
        let (tx, rx) = mpsc::channel();
        TalusGpu { shared, field: Arc::new(Talus::new(ground, rock)), frame, sun_frame, blocks, pages, workers: workers(), tx, rx, deterministic: true }
    }

    /// Side of the sun map (m): fine at eye level, wider from the air, in powers of two.
    fn span(height: f64) -> f64 {
        (40.0 * 2f64.powi((height.max(1.0) / 3.0).log2().ceil().clamp(0.0, 5.0) as i32)).min(1200.0)
    }

    /// Camera-relative position to the sun map's clip space (reversed Z), as the resolve reads it.
    pub fn sun_projection(&self, camera: DVec3, sun: DVec3, height: f64) -> DMat4 {
        let s = Self::span(height);
        let x = sun.cross(if sun.z.abs() < 0.95 { DVec3::Z } else { DVec3::Y }).normalize();
        // whole texels, so a moving camera does not make the edges crawl
        let texel = s / SHADOW_N as f64;
        let row = |v: DVec3| {
            let q = camera.dot(v) / texel;
            (v * (2.0 / s)).extend((q - q.round()) * texel * 2.0 / s)
        };
        DMat4::from_cols(row(x), row(sun.cross(x)), (sun / (2.0 * s)).extend(0.5), DVec4::W).transpose()
    }

    /// Distance at which a layer's largest blocks are `px_gone` pixels.
    fn far(layer: u8, f: &TalusFrameInput) -> f64 {
        (2.0 * class_size(layer) / (px_gone(layer) * f.px_angle)).min(FAR_M)
    }

    /// How far the camera may move before a layer's list is made again, as a share of `far`.
    const SLACK: f64 = 0.06;

    fn list(field: &Talus, bare: &HashSet<TileKey>, layer: u8, f: &TalusFrameInput) -> Around {
        let up = DVec3::new(f.camera.x, f.camera.y, f.camera.z * 1.006_739_50).normalize();
        let (lat, lon) = geodetic_from_normal(up);
        let alt = (f.camera - geodetic_to_ecef(lat, lon, 0.0)).dot(up);
        let mut out = Around { at: f.camera, far: Self::far(layer, f) * (1.0 + Self::SLACK), tiles: Vec::new() };
        let far = out.far;
        // From above there is nothing in reach, unless the ground beside the camera is higher than
        // the ground under it (a cliff edge): look at 5 x 5 points before giving up.
        let high = |a: i64| {
            let (n, _) = normal_to_key(up, 32);
            let e = |c: u32, k: i64| (c as i64 + (0.5 * k as f64 * far / 0.0023) as i64).clamp(0, u32::MAX as i64) as u64;
            let (u, v) = (e(n.i, a % 5 - 2), e(n.j, a / 5 - 2));
            let (la, lo) = geodetic_from_normal(finest_to_normal(n.face, u, v));
            geodetic_to_ecef(la, lo, (field.ground())(n.face, u, v, 20).0).distance(f.camera) < 1.5 * far
        };
        if f.height_m > far && !(0..25).any(high) {
            return out;
        }
        let level = tile_level(layer);
        let (c, _) = normal_to_key(up, level as u8);
        let (ds, dt, _) = cell_metrics(c);
        let (ri, rj) = ((far / ds).ceil() as i64 + 1, (far / dt).ceil() as i64 + 1);
        let step = 1u64 << (32 - level);
        let max = 1i64 << level;
        // the tile's own size, with relief of at most about 60 deg of slope across it
        let r = 0.75 * ds.max(dt) + 3.0 * class_size(layer);
        for a in -ri..=ri {
            for b in -rj..=rj {
                let (i, j) = (c.i as i64 + a, c.j as i64 + b);
                if i < 0 || j < 0 || i >= max || j >= max {
                    continue;
                }
                let key = (layer, c.face, i as u32, j as u32);
                if bare.contains(&key) {
                    continue;
                }
                let (u, v) = (i as u64 * step + step / 2, j as u64 * step + step / 2);
                let (la, lo) = geodetic_from_normal(finest_to_normal(c.face, u, v));
                if (geodetic_to_ecef(la, lo, alt) - f.camera).length() - r > far {
                    continue;
                }
                let (h, _) = (field.ground())(c.face, u, v, level.clamp(14, 23) as u8);
                let centre = geodetic_to_ecef(la, lo, h);
                if centre.distance(f.camera) - 1.6 * r <= far {
                    out.tiles.push((key, centre, 1.6 * r));
                }
            }
        }
        out
    }

    /// Tiles in view, or whose blocks can throw a shadow into it, nearest and largest first.
    fn wanted(field: &Talus, around: &mut Vec<Around>, bare: &HashSet<TileKey>, f: &TalusFrameInput, planes: &[DVec4]) -> Vec<(f64, TileKey)> {
        use rayon::prelude::*;
        if around.is_empty() {
            around.extend((0..LAYERS).map(|_| Around { at: DVec3::ZERO, far: 0.0, tiles: Vec::new() }));
        }
        around.par_iter_mut().enumerate().for_each(|(k, a)| {
            // the camera moved, or it zoomed in and sees this layer further out
            if a.at.distance(f.camera) + Self::far(k as u8, f) > a.far {
                *a = Self::list(field, bare, k as u8, f);
            }
        });
        let up = f.camera.normalize();
        let mut out = Vec::new();
        for (k, a) in around.iter().enumerate() {
            let far = Self::far(k as u8, f);
            let weight = 1.0 / class_size(k as u8).sqrt();
            let shadow = f.sun_dir * (2.0 * class_size(k as u8) / f.sun_dir.dot(up).max(0.05)).min(60.0);
            for &(key, centre, r) in &a.tiles {
                let rel = centre - f.camera;
                let dist = (rel.length() - r).max(0.0);
                if dist <= far && planes.iter().all(|p| p.truncate().dot(rel).max(p.truncate().dot(rel - shadow)) + p.w >= -r) {
                    out.push(((dist + 1.0) * weight, key));
                }
            }
        }
        // what covers most of the screen first
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// `worse`: tiles in view that matter less than this one, the least first; they give way when
    /// the pool is full.
    fn insert<'a>(&self, gpu: &GpuContext, st: &mut State, key: TileKey, blocks: &[Block], worse: impl Iterator<Item = &'a TileKey>) {
        let mut tile = Tile { pages: Vec::new(), last: st.frame };
        // Tiles list their blocks row by row: halve along the longer side until a page holds them
        let (mut parts, mut done) = (vec![blocks.to_vec()], Vec::new());
        while let Some(mut part) = parts.pop() {
            if part.is_empty() {
                continue;
            }
            let (lo, hi) = part.iter().fold((DVec3::MAX, DVec3::MIN), |(a, b), x| (a.min(x.centre), b.max(x.centre)));
            if part.len() > PAGE {
                let axis = (hi - lo).to_array();
                let k = (0..3).max_by(|&a, &b| axis[a].total_cmp(&axis[b])).unwrap();
                part.sort_by(|a, b| a.centre[k].total_cmp(&b.centre[k]).then(a.seed.cmp(&b.seed)));
                parts.push(part.split_off(part.len() / 2));
                parts.push(part);
                continue;
            }
            done.push((part, lo, hi));
        }
        for w in worse {
            if done.len() <= st.free.len() {
                break;
            }
            if let Some(Some(t)) = st.tiles.get(w) {
                st.free.extend(t.pages.iter().map(|p| p.slot));
                st.tiles.remove(w);
            }
        }
        if done.len() > st.free.len() {
            // no room: asked for again once pages are given back
            if !st.full {
                eprintln!("talus: page pool full");
            }
            st.full = true;
            st.tiles.remove(&key);
            return;
        }
        for (part, lo, hi) in done {
            let slot = st.free.pop().unwrap();
            let centre = 0.5 * (lo + hi);
            let radius = part.iter().map(|b| b.centre.distance(centre) + 1.45 * b.half.length()).fold(0.0, f64::max);
            let data: Vec<GpuBlock> = part
                .iter()
                .map(|b| GpuBlock {
                    p: (b.centre - centre).as_vec3().to_array(),
                    seed: b.seed,
                    q: glam::DQuat::from_mat3(&b.axes).as_quat().to_array(),
                    half: b.half.as_vec3().to_array(),
                    kind: b.kind as u32 | (b.lith as u32) << 8 | ((b.age * 255.0) as u32) << 16 | (crate::block_shape::hash(b.seed ^ 0xa5) & 255) << 24,
                })
                .collect();
            gpu.queue.write_buffer(&self.blocks, slot as u64 * (PAGE * std::mem::size_of::<GpuBlock>()) as u64, bytemuck::cast_slice(&data));
            tile.pages.push(Page { slot, count: part.len() as u32, centre, radius });
        }
        st.tiles.insert(key, Some(tile));
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &TalusFrameInput) {
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        st.frame += 1;
        let t0 = std::time::Instant::now();
        let m = f.view_proj.transpose();
        let planes: Vec<DVec4> = [m.w_axis + m.x_axis, m.w_axis - m.x_axis, m.w_axis + m.y_axis, m.w_axis - m.y_axis]
            .iter()
            .map(|p| *p / p.truncate().length())
            .collect();
        let wanted = Self::wanted(&self.field, &mut st.around, &st.bare, f, &planes);
        let mut asked = 0;
        for w in &wanted {
            if asked < BUDGET && !st.tiles.contains_key(&w.1) {
                asked += 1;
                st.tiles.insert(w.1, None);
                ask(&self.workers, &self.field, &self.tx, w.1);
            }
        }
        let mut ready = Vec::new();
        for _ in 0..if self.deterministic { asked } else { 0 } {
            ready.extend(self.rx.recv());
        }
        ready.extend(self.rx.try_iter().take(BUDGET));
        // the order of arrival decides page numbers only, but keep even that fixed
        ready.sort_by_key(|r| r.0);
        let places: HashMap<TileKey, usize> = if ready.is_empty() { HashMap::new() } else { wanted.iter().enumerate().map(|(k, w)| (w.1, k)).collect() };
        for (key, blocks) in &ready {
            if blocks.is_empty() {
                st.tiles.remove(key);
                st.bare.insert(*key);
                continue;
            }
            if let Some(&k) = places.get(key) {
                self.insert(gpu, st, *key, blocks, wanted[k + 1..].iter().rev().map(|w| &w.1));
            } else {
                st.tiles.remove(key);
            }
        }
        if ready.iter().any(|r| r.1.is_empty()) {
            if st.bare.len() > 1_000_000 {
                st.bare.clear();
            }
            for a in &mut st.around {
                a.tiles.retain(|t| !st.bare.contains(&t.0));
            }
        }
        // give back what has been out of view for a while, at once when the pool runs low
        let patience = if st.free.len() < PAGES / 8 { 2 } else { 600 };
        let (now, free) = (st.frame, &mut st.free);
        for w in &wanted {
            if let Some(Some(t)) = st.tiles.get_mut(&w.1) {
                t.last = now;
            }
        }
        st.tiles.retain(|_, t| match t {
            Some(t) if now > t.last + patience => {
                free.extend(t.pages.iter().map(|p| p.slot));
                false
            }
            _ => true,
        });
        self.field.trim();

        // draws: one per page, the mesh by the size of the class's blocks at the tile's near edge
        let span = Self::span(f.height_m);
        let sun_clip = self.sun_projection(f.camera, f.sun_dir, f.height_m);
        st.draws.clear();
        st.sun_draws.clear();
        let mut used = 0;
        for (k, p) in st.tiles.iter().flat_map(|(k, t)| t.iter().flat_map(move |t| t.pages.iter().map(move |p| (k, p)))) {
            let rel = p.centre - f.camera;
            let near = (rel.length() - p.radius).max(0.2);
            let size = class_size(k.0);
            let px = 1.4 * size / (near * f.px_angle);
            let lod = if px > 240.0 { 0 } else if px > 45.0 { 1 } else if px > 14.0 { 2 } else { 3 };
            let seen = near * f.px_angle * px_gone(k.0) < 2.0 * size && planes.iter().all(|q| q.truncate().dot(rel) + q.w >= -p.radius);
            let uv = sun_clip * rel.extend(1.0);
            let shades = uv.x.abs().max(uv.y.abs()) < 1.0 + 2.0 * p.radius / span && size > 1.2 * span / SHADOW_N as f64;
            if seen || shades {
                st.offsets[p.slot as usize] = rel.as_vec3().extend(0.0).to_array();
                used = used.max(p.slot as usize + 1);
            }
            let first = p.slot * PAGE as u32;
            if seen {
                st.draws.push(Draw { lod, first, count: p.count });
            }
            if shades {
                st.sun_draws.push(Draw { lod: lod.max(2), first, count: p.count });
            }
        }
        gpu.queue.write_buffer(&self.pages, 0, bytemuck::cast_slice(&st.offsets[..used.max(1)]));
        let up = f.camera.normalize().as_vec3().extend(f.px_angle as f32).to_array();
        let sun = f.sun_dir.as_vec3().extend(f.sun_intensity).to_array();
        let mut u = TalusFrame { vp: f.view_proj.as_mat4().to_cols_array_2d(), sun, sky: f.sky, up };
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&u));
        u.vp = sun_clip.as_mat4().to_cols_array_2d();
        gpu.queue.write_buffer(&self.sun_frame, 0, bytemuck::bytes_of(&u));
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        st.cpu_ms = (st.cpu_ms.0 + ms, st.cpu_ms.1.max(ms), st.cpu_ms.2 + 1);
        if std::env::var_os("STW_TALUS_LOG").is_some() && (st.frame.is_power_of_two() || st.frame.is_multiple_of(100)) {
            let n: u32 = st.draws.iter().map(|d| d.count).sum();
            let tris: u64 = st.draws.iter().map(|d| d.count as u64 * LOD_TRIS[d.lod] as u64).sum();
            let mut per = [0u32; LAYERS];
            for (k, t) in &st.tiles {
                per[k.0 as usize] += t.as_ref().map_or(0, |t| t.pages.iter().map(|p| p.count).sum());
            }
            eprintln!("talus: frame {} wanted {} asked {asked} tiles {} free {} blocks {n} tris {:.2} M draws {} sun {} per layer {per:?} cpu mean {:.2} max {:.2} ms{}", st.frame, wanted.len(), st.tiles.len(), st.free.len(), tris as f64 / 1e6, st.draws.len(), st.sun_draws.len(), st.cpu_ms.0 / st.cpu_ms.2 as f64, st.cpu_ms.1, if st.full { " POOL FULL" } else { "" });
            st.cpu_ms = (0.0, 0.0, 0);
        }
    }
}

struct TalusPass {
    shared: Rc<Shared>,
    sun: bool,
}

impl Pass for TalusPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { TALUS_SUN_PASS } else { TALUS_PASS },
            kind: PassKind::Raster(if self.sun {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: TALUS_SUN, clear: Some(0.0) }) }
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
            max_dispatches: PAGES as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        let st = s.state.borrow();
        let mut r = ctx.raster();
        r.set_pipeline(if self.sun { &s.sun_pipe } else { &s.pipe });
        r.set_bind_group(0, if self.sun { &s.sun_bind } else { &s.bind }, &[]);
        for d in if self.sun { &st.sun_draws } else { &st.draws } {
            let base = 3 * LOD_TRIS[..d.lod].iter().sum::<usize>() as u32;
            r.draw(base..base + 3 * LOD_TRIS[d.lod] as u32, d.first..d.first + d.count);
        }
    }
}

const _: () = assert!(std::mem::size_of::<GpuBlock>() == 48 && std::mem::size_of::<Vec3>() == 12);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talus::storey;

    const PX: f64 = 0.0008;

    fn frame(camera: DVec3, height_m: f64, px_angle: f64) -> TalusFrameInput {
        TalusFrameInput { camera, view_proj: DMat4::IDENTITY, px_angle, height_m, sun_dir: DVec3::X, sun_intensity: 1.0, sky: [1.0; 4] }
    }

    /// Finest-lattice address `m` metres from the middle of a face.
    fn at(m: f64) -> u64 {
        ((1u64 << 31) as f64 + m / 0.00246) as u64
    }

    fn above(i: u64, j: u64, h: f64) -> DVec3 {
        let (lat, lon) = geodetic_from_normal(finest_to_normal(1, i, j));
        geodetic_to_ecef(lat, lon, h)
    }

    /// Tiles being settled do not hold up the frame: other parallel work goes on meanwhile.
    #[test]
    fn settling_does_not_block_the_frame() {
        use rayon::prelude::*;
        let slow: GroundFn = Arc::new(|face, i, j, _| {
            if (i >> 11) & 63 == 0 && (j >> 11) & 63 == 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            (2800.0, finest_to_normal(face, i, j))
        });
        let s = Arc::new(Talus::new(slow, Arc::new(|_, _, _| (1.0, 2))));
        let (pool, (tx, rx)) = (workers(), mpsc::channel());
        let n = 6 * rayon::current_num_threads() as u32;
        let c = (at(0.0) >> (32 - tile_level(8))) as u32;
        let t0 = std::time::Instant::now();
        for k in 0..n {
            ask(&pool, &s, &tx, (8, 1, c + 4 * k, c));
        }
        let x: u64 = (0..64u64).into_par_iter().map(|k| k * k).sum();
        let waited = t0.elapsed().as_secs_f64();
        for _ in 0..n {
            rx.recv().unwrap();
        }
        let all = t0.elapsed().as_secs_f64();
        assert!(x > 0 && waited < 0.25 * all, "a frame's parallel loop waited {:.0} ms of the {:.0} ms the tiles took", 1e3 * waited, 1e3 * all);
    }

    /// A camera that stands still and zooms in sees stones as far as one that arrives zoomed in.
    #[test]
    fn zooming_in_lists_the_tiles_further_out() {
        let field = Talus::new(Arc::new(|face, i, j, _| (2800.0, finest_to_normal(face, i, j))), Arc::new(|_, _, _| (1.0, 2)));
        let eye = above(at(0.0), at(0.0), 2802.0);
        let bare = HashSet::new();
        let mut kept = Vec::new();
        let wide = TalusGpu::wanted(&field, &mut kept, &bare, &frame(eye, 2.0, PX), &[]).len();
        let tele = frame(eye, 2.0, 0.25 * PX);
        let (a, b) = (TalusGpu::wanted(&field, &mut kept, &bare, &tele, &[]).len(), TalusGpu::wanted(&field, &mut Vec::new(), &bare, &tele, &[]).len());
        assert!(a == b, "wide {wide} tiles; zoomed in {a}, a fresh start there {b}");
    }

    /// Stones on a plateau 14 m away are there although the ground right below lies 300 m down.
    #[test]
    fn stones_stay_when_the_camera_passes_a_cliff_edge() {
        let o = at(0.0);
        let field = Talus::new(Arc::new(move |face, i, j, _| (if i < o { 2790.0 } else { 2500.0 }, finest_to_normal(face, i, j))), Arc::new(|_, _, _| (1.0, 2)));
        let count = |m: f64, height: f64| {
            let f = frame(above(at(m), at(0.0), 2800.0), height, PX);
            let w = TalusGpu::wanted(&field, &mut Vec::new(), &HashSet::new(), &f, &[]);
            w.iter().filter(|w| storey(w.1.0) == (0, 3)).count()
        };
        let (before, after) = (count(-3.0, 10.0), count(3.0, 300.0));
        assert!(after as f64 > 0.8 * before as f64, "tiles of 14 to 29 cm stones in reach: {before} before the edge, {after} past it");
    }
}
