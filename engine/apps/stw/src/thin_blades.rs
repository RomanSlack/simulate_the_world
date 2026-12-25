//! `app.thin_blades`: the finished background (haze, sky, clouds) behind grass blades that cover
//! only part of a pixel. See `blade_over_far` in `shaders/app.slang`.

use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::glue::{COLOR_HDR, depth_view};
use stw_render_core::vis::VIS_DEPTH;

const FINISHED: ResourceId = ResourceId::Shared("app.finished");

/// Copies `color.hdr`: a pass cannot read its own target. Declared as writing it too, so the graph
/// keeps it between the passes around it.
struct Copy(wgpu::Extent3d);

impl Pass for Copy {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "app.thin_blades_copy", kind: PassKind::Copy, reads: &[COLOR_HDR], writes: &[FINISHED, COLOR_HDR], max_dispatches: 0 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        ctx.encoder().copy_texture_to_texture(r.texture(COLOR_HDR).as_image_copy(), r.texture(FINISHED).as_image_copy(), self.0);
    }
}

struct Draw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for Draw {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "app.thin_blades",
            kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }),
            reads: &[FINISHED, VIS_DEPTH, stw_grass::GRASS_SURFACE],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = depth_view(r.texture(VIS_DEPTH));
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("app.thin_blades"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&depth) },
                    wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(r.view(stw_grass::GRASS_SURFACE)) },
                    wgpu::BindGroupEntry { binding: 40, resource: wgpu::BindingResource::TextureView(r.view(FINISHED)) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

/// Registers both passes; call after the clouds and before the temporal filter. `params`: the
/// resolve's uniform.
pub fn register(gpu: &GpuContext, graph: &mut FrameGraph, module: &wgpu::ShaderModule, params: &wgpu::Buffer, w: u32, h: u32) {
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let format = wgpu::TextureFormat::Rgba16Float;
    graph.import_texture(
        FINISHED,
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(FINISHED.name()),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }),
    );
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("app.thin_blades"),
        layout: None,
        vertex: wgpu::VertexState { module, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("thin_blades_fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::COLOR })],
        }),
        multiview_mask: None,
        cache: None,
    });
    graph.add_pass(Box::new(Copy(size)));
    graph.add_pass(Box::new(Draw { pipeline, params: params.clone(), bind: None }));
}
