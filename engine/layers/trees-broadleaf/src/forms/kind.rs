//! `Species` as in ../species.rs, on `std` alone, so that a form file tests with `rustc --test`
//! (swarm rules, 2026-12-24). The collector copies the numbers to species.rs; its test
//! `forms_match` holds the engine to them.

/// Leaf blade shape drawn on the leaf cards (shader `leaf_mask`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum LeafShape {
    /// Broad triangular (deltoid) blade: Fremont cottonwood.
    Deltoid = 0,
    /// Narrow lance blade: narrowleaf cottonwood, willow.
    Lance = 1,
    /// Ovate leaflets of a pinnate leaf: box elder.
    Leaflet = 2,
    /// Deeply lobed blade: Gambel oak.
    Lobed = 3,
    /// Flat needle spray (a shoot with needles on both sides): conifer archetypes added
    /// through `ExtraTrees` (ADR 0026).
    Needles = 4,
}

/// One species' growth form and optics.
#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub name: &'static str,
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    /// Mature height range on the valley floor (m).
    pub height_m: (f32, f32),
    /// Crown width over tree height.
    pub crown_w_over_h: f32,
    /// Height of the crown base (lowest live foliage) over tree height.
    pub crown_base: f32,
    /// Exponent of the crown envelope's vertical profile: 2 is an ellipsoid, higher is
    /// flatter topped and fuller sided.
    pub crown_top_exp: f32,
    /// Height of the first fork over tree height.
    pub fork: f32,
    /// Stems from the ground (min, max): multi-stemmed willow and box elder.
    pub stems: (u32, u32),
    /// Radius over which stems rise, over the crown radius (clonal ramets spread through
    /// the clump); 0: stems share one root collar.
    pub stem_spread: f32,
    /// Scaffold limbs at the fork (min, max).
    pub scaffolds: (u32, u32),
    /// Scaffold angle from vertical (deg).
    pub scaffold_deg: f32,
    /// Child branch angle from its parent (deg).
    pub child_deg: f32,
    /// Children per branch at each level.
    pub children: u32,
    /// Branching levels below the scaffolds.
    pub levels: u32,
    /// Bend of branch tips per metre (positive droops, negative turns up).
    pub droop: f32,
    /// Trunk diameter at breast height over tree height.
    pub dbh_over_h: f32,
    /// Leaf area index of the crown (leaf area over crown projected area).
    pub crown_lai: f32,
    pub leaf: LeafShape,
    /// Leaf length over the card edge.
    pub leaf_len: f32,
    /// Leaf reflectance and transmittance, linear Rec.709: medians of measured leaves
    /// (docs/research/measured-optics.md), the reflectance less 0.02 of cuticle gloss,
    /// which the shader adds itself.
    pub leaf_refl: [f32; 3],
    pub leaf_trans: [f32; 3],
    /// Lower side reflectance.
    pub leaf_under: [f32; 3],
    /// Blade length (m), width over length, and widest point along the blade.
    pub blade_m: f32,
    pub blade_w: f32,
    pub blade_at: f32,
    /// Bark albedo, linear.
    pub bark: [f32; 3],
    /// Depth of the bark furrows (0 smooth, 1 deeply furrowed).
    pub furrow: f32,
}

impl Species {
    /// Crown radius (m) of a tree `h` metres tall.
    pub fn crown_radius(&self, h: f32) -> f32 {
        0.5 * self.crown_w_over_h * h
    }

    /// Mean crown projected area (m^2) over the height range (uniform heights).
    pub fn mean_crown_area(&self) -> f32 {
        let (a, b) = self.height_m;
        // E[(k h)^2] for h uniform on [a, b].
        let k = 0.5 * self.crown_w_over_h;
        std::f32::consts::PI * k * k * (a * a + a * b + b * b) / 3.0
    }
}
