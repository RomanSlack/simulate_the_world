//! The mapped trees write no depth, so `render.taau` reprojects their pixels with the ground
//! behind them. The stand adds what the nearer crown moves more to `vis.motion` (ADR 0100):
//! here the camera steps 12 m sideways and every tree pixel must find its own tree in the last
//! frame. Real ecology field, flat synthetic ground; skipped without the field.

use std::sync::Arc;

use glam::{DMat3, DMat4, DQuat, DVec3, DVec4};
use stw_ecology::CommunityField;
use stw_planet_shape::{ellipsoid::geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, TransientDesc, taau, vis::VIS_DEPTH};
use stw_trees_conifer_stand::map::RockAt;
use stw_trees_conifer_stand::near::NearPlacement;
use stw_trees_conifer_stand::pass::{self, Stand, StandFrameInput};

const W: u32 = 640;
const H: u32 = 360;
/// Radians per pixel of the 1080p, 40 degree view.
const PX: f64 = 1.0 / 1483.6;
const GROUND_M: f64 = 2_300.0;
/// The north side of Mount Olympus.
const PLACE: (f64, f64) = (40.6700, -111.7550);

/// What the passes before the stand leave: the ground's depth, sun and sky everywhere.
struct Before(wgpu::RenderPipeline, wgpu::BindGroup);

impl Pass for Before {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "test.before", kind: PassKind::Copy, reads: &[], writes: &[VIS_DEPTH, pass::SURFACE_LDR, taau::MOTION, pass::LIGHT_SUN_VIS, pass::LIGHT_SKY_VIS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let enc = ctx.encoder();
        let grey = |v: f64| wgpu::Color { r: v, g: v, b: v, a: 1.0 };
        for (id, c) in [(pass::SURFACE_LDR, grey(0.05)), (taau::MOTION, wgpu::Color::TRANSPARENT), (pass::LIGHT_SUN_VIS, grey(1.0)), (pass::LIGHT_SKY_VIS, grey(1.0))] {
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: r.view(id), depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(c), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
        }
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: r.view(VIS_DEPTH), depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            ..Default::default()
        });
        p.set_pipeline(&self.0);
        p.set_bind_group(0, &self.1, &[]);
        p.draw(0..3, 0..1);
    }
}

fn half(h: u16) -> f32 {
    let m = f32::from(h & 0x3ff);
    let v = if h & 0x7c00 == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(i32::from(h >> 10 & 31) - 15) };
    if h >> 15 == 1 { -v } else { v }
}

/// Half floats of a texture, `n` per texel.
fn read(gpu: &GpuContext, t: &wgpu::Texture, n: u32) -> Vec<f32> {
    let row = (W * 2 * n).next_multiple_of(256);
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * H), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, t.size());
    gpu.queue.submit([enc.finish()]);
    b.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let d = b.slice(..).get_mapped_range().expect("mapped");
    d.chunks(row as usize).flat_map(|r| r[..(W * 2 * n) as usize].chunks(2).map(|c| half(u16::from_le_bytes([c[0], c[1]])))).collect()
}

#[test]
fn a_mapped_tree_finds_itself_in_the_last_frame() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        return;
    }
    let Ok(field) = CommunityField::load(&CommunityField::default_dir().join("wasatch")) else { return };
    if field.state.is_empty() {
        eprintln!("no ecology field: skipped");
        return;
    }
    let field = Arc::new(field);
    let gpu = GpuContext::headless().expect("reference device");
    let mut graph = FrameGraph::new(&gpu, 4);
    use wgpu::{TextureFormat as F, TextureUsages as U};
    let size = wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 };
    let tex = |format, usage| gpu.device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] , texture_binding_view_dimension: None });
    let drawn = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
    graph.import_texture(VIS_DEPTH, tex(F::Depth32Float, drawn));
    graph.import_texture(pass::SURFACE_LDR, tex(F::Rgba16Float, drawn));
    graph.import_texture(taau::MOTION, tex(taau::MOTION_FORMAT, drawn | U::STORAGE_BINDING | U::COPY_SRC));
    graph.declare_transient(pass::LIGHT_SUN_VIS, TransientDesc::Texture { size, format: F::R16Float, usage: drawn });
    graph.declare_transient(pass::LIGHT_SKY_VIS, TransientDesc::Texture { size, format: F::Rgba16Float, usage: drawn });
    let src = tex(F::R32Float, U::COPY_DST | U::TEXTURE_BINDING);
    let m = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(
            "@group(0) @binding(0) var src: texture_2d<f32>;
             @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                 return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0); }
             @fragment fn fs(@builtin(position) p: vec4f) -> @builtin(frag_depth) f32 { return textureLoad(src, vec2i(p.xy), 0).x; }".into(),
        ),
    });
    let pipe = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState { format: F::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[] }),
        multiview_mask: None,
        cache: None,
    });
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src.create_view(&Default::default())) }] });
    graph.add_pass(Box::new(Before(pipe, bg)));

    let mut stand = Stand::new(&gpu, &mut graph, W, H, &field, &|_| false, &[], 173.0, true, None, false);
    let (octaves, crown_seed) = pass::seeds();
    stand.placement = Some(Arc::new(NearPlacement {
        forms: pass::forms_table(&|_| false, &[], 173.0, true),
        field,
        octaves,
        crown_seed,
        height_key: Arc::new(|_, _, _| GROUND_M),
        albedo: Arc::new(|_| Some([0.03, 0.04, 0.02])),
        // open forest on rock everywhere, so the field's communities do not matter
        rock: Some(Arc::new(|_, _, _| Some(RockAt { f: 1.0, on_rock: true, cover: Some(0.12), margin: None }))),
        taken: None,
    }));

    // Camera 150 m over the ground, looking north and 18 degrees down, then 12 m further east.
    let (lat, lon) = (PLACE.0.to_radians(), PLACE.1.to_radians());
    let up = normal_from_geodetic(lat, lon);
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let look = (north * 18f64.to_radians().cos() - up * 18f64.to_radians().sin()).normalize();
    let rot = DQuat::from_mat3(&DMat3::from_cols(east, east.cross(look), -look));
    let vp = DMat4::perspective_infinite_reverse_rh(2.0 * (0.5 * f64::from(H) * PX).atan(), f64::from(W) / f64::from(H), 0.05) * DMat4::from_quat(rot.inverse());
    let ndc = |x: f64, y: f64| (x / f64::from(W) * 2.0 - 1.0, 1.0 - y / f64::from(H) * 2.0);
    let project = |q: DVec3| {
        let c = vp * q.extend(1.0);
        c.truncate() / c.w
    };
    let ground = geodetic_to_ecef(lat, lon, GROUND_M);
    let mut prev: Option<DVec3> = None;
    let mut frames = Vec::new();
    for k in 0..2 {
        let cam = ground + up * 150.0 + east * (12.0 * f64::from(k));
        let points: Vec<DVec3> = (0..W * H)
            .map(|i| {
                let (x, y) = ndc(f64::from(i % W) + 0.5, f64::from(i / W) + 0.5);
                let d = vp.inverse() * DVec4::new(x, y, 1.0, 1.0);
                let d = d.truncate() / d.w;
                d * ((ground - cam).dot(up) / d.dot(up)) // the whole view looks down
            })
            .collect();
        let depth: Vec<f32> = points.iter().map(|&p| project(p).z as f32).collect();
        gpu.queue.write_texture(src.as_image_copy(), bytemuck::cast_slice(&depth), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None }, size);
        stand.set_frame(&gpu, &StandFrameInput {
            camera_ecef: cam,
            inv_view_proj: vp.inverse().as_mat4(),
            px_angle: PX,
            sun_dir: (up + 0.7 * east).normalize(),
            sun_w: [1.0; 3],
            sky_w: [0.2; 3],
            sun_vis: true,
            sky_vis: false,
            sky_bounce: false,
            leaf_off: false,
            doy: 173.0,
            plant_snow: None,
            wind_field: Default::default(),
            prev: prev.map(|p| (vp.as_mat4(), cam - p)),
        });
        graph.run_frame(&gpu).unwrap();
        assert_eq!(gpu.take_errors(), Vec::<String>::new());
        let r = graph.resources();
        frames.push((read(&gpu, r.texture(pass::FOREST_SURFACE), 4), read(&gpu, r.texture(taau::MOTION), 2), points));
        prev = Some(cam);
    }

    // Each tree pixel looks up the last frame where TAA would: with the ground's motion alone,
    // then with vis.motion added.
    let (now, motion, points) = &frames[1];
    let last = &frames[0].0;
    let (mut n, mut miss, mut parallax) = (0u32, [0u32; 2], 0.0);
    for i in 0..(W * H) as usize {
        if now[4 * i + 3] > -3.5 {
            assert_eq!(motion[2 * i..2 * i + 2], [0.0, 0.0], "ground moves with its own depth");
            continue;
        }
        let g = project(points[i] + east * 12.0);
        let at = |mx: f64, my: f64| {
            let (x, y) = ((g.x + mx + 1.0) * 0.5 * f64::from(W), (1.0 - g.y - my) * 0.5 * f64::from(H));
            (x >= 0.0 && y >= 0.0 && x < f64::from(W) && y < f64::from(H)).then(|| (y as usize) * W as usize + x as usize)
        };
        let (mx, my) = (f64::from(motion[2 * i]), f64::from(motion[2 * i + 1]));
        let (Some(a), Some(b)) = (at(0.0, 0.0), at(mx, my)) else { continue };
        n += 1;
        parallax += (mx * 0.5 * f64::from(W)).hypot(my * 0.5 * f64::from(H));
        for (k, j) in [a, b].into_iter().enumerate() {
            miss[k] += u32::from(last[4 * j + 3] > -3.5);
        }
    }
    let share = miss.map(|m| f64::from(m) / f64::from(n));
    println!("{n} tree pixels, mean extra motion {:.2} px, no tree there in the last frame: ground's motion {:.3}, with vis.motion {:.3}", parallax / f64::from(n), share[0], share[1]);
    assert!(n > 5_000, "{n} tree pixels");
    assert!(share[1] < 0.5 * share[0], "{share:?}");
}
