//! The species table: sizes, habitat, bloom season, colour. Sources: README "Species" and
//! "Colour". Salvaged from flowers-0002 (`wip/grass/0004-herb-patchiness`) and extended.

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
    /// Fronds from a crown or a creeping stem.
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

/// Habitat of an ecology community by its BpS name; None grows no drawn forbs.
pub fn habitat(name: &str) -> Option<Habitat> {
    let n = name.to_ascii_lowercase();
    let has = |s: &str| n.contains(s);
    Some(if has("meadow") || has("subalpine grassland") || has("montane riparian") {
        Habitat::Meadow
    } else if has("alpine dwarf") || has("alpine/montane sparsely") {
        Habitat::Alpine
    } else if has("aspen") {
        Habitat::Aspen
    } else if has("spruce-fir") || has("mixed conifer") || has("limber") || has("lodgepole") {
        Habitat::Forest
    } else if has("gambel oak") || has("maple") || has("mahogany") || has("foothill shrubland") {
        Habitat::Oak
    } else if has("sagebrush") || has("grassland") || has("shrub-steppe") {
        Habitat::Steppe
    } else {
        return None;
    })
}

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

pub const REF_ELEV_M: f32 = 1500.0;
/// Hopkins' bioclimatic law: about 4 days per 400 ft (Hopkins 1918, USDA Misc. Pub. 280).
pub const DAYS_PER_100M: f32 = 3.3;

// single-leaf reflectance within the measured range (docs/research/measured-optics.md, lane optics)
const GREEN: [f32; 4] = [0.085, 0.118, 0.044, 0.75];
const SILVER: [f32; 4] = [0.160, 0.180, 0.118, 0.40];
const STEM_G: [f32; 4] = [0.115, 0.165, 0.065, 0.20];
const RAY: [f32; 4] = [0.720, 0.460, 0.012, 0.55];

macro_rules! sp {
    ($code:literal, $name:literal, $form:ident, stem $h:expr, $ns:expr, leaf $nl:expr, $ll:expr, $lw:expr, head $hm:expr, $parts:expr,
     drift $d:expr, $share:expr, elev $e:expr, hab $hab:expr, bloom $b:expr, rgbt $c:expr) => {
        Species { code: $code, name: $name, form: Form::$form, stem_m: $h, stems: $ns, leaves: $nl, leaf_m: [$ll, $lw], head_m: $hm, parts: $parts,
            density: $d, drift_share: $share, elev: $e, habitat: $hab, bloom: $b, rgbt: $c }
    };
}

/// 16 slots at most (four RGBA8 layers of the bloom window).
pub const SPECIES: &[Species] = &[
    sp!("BASA3", "arrowleaf balsamroot", Composite, stem 0.45, 9, leaf 16, 0.28, 0.125, head 0.092, 14,
        drift 2.0, 0.42, elev [1300., 1400., 2500., 2800.], hab [0.8, 0.9, 0.5, 0.2, 0.0, 0.0], bloom [108., 120., 146., 162.],
        rgbt [SILVER, RAY, [0.50, 0.27, 0.012, 0.1], [0.10, 0.14, 0.07, 0.15], [0.09, 0.13, 0.07, 0.2]]),
    sp!("WYAM", "mule's ears", Composite, stem 0.50, 5, leaf 9, 0.34, 0.105, head 0.095, 15,
        drift 1.4, 0.22, elev [1500., 1750., 2800., 3000.], hab [0.4, 0.5, 0.9, 0.5, 0.0, 0.0], bloom [136., 148., 172., 188.],
        rgbt [GREEN, [0.74, 0.43, 0.010, 0.55], [0.46, 0.24, 0.012, 0.1], STEM_G, STEM_G]),
    sp!("LUAR3", "silvery lupine", Lupine, stem 0.50, 7, leaf 56, 0.054, 0.014, head 0.17, 45,
        drift 5.0, 0.50, elev [1400., 1700., 3100., 3350.], hab [0.5, 0.36, 1.0, 0.65, 0.18, 0.2], bloom [146., 158., 188., 210.],
        rgbt [[0.085, 0.135, 0.075, 0.40], [0.165, 0.130, 0.360, 0.45], [0.22, 0.17, 0.38, 0.4], STEM_G, [0.64, 0.62, 0.66, 0.4]]),
    sp!("CAMI12", "scarlet paintbrush", Paintbrush, stem 0.42, 5, leaf 16, 0.050, 0.008, head 0.075, 26,
        drift 2.2, 0.26, elev [1700., 2100., 3200., 3400.], hab [0.35, 0.2, 1.0, 0.7, 0.2, 0.5], bloom [148., 162., 192., 214.],
        rgbt [GREEN, [0.560, 0.035, 0.018, 0.45], [0.42, 0.40, 0.08, 0.3], [0.10, 0.09, 0.045, 0.1], [0.62, 0.12, 0.030, 0.45]]),
    sp!("CANU3", "sego lily", Sego, stem 0.30, 1, leaf 3, 0.16, 0.0035, head 0.060, 3,
        drift 2.2, 0.20, elev [1290., 1350., 2300., 2600.], hab [1.0, 0.45, 0.2, 0.0, 0.0, 0.0], bloom [138., 150., 182., 196.],
        rgbt [[0.085, 0.13, 0.075, 0.4], [0.74, 0.70, 0.64, 0.42], [0.62, 0.42, 0.030, 0.2], STEM_G, [0.16, 0.022, 0.030, 0.2]]),
    sp!("PECY3", "Wasatch penstemon", Penstemon, stem 0.50, 5, leaf 12, 0.070, 0.017, head 0.22, 34,
        drift 1.8, 0.24, elev [1350., 1600., 2900., 3150.], hab [0.8, 0.8, 0.15, 0.1, 0.05, 0.2], bloom [134., 148., 178., 198.],
        rgbt [GREEN, [0.120, 0.135, 0.345, 0.45], [0.55, 0.50, 0.45, 0.3], STEM_G, [0.180, 0.120, 0.290, 0.45]]),
    sp!("AQCO", "Colorado blue columbine", Columbine, stem 0.48, 5, leaf 14, 0.032, 0.028, head 0.066, 5,
        drift 1.3, 0.18, elev [1900., 2200., 3300., 3500.], hab [0.0, 0.1, 0.6, 1.0, 0.45, 0.6], bloom [150., 160., 188., 206.],
        rgbt [[0.060, 0.120, 0.055, 0.55], [0.66, 0.66, 0.64, 0.45], [0.70, 0.48, 0.035, 0.2], STEM_G, [0.170, 0.195, 0.520, 0.45]]),
    sp!("GEVI2", "sticky geranium", Geranium, stem 0.42, 7, leaf 26, 0.050, 0.024, head 0.032, 5,
        drift 2.2, 0.30, elev [1600., 1900., 3000., 3250.], hab [0.17, 0.34, 1.0, 0.7, 0.17, 0.0], bloom [140., 154., 190., 212.],
        rgbt [GREEN, [0.315, 0.125, 0.300, 0.45], [0.56, 0.44, 0.44, 0.3], STEM_G, [0.24, 0.028, 0.150, 0.3]]),
    sp!("HEMU3", "showy goldeneye", Composite, stem 0.65, 11, leaf 44, 0.062, 0.015, head 0.040, 12,
        drift 5.0, 0.38, elev [1500., 1900., 3000., 3250.], hab [0.25, 0.25, 1.0, 0.45, 0.06, 0.0], bloom [165., 180., 222., 246.],
        rgbt [GREEN, [0.76, 0.50, 0.014, 0.55], [0.40, 0.22, 0.012, 0.1], STEM_G, STEM_G]),
    // the leafy bulk of a wet basin meadow; its few small heads come with the leaves here
    sp!("SETR", "arrowleaf groundsel", Composite, stem 0.75, 6, leaf 72, 0.105, 0.036, head 0.024, 8,
        drift 5.5, 0.60, elev [1900., 2200., 3300., 3500.], hab [0.0, 0.04, 1.0, 0.25, 0.2, 0.0], bloom [125., 138., 215., 240.],
        rgbt [GREEN, [0.70, 0.44, 0.014, 0.55], [0.48, 0.30, 0.015, 0.1], STEM_G, STEM_G]),
    sp!("HEMA80", "cow parsnip", Umbel, stem 1.15, 2, leaf 5, 0.24, 0.17, head 0.19, 17,
        drift 0.6, 0.35, elev [1500., 1800., 2950., 3200.], hab [0.0, 0.10, 0.6, 1.0, 0.4, 0.0], bloom [146., 158., 196., 212.],
        rgbt [GREEN, [0.68, 0.68, 0.60, 0.40], [0.50, 0.52, 0.34, 0.2], STEM_G, STEM_G]),
    sp!("SPMU2", "Munro's globemallow", Mallow, stem 0.45, 7, leaf 24, 0.030, 0.026, head 0.18, 15,
        drift 1.5, 0.20, elev [1270., 1280., 1900., 2200.], hab [0.9, 0.3, 0.0, 0.0, 0.0, 0.0], bloom [126., 142., 184., 214.],
        rgbt [[0.110, 0.140, 0.090, 0.3], [0.640, 0.150, 0.040, 0.45], [0.62, 0.40, 0.06, 0.2], [0.13, 0.14, 0.10, 0.1], [0.42, 0.06, 0.02, 0.4]]),
    // the low leafy floor under aspen; its flowers are small green tassels
    sp!("THFE", "Fendler meadow-rue", Geranium, stem 0.50, 4, leaf 40, 0.046, 0.034, head 0.010, 5,
        drift 7.0, 0.62, elev [1500., 1800., 2900., 3150.], hab [0.0, 0.12, 0.10, 1.0, 0.30, 0.0], bloom [128., 142., 208., 232.],
        rgbt [[0.078, 0.112, 0.052, 0.75], [0.26, 0.30, 0.13, 0.45], [0.42, 0.40, 0.14, 0.3], STEM_G, [0.24, 0.20, 0.13, 0.3]]),
    sp!("MECI3", "mountain bluebells", Penstemon, stem 0.70, 6, leaf 60, 0.095, 0.034, head 0.10, 15,
        drift 2.2, 0.28, elev [1800., 2150., 3250., 3450.], hab [0.0, 0.0, 0.06, 1.0, 0.5, 0.1], bloom [138., 152., 182., 204.],
        rgbt [[0.080, 0.112, 0.056, 0.70], [0.135, 0.175, 0.420, 0.45], [0.55, 0.50, 0.45, 0.3], STEM_G, [0.130, 0.150, 0.380, 0.45]]),
    // Ferns: leaf = frond blade, head = its bare stalk, parts = pairs of leaflets. No flowers: they
    // count as in bloom while in leaf.
    sp!("ATFI", "lady fern", Fern, stem 0.80, 0, leaf 11, 0.66, 0.22, head 0.18, 24,
        drift 1.6, 0.22, elev [1500., 1900., 3000., 3300.], hab [0.0, 0.0, 0.05, 0.5, 0.45, 0.0], bloom [140., 165., 250., 275.],
        rgbt [[0.070, 0.112, 0.040, 0.85], [0.07, 0.11, 0.04, 0.8], [0.07, 0.11, 0.04, 0.8], [0.115, 0.120, 0.055, 0.2], [0.07, 0.11, 0.04, 0.8]]),
    sp!("PTAQ", "bracken", Fern, stem 0.85, 0, leaf 1, 0.62, 0.62, head 0.45, 15,
        drift 9.0, 0.16, elev [1500., 1700., 2700., 2900.], hab [0.0, 0.25, 0.05, 0.8, 0.10, 0.0], bloom [140., 160., 240., 265.],
        rgbt [[0.080, 0.118, 0.042, 0.75], [0.08, 0.12, 0.04, 0.8], [0.08, 0.12, 0.04, 0.8], [0.130, 0.120, 0.055, 0.2], [0.08, 0.12, 0.04, 0.8]]),
];

pub fn index(code: &str) -> usize {
    SPECIES.iter().position(|s| s.code == code).unwrap_or_else(|| panic!("unknown species {code}"))
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a species' plants in flower on day `doy` at elevation `elev_m`.
pub fn bloom(s: &Species, doy: f32, elev_m: f32) -> f32 {
    let d = doy - (elev_m - REF_ELEV_M) / 100.0 * DAYS_PER_100M;
    smoothstep(s.bloom[0], s.bloom[1], d) * (1.0 - smoothstep(s.bloom[2], s.bloom[3], d))
}

/// Leaves above ground, days of year at [`REF_ELEV_M`]: first, full, half withered, gone. A forb
/// stands with its leaves long before and after its flowers.
pub fn leafy_days(s: &Species) -> [f32; 4] {
    let b = s.bloom;
    [b[0] - 35.0, b[0] - 8.0, b[3] + 5.0, b[3] + 40.0]
}

/// Share of a species' plants that stand in leaf on day `doy` at elevation `elev_m`.
pub fn leafy(s: &Species, doy: f32, elev_m: f32) -> f32 {
    let (d, l) = (doy - (elev_m - REF_ELEV_M) / 100.0 * DAYS_PER_100M, leafy_days(s));
    smoothstep(l[0], l[1], d) * (1.0 - smoothstep(l[2], l[3], d))
}

/// Share of the standing plants that are in flower.
pub fn flowering(s: &Species, doy: f32, elev_m: f32) -> f32 {
    (bloom(s, doy, elev_m) / leafy(s, doy, elev_m).max(1e-3)).min(1.0)
}

/// Elevation suitability.
pub fn elevation(s: &Species, elev_m: f32) -> f32 {
    smoothstep(s.elev[0], s.elev[1], elev_m) * (1.0 - smoothstep(s.elev[2], s.elev[3], elev_m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_follows_the_season_uphill() {
        let b = &SPECIES[index("BASA3")];
        assert!(bloom(b, 130., 1500.) > 0.9);
        assert!(bloom(b, 176., 1500.) < 0.01);
        assert!(bloom(b, 160., 2300.) > 0.9);
        for s in SPECIES {
            assert_eq!(leafy(s, 15., 1500.), 0.0, "{}", s.code);
            // no flower without its plant
            for d in 60..300 {
                let (b, l) = (bloom(s, d as f32, 1500.), leafy(s, d as f32, 1500.));
                assert!(b <= l + 0.02, "{} day {d}: {b} in flower, {l} in leaf", s.code);
            }
        }
    }

    #[test]
    fn july_basin_has_many_species() {
        let n = SPECIES.iter().filter(|s| bloom(s, 201., 2700.) * elevation(s, 2700.) > 0.5).count();
        assert!(n >= 5, "{n}");
        assert!(SPECIES.len() <= 4 * crate::place::WINDOW_LAYERS);
    }

    #[test]
    fn every_vegetated_steppe_and_meadow_community_has_forbs() {
        for c in stw_ecology::communities() {
            if c.name.contains("Meadow") || c.name.contains("Sagebrush") {
                assert!(habitat(&c.name).is_some(), "{}", c.name);
            }
        }
    }
}
