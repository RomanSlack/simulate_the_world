//! `stw-shore`: where water meets land (layer README, ADR 0186).
//!
//! 1. [`field`]: one signed field on the planet's own lattice, cut from the drawn terrain and
//!    the drawn water level: height above the water, distance to the water line, how high the
//!    bank stays bare and how stony it is. Pages depend on their address only.
//! 2. [`scatter`]: river-worn stones and slabs, dead stems on the drift line and sedge tufts,
//!    placed by integer hash from that field.
//! 3. [`pass`]: `shore.geometry` draws them into `vis.depth`, so the lake pass cuts them at the
//!    exact water line; `shore.ground` lays gravel, silt and the wet band on the lit terrain.

pub mod field;
pub mod pass;
pub mod scatter;

pub use field::{Lake, Node, ShoreField, Sources};
pub use pass::{Shore, ShoreFrame};
