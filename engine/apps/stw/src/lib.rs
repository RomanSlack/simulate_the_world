//! The Dive engine as a library, so the bench drives the same frame graph the window
//! shows (bench-0012). The `stw` binary (`src/main.rs`) is the window and headless
//! front end over these modules.

mod air_shade;
pub mod alpine;
mod blocks;
mod duff;
pub mod camera;
pub mod clock;
pub mod engine;
pub mod glue;
pub mod horizon;
pub mod overlay;
mod motes;
mod plant_snow;
pub mod record;
mod runoff;
pub mod snowfall;
pub mod script;
pub mod surface;
