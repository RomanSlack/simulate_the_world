//! Synthetic GPU workloads for tests and benches (not for engine use).

use crate::graph::{Pass, PassContext, PassDesc, PassKind, ResourceId, TransientDesc};
use crate::{FrameGraph, GpuContext};

/// A compute pass that runs `iterations` hash steps on each of `count` u32 elements of
/// `target`, `dispatches` times. GPU time scales linearly with `iterations * count`.
pub struct BusyPass {
    name: &'static str,
    target: ResourceId,
    reads: &'static [ResourceId],
    writes: &'static [ResourceId],
    count: u32,
    pub dispatches: u32,
    pub max_dispatches: u32,
    pipeline: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl BusyPass {
    /// `reads` and `writes` are declared as given; `target` (the buffer it really
    /// modifies) must be among `writes`.
    pub fn new(
        gpu: &GpuContext,
        name: &'static str,
        target: ResourceId,
        reads: &'static [ResourceId],
        writes: &'static [ResourceId],
        count: u32,
        iterations: u32,
    ) -> Self {
        assert!(writes.contains(&target), "BusyPass {name}: target must be declared as written");
        let m = gpu.shader_module("busy", crate::spirv::BUSY);
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: None,
            module: &m,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seed = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        gpu.queue.write_buffer(&params, 0, bytemuck::cast_slice(&[iterations, count, seed, 0]));
        Self { name, target, reads, writes, count, dispatches: 1, max_dispatches: 8, pipeline, params, bind: None }
    }

    /// Size in bytes of the buffer a `BusyPass` over `count` elements needs.
    pub fn buffer_desc(count: u32) -> TransientDesc {
        TransientDesc::Buffer { size: count as u64 * 4, usage: wgpu::BufferUsages::STORAGE }
    }

    /// Creates a storage buffer for `count` elements and imports it as `id` (Shared).
    pub fn import_buffer(graph: &mut FrameGraph, gpu: &GpuContext, id: ResourceId, count: u32) {
        graph.import_buffer(
            id,
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(id.name()),
                size: count as u64 * 4,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        );
    }
}

impl Pass for BusyPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: self.name,
            kind: PassKind::Compute,
            reads: self.reads,
            writes: self.writes,
            max_dispatches: self.max_dispatches,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(self.name),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: ctx.resources.binding(self.target) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let groups = self.count.div_ceil(256);
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        for _ in 0..self.dispatches {
            c.dispatch_workgroups(groups, 1, 1);
        }
    }
}
