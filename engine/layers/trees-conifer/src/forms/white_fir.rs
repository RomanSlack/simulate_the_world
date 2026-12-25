//! White fir (*Abies concolor* var. *concolor*, ABCO) of the Wasatch canyons: its numbers
//! ([`KIND`]) and what they cannot say: annual tiers that thin out into level layers ([`boughs`]),
//! opposite side twigs in one flat spray ([`laterals`]), the waxy needle colour ([`needle_refl`])
//! and the young trees under oak, maple and aspen ([`understory`]).
//!
//! Every value, its source and whether it is measured, derived or an estimate:
//! docs/research/species/white-fir.md. Pure functions of (seed, integer address); what exists
//! and how many comes from integers only (hard rule 3).

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

pub const KIND: ConiferKind = ConiferKind {
    name: "white fir",
    symbol: "ABCO",
    height_m: (7.3, 13.1, 21.9),
    belt_m: (1_760.0, 2_020.0, 2_560.0, 2_810.0),
    width: (0.391, 0.58),
    profile: (0.205, 0.766),
    tip_slope: 0.5,
    base: [0.30, 0.10, 0.04, 0.02],
    whorl_m: 0.23,
    per_whorl: (4, 5),
    angle_top: 45.0,
    angle_base: -5.0,
    missing: (0.15, 0.04),
    stubs: 0.5,
    dbh_over_h: 0.0198,
    stems: (1, 1),
    sag: 0.35,
    lift: 0.40,
    spacing: 0.056,
    hang: 0.0,
    live_m: 1.9,
    needle_m: 0.052,
    needle_w_m: 0.0025,
    needles_per_m: 850.0,
    needle_deg: 63.0,
    comb: 0.80,
    round: 0.0,
    needle_refl: [0.088, 0.117, 0.083],
    needle_under: [0.120, 0.148, 0.107],
    needle_trans: [0.017, 0.025, 0.001],
    bark: [0.129, 0.102, 0.074],
    bark_inner: [0.130, 0.095, 0.068],
    twig: [0.16, 0.14, 0.08],
    cone: [0.16, 0.17, 0.09],
    furrow_m: 0.008,
    cone_m: 0.10,
    cone_up: 1.0,
};

/// Share of the visible needle area that is an upper side (estimate; both sides are waxy).
const UPPER: f32 = 0.7;
/// Blue that the wax adds: glaucous blue spruce minus green Engelmann spruce, USGS splib07.
const WAX_BLUE: f32 = 0.033;
/// Brightness of single sprays over the median at the 10th and 90th percentile (18 spectra).
const BRIGHT: (f32, f32) = (0.85, 1.27);
/// Mean of the brightness draw of [`needle_refl`].
const BRIGHT_MEAN: f32 = 0.25 * (BRIGHT.0 + 2.0 + BRIGHT.1);

/// Mean needle reflectance of a crown before its own shadows, for far views (rule 4).
pub const MEAN_REFL: [f32; 3] = {
    let (a, b) = (KIND.needle_refl, KIND.needle_under);
    [
        BRIGHT_MEAN * (UPPER * a[0] + (1.0 - UPPER) * b[0]),
        BRIGHT_MEAN * (UPPER * a[1] + (1.0 - UPPER) * b[1]),
        BRIGHT_MEAN * (UPPER * a[2] + (1.0 - UPPER) * b[2]),
    ]
};

/// Mean crown area (m^2) of a tree `h` m tall, for far views.
pub fn crown_area_m2(h: f32) -> f32 {
    std::f32::consts::PI * KIND.radius_m(h).powi(2)
}

fn hash(seed: u64, a: [u32; 4]) -> u32 {
    let mut z = seed ^ 0x4142_434f; // "ABCO"
    for v in a {
        z = (z ^ v as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
    }
    (z >> 32) as u32
}

/// 0 to 999.
fn mille(h: u32) -> u32 {
    ((h as u64 * 1000) >> 32) as u32
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// A draw from 10th, 50th and 90th percentiles, straight lines between and beyond them (half as
/// far beyond the ends), in the integer unit of `q`.
fn quantile(q: [u32; 3], u: u32) -> u32 {
    let l = |a: u32, b: u32, t: u32, n: u32| a + (b - a) * t / n;
    match u {
        0..100 => l(q[0] - (q[1] - q[0]) / 8, q[0], u, 100),
        100..500 => l(q[0], q[1], u - 100, 400),
        500..900 => l(q[1], q[2], u - 500, 400),
        _ => l(q[2], q[2] + (q[2] - q[1]) / 8, u - 900, 100),
    }
}

/// Crown radius over the largest at `z` (0 crown base, 1 top), before the tip's slope limit.
pub fn outline(z: f32) -> f32 {
    let (a, b) = KIND.profile;
    let f = |z: f32| z.powf(a) * (1.0 - z).powf(b);
    f(z.clamp(0.02, 1.0)) / f(a / (a + b))
}

/// Mean height growth of a tree (mm a year): FIA height over breast-height age, 726 trees.
pub fn growth_mm(seed: u64, tree: u32) -> u32 {
    quantile([72, 158, 275], mille(hash(seed, [tree, 0, 0, 1])))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bough {
    /// Years below the leader: the tier.
    pub tier: u32,
    pub z_m: f32,
    pub azimuth: f32,
    /// Above horizontal where it leaves the stem (rad).
    pub angle: f32,
    /// Horizontal reach from the stem's axis (m).
    pub reach_m: f32,
}

/// Tiers near the top that are all there; below, the layers thin out.
const YOUNG_TIERS: u32 = 8;
/// Below them one tier in this many keeps its place, the strongest of its group.
const GROUP: u32 = 3;
/// Chance (per mille) that a shaded tier between two strong ones is still alive.
const WEAK_ALIVE: u32 = 250;

/// Does tier `k` still carry live boughs?
fn alive(seed: u64, tree: u32, k: u32) -> bool {
    if k < YOUNG_TIERS {
        return true;
    }
    let g = (k - YOUNG_TIERS) / GROUP;
    let strength = |j: u32| hash(seed, [tree, YOUNG_TIERS + g * GROUP + j, 0, 2]);
    let best = (0..GROUP).max_by_key(|&j| strength(j)).unwrap_or(0);
    (k - YOUNG_TIERS) % GROUP == best || mille(hash(seed, [tree, k, 0, 3])) < WEAK_ALIVE
}

/// The live boughs of a tree `h_mm` tall whose crown starts at `base_mm`: one whorl of 4 or 5 a
/// year, no boughs between whorls, whorls turned by the golden angle.
pub fn boughs(seed: u64, tree: u32, h_mm: u32, base_mm: u32) -> Vec<Bough> {
    let g = growth_mm(seed, tree);
    let (h, crown) = (h_mm as f32 * 1e-3, (h_mm - base_mm) as f32 * 1e-3);
    let r = KIND.radius_m(h);
    let turn = unit(hash(seed, [tree, 0, 0, 4]));
    let mut out = Vec::new();
    let mut down = 0;
    for k in 0.. {
        down += g * (700 + mille(hash(seed, [tree, k, 0, 5])) * 6 / 10) / 1000;
        if down + base_mm >= h_mm {
            return out;
        }
        if !alive(seed, tree, k) {
            continue;
        }
        let z = (h_mm - down) as f32 * 1e-3;
        let t = 1.0 - down as f32 * 1e-3 / crown;
        let radius = (r * outline(t)).min(KIND.tip_slope * down as f32 * 1e-3);
        let n = KIND.per_whorl.0 + hash(seed, [tree, k, 0, 6]) % (KIND.per_whorl.1 - KIND.per_whorl.0 + 1);
        // More boughs are lost low in the crown (snow, shade).
        let lost = 40 + 110 * down / (h_mm - base_mm);
        for b in 0..n {
            let u = |c: u32| hash(seed, [tree, k, b + 1, c]);
            if mille(u(7)) < lost {
                continue;
            }
            let angle = KIND.angle_base + (KIND.angle_top - KIND.angle_base) * t.powi(3) + 10.0 * (unit(u(8)) - 0.5);
            out.push(Bough {
                tier: k,
                z_m: z,
                azimuth: (turn + k as f32 * 0.381_966 + (b as f32 + 0.3 * (unit(u(9)) - 0.5)) / n as f32).fract() * std::f32::consts::TAU,
                angle: angle.to_radians(),
                reach_m: radius * (0.92 + 0.16 * unit(u(10))),
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lateral {
    /// Distance from the bough's end (m).
    pub from_tip_m: f32,
    /// -1 left, 1 right, both in the bough's level plane.
    pub side: f32,
    /// Angle to the bough (rad).
    pub angle: f32,
    pub length_m: f32,
}

/// Side twigs of a bough: opposite pairs, one pair a year, all in one level plane. A twig is as
/// long as the years since it started allow, so the spray ends in a blunt triangle.
pub fn laterals(seed: u64, tree: u32, bough: u32, len_mm: u32) -> Vec<Lateral> {
    let mut out = Vec::new();
    let mut x = 0;
    for k in 0.. {
        let u = |b: u32, c: u32| hash(seed, [tree, bough.wrapping_mul(4096) ^ k, b, c]);
        x += 60 + mille(u(0, 11)) * 40 / 1000;
        if x >= len_mm {
            return out;
        }
        for b in 0..2 {
            // One in ten is missing.
            if mille(u(b, 12)) < 100 {
                continue;
            }
            out.push(Lateral {
                from_tip_m: x as f32 * 1e-3,
                side: b as f32 * 2.0 - 1.0,
                angle: (50.0 + 12.0 * unit(u(b, 13))).to_radians(),
                length_m: (0.62 * x as f32 * 1e-3).min(0.16 + 0.22 * len_mm as f32 * 1e-3) * (0.8 + 0.4 * unit(u(b, 14))),
            });
        }
    }
    out
}

/// Reflectance of one spray's needles, upper or lower side: brightness over the spread of the
/// measured sprays, wax from thin (old, rubbed) to thick (this year's).
pub fn needle_refl(seed: u64, tree: u32, spray: u32, upper: bool) -> [f32; 3] {
    let u = unit(hash(seed, [tree, spray, 0, 15]));
    let bright = if u < 0.5 { BRIGHT.0 + (1.0 - BRIGHT.0) * 2.0 * u } else { 1.0 + (BRIGHT.1 - 1.0) * (2.0 * u - 1.0) };
    let wax = WAX_BLUE * 0.8 * (unit(hash(seed, [tree, spray, 0, 16])) - 0.5);
    let c = if upper { KIND.needle_refl } else { KIND.needle_under };
    [c[0] * bright, c[1] * bright, (c[2] + wax) * bright]
}

/// What a young white fir stands under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Oak,
    Maple,
    Aspen,
}

/// White firs of 1 inch DBH and more under a canopy of another species, by FIA plots of the
/// Wasatch counties: share of plots (per mille), stems per hectare where present and heights (cm)
/// at the 10th, 50th and 90th percentile.
const fn under(o: Over) -> (u32, [u32; 3], [u32; 3]) {
    match o {
        Over::Oak => (45, [15, 30, 314], [280, 940, 1820]),
        Over::Maple => (45, [15, 52, 296], [690, 1100, 2110]),
        Over::Aspen => (51, [15, 124, 534], [340, 1300, 1960]),
    }
}

/// Heights (cm) of the white firs in a 10 m cell of a hectare: most hectares have none, the few
/// that do have them in numbers.
pub fn understory(seed: u64, hectare: [i32; 2], cell: u32, over: Over) -> Vec<u32> {
    let (share, per_ha, height) = under(over);
    let ha = |c: u32| hash(seed, [hectare[0] as u32, hectare[1] as u32, over as u32, c]);
    if mille(ha(17)) >= share {
        return Vec::new();
    }
    let n = quantile(per_ha, mille(ha(18)));
    (0..n)
        .filter(|&i| ha(1000 + i) % 100 == cell)
        .map(|i| quantile(height, mille(ha(100_000 + i))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0u32), |(s, n), x| (s + x as f64, n + 1));
        (s / n as f64) as f32
    }

    fn percentiles(mut v: Vec<u32>) -> [u32; 3] {
        v.sort_unstable();
        [10, 50, 90].map(|p| v[v.len() * p / 100])
    }

    fn close(a: f32, b: f32, share: f32) {
        assert!((a / b - 1.0).abs() < share, "{a} against {b}");
    }

    #[test]
    fn same_address_same_tree() {
        assert_eq!(boughs(7, 3, 14_000, 1_400), boughs(7, 3, 14_000, 1_400));
        assert_ne!(boughs(7, 3, 14_000, 1_400), boughs(7, 4, 14_000, 1_400));
        assert_ne!(boughs(7, 3, 14_000, 1_400), boughs(8, 3, 14_000, 1_400));
        assert_eq!(laterals(7, 3, 5, 1_500), laterals(7, 3, 5, 1_500));
        assert_eq!(understory(7, [-4, 9], 3, Over::Oak), understory(7, [-4, 9], 3, Over::Oak));
    }

    #[test]
    fn height_growth_is_the_measured_one() {
        let p = percentiles((0..4000).map(|t| growth_mm(1, t)).collect());
        for (a, b) in p.iter().zip([72.0, 158.0, 275.0]) {
            close(*a as f32, b, 0.06);
        }
        // The grower's mean whorl gap (near.rs: 0.82 whorl_m (1 - 0.35 t)) is the median growth.
        close(0.82 * KIND.whorl_m * 0.825, 0.158, 0.03);
    }

    #[test]
    fn outline_fits_the_photographs() {
        // Radius over largest radius by crown height, three whole trees (white-fir.md).
        let seen = [
            (0.936, 0.19), (0.83, 0.43), (0.72, 0.61), (0.62, 0.75), (0.51, 0.86), (0.40, 0.94), (0.30, 1.0), (0.19, 0.97), (0.085, 0.89),
            (0.968, 0.165), (0.876, 0.29), (0.784, 0.41), (0.69, 0.55), (0.60, 0.68), (0.51, 0.75), (0.417, 0.96), (0.326, 0.985), (0.234, 1.0), (0.142, 0.94), (0.05, 0.91),
            (0.917, 0.19), (0.83, 0.38), (0.74, 0.57), (0.655, 0.74), (0.57, 0.85), (0.48, 0.98), (0.39, 0.91), (0.306, 1.0), (0.22, 0.92), (0.13, 0.92), (0.04, 0.90),
        ];
        let e = mean(seen.iter().map(|&(z, r): &(f32, f32)| (outline(z) - r).powi(2))).sqrt();
        assert!(e < 0.055, "rms {e}");
    }

    #[test]
    fn whorls_layers_and_widths() {
        let (h, base) = (14_000u32, 1_400u32);
        let r = KIND.radius_m(14.0);
        let mut widest = Vec::new();
        let (mut top_gap, mut low_gap) = (Vec::new(), Vec::new());
        for t in 0..1000 {
            let b = boughs(2, t, h, base);
            for w in b.chunk_by(|a, b| a.tier == b.tier) {
                assert!(w.len() <= 5);
            }
            for x in &b {
                assert!(x.z_m > 1.4 && x.z_m < 14.0);
                assert!(x.reach_m <= 1.081 * r && x.reach_m <= 1.081 * KIND.tip_slope * (14.0 - x.z_m) + 1e-3);
                assert!((-11.0..=51.0).contains(&x.angle.to_degrees()));
                // Within 0.9 m of the crown's widest height.
                if (x.z_m - (1.4 + 12.6 * 0.211)).abs() < 0.9 {
                    widest.push(x.reach_m * x.reach_m * std::f32::consts::PI);
                }
            }
            let g = growth_mm(2, t) as f32 * 1e-3;
            let mut z: Vec<f32> = b.iter().map(|x| x.z_m).collect();
            z.dedup();
            for p in z.windows(2) {
                if p[1] > 11.5 { top_gap.push((p[0] - p[1]) / g) } else if p[1] < 5.0 { low_gap.push((p[0] - p[1]) / g) }
            }
        }
        // Far crown area is the near one within 3%.
        close(mean(widest.into_iter()), crown_area_m2(14.0), 0.03);
        // Layers: a tier a year at the top, one every two years or so low in the crown.
        let (a, b) = (mean(top_gap.into_iter()), mean(low_gap.into_iter()));
        assert!(b > 1.7 && b < 2.2 && a < 0.8 * b, "top {a}, low {b}");
    }

    #[test]
    fn whorl_counts() {
        // Four or five to a whorl before losses of 4 to 15%.
        let n = mean((0..1000).flat_map(|t| boughs(3, t, 14_000, 1_400).chunk_by(|a, b| a.tier == b.tier).map(|w| w.len() as f32).collect::<Vec<_>>()));
        assert!((3.8..4.4).contains(&n), "{n}");
    }

    #[test]
    fn sprays_are_flat_and_paired() {
        let all: Vec<Lateral> = (0..1000).flat_map(|b| laterals(4, 1, b, 1_500)).collect();
        for l in &all {
            assert!((50.0..=62.01).contains(&l.angle.to_degrees()));
            assert!(l.length_m <= 1.2 * (0.16 + 0.22 * 1.5));
        }
        close(all.len() as f32 / 1000.0 / 1.5, 2.0 * 0.9 / 0.08, 0.04);
        let left = all.iter().filter(|l| l.side < 0.0).count() as f32;
        close(left / all.len() as f32, 0.5, 0.03);
    }

    #[test]
    fn colour_holds_from_near_to_far() {
        let near: [f32; 3] = std::array::from_fn(|c| {
            mean((0..20_000u32).map(|s| needle_refl(5, s / 50, s % 50, mille(hash(6, [s, 0, 0, 0])) < 700)[c]))
        });
        for c in 0..3 {
            close(near[c], MEAN_REFL[c], 0.03);
        }
        // Green sprays of the Sierra (ECOSTRESS, gloss of 0.02 taken off) plus the wax's blue.
        let sierra = [0.1095, 0.1375, 0.0702].map(|v: f32| v - 0.02);
        for c in 0..3 {
            close(KIND.needle_refl[c], sierra[c] + [0.0, 0.0, WAX_BLUE][c], 0.03);
        }
    }

    #[test]
    fn young_trees_under_other_canopies() {
        for (o, share) in [(Over::Oak, 45.0), (Over::Maple, 45.0), (Over::Aspen, 51.0)] {
            let (mut present, mut counts, mut heights) = (0, Vec::new(), Vec::new());
            for i in 0..20_000 {
                let v: Vec<u32> = (0..100).flat_map(|c| understory(9, [i - 10_000, 3], c, o)).collect();
                if !v.is_empty() {
                    present += 1;
                    counts.push(v.len() as u32);
                    heights.extend(v);
                }
            }
            close(present as f32 / 20.0, share, 0.12);
            let (n, h) = (percentiles(counts), percentiles(heights));
            close(n[1] as f32, under(o).1[1] as f32, 0.2);
            for k in 0..3 {
                close(h[k] as f32, under(o).2[k] as f32, 0.05);
            }
        }
    }
}
