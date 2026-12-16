//! GPU probes: `water_brdf_glint` read-back and the `glint-700km` scene render.

use crate::scene::SceneGpu;
use stw_core_coords::gpu::{headless_device, load_spirv};
use wgpu::util::DeviceExt;

const BRDF_SPV: &[u8] = include_bytes!("../shaders/gen/brdf_probe.spv");
const SCENE_SPV: &[u8] = include_bytes!("../shaders/gen/glint_scene.spv");

/// One BRDF sample. Matches `BrdfSample` in `shaders/brdf_probe.slang` (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BrdfSample {
    /// wind east, wind north (m/s), n_water, surfactant
    pub wind_n_surf: [f32; 4],
    pub l: [f32; 4],
    pub v: [f32; 4],
}

/// Headless device with the two compute pipelines.
pub struct OceanGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    brdf: (wgpu::ComputePipeline, wgpu::BindGroupLayout),
    scene: (wgpu::ComputePipeline, wgpu::BindGroupLayout),
    pub adapter: String,
    pub driver: String,
}

fn layout_entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn pipeline(
    device: &wgpu::Device,
    label: &str,
    spv: &[u8],
    types: &[wgpu::BufferBindingType],
) -> (wgpu::ComputePipeline, wgpu::BindGroupLayout) {
    let module = load_spirv(device, label, spv);
    let entries: Vec<_> = types
        .iter()
        .enumerate()
        .map(|(i, t)| layout_entry(i as u32, *t))
        .collect();
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(&bgl)],
        ..Default::default()
    });
    let p = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        module: &module,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    (p, bgl)
}

impl OceanGpu {
    /// `Err` if no Vulkan adapter is available (tests skip in that case).
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        use wgpu::BufferBindingType as T;
        let ro = T::Storage { read_only: true };
        let rw = T::Storage { read_only: false };
        let brdf = pipeline(&device, "brdf_probe", BRDF_SPV, &[ro, rw, T::Uniform]);
        let scene = pipeline(&device, "glint_scene", SCENE_SPV, &[T::Uniform, rw]);
        Ok(OceanGpu {
            device,
            queue,
            brdf,
            scene,
            adapter,
            driver,
        })
    }

    fn run(
        &self,
        p: &(wgpu::ComputePipeline, wgpu::BindGroupLayout),
        bufs: &[&wgpu::Buffer],
        out: &wgpu::Buffer,
        groups: (u32, u32),
    ) -> Vec<f32> {
        let d = &self.device;
        let size = out.size();
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entries: Vec<_> = bufs
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.1,
            entries: &entries,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&p.0);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        enc.copy_buffer_to_buffer(out, 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let data = read.slice(..).get_mapped_range().expect("mapped range");
        let v = bytemuck::cast_slice::<u8, f32>(&data).to_vec();
        drop(data);
        read.unmap();
        v
    }

    fn storage_out(&self, n: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("results"),
            size: (n * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    fn init(&self, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: data,
                usage,
            })
    }

    /// GPU `water_brdf_glint` for each sample (at most 4.19 M per call).
    pub fn brdf(&self, samples: &[BrdfSample]) -> Vec<f32> {
        let n = samples.len();
        let groups = (n as u32).div_ceil(64);
        assert!(groups <= 65_535, "at most 4.19 M samples per call");
        let smp = self.init(bytemuck::cast_slice(samples), wgpu::BufferUsages::STORAGE);
        let par = self.init(
            bytemuck::cast_slice(&[n as u32, 0, 0, 0]),
            wgpu::BufferUsages::UNIFORM,
        );
        let out = self.storage_out(n);
        self.run(&self.brdf, &[&smp, &out, &par], &out, (groups, 1))
    }

    /// Renders the glint scene (row-major, width x height).
    pub fn glint_scene(&self, scene: &SceneGpu) -> Vec<f32> {
        let (w, h) = (scene.dims[0], scene.dims[1]);
        let uni = self.init(bytemuck::bytes_of(scene), wgpu::BufferUsages::UNIFORM);
        let out = self.storage_out((w * h) as usize);
        self.run(
            &self.scene,
            &[&uni, &out],
            &out,
            (w.div_ceil(8), h.div_ceil(8)),
        )
    }
}
