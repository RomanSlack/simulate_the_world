//! `terrain_micro.scree_color`, `terrain_micro.scree_normal`: loose rock whose stones are too
//! small on screen to draw one by one. The cover of [`crate::talus`] around the camera goes into
//! a map that repeats every `MAP` cells; scree.slang gives covered ground the broken faces of
//! stones a few pixels across, before the blocks are drawn over it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic, normal_to_key};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::talus::{GRID, N, SUPPLY, Supply, Talus};
use crate::talus_pass::TalusFrameInput;

pub const SCREE_COLOR_PASS: &str = "terrain_micro.scree_color";
pub const SCREE_NORMAL_PASS: &str = "terrain_micro.scree_normal";
const COLOR: ResourceId = ResourceId::Shared("terrain.color");
const NORMAL: ResourceId = ResourceId::Shared("terrain.normal");
const DEPTH: ResourceId = ResourceId::Shared("terrain.depth");
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scree.spv"));

/// Cells of about 4.8 m per map side (scree.slang MAP), and tiles of them.
const MAP: usize = 1024;
const TILES: usize = MAP / N;
/// Tiles kept around the camera's.
const REACH: i64 = 7;
/// New tiles per frame.
const BUDGET: usize = 12;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ScreeFrame {
    inv_vp: [[f32; 4]; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
    jac_i: [f32; 4],
    jac_j: [f32; 4],
    cam_q: [i32; 4],
    cam_sub: [f32; 4],
}

struct Shared {
    pipes: [wgpu::RenderPipeline; 2],
    frame: wgpu::Buffer,
    map: wgpu::Texture,
}

type Key = (u8, u32, u32);

pub struct Scree {
    shared: Rc<Shared>,
    owner: RefCell<Vec<Option<Key>>>,
    tx: mpsc::Sender<(Key, Arc<Supply>)>,
    rx: mpsc::Receiver<(Key, Arc<Supply>)>,
}

impl Scree {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module("terrain_micro.scree", SPIRV);
        let make = |entry: &str, format, src_factor, dst_factor| {
            let c = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_scree"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: c, alpha: c }), write_mask: wgpu::ColorWrites::COLOR })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::BlendFactor as F;
        let pipes = [make("fs_scree_color", color, F::Dst, F::Src), make("fs_scree_normal", normal, F::SrcAlpha, F::OneMinusSrcAlpha)];
        let frame = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain_micro.scree_frame"),
            size: std::mem::size_of::<ScreeFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let map = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain_micro.scree_cover"),
            size: wgpu::Extent3d { width: MAP as u32, height: MAP as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shared = Rc::new(Shared { pipes, frame, map });
        for k in 0..2 {
            graph.add_pass(Box::new(ScreePass { shared: shared.clone(), k, bind: None }));
        }
        let (tx, rx) = mpsc::channel();
        Scree { shared, owner: RefCell::new(vec![None; TILES * TILES]), tx, rx }
    }

    fn write(&self, gpu: &GpuContext, key: Key, data: &[u8]) {
        let (x, y) = (key.1 as usize % TILES * N, key.2 as usize % TILES * N);
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.shared.map, mip_level: 0, origin: wgpu::Origin3d { x: x as u32, y: y as u32, z: 0 }, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * N as u32), rows_per_image: None },
            wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
        );
    }

    pub fn set_frame(&self, gpu: &GpuContext, field: &Arc<Talus>, f: &TalusFrameInput, wait: bool) {
        // the map reaches 2.1 km: from higher up nothing of it can be drawn, so nothing is asked for
        let high = f.height_m > 2500.0;
        let cell = |x: DVec3| {
            let (lat, lon, _) = ecef_to_geodetic(x);
            let (k, frac) = normal_to_key(normal_from_geodetic(lat, lon), GRID as u8);
            (k.face, DVec2::new(k.i as f64, k.j as f64) + frac)
        };
        let (face, c) = cell(f.camera);
        let mut jac = [[0f32; 4]; 2];
        let mut one_face = true;
        for (k, e) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
            let ((fa, a), (fb, b)) = (cell(f.camera + 8.0 * e), cell(f.camera - 8.0 * e));
            one_face &= fa == face && fb == face;
            jac[0][k] = ((a.x - b.x) / 16.0) as f32;
            jac[1][k] = ((a.y - b.y) / 16.0) as f32;
        }
        let (ti, tj) = (c.x as i64 / N as i64, c.y as i64 / N as i64);
        let mut owner = self.owner.borrow_mut();
        let mut near: Vec<(i64, i64)> = (-REACH..=REACH).flat_map(|a| (-REACH..=REACH).map(move |b| (a, b))).collect();
        near.sort_by_key(|&(a, b)| (a * a + b * b, a, b));
        let mut asked = 0;
        for (a, b) in near {
            let (i, j) = (ti + a, tj + b);
            let inside = |v: i64| (0..1i64 << SUPPLY).contains(&v);
            if high || asked == BUDGET || !inside(i) || !inside(j) {
                continue;
            }
            let key = (face, i as u32, j as u32);
            let slot = &mut owner[j as usize % TILES * TILES + i as usize % TILES];
            if *slot != Some(key) {
                *slot = Some(key);
                asked += 1;
                self.write(gpu, key, &[0; 2 * N * N]);
                let (field, tx) = (field.clone(), self.tx.clone());
                rayon::spawn(move || {
                    let _ = tx.send((key, field.supply(key.0, key.1, key.2)));
                });
            }
        }
        let mut ready: Vec<_> = (0..if wait { asked } else { 0 }).filter_map(|_| self.rx.recv().ok()).collect();
        ready.extend(self.rx.try_iter());
        for (key, s) in ready {
            if owner[key.2 as usize % TILES * TILES + key.1 as usize % TILES] == Some(key) {
                let data: Vec<u8> = s.small.iter().zip(&s.big).flat_map(|(a, b)| [(a * 255.0) as u8, (b * 255.0) as u8]).collect();
                self.write(gpu, key, &data);
            }
        }
        let m = MAP as f64;
        jac[0][3] = c.x.rem_euclid(m) as f32;
        jac[1][3] = c.y.rem_euclid(m) as f32;
        let q = f.camera * 256.0;
        let (lo, sub) = (q.floor(), (q - q.floor()).as_vec3());
        let u = ScreeFrame {
            inv_vp: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            sun: f.sun_dir.as_vec3().extend(f.sun_intensity).to_array(),
            sky: f.sky,
            up: f.camera.normalize().as_vec3().extend(f.px_angle as f32).to_array(),
            jac_i: jac[0],
            jac_j: jac[1],
            cam_q: [lo.x as i32, lo.y as i32, lo.z as i32, 0],
            cam_sub: sub.extend(if one_face && !high { (REACH as usize * N) as f32 } else { 1e-6 }).to_array(),
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
    }
}

struct ScreePass {
    shared: Rc<Shared>,
    k: usize,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for ScreePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: [SCREE_COLOR_PASS, SCREE_NORMAL_PASS][self.k],
            kind: PassKind::Raster(RasterTargets {
                color: if self.k == 0 { &[ColorTarget { id: COLOR, clear: None }] } else { &[ColorTarget { id: NORMAL, clear: None }] },
                depth: None,
            }),
            // Also samples terrain.depth and (colour) terrain.normal. Declared, the graph would put
            // these passes after the blocks and each other's writes; registered between terrain and
            // the blocks, loading terrain's targets keeps them there.
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let view = |t: &wgpu::Texture, aspect| t.create_view(&wgpu::TextureViewDescriptor { aspect, ..Default::default() });
            let r = ctx.resources;
            let views = [
                view(&s.map, wgpu::TextureAspect::All),
                view(r.texture(DEPTH), wgpu::TextureAspect::DepthOnly),
                view(r.texture(NORMAL), wgpu::TextureAspect::All),
            ];
            let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: s.frame.as_entire_binding() }];
            entries.extend(views[..3 - self.k].iter().enumerate().map(|(i, v)| wgpu::BindGroupEntry { binding: i as u32 + 1, resource: wgpu::BindingResource::TextureView(v) }));
            let bind = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain_micro.scree"),
                layout: &s.pipes[self.k].get_bind_group_layout(0),
                entries: &entries,
            });
            self.bind = Some((ctx.generation, bind));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&s.pipes[self.k]);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..3, 0..1);
    }
}
