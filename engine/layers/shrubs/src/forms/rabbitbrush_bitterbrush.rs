//! Rubber rabbitbrush (*Ericameria nauseosa*, white-stemmed ssp. *albicaulis* here) and antelope
//! bitterbrush (*Purshia tridentata*). Numbers, sources and what is only an estimate:
//! `docs/research/species/rabbitbrush-bitterbrush.md`. Two `ShrubKind` constants, and for the
//! steppe's own placement: which plant a cell holds, how big it is, and its heads by day of year.
//! Every choice compares integers only.

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

/// One rabbitbrush leaf (USGS splib07, one sample) and its white-felted twigs (ESTIMATE from photos).
pub const RABBIT_LEAF: [f32; 3] = [0.155, 0.165, 0.095];
pub const RABBIT_TWIG: [f32; 3] = [0.42, 0.41, 0.37];
/// Share of the foliage seen that is twig: the thread leaves do not hide them (ESTIMATE).
pub const RABBIT_TWIG_SHARE: f32 = 0.33;
/// Spent heads: papery bracts and bristles that stay on the plant all winter (ESTIMATE).
pub const RABBIT_STRAW: [f32; 3] = [0.46, 0.40, 0.30];

pub const RABBITBRUSH: ShrubKind = ShrubKind {
    name: "rubber rabbitbrush",
    height_m: [0.46, 0.65, 0.85],
    width: 1.34,
    foot: 0.33,
    lobes: 14,
    lobe_r: 0.30,
    lobe_flat: 0.75,
    stems: 45,
    stem_r: 0.006,
    spread: 0.13,
    crook: 0.10,
    bark: [0.34, 0.32, 0.28],
    leaf: Leaf::Narrow,
    leaf_m: [0.038, 0.0011],
    leaf_up: 0.8,
    lai: 1.2,
    // two thirds leaf, one third white twig
    refl: [0.242, 0.246, 0.186],
    trans: [0.033, 0.047, 0.011],
    days: [95.0, 140.0, 300.0, 318.0],
    autumn: [0.31, 0.28, 0.18],
    accent: [0.685, 0.430, 0.020],
    accent_share: 0.60,
    accent_days: [225.0, 300.0],
    clonal: false,
    share: [0.001, 0.0, 0.0, 0.06, 0.0, 0.0],
    elev_m: [1280.0, 1310.0, 2010.0, 2290.0],
    north: -0.3,
};

pub const BITTERBRUSH: ShrubKind = ShrubKind {
    name: "antelope bitterbrush",
    height_m: [0.28, 0.63, 1.04],
    width: 2.0,
    foot: 0.05,
    lobes: 9,
    lobe_r: 0.38,
    lobe_flat: 0.55,
    stems: 6,
    stem_r: 0.021,
    spread: 0.15,
    crook: 0.7,
    bark: [0.125, 0.105, 0.085],
    leaf: Leaf::Oval,
    leaf_m: [0.012, 0.006],
    leaf_up: 0.3,
    lai: 2.0,
    refl: [0.085, 0.108, 0.052],
    trans: [0.040, 0.060, 0.006],
    days: [90.0, 130.0, 285.0, 315.0],
    autumn: [0.17, 0.11, 0.05],
    accent: [0.62, 0.54, 0.18],
    accent_share: 0.35,
    accent_days: [122.0, 165.0],
    clonal: false,
    share: [0.145, 0.10, 0.20, 0.50, 0.09, 0.08],
    elev_m: [1220.0, 1400.0, 2590.0, 2775.0],
    north: -0.2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plant {
    Sagebrush = 0,
    Rabbitbrush = 1,
    Bitterbrush = 2,
}

/// What a stretch of steppe is. Utah range plots fall in three groups, not in one even mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Sage = 0,
    /// Burnt, slid, washed or gravelly: rabbitbrush has come in.
    Disturbed = 1,
    Bitter = 2,
}

/// Plants in 1024 that are rabbitbrush, bitterbrush (rest sagebrush), and shrub cells of 1024 that
/// hold a plant at all (density relative to plain sagebrush), by `Ground`.
const MIX: [[u32; 3]; 3] = [[15, 23, 1024], [398, 122, 360], [2, 531, 716]];
/// Stretches of 1024 that are disturbed (below 2,010 m) and bitterbrush ground.
const DISTURBED: u32 = 140;
const BITTER: u32 = 193;
/// Mean width of a stretch in lattice cells of 2 m: 96 m (ESTIMATE; burns are larger).
const PATCH: i32 = 48;
/// A plant takes the ground of a point up to this many cells away, so stretches have no edge.
const RAGGED: i32 = 12;

/// `stw_procgen_core::noise::pcg3d`, repeated so that this file tests alone.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for k in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        if k == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}

fn hash(c: [i32; 3], seed: u32) -> [u32; 3] {
    let h = pcg3d([c[0] as u32 ^ seed, c[1] as u32, c[2] as u32]);
    pcg3d([h[0], h[1] ^ seed, h[2]])
}

/// Integer ramp from 0 at `a` to 1024 at `b` (either order).
fn ramp(a: i32, b: i32, x: i32) -> u32 {
    ((x - a) * 1024 / (b - a)).clamp(0, 1024) as u32
}

/// Hash of the stretch around a lattice cell: the nearest of the jittered stretch centres.
fn stretch(cell: [i32; 3], seed: u32) -> [u32; 3] {
    let j = hash(cell, seed ^ 0x7261_6262);
    let p: [i32; 3] = std::array::from_fn(|k| cell[k] + (j[k] % (2 * RAGGED as u32 + 1)) as i32 - RAGGED);
    let home = p.map(|v| v.div_euclid(PATCH));
    let (mut best, mut out) = (i64::MAX, [0; 3]);
    for n in 0..27 {
        let c = [home[0] + n % 3 - 1, home[1] + n / 3 % 3 - 1, home[2] + n / 9 - 1];
        let h = hash(c, seed ^ 0x6269_7474);
        let d: i64 = (0..3).map(|k| (c[k] as i64 * PATCH as i64 + (h[k] % PATCH as u32) as i64 - p[k] as i64).pow(2)).sum();
        if d < best {
            (best, out) = (d, hash(c, seed ^ 0x6572_6963));
        }
    }
    out
}

/// Ground of a cell. `elev_m`: whole metres. `disturbed`: the caller knows of a wash, slide or burn.
pub fn ground(cell: [i32; 3], seed: u32, elev_m: i32, disturbed: bool) -> Ground {
    let u = stretch(cell, seed)[0] >> 22;
    let e = RABBITBRUSH.elev_m.map(|v| v as i32);
    let b = BITTERBRUSH.elev_m.map(|v| v as i32);
    let d = DISTURBED * ramp(e[0], e[1], elev_m).min(ramp(e[3], e[2], elev_m)) / 1024;
    let bitter = BITTER * ramp(b[0], b[1], elev_m).min(ramp(b[3], b[2], elev_m)) / 1024;
    if disturbed || u < d {
        Ground::Disturbed
    } else if u >= 1024 - bitter {
        Ground::Bitter
    } else {
        Ground::Sage
    }
}

/// The plant of a steppe cell that the shrub cover has filled; `None` leaves it to the grass.
pub fn plant(cell: [i32; 3], seed: u32, elev_m: i32, disturbed: bool) -> Option<Plant> {
    let [rabbit, bitter, keep] = MIX[ground(cell, seed, elev_m, disturbed) as usize];
    let h = hash(cell, seed ^ 0x706c_616e);
    let u = h[0] >> 22;
    if h[1] >> 22 >= keep {
        None
    } else if u < rabbit {
        Some(Plant::Rabbitbrush)
    } else if u < rabbit + bitter {
        Some(Plant::Bitterbrush)
    } else {
        Some(Plant::Sagebrush)
    }
}

/// Quantiles in 1024ths, and heights and crown widths (mm) there: means of 45, 54 and 81 plots.
const Q: [u32; 7] = [0, 102, 256, 512, 768, 922, 1024];
const SIZE_MM: [[[u32; 7]; 2]; 3] = [
    [[240, 460, 530, 600, 700, 790, 940], [330, 670, 750, 860, 970, 1050, 1300]],
    [[300, 460, 530, 620, 740, 850, 1270], [360, 530, 670, 860, 1000, 1370, 1750]],
    [[220, 280, 390, 530, 780, 1040, 1930], [200, 700, 970, 1160, 1560, 1960, 2900]],
];
/// Share (of 1024) of plants whose width has the rank of their height (rank correlation of the plots).
const TIED: [u32; 3] = [758, 758, 614];

fn quantile(t: &[u32; 7], u: u32) -> u32 {
    let i = (1..6).find(|&i| u < Q[i]).unwrap_or(6);
    t[i - 1] + (t[i] - t[i - 1]) * (u - Q[i - 1]) / (Q[i] - Q[i - 1])
}

/// Height and crown width (mm). Half of the plants have the size of their stretch, half their own.
pub fn size_mm(p: Plant, cell: [i32; 3], seed: u32) -> [u32; 2] {
    let (s, h, g) = (stretch(cell, seed), hash(cell, seed ^ 0x7369_7a65), hash(cell, seed ^ 0x7769_6465));
    let of_stretch = h[0] >> 31 == 0;
    let u = if of_stretch { s[1] >> 22 } else { h[1] >> 22 };
    let w = if g[0] >> 22 < TIED[p as usize] {
        u
    } else if of_stretch {
        s[2] >> 22
    } else {
        h[2] >> 22
    };
    let t = &SIZE_MM[p as usize];
    [quantile(&t[0], u), quantile(&t[1], w)]
}

/// Mean crown area (m^2) of `size_mm`, integrated over its quantiles, for the far cover: plants
/// per m^2 times this.
pub const MEAN_CROWN_M2: [f32; 3] = [0.601, 0.703, 1.525];

/// Flower heads on a day of the year, 1,700 m: share open, share spent but still on the plant.
/// Rabbitbrush blooms mid-August to October and holds straw heads into the next summer.
pub fn heads(p: Plant, day: f32) -> [f32; 2] {
    let up = |a: f32, b: f32| ((day - a) / (b - a)).clamp(0.0, 1.0);
    match p {
        Plant::Sagebrush => [0.0; 2],
        Plant::Rabbitbrush => [up(225.0, 250.0) * (1.0 - up(280.0, 305.0)), up(280.0, 305.0) * (1.0 - 0.25 * up(330.0, 365.0)) + 0.75 * (1.0 - up(20.0, 190.0))],
        Plant::Bitterbrush => [up(122.0, 135.0) * (1.0 - up(150.0, 165.0)), 0.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u32 = 0x5EED;

    /// Lattice cells spread over about 90 km, so that they fall in many stretches.
    fn cells(n: i32) -> impl Iterator<Item = [i32; 3]> {
        (0..n).map(|i| [-930_000 + i % 211 * 211, 2_290_000 + i / 211 % 197 * 233, 2_070_000 + i / 41_567 * 97])
    }

    fn mix(elev: i32, disturbed: bool) -> [f64; 4] {
        let mut n = [0.0; 4];
        let all = 80_000;
        for c in cells(all) {
            n[plant(c, SEED, elev, disturbed).map_or(3, |p| p as usize)] += 1.0;
        }
        let plants = n[0] + n[1] + n[2];
        [n[0] / plants, n[1] / plants, n[2] / plants, n[3] / all as f64]
    }

    /// Plots below 2,010 m: rabbitbrush 3 to 6% of the plants, bitterbrush 5 to 13% (table, by band).
    #[test]
    fn shares_are_those_of_the_range_plots() {
        let m = mix(1750, false);
        println!("1750 m: sage {:.3} rabbit {:.3} bitter {:.3}, empty {:.3}", m[0], m[1], m[2], m[3]);
        assert!((0.028..0.061).contains(&m[1]), "rabbitbrush {m:?}");
        assert!((0.08..0.135).contains(&m[2]), "bitterbrush {m:?}");
        let high = mix(2300, false);
        assert!(high[1] < 0.02 && (0.08..0.135).contains(&high[2]), "{high:?}");
        let burnt = mix(1750, true);
        assert!((burnt[1] - 0.389).abs() < 0.02, "disturbed ground {burnt:?}");
    }

    /// 9 of 66 plots below 2,010 m are rabbitbrush ground, 16 of 85 bitterbrush ground.
    #[test]
    fn stretches_are_as_common_as_the_plots() {
        let mut n = [0.0; 3];
        for c in cells(80_000) {
            n[ground(c, SEED, 1750, false) as usize] += 1.0 / 80_000.0;
        }
        println!("ground: {n:?}");
        assert!((n[1] - 9.0 / 66.0f64).abs() < 0.02 && (n[2] - 16.0 / 85.0f64).abs() < 0.02, "{n:?}");
    }

    /// Neighbours share their ground far more often than strangers (0.51), without a sharp edge.
    #[test]
    fn stretches_hold_together() {
        let same = |d: i32| cells(20_000).filter(|c| ground(*c, SEED, 1750, false) == ground([c[0] + d, c[1], c[2]], SEED, 1750, false)).count() as f64 / 20_000.0;
        let (near, far) = (same(2), same(5 * PATCH));
        println!("same ground at 4 m {near:.2}, at 480 m {far:.2}");
        assert!(near > 0.72 && far < 0.60, "{near} {far}");
    }

    #[test]
    fn sizes_follow_the_plots() {
        for (p, k) in [(Plant::Rabbitbrush, RABBITBRUSH), (Plant::Bitterbrush, BITTERBRUSH)] {
            let mut s: [Vec<f64>; 2] = [vec![], vec![]];
            let mut area = 0.0;
            for c in cells(40_000) {
                let v = size_mm(p, c, SEED).map(|x| x as f64 / 1000.0);
                (0..2).for_each(|i| s[i].push(v[i]));
                area += std::f64::consts::FRAC_PI_4 * v[1] * v[1] / 40_000.0;
            }
            let mean = [0, 1].map(|i| s[i].iter().sum::<f64>() / 40_000.0);
            s.iter_mut().for_each(|v| v.sort_by(f64::total_cmp));
            let q = |i: usize, t: f64| s[i][(t * 40_000.0) as usize];
            println!("{}: height {:.2} {:.2} {:.2} mean {:.3}, width {:.2} {:.2} {:.2} mean {:.3}, crown {area:.4} m2", k.name, q(0, 0.1), q(0, 0.5), q(0, 0.9), mean[0], q(1, 0.1), q(1, 0.5), q(1, 0.9), mean[1]);
            let near = |a: f64, b: f32, tol: f64| assert!((a / b as f64 - 1.0).abs() < tol, "{}: {a:.3} against {b:.3}", k.name);
            near(q(0, 0.1), k.height_m[0], 0.05);
            near(mean[0], k.height_m[1], 0.05);
            near(q(0, 0.9), k.height_m[2], 0.05);
            near(mean[1] / mean[0], k.width, 0.05);
            near(area, MEAN_CROWN_M2[p as usize], 0.03);
        }
    }

    #[test]
    fn same_address_same_plant() {
        for c in cells(1000) {
            assert_eq!(plant(c, SEED, 1700, false), plant(c, SEED, 1700, false));
            assert_eq!(size_mm(Plant::Bitterbrush, c, SEED), size_mm(Plant::Bitterbrush, c, SEED));
        }
        let differ = cells(1000).filter(|c| size_mm(Plant::Rabbitbrush, *c, SEED) != size_mm(Plant::Rabbitbrush, *c, SEED + 1)).count();
        assert!(differ > 900, "{differ}");
    }

    #[test]
    fn constants_lie_in_the_table() {
        let (r, b) = (RABBITBRUSH, BITTERBRUSH);
        // leaf (USDA, UVU): rabbitbrush 19 to 70 mm by 0.5 to 1.5 mm, bitterbrush 4 to 20 by 2 to 12
        assert!((0.019..=0.070).contains(&r.leaf_m[0]) && (0.0005..=0.0015).contains(&r.leaf_m[1]));
        assert!((0.004..=0.020).contains(&b.leaf_m[0]) && (0.002..=0.012).contains(&b.leaf_m[1]));
        // foliage is leaf and twig in their shares
        for i in 0..3 {
            let mixed = RABBIT_LEAF[i] * (1.0 - RABBIT_TWIG_SHARE) + RABBIT_TWIG[i] * RABBIT_TWIG_SHARE;
            assert!((r.refl[i] - mixed).abs() < 0.002, "{mixed}");
        }
        for k in [r, b] {
            assert!((0..3).all(|i| k.refl[i] + k.trans[i] < 0.6) && k.elev_m.is_sorted() && k.height_m.is_sorted());
            assert!(k.share.iter().all(|s| (0.0..=1.0).contains(s)));
        }
    }

    #[test]
    fn yellow_in_september_straw_in_winter() {
        let r = |d| heads(Plant::Rabbitbrush, d);
        assert!(r(262.0)[0] == 1.0 && r(262.0)[1] < 0.05 && r(200.0) == [0.0, 0.0]);
        assert!(r(1.0)[1] > 0.7 && r(320.0)[1] == 1.0 && r(320.0)[0] == 0.0 && (r(365.0)[1] - r(1.0)[1]).abs() < 0.01);
        assert!(heads(Plant::Bitterbrush, 142.0)[0] == 1.0 && heads(Plant::Bitterbrush, 262.0)[0] == 0.0);
        for d in 1..365 {
            let [open, spent] = r(d as f32);
            assert!(open + spent <= 1.0001, "day {d}: {open} {spent}");
        }
    }
}
