//! Bluebunch wheatgrass (PSSP6) and Sandberg bluegrass (POSE), measured.
//! Numbers, sources and wiring: docs/research/species/bluebunch.md.
//!
//! `BLUEBUNCH` and `SANDBERG` are the corrected engine entries (the mean tuft). `tuft` gives one
//! plant: its foot radius follows the mapped tufts of the US Sheep Station quadrats, and leaves,
//! stalks and height follow the foot. Everything that is counted comes from integers.
use super::spec::*;

pub const BLUEBUNCH: Species = Species {
    code: "PSSP6",
    name: "bluebunch wheatgrass",
    green: [0.098, 0.128, 0.057],
    green_t: 0.09,
    cured: [0.33, 0.235, 0.112],
    cured_share: 0.22,
    head: [0.335, 0.235, 0.115],
    leaf_m: 0.28,
    culm_m: 0.47,
    width_m: 0.003,
    base_r_m: 0.039,
    lean: [0.25, 0.70],
    droop: 0.9,
    crown_r_m: 0.15,
    leaves: 110,
    culms: 11,
    involute: false,
    head_type: 1,
};

pub const SANDBERG: Species = Species {
    code: "POSE",
    name: "Sandberg bluegrass",
    green: [0.093, 0.128, 0.049],
    green_t: 0.08,
    cured: [0.33, 0.235, 0.112],
    cured_share: 0.97,
    head: [0.350, 0.245, 0.130],
    leaf_m: 0.075,
    culm_m: 0.30,
    width_m: 0.0012,
    base_r_m: 0.023,
    lean: [0.30, 0.90],
    droop: 0.8,
    crown_r_m: 0.07,
    leaves: 110,
    culms: 4,
    involute: true,
    head_type: 5,
};

pub const BLUEBUNCH_EXTRA: Extra = Extra {
    head_len_m: 0.10,
    head_width_m: 0.006,
    nod_rad: 0.0,
    awn_m: 0.012,
    spikelets: 8,
    pheno: [73.0, 143.0, 178.0, 186.0, 205.0],
    leaf_range_m: [0.11, 0.40],
    culm_range_m: [0.18, 1.2],
    stands: &[("sagebrush", 9.8, 0.14), ("grassland", 9.8, 0.14)],
};

pub const SANDBERG_EXTRA: Extra = Extra {
    head_len_m: 0.05,
    head_width_m: 0.008,
    nod_rad: 0.0,
    awn_m: 0.0,
    spikelets: 25,
    pheno: [67.0, 113.0, 155.0, 145.0, 168.0],
    leaf_range_m: [0.025, 0.10],
    culm_range_m: [0.15, 0.50],
    stands: &[("sagebrush", 12.6, 0.07), ("grassland", 12.6, 0.07)],
};

/// Size table of one species at 17 equal steps of probability.
pub struct Sizes {
    /// Foot radius, 0.1 mm: every piece of the tuft lies inside it.
    pub foot: [u32; 17],
    /// Leaves x 16 and flower stalks x 256, both growing with the radius to the power 1.5.
    pub leaves: [u32; 17],
    pub culms: [u32; 17],
    /// Height against the mean tuft, 1/1000 (radius to the power 0.3).
    pub height: [u32; 17],
}

/// Tufts with a foot of 2 cm or more: 5,288 tufts in 542 quadrat years.
pub const BLUEBUNCH_SIZES: Sizes = Sizes {
    foot: [200, 213, 227, 241, 257, 271, 291, 310, 331, 356, 383, 418, 460, 514, 580, 700, 1202],
    leaves: [539, 593, 652, 713, 786, 851, 947, 1041, 1148, 1281, 1429, 1630, 1881, 2222, 2664, 3532, 7947],
    culms: [906, 995, 1095, 1198, 1319, 1429, 1590, 1748, 1928, 2151, 2400, 2737, 3159, 3731, 4473, 5930, 13344],
    height: [835, 851, 867, 883, 900, 915, 934, 952, 971, 993, 1015, 1042, 1072, 1108, 1149, 1216, 1430],
};

/// Tufts with a foot of 1 cm or more: 3,987 tufts in the same quadrats.
pub const SANDBERG_SIZES: Sizes = Sizes {
    foot: [100, 109, 118, 127, 139, 149, 161, 175, 192, 209, 229, 253, 285, 319, 365, 436, 726],
    leaves: [407, 463, 521, 582, 667, 740, 831, 942, 1082, 1229, 1409, 1637, 1957, 2317, 2836, 3703, 7956],
    culms: [266, 302, 340, 380, 435, 483, 542, 615, 706, 802, 920, 1069, 1278, 1513, 1852, 2417, 5194],
    height: [800, 821, 840, 859, 883, 901, 923, 946, 973, 998, 1025, 1056, 1095, 1133, 1179, 1244, 1449],
};

/// Table value at a 16-bit rank, in integers.
fn at(t: &[u32; 17], rank: u32) -> u32 {
    let (i, f) = ((rank >> 12) as usize & 15, rank & 0xfff);
    t[i] + (((t[i + 1] - t[i]) * f) >> 12)
}

fn plant(s: &Species, z: &Sizes, salt: u32, addr: [u32; 3], seed: u32) -> Tuft {
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ salt]);
    let rank = h[0] >> 16;
    // Stalks differ between neighbours of one size: 0 to 2 times the mean, evenly.
    let culms = ((at(&z.culms, rank) as u64 * (2 * (h[1] >> 16)) as u64) >> 24) as u32;
    // Height differs by 20 % either way at one size.
    let tall = (at(&z.height, rank) * (800 + ((400 * (h[2] >> 16)) >> 16))) as f32 * 1e-6;
    let culm_m = s.culm_m * tall;
    let base_r_m = at(&z.foot, rank) as f32 * 1e-4;
    Tuft {
        leaves: at(&z.leaves, rank) >> 4,
        culms: culms.min(60),
        leaf_m: s.leaf_m * tall,
        culm_m,
        base_r_m,
        crown_r_m: base_r_m + (s.crown_r_m - s.base_r_m) * tall,
    }
}

pub fn tuft(addr: [u32; 3], seed: u32) -> Tuft {
    plant(&BLUEBUNCH, &BLUEBUNCH_SIZES, 0x5053_5350, addr, seed)
}

pub fn sandberg_tuft(addr: [u32; 3], seed: u32) -> Tuft {
    plant(&SANDBERG, &SANDBERG_SIZES, 0x504f_5345, addr, seed)
}

/// Days later per metre of height: 4 days per 400 feet (Hopkins).
const DAYS_PER_M: f32 = 4.0 / 121.9;

/// Straight line through (day at 1,400 m, value) points, flat outside them.
fn curve(points: &[(f32, f32)], day: f32, elev_m: f32) -> f32 {
    let d = day - (elev_m - 1400.0) * DAYS_PER_M;
    if d <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        if d < w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (d - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    points[points.len() - 1].1
}

/// (leaf height, stalk height, cured share of this year's leaves) as shares of the summer value.
/// Day of year; heights read off Blaisdell 1958 figure 5, moved 22 days to 1,400 m near Salt Lake.
pub fn season(day: f32, elev_m: f32) -> [f32; 3] {
    [
        curve(&[(69.0, 0.05), (78.0, 0.13), (88.0, 0.30), (103.0, 0.58), (118.0, 0.85), (130.0, 0.92), (144.0, 1.0)], day, elev_m),
        curve(&[(99.0, 0.0), (108.0, 0.08), (130.0, 0.52), (139.0, 0.70), (144.0, 0.87), (160.0, 1.0)], day, elev_m),
        curve(&[(167.0, 0.0), (205.0, 1.0)], day, elev_m),
    ]
}

pub fn sandberg_season(day: f32, elev_m: f32) -> [f32; 3] {
    [
        curve(&[(67.0, 0.14), (78.0, 0.32), (83.0, 0.50), (93.0, 0.75), (108.0, 0.90), (134.0, 1.0)], day, elev_m),
        curve(&[(88.0, 0.0), (99.0, 0.04), (108.0, 0.17), (118.0, 0.47), (134.0, 0.80), (154.0, 1.0)], day, elev_m),
        curve(&[(121.0, 0.0), (168.0, 1.0)], day, elev_m),
    ]
}

// The engine's blade: length share 0.38 to 1.22, width share 0.6 to 1.3, tapered (0.65 of the
// full strip); stalk length share 0.62 to 1.17. Leaning blades show 2/pi of their width from above.
const LEN: f32 = 0.80;
const WID: f32 = 0.95;
const TAPER: f32 = 0.65;
#[cfg(test)]
const CULM_LEN: f32 = 0.895;
const WEATHERED: [f32; 3] = [0.195, 0.155, 0.112];
/// Share of leaves held from earlier years, bleached (the engine's value; no measured one found).
pub const LAST_YEARS_SHARE: f32 = 0.20;

/// Leaf area seen from straight above, m^2, for `n` leaves of length `leaf_m`.
fn leaf_shadow(s: &Species, n: f32, leaf_m: f32) -> f32 {
    let lean = 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
    n * leaf_m * LEN * s.width_m * WID * TAPER * lean.sin() * std::f32::consts::FRAC_2_PI
}

fn reflectance(s: &Species) -> [f32; 3] {
    let nl = s.leaves as f32 * s.leaf_m * s.width_m;
    let nc = s.culms as f32 * s.culm_m * s.width_m * 0.45 * 1.4;
    std::array::from_fn(|c| {
        let leaf = s.green[c] * (1.0 - s.cured_share) + s.cured[c] * s.cured_share;
        let leaf = leaf * (1.0 - LAST_YEARS_SHARE) + WEATHERED[c] * LAST_YEARS_SHARE;
        (leaf * nl + s.head[c] * nc) / (nl + nc)
    })
}

/// Mean colour of a tuft on 25 June, the engine's own area weights (`clump_reflectance`).
pub fn mean_reflectance() -> [f32; 3] {
    reflectance(&BLUEBUNCH)
}
pub fn sandberg_mean_reflectance() -> [f32; 3] {
    reflectance(&SANDBERG)
}

/// Ground hidden by leaves from straight above, tufts placed at random.
pub fn cover(tufts_per_m2: f32) -> f32 {
    1.0 - (-tufts_per_m2 * leaf_shadow(&BLUEBUNCH, BLUEBUNCH.leaves as f32, BLUEBUNCH.leaf_m)).exp()
}
pub fn sandberg_cover(tufts_per_m2: f32) -> f32 {
    1.0 - (-tufts_per_m2 * leaf_shadow(&SANDBERG, SANDBERG.leaves as f32, SANDBERG.leaf_m)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stand(f: fn([u32; 3], u32) -> Tuft) -> Vec<Tuft> {
        (0..8000).map(|i| f([i % 97, i / 97, 5], 7)).collect()
    }
    fn mean(v: &[Tuft], f: impl Fn(&Tuft) -> f32) -> f32 {
        v.iter().map(&f).sum::<f32>() / v.len() as f32
    }
    fn rank(v: &[Tuft], p: f32, f: impl Fn(&Tuft) -> f32) -> f32 {
        let mut x: Vec<f32> = v.iter().map(f).collect();
        x.sort_by(f32::total_cmp);
        x[(p * x.len() as f32) as usize]
    }
    fn within(what: &str, x: f32, lo: f32, hi: f32) {
        assert!((lo..=hi).contains(&x), "{what}: {x} outside {lo}..{hi}");
    }
    /// Tallest stalk of a tuft as the engine draws it (longest 1.17, nearly upright).
    fn top(t: &Tuft) -> f32 {
        t.culm_m * 1.17 * 0.98
    }

    #[test]
    fn same_address_same_tuft() {
        for i in 0..1000 {
            assert_eq!(tuft([i, 3, 9], 1), tuft([i, 3, 9], 1));
            assert_eq!(sandberg_tuft([i, 3, 9], 1), sandberg_tuft([i, 3, 9], 1));
        }
        assert_ne!(tuft([1, 3, 9], 1), tuft([1, 3, 9], 2));
    }

    #[test]
    fn feet_follow_the_mapped_tufts() {
        // Quadrat maps: mean 3.86 cm, quartiles 2.57, 3.31, 4.60 cm; POSE 2.28 and 1.39, 1.92, 2.85.
        let v = stand(tuft);
        within("mean", mean(&v, |t| t.base_r_m), 0.0375, 0.0405);
        within("q25", rank(&v, 0.25, |t| t.base_r_m), 0.0247, 0.0267);
        within("q50", rank(&v, 0.50, |t| t.base_r_m), 0.0318, 0.0344);
        within("q75", rank(&v, 0.75, |t| t.base_r_m), 0.0442, 0.0478);
        let v = stand(sandberg_tuft);
        within("POSE mean", mean(&v, |t| t.base_r_m), 0.0220, 0.0240);
        within("POSE q50", rank(&v, 0.50, |t| t.base_r_m), 0.0184, 0.0200);
    }

    #[test]
    fn heights_within_the_plots() {
        // AIM June to August, plot heights: PSSP6 24 / 42 / 65 cm, POSE 12.5 / 27 / 42 cm (p10, p50, p90).
        let v = stand(tuft);
        within("p10", rank(&v, 0.1, top), 0.24, 0.45);
        within("mean stalk", mean(&v, |t| t.culm_m * CULM_LEN), 0.36, 0.46);
        within("p90", rank(&v, 0.9, top), 0.55, 0.78);
        within("tallest", rank(&v, 0.9999, top), 0.7, 1.2);
        let v = stand(sandberg_tuft);
        within("POSE mean stalk", mean(&v, |t| t.culm_m * CULM_LEN), 0.20, 0.30);
        within("POSE tallest", rank(&v, 0.9999, top), 0.3, 0.60);
        within("POSE leaf", mean(&v, |t| t.leaf_m * LEN), 0.025, 0.076);
    }

    #[test]
    fn stalks_per_tuft() {
        // Blaisdell table 9, mean of 1933 to 1940: 10.5 and 4.0 per plant.
        within("PSSP6", mean(&stand(tuft), |t| t.culms as f32), 9.0, 12.0);
        within("POSE", mean(&stand(sandberg_tuft), |t| t.culms as f32), 3.0, 4.5);
    }

    #[test]
    fn far_mean_equals_near_mean() {
        for (f, s, n) in [(tuft as fn([u32; 3], u32) -> Tuft, &BLUEBUNCH, 9.8), (sandberg_tuft, &SANDBERG, 12.6)] {
            let near = mean(&stand(f), |t| leaf_shadow(s, t.leaves as f32, t.leaf_m));
            let far = leaf_shadow(s, s.leaves as f32, s.leaf_m);
            within(s.code, near / far, 0.97, 1.03);
            let c = 1.0 - (-n * near).exp();
            println!("{} cover from above {c:.3}, colour {:?}", s.code, reflectance(s));
        }
        // Colour: leaves and stalks of the single tufts against the entry.
        let v = stand(tuft);
        let nl: f32 = v.iter().map(|t| t.leaves as f32 * t.leaf_m).sum();
        let nc: f32 = v.iter().map(|t| t.culms as f32 * t.culm_m * 0.63).sum();
        let far = mean_reflectance();
        for c in 0..3 {
            let s = &BLUEBUNCH;
            let leaf = (s.green[c] * (1.0 - s.cured_share) + s.cured[c] * s.cured_share) * (1.0 - LAST_YEARS_SHARE) + WEATHERED[c] * LAST_YEARS_SHARE;
            within("colour", (leaf * nl + s.head[c] * nc) / (nl + nc) / far[c], 0.97, 1.03);
        }
    }

    #[test]
    fn bluebunch_cover_matches_the_plots() {
        // AIM native plots where it grows: mean 14.3 %, p10 to p90 0.7 to 33 %.
        within("cover", cover(9.8), 0.10, 0.19);
    }

    #[test]
    fn season_in_order() {
        // 25 June: Sandberg bluegrass is straw, bluebunch mostly green, both full height.
        let (b, p) = (season(176.0, 1400.0), sandberg_season(176.0, 1400.0));
        within("PSSP6 cured", b[2], 0.18, 0.27);
        within("entry", BLUEBUNCH.cured_share, 0.18, 0.27);
        assert_eq!((b[0], b[1], p[0], p[2]), (1.0, 1.0, 1.0, 1.0));
        within("20 July", season(201.0, 1400.0)[2], 0.8, 0.95);
        assert!(season(176.0, 1900.0)[2] == 0.0, "still green 500 m higher");
        for d in 1..365 {
            for f in [season, sandberg_season] {
                let (a, b) = (f(d as f32, 1400.0), f(d as f32 + 1.0, 1400.0));
                assert!((0..3).all(|k| b[k] >= a[k] && b[k] <= 1.0));
            }
        }
    }
}
