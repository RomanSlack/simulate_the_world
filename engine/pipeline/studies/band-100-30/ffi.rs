//! C door to the generator, for the scripts here: rustc --edition 2024 -O --crate-type cdylib ffi.rs
#[path = "../../../layers/terrain/src/landforms/fill_100_30.rs"]
mod fill_100_30;
use fill_100_30::*;

/// # Safety
/// `h` and `out` hold n x n floats, `m` four.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fill_c(n: usize, i0: u32, j0: u32, m: *const f32, h: *const f32, out: *mut f32, seed: u32) {
    let (m, h, out) = unsafe { (std::slice::from_raw_parts(m, 4), std::slice::from_raw_parts(h, n * n), std::slice::from_raw_parts_mut(out, n * n)) };
    let w = Window { n, face: 4, i0, j0, metric: [[m[0], m[1]], [m[2], m[3]]] };
    out.copy_from_slice(&fill(&w, h, |_, _| 0.0, [seed, 2, 3, 4]));
}
