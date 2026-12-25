//! Math for growth. A crown decides node by node (which wood a point pulls on, which bough is
//! bare), so its floats must have the same bits on every machine. `+ - * /` and `sqrt` do; the
//! platform's `sin`, `powf` or `powi` need not, so these go through the pure Rust `libm` crate. (Measured
//! 2026-12-25 on glibc 2.39: these f32 functions agree with and without FMA, f64 `exp`, `ln` do not.)

pub use libm::{atan2f as atan2, cosf as cos, expf as exp, logf as ln, powf, sinf as sin};

pub fn cube(x: f32) -> f32 {
    x * x * x
}
