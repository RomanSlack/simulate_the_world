//! `terrain_micro.deposit`: shades the terrain pixels under a deposit of loose rock (ADR 0187).
//! A ring of 32 x 32 level-15 tiles around the camera (about 4.5 km each way) holds the deposit
//! field on the GPU; the shader rebuilds the stones that are too small to be drawn as solids.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::cell::RefCell;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, DVec4};
use stw_planet_shape::{finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_to_key};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::deposit::Deposit;
use crate::talus::{N, SUPPLY, Talus};
use crate::talus_pass::TalusFrameInput;

pub const DEPOSIT_PASS: &str = "terrain_micro.deposit";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/deposit.spv"));
const DEPTH: ResourceId = ResourceId::Shared("terrain.depth");
const RING: usize = 32;
const FAR: f64 = 4300.0;
const BUDGET: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    inv_vp: [[f32; 4]; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
    ji: [f32; 4],
    jj: [f32; 4],
    cam: [i32; 4],
    frac: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct GpuTile {
    c: [f32; 4],
    ji: [f32; 4],
    jj: [f32; 4],
    ei: [f32; 4],
    ej: [f32; 4],
    key: [i32; 4],
}

type Key = (u8, u32, u32);
/// Where a resident tile lies: its centre, the two duals (finest units per metre) and the edges
/// (metres per finest unit). None: asked for, or empty.
type Place = Option<(DVec3, [DVec3; 4])>;

struct Shared {
    pipe: wgpu::RenderPipeline,
    frame: wgpu::Buffer,
    tiles: wgpu::Buffer,
    field: wgpu::Texture,
    normals: wgpu::Texture,
}

pub struct DepositGpu {
    shared: Rc<Shared>,
    held: RefCell<BTreeMap<Key, Place>>,
    /// Ground height at tile centres, so that tiles out of view cost nothing per frame.
    heights: RefCell<HashMap<Key, f64>>,
    tx: mpsc::Sender<(Key, Arc<Deposit>)>,
    rx: mpsc::Receiver<(Key, Arc<Deposit>)>,
}

fn point(face: u8, i: u64, j: u64, h: f64) -> DVec3 {
    let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
    geodetic_to_ecef(la, lo, h)
}

/// Duals and edges of the lattice at a point: rows (d i / d x, d j / d x, d x / d i, d x / d j).
fn frame_at(face: u8, i: u64, j: u64, h: f64, e: u64) -> [DVec3; 4] {
    let ei = (point(face, i + e, j, h) - point(face, i - e, j, h)) / (2 * e) as f64;
    let ej = (point(face, i, j + e, h) - point(face, i, j - e, h)) / (2 * e) as f64;
    let (a, b, c) = (ei.dot(ei), ei.dot(ej), ej.dot(ej));
    let det = a * c - b * b;
    [(ei * c - ej * b) / det, (ej * a - ei * b) / det, ei, ej]
}

impl DepositGpu {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module(DEPOSIT_PASS, SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(DEPOSIT_PASS),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_deposit"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_deposit"), compilation_options: Default::default(), targets: &[t(color), t(normal)] }),
            multiview_mask: None,
            cache: None,
        });
        let side = (RING * N) as u32;
        let tex = |label, format| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let buf = |label, size: usize, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let shared = Rc::new(Shared {
            pipe,
            frame: buf("terrain_micro.deposit_frame", std::mem::size_of::<Frame>(), wgpu::BufferUsages::UNIFORM),
            tiles: buf("terrain_micro.deposit_tiles", RING * RING * std::mem::size_of::<GpuTile>(), wgpu::BufferUsages::STORAGE),
            field: tex("terrain_micro.deposit_field", wgpu::TextureFormat::Rgba8Unorm),
            normals: tex("terrain_micro.deposit_normals", wgpu::TextureFormat::Rgba8Snorm),
        });
        graph.add_pass(Box::new(DepositPass { shared: shared.clone(), bind: None }));
        let (tx, rx) = mpsc::channel();
        DepositGpu { shared, held: RefCell::new(BTreeMap::new()), heights: RefCell::new(HashMap::new()), tx, rx }
    }

    pub fn set_frame(&self, gpu: &GpuContext, talus: &Arc<Talus>, f: &TalusFrameInput, size: (u32, u32), wait: bool, planes: &[DVec4]) {
        let up = DVec3::new(f.camera.x, f.camera.y, f.camera.z * 1.006_739_50).normalize();
        let (lat, lon) = geodetic_from_normal(up);
        let alt = (f.camera - geodetic_to_ecef(lat, lon, 0.0)).dot(up);
        let (cam, frac) = normal_to_key(up, SUPPLY as u8);
        let unit = 1u64 << (32 - SUPPLY);
        let j = frame_at(cam.face, cam.i as u64 * unit + (frac.x * unit as f64) as u64, cam.j as u64 * unit + (frac.y * unit as f64) as u64, alt, unit);
        let mut held = self.held.borrow_mut();
        // tiles in reach and in view, nearest first
        let half = RING as i64 / 2 - 1;
        let mut want = Vec::new();
        let reach = if f.height_m > FAR { -1 } else { half };
        let mut heights = self.heights.borrow_mut();
        if heights.len() > 20_000 {
            heights.clear();
        }
        for a in -reach..=reach {
            for b in -half..=half {
                let (ti, tj) = (cam.i as i64 + a, cam.j as i64 + b);
                if ti < 1 || tj < 1 || ti >= (1 << SUPPLY) - 2 || tj >= (1 << SUPPLY) - 2 {
                    continue;
                }
                let key = (cam.face, ti as u32, tj as u32);
                if held.contains_key(&key) {
                    continue;
                }
                let (ci, cj) = (ti as u64 * unit + unit / 2, tj as u64 * unit + unit / 2);
                let h = *heights.entry(key).or_insert_with(|| (talus.ground())(cam.face, ci, cj, 16).0);
                let rel = point(cam.face, ci, cj, h) - f.camera;
                if rel.length() < FAR + 230.0 && planes.iter().all(|p| p.truncate().dot(rel) + p.w >= -420.0) {
                    want.push((rel.length(), key));
                }
            }
        }
        want.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut asked = 0;
        for &(_, key) in want.iter().take(BUDGET) {
            asked += 1;
            held.insert(key, None);
            let (tx, talus) = (self.tx.clone(), talus.clone());
            rayon::spawn(move || {
                let _ = tx.send((key, talus.deposit(key.0, key.1, key.2)));
            });
        }
        let mut ready = Vec::new();
        for _ in 0..if wait { asked } else { 0 } {
            ready.extend(self.rx.recv());
        }
        ready.extend(self.rx.try_iter());
|k, _| k.0 == cam.face && (k.1 as i64 - cam.i as i64).abs() <= half && (k.2 as i64 - cam.j as i64).abs() <= half);
        for (key, d) in ready {
            // it left the ring while it was made: its place belongs to another tile now
            if !held.contains_key(&key) {
                continue;
            }
            let at = wgpu::Origin3d { x: ((key.1 as usize % RING) * N) as u32, y: ((key.2 as usize % RING) * N) as u32, z: 0 };
            let q = |v: f32| (v * 255.0 + 0.5) as u8;
            let field: Vec<[u8; 4]> = (0..N * N).map(|k| [q(d.cover[k]), q(d.coarse[k]), q(d.age[k]), d.lith[k]]).collect();
            let normals: Vec<[i8; 4]> = d.normal.iter().map(|n| [n[0], n[1], n[2], 0.0].map(|v| (v * 127.0).round() as i8)).collect();
            for (tex, data) in [(&self.shared.field, bytemuck::cast_slice::<_, u8>(&field)), (&self.shared.normals, bytemuck::cast_slice(&normals))] {
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: at, aspect: wgpu::TextureAspect::All },
                    data,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * N as u32), rows_per_image: None },
                    wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
                );
            }
            if d.peak > 0.01 {
                let (ci, cj) = (key.1 as u64 * unit + unit / 2, key.2 as u64 * unit + unit / 2);
                let (h, _) = (talus.ground())(key.0, ci, cj, 16);
                held.insert(key, Some((point(key.0, ci, cj, h), frame_at(key.0, ci, cj, h, unit / 2))));
            }
        }
        held.retain(|k, _| k.0 == cam.face && (k.1 as i64 - cam.i as i64).abs() <= half && (k.2 as i64 - cam.j as i64).abs() <= half);
        let mut tiles = vec![GpuTile::default(); RING * RING];
        let v = |a: DVec3| a.as_vec3().extend(0.0).to_array();
        for (k, p) in held.iter() {
            if let Some((c, m)) = p {
                tiles[(k.2 as usize % RING) * RING + k.1 as usize % RING] = GpuTile {
                    c: (*c - f.camera).as_vec3().extend(1.0).to_array(),
                    ji: v(m[0]),
                    jj: v(m[1]),
                    ei: v(m[2]),
                    ej: v(m[3]),
                    key: [k.1 as i32, k.2 as i32, 0, 0],
                };
            }
        }
        gpu.queue.write_buffer(&self.shared.tiles, 0, bytemuck::cast_slice(&tiles));
        let per = 1.0 / unit as f64;
        let u = Frame {
            inv_vp: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            sun: f.sun_dir.as_vec3().extend(f.sun_intensity).to_array(),
            sky: f.sky,
            up: up.as_vec3().extend(f.px_angle as f32).to_array(),
            ji: v(j[0] * per),
            jj: v(j[1] * per),
            cam: [cam.i as i32, cam.j as i32, cam.face as i32, 1],
            frac: [frac.x as f32, frac.y as f32, size.0 as f32, size.1 as f32],
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
    }
}

struct DepositPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for DepositPass {
    // It also samples terrain.depth, not declared: a declared read would order it after the
    // solids (they write depth), and it must shade the ground before they cover it.
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: DEPOSIT_PASS,
            kind: PassKind::Raster(RasterTargets {
                color: &[ColorTarget { id: ResourceId::Shared("terrain.color"), clear: None }, ColorTarget { id: ResourceId::Shared("terrain.normal"), clear: None }],
                depth: None,
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = ctx.resources.texture(DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let (a, b) = (s.field.create_view(&Default::default()), s.normals.create_view(&Default::default()));
            let tex = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
            let bind = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(DEPOSIT_PASS),
                layout: &s.pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: s.frame.as_entire_binding() },
                    tex(1, &depth),
                    wgpu::BindGroupEntry { binding: 2, resource: s.tiles.as_entire_binding() },
                    tex(3, &a),
                    tex(4, &b),
                ],
            });
            self.bind = Some((ctx.generation, bind));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&s.pipe);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..3, 0..1);
    }
}
