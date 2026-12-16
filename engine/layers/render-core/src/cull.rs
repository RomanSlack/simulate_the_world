//! GPU culling of cluster instances (render-core-0005): frustum, then two-pass
//! hierarchical-Z occlusion as in Nanite (Karis et al., SIGGRAPH 2021). Shader and the
//! correctness argument: `shaders/cull.slang`.
//!
//! [`add_culled_visibility`] registers, in graph order:
//!
//! | pass | kind | does |
//! |---|---|---|
//! | `render.vis_clear` | copy | zero `vis.buffer` |
//! | `render.cull_reset` | copy | reset the indirect arguments and counters |
//! | `render.cull_main` | compute, 1 dispatch | frustum + previous-frame Hi-Z test of every candidate |
//! | `render.vis_raster_hw` | raster | draw `cull.visible_clusters`, clear depth |
//! | `render.cull_hzb` | compute, 1 dispatch | Hi-Z pyramid (levels 1 to 6) from `vis.buffer` |
//! | `render.cull_post` | compute, 1 indirect dispatch | retest the occluded against this frame's pyramid |
//! | `render.vis_raster_hw_post` | raster | draw `cull.visible_clusters_post`, load depth |
//! | `render.vis_resolve` | raster | `vis.depth`, `vis.material_id` |
//!
//! Three culling dispatches per frame (task limit: 4). In [`TimingMode::Groups`] all
//! eight are timed as one span, `render.cull_visbuffer` (the budget line).
//!
//! The id written to `vis.buffer` stays the cluster's pool index, so a culled frame and
//! a brute-force frame ([`CullMode::DrawAll`]) must match bit for bit:
//! `render.cull_false_negative` is the count of pixels where they differ.
//!
//! Ordering note: frame graph v0 orders only by its three phases per resource. The
//! pyramid build sits between two read-write passes on `vis.buffer`, and the main cull
//! must read last frame's pyramid before the build overwrites it, so both declare the
//! resource they touch as read-write; same-phase passes keep registration order.
//!
//! [`TimingMode::Groups`]: crate::TimingMode::Groups

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::graph::{FrameGraph, Pass, PassContext, PassDesc, PassKind};
use crate::vis::{
    CLUSTER_HEADERS, CULL_DRAW_ARGS, DrawList, FRAME_ANCHORS, MAX_TRIANGLES, VIS_BUFFER, VisClear, VisRasterHw,
    VisResolve,
};
use crate::{GpuContext, ResourceId};

pub const CULL_UNIFORMS: ResourceId = ResourceId::Shared("cull.uniforms");
/// Input: cluster pool indices to consider this frame (selection's output; uploaded by
/// [`Culling::set_candidates`] until GPU selection lands, render-core-0006).
pub const CULL_CANDIDATES: ResourceId = ResourceId::Shared("cull.candidates");
/// Clusters drawn by the main raster pass (instance i draws `cull.visible_clusters[i]`).
pub const CULL_VISIBLE: ResourceId = ResourceId::Shared("cull.visible_clusters");
/// Clusters drawn by the post raster pass.
pub const CULL_VISIBLE_POST: ResourceId = ResourceId::Shared("cull.visible_clusters_post");
/// `[384, post count, 0, 0]`; the main pass uses `cull.draw_args` as before.
pub const CULL_DRAW_ARGS_POST: ResourceId = ResourceId::Shared("cull.draw_args_post");
pub const CULL_POST_ARGS: ResourceId = ResourceId::Shared("cull.post_args");
pub const CULL_COUNTERS: ResourceId = ResourceId::Shared("cull.counters");
pub const CULL_OCCLUDED: ResourceId = ResourceId::Shared("cull.occluded");
/// One `u32` per candidate: see [`CullStatus`].
pub const CULL_STATUS: ResourceId = ResourceId::Shared("cull.status");
/// Hi-Z pyramid, levels 1 to [`HZB_LEVELS`] of `vis.buffer` depth, min per block.
pub const CULL_HZB: ResourceId = ResourceId::Shared("cull.hzb");

/// Timing group of every pass of the culled visibility path (budget line).
pub const TIMING_GROUP: &str = "render.cull_visbuffer";
/// Levels stored in the pyramid; clusters whose box spans more than 2^6 = 64 px are
/// not occlusion tested (always drawn).
pub const HZB_LEVELS: u32 = 6;

/// What `render.cull_main` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum CullMode {
    /// Every candidate is drawn (brute force; the reference for false negatives).
    DrawAll = 0,
    /// Frustum only.
    Frustum = 1,
    /// Frustum, then two-pass Hi-Z occlusion. The default.
    FrustumOcclusion = 2,
}

/// Per-candidate result in `cull.status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum CullStatus {
    Frustum = 1,
    DrawnMain = 2,
    DrawnPost = 3,
    Occluded = 4,
    Overflow = 5,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CullUniforms {
    view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    size: [u32; 2],
    candidate_count: u32,
    mode: u32,
    hzb_valid: u32,
    max_visible: u32,
    _pad: [u32; 2],
}

/// Counts read back from `cull.status` (tests and bench only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CullStats {
    pub candidates: u32,
    pub frustum: u32,
    pub drawn_main: u32,
    pub drawn_post: u32,
    pub occluded: u32,
    pub overflow: u32,
}

/// Words in the pyramid buffer for `width` x `height`.
pub fn hzb_words(width: u32, height: u32) -> u64 {
    (1..=HZB_LEVELS).map(|k| (width.div_ceil(1 << k) as u64) * (height.div_ceil(1 << k) as u64)).sum()
}

/// Handle to the culled visibility path: candidates, camera and history.
pub struct Culling {
    width: u32,
    height: u32,
    capacity: u32,
    count: Rc<Cell<u32>>,
    prev_view_proj: Option<Mat4>,
}

/// Creates the visibility and culling resources for up to `max_candidates` candidates
/// per frame and registers the culled visibility path (module docs). Upload the
/// cluster pool with [`crate::vis::upload_clusters`], then per frame call
/// [`Culling::set_candidates`] (when they change) and [`Culling::set_camera`].
pub fn add_culled_visibility(graph: &mut FrameGraph, gpu: &GpuContext, width: u32, height: u32, max_candidates: u32) -> Culling {
    crate::vis::create_resources(graph, gpu, width, height);
    let d = &gpu.device;
    let buf = |label: &'static str, size: u64, usage: wgpu::BufferUsages| {
        d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage, mapped_at_creation: false })
    };
    use wgpu::BufferUsages as U;
    let cap = max_candidates.max(1) as u64;
    graph.import_buffer(CULL_UNIFORMS, buf("cull.uniforms", size_of::<CullUniforms>() as u64, U::UNIFORM | U::COPY_DST));
    graph.import_buffer(CULL_CANDIDATES, buf("cull.candidates", cap * 4, U::STORAGE | U::COPY_DST));
    graph.import_buffer(CULL_VISIBLE, buf("cull.visible_clusters", cap * 4, U::STORAGE));
    graph.import_buffer(CULL_VISIBLE_POST, buf("cull.visible_clusters_post", cap * 4, U::STORAGE));
    graph.import_buffer(CULL_OCCLUDED, buf("cull.occluded", cap * 4, U::STORAGE));
    graph.import_buffer(CULL_STATUS, buf("cull.status", cap * 4, U::STORAGE | U::COPY_SRC));
    graph.import_buffer(CULL_DRAW_ARGS, buf("cull.draw_args", 16, U::STORAGE | U::INDIRECT | U::COPY_DST | U::COPY_SRC));
    graph.import_buffer(CULL_DRAW_ARGS_POST, buf("cull.draw_args_post", 16, U::STORAGE | U::INDIRECT | U::COPY_DST | U::COPY_SRC));
    graph.import_buffer(CULL_POST_ARGS, buf("cull.post_args", 16, U::STORAGE | U::INDIRECT | U::COPY_DST));
    graph.import_buffer(CULL_COUNTERS, buf("cull.counters", 16, U::STORAGE | U::COPY_DST | U::COPY_SRC));
    // Zero-filled at creation: an all-zero pyramid hides nothing.
    graph.import_buffer(CULL_HZB, buf("cull.hzb", hzb_words(width, height) * 4, U::STORAGE));

    let count = Rc::new(Cell::new(0));
    let m = gpu.shader_module("cull", crate::spirv::CULL);
    let pipe = |entry: &str| {
        d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: &m,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    use wgpu::util::DeviceExt;
    let template = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cull.reset_template"),
        contents: bytemuck::cast_slice(&[MAX_TRIANGLES * 3, 0, 0, 0, 0, 1, 1, 0]),
        usage: U::COPY_SRC,
    });
    let passes: Vec<Box<dyn Pass>> = vec![
        Box::new(VisClear),
        Box::new(CullReset { template }),
        Box::new(CullCompute::new(CullKind::Main, pipe("cull_main"), count.clone(), (width, height))),
        Box::new(VisRasterHw::new(gpu, Some(DrawList::CulledMain))),
        Box::new(CullCompute::new(CullKind::Hzb, pipe("hzb_build"), count.clone(), (width, height))),
        Box::new(CullCompute::new(CullKind::Post, pipe("cull_post"), count.clone(), (width, height))),
        Box::new(VisRasterHw::new(gpu, Some(DrawList::CulledPost))),
        Box::new(VisResolve::new(gpu, false)),
    ];
    for p in passes {
        graph.set_timing_group(p.desc().name, TIMING_GROUP);
        graph.add_pass(p);
    }
    Culling { width, height, capacity: max_candidates, count, prev_view_proj: None }
}

impl Culling {
    /// Uploads this frame's candidates (cluster pool indices). Panics over capacity.
    pub fn set_candidates(&self, graph: &FrameGraph, gpu: &GpuContext, indices: &[u32]) {
        assert!(indices.len() as u32 <= self.capacity, "{} candidates over capacity {}", indices.len(), self.capacity);
        if !indices.is_empty() {
            gpu.queue.write_buffer(graph.resources().buffer(CULL_CANDIDATES), 0, bytemuck::cast_slice(indices));
        }
        self.count.set(indices.len() as u32);
    }

    /// Writes `frame.uniforms` and `cull.uniforms` for the next frame. `camera_delta_m`
    /// is this frame's camera position minus the previous frame's (computed in f64 by
    /// the caller), so the previous pyramid can be reprojected. Call once per frame.
    pub fn set_camera(&mut self, graph: &FrameGraph, gpu: &GpuContext, view_proj: Mat4, camera_delta_m: Vec3, mode: CullMode, frame: u32) {
        crate::vis::write_uniforms(graph, gpu, view_proj, self.width, self.height, frame);
        let prev = self.prev_view_proj.map(|p| p * Mat4::from_translation(camera_delta_m));
        let u = CullUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            prev_view_proj: prev.unwrap_or(view_proj).to_cols_array_2d(),
            size: [self.width, self.height],
            candidate_count: self.count.get(),
            mode: mode as u32,
            hzb_valid: prev.is_some() as u32,
            max_visible: self.capacity,
            _pad: [0; 2],
        };
        gpu.queue.write_buffer(graph.resources().buffer(CULL_UNIFORMS), 0, bytemuck::bytes_of(&u));
        self.prev_view_proj = Some(view_proj);
    }

    /// Forgets the previous frame (camera cut): the next main pass tests the frustum
    /// only and draws everything inside it.
    pub fn reset_history(&mut self) {
        self.prev_view_proj = None;
    }

    /// Reads `cull.status` for the last frame's candidates. Blocks: tests and bench only.
    pub fn read_status(&self, graph: &mut FrameGraph, gpu: &GpuContext) -> Vec<u32> {
        let n = self.count.get() as usize;
        let mut v = read_buffer(graph, gpu, CULL_STATUS);
        v.truncate(n);
        v
    }

    /// Counts of the last frame's statuses. Blocks: tests and bench only.
    pub fn read_stats(&self, graph: &mut FrameGraph, gpu: &GpuContext) -> CullStats {
        let mut s = CullStats { candidates: self.count.get(), ..Default::default() };
        for v in self.read_status(graph, gpu) {
            match v {
                1 => s.frustum += 1,
                2 => s.drawn_main += 1,
                3 => s.drawn_post += 1,
                4 => s.occluded += 1,
                _ => s.overflow += 1,
            }
        }
        s
    }
}

fn read_buffer(graph: &mut FrameGraph, gpu: &GpuContext, id: ResourceId) -> Vec<u32> {
    graph.finish(gpu);
    let src = graph.resources().buffer(id);
    let size = src.size();
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cull.readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map cull readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let out = bytemuck::cast_slice::<u8, u32>(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    dst.unmap();
    out
}

struct CullReset {
    template: wgpu::Buffer,
}

impl Pass for CullReset {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "render.cull_reset",
            kind: PassKind::Copy,
            reads: &[],
            writes: &[CULL_DRAW_ARGS, CULL_DRAW_ARGS_POST, CULL_POST_ARGS, CULL_COUNTERS],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let e = ctx.encoder();
        e.copy_buffer_to_buffer(&self.template, 0, r.buffer(CULL_DRAW_ARGS), 0, 16);
        e.copy_buffer_to_buffer(&self.template, 0, r.buffer(CULL_DRAW_ARGS_POST), 0, 16);
        e.copy_buffer_to_buffer(&self.template, 16, r.buffer(CULL_POST_ARGS), 0, 16);
        e.clear_buffer(r.buffer(CULL_COUNTERS), 0, None);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum CullKind {
    Main,
    Hzb,
    Post,
}

struct CullCompute {
    kind: CullKind,
    pipeline: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    count: Rc<Cell<u32>>,
    size: (u32, u32),
}

impl CullCompute {
    fn new(kind: CullKind, pipeline: wgpu::ComputePipeline, count: Rc<Cell<u32>>, size: (u32, u32)) -> Self {
        Self { kind, pipeline, bind: None, count, size }
    }

    /// (binding, resource) pairs this entry point uses (see `shaders/cull.slang`).
    fn bindings(&self) -> &'static [(u32, ResourceId)] {
        match self.kind {
            CullKind::Main => &[
                (0, CULL_UNIFORMS),
                (1, FRAME_ANCHORS),
                (2, CLUSTER_HEADERS),
                (3, CULL_CANDIDATES),
                (4, CULL_HZB),
                (5, CULL_DRAW_ARGS),
                (6, CULL_VISIBLE),
                (7, CULL_OCCLUDED),
                (8, CULL_COUNTERS),
                (9, CULL_POST_ARGS),
                (10, CULL_STATUS),
            ],
            CullKind::Hzb => &[(0, CULL_UNIFORMS), (11, VIS_BUFFER), (12, CULL_HZB)],
            CullKind::Post => &[
                (0, CULL_UNIFORMS),
                (1, FRAME_ANCHORS),
                (2, CLUSTER_HEADERS),
                (3, CULL_CANDIDATES),
                (4, CULL_HZB),
                (5, CULL_DRAW_ARGS_POST),
                (6, CULL_VISIBLE_POST),
                (7, CULL_OCCLUDED),
                (8, CULL_COUNTERS),
                (10, CULL_STATUS),
            ],
        }
    }
}

impl Pass for CullCompute {
    fn desc(&self) -> PassDesc {
        let (name, reads, writes): (_, &'static [ResourceId], &'static [ResourceId]) = match self.kind {
            CullKind::Main => (
                "render.cull_main",
                &[CULL_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CULL_CANDIDATES, CULL_HZB, CULL_DRAW_ARGS, CULL_POST_ARGS, CULL_COUNTERS],
                // CULL_HZB is only read, declared written to stay before render.cull_hzb.
                &[CULL_HZB, CULL_DRAW_ARGS, CULL_POST_ARGS, CULL_COUNTERS, CULL_VISIBLE, CULL_OCCLUDED, CULL_STATUS],
            ),
            CullKind::Hzb => (
                "render.cull_hzb",
                // VIS_BUFFER is only read, declared written to sit between the two raster passes.
                &[CULL_UNIFORMS, VIS_BUFFER, CULL_HZB],
                &[VIS_BUFFER, CULL_HZB],
            ),
            CullKind::Post => (
                "render.cull_post",
                &[
                    CULL_UNIFORMS,
                    FRAME_ANCHORS,
                    CLUSTER_HEADERS,
                    CULL_CANDIDATES,
                    CULL_HZB,
                    CULL_OCCLUDED,
                    CULL_COUNTERS,
                    CULL_POST_ARGS,
                    CULL_DRAW_ARGS_POST,
                    CULL_STATUS,
                ],
                &[CULL_DRAW_ARGS_POST, CULL_VISIBLE_POST, CULL_STATUS],
            ),
        };
        PassDesc { name, kind: PassKind::Compute, reads, writes, max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let entries: Vec<wgpu::BindGroupEntry> =
                self.bindings().iter().map(|&(b, id)| wgpu::BindGroupEntry { binding: b, resource: r.binding(id) }).collect();
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("render.cull"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let post_args = r.buffer(CULL_POST_ARGS);
        let (n, size) = (self.count.get(), self.size);
        let kind = self.kind;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        match kind {
            CullKind::Main => {
                if n > 0 {
                    c.dispatch_workgroups(n.div_ceil(64), 1, 1);
                }
            }
            CullKind::Hzb => c.dispatch_workgroups(size.0.div_ceil(64), size.1.div_ceil(64), 1),
            CullKind::Post => c.dispatch_workgroups_indirect(post_args, 0),
        }
    }
}
