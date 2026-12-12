//! Species and profile tables (grass-0002 v1). Numbers and sources: README "Species".
//!
//! A **profile** is a grass community type the layer draws: the four species slots of a
//! clump draw, the clump density and the interspace ground. Ecology's community field picks
//! the profile per point ([`profile_shares`]); the species mix per profile follows ecology's
//! ESD production shares (`layers/ecology/data/composition.csv`, `ssurgo_esd`) turned into
//! plant counts by plant size (README). Densities and ground colours are placeholders until
//! ecology publishes `class_t24` and the herb stratum (ecology-0006, -0008).

/// Matches `Species` in shaders/grass.slang (96 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpeciesGpu {
    pub green: [f32; 4],
    pub cured: [f32; 4],
    pub head: [f32; 4],
    pub shape: [f32; 4],
    pub lean: [f32; 4],
    pub count: [u32; 4],
}

/// Matches `Profile` in shaders/grass.slang (96 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ProfileGpu {
    pub cum: [u32; 4],
    pub ids: [u32; 4],
    pub t24: [u32; 4],
    pub ground: [f32; 4],
    pub canopy: [f32; 4],
    pub geom: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub code: &'static str,
    pub name: &'static str,
    /// Green leaf reflectance (linear Rec.709) and transmittance scale.
    pub green: [f32; 3],
    pub green_t: f32,
    /// Cured leaf reflectance and the share of leaves cured on 25 June.
    pub cured: [f32; 3],
    pub cured_share: f32,
    /// Culm and seed head reflectance.
    pub head: [f32; 3],
    /// Leaf length, culm length, blade width, basal (tuft) radius, metres.
    pub leaf_m: f32,
    pub culm_m: f32,
    pub width_m: f32,
    pub base_r_m: f32,
    /// Lean from vertical (rad, min and max), tip droop factor, crown radius (m).
    pub lean: [f32; 2],
    pub droop: f32,
    pub crown_r_m: f32,
    pub leaves: u32,
    pub culms: u32,
    /// Leaves rolled into threads (involute): shaded as cylinders.
    pub involute: bool,
}

const GREEN: [f32; 3] = [0.060, 0.105, 0.050];
const GLAUCOUS: [f32; 3] = [0.10, 0.13, 0.095];
// Dry grass, visible bands (ASTER/ECOSTRESS spectral library dry grass: about 0.42 red,
// 0.35 green, 0.21 blue). v1-v5 used 0.33, 0.27, 0.17, which measured too dark and too blue
// against the wide-native-field photos (ground-band r chroma 0.362 vs 0.412).
const STRAW: [f32; 3] = [0.42, 0.35, 0.21];

pub const SPECIES: &[Species] = &[
    Species { code: "PSSP6", name: "bluebunch wheatgrass", green: GLAUCOUS, green_t: 0.09, cured: STRAW, cured_share: 0.70, head: [0.381, 0.325, 0.196], leaf_m: 0.40, culm_m: 0.75, width_m: 0.003, base_r_m: 0.07, lean: [0.25, 0.70], droop: 0.9, crown_r_m: 0.24, leaves: 110, culms: 14, involute: false },
    Species { code: "POSE", name: "Sandberg bluegrass", green: GREEN, green_t: 0.08, cured: [0.457, 0.388, 0.241], cured_share: 0.85, head: [0.432, 0.362, 0.218], leaf_m: 0.10, culm_m: 0.32, width_m: 0.0012, base_r_m: 0.025, lean: [0.30, 0.90], droop: 0.8, crown_r_m: 0.06, leaves: 30, culms: 8, involute: true },
    Species { code: "ACHY", name: "Indian ricegrass", green: GREEN, green_t: 0.08, cured: [0.432, 0.362, 0.218], cured_share: 0.75, head: [0.483, 0.413, 0.276], leaf_m: 0.28, culm_m: 0.45, width_m: 0.0015, base_r_m: 0.05, lean: [0.15, 0.50], droop: 0.6, crown_r_m: 0.15, leaves: 60, culms: 20, involute: true },
    Species { code: "HECO26", name: "needle-and-thread", green: [0.065, 0.105, 0.055], green_t: 0.08, cured: STRAW, cured_share: 0.80, head: [0.444, 0.375, 0.230], leaf_m: 0.25, culm_m: 0.55, width_m: 0.0015, base_r_m: 0.04, lean: [0.20, 0.60], droop: 0.9, crown_r_m: 0.12, leaves: 40, culms: 12, involute: true },
    Species { code: "LECI4", name: "basin wildrye", green: [0.080, 0.120, 0.085], green_t: 0.10, cured: [0.381, 0.325, 0.196], cured_share: 0.20, head: [0.356, 0.312, 0.184], leaf_m: 0.75, culm_m: 1.60, width_m: 0.009, base_r_m: 0.18, lean: [0.15, 0.45], droop: 0.7, crown_r_m: 0.45, leaves: 66, culms: 30, involute: false },
    Species { code: "DISP", name: "saltgrass", green: GREEN, green_t: 0.09, cured: STRAW, cured_share: 0.15, head: [0.381, 0.338, 0.207], leaf_m: 0.14, culm_m: 0.20, width_m: 0.0025, base_r_m: 0.12, lean: [0.10, 0.60], droop: 0.3, crown_r_m: 0.15, leaves: 70, culms: 4, involute: false },
    Species { code: "SPAI", name: "alkali sacaton", green: GREEN, green_t: 0.08, cured: STRAW, cured_share: 0.40, head: [0.406, 0.350, 0.218], leaf_m: 0.35, culm_m: 0.75, width_m: 0.003, base_r_m: 0.08, lean: [0.20, 0.60], droop: 0.7, crown_r_m: 0.20, leaves: 60, culms: 16, involute: true },
];

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub name: &'static str,
    /// (species code, share of clumps) for up to 4 slots.
    pub slots: [(&'static str, f32); 4],
    /// Clumps per m^2.
    pub density: f32,
    /// Interspace ground reflectance (soil, crust, litter).
    pub ground: [f32; 3],
}

pub const NUM_PROFILES: usize = 4;

pub const PROFILES: [Profile; NUM_PROFILES] = [
    Profile { name: "drained flats: bunchgrass steppe", slots: [("PSSP6", 0.40), ("POSE", 0.35), ("ACHY", 0.15), ("HECO26", 0.10)], density: 16.0, ground: [0.17, 0.145, 0.115] },
    Profile { name: "moist bottoms: basin wildrye", slots: [("LECI4", 0.45), ("DISP", 0.25), ("SPAI", 0.20), ("POSE", 0.10)], density: 6.0, ground: [0.12, 0.10, 0.08] },
    Profile { name: "saline flats: saltgrass", slots: [("DISP", 0.50), ("SPAI", 0.30), ("LECI4", 0.10), ("POSE", 0.10)], density: 8.0, ground: [0.22, 0.20, 0.17] },
    Profile { name: "oak and shrub understory", slots: [("PSSP6", 0.40), ("POSE", 0.30), ("HECO26", 0.15), ("ACHY", 0.15)], density: 12.0, ground: [0.13, 0.11, 0.085] },
];

/// Profile shares (0..255) of an ecology community, by its BpS name. Communities the layer
/// does not draw (forest, barren, water) get none.
pub fn community_profile(name: &str) -> Option<(usize, u8)> {
    let n = name.to_ascii_lowercase();
    if n.contains("riparian") {
        Some((1, 255))
    } else if n.contains("greasewood") || n.contains("salt desert") {
        Some((2, 255))
    } else if n.contains("sagebrush") || n.contains("semi-desert grassland") || n.contains("shrub-steppe") || n.contains("meadow") || n.contains("grassland") {
        Some((0, 255))
    } else if n.contains("gambel oak") || n.contains("foothill shrubland") || n.contains("mountain mahogany") {
        Some((3, 255))
    } else {
        None
    }
}

pub fn species_index(code: &str) -> usize {
    SPECIES.iter().position(|s| s.code == code).unwrap_or_else(|| panic!("unknown species {code}"))
}

pub fn species_gpu() -> Vec<SpeciesGpu> {
    SPECIES
        .iter()
        .map(|s| SpeciesGpu {
            green: [s.green[0], s.green[1], s.green[2], s.green_t],
            cured: [s.cured[0], s.cured[1], s.cured[2], s.cured_share],
            head: [s.head[0], s.head[1], s.head[2], 0.0],
            shape: [s.leaf_m, s.culm_m, s.width_m, s.base_r_m],
            lean: [s.lean[0], s.lean[1], s.droop, s.crown_r_m],
            count: [s.leaves, s.culms, s.involute as u32, 0],
        })
        .collect()
}

/// Mean leaf reflectance a clump shows: leaves (green and cured) and culms by their counts.
pub fn clump_reflectance(s: &Species) -> [f32; 3] {
    let nl = s.leaves as f32 * s.leaf_m * s.width_m;
    let nc = s.culms as f32 * s.culm_m * s.width_m * 0.45 * 1.4;
    std::array::from_fn(|c| {
        let leaf = s.green[c] * (1.0 - s.cured_share) + s.cured[c] * s.cured_share;
        (leaf * nl + s.head[c] * nc) / (nl + nc)
    })
}

/// GPU profiles; `cell_area_m2` is the level-26 placement cell area near the camera.
pub fn profiles_gpu(cell_area_m2: f64) -> Vec<ProfileGpu> {
    PROFILES
        .iter()
        .map(|p| {
            let mut cum = [0u32; 4];
            let mut ids = [0u32; 4];
            let total: f32 = p.slots.iter().map(|s| s.1).sum();
            let mut acc = 0.0f32;
            let (mut r, mut h, mut t, mut lean, mut round) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut refl = [0.0f32; 3];
            let mut wsum = 0.0f32;
            for (k, (code, share)) in p.slots.iter().enumerate() {
                acc += share / total;
                cum[k] = ((acc * 65536.0).round() as u32).min(65536);
                let i = species_index(code);
                ids[k] = i as u32;
                let s = &SPECIES[i];
                let wk = share / total;
                // area-weighted means: a big clump covers more ground
                let a = s.crown_r_m * s.crown_r_m;
                r += wk * s.crown_r_m;
                h += wk * a * s.leaf_m * 0.8;
                t += wk * s.green_t;
                lean += wk * 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
                round += wk * s.involute as u32 as f32;
                let cr = clump_reflectance(s);
                for c in 0..3 {
                    refl[c] += wk * a * cr[c];
                }
                wsum += wk * a;
            }
            cum[3] = 65536;
            let p24 = (p.density as f64 * cell_area_m2 / 4.0 * 16_777_216.0).round() as u32;
            ProfileGpu {
                cum,
                ids,
                t24: [p24, (round >= 0.5) as u32, 0, 0],
                ground: [p.ground[0], p.ground[1], p.ground[2], p.density],
                canopy: [refl[0] / wsum, refl[1] / wsum, refl[2] / wsum, 0.5],
                geom: [r, h / wsum, t, lean],
            }
        })
        .collect()
}
