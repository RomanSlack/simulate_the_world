//! Types the forb forms share: `Species` is the engine's own entry (src/species.rs), field for
//! field, so a `pub const` of it goes straight into the table.

/// How a plant is built (`mesh.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Composite,
    Lupine,
    Paintbrush,
    Penstemon,
    Mallow,
    Sego,
    Columbine,
    Geranium,
    Umbel,
    /// New: fronds from a crown or a creeping stem.
    Fern,
}

/// Material slots of a plant's vertices.
pub const LEAF: u32 = 0;
pub const PETAL: u32 = 1;
pub const CENTRE: u32 = 2;
pub const STEM: u32 = 3;
pub const ACCENT: u32 = 4;
pub const SLOTS: usize = 5;

/// Habitat classes a community maps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habitat {
    Steppe = 0,
    Oak = 1,
    Meadow = 2,
    Aspen = 3,
    Forest = 4,
    Alpine = 5,
}
pub const NUM_HABITATS: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub code: &'static str,
    pub name: &'static str,
    pub form: Form,
    /// Stem height (m), flowering stems, basal or stem leaves, leaf length and width (m).
    pub stem_m: f32,
    pub stems: u32,
    pub leaves: u32,
    pub leaf_m: [f32; 2],
    /// Head diameter (composite), flower width (cups) or raceme length (spikes), m.
    pub head_m: f32,
    /// Ray florets, petals or flowers per raceme.
    pub parts: u32,
    /// Plants per m^2 inside a drift, and the share of suitable ground inside a drift.
    pub density: f32,
    pub drift_share: f32,
    /// Elevation (m): absent below, full from, full to, absent above.
    pub elev: [f32; 4],
    /// Weight per habitat (`Habitat` order).
    pub habitat: [f32; NUM_HABITATS],
    /// Bloom at `REF_ELEV_M` (day of year): first, peak start, peak end, last.
    pub bloom: [f32; 4],
    /// Linear Rec.709 reflectance and transmittance scale per material slot.
    pub rgbt: [[f32; 4]; SLOTS],
}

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
