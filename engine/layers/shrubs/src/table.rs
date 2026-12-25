//! The kinds of the mix, in the order of their numbers. 0 and 1 are oak and maple: the autumn pass
//! and `shrubs.near` know them by it.

use crate::kinds::*;

const OAK: ShrubKind = ShrubKind {
    name: "Gambel oak",
    height_m: [1.5, 3.5, 6.0],
    width: 0.75,
    foot: 0.16,
    lobes: 11,
    lobe_r: 0.40,
    lobe_flat: 0.62,
    stems: 4,
    stem_r: 0.0065,
    spread: 0.45,
    crook: 1.0,
    bark: [0.145, 0.133, 0.117],
    leaf: Leaf::Lobed,
    leaf_m: [0.115, 0.075],
    leaf_up: -0.2,
    lai: 3.5,
    refl: [0.076, 0.095, 0.041],
    trans: [0.066, 0.092, 0.012],
    days: [125.0, 150.0, 278.0, 300.0],
    autumn: [0.20, 0.12, 0.04],
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0, 0.0],
    clonal: true,
    share: [0.80, 0.35, 0.15, 0.25, 0.10, 0.25],
    elev_m: [1200.0, 1350.0, 2500.0, 2800.0],
    north: -0.2,
};
const MAPLE: ShrubKind = ShrubKind { name: "bigtooth maple", height_m: [2.0, 4.5, 9.0], share: [0.08, 0.50, 0.03, 0.02, 0.15, 0.05], elev_m: [1300.0, 1450.0, 2200.0, 2500.0], north: 0.5, ..OAK };

pub const KINDS: &[ShrubKind] = &[OAK, MAPLE];
