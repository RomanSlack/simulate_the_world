//! `trees_broadleaf.sun_range`: highest and lowest depth around every 4 x 4 texels of the fine sun
//! map (`shaders/sun_range.slang`), after every caster of every layer is drawn. The reader
//! (`shaders/plant_sun.slang`) ends after one load where nothing or everything is covered, and
//! else loads only the texels that the sun's disc can reach (ADR 0135).

use std::cell::Cell;
use std::rc::Rc;

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::pass::{SHADOW_N, SUN_NEAR};

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sun_range.spv"));
/// x highest, y lowest depth, 0 empty.
pub const SUN_RANGE: ResourceId = ResourceId::Shared("trees_broadleaf.sun_range");
/// Tiles along an edge.
pub const RANGE_N: u32 = SHADOW_N / 4;

struct RangePass {
    pipe: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
    night: Rc<Cell<bool>>,
}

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

pub fn bind(gpu: &GpuContext, pipe: &wgpu::ComputePipeline, map: &wgpu::TextureView, range: &wgpu::TextureView) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(SUN_RANGE.name()),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(map) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(range) },
        ],
    })
}

pub fn texture(gpu: &GpuContext) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(SUN_RANGE.name()),
        size: wgpu::Extent3d { width: RANGE_N, height: RANGE_N, depth_or_array_layers: 1 },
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
pub(crate) fn add(gpu: &GpuContext, graph: &mut FrameGraph, night: &Rc<Cell<bool>>) {
    let tex = texture(gpu);
    if std::env::var("STW_PLANT_SUN_TILES").as_deref() == Ok("0") {
        let any = [1.0f32, 0.0].repeat((RANGE_N * RANGE_N) as usize);
        gpu.queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&any),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * RANGE_N), rows_per_image: None },
            tex.size(),
        );
    } else {
        graph.add_pass(Box::new(RangePass { pipe: pipeline(gpu), bind: None, night: night.clone() }));
    }
    graph.import_texture(SUN_RANGE, tex);
}

impl Pass for RangePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "trees_broadleaf.sun_range", kind: PassKind::Compute, reads: &[SUN_NEAR], writes: &[SUN_RANGE], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.night.get() {
            return; // the resolve reads no tile without sun
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            self.bind = Some((ctx.generation, bind(ctx.gpu, &self.pipe, r.view(SUN_NEAR), r.view(SUN_RANGE))));
        }
        let mut e = ctx.compute();
        e.set_pipeline(&self.pipe);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.dispatch_workgroups(RANGE_N / 8, RANGE_N / 8, 1);
    }
}
