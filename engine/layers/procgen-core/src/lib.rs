//! `stw-procgen-core`: the identity and randomness of everything.
//!
//! Spec: `layers/procgen-core/README.md`. Decisions: ADR 0006 (cell keys).
//! The CPU code here is the reference; `shaders/procgen.slang` is the GPU
//! twin with identical integer semantics (tests in `tests/gpu_*.rs`).

pub mod key;
pub mod layers;
pub mod noise;
pub mod noise3;
pub mod placement;
pub mod seed;

pub use key::{CanonPoint, CellKey, Dir, Neighbor, ObjectKey, PartKey, canonicalize};
pub use layers::{layer_id, layer_name};
pub use placement::{
    Candidate, PlacementSpec, candidate, candidates, lod_weight, survives, survives_q,
};
pub use seed::{LayerSeed, PLACEMENT_DOMAIN, WorldSeeds, pcg4d, rand01};
