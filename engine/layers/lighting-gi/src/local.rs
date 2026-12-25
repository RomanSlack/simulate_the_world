//! `lighting.local` (ADR 0115): sky visibility and one bounce of coloured light from the
//! plants, stones and ground within a few metres of every pixel, from the depth buffer and
//! this frame's own shaded colour (`shaders/local_light.slang`). It multiplies the ambient
//! part of `color.hdr` between the surface resolve and the atmosphere, so grass, leaves,
//! trunks, rock and soil drawn by different layers darken and tint each other the same way.

use stw_render_core::halfres::half_size;
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::resources::COLOR_HDR;

pub const PASS_NAME: &str = "lighting.local";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LocalUniform {
    pub inv_view_proj: [[f32; 4]; 4],
    /// rgb: mean sky radiance in `color.hdr` units (what an open white surface reflects); w: 1 on.
    pub sky: [f32; 4],
    /// xyz: camera ECEF; w: rad per pixel.
    pub camera: [f32; 4],
    /// Radius per metre of distance, min m, max m, max px.
    pub radius: [f32; 4],
    /// Thickness of ground m, of plants m, per metre of distance; w: strength of the bounce.
    pub thick: [f32; 4],
    /// Size, frame, steps per side.
    pub size: [u32; 4],
}

impl LocalUniform {
    /// Default reach and thickness for a `w` x `h` view.
    pub fn new(w: u32, h: u32, frame: u32) -> Self {
        Self { radius: [0.12, 0.25, 6.0, 160.0], thick: [0.25, 0.012, 0.002, 1.0], size: [w, h, frame, 6], ..Default::default() }
    }
}

/// Reads `color.hdr` (alpha: ambient share, + 2 on plants), `vis.depth` and the terrain normal.
pub struct LocalLight {
    reads: &'static [ResourceId],
    normal: ResourceId,
    /// In order: gather, (half resolution: ambient share and plant flag,) multiply into `color.hdr`.
    steps: Vec<Step>,
    pub params: wgpu::Buffer,
    bind: Option<(u64, Vec<wgpu::BindGroup>)>,
}

struct Step {
    pipeline: wgpu::RenderPipeline,
    /// Bindings of the shader the entry point uses.
    binds: &'static [u32],
    /// `None`: `color.hdr`.
    target: Option<wgpu::TextureView>,
}

impl LocalLight {
    /// `STW_LOCAL_HALF=1` gathers on one pixel of every 2 x 2 (ADR 0308). Off: too coarse for grass at the feet, and it needs TAA.
    pub fn new(gpu: &GpuContext, normal: ResourceId, w: u32, h: u32) -> Self {
        Self::with_half(gpu, normal, w, h, std::env::var("STW_LOCAL_HALF").is_ok_and(|v| v == "1"))
    }

    pub fn with_half(gpu: &GpuContext, normal: ResourceId, w: u32, h: u32, half: bool) -> Self {
        use wgpu::TextureFormat::{Rg8Unorm, Rgba16Float};
        let device = &gpu.device;
        let m = gpu.shader_module(PASS_NAME, crate::spirv::LOCAL_LIGHT);
        let pipeline = |fs: &str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: None,
                vertex: wgpu::VertexState { module: &m, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &m,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::{BlendComponent, BlendFactor as F, BlendOperation::Add};
        // rgb x factor; alpha back to 1 for the passes after this one.
        let multiply = wgpu::BlendState {
            color: BlendComponent { src_factor: F::Dst, dst_factor: F::Zero, operation: Add },
            alpha: BlendComponent { src_factor: F::One, dst_factor: F::Zero, operation: Add },
        };
        let target = |label, format, [width, height]: [u32; 2]| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            Some(t.create_view(&Default::default()))
        };
        let steps = if half {
            vec![
                Step { pipeline: pipeline("fs_gather_half", Rgba16Float, None), binds: &[0, 1, 2, 3], target: target("light.local", Rgba16Float, half_size(w, h)) },
                Step { pipeline: pipeline("fs_share", Rg8Unorm, None), binds: &[2], target: target("light.local_share", Rg8Unorm, [w, h]) },
                Step { pipeline: pipeline("fs_apply_half", Rgba16Float, Some(multiply)), binds: &[0, 1, 4, 5], target: None },
            ]
        } else {
            vec![
                Step { pipeline: pipeline("fs_gather", Rgba16Float, None), binds: &[0, 1, 2, 3], target: target("light.local", Rgba16Float, [w, h]) },
                Step { pipeline: pipeline("fs_apply", Rgba16Float, Some(multiply)), binds: &[0, 1, 4], target: None },
            ]
        };
        Self {
            reads: Box::leak(Box::new([COLOR_HDR, VIS_DEPTH, normal])),
            normal,
            steps,
            params: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lighting.local.params"),
                size: std::mem::size_of::<LocalUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            bind: None,
        }
    }
}

impl Pass for LocalLight {
    fn desc(&self) -> PassDesc {
        // Copy kind: it opens its own render passes (gather, then multiply into color.hdr).
        PassDesc { name: PASS_NAME, kind: PassKind::Copy, reads: self.reads, writes: &[COLOR_HDR], max_dispatches: 3 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let color = r.view(COLOR_HDR);
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = r.texture(VIS_DEPTH).create_view(&Default::default());
            let view = |i: usize| self.steps[i].target.as_ref().unwrap();
            let groups = self.steps.iter().map(|s| {
                let entries: Vec<_> = s
                    .binds
                    .iter()
                    .map(|&binding| wgpu::BindGroupEntry {
                        binding,
                        resource: match binding {
                            0 => self.params.as_entire_binding(),
                            1 => wgpu::BindingResource::TextureView(&depth),
                            2 => wgpu::BindingResource::TextureView(color),
                            3 => wgpu::BindingResource::TextureView(r.view(self.normal)),
                            n => wgpu::BindingResource::TextureView(view(n as usize - 4)),
                        },
                    })
                    .collect();
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_NAME), layout: &s.pipeline.get_bind_group_layout(0), entries: &entries })
            });
            self.bind = Some((ctx.generation, groups.collect()));
        }
        let groups = &self.bind.as_ref().unwrap().1;
        let enc = ctx.encoder();
        for (step, group) in self.steps.iter().zip(groups) {
            let load = if step.target.is_some() { wgpu::LoadOp::Clear(wgpu::Color::WHITE) } else { wgpu::LoadOp::Load };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(PASS_NAME),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: step.target.as_ref().unwrap_or(color),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&step.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
