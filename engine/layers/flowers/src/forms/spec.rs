//! Types the forb forms share; the entry, form and slots are the table's own (src/species.rs).

pub use crate::species::{ACCENT, CENTRE, Form, Habitat, LEAF, NUM_HABITATS, PETAL, SLOTS, STEM, Species};

/// What the engine's entry cannot hold.
#[derive(Clone, Copy, Debug)]
pub struct Extra {
    /// Leaves above ground, days of year at 1,500 m: first, full, half withered, gone.
    pub leafy: [f32; 4],
    /// Smallest and largest natural plant height (m), and leaf length (m).
    pub height_range_m: [f32; 2],
    pub leaf_range_m: [f32; 2],
    /// Crown (whole plant) radius (m), and flowers or heads open at once on a stem at peak.
    pub crown_r_m: f32,
    pub open_per_stem: u32,
    /// (part of the BpS community name, plants per m^2, canopy cover 0..1)
    pub stands: &'static [(&'static str, f32, f32)],
}

/// One plant at an address, before wind and light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Herb {
    pub stems: u32,
    pub leaves: u32,
    pub parts: u32,
    pub height_m: f32,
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
