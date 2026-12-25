//! Engelmann spruce (*Picea engelmannii*, PIEN) in the Wasatch, from closed stands to the mats at
//! treeline. Numbers and sources: `docs/research/species/engelmann-spruce.md`; what the shared
//! record [`ConiferKind`] cannot say is a pure function here: how the bough angle and the hanging
//! twigs change down the crown, where the cones sit, the height by elevation, and the wind forms.
//!
//! What exists comes from integer hashes of (address, seed); heights and lengths are continuous.
//! Test: `rustc --edition 2024 -O --test engelmann_spruce.rs`.

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

pub const KIND: ConiferKind = ConiferKind {
    name: "Engelmann spruce",
    symbol: "PIEN",
    height_m: (8.2, 14.9, 26.5),
    belt_m: (2_440.0, 2_740.0, 3_350.0, 3_500.0),
    // Between the measured crowns of Brown 1978 and the stand equation the engine uses now.
    width: (0.39, 0.55),
    // Fitted to two photographed crowns: fuller above the middle than the fir's.
    profile: (0.16, 0.66),
    tip_slope: 0.4,
    base: [0.26, 0.10, 0.04, 0.02],
    // A visible tier, not a year: the leader grows 0.12 m a year.
    whorl_m: 0.35,
    per_whorl: (5, 7),
    angle_top: 42.0,
    angle_base: -30.0,
    missing: (0.15, 0.05),
    stubs: 0.7,
    dbh_over_h: 0.018,
    stems: (1, 1),
    sag: 0.55,
    lift: 1.25,
    spacing: 0.043,
    hang: 0.60,
    live_m: 1.8,
    needle_m: 0.024,
    needle_w_m: 0.0013,
    needles_per_m: 2_160.0,
    needle_deg: 46.0,
    comb: 0.40,
    round: 1.0,
    needle_refl: [0.060, 0.080, 0.037],
    needle_under: [0.052, 0.074, 0.050],
    needle_trans: [0.022, 0.031, 0.001],
    bark: [0.128, 0.100, 0.081],
    bark_inner: [0.19, 0.105, 0.075],
    twig: [0.23, 0.14, 0.07],
    cone: [0.30, 0.19, 0.09],
    furrow_m: 0.004,
    cone_m: 0.047,
    cone_up: 0.0,
};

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

/// Crown radius over the largest at `z` (0 crown base, 1 top): the engine's beta curve.
pub fn outline(z: f32) -> f32 {
    let (a, b) = KIND.profile;
    let f = |z: f32| z.powf(a) * (1.0 - z).max(0.0).powf(b);
    f(z.clamp(0.02, 1.0)) / f(a / (a + b))
}

/// Angle (deg above horizontal) at which a bough leaves the stem at `z`. The upper boughs rise,
/// from the middle down they fall away; a straight blend (exponent 1) holds the middle too high.
pub fn bough_angle_deg(z: f32) -> f32 {
    KIND.angle_base + (KIND.angle_top - KIND.angle_base) * z.clamp(0.0, 1.0).powf(1.6)
}

/// Share of side twigs that hang at `z`: few in the young top, nearly all in the lower curtains.
/// Its mean over the crown is `KIND.hang`.
pub fn hang_share(z: f32) -> f32 {
    0.90 - 0.60 * z.clamp(0.0, 1.0)
}

/// Height of the tallest trees over their height at 2,400 to 2,900 m: a slow fall, then the mats.
/// The same curve fits subalpine fir.
pub fn elevation_factor(elev_m: f32) -> f32 {
    1.0 - 0.35 * smoothstep(2_900.0, 3_400.0, elev_m)
}

/// Spruce over subalpine fir of the same rank and place, in height: spruce stands above the fir.
pub const OVER_FIR: f32 = 1.45;

/// How wind and snow shape a tree (Hansen-Bristow and Ives 1985).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Form {
    /// Symmetrical.
    Upright,
    /// A straight trunk with boughs on the lee side only above the snow.
    Flag,
    /// A mat 1.5 to 2 m high with a flagged leader standing out of it.
    FlagMat,
    /// A mat up to 1.5 m high and 5 m long.
    Mat,
}

/// Form of the tree at `addr`. `elev_dm`: elevation (dm); `ridge`: exposure to wind, per mille,
/// -1000 a hollow, 1000 a crest. All integers. The belts' elevations are an estimate.
pub fn form(addr: [u32; 3], seed: u32, elev_dm: i32, ridge: i32) -> Form {
    // Exposure is worth 150 m, the tree's own luck 60 m either way.
    let luck = (hash(addr, seed, 1) % 1_201) as i32 - 600;
    match elev_dm + ridge.clamp(-1_000, 1_000) * 3 / 2 + luck {
        ..=33_499 => Form::Upright,
        33_500..=34_499 => Form::Flag,
        34_500..=35_249 => Form::FlagMat,
        _ => Form::Mat,
    }
}

/// One tree. Lengths in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub form: Form,
    /// Top of the trunk or of the flagged leader; of the mat itself for [`Form::Mat`].
    pub height: f32,
    /// Largest crown radius of the trunk's own crown (0 for a mat).
    pub radius: f32,
    /// Lowest live bough of that crown.
    pub base: f32,
    /// Height, length along the wind and width of the mat (0 without one).
    pub mat: [f32; 3],
    /// Depth of the winter snow that shelters windward boughs.
    pub snow: f32,
    /// Seed cones; 0 on most trees.
    pub cones: u32,
    /// Tint of this tree's needles over the mean (wax makes some crowns blue).
    pub tint: [f32; 3],
}

/// Spread of crown radius around its median, as 10th and 90th percentile (FIA, FVS).
const RADIUS_SPREAD: (f32, f32) = (0.81, 1.25);

pub fn tree(addr: [u32; 3], seed: u32, elev_dm: i32, ridge: i32) -> Tree {
    let u = |k: u32| unit(hash(addr, seed, k));
    let between = |k: u32, a: f32, b: f32| a + (b - a) * u(k);
    let form = form(addr, seed, elev_dm, ridge);
    let snow = between(2, 1.0, 1.5);
    // Quantiles of the Wasatch trees over 12.7 cm DBH: 10, 50, 90 per cent, ends at 5 and 34 m.
    let q = u(3);
    let (lo, mid, hi) = KIND.height_m;
    let at = |x: f32, a: (f32, f32), b: (f32, f32)| a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
    let forest = match q {
        x if x < 0.1 => at(x, (0.0, 5.0), (0.1, lo)),
        x if x < 0.5 => at(x, (0.1, lo), (0.5, mid)),
        x if x < 0.9 => at(x, (0.5, mid), (0.9, hi)),
        x => at(x, (0.9, hi), (1.0, 34.0)),
    };
    // The percentiles are those of trees around 3,050 m.
    let forest = forest * elevation_factor(elev_dm as f32 * 0.1) / elevation_factor(3_050.0);
    let mat = match form {
        Form::FlagMat => [between(4, 1.5, 2.0), between(5, 3.0, 6.5), 0.0],
        Form::Mat => [between(4, 0.4, 1.5), between(5, 1.2, 5.0), 0.0],
        _ => [0.0; 3],
    };
    let mat = [mat[0], mat[1], mat[1] * between(6, 0.45, 0.8)];
    let height = match form {
        Form::Upright => forest,
        Form::Flag => (0.45 * forest).clamp(3.0, 9.0),
        Form::FlagMat => mat[0] + between(7, 0.6, 2.0),
        Form::Mat => mat[0],
    };
    let spread = {
        let v = u(8);
        let (a, b) = RADIUS_SPREAD;
        if v < 0.5 { a.powf(1.0 - (v - 0.1) / 0.4) } else { b.powf((v - 0.5) / 0.4) }
    };
    let radius = if form == Form::Mat { 0.0 } else { KIND.radius_m(height) * spread };
    let base = match form {
        // Snow mould strips the lowest 1.0 to 1.5 m of flag trees.
        Form::Flag => snow,
        Form::FlagMat => mat[0],
        Form::Mat => 0.0,
        Form::Upright => height * (0.02 + 0.24 * u(9)),
    };
    // One grown tree in three bears a crop.
    let bears = form == Form::Upright && height > 9.0 && hash(addr, seed, 10) % 3 == 0;
    let cones = if bears { 60 + hash(addr, seed, 11) % 241 } else { 0 };
    let (light, wax) = (between(12, 0.85, 1.15), between(13, -0.15, 0.15));
    Tree { form, height, radius, base, mat, snow, cones, tint: [light * (1.0 - 0.3 * wax), light, light * (1.0 + wax)] }
}

/// Share of its length that a bough keeps at `lee` (cosine of the angle between the bough and the
/// lee direction, 1 straight downwind) and height `y` above the ground.
pub fn wind_reach(t: &Tree, lee: f32, y: f32) -> f32 {
    if matches!(t.form, Form::Upright) || y < t.snow {
        return 1.0;
    }
    // Above the snow nothing lives to windward.
    smoothstep(-0.15, 0.35, lee)
}

/// Top of the mat at `s` along the wind (0 windward end, 1 lee end) and `w` across it (-1 to 1):
/// a gentle slope to windward, a nearly vertical lee side.
pub fn mat_top(t: &Tree, s: f32, w: f32) -> f32 {
    const CREST: f32 = 0.85;
    if !(0.0..=1.0).contains(&s) || w.abs() >= 1.0 {
        return 0.0;
    }
    let along = if s < CREST { (s / CREST).powf(0.7) } else { (1.0 - ((s - CREST) / (1.0 - CREST)).powi(4)).max(0.0) };
    t.mat[0] * along * (1.0 - w * w).sqrt()
}

/// Where cone `k` hangs: share of the tree's height, and its length (m). They crowd the top.
pub fn cone(addr: [u32; 3], seed: u32, k: u32) -> (f32, f32) {
    let (a, b) = (unit(hash(addr, seed, 100 + 2 * k)), unit(hash(addr, seed, 101 + 2 * k)));
    (0.98 - 0.16 * a.powf(1.3), 0.030 + 0.034 * b)
}

/// Mean needle colour of a crown: one shoot shows about two thirds upper and one third lower faces.
pub const MEAN_COLOUR: [f32; 3] = {
    let (u, l) = (KIND.needle_refl, KIND.needle_under);
    [(2.0 * u[0] + l[0]) / 3.0, (2.0 * u[1] + l[1]) / 3.0, (2.0 * u[2] + l[2]) / 3.0]
};

/// Share of sky a crown hides inside its own outline, seen from the side (two photographs).
pub const SIDE_COVER: f32 = 0.66;

/// Mean crown area from above (m^2) of upright trees `h` m tall, for the far view: the median
/// circle times the mean square of the spread of radii.
pub fn mean_crown_area(h: f32) -> f32 {
    std::f32::consts::PI * KIND.radius_m(h).powi(2) * 1.08
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 4_000;
    fn many(elev_m: i32, ridge: i32) -> Vec<Tree> {
        (0..N).map(|k| tree([k, k * 7 + 3, 2], 11, elev_m * 10, ridge)).collect()
    }
    fn pct(mut v: Vec<f32>, p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * p) as usize]
    }
    fn near(a: f32, b: f32, tol: f32) {
        assert!((a / b - 1.0).abs() < tol, "{a} should be {b} within {tol}");
    }

    #[test]
    fn heights_follow_the_wasatch_plots() {
        let h = |e| many(e, 0).iter().map(|t| t.height).collect::<Vec<_>>();
        for (p, want) in [(0.1, 8.2), (0.5, 14.9), (0.9, 26.5)] {
            near(pct(h(3_050), p), want, 0.05);
        }
        // FIA by 200 m belt, trees over 12.7 cm: 50 and 90 per cent.
        near(pct(h(2_900), 0.5), 15.8, 0.12);
        near(pct(h(2_900), 0.9), 26.5, 0.12);
        near(pct(h(3_100), 0.5), 14.3, 0.12);
        near(pct(h(3_300), 0.5), 11.6, 0.12);
        near(pct(h(3_300), 0.9), 18.3, 0.12);
    }

    #[test]
    fn crowns_are_as_wide_as_the_measured_ones() {
        // Brown 1978, table 12: height and crown width (ft) of the 23 spruces.
        let brown = [
            (2.6, 1.3), (1.9, 0.8), (3.5, 2.2), (3.6, 2.7), (5.0, 2.5), (5.8, 3.6), (6.6, 3.0), (7.7, 3.3), (8.3, 4.3), (9.8, 6.0), (10.4, 4.5), (9.6, 5.2),
            (12.9, 5.0), (14.2, 5.2), (34.2, 12.5), (57.5, 11.3), (56.5, 11.3), (84.5, 17.4), (95.4, 12.7), (94.8, 8.7), (104.0, 16.9), (127.8, 9.9), (103.2, 22.5f32),
        ];
        let ratio = |f: &dyn Fn(f32) -> f32, lo: f32, hi: f32| {
            let v: Vec<f32> = brown.iter().map(|&(h, w)| (h * 0.3048, w * 0.1524)).filter(|&(h, _)| h >= lo && h < hi).map(|(h, r)| (f(h) / r).ln()).collect();
            (v.iter().sum::<f32>() / v.len() as f32).exp()
        };
        let ours = |h: f32| KIND.radius_m(h);
        let engine = |h: f32| 0.565 * h.powf(0.49);
        for (lo, hi) in [(2.5, 6.0), (6.0, 20.0), (20.0, 45.0)] {
            let (a, b) = (ratio(&ours, lo, hi), ratio(&engine, lo, hi));
            println!("{lo} to {hi} m: ours / measured {a:.2}, engine / measured {b:.2}");
            assert!((0.80..1.30).contains(&a) && b > a);
        }
        let r: Vec<f32> = many(3_050, 0).iter().map(|t| t.radius / KIND.radius_m(t.height)).collect();
        near(pct(r.clone(), 0.1), 0.81, 0.03);
        near(pct(r.clone(), 0.5), 1.0, 0.03);
        near(pct(r, 0.9), 1.25, 0.03);
    }

    #[test]
    fn outline_fits_the_photographed_crowns() {
        for (z, want) in [(0.5, 0.85), (0.75, 0.57), (0.9, 0.32)] {
            near(outline(z), want, 0.04);
        }
        assert!((0..=100).all(|k| outline(k as f32 / 100.0) <= 1.0001));
    }

    #[test]
    fn boughs_rise_at_the_top_and_fall_below_the_middle() {
        // Chords of about 20 boughs read by eye off the two photographs, grouped by share of the
        // crown from the base.
        // A chord lies below the angle at the stem by the sag, about 9 degrees at the middle.
        let chords = [(0.95, 38.0), (0.91, 22.0), (0.83, 17.0), (0.75, 13.0), (0.66, 5.0), (0.62, -20.0), (0.55, -30.0), (0.45, -26.0f32)];
        let sag = |z: f32| 18.0 * (1.0 - z);
        let rms = |f: &dyn Fn(f32) -> f32| (chords.iter().map(|&(z, c)| (f(z) - sag(z) - c).powi(2)).sum::<f32>() / chords.len() as f32).sqrt();
        let engine = |z: f32| -25.0 + 50.0 * z.powf(0.8);
        println!("rms: ours {:.1}, engine {:.1} degrees", rms(&bough_angle_deg), rms(&engine));
        assert!(rms(&bough_angle_deg) < 11.0 && rms(&bough_angle_deg) < rms(&engine));
        let mean = (0..1_000).map(|k| hang_share((k as f32 + 0.5) / 1_000.0)).sum::<f32>() / 1_000.0;
        near(mean, KIND.hang, 0.03);
    }

    #[test]
    fn wind_forms_keep_the_measured_sizes() {
        let (low, crest) = (many(3_000, 0), many(3_480, 600));
        assert!(low.iter().all(|t| t.form == Form::Upright && t.mat == [0.0; 3]));
        assert!(crest.iter().all(|t| t.form != Form::Upright));
        let mut seen = [0; 4];
        for t in many(3_300, 400).iter().chain(&many(3_440, 0)).chain(&crest) {
            seen[t.form as usize] += 1;
            let [h, l, w] = t.mat;
            match t.form {
                Form::Mat => assert!(h <= 1.5 && l <= 5.0 && w <= l && t.height == h),
                Form::FlagMat => assert!((1.5..=2.0).contains(&h) && (3.0..=6.5).contains(&l) && t.height > h + 0.5),
                Form::Flag => assert!((1.0..=1.5).contains(&t.base) && (3.0..=9.0).contains(&t.height)),
                Form::Upright => continue,
            }
            assert_eq!(wind_reach(t, -1.0, t.snow + 0.1), 0.0);
            assert_eq!(wind_reach(t, 1.0, t.snow + 0.1), 1.0);
            assert_eq!(wind_reach(t, -1.0, 0.5 * t.snow), 1.0);
            // Gentle to windward, steep to lee.
            assert!(mat_top(t, 0.4, 0.0) <= mat_top(t, 0.85, 0.0) && mat_top(t, 1.0, 0.0) == 0.0);
        }
        assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
    }

    #[test]
    fn cones_hang_in_the_top() {
        let t = many(3_050, 0);
        let bearing = t.iter().filter(|t| t.cones > 0).count() as f32 / t.iter().filter(|t| t.height > 9.0).count() as f32;
        near(bearing, 1.0 / 3.0, 0.10);
        let c: Vec<(f32, f32)> = (0..N).map(|k| cone([1, 2, 3], 5, k)).collect();
        assert!(c.iter().all(|c| (0.82..=0.98).contains(&c.0) && (0.030..=0.064).contains(&c.1)));
        near(c.iter().map(|c| c.1).sum::<f32>() / N as f32, KIND.cone_m, 0.03);
    }

    #[test]
    fn far_means_match_the_trees() {
        let t = many(3_050, 0);
        let n = t.len() as f32;
        let area: f32 = t.iter().map(|t| std::f32::consts::PI * t.radius * t.radius).sum::<f32>() / n;
        near(t.iter().map(|t| mean_crown_area(t.height)).sum::<f32>() / n, area, 0.03);
        for c in 0..3 {
            near(t.iter().map(|t| t.tint[c] * MEAN_COLOUR[c]).sum::<f32>() / n, MEAN_COLOUR[c], 0.03);
        }
    }

    #[test]
    fn same_address_same_tree() {
        assert_eq!(many(3_400, 100), many(3_400, 100));
        assert_ne!(tree([1, 2, 3], 4, 30_000, 0), tree([1, 2, 4], 4, 30_000, 0));
    }
}
