//! Sixweeks fescue (*Vulpia octoflora*, VUOC): the native winter annual of the gaps between
//! bunchgrasses. Cheatgrass took its place; cheatgrass is introduced and not in this world
//! (ADR 0004). Table, sources and wiring: `docs/research/species/cheatgrass.md`.
//!
//! Plants stand on the grass layer's own lattice (level-26 cells, 4 candidates per cell), in
//! loose round patches: 5 plants per m2 on average, about 36 in the middle of a patch,
//! none between patches. Counts, sizes and places come from integer hashes only.

use super::spec::{Extra, Species, Tuft, pcg4d};

/// The engine draws leaves at 0.80 and culms at 0.895 of these lengths on average, so they
/// stand for a mean leaf of 45 mm and a mean culm of 162 mm.
pub const VUOC: Species = Species {
    code: "VUOC",
    name: "sixweeks fescue",
    green: GREEN,
    green_t: 0.058,
    cured: CURED,
    cured_share: 0.92,
    head: CURED,
    leaf_m: 0.056,
    culm_m: 0.181,
    width_m: 0.0010,
    base_r_m: 0.004,
    lean: [0.0, 0.35],
    droop: 0.4,
    crown_r_m: 0.016,
    leaves: 5,
    culms: 2,
    involute: true,
    head_type: 5,
};

pub const VUOC_EXTRA: Extra = Extra {
    head_len_m: 0.049,
    head_width_m: 0.005,
    nod_rad: 0.0,
    awn_m: 0.003,
    spikelets: 12,
    pheno: [79.0, 125.0, 167.0, 156.0, 180.0],
    leaf_range_m: [0.02, 0.10],
    culm_range_m: [0.076, 0.305],
    stands: &[("Big Sagebrush", 5.0, 0.0047), ("Mixed Salt Desert Scrub", 1.7, 0.0016)],
};

/// Idaho fescue leaf (`grass_fescue`, measured-optics.md): the closest measured relative.
pub const GREEN: [f32; 3] = [0.085, 0.107, 0.046];
/// `cured_grass_clean`: 7 clean samples, annual medusahead among them.
pub const CURED: [f32; 3] = [0.295, 0.201, 0.100];
/// `litter_grass_old`: the grey-brown of late autumn and winter.
pub const WEATHERED: [f32; 3] = [0.153, 0.115, 0.078];

/// Mean plants per m2 of open steppe ground.
pub const DENSITY: f64 = 5.0;
/// Patches: one candidate per block of 16 x 16 cells (2.4 m), kept in one block of two.
const BLOCK: i64 = 16;
const PATCH_R: [i64; 6] = [4, 5, 6, 7, 8, 9];

/// Tallest stem, mm: 16 equally likely steps between 3 and 12 inches (USU), plus 0 to 4 mm.
const CULM_MM: [u32; 16] = [76, 90, 100, 110, 120, 130, 138, 146, 155, 165, 175, 188, 202, 220, 250, 300];
/// Stems per plant: solitary or a small tuft (FEIS). Mean 2.1.
const STEMS: [u32; 16] = [1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 4, 4, 5];
pub const MAX_STEMS: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stem {
    pub culm_mm: u32,
    /// Contracted panicle at the top of the culm, part of `culm_mm`.
    pub panicle_mm: u32,
    /// Azimuth in 1/65536 turn, lean from vertical in milliradians.
    pub azimuth: u32,
    pub lean_mrad: u32,
    pub leaves: u32,
    pub leaf_mm: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    /// Place in the cell, 1/65536 of its side.
    pub at: [u32; 2],
    pub stems: [Stem; MAX_STEMS],
    pub count: usize,
    /// Days this plant is ahead (-) or behind (+) the mean calendar: -5 to 5.
    pub shift: i32,
    /// Lightness, in 1/256: 226 to 286, mean 256.
    pub tone: u32,
}

fn hash(x: i64, y: i64, k: u32, seed: u32) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ (((k as u64) << 32) | seed as u64);
    for _ in 0..2 {
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    h
}

/// Patch weight of a cell, 65536 at a patch centre, falling to 0 at its edge as 1 - (d/R)^2.
pub fn patch_weight(x: i64, y: i64, seed: u32) -> u64 {
    let (bx, by) = (x.div_euclid(BLOCK), y.div_euclid(BLOCK));
    let mut sum = 0;
    for cy in by - 1..=by + 1 {
        for cx in bx - 1..=bx + 1 {
            let h = hash(cx, cy, 0x5601, seed);
            let r = PATCH_R[((h >> 8) % 6) as usize];
            let dx = x - cx * BLOCK - ((h >> 16) & 15) as i64;
            let dy = y - cy * BLOCK - ((h >> 20) & 15) as i64;
            let left = r * r - dx * dx - dy * dy;
            if h & 1 == 0 && left > 0 {
                sum += (left * 65536 / (r * r)) as u64;
            }
        }
    }
    sum
}

/// Mean of `patch_weight` / 65536 over the plane, exact up to its integer division.
pub fn mean_patch_weight() -> f64 {
    let mut sum = 0i64;
    for r in PATCH_R {
        for dy in -r..=r {
            for dx in -r..=r {
                sum += ((r * r - dx * dx - dy * dy) * 65536 / (r * r)).max(0);
            }
        }
    }
    sum as f64 / 65536.0 / 6.0 / 2.0 / (BLOCK * BLOCK) as f64
}

/// Survival threshold (24 bit) of a candidate at a patch centre; `cell_area_m2` as in
/// `species::profiles_gpu`.
pub fn t24(cell_area_m2: f64) -> u32 {
    (DENSITY / mean_patch_weight() * cell_area_m2 / 4.0 * 16_777_216.0).round() as u32
}

/// The plant of candidate `k` (0..4) of lattice cell (x, y), if one grows there.
pub fn plant(x: i64, y: i64, k: u32, seed: u32, t24: u32) -> Option<Plant> {
    let h = hash(x, y, k, seed);
    if (h >> 40) >= (t24 as u64 * patch_weight(x, y, seed)) >> 16 {
        return None;
    }
    let size = hash(x, y, k | 0x100, seed);
    let tallest = CULM_MM[(size & 15) as usize] + ((size >> 4) % 5) as u32;
    let count = STEMS[((size >> 8) & 15) as usize] as usize;
    let mut stems = [Stem::default(); MAX_STEMS];
    for (i, stem) in stems.iter_mut().enumerate().take(count) {
        let s = hash(x, y, k | (0x200 + i as u32 * 16), seed);
        // the first stem is the tallest, the others reach 60 to 100% of it
        let culm_mm = if i == 0 { tallest } else { tallest * (154 + (s % 103) as u32) / 256 };
        *stem = Stem {
            culm_mm,
            panicle_mm: (culm_mm * (56 + ((s >> 8) % 42) as u32) / 256).clamp(25, 102),
            azimuth: ((s >> 16) & 0xffff) as u32,
            lean_mrad: ((s >> 32) % 351) as u32,
            leaves: 2 + ((s >> 44) & 1) as u32,
            leaf_mm: 20 + ((s >> 48) % 51) as u32,
        };
    }
    Some(Plant {
        at: [(h & 0xffff) as u32, ((h >> 16) & 0xffff) as u32],
        stems,
        count,
        shift: ((size >> 16) % 11) as i32 - 5,
        tone: 226 + ((size >> 24) % 61) as u32,
    })
}

impl Plant {
    /// Radius of the ground a plant shades from above: a tenth of its height (estimate).
    pub fn crown_r_m(&self) -> f64 {
        self.stems[0].culm_mm as f64 * 1e-4
    }

    pub fn colour(&self, day: f64, elevation_m: f64) -> [f64; 3] {
        stage_colour(day - self.shift as f64, elevation_m).map(|c| c * self.tone as f64 / 256.0)
    }
}

/// Days after the 1,676 m calendar: spring comes one day later per 27.4 m of height.
pub fn elevation_days(elevation_m: f64) -> f64 {
    (elevation_m - 1676.0) / 27.4
}

/// (cured, weathered) shares of the plant on a day of the year.
pub fn stage(day: f64, elevation_m: f64) -> (f64, f64) {
    let d = day - elevation_days(elevation_m);
    (((d - 143.0) / 47.0).clamp(0.0, 1.0), ((d - 220.0) / 100.0).clamp(0.0, 1.0))
}

fn stage_colour(day: f64, elevation_m: f64) -> [f64; 3] {
    let (cured, old) = stage(day, elevation_m);
    std::array::from_fn(|c| {
        let straw = GREEN[c] as f64 * (1.0 - cured) + CURED[c] as f64 * cured;
        straw * (1.0 - old) + WEATHERED[c] as f64 * old
    })
}

/// Far view: mean colour of the plants, the exact mean over `shift` and `tone`.
pub fn mean_colour(day: f64, elevation_m: f64) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for shift in -5..=5 {
        let c = stage_colour(day - shift as f64, elevation_m);
        for (s, v) in sum.iter_mut().zip(c) {
            *s += v / 11.0;
        }
    }
    sum
}

/// `mean_colour` on 25 June at 1,400 m.
pub fn mean_reflectance() -> [f32; 3] {
    mean_colour(176.0, 1400.0).map(|c| c as f32)
}

/// Ground cover seen from above, randomly overlapping discs.
pub fn cover(plants_per_m2: f32) -> f32 {
    let mut r2 = 0.0;
    for mm in CULM_MM {
        for j in 0..5 {
            r2 += ((mm + j) as f64 * 1e-4).powi(2) / 80.0;
        }
    }
    (1.0 - (-plants_per_m2 as f64 * std::f64::consts::PI * r2).exp()) as f32
}

/// One plant at an address, in the collector's shared shape. `plant` gives stem by stem detail.
pub fn tuft(addr: [u32; 3], seed: u32) -> Tuft {
    let h = pcg4d([addr[0], addr[1], addr[2], seed]);
    let culm_mm = CULM_MM[(h[0] >> 28) as usize] + (h[0] & 0xffff) % 5;
    let culms = STEMS[(h[1] >> 28) as usize];
    let leaves = 2 * culms + (h[2] >> (32 - culms)).count_ones();
    Tuft {
        leaves,
        culms,
        leaf_m: (20 + (h[3] >> 8) % 51) as f32 * 1e-3,
        culm_m: culm_mm as f32 * 1e-3,
        base_r_m: VUOC.base_r_m,
        crown_r_m: culm_mm as f32 * 1e-4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean area of a level-26 lattice cell here: (0.149 m)^2.
    const SIDE_M: f64 = 0.149;

    fn each(cells: i64, seed: u32, mut f: impl FnMut(i64, i64, Plant)) {
        let t = t24(SIDE_M * SIDE_M);
        for y in 0..cells {
            for x in 0..cells {
                for k in 0..4 {
                    if let Some(p) = plant(x - 700, y + 9_000_000, k, seed, t) {
                        f(x, y, p);
                    }
                }
            }
        }
    }

    #[test]
    fn sizes_stay_inside_the_table() {
        let (mut n, mut culm, mut stems, mut single) = (0.0, 0.0, 0.0, 0.0);
        for seed in 0..1200 {
            each(32, seed, |_, _, p| {
                n += 1.0;
                culm += p.stems[0].culm_mm as f64;
                stems += p.count as f64;
                single += (p.count == 1) as u32 as f64;
                assert!((76..=305).contains(&p.stems[0].culm_mm), "3 to 12 inches");
                assert!((1..=5).contains(&p.count));
                for s in &p.stems[..p.count] {
                    assert!(s.culm_mm <= p.stems[0].culm_mm);
                    assert!((25..=102).contains(&s.panicle_mm), "1 to 4 inches");
                    assert!((20..=100).contains(&s.leaf_mm), "2 to 10 cm");
                    assert!(s.panicle_mm < s.culm_mm && s.lean_mrad <= 350 && s.azimuth < 65536);
                }
            });
        }
        assert!(n > 100_000.0);
        assert!((culm / n / 1000.0 / (0.895 * VUOC.culm_m as f64) - 1.0).abs() < 0.02, "mean culm {}", culm / n);
        assert!((stems / n - 2.125).abs() < 0.03, "stems {}", stems / n);
        assert!((single / n - 7.0 / 16.0).abs() < 0.01);
        assert!((culm / n * 1e-4 / VUOC.crown_r_m as f64 - 1.0).abs() < 0.03);
    }

    #[test]
    fn same_address_same_plant() {
        let t = t24(SIDE_M * SIDE_M);
        let (mut found, mut differs) = (0, 0);
        for i in 0..40_000i64 {
            let a = plant(i, -3 * i, 1, 7, t);
            assert_eq!(a, plant(i, -3 * i, 1, 7, t));
            found += a.is_some() as u32;
            differs += (a != plant(i, -3 * i, 1, 8, t)) as u32;
        }
        assert!(found > 500 && differs > 500);
    }

    /// Patches, not an even lawn and not squares: many empty square metres, dense middles.
    #[test]
    fn patchy_with_the_measured_mean() {
        const N: usize = 280; // 280 x 280 plots of 7 x 7 cells (1.09 m2)
        let mut plots = vec![0u32; N * N];
        each(7 * N as i64, 3, |x, y, _| plots[(y / 7) as usize * N + (x / 7) as usize] += 1);
        let area = 49.0 * SIDE_M * SIDE_M;
        let mean = plots.iter().sum::<u32>() as f64 / plots.len() as f64 / area;
        let empty = plots.iter().filter(|&&c| c == 0).count() as f64 / plots.len() as f64;
        let peak = *plots.iter().max().unwrap() as f64 / area;
        println!("mean {mean:.2} per m2, empty plots {empty:.2}, densest {peak:.0} per m2");
        assert!((mean / DENSITY - 1.0).abs() < 0.03, "mean {mean}");
        assert!((0.2..0.6).contains(&empty), "empty {empty}");
        assert!((20.0..123.0).contains(&peak), "peak {peak}");
    }

    /// Hard rule 4: colour and cover of the drawn plants equal the far means within 3%.
    #[test]
    fn far_mean_is_near_mean() {
        const N: i64 = 2400;
        let mut cover_sum = [0.0f64; 5];
        let mut near = [[0.0f64; 3]; 5];
        let days = [100.0, 150.0, 172.0, 200.0, 300.0];
        // one test point per cell, on a grid that no plant knows about
        let mut points = vec![false; (N * N) as usize];
        each(N, 11, |x, y, p| {
            let r = p.crown_r_m();
            for (i, day) in days.into_iter().enumerate() {
                let c = p.colour(day, 1310.0);
                cover_sum[i] += r * r;
                for (sum, v) in near[i].iter_mut().zip(c) {
                    *sum += v * r * r;
                }
            }
            let (px, py) = (p.at[0] as f64 / 65536.0, p.at[1] as f64 / 65536.0);
            for qy in (y - 1).max(0)..=(y + 1).min(N - 1) {
                for qx in (x - 1).max(0)..=(x + 1).min(N - 1) {
                    let d = [(qx - x) as f64 + 0.5 - px, (qy - y) as f64 + 0.5 - py].map(|v| v * SIDE_M);
                    if d[0] * d[0] + d[1] * d[1] < r * r {
                        points[(qy * N + qx) as usize] = true;
                    }
                }
            }
        });
        let seen = points.iter().filter(|&&p| p).count() as f64 / (N * N) as f64;
        println!("cover near {seen:.5}, far {:.5}", cover(DENSITY as f32) as f64);
        assert!((seen / cover(DENSITY as f32) as f64 - 1.0).abs() < 0.03);
        for (i, day) in days.into_iter().enumerate() {
            let far = mean_colour(day, 1310.0);
            let c = near[i].map(|v| v / cover_sum[i]);
            println!("day {day}: near {c:.3?} far {far:.3?}");
            assert!(c.iter().zip(far).all(|(a, b)| (a / b - 1.0).abs() < 0.03));
        }
    }

    /// Green in April, straw at the end of June on the valley floor, greyer in winter.
    #[test]
    fn colour_follows_the_calendar() {
        let ratio = |d| {
            let c = mean_colour(d, 1310.0);
            c[0] / c[1]
        };
        assert!(ratio(105.0) < 0.85);
        assert!(stage(176.0, 1310.0).0 > 0.95, "25 June");
        assert!(stage(131.0, 1310.0).0 < 0.1, "10 May");
        assert!(stage(176.0, 1310.0).0 > stage(176.0, 1676.0).0);
        assert!(mean_colour(340.0, 1310.0)[0] < 0.6 * mean_colour(190.0, 1310.0)[0]);
    }

    /// The shared entry, `tuft` and the plants on the lattice describe the same species.
    #[test]
    fn entry_and_tuft_agree() {
        let (n, mut s) = (20_000u32, [0.0f64; 5]);
        for i in 0..n {
            let t = tuft([i, i * 7 + 3, 26], 5);
            assert_eq!(t, tuft([i, i * 7 + 3, 26], 5));
            assert!(t.culm_m >= VUOC_EXTRA.culm_range_m[0] && t.culm_m <= VUOC_EXTRA.culm_range_m[1]);
            assert!(t.leaf_m >= VUOC_EXTRA.leaf_range_m[0] && t.leaf_m <= VUOC_EXTRA.leaf_range_m[1]);
            assert!((1..=5).contains(&t.culms) && (2 * t.culms..=3 * t.culms).contains(&t.leaves));
            for (a, v) in s.iter_mut().zip([t.culm_m, t.leaf_m, t.leaves as f32, t.culms as f32, t.crown_r_m]) {
                *a += v as f64 / n as f64;
            }
        }
        println!("mean culm, leaf, leaves, culms, crown {s:.4?}; 25 June {:.3?}; cover {:.4}", mean_reflectance(), cover(5.0));
        assert!((s[0] / (0.895 * VUOC.culm_m as f64) - 1.0).abs() < 0.02);
        assert!((s[1] / (0.80 * VUOC.leaf_m as f64) - 1.0).abs() < 0.02);
        assert!((s[2] / VUOC.leaves as f64 - 1.0).abs() < 0.1 && (s[3] / VUOC.culms as f64 - 1.0).abs() < 0.1);
        assert!((s[4] / VUOC.crown_r_m as f64 - 1.0).abs() < 0.03);
        assert!((stage(176.0, 1400.0).0 as f32 - VUOC.cured_share).abs() < 0.01);
        for (_, per_m2, share) in VUOC_EXTRA.stands {
            assert!((cover(*per_m2) / share - 1.0).abs() < 0.03);
        }
        let p = VUOC_EXTRA.pheno;
        assert!((stage(p[3] as f64, 1400.0).0 - 0.5).abs() < 0.02 && stage(p[4] as f64, 1400.0).0 > 0.99);
    }
}
