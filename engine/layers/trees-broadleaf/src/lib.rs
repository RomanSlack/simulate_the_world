//! trees-broadleaf: riparian cottonwoods, box elder, willow and Gambel oak
//! (layers/trees-broadleaf/README.md, trees-broadleaf-0001).
//!
//! - [`species`]: growth form and optics per species, with sources.
//! - [`place`]: where trees stand, from ecology's community field (ADR 0012).
//! - [`crown`]: broadleaf crowns: limbs by space colonisation and one record per leaf.
//! - [`grow`]: procedural tree archetypes (branch skeleton, bark tubes, leaf cards) and
//!   their level-of-detail meshes.
//! - [`pass`]: `trees_broadleaf.draw`, the live raster pass (writes `vis.depth` and
//!   `trees_broadleaf.surface`, which the material resolve turns into radiance).

pub mod crown;
pub mod far_shadow;
pub mod grow;
pub mod pass;
pub mod place;
pub mod shore;
pub mod species;

/// The species agents' forms (docs/research/species/): their own tests run here, and `forms_match`
/// holds the engine's entries to them.
#[cfg(test)]
#[allow(dead_code, clippy::all)]
mod forms {
    pub mod bigtooth_maple;
    pub mod birch_alder;
    pub mod box_elder;
    pub mod chokecherry;
    pub mod fremont_cottonwood;
    pub mod narrowleaf_cottonwood;
    pub mod peachleaf_willow;
}

pub use pass::{ExtTree, ExtraPlaceFn, ExtraTrees, PASS_NAME, SURFACE, SpeciesOptics, TreeFrameInput, TreesBroadleaf};

/// ADR 0015 layer id (`procgen-core` layer table).
pub const LAYER_ID: u16 = 28;
/// Generator version: bump when the look of a tree changes (never its place).
pub const GENERATOR_VERSION: u32 = 2;
