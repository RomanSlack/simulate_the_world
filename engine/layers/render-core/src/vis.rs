//! Visibility buffer (spec: "Shared frame resources", "Cluster format").
//!
//! `vis.buffer` holds one `u64` per render pixel: high 32 bits are the reversed-Z depth
//! as float bits (larger is closer, written with `atomicMax`), low 32 bits are the
//! visible-cluster index (25 bits) and the triangle index in the cluster (7 bits).
//! 0 means nothing was drawn.
//!
//! Passes registered by [`add_visibility`], in graph order:
//! - `render.vis_clear` (copy): zero `vis.buffer`.
//! - `render.vis_raster_hw` (raster): one indirect instanced draw over all clusters,
//!   vertices pulled from storage buffers, fragment shader does the 64-bit `atomicMax`.
//! - `render.vis_resolve` (raster): `vis.depth` and `vis.material_id` from `vis.buffer`.
//!
//! [`cpu_reference`] is the exact CPU rasterizer the bench compares against.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};

use crate::graph::{ColorTarget, DepthTarget, FrameGraph, Pass, PassContext, PassDesc, PassKind, RasterTargets};
use crate::{GpuContext, ResourceId};

pub const FRAME_UNIFORMS: ResourceId = ResourceId::Shared("frame.uniforms");
pub const FRAME_ANCHORS: ResourceId = ResourceId::Shared("frame.anchors");
/// Cluster pools. Owned by `streaming` once it exists; names provisional.
pub const CLUSTER_HEADERS: ResourceId = ResourceId::Shared("clusters.headers");
pub const CLUSTER_VERTICES: ResourceId = ResourceId::Shared("clusters.vertices");
pub const CLUSTER_TRIANGLES: ResourceId = ResourceId::Shared("clusters.triangles");
/// Indirect draw arguments for the raster pass: `[384, cluster count, 0, 0]`. Written by
/// [`upload_clusters`] today, by GPU culling (render-core-0005) later.
pub const CULL_DRAW_ARGS: ResourceId = ResourceId::Shared("cull.draw_args");
pub const VIS_BUFFER: ResourceId = ResourceId::Shared("vis.buffer");
pub const VIS_DEPTH: ResourceId = ResourceId::Shared("vis.depth");
pub const VIS_MATERIAL_ID: ResourceId = ResourceId::Shared("vis.material_id");

/// `vis.material_id` where nothing was drawn.
pub const MATERIAL_NONE: u16 = 0xffff;
/// Triangles per cluster (7-bit index in `vis.buffer`).
pub const MAX_TRIANGLES: u32 = 128;
/// Visible clusters addressable by the 25-bit index.
pub const MAX_CLUSTERS: u32 = 1 << 25;

/// Spec cluster header, 48 bytes. Must match `shaders/common.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct ClusterHeader {
    pub anchor_slot: u32,
    pub center: [f32; 3],
    pub radius: f32,
    pub lod_error_m: f32,
    pub parent_error_m: f32,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub index_offset: u32,
    pub triangle_count: u32,
    pub material_id: u16,
    pub layer_id: u16,
}

/// Per-frame uniforms used by the visibility passes. Must match `shaders/common.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FrameUniforms {
    /// Camera-relative view-projection (view rotation only, reversed-Z infinite projection).
    pub view_proj: [[f32; 4]; 4],
    pub size: [u32; 2],
    pub frame_index: u32,
    pub _pad: u32,
}

/// Clusters in the pool format: vertices are `[x, y, z, 0]` relative to their anchor,
/// metres; each triangle is one `u32` with three 8-bit local vertex indices.
#[derive(Clone, Debug, Default)]
pub struct ClusterSet {
    pub headers: Vec<ClusterHeader>,
    pub vertices: Vec<[f32; 4]>,
    pub triangles: Vec<u32>,
    /// Camera-relative anchor offsets (`frame.anchors`).
    pub anchors: Vec<[f32; 4]>,
}

impl ClusterSet {
    pub fn triangle_count(&self) -> u64 {
        self.headers.iter().map(|h| h.triangle_count as u64).sum()
    }
}

/// Vertex and triangle id packed as in the low word of `vis.buffer`.
pub fn pack_id(cluster: u32, triangle: u32) -> u32 {
    (cluster << 7) | triangle
}

/// Creates the shared visibility resources at `width` x `height` and registers the three
/// visibility passes. Upload geometry with [`upload_clusters`] and the camera with
/// [`write_uniforms`].
pub fn add_visibility(graph: &mut FrameGraph, gpu: &GpuContext, width: u32, height: u32) {
    create_resources(graph, gpu, width, height);
    graph.add_pass(Box::new(VisClear));
    graph.add_pass(Box::new(VisRasterHw::new(gpu, None)));
    graph.add_pass(Box::new(VisResolve::new(gpu, true)));
}

/// Creates and imports `vis.buffer`, `vis.depth`, `vis.material_id` and `frame.uniforms`
/// at `width` x `height` without registering any pass.
pub fn create_resources(graph: &mut FrameGraph, gpu: &GpuContext, width: u32, height: u32) {
    let d = &gpu.device;
    graph.import_buffer(
        VIS_BUFFER,
        d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vis.buffer"),
            size: width as u64 * height as u64 * 8,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    let tex = |label: &str, format| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    graph.import_texture(VIS_DEPTH, tex("vis.depth", wgpu::TextureFormat::Depth32Float));
    graph.import_texture(VIS_MATERIAL_ID, tex("vis.material_id", wgpu::TextureFormat::R16Uint));
    graph.import_buffer(
        FRAME_UNIFORMS,
        d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame.uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
}

/// Replaces the cluster pools and the draw arguments (all clusters drawn, no culling yet).
pub fn upload_clusters(graph: &mut FrameGraph, gpu: &GpuContext, set: &ClusterSet) {
    use wgpu::util::DeviceExt;
    assert!((set.headers.len() as u32) < MAX_CLUSTERS, "more clusters than the 25-bit id allows");
    let storage = |label: &str, bytes: &[u8]| {
        // wgpu rejects zero-sized storage bindings.
        let mut v = bytes.to_vec();
        v.resize(v.len().max(16), 0);
        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: &v,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        })
    };
    graph.import_buffer(CLUSTER_HEADERS, storage("clusters.headers", bytemuck::cast_slice(&set.headers)));
    graph.import_buffer(CLUSTER_VERTICES, storage("clusters.vertices", bytemuck::cast_slice(&set.vertices)));
    graph.import_buffer(CLUSTER_TRIANGLES, storage("clusters.triangles", bytemuck::cast_slice(&set.triangles)));
    graph.import_buffer(FRAME_ANCHORS, storage("frame.anchors", bytemuck::cast_slice(&set.anchors)));
    let args = [MAX_TRIANGLES * 3, set.headers.len() as u32, 0, 0];
    graph.import_buffer(
        CULL_DRAW_ARGS,
        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cull.draw_args"),
            contents: bytemuck::cast_slice(&args),
            // COPY_*: the culled path (crate::cull) resets and reads these arguments.
            usage: wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
        }),
    );
}

/// Overwrites `frame.anchors` in place (camera-relative anchor offsets for the next
/// frame); `anchors` must not be longer than the set given to [`upload_clusters`].
pub fn write_anchors(graph: &FrameGraph, gpu: &GpuContext, anchors: &[[f32; 4]]) {
    gpu.queue.write_buffer(graph.resources().buffer(FRAME_ANCHORS), 0, bytemuck::cast_slice(anchors));
}

/// Writes `frame.uniforms` for the next frame.
pub fn write_uniforms(graph: &FrameGraph, gpu: &GpuContext, view_proj: Mat4, width: u32, height: u32, frame: u32) {
    let u = FrameUniforms { view_proj: view_proj.to_cols_array_2d(), size: [width, height], frame_index: frame, _pad: 0 };
    gpu.queue.write_buffer(graph.resources().buffer(FRAME_UNIFORMS), 0, bytemuck::bytes_of(&u));
}

/// Copies `vis.buffer` back to the CPU. Blocks: tests and bench only, never in a frame loop.
pub fn read_vis_buffer(graph: &mut FrameGraph, gpu: &GpuContext) -> Vec<u64> {
    graph.finish(gpu);
    let src = graph.resources().buffer(VIS_BUFFER);
    let size = src.size();
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vis.readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map vis readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let out = bytemuck::cast_slice::<u8, u64>(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    dst.unmap();
    out
}

pub(crate) struct VisClear;

impl Pass for VisClear {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "render.vis_clear", kind: PassKind::Copy, reads: &[], writes: &[VIS_BUFFER], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        ctx.encoder().clear_buffer(r.buffer(VIS_BUFFER), 0, None);
    }
}

/// Which clusters a raster pass draws.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum DrawList {
    /// Main pass of the culled path: `cull.visible_clusters`, args `cull.draw_args`, clears depth.
    CulledMain,
    /// Post pass of the culled path: `cull.visible_clusters_post`, loads depth.
    CulledPost,
}

pub(crate) struct VisRasterHw {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    /// `None`: every cluster (instance = cluster index); `Some`: a culled list.
    list: Option<DrawList>,
}

impl VisRasterHw {
    pub(crate) fn new(gpu: &GpuContext, list: Option<DrawList>) -> Self {
        let m = gpu.shader_module("vis_raster", crate::spirv::VIS_RASTER);
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("render.vis_raster_hw"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &m,
                entry_point: Some(if list.is_some() { "vs_list" } else { "vs_main" }),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, bind: None, list }
    }

    fn list_ids(&self) -> Option<(ResourceId, ResourceId)> {
        use crate::cull::{CULL_DRAW_ARGS_POST, CULL_VISIBLE, CULL_VISIBLE_POST};
        self.list.map(|l| match l {
            DrawList::CulledMain => (CULL_VISIBLE, CULL_DRAW_ARGS),
            DrawList::CulledPost => (CULL_VISIBLE_POST, CULL_DRAW_ARGS_POST),
        })
    }
}

impl Pass for VisRasterHw {
    fn desc(&self) -> PassDesc {
        use crate::cull::{CULL_DRAW_ARGS_POST, CULL_VISIBLE, CULL_VISIBLE_POST};
        const CLEAR: RasterTargets = RasterTargets { color: &[], depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) };
        const LOAD: RasterTargets = RasterTargets { color: &[], depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) };
        let (name, kind, reads): (_, _, &'static [ResourceId]) = match self.list {
            None => (
                "render.vis_raster_hw",
                CLEAR,
                &[FRAME_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, CULL_DRAW_ARGS, VIS_BUFFER],
            ),
            Some(DrawList::CulledMain) => (
                "render.vis_raster_hw",
                CLEAR,
                &[FRAME_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, CULL_DRAW_ARGS, CULL_VISIBLE, VIS_BUFFER],
            ),
            Some(DrawList::CulledPost) => (
                "render.vis_raster_hw_post",
                LOAD,
                &[FRAME_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, CULL_DRAW_ARGS_POST, CULL_VISIBLE_POST, VIS_BUFFER],
            ),
        };
        PassDesc { name, kind: PassKind::Raster(kind), reads, writes: &[VIS_BUFFER], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let list = self.list_ids();
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let mut entries = vec![
                wgpu::BindGroupEntry { binding: 0, resource: r.binding(FRAME_UNIFORMS) },
                wgpu::BindGroupEntry { binding: 1, resource: r.binding(FRAME_ANCHORS) },
                wgpu::BindGroupEntry { binding: 2, resource: r.binding(CLUSTER_HEADERS) },
                wgpu::BindGroupEntry { binding: 3, resource: r.binding(CLUSTER_VERTICES) },
                wgpu::BindGroupEntry { binding: 4, resource: r.binding(CLUSTER_TRIANGLES) },
                wgpu::BindGroupEntry { binding: 5, resource: r.binding(VIS_BUFFER) },
            ];
            if let Some((l, _)) = list {
                entries.push(wgpu::BindGroupEntry { binding: 6, resource: r.binding(l) });
            }
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("render.vis_raster_hw"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            self.bind = Some((ctx.generation, bg));
        }
        let args = r.buffer(list.map_or(CULL_DRAW_ARGS, |l| l.1));
        let bg = &self.bind.as_ref().unwrap().1;
        let mut p = ctx.raster();
        p.set_pipeline(&self.pipeline);
        p.set_bind_group(0, bg, &[]);
        p.draw_indirect(args, 0);
    }
}

pub(crate) struct VisResolve {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    /// Clear `vis.depth` first (unculled path) or load it (culled path: the post raster
    /// pass loads depth, and a clearing resolve would have to run before it).
    clear_depth: bool,
}

impl VisResolve {
    pub(crate) fn new(gpu: &GpuContext, clear_depth: bool) -> Self {
        let m = gpu.shader_module("vis_resolve", crate::spirv::VIS_RESOLVE);
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("render.vis_resolve"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &m,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::R16Uint.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, bind: None, clear_depth }
    }
}

impl Pass for VisResolve {
    fn desc(&self) -> PassDesc {
        const COLOR: &[ColorTarget] = &[ColorTarget { id: VIS_MATERIAL_ID, clear: Some(wgpu::Color::TRANSPARENT) }];
        PassDesc {
            name: "render.vis_resolve",
            kind: PassKind::Raster(RasterTargets {
                color: COLOR,
                depth: Some(DepthTarget { id: VIS_DEPTH, clear: if self.clear_depth { Some(0.0) } else { None } }),
            }),
            reads: &[FRAME_UNIFORMS, CLUSTER_HEADERS, VIS_BUFFER],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("render.vis_resolve"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: r.binding(FRAME_UNIFORMS) },
                    wgpu::BindGroupEntry { binding: 1, resource: r.binding(CLUSTER_HEADERS) },
                    wgpu::BindGroupEntry { binding: 2, resource: r.binding(VIS_BUFFER) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut p = ctx.raster();
        p.set_pipeline(&self.pipeline);
        p.set_bind_group(0, bg, &[]);
        p.draw(0..3, 0..1);
    }
}

// ---- CPU reference rasterizer ----------------------------------------------------

/// Subpixel precision of the reference (and of NVIDIA's rasterizer: 8 bits).
const SUB_BITS: u32 = 8;

/// Counts from [`cpu_reference`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ReferenceStats {
    pub triangles: u64,
    /// Triangles skipped because a vertex is behind the near plane (the reference does
    /// not clip; scenes are built so this stays 0).
    pub clipped: u64,
    pub fragments: u64,
}

/// Rasterizes `set` exactly as the visibility buffer contract defines: pixel centres
/// sampled, vertices snapped to 1/256 px, integer edge functions with an antisymmetric
/// tie rule (watertight shared edges), depth interpolated in screen space and stored as
/// float bits, `max` of `(depth << 32) | id` per pixel. No culling, both faces drawn.
pub fn cpu_reference(set: &ClusterSet, view_proj: Mat4, width: u32, height: u32) -> (Vec<u64>, ReferenceStats) {
    let mut out = vec![0u64; width as usize * height as usize];
    let mut st = ReferenceStats::default();
    let sub = (1i64 << SUB_BITS) as f32;
    for (c, h) in set.headers.iter().enumerate() {
        let a = Vec4::from(set.anchors[h.anchor_slot as usize]).truncate();
        for t in 0..h.triangle_count {
            st.triangles += 1;
            let packed = set.triangles[(h.index_offset + t) as usize];
            let mut sv = [(0i64, 0i64, 0f32); 3];
            let mut behind = false;
            for (k, s) in sv.iter_mut().enumerate() {
                let li = (packed >> (8 * k)) & 0xff;
                let p = Vec4::from(set.vertices[(h.vertex_offset + li) as usize]).truncate() + a;
                let clip = view_proj * p.extend(1.0);
                if clip.w <= 0.0 || clip.z > clip.w {
                    behind = true;
                }
                let ndc = clip.truncate() / clip.w;
                let x = (ndc.x * 0.5 + 0.5) * width as f32;
                let y = (0.5 - ndc.y * 0.5) * height as f32;
                *s = ((x * sub).round() as i64, (y * sub).round() as i64, ndc.z);
            }
            if behind {
                st.clipped += 1;
                continue;
            }
            st.fragments += raster_triangle(&mut out, width, height, sv, pack_id(c as u32, t));
        }
    }
    (out, st)
}

fn edge(a: (i64, i64), b: (i64, i64), p: (i64, i64)) -> i64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn owns(a: (i64, i64), b: (i64, i64)) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    d.1 > 0 || (d.1 == 0 && d.0 < 0)
}

fn raster_triangle(out: &mut [u64], width: u32, height: u32, v: [(i64, i64, f32); 3], id: u32) -> u64 {
    let (p0, mut p1, mut p2) = ((v[0].0, v[0].1), (v[1].0, v[1].1), (v[2].0, v[2].1));
    let (z0, mut z1, mut z2) = (v[0].2, v[1].2, v[2].2);
    let mut area = edge(p0, p1, p2);
    if area == 0 {
        return 0;
    }
    if area < 0 {
        std::mem::swap(&mut p1, &mut p2);
        std::mem::swap(&mut z1, &mut z2);
        area = -area;
    }
    let s = 1i64 << SUB_BITS;
    let half = s / 2;
    let minx = p0.0.min(p1.0).min(p2.0);
    let maxx = p0.0.max(p1.0).max(p2.0);
    let miny = p0.1.min(p1.1).min(p2.1);
    let maxy = p0.1.max(p1.1).max(p2.1);
    // Pixels whose centres (x * s + s/2) fall in the bounding box.
    let x0 = ((minx - half + s - 1).div_euclid(s)).max(0);
    let y0 = ((miny - half + s - 1).div_euclid(s)).max(0);
    let x1 = ((maxx - half).div_euclid(s)).min(width as i64 - 1);
    let y1 = ((maxy - half).div_euclid(s)).min(height as i64 - 1);
    let (o0, o1, o2) = (owns(p1, p2), owns(p2, p0), owns(p0, p1));
    let inv = 1.0 / area as f64;
    let mut n = 0;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = (x * s + half, y * s + half);
            let w0 = edge(p1, p2, p);
            let w1 = edge(p2, p0, p);
            let w2 = edge(p0, p1, p);
            let in0 = w0 > 0 || (w0 == 0 && o0);
            let in1 = w1 > 0 || (w1 == 0 && o1);
            let in2 = w2 > 0 || (w2 == 0 && o2);
            if in0 && in1 && in2 {
                let z = ((w0 as f64 * z0 as f64 + w1 as f64 * z1 as f64 + w2 as f64 * z2 as f64) * inv) as f32;
                let val = ((z.to_bits() as u64) << 32) | id as u64;
                let px = &mut out[y as usize * width as usize + x as usize];
                *px = (*px).max(val);
                n += 1;
            }
        }
    }
    n
}

/// Result of comparing a GPU visibility buffer with the CPU reference.
#[derive(Clone, Copy, Debug, Default)]
pub struct VisCompare {
    /// Pixels covered in either buffer.
    pub covered: u64,
    /// Covered pixels excluded because the reference id changes within their 3x3 neighbourhood.
    pub edge_excluded: u64,
    pub compared: u64,
    /// Compared pixels whose cluster or triangle id (or coverage) differs.
    pub mismatched: u64,
    /// Largest relative depth difference on compared pixels with matching ids.
    pub max_rel_depth_diff: f64,
}

impl VisCompare {
    /// `render.vis_mismatch_frac`: mismatched over covered pixels, edge pixels excluded
    /// from the numerator only (spec: fraction of covered pixels).
    pub fn mismatch_frac(&self) -> f64 {
        self.mismatched as f64 / self.covered.max(1) as f64
    }
}

/// Compares ids per pixel, excluding pixels on a triangle edge in the reference.
pub fn compare(gpu: &[u64], reference: &[u64], width: u32, height: u32) -> VisCompare {
    let (w, h) = (width as usize, height as usize);
    let id = |v: u64| if v == 0 { u64::MAX } else { v & 0xffff_ffff };
    let mut r = VisCompare::default();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (g, c) = (gpu[i], reference[i]);
            if g == 0 && c == 0 {
                continue;
            }
            r.covered += 1;
            let mut edge = false;
            'n: for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h && id(reference[ny as usize * w + nx as usize]) != id(c) {
                        edge = true;
                        break 'n;
                    }
                }
            }
            if edge {
                r.edge_excluded += 1;
                continue;
            }
            r.compared += 1;
            if id(g) != id(c) {
                r.mismatched += 1;
            } else {
                let (dg, dc) = (f32::from_bits((g >> 32) as u32) as f64, f32::from_bits((c >> 32) as u32) as f64);
                r.max_rel_depth_diff = r.max_rel_depth_diff.max((dg - dc).abs() / dc.abs().max(1e-30));
            }
        }
    }
    r
}

/// FNV-1a over the buffer, for the determinism check.
pub fn hash(buf: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in buf {
        h = (h ^ v).wrapping_mul(0x100_0000_01b3);
    }
    h
}
