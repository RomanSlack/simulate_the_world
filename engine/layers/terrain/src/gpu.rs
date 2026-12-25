//! GPU side: page pool, cluster vertex pool, the generation pass and a forward debug
//! draw pass, both registered in render-core's frame graph.
//!
//! - `terrain.generate` (compute, 1 dispatch): new clusters' 81 vertices, 12 bytes each
//!   (height, normal, and the parent level's height and normal for the morph).
//! - `terrain.draw_forward` (raster, 1 indexed instanced draw): all selected clusters,
//!   positions from `rel_offset`, heights and normals morphed toward the parent level's
//!   (CDLOD-style, terrain-0004, [`crate::morph`]), Lambert sun plus sky light and haze. This is a stand-in
//!   until materials and the visibility-buffer resolve exist; it writes its own colour and
//!   depth targets (`terrain.color`, `terrain.depth`).
//!
//! Residency: pages and cluster slots are cached on the CPU side by key with a CLOCK
//! sweep. A cluster whose page is not resident (upload budget exhausted) is generated
//! from the deepest resident ancestor page instead (counted as a fallback) and
//! regenerated when the finer page arrives; levels <= 9 are pinned, so there are no holes.

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4};
use rustc_hash::FxHashMap;
use stw_core_coords::{CameraState, view_proj_rte};
use stw_planet_shape::offset::{AnchorGpu, OffsetAnchor, face_frame};
use stw_planet_shape::{geodetic_from_normal, geoid};
use stw_procgen_core::CellKey;
use stw_render_core::{
    ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId,
};

use crate::height::{Terrain, page_finest_m};
use crate::pages::{MIN_PAGE_LEVEL, PAGE_WORDS, PageKey, PageStore, SIDE};
use crate::select::Selected;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/terrain.spv"));

pub const PAGES: ResourceId = ResourceId::Shared("terrain.pages");
pub const JOBS: ResourceId = ResourceId::Shared("terrain.jobs");
pub const GEN_PARAMS: ResourceId = ResourceId::Shared("terrain.gen_params");
pub const VERTICES: ResourceId = ResourceId::Shared("terrain.vertices");
pub const SLOTS: ResourceId = ResourceId::Shared("terrain.slots");
pub const SLOT_META: ResourceId = ResourceId::Shared("terrain.slot_meta");
pub const DRAW_ARGS: ResourceId = ResourceId::Shared("terrain.draw_args");
pub const INSTANCES: ResourceId = ResourceId::Shared("terrain.instances");
/// terrain-0026: shading cell target, pixels (`STW_TERRAIN_FINE_PX` overrides).
pub const FINE_PX: f32 = 1.0;
/// terrain-0026: per-cluster normal tiles (Rg8Unorm, `NTILE_COLS` x `NTILE_COLS` tiles of
/// `NTILE_SIDE`^2 texels), rendered after generation (`BakePass`) from the deepest of the
/// level V + 1 and V + 2 pages: normal components along the cluster's tangents. A render
/// target, not a storage texture: rg8unorm storage needs an adapter-specific feature.
pub const NTILES: ResourceId = ResourceId::Shared("terrain.ntiles");
pub const NTILE_SIDE: u32 = 33;
/// 16,384 tiles: a 4,224 px square, 35.7 MB.
pub const NTILE_COLS: u32 = 128;
pub const NO_TILE: u32 = u32::MAX;
pub const NTILE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
pub const DRAW_UNIFORMS: ResourceId = ResourceId::Shared("terrain.draw_uniforms");
pub const COLOR: ResourceId = ResourceId::Shared("terrain.color");
pub const DEPTH: ResourceId = ResourceId::Shared("terrain.depth");
/// Shading normal per pixel (terrain-0025), `Rgb10a2Unorm`: xyz = 0.5 + 0.5 x the unit
/// normal `terrain.color` was lit with (ECEF axes, the interpolated vertex normal; about
/// 0.1 deg steps), w 1; sky (0, 0, 0, 0): decode `2 xyz - 1` where w > 0.5. Consumers
/// that recover albedo from `terrain.color`, or tilt detail off the ground, use it instead
/// of a normal from depth: at level 32 (2.3 mm cells) the mesh faces are about 100 px
/// across at 2 cm and differ from the shading normal by up to about 0.1 rad.
pub const NORMAL: ResourceId = ResourceId::Shared("terrain.normal");
/// Optional metre displacement, compaction, transport and shelter (ADR 0062).
pub const SNOW_BED: ResourceId = ResourceId::Shared("terrain.snow_bed");
/// Drainage window of the slope cover (drainage.rs, ADR 0104).
pub const DRAINAGE: ResourceId = ResourceId::Shared("terrain.drainage");
/// Measured land colour (sqrt) with coverage, and the drainage texel, per pixel: from the forward pass to `terrain.slope_cover`.
const LAND: ResourceId = ResourceId::Shared("terrain.land");
const DRAIN_PX: ResourceId = ResourceId::Shared("terrain.drain_px");
const GBUF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const NORMAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgb10a2Unorm;
/// Albedo atlas (terrain-0011): every albedo page as a 68 x 68 tile, `Rgba8UnormSrgb`.
pub const ALBEDO: ResourceId = ResourceId::Shared("terrain.albedo");
pub const ALBEDO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Bytes per vertex in the pool (budget: at most 12): height f32, normal and parent-level
/// normal as octahedral 12 + 12 bits, parent-level height minus height as f16.
pub const VERTEX_BYTES: u64 = 12;
pub const VERTS_PER_CLUSTER: u32 = 81;
pub const MAX_JOBS: u32 = 1 << 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GenJob {
    pub anchor: AnchorGpu,
    pub page_base: [i32; 4],
    pub page_q: [f32; 4],
    pub lattice: [u32; 4],
    pub info: [u32; 4],
    /// Slot record written by the generation pass: (skirt depth m, h_ref, geoid N, 0).
    pub misc: [f32; 4],
    /// The level V - 1 page when the cluster's page level P equals its vertex level V
    /// (the parent level's surface for the morph), as `page_base`; slot -1 if none.
    pub cpage_base: [i32; 4],
    /// (offset - h_ref, scale, 0, 0) of that page.
    pub cpage_q: [f32; 4],
    /// Albedo (terrain-0011) at the cluster's level and one level up, for the morph: per
    /// level (atlas texel x, y of vertex (0, 0), texels per vertex step, 1 = present).
    pub alb: [[f32; 4]; 2],
    /// terrain-0026: the level V + 1 and V + 2 pages for the normal tile: (sample column,
    /// row of the cluster's corner, page slot, 0); `info[2]` is the tile (`NO_TILE`: none),
    /// `info[3]` the number of levels present (0 to 2). `fine[0][3]`: 1 + the slot the tile
    /// was taken from (the generation pass clears that slot's shading levels), 0: none.
    pub fine: [[i32; 4]; 2],
    /// Their scales, 0, 0.
    pub fine_q: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SlotInfo {
    pub anchor: AnchorGpu,
    /// (skirt depth m, h_ref, geoid N, shading levels in the normal tile (terrain-0026)).
    pub misc: [f32; 4],
    /// (step, face, V, normal tile (terrain-0026; `NO_TILE`: none)).
    pub lat: [u32; 4],
    /// `GenJob::alb`.
    pub alb: [[f32; 4]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GenParams {
    pub ls: [u32; 4],
    pub counts: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct DrawUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub face: [[f32; 4]; 18],
    pub sun: [f32; 4],
    pub sky: [f32; 4],
    pub haze: [f32; 4],
    /// (0 data colours, 1 level debug colours, 2 normals; skirt depth scale; 0; 0)
    pub tint: [f32; 4],
    /// (px per radian / target px, S0, S1, 1 = morph on)
    pub morph: [f32; 4],
    /// Selection camera minus projection camera, ECEF metres (metrics only); w: the latter's distance from the planet's centre.
    pub eye: [f32; 4],
    /// Selection camera up (ECEF radial) and stand-in clearance in metres.
    pub up: [f32; 4],
    pub bed: [[f32;4];2],
    /// Projection camera ECEF in 2^-8 m units (floor), w: 1 = slope cover on; and its fraction,
    /// w: radians per pixel (ADR 0104).
    pub cam_units: [i32; 4],
    pub cam_sub: [f32; 4],
    /// Drainage window (drainage.rs): origin (s, t) - 1/2 on its face, 2^19 / 1024, face (-1 none).
    pub drain: [f32; 4],
    pub inv_view_proj: [[f32; 4]; 4],
}

/// Lighting and output settings of a view.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Direction to the sun, ECEF.
    pub sun: DVec3,
    pub sun_intensity: f32,
    pub sky: [f32; 3],
    pub ambient: f32,
    /// Haze extinction at sea level, per metre (0 disables).
    pub haze_sigma0: f32,
    pub haze_scale_h: f32,
    pub clear: [f64; 3],
    pub debug_levels: bool,
}

/// Per-frame budgets (`None` = unlimited).
#[derive(Clone, Copy, Debug, Default)]
pub struct Budget {
    pub page_uploads: Option<u32>,
    pub generations: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct FrameStats {
    pub clusters: u32,
    pub generated: u32,
    pub page_uploads: u32,
    /// Clusters generated from an ancestor page because their page was not resident.
    pub page_fallbacks: u32,
    /// Clusters drawn from a coarser-than-wanted page (resident earlier, not yet upgraded).
    pub stale_page_draws: u32,
    /// Clusters with no vertex data this frame (generation budget): drawn as nothing.
    pub holes: u32,
    pub triangles: u64,
}

pub(crate) struct Clock<K> {
    pub(crate) keys: Vec<Option<K>>,
    pub(crate) used: Vec<u64>,
    pub(crate) pinned: Vec<bool>,
    hand: usize,
}

impl<K: Copy> Clock<K> {
    fn new(n: usize) -> Self {
        Clock { keys: vec![None; n], used: vec![0; n], pinned: vec![false; n], hand: 0 }
    }
    /// A slot not used in `frame`; returns the evicted key if any.
    pub(crate) fn take(&mut self, frame: u64) -> Option<(usize, Option<K>)> {
        let n = self.keys.len();
        for _ in 0..2 * n {
            let s = self.hand;
            self.hand = (self.hand + 1) % n;
            if self.pinned[s] || (self.keys[s].is_some() && self.used[s] >= frame) {
                continue;
            }
            if self.keys[s].is_none() || self.used[s] + 1 < frame {
                let old = self.keys[s].take();
                return Some((s, old));
            }
            // second chance
            self.used[s] = self.used[s].saturating_sub(1);
        }
        None
    }
}

pub struct TerrainGpu {
    pub width: u32,
    pub height: u32,
    pub page_slots: u32,
    pub vertex_slots: u32,
    pub(crate) pages: Clock<PageKey>,
    pub(crate) page_map: FxHashMap<PageKey, u32>,
    slots: Clock<(CellKey, u8)>,
    slot_map: FxHashMap<(CellKey, u8), u32>,
    pub(crate) frame: u64,
    pub(crate) counts: Rc<Cell<(u32, u32)>>,
    pub(crate) jobs: Vec<GenJob>,
    instances: Vec<[f32; 4]>,
    /// Page slots filled since the last drain: (slot, new key, evicted key). Read by
    /// the GPU-driven selection (page hash table and bounds tables).
    pub(crate) page_events: Vec<(u32, PageKey, Option<PageKey>)>,
    /// GPU-driven selection state (terrain-0003), if enabled.
    pub(crate) gsel: Option<Box<crate::gpu_select::GpuSelect>>,
    /// Morph toward the parent level (terrain-0004). Off draws every cluster at its
    /// own level, as before terrain-0004 (metrics only).
    pub morph: bool,
    /// Target px of the selection that chose the clusters (the morph factor depends
    /// on it); `prepare_gpu` sets it from its `SelectParams`, `prepare` uses it as is.
    pub morph_target_px: f64,
    /// Skirt depth scale: 1 normal, 0 no skirts (metrics only).
    pub skirt_scale: f32,
    /// Write normals instead of shaded colour (metrics only).
    pub show_normals: bool,
    pub bed: [[f32;4];2],
    /// Drainage window of the slope cover (ADR 0104).
    pub(crate) drainage: crate::drainage::Drainage,
    /// Page reads off the render thread (terrain-0021), GPU-driven path only.
    pub(crate) loader: Option<crate::loader::PageLoader>,
    /// Prefetch state (terrain-0021): last eye position and the page blocks warmed.
    pub(crate) prefetch: crate::gpu_select::Prefetch,
    /// terrain-0029: pages the loader delivered this frame, (slot, words), written by
    /// `flush_uploads` in one staging write plus one copy each. A `write_buffer` per page
    /// (a staging allocation each) cost 0.9 ms for 256 pages in the spin.
    pub(crate) staged: Vec<(u32, Vec<u32>)>,
    upload_buf: Option<wgpu::Buffer>,
}

fn storage(gpu: &GpuContext, label: &str, size: u64, extra: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
        mapped_at_creation: false,
    })
}

impl TerrainGpu {
    /// Creates the pools and targets, imports them into `graph` and registers the passes.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, page_slots: u32, vertex_slots: u32, clear: [f64; 3]) -> Self {
        Self::with_mode(gpu, graph, width, height, page_slots, vertex_slots, clear, false)
    }

    /// GPU-driven selection (terrain-0003): selection, residency lookups, fallback and
    /// the instance list run on the GPU; call [`TerrainGpu::prepare_gpu`] per frame
    /// instead of `select` + `prepare`.
    pub fn new_gpu_driven(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, page_slots: u32, vertex_slots: u32, clear: [f64; 3]) -> Self {
        let mut t = Self::with_mode(gpu, graph, width, height, page_slots, vertex_slots, clear, true);
        t.gsel = Some(Box::new(crate::gpu_select::GpuSelect::new(gpu, graph, page_slots, vertex_slots)));
        t
    }

    #[allow(clippy::too_many_arguments)]
    fn with_mode(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, page_slots: u32, vertex_slots: u32, clear: [f64; 3], gpu_driven: bool) -> Self {
        let d = &gpu.device;
        graph.import_buffer(PAGES, storage(gpu, "terrain.pages", page_slots as u64 * PAGE_WORDS as u64 * 4, wgpu::BufferUsages::empty()));
        graph.import_buffer(JOBS, storage(gpu, "terrain.jobs", MAX_JOBS as u64 * std::mem::size_of::<GenJob>() as u64, wgpu::BufferUsages::empty()));
        graph.import_buffer(
            VERTICES,
            storage(gpu, "terrain.vertices", vertex_slots as u64 * VERTS_PER_CLUSTER as u64 * VERTEX_BYTES, wgpu::BufferUsages::COPY_SRC),
        );
        graph.import_buffer(SLOTS, storage(gpu, "terrain.slots", vertex_slots as u64 * std::mem::size_of::<SlotInfo>() as u64, wgpu::BufferUsages::empty()));
        graph.import_buffer(SLOT_META, storage(gpu, "terrain.slot_meta", vertex_slots as u64 * 8, wgpu::BufferUsages::empty()));
        graph.import_buffer(DRAW_ARGS, storage(gpu, "terrain.draw_args", 32, wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC));
        graph.import_buffer(INSTANCES, storage(gpu, "terrain.instances", vertex_slots as u64 * 16, wgpu::BufferUsages::COPY_SRC));
        // terrain-0026: normal tiles (only GPU-driven selection assigns them)
        let nside = if gpu_driven { NTILE_COLS * NTILE_SIDE } else { NTILE_SIDE };
        graph.import_texture(
            NTILES,
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some("terrain.ntiles"),
                size: wgpu::Extent3d { width: nside, height: nside, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: NTILE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        let uniform = |label: &str, size: usize| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        graph.import_buffer(GEN_PARAMS, uniform("terrain.gen_params", std::mem::size_of::<GenParams>()));
        graph.import_buffer(DRAW_UNIFORMS, uniform("terrain.draw_uniforms", std::mem::size_of::<DrawUniforms>()));
        let tex = |label: &str, format, usage| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        graph.import_texture(SNOW_BED, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(SNOW_BED.name()),
            size: wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[], texture_binding_view_dimension: None,
        }));
        graph.import_texture(DRAINAGE, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(DRAINAGE.name()),
            size: wgpu::Extent3d { width: crate::drainage::N as u32, height: 2 * crate::drainage::N as u32, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        graph.import_texture(COLOR, tex("terrain.color", COLOR_FORMAT, rt | wgpu::TextureUsages::TEXTURE_BINDING));
        graph.import_texture(DEPTH, tex("terrain.depth", wgpu::TextureFormat::Depth32Float, rt | wgpu::TextureUsages::TEXTURE_BINDING));
        for id in [LAND, DRAIN_PX] {
            graph.import_texture(id, tex(id.name(), GBUF_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING));
        }
        graph.import_texture(NORMAL, tex("terrain.normal", NORMAL_FORMAT, rt | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC));
        // No albedo until `upload_albedo`: one empty tile (alpha 0 = the neutral stand-in).
        graph.import_texture(ALBEDO, albedo_atlas(gpu, 1));
        let counts = Rc::new(Cell::new((0, 0)));
        let module = gpu.shader_module("terrain", SPIRV);
        graph.add_pass(Box::new(GeneratePass::new(gpu, &module, counts.clone())));
        if gpu_driven {
            graph.add_pass(Box::new(BakePass::new(gpu, &module, counts.clone())));
        }
        graph.add_pass(Box::new(DrawPass::new(gpu, &module, counts.clone(), clear, gpu_driven)));
        graph.add_pass(Box::new(CoverPass::new(gpu, &module)));
        TerrainGpu {
            width,
            height,
            page_slots,
            vertex_slots,
            pages: Clock::new(page_slots as usize),
            page_map: FxHashMap::default(),
            slots: Clock::new(vertex_slots as usize),
            slot_map: FxHashMap::default(),
            frame: 1,
            counts,
            jobs: Vec::new(),
            instances: Vec::new(),
            page_events: Vec::new(),
            staged: Vec::new(),
            upload_buf: None,
            gsel: None,
            morph: true,
            morph_target_px: 4.0,
            skirt_scale: 1.0,
            show_normals: false,
            bed: [[0.;4];2],
            drainage: Default::default(),
            loader: None,
            prefetch: Default::default(),
        }
    }

    /// Puts every albedo page of `t` (terrain-0011) into the atlas the draw pass samples.
    /// Without albedo pages (or without this call) terrain keeps its neutral grey.
    pub fn upload_albedo(&mut self, gpu: &GpuContext, graph: &mut FrameGraph, t: &Terrain) {
        let Some(a) = &t.albedo else { return };
        let cols = a.atlas_cols();
        let tex = albedo_atlas(gpu, cols);
        for (tile, key) in a.tiles() {
            let bytes = a.rgba8_srgb(key).expect("albedo page");
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: (tile % cols) * SIDE, y: (tile / cols) * SIDE, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIDE * 4), rows_per_image: Some(SIDE) },
                wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 },
            );
        }
        graph.import_texture(ALBEDO, tex);
    }

    // GPU stamps trail the CPU frame. Dropping a still-visible ancestor page
    // can flatten its entire subtree while the loader fetches it again.
    fn allocate_page_slot(&mut self) -> Option<(usize, Option<PageKey>)> {
        let lag = if self.gsel.is_some() { crate::gpu_select::page_feedback_lag(self.page_slots) } else { 0 };
        self.pages.take(self.frame.saturating_sub(lag))
    }

    pub(crate) fn upload_page(&mut self, gpu: &GpuContext, graph: &FrameGraph, store: &PageStore, key: PageKey, pin: bool) -> Option<u32> {
        let words = store.get(key)?.words();
        self.upload_words(gpu, graph, key, &words, pin)
    }

    /// Puts a page's GPU words (`PageRef::words`) into a page slot.
    pub(crate) fn upload_words(&mut self, gpu: &GpuContext, graph: &FrameGraph, key: PageKey, words: &[u32], pin: bool) -> Option<u32> {
        let (s, old) = self.allocate_page_slot()?;
        if let Some(o) = old {
            self.page_map.remove(&o);
        }
        self.page_events.push((s as u32, key, old));
        gpu.queue.write_buffer(graph.resources().buffer(PAGES), s as u64 * PAGE_WORDS as u64 * 4, bytemuck::cast_slice(words));
        self.pages.keys[s] = Some(key);
        self.pages.used[s] = self.frame;
        self.pages.pinned[s] = pin;
        self.page_map.insert(key, s as u32);
        Some(s as u32)
    }

    /// Like `upload_words`, the words written later by `flush_uploads` (this frame).
    pub(crate) fn stage_words(&mut self, key: PageKey, words: Vec<u32>) -> Option<u32> {
        let (s, old) = self.allocate_page_slot()?;
        if let Some(o) = old {
            self.page_map.remove(&o);
        }
        self.page_events.push((s as u32, key, old));
        self.staged.push((s as u32, words));
        self.pages.keys[s] = Some(key);
        self.pages.used[s] = self.frame;
        self.pages.pinned[s] = false;
        self.page_map.insert(key, s as u32);
        Some(s as u32)
    }

    /// Writes the staged pages: one staging write of all of them into an upload buffer,
    /// then a copy per page into its slot, submitted before the frame (as `write_buffer`
    /// was).
    pub(crate) fn flush_uploads(&mut self, gpu: &GpuContext, graph: &FrameGraph) {
        if self.staged.is_empty() {
            return;
        }
        let pb = PAGE_WORDS as u64 * 4;
        let size = self.staged.len() as u64 * pb;
        if self.upload_buf.as_ref().is_none_or(|b| b.size() < size) {
            self.upload_buf = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain.page_upload"),
                size: size.next_power_of_two(),
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let ub = self.upload_buf.as_ref().unwrap();
        {
            let mut view = gpu.queue.write_buffer_with(ub, 0, wgpu::BufferSize::new(size).unwrap()).expect("page upload staging");
            for (k, (_, w)) in self.staged.iter().enumerate() {
                view.slice(k * pb as usize..(k + 1) * pb as usize).copy_from_slice(bytemuck::cast_slice(w));
            }
        }
        let pages = graph.resources().buffer(PAGES);
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain.page_upload") });
        for (k, (s, _)) in self.staged.iter().enumerate() {
            enc.copy_buffer_to_buffer(ub, k as u64 * pb, pages, *s as u64 * pb, pb);
        }
        gpu.queue.submit([enc.finish()]);
        self.staged.clear();
    }

    /// Uploads every page of levels 6 to `max_level` and pins them (no holes).
    pub fn pin_coarse(&mut self, gpu: &GpuContext, graph: &FrameGraph, store: &PageStore, max_level: u8) {
        for (&level, lp) in store.levels.range(..=max_level) {
            for d in &lp.dir {
                let key = PageKey { level, face: d.face, pi: d.pi, pj: d.pj };
                self.upload_page(gpu, graph, store, key, true).expect("page pool too small for pinned levels");
            }
        }
    }

    /// Resident page for a cluster: the wanted page if resident or uploadable within
    /// budget, else the deepest resident ancestor. Returns (key, slot, fallback).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn page_slot(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain, want: PageKey, ic: u64, jc: u64, uploads: &mut u32, budget: Option<u32>) -> (PageKey, u32, bool) {
        if let Some(&s) = self.page_map.get(&want) {
            self.pages.used[s as usize] = self.frame;
            return (want, s, false);
        }
        if budget.is_none_or(|b| *uploads < b)
            && let Some(s) = self.upload_page(gpu, graph, &t.store, want, false)
        {
            *uploads += 1;
            return (want, s, false);
        }
        let mut level = want.level;
        while level > MIN_PAGE_LEVEL {
            level -= 1;
            let k = PageStore::key_at(level, want.face, ic, jc);
            if let Some(&s) = self.page_map.get(&k) {
                self.pages.used[s as usize] = self.frame;
                return (k, s, true);
            }
        }
        panic!("no resident ancestor page for {want:?} (pin_coarse not called?)");
    }

    /// The parent level's page of a cluster with vertex level `v` drawn from page `pk`:
    /// needed only when `pk` is at level `v` (otherwise the parent level uses `pk`
    /// too), and not for the coarsest pages (the roots have no parent level).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn coarse_page(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain, pk: PageKey, v: u32, ic: u64, jc: u64, uploads: &mut u32, budget: Option<u32>) -> Option<(PageKey, u32)> {
        if pk.level as u32 != v || pk.level <= MIN_PAGE_LEVEL {
            return None;
        }
        let want = PageStore::key_at(pk.level - 1, pk.face, ic, jc);
        let (k, s, _) = self.page_slot(gpu, graph, t, want, ic, jc, uploads, budget);
        Some((k, s))
    }

    /// Builds this frame's generation jobs and instance list, writes the buffers.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain, cam: &CameraState, sel: &[Selected], look: &Look, budget: Budget) -> FrameStats {
        self.frame += 1;
        self.jobs.clear();
        self.instances.clear();
        let mut st = FrameStats::default();
        let mut uploads = 0u32;
        self.page_events.clear();
        for s in sel {
            let (face, i0, j0, size) = s.key.footprint();
            let (ic, jc) = (i0 + size / 2, j0 + size / 2);
            let (pk, pslot, fb) = self.page_slot(gpu, graph, t, s.page, ic, jc, &mut uploads, budget.page_uploads);
            let coarse = self.coarse_page(gpu, graph, t, pk, s.key.level as u32 + 3, ic, jc, &mut uploads, budget.page_uploads);
            st.page_fallbacks += fb as u32;
            let ck = (s.key, pk.level);
            let slot = if let Some(&v) = self.slot_map.get(&ck) {
                if pk.level < s.page.level {
                    st.stale_page_draws += 1;
                }
                v
            } else {
                if budget.generations.is_some_and(|b| self.jobs.len() as u32 >= b) || self.jobs.len() as u32 >= MAX_JOBS {
                    st.holes += 1;
                    continue;
                }
                let Some((v, old)) = self.slots.take(self.frame) else {
                    st.holes += 1;
                    continue;
                };
                if let Some(o) = old {
                    self.slot_map.remove(&o);
                }
                self.slots.keys[v] = Some(ck);
                self.slot_map.insert(ck, v as u32);
                let v = v as u32;
                self.jobs.push(make_job(t, s, pk, pslot, v, coarse));
                v
            };
            self.slots.used[slot as usize] = self.frame;
            let a = OffsetAnchor { face, i0: ic, j0: jc, h_ref: s.h_ref, basis: face_frame(face) };
            let off = (a.origin() - cam.pos).as_vec3();
            self.instances.push([off.x, off.y, off.z, f32::from_bits(slot)]);
        }
        st.clusters = self.instances.len() as u32;
        st.generated = self.jobs.len() as u32;
        st.page_uploads = uploads;
        st.triangles = st.clusters as u64 * 192;
        let r = graph.resources();
        let q = &gpu.queue;
        if !self.jobs.is_empty() {
            q.write_buffer(r.buffer(JOBS), 0, bytemuck::cast_slice(&self.jobs));
        }
        if !self.instances.is_empty() {
            q.write_buffer(r.buffer(INSTANCES), 0, bytemuck::cast_slice(&self.instances));
        }
        let gp = GenParams { ls: t.ls.state, counts: [self.jobs.len() as u32, 0, 0, 0] };
        q.write_buffer(r.buffer(GEN_PARAMS), 0, bytemuck::bytes_of(&gp));
        q.write_buffer(r.buffer(DRAW_UNIFORMS), 0, bytemuck::bytes_of(&self.draw_uniforms(cam, cam, look)));
        self.counts.set((self.jobs.len() as u32, self.instances.len() as u32));
        st
    }

    /// Rewrites the draw uniforms for a repeat of the last frame (`graph.run_frame`
    /// without a new `prepare`/`prepare_gpu`: the same clusters, morph factors from
    /// `cam_sel`, the selection camera) seen from `cam_proj`. With `cam_proj ==
    /// cam_sel` this applies changed `skirt_scale`, `morph` or `show_normals`.
    /// Metrics only (cracks and pops, `terrain-crack-bench`).
    pub fn redraw(&self, gpu: &GpuContext, graph: &FrameGraph, cam_proj: &CameraState, cam_sel: &CameraState, look: &Look) {
        gpu.queue.write_buffer(graph.resources().buffer(DRAW_UNIFORMS), 0, bytemuck::bytes_of(&self.draw_uniforms(cam_proj, cam_sel, look)));
    }

    /// Live flight: a late drainage window is shown when it is there. Default: replays wait for it.
    pub fn set_live(&mut self, live: bool) {
        self.drainage.live = live;
    }

    /// Keeps the drainage window around the camera (ADR 0104).
    pub(crate) fn update_drainage(&mut self, gpu: &GpuContext, graph: &FrameGraph, t: &Terrain, cam: &CameraState) {
        let Some(px) = self.drainage.update(&t.store.root, cam.pos, self.frame) else { return };
        let n = crate::drainage::N as u32;
        gpu.queue.write_texture(
            graph.resources().texture(DRAINAGE).as_image_copy(),
            bytemuck::cast_slice(&px),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * n), rows_per_image: Some(2 * n) },
            wgpu::Extent3d { width: n, height: 2 * n, depth_or_array_layers: 1 },
        );
    }

    /// Draw uniforms: projection from `cam_proj`, positions, haze and morph factors
    /// relative to `cam_sel` (the camera the clusters were selected for).
    pub(crate) fn draw_uniforms(&self, cam_proj: &CameraState, cam_sel: &CameraState, look: &Look) -> DrawUniforms {
        let mut du = draw_uniforms(cam_proj, look);
        let selection = draw_uniforms(cam_sel, look);
        du.haze = selection.haze;
        du.bed = self.bed;
        if let Some(w) = self.drainage.window {
            let cells = (1u64 << crate::drainage::LEVEL) as f64;
            du.drain = [(w.i0 as f64 / cells - 0.5) as f32, (w.j0 as f64 / cells - 0.5) as f32, (cells / crate::drainage::N as f64) as f32, w.face as f32];
        }
        du.up = selection.up;
        if self.show_normals {
            du.tint[0] = 2.0;
        }
        du.tint[1] = self.skirt_scale;
        // terrain-0026: `STW_TERRAIN_FINE_NORMALS=0` shades with the vertex normals (A/B)
        if std::env::var("STW_TERRAIN_FINE_NORMALS").is_ok_and(|v| v == "0") {
            du.tint[2] = 1.0;
        }
        du.tint[3] = std::env::var("STW_TERRAIN_FINE_PX").ok().and_then(|v| v.parse().ok()).unwrap_or(FINE_PX);
        du.morph = [(cam_sel.px_per_rad() / self.morph_target_px) as f32, crate::morph::S0 as f32, crate::morph::S1 as f32, self.morph as u32 as f32];
        let e = cam_sel.pos - cam_proj.pos;
        du.eye = [e.x as f32, e.y as f32, e.z as f32, cam_proj.pos.length() as f32];
        du
    }

    /// Slot of a resident cluster (tests and metrics).
    pub fn slot_of(&self, key: CellKey, page_level: u8) -> Option<u32> {
        self.slot_map.get(&(key, page_level)).copied()
    }

    /// Reads back the 81 vertices of `slots` (blocks; tests and metrics only).
    pub fn read_vertices(&self, gpu: &GpuContext, graph: &mut FrameGraph, slots: &[u32]) -> Vec<[u32; 3]> {
        graph.finish(gpu);
        let src = graph.resources().buffer(VERTICES);
        let per = VERTS_PER_CLUSTER as u64 * VERTEX_BYTES;
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain.vertices.readback"),
            size: per * slots.len().max(1) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        for (k, s) in slots.iter().enumerate() {
            enc.copy_buffer_to_buffer(src, *s as u64 * per, &dst, k as u64 * per, per);
        }
        gpu.queue.submit([enc.finish()]);
        dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let out = bytemuck::cast_slice::<u8, [u32; 3]>(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
        dst.unmap();
        out
    }

    /// Reads back the colour target as RGBA8 rows (blocks).
    pub fn read_color(&self, gpu: &GpuContext, graph: &mut FrameGraph) -> Vec<u8> {
        graph.finish(gpu);
        let (w, h) = (self.width, self.height);
        let row = (w * 4).div_ceil(256) * 256;
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain.color.readback"),
            size: row as u64 * h as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            graph.resources().texture(COLOR).as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &dst,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([enc.finish()]);
        dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let data = dst.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * row as usize..y * row as usize + w as usize * 4]);
        }
        drop(data);
        dst.unmap();
        out
    }
}

/// The generation job (including the slot record the pass writes) of a selected
/// cluster using page `pk`, and the parent level's page `coarse` (see
/// [`TerrainGpu::coarse_page`]).
pub fn make_job(t: &Terrain, s: &Selected, pk: PageKey, pslot: u32, out_slot: u32, coarse: Option<(PageKey, u32)>) -> GenJob {
    let (face, i0, j0, size) = s.key.footprint();
    let (ic, jc) = (i0 + size / 2, j0 + size / 2);
    let v = s.key.level as u32 + 3;
    let sh = (pk.level as u32) as i64;
    let sv = v as i64 - sh;
    assert!((0..=22).contains(&sv), "V - P = {sv} out of range");
    let page = t.store.get(pk).unwrap();
    let base = |c0: u64, p: u32, sv: i64| -> i32 {
        let vertex0 = (c0 >> (32 - v)) as i64;
        let origin = (p as i64 * 64 - 2) << sv;
        i32::try_from(vertex0 - origin).expect("page base fits i32")
    };
    let anchor = OffsetAnchor { face, i0: ic, j0: jc, h_ref: s.h_ref, basis: face_frame(face) }.gpu();
    let n = stw_planet_shape::cube::finest_to_normal(face, ic, jc);
    let (lat, lon) = geodetic_from_normal(n);
    let gn = if geoid::global_grid().is_some() { geoid::geoid_n(lat, lon) } else { 0.0 };
    let mut job = GenJob {
        anchor,
        page_base: [base(i0, pk.pi, sv), base(j0, pk.pj, sv), sv as i32, pslot as i32],
        page_q: [(page.dir.offset as f64 - s.h_ref) as f32, page.dir.scale, page_finest_m(pk) as f32, crate::height::slope_filter(pk.level)],
        lattice: [face as u32, i0 as u32, j0 as u32, v],
        info: [out_slot, pk.level as u32, 0, 0],
        misc: [(3.0 * s.cell_m).max(0.05) as f32, s.h_ref as f32, gn as f32, 0.0],
        cpage_base: [0, 0, 0, -1],
        cpage_q: [0.0; 4],
        alb: [[0.0; 4]; 2],
        fine: [[0; 4]; 2],
        fine_q: [0.0; 4],
    };
    job.info[2] = NO_TILE;
    // Albedo: the level whose cells are a quarter of the vertex spacing (1 px at the 4 px
    // target) and the one above it, each from the deepest page that has it.
    if let Some(a) = &t.albedo {
        let cols = a.atlas_cols();
        let want = (v + 2).min(32) as u8;
        for (k, level) in [want, want - 1].into_iter().enumerate() {
            let Some(pk) = a.deepest(face, ic, jc, level) else { continue };
            let tile = a.tile(pk).expect("albedo tile");
            let cell = (1u64 << (32 - pk.level as u32)) as f64;
            let x0 = (i0 as f64 / cell - (pk.pi as f64 * 64.0 - 2.0)) + ((tile % cols) * SIDE) as f64;
            let y0 = (j0 as f64 / cell - (pk.pj as f64 * 64.0 - 2.0)) + ((tile / cols) * SIDE) as f64;
            job.alb[k] = [x0 as f32, y0 as f32, 2f64.powi(pk.level as i32 - v as i32) as f32, 1.0];
        }
    }
    if let Some((ck, cslot)) = coarse {
        let sc = v as i64 - ck.level as i64;
        assert!((1..=22).contains(&sc), "V - P_c = {sc} out of range");
        let cp = t.store.get(ck).unwrap();
        job.cpage_base = [base(i0, ck.pi, sc), base(j0, ck.pj, sc), sc as i32, cslot as i32];
        job.cpage_q = [(cp.dir.offset as f64 - s.h_ref) as f32, cp.dir.scale, 0.0, 0.0];
    }
    job
}

/// terrain-0026: points a job's normal tile at its resident shading pages (`fine`: levels
/// V + 1, V + 2, the first `nb` present). `info[3]` is the levels found (the slot meta
/// selection compares), baked only if `tile` is a tile.
pub(crate) fn set_fine(t: &Terrain, job: &mut GenJob, key: CellKey, fine: &[Option<(PageKey, u32)>; 2], tile: u32, nb: u8) {
    let (_, i0, j0, _) = key.footprint();
    for (k, f) in fine.iter().take(nb as usize).enumerate() {
        let (pk, ps) = f.expect("resident shading page");
        let sh = 32 - pk.level as u32;
        let x = (i0 >> sh) as i64 - (pk.pi as i64 * 64 - 2);
        let y = (j0 >> sh) as i64 - (pk.pj as i64 * 64 - 2);
        job.fine[k] = [x as i32, y as i32, ps as i32, 0];
        job.fine_q[k] = t.store.get(pk).unwrap().dir.scale;
    }
    job.info[2] = tile;
    job.info[3] = nb as u32;
}

/// The albedo atlas: `cols` x `cols` tiles of 68 x 68 texels.
fn albedo_atlas(gpu: &GpuContext, cols: u32) -> wgpu::Texture {
    let side = cols * SIDE;
    assert!(side <= gpu.device.limits().max_texture_dimension_2d, "albedo atlas {side} px exceeds the device limit");
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain.albedo"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: ALBEDO_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Reference heights are rounded to 1/256 m so they are exact in f32 (|h| < 2^16 m):
/// the GPU places cluster anchors from the f32 value and must agree with the f64 one.
pub fn quantize_href(h: f64) -> f64 {
    (h * 256.0).round() / 256.0
}

// Near is 5% of effective surface distance. Keep one shared ceiling
// guard across LODs, but leave 70% of that distance for relief under
// low cameras. Standing and higher views keep the 0.5 m guard.
fn fallback_clearance(near: f64) -> f32 {
    (6.0 * near).min(0.5) as f32
}

fn draw_uniforms(cam: &CameraState, look: &Look) -> DrawUniforms {
    let vp: Mat4 = view_proj_rte(cam);
    let mut face = [[0.0f32; 4]; 18];
    for f in 0..6u8 {
        let m = face_frame(f).as_mat3();
        for c in 0..3 {
            let col = m.col(c);
            face[f as usize * 3 + c] = [col.x, col.y, col.z, 0.0];
        }
    }
    let (lat, lon) = geodetic_from_normal(cam.pos.normalize());
    let gn = if geoid::global_grid().is_some() { geoid::geoid_n(lat, lon) } else { 0.0 };
    let (_, _, h_cam) = stw_planet_shape::ecef_to_geodetic(cam.pos);
    let s = look.sun.normalize().as_vec3();
    let cu = (cam.pos * 256.0).floor();
    let cs = cam.pos * 256.0 - cu;
    // STW_SLOPE_COVER=0: the measured colour alone (A/B)
    // and not under this renderer's own haze (the app runs without it), which the cover pass would paint over
    let slope_cover = look.haze_sigma0 == 0.0 && !std::env::var("STW_SLOPE_COVER").is_ok_and(|v| v == "0");
    DrawUniforms {
        view_proj: vp.to_cols_array_2d(),
        face,
        sun: [s.x, s.y, s.z, look.sun_intensity],
        sky: [look.sky[0], look.sky[1], look.sky[2], look.ambient],
        haze: [look.haze_sigma0, look.haze_scale_h, (h_cam - gn) as f32, cam.pos.length() as f32],
        tint: [look.debug_levels as u32 as f32, 1.0, 0.0, 0.0],
        morph: [0.0; 4],
        eye: [0.0, 0.0, 0.0, cam.pos.length() as f32],
        bed: [[0.;4];2],
        cam_units: [cu.x as i32, cu.y as i32, cu.z as i32, slope_cover as i32],
        cam_sub: [cs.x as f32, cs.y as f32, cs.z as f32, (1.0 / cam.px_per_rad()) as f32],
        drain: [0.0, 0.0, 0.0, -1.0],
        inv_view_proj: vp.inverse().to_cols_array_2d(),
        up: { let u = cam.pos.normalize(); [u.x as f32, u.y as f32, u.z as f32, fallback_clearance(cam.near)] },
    }
}

struct GeneratePass {
    pipeline: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    counts: Rc<Cell<(u32, u32)>>,
}

impl GeneratePass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, counts: Rc<Cell<(u32, u32)>>) -> Self {
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("terrain.generate"),
            layout: None,
            module: m,
            entry_point: Some("cs_generate"),
            compilation_options: Default::default(),
            cache: None,
        });
        GeneratePass { pipeline, bind: None, counts }
    }
}

impl Pass for GeneratePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "terrain.generate", kind: PassKind::Compute, reads: &[JOBS, PAGES, GEN_PARAMS], writes: &[VERTICES, SLOTS, SLOT_META], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.counts.get().0;
        if n == 0 {
            return;
        }
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.generate"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: r.binding(JOBS) },
                    wgpu::BindGroupEntry { binding: 1, resource: r.binding(PAGES) },
                    wgpu::BindGroupEntry { binding: 2, resource: r.binding(VERTICES) },
                    wgpu::BindGroupEntry { binding: 3, resource: r.binding(GEN_PARAMS) },
                    wgpu::BindGroupEntry { binding: 4, resource: r.binding(SLOTS) },
                    wgpu::BindGroupEntry { binding: 5, resource: r.binding(SLOT_META) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        c.dispatch_workgroups(n.min(32768), n.div_ceil(32768), 1);
    }
}

/// terrain-0026: renders this frame's normal tiles (one quad per generation job with a tile)
/// into `NTILES`, loading the rest of the atlas.
struct BakePass {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    counts: Rc<Cell<(u32, u32)>>,
}

const BAKE_TARGETS: &[ColorTarget] = &[ColorTarget { id: NTILES, clear: None }];

impl BakePass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, counts: Rc<Cell<(u32, u32)>>) -> Self {
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain.bake_normals"),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("vs_bake"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: m,
                entry_point: Some("fs_bake"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: NTILE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        BakePass { pipeline, bind: None, counts }
    }
}

impl Pass for BakePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "terrain.bake_normals",
            kind: PassKind::Raster(RasterTargets { color: BAKE_TARGETS, depth: None }),
            reads: &[JOBS, PAGES],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.counts.get().0;
        if n == 0 {
            return;
        }
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.bake_normals"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: r.binding(JOBS) },
                    wgpu::BindGroupEntry { binding: 1, resource: r.binding(PAGES) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, bg, &[]);
        e.draw(0..6, 0..n);
    }
}

/// 128 grid triangles plus 64 skirt triangles (vertices 81..113 are the lowered edge).
pub fn cluster_indices() -> Vec<u16> {
    let mut ix = Vec::with_capacity(576);
    for j in 0..8u16 {
        for i in 0..8u16 {
            let a = j * 9 + i;
            ix.extend_from_slice(&[a, a + 1, a + 10, a, a + 10, a + 9]);
        }
    }
    let edge = |k: u16| -> u16 {
        let k = k % 32;
        let (a, b) = if k < 8 {
            (k, 0)
        } else if k < 16 {
            (8, k - 8)
        } else if k < 24 {
            (8 - (k - 16), 8)
        } else {
            (0, 8 - (k - 24))
        };
        b * 9 + a
    };
    for k in 0..32u16 {
        let (e0, e1) = (edge(k), edge(k + 1));
        let (s0, s1) = (81 + k, 81 + (k + 1) % 32);
        ix.extend_from_slice(&[e0, s0, e1, e1, s0, s1]);
    }
    ix
}

struct DrawPass {
    pipeline: wgpu::RenderPipeline,
    index: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
    counts: Rc<Cell<(u32, u32)>>,
    color: &'static [ColorTarget],
    /// Instance count from `terrain.draw_args` (GPU-driven selection).
    indirect: bool,
    sampler: wgpu::Sampler,
}

impl DrawPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, counts: Rc<Cell<(u32, u32)>>, clear: [f64; 3], indirect: bool) -> Self {
        use wgpu::util::DeviceExt;
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain.draw_forward"),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: m,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: NORMAL_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: GBUF_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: GBUF_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let index = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain.indices"),
            contents: bytemuck::cast_slice(&cluster_indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        // One pass per renderer and process: leaking the target list gives the
        // `&'static` the frame graph's pass description needs.
        let color = Box::leak(Box::new([
            ColorTarget { id: COLOR, clear: Some(wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: 1.0 }) },
            ColorTarget { id: NORMAL, clear: Some(wgpu::Color::TRANSPARENT) },
            ColorTarget { id: LAND, clear: Some(wgpu::Color::TRANSPARENT) },
            ColorTarget { id: DRAIN_PX, clear: Some(wgpu::Color::TRANSPARENT) },
        ]));
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain.albedo"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        DrawPass { pipeline, index, bind: None, counts, color, indirect, sampler }
    }
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "terrain.draw_forward",
            kind: PassKind::Raster(RasterTargets { color: self.color, depth: Some(DepthTarget { id: DEPTH, clear: Some(0.0) }) }),
            reads: if self.indirect { &[VERTICES, SLOTS, INSTANCES, DRAW_UNIFORMS, ALBEDO, NTILES, SNOW_BED, DRAINAGE, DRAW_ARGS] } else { &[VERTICES, SLOTS, INSTANCES, DRAW_UNIFORMS, ALBEDO, NTILES, SNOW_BED, DRAINAGE] },
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.counts.get().1;
        if n == 0 && !self.indirect {
            return;
        }
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.draw_forward"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: r.binding(DRAW_UNIFORMS) },
                    wgpu::BindGroupEntry { binding: 1, resource: r.binding(SLOTS) },
                    wgpu::BindGroupEntry { binding: 2, resource: r.binding(INSTANCES) },
                    wgpu::BindGroupEntry { binding: 3, resource: r.binding(VERTICES) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(r.view(ALBEDO)) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(r.view(NTILES)) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(r.view(SNOW_BED)) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(r.view(DRAINAGE)) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let index = &self.index;
        let args = r.buffer(DRAW_ARGS);
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, bg, &[]);
        e.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint16);
        if self.indirect {
            e.draw_indexed_indirect(args, 0);
        } else {
            e.draw_indexed(0..576, 0, 0..n);
        }
    }
}

/// `terrain.slope_cover` (ADR 0104): the cover over `terrain.color`, once per visible pixel.
struct CoverPass {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl CoverPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule) -> Self {
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain.slope_cover"),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("vs_cover"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: m,
                entry_point: Some("fs_cover"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        CoverPass { pipeline, bind: None }
    }
}

impl Pass for CoverPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "terrain.slope_cover",
            kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR, clear: None }], depth: None }),
            reads: &[DRAW_UNIFORMS, LAND, DRAIN_PX, NORMAL, DEPTH],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let view = |binding, id| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(r.view(id)) };
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain.slope_cover"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: r.binding(DRAW_UNIFORMS) }, view(1, LAND), view(2, DRAIN_PX), view(3, NORMAL), view(4, DEPTH)],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, bg, &[]);
        e.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, fallback_clearance};

    #[test]
    fn fallback_plane_does_not_sink_ground_under_a_low_eye() {
        for height in [0.02, 0.30, 0.42, 1.70, 100.0] {
            let clearance = fallback_clearance(stw_core_coords::near_plane(height));
            assert!(clearance > 0.0 && f64::from(clearance) < height);
            assert!((f64::from(clearance) - (height * 0.30).min(0.50)).abs() < 1e-6);
        }
    }

    #[test]
    fn page_clock_protects_every_stamp_in_flight() {
        let mut pages = Clock::new(4);
        let lag = crate::gpu_select::page_feedback_lag(16_384);
        assert_eq!(lag, 12);
        // Startup has no stamps yet. Empty slots still accept uploads.
        assert_eq!(pages.take(0), Some((0, None)));
        pages.keys = vec![Some(0), Some(1), Some(2), Some(3)];
        pages.pinned[0] = true;
        pages.used = vec![0, 99, 100 - lag, 30];
        assert_eq!(pages.take(100 - lag), Some((3, Some(3))));
        pages.keys[3] = Some(4);
        pages.used[3] = 100;
        assert_eq!(pages.take(100 - lag), None);
    }
}
