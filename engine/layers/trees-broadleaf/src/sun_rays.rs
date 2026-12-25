//! Hardware ray traced sun shadows of the near broadleaves (ADR 0163), off by default:
//! `STW_SUN_RAYS=1` on a GPU with ray queries. The trees within [`reach_m`] leave the sun map
//! and are traced leaf by leaf instead; every other caster stays in the map, so nothing is
//! counted twice. Output: [`SUN_RAYS`], the share of the sun's disc seen past those trees,
//! which the resolve multiplies into the sunlight.
//!
//! One bottom level structure per crown shape and per its wood, built when a tree of that
//! shape first comes near. The top level is rebuilt when the set of near trees changes.
//! The structures hold still leaves: wind moves the drawn crown but not yet its shadow.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec3};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};

use crate::crown::{Leaf, TWIG};
use crate::grow::Vertex;
use crate::species::SPECIES;

pub const SUN_RAYS: ResourceId = ResourceId::Shared("trees_broadleaf.sun_rays");
pub const PASS_NAME: &str = "trees_broadleaf.sun_rays";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// Two per tree (wood, leaves).
const MAX_INSTANCES: usize = 2048;
/// Tangent of the sun's radius (0.533 degrees across).
const SUN_RADIUS: f32 = 0.00465;
/// Trees traced at once.
pub(crate) const MAX_TREES: usize = MAX_INSTANCES / 2;
/// Over the tallest crown (m): how far up a ray must look.
const TALLEST_M: f64 = 40.0;
const WOOD_MASK: u8 = 1;
const LEAF_MASK: u8 = 2;

fn setting(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Asked for, and the device can do it.
pub fn enabled(gpu: &GpuContext) -> bool {
    std::env::var("STW_SUN_RAYS").as_deref() == Ok("1") && gpu.features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
}

/// Trees whose stem is this near the camera are traced (m).
pub fn reach_m() -> f64 {
    setting("STW_SUN_RAYS_M", 100.0)
}

/// Where one crown shape's wood lies in the pass's vertex and index buffers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WoodRange {
    pub first_vertex: u32,
    pub vertices: u32,
    pub first_index: u32,
    pub indices: u32,
}

/// A near tree: position in the placement's frame (m), scale, yaw, crown shape, in leaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NearTree {
    pub pos: [f64; 3],
    pub scale: f32,
    pub rot: [f32; 2],
    pub arch: u32,
    pub leafy: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Uniform {
    inv_view_proj: [[f32; 4]; 4],
    to_trees: [[f32; 4]; 4],
    tree_sun: [[f32; 4]; 4],
    sun: [f32; 4],
    info: [u32; 4],
    tune: [f32; 4],
}

struct Built {
    blas: wgpu::Blas,
    compact: bool,
}

struct State {
    wood: Vec<Option<Built>>,
    leaves: Vec<Option<Built>>,
    tlas: wgpu::Tlas,
    set: Option<Vec<NearTree>>,
}

struct Shared {
    uniform: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
    state: RefCell<State>,
}

pub(crate) struct SunRays {
    shared: Rc<Shared>,
    woods: Vec<WoodRange>,
    /// Per crown shape: the kites' corners (tree metres).
    kites: Vec<Vec<[f32; 3]>>,
    rays: u32,
    stats: bool,
    frame: u32,
}

/// What a frame looks like to the rays.
pub(crate) struct RayFrame {
    pub view_proj: DMat4,
    /// Camera-relative ECEF to the placement's frame.
    pub to_trees: DMat4,
    pub tree_sun: DMat4,
    /// In the placement's frame.
    pub sun: DVec3,
}

/// The four corners (stalk, right, tip, left) of a leaf at rest, in tree metres. Twin of
/// `leaves_vs` in shaders/leaves.slang at full detail in still air.
fn kite(leaf: &Leaf, origin: Vec3, extent: f32, species: usize, shoot_m: f32) -> [Vec3; 4] {
    let [x, y, z, _] = leaf.0;
    let s = &SPECIES[species];
    let p = origin + Vec3::new((x & 65535) as f32, (x >> 16) as f32, (y & 65535) as f32) * (extent / 65535.0);
    let fx = (y >> 16 & 255) as f32 / 255.0 * 2.0 - 1.0;
    let fy = (y >> 24) as f32 / 255.0 * 2.0 - 1.0;
    let mut n = Vec3::new(fx, fy, 1.0 - fx.abs() - fy.abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    let n = n.normalize();
    let ta = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }.cross(n).normalize();
    let bi = n.cross(ta);
    let (sin, cos) = ((z & 255) as f32 * (std::f32::consts::TAU / 256.0)).sin_cos();
    let along = ta * cos + bi * sin;
    let across = n.cross(along);
    let size = z >> 8 & 255;
    std::array::from_fn(|k| {
        let side = [0.0f32, 1.0, 0.0, -1.0][k];
        if size >= TWIG {
            // One piece of a shoot, 7 mm across at the wood and 2 mm at the tip.
            let (t, side) = [(0.0, -1.0), (0.0, 1.0), (1.0, 1.0), (1.0, -1.0)][k];
            let half_m = 0.0036 - 0.00065 * ((size - TWIG) as f32 + t);
            p + along * ((t - 0.5) * shoot_m) + across * (side * half_m)
        } else {
            let t = [0.0, s.blade_at, 1.0, s.blade_at][k];
            let half = 0.5 * s.blade_w;
            let q = along * (t - 0.4) + across * (side * half) + n * (side.abs() * half * 0.25 - 0.10 * t * t);
            p + q * (s.blade_m * size as f32 / 128.0)
        }
    })
}

/// The corners of a crown's leaves.
pub(crate) fn kites(leaves: &[Leaf], origin: Vec3, extent: f32, species: usize, shoot_m: f32) -> Vec<[f32; 3]> {
    leaves.iter().flat_map(|l| kite(l, origin, extent, species, shoot_m).map(|v| v.to_array())).collect()
}

/// Row-major 3 x 4 transform from a crown's frame to the placement's.
fn transform(t: &NearTree) -> [f32; 12] {
    let (s, [c, d]) = (t.scale, t.rot);
    [s * c, -s * d, 0.0, t.pos[0] as f32, s * d, s * c, 0.0, t.pos[1] as f32, 0.0, 0.0, s, t.pos[2] as f32]
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: SUN_RAYS, clear: Some(wgpu::Color::WHITE) }];

impl SunRays {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, woods: Vec<WoodRange>, kites: Vec<Vec<[f32; 3]>>) -> Self {
        let dev = &gpu.device;
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS_NAME),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/sun_rays.wgsl").into()),
        });
        let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("full_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("sun_rays_fs"), compilation_options: Default::default(), targets: &[Some(FORMAT.into())] }),
            multiview_mask: None,
            cache: None,
        });
        graph.import_texture(SUN_RAYS, dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(SUN_RAYS.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        let uniform = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some(PASS_NAME),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tlas = dev.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some(PASS_NAME),
            max_instances: MAX_INSTANCES as u32,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        let empty = || (0..woods.len()).map(|_| None).collect();
        let state = RefCell::new(State { wood: empty(), leaves: empty(), tlas, set: None });
        let shared = Rc::new(Shared { uniform, pipeline, state });
        graph.add_pass(Box::new(RayPass { shared: shared.clone(), bind: None }));
        eprintln!("trees-broadleaf: sun rays within {} m", reach_m());
        SunRays { shared, woods, kites, rays: setting("STW_SUN_RAYS_N", 4.0).max(1.0) as u32, stats: std::env::var_os("STW_SUN_RAYS_STATS").is_some(), frame: 0 }
    }

    /// Builds what the near trees `set` need and writes the frame's uniforms. `vbuf`, `ibuf`:
    /// the pass's wood; `leaf_idx`: two triangles per leaf over four corners.
    pub fn set_frame(&mut self, gpu: &GpuContext, f: &RayFrame, set: Vec<NearTree>, vbuf: &wgpu::Buffer, ibuf: &wgpu::Buffer, leaf_idx: &wgpu::Buffer) {
        self.frame = self.frame.wrapping_add(1);
        let u = Uniform {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            to_trees: f.to_trees.as_mat4().to_cols_array_2d(),
            tree_sun: f.tree_sun.as_mat4().to_cols_array_2d(),
            sun: [f.sun.x as f32, f.sun.y as f32, f.sun.z as f32, SUN_RADIUS],
            info: [self.rays, self.frame, 0, 0],
            tune: [(TALLEST_M / f.sun.z.max(0.05)) as f32, 0.02, 0.36, 0.92],
        };
        gpu.queue.write_buffer(&self.shared.uniform, 0, bytemuck::bytes_of(&u));
        let mut guard = self.shared.state.borrow_mut();
        let st = &mut *guard;
        // The driver's first structures are about twice the size they need.
        let mut smaller = 0;
        for b in st.wood.iter_mut().chain(&mut st.leaves).flatten() {
            if !b.compact && b.blas.ready_for_compaction() {
                b.blas = gpu.queue.compact_blas(&b.blas);
                b.compact = true;
                smaller += 1;
            }
        }
        if smaller == 0 && st.set.as_ref() == Some(&set) {
            return;
        }
        debug_assert!(set.len() <= MAX_TREES);
        let near = &set[..];
        self.build(gpu, st, near, vbuf, ibuf, leaf_idx);
        if self.stats {
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let bytes: u64 = gpu.device.generate_allocator_report().map_or(0, |r| r.allocations.iter().filter(|a| a.name.contains(PASS_NAME)).map(|a| a.size).sum());
            let shapes = st.wood.iter().chain(&st.leaves).flatten().count();
            eprintln!("trees-broadleaf: sun rays: {} trees, {shapes} structures, {:.1} MB, {smaller} compacted now", near.len(), bytes as f64 / 1e6);
        }
        st.set = Some(set);
    }

    fn build(&self, gpu: &GpuContext, st: &mut State, near: &[NearTree], vbuf: &wgpu::Buffer, ibuf: &wgpu::Buffer, leaf_idx: &wgpu::Buffer) {
        use wgpu::util::DeviceExt;
        let start = Instant::now();
        let dev = &gpu.device;
        // Shapes seen for the first time: (crown shape, leaves, size, vertices).
        let mut jobs: Vec<(usize, bool, wgpu::BlasTriangleGeometrySizeDescriptor, Option<wgpu::Buffer>)> = Vec::new();
        for t in near {
            let a = t.arch as usize;
            for leafy in [false, true] {
                let have = if leafy { &mut st.leaves[a] } else { &mut st.wood[a] };
                if have.is_some() || (leafy && !t.leafy) {
                    continue;
                }
                let (vertices, indices) = if leafy { (self.kites[a].len() as u32, self.kites[a].len() as u32 / 4 * 6) } else { (self.woods[a].vertices, self.woods[a].indices) };
                let size = wgpu::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: wgpu::VertexFormat::Float32x3,
                    vertex_count: vertices,
                    index_format: Some(wgpu::IndexFormat::Uint32),
                    index_count: Some(indices),
                    flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                };
                let blas = dev.create_blas(
                    &wgpu::CreateBlasDescriptor {
                        label: Some(PASS_NAME),
                        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE | wgpu::AccelerationStructureFlags::ALLOW_COMPACTION,
                        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                    },
                    wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
                );
                *have = Some(Built { blas, compact: false });
                let corners = leafy.then(|| dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("trees_broadleaf.leaf_corners"),
                    contents: bytemuck::cast_slice(&self.kites[a]),
                    usage: wgpu::BufferUsages::BLAS_INPUT,
                }));
                jobs.push((a, leafy, size, corners));
            }
        }
        for i in 0..MAX_INSTANCES {
            let t = near.get(i / 2);
            let built = t.and_then(|t| if i % 2 == 0 { st.wood[t.arch as usize].as_ref() } else { st.leaves[t.arch as usize].as_ref().filter(|_| t.leafy) });
            let new = t.zip(built).map(|(t, b)| {
                wgpu::TlasInstance::new(&b.blas, transform(t), t.arch, if i % 2 == 0 { WOOD_MASK } else { LEAF_MASK }, 0, wgpu::AccelerationStructureInstanceFlags::FRONT_FACE_CCW)
            });
            if new.is_some() || st.tlas[i].is_some() {
                st.tlas[i] = new;
            }
        }
        let entries: Vec<_> = jobs
            .iter()
            .map(|(a, leafy, size, corners)| {
                let w = self.woods[*a];
                let g = wgpu::BlasTriangleGeometry {
                    size,
                    vertex_buffer: corners.as_ref().unwrap_or(vbuf),
                    first_vertex: if *leafy { 0 } else { w.first_vertex },
                    vertex_stride: if *leafy { 12 } else { std::mem::size_of::<Vertex>() as u64 },
                    index_buffer: Some(if *leafy { leaf_idx } else { ibuf }),
                    first_index: Some(if *leafy { 0 } else { w.first_index }),
                    transform_buffer: None,
                    transform_buffer_offset: None,
                };
                let blas = if *leafy { &st.leaves[*a] } else { &st.wood[*a] };
                wgpu::BlasBuildEntry { blas: &blas.as_ref().unwrap().blas, geometry: wgpu::BlasGeometries::TriangleGeometries(vec![g]) }
            })
            .collect();
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.build_acceleration_structures(entries.iter(), [&st.tlas]);
        let made = start.elapsed();
        if self.stats {
            // Time the build alone: earlier work first.
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        }
        let sent = Instant::now();
        gpu.queue.submit([enc.finish()]);
        if self.stats {
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            let tris: u32 = jobs.iter().map(|j| j.2.index_count.unwrap_or(0) / 3).sum();
            eprintln!("trees-broadleaf: sun rays: {} structures, {tris} triangles, CPU {:.2} ms, submit to done {:.2} ms", jobs.len(), made.as_secs_f64() * 1e3, sent.elapsed().as_secs_f64() * 1e3);
        }
        for (a, leafy, ..) in &jobs {
            let b = if *leafy { &st.leaves[*a] } else { &st.wood[*a] };
            b.as_ref().unwrap().blas.prepare_compaction_async(|_| {});
        }
    }
}

struct RayPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for RayPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_NAME,
            kind: PassKind::Raster(RasterTargets { color: TARGET, depth: None }),
            reads: &[VIS_DEPTH, crate::pass::SURFACE],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let st = sh.state.borrow();
        if st.set.as_ref().is_none_or(|s| s.is_empty()) {
            return; // cleared to full sun
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let group = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(r.view(crate::pass::SURFACE)) },
                    wgpu::BindGroupEntry { binding: 3, resource: st.tlas.as_binding() },
                ],
            });
            self.bind = Some((ctx.generation, group));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&sh.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traced_leaves_have_the_species_blade_length_and_stay_in_the_crown() {
        for c in crate::crown::library() {
            let s = &SPECIES[c.arch.species as usize];
            let sample: Vec<Leaf> = c.leaves.iter().copied().step_by(997).collect();
            for (l, k) in sample.iter().zip(kites(&sample, c.origin, c.extent, c.arch.species as usize, c.shoot_m).chunks(4)) {
                let v = |i: usize| Vec3::from_array(k[i]);
                let size = l.0[2] >> 8 & 255;
                let want = if size >= TWIG { c.shoot_m } else { s.blade_m * size as f32 / 128.0 * (1.0f32 + 0.01).sqrt() };
                assert!((v(0).distance(v(2)) / want - 1.0).abs() < 0.01, "{} against {want}", v(0).distance(v(2)));
                assert!((v(0) - Vec3::Z * 0.5 * c.arch.height_m).length() < c.arch.bound_r + 1.0);
            }
        }
    }

    #[test]
    fn a_trees_transform_turns_scales_then_moves() {
        let t = NearTree { pos: [10.0, 20.0, 1400.0], scale: 2.0, rot: [0.0, 1.0], arch: 0, leafy: true };
        let m = transform(&t);
        let at = |p: [f32; 3]| [0, 1, 2].map(|r| m[4 * r] * p[0] + m[4 * r + 1] * p[1] + m[4 * r + 2] * p[2] + m[4 * r + 3]);
        // `yaw` in leaves.slang: x' = x c - y s, y' = x s + y c.
        assert_eq!(at([1.0, 0.0, 3.0]), [10.0, 22.0, 1406.0]);
    }

    #[test]
    fn wood_faces_outward() {
        // Counter-clockwise from outside, or FRONT_ONLY skips the wrong side.
        let c = &crate::crown::library()[0];
        let m = &c.arch.bark[0];
        let (mut out, mut all) = (0, 0);
        for t in m.indices.chunks(3) {
            let v = |i: usize| m.vertices[t[i] as usize];
            let p = |i: usize| Vec3::from_array(v(i).pos);
            let n = (p(1) - p(0)).cross(p(2) - p(0));
            out += (n.dot(Vec3::from_array(v(0).nrm)) > 0.0) as u32;
            all += 1;
        }
        assert!(out * 100 > all * 97, "{out} of {all}");
    }
}
