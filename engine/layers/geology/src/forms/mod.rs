//! Measured forms of the rock formations (ADR 0253), one file each; tables and sources in
//! `docs/research/rocks/`. The table of `formation_table` reads their rows. The functions beside
//! the rows (beds, packages, pebbles) are not drawn yet.

// Colour channels and size classes index several arrays at once here.
#![allow(clippy::needless_range_loop)]

pub mod alluvial_fan;
pub mod alta;
pub mod big_cottonwood;
pub mod bonneville;
pub mod granite;
pub mod limestones;
pub mod mineral_fork;
pub mod mutual;
pub mod ophir;
pub mod till;
pub mod tintic;
