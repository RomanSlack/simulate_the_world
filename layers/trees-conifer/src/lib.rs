//! `stw-trees-conifer` (minimal crate, world-state-0005): the growth
//! simulation only, so the Two Trees slice can replay grown firs from the
//! event log. Geometry, needles, bark and the recipe generator belong to the
//! `trees-conifer` spec (being written separately) and are not here.
//!
//! Versions are frozen modules: `growth::v1` is `trees-conifer/growth@1`.
//! A behaviour change is a new module and a new `SimId`, never an edit.

pub mod growth {
    pub mod v1;
}
pub mod sim;

pub use sim::{GrowthSim, GrowthState};
