//! Cost and equality of the standing steppe (ADR 0103) without the app: the real `materials.detail`
//! pass over ray-traced rolling ground at the vv009 and vv001 poses, with ecology's cover map.
//! Nothing else is drawn, so two versions of the shader can be compared bit by bit.
//!
//!     cargo run --release -p stw-materials --example steppe-bench -- OUT.bin [vv009|vv001] [frames]
//!
//! Prints the pass's GPU time and writes the last frame's `materials.albedo` and `materials.normal`
//! (Rgba16Float rows). With `STW_MAT_SPV=a.spv,b.spv` (needs the hook below in lib.rs) the
//! versions take turns of 16 frames, so a shared GPU treats them alike, and each is written. The hook:
//! one more `detail` pipeline per file, picked by `(frame / 16) % files` in `DetailPass::record`.

use glam::{DVec3, UVec2};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_materials::{ALBEDO, DETAIL_PASS, Materials, Mode, NORMAL, PvtConfig};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, ResourceId, TimingMode, vis::VIS_DEPTH};

/// Rolling ground (m over `BASE`) at east and north metres from the camera, here and in the shader below.
fn ground(e: f64, n: f64) -> f64 {
    0.015 * e + 1.2 * (e / 63.0 + 1.0).sin() * (n / 48.0).sin() + 0.25 * (e / 14.3).sin() * (n / 17.1 + 2.0).sin() + 0.05 * (e / 3.7).sin() * (n / 4.3).sin()
}

const BASE: f64 = 1347.0;
const TURN: u64 = 16;

const TRACE: &str = "
struct U { vp: mat4x4f, inv: mat4x4f, east: vec4f, north: vec4f, up: vec4f }
@group(0) @binding(0) var<uniform> u: U;
fn ground(e: f32, n: f32) -> f32 {
    return 0.015 * e + 1.2 * sin(e / 63.0 + 1.0) * sin(n / 48.0) + 0.25 * sin(e / 14.3) * sin(n / 17.1 + 2.0) + 0.05 * sin(e / 3.7) * sin(n / 4.3);
}
// height of the ray point over the ground; up.w: the eye over BASE
fn over(x: vec3f) -> f32 {
    let e = dot(x, u.east.xyz); let n = dot(x, u.north.xyz);
    return dot(x, u.up.xyz) + u.up.w - ground(e, n) + (e * e + n * n) / 12742000.0;
}
struct V { @builtin(position) p: vec4f, @location(0) ndc: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let q = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return V(vec4f(q, 0.0, 1.0), q);
}
struct O { @location(0) normal: vec4f, @location(1) color: vec4f, @location(2) ldr: vec4f, @builtin(frag_depth) z: f32 }
@fragment fn fs(i: V) -> O {
    let h = u.inv * vec4f(i.ndc, 0.5, 1.0);
    let v = normalize(h.xyz / h.w);
    var t = 0.5; var last = 0.0;
    for (var k = 0; k < 4000 && t < 3000.0 && over(v * t) > 0.0; k++) { last = t; t += max(0.02, t * 0.0025); }
    var o = O(vec4f(0.5, 0.5, 0.5, 1.0), vec4f(0.3, 0.3, 0.3, 1.0), vec4f(0.3, 0.3, 0.3, 1.0), 0.0);
    if (t < 3000.0) {
        for (var k = 0; k < 24; k++) { let m = 0.5 * (last + t); if (over(v * m) > 0.0) { last = m; } else { t = m; } }
        let x = v * t;
        let e = u.east.xyz; let n = u.north.xyz;
        let g = u.up.xyz + e * (over(x + e * 0.5) - over(x - e * 0.5)) + n * (over(x + n * 0.5) - over(x - n * 0.5));
        o.normal = vec4f(0.5 + 0.5 * normalize(g), 1.0);
        let q = u.vp * vec4f(x, 1.0);
        o.z = q.z / q.w;
    }
    return o;
}";

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = a.first().expect("OUT.bin").clone();
    // bench/mountains/views.json: lat, lon, heading, pitch, vertical fov, size
    let (lat, lon, heading, pitch, fov, w, h) = match a.get(1).map(String::as_str) {
        Some("vv001") => (40.604731f64, -111.93496f64, 69.551f64, -0.1f64, 11.679f64, 2816u32, 2112u32),
        _ => (40.518969, -111.900714, 60.395, -5.85, 24.184, 1920, 1440),
    };
    let frames: u64 = a.get(2).map_or(480, |v| v.parse().expect("frames"));
    let gpu = GpuContext::headless().expect("gpu");
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    let up = normal_from_geodetic(lat, lon);
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = up.cross(east);
    let eye = ground(0.0, 0.0) + 1.7;
    let pos = geodetic_to_ecef(lat, lon, BASE + eye);
    let (hd, pt) = (heading.to_radians(), pitch.to_radians());
    let dir = (north * hd.cos() + east * hd.sin()) * pt.cos() + up * pt.sin();
    let cam = CameraState::look_to(pos, dir, up, fov.to_radians(), UVec2::new(w, h), 0.1);

    let make = |label, format| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        texture_binding_view_dimension: None,
        })
    };
    use wgpu::TextureFormat as T;
    let depth = make("bench.depth", T::Depth32Float);
    let color = [make("bench.normal", T::Rgba16Float), make("bench.color", T::Rgba16Float), make("bench.ldr", T::Rgba16Float)];
    trace(&gpu, &cam, [east, north, up], eye, &color, &depth);

    let mut graph = FrameGraph::new(&gpu, 8);
    graph.timing = TimingMode::PerPass;
    let [n, c, l] = color;
    graph.import_texture(VIS_DEPTH, depth);
    graph.import_texture(ResourceId::Shared("terrain.normal"), n);
    graph.import_texture(ResourceId::Shared("terrain.color"), c);
    graph.import_texture(ResourceId::Shared("app.surface_ldr"), l);
    let m = Materials::new(&gpu, &mut graph, w, h, false, Mode::Analytic, PvtConfig::default(), &[]);
    let foot = geodetic_to_ecef(lat, lon, 0.0);
    m.set_ground(std::sync::Arc::new(move |face, i, j, _| {
        let n = stw_planet_shape::cube::finest_to_normal(face, i, j);
        let (la, lo, _) = ecef_to_geodetic(geodetic_to_ecef(n.z.asin(), n.y.atan2(n.x), 0.0));
        let x = geodetic_to_ecef(la, lo, 0.0) - foot;
        (BASE + ground(x.dot(east), x.dot(north)), n)
    }));
    let sun = (up * 0.82 + east * 0.35 - north * 0.45).normalize();
    let kinds = std::env::var("STW_MAT_SPV").map_or(1, |v| v.split(',').count()) as u64;
    let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench.read"),
        size: w as u64 * h as u64 * 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut ms = vec![Vec::new(); kinds as usize];
    let t0 = std::time::Instant::now();
    for f in 0..frames {
        m.set_frame(&gpu, &cam, sun, None);
        graph.run_frame(&gpu).expect("frame");
        m.after_frame();
        if f == 0 {
            println!("first frame {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
        }
        if f % 4 == 3 {
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        // the last turn of each version is kept
        if f % TURN == TURN - 1 && f + kinds * TURN >= frames {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            for (k, id) in [ALBEDO, NORMAL].into_iter().enumerate() {
                let layout = wgpu::TexelCopyBufferLayout { offset: k as u64 * w as u64 * h as u64 * 8, bytes_per_row: Some(w * 8), rows_per_image: Some(h) };
                enc.copy_texture_to_buffer(graph.resources().texture(id).as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &read, layout }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
            }
            gpu.queue.submit([enc.finish()]);
            read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            std::fs::write(format!("{out}.{}", f / TURN % kinds), &*read.slice(..).get_mapped_range().expect("mapped")).expect("write");
            read.unmap();
        }
    }
    graph.finish(&gpu);
    for t in graph.drain_timings() {
        let at = t.frame_index;
        if at >= kinds * TURN && (4..TURN - 1).contains(&(at % TURN)) {
            ms[(at / TURN % kinds) as usize].extend(t.passes.iter().filter(|p| p.0 == DETAIL_PASS).map(|p| p.1));
        }
    }
    for (k, v) in ms.iter_mut().enumerate() {
        v.sort_by(f64::total_cmp);
        if !v.is_empty() {
            let at = |q: usize| v[v.len() * q / 100];
            println!("{} {w}x{h} version {k}: {DETAIL_PASS} least {:.3} p2 {:.3} p10 {:.3} p25 {:.3} p50 {:.3} ms ({} frames)", gpu.adapter_info.name, v[0], at(2), at(10), at(25), at(50), v.len());
        }
    }
    for e in gpu.take_errors() {
        println!("gpu error: {e}");
    }
}

/// Ray-traces the ground once into the depth, normal and colour targets the pass reads.
fn trace(gpu: &GpuContext, cam: &CameraState, enu: [DVec3; 3], eye: f64, color: &[wgpu::Texture; 3], depth: &wgpu::Texture) {
    let vp = view_proj_rte_f64(cam);
    let mut u: Vec<f32> = Vec::new();
    u.extend(vp.as_mat4().to_cols_array());
    u.extend(vp.inverse().as_mat4().to_cols_array());
    for (v, w) in enu.iter().zip([0.0, 0.0, eye]) {
        u.extend([v.x as f32, v.y as f32, v.z as f32, w as f32]);
    }
    let dev = &gpu.device;
    let buf = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("bench.trace"), size: u.len() as u64 * 4, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    gpu.queue.write_buffer(&buf, 0, bytemuck::cast_slice(&u));
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("bench.trace"), source: wgpu::ShaderSource::Wgsl(TRACE.into()) });
    let target = Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL });
    let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("bench.trace"),
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[target.clone(), target.clone(), target] }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] });
    let views = color.each_ref().map(|t| t.create_view(&Default::default()));
    let dv = depth.create_view(&Default::default());
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let att = views.each_ref().map(|v| Some(wgpu::RenderPassColorAttachment { view: v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } }));
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bench.trace"),
            color_attachments: &att,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &dv, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        p.set_pipeline(&pipeline);
        p.set_bind_group(0, &bind, &[]);
        p.draw(0..3, 0..1);
    }
    gpu.queue.submit([enc.finish()]);
}
