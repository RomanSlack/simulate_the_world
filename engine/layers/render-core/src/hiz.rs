//! `render.hiz`: one small pyramid of this frame's depth, for layers that pick instances on
//! the GPU (grass, flowers) and must not draw what a ridge hides.
//!
//! [`add_hiz`] registers the pass where the terrain is in `vis.depth` and the plants are not
//! yet. A culling pass then lists [`HIZ`] in its reads, binds it as a `StructuredBuffer<uint>`
//! and calls `hiz_hides(hiz, view_proj, centre, radius)` from `shaders/hiz_test.slang`.
//!
//! It is this frame's depth, never the last one's: nothing pops in late after a turn, and an
//! instance it drops would have failed the depth test at every pixel. Layers that pick
//! instances on the CPU use [`crate::skyline`].

use crate::graph::{FrameGraph, Pass, PassContext, PassDesc, PassKind};
use crate::vis::VIS_DEPTH;
use crate::{GpuContext, ResourceId};

/// `[width, height]`, then levels 1 to 6 (blocks of 2 to 64 pixels): the smallest reversed-Z
/// depth of each block as float bits, row by row.
pub const HIZ: ResourceId = ResourceId::Shared("depth.hiz");
pub const PASS_NAME: &str = "render.hiz";

/// `STW_HIZ=0` skips the pass; its readers must then not test (the buffer is all zero, which
/// hides nothing).
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("STW_HIZ").as_deref() != Ok("0"))
}

/// Words of [`HIZ`].
pub fn words(width: u32, height: u32) -> u64 {
    2 + (1..=6).map(|k| width.div_ceil(1 << k) as u64 * height.div_ceil(1 << k) as u64).sum::<u64>()
}

/// Imports [`HIZ`] and registers the pass. Call after the pass that fills `vis.depth` with the
/// terrain and before those that read [`HIZ`].
pub fn add_hiz(graph: &mut FrameGraph, gpu: &GpuContext, width: u32, height: u32) {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("depth.hiz"),
        size: words(width, height) * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    graph.import_buffer(HIZ, buffer);
    let module = gpu.shader_module("hiz", crate::spirv::HIZ);
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(PASS_NAME),
        layout: None,
        module: &module,
        entry_point: Some("hiz_build"),
        compilation_options: Default::default(),
        cache: None,
    });
    graph.add_pass(Box::new(HizPass { pipeline, bind: None, groups: (width.div_ceil(64), height.div_ceil(64)) }));
}

struct HizPass {
    pipeline: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    groups: (u32, u32),
}

impl Pass for HizPass {
    fn desc(&self) -> PassDesc {
        // vis.depth is only read. Declared written, the pass stays where it was registered:
        // before the draws that load the depth and add plants to it.
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[VIS_DEPTH], writes: &[VIS_DEPTH, HIZ], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if !enabled() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bind = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&depth) },
                    wgpu::BindGroupEntry { binding: 1, resource: ctx.resources.binding(HIZ) },
                ],
            });
            self.bind = Some((ctx.generation, bind));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(self.groups.0, self.groups.1, 1);
    }
}
