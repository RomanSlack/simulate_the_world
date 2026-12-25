//! The reconstruction network of ADR 0164 (proposed, off by default) and the tap its training
//! pairs are captured from (`src/capture.rs`).

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::glue;

/// `render.taau`'s input, kept before the pass overwrites it.
pub const TAP: ResourceId = ResourceId::Shared("neural.cur");

/// Copies `color.hdr` to [`TAP`] just before `render.taau`. It declares a write of the colour it only
/// reads: the graph puts pure readers after every writer, which made the tap a copy of the TAA result.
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
        PassDesc { name: "neural.tap", kind: PassKind::Copy, reads: &[glue::COLOR_HDR], writes: &[glue::COLOR_HDR, TAP], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let (src, dst) = (ctx.resources.texture(glue::COLOR_HDR), ctx.resources.texture(TAP));
        ctx.encoder().copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), dst.size());
    }
}

/// `STW_NEURAL=weights.bin` (bench/neural/recon.py train): the network takes the place of
/// `render.taau`, with the same inputs, jitter and slot. Shader and layout: `shaders/neural.slang`.
pub struct Recon {
    pipelines: Vec<wgpu::ComputePipeline>,
    layout: wgpu::BindGroupLayout,
    /// The app writes [`stw_render_core::taau::TaauParams`] here, as for `render.taau`.
    params: wgpu::Buffer,
    own: wgpu::Buffer,
    weights: wgpu::Buffer,
    act: wgpu::Buffer,
    age: wgpu::Buffer,
    sampler: wgpu::Sampler,
    history: [wgpu::TextureView; 2],
    textures: [wgpu::Texture; 2],
    cur: usize,
    size: (u32, u32),
    bind: Option<(u64, [wgpu::BindGroup; 2])>,
}

/// Entry point and dispatch size: 1 full, 2 half, 4 quarter resolution.
const STAGES: [(&str, u32); 8] =
    [("nn_feat_cs", 2), ("nn_c1_cs", 2), ("nn_d1_cs", 4), ("nn_d2_cs", 4), ("nn_d3_cs", 4), ("nn_u1_cs", 2), ("nn_c2_cs", 2), ("nn_mix_cs", 1)];
/// Floats of a size "s" network: 7 layers' weights and biases.
const WEIGHTS: usize = 16 * (48 * 9 + 1) + 3 * 16 * (16 * 9 + 1) + 16 * (32 + 1) + 16 * (16 * 9 + 1) + 44 * (16 + 1);
/// Matrices, delta: the part of `TaauParams` the shader shares, then size and flip.
const SHARED: u64 = 5 * 64 + 16;

impl Recon {
    pub fn new(gpu: &GpuContext, weights: &std::path::Path, w: u32, h: u32) -> Result<Self, String> {
        use wgpu::util::DeviceExt;
        let blob = std::fs::read(weights).map_err(|e| format!("STW_NEURAL {}: {e}", weights.display()))?;
        if blob.len() != WEIGHTS * 4 {
            return Err(format!("STW_NEURAL {}: {} bytes, want {}", weights.display(), blob.len(), WEIGHTS * 4));
        }
        if !w.is_multiple_of(4) || !h.is_multiple_of(4) {
            return Err(format!("STW_NEURAL: {w} x {h} is not a multiple of 4"));
        }
        let spv = std::env::var_os("STW_NEURAL_SPV").map(|p| std::fs::read(p).expect("STW_NEURAL_SPV")); // TEMPORARY, bring-up only
        let module = gpu.shader_module("neural", spv.as_deref().unwrap_or(include_bytes!(concat!(env!("OUT_DIR"), "/neural.spv"))));
        let d = &gpu.device;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let tex = |filterable| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let buf = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let rw = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("neural"),
            entries: &[
                entry(200, buf(wgpu::BufferBindingType::Uniform)),
                entry(201, tex(false)),
                entry(202, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(203, tex(true)),
                entry(204, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(205, tex(false)),
                entry(206, buf(wgpu::BufferBindingType::Storage { read_only: true })),
                entry(207, buf(rw)),
                entry(208, buf(rw)),
                entry(209, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
            ],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("neural"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipelines = STAGES
            .iter()
            .map(|(e, _)| d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(e), layout: Some(&pl), module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None }))
            .collect();
        use wgpu::{BufferUsages as B, TextureUsages as U};
        let buffer = |label, size, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        let px = u64::from(w) * u64::from(h);
        let textures = [0, 1].map(|_| glue::texture(gpu, "neural.history", w, h, wgpu::TextureFormat::Rgba16Float, U::STORAGE_BINDING | U::TEXTURE_BINDING | U::COPY_SRC));
        Ok(Self {
            pipelines,
            layout,
            params: buffer("neural.taau_params", std::mem::size_of::<stw_render_core::taau::TaauParams>() as u64, B::UNIFORM | B::COPY_DST | B::COPY_SRC),
            own: buffer("neural.params", SHARED + 32, B::UNIFORM | B::COPY_DST),
            weights: d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("neural.weights"), contents: &blob, usage: B::STORAGE }),
            act: buffer("neural.activations", px / 4 * 33 * 8, B::STORAGE),
            age: buffer("neural.age", px * 8, B::STORAGE),
            sampler: d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            history: [0, 1].map(|i| textures[i].create_view(&Default::default())),
            textures,
            cur: 0,
            size: (w, h),
            bind: None,
        })
    }

    /// Where the app writes `TaauParams` every frame.
    pub fn params(&self) -> wgpu::Buffer {
        self.params.clone()
    }
}

impl Pass for Recon {
    fn desc(&self) -> PassDesc {
        // copy kind, like render.taau: compute into its own history, then back over the colour
        PassDesc {
            name: "neural.recon",
            kind: PassKind::Copy,
            reads: &[glue::COLOR_HDR, stw_render_core::vis::VIS_DEPTH, stw_render_core::taau::MOTION],
            writes: &[glue::COLOR_HDR],
            max_dispatches: STAGES.len() as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = r.texture(stw_render_core::vis::VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = |cur: usize| {
                use wgpu::BindingResource::TextureView as T;
                let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
                ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("neural"),
                    layout: &self.layout,
                    entries: &[
                        e(200, self.own.as_entire_binding()),
                        e(201, T(r.view(glue::COLOR_HDR))),
                        e(202, T(&depth)),
                        e(203, T(&self.history[1 - cur])),
                        e(204, wgpu::BindingResource::Sampler(&self.sampler)),
                        e(205, T(r.view(stw_render_core::taau::MOTION))),
                        e(206, self.weights.as_entire_binding()),
                        e(207, self.act.as_entire_binding()),
                        e(208, self.age.as_entire_binding()),
                        e(209, T(&self.history[cur])),
                    ],
                })
            };
            self.bind = Some((ctx.generation, [bg(0), bg(1)]));
        }
        let cur = self.cur;
        self.cur = 1 - cur;
        let (w, h) = self.size;
        // flip.x: the half of the age buffer written this frame
        ctx.gpu.queue.write_buffer(&self.own, SHARED + 16, bytemuck::bytes_of(&[cur as u32, 0, 0, 0]));
        let dst = r.texture(glue::COLOR_HDR);
        let enc = ctx.encoder();
        enc.copy_buffer_to_buffer(&self.params, 0, &self.own, 0, SHARED);
        // TaauParams.params = (blend, reset, w, h); this shader wants (w, h, gain, reset)
        enc.copy_buffer_to_buffer(&self.params, SHARED + 8, &self.own, SHARED, 8);
        enc.copy_buffer_to_buffer(&self.params, SHARED + 4, &self.own, SHARED + 12, 4);
        enc.copy_buffer_to_buffer(&self.params, SHARED + 28, &self.own, SHARED + 8, 4);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("neural.recon"), timestamp_writes: None });
            pass.set_bind_group(0, &self.bind.as_ref().unwrap().1[cur], &[]);
            for (p, (_, div)) in self.pipelines.iter().zip(STAGES) {
                pass.set_pipeline(p);
                pass.dispatch_workgroups((w / div).div_ceil(8), (h / div).div_ceil(8), 1);
            }
        }
        enc.copy_texture_to_texture(self.textures[cur].as_image_copy(), dst.as_image_copy(), dst.size());
    }
}

#[cfg(test)]
mod tests {
    /// The buffer the shader reads is as long as its last weight offset says.
    #[test]
    fn weight_count_matches_the_shader_layout() {
        let conv = |taps: usize, groups_in: usize| 4 + taps * groups_in * 16;
        let vec4s = conv(9, 12) + 3 * conv(9, 4) + conv(1, 8) + conv(9, 4) + 11 + 4 * 44;
        assert_eq!(super::WEIGHTS, vec4s * 4);
        assert!(super::WEIGHTS * 4 < 1_000_000);
    }
}
