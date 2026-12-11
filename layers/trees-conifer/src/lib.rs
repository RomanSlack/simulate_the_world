//! `stw-trees-conifer`: the growth simulation behind the world-state `Sim`
//! trait, plus evaluation-only measurement and rendering (`eval`). Geometry,
//! needles, bark and the recipe generator are later tasks.
//!
//! Versions are frozen modules: `growth::v1` is `trees-conifer/growth@1`
//! (S5, Two Trees), `growth::v2` is `trees-conifer/growth@2` (S5b/S5c
//! realism changes and the trees-conifer-0002 climb), `growth::v3` is
//! `trees-conifer/growth@3` (growth@2's engine with the trees-conifer-0009
//! table: measured needle area, trunk from foliage), `growth::v4` is
//! `trees-conifer/growth@4` (trees-conifer-0011: denser crown on the fixed
//! ruler, captured-neighbour model), `growth::v5` is `trees-conifer/growth@5`
//! (trees-conifer-0014: limb-axis extension by depth and a limiting branch
//! reach, toward the bullet-shaped crown). A behaviour change is a new module
//! and a new `SimId`, never an edit.

pub mod growth {
    pub mod v1;
    pub mod v2;
    pub mod v3;
    pub mod v4;
    pub mod v5;
}
pub mod eval;
pub mod sim;
pub mod sim_v2;
pub mod sim_v3;
pub mod sim_v4;
pub mod sim_v5;

pub use sim::{GrowthSim, GrowthState};
pub use sim_v2::{GrowthSimV2, GrowthStateV2};
pub use sim_v3::{GrowthSimV3, GrowthStateV3};
pub use sim_v4::{GrowthSimV4, GrowthStateV4};
pub use sim_v5::{GrowthSimV5, GrowthStateV5};

/// Every growth version, for an engine registry (saved worlds name the
/// version they were grown with).
pub fn register_all(r: &mut stw_world_state::SimRegistry) {
    r.register(Box::new(GrowthSim));
    r.register(Box::new(GrowthSimV2));
    r.register(Box::new(GrowthSimV3));
    r.register(Box::new(GrowthSimV4));
    r.register(Box::new(GrowthSimV5));
}
