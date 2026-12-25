//! `app.blade_haze` (raster, two draws): the haze of the far ground or sky seen between
//! grass blades, which `atmosphere.composite` cannot give them (shaders/blade_haze.slang).
use stw_atmosphere::sky_pass::{CONSUMER_READS, consumer_bind_group, consumer_layout};
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{ColorTarget, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::glue::{COLOR_HDR, depth_view, texture};

pub const PASS: &str = "app.blade_haze";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/blade_haze.spv"));
const TARGET: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }];

pub struct BladeHaze {
    pipelines: [wgpu::RenderPipeline; 2],
    layouts: [wgpu::BindGroupLayout; 2],
    /// Stands in for the tree surface when there are no trees.
    no_trees: Option<wgpu::TextureView>,
    reads: &'static [ResourceId],
    bind: Option<(u64, [wgpu::BindGroup; 2])>,
}

impl BladeHaze {
    /// Register after `atmosphere.composite`.
    pub fn new(gpu: &GpuContext, trees: bool) -> Self {
        let dev = &gpu.device;
        let own: Vec<_> = (0..4)
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            })
            .collect();
        let layouts = [consumer_layout(dev), dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(PASS), entries: &own })];
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(PASS), bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1])], ..Default::default() });
        let module = gpu.shader_module(PASS, SPIRV);
        use wgpu::BlendFactor as F;
        let pipelines = [("haze_mul_fs", F::Zero, F::Src), ("haze_add_fs", F::One, F::One)].map(|(entry, src_factor, dst_factor)| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("haze_vs"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add },
                            alpha: wgpu::BlendComponent { src_factor: F::Zero, dst_factor: F::One, operation: wgpu::BlendOperation::Add },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let mut reads = CONSUMER_READS.to_vec();
        reads.extend([VIS_DEPTH, stw_terrain::gpu::DEPTH, stw_grass::GRASS_SURFACE]);
        if trees {
            reads.push(stw_trees_broadleaf::SURFACE);
        }
        let no_trees = (!trees).then(|| texture(gpu, "app.blade_haze.no_trees", 1, 1, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default()));
        Self { pipelines, layouts, no_trees, reads: Box::leak(reads.into_boxed_slice()), bind: None }
    }
}

impl Pass for BladeHaze {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS, kind: PassKind::Raster(RasterTargets { color: TARGET, depth: None }), reads: self.reads, writes: &[], max_dispatches: 2 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let (dv, dt) = (depth_view(r.texture(VIS_DEPTH)), depth_view(r.texture(stw_terrain::gpu::DEPTH)));
            let trees = self.no_trees.as_ref().unwrap_or_else(|| r.view(stw_trees_broadleaf::SURFACE));
            let entries: Vec<_> = [&dv, &dt, r.view(stw_grass::GRASS_SURFACE), trees]
                .into_iter()
                .zip(0..)
                .map(|(v, binding)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) })
                .collect();
            let own = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS), layout: &self.layouts[1], entries: &entries });
            self.bind = Some((ctx.generation, [consumer_bind_group(ctx.gpu, r, &self.layouts[0]), own]));
        }
        let bind = &self.bind.as_ref().unwrap().1;
        let mut e = ctx.raster();
        for (k, bg) in bind.iter().enumerate() {
            e.set_bind_group(k as u32, bg, &[]);
        }
        for p in &self.pipelines {
            e.set_pipeline(p);
            e.draw(0..3, 0..1);
        }
    }
}
