//! `stw-ocean`: ocean optics for the orbital and high-approach view.
//!
//! - [`brdf`]: the shared water-surface BRDF (Cox-Munk glint, Fresnel, Smith),
//!   engine path in f32, mirrored by `shaders/water_surface.slang`.
//! - [`compensation`]: energy compensation lobe for the single-scattering BRDF.
//! - [`spectrum`]: the slope budget between explicit waves and the BRDF.
//! - [`reference`]: independent f64 references (glint formula, albedo integrals,
//!   Jin et al. surface albedo).
//! - [`bio`]: Case-1 bio-optical model, colour integration, upwelling LUT.
//! - [`scene`]: the `glint-700km` bench scene (geometry shared by CPU and GPU).
//! - [`gpu`]: GPU probes (BRDF read-back, glint scene render).

pub mod bio;
pub mod brdf;
pub mod compensation;
pub mod gpu;
#[rustfmt::skip]
pub mod ms_table;
pub mod reference;
pub mod scene;
pub mod spectrum;
#[rustfmt::skip]
pub mod tables;
