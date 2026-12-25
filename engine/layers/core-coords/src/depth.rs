//! Depth-pair test (`core-coords-0005`): does the engine's depth setup keep
//! two parallel surfaces apart?
//!
//! [`DepthPairProbe`] draws surfaces through the blessed vertex path into a
//! `Depth32Float` target with exactly the engine's depth state (research 01
//! section 6): reversed-Z, infinite far plane, `CompareFunction::Greater`,
//! near plane from [`crate::near_plane`]. Each surface writes its id into an
//! `R32Uint` colour target, which is read back and counted.

use crate::gpu::{headless_device, load_spirv};
use crate::{AnchorRte, CameraGpu};
use glam::Vec3;
use wgpu::util::DeviceExt;

const DEPTH_SPV: &[u8] = include_bytes!("../shaders/gen/depth_pairs.spv");

/// The engine's depth format and compare function (Precision model point 6).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const DEPTH_COMPARE: wgpu::CompareFunction = wgpu::CompareFunction::Greater;
/// Reversed-Z clears depth to 0 (the infinitely far plane).
pub const DEPTH_CLEAR: f32 = 0.0;

/// One vertex of a test surface. Matches `SurfaceVertex` in
/// `shaders/depth_pairs.slang` (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SurfaceVertex {
    pub local_pos: [f32; 3],
    pub id: u32,
}

/// Two triangles covering the square [-half, half]^2 at local height `z`.
pub fn square(half: f32, z: f32, id: u32) -> [SurfaceVertex; 6] {
    let v = |x: f32, y: f32| SurfaceVertex {
        local_pos: Vec3::new(x, y, z).to_array(),
        id,
    };
    [
        v(-half, -half),
        v(half, -half),
        v(half, half),
        v(-half, -half),
        v(half, half),
        v(-half, half),
    ]
}

pub struct DepthPairProbe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    pub adapter: String,
    pub driver: String,
}

impl DepthPairProbe {
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        let module = load_spirv(&device, "depth_pairs.slang", DEPTH_SPV);
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("depth bgl"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, storage),
                entry(2, storage),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("depth layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("depth pairs"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(DEPTH_COMPARE),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::R32Uint.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(DepthPairProbe {
            device,
            queue,
            pipeline,
            bgl,
            adapter,
            driver,
        })
    }

    /// Draws `draws` (vertex ranges into `verts`, in order) into a
    /// `width` x `height` target cleared to id 0, and returns the count of
    /// pixels holding each id 0..=max_id.
    pub fn render_counts(
        &self,
        camera: &CameraGpu,
        anchor: &AnchorRte,
        verts: &[SurfaceVertex],
        draws: &[std::ops::Range<u32>],
        (width, height): (u32, u32),
        max_id: u32,
    ) -> Vec<u64> {
        let d = &self.device;
        let buf = |data: &[u8], usage, label| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage,
            })
        };
        let cam_b = buf(
            bytemuck::bytes_of(camera),
            wgpu::BufferUsages::UNIFORM,
            "camera",
        );
        let anc_b = buf(
            bytemuck::bytes_of(anchor),
            wgpu::BufferUsages::STORAGE,
            "anchor",
        );
        let ver_b = buf(
            bytemuck::cast_slice(verts),
            wgpu::BufferUsages::STORAGE,
            "verts",
        );
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("depth bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: anc_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: ver_b.as_entire_binding(),
                },
            ],
        });
        let tex = |format, usage, label| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let color = tex(
            wgpu::TextureFormat::R32Uint,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            "ids",
        );
        let depth = tex(
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
            "depth",
        );
        let (cv, dv) = (
            color.create_view(&Default::default()),
            depth.create_view(&Default::default()),
        );
        let row_bytes = (width * 4).div_ceil(256) * 256;
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ids readback"),
            size: (row_bytes * height) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth pairs"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &cv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &dv,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(DEPTH_CLEAR),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            for r in draws {
                pass.draw(r.clone(), 0..1);
            }
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map ids"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let data = read.slice(..).get_mapped_range().expect("mapped range");
        let words: &[u32] = bytemuck::cast_slice(&data);
        let mut counts = vec![0u64; max_id as usize + 1];
        for y in 0..height as usize {
            let row = &words[y * (row_bytes as usize / 4)..][..width as usize];
            for &id in row {
                counts[(id.min(max_id)) as usize] += 1;
            }
        }
        drop(data);
        read.unmap();
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Anchor, AnchorOwner, CameraState, near_plane};
    use glam::{DMat3, DVec3, UVec2};

    /// Separation 1e-3 of distance at 100 m resolves in both draw orders;
    /// coplanar surfaces do not (the later draw always loses with Greater).
    #[test]
    fn pair_resolves_at_1e3_and_coplanar_does_not() {
        if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
            // Not eprintln: the test harness hides that when a test passes.
            let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (pair_resolves_at_1e3_and_coplanar_does_not)\n");
            return;
        }
        let probe = match DepthPairProbe::new() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping GPU test: {e}");
                return;
            }
        };
        let origin = DVec3::new(-1_939_123.4, -4_869_456.7, 4_131_789.1);
        let up = origin.normalize();
        let east = DVec3::Z.cross(up).normalize();
        let anchor = Anchor {
            origin,
            basis: DMat3::from_cols(east, up.cross(east), up),
            owner: AnchorOwner::Free,
        };
        let d = 100.0;
        let cam = CameraState::look_to(
            origin + up * d,
            -up,
            up.cross(east),
            60f64.to_radians(),
            UVec2::new(1920, 1080),
            near_plane(d),
        );
        let (cg, ar) = (
            CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, 0),
            AnchorRte::new(&anchor, &cam),
        );
        let near = square(150.0, 0.0, 1);
        let far = square(150.0, -0.1, 2);
        let verts: Vec<SurfaceVertex> = near.iter().chain(far.iter()).copied().collect();
        for order in [[0..6, 6..12], [6..12, 0..6]] {
            let c = probe.render_counts(&cg, &ar, &verts, &order, (480, 270), 2);
            assert_eq!(c[0], 0, "uncovered pixels");
            assert_eq!(c[2], 0, "far surface won {} pixels", c[2]);
        }
        let coplanar: Vec<SurfaceVertex> = near
            .iter()
            .chain(square(150.0, 0.0, 2).iter())
            .copied()
            .collect();
        let c = probe.render_counts(&cg, &ar, &coplanar, &[6..12, 0..6], (480, 270), 2);
        assert!(
            c[2] > 0,
            "coplanar: the first-drawn surface should keep pixels"
        );
    }
}
