//! The evergreen low shrubs: snowbrush (*Ceanothus velutinus*), mountain lover (*Paxistima
//! myrsinites*) and greenleaf manzanita (*Arctostaphylos patula*, in the Uintas only).
//! Every number, its source and whether it is measured, derived or an estimate:
//! docs/research/species/manzanita-ceanothus.md.
//!
//! The constants carry leaf, colour and size. `count` and `colony` place whole thickets and mats,
//! under trees too, where the crown lattice draws no low shrub. Existence and counts come from
//! integers only (hard rule 3).

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

pub const SNOWBRUSH: ShrubKind = ShrubKind {
    name: "snowbrush ceanothus",
    height_m: [0.66, 1.15, 1.64],
    width: 1.6,
    foot: 0.05,
    lobes: 12,
    lobe_r: 0.42,
    lobe_flat: 0.65,
    stems: 12,
    stem_r: 0.008,
    spread: 0.45,
    crook: 0.35,
    bark: [0.150, 0.095, 0.065],
    leaf: Leaf::Oval,
    leaf_m: [0.060, 0.037],
    leaf_up: 0.0,
    lai: 3.0,
    refl: [0.080, 0.095, 0.052],
    trans: [0.030, 0.042, 0.002],
    days: EVERGREEN,
    autumn: [0.080, 0.095, 0.052],
    accent: [0.62, 0.59, 0.48],
    accent_share: 0.20,
    accent_days: [150.0, 185.0],
    clonal: true,
    share: [0.001, 0.008, 0.007, 0.003, 0.0, 0.017],
    elev_m: [1750.0, 1950.0, 2500.0, 2750.0],
    north: 0.0,
};

/// Under the lattice's 0.5 m floor, so its shares are 0: place it with `count` and `colony`.
pub const MOUNTAIN_LOVER: ShrubKind = ShrubKind {
    name: "mountain lover",
    height_m: [0.22, 0.40, 0.58],
    width: 3.0,
    foot: 0.0,
    lobes: 14,
    lobe_r: 0.35,
    lobe_flat: 0.40,
    stems: 40,
    stem_r: 0.006,
    spread: 0.80,
    crook: 0.25,
    bark: [0.130, 0.100, 0.070],
    leaf: Leaf::Oval,
    leaf_m: [0.020, 0.0075],
    leaf_up: 0.2,
    lai: 2.5,
    refl: [0.071, 0.086, 0.044],
    trans: [0.040, 0.055, 0.002],
    days: EVERGREEN,
    autumn: [0.071, 0.086, 0.044],
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0, 0.0],
    clonal: true,
    share: [0.0; COMMS],
    elev_m: [1650.0, 1800.0, 3050.0, 3250.0],
    north: 0.35,
};

/// Uintas only (`in_manzanita_country`), which a mix cannot say, so its shares are 0.
pub const GREENLEAF_MANZANITA: ShrubKind = ShrubKind {
    name: "greenleaf manzanita",
    height_m: [0.52, 0.90, 1.28],
    width: 2.0,
    foot: 0.10,
    lobes: 10,
    lobe_r: 0.45,
    lobe_flat: 0.60,
    stems: 10,
    stem_r: 0.014,
    spread: 0.40,
    crook: 0.90,
    bark: [0.160, 0.060, 0.035],
    leaf: Leaf::Oval,
    leaf_m: [0.035, 0.027],
    leaf_up: 0.0,
    lai: 2.5,
    refl: [0.089, 0.125, 0.042],
    trans: [0.020, 0.028, 0.002],
    days: EVERGREEN,
    autumn: [0.089, 0.125, 0.042],
    accent: [0.60, 0.50, 0.46],
    accent_share: 0.06,
    accent_days: [130.0, 165.0],
    clonal: true,
    share: [0.0; COMMS],
    elev_m: [2550.0, 2620.0, 2850.0, 2920.0],
    north: 0.0,
};

/// Side of a placement tile (m) and of the cell, in tiles, that has the species or not.
pub const TILE_M: f32 = 16.0;
pub const CELL_TILES: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Snowbrush = 0,
    MountainLover = 1,
    Manzanita = 2,
}

/// What the shrubs stand under; `Open` has no trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Aspen = 0,
    DouglasFir = 1,
    WhiteFir = 2,
    SpruceFir = 3,
    Oak = 4,
    Maple = 5,
    Mahogany = 6,
    Open = 7,
}

/// Share of the ground plots that hold the species, per 65536, by `Stand` (FIA, 12 counties).
/// Manzanita: on Uinta slopes of 40% and more at 2,600 to 2,900 m (13 of 31).
const FREQ: [[u32; 8]; 3] = [
    [274, 1650, 4489, 247, 651, 3151, 1136, 1021],
    [617, 2357, 8529, 1564, 2020, 1050, 5682, 1123],
    [27482, 0, 0, 27482, 0, 0, 0, 0],
];
/// Against the mean of all slopes, in 1/64: N, E, S, W, then under 10% slope.
const ASPECT: [[u32; 5]; 3] = [[70, 70, 70, 70, 0], [103, 77, 3, 73, 37], [64, 64, 64, 64, 0]];
/// In 1/64: slope up to 20, 40, 60%, steeper.
const SLOPE: [[u32; 4]; 3] = [[9, 32, 130, 95], [13, 20, 66, 228], [0, 0, 64, 64]];
/// Share of the tiles of an occupied cell that hold the species, in 1/1024.
const INSIDE: [u32; 3] = [417, 442, 589];
/// Cover of an occupied tile by eighth (%), and the colonies that make it up.
const COVER: [[u32; 8]; 3] = [[4, 5, 6, 8, 10, 15, 30, 45], [3, 4, 5, 5, 7, 10, 15, 38], [5, 5, 8, 10, 15, 18, 20, 50]];
const COLONIES: [[u32; 8]; 3] = [[1, 1, 1, 1, 1, 2, 3, 4], [3, 4, 5, 5, 7, 9, 11, 16], [2, 2, 3, 3, 4, 4, 4, 4]];
/// Places a tile has along a side; a colony stays inside its own, so none overlap.
const PLACES: [u32; 3] = [2, 4, 2];
/// Living stems per square metre of colony (estimates).
const STEMS_PER_M2: [f32; 3] = [6.0, 30.0, 4.0];

pub fn kind(s: Species) -> &'static ShrubKind {
    [&SNOWBRUSH, &MOUNTAIN_LOVER, &GREENLEAF_MANZANITA][s as usize]
}

/// Whether manzanita can grow: the Uinta side, east of 111.15 W. In 1/10000 degree; no record
/// lies in the central Wasatch.
pub fn in_manzanita_country(lon_e4: i32) -> bool {
    lon_e4 > -1_111_500
}

/// procgen-core's `pcg3d` (PCG3D, Jarzynski and Olano 2020), copied so that this file tests alone.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let mix = |v: &mut [u32; 3]| (0..3).for_each(|i| v[i] = v[i].wrapping_add(v[(i + 1) % 3].wrapping_mul(v[(i + 2) % 3])));
    mix(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    mix(&mut v);
    v
}

fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

/// Cells in 1024 that have the species. `side`: 0 north, 1 east, 2 south, 3 west, 4 under 10%
/// slope; `steep`: 0 to 3, slope up to 20, 40, 60%, steeper.
pub fn cells(s: Species, stand: Stand, side: usize, steep: usize) -> u32 {
    let i = s as usize;
    let tiles = u64::from(FREQ[i][stand as usize]) * u64::from(ASPECT[i][side] * SLOPE[i][steep]) / 4096;
    ((tiles * 16 / u64::from(INSIDE[i])) as u32).min(1024)
}

fn eighth(s: Species, tile: [i32; 2], seed: u32) -> (usize, [u32; 3]) {
    let h = pcg3d([tile[0] as u32, tile[1] as u32, seed ^ (0x434f_5645 + s as u32)]);
    ((h[1] >> 29) as usize, h)
}

/// Colonies of the species on a tile: 0 on most.
pub fn count(s: Species, stand: Stand, side: usize, steep: usize, tile: [i32; 2], seed: u32) -> u32 {
    let cell = tile.map(|t| t.div_euclid(CELL_TILES) as u32);
    let c = pcg3d([cell[0], cell[1], seed ^ (0x4345_4c4c + s as u32)]);
    let (e, h) = eighth(s, tile, seed);
    if c[0] >> 22 >= cells(s, stand, side, steep) || h[0] >> 22 >= INSIDE[s as usize] {
        return 0;
    }
    COLONIES[s as usize][e]
}

/// A thicket or mat: one closed outline, one height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colony {
    /// Centre, metres from the tile's corner.
    pub at: [f32; 2],
    /// Radius of the circle of the same area (m).
    pub radius: f32,
    /// Height of the middle (m).
    pub height: f32,
    pub stems: u32,
    pub seed: u32,
}

/// The outline's waves: r^2 = radius^2 (1 + sum), so the area stays that of the circle.
const WAVES: [(f32, f32); 3] = [(2.0, 0.20), (3.0, 0.12), (5.0, 0.08)];
/// Largest reach of an outline over its radius, the square root of 1.40.
const REACH: f32 = 1.1833;

/// Colony `k` of a tile (`k` under `count`).
pub fn colony(s: Species, tile: [i32; 2], k: u32, seed: u32) -> Colony {
    let i = s as usize;
    let (e, h) = eighth(s, tile, seed);
    let a = pcg3d([tile[0] as u32, tile[1] as u32, seed ^ (0x434f_4c00 + (i as u32) * 0x100 + k)]);
    let b = pcg3d(a);
    let area = COVER[i][e] as f32 / 100.0 * TILE_M * TILE_M / COLONIES[i][e] as f32;
    let radius = (area * (0.88 + 0.24 * unit(a[2])) / std::f32::consts::PI).sqrt();
    // an odd stride visits every place once
    let place = (h[2].wrapping_add(k.wrapping_mul(2 * (h[1] & 7) + 1))) % (PLACES[i] * PLACES[i]);
    let side = TILE_M / PLACES[i] as f32;
    let room = side - 2.0 * REACH * radius;
    let q = kind(s);
    let reach = (q.height_m[2] - q.height_m[0]) / 0.8;
    Colony {
        at: [(place % PLACES[i]) as f32 * side + REACH * radius + room * unit(a[0]), (place / PLACES[i]) as f32 * side + REACH * radius + room * unit(a[1])],
        radius,
        height: q.height_m[1] + reach * (unit(b[0]) - 0.5),
        stems: (radius * radius * std::f32::consts::PI * STEMS_PER_M2[i]) as u32 + 1,
        seed: b[1],
    }
}

/// Distance from the centre to the edge at an azimuth (radians).
pub fn edge(c: &Colony, azimuth: f32) -> f32 {
    let h = pcg3d([c.seed, 0x4544_4745, 0]);
    let sum: f32 = WAVES.iter().zip(h).map(|((n, a), p)| a * (n * azimuth + std::f32::consts::TAU * unit(p)).cos()).sum();
    c.radius * (1.0 + sum).sqrt()
}

/// How far the middle stands above the edge: round domes, flat mats (estimates).
const DOME: [f32; 3] = [0.55, 0.35, 0.65];

/// Height of the leaf surface at an offset from the centre (m), 0 outside the colony.
pub fn top(s: Species, c: &Colony, offset: [f32; 2]) -> f32 {
    let d = offset[0].hypot(offset[1]);
    if d >= REACH * c.radius {
        return 0.0;
    }
    let r = d / edge(c, offset[1].atan2(offset[0]));
    if r >= 1.0 { 0.0 } else { c.height * (1.0 - DOME[s as usize] * r.powi(4)) }
}

/// Mean of `top` over colony ground, over the mean height: a far view's canopy height (rule 4).
pub fn mean_top(s: Species) -> f32 {
    kind(s).height_m[1] * (1.0 - DOME[s as usize] / 3.0)
}

/// Mean ground cover of the species: what a far view must show (rule 4). Colonies never overlap.
pub fn mean_cover(s: Species, stand: Stand, side: usize, steep: usize) -> f32 {
    let i = s as usize;
    let present = COVER[i].iter().sum::<u32>() as f32 / 800.0;
    cells(s, stand, side, steep) as f32 / 1024.0 * INSIDE[i] as f32 / 1024.0 * present
}

/// Share of a colony's height that stands above snow of a depth (m). The leaves above it are as
/// green and as dense as in summer.
pub fn above_snow(height: f32, snow: f32) -> f32 {
    (1.0 - snow / height).max(0.0)
}

/// Mean of `above_snow` over the species' heights, for far views.
pub fn mean_above_snow(s: Species, snow: f32) -> f32 {
    let q = kind(s);
    let reach = (q.height_m[2] - q.height_m[0]) / 0.8;
    let (lo, hi) = (q.height_m[1] - 0.5 * reach, q.height_m[1] + 0.5 * reach);
    let from = lo.max(snow);
    if from >= hi { 0.0 } else { (hi - from - snow * (hi / from).ln()) / reach }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Species::*;
    use std::f32::consts::{PI, TAU};

    const ALL: [Species; 3] = [Snowbrush, MountainLover, Manzanita];
    const STANDS: [Stand; 8] = [Stand::Aspen, Stand::DouglasFir, Stand::WhiteFir, Stand::SpruceFir, Stand::Oak, Stand::Maple, Stand::Mahogany, Stand::Open];

    fn near(a: f32, b: f32, share: f32) -> bool {
        (a - b).abs() <= share * b.abs()
    }

    #[test]
    fn heights_are_the_tables() {
        // share under 0.61 m: FIA's layers, 5 of 70, 117 of 126, 7 of 23 records
        for (s, lo, hi, low) in [(Snowbrush, 0.5, 2.7, 0.07), (MountainLover, 0.15, 1.0, 0.93), (Manzanita, 0.4, 2.0, 0.30)] {
            let q = kind(s);
            let mut h: Vec<f32> = (0..20_000).map(|i| colony(s, [i, 3 * i], 0, 7).height).collect();
            h.sort_by(f32::total_cmp);
            assert!(h[0] >= lo && h[19_999] <= hi, "{s:?} {} {}", h[0], h[19_999]);
            assert!(near(h[2_000], q.height_m[0], 0.03) && near(h[18_000], q.height_m[2], 0.03));
            assert!(near(h.iter().sum::<f32>() / 20_000.0, q.height_m[1], 0.01));
            let under = h.iter().filter(|x| **x < 0.61).count() as f32 / 20_000.0;
            assert!((under - low).abs() < 0.11, "{s:?} {under} for {low}");
        }
    }

    #[test]
    fn colony_widths_are_the_tables() {
        for (s, lo, hi) in [(Snowbrush, 3.6, 6.1), (MountainLover, 1.8, 2.8), (Manzanita, 2.9, 6.4)] {
            for i in 0..4_000 {
                let c = colony(s, [i, -i], 0, 5);
                assert!((lo * 0.92..hi * 1.07).contains(&(2.0 * c.radius)), "{s:?} {}", 2.0 * c.radius);
                // no thicket wider than the 10 m of FEIS
                assert!((0..36).all(|a| edge(&c, a as f32 * TAU / 36.0) <= 5.0));
            }
        }
    }

    /// Subplots (of how many) and mean cover (%) measured by FIA per stand.
    const FIA: [[(f32, f32, f32); 8]; 2] = [
        [(4., 956., 0.049), (7., 278., 0.201), (10., 146., 0.582), (3., 796., 0.041), (10., 1006., 0.117), (15., 312., 1.048), (3., 173., 0.439), (10., 642., 0.307)],
        [(9., 956., 0.119), (10., 278., 0.324), (19., 146., 1.027), (19., 796., 0.201), (31., 1006., 0.423), (5., 312., 0.077), (15., 173., 0.913), (11., 642., 0.181)],
    ];

    #[test]
    fn frequency_and_cover_are_fias() {
        for s in [Snowbrush, MountainLover] {
            let i = s as usize;
            let (mut model, mut plots) = (0.0, 0.0);
            for st in STANDS {
                let (n, of, cover) = FIA[i][st as usize];
                assert!((FREQ[i][st as usize] as f32 / 65_536.0 - n / of).abs() < 1e-4, "{s:?} {st:?}");
                model += n / of * COVER[i].iter().sum::<u32>() as f32 / 8.0 * of;
                plots += cover * of;
            }
            // one distribution of cover for all stands; the sum over the stands must be right
            assert!(near(model, plots, 0.12), "{s:?} {model} {plots}");
        }
        assert!((FREQ[2][0] as f32 / 65_536.0 - 13.0 / 31.0).abs() < 1e-3);
    }

    #[test]
    fn slopes_and_aspects_average_to_the_mean() {
        // subplots per class at 1,700 to 3,000 m
        let (na, ns) = ([1170, 916, 929, 1198, 384], [1090, 1506, 1276, 725]);
        for i in 0..2 {
            let a = na.iter().zip(ASPECT[i]).map(|(n, f)| n * f).sum::<u32>() as f32 / (64 * 4597) as f32;
            let b = ns.iter().zip(SLOPE[i]).map(|(n, f)| n * f).sum::<u32>() as f32 / (64 * 4597) as f32;
            assert!(near(a, 1.0, 0.03) && near(b, 1.0, 0.03), "{a} {b}");
        }
    }

    /// Colonies laid out on tiles and sampled on a grid: near cover and height are the far ones.
    #[test]
    fn near_cover_and_height_are_the_far_ones() {
        for (s, st, side, steep) in [(Snowbrush, Stand::Maple, 0, 2), (MountainLover, Stand::WhiteFir, 0, 2), (Manzanita, Stand::SpruceFir, 2, 3)] {
            let (mut hit, mut sum, mut n, mut used) = (0u32, 0.0f64, 0u32, 0u32);
            for i in 0..640_000 {
                let tile = [i % 800 - 400, i / 800 - 400];
                // a grid shifted per tile: colonies in small places sit too regularly for a fixed one
                let shift = pcg3d([tile[0] as u32, tile[1] as u32, 99]).map(|x| 4.0 * unit(x));
                let c = count(s, st, side, steep, tile, 11);
                used += (c > 0) as u32;
                n += 16;
                let cs: Vec<Colony> = (0..c).map(|k| colony(s, tile, k, 11)).collect();
                for g in 0..if c > 0 { 16 } else { 0 } {
                    let q = [(g % 4) as f32 * 4.0 + shift[0], (g / 4) as f32 * 4.0 + shift[1]];
                    let on: Vec<f32> = cs.iter().map(|c| top(s, c, [q[0] - c.at[0], q[1] - c.at[1]])).filter(|h| *h > 0.0).collect();
                    assert!(on.len() < 2, "colonies overlap");
                    hit += on.len() as u32;
                    sum += on.iter().map(|h| f64::from(*h)).sum::<f64>();
                }
            }
            let (cover, far) = (hit as f32 / n as f32, mean_cover(s, st, side, steep));
            assert!(near(cover, far, 0.03), "{s:?} near {cover} far {far}");
            let h = (sum / f64::from(hit)) as f32;
            assert!(near(h, mean_top(s), 0.03), "{s:?} near {h} far {}", mean_top(s));
            // clumped as on the plots: the share of a cell's tiles
            let inside = used as f32 / 640_000.0 / (cells(s, st, side, steep) as f32 / 1024.0);
            assert!(near(inside, [0.41, 0.43, 0.575][s as usize], 0.05), "{s:?} {inside}");
        }
    }

    #[test]
    fn outlines_keep_their_area_and_their_place() {
        for s in ALL {
            let side = TILE_M / PLACES[s as usize] as f32;
            for i in 0..1_500 {
                let (tile, e) = ([i, 7 - i], eighth(s, [i, 7 - i], 3).0);
                let mut places: Vec<u32> = vec![];
                for k in 0..COLONIES[s as usize][e] {
                    let c = colony(s, tile, k, 3);
                    let area: f32 = (0..360).map(|a| edge(&c, a as f32 * TAU / 360.0).powi(2) * PI / 360.0).sum();
                    assert!(near(area, PI * c.radius * c.radius, 0.01));
                    let p = c.at.map(|x| (x / side) as u32);
                    assert!(c.at.iter().zip(p).all(|(x, p)| x - p as f32 * side >= REACH * c.radius - 1e-3 && (p + 1) as f32 * side - x >= REACH * c.radius - 1e-3));
                    places.push(p[0] + 16 * p[1]);
                }
                let n = places.len();
                places.sort_unstable();
                places.dedup();
                assert_eq!(places.len(), n, "{s:?} two colonies in one place");
            }
        }
    }

    #[test]
    fn each_grows_only_where_it_was_found() {
        for st in STANDS {
            assert_eq!(cells(Snowbrush, st, 4, 0), 0, "none on flat ground");
            assert_eq!(cells(Manzanita, st, 0, 1), 0, "none on gentle slopes");
        }
        assert!(cells(MountainLover, Stand::WhiteFir, 0, 2) > 15 * cells(MountainLover, Stand::WhiteFir, 2, 2));
        // Alta, Brighton, Park City and Olympus against the three plots
        assert!([-1_116_380, -1_115_830, -1_114_980, -1_117_700].iter().all(|l| !in_manzanita_country(*l)));
        assert!([-1_110_540, -1_109_990, -1_110_000].iter().all(|l| in_manzanita_country(*l)));
        assert!([&MOUNTAIN_LOVER, &GREENLEAF_MANZANITA].iter().all(|q| q.share == [0.0; COMMS]));
    }

    #[test]
    fn green_above_the_snow_near_and_far() {
        for (s, half, one) in [(Snowbrush, 0.52, 0.16), (MountainLover, 0.03, 0.0), (Manzanita, 0.39, 0.06)] {
            assert!(kind(s).days == EVERGREEN && kind(s).autumn == kind(s).refl);
            for (snow, want) in [(0.0, 1.0), (0.5, half), (1.0, one)] {
                let mean: f32 = (0..20_000).map(|i| above_snow(colony(s, [i, 4], 0, 9).height, snow)).sum::<f32>() / 20_000.0;
                let far = mean_above_snow(s, snow);
                assert!((mean - far).abs() < 0.005 && (far - want).abs() < 0.01, "{s:?} {snow} near {mean} far {far} table {want}");
            }
        }
    }

    #[test]
    fn the_same_address_gives_the_same_colony() {
        for s in ALL {
            let all = |seed| (0..1_000).map(|i| (count(s, Stand::Aspen, 0, 3, [i, -7], seed), colony(s, [i, -7], 1, seed))).collect::<Vec<_>>();
            assert_eq!(all(1), all(1));
            assert_ne!(all(1), all(2));
        }
    }

    #[test]
    fn leaves_and_colours_stay_in_the_measured_ranges() {
        for (q, l, w) in [(&SNOWBRUSH, 0.040..=0.080, 0.020..=0.055), (&MOUNTAIN_LOVER, 0.008..=0.034, 0.003..=0.012), (&GREENLEAF_MANZANITA, 0.020..=0.050, 0.015..=0.040)] {
            assert!(l.contains(&q.leaf_m[0]) && w.contains(&q.leaf_m[1]), "{}", q.name);
            assert!(q.elev_m.is_sorted() && (1.1..=1.6).contains(&(q.refl[1] / q.refl[0])));
            // between the 10th percentile of Ceanothus megacarpus and the 90th of Oregon grape
            assert!((0.063..=0.104).contains(&q.refl[0]) && (0.077..=0.143).contains(&q.refl[1]), "{}", q.name);
        }
    }
}
