//! Bounded Olympus study. Closed joint blocks inserted before the terrain depth copy.
use glam::{DVec3, Mat4};
use stw_planet_shape::{finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets};
use stw_terrain::{
    Terrain,
    gpu::{COLOR, COLOR_FORMAT, DEPTH, Look, NORMAL, NORMAL_FORMAT},
};
use wgpu::util::DeviceExt;

const LAT: f64 = 40.6576;
const LON: f64 = -111.773;

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn instances(terrain: &Terrain, origin: DVec3) -> Vec<[[f32; 4]; 5]> {
    let mut rocks = Vec::new();
    let center = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
    for (level, half, diameter) in [(20, 102, 9.0), (21, 105, 4.2), (22, 120, 2.0)] {
        let (key, _) = normal_to_key(center, level);
        let step = 1u64 << (32 - level);
        for i in key.i - half..key.i + half {
            for j in key.j - half..key.j + half {
                let seed = hash(hash(i) ^ hash(j).rotate_left(13) ^ hash(level as u32) ^ 0x734621b9);
                if seed & 255 > 124 {
                    continue;
                }
                let u = |k| hash(seed ^ k) as f64 / 4294967296.0;
                let x = i as u64 * step + hash(seed ^ 1) as u64 % step;
                let y = j as u64 * step + hash(seed ^ 2) as u64 % step;
                let up = finest_to_normal(key.face, x, y);
                let (lat, lon) = geodetic_from_normal(up);
                let (h, n) = terrain.height_at_key(key.face, x, y, glam::DVec2::ZERO, 23);
                let p = geodetic_to_ecef(lat, lon, h) - origin;
                let steep = ((0.80 - n.dot(up)) * 4.2).clamp(0.0, 1.0);
                let rim = (i.abs_diff(key.i).max(j.abs_diff(key.j))) as f64 / half as f64;
                let radius = diameter * (0.42 + 0.39 * u(3)) * steep * ((1.0 - rim) * 5.0).min(1.0);
                let strike = up.cross(n).normalize_or_zero();
                let dip = n.cross(strike);
                let (s, c) = (0.62 * (u(4) - 0.5)).sin_cos();
                let axis = |v: DVec3, w: f64| v.as_vec3().extend(w as f32).to_array();
                let rgb = terrain
                    .albedo
                    .as_ref()
                    .and_then(|a| a.at_normal(up, 20))
                    .map_or([0.14, 0.12, 0.1], |a| a.0);
                rocks.push([
                    axis(p, u(5)),
                    axis((strike * c + dip * s) * radius * (0.29 + 0.31 * u(6)), u(7)),
                    axis((dip * c - strike * s) * radius, u(8)),
                    axis(n * radius * (0.32 + 0.36 * u(9)), u(10)),
                    [rgb[0], rgb[1], rgb[2], u(11) as f32],
                ]);
            }
        }
    }
    rocks
}

// Three octagonal rings, with a chipped shoulder between the body and cap.
const INDEX_COUNT: u32 = 44 * 3;
fn indices() -> Vec<u16> {
    let mut ix = Vec::new();
    for base in [0, 8] {
        for k in 0..8 {
            let a = base + k;
            let b = base + (k + 1) % 8;
            ix.extend([a, b, b + 8, a, b + 8, a + 8]);
        }
    }
    for k in 1..7 {
        ix.extend([0, k + 1, k, 16, 16 + k, 17 + k]);
    }
    ix
}

pub struct Blocks {
    origin: DVec3,
    frame: wgpu::Buffer,
    radius: f64,
    extents: Vec<f32>,
}

struct BlockPass {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    index: wgpu::Buffer,
    frame: wgpu::Buffer,
}

impl Blocks {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, m: &wgpu::ShaderModule, terrain: &Terrain) -> Self {
        let d = &gpu.device;
        let origin = geodetic_to_ecef(LAT.to_radians(), LON.to_radians(), 2600.0);
        let mut data = instances(terrain, origin);
        // Compact the draw list only. The persistent candidates keep their original seeds.
        let length = |a: [f32; 4]| glam::Vec3::new(a[0], a[1], a[2]).length();
        data.retain(|b| length(b[2]) > 0.0);
        data.sort_by(|a, b| length(b[2]).total_cmp(&length(a[2])));
        let extents = data.iter().map(|b| length(b[2])).collect();
        let radius = data.iter().map(|b| length(b[0])).fold(0.0, f32::max) as f64;
        eprintln!("Olympus nondegenerate blocks {}", data.len());
        let buffer = |label, contents: &[u8], usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let rocks = buffer("joint blocks", bytemuck::cast_slice(&data), wgpu::BufferUsages::STORAGE);
        let frame = buffer(
            "joint frame",
            &[0; 160],
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::INDIRECT,
        );
        let index = buffer("joint topology", bytemuck::cast_slice(&indices()), wgpu::BufferUsages::INDEX);
        let target = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("app.blocks"),
            layout: None,
            vertex: wgpu::VertexState {
                module: m,
                entry_point: Some("vs_block"),
                compilation_options: Default::default(),
                buffers: &[],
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
                module: m,
                entry_point: Some("fs_block"),
                compilation_options: Default::default(),
                targets: &[target(COLOR_FORMAT), target(NORMAL_FORMAT)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("joint blocks"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 30,
                    resource: frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 31,
                    resource: rocks.as_entire_binding(),
                },
            ],
        });
        graph.add_pass(Box::new(BlockPass {
            pipeline,
            bind,
            index,
            frame: frame.clone(),
        }));
        Self { origin, frame, radius, extents }
    }

    pub fn update(&self, gpu: &GpuContext, vp: Mat4, eye: DVec3, look: &Look, px_angle: f64) {
        // Bound the footprint by the nearest candidate centre. At the cutoff
        // the shader has already reduced the stone to zero area.
        let cutoff = ((self.origin.distance(eye) - self.radius).max(0.0) * px_angle * 0.1) as f32;
        let count = self.extents.partition_point(|&v| v > cutoff) as u32;
        let mut data = [[0.0; 4]; 10];
        data[..4].copy_from_slice(&vp.to_cols_array_2d());
        data[4] = (self.origin - eye).as_vec3().extend(cutoff).to_array();
        data[5] = look.sun.as_vec3().extend(look.sun_intensity).to_array();
        data[6] = glam::Vec3::from(look.sky).extend(look.ambient).to_array();
        data[7] = self.origin.normalize().as_vec3().extend(0.0).to_array();
        // DrawIndexedIndirectArgs at byte 128. Base vertex and first instance are zero.
        data[8] = [f32::from_bits(INDEX_COUNT), f32::from_bits(count), 0.0, 0.0];
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::cast_slice(&data));
    }
}

impl Pass for BlockPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "app.blocks",
            kind: PassKind::Raster(RasterTargets {
                color: &[
                    ColorTarget { id: COLOR, clear: None },
                    ColorTarget { id: NORMAL, clear: None },
                ],
                depth: Some(DepthTarget { id: DEPTH, clear: None }),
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
        r.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
        r.draw_indexed_indirect(&self.frame, 128);
    }
}

#[cfg(test)]
mod tests {
    use super::indices;
    use std::collections::BTreeMap;

    #[test]
    fn closed_block() {
        let mut edges = BTreeMap::new();
        let ix = indices();
        assert_eq!(ix.len(), super::INDEX_COUNT as usize);
        for tri in ix.chunks_exact(3) {
            for i in 0..3 {
                let a = tri[i];
                let b = tri[(i + 1) % 3];
                assert!(a < 24 && a != b);
                assert!(edges.insert((a, b), ()).is_none());
            }
        }
        assert!(edges.keys().all(|&(a, b)| edges.contains_key(&(b, a))));
    }
}
