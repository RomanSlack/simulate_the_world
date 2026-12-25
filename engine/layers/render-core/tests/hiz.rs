//! `render.hiz` on the GPU: the pyramid against the CPU's, and `hiz_hides` against every pixel.
//! Runs on the software adapter too: `STW_SOFTWARE=1`.

use glam::{Mat4, Vec3, Vec4};
use stw_render_core::hiz::{HIZ, add_hiz, words};
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{ContextDesc, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};
use wgpu::util::DeviceExt;

const W: u32 = 333;
const H: u32 = 201;
const SOURCE: ResourceId = ResourceId::Shared("test.depth_source");

/// Copies SOURCE (a buffer) into vis.depth: stands for the terrain bridge.
struct Bridge;
impl Pass for Bridge {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "test.bridge", kind: PassKind::Raster(stw_render_core::RasterTargets { color: &[], depth: Some(stw_render_core::DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) }), reads: &[SOURCE], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let src = "@group(0) @binding(0) var<storage, read> d: array<f32>;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.5, 1.0); }
            @fragment fn fs(@builtin(position) p: vec4f) -> @builtin(frag_depth) f32 { return d[u32(p.y) * 333u + u32(p.x)]; }";
        let dev = &ctx.gpu.device;
        let m = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.into()) });
        let p = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState { module: &m, entry_point: None, compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &m, entry_point: None, compilation_options: Default::default(), targets: &[] }),
            multiview_mask: None,
            cache: None,
        });
        let b = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: ctx.resources.binding(SOURCE) }] });
        let mut e = ctx.raster();
        e.set_pipeline(&p);
        e.set_bind_group(0, &b, &[]);
        e.draw(0..3, 0..1);
    }
}

fn read(gpu: &GpuContext, src: &wgpu::Buffer) -> Vec<u32> {
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: src.size(), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    e.copy_buffer_to_buffer(src, 0, &dst, 0, src.size());
    gpu.queue.submit([e.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec()
}

#[test]
fn hides_only_what_every_pixel_covers() {
    let software = std::env::var_os("STW_SOFTWARE").is_some();
    if std::env::var_os("STW_SKIP_GPU").is_some() && !software {
        return;
    }
    let gpu = if software { GpuContext::new(&ContextDesc::software()) } else { GpuContext::headless() }.expect("device");
    // Hills in front of a sky: distance per pixel, reversed infinite Z with near 0.1.
    let near = 0.1f32;
    let far_at = |x: u32, y: u32| {
        let top = 90.0 + 40.0 * (x as f32 * 0.021).sin() + 9.0 * (x as f32 * 0.31).sin();
        if (y as f32) < top { f32::INFINITY } else { 15.0 + 900.0 / (1.0 + 0.4 * (y as f32 - top)) + 8.0 * ((x / 7 + y / 5) % 3) as f32 }
    };
    let depth: Vec<f32> = (0..W * H).map(|k| near / far_at(k % W, k / W)).collect();
    let mut g = FrameGraph::new(&gpu, 8);
    let usage = wgpu::BufferUsages::STORAGE;
    g.import_buffer(SOURCE, gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&depth), usage }));
    g.import_texture(VIS_DEPTH, gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }));
    g.add_pass(Box::new(Bridge));
    add_hiz(&mut g, &gpu, W, H);
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let hiz = g.resources().buffer(HIZ).clone();
    let got = read(&gpu, &hiz);
    let mut want = vec![W, H];
    for k in 1..=6u32 {
        for y in 0..H.div_ceil(1 << k) {
            for x in 0..W.div_ceil(1 << k) {
                let mut m = u32::MAX;
                for v in (y << k)..((y + 1) << k).min(H) {
                    for u in (x << k)..((x + 1) << k).min(W) {
                        m = m.min(depth[(v * W + u) as usize].to_bits());
                    }
                }
                want.push(m);
            }
        }
    }
    assert_eq!(got.len() as u64, words(W, H));
    assert_eq!(got, want, "pyramid");

    // Spheres all over the frustum and around it, the camera turned to test all matrix rows.
    let view = Mat4::look_to_rh(Vec3::ZERO, Vec3::new(0.6, 0.7, -0.2).normalize(), Vec3::Z);
    let vp = Mat4::perspective_infinite_reverse_rh(0.9, W as f32 / H as f32, near) * view;
    let back = view.inverse();
    let mut h = 1u32;
    let mut rnd = || {
        h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (h >> 8) as f32 / 16_777_216.0
    };
    let spheres: Vec<Vec4> = (0..20_000)
        .map(|_| {
            let d = 4.0 * 300f32.powf(rnd());
            let p = Vec3::new((rnd() - 0.5) * 2.0 * d, (rnd() - 0.5) * 1.3 * d, -d);
            back.transform_point3(p).extend(d * 0.03 * rnd() * rnd())
        })
        .collect();
    let rows = vp.transpose();
    let input: Vec<Vec4> = [rows.x_axis, rows.y_axis, rows.z_axis, rows.w_axis].into_iter().chain(spheres.iter().copied()).collect();
    let m = gpu.shader_module("hiz", stw_render_core::spirv::HIZ);
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &m, entry_point: Some("hiz_probe"), compilation_options: Default::default(), cache: None });
    let input = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&input), usage });
    let out = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 4 * spheres.len() as u64, usage: usage | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[(2, &hiz), (3, &input), (4, &out)].map(|(b, r)| wgpu::BindGroupEntry { binding: b, resource: r.as_entire_binding() }),
    });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    {
        let mut c = e.begin_compute_pass(&Default::default());
        c.set_pipeline(&pipe);
        c.set_bind_group(0, &bind, &[]);
        c.dispatch_workgroups((spheres.len() as u32).div_ceil(64), 1, 1);
    }
    gpu.queue.submit([e.finish()]);
    let says = read(&gpu, &out);

    let (mut covered, mut found) = (0, 0);
    for (s, &says) in spheres.iter().zip(&says) {
        // every point of the sphere's surface on a fine net, against the pixel it falls on
        let (mut on, mut open) = (false, false);
        for i in 0..14 {
            for j in 0..24 {
                let (a, b) = (i as f32 / 13.0 * std::f32::consts::PI, j as f32 / 24.0 * std::f32::consts::TAU);
                let c = vp * (s.truncate() + s.w * Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos())).extend(1.0);
                let (x, y) = ((c.x / c.w * 0.5 + 0.5) * W as f32, (0.5 - c.y / c.w * 0.5) * H as f32);
                if c.w > 0.0 && x >= 0.0 && y >= 0.0 && x < W as f32 && y < H as f32 {
                    on = true;
                    open |= c.z / c.w > depth[(y as u32 * W + x as u32) as usize];
                }
            }
        }
        if on {
            covered += !open as u32;
            found += says;
            assert!(says == 0 || !open, "sphere {s} shows but was hidden");
        }
    }
    eprintln!("found {found} of {covered} covered spheres");
    assert!(covered > 2000 && found as f32 > 0.7 * covered as f32, "found {found} of {covered}");
}
