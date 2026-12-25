//! `stw-flowers`: Wasatch wildflowers in the live engine (flowers-0002). Spec, sources and
//! metrics: `layers/flowers/README.md`.
//!
//! - [`species`]: what grows where and when, how big, what colour;
//! - [`mesh`]: plant geometry, generated at start-up in several forms and levels of detail;
//! - [`community`]: what a patch of meadow is made of, and its far form (ADR 0195);
//! - [`place`]: which plant stands where, from integer addresses, drifts and habitat;
//! - [`pass`]: `flowers.cull` (compute), `flowers.drift` (full screen, the far hillside) and
//!   `flowers.draw` (instanced plants).
//!
//! Flowers are near vegetation in the sense of ADR 0101: they write `app.surface_ldr`,
//! `grass.surface` and `vis.depth` with grass's contract, after grass, so the resolve, sun
//! visibility and aerial perspective treat a petal like a blade.

pub mod community;
pub mod mesh;
pub mod pass;
pub mod place;
pub mod species;

pub use pass::{FlowerFrame, Flowers, PASS_CULL, PASS_DRAW, PASS_DRIFT};
