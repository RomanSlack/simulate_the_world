//! The reconstruction network of ADR 0164 (proposed, off by default) and the tap its training
//! pairs are captured from (`src/capture.rs`).

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::glue;

/// `render.taau`'s input, kept before the pass overwrites it.
pub const TAP: ResourceId = ResourceId::Shared("neural.cur");

/// Copies `color.hdr` to [`TAP`]; registered just before `render.taau`.
pub struct Tap;

impl Tap {
    pub fn register(graph: &mut FrameGraph, gpu: &GpuContext, w: u32, h: u32) {
        use wgpu::TextureUsages as U;
        graph.import_texture(TAP, glue::texture(gpu, TAP.name(), w, h, wgpu::TextureFormat::Rgba16Float, U::COPY_DST | U::COPY_SRC));
        graph.add_pass(Box::new(Tap));
    }
}

impl Pass for Tap {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "neural.tap", kind: PassKind::Copy, reads: &[glue::COLOR_HDR], writes: &[TAP], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let (src, dst) = (ctx.resources.texture(glue::COLOR_HDR), ctx.resources.texture(TAP));
        ctx.encoder().copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), dst.size());
    }
}
