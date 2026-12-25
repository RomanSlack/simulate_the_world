//! Curl-leaf mountain mahogany (*Cercocarpus ledifolius*) and alderleaf mountain mahogany
//! (*C. montanus*). Every number, its source and whether it is measured, derived or an estimate:
//! docs/research/species/mahogany.md.
//!
//! The two constants dress the crowns of the shrub lattice. What they cannot carry is the
//! curl-leaf tree on open rock, where the lattice has no patch: `seat` puts single trees into
//! cracks, `tree` gives each its size, `outline` and `stem` its umbrella or round crown on a
//! twisted trunk. Existence, counts and seats come from integers only (hard rule 3).

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

pub const CURL_LEAF: ShrubKind = ShrubKind {
    name: "curl-leaf mountain mahogany",
    height_m: [2.74, 4.4, 6.1],
    width: 0.85,
    foot: 0.32,
    lobes: 7,
    lobe_r: 0.48,
    lobe_flat: 0.60,
    stems: 3,
    stem_r: 0.0137,
    spread: 0.12,
    crook: 1.0,
    bark: [0.150, 0.125, 0.105],
    leaf: Leaf::Narrow,
    leaf_m: [0.019, 0.0045],
    leaf_up: 0.4,
    lai: 3.0,
    refl: [0.070, 0.082, 0.042],
    trans: [0.015, 0.020, 0.002],
    days: EVERGREEN,
    autumn: [0.070, 0.082, 0.042],
    accent: [0.45, 0.41, 0.34],
    accent_share: 0.10,
    accent_days: [195.0, 255.0],
    clonal: false,
    share: [0.012, 0.002, 0.70, 0.03, 0.0, 0.03],
    elev_m: [1600.0, 1750.0, 2450.0, 2750.0],
    north: -0.4,
};

pub const ALDERLEAF: ShrubKind = ShrubKind {
    name: "alderleaf mountain mahogany",
    height_m: [0.66, 1.3, 2.05],
    width: 0.65,
    foot: 0.15,
    lobes: 6,
    lobe_r: 0.40,
    lobe_flat: 1.30,
    stems: 6,
    stem_r: 0.0075,
    spread: 0.25,
    crook: 0.25,
    bark: [0.170, 0.145, 0.120],
    leaf: Leaf::Oval,
    leaf_m: [0.025, 0.0125],
    leaf_up: 0.4,
    lai: 1.8,
    refl: [0.080, 0.088, 0.041],
    trans: [0.066, 0.085, 0.012],
    days: [110.0, 140.0, 270.0, 295.0],
    autumn: [0.200, 0.140, 0.065],
    accent: [0.52, 0.49, 0.43],
    accent_share: 0.20,
    accent_days: [200.0, 265.0],
    clonal: false,
    share: [0.010, 0.001, 0.010, 0.06, 0.0, 0.005],
    elev_m: [1400.0, 1600.0, 2400.0, 2700.0],
    north: 0.0,
};

/// Side of a rock cell (m, map view, as the lidar counts); it holds one tree at most.
pub const CELL_M: f32 = 4.0;

/// Cells in 1024 that hold a curl-leaf tree on open rock over 31 degrees, by the octant the
/// slope faces (0 north, clockwise): 23% of the 2 to 8 m crowns the lidar counts on north and
/// 39% on south faces of Mount Olympus, 40 and 80 trees per hectare.
pub const ROCK_CHANCE: [u32; 8] = [65, 65, 98, 131, 131, 131, 98, 65];

/// The same (cells in 1024) for a pure stand: 337 stout trees per hectare.
pub const STAND_CHANCE: u32 = 552;

/// Height (cm) at these places of the distribution, in 1/64: Forest Service plots of the seven
/// Wasatch counties, 491 trees.
const HEIGHT: [(u32, u32); 9] = [(0, 152), (3, 244), (6, 274), (16, 366), (32, 457), (48, 518), (58, 610), (61, 640), (64, 792)];
/// Height of the lowest leaves over tree height, in 1/64, at the same places: 1 - crown ratio.
const FOOT: [(u32, u32); 8] = [(0, 1), (3, 3), (6, 6), (16, 13), (32, 20), (48, 29), (58, 38), (64, 42)];
/// Trees in 1024 with at most 1, 2, .. 8 stems from the root crown.
const STEMS: [u32; 8] = [390, 603, 742, 838, 903, 947, 970, 1024];

/// procgen-core's `pcg3d` (PCG3D, Jarzynski and Olano 2020), copied so that this file tests alone.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let mix = |v: &mut [u32; 3]| (0..3).for_each(|i| v[i] = v[i].wrapping_add(v[(i + 1) % 3].wrapping_mul(v[(i + 2) % 3])));
    mix(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    mix(&mut v);
    v
}

fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

/// Value of a distribution given at places in 1/64.
fn at_place(table: &[(u32, u32)], u: f32) -> f32 {
    let x = 64.0 * u;
    let i = (1..table.len() - 1).find(|&i| x < table[i].0 as f32).unwrap_or(table.len() - 1);
    let (a, b) = (table[i - 1], table[i]);
    a.1 as f32 + (b.1 as f32 - a.1 as f32) * (x - a.0 as f32) / (b.0 - a.0) as f32
}

/// Where the tree of a cell stands (m from the cell's corner), if the cell holds one. Of four
/// places the one with the highest `crack` wins, so pass an integer that is larger the deeper the
/// joint or ledge there (all equal: any place). `chance`: cells in 1024.
pub fn seat(cell: [i32; 2], seed: u32, chance: u32, crack: impl Fn([f32; 2]) -> u32) -> Option<[f32; 2]> {
    let h = pcg3d([cell[0] as u32, cell[1] as u32, seed ^ 0x4345_4c45]);
    if h[0] >> 22 >= chance {
        return None;
    }
    let j = pcg3d(h);
    // within the middle 2 m of the cell: two trees are never closer than 2 m
    let place = |k: u32| [1.0 + 1.2 * (k & 1) as f32 + 0.8 * unit(j[0]), 1.0 + 1.2 * (k >> 1) as f32 + 0.8 * unit(j[1])];
    (0..4).map(|k| k ^ (h[1] >> 30)).map(|k| (crack(place(k)), place(k))).reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|x| x.1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub height: f32,
    /// Crown radius (m).
    pub radius: f32,
    /// Height of the lowest leaves (m).
    pub foot: f32,
    /// Flat-bottomed umbrella crown on bare limbs; else round.
    pub umbrella: bool,
    pub stems: u32,
    /// Radius of one stem at the base (m).
    pub stem_radius: f32,
    pub seed: u32,
}

pub fn tree(cell: [i32; 2], seed: u32) -> Tree {
    let a = pcg3d([cell[0] as u32, cell[1] as u32, seed ^ 0x5452_4545]);
    let b = pcg3d(a);
    let height = 0.01 * at_place(&HEIGHT, unit(a[0]));
    let radius = 0.5 * CURL_LEAF.width * height * (0.75 + 0.5 * unit(a[1]));
    let umbrella = a[2] & 7 < 3;
    let foot = height * at_place(&FOOT, unit(b[0])) / 64.0;
    let stems = 1 + STEMS.iter().filter(|c| b[1] >> 22 >= **c).count() as u32;
    // the plots give one diameter per tree, the root of the summed squares: share it out
    let stem_radius = 0.005 * (1.661 + 0.931 * height.ln()).exp() / (stems as f32).sqrt();
    Tree { height, radius, foot, umbrella, stems, stem_radius, seed: b[2] }
}

/// Crown radius over the full radius at `t` from the lowest leaves (0) to the top (1).
pub fn outline(umbrella: bool, t: f32) -> f32 {
    let widest = if umbrella { 0.25 } else { 0.5 };
    let x = if t < widest { (t - widest) / widest } else { (t - widest) / (1.0 - widest) };
    (1.0 - x * x).max(0.0).sqrt()
}

/// Point `t` (0 ground, 1 under the crown's middle) of stem `k`: metres east, north, up from the
/// seat. `downhill` is the unit vector out of the slope: on rock a trunk leaves the crack outward
/// and then turns up. `steep` 0 on level ground, 1 on a wall.
pub fn stem(tr: &Tree, k: u32, t: f32, downhill: [f32; 2], steep: f32) -> [f32; 3] {
    let h = pcg3d([tr.seed, k, 0x5354]);
    let turn = std::f32::consts::TAU * (k as f32 * 0.618_034 + unit(tr.seed)).fract();
    let lean = tr.radius * if tr.stems > 1 { 0.25 + 0.35 * unit(h[0]) } else { 0.15 * unit(h[0]) };
    let up = tr.foot + 0.5 * (tr.height - tr.foot);
    // two bends out of step make the twist
    let bend = 0.09 * up * (1.0 - t) * t * 4.0;
    let (p, q) = (std::f32::consts::TAU * unit(h[1]), 5.0 + 3.0 * unit(h[2]));
    let out = steep * 0.45 * tr.radius * (1.0 - (1.0 - t) * (1.0 - t));
    [
        lean * t * turn.cos() + bend * (p + q * t).sin() + out * downhill[0],
        lean * t * turn.sin() + bend * (p + 0.8 * q * t).cos() + out * downhill[1],
        up * t,
    ]
}

/// Mean crown area of a tree (m2): integral of the height table times the width's spread.
pub fn mean_crown_area() -> f32 {
    let h2: f32 = HEIGHT.windows(2).map(|w| (w[1].0 - w[0].0) as f32 / 64.0 * ((w[0].1 * w[0].1 + w[0].1 * w[1].1 + w[1].1 * w[1].1) as f32 / 3.0)).sum::<f32>() * 1e-4;
    std::f32::consts::FRAC_PI_4 * CURL_LEAF.width * CURL_LEAF.width * h2 * (1.0 + 0.5 * 0.5 / 12.0)
}

/// Mean ground cover for a chance in 1024: what a far view must show (rule 4). Trees keep 2 m
/// apart, so their crowns overlap less than scattered ones would (exponent fitted to the layout).
pub fn mean_cover(chance: u32) -> f32 {
    1.0 - (1.0 - chance as f32 / 1024.0 * mean_crown_area() / (CELL_M * CELL_M) / 1.5).powf(1.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, share: f32) -> bool {
        (a - b).abs() <= share * b.abs()
    }
    fn trees(n: i32) -> Vec<Tree> {
        (0..n).map(|i| tree([i, 7 * i - 900], 3)).collect()
    }
    fn place(v: &mut [f32], p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(p * (v.len() - 1) as f32) as usize]
    }

    #[test]
    fn heights_are_the_plots() {
        let mut h: Vec<f32> = trees(20_000).iter().map(|t| t.height).collect();
        assert!(near(h.iter().sum::<f32>() / 20_000.0, 4.43, 0.03));
        for (p, want) in [(0.05, 2.44), (0.10, 2.74), (0.25, 3.66), (0.50, 4.57), (0.75, 5.18), (0.90, 6.10), (0.95, 6.40)] {
            let got = place(&mut h, p);
            assert!(near(got, want, 0.03), "place {p}: {got} for {want}");
        }
        assert!(h[0] >= 1.5 && h[19_999] < 8.0);
    }

    #[test]
    fn crowns_stems_and_trunks_are_the_tables() {
        let t = trees(20_000);
        let n = t.len() as f32;
        let mean = |f: &dyn Fn(&Tree) -> f32| t.iter().map(f).sum::<f32>() / n;
        assert!(near(mean(&|t| 2.0 * t.radius / t.height), 0.85, 0.01));
        assert!(near(mean(&|t| t.stems as f32), 2.7, 0.06));
        assert!((mean(&|t| (t.stems == 1) as u32 as f32) - 0.381).abs() < 0.015);
        let mut foot: Vec<f32> = t.iter().map(|t| t.foot / t.height).collect();
        assert!((place(&mut foot, 0.5) - 0.32).abs() < 0.02 && (place(&mut foot, 0.1) - 0.10).abs() < 0.02 && (place(&mut foot, 0.9) - 0.60).abs() < 0.02);
        // diameter at the root crown, all stems together: 21 cm at the middle tree
        let mut d: Vec<f32> = t.iter().map(|t| 200.0 * t.stem_radius * (t.stems as f32).sqrt()).collect();
        assert!(near(place(&mut d, 0.5), 20.57, 0.08), "{}", d[10_000]);
        // the constant is a tree of three stems and mean height
        let three: Vec<f32> = t.iter().filter(|t| t.stems == CURL_LEAF.stems && near(t.height, 4.4, 0.05)).map(|t| t.stem_radius / t.height).collect();
        let r = three.iter().sum::<f32>() / three.len() as f32;
        assert!(near(r, CURL_LEAF.stem_r, 0.05), "{r}");
        assert!((mean(&|t| t.umbrella as u32 as f32) - 0.375).abs() < 0.01);
    }

    /// Trees laid out on cells, sampled on a grid: the near cover is the far cover.
    #[test]
    fn near_cover_is_the_far_cover() {
        for chance in [ROCK_CHANCE[0], ROCK_CHANCE[4], 280, STAND_CHANCE] {
            let n = 300;
            let all: Vec<Option<([f32; 2], f32)>> = (0..n * n).map(|i| [i % n, i / n]).map(|c| seat(c, 5, chance, |_| 0).map(|s| (s, tree(c, 5).radius))).collect();
            let used = all.iter().flatten().count() as f32 / (n * n) as f32;
            assert!(near(used, chance as f32 / 1024.0, 0.05), "{chance}: {used}");
            let (mut hit, mut m) = (0u32, 0u32);
            for i in 2 * 4..(n - 2) * 4 {
                for j in 2 * 4..(n - 2) * 4 {
                    let p = [i as f32 + 0.5, j as f32 + 0.5];
                    let (a, b) = (i / 4, j / 4);
                    hit += (-1..=1).flat_map(|y| (-1..=1).map(move |x| [a + x, b + y])).any(|c| {
                        all[(c[1] * n + c[0]) as usize].is_some_and(|(s, r)| (c[0] as f32 * 4.0 + s[0] - p[0]).powi(2) + (c[1] as f32 * 4.0 + s[1] - p[1]).powi(2) < r * r)
                    }) as u32;
                    m += 1;
                }
            }
            let (cover, far) = (hit as f32 / m as f32, mean_cover(chance));
            println!("chance {chance}: near {cover:.4} far {far:.4}");
            assert!(near(cover, far, 0.03), "{chance}: near {cover} far {far}");
        }
        // pure stands: the plots' live canopy cover, 10th to 90th percentile
        assert!((0.11..0.65).contains(&mean_cover(STAND_CHANCE)));
    }

    #[test]
    fn spacing_is_open_and_never_under_2_m() {
        let n = 200;
        let s: Vec<[f32; 2]> = (0..n * n).map(|i| [i % n, i / n]).filter_map(|c| seat(c, 9, STAND_CHANCE, |_| 0).map(|p| [c[0] as f32 * 4.0 + p[0], c[1] as f32 * 4.0 + p[1]])).collect();
        let mut nn: Vec<f32> = s.iter().take(2_000).map(|a| s.iter().filter(|b| *b != a).map(|b| (a[0] - b[0]).hypot(a[1] - b[1])).fold(f32::MAX, f32::min)).collect();
        assert!(nn.iter().all(|d| *d >= 2.0));
        // lidar, free-standing crowns on steep south faces: 10%, 50%, 90% at 2.2 to 3.0, 3.6 to 4.1, 5.7 to 6.3 m
        let (a, b, c) = (place(&mut nn, 0.1), place(&mut nn, 0.5), place(&mut nn, 0.9));
        println!("nearest neighbour {a:.2} {b:.2} {c:.2}");
        assert!((2.2..3.0).contains(&a) && (3.2..4.1).contains(&b) && (4.0..6.3).contains(&c));
    }

    #[test]
    fn trees_seat_in_the_deepest_crack() {
        let crack = |p: [f32; 2]| (100.0 * p[0]) as u32;
        let (mut with, mut without) = (0.0, 0.0);
        for i in 0..2_000 {
            let c = [i, -i];
            with += seat(c, 1, 1024, crack).unwrap()[0];
            without += seat(c, 1, 1024, |_| 0).unwrap()[0];
        }
        assert!(near(without / 2_000.0, 2.0, 0.03) && near(with / 2_000.0, 2.6, 0.03));
        // the crack moves a tree, it never makes or removes one
        for i in 0..2_000 {
            assert_eq!(seat([i, 4], 1, 131, crack).is_some(), seat([i, 4], 1, 131, |_| 0).is_some());
        }
    }

    #[test]
    fn umbrella_and_round() {
        for u in [false, true] {
            assert!(outline(u, 0.0) < 0.01 && outline(u, 1.0) < 0.01);
            assert!((0..=100).map(|i| outline(u, i as f32 / 100.0)).fold(0.0, f32::max) > 0.999);
        }
        assert!(outline(true, 0.05) > 0.55 && outline(false, 0.05) < 0.45);
    }

    #[test]
    fn stems_twist_and_lean_out_of_the_wall() {
        for t in trees(1_500) {
            for k in 0..t.stems {
                let p = |x: f32| stem(&t, k, x, [0.0, -1.0], 1.0);
                assert_eq!(p(0.0)[2], 0.0);
                assert!(p(1.0)[2] < t.height && p(1.0)[2] > t.foot);
                assert!(p(1.0)[0].hypot(p(1.0)[1]) < 1.1 * t.radius);
                // path over chord: bent, not coiled
                let len: f32 = (0..64).map(|i| (0..3).map(|c| (p((i + 1) as f32 / 64.0)[c] - p(i as f32 / 64.0)[c]).powi(2)).sum::<f32>().sqrt()).sum();
                let q = len / (0..3).map(|c| p(1.0)[c].powi(2)).sum::<f32>().sqrt();
                assert!((1.005..1.35).contains(&q), "{q}");
            }
            let flat = stem(&t, 0, 1.0, [0.0, -1.0], 0.0);
            assert!(stem(&t, 0, 1.0, [0.0, -1.0], 1.0)[1] < flat[1]);
        }
    }

    #[test]
    fn the_same_address_gives_the_same_tree() {
        let all = |seed| (0..1_000).map(|i| (seat([i, -7], seed, 300, |_| 0), tree([i, -7], seed))).collect::<Vec<_>>();
        assert_eq!(all(1), all(1));
        assert_ne!(all(1), all(2));
    }

    #[test]
    fn constants_stay_in_the_measured_ranges() {
        let (c, a) = (&CURL_LEAF, &ALDERLEAF);
        // leaves: 13 to 25 mm; 13 to 51 mm
        assert!((0.0127..=0.0254).contains(&c.leaf_m[0]) && c.leaf_m[0] >= 4.0 * c.leaf_m[1]);
        assert!((0.0127..=0.0508).contains(&a.leaf_m[0]) && near(a.leaf_m[1], 0.5 * a.leaf_m[0], 0.01));
        for k in [c, a] {
            assert!(k.elev_m.is_sorted() && k.days.is_sorted() && k.share.iter().all(|x| (0.0..=1.0).contains(x)));
            assert!((1.0..=1.3).contains(&(k.refl[1] / k.refl[0])), "grey-green");
        }
        // evergreen and dark: little light through the leaf
        assert_eq!(c.days, EVERGREEN);
        assert!(c.trans[1] < 0.3 * a.trans[1]);
        // alderleaf crown colour against the one measured spectrum pair (two branches)
        for (got, want) in a.refl.iter().zip([0.0401, 0.0426, 0.0238]) {
            assert!((1.6..2.3).contains(&(got / want)));
        }
    }
}
