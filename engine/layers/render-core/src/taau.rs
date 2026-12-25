//! `render.taau` (render-core-0012, ADR 0024): temporal anti-aliasing. Moved unchanged from
//! apps/stw's `app.taa` (valley-view-0002); upscaling (`render_scale` < 1) is a follow-up.
//! Passes that draw moving things write [`MOTION`] (ADR 0100): the NDC offset from this frame to
//! the last caused by the object's own motion, added to the camera's motion here.
//!
//! Every layer renders with the camera rotated by [`taa_jitter`] (sub-pixel, Halton 2,3, 8 per
//! cycle). The pass reads the jittered colour and `vis.depth`, reprojects its history by camera
//! motion, clips it to the current 3 x 3 neighbourhood (YCoCg variance box) and blends. It
//! draws into its own ping-pong history and copies the result back over the colour target, so
//! the colour resource keeps its name and the passes after it are unchanged. When every later
//! reader binds [`Taau::output`] instead, the caller turns the copy off for the frame
//! ([`TaauOutput::set_copy_back`]). The caller writes [`TaauParams`] into [`Taau::params`] every
//! frame. Shader: `shaders/taau.slang`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::vis::VIS_DEPTH;
use crate::{GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

/// Pass name (the `render.taau` slot of ARCHITECTURE section 6).
pub const TAAU_PASS: &str = "render.taau";

/// `vis.motion`: NDC offset (this frame to the last) of the drawn surface's own motion.
/// Cleared to zero before the first pass that draws; written with `vis.depth`.
pub const MOTION: ResourceId = ResourceId::Shared("vis.motion");
pub const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// Creates and imports [`MOTION`] at render size.
pub fn import_motion(graph: &mut crate::FrameGraph, gpu: &GpuContext, width: u32, height: u32) {
    graph.import_texture(
        MOTION,
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(MOTION.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MOTION_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }),
    );
}

/// Per-frame parameters (std140, matches `TaaParams` in `shaders/taau.slang`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TaauParams {
    /// Unjittered camera-relative clip to position (this frame).
    pub inv_vp: [[f32; 4]; 4],
    /// Unjittered view-projection (this frame).
    pub vp: [[f32; 4]; 4],
    /// Jittered view-projection (what the layers drew with).
    pub vp_jit: [[f32; 4]; 4],
    /// Its inverse.
    pub inv_vp_jit: [[f32; 4]; 4],
    /// Last frame's unjittered view-projection.
    pub vp_prev: [[f32; 4]; 4],
    /// xyz: camera position this frame minus last frame (m), w: current weight at speed.
    pub delta: [f32; 4],
    /// x: blend weight of the current frame, y: 1 resets the history, zw: size.
    pub params: [f32; 4],
    /// x: clip box half-width (sigma), y: screen speed (px/frame) reaching the w weight, z: 1 uses
    /// [`MOTION`] (0 for A/B), w: `pre_exposure` of this frame over the last one's (the history is
    /// stored exposed).
    pub tune: [f32; 4],
    /// x: clip half-width near rest, in sigma of the history's own spread (0: off), y: screen
    /// speed (px/frame) where rest ends.
    pub rest: [f32; 4],
}

/// `rest`: off. `[3.0, 0.5]` (`tests/taau.rs`) keeps the light and sharpness of thin still things,
/// but also single sparks on far skylines, as white dots.
pub const REST: [f32; 2] = [0.0, 1.0];

/// Halton(2, 3) point `i` (from 1) as a sub-pixel offset (pixels, -0.5..0.5).
pub fn halton_jitter(i: u64) -> (f64, f64) {
    let halton = |mut i: u64, b: u64| {
        let (mut f, mut r) = (1.0, 0.0);
        while i > 0 {
            f /= b as f64;
            r += f * (i % b) as f64;
            i /= b;
        }
        r
    };
    (halton(i, 2) - 0.5, halton(i, 3) - 0.5)
}

/// The TAA jitter of frame `frame`: Halton(2, 3), 8 per cycle (UE4's sequence length).
pub fn taa_jitter(frame: u64) -> (f64, f64) {
    halton_jitter(frame % 8 + 1)
}

/// The resolved frame where the pass drew it: read this and the copy back (16 bytes moved per
/// pixel) is not needed. A pass that draws over the colour target after the TAA needs the copy.
#[derive(Clone)]
pub struct TaauOutput {
    views: [wgpu::TextureView; 2],
    /// Frame parity: history[cur] is written next, history[1 - cur] is the newest.
    cur: Arc<AtomicUsize>,
    copy_back: Arc<AtomicBool>,
}

impl TaauOutput {
    /// Whether this frame's result also goes to the colour target (the default).
    pub fn set_copy_back(&self, on: bool) {
        self.copy_back.store(on, Ordering::Relaxed);
    }
    pub fn copies_back(&self) -> bool {
        self.copy_back.load(Ordering::Relaxed)
    }
    /// The two history views; [`TaauOutput::newest`] says which one the pass drew last.
    pub fn views(&self) -> &[wgpu::TextureView; 2] {
        &self.views
    }
    /// Index of the newest result. Valid for passes recorded after `render.taau`.
    pub fn newest(&self) -> usize {
        1 - self.cur.load(Ordering::Relaxed)
    }
}

/// The `render.taau` pass over the colour resource `color` (read, then overwritten).
pub struct Taau {
    color: ResourceId,
    depth: ResourceId,
    /// `PassDesc` wants static slices: built once per pass (two ids).
    reads: &'static [ResourceId],
    writes: &'static [ResourceId],
    pipeline: wgpu::RenderPipeline,
    /// [`TaauParams`], written by the caller each frame.
    pub params: wgpu::Buffer,
    sampler: wgpu::Sampler,
    history: [wgpu::Texture; 2],
    /// Views of `history` and the frame parity, shared with later passes.
    pub output: TaauOutput,
    bind: Option<(u64, [wgpu::BindGroup; 2])>,
}

impl Taau {
    /// `color` must allow COPY_DST (the result is copied back into it); history is
    /// Rgba16Float at `w` x `h`. `depth`: `vis.depth` or a float copy of it with more in it.
    pub fn new(gpu: &GpuContext, color: ResourceId, depth: ResourceId, w: u32, h: u32) -> Self {
        use wgpu::TextureUsages as U;
        let device = &gpu.device;
        let module = gpu.shader_module(TAAU_PASS, crate::spirv::TAAU);
        let history = [0, 1].map(|i| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("render.taau.history{i}")),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        });
        let views = [history[0].create_view(&Default::default()), history[1].create_view(&Default::default())];
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("render.taau.linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(TAAU_PASS),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("taa_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("render.taau.params"),
            size: std::mem::size_of::<TaauParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let reads: &'static [ResourceId] = Box::leak(Box::new([color, depth, MOTION]));
        let writes: &'static [ResourceId] = Box::leak(Box::new([color]));
        let output = TaauOutput { views, cur: Arc::new(AtomicUsize::new(0)), copy_back: Arc::new(AtomicBool::new(true)) };
        Self { color, depth, reads, writes, pipeline, params, sampler, history, output, bind: None }
    }
}

impl Pass for Taau {
    fn desc(&self) -> PassDesc {
        // Copy kind: it opens its own render pass into the history, then may copy back.
        PassDesc { name: TAAU_PASS, kind: PassKind::Copy, reads: self.reads, writes: self.writes, max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(self.depth).create_view(&wgpu::TextureViewDescriptor { aspect: if self.depth == VIS_DEPTH { wgpu::TextureAspect::DepthOnly } else { wgpu::TextureAspect::All }, ..Default::default() });
            let bg = |prev: usize| {
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(TAAU_PASS),
                    layout: &self.pipeline.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(r.view(self.color)) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dv) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.output.views[prev]) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(r.view(MOTION)) },
                    ],
                })
            };
            // bind group k reads history[k] (written last frame when cur = 1 - k)
            self.bind = Some((ctx.generation, [bg(0), bg(1)]));
        }
        let cur = self.output.cur.load(Ordering::Relaxed);
        let bg = &self.bind.as_ref().unwrap().1[1 - cur];
        let dst = ctx.resources.texture(self.color);
        let enc = ctx.encoder();
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(TAAU_PASS),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.output.views[cur],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        }
        if self.output.copies_back() {
            enc.copy_texture_to_texture(self.history[cur].as_image_copy(), dst.as_image_copy(), dst.size());
        }
        self.output.cur.store(1 - cur, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 8-frame cycle covers the pixel evenly: offsets within +-0.5 and mean near 0.
    #[test]
    fn jitter_cycle_is_centred() {
        let pts: Vec<_> = (0..8).map(taa_jitter).collect();
        assert!(pts.iter().all(|&(x, y)| x.abs() <= 0.5 && y.abs() <= 0.5));
        let (mx, my) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / 8.0, a.1 + p.1 / 8.0));
        assert!(mx.abs() < 0.07 && my.abs() < 0.07, "mean {mx} {my}");
        assert_eq!(taa_jitter(3), taa_jitter(11));
    }
}
