//! The work counters against work counted by hand, on the software adapter (no GPU needed).
//! With `STW_TEST_GPU=1` on the real one.

use stw_render_core::testing::BusyPass;
use stw_render_core::{
    ColorTarget, ContextDesc, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, register_pass,
};

const T: ResourceId = ResourceId::Shared("test.target");
const U: ResourceId = ResourceId::Shared("test.target2");
const B: ResourceId = ResourceId::Shared("test.buffer");
const W: u32 = 1920;
const H: u32 = 1080;

const WGSL: &str = "
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f { return fract(p / 64.0); }";

fn full_screen(gpu: &GpuContext) -> wgpu::RenderPipeline {
    let m = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(WGSL.into()) });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &m,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

struct Full(wgpu::RenderPipeline);
impl Pass for Full {
    fn desc(&self) -> PassDesc {
        const C: &[ColorTarget] = &[ColorTarget { id: T, clear: None }];
        PassDesc { name: "test.full", kind: PassKind::Raster(RasterTargets { color: C, depth: None }), reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut r = ctx.raster();
        r.set_pipeline(&self.0);
        r.draw(0..3, 0..1);
    }
}

/// A copy pass that opens its own render pass, copies, clears and uploads.
struct Nested(wgpu::RenderPipeline);
impl Pass for Nested {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "test.nested", kind: PassKind::Copy, reads: &[T], writes: &[U, B], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        ctx.gpu.queue.write_buffer(r.buffer(B), 0, &[7; 64]);
        let enc = ctx.encoder();
        enc.clear_buffer(r.buffer(B), 0, Some(32));
        for _ in 0..2 {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: r.view(U),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            p.set_pipeline(&self.0);
            p.set_scissor_rect(0, 0, 100, 10);
            p.draw(0..3, 0..1);
        }
        enc.copy_texture_to_texture(r.texture(T).as_image_copy(), r.texture(U).as_image_copy(), r.texture(T).size());
    }
}

#[test]
fn counts_match_work_counted_by_hand() {
    let base = if std::env::var_os("STW_TEST_GPU").is_some() { ContextDesc::reference() } else { ContextDesc::software() };
    let desc = ContextDesc { optional: base.optional | wgpu::Features::PIPELINE_STATISTICS_QUERY, ..base };
    let gpu = match GpuContext::new(&desc) {
        Err(e) if e.contains("no Software adapter") => return eprintln!("SKIP, nothing was tested: {e}"),
        r => r.expect("adapter"),
    };
    let mut g = FrameGraph::new(&gpu, 8);
    g.enable_counters(&gpu);
    for id in [T, U] {
        g.import_texture(
            id,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
    }
    g.import_buffer(
        B,
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4096,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    register_pass(&mut g, Box::new(Full(full_screen(&gpu))));
    register_pass(&mut g, Box::new(Nested(full_screen(&gpu))));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.busy", B, &[B], &[B], 1024, 4)));
    for _ in 0..5 {
        g.run_frame(&gpu).unwrap();
        g.drain_timings();
    }
    g.finish(&gpu);
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
    let t = g.counters().unwrap();
    assert_eq!(t["frames"], 5);
    let row = |n: &str| t["passes"].as_array().unwrap().iter().find(|p| p["pass"] == n).unwrap().clone();
    let (full, nested, busy) = (row("test.full"), row("test.nested"), row("test.busy"));
    let px = (W * H) as u64;
    let is = |r: &serde_json::Value, f: &str, n: u64| assert_eq!(r[f]["p50"], n, "{} {f}", r["pass"]);
    is(&full, "attachment_bytes", px * 4);
    is(&full, "attachment_load_bytes", px * 4);
    is(&full, "target_pixels", px);
    is(&full, "draws", 1);
    is(&nested, "draws", 2);
    is(&nested, "attachment_bytes", 2 * px * 4);
    is(&nested, "attachment_load_bytes", 0);
    is(&nested, "copy_bytes", px * 4);
    is(&nested, "clear_bytes", 32);
    is(&nested, "upload_bytes", 64);
    is(&busy, "dispatches", 1);
    is(&t["frame"], "upload_bytes", 64);
    is(&t["frame"], "other_submits", 0);
    assert_eq!(nested["raw_encoder"], false);
    assert_eq!(nested["frames"], 5);
    if t["pipeline_statistics"] == false {
        eprintln!("SKIP the shader counts: {} has no pipeline statistics", t["gpu"]);
        assert!(full["fragment_invocations"].is_null());
        return;
    }
    is(&full, "vertex_invocations", 3);
    is(&full, "clip_triangles_in", 1);
    is(&full, "fragment_invocations", px);
    is(&nested, "fragment_invocations", 2 * 1000);
    // 1024 elements in groups of 256.
    is(&busy, "compute_invocations", 1024);
}
