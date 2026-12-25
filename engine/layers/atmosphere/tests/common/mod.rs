//! One GPU device per test binary.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use stw_render_core::GpuContext;

/// The reference GPU, or llvmpipe with `STW_SOFTWARE=1` (no GPU lock needed). The tests take
/// turns on one device that is never dropped: with an instance and a device for each test, on
/// parallel test threads, the NVIDIA driver often crashed with SIGSEGV.
pub fn ctx() -> MutexGuard<'static, GpuContext> {
    static GPU: OnceLock<Mutex<GpuContext>> = OnceLock::new();
    GPU.get_or_init(|| {
        Mutex::new(if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
            GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
        } else {
            GpuContext::headless().expect("GPU")
        })
    })
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
}
