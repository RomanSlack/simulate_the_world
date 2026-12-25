//! `materials.plants`: the standing steppe drawn as plants (ADR 0168). The same integer lattices,
//! densities and ground heights as the march in `shaders/include/steppe.slang`; here each cell is
//! tested once per frame on the GPU instead of along every view ray. The CPU only lists the tiles
//! of cells in view.

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec2, DVec3, DVec4};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};

use crate::{MatFrame, bentry, buffer, tv};

pub const CULL_PASS: &str = "materials.plants_cull";
pub const DRAW_PASS: &str = "materials.plants";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/steppe_plants.spv"));
const ARGS: ResourceId = ResourceId::Shared("materials.plants_args");
const INSTS: ResourceId = ResourceId::Shared("materials.plants_instances");
/// The trees' published surface (layers/trees-broadleaf README, "Outputs").
pub const TREES_SURFACE: ResourceId = ResourceId::Shared("trees_broadleaf.surface");

/// Elements of the largest plant of each bucket (sagebrush, then tussocks) and room for plants.
const BUCKETS: [(u32, u32); 20] = [
    (16, 300_000), (32, 90_000), (64, 50_000), (128, 24_000), (256, 12_000), (512, 6_000), (1024, 3_000), (2048, 1_500), (4096, 900), (8192, 600),
    (8, 420_000), (16, 160_000), (32, 110_000), (64, 70_000), (128, 40_000), (256, 24_000), (512, 12_000), (1024, 6_000), (2048, 3_000), (4096, 1_500),
];
const INST_BYTES: u64 = 32;
/// Cells per side of a tile (one workgroup).
const TILE: i64 = 16;
const MAX_TILES: usize = 65_535; // one dispatch
/// Farthest plant (m) and the largest footprint (m) drawn, per kind (steppe_place.slang `*_drawn`).
const REACH: [(f64, f64); 2] = [(1950.0, 0.80), (1100.0, 0.30)];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PlantFrame {
    view_proj: [[f32; 4]; 4],
    planes: [[f32; 4]; 4],
    steppe_ij: [u32; 4],
    steppe_ri: [f32; 4],
    steppe_rj: [f32; 4],
    steppe_ei: [f32; 4],
    steppe_ej: [f32; 4],
    steppe_up: [f32; 4],
    steppe_sun: [f32; 4],
    steppe_sage: [f32; 4],
    steppe_sun_w: [f32; 4],
    steppe_sky_w: [f32; 4],
    first: [u32; 20],
    cap: [u32; 20],
}

struct Shared {
    cull: wgpu::ComputePipeline,
    draw: wgpu::RenderPipeline,
    frame: wgpu::Buffer,
    tiles: wgpu::Buffer,
    grids: [wgpu::TextureView; 3],
    n_tiles: Cell<u32>,
    frames: Cell<u32>,
    /// The full tile list was reported.
    full: Cell<bool>,
}

pub struct Plants {
    shared: Rc<Shared>,
    args: wgpu::Buffer,
}

fn first() -> [u32; 20] {
    let mut at = 0;
    BUCKETS.map(|b| {
        at += b.1;
        at - b.1
    })
}

/// One of the four plant lattices: metres per cell along its axes, and the camera's place in its
/// cell.
struct Cells {
    ei: DVec3,
    ej: DVec3,
    frac: DVec2,
}

/// steppe_place.slang `lattice_of`, in cells.
fn cells(f: &MatFrame, turned: bool, shift: u32) -> Cells {
    let v = |a: [f32; 4]| DVec3::new(a[0] as f64, a[1] as f64, a[2] as f64);
    let (mut ei, mut ej) = (v(f.steppe_ei), v(f.steppe_ej));
    let (mut c, mut frac) = ([f.steppe_ij[0], f.steppe_ij[1]], DVec2::new(f.steppe_ri[3] as f64, f.steppe_rj[3] as f64));
    if turned {
        let (a, b) = (c[0], c[1]);
        c = [a.wrapping_mul(4).wrapping_add(b.wrapping_mul(3)), b.wrapping_mul(4).wrapping_sub(a.wrapping_mul(3))];
        frac = DVec2::new(4.0 * frac.x + 3.0 * frac.y, 4.0 * frac.y - 3.0 * frac.x);
        (ei, ej) = ((4.0 * ei + 3.0 * ej) / 25.0, (4.0 * ej - 3.0 * ei) / 25.0);
    }
    let n = (1u32 << shift) as f64;
    let low = |x: u32| (x & ((1 << shift) - 1)) as f64;
    Cells { ei: ei * n, ej: ej * n, frac: (DVec2::new(low(c[0]), low(c[1])) + frac) / n }
}

/// Appends the tiles of one lattice that may hold a visible plant. `below`: the camera's height
/// over the ground under it (m); the ground elsewhere is allowed to rise or fall by 35 percent of
/// the distance.
fn tiles_in_view(out: &mut Vec<[i32; 4]>, id: i32, c: &Cells, up: DVec3, below: f64, reach: f64, near: f64, planes: &[DVec4; 4]) {
    let cell = 0.5 * (c.ei.length() + c.ej.length());
    let root = 1i64 << 9;
    let k = (reach / (cell * root as f64)).ceil() as i64;
    let mut stack: Vec<(i64, i64, i64)> = (-k..k).flat_map(|y| (-k..k).map(move |x| (x * root, y * root, root))).collect();
    while let Some((x, y, n)) = stack.pop() {
        let half = 0.5 * n as f64;
        let mid = c.ei * (x as f64 + half - c.frac.x) + c.ej * (y as f64 + half - c.frac.y) - up * below;
        let r = half * cell * std::f64::consts::SQRT_2 + 1.0;
        let d = mid.length();
        if d - r > reach || d + r < near || planes.iter().any(|p| p.truncate().dot(mid) + p.w < -(r + 0.35 * d)) {
            continue;
        }
        if n == TILE {
            if out.len() < MAX_TILES {
                out.push([x as i32, y as i32, id, 0]);
            }
        } else {
            let h = n / 2;
            stack.extend([(x, y, h), (x + h, y, h), (x, y + h, h), (x + h, y + h, h)]);
        }
    }
}

impl Plants {
    /// `grids`: ground heights, densities and terrain's albedo on the lattice's nodes.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, grids: [wgpu::TextureView; 3]) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("materials.plants", SPIRV);
        let cull = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(CULL_PASS),
            layout: None,
            module: &module,
            entry_point: Some("cull_cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32, 2 => Uint32, 3 => Uint32, 4 => Uint32];
        let draw = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(DRAW_PASS),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("plant_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: INST_BYTES, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("plant_fs"),
                compilation_options: Default::default(),
                targets: &[wgpu::TextureFormat::Rgba16Float, MOTION_FORMAT].map(|format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })),
            }),
            multiview_mask: None,
            cache: None,
        });
        use wgpu::BufferUsages as B;
        let total: u32 = BUCKETS.iter().map(|b| b.1).sum();
        let args = buffer(gpu, "materials.plants_args", 16 * BUCKETS.len() as u64, B::STORAGE | B::INDIRECT | B::COPY_DST | B::COPY_SRC);
        graph.import_buffer(ARGS, args.clone());
        graph.import_buffer(INSTS, buffer(gpu, "materials.plants_instances", total as u64 * INST_BYTES, B::STORAGE | B::VERTEX));
        let shared = Rc::new(Shared {
            cull,
            draw,
            frame: buffer(gpu, "materials.plants_frame", std::mem::size_of::<PlantFrame>() as u64, B::UNIFORM | B::COPY_DST),
            tiles: buffer(gpu, "materials.plants_tiles", MAX_TILES as u64 * 16, B::STORAGE | B::COPY_DST),
            grids,
            n_tiles: Cell::new(0),
            frames: Cell::new(0),
            full: Cell::new(false),
        });
        graph.add_pass(Box::new(CullPass { shared: shared.clone(), bind: None }));
        graph.add_pass(Box::new(DrawPass { shared: shared.clone(), bind: None }));
        Self { shared, args }
    }

    /// `f`: this frame's steppe lattice and light; `below`: the camera's height over the ground,
    /// None when no ground grid is filled (nothing is drawn).
    pub fn set_frame(&self, gpu: &GpuContext, f: &MatFrame, vp: DMat4, pix: f64, below: Option<f64>) {
        let row = |i: usize| DVec4::new(vp.x_axis[i], vp.y_axis[i], vp.z_axis[i], vp.w_axis[i]);
        let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| p / p.truncate().length());
        let n = self.shared.frames.replace(self.shared.frames.get() + 1);
        if n == 100 && std::env::var_os("STW_PLANTS_COUNT").is_some() {
            eprintln!("stw: steppe plants (largest elements, drawn, room):{}", self.counts(gpu).iter().zip(BUCKETS).map(|(c, b)| format!(" {}:{c}/{}", b.0, b.1)).collect::<String>());
        }
        let t0 = std::time::Instant::now();
        let mut tiles = Vec::new();
        if let Some(below) = below {
            let up = DVec3::new(f.steppe_up[0] as f64, f.steppe_up[1] as f64, f.steppe_up[2] as f64);
            for (id, (turned, shift, kind)) in [(false, 10, 0), (true, 12, 0), (false, 8, 1), (true, 10, 1)].into_iter().enumerate() {
                let (far, foot) = REACH[kind];
                let near = if kind == 0 { f.steppe_up[3].max(f.steppe_sage[0]) } else { f.steppe_up[3] };
                tiles_in_view(&mut tiles, id as i32, &cells(f, turned, shift), up, below, far.min(foot / pix), near as f64, &planes);
            }
        }
        if n == 100 && std::env::var_os("STW_PLANTS_COUNT").is_some() {
            eprintln!("stw: steppe plants: {} of {MAX_TILES} tiles listed in {:.2} ms", tiles.len(), t0.elapsed().as_secs_f64() * 1e3);
        }
        if tiles.len() == MAX_TILES && !self.shared.full.replace(true) {
            eprintln!("stw: WARNING steppe plants: tile list full, some ground stays bare");
        }
        self.shared.n_tiles.set(tiles.len() as u32);
        let args: Vec<[u32; 4]> = BUCKETS.iter().map(|b| [3 * b.0, 0, 0, 0]).collect();
        gpu.queue.write_buffer(&self.args, 0, bytemuck::cast_slice(&args));
        if tiles.is_empty() {
            return;
        }
        gpu.queue.write_buffer(&self.shared.tiles, 0, bytemuck::cast_slice(&tiles));
        let [r, g, b, _] = f.steppe_sun_w;
        let u = PlantFrame {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            planes: planes.map(|p| p.as_vec4().to_array()),
            steppe_ij: f.steppe_ij,
            steppe_ri: f.steppe_ri,
            steppe_rj: f.steppe_rj,
            steppe_ei: f.steppe_ei,
            steppe_ej: f.steppe_ej,
            steppe_up: f.steppe_up,
            steppe_sun: f.steppe_sun,
            steppe_sage: f.steppe_sage,
            steppe_sun_w: [r, g, b, pix as f32],
            steppe_sky_w: f.steppe_sky_w,
            first: first(),
            cap: BUCKETS.map(|b| b.1),
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
    }

    /// Plants drawn per bucket in the last frame. Blocking; for measurements only.
    pub fn counts(&self, gpu: &GpuContext) -> [u32; 20] {
        use wgpu::BufferUsages as B;
        let read = buffer(gpu, "materials.plants_read", self.args.size(), B::MAP_READ | B::COPY_DST);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.args, 0, &read, 0, self.args.size());
        gpu.queue.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let v: Vec<[u32; 4]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec();
        std::array::from_fn(|i| v[i][1])
    }
}

struct CullPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for CullPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: CULL_PASS, kind: PassKind::Compute, reads: &[], writes: &[ARGS, INSTS], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(CULL_PASS),
                layout: &sh.cull.get_bind_group_layout(0),
                entries: &[bentry(0, &sh.frame), tv(1, &sh.grids[0]), tv(2, &sh.grids[1]), tv(3, &sh.grids[2]), bentry(4, &sh.tiles), bentry(5, r.buffer(INSTS)), bentry(6, r.buffer(ARGS))],
            });
            self.bind = Some((ctx.generation, bg));
        }
        if sh.n_tiles.get() == 0 {
            return;
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.cull);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.n_tiles.get(), 1, 1);
    }
}

struct DrawPass {
    shared: Rc<Shared>,
    bind: Option<wgpu::BindGroup>,
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: TREES_SURFACE, clear: None }, ColorTarget { id: MOTION, clear: None }];

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: DRAW_PASS,
            kind: PassKind::Raster(RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: &[ARGS, INSTS],
            writes: &[],
            max_dispatches: BUCKETS.len() as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if sh.n_tiles.get() == 0 {
            return;
        }
        let bind = self.bind.get_or_insert_with(|| {
            ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(DRAW_PASS), layout: &sh.draw.get_bind_group_layout(0), entries: &[bentry(0, &sh.frame)] })
        });
        let (args, insts) = (ctx.resources.buffer(ARGS), ctx.resources.buffer(INSTS));
        let mut e = ctx.raster();
        e.set_pipeline(&sh.draw);
        e.set_bind_group(0, &*bind, &[]);
        // the largest plants first: they are nearest and hide the rest
        for b in (0..10).rev().chain((10..20).rev()) {
            let at = first()[b] as u64 * INST_BYTES;
            e.set_vertex_buffer(0, insts.slice(at..at + BUCKETS[b].1 as u64 * INST_BYTES));
            e.draw_indirect(args, b as u64 * 16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cell whose foot is in the frustum lies in a listed tile, in both lattices.
    #[test]
    fn tiles_cover_what_the_camera_sees() {
        let mut f = MatFrame::zeroed();
        f.steppe_ij = [0x8123_4567, 0x3abc_def1, 4, 2];
        (f.steppe_ri[3], f.steppe_rj[3]) = (0.3, 0.8);
        (f.steppe_ei, f.steppe_ej) = ([0.0021, 0.0, 0.0, 0.0021], [0.0, 0.0022, 0.0, 0.0022]);
        let up = DVec3::Z;
        let vp = glam::DMat4::perspective_infinite_reverse_rh(0.6, 1.5, 0.1) * glam::DMat4::look_to_rh(DVec3::ZERO, DVec3::new(0.7, 0.6, -0.06), up);
        let row = |i: usize| DVec4::new(vp.x_axis[i], vp.y_axis[i], vp.z_axis[i], vp.w_axis[i]);
        let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| p / p.truncate().length());
        for (turned, shift) in [(false, 10), (true, 12)] {
            let c = cells(&f, turned, shift);
            let mut t = Vec::new();
            tiles_in_view(&mut t, 0, &c, up, 1.7, 400.0, 0.0, &planes);
            let has: std::collections::HashSet<(i32, i32)> = t.iter().map(|t| (t[0], t[1])).collect();
            assert_eq!(has.len(), t.len());
            let mut seen = 0;
            for y in -260..260i32 {
                for x in -260..260i32 {
                    let p = c.ei * (x as f64 + 0.5 - c.frac.x) + c.ej * (y as f64 + 0.5 - c.frac.y) - up * 1.7;
                    if p.length() < 400.0 && planes.iter().all(|q| q.truncate().dot(p) + q.w > 0.0) {
                        seen += 1;
                        assert!(has.contains(&(x.div_euclid(16) * 16, y.div_euclid(16) * 16)), "{x} {y}");
                    }
                }
            }
            assert!(seen > 2000, "{seen}");
            assert!(t.len() * 256 < 24 * seen, "{} tiles for {seen} cells", t.len());
        }
    }
}
