//! Shadow of the placed broadleaves on the ground past the tree sun map, out to the stand's
//! hand-over. Two rings of leaf optical depth on the plane across the sun, splatted from the
//! trees' own leaves (`shaders/far_shadow.slang`, read by `shaders/far_shadow_read.slang`).
//! The rings are drawn again only when the sun, the trees or the camera have moved enough,
//! so a still frame pays for the lookup alone.

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DVec2, DVec3, DVec4};
use stw_render_core::{FrameGraph, GpuContext, ResourceId};

use crate::pass::Inst;

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/far_shadow.spv"));

/// Array of the two rings: leaf optical depth, and that times the leaves' height
/// (km) over a plane through the trees' feet. Half floats sum with a relative error near
/// 0.1%, so heights must stay small: 500 m from zero the error reached 1.9 m (p99).
pub const FAR_SHADOW: ResourceId = ResourceId::Shared("trees_broadleaf.far_shadow");
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const N: u32 = 2048;
/// Half extents (m): 0.9 m and 2.7 m texels. The reader has the same two numbers.
const HALF_M: [f64; 2] = [921.6, 2764.8];
/// The outer ring is read only past this distance from its centre (`far_tree_sun`, m).
const OUTER_FROM_M: f64 = 700.0;
/// Leaves splatted per tree, by ring.
const SPLATS: [u32; 2] = [48, 12];
/// Trunk width over tree height, a middle value of the species.
const TRUNK: f32 = 0.05;
/// Trees are drawn by square cells of the anchor's plane, this many each way.
const CELLS: usize = 24;
/// Redraw after the camera moved this far (m) or the sun turned this much (radians).
const MOVE_M: f64 = 40.0;
const TURN: f64 = 0.002;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameU {
    u: [f32; 4],
    v: [f32; 4],
    cam: [f32; 4],
    leaf: [f32; 4],
    rise: [f32; 4],
    fade: [f32; 4],
}

/// What the rings on the GPU were drawn for.
#[derive(Clone, Copy)]
struct Drawn {
    sun: DVec3,
    cam: DVec3,
    centre: [f64; 2],
    axes: [DVec3; 2],
    rise: DVec4,
    leaf_off: bool,
}

/// Trees of one cell: their instances and the box around their splats (anchor's frame, m).
struct Cell {
    trees: std::ops::Range<u32>,
    low: DVec3,
    high: DVec3,
}

impl Cell {
    /// Whether the cell's shadow can touch the square of half extent `half` on the map plane.
    fn reaches(&self, axes: [DVec3; 2], centre: [f64; 2], half: f64) -> bool {
        let (mid, size) = (0.5 * (self.low + self.high), 0.5 * (self.high - self.low));
        (0..2).all(|k| (axes[k].dot(mid) - centre[k]).abs() <= half + axes[k].abs().dot(size))
    }

    /// Whether all of the cell's shadow lies inside that square.
    fn inside(&self, axes: [DVec3; 2], centre: [f64; 2], half: f64) -> bool {
        let (mid, size) = (0.5 * (self.low + self.high), 0.5 * (self.high - self.low));
        (0..2).all(|k| (axes[k].dot(mid) - centre[k]).abs() + axes[k].abs().dot(size) <= half)
    }
}

pub struct FarShadow {
    splat: wgpu::RenderPipeline,
    frames: [wgpu::Buffer; 2],
    binds: [wgpu::BindGroup; 2],
    rings: [wgpu::TextureView; 2],
    inst: Option<wgpu::Buffer>,
    cells: Vec<Cell>,
    /// Bounding radius of each archetype at scale 1 (m).
    reach: Vec<f32>,
    /// Mean foot of the trees, and slope of the plane through the feet.
    feet: (DVec3, DVec2),
    drawn: Option<Drawn>,
    on: bool,
}

impl FarShadow {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, archs: &wgpu::Buffer, leaves: &wgpu::Buffer, reach: Vec<f32>) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("trees_broadleaf.far_shadow", SPIRV);
        let tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(FAR_SHADOW.name()),
            size: wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 2 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let iattrs = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x2, 6 => Uint32, 7 => Uint32];
        let inst = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &iattrs })];
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let splat = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(FAR_SHADOW.name()),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("splat_vs"), compilation_options: Default::default(), buffers: &inst },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("splat_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let frames = [0, 1].map(|_| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("trees_broadleaf.far_shadow_frame"),
                size: std::mem::size_of::<FrameU>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let bind = |frame: &wgpu::Buffer| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(FAR_SHADOW.name()),
                layout: &splat.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: archs.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: leaves.as_entire_binding() },
                ],
            })
        };
        let binds = [bind(&frames[0]), bind(&frames[1])];
        let rings = [0, 1].map(|ring| {
            tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: ring,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        graph.import_texture(FAR_SHADOW, tex);
        Self { splat, frames, binds, rings, inst: None, cells: Vec::new(), reach, feet: Default::default(), drawn: None, on: std::env::var("STW_TREE_FAR").as_deref() != Ok("0") }
    }

    /// The trees changed. `trees` stand relative to their anchor; `seed` holds the bits of the
    /// hand-over rank (below 0: never fades).
    pub(crate) fn set_trees(&mut self, gpu: &GpuContext, mut trees: Vec<Inst>) {
        self.feet = fit(&trees);
        self.cells = cells(&mut trees, &self.reach);
        self.drawn = None;
        self.inst = (!trees.is_empty()).then(|| {
            use wgpu::util::DeviceExt;
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("trees_broadleaf.far_shadow_trees"),
                contents: bytemuck::cast_slice(&trees),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
    }

    /// Brings the rings up to date. `cam` and `sun` are in the anchor's frame.
    pub fn update(&mut self, gpu: &GpuContext, cam: DVec3, sun: DVec3, fade_m: [f64; 2], leaf_off: bool) {
        if self.drawn.is_some_and(|d| d.cam.distance(cam) < MOVE_M && d.sun.distance(sun) < TURN && d.leaf_off == leaf_off) {
            return;
        }
        let right = sun.cross(if sun.z.abs() < 0.95 { DVec3::Z } else { DVec3::Y }).normalize();
        let axes = [right, sun.cross(right)];
        // Whole texels of the outer ring are whole texels of the inner one.
        let texel = 2.0 * HALF_M[1] / N as f64;
        let centre = axes.map(|a| (cam.dot(a) / texel).round() * texel);
        let rise = rise(self.feet, sun);
        let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        for ring in 0..2 {
            let f = FrameU {
                rise: rise.as_vec4().to_array(),
                u: v4(axes[0], -centre[0]),
                v: v4(axes[1], -centre[1]),
                cam: v4(cam, HALF_M[ring]),
                leaf: [SPLATS[ring] as f32, 0.7 * (2.0 * HALF_M[ring] / N as f64) as f32, foliage(leaf_off), TRUNK],
                fade: [fade_m[0] as f32, fade_m[1] as f32, 0.0, 0.0],
            };
            gpu.queue.write_buffer(&self.frames[ring], 0, bytemuck::bytes_of(&f));
        }
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(FAR_SHADOW.name()) });
        for (ring, view) in self.rings.iter().enumerate() {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(FAR_SHADOW.name()),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            if let Some(inst) = &self.inst {
                p.set_pipeline(&self.splat);
                p.set_bind_group(0, &self.binds[ring], &[]);
                p.set_vertex_buffer(0, inst.slice(..));
                for c in self.cells.iter().filter(|c| *crate::pass::CUTS & 8 == 0 || c.reaches(axes, centre, HALF_M[ring]) && !(ring == 1 && c.inside(axes, centre, OUTER_FROM_M))) {
                    p.draw(0..6 * (SPLATS[ring] + 3), c.trees.clone());
                }
            }
        }
        gpu.queue.submit([enc.finish()]);
        self.drawn = Some(Drawn { sun, cam, centre, axes, rise, leaf_off });
    }

    /// Camera-relative ECEF to map metres (x, y) and height over the trees' plane (km). All
    /// zero before the first draw. `enu`: the anchor's axes; `cam`: the camera in its frame.
    pub fn matrix(&self, enu: DMat3, cam: DVec3) -> DMat4 {
        self.drawn.filter(|_| self.on).map_or(DMat4::ZERO, |d| plane(d.axes, d.centre, d.rise, enu, cam))
    }
}

/// Sorts the trees by cell and bounds each cell's splats: a splat reaches at most 2.6 of its
/// radius, itself under half a crown radius or a trunk's seventh, from a point of the tree.
fn cells(trees: &mut [Inst], reach: &[f32]) -> Vec<Cell> {
    let edge = trees.iter().map(|t| t.pos[0].abs().max(t.pos[1].abs())).fold(1.0, f32::max);
    let of = |t: &Inst| {
        let k = |v: f32| (((v / edge * 0.5 + 0.5) * CELLS as f32) as usize).min(CELLS - 1);
        k(t.pos[1]) * CELLS + k(t.pos[0])
    };
    trees.sort_by_key(of);
    let mut out = Vec::new();
    let mut at = 0;
    for list in trees.chunk_by(|a, b| of(a) == of(b)) {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for t in list {
            let foot = DVec3::new(t.pos[0] as f64, t.pos[1] as f64, t.pos[2] as f64);
            let wide = t.rot[0].hypot(t.rot[1]).max(1.0); // a thinned stem carries its width in the yaw
            let r = 3.0 * (reach[t.arch as usize] * t.pos[3] * wide) as f64 + 10.0;
            low = low.min(foot - r);
            high = high.max(foot + r);
        }
        out.push(Cell { trees: at..at + list.len() as u32, low, high });
        at += list.len() as u32;
    }
    out
}

/// Least squares plane through the trees' feet: mean foot, and slope in x and y.
fn fit(trees: &[Inst]) -> (DVec3, DVec2) {
    let foot = |t: &Inst| DVec3::new(t.pos[0] as f64, t.pos[1] as f64, t.pos[2] as f64);
    let mean = trees.iter().map(foot).sum::<DVec3>() / trees.len().max(1) as f64;
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (1.0, 0.0, 1.0, 0.0, 0.0);
    for d in trees.iter().map(|t| foot(t) - mean) {
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
        xz += d.x * d.z;
        yz += d.y * d.z;
    }
    let det = xx * yy - xy * xy;
    (mean, if det > 1e-6 * xx * yy { DVec2::new(xz * yy - yz * xy, yz * xx - xz * xy) / det } else { DVec2::ZERO })
}

/// Height over the plane as dot(xyz, position) + w. The plane is flattened where needed so
/// that the way to the sun always climbs away from it, at half its true rate or more.
fn rise((mean, slope): (DVec3, DVec2), sun: DVec3) -> DVec4 {
    let along = slope.dot(sun.truncate());
    let k = if along > 0.0 { (0.5 * sun.z.max(0.0) / along).min(1.0) } else { 1.0 };
    let n = DVec3::new(-k * slope.x, -k * slope.y, 1.0);
    n.extend(-n.dot(mean))
}

fn plane(axes: [DVec3; 2], centre: [f64; 2], rise: DVec4, enu: DMat3, cam: DVec3) -> DMat4 {
    let row = |a: DVec3, c: f64| (enu * a).extend(cam.dot(a) - c);
    DMat4::from_cols(row(axes[0], centre[0]), row(axes[1], centre[1]), (enu * rise.truncate() / 1000.0).extend((cam.dot(rise.truncate()) + rise.w) / 1000.0), DVec4::W).transpose()
}

/// Share of the summer optical depth left: bare twigs in winter.
fn foliage(leaf_off: bool) -> f32 {
    // The mean extinction of a crown counts clumping (0.7) that the splats show themselves.
    (if leaf_off { 0.15 } else { 1.0 }) / 0.7
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reader's transform puts a tree where the splat pass drew it.
    #[test]
    fn reader_and_splats_use_the_same_plane() {
        let sun = DVec3::new(0.5, -0.6, 0.4).normalize();
        let enu = DMat3::from_axis_angle(DVec3::new(0.3, 0.2, 0.9).normalize(), 1.1);
        let cam = DVec3::new(120.0, -40.0, 1310.0);
        let right = sun.cross(DVec3::Z).normalize();
        let axes = [right, sun.cross(right)];
        let centre = axes.map(|a| cam.dot(a).round());
        let tree = DVec3::new(900.0, 300.0, 1290.0);
        let p = enu * (tree - cam);
        let up = rise((DVec3::new(100.0, 50.0, 1200.0), DVec2::new(0.3, -0.5)), sun);
        let m = plane(axes, centre, up, enu, cam);
        let q = m * p.extend(1.0);
        assert!((q.x - (tree.dot(axes[0]) - centre[0])).abs() < 1e-6);
        assert!((q.y - (tree.dot(axes[1]) - centre[1])).abs() < 1e-6);
        assert!((q.z - (tree.dot(up.truncate()) + up.w) / 1000.0).abs() < 1e-9);
        // A point down the sun ray lands on the same map position, lower, also where the
        // slope is steeper than the sun is high.
        let ground = m * (p - enu * sun * 30.0).extend(1.0);
        assert!((ground.x - q.x).abs() < 1e-6 && (ground.y - q.y).abs() < 1e-6 && ground.z < q.z);
    }

    /// Every tree is in one cell, and a cell left out of a ring holds no tree near it.
    #[test]
    fn cells_left_out_hold_no_shadow() {
        let mut trees: Vec<Inst> = (0..4000u32)
            .map(|i| {
                let (x, y) = ((i * 7919 % 6001) as f32 - 3000.0, (i * 104_729 % 5987) as f32 - 2993.0);
                Inst { pos: [x, y, 1500.0 + 0.4 * x, 0.5 + (i % 7) as f32 * 0.2], rot: [1.0, 0.0], seed: i, arch: i % 2 }
            })
            .collect();
        let reach = [6.0, 14.0];
        let cells = cells(&mut trees, &reach);
        assert_eq!(cells.iter().map(|c| c.trees.len()).sum::<usize>(), trees.len());
        assert!(cells.windows(2).all(|c| c[0].trees.end == c[1].trees.start));
        let mut seeds: Vec<u32> = trees.iter().map(|t| t.seed).collect();
        seeds.sort_unstable();
        assert!(seeds.iter().enumerate().all(|(k, &s)| k as u32 == s));
        let sun = DVec3::new(0.5, -0.6, 0.4).normalize();
        let right = sun.cross(DVec3::Z).normalize();
        let axes = [right, sun.cross(right)];
        let centre = axes.map(|a| DVec3::new(300.0, -200.0, 1620.0).dot(a));
        for c in cells.iter().filter(|c| c.inside(axes, centre, OUTER_FROM_M)) {
            for t in &trees[c.trees.start as usize..c.trees.end as usize] {
                let foot = DVec3::new(t.pos[0] as f64, t.pos[1] as f64, t.pos[2] as f64);
                assert!((0..2).all(|k| (axes[k].dot(foot) - centre[k]).abs() < OUTER_FROM_M));
            }
        }
        let mut drawn = 0;
        for c in &cells {
            if c.reaches(axes, centre, HALF_M[0]) {
                drawn += c.trees.len();
                continue;
            }
            for t in &trees[c.trees.start as usize..c.trees.end as usize] {
                let foot = DVec3::new(t.pos[0] as f64, t.pos[1] as f64, t.pos[2] as f64);
                let r = 3.0 * (reach[t.arch as usize] * t.pos[3]) as f64;
                assert!((0..2).any(|k| (axes[k].dot(foot) - centre[k]).abs() > HALF_M[0] + r));
            }
        }
        assert!(drawn > 0 && drawn < trees.len() / 2, "{drawn}");
    }

    #[test]
    fn heights_stay_small_on_a_slope() {
        let trees: Vec<Inst> = (0..400)
            .map(|i| {
                let (x, y) = ((i % 20) as f32 * 200.0 - 1900.0, (i / 20) as f32 * 200.0 - 1900.0);
                Inst { pos: [x, y, 1500.0 + 0.4 * x - 0.2 * y, 1.0], rot: [1.0, 0.0], seed: 0, arch: 0 }
            })
            .collect();
        let up = rise(fit(&trees), DVec3::new(-0.6, 0.0, 0.8));
        for t in &trees {
            let foot = DVec3::new(t.pos[0] as f64, t.pos[1] as f64, t.pos[2] as f64);
            assert!((foot.dot(up.truncate()) + up.w).abs() < 1.0);
        }
    }

    #[test]
    fn outer_texels_hold_whole_inner_texels() {
        assert_eq!(HALF_M[1] / HALF_M[0], 3.0);
    }
}
