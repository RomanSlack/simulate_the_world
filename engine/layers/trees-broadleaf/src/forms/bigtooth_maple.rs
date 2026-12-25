//! Bigtooth maple (Acer grandidentatum) as it grows in the Wasatch: layered thickets.
//! Sources and the status of every number: docs/research/species/bigtooth-maple.md.
//!
//! A low branch touches the soil, roots and becomes a stem of its own (FEIS), so a maple is a
//! thicket of ramets: a few canopy trees, some of them with several trunks from one collar, and
//! many small stems below them. [`BIGTOOTH_MAPLE`] is one ramet, [`thicket`] is the group.
//! What exists, how many and which kind come from integer hashing and integer millimetres only.

use crate::species::{LeafShape, Species};

/// One tree of FIA's kind: all trunks of one root collar.
pub const BIGTOOTH_MAPLE: Species = Species {
    name: "bigtooth maple",
    symbol: "ACGR3",
    height_m: (4.5, 10.5),
    crown_w_over_h: 0.56,
    crown_base: 0.25,
    crown_top_exp: 2.3,
    fork: 0.16,
    stems: (1, 4),
    stem_spread: 0.0,
    scaffolds: (2, 4),
    scaffold_deg: 34.0,
    child_deg: 45.0,
    children: 4,
    levels: 3,
    droop: 0.0,
    dbh_over_h: 0.022,
    crown_lai: 4.0,
    leaf: LeafShape::Lobed,
    leaf_len: 0.16,
    leaf_refl: [0.049, 0.078, 0.015],
    leaf_trans: [0.088, 0.116, 0.000],
    leaf_under: [0.130, 0.165, 0.095],
    blade_m: 0.075,
    blade_w: 1.07,
    blade_at: 0.5,
    bark: [0.179, 0.156, 0.111],
    furrow: 0.25,
};

/// Lattice step of the ramets (mm): 3,900 stems over 2.5 cm per hectare of canopy.
pub const PITCH_MM: i32 = 1601;
/// Crown radius over height, median.
pub const CROWN_R_OVER_H: f32 = 0.254;
/// Summer canopy from above, linear Rec.709 (30 m satellite pixels, shadows and gaps included).
pub const CANOPY_RGB: [f32; 3] = [0.0417, 0.0440, 0.0236];

/// Mean of the five tallest stems of a maple stand (m) at 0, 5, 10, 25, 50, 75, 90, 95, 100%.
const TOP_M: [f32; 9] = [2.5, 2.84, 3.96, 5.40, 7.68, 9.31, 10.89, 12.44, 14.0];
/// Height of a stem over that, same shares.
const H_OVER_TOP: [f32; 9] = [0.20, 0.233, 0.274, 0.363, 0.522, 0.735, 0.934, 1.0, 1.06];
/// Crown radius over its median, same shares (10 / 50 / 90% known, the rest a log-normal).
const SPREAD: [f32; 9] = [0.50, 0.58, 0.66, 0.80, 1.0, 1.25, 1.53, 1.72, 2.0];
const SHARE: [u32; 9] = [0, 3277, 6554, 16384, 32768, 49152, 58982, 62259, 65536];
/// Trunks per collar, cumulative (of 65,536), for stems over and under 12.7 cm.
const TRUNKS_BIG: [u32; 12] = [37159, 49480, 54985, 58524, 60293, 61932, 62783, 63504, 64160, 64487, 64749, 65536];
const TRUNKS_SMALL: [u32; 4] = [61932, 64422, 65274, 65536];
/// Stems from this height share up are over 12.7 cm at the collar (7.5% of all).
const BIG_FROM: u32 = 60621;

/// Sixteen directions, 1,024 long.
const DIR: [[i32; 2]; 16] = [
    [1024, 0], [946, 392], [724, 724], [392, 946], [0, 1024], [-392, 946], [-724, 724], [-946, 392],
    [-1024, 0], [-946, -392], [-724, -724], [-392, -946], [0, -1024], [392, -946], [724, -724], [946, -392],
];

fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a ^ 0x9e37_79b9;
    for w in [b, c, 0x4143_4752] {
        h = (h ^ w).wrapping_mul(0xcc9e_2d51);
        h = (h ^ (h >> 15)).wrapping_mul(0x1b87_3593);
        h ^= h >> 13;
    }
    h
}

/// Value at a share (of 65,536) of a distribution given at [`SHARE`].
fn quantile(v: &[f32; 9], u: u32) -> f32 {
    let k = SHARE[1..8].iter().take_while(|&&s| u >= s).count();
    v[k] + (v[k + 1] - v[k]) * (u - SHARE[k]) as f32 / (SHARE[k + 1] - SHARE[k]) as f32
}

/// Height of the canopy (m) of a thicket where no lidar gives it.
pub fn top_height_m(genet: u32) -> f32 {
    quantile(&TOP_M, hash(genet, 1, 0) >> 16)
}

/// One root collar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramet {
    pub at_mm: [i32; 2],
    pub trunks: u32,
    pub height_m: f32,
    pub crown_r_m: f32,
    /// Height of the lowest leaves (m).
    pub crown_base_m: f32,
    /// Diameter at the collar (m), all trunks as one of the same cross section.
    pub collar_m: f32,
    /// Leaf brightness over the species' mean.
    pub tone: f32,
    /// Its place in the order in which plants turn, of 65,536: the `plant` number of autumn.slang.
    pub turn: u32,
    pub seed: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thicket {
    /// Outline: the union of discs (x, y, radius in mm), one per layered generation.
    pub discs: Vec<[i32; 3]>,
    pub ramets: Vec<Ramet>,
}

fn inside(discs: &[[i32; 3]], x: i32, y: i32) -> bool {
    discs.iter().any(|d| {
        let (dx, dy) = ((x - d[0]) as i64, (y - d[1]) as i64);
        dx * dx + dy * dy <= d[2] as i64 * d[2] as i64
    })
}

/// The thicket of a genet (its address hashed to 32 bits), canopy `top_m` high.
pub fn thicket(genet: u32, top_m: f32) -> Thicket {
    let n = 1 + hash(genet, 2, 0) % 6;
    let mut discs = vec![[0, 0, 2500 + (hash(genet, 2, 1) % 1501) as i32]];
    for k in 1..n {
        let h = hash(genet, 3, k);
        let p = discs[(h % k) as usize];
        let d = DIR[(h >> 28) as usize];
        discs.push([p[0] + d[0] * p[2] / 1024, p[1] + d[1] * p[2] / 1024, 1800 + (h >> 8 & 0xffff) as i32 % 1701]);
    }
    let reach = discs.iter().map(|d| d[0].abs().max(d[1].abs()) + d[2]).max().unwrap() / PITCH_MM + 2;
    let clone_turn = hash(genet, 4, 0) >> 16;
    let mut ramets = Vec::new();
    for j in -reach..=reach {
        for i in -reach..=reach {
            let seed = hash(genet, 5 ^ (i as u32) << 8, j as u32);
            let jit = |s: u32| ((seed >> s & 0xffff) as i32 * 7 / 10 - 22937) * PITCH_MM / 65536;
            let at_mm = [i * PITCH_MM + jit(0), j * PITCH_MM + jit(16)];
            if !inside(&discs, at_mm[0], at_mm[1]) {
                continue;
            }
            // One stem of every two by two is a canopy tree, so they stand apart.
            let pick = hash(genet, 6 ^ (i.div_euclid(2) as u32) << 8, j.div_euclid(2) as u32) & 3;
            let u = hash(seed, 7, 0) >> 16;
            let u = if pick == (i.rem_euclid(2) + 2 * j.rem_euclid(2)) as u32 { 49152 + u / 4 } else { u * 3 / 4 };
            let big = u >= BIG_FROM;
            let t = hash(seed, 8, 0) >> 16;
            let trunks = if big { &TRUNKS_BIG[..] } else { &TRUNKS_SMALL[..] }.iter().take_while(|&&c| t >= c).count() as u32 + 1;
            let height_m = top_m * quantile(&H_OVER_TOP, u);
            let f = (hash(seed, 9, 0) >> 16) as f32 / 65536.0;
            ramets.push(Ramet {
                at_mm,
                trunks,
                height_m,
                crown_r_m: CROWN_R_OVER_H * height_m * quantile(&SPREAD, hash(seed, 10, 0) >> 16),
                crown_base_m: height_m * (0.10 + 0.04 * (height_m - 4.0)).clamp(0.10, 0.50) * (0.6 + 0.8 * f),
                collar_m: height_m * if trunks > 1 { 0.026 } else { 0.018 } * (0.75 + 0.5 * f),
                tone: 0.85 + 0.3 * (hash(seed, 11, 0) >> 16) as f32 / 65535.0,
                turn: (3 * clone_turn + (hash(seed, 12, 0) >> 16)) / 4,
                seed,
            });
        }
    }
    Thicket { discs, ramets }
}

/// One trunk at the collar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trunk {
    /// Direction of its lean (rad) and lean from the vertical (deg).
    pub azimuth: f32,
    pub lean_deg: f32,
    pub diameter_m: f32,
}

/// The trunks of a ramet: spread around the collar, leaning out, cross sections adding up to it.
pub fn trunks(r: &Ramet) -> Vec<Trunk> {
    let f = |k: u32, s: u32| (hash(r.seed, s, k) >> 16) as f32 / 65536.0;
    let share: Vec<f32> = (0..r.trunks).map(|k| 0.4 + f(k, 20)).collect();
    let sum: f32 = share.iter().sum();
    let phase = f(0, 21);
    (0..r.trunks)
        .map(|k| Trunk {
            azimuth: std::f32::consts::TAU * (phase + (k as f32 + 0.5 * (f(k, 22) - 0.5)) / r.trunks as f32),
            lean_deg: if r.trunks > 1 { 8.0 + 17.0 * f(k, 23) } else { 12.0 * f(k, 23) },
            diameter_m: r.collar_m * (share[k as usize] / sum).sqrt(),
        })
        .collect()
}

/// Share of the ground inside a thicket's outline under crowns, for far views.
pub fn far_cover(top_m: f32) -> f32 {
    1.0 - (-COVER_K * top_m * top_m).exp()
}
const COVER_K: f32 = 0.0398;

/// Mean area (m2) of a thicket's outline.
pub const FAR_AREA_M2: f32 = 60.5;
/// Mean height of the stems over the canopy's.
pub const FAR_HEIGHT: f32 = 0.564;

/// Azimuth (rad) of a leaf about its shoot: maples carry them in pairs, each pair across the last.
pub fn leaf_azimuth(node: u32, side: u32, phase: f32) -> f32 {
    phase + (node % 2) as f32 * std::f32::consts::FRAC_PI_2 + (side % 2) as f32 * std::f32::consts::PI
}

/// Right half of the blade, from the stalk to the tip: x across, y along, in lengths of the
/// middle lobe. Three blunt main lobes with a blunt tooth on each shoulder, two small ones at the
/// base; the sinuses reach 0.39 of the way to the stalk.
pub const BLADE: [[f32; 2]; 15] = [
    [0.0, 0.0], [0.10, -0.12], [0.26, -0.11], [0.38, -0.03], [0.40, 0.06], [0.34, 0.15], [0.47, 0.22], [0.60, 0.40],
    [0.58, 0.54], [0.42, 0.56], [0.35, 0.48], [0.155, 0.36], [0.17, 0.66], [0.235, 0.80], [0.08, 0.98],
];

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 2000;

    fn all(top: f32) -> Vec<Ramet> {
        (0..N).flat_map(|g| thicket(g, top).ramets).collect()
    }

    fn at(v: &mut [f32], p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(p * (v.len() - 1) as f32) as usize]
    }

    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a / b - 1.0).abs() <= tol
    }

    #[test]
    fn heights_follow_fia() {
        let mut h: Vec<f32> = all(7.68).iter().map(|r| r.height_m / 7.68).collect();
        for (p, want) in [(0.1, 0.274), (0.25, 0.363), (0.5, 0.522), (0.75, 0.735), (0.9, 0.934)] {
            let got = at(&mut h, p);
            println!("height share {p}: {got:.3} table {want}");
            assert!(near(got, want, 0.03));
        }
        let mut t: Vec<f32> = (0..N).map(top_height_m).collect();
        assert!(near(at(&mut t, 0.5), 7.68, 0.05) && near(at(&mut t, 0.1), 3.96, 0.08) && near(at(&mut t, 0.9), 10.89, 0.05));
        // The entry's range lies between the 10 and 95% of measured stands.
        let (a, b) = BIGTOOTH_MAPLE.height_m;
        assert!(a > 3.9 && b < 12.5 && near(0.5 * (a + b), 7.68, 0.05));
    }

    #[test]
    fn trunks_follow_fia() {
        let r = all(7.68);
        let (mut big, mut small) = ([0u32; 13], [0u32; 13]);
        for x in &r {
            // The class is the height share's: recover it from the height.
            let s = if x.height_m >= 7.68 * quantile(&H_OVER_TOP, BIG_FROM) { &mut big } else { &mut small };
            s[x.trunks as usize] += 1;
        }
        let share = |s: &[u32; 13], from: usize| s[from..].iter().sum::<u32>() as f32 / s.iter().sum::<u32>() as f32;
        println!("over 12.7 cm: {:.3} of all, two or more {:.3}, four or more {:.3}; under: two or more {:.3}", big.iter().sum::<u32>() as f32 / r.len() as f32, share(&big, 2), share(&big, 4), share(&small, 2));
        assert!((share(&big, 2) - 0.433).abs() < 0.02 && (share(&big, 4) - 0.161).abs() < 0.02 && (share(&small, 2) - 0.055).abs() < 0.01);
        for x in r.iter().take(5000) {
            let t = trunks(x);
            assert_eq!(t.len(), x.trunks as usize);
            assert!(near(t.iter().map(|k| k.diameter_m * k.diameter_m).sum::<f32>().sqrt(), x.collar_m, 1e-3));
            assert!(t.iter().all(|k| (0.0..=25.0).contains(&k.lean_deg)));
            assert!((0.0115..=0.040).contains(&(x.collar_m / x.height_m)));
        }
    }

    #[test]
    fn spacing_and_crowns() {
        let (mut stems, mut area, mut gap, mut r) = (0.0, 0.0, f64::MAX, Vec::new());
        for g in 0..N {
            let t = thicket(g, 7.68);
            assert!(!t.ramets.is_empty());
            stems += t.ramets.len() as f64;
            area += outline_m2(&t);
            for (i, a) in t.ramets.iter().enumerate() {
                for b in &t.ramets[..i] {
                    gap = gap.min(((a.at_mm[0] - b.at_mm[0]) as f64).hypot((a.at_mm[1] - b.at_mm[1]) as f64));
                }
                r.push(a.crown_r_m / a.height_m);
                assert!(a.crown_base_m < 0.7 * a.height_m);
            }
        }
        let per_ha = stems / area * 1e4;
        println!("{per_ha:.0} stems per ha of thicket, {:.1} stems and {:.1} m2 each, nearest pair {gap:.0} mm", stems / N as f64, area / N as f64);
        assert!((per_ha / 3900.0 - 1.0).abs() < 0.03);
        assert!(near(area as f32 / N as f32, FAR_AREA_M2, 0.03));
        assert!(near(at(&mut r, 0.5), 0.254, 0.03) && near(at(&mut r, 0.1), 0.254 * 0.66, 0.03) && near(at(&mut r, 0.9), 0.254 * 1.53, 0.03));
        // The entry's width is the root mean square one, which keeps the crown area.
        let rms = (r.iter().map(|x| x * x).sum::<f32>() / r.len() as f32).sqrt();
        println!("root mean square crown width over height {:.3}", 2.0 * rms);
        assert!(near(BIGTOOTH_MAPLE.crown_w_over_h, 2.0 * rms, 0.03));
    }

    /// Area of the outline (m2) on a 0.25 m grid.
    fn outline_m2(t: &Thicket) -> f64 {
        grid(t).len() as f64 * 0.0625
    }

    fn grid(t: &Thicket) -> Vec<[i32; 2]> {
        (-100..100).flat_map(|j| (-100..100).map(move |i| [i * 250 + 125, j * 250 + 125])).filter(|p| inside(&t.discs, p[0], p[1])).collect()
    }

    #[test]
    fn far_means_match() {
        let mut covers = Vec::new();
        for top in [4.0, 5.5, 7.68, 9.3, 10.9] {
            let (mut hit, mut all) = (0u32, 0u32);
            for g in 0..1000 {
                let t = thicket(g, top);
                for p in grid(&t) {
                    all += 1;
                    hit += t.ramets.iter().any(|r| ((p[0] - r.at_mm[0]) as f32).hypot((p[1] - r.at_mm[1]) as f32) < 1000.0 * r.crown_r_m) as u32;
                }
            }
            let c = hit as f32 / all as f32;
            println!("canopy {top} m: cover near {c:.3}, far {:.3}", far_cover(top));
            covers.push((far_cover(top), c));
        }
        assert!(covers.iter().all(|&(far, c)| near(far, c, 0.03)));
        let r = all(7.68);
        let mean = |f: &dyn Fn(&Ramet) -> f32| r.iter().map(f).sum::<f32>() / r.len() as f32;
        assert!(near(mean(&|r| r.height_m / 7.68), FAR_HEIGHT, 0.03));
        assert!(near(mean(&|r| r.tone), 1.0, 0.03));
        assert!(near(mean(&|r| r.turn as f32 / 65536.0), 0.5, 0.03));
    }

    #[test]
    fn same_address_same_thicket() {
        for g in 0..N {
            assert_eq!(thicket(g, 7.0), thicket(g, 7.0));
            // The canopy's height scales a thicket and decides nothing.
            let (a, b) = (thicket(g, 5.0), thicket(g, 10.0));
            assert_eq!(a.discs, b.discs);
            assert!(a.ramets.iter().zip(&b.ramets).all(|(x, y)| x.at_mm == y.at_mm && x.trunks == y.trunks) && a.ramets.len() == b.ramets.len());
        }
    }

    #[test]
    fn blade_shape() {
        let (mut a, mut w, mut lo, mut hi) = (0.0, 0.0f32, 0.0f32, 1.0f32);
        for (i, p) in BLADE.iter().enumerate() {
            let q = BLADE.get(i + 1).copied().unwrap_or([0.0, 1.0]);
            a += p[1] * q[0] - p[0] * q[1];
            (w, lo, hi) = (w.max(p[0]), lo.min(p[1]), hi.max(p[1]));
        }
        let (len, wide, area) = (hi - lo, 2.0 * w, a.abs());
        println!("blade: width over length {:.2}, area over length x width {:.3}", wide / len, area / (len * wide));
        assert!(near(BIGTOOTH_MAPLE.blade_w, wide / len, 0.03));
        // The layer counts leaves at 0.5 x length x width each.
        assert!(near(area / (len * wide), 0.5, 0.08));
        // Pairs across each other.
        assert!((leaf_azimuth(0, 1, 0.3) - leaf_azimuth(0, 0, 0.3) - std::f32::consts::PI).abs() < 1e-5);
        assert!((leaf_azimuth(1, 0, 0.3) - leaf_azimuth(0, 0, 0.3) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }
}
