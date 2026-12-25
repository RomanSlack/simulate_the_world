//! trees-broadleaf: riparian cottonwoods, box elder, willow and Gambel oak
//! (layers/trees-broadleaf/README.md, trees-broadleaf-0001).
//!
//! - [`species`]: growth form and optics per species, with sources.
//! - [`place`]: where trees stand, from ecology's community field (ADR 0012).
//! - [`crown`]: broadleaf crowns: limbs by space colonisation and one record per leaf.
//! - [`light`]: crowns of cottonwood, box elder and peachleaf willow, grown from the light (ADR 0179).
//! - [`grow`]: procedural tree archetypes (branch skeleton, bark tubes, leaf cards) and
//!   their level-of-detail meshes.
//! - [`pass`]: `trees_broadleaf.draw`, the live raster pass (writes `vis.depth` and
//!   `trees_broadleaf.surface`, which the material resolve turns into radiance).

pub mod crown;
pub mod far_shadow;
pub mod grow;
pub mod light;
pub mod pass;
pub mod place;
pub mod shore;
pub mod species;

pub use pass::{ExtTree, ExtraPlaceFn, ExtraTrees, PASS_NAME, SURFACE, SpeciesOptics, TreeFrameInput, TreesBroadleaf};

/// ADR 0015 layer id (`procgen-core` layer table).
pub const LAYER_ID: u16 = 28;
/// Generator version: bump when the look of a tree changes (never its place).
pub const GENERATOR_VERSION: u32 = 2;
