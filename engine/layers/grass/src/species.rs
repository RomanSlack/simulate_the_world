//! Species and profile tables (grass-0002 v1). Numbers and sources: README "Species".
//!
//! A **profile** is a grass community type the layer draws: the four species slots of a
//! clump draw, the clump density and the interspace ground. Ecology's community field picks
//! the profile per point ([`profile_shares`]); the species mix per profile follows ecology's
//! ESD production shares (`layers/ecology/data/composition.csv`, `ssurgo_esd`) turned into
//! plant counts by plant size (README). Densities and ground colours are placeholders until
//! ecology publishes `class_t24` and the herb stratum (ecology-0006, -0008).

use crate::forms::{bluebunch, bluegrass_sedges, ricegrass_needle, wildrye};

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

/// Matches `Profile` in shaders/grass.slang (112 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ProfileGpu {
    pub cum: [u32; 4],
    pub ids: [u32; 4],
    pub t24: [u32; 4],
    pub ground: [f32; 4],
    pub canopy: [f32; 4],
    pub geom: [f32; 4],
    /// rgb: change of `canopy` per unit change of every species' cured share (the canopy's
    /// cured vs green patches); w: 0.
    pub cure: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub code: &'static str,
    pub name: &'static str,
    /// Green leaf reflectance (linear Rec.709) and transmittance scale.
    pub green: [f32; 3],
    pub green_t: f32,
    /// Cured leaf reflectance and the share of leaves cured on 25 June. Negative: a forest
    /// floor plant, which the steppe's dry patches (up to +0.6 in grass.slang) do not cure.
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
    /// Seed head cut in the fragment shader: 1 spike, 2 open panicle, 3 awned.
    pub head_type: u32,
}

/// Light through a living blade, per unit of `green_t`; the blades and the canopy mean share it.
const LIVE_TRANS: f32 = 4.0;
const GREEN: [f32; 3] = [0.093, 0.128, 0.049];
// Cured grass, linear sRGB albedo: between the mean of 7 measured clean samples (0.303, 0.200,
// 0.101; spread 0.23 to 0.39 red, docs/research/measured-optics.md, optics lane 2026-12-24) and
// the redness of the wide-native-field photos. Weathered leaves: towards measured old thatch
// (0.153, 0.115, 0.078), greyer because standing leaves bleach. v8 used 0.36, 0.28, 0.10.
const STRAW: [f32; 3] = [0.33, 0.235, 0.112];

/// Bleached leaves of earlier years held in the crown, and their mean share (the shader's
/// `WEATHERED` and the mean of `weathered_share`).
pub(crate) const WEATHERED: [f32; 3] = [0.195, 0.155, 0.112];
const WEATHERED_SHARE: f32 = 0.20;

pub const SPECIES: &[Species] = &[
    bluebunch::BLUEBUNCH,
    Species { head_type: 1, ..bluebunch::SANDBERG }, // the shader has no narrow panicle (5) yet
    ricegrass_needle::ACHY,
    ricegrass_needle::HECO26,
    wildrye::LECI4,
    wildrye::DISP,
    wildrye::SPAI,
    bluegrass_sedges::CAGE2,
    // Tall leafy grasses of the aspen understory (mountain brome, blue wildrye): green through July.
    // A negative share: the steppe's dry patches do not cure a forest floor.
    Species { code: "BRMA4", name: "mountain brome", green: GREEN, green_t: 0.11, cured: [0.30, 0.215, 0.100], cured_share: -0.85, head: [0.16, 0.165, 0.075], leaf_m: 0.42, culm_m: 0.75, width_m: 0.008, base_r_m: 0.07, lean: [0.15, 0.60], droop: 1.1, crown_r_m: 0.24, leaves: 34, culms: 4, involute: false, head_type: 1 },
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
    /// Share of a clump's outline its blades cover, so the canopy hides as much ground as the
    /// explicit blades it replaces at 10 and 30 degrees: `silhouette::fill` (its test prints it).
    pub fill: f32,
}

pub const NUM_PROFILES: usize = 5;

pub const PROFILES: [Profile; NUM_PROFILES] = [
    Profile { name: "drained flats: bunchgrass steppe", slots: [("PSSP6", 0.35), ("POSE", 0.45), ("ACHY", 0.12), ("HECO26", 0.08)], density: 28.0, ground: [0.22, 0.18, 0.125], fill: 0.24 },
    Profile { fill: 0.286, ..wildrye::MOIST },
    Profile { fill: 0.252, ..wildrye::SALINE },
    Profile { name: "oak and shrub understory", slots: [("PSSP6", 0.40), ("POSE", 0.30), ("HECO26", 0.15), ("ACHY", 0.15)], density: 12.0, ground: [0.18, 0.15, 0.105], fill: 0.236 },
    // Also under aspen (Mueggler 1988, USDA FS GTR INT-250: sedge and brome among forbs).
    Profile { name: "montane riparian and aspen understory", slots: [("CAGE2", 0.50), ("BRMA4", 0.38), ("POSE", 0.12), ("POSE", 0.0)], density: 26.0, ground: [0.12, 0.092, 0.057], fill: 0.119 },
];

/// Profile shares (0..255) of an ecology community, by its BpS name. Communities the layer
/// does not draw (forest, barren, water) get none.
pub fn community_profile(name: &str) -> Option<(usize, u8)> {
    let n = name.to_ascii_lowercase();
    if n.starts_with("rocky mountain ") && (n.contains("montane riparian") || stw_ecology::clones::groves_on() && n.contains("aspen forest")) {
        Some((4, 255))
    } else if n.contains("riparian") {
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
            green: [s.green[0], s.green[1], s.green[2], s.green_t * LIVE_TRANS],
            cured: [s.cured[0], s.cured[1], s.cured[2], s.cured_share],
            head: [s.head[0], s.head[1], s.head[2], 0.0],
            shape: [s.leaf_m, s.culm_m, s.width_m, s.base_r_m],
            lean: [s.lean[0], s.lean[1], s.droop, s.crown_r_m],
            count: [s.leaves, s.culms, s.involute as u32, s.head_type],
        })
        .collect()
}

/// One-sided area a clump draws: leaves, stalks with their heads (m^2). Means of what
/// `blade_vertex` and `stalk_cover` draw: lengths, tapers, side views of flat leaves, stalks not
/// grown (15 %) and the open share of a panicle. Checked against silhouette.rs.
fn drawn_area(s: &Species) -> [f32; 2] {
    let leaf = s.leaves as f32 * s.leaf_m * 0.80 * s.width_m * 0.71 * if s.involute { 1.0 } else { 0.64 };
    let stalk_w = (s.width_m * 0.45).clamp(0.0011, 0.0028);
    let (head, head_w) = [(0.0, 0.0), (0.16, stalk_w * 1.2), (0.36, 0.0061), (0.28, 0.0013)][s.head_type.min(3) as usize];
    [leaf, s.culms as f32 * s.culm_m * 0.76 * ((1.0 - head) * stalk_w * 0.95 + head * head_w)]
}

/// Ground a clump hides from above (m^2): its weight in the mean of a stand.
pub(crate) fn clump_cover(s: &Species) -> f32 {
    let crown = std::f32::consts::PI * s.crown_r_m * s.crown_r_m;
    crown * (1.0 - (-drawn_area(s).iter().sum::<f32>() / crown).exp())
}

/// d(clump_reflectance) / d(cured_share).
pub fn clump_cure_slope(s: &Species) -> [f32; 3] {
    let [nl, nc] = drawn_area(s);
    if s.cured_share < 0.0 {
        return [0.0; 3];
    }
    std::array::from_fn(|c| (s.cured[c] - s.green[c]) * (1.0 - WEATHERED_SHARE) * nl / (nl + nc))
}

/// Mean reflectance a clump shows: leaves (green, cured, weathered) and stalks (this and last year's).
pub fn clump_reflectance(s: &Species) -> [f32; 3] {
    let [nl, nc] = drawn_area(s);
    std::array::from_fn(|c| {
        let share = s.cured_share.max(0.0);
        let leaf = (s.green[c] * (1.0 - share) + s.cured[c] * share) * (1.0 - WEATHERED_SHARE) + WEATHERED[c] * WEATHERED_SHARE;
        let stalk = s.head[c] * 0.79 + [0.215, 0.188, 0.142][c] * 0.21;
        (leaf * nl + stalk * nc) / (nl + nc)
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
            let mut cure = [0.0f32; 3];
            let mut wsum = 0.0f32;
            for (k, (code, share)) in p.slots.iter().enumerate() {
                acc += share / total;
                cum[k] = ((acc * 65536.0).round() as u32).min(65536);
                let i = species_index(code);
                ids[k] = i as u32;
                let s = &SPECIES[i];
                let wk = share / total;
                // a clump that hides more ground weighs more
                let a = clump_cover(s);
                r += wk * s.crown_r_m;
                h += wk * a * s.leaf_m * 0.8;
                let live = s.green_t * LIVE_TRANS * (1.0 - s.cured_share) + 0.35 * s.cured_share;
                t += wk * (live * (1.0 - WEATHERED_SHARE) + 0.22 * WEATHERED_SHARE);
                lean += wk * 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
                round += wk * s.involute as u32 as f32;
                let cr = clump_reflectance(s);
                let cs = clump_cure_slope(s);
                for c in 0..3 {
                    refl[c] += wk * a * cr[c];
                    cure[c] += wk * a * cs[c];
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
                canopy: [refl[0] / wsum, refl[1] / wsum, refl[2] / wsum, p.fill],
                geom: [r, h / wsum, t, lean],
                cure: [cure[0] / wsum, cure[1] / wsum, cure[2] / wsum, 0.0],
            }
        })
        .collect()
}

#[test]
fn riparian_mix_depends_on_community() {
    for name in ["Rocky Mountain Montane Riparian Systems", "Rocky Mountain Subalpine/Upper Montane Riparian Systems"] {
        let (i, _) = community_profile(name).unwrap();
        let mix = profiles_gpu(0.02)[i];
        assert!(mix.ids.iter().all(|&id| SPECIES[id as usize].culm_m < 0.8));
        assert_eq!(SPECIES[mix.ids[0] as usize].code, "CAGE2");
    }
    assert_eq!(community_profile("Inter-Mountain Basins Montane Riparian Systems"), Some((1, 255)));
    assert_eq!(community_profile("Greasewood"), Some((2, 255)));
}
