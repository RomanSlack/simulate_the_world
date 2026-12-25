//! The conifers people plant in the Salt Lake Valley, blue spruce (*Picea pungens*, PIPU) and
//! Austrian pine (*Pinus nigra*, PINI), and the wild blue spruce of Utah's stream banks.
//! Numbers and sources: `docs/research/species/yard-conifers.md`.
//!
//! The default world has no towns (ADR 0004): only [`wild`] and [`Place::Wild`] belong in it.
//! [`town_pick`] and [`Place::Planted`] wait for an owner's decision.
//!
//! What exists comes from integer hashes of (address, seed); heights and lengths are continuous.
//! Test: `rustc --edition 2024 -O --test yard_conifers.rs`.

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

pub const BLUE_SPRUCE: ConiferKind = ConiferKind {
    name: "blue spruce",
    symbol: "PIPU",
    // Wild trees; planted ones are in `HEIGHTS`.
    height_m: (7.9, 15.2, 27.1),
    belt_m: (1_830.0, 1_980.0, 2_560.0, 2_900.0),
    // Planted trees. Wild ones: `WILD_WIDTH`.
    width: (0.53, 0.66),
    // Between the young and the old crown of `profile`.
    profile: (0.28, 0.75),
    tip_slope: 0.45,
    base: [0.26, 0.10, 0.06, 0.03],
    whorl_m: 0.35,
    per_whorl: (5, 7),
    angle_top: 50.0,
    angle_base: -5.0,
    missing: (0.10, 0.03),
    stubs: 0.4,
    dbh_over_h: 0.0183,
    stems: (1, 1),
    // Stiff boughs in level tiers.
    sag: 0.25,
    lift: 0.45,
    spacing: 0.048,
    // "Not pendent": no curtains, unlike the Engelmann spruce.
    hang: 0.0,
    live_m: 1.6,
    needle_m: 0.024,
    needle_w_m: 0.0016,
    needles_per_m: 1_900.0,
    needle_deg: 60.0,
    comb: 0.15,
    round: 1.0,
    needle_refl: SAMPLE,
    // Wax and stomata on all four faces.
    needle_under: SAMPLE,
    needle_trans: [0.022, 0.031, 0.001],
    bark: [0.150, 0.125, 0.105],
    bark_inner: [0.19, 0.13, 0.10],
    twig: [0.26, 0.17, 0.08],
    cone: [0.36, 0.26, 0.15],
    furrow_m: 0.010,
    cone_m: 0.080,
    cone_up: 0.0,
};

pub const AUSTRIAN_PINE: ConiferKind = ConiferKind {
    name: "Austrian pine",
    symbol: "PINI",
    height_m: (5.3, 12.0, 17.6),
    // Not wild in North America.
    belt_m: (0.0, 0.0, 0.0, 0.0),
    width: (0.29, 1.0),
    profile: (0.20, 0.70),
    tip_slope: 0.9,
    base: [0.35, 0.22, 0.12, 0.06],
    whorl_m: 0.35,
    per_whorl: (4, 6),
    angle_top: 50.0,
    angle_base: 5.0,
    missing: (0.18, 0.06),
    stubs: 0.3,
    dbh_over_h: 0.024,
    stems: (1, 1),
    sag: 0.20,
    lift: 0.60,
    spacing: 0.10,
    hang: 0.0,
    live_m: 0.9,
    needle_m: 0.105,
    needle_w_m: 0.0015,
    needles_per_m: 600.0,
    needle_deg: 45.0,
    comb: 0.05,
    round: 0.5,
    needle_refl: [0.070, 0.092, 0.034],
    needle_under: [0.070, 0.092, 0.034],
    needle_trans: [0.032, 0.042, 0.010],
    bark: [0.130, 0.115, 0.100],
    bark_inner: [0.22, 0.17, 0.13],
    twig: [0.20, 0.14, 0.08],
    cone: [0.30, 0.21, 0.12],
    furrow_m: 0.020,
    cone_m: 0.065,
    cone_up: 0.5,
};

/// Blue spruce needles, the one measured sample, and the genus' green (measured-optics.md).
const SAMPLE: [f32; 3] = [0.078, 0.103, 0.083];
const GREEN: [f32; 3] = [0.069, 0.091, 0.036];

/// Width law of wild blue spruces: narrow columns in a photograph from Bryce Canyon, about as the
/// measured Engelmann spruces.
const WILD_WIDTH: (f32, f32) = (0.39, 0.55);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    BlueSpruce,
    AustrianPine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A stream bank of the mountains; blue spruce only.
    Wild,
    /// A yard, park or street.
    Planted,
}

/// Integer hash of an address, a seed and the number of the draw.
fn hash(a: [u32; 3], seed: u32, k: u32) -> u32 {
    let mut x = seed ^ k.wrapping_mul(0x9E37_79B9);
    for v in a {
        x = (x ^ v).wrapping_mul(0x7FEB_352D);
        x = (x ^ (x >> 15)).wrapping_mul(0x846C_A68B);
        x ^= x >> 16;
    }
    x
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn kind_of(s: Species) -> &'static ConiferKind {
    match s {
        Species::BlueSpruce => &BLUE_SPRUCE,
        Species::AustrianPine => &AUSTRIAN_PINE,
    }
}

/// Which of a town's trees are these two: 47 and 82 of the 3,264 public trees of South Salt Lake.
pub fn town_pick(addr: [u32; 3], seed: u32) -> Option<Species> {
    match hash(addr, seed, 1) % 3_264 {
        0..47 => Some(Species::BlueSpruce),
        47..129 => Some(Species::AustrianPine),
        _ => None,
    }
}

/// Whether the conifer at `addr` is a wild blue spruce. `elev_dm`: elevation, `stream_dm`:
/// distance to the nearest stream, both in decimetres. Away from water 2 in 1,000 (FIA); on a
/// bank two in five (estimate), fading out over the belt's margins.
pub fn wild(addr: [u32; 3], seed: u32, elev_dm: i32, stream_dm: i32) -> bool {
    const BELT: [i32; 4] = [18_300, 19_800, 25_600, 29_000];
    if elev_dm <= BELT[0] || elev_dm >= BELT[3] {
        return false;
    }
    let up = ((elev_dm - BELT[0]) * 1_000 / (BELT[1] - BELT[0])).min(1_000);
    let down = ((BELT[3] - elev_dm) * 1_000 / (BELT[3] - BELT[2])).min(1_000);
    // Full within 10 m of the water, none beyond 40 m.
    let bank = ((400 - stream_dm) * 1_000 / 300).clamp(0, 1_000);
    let per_mille = 2 + 398 * bank / 1_000;
    ((hash(addr, seed, 2) % 1_000_000) as i32) < per_mille * up.min(down)
}

/// 0 a young pointed crown, 1 an old one: ragged and blunt (spruce), flat (pine). By height,
/// because the engine knows no age.
pub fn maturity(s: Species, h: f32) -> f32 {
    match s {
        Species::BlueSpruce => smoothstep(8.0, 20.0, h),
        Species::AustrianPine => smoothstep(12.0, 24.0, h),
    }
}

/// Exponents of the outline z^a (1 - z)^b at maturity `m`, read off one photographed tree each.
pub fn profile(s: Species, m: f32) -> (f32, f32) {
    let (young, old) = match s {
        Species::BlueSpruce => ((0.40, 0.95), (0.16, 0.55)),
        Species::AustrianPine => ((0.20, 0.75), (0.08, 0.22)),
    };
    (young.0 + (old.0 - young.0) * m, young.1 + (old.1 - young.1) * m)
}

/// Crown radius over the largest at `z` (0 crown base, 1 top).
pub fn outline(s: Species, m: f32, z: f32) -> f32 {
    let (a, b) = profile(s, m);
    let f = |z: f32| z.powf(a) * (1.0 - z).max(0.0).powf(b);
    f(z.clamp(0.02, 1.0)) / f(a / (a + b))
}

/// Angle (deg above horizontal) of a bough at `z`: the top rises, the lowest boughs of a young
/// spruce lie level and those of an old one droop.
pub fn bough_angle_deg(s: Species, m: f32, z: f32) -> f32 {
    let k = kind_of(s);
    let base = match s {
        Species::BlueSpruce => 5.0 - 20.0 * m,
        Species::AustrianPine => k.angle_base,
    };
    base + (k.angle_top - base) * z.clamp(0.0, 1.0)
}

/// Needles of a blue spruce: `blue` 0 the green of other spruces, 1 the measured sample, above 1
/// the silvery garden forms.
pub fn needle_refl(blue: f32) -> [f32; 3] {
    std::array::from_fn(|c| GREEN[c] + (SAMPLE[c] - GREEN[c]) * blue)
}

/// Median crown radius (m) of a tree `h` m tall.
pub fn radius_m(s: Species, place: Place, h: f32) -> f32 {
    match (s, place) {
        (Species::BlueSpruce, Place::Wild) => WILD_WIDTH.0 * h.powf(WILD_WIDTH.1),
        _ => kind_of(s).radius_m(h),
    }
}

/// One tree. Lengths in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub height: f32,
    /// Largest crown radius.
    pub radius: f32,
    /// Lowest live bough.
    pub base: f32,
    pub dbh: f32,
    /// See [`maturity`].
    pub mature: f32,
    /// See [`needle_refl`]; 0 for the pine.
    pub blue: f32,
    /// Brightness of this tree's needles over the mean.
    pub light: f32,
}

/// Heights at 0, 10, 50, 90 and 100 per cent of the trees.
fn heights(s: Species, place: Place) -> [f32; 5] {
    match (s, place) {
        (Species::BlueSpruce, Place::Wild) => [5.0, 7.9, 15.2, 27.1, 34.0],
        (Species::BlueSpruce, Place::Planted) => [2.0, 5.0, 11.0, 18.0, 23.0],
        (Species::AustrianPine, _) => [2.5, 5.3, 12.0, 17.6, 22.0],
    }
}

/// The largest radius is the median's times 1/SPREAD to SPREAD: 0.80 and 1.25 at 10 and 90%.
const SPREAD: f32 = 1.32;

pub fn tree(addr: [u32; 3], seed: u32, s: Species, place: Place) -> Tree {
    let u = |k: u32| unit(hash(addr, seed, k));
    let between = |k: u32, a: f32, b: f32| a + (b - a) * u(k);
    let (q, p) = (heights(s, place), [0.0, 0.1, 0.5, 0.9, 1.0]);
    let x = u(3);
    let i = (1..4).find(|&i| x < p[i]).unwrap_or(4);
    let height = q[i - 1] + (q[i] - q[i - 1]) * (x - p[i - 1]) / (p[i] - p[i - 1]);
    let radius = radius_m(s, place, height) * SPREAD.powf(between(4, -1.0, 1.0));
    let base = height
        * match (s, place) {
            (Species::BlueSpruce, Place::Wild) => between(5, 0.01, 0.30),
            // Boughs to the ground; one tree in three is limbed up for the lawn below.
            (Species::BlueSpruce, _) if hash(addr, seed, 6) % 3 != 0 => between(5, 0.01, 0.06),
            _ => between(5, 0.08, 0.20) + if s == Species::AustrianPine { 0.05 } else { 0.0 },
        };
    let thick = if place == Place::Wild { kind_of(s).dbh_over_h } else { 0.0235 };
    let blue = match (s, place) {
        (Species::AustrianPine, _) => 0.0,
        (_, Place::Wild) => between(7, 0.1, 0.9),
        (_, Place::Planted) => between(7, 0.5, 1.3),
    };
    Tree { height, radius, base, dbh: height * thick * between(8, 0.8, 1.2), mature: maturity(s, height), blue, light: between(9, 0.9, 1.1) }
}

/// Colour of one tree's needles.
pub fn colour(s: Species, t: &Tree) -> [f32; 3] {
    let c = if s == Species::BlueSpruce { needle_refl(t.blue) } else { AUSTRIAN_PINE.needle_refl };
    c.map(|c| c * t.light)
}

/// Mean needle colour of many trees, for the far view.
pub fn mean_colour(s: Species, place: Place) -> [f32; 3] {
    match (s, place) {
        (Species::AustrianPine, _) => AUSTRIAN_PINE.needle_refl,
        (_, Place::Wild) => needle_refl(0.5),
        (_, Place::Planted) => needle_refl(0.9),
    }
}

/// Mean crown area from above (m^2) of trees `h` m tall: the median circle times the mean square
/// of the spread, sinh(2 L) / (2 L) with L = ln SPREAD.
pub fn mean_crown_area(s: Species, place: Place, h: f32) -> f32 {
    let l = 2.0 * SPREAD.ln();
    std::f32::consts::PI * radius_m(s, place, h).powi(2) * l.sinh() / l
}

/// Share of sky a crown hides inside its own outline, from the side: spruce, pine (estimates).
pub const SIDE_COVER: [f32; 2] = [0.85, 0.75];

#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;
    use Species::*;

    const N: u32 = 8_000;
    const ALL: [(Species, Place); 3] = [(BlueSpruce, Wild), (BlueSpruce, Planted), (AustrianPine, Planted)];

    fn addr(k: u32) -> [u32; 3] {
        [k, k * 7 + 3, 2]
    }
    fn many(s: Species, p: Place) -> Vec<Tree> {
        (0..N).map(|k| tree(addr(k), 11, s, p)).collect()
    }
    fn pct(mut v: Vec<f32>, p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * p) as usize]
    }
    fn near(a: f32, b: f32, tol: f32) {
        assert!((a / b - 1.0).abs() < tol, "{a} should be {b} within {tol}");
    }

    #[test]
    fn heights_match_the_table() {
        for ((s, p), want) in ALL.into_iter().zip([[7.9, 15.2, 27.1], [5.0, 11.0, 18.0], [5.3, 12.0, 17.6]]) {
            let h: Vec<f32> = many(s, p).iter().map(|t| t.height).collect();
            for (q, w) in [0.1, 0.5, 0.9].into_iter().zip(want) {
                near(pct(h.clone(), q), w, 0.05);
            }
        }
    }

    #[test]
    fn crowns_are_as_wide_as_the_sources_say() {
        let r = |h| radius_m(BlueSpruce, Planted, h);
        // Height and width in feet: the ends of the handbook's range, then two record trees that
        // the line was not fitted to.
        for (h, w, tol) in [(30.0, 15.0, 0.03), (65.0, 25.0, 0.03), (85.0, 30.0, 0.03), (129.0, 41.0, 0.06f32)] {
            near(r(h * 0.3048), w * 0.1524, tol);
        }
        // Pine: 40 to 60 ft tall, 20 to 40 ft wide.
        for h in [12.2, 15.0, 18.3] {
            assert!((3.05..=6.10).contains(&radius_m(AustrianPine, Planted, h)));
        }
        for (s, p) in ALL {
            let v: Vec<f32> = many(s, p).iter().map(|t| t.radius / radius_m(s, p, t.height)).collect();
            near(pct(v.clone(), 0.1), 0.80, 0.03);
            near(pct(v, 0.9), 1.25, 0.03);
        }
    }

    #[test]
    fn outlines_fit_the_photographs() {
        let rms = |s, m, v: &[(f32, f32)]| (v.iter().map(|&(z, w)| (outline(s, m, z) - w).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        // Widths read by eye: a young planted spruce (Miranda de Ebro), an old open pine.
        let spruce = [(0.85, 0.31), (0.76, 0.49), (0.63, 0.77), (0.49, 0.875), (0.34, 1.0), (0.22, 0.97), (0.09, 0.72)];
        let pine = [(0.93, 0.73), (0.81, 1.0), (0.67, 0.78), (0.45, 0.70), (0.33, 0.88), (0.12, 0.85)];
        let (a, b) = (rms(BlueSpruce, 0.0, &spruce), rms(AustrianPine, 1.0, &pine));
        println!("outline rms: spruce {a:.3}, pine {b:.3}");
        // The pine stands in separate layers: no smooth curve tried came under 0.16.
        assert!(a < 0.06 && b < 0.17);
        // The old pine is flat on top, the young one pointed.
        assert!(outline(AustrianPine, 1.0, 0.93) > 1.8 * outline(AustrianPine, 0.0, 0.93));
    }

    #[test]
    fn boughs_rise_at_the_top_and_lie_level_below() {
        // Chords read by eye on the young spruce.
        for (z, deg) in [(0.90, 45.0), (0.63, 28.0), (0.40, 23.0), (0.18, 8.0f32)] {
            assert!((bough_angle_deg(BlueSpruce, 0.0, z) - deg).abs() < 8.0);
        }
        assert!(bough_angle_deg(BlueSpruce, 1.0, 0.0) < 0.0);
        assert_eq!((BLUE_SPRUCE.hang, AUSTRIAN_PINE.hang), (0.0, 0.0));
    }

    #[test]
    fn town_shares_follow_the_inventory() {
        let n = 400_000;
        let mut c = [0; 2];
        for s in (0..n).filter_map(|k| town_pick(addr(k), 5)) {
            c[s as usize] += 1;
        }
        near(c[0] as f32 / n as f32, 0.0144, 0.05);
        near(c[1] as f32 / n as f32, 0.0251, 0.05);
    }

    #[test]
    fn wild_spruce_keeps_to_streams_of_its_belt() {
        let share = |elev_m: i32, stream_m: i32| (0..200_000).filter(|&k| wild(addr(k), 5, elev_m * 10, stream_m * 10)).count() as f32 / 200_000.0;
        // The valley floor, and above the belt.
        assert_eq!((share(1_300, 0), share(1_800, 0), share(3_000, 0)), (0.0, 0.0, 0.0));
        near(share(2_300, 5), 0.40, 0.03);
        near(share(2_300, 500), 0.002, 0.15);
        assert!(share(2_700, 5) < 0.3 && share(1_900, 5) < 0.3);
    }

    #[test]
    fn blue_spruce_is_bluer_than_other_spruces() {
        let ratio = |c: [f32; 3]| c[2] / c[1];
        near(ratio(needle_refl(1.0)), 0.083 / 0.103, 0.01);
        assert!(ratio(mean_colour(BlueSpruce, Planted)) > ratio(mean_colour(BlueSpruce, Wild)));
        // 0.46 is the engine's Engelmann spruce.
        assert!(ratio(mean_colour(BlueSpruce, Wild)) > 0.46);
        assert!(ratio(AUSTRIAN_PINE.needle_refl) < 0.46);
    }

    #[test]
    fn far_means_match_the_trees() {
        for (s, p) in ALL {
            let t = many(s, p);
            let n = t.len() as f32;
            let area = t.iter().map(|t| std::f32::consts::PI * t.radius * t.radius).sum::<f32>() / n;
            near(t.iter().map(|t| mean_crown_area(s, p, t.height)).sum::<f32>() / n, area, 0.03);
            for c in 0..3 {
                near(t.iter().map(|t| colour(s, t)[c]).sum::<f32>() / n, mean_colour(s, p)[c], 0.03);
            }
        }
    }

    #[test]
    fn stems_and_crown_bases_are_in_range() {
        for (s, p) in ALL {
            let t = many(s, p);
            assert!(t.iter().all(|t| t.base > 0.0 && t.base < 0.31 * t.height && (0.014..0.031).contains(&(t.dbh / t.height))));
        }
        let skirt = many(BlueSpruce, Planted).iter().filter(|t| t.base < 0.07 * t.height).count() as f32 / N as f32;
        near(skirt, 2.0 / 3.0, 0.05);
    }

    #[test]
    fn same_address_same_tree() {
        assert_eq!(many(AustrianPine, Planted), many(AustrianPine, Planted));
        assert_ne!(tree([1, 2, 3], 4, BlueSpruce, Wild), tree([1, 2, 4], 4, BlueSpruce, Wild));
    }
}
