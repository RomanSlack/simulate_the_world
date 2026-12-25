//! Mountain snowberry (*Symphoricarpos oreophilus*) and mallow ninebark (*Physocarpus malvaceus*).
//! Every number, its source and whether it is measured, derived or an estimate:
//! docs/research/species/snowberry-ninebark.md.
//!
//! The two constants dress the crowns of the shrub lattice. `understory` and `plants` say what
//! stands under aspen, conifers and oak, where the lidar sees the trees and the lattice draws no
//! low shrub. Existence and counts come from integers only (hard rule 3).

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

pub const SNOWBERRY: ShrubKind = ShrubKind {
    name: "mountain snowberry",
    height_m: [0.4, 0.8, 1.2],
    width: 1.3,
    foot: 0.10,
    lobes: 14,
    lobe_r: 0.38,
    lobe_flat: 0.60,
    stems: 24,
    stem_r: 0.0035,
    spread: 0.25,
    crook: 0.25,
    bark: [0.200, 0.135, 0.095],
    leaf: Leaf::Oval,
    leaf_m: [0.021, 0.014],
    leaf_up: 0.0,
    lai: 2.5,
    refl: [0.077, 0.109, 0.046],
    trans: [0.076, 0.103, 0.001],
    days: [105.0, 135.0, 255.0, 272.0],
    autumn: [0.36, 0.30, 0.10],
    accent: [0.70, 0.70, 0.64],
    accent_share: 0.02,
    accent_days: [230.0, 262.0],
    clonal: false,
    share: [0.07, 0.04, 0.04, 0.13, 0.10, 0.48],
    elev_m: [1600.0, 2100.0, 2650.0, 3100.0],
    north: 0.0,
};

pub const MALLOW_NINEBARK: ShrubKind = ShrubKind {
    name: "mallow ninebark",
    height_m: [0.8, 1.3, 1.8],
    width: 0.8,
    foot: 0.15,
    lobes: 9,
    lobe_r: 0.45,
    lobe_flat: 0.75,
    stems: 9,
    stem_r: 0.0045,
    spread: 0.35,
    crook: 0.35,
    bark: [0.190, 0.155, 0.125],
    leaf: Leaf::Lobed,
    leaf_m: [0.050, 0.050],
    leaf_up: 0.1,
    lai: 3.5,
    refl: [0.065, 0.095, 0.035],
    trans: [0.086, 0.117, 0.004],
    days: [115.0, 145.0, 250.0, 283.0],
    autumn: [0.26, 0.085, 0.045],
    accent: [0.60, 0.58, 0.48],
    accent_share: 0.15,
    accent_days: [155.0, 185.0],
    clonal: true,
    share: [0.005, 0.02, 0.015, 0.0, 0.02, 0.15],
    elev_m: [1500.0, 1650.0, 2600.0, 2850.0],
    north: 0.9,
};

/// Side of an understory tile (m); a power of two, like the shrub lattice.
pub const TILE_M: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Snowberry = 0,
    Ninebark = 1,
}

/// The canopy the shrubs stand under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Aspen = 0,
    DouglasFir = 1,
    WhiteFir = 2,
    SpruceFir = 3,
    Oak = 4,
    Maple = 5,
    Mahogany = 6,
}
pub const STANDS: [Stand; 7] = [Stand::Aspen, Stand::DouglasFir, Stand::WhiteFir, Stand::SpruceFir, Stand::Oak, Stand::Maple, Stand::Mahogany];

/// Share of the ground plots that hold the species, per 1024, by `Stand` (FIA, 12 counties).
const FREQ: [[u32; 7]; 2] = [[580, 549, 631, 91, 487, 387, 284], [61, 132, 295, 15, 45, 98, 30]];
/// The same against the mean of all slopes, in 1/64: N NE E SE S SW W NW, then under 10% slope.
const ASPECT: [[u32; 9]; 2] = [[64; 9], [208, 86, 6, 7, 3, 14, 23, 118, 0]];
/// In 1/64: slope up to 20, 40, 60%, steeper.
const SLOPE: [[u32; 4]; 2] = [[72, 69, 60, 48], [6, 25, 102, 181]];
/// Plants on an occupied tile, by eighth of the measured cover distribution (3 to 40% cover for
/// snowberry, 5 to 70% for ninebark), and its scale by `Stand` in 1/16.
const COUNT: [[u32; 8]; 2] = [[8, 13, 19, 28, 40, 52, 76, 134], [14, 16, 29, 62, 79, 119, 220, 332]];
const SCALE: [[u32; 7]; 2] = [[21, 15, 16, 15, 17, 15, 10], [23, 14, 15, 5, 16, 14, 16]];

fn kind(s: Species) -> &'static ShrubKind {
    [&SNOWBERRY, &MALLOW_NINEBARK][s as usize]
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

/// How many tiles in 1024 hold the species. `octant`: 0 north, clockwise, 8 under 10% slope;
/// `steep`: 0 to 3, slope up to 20, 40, 60%, steeper. Ninebark's cap is its habitat type (95%).
pub fn frequency(s: Species, stand: Stand, octant: usize, steep: usize) -> u32 {
    let i = s as usize;
    (FREQ[i][stand as usize] * ASPECT[i][octant] * SLOPE[i][steep] / 4096).min(973)
}

/// Plants of the species on a tile: 0 on most.
pub fn count(s: Species, stand: Stand, octant: usize, steep: usize, tile: [i32; 2], seed: u32) -> u32 {
    let h = pcg3d([tile[0] as u32, tile[1] as u32, seed ^ (0x5359_4f52 + s as u32)]);
    if h[0] >> 22 >= frequency(s, stand, octant, steep) {
        return 0;
    }
    let i = s as usize;
    (COUNT[i][(h[1] >> 29) as usize] * SCALE[i][stand as usize]).div_ceil(16)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    /// Metres from the tile's corner.
    pub at: [f32; 2],
    pub height: f32,
    /// Crown radius (m).
    pub radius: f32,
    pub stems: u32,
    pub seed: u32,
}

/// Plant `k` of a tile (`k` under `count`).
pub fn plant(s: Species, tile: [i32; 2], k: u32, seed: u32) -> Plant {
    let a = pcg3d([tile[0] as u32, tile[1] as u32, seed ^ (0x504c_0000 + (s as u32) * 0x1000 + k)]);
    let b = pcg3d(a);
    let q = kind(s);
    // even between the ends that put the 10th and 90th percentile where the table has them
    let reach = (q.height_m[2] - q.height_m[0]) / 0.8;
    let height = q.height_m[1] + reach * (unit(b[0]) - 0.5);
    let radius = 0.5 * q.width * height * (0.8 + 0.4 * unit(b[1]));
    let stems = match s {
        Species::Snowberry => 16 + a[2] % 17,
        Species::Ninebark => 6 + a[2] % 7,
    };
    Plant { at: [unit(a[0]) * TILE_M, unit(a[1]) * TILE_M], height, radius, stems, seed: b[2] }
}

/// Mean crown area of a plant (m2) over the height and width ranges of `plant`.
pub fn mean_crown_area(s: Species) -> f32 {
    let q = kind(s);
    let reach = (q.height_m[2] - q.height_m[0]) / 0.8;
    let h2 = q.height_m[1] * q.height_m[1] + reach * reach / 12.0;
    std::f32::consts::FRAC_PI_4 * q.width * q.width * h2 * (1.0 + 0.4 * 0.4 / 12.0)
}

/// Mean ground cover of the species in a stand: what a far view must show (rule 4).
pub fn mean_cover(s: Species, stand: Stand, octant: usize, steep: usize) -> f32 {
    let i = s as usize;
    let open = 1.0 - mean_crown_area(s) / (TILE_M * TILE_M);
    let present: f32 = COUNT[i].iter().map(|c| 1.0 - open.powi((c * SCALE[i][stand as usize]).div_ceil(16) as i32)).sum::<f32>() / 8.0;
    frequency(s, stand, octant, steep) as f32 / 1024.0 * present
}

/// Stem `k` of a plant as (outward, up) in metres at `t` from 0 (ground) to 1 (tip), and its
/// azimuth. Snowberry twigs arch over until the tip is level or hangs; ninebark stems lean out.
pub fn stem(s: Species, p: &Plant, k: u32, t: f32) -> ([f32; 2], f32) {
    let h = pcg3d([p.seed, k, 0x5354]);
    let (low, span) = match s {
        Species::Snowberry => (0.75, 0.40),
        Species::Ninebark => (0.10, 0.40),
    };
    let bend = low + span * unit(h[0]);
    let out = p.radius * (0.6 + 0.4 * unit(h[1]));
    let up = p.height * (0.7 + 0.3 * unit(h[2]));
    let turn = std::f32::consts::TAU * (k as f32 * 0.618_034 + unit(p.seed)).fract();
    ([out * t, up * t * (1.0 + bend * (1.0 - t))], turn)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Leaf reflectance and the share of the leaves on a plant whose season runs `late` days behind.
pub fn leaf_on(s: Species, day: f32, late: f32) -> ([f32; 3], f32) {
    let (q, d) = (kind(s), day - late);
    let turned = smooth(q.days[2] - 14.0, q.days[2] + 14.0, d);
    let kept = smooth(q.days[0], q.days[1], d) * (1.0 - smooth(q.days[3] - 14.0, q.days[3] + 14.0, d));
    (std::array::from_fn(|c| q.refl[c] + (q.autumn[c] - q.refl[c]) * turned), kept)
}

/// Days a plant runs behind the mean, -7 to 7.
pub fn lateness(p: &Plant) -> f32 {
    14.0 * unit(pcg3d([p.seed, 0x4c41, 0])[0]) - 7.0
}

/// Mean of `leaf_on` over plants: leaf colour weighted by leaves, and leaves kept.
pub fn mean_leaf(s: Species, day: f32) -> ([f32; 3], f32) {
    let (mut c, mut kept) = ([0.0; 3], 0.0);
    for i in 0..16 {
        let (r, k) = leaf_on(s, day, 14.0 * (i as f32 + 0.5) / 16.0 - 7.0);
        (0..3).for_each(|j| c[j] += r[j] * k / 16.0);
        kept += k / 16.0;
    }
    (if kept > 0.0 { c.map(|x| x / kept) } else { c }, kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Species::*;

    const BOTH: [Species; 2] = [Snowberry, Ninebark];

    fn near(a: f32, b: f32, share: f32) -> bool {
        (a - b).abs() <= share * b.abs()
    }

    /// Mean frequency (per 1024 to a share) and mean cover (%) measured by FIA per stand.
    const FIA: [[(f32, f32); 7]; 2] = [
        [(0.566, 10.84), (0.536, 7.46), (0.616, 9.53), (0.089, 1.30), (0.476, 7.71), (0.378, 5.44), (0.277, 2.66)],
        [(0.060, 2.31), (0.129, 3.18), (0.288, 7.77), (0.015, 0.13), (0.044, 1.24), (0.096, 2.37), (0.029, 1.35)],
    ];

    #[test]
    fn heights_and_widths_are_the_tables() {
        for (s, lo, hi) in [(Snowberry, 0.3, 1.5), (Ninebark, 0.6, 2.1)] {
            let q = kind(s);
            let mut h: Vec<f32> = (0..20_000).map(|i| plant(s, [i, 3 * i], 0, 7).height).collect();
            h.sort_by(f32::total_cmp);
            assert!(h[0] >= lo - 0.01 && *h.last().unwrap() <= hi, "{s:?} {} {}", h[0], h.last().unwrap());
            for (p, want) in [(2_000, q.height_m[0]), (18_000, q.height_m[2])] {
                assert!(near(h[p], want, 0.03), "{s:?} percentile {} for {want}", h[p]);
            }
            assert!(near(h.iter().sum::<f32>() / 20_000.0, q.height_m[1], 0.01));
            // FIA: share of plots whose species layer lies under 0.61 m: 29% and 10%
            let low = h.iter().filter(|x| **x < 0.61).count() as f32 / 20_000.0;
            assert!((low - [0.29, 0.10][s as usize]).abs() < 0.11, "{s:?} {low}");
            let w: f32 = (0..20_000).map(|i| plant(s, [i, 5], 1, 7)).map(|p| 2.0 * p.radius / p.height).sum::<f32>() / 20_000.0;
            assert!(near(w, q.width, 0.01), "{w}");
        }
    }

    #[test]
    fn frequency_and_cover_are_fias() {
        for s in BOTH {
            for st in STANDS {
                let (f, c) = FIA[s as usize][st as usize];
                let base = FREQ[s as usize][st as usize] as f32 / 1024.0;
                assert!((base - f).abs() < 0.001, "{s:?} {st:?} {base} {f}");
                let cover = mean_cover(s, st, 0, 0) / frequency(s, st, 0, 0) as f32 * 1024.0 * base * 100.0;
                // spruce-fir and mahogany ninebark: 12 and 5 plots
                let slack = if s == Ninebark && matches!(st, Stand::SpruceFir | Stand::Mahogany) { 0.45 } else { 0.10 };
                assert!(near(cover, c, slack), "{s:?} {st:?} cover {cover} for {c}");
            }
        }
    }

    #[test]
    fn slopes_and_aspects_average_to_the_mean() {
        // plots per class (N NE E SE S SW W NW flat; slope classes) of the FIA sample
        let na = [395, 450, 305, 240, 288, 242, 353, 309, 116];
        let ns = [699, 830, 808, 361];
        for i in 0..2 {
            let a = na.iter().zip(ASPECT[i]).map(|(n, f)| n * f).sum::<u32>() as f32 / (64 * 2698) as f32;
            let b = ns.iter().zip(SLOPE[i]).map(|(n, f)| n * f).sum::<u32>() as f32 / (64 * 2698) as f32;
            assert!(near(a, 1.0, 0.03) && near(b, 1.0, 0.03), "{a} {b}");
        }
        let f = |o, st| frequency(Ninebark, Stand::DouglasFir, o, st);
        assert!(f(0, 2) > 20 * f(4, 2) && f(0, 3) > f(0, 1) && f(8, 0) == 0);
    }

    /// Crowns laid out on whole tiles, sampled on a grid: the near cover is the far cover.
    #[test]
    fn near_cover_is_the_far_cover() {
        for (s, st, o, steep) in [(Snowberry, Stand::Aspen, 2, 1), (Ninebark, Stand::DouglasFir, 0, 2), (Ninebark, Stand::WhiteFir, 1, 2)] {
            let (mut hit, mut n, mut used) = (0u32, 0u32, 0u32);
            for i in 0..12_000 {
                let tile = [i % 109, i / 109 - 40];
                let c = count(s, st, o, steep, tile, 11);
                used += (c > 0) as u32;
                let ps: Vec<Plant> = (0..c).map(|k| plant(s, tile, k, 11)).collect();
                for g in 0..16 {
                    let q = [(g % 4) as f32 * 4.0 + 2.0, (g / 4) as f32 * 4.0 + 2.0];
                    // wrapped, so that a tile stands for a wide stand
                    let d = |a: f32, b: f32| (a - b).abs().min(TILE_M - (a - b).abs());
                    hit += ps.iter().any(|p| d(p.at[0], q[0]).powi(2) + d(p.at[1], q[1]).powi(2) < p.radius * p.radius) as u32;
                    n += 1;
                }
            }
            let (cover, far) = (hit as f32 / n as f32, mean_cover(s, st, o, steep));
            assert!(near(cover, far, 0.03), "{s:?} {st:?} near {cover} far {far}");
            assert!(near(used as f32 / 12_000.0, frequency(s, st, o, steep) as f32 / 1024.0, 0.03));
        }
    }

    #[test]
    fn stems_arch_or_lean() {
        for (s, count, tip_deg, base_deg) in [(Snowberry, 16..=32, 45.0..115.0, 5.0..40.0), (Ninebark, 6..=12, 8.0..60.0, 5.0..40.0)] {
            let (mut n, mut tips) = (0u32, 0.0);
            for i in 0..1_500 {
                let p = plant(s, [i, -i], 2, 3);
                assert!(count.contains(&p.stems));
                for k in 0..p.stems {
                    let at = |t| stem(s, &p, k, t).0;
                    let angle = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).atan2(b[1] - a[1]).to_degrees();
                    let (base, tip) = (angle(at(0.0), at(0.001)), angle(at(0.999), at(1.0)));
                    assert!(tip_deg.contains(&tip) && base_deg.contains(&base), "{s:?} base {base} tip {tip}");
                    assert!((0..=20).all(|j| at(j as f32 / 20.0)[1] <= 1.02 * p.height) && at(1.0)[0] <= p.radius);
                    n += 1;
                    tips += tip;
                }
            }
            let (stems, tip) = (n as f32 / 1_500.0, tips / n as f32);
            assert!(near(stems, kind(s).stems as f32, 0.03), "{stems}");
            assert!(if s == Snowberry { tip > 75.0 } else { tip < 45.0 }, "{s:?} mean tip {tip}");
        }
    }

    #[test]
    fn seasons_near_and_far() {
        for s in BOTH {
            let q = kind(s);
            for day in [130.0, 200.0, 245.0, 255.0, 265.0, 275.0] {
                let (mut c, mut kept) = ([0.0f32; 3], 0.0);
                for i in 0..4_000 {
                    let (r, k) = leaf_on(s, day, lateness(&plant(s, [i, 9], 0, 5)));
                    (0..3).for_each(|j| c[j] += r[j] * k);
                    kept += k;
                }
                let (far, fk) = mean_leaf(s, day);
                assert!((0..3).all(|j| near(c[j] / kept, far[j], 0.03)) && (kept / 4_000.0 - fk).abs() < 0.02, "{s:?} {day}");
            }
            let (c, kept) = mean_leaf(s, 200.0);
            assert!((0..3).all(|j| near(c[j], q.refl[j], 1e-4)) && near(kept, 1.0, 1e-4));
            assert_eq!(mean_leaf(s, 20.0).1, 0.0);
        }
        // ninebark turns red, snowberry yellow
        let (r, y) = (mean_leaf(Ninebark, 270.0).0, mean_leaf(Snowberry, 270.0).0);
        assert!(r[1] / r[0] < 0.5 && y[1] / y[0] > 0.7);
    }

    #[test]
    fn the_same_address_gives_the_same_plant() {
        for s in BOTH {
            let all = |seed| (0..1_000).map(|i| (count(s, Stand::WhiteFir, 0, 2, [i, -7], seed), plant(s, [i, -7], 4, seed))).collect::<Vec<_>>();
            assert_eq!(all(1), all(1));
            assert_ne!(all(1), all(2));
        }
    }

    #[test]
    fn constants_stay_in_the_measured_ranges() {
        let (a, b) = (&SNOWBERRY, &MALLOW_NINEBARK);
        assert!((0.01..=0.035).contains(&a.leaf_m[0]) && (0.005..=0.025).contains(&a.leaf_m[1]));
        assert!((0.02..=0.07).contains(&b.leaf_m[0]) && (0.025..=0.07).contains(&b.leaf_m[1]));
        for q in [a, b] {
            assert!(q.days.is_sorted() && q.elev_m.is_sorted() && q.share.iter().all(|x| (0.0..=1.0).contains(x)));
            assert!((1.2..=1.6).contains(&(q.refl[1] / q.refl[0])) && (0.4..=0.7).contains(&(q.refl[2] / q.refl[0])), "green out of the measured range");
        }
    }
}
