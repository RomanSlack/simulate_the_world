//! GPU device setup: one [`GpuContext`] per process, headless or windowed.

use std::sync::{Arc, Mutex};

/// Features the reference profile requires (render-core spec, "Device and features").
/// All are stable in wgpu 31 and reported by the RTX 4070 SUPER on driver 580 (S2).
pub const REQUIRED_FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    .union(wgpu::Features::SHADER_INT64)
    .union(wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX)
    // Not in the original spec list: naga's SPIR-V frontend turns every OpAtomicUMax into
    // an atomic whose result is used, which naga allows only under ALL_OPS. Reported by
    // the reference GPU (S1b); Vulkan's shaderBufferInt64Atomics covers both.
    .union(wgpu::Features::SHADER_INT64_ATOMIC_ALL_OPS)
    // Also not in the original list: forced early depth test in the visibility raster
    // pass (5x faster at depth complexity 57, render-core-0004 experiments).
    .union(wgpu::Features::SHADER_EARLY_DEPTH_TEST)
    .union(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT)
    .union(wgpu::Features::BUFFER_BINDING_ARRAY)
    .union(wgpu::Features::PARTIALLY_BOUND_BINDING_ARRAY)
    .union(wgpu::Features::SUBGROUP)
    .union(wgpu::Features::IMMEDIATES)
    .union(wgpu::Features::SHADER_F16);

/// Which physical adapter to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterChoice {
    /// The discrete GPU (reference machine: RTX 4070 SUPER).
    HighPerformance,
    /// A CPU implementation (llvmpipe / lavapipe). Correctness tests only, never timings.
    Software,
}

/// How to create a [`GpuContext`].
#[derive(Clone, Debug)]
pub struct ContextDesc {
    pub adapter: AdapterChoice,
    /// Device creation fails if any of these is missing.
    pub required: wgpu::Features,
    /// Enabled when the adapter has them; check [`GpuContext::features`].
    pub optional: wgpu::Features,
}

impl ContextDesc {
    /// The reference profile: discrete GPU with every [`REQUIRED_FEATURES`] feature.
    pub fn reference() -> Self {
        Self { adapter: AdapterChoice::HighPerformance, required: REQUIRED_FEATURES, optional: wgpu::Features::empty() }
    }
    /// A software adapter with whatever subset of the reference features it has.
    pub fn software() -> Self {
        Self { adapter: AdapterChoice::Software, required: wgpu::Features::empty(), optional: REQUIRED_FEATURES }
    }
}

/// See [`GpuContext::hold_staging`].
const STAGING_MB: u64 = 192;

/// The device every layer records into. Created once.
pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    /// Features actually enabled on `device`.
    pub features: wgpu::Features,
    pub limits: wgpu::Limits,
    errors: Arc<Mutex<Vec<String>>>,
    staging: std::sync::OnceLock<Vec<wgpu::QueueWriteBufferView>>,
}

/// A configured window surface (see [`GpuContext::windowed`]).
pub struct WindowSurface<'w> {
    pub surface: wgpu::Surface<'w>,
    pub config: wgpu::SurfaceConfiguration,
}

impl GpuContext {
    /// Keeps `STAGING_MB` of the memory behind `queue.write_*` allocated until the context goes. wgpu
    /// gives a block back when no write uses it, and the frame that needs the next one pays for a new
    /// block: 15 to 35 ms once the frames in flight write more than about 20 MiB each
    /// (examples/write_cost.rs). A 64 KiB write that is never sent holds every 16 MiB.
    pub fn hold_staging(&self) {
        const PIN: u64 = 64 << 10;
        self.staging.get_or_init(|| {
            let to = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("staging hold"),
                size: 16 << 20,
                usage: wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let write = |n: u64| self.queue.write_buffer_with(&to, 0, wgpu::BufferSize::new(n)?);
            let all: Vec<_> = (0..STAGING_MB / 16).map(|_| (write((16 << 20) - PIN), write(PIN))).collect();
            all.into_iter().filter_map(|(_, pin)| pin).collect()
        });
    }

    /// Headless device with the reference profile.
    pub fn headless() -> Result<Self, String> {
        Self::new(&ContextDesc::reference())
    }

    /// Headless device as described by `desc`.
    pub fn new(desc: &ContextDesc) -> Result<Self, String> {
        let instance = new_instance();
        Self::with_instance(instance, desc, None)
    }

    /// Device that can present to `target` (a window), plus the surface configured
    /// for `width` x `height` with no vsync when the surface supports it.
    pub fn windowed<'w>(
        target: impl Into<wgpu::SurfaceTarget<'w>>,
        width: u32,
        height: u32,
        desc: &ContextDesc,
    ) -> Result<(Self, WindowSurface<'w>), String> {
        let instance = new_instance();
        let surface = instance.create_surface(target).map_err(|e| format!("create_surface: {e}"))?;
        let ctx = Self::with_instance(instance, desc, Some(&surface))?;
        let mut config = surface
            .get_default_config(&ctx.adapter, width, height)
            .ok_or("surface is not supported by the adapter")?;
        let modes = surface.get_capabilities(&ctx.adapter).present_modes;
        if modes.contains(&wgpu::PresentMode::Immediate) {
            config.present_mode = wgpu::PresentMode::Immediate;
        }
        surface.configure(&ctx.device, &config);
        Ok((ctx, WindowSurface { surface, config }))
    }

    fn with_instance(instance: wgpu::Instance, desc: &ContextDesc, surface: Option<&wgpu::Surface>) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: desc.adapter == AdapterChoice::Software,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no {:?} adapter: {e}", desc.adapter))?;
        let have = adapter.features();
        let missing = desc.required - have;
        if !missing.is_empty() {
            return Err(format!("adapter {:?} lacks required features {missing:?}", adapter.get_info().name));
        }
        let features = desc.required | (desc.optional & have);
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stw-render-core"),
            required_features: features,
            required_limits: limits.clone(),
            ..Default::default()
        }))
        .map_err(|e| format!("request_device: {e}"))?;
        let errors = Arc::new(Mutex::new(Vec::new()));
        let sink = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            sink.lock().unwrap().push(format!("{e}"));
        }));
        let adapter_info = adapter.get_info();
        Ok(Self { instance, adapter, device, queue, adapter_info, features, limits, errors, staging: Default::default() })
    }

    /// True when per-pass GPU timestamps work on this device.
    pub fn has_timestamps(&self) -> bool {
        self.features.contains(wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    }

    /// Validation errors raised since the last call (wgpu reports them asynchronously).
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.errors.lock().unwrap())
    }

    /// Loads a SPIR-V module compiled by a layer's build script (Slang -> SPIR-V, ADR 0001)
    /// through naga. Release builds skip naga's loop-bounding check, which S2 measured at
    /// 18% of a compute kernel; debug builds keep every check. Panics with the compiler
    /// messages if naga rejects the module.
    pub fn shader_module(&self, label: &str, spirv: &[u8]) -> wgpu::ShaderModule {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let desc = wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::util::make_spirv(spirv) };
        let module = if cfg!(debug_assertions) {
            self.device.create_shader_module(desc)
        } else {
            trusted_module(&self.device, desc)
        };
        if let Some(err) = pollster::block_on(scope.pop()) {
            let info = pollster::block_on(module.get_compilation_info());
            let msgs: Vec<String> = info.messages.iter().map(|m| format!("{} at {:?}", m.message, m.location)).collect();
            panic!("shader {label} rejected: {err}\n{}", msgs.join("\n"));
        }
        module
    }
}

#[allow(unsafe_code)]
fn trusted_module(device: &wgpu::Device, desc: wgpu::ShaderModuleDescriptor) -> wgpu::ShaderModule {
    // SAFETY: shaders are our own, compiled at build time; only the loop-bounding
    // check is removed (an infinite loop would hang the GPU, not corrupt memory;
    // bounds checks stay on). Policy from S2 and the render-core spec.
    unsafe {
        device.create_shader_module_trusted(
            desc,
            wgpu::ShaderRuntimeChecks { force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() },
        )
    }
}

fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}
