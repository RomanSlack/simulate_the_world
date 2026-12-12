//! `terrain_micro.detail`: the GPU pass (three compute dispatches: detail, quarter-resolution shadows, apply) and its per-frame inputs.

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec3};
use stw_core_coords::CameraState;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::ground::{Consts, GEOM_PX, OctCam, Schedule, lowbias32};
use crate::recipe::GroundRecipe;
use crate::tables::Tables;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/micro.spv"));
pub const PASS_NAME: &str = "terrain_micro.detail";
/// Rgba16Float: xyz shading normal (ECEF axes, unit), w displacement along the view
/// ray (m, negative: the ground is nearer than terrain's surface). Sky: all 0.
pub const SURFACE: ResourceId = ResourceId::Shared("terrain_micro.surface");
/// Rgba16Float: rgb albedo ratio (multiply the ground's base albedo by it), a direct-sun
/// factor (multiply the direct sun term by it: sun visibility through the grains times
/// the sub-pixel Lambert and normalization factors, >= 0, about 1 on average); a < 0
/// where no detail is drawn (keep terrain's own shading there). Normalized so the area
/// mean of the shaded ground equals the base albedo with flat shading at every
/// footprint (tables.rs).
pub const MATERIAL: ResourceId = ResourceId::Shared("terrain_micro.material");
/// Octaves the GPU frame uniform has room for.
pub const MAX_OCTAVES: usize = 16;
/// Region size (degrees of latitude and longitude): each region has its own tangent
/// plane and lattice seed (README, Open questions: seams at region borders).
pub const REGION_DEG: f64 = 0.25;
/// Default cap on march steps per octave.
pub const MAX_STEPS: u32 = 16;
pub const SILHOUETTE: f32 = 8.0;
pub const BISECT_PX: f32 = 2.0;
/// Sample points per level of the statistics tables.
pub const TABLE_SAMPLES: usize = 4096;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MicroFrame {
    pub c2e: [[f32; 4]; 3],
    pub e2w: [[f32; 4]; 3],
    pub proj: [f32; 4],
    pub res: [f32; 4],
    pub jit: [f32; 4],
    pub lod: [f32; 4],
    pub sun: [f32; 4],
    pub iflags: [u32; 4],
    pub misc: [f32; 4],
    pub shd: [f32; 4],
    pub cam: [[i32; 4]; MAX_OCTAVES],
}

/// Per-frame options (the defaults are the engine's).
#[derive(Clone, Copy, Debug)]
pub struct FrameOpts {
    /// false: no detail (the "before" view, and the B2 reference of the consistency check).
    pub detail: bool,
    pub shadows: bool,
    /// Sub-pixel jitter (px) of the view rays (resolved frames of the pop gate).
    pub jitter: [f32; 2],
    /// Camera the level of detail is chosen from (ECEF); None = the camera. The pop
    /// gate renders a frame with the previous frame's camera here.
    pub lod_camera: Option<DVec3>,
    /// March step cap per octave.
    pub max_steps: u32,
    /// Lateral march step <= `silhouette` x sqrt(grain size x pixel footprint).
    pub silhouette: f32,
    /// Bisect a hit down to this many pixels.
    pub bisect_px: f32,
    /// Size (px) at which a group of octaves starts to become geometry (ground::GEOM_PX).
    pub geom_px: f32,
    /// Primary march: grid traversal with per-grain Newton intersection (terrain-micro-0004)
    /// instead of fixed lateral steps and bisection.
    pub trace: bool,
    /// Shadow march step (x grain size).
    pub shadow_step: f32,
    /// Fixed-step shadows: grains smaller than this (px) cast none. Quarter-resolution
    /// shadows: casters fade in from a quarter of this to this size (px).
    pub shadow_px: f32,
    /// Shadow march step cap per octave.
    pub shadow_steps: u32,
    /// Sun shadows traced exactly at quarter resolution from casters of at least
    /// `shadow_px` px (terrain-micro-0005), instead of the fixed-step march per pixel.
    pub shadow_quarter: bool,
    /// The level of detail's footprint is stretched by 1 / incidence on the base plane,
    /// with the incidence floored here (1: no stretch).
    pub inc_floor: f32,
    /// Quarter-resolution shadows: half-width (px of footprint) of the ramp over the sun
    /// ray's clearance (at least the sun disc's penumbra); 0: binary hits.
    pub soft_k: f32,
    /// Debug: `terrain_micro.material` holds grain-function evaluations per pixel
    /// (march, bisection, shadows) and the geometric octave count instead.
    pub count: bool,
}

impl Default for FrameOpts {
    fn default() -> Self {
        FrameOpts {
            detail: true,
            shadows: true,
            jitter: [0.0; 2],
            lod_camera: None,
            max_steps: MAX_STEPS,
            silhouette: SILHOUETTE,
            bisect_px: BISECT_PX,
            geom_px: GEOM_PX as f32,
            trace: true,
            shadow_step: 0.3,
            shadow_px: 16.0,
            shadow_steps: 8,
            shadow_quarter: true,
            inc_floor: 0.05,
            soft_k: 0.0,
            count: false,
        }
    }
}

/// The region a position belongs to: a planet-fixed anchor on the ellipsoid, its ENU
/// basis and its lattice seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub index: [i32; 2],
    pub anchor: DVec3,
    /// Columns east, north, up (ECEF).
    pub basis: DMat3,
    pub seed: u32,
}

impl Region {
    pub fn of(p: DVec3) -> Self {
        let (lat, lon, _) = ecef_to_geodetic(p);
        let index = [(lat.to_degrees() / REGION_DEG).floor() as i32, (lon.to_degrees() / REGION_DEG).floor() as i32];
        let (la, lo) = (((index[0] as f64 + 0.5) * REGION_DEG).to_radians(), ((index[1] as f64 + 0.5) * REGION_DEG).to_radians());
        let up = normal_from_geodetic(la, lo);
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let north = up.cross(east);
        let seed = lowbias32(lowbias32(index[0] as u32 ^ 0x7E77_A1C0) ^ (index[1] as u32).wrapping_mul(0x9E37_79B9));
        Region { index, anchor: geodetic_to_ecef(la, lo, 0.0), basis: DMat3::from_cols(east, north, up), seed }
    }

    /// Position in the region's tangent frame (m).
    pub fn local(&self, p: DVec3) -> DVec3 {
        self.basis.transpose() * (p - self.anchor)
    }
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    shadow: wgpu::ComputePipeline,
    apply: wgpu::ComputePipeline,
    /// Private targets of the quarter-resolution shadows (terrain-micro-0005).
    pre: wgpu::TextureView,
    hit_t: wgpu::TextureView,
    hit_ta: wgpu::TextureView,
    hit_id: wgpu::TextureView,
    vis: wgpu::TextureView,
    uniforms: wgpu::Buffer,
    octs: wgpu::Buffer,
    rc: wgpu::Buffer,
    tbl: wgpu::Buffer,
    width: u32,
    height: u32,
}

/// Owns the pass and its CPU side.
pub struct TerrainMicro {
    shared: Rc<Shared>,
    pub consts: Consts,
    pub tables: Tables,
    pub recipe: GroundRecipe,
    module: wgpu::ShaderModule,
}

fn storage(gpu: &GpuContext, label: &str, data: &[u8]) -> wgpu::Buffer {
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: data.len().max(16) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&b, 0, data);
    b
}

/// GPU octave table (64 bytes per octave, `Oct` in the shader): the octave's constants
/// and its group's cross-fade (`Schedule`).
pub fn gpu_octaves(k: &Consts) -> Vec<[[f32; 4]; 4]> {
    let sch = Schedule::new(k);
    k.oct
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (g, gr) = sch.groups.iter().enumerate().find(|(_, g)| (g.first..g.end).contains(&i)).unwrap();
            [
                [o.d, o.cell, o.occ, o.h_ratio],
                [o.angular, o.pe, o.kind as f32, o.slots as f32],
                [o.elong[0], o.elong[1], o.bury[0], o.bury[1]],
                [o.hmax, gr.d.log2() as f32, gr.log2_r as f32, g as f32],
            ]
        })
        .collect()
}

/// GPU recipe constants (`rc` in the shader).
pub fn gpu_recipe(k: &Consts) -> Vec<[f32; 4]> {
    let mut v = vec![[0.0f32; 4]; 6];
    for (i, (rgb, cum)) in k.lith.iter().enumerate().take(4) {
        v[i] = [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, *cum as f32];
    }
    v[4] = [k.rock_sat as f32, k.rock_val as f32, k.rock_var as f32, k.lichen as f32];
    v[5] = [k.matrix[0] as f32, k.matrix[1] as f32, k.matrix[2] as f32, 0.0];
    v
}

impl MicroFrame {
    /// Frame uniform for probes and tests: lattice cells given directly, identity axes.
    pub fn for_probe(k: &Consts, seed: u32, cams: &[OctCam]) -> Self {
        let mut f = MicroFrame::zeroed();
        let id = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        f.c2e = id;
        f.e2w = id;
        f.iflags = [k.oct.len() as u32, seed, k.lith.len() as u32, MAX_STEPS];
        f.misc = [(GEOM_PX as f32).log2(), 0.0, 1.0, 0.0];
        f.shd = [0.3, 0.0, 8.0, 0.0];
        for (i, c) in cams.iter().enumerate().take(MAX_OCTAVES) {
            f.cam[i] = [c.cell[0], c.cell[1], c.frac[0].to_bits() as i32, c.frac[1].to_bits() as i32];
        }
        f
    }
}

impl TerrainMicro {
    /// Creates and imports `terrain_micro.surface` and `terrain_micro.material`, builds
    /// the consistency tables (or takes prebuilt ones) and registers the pass. The
    /// caller provides `vis.depth` (terrain's depth, with TEXTURE_BINDING).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, recipe: GroundRecipe, tables: Option<Tables>) -> Self {
        let consts = Consts::new(&recipe);
        assert!(consts.oct.len() <= MAX_OCTAVES && consts.lith.len() <= 4);
        let tables = tables.unwrap_or_else(|| Tables::build(&consts, TABLE_SAMPLES));
        let dev = &gpu.device;
        let module = gpu.shader_module("terrain_micro", SPIRV);
        let pipe = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(PASS_NAME),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipeline = pipe("micro_main");
        let shadow = pipe("shadow_main");
        let apply = pipe("apply_main");
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain_micro.frame"),
            size: std::mem::size_of::<MicroFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let octs = storage(gpu, "terrain_micro.octaves", bytemuck::cast_slice(&gpu_octaves(&consts)));
        let rc = storage(gpu, "terrain_micro.recipe", bytemuck::cast_slice(&gpu_recipe(&consts)));
        let tbl = storage(gpu, "terrain_micro.tables", bytemuck::cast_slice(&tables.gpu_rows()));
        let tex_f = |label: &str, width: u32, height: u32, format: wgpu::TextureFormat| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let tex = |id: ResourceId| tex_f(id.name(), width, height, wgpu::TextureFormat::Rgba16Float);
        graph.import_texture(SURFACE, tex(SURFACE));
        graph.import_texture(MATERIAL, tex(MATERIAL));
        let view = |t: wgpu::Texture| t.create_view(&Default::default());
        let (qw, qh) = (width.div_ceil(2), height.div_ceil(2));
        use wgpu::TextureFormat as Tf;
        let shared = Rc::new(Shared {
            pipeline,
            shadow,
            apply,
            pre: view(tex_f("terrain_micro.pre_material", width, height, Tf::Rgba16Float)),
            hit_t: view(tex_f("terrain_micro.hit_t", width, height, Tf::R32Float)),
            hit_ta: view(tex_f("terrain_micro.hit_ta", width, height, Tf::R32Float)),
            hit_id: view(tex_f("terrain_micro.hit_id", width, height, Tf::Rgba32Uint)),
            vis: view(tex_f("terrain_micro.shadow_vis", qw, qh, Tf::Rgba32Float)),
            uniforms,
            octs,
            rc,
            tbl,
            width,
            height,
        });
        graph.add_pass(Box::new(MicroPass { shared: shared.clone(), bind: None }));
        TerrainMicro { shared, consts, tables, recipe, module }
    }

    /// The frame uniform for camera `cam` (sun: unit ECEF direction to the Sun).
    pub fn frame_uniform(&self, cam: &CameraState, sun: DVec3, o: &FrameOpts) -> (MicroFrame, Region) {
        let reg = Region::of(cam.pos);
        let local = reg.local(cam.pos);
        let inv = cam.rot.inverse();
        let mut f = MicroFrame::zeroed();
        for k in 0..3 {
            let b = reg.basis.col(k);
            let r = inv * b;
            f.c2e[k] = [r.x as f32, r.y as f32, r.z as f32, 0.0];
            f.e2w[k] = [reg.basis.col(0)[k] as f32, reg.basis.col(1)[k] as f32, reg.basis.col(2)[k] as f32, 0.0];
        }
        let tany = (cam.fov_y * 0.5).tan();
        let (w, h) = (cam.viewport.x as f64, cam.viewport.y as f64);
        f.proj = [(tany * w / h) as f32, tany as f32, cam.near as f32, (cam.fov_y / h) as f32];
        f.res = [w as f32, h as f32, (1.0 / w) as f32, (1.0 / h) as f32];
        f.jit = [o.jitter[0], o.jitter[1], if o.count { 2.0 } else { o.detail as u32 as f32 }, o.shadows as u32 as f32];
        let lod = reg.basis.transpose() * (o.lod_camera.unwrap_or(cam.pos) - cam.pos);
        f.lod = [lod.x as f32, lod.y as f32, lod.z as f32, o.silhouette];
        let s = (reg.basis.transpose() * sun).normalize();
        f.sun = [s.x as f32, s.y as f32, s.z as f32, o.bisect_px];
        f.misc = [o.geom_px.log2(), o.trace as u32 as f32, o.inc_floor, o.soft_k];
        f.shd = [o.shadow_step, o.shadow_px, o.shadow_steps as f32, o.shadow_quarter as u32 as f32];
        f.iflags = [self.consts.oct.len() as u32, reg.seed, self.consts.lith.len() as u32, o.max_steps];
        for (i, oc) in self.consts.oct.iter().enumerate() {
            let c = OctCam::new([local.x, local.y], oc.cell as f64);
            f.cam[i] = [c.cell[0], c.cell[1], c.frac[0].to_bits() as i32, c.frac[1].to_bits() as i32];
        }
        (f, reg)
    }

    /// Writes this frame's inputs. Call before `FrameGraph::run_frame`.
    pub fn set_frame(&self, gpu: &GpuContext, cam: &CameraState, sun: DVec3, o: &FrameOpts) -> Region {
        let (f, reg) = self.frame_uniform(cam, sun, o);
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&f));
        reg
    }

    /// Evaluates the GPU point sample at camera-relative probe points (x, y, foot, 0)
    /// with frame uniform `f` (lattice cells from `MicroFrame::for_probe`). Returns per
    /// point (h, top octave, id bits, 0) and (albedo rgb, 0). Blocking; tests only.
    pub fn probe(&self, gpu: &GpuContext, f: &MicroFrame, pts: &[[f32; 4]]) -> Vec<[[f32; 4]; 2]> {
        let dev = &gpu.device;
        let t0 = std::time::Instant::now();
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("terrain_micro.probe"),
            layout: None,
            module: &self.module,
            entry_point: Some("probe_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let u = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe.frame"),
            size: std::mem::size_of::<MicroFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&u, 0, bytemuck::bytes_of(f));
        let pin = storage(gpu, "probe.in", bytemuck::cast_slice(pts));
        let size = (pts.len() * 32) as u64;
        let pout = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe.out"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe.read"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[entry(0, &u), entry(1, &self.shared.octs), entry(2, &self.shared.rc), entry(7, &pin), entry(8, &pout)],
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            p.set_pipeline(&pipeline);
            p.set_bind_group(0, &bg, &[]);
            p.dispatch_workgroups((pts.len() as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&pout, 0, &read, 0, size);
        if std::env::var_os("STW_MICRO_DEBUG").is_some() {
            eprintln!("probe: pipeline and buffers {:.2} s", t0.elapsed().as_secs_f64());
        }
        gpu.queue.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        if std::env::var_os("STW_MICRO_DEBUG").is_some() {
            eprintln!("probe: done {:.2} s", t0.elapsed().as_secs_f64());
        }
        let v: Vec<[[f32; 4]; 2]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec();
        v
    }
}

fn pv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}

struct MicroPass {
    shared: Rc<Shared>,
    /// Bind groups of micro_main, shadow_main and apply_main.
    bind: Option<(u64, [wgpu::BindGroup; 3])>,
}

impl Pass for MicroPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[VIS_DEPTH, stw_terrain::gpu::NORMAL], writes: &[SURFACE, MATERIAL], max_dispatches: 3 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let tv = |binding, id| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(r.view(id)) };
            let dev = &ctx.gpu.device;
            let bg = |p: &wgpu::ComputePipeline, entries: &[wgpu::BindGroupEntry]| {
                dev.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_NAME), layout: &p.get_bind_group_layout(0), entries })
            };
            let main = bg(
                &sh.pipeline,
                &[
                    entry(0, &sh.uniforms),
                    entry(1, &sh.octs),
                    entry(2, &sh.rc),
                    entry(3, &sh.tbl),
                    tv(4, VIS_DEPTH),
                    tv(5, SURFACE),
                    pv(6, &sh.pre),
                    tv(9, stw_terrain::gpu::NORMAL),
                    pv(10, &sh.hit_ta),
                    pv(12, &sh.hit_t),
                    pv(20, &sh.hit_id),
                ],
            );
            let shadow = bg(&sh.shadow, &[entry(0, &sh.uniforms), entry(1, &sh.octs), entry(3, &sh.tbl), tv(4, VIS_DEPTH), pv(11, &sh.hit_ta), pv(15, &sh.vis), pv(17, &sh.hit_t), pv(21, &sh.hit_id)]);
            let apply = bg(&sh.apply, &[entry(0, &sh.uniforms), pv(16, &sh.vis), pv(17, &sh.hit_t), pv(18, &sh.pre), tv(19, MATERIAL)]);
            self.bind = Some((ctx.generation, [main, shadow, apply]));
        }
        let b = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipeline);
        c.set_bind_group(0, &b[0], &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
        c.set_pipeline(&sh.shadow);
        c.set_bind_group(0, &b[1], &[]);
        c.dispatch_workgroups(sh.width.div_ceil(2).div_ceil(8), sh.height.div_ceil(2).div_ceil(8), 1);
        c.set_pipeline(&sh.apply);
        c.set_bind_group(0, &b[2], &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}
