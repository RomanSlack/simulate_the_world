//! Minimal headless wgpu harness for CPU-vs-GPU parity tests.
//!
//! Adapter choice: `STW_GPU=<substring>` picks the first Vulkan adapter whose
//! name contains it (for example `llvmpipe`); default is the high-performance
//! adapter. `STW_SKIP_GPU=1` skips GPU tests (prints a notice); without it a
//! missing adapter is a test failure, so parity can never pass silently.

use wgpu::util::DeviceExt;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
}

pub fn gpu() -> Option<Gpu> {
    gpu_with(wgpu::Features::empty())
}

pub fn gpu_with(features: wgpu::Features) -> Option<Gpu> {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1\n"); // the harness hides eprintln
        return None;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = match std::env::var("STW_GPU") {
        Ok(want) => pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
            .into_iter()
            .find(|a| {
                a.get_info()
                    .name
                    .to_lowercase()
                    .contains(&want.to_lowercase())
            })
            .unwrap_or_else(|| panic!("no Vulkan adapter matching STW_GPU={want}")),
        Err(_) => pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter (set STW_SKIP_GPU=1 to skip GPU parity tests)"),
    };
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("procgen-core tests"),
        required_features: features,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("device");
    Some(Gpu {
        device,
        queue,
        name: format!(
            "{} ({:?}, driver {})",
            info.name, info.device_type, info.driver_info
        ),
    })
}

impl Gpu {
    pub fn wait(&self) {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
    }

    pub fn module(&self, spv: &[u8]) -> wgpu::ShaderModule {
        self.device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::util::make_spirv(spv),
            })
    }

    pub fn pipeline(&self, module: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
        self.device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
    }

    pub fn storage(&self, data: &[u32]) -> wgpu::Buffer {
        // Storage buffers may not be empty.
        let one = [0u32];
        let contents: &[u32] = if data.is_empty() { &one } else { data };
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(contents),
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
            })
    }

    pub fn output(&self, words: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("out"),
            size: (words.max(1) * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    pub fn bind(&self, pipe: &wgpu::ComputePipeline, buffers: &[&wgpu::Buffer]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = buffers
            .iter()
            .enumerate()
            .map(|(k, b)| wgpu::BindGroupEntry {
                binding: k as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &entries,
        })
    }

    pub fn read(&self, src: &wgpu::Buffer, words: usize) -> Vec<u32> {
        let size = (words * 4) as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.wait();
        let data: Vec<u32> =
            bytemuck::cast_slice(&staging.slice(..).get_mapped_range().unwrap()).to_vec();
        staging.unmap();
        data
    }

    /// One dispatch: bindings 0..n-1 are `inputs` (as given), binding n is a
    /// fresh output of `out_words`. Returns the output.
    pub fn run(
        &self,
        spv: &[u8],
        entry: &str,
        inputs: &[&[u32]],
        out_words: usize,
        groups: u32,
    ) -> Vec<u32> {
        let module = self.module(spv);
        let pipe = self.pipeline(&module, entry);
        let ins: Vec<wgpu::Buffer> = inputs.iter().map(|d| self.storage(d)).collect();
        let out = self.output(out_words);
        let mut all: Vec<&wgpu::Buffer> = ins.iter().collect();
        all.push(&out);
        let bg = self.bind(&pipe, &all);
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            assert!(groups <= 65535, "chunk the dispatch");
            pass.dispatch_workgroups(groups, 1, 1);
        }
        self.queue.submit([enc.finish()]);
        self.read(&out, out_words)
    }
}
