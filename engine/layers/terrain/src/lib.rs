//! `stw-terrain`: the solid surface of the Earth as one height field on the cube-sphere.
//!
//! Spec: `layers/terrain/README.md`. Tasks: terrain-0002 (clusters on the cube-sphere
//! with relative heights) and terrain-0005 (heights from measured data).
//!
//! - [`pages`]: the cell-aligned height pyramid (`tools/build_pages.py` writes it).
//! - [`albedo`]: the land albedo pyramid on the same grid (terrain-0011, `tools/build_albedo.py`).
//! - [`height`]: the height function in f64 (CPU twin of the generation shader),
//!   `height_at` and the normal construction.
//! - [`landforms`]: generated relief between 32 m and 2 m, written into height pages (ADR 0350).
//! - [`select`]: CPU cluster selection over all six faces.
//! - [`morph`]: CDLOD-style morph factor (terrain-0004), the f64 twin of the vertex shader's.
//! - [`gpu`]: page and vertex pools, `terrain.generate` and `terrain.draw_forward`
//!   passes in render-core's frame graph.
//! - [`view`]: named camera views and lighting used by the renders and benches.
//! - [`coverage`]: every pixel whose ray hits the ellipsoid shows terrain (terrain-0010).

pub mod albedo;
pub mod coverage;
pub mod gpu;
pub mod gpu_select;
pub mod height;
pub mod landforms;
pub mod loader;
pub mod morph;
pub mod pages;
pub mod select;
pub mod view;

pub use albedo::AlbedoStore;
pub use height::{HeightSample, Terrain};
pub use pages::{PageKey, PageStore};
pub use select::{SelectParams, Selected, select};
