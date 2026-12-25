//! The one wetness of bare ground: how a coarse mean spreads over hollows, shade and patches, and
//! what it does to colour and gloss. Sources and what is measured or estimated:
//! `docs/research/landforms/moisture.md`.
//!
//! Wetness `s` is the share of the pores of the top centimetre that holds water, 0 to 1. It is NOT the
//! darkening: visible light has seen nearly all of it at 0.4 ([`darkness`]). Numbers that already
//! mean darkening (soil map, live weather, storm drain) come in through [`from_darkness`].
//!
//! Mean by construction: the scores of a place add up to one normal score, its rank `u` is uniform,
//! and the spread is `s = m + b (u^((1-m)/m) - m)`, whose mean over `u` is `m` for every `b`.
//! It needs no clamp, and a pixel too wide for a score takes the average over it (`lost`).
#![allow(dead_code)]

#[path = "site.rs"]
mod site;
pub use site::{Ground, Site};

const STREAM: u32 = 51 * 256;
/// Visible reflectance has done 95% of its fall at 20% water by volume (Lobell and Asner 2002, as
/// quoted and confirmed on 28 soils by Hick et al. 2026), 0.4 of 50% pores: ln(20) / 0.4.
const FALL: f32 = 7.5;
/// Water's reflectance straight down.
const R0: f32 = 0.0204;
/// Chance that light leaving a wet rough surface is sent back into it, n = 1.33 (Lekner and Dorf 1988).
const BACK: f32 = 0.475;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the full darkening at wetness `s`.
pub fn darkness(s: f32) -> f32 { (1.0 - (-FALL * s).exp()) / (1.0 - (-FALL).exp()) }
/// The wetness that darkens by `d`.
pub fn from_darkness(d: f32) -> f32 { -(1.0 - d.clamp(0.0, 1.0) * (1.0 - (-FALL).exp())).ln() / FALL }

/// Normal scores of a place against its 300 m surroundings (mean 0, deviation 1), positive is wetter:
/// drainage (ln of area per width over slope), shade (less sun), hollow (below the ground within
/// 10 m, over its deviation), patch ([`patch`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Scores(pub [f32; 4]);

/// Squared weights of the scores: 13 surveys of Tarrawarra (Western et al. 1999), without their
/// measurement error. Wet ground follows the drainage, drying ground breaks into patches. Halving
/// the unexplained rest between hollow and patch is an ESTIMATE.
pub fn shares(m: f32) -> [f32; 4] {
    let t = smooth(0.45, 0.65, m);
    let (d, s) = (0.105 + 0.463 * t, 0.185 - 0.060 * t);
    let r = 0.5 * (1.0 - d - s);
    [d, s, r, r]
}

/// Standard deviation of the wetness over 300 m of ground with mean `m`. Famiglietti et al. (2008), 36 000
/// readings of the surface: the ratio of deviation to mean falls as k1 exp(-k2 mean), the deviation peaks at
/// a mean of 0.17 by volume (so k2 = 1 / 0.17) and is 0.036 over 2.5 m and 0.071 over 50 km (0.050 over
/// 300 m on that line; 10% more at the peak is an ESTIMATE, so k1 = 0.88). Pores 50%.
pub fn deviation(m: f32) -> f32 { 0.88 * m * (-2.94 * m).exp() }

/// Distribution function of the normal distribution (Bowling et al. 2009, error below 0.00014).
fn rank(z: f32) -> f32 { 1.0 / (1.0 + (-0.07056 * z * z * z - 1.5976 * z).exp()) }

/// Deviation of `u^((1-m)/m)`: the most a mean `m` can show with this shape.
fn widest(m: f32) -> f32 { (m / (2.0 - m) - m * m).max(1e-9).sqrt() }

/// Mean wetness and mean darkness of the ground in a pixel. `m`: the coarse mean. `known`: how much of
/// each score the pixel resolves, 0 to 1 (0 also where a score is not available).
pub fn spread(m: f32, z: Scores, known: [f32; 4]) -> [f32; 2] {
    if m <= 0.0 { return [0.0; 2]; }
    if m >= 1.0 { return [1.0; 2]; }
    let w = shares(m);
    let a = (1.0 - m) / m;
    let b = (deviation(m) / widest(m)).min(0.9);
    let (mut g, mut lost) = (0.0, 1.0f32);
    for k in 0..4 {
        g += w[k].sqrt() * known[k] * z.0[k];
        lost -= w[k] * known[k] * known[k];
    }
    let sd = lost.max(0.0).sqrt();
    let mut out = [0.0; 2];
    // Gauss and Hermite, 5 points
    for (x, p) in [(0.0, 0.533_333_3), (1.355_626_2, 0.222_075_9), (-1.355_626_2, 0.222_075_9), (2.856_97, 0.011_257_4), (-2.856_97, 0.011_257_4)] {
        let s = m + b * (rank(g + sd * x).powf(a) - m);
        out[0] += p * s;
        out[1] += p * darkness(s);
    }
    out
}

/// Ground that something keeps full of water (creek edge, melting snow above, a spring): `cover` here,
/// `mean` over the coarse cell. Returns the mean left for [`spread`] and the cover to draw, so that
/// `cover + (1 - cover) spread` still has the mean `m`, as long as cover and scores are independent.
pub fn sources(m: f32, cover: f32, mean: f32) -> [f32; 2] {
    if mean <= 0.0 { return [m, 0.0]; }
    if mean >= m { return [0.0, cover * m / mean]; }
    [(m - mean) / (1.0 - mean), cover]
}

/// Cover of the wet fringe `above` metres over standing or running water. Splash and capillary rise,
/// 6 to 20 cm as the water layers draw it; coarse sand lifts water less than silt. ESTIMATE.
pub fn fringe(above: f32, ground: Ground) -> f32 {
    let top = match ground {
        Ground::Sand => 0.08,
        Ground::LakeBeds | Ground::Playa | Ground::Shale => 0.20,
        _ => 0.12,
    };
    1.0 - smooth(0.45 * top, top, above)
}

/// Drainage before it becomes a score: ln(area per metre of contour / slope).
pub fn drainage(s: &Site) -> f32 { (s.area / 35.0 / (s.slope() + 0.02)).ln() }
/// Shade before it becomes a score: minus the sun of a summer day, later rather than earlier (the
/// direction the soil window of slopes-b2 uses).
pub fn shade(s: &Site) -> f32 {
    -(0.40 * s.grad[0] + 0.66 * s.grad[1] + 0.64) / (1.0 + s.slope() * s.slope()).sqrt()
}

/// Hollow without what drainage already says: at 10 m cells the two correlate by 0.04 to 0.62
/// (`rho`, lidar, most in gullied foothills), and `spread` needs scores that do not. Take `rho` from the window.
pub fn apart(hollow: f32, drain: f32, rho: f32) -> f32 { (hollow - rho * drain) / (1.0 - rho * rho).sqrt() }

/// The patch score and how much of it a pixel of `foot` metres resolves: three octaves of value
/// noise, about 4.8, 1.2 and 0.3 m. 12 hashes.
pub fn patch(s: &Site, seed: [u32; 4], foot: f32) -> [f32; 2] {
    // Variance of smooth value noise from uniform values: 1/12 times (26/35)^2.
    const SD: f32 = 0.214_44;
    const W: [f32; 3] = [0.62, 0.62, 0.480_83];
    let (mut z, mut v) = (0.0, 0.0);
    for (k, level) in [21u32, 23, 25].into_iter().enumerate() {
        let (ci, cj) = s.cell(level);
        let [a, b] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
        let h = |i: u32, j: u32| site::unit(site::hash(seed, s.face, level, ci.wrapping_add(i), cj.wrapping_add(j), STREAM + k as u32)[0]) - 0.5;
        let n = (h(0, 0) * (1.0 - a) + h(1, 0) * a) * (1.0 - b) + (h(0, 1) * (1.0 - a) + h(1, 1) * a) * b;
        let size = 38.0 / (1u32 << (level - 18)) as f32;
        let keep = (1.0 - smooth(0.25 * size, size, foot)) * s.face_fade();
        z += W[k] * keep * n / SD;
        v += (W[k] * keep).powi(2);
    }
    // spread() multiplies by `known`: hand out a score of deviation 1
    let known = v.sqrt();
    [if known > 1e-3 { z / known } else { 0.0 }, known]
}

/// Diffuse reflectance (linear) at darkness `d`.
///
/// Rock takes the water film alone (Lekner and Dorf), which absorbs nothing itself. In soil light also
/// passes more grains: Beer's law makes that a power of the dry reflectance, one for all channels, fitted to
/// dry and moist colours of 37 local soils (docs/research/measured-optics.md) and Angstrom's sand.
pub fn colour(dry: [f32; 3], d: f32, ground: Ground) -> [f32; 3] {
    let power = match ground {
        Ground::Quartzite | Ground::Granite | Ground::Limestone => {
            return dry.map(|r| r + d * ((1.0 - BACK) * r / (1.0 - BACK * r) - r));
        }
        Ground::LakeBeds | Ground::Playa | Ground::Alluvium => 1.67,
        Ground::Sand => 1.41,
        Ground::Shale | Ground::Till | Ground::Colluvium => 1.28,
    };
    dry.map(|r| r.max(1e-4).powf(1.0 + (power - 1.0) * d))
}

/// Share of the surface under a closed film of water, and the roughness of the ground there. Soil holds
/// water in its pores and shines only when they are full; rock has few. Roughness 0.21 of a thin film as
/// in `runoff.slang`. The thresholds are ESTIMATES.
pub fn gloss(s: f32, rough: f32, ground: Ground) -> [f32; 2] {
    let rock = matches!(ground, Ground::Quartzite | Ground::Granite | Ground::Limestone);
    let film = if rock { smooth(0.35, 0.90, s) } else { smooth(0.80, 1.0, s) };
    [film, rough + film * (rough.min(0.21) - rough)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const MEANS: [f32; 9] = [0.02, 0.05, 0.12, 0.25, 0.4, 0.55, 0.7, 0.85, 0.96];
    /// Normal scores without order: a rank-1 lattice through Box and Muller.
    fn normal(k: u32) -> Scores {
        let u = |g: f64| ((f64::from(k) + 0.5) * g).fract() as f32;
        let r = |a: f32, b: f32| { let q = (-2.0 * a.max(1e-7).ln()).sqrt(); [q * (TAU * b).cos(), q * (TAU * b).sin()] };
        let (a, b) = (r(u(0.856_674_883_8), u(0.733_891_856_6)), r(u(0.628_706_721_0), u(0.538_596_944_2)));
        Scores([a[0], a[1], b[0], b[1]])
    }
    const N: u32 = 40_000;

    #[test]
    fn the_mean_stays_at_every_distance() {
        for m in MEANS {
            for known in [[1.0; 4], [1.0, 1.0, 0.0, 0.0], [1.0, 0.5, 0.3, 0.0], [0.0; 4]] {
                let mut a = [0.0f64; 2];
                for k in 0..N { let q = spread(m, normal(k), known); for c in 0..2 { a[c] += f64::from(q[c]) / f64::from(N); } }
                let near = (0..N).map(|k| f64::from(spread(m, normal(k), [1.0; 4])[1])).sum::<f64>() / f64::from(N);
                assert!((a[0] - f64::from(m)).abs() < 0.01, "wetness {m} {known:?}: {}", a[0]);
                assert!((a[1] - near).abs() < 0.02, "darkness {m} {known:?}: {} against {near}", a[1]);
            }
        }
    }
    #[test]
    fn limits_and_order() {
        assert_eq!(spread(0.0, normal(3), [1.0; 4]), [0.0; 2]);
        assert_eq!(spread(1.0, normal(3), [1.0; 4]), [1.0; 2]);
        for m in MEANS {
            for k in 0..2000 {
                let z = normal(k);
                let s = spread(m, z, [1.0; 4])[0];
                assert!((0.0..=1.0).contains(&s), "{m}: {s}");
                assert!((spread(m, z, [1.0; 4])[1] - darkness(s)).abs() < 1e-3, "{m}: a resolved place darkens by its own wetness");
                for c in 0..4 { let mut y = z; y.0[c] += 0.5; assert!(spread(m, y, [1.0; 4])[0] >= s); }
            }
            let hollow = spread(m, Scores([1.5, 1.0, 1.0, 0.0]), [1.0; 4])[0];
            let rib = spread(m, Scores([-1.5, -1.0, -1.0, 0.0]), [1.0; 4])[0];
            // nearly air-dry ground is dry in all but the deepest hollows
            assert!(hollow > rib + if m > 0.1 { 0.03 } else { 0.0 }, "{m}: hollow {hollow} rib {rib}");
        }
    }
    #[test]
    fn deviation_against_surveys_it_was_not_made_from() {
        // Mean and variance, % by volume, of the 8 wetter surveys of Tarrawarra (Western et al. 1999, table 1; top
        // 30 cm, 500 points each). Error variance 2.9 (their appendix), pores 55% (ESTIMATE: the wettest tenth
        // holds 53.8). The dry surveys are left out: the skin dries first, 30 cm do not tell its spread.
        let (mut sum, mut worst) = (0.0f32, 0.0f32);
        for (mean, var) in [(37.7f32, 24.1f32), (35.2, 12.3), (40.5, 14.6), (41.4, 19.4), (45.0, 14.0), (48.5, 13.9), (47.3, 15.2), (35.0, 19.2)] {
            let miss = (deviation(mean / 55.0) / ((var - 2.9).sqrt() / 55.0)).ln();
            sum += miss / 8.0;
            worst = worst.max(miss.abs());
        }
        println!("mean miss {sum} worst {worst}");
        assert!(sum.abs() < 0.15 && worst < 0.45, "mean miss {sum} worst {worst}");
        // and the spread has the deviation it is given
        for m in MEANS {
            let v = (0..N).map(|k| f64::from(spread(m, normal(k), [1.0; 4])[0] - m).powi(2)).sum::<f64>() / f64::from(N);
            // (nearly full pores leave no room for it: the cap at 0.9 of the widest)
            let want = f64::from(deviation(m).min(0.9 * widest(m)));
            assert!((v.sqrt() / want - 1.0).abs() < 0.05, "{m}: {} against {want}", v.sqrt());
        }
    }
    #[test]
    fn wet_ground_follows_water_and_drying_ground_is_patchy() {
        let (dry, wet) = (shares(0.3), shares(0.75));
        assert!(dry[2] + dry[3] > 0.6 && wet[0] > 0.5 && dry[1] > wet[1]);
        for m in MEANS { assert!((shares(m).iter().sum::<f32>() - 1.0).abs() < 1e-6); }
    }
    #[test]
    fn colours_against_measured_pairs() {
        // Dry and moist, linear RGB: measured-optics.md soil_*; Angstrom's sand and black mould (Lekner and
        // Dorf 1988). The powers were fitted to these; the test guards the shared power per ground.
        let pairs = [
            (Ground::LakeBeds, [0.236, 0.186, 0.134], [0.085, 0.060, 0.037]),
            (Ground::Colluvium, [0.156, 0.110, 0.070], [0.089, 0.060, 0.034]),
            (Ground::Till, [0.089, 0.059, 0.036], [0.045, 0.028, 0.015]),
            (Ground::Sand, [0.182; 3], [0.091; 3]),
            (Ground::Colluvium, [0.141; 3], [0.084; 3]),
        ];
        for (g, dry, wet) in pairs {
            let c = colour(dry, 1.0, g);
            for k in 0..3 { assert!((c[k] / wet[k] - 1.0f32).abs() < 0.10, "{g:?} {k}: {} against {}", c[k], wet[k]); }
        }
    }
    #[test]
    fn energy_and_hue() {
        for g in [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till, Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand] {
            for i in 1..=18 {
                let r = i as f32 * 0.05;
                let dry = [r, 0.8 * r, 0.6 * r];
                let mut last = dry;
                for d in [0.25, 0.5, 0.75, 1.0] {
                    let c = colour(dry, d, g);
                    for k in 0..3 { assert!(c[k] > 0.0 && c[k] < last[k], "{g:?} {r}"); }
                    // blue loses the most: wet ground is browner, not greyer
                    assert!(c[2] / c[0] <= dry[2] / dry[0] + 1e-6);
                    last = c;
                }
                // film reflection added, wet ground of 0.05 and more still sends back less than dry
                assert!(R0 + (1.0 - R0) * last[0] < dry[0] + 1e-3, "{g:?} {r}: {}", last[0]);
            }
        }
        assert!((darkness(0.4) - 0.95).abs() < 0.005 && darkness(0.0) == 0.0 && (darkness(1.0) - 1.0).abs() < 1e-6);
        for d in [0.0, 0.12, 0.5, 0.9, 1.0] { assert!((darkness(from_darkness(d)) - d).abs() < 1e-3); }
        assert_eq!(gloss(0.5, 0.9, Ground::Till), [0.0, 0.9]);
        assert!((gloss(1.0, 0.9, Ground::Granite)[1] - 0.21).abs() < 1e-5 && gloss(1.0, 0.1, Ground::Till)[1] == 0.1);
    }
    #[test]
    fn mean_colour_far_and_near_agree() {
        for m in MEANS { for (g, dry) in [(Ground::LakeBeds, 0.186), (Ground::Till, 0.059), (Ground::Granite, 0.30)] {
            let near = (0..N).map(|k| f64::from(colour([dry; 3], spread(m, normal(k), [1.0; 4])[1], g)[0])).sum::<f64>() / f64::from(N);
            let far = f64::from(colour([dry; 3], spread(m, normal(0), [0.0; 4])[1], g)[0]);
            assert!((far / near - 1.0).abs() < 0.03, "{g:?} {m}: far {far} near {near}");
        } }
    }
    #[test]
    fn sources_keep_the_mean() {
        for (m, mean) in [(0.3, 0.1), (0.1, 0.2), (0.6, 0.0)] {
            let (mut a, n) = (0.0f64, 20_000);
            for k in 0..n {
                // a tenth or a fifth of the ground is covered, the rest is not
                let cover = if (f64::from(k) * 0.754_877_666).fract() < f64::from(mean) { 1.0 } else { 0.0 };
                let [rest, c] = sources(m, cover, mean);
                a += f64::from(c + (1.0 - c) * spread(rest, normal(k), [1.0; 4])[0]) / f64::from(n);
            }
            assert!((a - f64::from(m)).abs() < 0.012, "{m} {mean}: {a}");
        }
        assert!(fringe(0.0, Ground::Sand) == 1.0 && fringe(0.1, Ground::Sand) == 0.0 && fringe(0.1, Ground::Playa) > 0.5);
    }
    #[test]
    fn patches_are_normal_scores_and_joined() {
        let seed = [7, 1, 9, 4];
        let at = |x: f64, y: f64| Site::flat(x, y, [0.2, 0.1], Ground::Till);
        let (mut a, mut b) = (0.0, 0.0);
        for k in 0..N {
            let s = at(f64::from(k % 200) * 1.37, f64::from(k / 200) * 1.37);
            let [z, known] = patch(&s, seed, 0.0);
            assert!((known - 1.0).abs() < 0.01);
            assert_eq!(patch(&s, seed, 0.0)[0].to_bits(), z.to_bits());
            a += z / N as f32;
            b += z * z / N as f32;
        }
        assert!(a.abs() < 0.05 && (b - 1.0).abs() < 0.08, "mean {a} variance {b}");
        for c in 0..40 { let x = f64::from(c) * 4.0; assert!((patch(&at(x - 1e-3, 3.3), seed, 0.0)[0] - patch(&at(x + 1e-3, 3.3), seed, 0.0)[0]).abs() < 0.06); }
        assert!(patch(&at(5.0, 5.0), seed, 8.0)[1] == 0.0 && patch(&Site { i: 0, ..at(0.0, 5.0) }, seed, 0.0)[1] == 0.0);
    }
    #[test]
    fn shade_and_drainage_point_the_right_way() {
        let g = |e: f32, n: f32| Site::flat(0.0, 0.0, [e, n], Ground::Till);
        // uphill to the south: the slope faces north
        assert!(shade(&g(0.0, -0.6)) > shade(&g(0.0, 0.0)) && shade(&g(0.0, 0.0)) > shade(&g(0.0, 0.6)));
        assert!(drainage(&Site { area: 1e5, ..g(0.0, 0.1) }) > drainage(&g(0.0, 0.1)) && drainage(&g(0.0, 0.1)) > drainage(&g(0.0, 0.6)));
    }
}
