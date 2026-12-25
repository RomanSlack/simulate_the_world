//! GPU readback for the precision checker.
//!
//! [`GpuClipProbe`] runs the shader module's `rte_clip` (the blessed vertex
//! path, compiled from Slang) for a list of samples and reads each clip
//! position back from an `Rgba32Float` render target. Each sample is drawn as
//! one tiny triangle covering only its own texel centre, with the clip value as
//! a flat varying, so the texel holds exactly what the vertex stage computed.

use crate::{AnchorRte, CameraGpu};
use glam::{Vec3, Vec4};
use wgpu::util::DeviceExt;

const PROBE_SPV: &[u8] = include_bytes!("../shaders/gen/precision_probe.spv");
const TARGET_WIDTH: u32 = 1024;

/// One sample: an anchor-local position and the index of its anchor. Matches
/// `Sample` in `shaders/precision_probe.slang` (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ProbeSample {
    pub local_pos: [f32; 3],
    pub anchor: u32,
}

impl ProbeSample {
    pub fn new(local_pos: Vec3, anchor: u32) -> Self {
        ProbeSample {
            local_pos: local_pos.to_array(),
            anchor,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ProbeParams {
    width: u32,
    height: u32,
    count: u32,
    pad: u32,
}

/// Headless device plus the probe pipeline.
pub struct GpuClipProbe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    /// Adapter name and driver, for scorecards.
    pub adapter: String,
    pub driver: String,
}

/// Headless Vulkan device. `Err` if no adapter is available (tests that need
/// the GPU skip in that case). Returns (device, queue, adapter name, driver).
pub fn headless_device() -> Result<(wgpu::Device, wgpu::Queue, String, String), String> {
    headless_device_with(false)
}

/// As [`headless_device`]; `fallback` requests the software adapter
/// (llvmpipe / lavapipe on Linux) instead of the GPU.
pub fn headless_device_with(
    fallback: bool,
) -> Result<(wgpu::Device, wgpu::Queue, String, String), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: fallback,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("no Vulkan adapter: {e}"))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("core-coords probe"),
        ..Default::default()
    }))
    .map_err(|e| format!("device: {e}"))?;
    Ok((device, queue, info.name, info.driver_info))
}

/// Loads Slang-compiled SPIR-V through naga; panics with naga's message if
/// it is rejected (that is a bug, not a missing GPU).
pub fn load_spirv(device: &wgpu::Device, label: &str, spv: &[u8]) -> wgpu::ShaderModule {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::util::make_spirv(spv),
    });
    if let Some(e) = pollster::block_on(scope.pop()) {
        let info = pollster::block_on(module.get_compilation_info());
        let msgs: Vec<String> = info.messages.iter().map(|m| m.message.clone()).collect();
        panic!("{label} rejected by naga: {e}: {msgs:?}");
    }
    module
}

impl GpuClipProbe {
    /// Creates a Vulkan device. Returns `Err` if no adapter is available
    /// (tests that need the GPU skip in that case).
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        let module = load_spirv(&device, "precision_probe.slang", PROBE_SPV);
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
            label: Some("probe bgl"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, storage),
                entry(2, storage),
                entry(3, wgpu::BufferBindingType::Uniform),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("probe"),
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
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba32Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(GpuClipProbe {
            device,
            queue,
            pipeline,
            bgl,
            adapter,
            driver,
        })
    }

    /// Clip positions computed by the GPU for each sample, in input order.
    pub fn run(
        &self,
        camera: &CameraGpu,
        anchors: &[AnchorRte],
        samples: &[ProbeSample],
    ) -> Vec<Vec4> {
        assert!(!anchors.is_empty() && !samples.is_empty());
        let n = samples.len() as u32;
        let (w, h) = (TARGET_WIDTH, n.div_ceil(TARGET_WIDTH));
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
            bytemuck::cast_slice(anchors),
            wgpu::BufferUsages::STORAGE,
            "anchors",
        );
        let smp_b = buf(
            bytemuck::cast_slice(samples),
            wgpu::BufferUsages::STORAGE,
            "samples",
        );
        let params = ProbeParams {
            width: w,
            height: h,
            count: n,
            pad: 0,
        };
        let par_b = buf(
            bytemuck::bytes_of(&params),
            wgpu::BufferUsages::UNIFORM,
            "params",
        );
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe bg"),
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
                    resource: smp_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: par_b.as_entire_binding(),
                },
            ],
        });
        let target = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&Default::default());
        let row_bytes = w * 16; // 16384, a multiple of 256
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe readback"),
            size: (row_bytes * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("probe"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // NaN marks texels no sample wrote.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::NAN,
                            g: f64::NAN,
                            b: f64::NAN,
                            a: f64::NAN,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..n * 3, 0..1);
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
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
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let data = read.slice(..).get_mapped_range().expect("mapped range");
        let texels: &[[f32; 4]] = bytemuck::cast_slice(&data);
        let out: Vec<Vec4> = texels[..n as usize]
            .iter()
            .map(|t| Vec4::from_array(*t))
            .collect();
        drop(data);
        read.unmap();
        assert!(
            out.iter().all(|c| !c.x.is_nan()),
            "probe left texels unwritten"
        );
        out
    }
}

const TIME_SPV: &[u8] = include_bytes!("../shaders/gen/time_determinism.spv");

/// Runs the fixed-step determinism loop of
/// [`crate::time::determinism::run_cpu`] on a GPU (`fallback`: on the
/// software adapter) and returns the words of
/// [`crate::time::determinism::run_cpu_variant`], adapter name and driver.
pub fn time_determinism_gpu(
    start: crate::SimTime,
    steps: u32,
    fallback: bool,
) -> Result<([u32; 10], String, String), String> {
    let (device, queue, adapter, driver) = headless_device_with(fallback)?;
    let module = load_spirv(&device, "time_determinism.slang", TIME_SPV);
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("time determinism"),
        layout: None,
        module: &module,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let r = crate::time::determinism::residues(start);
    let params: [u32; 8] = [
        start.0 as u32,
        (start.0 >> 32) as u32,
        steps,
        0,
        r[0],
        r[1],
        r[2],
        r[3],
    ];
    let pb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::cast_slice(&params),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let res = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("result"),
        size: 40,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: 40,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("time bg"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pb.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: res.as_entire_binding(),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    enc.copy_buffer_to_buffer(&res, 0, &read, 0, 40);
    queue.submit([enc.finish()]);
    read.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .map_err(|e| format!("poll: {e}"))?;
    let mut w = [0u32; 10];
    w.copy_from_slice(bytemuck::cast_slice::<u8, u32>(
        &read.slice(..).get_mapped_range().expect("mapped"),
    ));
    Ok((w, adapter, driver))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::precision::{check, emulate_clip, truth_rel};
    use crate::{Anchor, AnchorOwner, CameraState, near_plane};
    use glam::{DMat3, DVec3, UVec2};

    /// The GPU result read back from the render target agrees with f64 truth
    /// and with the CPU emulation (to within FMA-level differences).
    #[test]
    fn gpu_readback_matches_truth() {
        if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
            // Not eprintln: the test harness hides that when a test passes.
            let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (gpu_readback_matches_truth)\n");
            return;
        }
        let probe = match GpuClipProbe::new() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping GPU test: {e}");
                return;
            }
        };
        let target = DVec3::new(-1_939_000.0, -4_869_000.0, 4_131_000.0); // near Twin Peaks
        let up = target.normalize();
        let east = DVec3::Z.cross(up).normalize();
        let north = up.cross(east);
        let anchor = Anchor {
            origin: target,
            basis: DMat3::from_cols(east, north, up),
            owner: AnchorOwner::Free,
        };
        let d = 50.0;
        let cam = CameraState::look_to(
            target + (up + east * 0.5) * d,
            -(up + east * 0.5),
            north,
            60f64.to_radians(),
            UVec2::new(1920, 1080),
            near_plane(d),
        );
        let locals: Vec<DVec3> = (0..5000)
            .map(|i| {
                DVec3::new(
                    (i % 71) as f64 * 0.37 - 13.0,
                    (i / 71) as f64 * 0.41 - 14.0,
                    0.25,
                )
            })
            .collect();
        let truth: Vec<DVec3> = locals
            .iter()
            .map(|l| truth_rel(&anchor, *l, &cam))
            .collect();
        let cg = CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, 0);
        let ar = AnchorRte::new(&anchor, &cam);
        let samples: Vec<ProbeSample> = locals
            .iter()
            .map(|l| ProbeSample::new(l.as_vec3(), 0))
            .collect();
        let gpu = probe.run(&cg, &[ar], &samples);
        let emu: Vec<Vec4> = locals
            .iter()
            .map(|l| emulate_clip(&cg, &ar, l.as_vec3()))
            .collect();
        let g = check("gpu", &truth, &gpu, &cam);
        let e = check("emu", &truth, &emu, &cam);
        assert!(g.n > 1000, "{g:?}");
        assert!(g.max_px < 0.01, "{g:?}");
        assert!(
            (g.max_px - e.max_px).abs() < 0.005,
            "gpu {g:?} vs emu {e:?}"
        );
    }
}
