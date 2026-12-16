//! Q1c: one meshlet (mesh shader, no task shader) drawing one triangle into an
//! offscreen target, read back and checked pixel by pixel.

const W: u32 = 256;

const SHADER: &str = r#"
enable wgpu_mesh_shader;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}
struct PrimitiveOutput {
    @builtin(triangle_indices) indices: vec3<u32>,
}
struct MeshOutput {
    @builtin(vertices) vertices: array<VertexOutput, 3>,
    @builtin(primitives) primitives: array<PrimitiveOutput, 1>,
    @builtin(vertex_count) vertex_count: u32,
    @builtin(primitive_count) primitive_count: u32,
}
var<workgroup> mesh_output: MeshOutput;

const positions = array(vec2<f32>(0.0, 0.8), vec2<f32>(-0.8, -0.8), vec2<f32>(0.8, -0.8));

@mesh(mesh_output)
@workgroup_size(32)
fn ms_main(@builtin(local_invocation_id) tid: vec3<u32>) {
    if tid.x == 0u {
        mesh_output.vertex_count = 3u;
        mesh_output.primitive_count = 1u;
        mesh_output.primitives[0].indices = vec3<u32>(0u, 1u, 2u);
    }
    if tid.x < 3u {
        mesh_output.vertices[tid.x].position = vec4<f32>(positions[tid.x], 0.0, 1.0);
        mesh_output.vertices[tid.x].color = vec4<f32>(0.2, 0.9, 0.4, 1.0);
    }
}

@fragment
fn fs_main(v: VertexOutput) -> @location(0) vec4<f32> {
    return v.color;
}
"#;

pub fn run(inst: &wgpu::Instance) {
    let result = match crate::gpu(crate::adapter(inst), wgpu::Features::EXPERIMENTAL_MESH_SHADER) {
        Err(e) => serde_json::json!({"status": "fails", "stage": "device", "error": e}),
        Ok(g) => test(&g),
    };
    eprintln!("mesh shader: {result}");
    crate::write_json("mesh.json", &result);
}

fn test(g: &crate::Gpu) -> serde_json::Value {
    let d = &g.device;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("mesh"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let info = pollster::block_on(module.get_compilation_info());
    let msgs: Vec<String> = info.messages.iter().map(|m| m.message.clone()).collect();
    let pipeline = d.create_mesh_pipeline(&wgpu::MeshPipelineDescriptor {
        label: Some("mesh"),
        layout: None,
        task: None,
        mesh: wgpu::MeshState { module: &module, entry_point: Some("ms_main"), compilation_options: Default::default() },
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(fmt.into())],
        }),
        multiview: None,
        cache: None,
    });
    let errs = g.take_errors();
    if !errs.is_empty() {
        return serde_json::json!({"status": "fails", "stage": "shader/pipeline", "error": errs, "compilation_messages": msgs});
    }
    let tex = d.create_texture(&wgpu::TextureDescriptor {
        label: Some("mesh target"),
        size: wgpu::Extent3d { width: W, height: W, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: fmt,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = tex.create_view(&Default::default());
    let buf = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mesh px"),
        size: (W * W * 4) as u64,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mesh"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.draw_mesh_tasks(1, 1, 1);
    }
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None },
        },
        wgpu::Extent3d { width: W, height: W, depth_or_array_layers: 1 },
    );
    g.queue.submit([enc.finish()]);
    let px = g.read_buffer(&buf, (W * W * 4) as u64);
    let errs = g.take_errors();
    if !errs.is_empty() {
        return serde_json::json!({"status": "fails", "stage": "draw", "error": errs});
    }
    // Expected coverage: triangle area 0.5 * 1.6 * 1.6 = 1.28 of NDC area 4.
    let lit = px.chunks(4).filter(|p| p[1] > 128).count();
    let expected = (W * W) as f64 * 1.28 / 4.0;
    let img = image::RgbaImage::from_raw(W, W, px).unwrap();
    img.save(crate::out_dir().join("mesh_triangle.png")).unwrap();
    let rel = (lit as f64 - expected).abs() / expected;
    serde_json::json!({
        "status": if rel < 0.02 { "works" } else { "wrong results" },
        "lit_pixels": lit, "expected_pixels": expected.round(), "rel_error": rel,
        "compilation_messages": msgs,
    })
}
