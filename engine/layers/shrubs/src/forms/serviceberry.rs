//! Saskatoon serviceberry (*Amelanchier alnifolia*) and Utah serviceberry (*A. utahensis*).
//! Numbers, sources and what is only an estimate: `docs/research/species/serviceberry.md`.
//! The constants carry the kind; the functions give what they cannot: one plant from its
//! address (vase of stems, crown width that does not grow with height) and the calendar by
//! elevation. What exists comes from integer hashing only (hard rule 3).

use crate::kinds::*;

pub const SASKATOON: ShrubKind = ShrubKind {
    name: "Saskatoon serviceberry",
    height_m: [1.2, 2.4, 4.0],
    width: 0.64,
    foot: 0.15,
    lobes: 9,
    lobe_r: 0.36,
    lobe_flat: 1.3,
    stems: 10,
    stem_r: 0.006,
    spread: 0.25,
    crook: 0.25,
    bark: [0.180, 0.160, 0.140],
    leaf: Leaf::Oval,
    leaf_m: [0.035, 0.027],
    leaf_up: 0.2,
    lai: 2.5,
    refl: [0.070, 0.099, 0.039],
    trans: [0.075, 0.106, 0.004],
    days: [116.0, 154.0, 275.0, 300.0],
    autumn: [0.436, 0.265, 0.030],
    accent: [0.60, 0.60, 0.55],
    accent_share: 0.15,
    accent_days: [127.0, 141.0],
    clonal: true,
    share: [0.020, 0.020, 0.005, 0.010, 0.030, 0.030],
    elev_m: [1300.0, 1750.0, 2450.0, 2900.0],
    north: 0.1,
};

pub const UTAH: ShrubKind = ShrubKind {
    name: "Utah serviceberry",
    height_m: [0.9, 1.7, 2.9],
    width: 0.90,
    foot: 0.08,
    lobes: 13,
    lobe_r: 0.32,
    lobe_flat: 0.9,
    stems: 14,
    stem_r: 0.006,
    spread: 0.35,
    crook: 0.6,
    leaf_m: [0.021, 0.017],
    leaf_up: 0.2,
    lai: 1.8,
    refl: [0.067, 0.085, 0.039],
    trans: [0.065, 0.082, 0.004],
    days: [106.0, 144.0, 275.0, 300.0],
    autumn: [0.40, 0.20, 0.040],
    accent_share: 0.15,
    accent_days: [117.0, 131.0],
    clonal: false,
    share: [0.035, 0.015, 0.025, 0.020, 0.013, 0.010],
    elev_m: [1000.0, 1450.0, 2100.0, 2750.0],
    north: -0.2,
    ..SASKATOON
};

/// Elevation the days of a `ShrubKind` are given at (m).
const DAYS_AT_M: f32 = 1700.0;

/// Days later than at 1,700 m: leaf-out and bloom, and the turn of the leaves. Bloom from dated
/// local records (4.0 +- 0.6 and 3.6 +- 0.7 days per 100 m); autumn as the fitted oak and maple.
pub fn day_shift(k: &ShrubKind, elev_m: f32) -> [f32; 2] {
    let hm = (elev_m - DAYS_AT_M) / 100.0;
    [hm * if k.clonal { 4.0 } else { 3.6 }, hm * -0.85]
}

/// PCG3D, bit for bit `stw_procgen_core::noise::pcg3d`.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let mix = |v: &mut [u32; 3]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    };
    mix(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    mix(&mut v);
    v
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height (m) at quantile `u`: straight pieces through the 10th and 90th percentile, the middle
/// set so that the mean is the table's.
pub fn height(k: &ShrubKind, u: f32) -> f32 {
    let [a, mean, b] = k.height_m;
    let (lo, hi) = (0.7 * a, 1.25 * b);
    let mid = (mean - 0.25 * (a + b) - 0.05 * (lo + hi)) / 0.4;
    let p = [(0.0, lo), (0.1, a), (0.5, mid), (0.9, b), (1.0, hi)];
    let i = (0..3).find(|&i| u < p[i + 1].0).unwrap_or(3);
    p[i].1 + (p[i + 1].1 - p[i].1) * (u - p[i].0) / (p[i + 1].0 - p[i].0)
}

/// Mean crown width (m) of a plant this tall. Saskatoon: 1.25 to 1.40 m at every height from 1.3
/// to 3.8 m (measured plants), so tall ones are narrow. Utah: as wide as `width` says.
pub fn crown_width(k: &ShrubKind, h: f32) -> f32 {
    if k.clonal { 1.32f32.min(h) } else { k.width * h }
}

/// Crown radius over the widest one, at `t` of the height: the vase, widest at two thirds.
pub fn outline(k: &ShrubKind, t: f32) -> f32 {
    if t < k.foot || t > 1.0 {
        return 0.0;
    }
    if t < 0.66 { 0.45 + 0.55 * step(k.foot, 0.66, t) } else { (1.0 - ((t - 0.66) / 0.34).powi(2)).max(0.0).sqrt() }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Where it leaves the ground (m from the plant's centre) and where it ends (m, z up).
    pub foot: [f32; 2],
    pub tip: [f32; 3],
    /// Radius at the ground (m).
    pub r: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plant {
    pub h: f32,
    pub width: f32,
    pub stems: Vec<Stem>,
}

/// The plant at an integer address. Its stems fan out: the outer they rise, the more they lean.
pub fn plant(k: &ShrubKind, at: [i32; 3], seed: u32) -> Plant {
    let hs = pcg3d([at[0] as u32 ^ seed, at[1] as u32, at[2] as u32 ^ k.stems]);
    let h = height(k, unit(hs[0]));
    let width = crown_width(k, h) * (0.8 + 0.4 * unit(hs[1]));
    let n = k.stems * 3 / 5 + hs[2] % (k.stems * 4 / 5 + 1);
    let stems = (0..n)
        .map(|i| {
            let a = pcg3d([hs[0] ^ i, hs[1], hs[2]]);
            let q = ((i as f32 + 0.5) / n as f32).sqrt();
            let az = 2.399_963 * i as f32 + 0.7 * (unit(a[0]) - 0.5) + std::f32::consts::TAU * unit(hs[2]);
            let (r0, r1) = (0.5 * width * k.spread * q, 0.5 * width * 0.9 * q);
            let z = h * (1.0 - 0.28 * q * q) * (0.9 + 0.1 * unit(a[1]));
            Stem { foot: [r0 * az.cos(), r0 * az.sin()], tip: [r1 * az.cos(), r1 * az.sin(), z], r: k.stem_r * h * (0.6 + 0.8 * unit(a[2])) }
        })
        .collect();
    Plant { h, width, stems }
}

/// Mean height (m) and mean crown area (m^2) of the kind, without drawing a plant.
pub fn mean_size(k: &ShrubKind) -> [f32; 2] {
    let n = 2000;
    let (mut h, mut a) = (0.0, 0.0);
    for i in 0..n {
        let x = height(k, (i as f32 + 0.5) / n as f32);
        h += x;
        // the width's jitter, uniform on 0.8 to 1.2, has a mean square of 1 + 0.4^2 / 12
        a += std::f32::consts::FRAC_PI_4 * crown_width(k, x).powi(2) * (1.0 + 0.16 / 12.0);
    }
    [h / n as f32, a / n as f32]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spray {
    Bare,
    Green,
    Turned,
    Flower,
}

/// Shares of the crown that are bare, green, turned and in flower, at a day and elevation.
pub fn season(k: &ShrubKind, day: f32, elev_m: f32) -> [f32; 4] {
    let [spring, autumn] = day_shift(k, elev_m);
    let (s, a) = (day - spring, day - autumn);
    let out = step(k.days[0], k.days[1], s);
    let turned = step(k.days[2] - 8.0, k.days[2] + 8.0, a);
    let kept = 1.0 - step(k.days[3] - 17.0, k.days[3] + 17.0, a);
    let [b0, b1] = k.accent_days;
    let flower = k.accent_share * step(b0 - 3.0, b0 + 3.0, s) * (1.0 - step(b1 - 3.0, b1 + 3.0, s));
    let leaf = (1.0 - flower) * out * kept;
    [1.0 - flower - leaf, leaf * (1.0 - turned), leaf * turned, flower]
}

/// What spray `i` of a crown shows: thresholds in 1/65536 of a hash, twin of `season`.
pub fn spray(k: &ShrubKind, plant_hash: u32, i: u32, day: f32, elev_m: f32) -> Spray {
    let s = season(k, day, elev_m).map(|x| (x * 65_536.0).round() as u32);
    let h = pcg3d([plant_hash, i, 0x5e]) [1] >> 16;
    if h < s[3] {
        Spray::Flower
    } else if h < s[3] + s[2] {
        Spray::Turned
    } else if h < s[3] + s[2] + s[1] {
        Spray::Green
    } else {
        Spray::Bare
    }
}

fn colour(k: &ShrubKind, s: Spray) -> [f32; 3] {
    match s {
        Spray::Bare => k.bark,
        Spray::Green => k.refl,
        Spray::Turned => k.autumn,
        Spray::Flower => k.accent,
    }
}

/// Mean surface reflectance of the crown (no shadows), for far views.
pub fn mean_colour(k: &ShrubKind, day: f32, elev_m: f32) -> [f32; 3] {
    let s = season(k, day, elev_m);
    let c = [Spray::Bare, Spray::Green, Spray::Turned, Spray::Flower].map(|x| colour(k, x));
    std::array::from_fn(|j| (0..4).map(|i| s[i] * c[i][j]).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [&ShrubKind; 2] = [&SASKATOON, &UTAH];

    fn plants(k: &ShrubKind) -> Vec<Plant> {
        (0..4000).map(|i| plant(k, [i, i * 7 - 9000, 3 * i + 1], 0x5e41)).collect()
    }
    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol * b.abs()
    }

    #[test]
    fn hash_is_the_engines() {
        // stw_procgen_core::noise::pcg3d([1, 2, 3])
        assert_eq!(pcg3d([1, 2, 3]), [4204755366, 1223881804, 1500469937]);
    }

    #[test]
    fn heights_and_widths_are_the_tables() {
        for (k, h_max, w_max) in [(&SASKATOON, 8.0, 2.0), (&UTAH, 4.6, 4.6)] {
            let p = plants(k);
            let mut h: Vec<f32> = p.iter().map(|p| p.h).collect();
            h.sort_by(f32::total_cmp);
            let mean = h.iter().sum::<f32>() / h.len() as f32;
            let q = [h[h.len() / 10], mean, h[h.len() * 9 / 10]];
            for (i, q) in q.iter().enumerate() {
                assert!(near(*q, k.height_m[i], 0.04), "{} {i}: {q} for {}", k.name, k.height_m[i]);
            }
            assert!(h[0] > 0.5 && h[h.len() - 1] < h_max);
            assert!(p.iter().all(|p| p.width < w_max && p.width <= 1.2 * p.h));
            let ratio = p.iter().map(|p| p.width / p.h).sum::<f32>() / p.len() as f32;
            assert!(near(ratio, k.width, 0.03), "{} width over height {ratio}", k.name);
        }
    }

    /// FEIS, Fish Creek: 3.78 m tall and 1.25 m wide; after fires 1.83 and 1.40, 1.62 and 1.34, 1.34 and 1.28.
    #[test]
    fn saskatoon_width_follows_the_measured_plants() {
        for (h, w) in [(3.78, 1.25), (1.83, 1.40), (1.62, 1.34), (1.34, 1.28)] {
            assert!(near(crown_width(&SASKATOON, h), w, 0.08));
        }
    }

    #[test]
    fn stems_make_a_vase() {
        for k in KINDS {
            let (mut n, mut lean) = (0, 0.0);
            let p = plants(k);
            for p in &p {
                assert!(p.stems.len() as u32 >= k.stems * 3 / 5 && p.stems.len() as u32 <= k.stems * 7 / 5);
                n += p.stems.len();
                for s in &p.stems {
                    let (a, b) = (s.foot[0].hypot(s.foot[1]), s.tip[0].hypot(s.tip[1]));
                    assert!(b > a && b <= 0.5 * p.width && a <= 0.5 * p.width * k.spread);
                    assert!(s.tip[2] <= p.h && s.tip[2] > 0.6 * p.h && s.r > 0.002 && s.r < 0.05);
                    lean += ((b - a) / s.tip[2]).atan().to_degrees();
                }
            }
            assert!(near(n as f32 / p.len() as f32, k.stems as f32, 0.05), "{} stems", k.name);
            let lean = lean / n as f32;
            assert!((5.0..30.0).contains(&lean), "{} leans {lean}", k.name);
        }
        let w: Vec<f32> = (0..=100).map(|i| outline(&SASKATOON, i as f32 / 100.0)).collect();
        let top = w.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert!((55..75).contains(&top) && w[20] < 0.65 && w[100] < 0.01);
    }

    #[test]
    fn same_address_same_plant() {
        for k in KINDS {
            assert_eq!(plant(k, [4, -5, 6], 7), plant(k, [4, -5, 6], 7));
            assert_ne!(plant(k, [4, -5, 6], 7), plant(k, [4, -5, 7], 7));
        }
    }

    /// Bloom at the dates of the local records, two weeks long, earlier than the leaves are full,
    /// and gone by the time they turn.
    #[test]
    fn calendar_follows_the_records() {
        for (k, at, per_100, sd) in [(&SASKATOON, 138.3, 4.0, 0.64), (&UTAH, 127.8, 3.6, 0.66)] {
            for z in [1500.0f32, 1800.0, 2300.0] {
                let mid = at + per_100 * (z - 1800.0) / 100.0;
                let f = |d: f32| season(k, d, z)[3];
                let days: Vec<f32> = (200..=1000).map(|i| i as f32 * 0.25).filter(|&d| f(d) > 0.5 * k.accent_share).collect();
                let (a, b) = (days[0], days[days.len() - 1]);
                assert!((0.5 * (a + b) - mid).abs() < 1.0 + sd * (z - 1800.0).abs() / 100.0, "{} {z}: {a} to {b}, records {mid}", k.name);
                assert!((12.0..16.0).contains(&(b - a)));
            }
            assert!(season(k, 185.0, 1700.0)[1] > 0.99 && season(k, 40.0, 1700.0)[0] == 1.0 && season(k, 340.0, 1700.0)[0] == 1.0);
        }
    }

    #[test]
    fn far_means_are_the_near_means() {
        for k in KINDS {
            let p = plants(k);
            let n = p.len() as f32;
            let [h, a] = mean_size(k);
            assert!(near(p.iter().map(|p| p.h).sum::<f32>() / n, h, 0.03));
            assert!(near(p.iter().map(|p| std::f32::consts::FRAC_PI_4 * p.width * p.width).sum::<f32>() / n, a, 0.03), "{} area {a}", k.name);
            for (day, z) in [(80.0, 1700.0), (134.0, 1700.0), (124.0, 1700.0), (190.0, 2200.0), (276.0, 1700.0), (300.0, 2000.0)] {
                let mut c = [0.0f32; 3];
                let m = 60_000;
                for i in 0..m {
                    let x = colour(k, spray(k, i / 200, i % 200, day, z));
                    (0..3).for_each(|j| c[j] += x[j] / m as f32);
                }
                let far = mean_colour(k, day, z);
                assert!((0..3).all(|j| near(c[j], far[j], 0.03)), "{} day {day}: near {c:?} far {far:?}", k.name);
            }
        }
    }

    /// Leaf against cherry leaf (measured, 0.066 / 0.093 / 0.039), as the local photos have it, each
    /// ratio within two standard errors: luminance, G/R, B/G.
    #[test]
    fn leaf_colour_is_the_photos_ratio_to_cherry() {
        let f = |c: [f32; 3]| [0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2], c[1] / c[0], c[2] / c[1]];
        let cherry = f([0.066, 0.093, 0.039]);
        for (k, ratio, se) in [(&SASKATOON, [1.06, 1.004, 0.941], [0.10, 0.055, 0.10]), (&UTAH, [0.936, 0.901, 1.095], [0.06, 0.04, 0.10])] {
            let c = f(k.refl);
            for (i, q) in q.iter().enumerate() {
                assert!((c[i] / cherry[i] - ratio[i]).abs() < 2.0 * se[i], "{} {i}: {}", k.name, c[i] / cherry[i]);
            }
        }
    }

    /// Both kinds together: the genus share of the shrub cover per community (table file).
    #[test]
    fn shares_add_to_the_genus() {
        for (i, genus) in [0.055, 0.034, 0.030, 0.030, 0.043, 0.040].into_iter().enumerate() {
            assert!((SASKATOON.share[i] + UTAH.share[i] - genus).abs() < 0.002, "community {i}");
        }
    }
}
