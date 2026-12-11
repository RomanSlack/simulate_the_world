//! `stw-planet-shape`: the shape of the Earth with no terrain on it.
//!
//! Spec: `layers/planet-shape/README.md` (Mapping, Outputs).
//!
//! - [`ellipsoid`]: WGS84 and geodetic conversions in f64 (`planet-shape-0002`).
//! - [`cube`]: S2-compatible cube-sphere mapping, geodetic-normal rule, cell
//!   metrics and bounds (`planet-shape-0003`).

pub mod cube;
pub mod ellipsoid;

pub use cube::{
    BoundingSphere, CellKey, bounds, cell_metrics, finest_to_normal, key_center_normal, key_point,
    normal_to_key, quadratic_st_to_uv, quadratic_uv_to_st,
};
pub use ellipsoid::{
    Ellipsoid, WGS84, ecef_to_geodetic, enu_basis, geodetic_from_normal, geodetic_to_ecef,
    normal_from_geodetic,
};
