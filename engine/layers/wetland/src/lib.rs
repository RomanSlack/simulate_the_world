//! `stw-wetland`: the wet part of the valley floor (layer README, ADR 0114).
//!
//! 1. [`field`]: a sparse 4 m map around the regenerated river ([`stw_water_rivers::planform`]):
//!    distance to the channel and to still water, their levels, the side of the bend, the
//!    ground and the density of emergent plants. The same bytes place plants on the CPU and
//!    colour the ground on the GPU, so both always agree.
//! 2. [`plants`]: cattail, hardstem bulrush and sedge shoots by integer hash per 8 m tile, in
//!    rank order, so a farther tile draws a prefix of the same plants.
//! 3. [`riparian`]: where cottonwoods and willows of `trees-broadleaf` stand along the water.
//! 4. [`pass`]: `wetland.geometry` cuts banks, bars and basins below the terrain in the view
//!    ray (depth and a small G-buffer) and rasterizes the plants; `wetland.ground` shades mud
//!    and still water before the river pass; `wetland.plants` shades the plants after it.

pub mod field;
pub mod pass;
pub mod plants;
pub mod riparian;

pub use pass::{Wetland, WetlandFrame};
