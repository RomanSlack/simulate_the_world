//! Broom snakeweed (*Gutierrezia sarothrae*) and plains prickly pear (*Opuntia polyacantha*): the two
//! small plants between the sagebrush of the dry benches. Numbers, sources and what is only an
//! estimate: `docs/research/species/snakeweed-cactus.md`. Both are ankle high and a hand wide, so they
//! have their own lattice of 0.5 m and not the 2 m crowns of the shrub layer. What stands where, how
//! many and which colour come from integers only.

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

/// Size and look of a snakeweed for the drawer. `share` is 0: `plant` below places it.
pub const SNAKEWEED: ShrubKind = ShrubKind {
    name: "broom snakeweed",
    height_m: [0.156, 0.220, 0.289],
    width: 1.26,
    foot: 0.25,
    lobes: 12,
    lobe_r: 0.32,
    lobe_flat: 0.7,
    stems: 60,
    stem_r: 0.0055,
    spread: 0.15,
    crook: 0.05,
    bark: [0.27, 0.23, 0.17],
    leaf: Leaf::Narrow,
    leaf_m: [0.035, 0.0018],
    leaf_up: 0.7,
    lai: 1.8,
    refl: [0.125, 0.145, 0.050],
    trans: [0.040, 0.055, 0.006],
    days: [95.0, 135.0, 300.0, 325.0],
    autumn: [0.30, 0.23, 0.14],
    accent: [0.62, 0.49, 0.03],
    accent_share: 0.40,
    accent_days: [221.0, 291.0],
    clonal: false,
    share: [0.0; COMMS],
    elev_m: [1280.0, 1300.0, 2106.0, 2600.0],
    north: -0.3,
};

/// Skin of a pad, its spines, and the share of a pad's outline that spines hide (ESTIMATE).
pub const PAD_SKIN: [f32; 3] = [0.100, 0.125, 0.060];
pub const SPINE: [f32; 3] = [0.50, 0.47, 0.40];
pub const SPINE_SHARE: f32 = 0.15;
/// Petals: yellow, or pink to magenta (ESTIMATE from photos). A clump has one of them.
pub const PETAL: [[f32; 3]; 2] = [[0.64, 0.58, 0.14], [0.52, 0.06, 0.20]];
/// Clumps of 1024 with yellow flowers: 7 of 14 photographs from the Wasatch.
const YELLOW: u32 = 512;
/// Share of the pads' outline under open flowers in mid June (ESTIMATE).
pub const PETAL_SHARE: f32 = 0.08;
/// Width of an open flower, spine length and areole spacing (m).
pub const FLOWER_M: f32 = 0.055;
pub const SPINE_M: f32 = 0.040;
pub const AREOLE_M: f32 = 0.030;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plant {
    Snakeweed = 0,
    PricklyPear = 1,
}

/// Side of a lattice cell (m). One address must stand for 0.25 m2 of ground.
pub const CELL_M: f32 = 0.5;
/// Stretches of ground with one density: 64 m (ESTIMATE; a range plot is 30 m by 150 m), and how many
/// cells far a point may take the ground of another, so that they have no edge.
const PATCH: i32 = 128;
const RAGGED: i32 = 24;

/// Middle elevations (m) of the plots' bands, and stretches of 1024 there that hold the plant.
const BAND_M: [i32; 6] = [1392, 1707, 1920, 2106, 2350, 2600];
const PRESENT: [[u32; 6]; 2] = [[809, 717, 625, 644, 132, 0], [184, 394, 535, 522, 379, 0]];

/// Quantiles in 1024ths, and there: plants per 2^20 cells where present, height and width (mm).
const Q: [u32; 7] = [0, 102, 256, 512, 768, 922, 1024];
const DENSITY: [[u32; 7]; 2] = [[1285, 1285, 5190, 18796, 66060, 112722, 314573], [1285, 1285, 3880, 7786, 28495, 77463, 167772]];
const SIZE_MM: [[[u32; 7]; 2]; 2] = [
    [[85, 156, 186, 215, 241, 289, 394], [102, 191, 229, 257, 310, 385, 635]],
    [[64, 89, 102, 127, 140, 165, 203], [51, 203, 223, 279, 347, 438, 622]],
];
/// Plants of 1024 whose width has the rank of their height (rank correlation of the plots).
const TIED: [u32; 2] = [788, 532];

/// Mean over all plants of the crown's area (m2), and the share of it that leaf, stem or pad covers
/// from above. Far cover: plants per m2 (`density_m2`) times both.
pub const MEAN_CROWN_M2: [f32; 2] = [0.0695, 0.0783];
pub const CROWN_FILL: [f32; 2] = [0.59, 0.37];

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

/// Address of a cell: cube face, column, row.
pub type Cell = [i32; 3];

fn hash(c: Cell, seed: u32) -> [u32; 3] {
    let h = pcg3d([c[0] as u32 ^ seed, c[1] as u32, c[2] as u32]);
    pcg3d([h[0], h[1] ^ seed, h[2]])
}

/// Table `t` at `x` of the knots `k`, in integers.
fn table<const N: usize>(k: impl Fn(usize) -> i64, t: &[u32; N], x: i64) -> u32 {
    let i = (1..N - 1).find(|&i| x < k(i)).unwrap_or(N - 1);
    let (a, b) = (k(i - 1), k(i));
    let (p, q) = (t[i - 1] as i64, t[i] as i64);
    (p + (q - p) * (x.clamp(a, b) - a) / (b - a)) as u32
}

fn quantile(t: &[u32; 7], u: u32) -> u32 {
    table(|i| Q[i] as i64, t, u as i64)
}

/// Address of the stretch a cell belongs to: the nearest of the jittered centres.
fn stretch(c: Cell, seed: u32) -> Cell {
    let j = hash(c, seed ^ 0x736e_616b);
    let p = [1, 2].map(|k| c[k] + (j[k] % (2 * RAGGED as u32 + 1)) as i32 - RAGGED);
    let home = p.map(|v| v.div_euclid(PATCH));
    (0..9)
        .map(|n| [c[0], home[0] + n % 3 - 1, home[1] + n / 3 - 1])
        .min_by_key(|s| {
            let h = hash(*s, seed ^ 0x7765_6564);
            (0..2).map(|k| (s[k + 1] as i64 * PATCH as i64 + (h[k] % PATCH as u32) as i64 - p[k] as i64).pow(2)).sum::<i64>()
        })
        .unwrap()
}

/// Plants of each kind per 2^20 cells on the ground around a cell. `elev_m`: whole metres.
fn density(c: Cell, seed: u32, elev_m: i32) -> [u32; 2] {
    let s = stretch(c, seed);
    [0, 1].map(|p| {
        let h = hash(s, seed ^ 0x6f70_756e ^ p as u32);
        let here = table(|i| BAND_M[i] as i64, &PRESENT[p], elev_m as i64);
        if h[0] >> 22 < here { quantile(&DENSITY[p], h[1] >> 22) } else { 0 }
    })
}

/// The plant of a steppe cell, if any. The caller leaves out cells under a sagebrush crown.
pub fn plant(c: Cell, seed: u32, elev_m: i32) -> Option<Plant> {
    let [snake, pear] = density(c, seed, elev_m);
    let u = hash(c, seed ^ 0x706c_616e)[0] >> 12;
    if u < snake {
        Some(Plant::Snakeweed)
    } else if u < snake + pear {
        Some(Plant::PricklyPear)
    } else {
        None
    }
}

/// Mean plants per m2 at an elevation, for the far cover.
pub fn density_m2(p: Plant, elev_m: i32) -> f32 {
    let t = &DENSITY[p as usize];
    let mean: f32 = (1..7).map(|i| (Q[i] - Q[i - 1]) as f32 / 1024.0 * (t[i] + t[i - 1]) as f32 / 2.0).sum();
    let here = table(|i| BAND_M[i] as i64, &PRESENT[p as usize], elev_m as i64) as f32 / 1024.0;
    here * mean / 1_048_576.0 / (CELL_M * CELL_M)
}

/// Height and crown width (mm) of the plant in a cell.
pub fn size_mm(p: Plant, c: Cell, seed: u32) -> [u32; 2] {
    let h = hash(c, seed ^ 0x7369_7a65);
    let w = if h[1] >> 22 < TIED[p as usize] { h[0] } else { h[2] };
    let t = &SIZE_MM[p as usize];
    [quantile(&t[0], h[0] >> 22), quantile(&t[1], w >> 22)]
}

fn ramp(a: f32, b: f32, day: f32) -> f32 {
    ((day - a) / (b - a)).clamp(0.0, 1.0)
}

/// Share of the flowers open on a day of the year (benches, 1,400 to 1,800 m), and share of the
/// snakeweed's heads that are spent and still on the plant (to April).
pub fn heads(p: Plant, day: f32) -> [f32; 2] {
    match p {
        Plant::Snakeweed => [ramp(200.0, 235.0, day) * (1.0 - ramp(258.0, 312.0, day)), ramp(258.0, 312.0, day) + 1.0 - ramp(20.0, 120.0, day)],
        Plant::PricklyPear => [ramp(143.0, 156.0, day) * (1.0 - ramp(168.0, 190.0, day)), 0.0],
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn body(p: Plant, day: f32) -> [f32; 3] {
    match p {
        Plant::Snakeweed => {
            let d = SNAKEWEED.days;
            mix(SNAKEWEED.autumn, SNAKEWEED.refl, ramp(d[0], d[1], day) * (1.0 - ramp(d[2], d[3], day)))
        }
        Plant::PricklyPear => mix(PAD_SKIN, SPINE, SPINE_SHARE),
    }
}

/// Mean reflectance of the plants' covered part seen from above, for the far view.
pub fn mean_colour(p: Plant, day: f32) -> [f32; 3] {
    let open = heads(p, day)[0];
    match p {
        Plant::Snakeweed => mix(body(p, day), SNAKEWEED.accent, open * SNAKEWEED.accent_share),
        Plant::PricklyPear => mix(body(p, day), mix(PETAL[1], PETAL[0], YELLOW as f32 / 1024.0), open * PETAL_SHARE),
    }
}

/// The same for one plant: brighter or darker by up to 15%, more or fewer flowers by up to half.
pub fn colour(p: Plant, c: Cell, seed: u32, day: f32) -> [f32; 3] {
    let h = hash(c, seed ^ 0x636f_6c72);
    let u = [0, 1].map(|k| (h[k] >> 22) as f32 / 511.5 - 1.0);
    let open = heads(p, day)[0] * (1.0 + 0.5 * u[1]);
    let green = body(p, day).map(|v| v * (1.0 + 0.15 * u[0]));
    match p {
        Plant::Snakeweed => mix(green, SNAKEWEED.accent, open * SNAKEWEED.accent_share),
        Plant::PricklyPear => mix(green, PETAL[(h[2] >> 22 >= YELLOW) as usize], open * PETAL_SHARE),
    }
}

/// One pad of a prickly pear: an oval disc from `base` (mm: east, north, up from the plant's foot),
/// long axis along `dir`, flat side turned up as far as the axis allows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    pub base: [f32; 3],
    pub dir: [f32; 3],
    pub len: f32,
    pub width: f32,
    /// Pad it grows on; `None` lies on the ground or is rooted in it.
    pub parent: Option<u32>,
}

/// Most pads of a clump.
pub const PADS_MAX: u32 = 60;

/// The pads of a clump. The first ones stand on each other up to the clump's height, the next two
/// reach its rim, the others lie or lean between them.
pub fn pads(c: Cell, seed: u32) -> Vec<Pad> {
    let [h_mm, w_mm] = size_mm(Plant::PricklyPear, c, seed);
    let (h, r) = (h_mm as f32, w_mm as f32 / 2.0);
    let longest = (w_mm * 3 / 4).clamp(40, 150);
    let u = |i: u32, k: u32| hash([c[0], c[1], c[2]], seed ^ 0x7061_6473 ^ i.wrapping_mul(0x9e37_79b9) ^ k);
    let len = |i: u32| (60 + (u(i, 1)[0] >> 22) * 55 / 1024).min(longest);
    let tower = (h_mm * 10).div_ceil(len(0) * 9);
    let n = (w_mm * w_mm / 9200).clamp(tower + 2, PADS_MAX);
    let turn = u(0, 2)[0] as f32 / 4_294_967_296.0 * std::f32::consts::TAU;
    let mut out: Vec<Pad> = Vec::with_capacity(n as usize);
    for i in 0..n {
        let g = u(i, 3).map(|v| v as f32 / 4_294_967_296.0);
        let l = if i < tower { len(0) } else { len(i) } as f32;
        let (rise, yaw) = if i < tower {
            (h / tower as f32, turn + i as f32 * 2.6)
        } else if i < tower + 2 {
            (0.4 * h.min(l), turn + 1.2 + (i - tower) as f32 * std::f32::consts::PI)
        } else {
            ((0.15 + 0.75 * g[0]) * h.min(l), g[1] * std::f32::consts::TAU)
        };
        let up = (rise / l).min(0.95);
        let flat = (1.0 - up * up).sqrt();
        let dir = [yaw.cos() * flat, yaw.sin() * flat, up];
        let (base, parent) = if i > 0 && i < tower {
            let p = out[i as usize - 1];
            (std::array::from_fn(|k| p.base[k] + p.dir[k] * p.len), Some(i - 1))
        } else if i == 0 {
            ([-0.5 * dir[0] * l, -0.5 * dir[1] * l, 0.0], None)
        } else {
            let tip = if i < tower + 2 { r } else { r * g[2].sqrt() };
            ([yaw.cos() * (tip - flat * l), yaw.sin() * (tip - flat * l), 0.0], None)
        };
        out.push(Pad { base, dir, len: l, width: 0.8 * l, parent });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Plant::*;

    const SEED: u32 = 0x5EED;
    const N: i32 = 40_000;

    // Every number below is typed from the table's sources, not taken from the constants above.
    /// 10%, median, mean, 90% of height and width (m), and rank correlation of the two: DWR plots.
    const SIZE: [[[f64; 4]; 2]; 2] = [[[0.156, 0.215, 0.220, 0.289], [0.191, 0.257, 0.276, 0.385]], [[0.089, 0.127, 0.125, 0.165], [0.203, 0.279, 0.296, 0.438]]];
    const RANK: [f64; 2] = [0.77, 0.52];

    /// Cells spread over 70 km, so that they fall in thousands of stretches.
    fn cells(n: i32) -> impl Iterator<Item = Cell> {
        (0..n).map(|i| [4, -70_000 + i % 211 * 673, 90_000 + i / 211 * 719])
    }

    fn near(what: &str, a: f64, b: f64, tol: f64) {
        assert!((a / b - 1.0).abs() < tol, "{what}: {a:.4}, table {b:.4}");
    }

    #[test]
    fn sizes_are_those_of_the_range_plots() {
        for p in [Snakeweed, PricklyPear] {
            let v: Vec<[f64; 2]> = cells(N).map(|c| size_mm(p, c, SEED).map(|x| x as f64 / 1000.0)).collect();
            for k in 0..2 {
                let mut s: Vec<f64> = v.iter().map(|x| x[k]).collect();
                s.sort_by(f64::total_cmp);
                let q = |t: f64| s[(t * N as f64) as usize];
                let got = [q(0.1), q(0.5), s.iter().sum::<f64>() / N as f64, q(0.9)];
                println!("{p:?} {}: {got:.3?}", ["height", "width"][k]);
                (0..4).for_each(|i| near(&format!("{p:?} size {k} {i}"), got[i], SIZE[p as usize][k][i], 0.03));
            }
            // rank correlation from the share of concordant pairs (Kendall's tau counts a tie of ranks as 1)
            let tau = v.chunks(2).map(|x| ((x[0][0] - x[1][0]) * (x[0][1] - x[1][1])).signum()).sum::<f64>() / (N / 2) as f64;
            println!("{p:?} tau {tau:.2}");
            assert!(tau < RANK[p as usize] + 0.02 && tau > 0.6 * RANK[p as usize], "{p:?} {tau}");
            let area = v.iter().map(|x| std::f64::consts::FRAC_PI_4 * x[1] * x[1]).sum::<f64>() / N as f64;
            near("mean crown", area, MEAN_CROWN_M2[p as usize] as f64, 0.03);
            // DWR, mean of the plots' crowns: 0.0654 and 0.0767 m2
            near("crown of the plots", area, [0.0654, 0.0767][p as usize], 0.08);
        }
    }

    #[test]
    fn drawer_constants_are_the_plots() {
        let k = SNAKEWEED;
        for (i, t) in [0.156, 0.220, 0.289].into_iter().enumerate() {
            near("height_m", k.height_m[i] as f64, t, 0.01);
        }
        near("width over height", k.width as f64, 0.276 / 0.220, 0.02);
        // UVU: leaves 20 to 70 mm by 1 to 3 mm
        assert!((0.020..=0.070).contains(&k.leaf_m[0]) && (0.001..=0.003).contains(&k.leaf_m[1]));
        // Virginia Tech: spines to 2.5 inches, flowers 2 inches; NPS: flowers 50 to 80 mm
        assert!(SPINE_M <= 0.0635 && (0.050..=0.080).contains(&FLOWER_M));
        assert!(k.share == [0.0; COMMS] && k.elev_m.is_sorted());
    }

    /// Last reading of 185 plots: 63% hold snakeweed, 0.114 plants per m2 over all; prickly pear 42%, 0.042.
    #[test]
    fn as_many_as_on_the_range_plots() {
        // plots per band of elevation, as in the table
        let bands = [(1392, 14.0), (1707, 78.0), (1920, 56.0), (2106, 25.0), (2350, 7.0), (2700, 3.0)];
        let (mut got, mut far, mut there, mut chance) = ([0.0; 2], [0.0; 2], [0.0; 2], [0.0; 2]);
        for (e, plots) in bands {
            let n = 200_000;
            for c in cells(n) {
                let d = density(c, SEED, e);
                (0..2).for_each(|k| there[k] += (d[k] > 0) as u32 as f64 * plots / 183.0 / n as f64);
                (0..2).for_each(|k| chance[k] += d[k] as f64 / 1_048_576.0 * plots / 183.0 / n as f64 / 0.25);
                if let Some(p) = plant(c, SEED, e) {
                    got[p as usize] += plots / 183.0 / n as f64 / 0.25;
                }
            }
            for p in [Snakeweed, PricklyPear] {
                far[p as usize] += density_m2(p, e) as f64 * plots / 183.0;
            }
        }
        println!("plants per m2 {got:.4?}, far {far:.4?}, ground that holds them {there:.3?}");
        for k in 0..2 {
            near("density", got[k], [0.114, 0.042][k], 0.10);
            near("far density", far[k], chance[k], 0.03);
            near("plants drawn", got[k], chance[k], 0.05);
            near("presence", there[k], [116.0 / 185.0, 77.0 / 185.0][k], 0.06);
        }
        assert!(cells(N).all(|c| plant(c, SEED, 2700).is_none()), "none above 2,600 m");
    }

    /// Line intercept, 181 plots: snakeweed covers 0.495%, prickly pear 0.179%.
    #[test]
    fn far_cover_is_the_line_intercept() {
        for p in [Snakeweed, PricklyPear] {
            let k = p as usize;
            let cover = [0.114, 0.042][k] * MEAN_CROWN_M2[k] as f64 * CROWN_FILL[k] as f64;
            println!("{p:?} cover {cover:.5}");
            // the crown areas were measured on other plants than the counts, hence the wide limit
            assert!((0.55..1.15).contains(&(cover / [0.00495, 0.00179][k])), "{p:?} {cover}");
        }
    }

    /// iNaturalist, plants marked as flowering near the Wasatch, by week: 10%, half, 90%.
    #[test]
    fn bloom_is_when_people_saw_it() {
        for (p, week) in [(Snakeweed, [32.0, 36.0, 42.0]), (PricklyPear, [22.0, 24.0, 26.0])] {
            let open: Vec<f64> = (0..366).map(|d| heads(p, d as f32)[0] as f64).collect();
            let all: f64 = open.iter().sum();
            let day = |t: f64| {
                let mut s = 0.0;
                open.iter().position(|o| { s += o; s >= t * all }).unwrap() as f64
            };
            let got = [day(0.1), day(0.5), day(0.9)];
            println!("{p:?} open on days {got:?}");
            // middle of ISO week w: day 7 w - 3
            (0..3).for_each(|i| assert!((got[i] - (7.0 * week[i] - 3.0)).abs() <= 7.0, "{p:?} {got:?}"));
        }
        let d = SNAKEWEED.accent_days;
        assert!((d[0] - 221.0).abs() <= 3.0 && (d[1] - 291.0).abs() <= 3.0);
        // yellow on 5 September, green on 10 July, no flower on 25 December but spent heads
        assert!(heads(Snakeweed, 248.0) == [1.0, 0.0] && heads(Snakeweed, 191.0)[0] == 0.0);
        assert!(heads(Snakeweed, 359.0) == [0.0, 1.0] && heads(Snakeweed, 150.0) == [0.0, 0.0]);
    }

    #[test]
    fn far_colour_is_the_mean_of_the_near() {
        for p in [Snakeweed, PricklyPear] {
            for day in [15.0, 120.0, 160.0, 200.0, 225.0, 250.0, 290.0, 310.0, 350.0] {
                let far = mean_colour(p, day);
                let mut m = [0.0f64; 3];
                cells(N).for_each(|c| colour(p, c, SEED, day).iter().zip(&mut m).for_each(|(v, m)| *m += *v as f64 / N as f64));
                (0..3).for_each(|i| near(&format!("{p:?} day {day} channel {i}"), m[i], far[i] as f64, 0.03));
            }
        }
        // in bloom the crowns turn from green to yellow: photos, red over green above 1.05
        let (july, sept) = (mean_colour(Snakeweed, 191.0), mean_colour(Snakeweed, 248.0));
        println!("snakeweed July {july:.3?}, September {sept:.3?}; pear {:.3?}", mean_colour(PricklyPear, 250.0));
        assert!(july[0] < july[1] && sept[0] > 1.05 * sept[1] && sept[0] > 2.0 * july[0]);
    }

    #[test]
    fn clumps_fill_their_height_and_width() {
        let (mut fill, mut count, mut area) = (0.0, 0.0, 0.0);
        let n = 2000;
        for c in cells(n) {
            let [h, w] = size_mm(PricklyPear, c, SEED).map(|v| v as f32);
            let ps = pads(c, SEED);
            assert_eq!(ps, pads(c, SEED));
            assert!(ps.len() <= PADS_MAX as usize);
            let top = ps.iter().map(|p| p.base[2] + p.dir[2] * p.len).fold(0.0, f32::max);
            assert!((top / h - 1.0).abs() < 0.03, "height {top} of {h}");
            for p in &ps {
                // Virginia Tech: pads to 6 inches
                assert!(p.len <= 152.0 && p.len >= 38.0 && p.width < p.len, "{p:?}");
                assert!((p.dir.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-3);
            }
            let rim = ps.iter().map(|p| (p.base[0] + p.dir[0] * p.len).hypot(p.base[1] + p.dir[1] * p.len)).fold(0.0, f32::max);
            if w > 120.0 {
                assert!((0.97..1.20).contains(&(2.0 * rim / w)), "width {} of {w}", 2.0 * rim);
            }
            // cover from above, on a grid of 8 mm
            let g = (w / 16.0) as i32;
            let mut hit = 0;
            for x in -g..=g {
                for y in -g..=g {
                    let q = [x as f32 * 8.0, y as f32 * 8.0];
                    if q[0].hypot(q[1]) <= w / 2.0 {
                        hit += ps.iter().any(|p| {
                            let f = p.dir[0].hypot(p.dir[1]);
                            let e = [p.dir[0] / f, p.dir[1] / f];
                            let d = [q[0] - p.base[0] - p.dir[0] * p.len / 2.0, q[1] - p.base[1] - p.dir[1] * p.len / 2.0];
                            let (a, b) = ((d[0] * e[0] + d[1] * e[1]) / (f * p.len / 2.0), (d[1] * e[0] - d[0] * e[1]) / (p.width / 2.0));
                            a * a + b * b <= 1.0
                        }) as i32;
                    }
                }
            }
            fill += hit as f64 * 64.0;
            area += std::f64::consts::FRAC_PI_4 * (w * w) as f64;
            count += ps.len() as f64 / n as f64;
        }
        println!("pads per clump {count:.1}, cover of the clump {:.3}", fill / area);
        near("pad cover", fill / area, CROWN_FILL[1] as f64, 0.03);
        // line intercept over crown area, table: 0.37
        near("pad cover, table", fill / area, 0.37, 0.05);
    }

    #[test]
    fn same_address_same_plant() {
        for c in cells(1000) {
            assert_eq!(plant(c, SEED, 1700), plant(c, SEED, 1700));
            assert_eq!(size_mm(Snakeweed, c, SEED), size_mm(Snakeweed, c, SEED));
        }
        assert!(cells(1000).filter(|c| size_mm(Snakeweed, *c, SEED) != size_mm(Snakeweed, *c, SEED + 1)).count() > 950);
    }
}
