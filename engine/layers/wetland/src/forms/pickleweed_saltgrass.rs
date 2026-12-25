//! The salt shore: red pickleweed (SARU) by date, iodinebush (ALOC2) and inland saltgrass (DISP).
//! Which plant stands at which height above the salt lake, how many, their shape and colour.
//! Numbers and sources: docs/research/species/pickleweed-saltgrass.md.
//!
//! What exists comes from integers only: (plane millimetres, height above the lake in mm, seed).
//! Lengths and angles are floats made from the same hashes. The day of the year changes colour
//! and size, never which plants exist.

/// Height above the lake (mm): pickleweed from, to; saltgrass from; iodinebush from, to.
pub const PICKLEWEED_MM: [i32; 2] = [100, 900];
pub const SALTGRASS_FROM_MM: i32 = 900;
pub const IODINEBUSH_MM: [i32; 2] = [600, 2_200];
/// Borders shift by up to this much from patch to patch (mm).
pub const BORDER_MM: i32 = 150;
/// Patches held by pickleweed and saltgrass inside their belts, thousandths. The rest is mud.
pub const HELD: [u32; 2] = [450, 600];
const PATCH_MM: i32 = 3_000;

/// Pickleweed on the least and the most salty ground: plants per m^2, then height range (m).
pub const SARU_COUNT: [u32; 2] = [60, 400];
pub const SARU_HEIGHT_M: [[f32; 2]; 2] = [[0.08, 0.24], [0.04, 0.12]];
/// Share of a plant's height that its crown reaches to each side.
const SARU_CROWN: f32 = 0.28;
/// Turning day of a patch: early patches, late patches (first and last day), thousandths of each.
/// The rest stays green until it dries.
pub const TURN_DAYS: [[u32; 2]; 2] = [[120, 165], [185, 235]];
pub const TURN_SHARE: [u32; 2] = [200, 620];
/// Days from green to red; days between which the plants die and bleach.
pub const TURN_TAKES: f32 = 21.0;
pub const SARU_DRY: [f32; 2] = [288.0, 329.0];
pub const SARU_GREEN: [f32; 3] = [0.104, 0.120, 0.041];
pub const SARU_RED: [f32; 3] = [0.165, 0.054, 0.026];
pub const DRY: [f32; 3] = [0.221, 0.159, 0.081];

pub const ALOC2_CELL_MM: i32 = 3_000;
pub const ALOC2_HEIGHT_M: [f32; 2] = [0.4, 1.2];
/// Crown width over height.
pub const ALOC2_WIDTH: [f32; 2] = [1.0, 1.8];
pub const ALOC2_HUMMOCK_M: [f32; 2] = [0.10, 0.35];
pub const ALOC2_GREEN: [f32; 3] = [0.094, 0.115, 0.042];
pub const ALOC2_WOOD: [f32; 3] = [0.150, 0.105, 0.070];

/// Saltgrass shoots per m^2 of closed sod, shoot height, leaf length and width (m).
pub const DISP_SHOOTS: [u32; 2] = [2_000, 3_000];
pub const DISP_HEIGHT_M: [f32; 2] = [0.10, 0.30];
pub const DISP_LEAF_M: [f32; 2] = [0.03, 0.11];
pub const DISP_LEAF_W_M: [f32; 2] = [0.0015, 0.0035];
/// Days: first shoots, all leaves out, first browning, all brown.
pub const DISP_DAYS: [f32; 4] = [100.0, 185.0, 244.0, 309.0];
/// Same as `GREEN` and `STRAW` in layers/grass.
pub const DISP_GREEN: [f32; 3] = [0.093, 0.128, 0.049];
pub const DISP_STRAW: [f32; 3] = [0.33, 0.235, 0.112];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Bare,
    Pickleweed,
    Saltgrass,
}

fn hash(a: i32, b: i32, c: u32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [a as u32, b as u32, c] {
        h = (h ^ v).wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_215.0
}

fn within(r: [f32; 2], h: u32) -> f32 {
    r[0] + (r[1] - r[0]) * unit(h)
}

fn count(r: [u32; 2], h: u32) -> u32 {
    r[0] + (h >> 8) % (r[1] - r[0] + 1)
}

fn ramp(from: f32, to: f32, x: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// The patch (about 3 m wide, irregular) that this spot belongs to: a hash that names it.
pub fn patch(x_mm: i32, y_mm: i32, seed: u32) -> u32 {
    let (cx, cy) = (x_mm.div_euclid(PATCH_MM), y_mm.div_euclid(PATCH_MM));
    let mut near = (i64::MAX, 0u32);
    for j in cy - 1..=cy + 1 {
        for i in cx - 1..=cx + 1 {
            let h = hash(i, j, 1, seed);
            let px = i64::from(i) * i64::from(PATCH_MM) + i64::from(h % PATCH_MM as u32) - i64::from(x_mm);
            let py = i64::from(j) * i64::from(PATCH_MM) + i64::from(hash(i, j, 2, seed) % PATCH_MM as u32) - i64::from(y_mm);
            near = near.min((px * px + py * py, h));
        }
    }
    near.1
}

/// What covers the ground in a patch at this height above the lake.
pub fn ground(patch: u32, above_lake_mm: i32) -> Ground {
    let p = patch as i32;
    let z = above_lake_mm + (hash(p, 0, 3, 0) >> 8) as i32 % (2 * BORDER_MM + 1) - BORDER_MM;
    let held = (hash(p, 0, 4, 0) >> 8) % 1000;
    if z < PICKLEWEED_MM[0] {
        Ground::Bare
    } else if z < PICKLEWEED_MM[1] {
        if held < HELD[0] { Ground::Pickleweed } else { Ground::Bare }
    } else if held < HELD[1] {
        Ground::Saltgrass
    } else {
        Ground::Bare
    }
}

/// How salty the ground of a patch is, 0 to 10: dense and short, or open and tall.
pub fn salt(patch: u32) -> u32 {
    (hash(patch as i32, 0, 5, 0) >> 8) % 11
}

/// Day of the year when a pickleweed patch starts to turn red. None: green until it dries.
pub fn turn_day(patch: u32) -> Option<u32> {
    let k = (hash(patch as i32, 0, 6, 0) >> 8) % 1000;
    let h = hash(patch as i32, 0, 7, 0);
    if k < TURN_SHARE[0] {
        Some(count(TURN_DAYS[0], h))
    } else if k < TURN_SHARE[0] + TURN_SHARE[1] {
        Some(count(TURN_DAYS[1], h))
    } else {
        None
    }
}

fn saru_albedo(red: f32, day: f32) -> [f32; 3] {
    mix(mix(SARU_GREEN, SARU_RED, red), DRY, ramp(SARU_DRY[0], SARU_DRY[1], day))
}

/// Colour of a pickleweed patch. Before the seedlings of April it is last year's dry skeletons.
pub fn pickleweed_colour(patch: u32, day: f32) -> [f32; 3] {
    if day < 105.0 {
        return DRY;
    }
    let red = turn_day(patch).map_or(0.0, |d| ramp(d as f32, d as f32 + TURN_TAKES, day));
    saru_albedo(red, day)
}

/// Red share over all patches on a day, from the turning days.
pub fn mean_red(day: f32) -> f32 {
    (0..2)
        .map(|k| {
            let [a, b] = TURN_DAYS[k];
            let n = (b - a + 1) as f32;
            (a..=b).map(|d| ramp(d as f32, d as f32 + TURN_TAKES, day)).sum::<f32>() / n * TURN_SHARE[k] as f32 / 1000.0
        })
        .sum()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickleweed {
    /// Place inside its 1 m cell (mm).
    pub at_mm: [u32; 2],
    pub height_m: f32,
    pub crown_r_m: f32,
    pub azimuth: f32,
    /// Pairs of opposite branches, each pair turned by 90 degrees from the one below.
    pub pairs: u32,
    pub id: u32,
}

fn saru_count(salt: u32) -> u32 {
    SARU_COUNT[0] + (SARU_COUNT[1] - SARU_COUNT[0]) * salt / 10
}

fn saru_height(salt: u32) -> [f32; 2] {
    let t = salt as f32 / 10.0;
    [0, 1].map(|i| SARU_HEIGHT_M[0][i] + (SARU_HEIGHT_M[1][i] - SARU_HEIGHT_M[0][i]) * t)
}

/// All pickleweed plants of one 1 m cell on ground of this salt class (`salt`, 0 to 10).
/// Keep a plant where the `ground` of its own spot is pickleweed.
pub fn pickleweeds(cell: [i32; 2], salt: u32, seed: u32) -> Vec<Pickleweed> {
    (0..saru_count(salt.min(10)))
        .map(|k| {
            let id = hash(cell[0], cell[1], 100 + k, seed);
            let h = |n: u32| hash(id as i32, n as i32, 8, seed);
            let height_m = within(saru_height(salt.min(10)), h(0));
            Pickleweed {
                at_mm: [h(1) % 1000, h(2) % 1000],
                height_m,
                crown_r_m: height_m * SARU_CROWN,
                azimuth: unit(h(3)) * std::f32::consts::TAU,
                pairs: count([2, 6], h(4)),
                id,
            }
        })
        .collect()
}

/// One jointed cylinder: stem, branch or spike.
#[derive(Clone, Copy, Debug)]
pub struct Joints {
    /// Height of its foot on the plant, length, thickness (m).
    pub from_m: f32,
    pub length_m: f32,
    pub thick_m: f32,
    /// Direction (rad) and lean from vertical (rad).
    pub azimuth: f32,
    pub lean: f32,
    /// Length of the spike at its end (m), and joints along that spike.
    pub spike_m: f32,
    pub spike_joints: u32,
}

/// Stem first, then the branches from the bottom up, shorter toward the top.
pub fn stems(p: &Pickleweed) -> Vec<Joints> {
    let h = |n: u32| hash(p.id as i32, n as i32, 9, 7);
    let part = |from_m: f32, length_m: f32, azimuth: f32, lean: f32, k: u32| {
        let spike_m = within([0.010, 0.030], h(k)).min(0.5 * length_m);
        Joints { from_m, length_m, thick_m: within([0.0020, 0.0030], h(k + 1)), azimuth, lean, spike_m, spike_joints: (spike_m / 0.0022) as u32 }
    };
    let mut out = vec![part(0.0, p.height_m, p.azimuth, 0.05, 10)];
    for i in 0..p.pairs {
        let t = (i as f32 + 0.6) / (p.pairs as f32 + 0.6);
        let from = 0.65 * p.height_m * t;
        for side in 0..2 {
            let k = 20 + 8 * i + 4 * side;
            let lean = within([0.52, 0.87], h(k + 2));
            // Lowest branches reach the edge of the crown.
            let len = p.crown_r_m / 0.87f32.sin() * (1.0 - 0.6 * t);
            let turn = std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::PI * side as f32;
            out.push(part(from, len, p.azimuth + turn, lean, k));
        }
    }
    out
}

/// Mean ground cover (crown discs seen from above) inside pickleweed patches: the far form.
pub fn pickleweed_cover() -> f32 {
    (0..=10)
        .map(|s| {
            let [a, b] = saru_height(s);
            let h2 = (a * a + a * b + b * b) / 3.0;
            1.0 - (-(saru_count(s) as f32) * std::f32::consts::PI * SARU_CROWN * SARU_CROWN * h2).exp()
        })
        .sum::<f32>()
        / 11.0
}

/// Mean colour of the pickleweed belt on a day: the far form. The shade between the stems is not in it.
pub fn pickleweed_mean(day: f32) -> [f32; 3] {
    if day < 105.0 { DRY } else { saru_albedo(mean_red(day), day) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iodinebush {
    pub at_mm: [u32; 2],
    pub height_m: f32,
    pub width_m: f32,
    /// Sand gathered under the crown: height of the mound, as wide as the crown.
    pub hummock_m: f32,
    pub id: u32,
}

/// The iodinebush of a 3 m cell, if its height above the lake allows one.
pub fn iodinebush(cell: [i32; 2], above_lake_mm: i32, seed: u32) -> Option<Iodinebush> {
    let id = hash(cell[0], cell[1], 10, seed);
    let h = |n: u32| hash(id as i32, n as i32, 11, seed);
    let z = above_lake_mm + (h(0) >> 8) as i32 % (2 * BORDER_MM + 1) - BORDER_MM;
    if z < IODINEBUSH_MM[0] || z >= IODINEBUSH_MM[1] {
        return None;
    }
    let height_m = within(ALOC2_HEIGHT_M, h(1));
    Some(Iodinebush {
        at_mm: [h(2) % ALOC2_CELL_MM as u32, h(3) % ALOC2_CELL_MM as u32],
        height_m,
        width_m: height_m * within(ALOC2_WIDTH, h(4)),
        hummock_m: within(ALOC2_HUMMOCK_M, h(5)),
        id,
    })
}

/// Mean crown area per ground area where iodinebush grows: the far form.
pub fn iodinebush_cover() -> f32 {
    let sq = |r: [f32; 2]| (r[0] * r[0] + r[0] * r[1] + r[1] * r[1]) / 3.0;
    let cell = ALOC2_CELL_MM as f32 / 1000.0;
    std::f32::consts::FRAC_PI_4 * sq(ALOC2_HEIGHT_M) * sq(ALOC2_WIDTH) / (cell * cell)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaltgrassShoot {
    pub at_mm: [u32; 2],
    pub height_m: f32,
    pub azimuth: f32,
    /// Stiff leaves in two rows, left and right of the stem.
    pub leaves: u32,
    pub leaf_m: f32,
    pub leaf_w_m: f32,
}

/// Shoots of one 1 m cell of closed sod.
pub fn saltgrass(cell: [i32; 2], seed: u32) -> Vec<SaltgrassShoot> {
    (0..count(DISP_SHOOTS, hash(cell[0], cell[1], 12, seed)))
        .map(|k| {
            let id = hash(cell[0], cell[1], 10_000 + k, seed);
            let h = |n: u32| hash(id as i32, n as i32, 13, seed);
            SaltgrassShoot {
                at_mm: [h(0) % 1000, h(1) % 1000],
                height_m: within(DISP_HEIGHT_M, h(2)),
                azimuth: unit(h(3)) * std::f32::consts::TAU,
                leaves: count([4, 5], h(4)),
                leaf_m: within(DISP_LEAF_M, h(5)),
                leaf_w_m: within(DISP_LEAF_W_M, h(6)),
            }
        })
        .collect()
}

/// A tapering leaf's area against length times width.
const LEAF_FILL: f32 = 0.66;

/// One-sided leaf area per ground area of a closed sod in high summer: the far form.
pub fn saltgrass_leaf_area() -> f32 {
    let mid = |r: [f32; 2]| 0.5 * (r[0] + r[1]);
    2_500.0 * 4.5 * mid(DISP_LEAF_M) * mid(DISP_LEAF_W_M) * LEAF_FILL
}

/// Living leaves of summer's full number (0 to 1), and the mean colour of the sod on a day.
pub fn saltgrass_day(day: f32) -> (f32, [f32; 3]) {
    let live = ramp(DISP_DAYS[0], DISP_DAYS[1], day) * (1.0 - ramp(DISP_DAYS[2], DISP_DAYS[3], day));
    // Last year's straw stands until the new shoots cover it, and is not gone before June ends.
    let straw = if day < DISP_DAYS[2] { 0.5 * (1.0 - ramp(DISP_DAYS[0], DISP_DAYS[1] + 15.0, day)) } else { 1.0 - live };
    (live, mix(DISP_GREEN, DISP_STRAW, straw / (straw + live)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, share: f32, what: &str) {
        assert!((a - b).abs() <= share * b.abs(), "{what}: {a} against {b}");
    }

    #[test]
    fn belts_lie_in_the_order_of_goshen() {
        let share = |z: i32, g: Ground| (0..4000).filter(|&i| ground(hash(i, 0, 99, 1), z) == g).count() as f32 / 4000.0;
        assert_eq!(share(-100, Ground::Bare), 1.0);
        near(share(500, Ground::Pickleweed), 0.45, 0.08, "pickleweed belt");
        near(share(1500, Ground::Saltgrass), 0.60, 0.08, "saltgrass belt");
        assert_eq!(share(500, Ground::Saltgrass) + share(1500, Ground::Pickleweed), 0.0);
        let bush = |z: i32| (0..4000).filter(|&i| iodinebush([i, 3], z, 1).is_some()).count();
        assert_eq!((bush(300), bush(1200), bush(2500)), (0, 4000, 0));
    }

    #[test]
    fn plants_are_inside_the_table() {
        let mut thin = (0.0, 0);
        let mut dense = (0.0, 0);
        for c in 0..1000 {
            for (salt, sum) in [(0, &mut thin), (10, &mut dense)] {
                let cell = pickleweeds([c, -c], salt, 5);
                assert!((60..=400).contains(&cell.len()));
                for p in &cell {
                    assert!((0.04..=0.24).contains(&p.height_m));
                    sum.0 += p.height_m;
                    sum.1 += 1;
                }
            }
            let p = pickleweeds([c, 7], 5, 5)[0];
            for (i, s) in stems(&p).iter().enumerate() {
                assert!((0.002..=0.003).contains(&s.thick_m) && s.spike_m <= 0.03);
                assert!(i == 0 || (0.52..=0.87).contains(&s.lean));
                assert!(s.from_m + s.length_m * s.lean.cos() <= p.height_m * 1.01, "a branch over the top");
                assert!(i == 0 || s.length_m * s.lean.sin() <= p.crown_r_m * 1.001, "a branch outside the crown");
            }
            let b = iodinebush([c, 2], 1000, 5).unwrap();
            assert!((0.3..=1.5).contains(&b.height_m) && (1.0..=1.8).contains(&(b.width_m / b.height_m)));
            let s = saltgrass([c, 2], 5);
            assert!((2000..=3000).contains(&s.len()));
            assert!(s.iter().all(|s| (0.10..=0.30).contains(&s.height_m) && (0.02..=0.12).contains(&s.leaf_m) && (0.001..=0.0035).contains(&s.leaf_w_m)));
        }
        assert!(dense.1 > thin.1 && dense.0 / (dense.1 as f32) < thin.0 / thin.1 as f32, "denser is shorter");
    }

    #[test]
    fn colour_follows_the_photos() {
        // Red share in Utah photos, month by month (table), against the middle of the month.
        for (day, seen) in [(136.0, 0.18), (166.0, 0.07), (197.0, 0.33), (228.0, 0.68), (258.0, 0.79), (285.0, 0.80)] {
            assert!((mean_red(day) - seen).abs() < 0.16, "day {day}: {} against {seen}", mean_red(day));
        }
        // Bright red and green patches side by side on 25 June (Goshen 2020).
        let red = |p: u32, day: f32| turn_day(p).map_or(0.0, |d| ramp(d as f32, d as f32 + TURN_TAKES, day));
        let june = (0..2000).filter(|&i| red(hash(i, 0, 98, 1), 176.0) > 0.9).count();
        assert!((100..500).contains(&june), "{june}");
        let [g, r] = [pickleweed_mean(150.0), pickleweed_mean(270.0)];
        assert!(g[1] > g[0] && r[0] > 1.8 * r[1], "{g:?} {r:?}");
        assert_eq!(pickleweed_mean(340.0), DRY);
        assert!(saltgrass_day(228.0).1[1] > saltgrass_day(228.0).1[0] && saltgrass_day(228.0).0 == 1.0);
        assert_eq!(saltgrass_day(320.0), (0.0, DISP_STRAW));
    }

    #[test]
    fn far_equals_near() {
        for day in [60.0, 166.0, 176.0, 230.0, 262.0, 300.0] {
            let mut sum = [0.0f32; 3];
            for i in 0..20_000 {
                let c = pickleweed_colour(patch(i * 3_700, i * 911, 4), day);
                sum = [0, 1, 2].map(|k| sum[k] + c[k] / 20_000.0);
            }
            for k in 0..3 {
                near(sum[k], pickleweed_mean(day)[k], 0.03, "pickleweed colour");
            }
        }
        // Cover: points in the middle cell of 3 x 3, inside any crown disc.
        let (mut hit, mut all) = (0, 0);
        for c in 0..1100 {
            let base = [c * 5, c * 3];
            let mut discs = Vec::new();
            for j in -1..=1 {
                for i in -1..=1 {
                    for p in pickleweeds([base[0] + i, base[1] + j], c as u32 % 11, 5) {
                        discs.push([i as f32 + p.at_mm[0] as f32 / 1000.0, j as f32 + p.at_mm[1] as f32 / 1000.0, p.crown_r_m]);
                    }
                }
            }
            for k in 0..60 {
                let (x, y) = (unit(hash(c, k, 1, 77)), unit(hash(c, k, 2, 77)));
                all += 1;
                hit += i32::from(discs.iter().any(|d| (d[0] - x).powi(2) + (d[1] - y).powi(2) < d[2] * d[2]));
            }
        }
        near(hit as f32 / all as f32, pickleweed_cover(), 0.03, "pickleweed cover");
        let mean = (0..40_000).filter_map(|i| iodinebush([i, 9], 1000, 5)).map(|b| std::f32::consts::FRAC_PI_4 * b.width_m * b.width_m / 9.0).sum::<f32>() / 40_000.0;
        near(mean, iodinebush_cover(), 0.03, "iodinebush cover");
        let leaf = (0..1000).map(|c| saltgrass([c, 1], 5).iter().map(|s| s.leaves as f32 * s.leaf_m * s.leaf_w_m * LEAF_FILL).sum::<f32>()).sum::<f32>() / 1000.0;
        near(leaf, saltgrass_leaf_area(), 0.03, "saltgrass leaf area");
        println!("pickleweed cover {:.3}, iodinebush {:.3}, saltgrass leaf area {:.2}", pickleweed_cover(), iodinebush_cover(), saltgrass_leaf_area());
        for d in [15.0, 136.0, 176.0, 201.0, 228.0, 265.0, 300.0] {
            println!("day {d}: red {:.2} pickleweed {:.3?} saltgrass {:.3?}", mean_red(d), pickleweed_mean(d), saltgrass_day(d));
        }
    }

    #[test]
    fn same_address_same_plants() {
        for c in 0..1000 {
            assert_eq!(pickleweeds([c, 1], 3, 5), pickleweeds([c, 1], 3, 5));
            assert_eq!(patch(c * 777, -c * 333, 5), patch(c * 777, -c * 333, 5));
        }
        assert_ne!(pickleweeds([1, 1], 3, 5), pickleweeds([1, 2], 3, 5));
        // Pinned: integer decisions must not drift between machines or edits.
        assert_eq!(patch(123_456, -654_321, 5), 3_618_886_028);
    }
}
