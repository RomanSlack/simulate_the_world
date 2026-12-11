//! `stw-procgen-core`: the identity and randomness of everything.
//!
//! Spec: `layers/procgen-core/README.md`. Decisions: ADR 0006 (cell keys).
//! The CPU code here is the reference; `shaders/procgen.slang` is the GPU
//! twin with identical integer semantics (tests in `tests/gpu_*.rs`).

pub mod key;
pub mod noise;
pub mod seed;

pub use key::{CanonPoint, CellKey, Dir, Neighbor, ObjectKey, PartKey, canonicalize};
pub use seed::{LayerSeed, WorldSeeds, pcg4d, rand01};
