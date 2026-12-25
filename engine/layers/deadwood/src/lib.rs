//! Dead wood of the mountain forests (proposed ADR 0142): standing snags, fallen trunks in the
//! five decay classes of the US forest inventory, stumps, root plates with their pits and dropped
//! branches.
//!
//! - [`loads`]: how much of it lies in each Wasatch forest type, measured;
//! - [`place`]: a pure function of (integer address, the trees that stand there, the ground);
//! - [`mesh`]: the shapes, grown once at start-up;
//! - [`pass`]: `deadwood.draw` and `deadwood.sun`, on the trees' surface and sun map.

pub mod loads;
pub mod mesh;
pub mod pass;
pub mod place;

pub use pass::{Deadwood, DeadwoodFrame};
pub use place::{Kind, Stem};
