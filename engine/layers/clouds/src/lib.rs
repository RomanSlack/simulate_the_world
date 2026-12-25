//! `stw-clouds`: volumetric clouds (spec: layers/clouds/README.md).
//!
//! This crate holds the parts other passes build on (clouds-0005):
//! * [`snapshot`]: the `stw.clouds.snapshot/1` weather snapshot (ERA5, built by
//!   `pipeline/clouds/`), decoding, bilinear column lookup and a synthetic stand-in;
//! * [`noise`]: the CPU-generated tiling noise volume, octave transforms and coverage tables;
//! * [`density`]: `CloudParams`, `cloud_column` and the f64 reference `cloud_density`;
//! * [`gpu`]: packing of the inputs of the Slang `cloud_density` (`shaders/clouds.slang`).
//!
//! and the render passes (clouds-0006):
//! * [`field`]: the density inputs as GPU textures (`shaders/cloud_field.slang`);
//! * [`pass`]: `clouds.march`, `clouds.reconstruct`, `clouds.composite` in render-core's frame graph;
//! * [`clipmap`] (clouds-0010): the baked density clipmap and `clouds.bake`.

pub mod calibrate;
pub mod clipmap;
pub mod density;
pub mod field;
pub mod gpu;
pub mod metrics;
pub mod noise;
pub mod orography;
pub mod pass;
pub mod shadow;
pub mod sky;
pub mod snapshot;
pub mod thermals;

pub use density::{CloudParams, CloudSample, cloud_column, cloud_density};
pub use noise::CloudNoise;
pub use snapshot::{CloudColumn, Snapshot};

use stw_procgen_core::{LayerSeed, layer_id};

/// Layer id for seeds, from procgen-core's layer id table (ADR 0015): 19.
pub const CLOUDS_LAYER_ID: u16 = layer_id("clouds").unwrap();
/// Generator version of the cloud noise (bump on any change to `noise.rs` output).
pub const NOISE_VERSION: u32 = 1;

/// The 3-word layer seed the noise is built from.
pub fn layer_seed(world_seed: u64) -> LayerSeed {
    LayerSeed::new(world_seed, CLOUDS_LAYER_ID, NOISE_VERSION, 3)
}

/// Default world seed of the Natural Present build (procgen-core's golden world, "NP-1991 0").
pub const NP_WORLD_SEED: u64 = 0x4e50_3139_3931_2030;
