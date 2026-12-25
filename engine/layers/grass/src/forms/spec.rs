//! Types the grass forms share; `Species` is the table's own entry (src/species.rs).

pub use crate::species::Species;

/// What the engine's entry cannot hold.
#[derive(Clone, Copy, Debug)]
pub struct Extra {
    /// Seed head: length and width of its envelope (m), nodding from the culm (rad), awns (m).
    pub head_len_m: f32,
    pub head_width_m: f32,
    pub nod_rad: f32,
    pub awn_m: f32,
    /// Spikelets (or nodes) per head.
    pub spikelets: u32,
    /// Day of year at 1,400 m: green-up, heads out, seed ripe, half cured, all cured.
    pub pheno: [f32; 5],
    /// Smallest and largest natural plant: leaf height and culm height (m).
    pub leaf_range_m: [f32; 2],
    pub culm_range_m: [f32; 2],
    /// (part of the BpS community name, plants or tufts per m^2, canopy cover 0..1)
    pub stands: &'static [(&'static str, f32, f32)],
}

/// One plant at an address, before wind and light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuft {
    pub leaves: u32,
    pub culms: u32,
    pub leaf_m: f32,
    pub culm_m: f32,
    pub base_r_m: f32,
    pub crown_r_m: f32,
}

/// Same hash as stw-procgen-core `pcg4d`.
pub fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    v
}
