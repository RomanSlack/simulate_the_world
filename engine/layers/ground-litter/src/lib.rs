//! `stw-ground-litter`: what lies on the ground under and between plants. Spec, sources, metrics
//! and how to switch it on: `layers/ground-litter/README.md`.
//!
//! - [`loads`]: dead wood, litter depth and seedlings per forest type, from inventory plots;
//! - [`shed`]: what each species drops, with measured colours;
//! - [`field`]: litter cover per 1.1 m cell, summed from the plants that stand there;
//! - [`place`]: logs, stumps, branches, cones, seedlings, mushrooms, stones and burrow mounds;
//! - [`mesh`]: their shapes;
//! - [`pass`]: `litter.cull` and `litter.draw`, and the field for the floor shader
//!   (`shaders/litter_floor.slang`), which any ground pass may include.

pub mod field;
pub mod loads;
pub mod mesh;
pub mod pass;
pub mod place;
pub mod shed;

pub use field::{Field, Plant};
pub use pass::{Litter, LitterFrame, PASS_CULL, PASS_DRAW};
pub use place::Ground;
pub use shed::shed_of;
