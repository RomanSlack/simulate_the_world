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
//! - [`hiz`]: a pyramid of this frame's depth, for layers that pick instances on the GPU.
//! - [`skyline`]: what the ground hides from the eye, for layers that pick instances on the CPU.
//! - [`counters`]: work per pass (shader invocations, draws, bytes), on with `STW_COUNTERS`.
//! - [`taau`]: `render.taau`, temporal anti-aliasing with camera-motion reprojection.
//!
//! Spec and contract: `layers/render-core/README.md`.

mod context;
mod graph;
mod timer;

pub mod counters;
pub mod memory;
pub mod cull;
pub mod hiz;
pub mod ladder;
pub mod scene;
pub mod skyline;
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
    /// `hiz_build`: `render.hiz`; `hiz_probe`: its test.
    pub const HIZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hiz.spv"));
    /// `fs_vs` / `taa_fs`: `render.taau` (render-core-0012).
    pub const TAAU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/taau.spv"));
}
