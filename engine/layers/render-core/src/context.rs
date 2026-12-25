//! GPU device setup: one [`GpuContext`] per process, headless or windowed.

use std::sync::{Arc, Mutex, OnceLock};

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
}

/// A configured window surface (see [`GpuContext::windowed`]).
pub struct WindowSurface<'w> {
    pub surface: wgpu::Surface<'w>,
    pub config: wgpu::SurfaceConfiguration,
}

impl GpuContext {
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
        Ok(Self { instance, adapter, device, queue, adapter_info, features, limits, errors })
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
        let live = live_spirv(label, spirv);
        let desc = wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::util::make_spirv(live.unwrap_or(spirv)) };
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

/// The current build of an embedded module, when `STW_SPV_DIR` holds one (`tools/slangc --live`
/// writes pairs `N.old.spv`, `N.new.spv`): shader edits without a cargo build.
fn live_spirv(label: &str, embedded: &[u8]) -> Option<&'static [u8]> {
    static PAIRS: OnceLock<Vec<(Vec<u8>, Vec<u8>)>> = OnceLock::new();
    let pairs = PAIRS.get_or_init(|| std::env::var_os("STW_SPV_DIR").map_or(Vec::new(), |d| spirv_pairs(std::path::Path::new(&d))));
    let (_, new) = pairs.iter().find(|(old, _)| old == embedded)?;
    eprintln!("stw: shader {label} from STW_SPV_DIR, not the one built into this program");
    Some(new)
}

fn spirv_pairs(dir: &std::path::Path) -> Vec<(Vec<u8>, Vec<u8>)> {
    let read = |p: &std::path::Path| std::fs::read(p).unwrap_or_else(|e| panic!("STW_SPV_DIR: {}: {e}", p.display()));
    let mut old: Vec<_> = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("STW_SPV_DIR: {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".old.spv"))
        .collect();
    old.sort();
    old.iter().map(|p| (read(p), read(&p.with_extension("").with_extension("new.spv")))).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_shader_pairs_are_read_by_number() {
        let dir = std::env::temp_dir().join(format!("stw-spv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (f, b) in [("7.old.spv", b"a"), ("7.new.spv", b"b"), ("12.old.spv", b"c"), ("12.new.spv", b"d")] {
            std::fs::write(dir.join(f), b).unwrap();
        }
        let pairs = spirv_pairs(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pairs, [(b"c".to_vec(), b"d".to_vec()), (b"a".to_vec(), b"b".to_vec())]);
    }
}
