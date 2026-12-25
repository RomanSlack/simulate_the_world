//! `stw-render-core`: owns the GPU for every layer.
//!
//! - [`GpuContext`]: device with the reference feature set, headless or windowed.
//! - [`FrameGraph`]: layers register [`Pass`]es that declare reads, writes and a dispatch
//!   budget; the graph orders them, opens one wgpu pass each with GPU timestamps, pools
//!   transient resources, and delivers [`FrameTimings`] a few frames late without waiting.
//! - [`vis`]: the 64-bit visibility buffer and its hardware raster path, plus the CPU
//!   reference rasterizer the bench checks it against.
//! - [`cull`]: GPU frustum and two-pass Hi-Z occlusion culling in front of the
//!   visibility buffer.
//! - [`taau`]: `render.taau`, temporal anti-aliasing with camera-motion reprojection.
//!
//! Spec and contract: `layers/render-core/README.md`.

mod context;
mod graph;
mod timer;

pub mod memory;
pub mod cull;
pub mod ladder;
pub mod scene;
pub mod spikes;
pub mod taau;
pub mod testing;
pub mod vis;

pub use context::{AdapterChoice, ContextDesc, GpuContext, REQUIRED_FEATURES, WindowSurface};
pub use graph::{
    ColorTarget, ComputeEncoder, DEFAULT_MAX_DISPATCHES, DepthTarget, FrameGraph, FrameReport, GuardMode, Pass,
    PassContext, PassDesc, PassKind, RasterEncoder, RasterTargets, ResourceId, Resources, TransientDesc,
    TimingMode, register_pass,
};
pub use timer::{FrameTimings, GpuTimer, PassQueries};

/// Threads for the frame's own parallel loops. Placement and window builds run on rayon's global
/// pool, in pieces of up to tenths of a second, and a worker takes a job from outside the pool
/// only when it has none of its own left: a frame that asks the global pool waits for them
/// (terrain-0048, scout-streaming).
pub fn frame_threads() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let n = (rayon::current_num_threads() / 2).clamp(1, 4);
        rayon::ThreadPoolBuilder::new().num_threads(n).thread_name(|i| format!("stw-frame-{i}")).build().expect("frame threads")
    })
}

/// SPIR-V modules compiled from `shaders/*.slang` by `build.rs`.
pub mod spirv {
    /// Test workload: a compute kernel that burns a configurable number of ALU iterations.
    pub const BUSY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/busy.spv"));
    /// `vs_main` / `fs_main`: hardware raster into `vis.buffer`.
    pub const VIS_RASTER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vis_raster.spv"));
    /// `vs_main` / `fs_main`: full-screen resolve to `vis.depth` and `vis.material_id`.
    pub const VIS_RESOLVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vis_resolve.spv"));
    /// Experiment variants of the raster pass (needs `PRIMITIVE_INDEX`; rc-bench only).
    pub const VIS_RASTER_EXP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vis_raster_exp.spv"));
    /// `fs_conventional_depth`: depth-ladder fault injection (render-core-0007, tests only).
    pub const LADDER_FAULT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ladder_fault.spv"));
    /// `cull_main` / `hzb_build` / `cull_post`: GPU culling (render-core-0005).
    pub const CULL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cull.spv"));
    /// `fs_vs` / `taa_fs`: `render.taau` (render-core-0012).
    pub const TAAU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/taau.spv"));
}
