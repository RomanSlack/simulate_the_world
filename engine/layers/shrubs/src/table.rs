//! The kinds of the mix, in the order of their numbers. 0 and 1 are oak and maple: the autumn pass
//! and `shrubs.near` know them by it.

use crate::forms::*;
use crate::kinds::*;

/// Where, how tall and when from the measured table; stems, bark and leaf colour stay as drawn before,
/// so that the switch off (`mix::cell_rows`) is the old picture and oak itself does not change with the mix.
const OAK: ShrubKind = ShrubKind {
    name: "Gambel oak",
    height_m: gambel_oak::GAMBEL_OAK.height_m,
    width: gambel_oak::GAMBEL_OAK.width,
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
    days: gambel_oak::GAMBEL_OAK.days,
    autumn: gambel_oak::GAMBEL_OAK.autumn,
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0, 0.0],
    clonal: true,
    share: gambel_oak::GAMBEL_OAK.share,
    elev_m: gambel_oak::GAMBEL_OAK.elev_m,
    north: gambel_oak::GAMBEL_OAK.north,
};
/// Numbers of the bigtooth maple agent (docs/research/species/bigtooth-maple.md): FIA stands and
/// crowns; the leaf is oak's until its own measured one is compared.
const MAPLE: ShrubKind = ShrubKind {
    name: "bigtooth maple",
    height_m: [3.0, 6.5, 10.5],
    width: 0.51,
    share: [0.06, 0.60, 0.02, 0.01, 0.15, 0.04],
    elev_m: [1400.0, 1650.0, 2390.0, 2600.0],
    north: 0.5,
    ..OAK
};

/// From docs/research/species/chokecherry.md; the plant itself, as a tree, is `trees-broadleaf`'s.
const CHOKECHERRY: ShrubKind = ShrubKind {
    name: "western chokecherry",
    height_m: [1.2, 2.6, 5.0],
    width: 1.1,
    foot: 0.20,
    lobes: 10,
    lobe_r: 0.40,
    lobe_flat: 0.8,
    stems: 7,
    stem_r: 0.0070,
    spread: 0.60,
    crook: 0.4,
    bark: [0.110, 0.068, 0.052],
    leaf: Leaf::Oval,
    leaf_m: [0.076, 0.043],
    leaf_up: -0.1,
    lai: 3.0,
    refl: [0.066, 0.093, 0.039],
    trans: [0.075, 0.106, 0.004],
    days: [112.0, 142.0, 277.0, 296.0],
    autumn: [0.36, 0.19, 0.045],
    accent: [0.62, 0.62, 0.54],
    accent_share: 0.06,
    accent_days: [124.0, 146.0],
    clonal: true,
    // none at creeks and in aspen (0.12 and 0.08 fitted): trees-broadleaf draws it there
    share: [0.05, 0.08, 0.01, 0.02, 0.0, 0.0],
    elev_m: [1350.0, 1500.0, 2700.0, 3100.0],
    north: 0.3,
};

/// Sizes of `trees-broadleaf`'s forms/coyote_willow_dogwood.rs, the leaves as measured (that form takes
/// the 0.02 of gloss off that its shader adds), dogwood with its red winter bark; shares are estimates.
const COYOTE_WILLOW: ShrubKind = ShrubKind {
    name: "coyote willow",
    height_m: [1.6, 2.6, 4.0],
    width: 0.55,
    foot: 0.25,
    lobes: 12,
    lobe_r: 0.32,
    lobe_flat: 1.3,
    stems: 7,
    stem_r: 0.0043,
    spread: 0.85,
    crook: 0.05,
    bark: [0.190, 0.145, 0.095],
    leaf: Leaf::Narrow,
    leaf_m: [0.085, 0.0061],
    leaf_up: 0.6,
    lai: 2.5,
    refl: [0.104, 0.129, 0.071],
    trans: [0.062, 0.087, 0.0],
    days: [105.0, 138.0, 285.0, 308.0],
    autumn: [0.34, 0.27, 0.06],
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0, 0.0],
    clonal: true,
    // 0.25 at creeks fitted; trees-broadleaf draws it there, so none here
    share: [0.0; 6],
    elev_m: [1200.0, 1280.0, 2100.0, 2500.0],
    north: 0.0,
};
const REDOSIER_DOGWOOD: ShrubKind = ShrubKind {
    name: "redosier dogwood",
    height_m: [1.0, 1.9, 3.0],
    width: 1.45,
    foot: 0.10,
    lobes: 10,
    lobe_r: 0.38,
    lobe_flat: 0.7,
    stems: 11,
    stem_r: 0.0026,
    spread: 0.6,
    crook: 0.15,
    bark: [0.190, 0.057, 0.060],
    leaf: Leaf::Oval,
    leaf_m: [0.080, 0.045],
    leaf_up: 0.0,
    lai: 3.0,
    refl: [0.091, 0.126, 0.039],
    trans: [0.079, 0.107, 0.0],
    days: [110.0, 140.0, 270.0, 295.0],
    autumn: [0.26, 0.075, 0.045],
    accent: [0.60, 0.60, 0.52],
    accent_share: 0.08,
    accent_days: [145.0, 190.0],
    share: [0.0, 0.01, 0.0, 0.0, 0.15, 0.01],
    elev_m: [1280.0, 1400.0, 2700.0, 2950.0],
    ..COYOTE_WILLOW
};

pub const KINDS: &[ShrubKind] = &[
    OAK,
    MAPLE,
    mahogany::CURL_LEAF,
    ALDERLEAF_MAHOGANY,
    serviceberry::SASKATOON,
    UTAH_SERVICEBERRY,
    CHOKECHERRY,
    snowberry_ninebark::SNOWBERRY,
    snowberry_ninebark::MALLOW_NINEBARK,
    elderberry_sumac::BLUE_ELDERBERRY,
    RED_ELDERBERRY,
    elderberry_sumac::SMOOTH_SUMAC,
    rabbitbrush_bitterbrush::RABBITBRUSH,
    rabbitbrush_bitterbrush::BITTERBRUSH,
    COYOTE_WILLOW,
    REDOSIER_DOGWOOD,
    rose_grape::WOODS_ROSE,
];

/// Its measured days are those at 2,700 m; here as at 1,700 m, by the shifts of `mix::leaves_on` and
/// `mix::accent_on`, which bring them back.
const RED_ELDERBERRY: ShrubKind = ShrubKind { days: [97.0, 122.0, 272.0, 290.0], accent_days: [117.0, 158.0], ..elderberry_sumac::RED_ELDERBERRY };

/// Taller than its form's table: PLANTS gives 2 to 4 m and USU a mean near 4.6 m for Utah, against
/// 1 to 2 m farther north and west (second check of the tables; the sources disagree).
const UTAH_SERVICEBERRY: ShrubKind = ShrubKind { height_m: [1.2, 2.4, 3.4], ..serviceberry::UTAH };

/// Days and plumes as the second check of the tables read them (the turn on day 268 is an estimate).
const ALDERLEAF_MAHOGANY: ShrubKind = ShrubKind { days: [97.0, 128.0, 268.0, 286.0], accent_days: [200.0, 225.0], ..mahogany::ALDERLEAF };
