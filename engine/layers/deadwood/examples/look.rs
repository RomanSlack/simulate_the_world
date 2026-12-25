//! A bench view of the dead wood alone: a bare slope, the living trees not drawn (they only say
//! what fell). Not the engine.
//!
//!     look <out dir> [views...]     writes <view>.ppm

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use glam::{DMat3, DMat4, DVec3, DVec4, UVec2};
use stw_core_coords::CameraState;
use stw_deadwood::{Deadwood, DeadwoodFrame, Kind, Stem, pass::Snag};
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::pcg4d;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};
use stw_trees_broadleaf::pass::{SUN_DEPTH, SUN_NEAR, SURFACE, SURFACE_FORMAT, TreeFrameInput};

const OUT: ResourceId = ResourceId::Shared("bench.out");
const FACE: u8 = 1;
const C: (u64, u64) = (1_700_000_000, 2_300_000_000);
const SIZE: UVec2 = UVec2::new(2560, 1440);
const SLOPE: f64 = 0.27;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BenchGpu {
    inv_view_proj: [[f32; 4]; 4],
    sun_proj: [[f32; 4]; 4],
    normal: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
}

type Slot = Rc<RefCell<Option<(wgpu::RenderPipeline, wgpu::BindGroup)>>>;
struct Clear(&'static [ColorTarget], ResourceId, &'static str);
impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        PassDesc { name: self.2, kind: PassKind::Raster(RasterTargets { color: self.0, depth: Some(stw_render_core::DepthTarget { id: self.1, clear: Some(0.0) }) }), reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let _ = ctx.raster();
    }
}
struct Show(Slot);
impl Pass for Show {
    fn desc(&self) -> PassDesc {
        const T: &[ColorTarget] = &[ColorTarget { id: OUT, clear: Some(wgpu::Color::BLACK) }];
        PassDesc { name: "bench.show", kind: PassKind::Raster(RasterTargets { color: T, depth: None }), reads: &[SURFACE, VIS_DEPTH, SUN_DEPTH], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let p = self.0.borrow();
        let (pipe, bind) = p.as_ref().unwrap();
        let mut e = ctx.raster();
        e.set_pipeline(pipe);
        e.set_bind_group(0, bind, &[]);
        e.draw(0..3, 0..1);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("look <out dir>"));
    let only: Vec<String> = args.collect();
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = GpuContext::headless().unwrap();
    let d = &gpu.device;
    let off = OffsetAnchor::enu(FACE, C.0, C.1, 2000.0);
    let b = off.basis;
    let bt = b.transpose();
    let col = |di, dj| (bt * stw_planet_shape::offset::rel_offset_f64_ecef(&off, di, dj, glam::DVec2::ZERO, 0.0) / 65_536.0).truncate();
    let m0 = glam::DMat2::from_cols(col(65_536, 0), col(0, 65_536));
    let ground = move |_: u8, i: u64, j: u64| Some(2000.0 + SLOPE * (m0 * glam::dvec2(i as f64 - C.0 as f64, j as f64 - C.1 as f64)).y);
    let sun = (b * DVec3::new(0.75, -0.35, 0.70)).normalize();
    let (sun_w, sky_w) = ([2.6, 2.4, 2.05], [0.62, 0.72, 0.90]);
    let module = gpu.shader_module("bench", include_bytes!(concat!(env!("OUT_DIR"), "/bench.spv")));
    let mut graph = FrameGraph::new(&gpu, 8);
    let tex = |size: UVec2, format, usage| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    const TB: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING;
    let color = tex(SIZE, wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureUsages::COPY_SRC);
    let (surface, depth, sun_map) = (tex(SIZE, SURFACE_FORMAT, TB), tex(SIZE, wgpu::TextureFormat::Depth32Float, TB), tex(UVec2::splat(2048), wgpu::TextureFormat::Depth32Float, TB));
    graph.import_texture(OUT, color.clone());
    graph.import_texture(SURFACE, surface.clone());
    graph.import_texture(VIS_DEPTH, depth.clone());
    graph.import_texture(SUN_DEPTH, sun_map.clone());
    // No fine sun map here: a stand-in target for its pass, whose zero projection draws nothing.
    graph.import_texture(SUN_NEAR, tex(UVec2::splat(16), wgpu::TextureFormat::Depth32Float, TB));
    graph.add_pass(Box::new(Clear(&[], SUN_DEPTH, "bench.clear_sun")));
    graph.add_pass(Box::new(Clear(&[], SUN_NEAR, "bench.clear_sun_near")));
    graph.add_pass(Box::new(Clear(&[ColorTarget { id: SURFACE, clear: Some(wgpu::Color::TRANSPARENT) }], VIS_DEPTH, "bench.clear")));
    let wood = Deadwood::new(&gpu, &mut graph, Arc::new(ground));
    let params = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: std::mem::size_of::<BenchGpu>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("bench"),
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: Some("bench_vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("bench_fs"), compilation_options: Default::default(), targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())] }),
        multiview_mask: None,
        cache: None,
    });
    let views = [&surface, &depth, &sun_map].map(|t| t.create_view(&Default::default()));
    let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() }];
    entries.extend(views.iter().enumerate().map(|(k, v)| wgpu::BindGroupEntry { binding: k as u32 + 1, resource: wgpu::BindingResource::TextureView(v) }));
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
    let slot: Slot = Rc::new(RefCell::new(Some((pipe, bind))));
    graph.add_pass(Box::new(Show(slot)));

    // 344 living stems a hectare and 134 dead.
    let stems = |kind: Kind| -> Arc<Vec<Stem>> {
        Arc::new((0..22_000u32).map(|k| {
            let h = pcg4d([k, 5, 6, 0]);
            Stem { i: C.0 as u32 - 183_000 + h[0] % 366_000, j: C.1 as u32 - 183_000 + h[1] % 366_000, stem_r: 60, crown_r: 1000, kind }
        }).collect())
    };
    let dead: Vec<Snag> = (0..2_000u32).map(|k| {
        let h = pcg4d([k, 8, 9, 0]);
        let f = |v: u32| v as f64 / u32::MAX as f64 - 0.5;
        let (x, y) = (400.0 * f(h[0]), 400.0 * f(h[1]));
        Snag { rel: [x as f32, y as f32, (SLOPE * y) as f32], height_m: 9.0 + 14.0 * (h[2] % 1000) as f32 / 1000.0, variant: h[3] % 4, seed: h[2] ^ h[3].rotate_left(9) }
    }).collect();
    // name, kind, eye (east, north, height over the slope), heading, pitch, field of view
    type Shot = (&'static str, Kind, [f64; 3], f64, f64, f64);
    let shots: [Shot; 9] = [
        ("eye", Kind::SpruceFir, [0.0, 0.0, 1.7], 20.0, -8.0, 60.0),
        ("eye2", Kind::SpruceFir, [31.0, -22.0, 1.7], 250.0, -10.0, 60.0),
        ("down", Kind::SpruceFir, [6.0, 14.0, 2.2], 100.0, -35.0, 55.0),
        ("up", Kind::SpruceFir, [-20.0, 9.0, 1.7], 320.0, 22.0, 60.0),
        ("aspen", Kind::Aspen, [3.0, 2.0, 1.7], 60.0, 0.0, 60.0),
        ("oak", Kind::Oak, [3.0, 2.0, 1.7], 60.0, 0.0, 50.0),
        ("far", Kind::SpruceFir, [0.0, -100.0, 60.0], 0.0, -14.0, 40.0),
        ("above", Kind::SpruceFir, [0.0, 0.0, 14.0], 0.0, -55.0, 60.0),
        ("macro", Kind::SpruceFir, [0.0, 0.0, 0.0], 0.0, 0.0, 40.0),
    ];
    for (n, (name, kind, eye, heading, pitch, fov)) in shots.into_iter().enumerate() {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let stems = stems(kind);
        let mut eye = DVec3::new(eye[0], eye[1], eye[2] + SLOPE * eye[1]);
        let (h, p) = (heading.to_radians(), pitch.to_radians());
        let mut look = DVec3::new(h.sin() * p.cos(), h.cos() * p.cos(), p.sin());
        if name == "macro" {
            // half a metre from the nearest thick sound log
            let (o, items) = stw_deadwood::place::place(&ground, &stems, FACE, C.0, C.1);
            let it = items.iter().filter(|i| i.shape() == 5 && i.axis[3] > 0.13 && i.pos[3] > 2.0).min_by(|a, b| a.pos[0].hypot(a.pos[1]).total_cmp(&b.pos[0].hypot(b.pos[1]))).unwrap();
            let v = |a: [f32; 4]| DVec3::new(a[0] as f64, a[1] as f64, a[2] as f64);
            let at = v(it.pos) + v(it.axis) * 0.8 + (bt * (o.origin() - off.origin()));
            let side = v(it.side) * if (b * v(it.side)).dot(sun) > 0.0 { 1.0 } else { -1.0 };
            eye = at + side * 0.75 + DVec3::Z * 0.35;
            look = (at - eye).normalize();
        }
        let cam = CameraState::look_to(off.origin() + b * eye, b * look, b.z_axis, fov.to_radians(), SIZE, 0.05);
        let vp = stw_core_coords::view_proj_rte_f64(&cam);
        // as trees-broadleaf's sun map: 512 m wide
        let right = sun.cross(DVec3::Z).normalize();
        let sun_proj = DMat4::from_cols((right / 256.0).extend(0.0), (sun.cross(right) / 256.0).extend(0.0), (sun / 1024.0).extend(0.5), DVec4::W).transpose();
        let input = TreeFrameInput { camera_ecef: cam.pos, view_proj: vp, px_angle: fov.to_radians() / SIZE.y as f64, sun_dir: sun, sun_w, sky_w, leaf_off: false, plant_snow: [0.0; 4], wind_field: bytemuck::Zeroable::zeroed(), doy: 176.0, snow_depth_m: 0.0 };
        let rel: Vec<Snag> = if kind as u8 <= 2 { dead.iter().map(|s| Snag { rel: [s.rel[0] - eye.x as f32, s.rel[1] - eye.y as f32, s.rel[2] - eye.z as f32], ..*s }).collect() } else { Vec::new() };
        let nrm = (b * DVec3::new(0.0, -SLOPE, 1.0)).normalize();
        let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
        let height = (eye.z - SLOPE * eye.y) * nrm.dot(b.z_axis);
        gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&BenchGpu { inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(), sun_proj: sun_proj.as_mat4().to_cols_array_2d(), normal: v4(nrm, height), sun: v4(sun, 0.0), sun_w: rgb(sun_w), sky_w: rgb(sky_w) }));
        // twice: a new stand is placed in the background
        let mut cpu = f64::MAX;
        for _ in 0..8 {
            let t = std::time::Instant::now();
            wood.set_frame(&gpu, &DeadwoodFrame { trees: &input, sun_proj, near_proj: DMat4::ZERO, stems: &stems, stems_gen: n as u64, snag_enu: DMat3::from_cols(b.x_axis, b.y_axis, b.z_axis), snags: &rel });
            cpu = cpu.min(t.elapsed().as_secs_f64() * 1e3);
            graph.run_frame(&gpu).unwrap();
        }
        let row = (SIZE.x * 4).next_multiple_of(256);
        let read = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * SIZE.y) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut e = d.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(color.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, color.size());
        gpu.queue.submit([e.finish()]);
        read.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        d.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let px = read.get_mapped_range(..).unwrap();
        let mut out = format!("P6 {} {} 255\n", SIZE.x, SIZE.y).into_bytes();
        out.extend(px.chunks(4).flat_map(|c| [c[0], c[1], c[2]]));
        std::fs::write(dir.join(format!("{name}.ppm")), out).unwrap();
        println!("{name}: set_frame {cpu:.2} ms");
    }
}
