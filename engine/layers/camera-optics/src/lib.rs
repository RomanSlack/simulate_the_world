//! `stw-camera-optics`: observer models (spec: `layers/camera-optics/README.md`).
//!
//! The scene is one radiometric image (`color.hdr`, linear Rec.709 radiance times
//! `pre_exposure`). An [`pass::Observer`] turns it into display pixels:
//! - [`pass::Observer::Camera`]: EXIF-style exposure in absolute units, white balance,
//!   cos^4 vignetting, lens blur, deterministic shot and read noise, sRGB encoding.
//!   This is the observer the bench compares with reference photographs.
//! - [`pass::Observer::Eye`]: time-varying adaptation ([`eye::EyeState`]), rod and cone
//!   vision with the Purkinje shift, acuity loss at night, CIE disability glare, and a
//!   contrast-preserving mapping onto the display's real luminance range.
//!
//! [`photometry`] holds the CIE tables and the measured error of estimating the rod
//! signal from RGB; [`exposure`] the ISO and meter constants; [`demo`] an HDR test scene.

mod cie_tables;
#[cfg(test)]
mod contract_tests;
pub mod demo;
pub mod exposure;
pub mod eye;
pub mod pass;
pub mod photometry;

pub use pass::{CameraObserver, CameraOptics, CameraResponse, EyeObserver, GlareSource, Look, Observer, PhotoCamera, ViewParams};
