//! `stw-ecology`: what grows where.
//!
//! Spec: `layers/ecology/README.md` ("Community state and placement", "Outputs"). This crate
//! is the CPU reference of the community field (ecology-0005): LANDFIRE BpS downscaled from
//! 30 m to cube-sphere level 21 on terrain-derived predictors by `tools/build_field.py`,
//! stored as integer pages, read and interpolated here in integers only.
//! `shaders/ecology.slang` is the GPU twin with identical integer semantics
//! (`tests/gpu_parity.rs`).
//!
//! Queries:
//! - [`CommunityField::community_at`]: the community mixture (two communities and an integer
//!   weight) of the level-`level` cell containing a point. Levels 12 to 21 read the stored page
//!   of that level (coarser levels hold the two largest area fractions of their leaves); levels
//!   22 to 32 blend the four nearest level-21 cells with integer bilinear weights, so ecotones
//!   are smooth below 4 m and every level is a pure function of (cell, data).
//! - [`CommunityField::stratum_cover`]: expected cover per [`Stratum`] in Q16. Levels 12 to 20
//!   read the area-weighted pyramid; levels 21 and finer blend the community cover table.

pub mod alpine;
pub mod clones;
pub mod field;
pub mod gpu;
pub mod landcover;
pub mod pages;
pub mod phenology;
pub mod pyramid;
pub mod season;
pub mod stand;
pub mod table;

pub use field::{
    CommunityField, CommunityState, blend_cover, interp_state, pack_state, unpack_state,
};
pub use pages::PageSet;
pub use table::{Community, communities};

/// Finest stored level (4.1 m cells at Twin Peaks).
pub const LEAF_LEVEL: u8 = 21;
/// Coarsest stored level (about 2.2 km cells).
pub const COARSEST_LEVEL: u8 = 12;
/// Cells per page edge.
pub const PAGE: u32 = 64;
/// Community id of open water (BpS 11); drawn by the water layers, no plant cover.
pub const WATER: u16 = 0xFFFE;
/// Community id where the field has no data.
pub const NO_DATA: u16 = 0xFFFF;
/// `CommunityState::succession` until ecology-0007 assigns succession classes.
pub const SUCCESSION_UNSET: u8 = 0xFF;
/// `CommunityState::stand_age_yr` until ecology-0007 assigns stand ages.
pub const AGE_UNSET: u16 = 0xFFFF;
/// Number of strata in [`Stratum`].
pub const NUM_STRATA: usize = 8;

/// Ground strata of `stratum_cover`, in output order. Fractions of ground area, Q16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stratum {
    Tree = 0,
    TallShrub = 1,
    Shrub = 2,
    Herb = 3,
    Litter = 4,
    Crust = 5,
    BareSoil = 6,
    Rock = 7,
}
