//! Shared test helpers (not part of the crate API).
#![allow(dead_code)]

pub mod gpu;

use std::sync::OnceLock;

use glam::DVec3;
use stw_clouds::{CloudNoise, NP_WORLD_SEED, Snapshot, layer_seed};

/// The noise of the Natural Present world seed, built once per test binary.
pub fn noise() -> &'static CloudNoise {
    static N: OnceLock<CloudNoise> = OnceLock::new();
    N.get_or_init(|| CloudNoise::new(&layer_seed(NP_WORLD_SEED)))
}

pub fn synthetic() -> &'static Snapshot {
    static S: OnceLock<Snapshot> = OnceLock::new();
    S.get_or_init(Snapshot::synthetic)
}

/// Rows and columns of the calibrated test block: 16 x 16 cells (4 x 4 deg) around the
/// Wasatch (rows 39.5 to 43.25 N, columns 113.75 to 110 W).
pub const BLOCK_ROWS: std::ops::Range<usize> = 187..203;
pub const BLOCK_COLS: std::ops::Range<usize> = 985..1001;

/// The synthetic snapshot calibrated over the test block (3 iterations); prints the history.
pub fn synthetic_calibrated() -> &'static Snapshot {
    static S: OnceLock<Snapshot> = OnceLock::new();
    S.get_or_init(|| {
        let mut s = Snapshot::synthetic();
        let h = stw_clouds::calibrate::calibrate(&mut s, noise(), BLOCK_ROWS, BLOCK_COLS, 3, 16);
        for (it, st) in h.iter().enumerate() {
            println!("calibration iteration {it}: per layer (MAE, max, mean) {st:.4?}");
        }
        s
    })
}

/// The default-day snapshot at 18 UTC if the pipeline output exists under $STW_DATA.
pub fn real_snapshot() -> Option<&'static Snapshot> {
    static S: OnceLock<Option<Snapshot>> = OnceLock::new();
    S.get_or_init(|| {
        let root = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
        let p = std::path::Path::new(&root).join("derived/clouds/snapshots/era5-2012-06-25T18.stwc");
        Snapshot::read_file(&p).ok()
    })
    .as_ref()
}

/// SplitMix64: deterministic test-input generator (never used for content).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// FNV-1a 64 over bytes.
pub fn fnv1a64(bytes: impl IntoIterator<Item = u8>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// ECEF of geodetic degrees and height.
pub fn ecef(lat_deg: f64, lon_deg: f64, h: f64) -> DVec3 {
    stw_planet_shape::ellipsoid::geodetic_to_ecef(lat_deg.to_radians(), lon_deg.to_radians(), h)
}

/// Twin Peaks (Wasatch), 40.595 N 111.721 W.
pub const TWIN_PEAKS: (f64, f64) = (40.595, -111.721);
