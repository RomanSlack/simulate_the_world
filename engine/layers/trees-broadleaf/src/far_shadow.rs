//! Shadow of the placed broadleaves on the ground past the tree sun map, out to the stand's
//! hand-over. Two rings of leaf optical depth on the plane across the sun, splatted from the
//! trees' own leaves (`shaders/far_shadow.slang`, read by `shaders/far_shadow_read.slang`).
//! The rings are drawn again only when the sun, the trees or the camera have moved enough,
//! so a still frame pays for the lookup alone.

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DVec3, DVec4};
use stw_render_core::{FrameGraph, GpuContext, ResourceId};

use crate::pass::Inst;

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/far_shadow.spv"));

/// Array of the two rings: leaf optical depth, and that times the leaves' height (km).
pub const FAR_SHADOW: ResourceId = ResourceId::Shared("trees_broadleaf.far_shadow");
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const N: u32 = 2048;
/// Half extents (m): 0.9 m and 2.7 m texels. The reader has the same two numbers.
const HALF_M: [f64; 2] = [921.6, 2764.8];
/// Leaves splatted per tree, by ring.
const SPLATS: [u32; 2] = [48, 12];
/// Trunk width over tree height, a middle value of the species.
const TRUNK: f32 = 0.05;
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
    fade: [f32; 4],
}

/// What the rings on the GPU were drawn for.
#[derive(Clone, Copy)]
struct Drawn {
    sun: DVec3,
    cam: DVec3,
    centre: [f64; 2],
    axes: [DVec3; 2],
    leaf_off: bool,
}

pub struct FarShadow {
    splat: wgpu::RenderPipeline,
    frames: [wgpu::Buffer; 2],
    binds: [wgpu::BindGroup; 2],
    rings: [wgpu::TextureView; 2],
    inst: Option<wgpu::Buffer>,
    count: u32,
    drawn: Option<Drawn>,
    on: bool,
}

impl FarShadow {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, archs: &wgpu::Buffer, leaves: &wgpu::Buffer) -> Self {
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
        Self { splat, frames, binds, rings, inst: None, count: 0, drawn: None, on: std::env::var("STW_TREE_FAR").as_deref() != Ok("0") }
    }

    /// The trees changed. `trees` stand relative to their anchor; `seed` holds the bits of the
    /// hand-over rank (below 0: never fades).
    pub(crate) fn set_trees(&mut self, gpu: &GpuContext, trees: &[Inst]) {
        self.count = trees.len() as u32;
        self.drawn = None;
        self.inst = (!trees.is_empty()).then(|| {
            use wgpu::util::DeviceExt;
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("trees_broadleaf.far_shadow_trees"),
                contents: bytemuck::cast_slice(trees),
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
        let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        for ring in 0..2 {
            let f = FrameU {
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
                p.draw(0..6 * (SPLATS[ring] + 3), 0..self.count);
            }
        }
        gpu.queue.submit([enc.finish()]);
        self.drawn = Some(Drawn { sun, cam, centre, axes, leaf_off });
    }

    /// Camera-relative ECEF to map metres (x, y) and height in the anchor's frame (km). All
    /// zero before the first draw. `enu`: the anchor's axes; `cam`: the camera in its frame.
    pub fn matrix(&self, enu: DMat3, cam: DVec3) -> DMat4 {
        self.drawn.filter(|_| self.on).map_or(DMat4::ZERO, |d| plane(d.axes, d.centre, enu, cam))
    }
}

fn plane(axes: [DVec3; 2], centre: [f64; 2], enu: DMat3, cam: DVec3) -> DMat4 {
    let row = |a: DVec3, c: f64| (enu * a).extend(cam.dot(a) - c);
    DMat4::from_cols(row(axes[0], centre[0]), row(axes[1], centre[1]), (enu * DVec3::Z / 1000.0).extend(cam.z / 1000.0), DVec4::W).transpose()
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
        let m = plane(axes, centre, enu, cam);
        let q = m * p.extend(1.0);
        assert!((q.x - (tree.dot(axes[0]) - centre[0])).abs() < 1e-6);
        assert!((q.y - (tree.dot(axes[1]) - centre[1])).abs() < 1e-6);
        assert!((q.z - tree.z / 1000.0).abs() < 1e-9);
        // A point down the sun ray lands on the same map position, lower.
        let ground = m * (p - enu * sun * 30.0).extend(1.0);
        assert!((ground.x - q.x).abs() < 1e-6 && (ground.y - q.y).abs() < 1e-6 && ground.z < q.z);
    }

    #[test]
    fn outer_texels_hold_whole_inner_texels() {
        assert_eq!(HALF_M[1] / HALF_M[0], 3.0);
    }
}
