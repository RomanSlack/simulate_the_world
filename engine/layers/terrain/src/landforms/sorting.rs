//! One law for the size of the stones that lie on the ground (bind-sorting). Every landform that fills
//! `Relief::d50` and every reader that draws stones takes it from here, so they agree at their borders.
//!
//! Sizes are b axes in metres. A size mix is lognormal by share of the surface, as a grid count sees it.
//! No hashes: this says how large and how many, never which stone exists.
//! Tables, sources and what misses: `docs/research/landforms/sorting.md`.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::Ground;

/// Wind and sheet wash carry off what is finer than this, m. Best of 2, 3 and 4 mm on Denny's pavements.
pub const LAG_CUT: f32 = 0.003;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stones {
    /// Median of the stones, m, and the standard deviation of ln(size).
    pub d50: f32,
    pub sigma: f32,
    /// Share of the ground they cover. The rest is fine earth.
    pub cover: f32,
}

/// Share of a normal distribution above `z`, within 0.0002 (Bowling and others 2009).
fn above(z: f32) -> f32 { 1.0 / (1.0 + (0.07056 * z * z * z + 1.5976 * z).exp()) }
/// The `z` with share `p` above it, within 0.01 for `p` from 0.02 to 0.98 (Tukey's lambda).
fn quantile(p: f32) -> f32 { 4.91 * ((1.0 - p).powf(0.14) - p.powf(0.14)) }

impl Stones {
    /// Share of the ground under stones larger than `d`.
    pub fn over(&self, d: f32) -> f32 { self.cover * above((d / self.d50).ln() / self.sigma) }
    /// Share of the ground under stones from `lo` to `hi`: the cover of one size class.
    pub fn share(&self, lo: f32, hi: f32) -> f32 { self.over(lo) - self.over(hi) }
    /// What stays when everything finer than `cut` is carried off: coarser, better sorted, closed up.
    pub fn lag(&self, cut: f32) -> Stones {
        let left = above((cut / self.d50).ln() / self.sigma);
        let (mid, high) = (quantile(0.5 * left), quantile(0.1587 * left));
        Stones { d50: self.d50 * (self.sigma * mid).exp(), sigma: self.sigma * (high - mid), cover: self.cover.max(0.84) }
    }
}

/// How far down a talus slope, 0 under the wall to 1 at the toe, from the share `t` of the way down.
/// Sizes stay fine over the upper half and grow in the lower.
pub fn foot_from_distance(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t }
/// The same from the rise over run: talus is concave, 35 degrees to halfway and 14 at the toe.
pub fn foot_from_slope(slope: f32) -> f32 { ((0.70 - slope) / 0.45).clamp(0.0, 1.0) }

/// Fallen rock below a wall of `supply`.
pub fn talus(supply: Ground, foot: f32) -> Stones {
    let (top, toe) = match supply {
        Ground::Granite => (0.105_f32, 0.72_f32),
        Ground::Limestone | Ground::Shale => (0.065, 0.23),
        _ => (0.13, 0.48),
    };
    Stones { d50: top * (toe / top).powf(foot), sigma: 0.70, cover: 0.94 }
}

/// Alluvial fan, apex to toe: size goes with the slope, since floods run about equally deep down it.
pub fn fan(slope: f32) -> Stones {
    let s = slope.clamp(0.01, 0.21);
    Stones { d50: 0.064 * s / 0.123, sigma: 1.33, cover: (0.16 + 0.44 * (s - 0.044) / 0.079).clamp(0.05, 0.60) }
}

/// Bed of a creek that drains `area` m2: coarser where it is large and where it is steep. A fit on 33
/// reaches in Idaho, held inside the sizes measured there. The size a flood can just move (Lamb and others
/// 2008) does worse there than one size for all.
pub fn creek(area: f32, slope: f32) -> Stones {
    let d = 0.096 * (area / 2.59e6).powf(0.365) * slope.max(1e-4).powf(0.40);
    Stones { d50: d.clamp(0.023, 0.207), sigma: 0.69, cover: 0.95 }
}

/// Till, unsorted: `old` 0 on the last glaciation's moraines, 1 on older ones.
pub fn till(old: f32) -> Stones { Stones { d50: 0.18, sigma: 0.88, cover: 0.45 - 0.25 * old.clamp(0.0, 1.0) } }

/// Ordinary soil on a slope, where no landform speaks: gravel and cobbles, more of them where it is steep.
pub fn hillslope(slope: f32) -> Stones {
    Stones { d50: 0.039, sigma: 1.53, cover: (0.023 + 0.162 * (100.0 * slope).max(1.0).ln()).min(0.70) }
}

/// Ground where landforms meet, by weight, with [`hillslope`] filling what they leave. Sizes mix as
/// ratios, and the mix is wider than its parts. A form that says nothing (`d50` 0) does not count.
/// The filling grows late (fourth power): talus still has its toe blocks where its relief fades out.
pub fn mix(parts: &[(f32, Stones)], slope: f32) -> Stones {
    let said = |p: &&(f32, Stones)| p.0 > 0.0 && p.1.d50 > 0.0;
    let rest = (1.0 - parts.iter().filter(said).map(|p| p.0).sum::<f32>()).max(0.0).powi(4);
    let (mut w, mut m, mut v, mut c) = (0.0, 0.0, 0.0, 0.0);
    for (k, s) in parts.iter().filter(said).copied().chain([(rest, hillslope(slope))]) {
        let l = s.d50.ln();
        w += k;
        m += k * l;
        v += k * (s.sigma * s.sigma + l * l);
        c += k * s.cover;
    }
    Stones { d50: (m / w).exp(), sigma: (v / w - (m / w) * (m / w)).max(0.0).sqrt(), cover: c / w }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Law over measurement: (bias, scatter), both as factors.
    fn misfit(pairs: impl Iterator<Item = (f32, f32)>) -> (f32, f32) {
        let e: Vec<f32> = pairs.map(|(law, seen)| (law / seen).ln()).collect();
        let n = e.len() as f32;
        ((e.iter().sum::<f32>() / n).exp(), (e.iter().map(|x| x * x).sum::<f32>() / n).sqrt().exp())
    }
    fn check(name: &str, m: (f32, f32), bias: f32, scatter: f32) {
        println!("{name}: bias x{:.2}, scatter x{:.2}", m.0, m.1);
        assert!(m.0.ln().abs() <= bias.ln() && m.1 <= scatter, "{name}: {m:?}");
    }
    fn tenth(k: usize) -> f32 { (k as f32 + 0.5) / 10.0 }

    // Sundial talus, Lake Blanche, tenths from wall to toe (scout-talusfans, lidar, calibrated roughness).
    const SUNDIAL_DEG: [f32; 10] = [35.0, 35.0, 35.0, 34.0, 31.0, 28.0, 26.0, 25.0, 22.0, 17.0];
    const SUNDIAL_M: [f32; 10] = [0.15, 0.13, 0.13, 0.11, 0.21, 0.22, 0.26, 0.32, 0.31, 0.37];
    const SUNDIAL_30: [f32; 10] = [0.10, 0.09, 0.09, 0.07, 0.30, 0.31, 0.41, 0.52, 0.50, 0.60];
    // Gray 1971, table 6.3, mean b axis in cm from foot to top: two igneous and two metasediment cones.
    const GRAY: [(Ground, [f32; 10]); 4] = [
        (Ground::Granite, [53.0, 33.0, 23.0, 15.0, 13.0, 12.0, 16.0, 12.0, 13.0, 9.0]),
        (Ground::Granite, [65.0, 52.0, 46.0, 46.0, 20.0, 15.0, 15.0, 11.0, 10.0, 12.0]),
        (Ground::Shale, [23.0, 16.0, 16.0, 10.0, 7.0, 9.0, 8.0, 7.0, 7.0, 6.0]),
        (Ground::Shale, [19.0, 19.0, 11.0, 9.0, 10.0, 9.0, 8.0, 7.0, 6.0, 8.0]),
    ];
    // Denny 1965, USGS PP 466, table 7: slope in feet per mile, mean size in mm, apex to toe.
    const SHADOW: [(f32, f32); 13] = [(800.0, 32.0), (500.0, 17.0), (650.0, 13.0), (592.0, 14.0), (245.0, 6.0), (218.0, 8.5),
        (224.0, 6.0), (183.0, 8.5), (243.0, 5.2), (163.0, 5.6), (146.0, 4.9), (111.0, 3.2), (70.0, 2.3)];
    const ALKALI: [(f32, f32); 7] = [(429.0, 21.0), (475.0, 30.0), (483.0, 21.0), (423.0, 10.5), (267.0, 9.2), (137.0, 5.6), (83.0, 2.4)];
    const BAT: [(f32, f32); 12] = [(345.0, 12.0), (400.0, 9.8), (348.0, 8.0), (400.0, 14.0), (400.0, 8.0), (313.0, 14.0),
        (368.0, 5.6), (316.0, 7.4), (237.0, 8.0), (240.0, 5.6), (171.0, 4.0), (174.0, 2.6)];
    /// Desert washes are finer than Wasatch fans: Shadow Mountain has 0.160 m per unit slope, ours 0.52.
    const DESERT: f32 = 0.160 / (0.064 / 0.123);
    // Same table: miles from the divide, mean size of the desert pavement in mm.
    const PAVEMENT: [(f32, f32); 13] = [(1.31, 18.5), (1.72, 22.5), (2.46, 22.0), (2.69, 9.8), (3.30, 15.0), (3.34, 12.0), (4.08, 10.5),
        (3.87, 16.0), (4.23, 13.0), (4.87, 9.2), (5.08, 12.0), (5.76, 9.8), (6.23, 4.0)];
    // King and others 2004, RMRS-GTR-131, table 1: drainage area in square miles, slope, surface D50 in mm.
    const IDAHO: [(f32, f32, f32); 33] = [(137.0, 0.0091, 119.0), (17.8, 0.0299, 95.0), (832.0, 0.0038, 76.0), (16.5, 0.0146, 74.0),
        (216.0, 0.0040, 190.0), (5.99, 0.0509, 28.0), (1180.0, 0.0023, 126.0), (1040.0, 0.0041, 146.0), (1290.0, 0.0005, 95.0),
        (93.9, 0.0066, 61.0), (6240.0, 0.0019, 96.0), (811.0, 0.0034, 104.0), (1910.0, 0.0021, 173.0), (449.0, 0.0040, 110.0),
        (329.0, 0.0025, 38.0), (71.6, 0.0100, 43.0), (21.8, 0.0153, 66.0), (149.0, 0.0040, 40.0), (22.6, 0.0320, 180.0),
        (10.8, 0.0105, 27.0), (0.497, 0.0718, 23.0), (42.2, 0.0233, 40.0), (113.0, 0.0207, 207.0), (62.6, 0.0268, 102.0),
        (41.0, 0.0097, 68.0), (49.7, 0.0059, 50.0), (108.0, 0.0108, 63.0), (38.2, 0.0146, 106.0), (14.3, 0.0240, 27.0),
        (8.00, 0.0414, 85.0), (17.1, 0.0202, 51.0), (110.0, 0.0077, 67.0), (79.7, 0.0060, 56.0)];

    /// Margins, set before looking: Denny gives 0.5 phi (a factor of 1.41) as the error of one of his
    /// samples, so a law may scatter by 1.5 and be off by 1.3 on average.
    #[test]
    fn talus_grows_downslope() {
        for (n, (rock, cm)) in GRAY.iter().enumerate() {
            check(&format!("Gray cone {n}"), misfit((0..10).map(|k| (talus(*rock, foot_from_distance(tenth(k))).d50, cm[9 - k] / 100.0))), 1.3, 1.5);
        }
        let slope = |k: usize| foot_from_slope(SUNDIAL_DEG[k].to_radians().tan());
        check("Sundial by distance", misfit((0..10).map(|k| (talus(Ground::Quartzite, foot_from_distance(tenth(k))).d50, SUNDIAL_M[k]))), 1.3, 1.5);
        check("Sundial by slope", misfit((0..10).map(|k| (talus(Ground::Quartzite, slope(k)).d50, SUNDIAL_M[k]))), 1.3, 1.5);
        for k in 0..10 {
            let s = talus(Ground::Quartzite, slope(k));
            println!("tenth {k}: over 0.3 m {:.2} (lidar {:.2}), over 1 m {:.3}", s.over(0.3), SUNDIAL_30[k], s.over(1.0));
            assert!((s.over(0.3) - SUNDIAL_30[k]).abs() < 0.15);
        }
        assert!(talus(Ground::Quartzite, slope(0)).over(1.0) < 0.01);
    }
    /// The exponent (1) and the size come from Shadow Mountain; the other two fans were not used.
    #[test]
    fn fans_fine_with_slope() {
        let run = |f: &[(f32, f32)]| misfit(f.iter().map(|&(s, mm)| (DESERT * fan(s / 5280.0).d50, mm / 1000.0)).collect::<Vec<_>>().into_iter());
        check("Shadow Mountain (fit)", run(&SHADOW), 1.3, 1.5);
        check("Alkali Flat (test)", run(&ALKALI), 1.3, 1.5);
        check("Bat Mountain (test)", run(&BAT), 1.3, 1.5);
    }
    /// The pavement beside a wash is the wash's gravel without its fines.
    #[test]
    fn lag_is_coarser() {
        let wash = |mi: f32| Stones { d50: 0.0199 * (-2.01 * (mi - 1.10) / 5.43).exp(), sigma: 1.33, cover: 0.3 };
        check("pavement", misfit(PAVEMENT.iter().map(|&(mi, mm)| (wash(mi).lag(LAG_CUT).d50, mm / 1000.0))), 1.3, 1.5);
        let bare = misfit(PAVEMENT.iter().map(|&(mi, mm)| (wash(mi).d50, mm / 1000.0)));
        assert!(bare.1 > 1.7, "the wash itself should miss: {bare:?}");
        let (a, b) = (wash(3.0), wash(3.0).lag(LAG_CUT));
        assert!(b.sigma < a.sigma && b.cover > a.cover && b.d50 > a.d50);
        // A lognormal keeps a tail under the cut: about half of what was there.
        assert!(1.0 - b.over(LAG_CUT) / b.cover < 0.6 * (1.0 - a.over(LAG_CUT) / a.cover));
    }
    /// Creeks scatter more. One size for all, 72 mm, misses by 1.80, so the law must do better; the size
    /// that floods just move, at the bankfull depth of Foster 2012 (USGS SIR 2012-5178), must not.
    #[test]
    fn creek_beds() {
        check("Idaho (fit)", misfit(IDAHO.iter().map(|&(a, s, mm)| (creek(a * 2.59e6, s).d50, mm / 1000.0))), 1.3, 1.70);
        let moved = |mi2: f32, s: f32| 0.3048 * 1.04 * mi2.powf(0.18) * s.powf(0.75) / (1.65 * 0.15);
        let m = misfit(IDAHO.iter().map(|&(a, s, mm)| (moved(a, s), mm / 1000.0)));
        println!("just moved: bias x{:.2}, scatter x{:.2}", m.0, m.1);
        assert!(m.1 > 1.8);
        assert!(creek(2e7, 0.10).d50 > 2.0 * creek(2e7, 0.01).d50);
    }
    /// rock-till's counts: 18 % over 22.4 cm (old 8 %), and about 0.17 % in blocks over 1.9 m.
    #[test]
    fn till_is_mixed() {
        assert!((till(0.0).over(0.224) - 0.18).abs() < 0.02 && (till(1.0).over(0.224) - 0.08).abs() < 0.02);
        assert!((0.0008..0.0035).contains(&till(0.0).over(1.9)));
    }
    #[test]
    fn shares_add_up_and_mixes_join() {
        let s = talus(Ground::Quartzite, 0.5);
        let sum: f32 = (0..24).map(|k| s.share(1e-4 * 2f32.powi(k), 1e-4 * 2f32.powi(k + 1))).sum();
        assert!((sum - s.cover).abs() < 1e-3);
        assert!((s.over(s.d50) - 0.5 * s.cover).abs() < 1e-4);
        assert!((quantile(0.1587) - 1.0).abs() < 0.01 && above(1.0) - 0.1587 < 2e-4);
        // From talus onto a fan: no step, and never outside the two.
        let (a, b) = (talus(Ground::Quartzite, 1.0), fan(0.2));
        let mut last = a.d50;
        for k in 0..=100 {
            let w = k as f32 / 100.0;
            let d = mix(&[(1.0 - w, a), (w, b), (1.0, Stones { d50: 0.0, sigma: 0.0, cover: 0.0 })], 0.2).d50;
            assert!(d <= last * 1.0001 && d > last * 0.98 && d >= b.d50 * 0.999);
            last = d;
        }
        assert!((mix(&[], 0.2).d50 / hillslope(0.2).d50 - 1.0).abs() < 1e-5);
        // The Sundial's last tenth, 17 degrees: the cone's relief weight is 0.47 there, its stones 0.37 m.
        let toe = mix(&[(0.47, talus(Ground::Quartzite, foot_from_slope(0.306)))], 0.306);
        assert!((toe.d50 / 0.37).ln().abs() < 1.5f32.ln(), "{toe:?}");
        // One cone fading out downhill: never finer where it weighs more, no jump.
        let at = |k: i32| mix(&[(k as f32 / 100.0, a)], 0.25).d50;
        assert!((0..100).all(|k| at(k) < at(k + 1) * 1.0001 && at(k + 1) < 1.15 * at(k)));
    }
    /// Survey of stony colluvium (SSURGO, summed by band-30-10cm): 4.3 + 17.4 % finer than 75 mm,
    /// 13.4 % to 250 mm, 3.3 % larger. Cover by slope: Simanton and Toy 1994, 40 % at 10 %, 62 % at 40 %.
    #[test]
    fn soil_on_slopes() {
        let s = hillslope(0.10);
        for (d, seen) in [(0.005, 0.888), (0.075, 0.435), (0.25, 0.086)] {
            println!("colluvium over {d} m: {:.2} (survey {seen})", s.over(d) / s.cover);
            assert!((s.over(d) / s.cover - seen).abs() < 0.12);
        }
        assert!((s.cover - 0.40).abs() < 0.02 && (hillslope(0.40).cover - 0.62).abs() < 0.02);
    }
}
