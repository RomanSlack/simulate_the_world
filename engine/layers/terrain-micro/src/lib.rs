//! `stw-terrain-micro`: ground detail below data resolution (rocks, crumbs, sand grains
//! from a measured sieve curve) drawn on the terrain the engine renders this frame.
//! Each octave grows in from 1 px to full height at 4 px of footprint, and the mean
//! height and mean albedo of the drawn ground are the same at every footprint, so the
//! ground gains detail continuously as the camera descends instead of switching.
//!
//! Spec and contract: `layers/terrain-micro/README.md`.

pub mod block_shape;
pub mod ground;
pub mod outcrop;
pub mod outcrop_pass;
pub mod pass;
pub mod recipe;
pub mod tables;
pub mod talus;
pub mod talus_pass;

pub use outcrop_pass::{OUTCROP_CULL_PASS, OUTCROP_PASS, OUTCROP_SUN_PASS, OutcropGpu};
pub use pass::{FrameOpts, MATERIAL, MicroFrame, PASS_NAME, Region, SURFACE, TerrainMicro};
pub use recipe::GroundRecipe;
pub use tables::Tables;
pub use talus_pass::{TALUS_PASS, TALUS_SUN, TalusFrameInput, TalusGpu};
