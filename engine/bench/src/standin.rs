//! STAND-IN scene, not engine code: GPU-generated terrain that the golden paths fly
//! over until the `terrain` layer exists. Scorecards mark it `terrain_source:
//! "stand-in/s1-clipmap"`; its numbers are not comparable with the future engine.
//!
//! What it is: spike S1's integer-lattice heightfield (S1/S1b `noise.wgsl`: hash,
//! gradients, quintic fade, 23 octaves of 900 m x 2^-|o-3|, ridged octaves 2 to 7)
//! on a camera-centred clipmap (128 x 128 clusters of 8 x 8 cells per level, cell size
//! doubling per level, level 0 sized so a cell at nadir is `target_px` pixels). It
//! lies in the plane tangent to the sphere at the path origin, with the curvature
//! as a paraboloid drop. A compute pass (`bench.standin_terrain`) culls every
//! candidate cluster against the frustum and writes the visible ones straight into
//! render-core's cluster pools and `cull.draw_args`; render-core's visibility passes
//! draw them. So the GPU load moves with the camera, the CPU does no per-cluster work,
//! and the frame is GPU-driven like S1b.
//!
//! Differences from S1b, all on purpose and all making it a load stand-in only:
//! every visible cluster is regenerated every frame (S1b generates only the ~192 new
//! ones); a clipmap instead of S1b's screen-space-error quadtree; no residency; cells
//! project to about 2 to 8 px instead of <= 4 px. To keep the paths above ground and
//! their AGL exact, relief fades in only away from the path's track (coarse octaves 0
//! to 10 and fine octaves 11 to 22 each with their own distances, in `paths.toml`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec2, DVec3, Mat3, Mat4, Vec4};
use serde::Deserialize;
use stw_flight_camera::dmath::DEG;
use stw_flight_camera::{CameraState, DistanceSource, Ecef, PlanetShape, SurfaceQuery};
use stw_render_core::vis::{CLUSTER_HEADERS, CLUSTER_TRIANGLES, CLUSTER_VERTICES, CULL_DRAW_ARGS, FRAME_ANCHORS, MAX_TRIANGLES};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, register_pass};

pub const SOURCE: &str = "stand-in/s1-clipmap";
pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/standin_terrain.spv"));

const MAX_LEVELS: usize = 24;
const SPLIT: u32 = 11;
const N_OCT: u32 = 23;
/// Amplitude of octave 3, metres (S1). A generator constant: the node hash covers it.
pub const AMP0_M: f64 = 900.0;
/// Lattice units per metre (S1: 1/64 m finest unit).
const UNITS_PER_M: f64 = 64.0;
const ORIGIN_UNITS: f64 = 2_147_483_648.0; // 2^31
/// Clusters per clipmap level side.
pub const N_SIDE: u32 = 128;
/// Cells per cluster side (128 triangles, 81 vertices).
const CELLS: u32 = 8;

/// Terrain block of a path in `bench/paths/paths.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainConfig {
    pub source: String,
    /// Path origin, degrees: the tangent point, lattice origin and coarse-mask track start.
    pub origin: [f64; 2],
    /// Ground height above the sphere where all relief is masked, metres.
    pub base_m: f64,
    /// End of the track (degrees); the track runs from `origin` to here.
    pub track_end: [f64; 2],
    /// Coarse octaves (0 to 10) fade in between these distances from the track, metres.
    pub coarse_mask_m: [f64; 2],
    /// Fine octaves (11 to 22) fade in between these distances from the track, metres.
    pub fine_mask_m: [f64; 2],
}

/// The stand-in terrain on the CPU: frame, height mirror, and surface query.
pub struct Terrain {
    pub cfg: TerrainConfig,
    origin: Ecef,
    /// ENU at the origin: columns east, north, up (= the render frame's x, y, z).
    basis: DMat3,
    radius: f64,
    track_b: DVec2,
    /// Octave-3 amplitude used by the CPU mirror (`AMP0_M`; tests perturb it to show
    /// that the node hash sees a one-ulp change in a generator constant).
    pub amp0_m: f64,
}

impl Terrain {
    pub fn new(cfg: TerrainConfig, planet: Arc<dyn PlanetShape>) -> Terrain {
        let origin = planet.geodetic_to_ecef(cfg.origin[0] * DEG, cfg.origin[1] * DEG, 0.0);
        let basis = planet.enu_basis(origin);
        let radius = origin.length();
        let mut t = Terrain { cfg, origin, basis, radius, track_b: DVec2::ZERO, amp0_m: AMP0_M };
        let end = planet.geodetic_to_ecef(t.cfg.track_end[0] * DEG, t.cfg.track_end[1] * DEG, 0.0);
        let e = t.to_local(end);
        t.track_b = DVec2::new(e.x, e.y);
        t
    }

    /// ECEF to the render frame (x east, y north, z up at the origin), metres.
    pub fn to_local(&self, p: Ecef) -> DVec3 {
        self.basis.transpose() * (p - self.origin)
    }

    /// Terrain height above the sphere at local (x, y), all 23 octaves (the GPU uses
    /// the octaves its cell size can represent, as S1 does).
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let (mut coarse, mut fine) = (0.0, 0.0);
        let (ux, uy) = (ORIGIN_UNITS + x * UNITS_PER_M, ORIGIN_UNITS + y * UNITS_PER_M);
        for o in 0..N_OCT {
            let mut n = noise_f64(ux, uy, o);
            if (2..=7).contains(&o) {
                n = 0.55 - n.abs();
            }
            let a = amp(o) * (self.amp0_m / AMP0_M);
            if o < SPLIT { coarse += a * n } else { fine += a * n }
        }
        let p = DVec2::new(x, y);
        let dist = seg_dist(p, DVec2::ZERO, self.track_b);
        let cm = smooth_mask(self.cfg.coarse_mask_m, dist);
        let fm = smooth_mask(self.cfg.fine_mask_m, dist);
        self.cfg.base_m + coarse * cm + fine * fm
    }

    /// Render-frame z of the terrain surface at local (x, y).
    pub fn surface_z(&self, x: f64, y: f64) -> f64 {
        self.height(x, y) - (x * x + y * y) / (2.0 * self.radius)
    }
}

impl SurfaceQuery for Terrain {
    /// Vertical height above the stand-in terrain (not a true distance; fine for playback).
    fn distance(&self, p: Ecef) -> Option<(f64, DistanceSource)> {
        let l = self.to_local(p);
        Some((l.z - self.surface_z(l.x, l.y), DistanceSource::Terrain))
    }
}

/// Octave amplitude, metres: 900 m at octave 3, halving per octave away from it.
/// Exact powers of two (no libm), so the CPU mirror is the same on every machine.
fn amp(o: u32) -> f64 {
    AMP0_M / (1u64 << (o as i64 - 3).unsigned_abs()) as f64
}

fn smooth_mask(r: [f64; 2], d: f64) -> f64 {
    if r[1] <= r[0] {
        return if d >= r[0] { 1.0 } else { 0.0 };
    }
    let t = ((d - r[0]) / (r[1] - r[0])).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 > 0.0 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).length()
}

fn hash3(x: u32, y: u32, o: u32) -> u32 {
    let mut h = x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ o.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

// 1.4142 (not SQRT_2) on purpose: S1's constant, matched by the shader.
#[allow(clippy::approx_constant)]
fn grad(h: u32, fx: f64, fy: f64) -> f64 {
    match h & 7 {
        0 => fx + fy,
        1 => fx - fy,
        2 => -fx + fy,
        3 => -fx - fy,
        4 => fx * 1.4142,
        5 => -fx * 1.4142,
        6 => fy * 1.4142,
        _ => -fy * 1.4142,
    }
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// S1's lattice noise at a fractional lattice position (units), octave `o`. Equal to the
/// GPU's integer version at lattice points (up to f32 rounding there).
fn noise_f64(ux: f64, uy: f64, o: u32) -> f64 {
    let w = (1u64 << (23 - o)) as f64;
    let (gx, gy) = ((ux / w).floor(), (uy / w).floor());
    let (fx, fy) = (ux / w - gx, uy / w - gy);
    let (ix, iy) = ((gx as i64) as u32, (gy as i64) as u32);
    let (sx, sy) = (fade(fx), fade(fy));
    let a = grad(hash3(ix, iy, o), fx, fy);
    let b = grad(hash3(ix.wrapping_add(1), iy, o), fx - 1.0, fy);
    let c = grad(hash3(ix, iy.wrapping_add(1), o), fx, fy - 1.0);
    let d = grad(hash3(ix.wrapping_add(1), iy.wrapping_add(1), o), fx - 1.0, fy - 1.0);
    let ab = a + (b - a) * sx;
    let cd = c + (d - c) * sx;
    ab + (cd - ab) * sy
}

// ---- GPU side --------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Level {
    a: [u32; 4],
    b: [u32; 4],
    c: [f32; 4],
    d: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Params {
    planes: [[f32; 4]; 5],
    cam: [f32; 4],
    track: [f32; 4],
    masks: [f32; 4],
    misc: [f32; 4],
    counts: [u32; 4],
    levels: [Level; MAX_LEVELS],
}

/// Per-frame camera setup for the stand-in and the visibility passes.
pub struct FrameSetup {
    pub view_proj: Mat4,
    pub levels: u32,
    pub candidates: u32,
    pub level0_cell_m: f64,
}

/// Owns the stand-in's GPU state inside a frame graph.
pub struct Standin {
    pub terrain: Terrain,
    params: wgpu::Buffer,
    args: wgpu::Buffer,
    /// Stable node identity per pool slot (`NodeId`), written by the generate pass.
    node_ids: wgpu::Buffer,
    candidates: Rc<Cell<u32>>,
    /// Per clipmap level of the last prepared frame: (shift, origin x, origin y) in
    /// 64-bit lattice units, to turn the GPU's (level, ci, cj) into a `NodeId`.
    level_origins: RefCell<Vec<(u32, i64, i64)>>,
    pub max_clusters: u32,
    /// Level-0 cells project to about this many pixels at nadir.
    pub target_px: f64,
    width: u32,
    height: u32,
}

/// The 128 triangles of a 9 x 9 vertex grid, 8-bit local indices (as render-core's scenes).
fn grid_triangles() -> Vec<u32> {
    let mut t = Vec::with_capacity(128);
    for j in 0..8u32 {
        for i in 0..8u32 {
            let a = j * 9 + i;
            t.push(a | ((a + 1) << 8) | ((a + 10) << 16));
            t.push(a | ((a + 10) << 8) | ((a + 9) << 16));
        }
    }
    t
}

impl Standin {
    /// Imports the cluster pools and draw arguments (sized for `max_clusters`) into
    /// `graph` and registers `bench.standin_reset` and `bench.standin_terrain`.
    /// Call after `vis::add_visibility`.
    pub fn add(graph: &mut FrameGraph, gpu: &GpuContext, terrain: Terrain, width: u32, height: u32, max_clusters: u32) -> Standin {
        use wgpu::util::DeviceExt;
        let d = &gpu.device;
        let storage = |label: &str, size: u64| {
            d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false })
        };
        graph.import_buffer(CLUSTER_HEADERS, storage("clusters.headers", max_clusters as u64 * 48));
        graph.import_buffer(CLUSTER_VERTICES, storage("clusters.vertices", max_clusters as u64 * 81 * 16));
        graph.import_buffer(FRAME_ANCHORS, storage("frame.anchors", max_clusters as u64 * 16));
        graph.import_buffer(
            CLUSTER_TRIANGLES,
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("clusters.triangles"),
                contents: bytemuck::cast_slice(&grid_triangles()),
                usage: wgpu::BufferUsages::STORAGE,
            }),
        );
        let args = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cull.draw_args"),
            contents: bytemuck::cast_slice(&[MAX_TRIANGLES * 3, 0, 0, 0, 0, 0, 0, 0]),
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        });
        graph.import_buffer(CULL_DRAW_ARGS, args.clone());
        let params = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench.standin.params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let node_ids = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench.standin.node_ids"),
            size: max_clusters as u64 * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let candidates = Rc::new(Cell::new(0));
        register_pass(graph, Box::new(ResetPass { args: args.clone() }));
        let module = gpu.shader_module("standin_terrain", SPIRV);
        let pipeline = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("bench.standin_terrain"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        register_pass(
            graph,
            Box::new(GeneratePass { pipeline, params: params.clone(), node_ids: node_ids.clone(), candidates: candidates.clone(), bind: None }),
        );
        Standin { terrain, params, args, node_ids, candidates, level_origins: RefCell::new(Vec::new()), max_clusters, target_px: 4.0, width, height }
    }

    /// Writes this frame's parameters for camera state `cam`; returns the view-projection
    /// for `vis::write_uniforms`.
    pub fn prepare(&self, gpu: &GpuContext, cam: &CameraState) -> FrameSetup {
        let t = &self.terrain;
        let cam_l = t.to_local(cam.position);
        // View: camera-to-local rotation is basis^T * R(q); the view matrix is its inverse.
        let rot = t.basis.transpose() * DMat3::from_quat(cam.orientation);
        let view = Mat4::from_mat3(Mat3::from_cols(
            rot.x_axis.as_vec3(),
            rot.y_axis.as_vec3(),
            rot.z_axis.as_vec3(),
        ))
        .transpose();
        let aspect = self.width as f32 / self.height as f32;
        let proj = Mat4::perspective_infinite_reverse_rh(cam.fov_y_rad, aspect, cam.near_m as f32);
        let view_proj = proj * view;
        let (r0, r1, r2, r3) = (view_proj.row(0), view_proj.row(1), view_proj.row(2), view_proj.row(3));
        let planes: [Vec4; 5] = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2];

        let d = cam.d_raw_m.max(0.01);
        let px_angle = 2.0 * (cam.fov_y_rad as f64 * 0.5).tan() / self.height as f64;
        let cell_target_units = self.target_px * px_angle * d * UNITS_PER_M;
        let k = cell_target_units.max(1.0).log2().floor().clamp(0.0, 30.0) as u32;
        let max_dist = (20.0 * d).max(30_000.0);
        let cam_u = DVec2::new(ORIGIN_UNITS + cam_l.x * UNITS_PER_M, ORIGIN_UNITS + cam_l.y * UNITS_PER_M);
        let half = (N_SIDE / 2) as f64;
        let mut levels = [Level::default(); MAX_LEVELS];
        let mut n_levels = 0;
        let mut prev_origin: Option<(i64, i64)> = None;
        let mut origins = Vec::new();
        while n_levels < MAX_LEVELS {
            let shift = k + n_levels as u32;
            if shift > 30 {
                break;
            }
            let cell_units = (1u64 << shift) as f64;
            let cs = cell_units * CELLS as f64; // cluster size, units
            let ox = ((cam_u.x / (2.0 * cs)).floor() * 2.0 * cs - half * cs) as i64;
            let oy = ((cam_u.y / (2.0 * cs)).floor() * 2.0 * cs - half * cs) as i64;
            let (flags, hx, hy) = match prev_origin {
                Some((px, py)) => (1u32, ((px - ox) as f64 / cs) as u32, ((py - oy) as f64 / cs) as u32),
                None => (0, 0, 0),
            };
            let n_oct = N_OCT - shift.min(N_OCT);
            let coarse: f64 = (0..n_oct.min(SPLIT)).map(amp).sum();
            let fine: f64 = (SPLIT..n_oct.max(SPLIT)).map(amp).sum();
            let cell_m = cell_units / UNITS_PER_M;
            let rel = DVec2::new((ox as f64 - cam_u.x) / UNITS_PER_M, (oy as f64 - cam_u.y) / UNITS_PER_M);
            let world = DVec2::new((ox as f64 - ORIGIN_UNITS) / UNITS_PER_M, (oy as f64 - ORIGIN_UNITS) / UNITS_PER_M);
            levels[n_levels] = Level {
                a: [ox as u32, oy as u32, shift, flags],
                b: [hx, hy, n_oct, 0],
                c: [rel.x as f32, rel.y as f32, world.x as f32, world.y as f32],
                d: [cell_m as f32, coarse as f32, fine as f32, 0.0],
            };
            prev_origin = Some((ox, oy));
            origins.push((shift, ox, oy));
            n_levels += 1;
            // Stop once this level's outer edge is beyond the cull distance.
            if half * cs / UNITS_PER_M > max_dist {
                break;
            }
        }
        let candidates = n_levels as u32 * N_SIDE * N_SIDE;
        let p = Params {
            planes: planes.map(|v| v.to_array()),
            cam: [cam_l.x as f32, cam_l.y as f32, cam_l.z as f32, max_dist as f32],
            track: [0.0, 0.0, t.track_b.x as f32, t.track_b.y as f32],
            masks: [
                t.cfg.coarse_mask_m[0] as f32,
                t.cfg.coarse_mask_m[1] as f32,
                t.cfg.fine_mask_m[0] as f32,
                t.cfg.fine_mask_m[1] as f32,
            ],
            misc: [0.0, 0.0, t.cfg.base_m as f32, (0.5 / t.radius) as f32],
            counts: [n_levels as u32, N_SIDE, self.max_clusters, candidates],
            levels,
        };
        gpu.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        self.candidates.set(candidates);
        *self.level_origins.borrow_mut() = origins;
        FrameSetup { view_proj, levels: n_levels as u32, candidates, level0_cell_m: (1u64 << k) as f64 / UNITS_PER_M }
    }

    /// Blocking read of `[clusters drawn, clusters dropped for lack of pool space]` for
    /// the last finished frame. Tests and determinism checks only, never in a timed loop.
    pub fn read_counts(&self, graph: &mut FrameGraph, gpu: &GpuContext) -> (u32, u32) {
        graph.finish(gpu);
        let v = read_u32s(gpu, &self.args, 32);
        (v[1], v[4])
    }

    /// Blocking read of the stable identity of pool slots `0..count` for the last
    /// finished frame (determinism checks only, never in a timed loop).
    pub fn read_node_ids(&self, graph: &mut FrameGraph, gpu: &GpuContext, count: u32) -> Vec<NodeId> {
        graph.finish(gpu);
        let count = count.min(self.max_clusters);
        if count == 0 {
            return Vec::new();
        }
        let v = read_u32s(gpu, &self.node_ids, count as u64 * 16);
        let origins = self.level_origins.borrow();
        v.chunks_exact(4)
            .map(|c| {
                let (shift, ox, oy) = origins.get(c[0] as usize).copied().unwrap_or((u32::MAX, i64::MIN, i64::MIN));
                debug_assert_eq!(shift, c[3]);
                let cs = (CELLS as i64) << shift;
                NodeId { shift, x: ox + c[1] as i64 * cs, y: oy + c[2] as i64 * cs }
            })
            .collect()
    }
}

/// Stable identity of a stand-in node (cluster): its cell size `2^shift` lattice units
/// and the lattice coordinates of its corner (64-bit, path origin at 2^31). Unlike the
/// pool slot it does not depend on the order in which GPU workgroups claim slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId {
    pub shift: u32,
    pub x: i64,
    pub y: i64,
}

impl NodeId {
    /// Render-frame (x, y) in metres of the node's centre vertex (vertex 40 of 81).
    pub fn centre_m(&self) -> (f64, f64) {
        let half = ((CELLS as i64 / 2) << self.shift) as f64;
        let to_m = |u: i64| ((u - ORIGIN_UNITS as i64) as f64 + half) / UNITS_PER_M;
        (to_m(self.x), to_m(self.y))
    }
}

fn read_u32s(gpu: &GpuContext, src: &wgpu::Buffer, size: u64) -> Vec<u32> {
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench.readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let v: Vec<u32> = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    dst.unmap();
    v
}

struct ResetPass {
    args: wgpu::Buffer,
}

impl Pass for ResetPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "bench.standin_reset", kind: PassKind::Copy, reads: &[], writes: &[CULL_DRAW_ARGS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let enc = ctx.encoder();
        enc.clear_buffer(&self.args, 4, Some(4)); // instance count
        enc.clear_buffer(&self.args, 16, Some(4)); // overflow counter
    }
}

struct GeneratePass {
    pipeline: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    node_ids: wgpu::Buffer,
    candidates: Rc<Cell<u32>>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for GeneratePass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "bench.standin_terrain",
            kind: PassKind::Compute,
            reads: &[CULL_DRAW_ARGS],
            writes: &[CULL_DRAW_ARGS, CLUSTER_HEADERS, CLUSTER_VERTICES, FRAME_ANCHORS],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bench.standin_terrain"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: r.binding(CULL_DRAW_ARGS) },
                    wgpu::BindGroupEntry { binding: 2, resource: r.binding(CLUSTER_HEADERS) },
                    wgpu::BindGroupEntry { binding: 3, resource: r.binding(CLUSTER_VERTICES) },
                    wgpu::BindGroupEntry { binding: 4, resource: r.binding(FRAME_ANCHORS) },
                    wgpu::BindGroupEntry { binding: 5, resource: self.node_ids.as_entire_binding() },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let groups = self.candidates.get().div_ceil(64);
        if groups == 0 {
            return;
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, bg, &[]);
        c.dispatch_workgroups(groups, 1, 1);
    }
}
