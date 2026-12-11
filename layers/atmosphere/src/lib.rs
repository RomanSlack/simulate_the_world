//! `stw-atmosphere`: clear-air light transport (Rayleigh, aerosol, ozone).
//!
//! - [`AtmosphereParams`]: the model, with the published Hillaire 2020 constants and the
//!   Natural Present Salt Lake sky fitted to the libRadtran reference (atmosphere-0002).
//! - [`model`]: CPU f64 reference: numerical transmittance, CPU LUT builders, LUT-based
//!   sky ray march (for the bench comparison and renders).
//! - [`lut_pass`]: pass `atmosphere.lut` for render-core's frame graph, producing the
//!   transmittance (512 x 128) and multiple-scattering (64 x 32 x 2) LUTs of Hillaire 2020.
//! - [`sky_pass`]: passes `atmosphere.sky` (sky-view LUT, `atmosphere.sky_sh9`) and
//!   `atmosphere.composite`; the descriptor set other layers bind to call the shader
//!   functions of shaders/atmosphere_frame.slang.
//! - [`sh9`]: SH9 basis and irradiance, matching the shader.
//!
//! Spec and contract: `layers/atmosphere/README.md`.

pub mod lut_pass;
pub mod model;
pub mod params;
#[allow(clippy::excessive_precision)] // generated: 7 significant digits, as printed by opac_phase.py
pub mod phase_table;
pub mod sh9;
pub mod sky_pass;

pub use model::{sun_irradiance_at, transmittance};
pub use params::{AtmosphereGpu, AtmosphereParams, MiePhaseTable, WAVELENGTHS_NM};
