//! Netleaf hackberry (Celtis reticulata) of the dry foothill rock, and river and black
//! hawthorn (Crataegus rivularis, C. douglasii) of the creeks: the numbers of their
//! `Species` entries, and what an entry cannot carry: hackberry size and stem count by
//! position on the slope, its lopsided crown, zigzag twigs, corky bark and late autumn;
//! hawthorn stems, thorns, flower clusters, fruit and bare skirt.
//!
//! Every value and its source: `docs/research/species/hackberry-hawthorn.md`. Values marked
//! "estimate" there are marked so here. Only `std`, so this file tests on its own:
//! `rustc --edition 2024 --test hackberry_hawthorn.rs`.
//!
//! What exists, how many and which kind come from integer hashes (hard rule 3). Sizes,
//! angles and colours are floats.

/// Integer address of a plant: planet-fixed cell and index.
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
fn pick(h: u32, lo: u32, hi: u32) -> u32 {
    lo + ((h as u64 * (hi - lo + 1) as u64) >> 32) as u32
}

/// Index of the class that `h` falls in; shares in per mille, summing to 1000.
fn class(h: u32, shares: &[u32]) -> usize {
    let mut left = h % 1000;
    for (k, &s) in shares.iter().enumerate() {
        if left < s {
            return k;
        }
        left -= s;
    }
    unreachable!("shares sum to 1000")
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn span(h: u32, lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * unit(h)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Weight (per mille) of an elevation: 0 below `at[0]`, full from `at[1]` to `at[2]`, 0
/// above `at[3]` (m). Integers, because it decides whether a plant stands there.
fn belt(elevation_m: i32, at: [i32; 4]) -> u32 {
    let up = (elevation_m - at[0]) * 1000 / (at[1] - at[0]);
    let down = (at[3] - elevation_m) * 1000 / (at[3] - at[2]);
    up.min(down).clamp(0, 1000) as u32
}

/// Cuticle gloss that the leaf shader adds itself (species.rs).
pub const GLOSS: f32 = 0.02;

/// One woody stem from the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Foot (m, east and north of the plant's origin).
    pub foot: [f32; 2],
    pub height_m: f32,
    /// Diameter near the ground (m).
    pub base_m: f32,
    /// Lean from vertical (rad) and its direction (rad from east).
    pub lean: f32,
    pub towards: f32,
}

pub mod hackberry {
    use super::*;

    // ---- Entry of `SPECIES` ----

    /// Mean 5 m, as the 939 trees of DeBolt and McCune 1995.
    pub const HEIGHT_M: (f32, f32) = (2.5, 7.5);
    pub const CROWN_W_OVER_H: f32 = 1.0;
    pub const STEMS: (u32, u32) = (1, 3);
    /// 18 cm at 5 m, both means of the same trees.
    pub const DBH_OVER_H: f32 = 0.036;
    pub const CROWN_LAI: f32 = 2.5; // estimate
    pub const CROWN_BASE: f32 = 0.15; // estimate
    pub const BLADE_M: f32 = 0.055;
    pub const BLADE_W: f32 = 0.65;
    pub const BLADE_AT: f32 = 0.32; // estimate
    /// Measured white oak leaf as a stand-in: no hackberry spectrum was found.
    pub const LEAF_R: [f32; 3] = [0.068, 0.097, 0.044];
    pub const LEAF_T: [f32; 3] = [0.059, 0.084, 0.002];
    pub const LEAF_REFL: [f32; 3] = [LEAF_R[0] - GLOSS, LEAF_R[1] - GLOSS, LEAF_R[2] - GLOSS];
    pub const LEAF_UNDER: [f32; 3] = [0.125, 0.160, 0.095]; // estimate
    pub const BARK: [f32; 3] = [0.190, 0.160, 0.125]; // estimate

    // ---- Where ----

    /// Share (per mille) of its full density at an elevation (m): 5% of the northern Utah
    /// specimens lie under 1,280 m and 5% over 1,658 m; none grow above 6,000 ft.
    pub fn elevation_weight(elevation_m: i32) -> u32 {
        belt(elevation_m, [1150, 1300, 1650, 1829])
    }

    /// Position on the slope, with the measured site index.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Site {
        Draw,
        ToeSlope,
        RockyDraw,
        LowerSlope,
        MidSlope,
        UpperSlope,
        Talus,
    }

    pub const SITES: [Site; 7] =
        [Site::Draw, Site::ToeSlope, Site::RockyDraw, Site::LowerSlope, Site::MidSlope, Site::UpperSlope, Site::Talus];

    impl Site {
        /// log10 of the height (m) at 50 years: mean and standard deviation between stands.
        pub fn index(self) -> (f32, f32) {
            [(0.74, 0.16), (0.61, 0.14), (0.58, 0.17), (0.57, 0.19), (0.50, 0.18), (0.48, 0.20), (0.47, 0.13)][self as usize]
        }

        /// Shares (per mille) of plants with 1 to 5 living stems. Means 1.4 in shelter and
        /// 2.5 on the open slope are measured, the split is an estimate.
        fn stem_shares(self) -> [u32; 5] {
            match self {
                Site::Draw | Site::ToeSlope | Site::RockyDraw => [700, 200, 100, 0, 0],
                _ => [250, 300, 240, 120, 90],
            }
        }
    }

    /// Mean height and trunk diameter (m) at an age in years, over all sites.
    pub fn mean_size(age: f32) -> (f32, f32) {
        let l = age.log10();
        (10f32.powf(0.428 * l - 0.135), 0.01 * 10f32.powf(0.764 * l - 0.165))
    }
    /// log10 of the mean height at 50 years.
    const INDEX_50: f32 = 0.592;
    /// Ages (years): even between these, so that the mean tree is the measured one (estimate).
    pub const AGE: (u32, u32) = (30, 120);

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Plant {
        pub age: u32,
        pub stems: u32,
        pub height_m: f32,
        /// Diameter of the largest stem at 20 cm (m).
        pub base_m: f32,
        /// Mean crown radius (m).
        pub radius_m: f32,
    }

    pub fn plant(a: Address, seed: u32, site: Site) -> Plant {
        let age = pick(hash(a, seed, 1), AGE.0, AGE.1);
        let stems = 1 + class(hash(a, seed, 2), &site.stem_shares()) as u32;
        let (index, sd) = site.index();
        // About normal: four even draws, variance 1.
        let z = ((0..4).map(|k| unit(hash(a, seed, 3 + k))).sum::<f32>() - 2.0) * 3f32.sqrt();
        let (h, d) = mean_size(age as f32);
        let free = (h * 10f32.powf(index - INDEX_50 + sd * z)).max(1.2);
        // The highest measured tree is 12 m: ease towards it above 9 m.
        let height_m = if free > 9.0 { 12.0 - 3.0 * (-(free - 9.0) / 3.0).exp() } else { free };
        // Thickness follows the site much less than height does (estimate: a third).
        let base_m = d * 10f32.powf((index - INDEX_50 + sd * z) / 3.0);
        // 0.8 to 1.25 times as wide as high (estimate).
        let wide = CROWN_W_OVER_H * 1.25f32.powf(span(hash(a, seed, 7), -1.0, 1.0));
        Plant { age, stems, height_m, base_m, radius_m: 0.5 * wide * height_m }
    }

    /// Crown radius (m) towards `azimuth` (rad) at `up`, the height over the plant's height.
    /// Lopsided and flat-topped; the plan area stays pi times the squared mean radius.
    pub fn crown_radius(a: Address, seed: u32, p: &Plant, azimuth: f32, up: f32) -> f32 {
        const TAU: f32 = std::f32::consts::TAU;
        let t = (up - CROWN_BASE) / (1.0 - CROWN_BASE);
        if !(0.0..=1.0).contains(&t) {
            return 0.0;
        }
        let (one, three) = (span(hash(a, seed, 8), 0.08, 0.30), span(hash(a, seed, 9), 0.04, 0.16));
        let lobes = 1.0 + one * (azimuth - TAU * unit(hash(a, seed, 10))).cos() + three * (3.0 * azimuth - TAU * unit(hash(a, seed, 11))).cos();
        let even = (1.0 + 0.5 * (one * one + three * three)).sqrt();
        // Widest at 0.6 of the crown; exponent 2.6 above, 2 below.
        let (d, e) = if t > 0.6 { ((t - 0.6) / 0.4, 2.6) } else { ((0.6 - t) / 0.6, 2.0) };
        p.radius_m * lobes / even * (1.0 - d.powf(e)).max(0.0).powf(1.0 / e)
    }

    /// Mean plan area of the crowns (m^2) on a site, for far views and placement.
    pub fn mean_crown_area_m2(site: Site) -> f32 {
        [40.9, 23.1, 21.9, 22.2, 15.9, 15.5, 11.9][site as usize]
    }

    /// Stems of a plant: the largest first, the others thinner and leaning out.
    pub fn stems(a: Address, seed: u32, p: &Plant) -> Vec<Stem> {
        let turn = std::f32::consts::TAU * unit(hash(a, seed, 12));
        (0..p.stems)
            .map(|k| {
                let r = |s| hash(a, seed, 20 + 8 * k + s);
                let part = if k == 0 { 1.0 } else { span(r(0), 0.60, 0.95) };
                let towards = turn + (k as f32 + span(r(1), -0.3, 0.3)) * std::f32::consts::TAU / p.stems as f32;
                let out = if p.stems == 1 { 0.0 } else { p.base_m * span(r(2), 0.6, 1.4) };
                Stem {
                    foot: [out * towards.cos(), out * towards.sin()],
                    height_m: p.height_m * (0.55 + 0.45 * part),
                    base_m: p.base_m * part,
                    // Crooked: even single trunks lean (estimate).
                    lean: if p.stems == 1 { span(r(3), 0.03, 0.30) } else { span(r(3), 0.17, 0.60) },
                    towards,
                }
            })
            .collect()
    }

    /// Nodes of a zigzag twig in its own plane (m, along and across): one leaf at each node,
    /// on alternate sides. Angles and spacing are estimates.
    pub fn twig(a: Address, shoot: u32, seed: u32) -> Vec<[f32; 2]> {
        let cell = [a[0], a[1], a[2] ^ mix(shoot), a[3]];
        let n = pick(hash(cell, seed, 60), 6, 12);
        let (mut p, mut out) = ([0.0f32; 2], vec![[0.0f32; 2]]);
        for k in 0..n {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let angle = side * span(hash(cell, seed, 61 + 2 * k), 12.0, 24.0f32).to_radians();
            let step = span(hash(cell, seed, 62 + 2 * k), 0.014, 0.028);
            p = [p[0] + step * angle.cos(), p[1] + step * angle.sin()];
            out.push(p);
        }
        out
    }

    /// Height (mm) of the corky bark at (around, along) in mm on a stem of radius `radius_m`:
    /// round warts on young stems, broken vertical ridges up to 8 mm on old ones (estimates).
    pub fn cork_mm(around_mm: f32, along_mm: f32, radius_m: f32, seed: u32) -> f32 {
        let old = ((radius_m - 0.03) / 0.05).clamp(0.0, 1.0);
        let bump = |pitch: [f32; 2], half: [f32; 2], keep: u32, stream: u32| {
            // Each column is shifted along the stem, so ridge ends do not line up.
            let cu = (around_mm / pitch[0]).floor();
            let shift = unit(hash([cu as i32 as u32, 0, 0, 0], seed, stream)) * pitch[1];
            let cv = ((along_mm + shift) / pitch[1]).floor();
            let cell = [cu as i32 as u32, cv as i32 as u32, 1, 0];
            if hash(cell, seed, stream) % 1000 >= keep {
                return 0.0;
            }
            let size = span(hash(cell, seed, stream + 1), 0.7, 1.0);
            let u = (around_mm - (cu + 0.5) * pitch[0]) / (half[0] * size);
            let v = (along_mm + shift - (cv + 0.5) * pitch[1]) / (half[1] * size);
            size * (1.0 - u * u - v.powi(4)).max(0.0)
        };
        let warts = 4.0 * bump([18.0, 18.0], [4.5, 4.5], 350, 70);
        let ridges = 8.0 * bump([25.0, 90.0], [9.0, 43.0], 800, 74);
        warts * (1.0 - old) + ridges * old
    }

    // ---- Seasons ----

    /// Dull yellow of turned leaves (estimate from Utah photographs).
    pub const AUTUMN: [f32; 3] = [0.40, 0.300, 0.035];
    /// Half of the Utah photo records of turned leaves lie between days 291 and 319.
    pub const TURN_DOY: f32 = 305.0;

    /// Share of a plant's leaves that have turned on a day of the year. Plants differ by 28
    /// days either side; one plant takes 30 days, green and yellow leaves side by side.
    pub fn turned(a: Address, seed: u32, doy: f32) -> f32 {
        let mid = TURN_DOY + span(hash(a, seed, 80), -28.0, 28.0);
        ((doy - mid) / 30.0 + 0.5).clamp(0.0, 1.0)
    }

    /// Reflectance (upper side) of leaf `leaf` when a share `turned` of the plant has turned.
    /// The leaf itself is green or yellow, not half way.
    pub fn leaf_refl(a: Address, leaf: u32, seed: u32, turned: f32) -> [f32; 3] {
        let cell = [a[0], a[1], a[2] ^ mix(leaf), a[3]];
        let c = if unit(hash(cell, seed, 81)) < turned { AUTUMN } else { LEAF_R };
        let tone = span(hash(cell, seed, 82), 0.85, 1.15);
        c.map(|c| c * tone)
    }

    /// Mean of [`leaf_refl`] over leaves, for far views.
    pub fn mean_leaf_refl(turned: f32) -> [f32; 3] {
        lerp3(LEAF_R, AUTUMN, turned)
    }

    /// Diameter of the single round fruit, 1/4 to 3/8 in (m), and its ripe colours, orange-red
    /// to purple (colours: estimate).
    pub const FRUIT_M: (f32, f32) = (0.0064, 0.0095);
    pub const FRUIT_REFL: [[f32; 3]; 2] = [[0.280, 0.075, 0.025], [0.070, 0.020, 0.025]];
}

pub mod hawthorn {
    use super::*;

    // ---- Entry of `SPECIES` ----

    /// Overlap of 3 to 5 m (river) and 1 to 4 m (black).
    pub const HEIGHT_M: (f32, f32) = (2.0, 5.0);
    pub const CROWN_W_OVER_H: f32 = 1.1; // estimate
    pub const STEMS: (u32, u32) = (3, 7); // estimate
    /// One stem over its height: 6 in at 35 ft.
    pub const STEM_OVER_H: f32 = 0.0142;
    /// All stems together (crown.rs divides by the root of their number): 0.0142 x sqrt(5).
    pub const DBH_OVER_H: f32 = 0.032;
    pub const CROWN_LAI: f32 = 3.0; // estimate
    pub const CROWN_BASE: f32 = 0.12; // estimate
    pub const BLADE_M: f32 = 0.050;
    /// River and black hawthorn (estimates from photographs), and their mean.
    pub const BLADE_W_OF: [f32; 2] = [0.50, 0.68];
    pub const BLADE_W: f32 = 0.545;
    pub const BLADE_AT: f32 = 0.56; // estimate
    /// Measured cherry leaf as a stand-in: same family, no hawthorn spectrum was found.
    pub const LEAF_R: [f32; 3] = [0.066, 0.093, 0.039];
    pub const LEAF_T: [f32; 3] = [0.075, 0.106, 0.004];
    pub const LEAF_REFL: [f32; 3] = [LEAF_R[0] - GLOSS, LEAF_R[1] - GLOSS, LEAF_R[2] - GLOSS];
    pub const LEAF_UNDER: [f32; 3] = [0.110, 0.145, 0.085]; // estimate
    pub const BARK_YOUNG: [f32; 3] = [0.120, 0.075, 0.055]; // estimate
    pub const BARK_OLD: [f32; 3] = [0.115, 0.100, 0.082]; // estimate

    /// Share (per mille) of its full density at an elevation (m), on creek banks only: 5% of
    /// the northern Utah specimens lie under 1,388 m and 5% over 2,213 m.
    pub fn elevation_weight(elevation_m: i32) -> u32 {
        belt(elevation_m, [1250, 1400, 2200, 2500])
    }

    /// Black hawthorn's wider, toothed leaf on a quarter of the plants (estimate).
    pub const BLACK_SHARE: u32 = 250;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Plant {
        pub black: bool,
        pub stems: u32,
        pub height_m: f32,
        pub radius_m: f32,
        /// Below this height the branches are dead, grey and bare (m); 0 on young plants.
        pub bare_below_m: f32,
    }

    pub fn plant(a: Address, seed: u32) -> Plant {
        let mm = pick(hash(a, seed, 101), 2000, 5000);
        let height_m = mm as f32 * 0.001;
        // Every second plant over 3.5 m has a bare skirt (estimate from photographs).
        let bare = mm > 3500 && hash(a, seed, 102) & 1 == 0;
        Plant {
            black: hash(a, seed, 100) % 1000 < BLACK_SHARE,
            stems: pick(hash(a, seed, 103), STEMS.0, STEMS.1),
            height_m,
            radius_m: 0.5 * height_m * CROWN_W_OVER_H * span(hash(a, seed, 104), 0.85, 1.15),
            bare_below_m: if bare { height_m * span(hash(a, seed, 105), 0.25, 0.45) } else { 0.0 },
        }
    }

    /// Mean plan area of the crowns (m^2), for far views and placement.
    pub const MEAN_CROWN_AREA_M2: f32 = 12.45;

    /// Stems clustered at the base, leaning out in all directions.
    pub fn stems(a: Address, seed: u32, p: &Plant) -> Vec<Stem> {
        let turn = std::f32::consts::TAU * unit(hash(a, seed, 106));
        (0..p.stems)
            .map(|k| {
                let r = |s| hash(a, seed, 110 + 8 * k + s);
                let towards = turn + (k as f32 + span(r(0), -0.35, 0.35)) * std::f32::consts::TAU / p.stems as f32;
                let out = p.height_m * span(r(1), 0.015, 0.06);
                let height_m = p.height_m * if k == 0 { 1.0 } else { span(r(2), 0.65, 1.0) };
                Stem {
                    foot: [out * towards.cos(), out * towards.sin()],
                    height_m,
                    base_m: height_m * STEM_OVER_H * span(r(3), 0.75, 1.25),
                    lean: span(r(4), 0.10, 0.60),
                    towards,
                }
            })
            .collect()
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Thorn {
        /// Distance from the start of the shoot (m).
        pub at_m: f32,
        /// 1/2 to 1 in.
        pub length_m: f32,
        /// Angle from the shoot (deg) and around it (rad).
        pub angle_deg: f32,
        pub around: f32,
    }

    /// Thorns on `length_mm` of a shoot: at most one per 100 mm, six per metre (estimate).
    pub fn thorns(a: Address, shoot: u32, length_mm: u32, seed: u32) -> Vec<Thorn> {
        (0..length_mm / 100)
            .filter_map(|k| {
                let cell = [a[0], a[1], a[2] ^ mix(shoot), a[3] ^ mix(k + 1)];
                (hash(cell, seed, 160) % 1000 < 600).then(|| Thorn {
                    at_m: 0.1 * (k as f32 + unit(hash(cell, seed, 161))),
                    length_m: span(hash(cell, seed, 162), 0.0127, 0.0254),
                    angle_deg: span(hash(cell, seed, 163), 60.0, 90.0),
                    around: std::f32::consts::TAU * unit(hash(cell, seed, 164)),
                })
            })
            .collect()
    }

    // ---- Flowers and fruit ----

    /// Clusters per m^2 of crown (estimate).
    pub const CLUSTERS_PER_M2: f32 = 25.0;
    /// White petals with pink to cream anthers, seen as one (estimate).
    pub const FLOWER_REFL: [f32; 3] = [0.66, 0.64, 0.54];

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Cluster {
        pub flowers: u32,
        pub flower_m: f32,
        /// Width of the flat to domed cluster (m).
        pub width_m: f32,
        /// Fruits that ripen from it.
        pub fruits: u32,
        /// 1/3 to 1/2 in.
        pub fruit_m: f32,
    }

    pub fn cluster(a: Address, index: u32, seed: u32) -> Cluster {
        let cell = [a[0], a[1], a[2] ^ mix(index), a[3]];
        let flowers = pick(hash(cell, seed, 170), 8, 20);
        let flower_m = span(hash(cell, seed, 171), 0.010, 0.016);
        Cluster {
            flowers,
            flower_m,
            // Flowers nearly touch: they fill 70% of the cluster's disc.
            width_m: flower_m * (flowers as f32 / 0.7).sqrt(),
            fruits: pick(hash(cell, seed, 172), 2, flowers / 2),
            fruit_m: span(hash(cell, seed, 173), 0.0085, 0.0127),
        }
    }

    /// Day of full flower: day 144 (median of 41 Utah photo records), taken at the median
    /// elevation of the specimens, 1,700 m (estimate), later uphill as chokecherry is.
    pub fn flower_peak_doy(elevation_m: f32) -> f32 {
        144.0 + 0.0244 * (elevation_m - 1700.0)
    }

    /// Share of the clusters in flower.
    pub fn in_flower(doy: f32, elevation_m: f32) -> f32 {
        let t = (doy - flower_peak_doy(elevation_m)) / 9.0;
        (1.0 - t * t).max(0.0)
    }

    /// Fruit colour by date: green, red from mid July to late August, black in September
    /// (dates from photographs, colours estimates).
    pub fn fruit_refl(doy: f32) -> [f32; 3] {
        const GREEN: [f32; 3] = [0.10, 0.15, 0.04];
        const RED: [f32; 3] = [0.200, 0.018, 0.018];
        const BLACK: [f32; 3] = [0.022, 0.009, 0.013];
        let ramp = |from: f32, to: f32| ((doy - from) / (to - from)).clamp(0.0, 1.0);
        lerp3(lerp3(GREEN, RED, ramp(190.0, 211.0)), BLACK, ramp(228.0, 246.0))
    }

    // ---- Autumn and bark ----

    /// Yellow, orange to bronze, red (per mille): 5 and 4 of 9 turned wild plants; the red
    /// tenth is an estimate.
    pub const AUTUMN_SHARE: [u32; 3] = [550, 350, 100];
    /// Gold as in `season.slang`; orange and red are estimates.
    pub const AUTUMN: [[f32; 3]; 3] = [[0.47, 0.310, 0.025], [0.40, 0.160, 0.035], [0.28, 0.060, 0.045]];
    /// Median date of the nine plants.
    pub const TURN_DOY: f32 = 291.0;

    /// Reflectance (upper side) of leaf `leaf`; `turned` 0 green to 1 full colour.
    pub fn leaf_refl(a: Address, leaf: u32, seed: u32, turned: f32) -> [f32; 3] {
        let full = AUTUMN[class(hash(a, seed, 180), &AUTUMN_SHARE)];
        let tone = span(hash([a[0], a[1], a[2] ^ mix(leaf), a[3]], seed, 181), 0.85, 1.15);
        lerp3(LEAF_R, full, turned).map(|c| c * tone)
    }

    /// Mean of [`leaf_refl`] over plants, for far views.
    pub fn mean_leaf_refl(turned: f32) -> [f32; 3] {
        let full = [0, 1, 2].map(|c| (0..3).map(|k| AUTUMN[k][c] * AUTUMN_SHARE[k] as f32 * 0.001).sum());
        lerp3(LEAF_R, full, turned)
    }

    /// Bark by stem radius: red-brown twigs, dark grey old stems (radii: estimate).
    pub fn bark_refl(radius_m: f32) -> [f32; 3] {
        lerp3(BARK_YOUNG, BARK_OLD, ((radius_m - 0.008) / 0.020).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 20_000;

    fn at(i: u32) -> Address {
        [i, i.wrapping_mul(2_654_435_761), 21, 7]
    }

    fn near(a: f32, b: f32, share: f32, what: &str) {
        assert!((a - b).abs() <= share * b.abs(), "{what}: {a} against {b}");
    }

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0u32), |(s, n), x| (s + x as f64, n + 1));
        (s / n as f64) as f32
    }

    /// DeBolt and McCune 1995: 3.9 m and 13.6 cm at 50 years.
    #[test]
    fn hackberry_growth_gives_the_measured_tree_at_fifty_years() {
        let (h, d) = hackberry::mean_size(50.0);
        near(h, 3.9, 0.01, "height");
        near(d, 0.136, 0.01, "diameter");
    }

    /// Mean of all measured dominant trees, 5 m and 18 cm, over the stands per position
    /// (draw 30, toe 17, rocky draw 15, lower and broken lower slope 42, mid 28, talus 13;
    /// table 3, two counts unreadable in the scan and set by us).
    #[test]
    fn mean_hackberry_is_the_measured_one() {
        let stands = [30.0, 17.0, 15.0, 42.0, 28.0, 12.0, 13.0f32];
        let (mut h, mut d) = (0.0, 0.0);
        for (s, w) in hackberry::SITES.into_iter().zip(stands) {
            let p: Vec<_> = (0..N).map(|i| hackberry::plant(at(i), 1, s)).collect();
            h += w / 157.0 * mean(p.iter().map(|p| p.height_m));
            d += w / 157.0 * mean(p.iter().map(|p| p.base_m));
            assert!(p.iter().all(|p| (1.2..=12.0).contains(&p.height_m)));
        }
        near(h, 5.0, 0.08, "mean height");
        near(d, 0.18, 0.08, "mean diameter");
        near(0.5 * (hackberry::HEIGHT_M.0 + hackberry::HEIGHT_M.1), 5.0, 0.01, "entry's mean height");
        near(hackberry::DBH_OVER_H, 0.18 / 5.0, 0.01, "entry's diameter");
    }

    /// The median height scaled to 50 years is the site index of table 3.
    #[test]
    fn hackberry_sites_follow_their_index() {
        for (s, want) in hackberry::SITES.into_iter().zip([5.5, 4.1, 3.8, 3.7, 3.2, 3.0, 2.95]) {
            let mut v: Vec<f32> = (0..N)
                .map(|i| {
                    let p = hackberry::plant(at(i), 1, s);
                    p.height_m * hackberry::mean_size(50.0).0 / hackberry::mean_size(p.age as f32).0
                })
                .collect();
            v.sort_by(f32::total_cmp);
            near(v[N as usize / 2], want, 0.03, "height at 50 years");
        }
    }

    #[test]
    fn hackberry_stem_counts_match_shelter() {
        for (s, want) in [(hackberry::Site::RockyDraw, 1.4), (hackberry::Site::MidSlope, 2.5)] {
            near(mean((0..N).map(|i| hackberry::plant(at(i), 1, s).stems as f32)), want, 0.03, "stems");
        }
        for i in 0..2000 {
            let p = hackberry::plant(at(i), 1, hackberry::Site::MidSlope);
            let s = hackberry::stems(at(i), 1, &p);
            assert_eq!(s.len() as u32, p.stems);
            assert!(s[0].height_m == p.height_m && s.iter().all(|q| q.base_m <= p.base_m && q.lean < 0.61));
        }
    }

    #[test]
    fn far_areas_are_the_near_means() {
        use std::f32::consts::PI;
        for s in hackberry::SITES {
            let got = mean((0..N).map(|i| PI * hackberry::plant(at(i), 1, s).radius_m.powi(2)));
            near(hackberry::mean_crown_area_m2(s), got, 0.03, "hackberry crown area");
        }
        let got = mean((0..N).map(|i| PI * hawthorn::plant(at(i), 1).radius_m.powi(2)));
        near(hawthorn::MEAN_CROWN_AREA_M2, got, 0.03, "hawthorn crown area");
        // The lopsided outline keeps its plan area at the widest level.
        for i in 0..1000 {
            let p = hackberry::plant(at(i), 1, hackberry::Site::Talus);
            let up = hackberry::CROWN_BASE + 0.6 * (1.0 - hackberry::CROWN_BASE);
            let r2 = mean((0..64).map(|k| hackberry::crown_radius(at(i), 1, &p, k as f32 * PI / 32.0, up).powi(2)));
            near(r2, p.radius_m.powi(2), 0.01, "plan area");
            assert_eq!(hackberry::crown_radius(at(i), 1, &p, 0.0, 0.05), 0.0);
        }
    }

    #[test]
    fn far_colours_are_the_near_means() {
        for t in [0.0, 0.5, 1.0] {
            for c in 0..3 {
                let a = mean((0..5 * N).map(|i| hackberry::leaf_refl(at(i / 4), i, 1, t)[c]));
                near(a, hackberry::mean_leaf_refl(t)[c], 0.03, "hackberry leaf");
                let b = mean((0..5 * N).map(|i| hawthorn::leaf_refl(at(i / 4), i, 1, t)[c]));
                near(b, hawthorn::mean_leaf_refl(t)[c], 0.03, "hawthorn leaf");
            }
        }
        for (r, t, u) in [
            (hackberry::LEAF_R, hackberry::LEAF_T, hackberry::LEAF_UNDER),
            (hawthorn::LEAF_R, hawthorn::LEAF_T, hawthorn::LEAF_UNDER),
        ] {
            assert!((0..3).all(|c| r[c] > GLOSS && r[c] + t[c] < 1.0 && u[c] > r[c]));
        }
    }

    /// Utah photo records: middle half of the turned plants between days 291 and 319; green on
    /// day 268, when maples and aspens turn.
    #[test]
    fn hackberry_turns_five_weeks_after_the_maples() {
        let half = |doy: f32| (0..N).filter(|&i| hackberry::turned(at(i), 1, doy) >= 0.5).count() as f32 / N as f32;
        assert!((half(291.0) - 0.25).abs() < 0.05 && (half(305.0) - 0.5).abs() < 0.02 && (half(319.0) - 0.75).abs() < 0.05);
        assert!(mean((0..N).map(|i| hackberry::turned(at(i), 1, 268.5))) < 0.02);
    }

    #[test]
    fn elevation_belts_match_the_specimens() {
        for (w, lo, mid, hi, none) in [
            (hackberry::elevation_weight as fn(i32) -> u32, 1280, 1567, 1658, 1830),
            (hawthorn::elevation_weight, 1388, 1700, 2213, 2600),
        ] {
            assert!(w(mid) == 1000 && w(lo) > 500 && w(hi) > 500 && w(none) == 0 && w(1000) == 0);
        }
    }

    #[test]
    fn hawthorn_plants_match_the_table() {
        let p: Vec<_> = (0..N).map(|i| hawthorn::plant(at(i), 1)).collect();
        assert!(p.iter().all(|p| (2.0..=5.0).contains(&p.height_m) && (3..=7).contains(&p.stems) && p.bare_below_m < 0.46 * p.height_m));
        near(mean(p.iter().map(|p| p.height_m)), 3.5, 0.02, "mean height");
        near(mean(p.iter().map(|p| p.black as u32 as f32)), 0.25, 0.05, "share of black hawthorn");
        near(0.75 * hawthorn::BLADE_W_OF[0] + 0.25 * hawthorn::BLADE_W_OF[1], hawthorn::BLADE_W, 0.01, "blade width");
        let thick = mean((0..2000).flat_map(|i| hawthorn::stems(at(i), 1, &hawthorn::plant(at(i), 1))).map(|s| s.base_m / s.height_m));
        near(thick, 0.152 / 10.7, 0.03, "stem over height");
        near(hawthorn::DBH_OVER_H, thick * 5f32.sqrt(), 0.03, "entry's diameter");
    }

    #[test]
    fn thorns_and_clusters_match_the_floras() {
        let t: Vec<_> = (0..N).flat_map(|i| hawthorn::thorns(at(i), i, 1000, 1)).collect();
        near(t.len() as f32 / N as f32, 6.0, 0.02, "thorns per metre");
        assert!(t.iter().all(|t| (0.0127..=0.0254).contains(&t.length_m) && t.at_m <= 1.0));
        for i in 0..N {
            let c = hawthorn::cluster(at(i), i, 1);
            assert!((8..=20).contains(&c.flowers) && c.fruits >= 2 && 2 * c.fruits <= c.flowers);
            assert!((0.0064..=0.0191).contains(&c.flower_m) && (0.0084..=0.0127).contains(&c.fruit_m));
            assert!((0.03..=0.09).contains(&c.width_m), "cluster {}", c.width_m);
        }
        let red = |doy: f32| { let c = hawthorn::fruit_refl(doy); c[0] / c[1] };
        assert!(red(100.0) < 1.0 && red(220.0) > 8.0 && hawthorn::fruit_refl(250.0)[0] < 0.03);
        assert!(hawthorn::in_flower(144.0, 1700.0) == 1.0 && hawthorn::in_flower(200.0, 1700.0) == 0.0);
    }

    #[test]
    fn twigs_zigzag_and_old_bark_is_ridged() {
        for i in 0..1000 {
            let t = hackberry::twig(at(i), 3, 1);
            assert!((7..=13).contains(&t.len()));
            for w in t.windows(3) {
                let turn = (w[1][1] - w[0][1]) * (w[2][1] - w[1][1]);
                assert!(turn < 0.0, "twig {i} runs straight");
            }
        }
        // A 200 x 400 mm patch: share of bark raised, on an old and on a young stem.
        let cover = |r: f32| (0..320_000u32).filter(|i| hackberry::cork_mm((i % 400) as f32 * 0.5, (i / 400) as f32 * 0.5, r, 5) > 0.5).count() as f32 / 320_000.0;
        let (old, young) = (cover(0.10), cover(0.02));
        assert!((0.25..=0.55).contains(&old) && (0.02..=0.10).contains(&young), "ridges {old}, warts {young}");
    }

    #[test]
    fn the_same_address_gives_the_same_plant() {
        for i in 0..500 {
            let p = hackberry::plant(at(i), 9, hackberry::Site::Talus);
            assert_eq!(p, hackberry::plant(at(i), 9, hackberry::Site::Talus));
            assert_eq!(hackberry::stems(at(i), 9, &p), hackberry::stems(at(i), 9, &p));
            assert_eq!(hawthorn::thorns(at(i), 1, 900, 9), hawthorn::thorns(at(i), 1, 900, 9));
        }
        assert_ne!(hawthorn::plant(at(1), 9), hawthorn::plant(at(1), 10));
        // Pinned: a change of the hash or the tables moves every plant.
        let (c, h) = (hackberry::plant(at(3), 1, hackberry::Site::MidSlope), hawthorn::plant(at(3), 1));
        assert_eq!((c.age, c.stems, h.stems, h.black), (34, 2, 4, false));
    }
}
