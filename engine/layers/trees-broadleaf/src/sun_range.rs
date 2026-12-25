//! `trees_broadleaf.sun_range`: highest and lowest depth around every 4 x 4 texels of the two sun
//! maps (`shaders/sun_range.slang`), after every caster of every layer is drawn. The reader
//! (`shaders/plant_sun.slang`) ends after one load where nothing or everything is covered, and
//! else loads only the texels that the sun's disc can reach (ADR 0135).

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::pass::{SHADOW_N, SUN_DEPTH, SUN_NEAR};

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sun_range.spv"));
/// Layer 0: the 25 cm map, layer 1: the fine map. x highest, y lowest, 0 empty.
pub const SUN_RANGE: ResourceId = ResourceId::Shared("trees_broadleaf.sun_range");
/// Tiles along an edge.
pub const RANGE_N: u32 = SHADOW_N / 4;

struct RangePass {
    pipe: wgpu::ComputePipeline,
    bind: Option<(u64, [wgpu::BindGroup; 2])>,
}

/// The pass's pipeline.
pub fn pipeline(gpu: &GpuContext) -> wgpu::ComputePipeline {
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(SUN_RANGE.name()),
        layout: None,
        module: &gpu.shader_module("trees_broadleaf.sun_range", SPIRV),
        entry_point: Some("range_cs"),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// Tiles of `map` into layer `layer` of `range`.
pub fn bind(gpu: &GpuContext, pipe: &wgpu::ComputePipeline, map: &wgpu::TextureView, range: &wgpu::Texture, layer: u32) -> wgpu::BindGroup {
    let out = range.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: layer,
        array_layer_count: Some(1),
        ..Default::default()
    });
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(SUN_RANGE.name()),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(map) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&out) },
        ],
    })
}

pub fn texture(gpu: &GpuContext) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(SUN_RANGE.name()),
        size: wgpu::Extent3d { width: RANGE_N, height: RANGE_N, depth_or_array_layers: 2 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg32Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// STW_PLANT_SUN_TILES=0: tiles that promise nothing (highest 1, lowest 0), so every lookup loads
/// the full kernel. The same picture at the old cost.
pub(crate) fn add(gpu: &GpuContext, graph: &mut FrameGraph) {
    let tex = texture(gpu);
    if std::env::var("STW_PLANT_SUN_TILES").as_deref() == Ok("0") {
        let any = [1.0f32, 0.0].repeat((RANGE_N * RANGE_N * 2) as usize);
        gpu.queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&any),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * RANGE_N), rows_per_image: Some(RANGE_N) },
            tex.size(),
        );
    } else {
        graph.add_pass(Box::new(RangePass { pipe: pipeline(gpu), bind: None }));
    }
    graph.import_texture(SUN_RANGE, tex);
}

impl Pass for RangePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "trees_broadleaf.sun_range", kind: PassKind::Compute, reads: &[SUN_DEPTH, SUN_NEAR], writes: &[SUN_RANGE], max_dispatches: 2 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let mk = |id, layer| bind(ctx.gpu, &self.pipe, r.view(id), r.texture(SUN_RANGE), layer);
            self.bind = Some((ctx.generation, [mk(SUN_DEPTH, 0), mk(SUN_NEAR, 1)]));
        }
        let mut e = ctx.compute();
        e.set_pipeline(&self.pipe);
        for b in &self.bind.as_ref().unwrap().1 {
            e.set_bind_group(0, b, &[]);
            e.dispatch_workgroups(RANGE_N / 8, RANGE_N / 8, 1);
        }
    }
}
