//! `terrain_micro.talus`: draws the blocks of [`crate::talus`] into terrain's colour, normal and
//! depth before the terrain depth is copied, and once more from the sun into
//! `terrain_micro.talus_sun` for the shadows they cast on the ground and on each other.
//!
//! Tiles of every size class within the distance where that class still covers a few pixels are
//! settled on worker threads as they come into view. Live runs show them when ready; headless
//! runs wait for the tiles they asked for, so a frame does not depend on timing.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, Vec3};
use stw_planet_shape::{cell_metrics, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::block_shape::{ARCHETYPES, LOD_TRIS, meshes};
use crate::talus::{Block, CLASSES, GroundFn, LAYERS, RockFn, Talus, TileKey, class_size, size_class, storey, tile_level};

pub const TALUS_PASS: &str = "terrain_micro.talus";
pub const TALUS_SUN_PASS: &str = "terrain_micro.talus_sun";
pub const TALUS_PICK_PASS: &str = "terrain_micro.talus_pick";
/// Orders the picking before the two draws.
const PICKED: ResourceId = ResourceId::Shared("terrain_micro.talus_picked");
pub const TALUS_SUN: ResourceId = ResourceId::Shared("terrain_micro.talus_sun");
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/talus.spv"));

/// Blocks per draw page, and pages in the pool.
const PAGE: usize = 64;
const PAGES: usize = 20_480;
/// One indirect draw per archetype and mesh level (`BUCKETS` in talus.slang).
const BUCKETS: usize = ARCHETYPES * LOD_TRIS.len();
const SHADOW_N: u32 = 2048;
/// Blocks are gone below this many pixels across (`px_gone` in talus.slang). Those from 0.6 m
/// stay longer: they make the texture of a talus slope seen from across a valley.
fn px_gone(layer: u8) -> f64 {
    if size_class(layer) >= 5 { 1.3 } else { 2.5 }
}
const FAR_M: f64 = 3500.0;
/// New tiles requested per frame.
const BUDGET: usize = 96;

/// 24 bytes (`TalusBlock` in talus.slang).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuBlock {
    /// Centre from the page's, in 1/32767 of the page's `reach`.
    p: [i16; 3],
    /// Half axes (m), 16-bit floats.
    half: [u16; 3],
    q: [i16; 4],
    kind: u32,
}

/// 16-bit float of a size between 0.1 mm and 60 km.
fn half_float(v: f64) -> u16 {
    ((((v as f32).to_bits() + 0x1000) >> 13) - (112 << 10)) as u16
}

/// The power of two, 2^(e - 7) m, that holds every centre of a page.
fn reach(blocks: &[Block], centre: DVec3) -> u32 {
    let most = blocks.iter().map(|b| (b.centre - centre).abs().max_element()).fold(0.0, f64::max);
    (most.log2().ceil() + 7.0).clamp(0.0, 15.0) as u32
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TalusFrame {
    vp: [[f32; 4]; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
    opt: [u32; 4], // x: 1 for the sun map
}

/// A mesh vertex and the bucket it belongs to.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    v: crate::block_shape::Vertex,
    bucket: u32,
}

/// Up to `PAGE` neighbouring blocks: the unit of culling and of mesh detail.
struct Page {
    slot: u32,
    count: u32,
    reach: u32,
    centre: DVec3,
    radius: f64,
}

struct Tile {
    pages: Vec<Page>,
    last: u64,
}

/// A page as its worker made it.
struct NewPage {
    centre: DVec3,
    radius: f64,
    reach: u32,
    blocks: Vec<GpuBlock>,
}

/// Hash of the small integer keys used here.
#[derive(Default)]
struct KeyHash(u64);
impl Hasher for KeyHash {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u32(b as u32));
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u32(v as u32);
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
type Keyed = BuildHasherDefault<KeyHash>;

const NO_LAYER: u8 = u8::MAX;
/// The layers of a class, one per storey that has it.
fn layers_of(class: u8) -> [u8; 3] {
    let mut out = [NO_LAYER; 3];
    for l in 0..LAYERS as u8 {
        let (s, c) = storey(l);
        if c == class {
            out[s as usize] = l;
        }
    }
    out
}

/// A tile's place, shared by the storeys of its class.
struct Listed {
    cell: (u8, u32, u32), // face, i, j
    layers: [u8; 3],
    centre: DVec3, // on the ground
    radius: f64,
}

impl Listed {
    /// Takes out the layers known to hold no block here; false when none is left.
    fn drop_bare(&mut self, bare: &HashSet<TileKey, Keyed>) -> bool {
        for l in &mut self.layers {
            if *l != NO_LAYER && bare.contains(&(*l, self.cell.0, self.cell.1, self.cell.2)) {
                *l = NO_LAYER;
            }
        }
        self.layers != [NO_LAYER; 3]
    }
}

/// The tiles of one class around where the camera was when they were listed.
struct Around {
    at: DVec3,
    tiles: Vec<Listed>,
}

struct State {
    tiles: HashMap<TileKey, Option<Tile>, Keyed>, // None: asked for
    free: Vec<u32>,
    frame: u64,
    refs: Vec<[u32; 4]>, // this frame's pages (`pages` in talus.slang)
    wanted: Vec<(f64, TileKey)>, // what the last scan had in view, a smaller number matters more
    missing: Vec<(f64, TileKey)>,
    full: bool,
    around: Vec<Around>, // per class
    listing: [bool; CLASSES], // a worker is making a new list
    bare: HashSet<TileKey, Keyed>, // tiles known to hold no block: not listed again
    cpu_ms: (f64, f64, u32), // sum, longest, frames
    built: u64,
}

/// Buffers and bind groups of one view: the camera's or the sun's.
struct Side {
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    pick: Vec<(wgpu::ComputePipeline, wgpu::BindGroup)>, // count, layout, fill
    args: wgpu::Buffer,
    frame: wgpu::Buffer,
}

struct Shared {
    sides: [Side; 2],
    indices: wgpu::Buffer,
    buckets: wgpu::Buffer, // the number of draws
    state: RefCell<State>,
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
    blocks: wgpu::Buffer,
    pages: wgpu::Buffer,
    tx: mpsc::Sender<(TileKey, Vec<NewPage>)>,
    rx: mpsc::Receiver<(TileKey, Vec<NewPage>)>,
    list_tx: mpsc::Sender<(usize, Around)>,
    list_rx: mpsc::Receiver<(usize, Around)>,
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
                // the blocks are closed solids
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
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
        let m = meshes();
        let owner: Vec<u32> = m.ranges.iter().zip(0u32..).flat_map(|(r, b)| std::iter::repeat_n(b, r[0] as usize)).collect();
        let mut verts: Vec<_> = m.verts.iter().map(|&v| GpuVertex { v, bucket: 0 }).collect();
        for (&v, b) in m.indices.iter().zip(owner) {
            verts[v as usize].bucket = b;
        }
        let filled = |label: &str, data: &[u8], usage: B| {
            let b = buffer(gpu, label, data.len() as u64, usage);
            gpu.queue.write_buffer(&b, 0, data);
            b
        };
        let vbuf = filled("terrain_micro.talus_verts", bytemuck::cast_slice(&verts), B::STORAGE);
        let indices = filled("terrain_micro.talus_indices", bytemuck::cast_slice(&m.indices), B::INDEX);
        let ranges = filled("terrain_micro.talus_ranges", bytemuck::cast_slice(&m.ranges), B::STORAGE);
        let buckets = filled("terrain_micro.talus_buckets", bytemuck::bytes_of(&(BUCKETS as u32)), B::INDIRECT);
        let blocks = buffer(gpu, "terrain_micro.talus_blocks", (PAGES * PAGE * std::mem::size_of::<GpuBlock>()) as u64, B::STORAGE);
        let pages = buffer(gpu, "terrain_micro.talus_pages", (PAGES * 16) as u64, B::STORAGE);
        let mut side = |sun: bool| {
            let frame = buffer(gpu, "terrain_micro.talus_frame", std::mem::size_of::<TalusFrame>() as u64, B::UNIFORM);
            let picked = buffer(gpu, PICKED.name(), (PAGES * PAGE * 4) as u64, B::STORAGE);
            let starts = buffer(gpu, "terrain_micro.talus_starts", (BUCKETS * 4) as u64, B::STORAGE);
            let args = buffer(gpu, "terrain_micro.talus_args", (BUCKETS * 20) as u64, B::STORAGE | B::INDIRECT);
            let tally = buffer(gpu, "terrain_micro.talus_tally", (BUCKETS * 8) as u64, B::STORAGE);
            let bind = |layout: wgpu::BindGroupLayout, list: &[(u32, &wgpu::Buffer)]| {
                let entries: Vec<_> = list.iter().map(|&(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }).collect();
                d.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(TALUS_PASS), layout: &layout, entries: &entries })
            };
            let pipe = make(sun);
            let group = bind(pipe.get_bind_group_layout(0), &[(0, &frame), (1, &blocks), (2, &vbuf), (3, &pages), (4, &picked), (5, &starts)]);
            let test = [(0, &frame), (1, &blocks), (3, &pages), (9, &tally)];
            let pick = [
                ("cs_count", test.to_vec()),
                ("cs_layout", vec![(7, &starts), (8, &args), (9, &tally), (10, &ranges)]),
                ("cs_fill", [&test[..], &[(6, &picked), (7, &starts)]].concat()),
            ]
            .map(|(entry, list)| {
                let p = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
                let g = bind(p.get_bind_group_layout(0), &list);
                (p, g)
            });
            if !sun {
                graph.import_buffer(PICKED, picked);
            }
            Side { pipe, bind: group, pick: pick.into(), args, frame }
        };
        let sides = [side(false), side(true)];
        graph.import_texture(TALUS_SUN, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(TALUS_SUN.name()),
            size: wgpu::Extent3d { width: SHADOW_N, height: SHADOW_N, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        let state = State { tiles: HashMap::default(), free: (0..PAGES as u32).rev().collect(), frame: 0, refs: Vec::new(), wanted: Vec::new(), missing: Vec::new(), full: false, around: (0..CLASSES).map(|_| Around { at: DVec3::ZERO, tiles: Vec::new() }).collect(), listing: [false; CLASSES], bare: HashSet::default(), cpu_ms: (0.0, 0.0, 0), built: 0 };
        let shared = Rc::new(Shared { sides, indices, buckets, state: RefCell::new(state) });
        graph.add_pass(Box::new(PickPass(shared.clone())));
        graph.add_pass(Box::new(TalusPass { shared: shared.clone(), sun: false }));
        graph.add_pass(Box::new(TalusPass { shared: shared.clone(), sun: true }));
        let (tx, rx) = mpsc::channel();
        let (list_tx, list_rx) = mpsc::channel();
        TalusGpu { shared, field: Arc::new(Talus::new(ground, rock)), blocks, pages, tx, rx, list_tx, list_rx, deterministic: true }
    }

    pub fn field(&self) -> &Talus {
        &self.field
    }

    /// The tiles that hold pages now, and how many have been built or fetched so far (talus-bench).
    pub fn resident(&self) -> Vec<TileKey> {
        self.shared.state.borrow().tiles.iter().filter(|t| t.1.is_some()).map(|t| *t.0).collect()
    }
    pub fn tiles_built(&self) -> u64 {
        self.shared.state.borrow().built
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

    /// Distance at which a class's largest blocks are `px_gone` pixels.
    fn far(class: u8, f: &TalusFrameInput) -> f64 {
        (2.0 * class_size(class) / (px_gone(class) * f.px_angle)).min(FAR_M)
    }

    /// How far the camera may move before a class's list is made again, as a share of `far`.
    const SLACK: f64 = 0.06;

    /// All storeys of a class share their tiles' places. `bare` tiles are taken out by the caller.
    fn list(ground: &GroundFn, class: u8, camera: DVec3, height_m: f64, far: f64) -> Around {
        let up = DVec3::new(camera.x, camera.y, camera.z * 1.006_739_50).normalize();
        let (lat, lon) = geodetic_from_normal(up);
        let alt = (camera - geodetic_to_ecef(lat, lon, 0.0)).dot(up);
        let mut out = Around { at: camera, tiles: Vec::new() };
        let far = far * (1.0 + Self::SLACK);
        if height_m > far {
            return out;
        }
        let layers = layers_of(class);
        let level = tile_level(class); // the ground storey's layers are the classes
        let (c, _) = normal_to_key(up, level as u8);
        let (ds, dt, _) = cell_metrics(c);
        let (ri, rj) = ((far / ds).ceil() as i64 + 1, (far / dt).ceil() as i64 + 1);
        let step = 1u64 << (32 - level);
        let max = 1i64 << level;
        // the tile's own size, with relief of at most about 60 deg of slope across it
        let r = 0.75 * ds.max(dt) + 3.0 * class_size(class);
        for a in -ri..=ri {
            for b in -rj..=rj {
                let (i, j) = (c.i as i64 + a, c.j as i64 + b);
                if i < 0 || j < 0 || i >= max || j >= max {
                    continue;
                }
                let (u, v) = (i as u64 * step + step / 2, j as u64 * step + step / 2);
                let (la, lo) = geodetic_from_normal(finest_to_normal(c.face, u, v));
                if (geodetic_to_ecef(la, lo, alt) - camera).length() - r > far {
                    continue;
                }
                let (h, _) = ground(c.face, u, v, level.clamp(14, 23) as u8);
                let centre = geodetic_to_ecef(la, lo, h);
                if centre.distance(camera) - 1.6 * r <= far {
                    out.tiles.push(Listed { cell: (c.face, i as u32, j as u32), layers, centre, radius: 1.6 * r });
                }
            }
        }
        out
    }

    /// Keeps the lists near the camera. Live runs make them on a worker: the slack covers the
    /// frames it takes, and tiles at the rim are at their vanishing size.
    fn relist(&self, st: &mut State, f: &TalusFrameInput) {
        use rayon::prelude::*;
        let due = |a: &Around, class: usize, share: f64| a.at.distance(f.camera) > share * Self::SLACK * Self::far(class as u8, f);
        let ground = self.field.ground();
        let mut fresh = Vec::new();
        if self.deterministic {
            let old: Vec<usize> = (0..CLASSES).filter(|&k| due(&st.around[k], k, 1.0)).collect();
            fresh = old.into_par_iter().map(|k| (k, Self::list(ground, k as u8, f.camera, f.height_m, Self::far(k as u8, f)))).collect();
        } else {
            for k in 0..CLASSES {
                if !st.listing[k] && due(&st.around[k], k, 0.5) {
                    st.listing[k] = true;
                    let (ground, tx, camera, height, far) = (ground.clone(), self.list_tx.clone(), f.camera, f.height_m, Self::far(k as u8, f));
                    rayon::spawn(move || {
                        let _ = tx.send((k, Self::list(&ground, k as u8, camera, height, far)));
                    });
                }
            }
            for (k, a) in self.list_rx.try_iter() {
                st.listing[k] = false;
                fresh.push((k, a));
            }
        }
        for (k, mut a) in fresh {
            a.tiles.retain_mut(|t| t.drop_bare(&st.bare));
            st.around[k] = a;
        }
    }

    /// Goes once over the listed tiles in view, or whose blocks can throw a shadow into it:
    /// their pages for the GPU, and the tiles still to be built.
    fn scan(&self, st: &mut State, f: &TalusFrameInput, planes: &[DVec4], sun_clip: &DMat4) {
        let up = f.camera.normalize();
        let span = Self::span(f.height_m);
        st.refs.clear();
        st.wanted.clear();
        st.missing.clear();
        for (class, a) in st.around.iter().enumerate() {
            let size = class_size(class as u8);
            let far = Self::far(class as u8, f);
            let weight = 1.0 / size.sqrt();
            let shadow = f.sun_dir * (2.0 * size / f.sun_dir.dot(up).max(0.05)).min(60.0);
            let casts = size > 1.2 * span / SHADOW_N as f64;
            let near_gone = f.px_angle * px_gone(class as u8) / (2.0 * size);
            for t in &a.tiles {
                let rel = t.centre - f.camera;
                let dist = (rel.length() - t.radius).max(0.0);
                if dist > far || !planes.iter().all(|p| p.truncate().dot(rel).max(p.truncate().dot(rel - shadow)) + p.w >= -t.radius) {
                    continue;
                }
                for layer in t.layers.into_iter().filter(|&l| l != NO_LAYER) {
                    let key = (layer, t.cell.0, t.cell.1, t.cell.2);
                    let w = ((dist + 1.0) * weight, key);
                    st.wanted.push(w);
                    let tile = match st.tiles.get_mut(&key) {
                        Some(Some(tile)) => tile,
                        Some(None) => continue, // on its way
                        None => {
                            st.missing.push(w);
                            continue;
                        }
                    };
                    tile.last = st.frame;
                    for p in &tile.pages {
                        let rel = p.centre - f.camera;
                        let near = (rel.length() - p.radius).max(0.2);
                        let seen = near * near_gone < 1.0 && planes.iter().all(|q| q.truncate().dot(rel) + q.w >= -p.radius);
                        let shades = casts && {
                            let uv = sun_clip * rel.extend(1.0);
                            uv.x.abs().max(uv.y.abs()) < 1.0 + 2.0 * p.radius / span
                        };
                        if seen || shades {
                            // the mesh for the class's blocks at the page's near edge
                            let px = 1.4 * size / (near * f.px_angle);
                            let lod: u32 = if px > 240.0 { 0 } else if px > 45.0 { 1 } else if px > 14.0 { 2 } else { 3 };
                            let r = rel.as_vec3();
                            st.refs.push([r.x.to_bits(), r.y.to_bits(), r.z.to_bits(), p.slot | p.count << 15 | lod << 22 | (seen as u32) << 24 | (shades as u32) << 25 | p.reach << 26]);
                        }
                    }
                }
            }
        }
    }

    /// Cuts a tile's blocks into pages. Tiles list them row by row: halve along the longer side
    /// until a page holds them. Runs on the worker that built the tile.
    fn paginate(blocks: &[Block]) -> Vec<NewPage> {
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
            let centre = 0.5 * (lo + hi);
            let radius = part.iter().map(|b| b.centre.distance(centre) + 1.45 * b.half.length()).fold(0.0, f64::max);
            let reach = reach(&part, centre);
            let scale = 32767.0 / 2f64.powi(reach as i32 - 7);
            let blocks = part
                .iter()
                .map(|b| GpuBlock {
                    p: ((b.centre - centre) * scale).round().to_array().map(|v| v as i16),
                    q: (glam::DQuat::from_mat3(&b.axes).normalize() * 32767.0).to_array().map(|v| v.round() as i16),
                    half: b.half.to_array().map(half_float),
                    kind: b.kind as u32 | (b.lith as u32) << 8 | ((b.age * 255.0) as u32) << 16 | (crate::block_shape::hash(b.seed ^ 0xa5) & 255) << 24,
                })
                .collect();
            done.push(NewPage { centre, radius, reach, blocks });
        }
        done
    }

    /// Asks workers for the most important missing tiles.
    fn ask(&self, st: &mut State) -> usize {
        let n = st.missing.len().min(BUDGET);
        if n == 0 {
            return 0;
        }
        if st.missing.len() > n {
            st.missing.select_nth_unstable_by(n - 1, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        }
        for &(_, key) in &st.missing[..n] {
            st.tiles.insert(key, None);
            let (field, tx) = (self.field.clone(), self.tx.clone());
            rayon::spawn(move || {
                let _ = tx.send((key, Self::paginate(&field.tile(key))));
            });
        }
        n
    }

    /// Takes in finished tiles. In a full pool the tiles that matter least in the last scan give
    /// way to one that matters more; a tile without room is asked for again later.
    fn take(&self, gpu: &GpuContext, st: &mut State, mut ready: Vec<(TileKey, Vec<NewPage>)>) {
        // the order of arrival decides page numbers only, but keep even that fixed
        ready.sort_by_key(|r| r.0);
        st.built += ready.len() as u64;
        let mut worst: Option<Vec<(f64, TileKey)>> = None; // the last scan, least important last
        let mut emptied = false;
        for (key, pages) in ready {
            if pages.is_empty() {
                st.tiles.remove(&key);
                st.bare.insert(key);
                emptied = true;
                continue;
            }
            if pages.len() > st.free.len() {
                let worst = worst.get_or_insert_with(|| {
                    let mut v = st.wanted.clone();
                    v.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                    v
                });
                let mine = worst.iter().find(|w| w.1 == key).map_or(f64::MAX, |w| w.0);
                while pages.len() > st.free.len() && worst.last().is_some_and(|w| w.0 > mine) {
                    let (_, k) = worst.pop().unwrap();
                    if let Some(Some(t)) = st.tiles.get(&k) {
                        st.free.extend(t.pages.iter().map(|p| p.slot));
                        st.tiles.remove(&k);
                    }
                }
            }
            if pages.len() > st.free.len() {
                if !st.full {
                    eprintln!("talus: page pool full");
                }
                st.full = true;
                st.tiles.remove(&key);
                continue;
            }
            let pages = pages
                .into_iter()
                .map(|p| {
                    let slot = st.free.pop().unwrap();
                    gpu.queue.write_buffer(&self.blocks, slot as u64 * (PAGE * std::mem::size_of::<GpuBlock>()) as u64, bytemuck::cast_slice(&p.blocks));
                    Page { slot, count: p.blocks.len() as u32, reach: p.reach, centre: p.centre, radius: p.radius }
                })
                .collect();
            st.tiles.insert(key, Some(Tile { pages, last: st.frame }));
        }
        if emptied {
            if st.bare.len() > 1_000_000 {
                st.bare.clear();
            }
            let bare = &st.bare;
            for a in &mut st.around {
                a.tiles.retain_mut(|t| t.drop_bare(bare));
            }
        }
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
        let sun_clip = self.sun_projection(f.camera, f.sun_dir, f.height_m);
        // tiles that arrived, before their pages are listed for this frame
        let ready: Vec<_> = self.rx.try_iter().take(BUDGET).collect();
        if !ready.is_empty() {
            self.take(gpu, st, ready);
        }
        self.relist(st, f);
        self.scan(st, f, &planes, &sun_clip);
        let asked = self.ask(st);
        if self.deterministic && asked > 0 {
            let ready = (0..asked).filter_map(|_| self.rx.recv().ok()).collect();
            self.take(gpu, st, ready);
            self.scan(st, f, &planes, &sun_clip);
        }
        // give back what has been out of view for a while, at once when the pool runs low
        let low = st.free.len() < PAGES / 8;
        if low || st.frame.is_multiple_of(64) {
            let (now, free, patience) = (st.frame, &mut st.free, if low { 2 } else { 600 });
            st.tiles.retain(|_, t| match t {
                Some(t) if now > t.last + patience => {
                    free.extend(t.pages.iter().map(|p| p.slot));
                    false
                }
                _ => true,
            });
        }
        self.field.trim();

        gpu.queue.write_buffer(&self.pages, 0, bytemuck::cast_slice(&st.refs));
        let up = f.camera.normalize().as_vec3().extend(f.px_angle as f32).to_array();
        let sun = f.sun_dir.as_vec3().extend(f.sun_intensity).to_array();
        let mut u = TalusFrame { vp: f.view_proj.as_mat4().to_cols_array_2d(), sun, sky: f.sky, up, opt: [0; 4] };
        gpu.queue.write_buffer(&self.shared.sides[0].frame, 0, bytemuck::bytes_of(&u));
        u.vp = sun_clip.as_mat4().to_cols_array_2d();
        u.opt[0] = 1;
        gpu.queue.write_buffer(&self.shared.sides[1].frame, 0, bytemuck::bytes_of(&u));
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        st.cpu_ms = (st.cpu_ms.0 + ms, st.cpu_ms.1.max(ms), st.cpu_ms.2 + 1);
        if std::env::var_os("STW_TALUS_LOG").is_some() && (st.frame.is_power_of_two() || st.frame.is_multiple_of(100)) {
            let n: u32 = st.refs.iter().filter(|r| r[3] >> 24 & 1 == 1).map(|r| r[3] >> 15 & 127).sum();
            let mut per = [0u32; LAYERS];
            for (k, t) in &st.tiles {
                per[k.0 as usize] += t.as_ref().map_or(0, |t| t.pages.iter().map(|p| p.count).sum());
            }
            eprintln!("talus: frame {} wanted {} asked {asked} tiles {} free {} blocks in pages in view {n} pages {} per layer {per:?} cpu mean {:.2} max {:.2} ms{}", st.frame, st.wanted.len(), st.tiles.len(), st.free.len(), st.refs.len(), st.cpu_ms.0 / st.cpu_ms.2 as f64, st.cpu_ms.1, if st.full { " POOL FULL" } else { "" });
            st.cpu_ms = (0.0, 0.0, 0);
        }
    }
}

/// Sorts the blocks that can show into the buckets of the two draws.
struct PickPass(Rc<Shared>);

impl Pass for PickPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: TALUS_PICK_PASS, kind: PassKind::Compute, reads: &[], writes: &[PICKED], max_dispatches: 6 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.0.state.borrow().refs.len() as u32;
        let mut c = ctx.compute();
        for s in &self.0.sides {
            for (k, (pipe, bind)) in s.pick.iter().enumerate() {
                c.set_pipeline(pipe);
                c.set_bind_group(0, bind, &[]);
                c.dispatch_workgroups(if k == 1 { 1 } else { n }, 1, 1);
            }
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
            reads: &[PICKED],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared.sides[self.sun as usize];
        let mut r = ctx.raster();
        r.set_pipeline(&s.pipe);
        r.set_bind_group(0, &s.bind, &[]);
        r.set_index_buffer(self.shared.indices.slice(..), wgpu::IndexFormat::Uint32);
        r.multi_draw_indexed_indirect_count(&s.args, 0, &self.shared.buckets, 0, BUCKETS as u32);
    }
}

const _: () = assert!(BUCKETS == 320 && PAGES < 1 << 15 && std::mem::size_of::<GpuBlock>() == 24 && std::mem::size_of::<GpuVertex>() == 36 && std::mem::size_of::<Vec3>() == 12);
