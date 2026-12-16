//! Depth-order ladder (render-core-0007): bench scene `bench/scenes/render-core/depth-ladder`.
//!
//! One pair of parallel surfaces per decade of camera distance d, from 10^7 m to
//! 10^-5 m, the far one `separation` x d behind the near one, drawn through the real
//! path: f64 ECEF anchors, [`stw_core_coords::rel`] to camera-relative f32,
//! [`stw_core_coords::view_proj_rte`] (reversed-Z infinite projection), the visibility
//! raster pass and its 64-bit `atomicMax`. The far surface gets the larger cluster id,
//! so an exact depth tie also resolves to the wrong surface.
//!
//! `render.depth_order_errors` counts pixels inside the near surface (edges excluded)
//! where the far surface won. Pixels that show nothing (clipped by the near plane) are
//! counted separately as `missing`.
//!
//! Fault injections prove the test can fail: [`LadderConfig::conventional_depth`]
//! rounds the depth to what a conventional float depth buffer keeps (z = 1 - near/w,
//! spacing 2^-24 near 1), [`LadderConfig::f32_subtraction`] forms the camera-relative
//! offset in f32 instead of f64.

use glam::{DVec3, UVec2};
use stw_core_coords::{Anchor, AnchorOwner, CameraState};

use crate::graph::{DepthTarget, FrameGraph, Pass, PassContext, PassDesc, PassKind, RasterTargets};
use crate::vis::{self, ClusterHeader, ClusterSet};
use crate::GpuContext;

/// Decades of camera distance in the ladder: 10^7 m down to 10^-5 m.
pub const DECADES: std::ops::RangeInclusive<i32> = -5..=7;
/// Camera position: on the equator at the WGS84 semi-major axis, so every decade goes
/// through the f64 ECEF to f32 crossing the engine uses.
const ORIGIN_ECEF: DVec3 = DVec3::new(6_378_137.0, 0.0, 0.0);

/// One run of the ladder.
#[derive(Clone, Copy, Debug)]
pub struct LadderConfig {
    /// Gap between the surfaces as a fraction of the camera distance (task: 0.001).
    pub separation: f64,
    /// Near plane as a fraction of the camera distance (task: 0.05). `None`: the engine
    /// policy, [`stw_core_coords::near_plane`] (5%, clamped to [1e-7 m, 50 m]).
    pub near_fraction: Option<f64>,
    /// Fault injection: emulate a conventional float depth buffer.
    pub conventional_depth: bool,
    /// Fault injection: camera-relative offsets formed in f32.
    pub f32_subtraction: bool,
}

impl Default for LadderConfig {
    fn default() -> Self {
        Self { separation: 1e-3, near_fraction: Some(0.05), conventional_depth: false, f32_subtraction: false }
    }
}

/// Result for one decade.
#[derive(Clone, Copy, Debug, Default)]
pub struct DecadeResult {
    pub exponent: i32,
    pub distance_m: f64,
    pub near_m: f64,
    /// Interior pixels of the near surface that were checked.
    pub compared_px: u64,
    /// `render.depth_order_errors` for this decade.
    pub wrong_order_px: u64,
    pub missing_px: u64,
}

/// The two surfaces of decade `exponent` and the camera-relative view-projection.
/// Cluster 0 is the near surface (half-size 0.25 d), cluster 1 the far one (0.3 d).
pub fn decade_scene(exponent: i32, cfg: &LadderConfig, width: u32, height: u32) -> (ClusterSet, glam::Mat4, CameraState) {
    let d = 10f64.powi(exponent);
    let near = cfg.near_fraction.map_or_else(|| stw_core_coords::near_plane(d), |f| f * d);
    // Camera above the origin looking down -X (towards the Earth's centre).
    let cam = CameraState::look_to(
        ORIGIN_ECEF + DVec3::X * d,
        -DVec3::X,
        DVec3::Z,
        60f64.to_radians(),
        UVec2::new(width, height),
        near,
    );
    let mut set = ClusterSet::default();
    for (k, (dist, half)) in [(d, 0.25 * d), (d * (1.0 + cfg.separation), 0.3 * d)].into_iter().enumerate() {
        let anchor = Anchor { origin: cam.pos - DVec3::X * dist, basis: glam::DMat3::IDENTITY, owner: AnchorOwner::Free };
        let rel = if cfg.f32_subtraction {
            anchor.origin.as_vec3() - cam.pos.as_vec3()
        } else {
            stw_core_coords::rel(&anchor, &cam)
        };
        set.headers.push(ClusterHeader {
            anchor_slot: k as u32,
            radius: (half * std::f64::consts::SQRT_2) as f32,
            vertex_offset: set.vertices.len() as u32,
            vertex_count: 81,
            index_offset: 0,
            triangle_count: 128,
            material_id: k as u16 + 1,
            ..Default::default()
        });
        set.anchors.push(rel.extend(0.0).to_array());
        for j in 0..9 {
            for i in 0..9 {
                let (y, z) = ((i as f64 / 4.0 - 1.0) * half, (j as f64 / 4.0 - 1.0) * half);
                set.vertices.push([0.0, y as f32, z as f32, 0.0]);
            }
        }
    }
    set.triangles = crate::scene::grid_triangles();
    (set, stw_core_coords::view_proj_rte(&cam), cam)
}

/// Renders every decade of the ladder at `width` x `height` and counts errors.
pub fn run(gpu: &GpuContext, cfg: &LadderConfig, width: u32, height: u32) -> Vec<DecadeResult> {
    let mut g = FrameGraph::new(gpu, 8);
    vis::create_resources(&mut g, gpu, width, height);
    g.add_pass(Box::new(vis::VisClear));
    if cfg.conventional_depth {
        g.add_pass(Box::new(ConventionalRaster::new(gpu)));
    } else {
        g.add_pass(Box::new(vis::VisRasterHw::new(gpu, None)));
    }
    let mut out = Vec::new();
    for e in DECADES.rev() {
        let (set, view_proj, cam) = decade_scene(e, cfg, width, height);
        vis::upload_clusters(&mut g, gpu, &set);
        vis::write_uniforms(&g, gpu, view_proj, width, height, 0);
        g.run_frame(gpu).expect("frame");
        let got = vis::read_vis_buffer(&mut g, gpu);
        // Footprint of the near surface alone, from the exact CPU rasterizer.
        let near_only = ClusterSet {
            headers: set.headers[..1].to_vec(),
            vertices: set.vertices.clone(),
            triangles: set.triangles.clone(),
            anchors: set.anchors.clone(),
        };
        let (reference, _) = vis::cpu_reference(&near_only, view_proj, width, height);
        let mut r = DecadeResult { exponent: e, distance_m: 10f64.powi(e), near_m: cam.near, ..Default::default() };
        let (w, h) = (width as usize, height as usize);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let interior = (-1i64..=1).all(|dy| {
                    (-1i64..=1).all(|dx| reference[(y as i64 + dy) as usize * w + (x as i64 + dx) as usize] != 0)
                });
                if !interior {
                    continue;
                }
                r.compared_px += 1;
                let v = got[y * w + x];
                if v == 0 {
                    r.missing_px += 1;
                } else if (v as u32) >> 7 != 0 {
                    r.wrong_order_px += 1;
                }
            }
        }
        out.push(r);
    }
    assert!(gpu.take_errors().is_empty(), "{:?}", gpu.take_errors());
    out
}

/// Fault injection: the visibility raster with depth rounded as a conventional float
/// depth buffer stores it, and no hardware depth test (which would hide the fault).
struct ConventionalRaster {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl ConventionalRaster {
    fn new(gpu: &GpuContext) -> Self {
        let vm = gpu.shader_module("vis_raster", crate::spirv::VIS_RASTER);
        let fm = gpu.shader_module("ladder_fault", crate::spirv::LADDER_FAULT);
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ladder.conventional"),
            layout: None,
            vertex: wgpu::VertexState { module: &vm, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fm,
                entry_point: Some("fs_conventional_depth"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, bind: None }
    }
}

impl Pass for ConventionalRaster {
    fn desc(&self) -> PassDesc {
        use vis::*;
        PassDesc {
            name: "ladder.raster_conventional",
            kind: PassKind::Raster(RasterTargets { color: &[], depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) }),
            reads: &[FRAME_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, VIS_BUFFER],
            writes: &[VIS_BUFFER],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        use vis::*;
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let ids = [FRAME_UNIFORMS, FRAME_ANCHORS, CLUSTER_HEADERS, CLUSTER_VERTICES, CLUSTER_TRIANGLES, VIS_BUFFER];
            let entries: Vec<wgpu::BindGroupEntry> =
                ids.iter().enumerate().map(|(i, id)| wgpu::BindGroupEntry { binding: i as u32, resource: r.binding(*id) }).collect();
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ladder.raster_conventional"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut p = ctx.raster();
        p.set_pipeline(&self.pipeline);
        p.set_bind_group(0, bg, &[]);
        p.draw(0..vis::MAX_TRIANGLES * 3, 0..2);
    }
}
