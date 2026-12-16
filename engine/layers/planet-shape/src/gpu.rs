//! GPU probes for planet-shape shader functions (read back for testing).

use crate::geoid::GeoidGrid;
use crate::offset::AnchorGpu;
use glam::{Vec2, Vec3};
use stw_core_coords::gpu::{headless_device, load_spirv};
use wgpu::util::DeviceExt;

const REL_OFFSET_SPV: &[u8] = include_bytes!("../shaders/gen/rel_offset_probe.spv");

/// One `rel_offset` evaluation. Matches `OffsetSample` in
/// `shaders/rel_offset_probe.slang` (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct OffsetSample {
    pub di: i32,
    pub dj: i32,
    pub sub: [f32; 2],
    pub h_rel: f32,
    pub anchor: u32,
    pub pad: [u32; 2],
}

impl OffsetSample {
    pub fn new(di: i32, dj: i32, sub: Vec2, h_rel: f32, anchor: u32) -> Self {
        OffsetSample {
            di,
            dj,
            sub: sub.to_array(),
            h_rel,
            anchor,
            pad: [0; 2],
        }
    }
}

/// Runs `planet_shape.rel_offset` on the GPU and reads the results back.
pub struct RelOffsetProbe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    pub adapter: String,
    pub driver: String,
}

impl RelOffsetProbe {
    /// `Err` if no Vulkan adapter is available (tests skip in that case).
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        let module = load_spirv(&device, "rel_offset_probe.slang", REL_OFFSET_SPV);
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rel_offset bgl"),
            entries: &[
                entry(0, ro),
                entry(1, ro),
                entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
                entry(3, wgpu::BufferBindingType::Uniform),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rel_offset layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rel_offset"),
            layout: Some(&layout),
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Ok(RelOffsetProbe {
            device,
            queue,
            pipeline,
            bgl,
            adapter,
            driver,
        })
    }

    /// GPU results (metres, anchor basis), in input order.
    pub fn run(&self, anchors: &[AnchorGpu], samples: &[OffsetSample]) -> Vec<Vec3> {
        assert!(!anchors.is_empty() && !samples.is_empty());
        let d = &self.device;
        let n = samples.len();
        let init = |data: &[u8], usage, label| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage,
            })
        };
        let anc = init(
            bytemuck::cast_slice(anchors),
            wgpu::BufferUsages::STORAGE,
            "anchors",
        );
        let smp = init(
            bytemuck::cast_slice(samples),
            wgpu::BufferUsages::STORAGE,
            "samples",
        );
        let params = [n as u32, 0, 0, 0];
        let par = init(
            bytemuck::cast_slice(&params),
            wgpu::BufferUsages::UNIFORM,
            "params",
        );
        let size = (n * 16) as u64;
        let res = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("results"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        fn bind(binding: u32, buf: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buf.as_entire_binding(),
            }
        }
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rel_offset bg"),
            layout: &self.bgl,
            entries: &[bind(0, &anc), bind(1, &smp), bind(2, &res), bind(3, &par)],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            let groups = (n as u32).div_ceil(64);
            // Split into rows of at most 65,535 workgroups.
            let (x, y) = (groups.min(65_535), groups.div_ceil(65_535));
            assert!(y == 1, "at most 4.19 M samples per run");
            pass.dispatch_workgroups(x, 1, 1);
        }
        enc.copy_buffer_to_buffer(&res, 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let data = read.slice(..).get_mapped_range().expect("mapped range");
        let out: Vec<Vec3> = bytemuck::cast_slice::<u8, [f32; 4]>(&data)
            .iter()
            .map(|v| Vec3::new(v[0], v[1], v[2]))
            .collect();
        drop(data);
        read.unmap();
        out
    }
}

const GEOID_SPV: &[u8] = include_bytes!("../shaders/gen/geoid_probe.spv");

/// Geoid grid description for `geoid_n_gpu`. 32 bytes; must match `GeoidGpu`
/// in `shaders/planet_shape.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GeoidGpu {
    /// (width, height, mode: 0 bilinear / 1 bicubic, 0).
    pub dims: [u32; 4],
    /// (offset m, scale m, posts per degree, 0).
    pub params: [f32; 4],
}

impl GeoidGpu {
    pub fn new(grid: &GeoidGrid, bicubic: bool) -> Self {
        GeoidGpu {
            dims: [grid.width as u32, grid.height as u32, bicubic as u32, 0],
            params: [
                grid.offset as f32,
                grid.scale as f32,
                (grid.width as f64 / 360.0) as f32,
                0.0,
            ],
        }
    }
}

/// Uploads a geoid grid as an `R16Uint` texture and evaluates
/// `planet_shape.geoid_n_gpu` at unit normals, reading the results back.
pub struct GeoidProbe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    view: wgpu::TextureView,
    info: GeoidGrid,
    /// Texture bytes in VRAM (u16 posts, no mips).
    pub vram_bytes: usize,
    pub adapter: String,
    pub driver: String,
}

impl GeoidProbe {
    /// `Err` if no Vulkan adapter is available.
    pub fn new(grid: &GeoidGrid) -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        let module = load_spirv(&device, "geoid_probe.slang", GEOID_SPV);
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("geoid bgl"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Storage { read_only: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                buffer(2, wgpu::BufferBindingType::Uniform),
                buffer(3, wgpu::BufferBindingType::Storage { read_only: false }),
                buffer(4, wgpu::BufferBindingType::Uniform),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("geoid layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("geoid"),
            layout: Some(&layout),
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let texture = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("geoid grid"),
                size: wgpu::Extent3d {
                    width: grid.width as u32,
                    height: grid.height as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Uint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&grid.data),
        );
        let view = texture.create_view(&Default::default());
        Ok(GeoidProbe {
            device,
            queue,
            pipeline,
            bgl,
            view,
            info: GeoidGrid {
                data: Vec::new(),
                ..*grid
            },
            vram_bytes: grid.bytes(),
            adapter,
            driver,
        })
    }

    /// N (metres) at each unit normal (ECEF axes).
    pub fn run(&self, normals: &[Vec3], bicubic: bool) -> Vec<f32> {
        assert!(!normals.is_empty() && normals.len() <= 64 * 65_535);
        let d = &self.device;
        let n = normals.len();
        let init = |data: &[u8], usage, label| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage,
            })
        };
        let nrm: Vec<[f32; 4]> = normals.iter().map(|v| v.extend(0.0).to_array()).collect();
        let nb = init(
            bytemuck::cast_slice(&nrm),
            wgpu::BufferUsages::STORAGE,
            "normals",
        );
        let gb = init(
            bytemuck::bytes_of(&GeoidGpu::new(&self.info, bicubic)),
            wgpu::BufferUsages::UNIFORM,
            "geoid",
        );
        let pb = init(
            bytemuck::cast_slice(&[n as u32, 0, 0, 0]),
            wgpu::BufferUsages::UNIFORM,
            "params",
        );
        let size = (n * 4) as u64;
        let res = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("results"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("geoid bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: nb.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: gb.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: res.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: pb.as_entire_binding(),
                },
            ],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&res, 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let data = read.slice(..).get_mapped_range().expect("mapped range");
        let out = bytemuck::cast_slice::<u8, f32>(&data).to_vec();
        drop(data);
        read.unmap();
        out
    }
}
