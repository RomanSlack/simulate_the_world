//! Western chokecherry, Prunus virginiana (PRVI): the numbers of its `Species` entry, and
//! what the entry cannot carry: the root-sprout thicket (clone outline and stem set), the
//! flower racemes, the fruit, the autumn mix and the bark by stem size.
//!
//! Every value and its source: `docs/research/species/chokecherry.md`. Values marked
//! "estimate" there are marked so here. Only `std`, so this file tests on its own:
//! `rustc --edition 2024 --test chokecherry.rs`.
//!
//! What exists, how many and which kind come from integer hashes and integer millimetres
//! (hard rule 3). Sizes, angles and colours are floats.

// ---- Entry of `SPECIES` (wiring lines in the table file) ----

/// Height in draws and along creeks (m): USU 6 to 25 ft, capped at 20 ft; NRCS mean 12 ft.
pub const HEIGHT_M: (f32, f32) = (1.8, 5.5);
/// NRCS: average 12 ft high, 13.5 ft wide.
pub const CROWN_W_OVER_H: f32 = 1.125;
pub const STEMS: (u32, u32) = (6, 12); // estimate
/// Stems rise apart from each other out of the ground, not from one collar.
pub const STEM_SPREAD: f32 = 0.55; // estimate
/// All stems together, over height: one stem is about 1/83 of its height thick (estimate;
/// 1/49 is measured for single trunks).
pub const DBH_OVER_H: f32 = 0.036;
/// Leaf 2 to 4 in long, 1 to 2 3/8 in wide.
pub const BLADE_M: f32 = 0.076;
pub const BLADE_W: f32 = 0.56;
/// Elliptic to obovate: widest just above the middle (estimate).
pub const BLADE_AT: f32 = 0.56;
/// Measured cherry leaf (measured-optics.md, `leaf_chokecherry`).
pub const LEAF_R: [f32; 3] = [0.0658, 0.0929, 0.0388];
pub const LEAF_T: [f32; 3] = [0.0748, 0.1064, 0.0043];
/// Cuticle gloss that the leaf shader adds itself (species.rs).
pub const GLOSS: f32 = 0.02;
pub const LEAF_REFL: [f32; 3] = [LEAF_R[0] - GLOSS, LEAF_R[1] - GLOSS, LEAF_R[2] - GLOSS];
/// Paler lower side (estimate).
pub const LEAF_UNDER: [f32; 3] = [0.115, 0.150, 0.090];
/// Red-brown stems up to a few centimetres thick (hue from the floras, level an estimate).
pub const BARK_YOUNG: [f32; 3] = [0.110, 0.068, 0.052];
/// Grey to black old stems: the level of measured dark barks (`bark_oak`, `bark_pine`).
pub const BARK_OLD: [f32; 3] = [0.100, 0.086, 0.070];

// ---- Hashing ----

/// Integer address of a clone: planet-fixed cell and index.
pub type Address = [u32; 4];

fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Hash of an address, a seed and a stream.
pub fn hash(a: Address, seed: u32, stream: u32) -> u32 {
    a.iter().fold(mix(seed ^ stream.wrapping_mul(0x9e37_79b9)), |h, &w| mix(h ^ w).wrapping_add(0x9e37_79b9))
}

/// Integer in `lo..=hi`.
fn pick(h: u32, lo: i64, hi: i64) -> i64 {
    lo + ((h as u64 * (hi - lo + 1) as u64) >> 32) as i64
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

// ---- Thicket ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// Under aspen, oak and conifers.
    Understorey,
    /// Open draws, creek banks and the foot of slopes.
    Draw,
}

/// Height classes (mm) with their share (per mille). Understorey: chokecherry cover by
/// vegetation layer on 688 Utah FIA subplots (0 to 2, 2.1 to 6, 6.1 to 16, over 16 ft).
/// The upper classes end where Utah plants do, not at the class limit.
const UNDERSTOREY: [(i64, i64, u32); 4] = [(350, 610, 32), (640, 1830, 635), (1860, 4000, 330), (4900, 6000, 3)];
/// Draws: around the NRCS average of 12 ft (3.66 m) (shares are an estimate).
const DRAW: [(i64, i64, u32); 3] = [(1830, 3000, 280), (3000, 4300, 500), (4300, 6100, 220)];

/// Top height of a clone (mm).
pub fn height_mm(a: Address, seed: u32, site: Site) -> i64 {
    let table: &[(i64, i64, u32)] = if site == Site::Draw { &DRAW } else { &UNDERSTOREY };
    let mut left = hash(a, seed, 1) % 1000;
    for &(lo, hi, share) in table {
        if left < share {
            return pick(hash(a, seed, 2), lo, hi);
        }
        left -= share;
    }
    unreachable!("shares sum to 1000")
}

/// One wave of root sprouts: a disc (mm, in the plane east and north of the clone's origin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disc {
    pub e: i64,
    pub n: i64,
    pub r: i64,
}

/// Longest reach of the rhizomes: 35 ft (mm).
pub const REACH_MM: i64 = 10_668;
/// Stem lattice pitch (mm) and kept share (per mille): about 2.5 stems per m^2 (estimate).
pub const PITCH_MM: i64 = 560;
pub const KEEP: u32 = 800;
/// Leaves reach this far past the outermost stems (mm, estimate).
pub const OVERHANG_MM: i64 = 450;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Foot of the stem (m, east and north of the clone's origin).
    pub foot: [f32; 2],
    pub height_m: f32,
    /// Diameter near the ground (m).
    pub base_m: f32,
    /// Lean (tangent of the angle from vertical), outward from the clone.
    pub lean: [f32; 2],
}

/// Clone outline: a parent disc and up to four younger ones around it, each overlapping it.
pub fn outline(a: Address, seed: u32) -> Vec<Disc> {
    // Unit vectors x 1024 at 22.5 degrees, so that no sine decides a stem.
    const DIR: [(i64, i64); 16] = [
        (1024, 0), (946, 392), (724, 724), (392, 946), (0, 1024), (-392, 946), (-724, 724), (-946, 392),
        (-1024, 0), (-946, -392), (-724, -724), (-392, -946), (0, -1024), (392, -946), (724, -724), (946, -392),
    ];
    let r = pick(hash(a, seed, 3), 1100, 2600);
    let mut discs = vec![Disc { e: 0, n: 0, r }];
    let waves = pick(hash(a, seed, 4), 0, 4);
    let first = hash(a, seed, 5) % 16;
    for k in 0..waves as u32 {
        let s = pick(hash(a, seed, 10 + k), 600, 1500);
        // The young disc's centre lies at 0.8 to 1.2 of the parent's edge.
        let d = r * pick(hash(a, seed, 20 + k), 800, 1200) / 1000;
        let (x, y) = DIR[((first + k * 5 + hash(a, seed, 30 + k) % 3) % 16) as usize];
        discs.push(Disc { e: d * x / 1024, n: d * y / 1024, r: s });
    }
    discs
}

/// How deep a point lies in the clone: 0 at the edge, 1000 at a disc's centre, `None` outside.
/// Squared distance, integers only.
pub fn depth(discs: &[Disc], e: i64, n: i64, grow: i64) -> Option<i64> {
    discs
        .iter()
        .filter_map(|d| {
            let (r2, q) = ((d.r + grow).pow(2), (e - d.e).pow(2) + (n - d.n).pow(2));
            (q < r2).then(|| (1000 * (r2 - q) / r2) * d.r.min(discs[0].r) / discs[0].r)
        })
        .max()
}

/// The stems of a clone. A jittered lattice keeps sprouts apart; the oldest and tallest
/// stand in the middle and lean little, the outer ones are young, short and lean out.
pub fn stems(a: Address, seed: u32, site: Site) -> Vec<Stem> {
    let discs = outline(a, seed);
    let top = height_mm(a, seed, site) as f32 * 0.001;
    let half = discs.iter().map(|d| d.e.abs().max(d.n.abs()) + d.r).max().unwrap() / PITCH_MM + 1;
    let mut out = Vec::new();
    for j in -half..=half {
        for i in -half..=half {
            let cell = [a[0] ^ mix((i + 4096) as u32), a[1] ^ mix((j + 8192) as u32), a[2], a[3]];
            if hash(cell, seed, 40) % 1000 >= KEEP {
                continue;
            }
            // Jitter over the middle 70% of the cell.
            let e = i * PITCH_MM + pick(hash(cell, seed, 41), -196, 196);
            let n = j * PITCH_MM + pick(hash(cell, seed, 42), -196, 196);
            let Some(deep) = depth(&discs, e, n, 0) else { continue };
            let deep = deep as f32 * 0.001;
            let height_m = top * (0.42 + 0.58 * deep.sqrt()) * (0.80 + 0.20 * unit(hash(cell, seed, 43)));
            // Height over base diameter: 49 for single trunks (measured), to 110 for crowded
            // sprouts (estimate).
            let base_m = height_m / (62.0 + 48.0 * unit(hash(cell, seed, 44)));
            let (fe, fnn) = (e as f32 * 0.001, n as f32 * 0.001);
            let out_len = (fe * fe + fnn * fnn).sqrt().max(0.05);
            let tan = 0.04 + 0.36 * (1.0 - deep) * unit(hash(cell, seed, 45));
            out.push(Stem { foot: [fe, fnn], height_m, base_m, lean: [fe / out_len * tan, fnn / out_len * tan] });
        }
    }
    out
}

/// Ground covered by a clone's leaves (m^2): its outline with the overhang, on a 100 mm grid.
pub fn crown_area_m2(discs: &[Disc]) -> f32 {
    let half = discs.iter().map(|d| d.e.abs().max(d.n.abs()) + d.r + OVERHANG_MM).max().unwrap() / 100 + 1;
    let n = (-half..=half).flat_map(|j| (-half..=half).map(move |i| (i, j))).filter(|&(i, j)| depth(discs, i * 100, j * 100, OVERHANG_MM).is_some()).count();
    n as f32 * 0.01
}

/// Mean of [`crown_area_m2`] over clones, for far views and for placement density.
pub const MEAN_CROWN_AREA_M2: f32 = 22.84;

// ---- Flowers and fruit ----

/// Day of year of full flower at an elevation: day 130 near 1,500 m (median of 167 Utah
/// photo records), 2.44 days later per 100 m (248 Utah specimens).
pub fn flower_peak_doy(elevation_m: f32) -> f32 {
    130.0 + 0.0244 * (elevation_m - 1500.0)
}

/// Share of the racemes in flower: one clone flowers for about two weeks.
pub fn in_flower(doy: f32, elevation_m: f32) -> f32 {
    let t = (doy - flower_peak_doy(elevation_m)) / 9.0;
    (1.0 - t * t).max(0.0)
}

/// Racemes per m^2 of crown (estimate from Utah photographs of clones in flower).
pub const RACEMES_PER_M2: f32 = 30.0;
/// Petals with yellow anthers, seen as one cream white (estimate).
pub const FLOWER_REFL: [f32; 3] = [0.62, 0.59, 0.44];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raceme {
    pub length_m: f32,
    pub width_m: f32,
    /// Flowers along the axis, 20 to 50.
    pub flowers: u32,
    pub flower_m: f32,
    /// Angle of the axis from straight up (deg): spreading to hanging.
    pub angle_deg: f32,
    /// Fruits that ripen on it.
    pub fruits: u32,
}

/// Raceme `a` (clone, shoot, ...): it ends a leafy shoot of this year.
pub fn raceme(a: Address, seed: u32) -> Raceme {
    let flowers = pick(hash(a, seed, 50), 20, 50) as u32;
    // Longer axes carry more flowers: 5 to 12 cm.
    let length_m = 0.050 + 0.055 * (flowers - 20) as f32 / 30.0 + 0.015 * unit(hash(a, seed, 51));
    Raceme {
        length_m,
        width_m: 0.019 + 0.006 * unit(hash(a, seed, 52)),
        flowers,
        flower_m: 0.0085 + 0.0035 * unit(hash(a, seed, 53)),
        angle_deg: 70.0 + 90.0 * unit(hash(a, seed, 54)),
        fruits: pick(hash(a, seed, 55), 4, (flowers / 2) as i64) as u32,
    }
}

/// Fruit diameter, 1/4 to 3/8 in (m).
pub const FRUIT_M: (f32, f32) = (0.0064, 0.0095);

/// Fruit colour by ripeness: 0 green, 0.5 dark red, 1 near black (estimates).
pub fn fruit_refl(ripe: f32) -> [f32; 3] {
    const GREEN: [f32; 3] = [0.10, 0.15, 0.04];
    const RED: [f32; 3] = [0.150, 0.014, 0.014];
    const BLACK: [f32; 3] = [0.020, 0.008, 0.010];
    if ripe < 0.5 { lerp3(GREEN, RED, ripe.max(0.0) * 2.0) } else { lerp3(RED, BLACK, (ripe.min(1.0) - 0.5) * 2.0) }
}

// ---- Leaves ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Autumn {
    Yellow,
    Orange,
    Red,
}

/// Autumn colour of a clone (per mille): 7, 6 and 5 of 18 turned wild Utah plants.
pub const AUTUMN_SHARE: [u32; 3] = [389, 333, 278];
/// Gold as in `season.slang` (from measured aspen); orange and red are estimates.
pub const AUTUMN_REFL: [[f32; 3]; 3] = [[0.47, 0.310, 0.025], [0.44, 0.165, 0.030], [0.28, 0.060, 0.045]];

pub fn autumn(a: Address, seed: u32) -> Autumn {
    match hash(a, seed, 60) % 1000 {
        x if x < AUTUMN_SHARE[0] => Autumn::Yellow,
        x if x < AUTUMN_SHARE[0] + AUTUMN_SHARE[1] => Autumn::Orange,
        _ => Autumn::Red,
    }
}

/// Reflectance (upper side) of leaf `leaf` of a clone; `turned` 0 green to 1 full colour.
pub fn leaf_refl(a: Address, leaf: u32, seed: u32, turned: f32) -> [f32; 3] {
    let full = AUTUMN_REFL[autumn(a, seed) as usize];
    let tone = 0.85 + 0.30 * unit(hash([a[0], a[1], a[2] ^ mix(leaf), a[3]], seed, 61));
    lerp3(LEAF_R, full, turned).map(|c| c * tone)
}

/// Mean leaf reflectance over clones, for far views.
pub fn mean_leaf_refl(turned: f32) -> [f32; 3] {
    let full = [0, 1, 2].map(|c| (0..3).map(|k| AUTUMN_REFL[k][c] * AUTUMN_SHARE[k] as f32 * 0.001).sum());
    lerp3(LEAF_R, full, turned)
}

// ---- Bark ----

/// Bark albedo by stem radius: red-brown sprouts, grey to black old wood (radii: estimate).
pub fn bark_refl(radius_m: f32) -> [f32; 3] {
    lerp3(BARK_YOUNG, BARK_OLD, ((radius_m - 0.015) / 0.030).clamp(0.0, 1.0))
}

/// Pale lenticel on the bark at (around, along) in mm: cover 0 to 1. Short raised dots in
/// rows, not the long bands of other cherries (sizes: estimate).
pub fn lenticel(around_mm: f32, along_mm: f32, seed: u32) -> f32 {
    let (cu, cv) = ((around_mm / 8.0).floor(), (along_mm / 7.0).floor());
    let cell = [cu as i32 as u32, cv as i32 as u32, 0, 0];
    if hash(cell, seed, 70) % 1000 >= 550 {
        return 0.0;
    }
    let half_w = 1.0 + 1.0 * unit(hash(cell, seed, 71));
    let u = around_mm - (cu + 0.5) * 8.0 - 3.0 * (unit(hash(cell, seed, 72)) - 0.5);
    let v = along_mm - (cv + 0.5) * 7.0 - 1.5 * (unit(hash(cell, seed, 73)) - 0.5);
    if (u / half_w).powi(2) + (v / 0.6).powi(2) < 1.0 { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 4000;

    fn at(i: u32) -> Address {
        [i, i.wrapping_mul(2_654_435_761), 21, 7]
    }

    fn near(a: f32, b: f32, share: f32, what: &str) {
        assert!((a - b).abs() <= share * b.abs(), "{what}: {a} against {b}");
    }

    /// Cover-weighted height layers on Utah FIA subplots (%): 3.2, 63.5, 33.0, 0.3.
    #[test]
    fn understorey_heights_follow_the_fia_layers() {
        let mut n = [0u32; 4];
        for i in 0..N {
            let h = height_mm(at(i), 1, Site::Understorey) as f32 / 304.8;
            n[if h <= 2.05 { 0 } else if h <= 6.05 { 1 } else if h <= 16.05 { 2 } else { 3 }] += 1;
        }
        for (got, want) in n.iter().zip([3.2, 63.5, 33.0, 0.3]) {
            let got = *got as f32 * 100.0 / N as f32;
            assert!((got - want).abs() < 2.0, "{got}% against {want}%");
        }
    }

    #[test]
    fn draw_heights_average_twelve_feet() {
        let h: Vec<f32> = (0..N).map(|i| height_mm(at(i), 1, Site::Draw) as f32 * 0.001).collect();
        assert!(h.iter().all(|&h| (1.8..=6.2).contains(&h)));
        near(h.iter().sum::<f32>() / N as f32, 3.66, 0.03, "mean height");
        near(0.5 * (HEIGHT_M.0 + HEIGHT_M.1), 3.66, 0.03, "entry's mean height");
    }

    #[test]
    fn clones_stay_within_the_reach_of_their_rhizomes() {
        for i in 0..N {
            for d in outline(at(i), 1) {
                assert!(((d.e * d.e + d.n * d.n) as f64).sqrt() + d.r as f64 <= REACH_MM as f64);
            }
        }
    }

    #[test]
    fn stems_are_slender_apart_and_highest_inside() {
        let (mut stems_n, mut area) = (0usize, 0.0f32);
        let (mut inner, mut outer) = ((0.0f32, 0u32), (0.0f32, 0u32));
        for i in 0..1200 {
            let a = at(i);
            let discs = outline(a, 1);
            let s = stems(a, 1, Site::Draw);
            let top = height_mm(a, 1, Site::Draw) as f32 * 0.001;
            assert!(s.len() >= 5, "clone {i} has {} stems", s.len());
            for (k, p) in s.iter().enumerate() {
                assert!(p.height_m <= top && p.height_m > 0.3 * top);
                let slender = p.height_m / p.base_m;
                assert!((49.0..=110.5).contains(&slender), "height over diameter {slender}");
                let lean = p.lean[0].hypot(p.lean[1]).atan().to_degrees();
                assert!((0.0..=22.0).contains(&lean), "lean {lean}");
                for q in &s[..k] {
                    assert!((p.foot[0] - q.foot[0]).hypot(p.foot[1] - q.foot[1]) > 0.15);
                }
                let deep = depth(&discs, (p.foot[0] * 1000.0) as i64, (p.foot[1] * 1000.0) as i64, 1).unwrap_or(0);
                let side = if deep > 500 { &mut inner } else { &mut outer };
                *side = (side.0 + p.height_m / top, side.1 + 1);
            }
            stems_n += s.len();
            area += bare_area(&discs);
        }
        let density = stems_n as f32 / area;
        near(density, KEEP as f32 * 1e-3 / (PITCH_MM as f32 * 1e-3).powi(2), 0.03, "stems per m^2");
        assert!(inner.0 / inner.1 as f32 > 1.2 * outer.0 / outer.1 as f32);
    }

    /// Outline without the overhang (m^2).
    fn bare_area(discs: &[Disc]) -> f32 {
        let half = discs.iter().map(|d| d.e.abs().max(d.n.abs()) + d.r).max().unwrap() / 50 + 1;
        (-half..=half).flat_map(|j| (-half..=half).map(move |i| (i, j))).filter(|&(i, j)| depth(discs, i * 50, j * 50, 0).is_some()).count() as f32 * 0.0025
    }

    #[test]
    fn far_area_and_colour_are_the_near_means() {
        let area = (0..N).map(|i| crown_area_m2(&outline(at(i), 1))).sum::<f32>() / N as f32;
        near(MEAN_CROWN_AREA_M2, area, 0.03, "crown area");
        for turned in [0.0, 0.5, 1.0] {
            let mut sum = [0.0f32; 3];
            for i in 0..5 * N {
                let c = leaf_refl(at(i / 4), i, 1, turned);
                for k in 0..3 {
                    sum[k] += c[k] / (5 * N) as f32;
                }
            }
            for (k, far) in mean_leaf_refl(turned).into_iter().enumerate() {
                near(sum[k], far, 0.03, "leaf colour");
            }
        }
    }

    #[test]
    fn racemes_match_the_floras() {
        let r: Vec<Raceme> = (0..N).map(|i| raceme(at(i), 1)).collect();
        assert!(r.iter().all(|r| (0.05..=0.12).contains(&r.length_m) && (20..=50).contains(&r.flowers)));
        assert!(r.iter().all(|r| (0.019..=0.0254).contains(&r.width_m) && (0.0064..=0.0127).contains(&r.flower_m)));
        assert!(r.iter().all(|r| r.fruits >= 4 && r.fruits < r.flowers));
        near(r.iter().map(|r| r.length_m).sum::<f32>() / N as f32, 0.085, 0.05, "mean raceme");
    }

    /// Utah photo records: middle half of the flowering dates is day 116 to 151, over valley
    /// and mountain sites.
    #[test]
    fn flowering_moves_uphill_from_may_to_june() {
        assert!((116.0..=151.0).contains(&flower_peak_doy(1500.0)));
        assert!((150.0..=165.0).contains(&flower_peak_doy(2500.0)));
        assert_eq!(in_flower(200.0, 2000.0), 0.0);
        assert_eq!(in_flower(flower_peak_doy(2000.0), 2000.0), 1.0);
    }

    #[test]
    fn autumn_shares_and_leaf_energy() {
        let mut n = [0u32; 3];
        (0..N).for_each(|i| n[autumn(at(i), 1) as usize] += 1);
        for (got, want) in n.iter().zip(AUTUMN_SHARE) {
            assert!((*got as f32 * 1000.0 / N as f32 - want as f32).abs() < 25.0);
        }
        let g = LEAF_R[1] / LEAF_R[0];
        assert!((1.2..=1.6).contains(&g), "green over red {g}");
        assert!((0..3).all(|c| LEAF_REFL[c] > 0.0 && LEAF_R[c] + LEAF_T[c] < 1.0 && LEAF_UNDER[c] > LEAF_R[c]));
    }

    #[test]
    fn bark_is_red_brown_when_young_and_lenticels_are_dots() {
        let red = |c: [f32; 3]| c[0] / c[1];
        assert!(red(bark_refl(0.01)) > 1.4 && red(bark_refl(0.06)) < 1.25);
        let hit = (0..400_000u32).filter(|i| lenticel((i % 800) as f32 * 0.25, (i / 800) as f32 * 0.25, 5) > 0.0).count();
        let cover = hit as f32 / 400_000.0;
        assert!((0.02..=0.06).contains(&cover), "lenticel cover {cover}");
    }

    #[test]
    fn the_same_address_gives_the_same_clone() {
        for i in 0..200 {
            assert_eq!(stems(at(i), 9, Site::Draw), stems(at(i), 9, Site::Draw));
            assert_eq!(raceme(at(i), 9), raceme(at(i), 9));
        }
        assert_ne!(stems(at(1), 9, Site::Draw), stems(at(1), 10, Site::Draw));
        // Pinned: a change of the hash or the tables moves every thicket.
        assert_eq!((height_mm(at(3), 1, Site::Draw), outline(at(3), 1).len(), stems(at(3), 1, Site::Draw).len()), (3846, 1, 36));
    }
}
