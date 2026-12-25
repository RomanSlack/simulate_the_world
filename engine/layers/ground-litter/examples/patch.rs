//! A bench view of the litter alone: a bare 12 degree slope, one kind of tree dropping it (the
//! trees themselves are not drawn, and nothing casts sun shadows). Not the engine.
//!
//!     patch <out dir>     writes <stand>_<view>.ppm

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use glam::{DVec3, UVec2};
use stw_core_coords::CameraState;
use stw_ground_litter::{Litter, LitterFrame, Plant, shed_of};
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::pcg4d;
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};

const SURFACE: ResourceId = ResourceId::Shared("app.surface_ldr");
const NEAR: ResourceId = ResourceId::Shared("grass.surface");
const FACE: u8 = 1;
const C: (u64, u64) = (1_700_000_000, 2_300_000_000);
const SIZE: UVec2 = UVec2::new(1280, 720);
const SLOPE: f64 = 0.21;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PatchGpu {
    inv_view_proj: [[f32; 4]; 4],
    view_proj: [[f32; 4]; 4],
    normal: [f32; 4],
    up: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
}

struct Plane {
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

/// The bare slope, filled in once the litter exists.
struct Ground(Rc<RefCell<Option<Plane>>>);

impl Pass for Ground {
    fn desc(&self) -> PassDesc {
        const T: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: Some(wgpu::Color::BLACK) }, ColorTarget { id: NEAR, clear: Some(wgpu::Color::TRANSPARENT) }];
        PassDesc { name: "patch.ground", kind: PassKind::Raster(RasterTargets { color: T, depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) }), reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let p = self.0.borrow();
        let p = p.as_ref().unwrap();
        let mut e = ctx.raster();
        e.set_pipeline(&p.pipe);
        e.set_bind_group(0, &p.bind, &[]);
        e.draw(0..3, 0..1);
    }
}

fn stand(species: &[&str], gap: u32, crown: u32) -> Vec<Plant> {
    let n = 160_000 / gap;
    let plant = |x: u32, y: u32| {
        let h = pcg4d([x, y, 77, 0]);
        let k = pcg4d([x, y, 78, 0])[0] as usize % species.len();
        Plant { i: C.0 as u32 - n * gap + x * gap + h[0] % gap, j: C.1 as u32 - n * gap + y * gap + h[1] % gap, crown_r: crown + h[2] % (crown / 2), stem_r: 40 + h[3] % 50, shed: shed_of(species[k]).unwrap() }
    };
    (0..2 * n).flat_map(|y| (0..2 * n).map(move |x| (x, y))).map(|(x, y)| plant(x, y)).collect()
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("patch <out dir>"));
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = GpuContext::headless().unwrap();
    let d = &gpu.device;
    let m0 = stw_ground_litter::place::unit_to_local(&OffsetAnchor::enu(FACE, C.0, C.1, 2000.0));
    let ground = move |_: u8, i: u64, j: u64| Some(2000.0 + SLOPE * (m0 * glam::dvec2(i as f64 - C.0 as f64, j as f64 - C.1 as f64)).y);
    let off = OffsetAnchor::enu(FACE, C.0, C.1, 2000.0);
    let b = off.basis;
    let sun = (b * DVec3::new(0.55, -0.45, 0.62)).normalize();
    let (sun_w, sky_w) = ([1.9, 1.75, 1.5], [0.62, 0.72, 0.90]);
    let stands: [(&str, Vec<Plant>, u32); 6] = [
        ("spruce-fir", stand(&["PIEN", "ABLA", "ABLA"], 1900, 700), 200),
        ("aspen-july", stand(&["POTR5"], 2000, 900), 200),
        ("aspen-october", stand(&["POTR5", "POTR5", "ABLA"], 2000, 900), 290),
        ("oak", stand(&["QUGA"], 1500, 800), 250),
        ("maple-october", stand(&["ACGR3", "ACGR3", "PSME"], 1900, 1000), 290),
        ("open-fir", stand(&["PSME"], 5200, 1000), 200),
    ];
    let module = gpu.shader_module("patch", include_bytes!(concat!(env!("OUT_DIR"), "/patch.spv")));
    for (name, plants, day) in stands {
        let mut graph = FrameGraph::new(&gpu, 8);
        let tex = |label, format, usage| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: SIZE.x, height: SIZE.y, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let color = tex("surface", wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureUsages::COPY_SRC);
        graph.import_texture(SURFACE, color.clone());
        graph.import_texture(NEAR, tex("near", wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING));
        graph.import_texture(VIS_DEPTH, tex("depth", wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::TEXTURE_BINDING));
        let params = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: std::mem::size_of::<PatchGpu>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("patch"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("patch_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("patch_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into()), Some(wgpu::TextureFormat::Rgba16Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        // the plane goes first; its bind group needs the litter, made after it
        let slot = Rc::new(RefCell::new(None));
        graph.add_pass(Box::new(Ground(slot.clone())));
        let litter = Litter::new(&gpu, &mut graph, Arc::new(ground), true);
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: litter.view_buffer().as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&litter.field_view()) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        *slot.borrow_mut() = Some(Plane { pipe, bind });
        let plants = Arc::new(plants);
        // eye height looking along the slope, down at the ground, and from a hill 60 m up
        for (view, h, pitch) in [("eye", 1.65, -12f64), ("down", 1.2, -62.0), ("far", 40.0, -24.0)] {
            let pos = off.origin() + b * DVec3::new(0.0, 0.0, h);
            let p = pitch.to_radians();
            let look = b * DVec3::new(0.35 * p.cos(), 0.937 * p.cos(), p.sin());
            let cam = CameraState::look_to(pos, look, b.z_axis, 60f64.to_radians(), SIZE, 0.05);
            let vp = stw_core_coords::view_proj_rte_f64(&cam);
            let n = (b * DVec3::new(0.0, -SLOPE, 1.0)).normalize();
            let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
            let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
            let pg = PatchGpu { inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(), view_proj: vp.as_mat4().to_cols_array_2d(), normal: v4(n, h * n.dot(b.z_axis)), up: v4(b.z_axis, cam.px_per_rad()), sun: v4(sun, 0.0), sun_w: rgb(sun_w), sky_w: rgb(sky_w) };
            gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&pg));
            litter.set_frame(&gpu, &LitterFrame { cam: &cam, sun, sun_w, sky_w, day_of_year: day, leaf_off: false, snow_m: 0.0, plants: &plants, plants_gen: 1 });
            graph.run_frame(&gpu).unwrap();
            let row = (SIZE.x * 4).next_multiple_of(256);
            let read = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * SIZE.y) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let mut e = d.create_command_encoder(&Default::default());
            e.copy_texture_to_buffer(color.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, color.size());
            gpu.queue.submit([e.finish()]);
            read.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
            d.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            let px = read.get_mapped_range(..).unwrap();
            let mut out = format!("P6 {} {} 255\n", SIZE.x, SIZE.y).into_bytes();
            for y in 0..SIZE.y as usize {
                let l = &px[y * row as usize..][..SIZE.x as usize * 4];
                out.extend(l.chunks(4).flat_map(|c| [c[0], c[1], c[2]]));
            }
            std::fs::write(dir.join(format!("{name}_{view}.ppm")), out).unwrap();
        }
        println!("{name}");
    }
}
