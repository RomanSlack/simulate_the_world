//! Local free surface for the loaded clast patch. The mesh is immutable.
//! Vertex displacement, visibility and normals run on the GPU each frame.
use crate::Rivers;
use glam::DVec3;
use stw_render_core::{
    ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind,
    RasterTargets, ResourceId, TransientDesc, vis::VIS_DEPTH,
};
use wgpu::util::DeviceExt;

pub const MAP: ResourceId = ResourceId::Transient("water.rivers.surface");
const DEPTH: ResourceId = ResourceId::Transient("water.rivers.surface_z");
const NAME: &str = "water.rivers.mesh";
const N: u32 = 321;
const DX: f64 = 0.08;

struct Sheet {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

// Chainage of the upstream jet that feeds each receiving segment.
// The bubble propagation pass already resets at a chain break.
fn upstream_impacts(sources: &[[f32; 4]]) -> Vec<f32> {
    let mut last = 0.;
    sources
        .iter()
        .map(|&[incoming, _, landing, strength]| {
            if incoming == 0. {
                last = 0.;
            }
            let upstream = last;
            if strength > 0. {
                last = landing;
            }
            upstream
        })
        .collect()
}

// Compare the vertical drop over a half-width to channel depth.
// Where the drop dominates, use the rock-following film and airborne
// jet instead of bridging uneven terrain with the surveyed pool plane.
// vs_sheet smooths this weight together with the patch and bank fades.
fn mesh_support(seg: &crate::SegmentGpu) -> f32 {
    let run = (seg.a[2] - seg.a[0]).hypot(seg.a[3] - seg.a[1]);
    let grade = (seg.b[0] - seg.b[1]) / run.max(0.001);
    let relief = grade * seg.half_width() / seg.b[3].max(0.01);
    (2. - relief).clamp(0., 1.)
}

pub fn register(
    gpu: &GpuContext,
    graph: &mut FrameGraph,
    rivers: &Rivers,
    frame: &wgpu::Buffer,
    wake: &wgpu::Texture,
    module: &wgpu::ShaderModule,
    sources: &[[f32; 4]],
) -> Option<DVec3> {
    if std::env::var("STW_FREE_SURFACE").as_deref() != Ok("1") {
        return None;
    }
    let loc = std::env::var("STW_RIVER_BLOCKS").ok()?;
    let (lat, lon) = loc.split_once(',')?;
    let (e0, n0) = rivers.plane_geodetic(lat.trim().parse().ok()?, lon.trim().parse().ok()?, 1800.);
    let (anchor, east, north) = rivers.plane_frame();
    let up = east.cross(north);
    let centre = anchor + east * e0 + north * n0;
    let origin = centre + up * (1800. - stw_planet_shape::ecef_to_geodetic(centre).2);
    let impacts = upstream_impacts(sources);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut heights = Vec::new();
    for y in 0..N {
        for x in 0..N {
            let e = e0 + DX * (x as f64 - (N / 2) as f64);
            let n = n0 + DX * (y as f64 - (N / 2) as f64);
            let Some(c) = rivers.channel_at_plane(e, n) else {
                vertices.push([[0f32; 4]; 3]);
                heights.push(f64::NAN);
                continue;
            };
            let p = anchor + east * e + north * n;
            let dh = c.surface_h - stw_planet_shape::ecef_to_geodetic(p).2;
            let pos = p + up * (dh / up.dot(p.normalize())) - origin;
            let rim = x.min(y).min(N - 1 - x).min(N - 1 - y) as f32 * DX as f32;
            let bank = (1. - c.across.abs()) * c.half_width_m;
            // Store energy and distance in the spare channels. Evaluate landing
            // energy once here, leaving only displacement to the vertex shader.
            let [incoming, rate, landing, strength] = sources[c.segment as usize];
            let seg = rivers.segments[c.segment as usize];
            let along = ((e - f64::from(seg.a[0])) * f64::from(c.dir[0])
                + (n - f64::from(seg.a[1])) * f64::from(c.dir[1])) as f32;
            let chain = seg.d[0] + along;
            let dx = chain - landing;
            let trail = incoming * (-rate * along.max(0.)).exp();
            let core = strength * (-rate * dx.max(0.)).exp() * (1. + dx / 0.38).clamp(0., 1.);
            let energy = (trail + (1. - trail) * core) * (1. - c.across * c.across).max(0.);
            // Select the stronger source on shelves between two drops.
            let distance = if core > trail {
                dx
            } else {
                chain - impacts[c.segment as usize]
            };
            vertices.push([
                [
                    pos.x as f32,
                    pos.y as f32,
                    pos.z as f32,
                    (rim * 0.4).min(bank * 2.).min(mesh_support(&seg)),
                ],
                [e as f32, n as f32, c.dir[0], c.dir[1]],
                [c.velocity_ms, c.depth_m, energy, distance],
            ]);
            heights.push(c.surface_h);
            let i = y * N + x;
            if x > 0
                && y > 0
                && [i - 1, i - N, i - N - 1]
                    .iter()
                    .all(|&j| (heights[j as usize] - c.surface_h).abs() < DX)
            {
                indices.extend([i - N - 1, i - N, i, i, i - 1, i - N - 1]);
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    let size = graph.resources().texture(VIS_DEPTH).size();
    let color = wgpu::TextureFormat::Rgba16Float;
    let depth = wgpu::TextureFormat::Depth32Float;
    for (id, format) in [(MAP, color), (DEPTH, depth)] {
        graph.declare_transient(
            id,
            TransientDesc::Texture {
                size,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
            },
        );
    }
    let d = &gpu.device;
    let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(NAME),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_sheet"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 48,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4],
            })],
        },
        primitive: Default::default(),
        multisample: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_sheet"),
            compilation_options: Default::default(),
            targets: &[Some(color.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(NAME),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: frame.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(
                    &wake.create_view(&Default::default()),
                ),
            },
        ],
    });
    let buffer = |contents: &[u8], usage| {
        d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(NAME),
            contents,
            usage,
        })
    };
    graph.add_pass(Box::new(Sheet {
        pipeline,
        bind,
        vertices: buffer(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
        indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
        count: indices.len() as u32,
    }));
    graph.set_timing_group(NAME, "water");
    Some(origin)
}

impl Pass for Sheet {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: NAME,
            kind: PassKind::Raster(RasterTargets {
                color: &[ColorTarget {
                    id: MAP,
                    clear: Some(wgpu::Color::TRANSPARENT),
                }],
                depth: Some(DepthTarget {
                    id: DEPTH,
                    clear: Some(0.),
                }),
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind, &[]);
        r.set_vertex_buffer(0, self.vertices.slice(..));
        r.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        r.draw_indexed(0..self.count, 0, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shallow_chutes_yield_to_the_bed_while_pools_retain_waves() {
        let mut seg = crate::SegmentGpu { a: [0., 0., 4., 0.], b: [9., 9., 2., 0.5], ..Default::default() };
        assert_eq!(mesh_support(&seg), 1.);
        seg.b[1] = 7.5;
        assert_eq!(mesh_support(&seg), 0.5);
        seg.b[3] = 0.25;
        assert_eq!(mesh_support(&seg), 0.);
        seg.b[3] = 1.;
        assert_eq!(mesh_support(&seg), 1.);
    }

    #[test]
    fn new_jet_replaces_old_and_dry_break_resets() {
        let sources = [
            [0., 1., 5., 0.9],
            [0.5, 1., 0., 0.],
            [0.1, 1., 8., 0.7],
            [0.2, 1., 0., 0.],
            [0., 1., 0., 0.],
        ];
        assert_eq!(upstream_impacts(&sources), [0., 5., 5., 8., 0.]);
    }
}
