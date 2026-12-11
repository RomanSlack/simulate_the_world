//! Q1b: one triangle BLAS, one TLAS instance, a 64x64 grid of ray queries in a
//! compute shader. Checks every ray against an analytic point-in-triangle test.

use wgpu::util::DeviceExt;

const N: u32 = 64;
const TRI: [[f32; 3]; 3] = [[-1.0, -1.0, 2.0], [1.0, -1.0, 2.0], [0.0, 1.0, 2.0]];

const SHADER: &str = r#"
enable wgpu_ray_query;

@group(0) @binding(0) var acc: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = 64u;
    let xy = (vec2<f32>(id.xy) + 0.5) / f32(n) * 3.0 - 1.5;
    var rq: ray_query;
    rayQueryInitialize(&rq, acc, RayDesc(0u, 0xFFu, 0.001, 100.0, vec3<f32>(xy, 0.0), vec3<f32>(0.0, 0.0, 1.0)));
    rayQueryProceed(&rq);
    let hit = rayQueryGetCommittedIntersection(&rq);
    var t = -1.0;
    if (hit.kind != 0u) {
        t = hit.t;
    }
    out[id.y * n + id.x] = t;
}
"#;

fn inside(x: f32, y: f32) -> bool {
    let e = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    let (d0, d1, d2) = (e(TRI[0], TRI[1]), e(TRI[1], TRI[2]), e(TRI[2], TRI[0]));
    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
}

pub fn run(inst: &wgpu::Instance) {
    let result = match crate::gpu(crate::adapter(inst), wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
        Err(e) => serde_json::json!({"status": "fails", "stage": "device", "error": e}),
        Ok(g) => test(&g),
    };
    eprintln!("ray query: {result}");
    crate::write_json("rayquery.json", &result);
}

fn test(g: &crate::Gpu) -> serde_json::Value {
    let d = &g.device;
    let verts = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("tri"),
        contents: bytemuck::cast_slice(&TRI),
        usage: wgpu::BufferUsages::BLAS_INPUT,
    });
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 3,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let blas = d.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("blas"),
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
    );
    let mut tlas = d.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("tlas"),
        max_instances: 1,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    tlas[0] = Some(wgpu::TlasInstance::from_blas_untransformed(&blas));
    let mut enc = d.create_command_encoder(&Default::default());
    enc.build_acceleration_structures(
        [&wgpu::BlasBuildEntry {
            blas: &blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &size,
                vertex_buffer: &verts,
                first_vertex: 0,
                vertex_stride: 12,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }],
        [&tlas],
    );
    g.queue.submit([enc.finish()]);
    g.wait();
    let errs = g.take_errors();
    if !errs.is_empty() {
        return serde_json::json!({"status": "fails", "stage": "acceleration structure build", "error": errs});
    }

    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("rq"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rq"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let errs = g.take_errors();
    if !errs.is_empty() {
        return serde_json::json!({"status": "fails", "stage": "shader/pipeline", "error": errs});
    }
    let bytes = (N * N * 4) as u64;
    let out = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rq out"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::AccelerationStructure(&tlas) },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(N / 8, N / 8, 1);
    }
    g.queue.submit([enc.finish()]);
    let data = g.read_buffer(&out, bytes);
    let errs = g.take_errors();
    if !errs.is_empty() {
        return serde_json::json!({"status": "fails", "stage": "dispatch", "error": errs});
    }
    let t: &[f32] = bytemuck::cast_slice(&data);

    // Compare with analytic expectation. Rays within 0.02 of an edge are
    // excluded (watertight-edge rules may legitimately differ).
    let (mut hits, mut mismatches, mut edge, mut max_t_err) = (0u32, 0u32, 0u32, 0f32);
    let mut img = image::RgbImage::new(N, N);
    for y in 0..N {
        for x in 0..N {
            let px = (x as f32 + 0.5) / N as f32 * 3.0 - 1.5;
            let py = (y as f32 + 0.5) / N as f32 * 3.0 - 1.5;
            let v = t[(y * N + x) as usize];
            let gpu_hit = v >= 0.0;
            let near_edge = [(-0.02f32, 0.0f32), (0.02, 0.0), (0.0, -0.02), (0.0, 0.02)]
                .iter()
                .any(|(dx, dy)| inside(px + dx, py + dy) != inside(px, py));
            if gpu_hit {
                hits += 1;
                max_t_err = max_t_err.max((v - 2.0).abs());
            }
            if near_edge {
                edge += 1;
            } else if gpu_hit != inside(px, py) {
                mismatches += 1;
            }
            let c = if gpu_hit { [240, 170, 60] } else { [25, 30, 45] };
            img.put_pixel(x, N - 1 - y, image::Rgb(c));
        }
    }
    let img = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Nearest);
    img.save(crate::out_dir().join("rayquery_hits.png")).unwrap();
    serde_json::json!({
        "status": if mismatches == 0 && max_t_err < 1e-4 { "works" } else { "wrong results" },
        "rays": N * N, "hits": hits, "mismatches_vs_analytic": mismatches,
        "edge_rays_excluded": edge, "max_abs_t_error": max_t_err,
    })
}
