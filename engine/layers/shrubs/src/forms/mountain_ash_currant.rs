//! Greene's mountain ash, golden currant, wax currant and gooseberry currant on the Wasatch Front.
//! Numbers, sources and which of them are only estimates:
//! `docs/research/species/mountain-ash-currant.md`.
//!
//! The `ShrubKind` entries carry most of the look. The functions carry what an entry cannot: the
//! berry heads of a mountain ash (where, how many, orange in August and red from September), the
//! leaflets of its leaf, and that one plant turns red while its neighbour turns yellow. Pure
//! functions of (integer address, seed); what exists, how many and which kind use integers only.
#![allow(dead_code)]

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

/// The accent is the berries: on the plant from mid August, on bare twigs until mid December.
pub const MOUNTAIN_ASH: ShrubKind = ShrubKind {
    name: "Greene's mountain ash",
    height_m: [1.2, 2.4, 4.0],
    width: 0.8,
    foot: 0.15,
    lobes: 9,
    lobe_r: 0.42,
    lobe_flat: 0.8,
    stems: 6,
    stem_r: 0.0070,
    spread: 0.30,
    crook: 0.15,
    bark: [0.130, 0.112, 0.080],
    leaf: Leaf::Pinnate,
    leaf_m: [0.16, 0.090],
    leaf_up: 0.0,
    lai: 3.0,
    refl: [0.055, 0.074, 0.037],
    trans: [0.048, 0.068, 0.004],
    days: [109.0, 134.0, 277.0, 292.0],
    autumn: [0.375, 0.169, 0.037],
    accent: ASH_BERRY_RED,
    accent_share: 0.0105,
    accent_days: [215.0, 350.0],
    clonal: false,
    share: [0.005, 0.02, 0.0, 0.0, 0.03, 0.04],
    elev_m: [1500.0, 1760.0, 2630.0, 3200.0],
    north: 0.55,
};

/// The accent is the yellow flowers, the first strong colour of the year along the creeks.
pub const GOLDEN_CURRANT: ShrubKind = ShrubKind {
    name: "golden currant",
    height_m: [1.0, 1.6, 2.4],
    width: 1.0,
    foot: 0.12,
    lobes: 9,
    lobe_r: 0.42,
    lobe_flat: 0.85,
    stems: 10,
    stem_r: 0.0055,
    spread: 0.35,
    crook: 0.35,
    bark: [0.200, 0.175, 0.145],
    leaf: Leaf::Lobed,
    leaf_m: [0.027, 0.038],
    leaf_up: 0.1,
    lai: 2.0,
    refl: [0.075, 0.110, 0.038],
    trans: [0.079, 0.107, 0.0],
    days: [87.0, 128.0, 273.0, 297.0],
    autumn: [0.32, 0.13, 0.07],
    accent: [0.62, 0.50, 0.06],
    accent_share: 0.12,
    accent_days: [106.0, 143.0],
    clonal: true,
    share: [0.005, 0.005, 0.0, 0.005, 0.06, 0.0],
    elev_m: [1270.0, 1290.0, 1940.0, 2470.0],
    north: 0.0,
};

/// A low grey dome on open rocky ground. The accent is the red berries, few and small.
pub const WAX_CURRANT: ShrubKind = ShrubKind {
    name: "wax currant",
    height_m: [0.55, 1.0, 1.5],
    width: 1.3,
    foot: 0.05,
    lobes: 8,
    lobe_r: 0.45,
    lobe_flat: 0.75,
    stems: 11,
    stem_r: 0.0060,
    spread: 0.35,
    crook: 0.5,
    bark: [0.230, 0.205, 0.170],
    leaf: Leaf::Lobed,
    leaf_m: [0.017, 0.025],
    leaf_up: 0.1,
    lai: 2.2,
    refl: [0.088, 0.115, 0.052],
    trans: [0.070, 0.095, 0.004],
    days: [108.0, 140.0, 273.0, 290.0],
    autumn: [0.36, 0.25, 0.06],
    accent: [0.36, 0.05, 0.025],
    accent_share: 0.01,
    accent_days: [196.0, 250.0],
    clonal: false,
    share: [0.003, 0.0, 0.01, 0.01, 0.0, 0.01],
    elev_m: [1500.0, 1740.0, 3220.0, 3450.0],
    north: 0.0,
};

/// The common currant of the high forest: knee high and sprawling, on rock and under spruce.
pub const GOOSEBERRY_CURRANT: ShrubKind = ShrubKind {
    name: "gooseberry currant",
    height_m: [0.30, 0.55, 0.95],
    width: 1.5,
    foot: 0.02,
    lobes: 8,
    stems: 10,
    crook: 0.6,
    bark: [0.200, 0.160, 0.120],
    leaf_m: [0.024, 0.028],
    leaf_up: 0.0,
    lai: 2.2,
    refl: [0.070, 0.102, 0.038],
    trans: [0.075, 0.103, 0.001],
    days: [103.0, 135.0, 276.0, 290.0],
    autumn: [0.40, 0.30, 0.05],
    accent_share: 0.005,
    accent_days: [209.0, 250.0],
    share: [0.0, 0.0, 0.0, 0.0, 0.0, 0.06],
    elev_m: [2000.0, 2650.0, 3060.0, 3660.0],
    north: 0.5,
    ..WAX_CURRANT
};

/// A second colour of the crown over the year; `ShrubKind` holds one (the berries).
pub struct Accent {
    pub rgb: [f32; 3],
    pub share: f32,
    pub days: [f32; 2],
}
/// Days as at 1,700 m, moved up the slope with the leaves (3.8 days per 100 m).
pub const ASH_FLOWERS: Accent = Accent { rgb: [0.62, 0.58, 0.42], share: 0.02, days: [127.0, 162.0] };

/// Same function as `stw_procgen_core::noise::pcg3d`.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for pass in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        if pass == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}
fn hash(a: [i32; 3], seed: [u32; 3]) -> [u32; 3] {
    pcg3d(std::array::from_fn(|i| a[i] as u32 ^ seed[i]))
}
/// Integer in 0..n from the high bits of a hash word.
fn below(h: u32, n: u32) -> u32 {
    ((h as u64 * n as u64) >> 32) as u32
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

// ---------------------------------------------------------------- mountain ash: berries

pub const ASH_BERRY_ORANGE: [f32; 3] = [0.43, 0.165, 0.025];
pub const ASH_BERRY_RED: [f32; 3] = [0.34, 0.058, 0.025];
/// Diameter of one berry (m).
pub const ASH_BERRY_M: f32 = 0.008;

/// Colour of the berries on a day of the year: green as the leaves until late July, orange in
/// August, red from about 12 September. No shift with elevation.
pub fn ash_berry_rgb(day: f32) -> [f32; 3] {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0.0, 1.0));
    let orange = mix(MOUNTAIN_ASH.refl, ASH_BERRY_ORANGE, (day - 200.0) / 20.0);
    mix(orange, ASH_BERRY_RED, (day - 235.0) / 20.0)
}

/// One flat-topped head of berries on the outside of the crown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// Centre, metres from the foot of the plant, z up.
    pub at: [f32; 3],
    pub diameter: f32,
    pub berries: u32,
}
impl Head {
    /// Share of its disc that the berries hide (berries at random in the disc).
    pub fn fill(&self) -> f32 {
        1.0 - (-(self.berries as f32) * (ASH_BERRY_M / self.diameter).powi(2)).exp()
    }
}

/// Heads on a plant `h_mm` tall. One plant in four carries none.
pub fn ash_head_count(addr: [i32; 3], seed: [u32; 3], h_mm: u32) -> u32 {
    let h = pcg3d(hash(addr, seed));
    if h[0] >> 30 == 0 {
        return 0;
    }
    // 7 per square metre of height squared, 0.6 to 1.4 of it
    let per = 60 + below(h[1], 81) as u64;
    ((7 * per * h_mm as u64 * h_mm as u64 + 50_000_000) / 100_000_000) as u32
}

/// Half axes of the leafy crown (m): sideways, up.
pub fn ash_crown(h: f32) -> [f32; 2] {
    [0.5 * MOUNTAIN_ASH.width * h, 0.5 * (1.0 - MOUNTAIN_ASH.foot) * h]
}

/// Head `k` of a plant: even over the crown's surface, but not on its lowest third.
pub fn ash_head(addr: [i32; 3], seed: [u32; 3], h_mm: u32, k: u32) -> Head {
    let g = hash([k as i32, 0x0a5b, 0x0be1], hash(addr, seed));
    let q = pcg3d(g);
    let h = h_mm as f32 * 1e-3;
    let [r, c] = ash_crown(h);
    let up = 1.0 - unit(g[0]) * 4.0 / 3.0; // 1 at the top, -1/3 at the lowest
    let (s, co) = (unit(g[1]) * std::f32::consts::TAU).sin_cos();
    let side = (1.0 - up * up).max(0.0).sqrt();
    let mm = 50 + below(g[2], 71); // 50 to 120 mm
    // about one berry per square centimetre of the head's square, 0.7 to 1.3 of it
    let berries = mm * mm * (70 + below(q[0], 61)) / 10_000;
    Head { at: [r * side * co, r * side * s, h - c + c * up], diameter: mm as f32 * 1e-3, berries }
}

// ---------------------------------------------------------------- mountain ash: leaves

pub const ASH_AUTUMN_RED: [f32; 3] = [0.34, 0.075, 0.035];
pub const ASH_AUTUMN_YELLOW: [f32; 3] = [0.42, 0.29, 0.04];

/// Leaf colour of one plant when it has turned: 9 plants of 16 red to orange, the others yellow.
pub fn ash_autumn(addr: [i32; 3], seed: [u32; 3]) -> [f32; 3] {
    let h = pcg3d(hash([addr[0], addr[1], addr[2] ^ 0x3a11], seed));
    if h[2] >> 28 < 9 { ASH_AUTUMN_RED } else { ASH_AUTUMN_YELLOW }
}

/// Leaflets of one leaf: 9, 11, 13 or 15.
pub fn ash_leaflet_count(h: u32) -> u32 {
    9 + 2 * below(h, 4)
}

/// One leaflet: where it sits on the stalk (0 foot, 1 end), side (-1, 1, 0 the end one), angle
/// to the stalk (rad), length and width (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub t: f32,
    pub side: i32,
    pub angle: f32,
    pub len: f32,
    pub wid: f32,
}
/// Share of length times width that a lance-shaped leaflet fills.
pub const LEAFLET_FILL: f32 = 0.7;

pub fn ash_leaflet(n: u32, i: u32) -> Leaflet {
    const LONGEST: f32 = 0.31; // of the leaf
    const WIDTH: f32 = 0.29; // of the leaflet
    let l = LONGEST * MOUNTAIN_ASH.leaf_m[0];
    if i == n - 1 {
        return Leaflet { t: 1.0, side: 0, angle: 0.0, len: 0.9 * l, wid: 0.9 * l * WIDTH };
    }
    // bare stalk for a quarter of the leaf; the longest pair above the middle, the lowest short
    let u = (i / 2) as f32 / (n / 2) as f32;
    let len = l * (1.0 - 0.9 * (u - 0.55) * (u - 0.55));
    Leaflet { t: 0.25 + 0.75 * u, side: if i % 2 == 0 { -1 } else { 1 }, angle: 1.13, len, wid: len * WIDTH }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: [u32; 3] = [0x5057, 0x1234_5678, 0x9abc_def0];

    fn near(a: f32, b: f32, tol: f32, what: &str) {
        println!("{what}: {a:.4} (table {b:.4})");
        assert!((a / b - 1.0).abs() <= tol, "{what}: {a} against {b}");
    }

    #[test]
    fn heads_hold_the_table_and_the_far_share() {
        let (mut share, mut bare, mut heads, mut wide, mut berries, mut dens) = (0.0f64, 0, 0u32, 0.0f64, 0u64, 0.0f64);
        const N: i32 = 6000;
        for k in 0..N {
            let a = [k, 5 - 2 * k, 31];
            let h_mm = 1200 + below(pcg3d([k as u32, 1, 2])[0], 2801); // 1.2 to 4 m
            let n = ash_head_count(a, S, h_mm);
            assert_eq!(n, ash_head_count(a, S, h_mm));
            let h = h_mm as f32 * 1e-3;
            let [r, c] = ash_crown(h);
            // surface of an ellipsoid (Thomsen), its upper two thirds
            let p = 1.6075f32;
            let area = 4.0 * std::f32::consts::PI * ((r.powf(2.0 * p) + 2.0 * (r * c).powf(p)) / 3.0).powf(1.0 / p);
            bare += (n == 0) as u32;
            heads += n;
            let mut hidden = 0.0;
            for i in 0..n {
                let q = ash_head(a, S, h_mm, i);
                assert_eq!(q, ash_head(a, S, h_mm, i));
                assert!((0.0499..=0.1201).contains(&q.diameter) && (17..=190).contains(&q.berries));
                assert!(q.at[0].hypot(q.at[1]) <= r * 1.0001 && q.at[2] <= h * 1.0001 && q.at[2] >= 0.3 * h);
                hidden += std::f32::consts::PI * 0.25 * q.diameter * q.diameter * q.fill();
                wide += q.diameter as f64;
                berries += q.berries as u64;
            }
            share += (hidden / (area * 2.0 / 3.0)) as f64;
            if n > 0 {
                dens += (n as f32 / (area * 2.0 / 3.0)) as f64;
            }
        }
        println!("heads per plant {:.1}", heads as f32 / N as f32);
        near(bare as f32 / N as f32, 0.25, 0.06, "plants without berries");
        near((wide / heads as f64) as f32, 0.085, 0.01, "head diameter m");
        near(berries as f32 / heads as f32, 76.0, 0.03, "berries per head");
        near((dens / (N as u32 - bare) as f64) as f32, 5.0, 0.05, "heads per m2 of the upper crown");
        // far: the lowest third of the crown is hidden, the rest shows this much berry
        near(share as f32 / N as f32, MOUNTAIN_ASH.accent_share, 0.03, "berries, near against far");
    }

    #[test]
    fn berries_are_orange_then_red() {
        let g = |d: f32| {
            let c = ash_berry_rgb(d);
            c[1] / c[0]
        };
        // G/R medians of the local photos: 0.39 (day 195 to 225), 0.36 (225 to 245), 0.17 (245 to 265)
        near(g(222.0), 0.39, 0.05, "G/R in mid August");
        near(g(235.0), 0.36, 0.08, "G/R on 23 August");
        near(g(260.0), 0.17, 0.05, "G/R in mid September");
        assert_eq!(ash_berry_rgb(100.0), MOUNTAIN_ASH.refl);
        assert_eq!(ash_berry_rgb(340.0), MOUNTAIN_ASH.accent);
    }

    #[test]
    fn autumn_plants_average_to_the_entry() {
        let mut sum = [0.0f64; 3];
        for k in 0..20_000 {
            let c = ash_autumn([k, 7 * k, -k], S);
            assert_eq!(c, ash_autumn([k, 7 * k, -k], S));
            (0..3).for_each(|i| sum[i] += c[i] as f64 / 20_000.0);
        }
        (0..3).for_each(|i| near(sum[i] as f32, MOUNTAIN_ASH.autumn[i], 0.03, "autumn, near against far"));
    }

    #[test]
    fn ash_leaves_hold_the_table() {
        let (mut wide, mut area, mut count) = (0.0f32, 0.0f32, 0);
        for k in 0..4000u32 {
            let n = ash_leaflet_count(pcg3d([k, 3, 9])[0]);
            assert!(n % 2 == 1 && (9..=15).contains(&n));
            count += n;
            for i in 0..n {
                let l = ash_leaflet(n, i);
                assert!((0.025..=0.064).contains(&l.len) && (0.0..=1.0).contains(&l.t), "{l:?}");
                assert!((0.007..=0.02).contains(&l.wid), "{l:?}");
                wide = wide.max(2.0 * l.len * l.angle.sin());
                area += l.len * l.wid * LEAFLET_FILL;
            }
        }
        println!("ash leaf {:.0} cm2", area / 4000.0 * 1e4);
        near(count as f32 / 4000.0, 12.0, 0.02, "leaflets");
        near(wide, MOUNTAIN_ASH.leaf_m[1], 0.03, "leaf width");
    }

    /// The entries against the table's measured ranges, written here a second time.
    #[test]
    fn entries_hold_the_table() {
        let within = |v: f32, lo: f32, hi: f32, what: &str| assert!((lo..=hi).contains(&v), "{what}: {v} not in {lo} to {hi}");
        // height: USU up to 4.6 m; FEIS 1 to 3 m; FEIS 0.5 to 1.5 m; FEIS 0.2 to 1 m
        for (k, lo, hi) in [(&MOUNTAIN_ASH, 1.0, 4.6), (&GOLDEN_CURRANT, 1.0, 3.0), (&WAX_CURRANT, 0.5, 1.5), (&GOOSEBERRY_CURRANT, 0.2, 1.0)] {
            k.height_m.iter().for_each(|&h| within(h, lo, hi, k.name));
            assert!(k.height_m.is_sorted() && k.elev_m.is_sorted() && k.days.is_sorted());
            within(k.refl[1] / k.refl[0], 1.2, 1.6, "one leaf is never emerald");
            assert!(k.share.iter().all(|s| (0.0..=0.1).contains(s)));
        }
        // leaf length and width of the currants (FEIS)
        within(GOLDEN_CURRANT.leaf_m[0], 0.006, 0.047, "golden leaf length");
        within(GOLDEN_CURRANT.leaf_m[1], 0.010, 0.067, "golden leaf width");
        within(WAX_CURRANT.leaf_m[0], 0.005, 0.025, "wax leaf length");
        within(WAX_CURRANT.leaf_m[1], 0.007, 0.050, "wax leaf width");
        within(MOUNTAIN_ASH.leaf_m[0], 0.10, 0.20, "ash leaf length");
        // 10 and 90% of the local records' elevations
        for (k, lo, hi) in [(&MOUNTAIN_ASH, 1764.0, 2628.0), (&GOLDEN_CURRANT, 1293.0, 1939.0), (&WAX_CURRANT, 1739.0, 3218.0), (&GOOSEBERRY_CURRANT, 2645.0, 3061.0)] {
            near(k.elev_m[1], lo, 0.01, "lower elevation");
            near(k.elev_m[2], hi, 0.01, "upper elevation");
        }
        // flowers: 10 and 90% of the dated records, brought to 1,700 m at 3.8 days per 100 m
        let at = |d: f32, m: f32| d - (m - 1700.0) * 0.038;
        for (days, lo, hi, m) in [(ASH_FLOWERS.days, 147.0, 182.0, 2226.0), (GOLDEN_CURRANT.accent_days, 94.0, 131.0, 1381.0)] {
            assert!((days[0] - at(lo, m)).abs() < 1.0 && (days[1] - at(hi, m)).abs() < 1.0, "{days:?}");
        }
        // berries seen on 14 December; orange ones from late July on
        within(MOUNTAIN_ASH.accent_days[1], 348.0, 365.0, "last berries");
        within(MOUNTAIN_ASH.accent_days[0], 206.0, 225.0, "first berries");
        // 10 to 90% of 12 leaves of two sister species (CABO)
        for (c, lo, hi) in [(0, 0.046, 0.060), (1, 0.061, 0.084), (2, 0.035, 0.041)] {
            within(MOUNTAIN_ASH.refl[c], lo, hi, "ash leaf reflectance");
        }
    }
}
