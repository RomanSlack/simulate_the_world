//! Peachleaf willow (Salix amygdaloides, SAAM2) on valley streams, ponds and wet meadows.
//!
//! [`ENTRY`] is the corrected species table row. The functions give what a row cannot say: how
//! the one to four trunks lean and curve up again, the wide old sprawlers, and leaves that hang
//! in a row under a level or arching shoot. Numbers and sources:
//! `docs/research/species/peachleaf-willow.md`.
//!
//! Pure functions of (integer address, seed). Kinds and counts come from integer hashing only.

#[path = "kind.rs"]
pub mod kind;

use kind::{LeafShape, Species};

pub const ENTRY: Species = Species {
    name: "peachleaf willow",
    symbol: "SAAM2",
    height_m: (6.0, 11.0),
    crown_w_over_h: 1.0,
    crown_base: 0.12,
    crown_top_exp: 2.0,
    fork: 0.12,
    stems: (1, 4),
    stem_spread: 0.0,
    scaffolds: (2, 3),
    scaffold_deg: 30.0,
    child_deg: 38.0,
    children: 4,
    levels: 3,
    droop: 0.06,
    dbh_over_h: 0.035,
    crown_lai: 3.6,
    leaf: LeafShape::Lance,
    leaf_len: 0.2,
    leaf_refl: [0.075, 0.098, 0.030],
    leaf_trans: [0.062, 0.087, 0.000],
    leaf_under: [0.230, 0.255, 0.190],
    blade_m: 0.09,
    blade_w: 0.24,
    blade_at: 0.35,
    bark: [0.135, 0.110, 0.088],
    furrow: 0.8,
};

/// Bare or leafy twig, linear reflectance: golden end and red-brown end (estimate).
pub const TWIG_GOLD: [f32; 3] = [0.30, 0.17, 0.06];
pub const TWIG_BROWN: [f32; 3] = [0.16, 0.08, 0.045];

/// Downward pull on a blade in `crown.rs` (`- Vec3::Z * rng.range(a, b)`): the leaves hang.
/// Every species has (0.1, 0.9) there today.
pub const BLADE_PULL: (f32, f32) = (1.4, 3.0);

/// Days this willow turns after the valley cottonwoods (estimate from 8 dated photo records).
pub const AUTUMN_LATER_DAYS: f32 = 9.0;

/// One plant: where it stands (integer lattice address) and the layer seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    pub x: i32,
    pub y: i32,
    pub seed: u32,
}

/// Integer hash of an address and a channel (murmur3 finaliser per word).
pub fn hash(a: Address, channel: u32) -> u32 {
    let mut h = a.seed ^ 0x5a1a_3a3d;
    for w in [a.x as u32, a.y as u32, channel] {
        h = (h ^ w).wrapping_mul(0xcc9e_2d51).rotate_left(15).wrapping_mul(0x1b87_3593);
        h ^= h >> 16;
        h = h.wrapping_mul(0x85eb_ca6b);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
    }
    h
}

fn unit(a: Address, channel: u32) -> f32 {
    (hash(a, channel) >> 8) as f32 / (1u32 << 24) as f32
}

fn between(a: Address, channel: u32, lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * unit(a, channel)
}

/// One trunk. It leaves the ground at `lean_deg` from vertical toward `azimuth` (radians, from
/// east to north) and curves up again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stem {
    pub azimuth: f32,
    pub lean_deg: f32,
    /// Diameter at breast height (m).
    pub dbh_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub height_m: f32,
    /// Mean crown width (m).
    pub crown_w_m: f32,
    /// An old tree whose trunks lie out from the foot, much wider than high.
    pub sprawls: bool,
    pub count: u32,
    /// The first `count` are trunks.
    pub stems: [Stem; 4],
    pub twig: [f32; 3],
}

impl Form {
    pub fn crown_area_m2(&self) -> f32 {
        std::f32::consts::FRAC_PI_4 * self.crown_w_m * self.crown_w_m
    }

    /// Axis of trunk `i` at height `z` (m): offset east and north of its foot.
    pub fn stem_at(&self, i: usize, z: f32) -> [f32; 2] {
        let s = self.stems[i];
        // Half of the lean is gone about a quarter of the tree's height up.
        let up = 0.35 * self.height_m;
        let out = s.lean_deg.to_radians().tan() * up * (1.0 - (-z.max(0.0) / up).exp());
        [out * s.azimuth.cos(), out * s.azimuth.sin()]
    }
}

/// One tree in 12 sprawls.
const SPRAWL_ONE_IN: u32 = 12;
/// Crown width over height: usual trees and sprawlers.
const WIDTH: (f32, f32) = (0.70, 1.16);
const WIDTH_SPRAWL: (f32, f32) = (1.35, 1.85);

/// The tree at `a`. `water`: azimuth of the nearest open water, toward which two trees in three lean.
pub fn form(a: Address, water: Option<f32>) -> Form {
    let tau = std::f32::consts::TAU;
    let height_m = between(a, 1, ENTRY.height_m.0, ENTRY.height_m.1);
    let sprawls = hash(a, 2) % SPRAWL_ONE_IN == 0;
    let w = if sprawls { WIDTH_SPRAWL } else { WIDTH };
    let count = match hash(a, 3) % 100 {
        _ if sprawls => 3 + hash(a, 4) % 2,
        0..=34 => 1,
        35..=64 => 2,
        65..=84 => 3,
        _ => 4,
    };
    let toward = match water {
        Some(az) if hash(a, 5) % 3 < 2 => az + between(a, 6, -0.6, 0.6),
        _ => between(a, 6, 0.0, tau),
    };
    let shared = between(a, 7, 3.0, if count == 1 { 38.0 } else { 22.0 }).to_radians().tan();
    let first = between(a, 8, 0.0, tau);
    let mut stems = [Stem::default(); 4];
    let mut squares = 0.0;
    for (i, s) in stems.iter_mut().take(count as usize).enumerate() {
        let c = 16 + 8 * i as u32;
        // Several trunks spread around one foot; the whole clump leans one way.
        let az = first + (i as f32 + between(a, c, -0.3, 0.3)) * tau / count as f32;
        let splay = if sprawls {
            between(a, c + 1, 38.0, 60.0)
        } else if count > 1 {
            between(a, c + 1, 8.0, 32.0)
        } else {
            0.0
        };
        let t = splay.to_radians().tan();
        let (x, y) = (t * az.cos() + shared * toward.cos(), t * az.sin() + shared * toward.sin());
        s.azimuth = y.atan2(x);
        s.lean_deg = x.hypot(y).atan().to_degrees();
        s.dbh_m = between(a, c + 2, 0.7, 1.25);
        squares += s.dbh_m * s.dbh_m;
    }
    // Trunks together carry the basal area of the table's one diameter; sprawlers are old and stout.
    let whole = ENTRY.dbh_over_h * height_m * if sprawls { 2.0 } else { 1.0 };
    for s in stems.iter_mut().take(count as usize) {
        s.dbh_m *= whole / squares.sqrt();
    }
    let g = unit(a, 9);
    Form {
        height_m,
        crown_w_m: height_m * between(a, 10, w.0, w.1),
        sprawls,
        count,
        stems,
        twig: std::array::from_fn(|k| TWIG_BROWN[k] + (TWIG_GOLD[k] - TWIG_BROWN[k]) * g),
    }
}

/// Mean crown area (m^2) of these trees, for far cover: E[w^2] E[h^2] pi / 4.
pub fn mean_crown_area_m2() -> f32 {
    let square = |(lo, hi): (f32, f32)| (lo * lo + lo * hi + hi * hi) / 3.0;
    let p = 1.0 / SPRAWL_ONE_IN as f32;
    std::f32::consts::FRAC_PI_4 * square(ENTRY.height_m) * (square(WIDTH) * (1.0 - p) + square(WIDTH_SPRAWL) * p)
}

/// One leaf of a shoot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootLeaf {
    /// Distance along the shoot from its foot (m).
    pub at_m: f32,
    /// Azimuth about the shoot (radians): 2/5 spiral.
    pub around: f32,
    /// Blade length (m).
    pub blade_m: f32,
    /// Angle of the hanging blade from straight down (deg).
    pub from_down_deg: f32,
}

/// Shoot length (m) and leaf count of shoot `k` of the tree at `a`.
pub fn shoot(a: Address, k: u32) -> (f32, u32) {
    let c = 1000 + 97 * k;
    // The count comes from integers alone: shoots of 15 to 100 cm, most of them short.
    let (p, q) = (hash(a, c) % 86, hash(a, c + 1) % 86);
    let cm = 15 + p.min(q);
    (cm as f32 / 100.0, cm * 85 / 100 / 2)
}

/// Leaf `i` of shoot `k`: one leaf every 2 cm on the outer 85% of the shoot.
pub fn shoot_leaf(a: Address, k: u32, i: u32) -> ShootLeaf {
    let (len, n) = shoot(a, k);
    let c = 500_000 + 4099 * k + 3 * i;
    let t = (i as f32 + 0.5) / n as f32;
    // Smaller leaves at the foot and at the growing tip.
    let size = 0.6 + 0.5 * (4.0 * t * (1.0 - t)).sqrt();
    ShootLeaf {
        at_m: len * (0.15 + 0.85 * t),
        around: unit(a, 999 + 97 * k) * std::f32::consts::TAU + i as f32 * (0.4 * std::f32::consts::TAU),
        blade_m: ENTRY.blade_m * size * between(a, c, 0.85, 1.12),
        from_down_deg: 50.0 * unit(a, c + 1) * unit(a, c + 2).sqrt(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trees(n: i32) -> impl Iterator<Item = (Address, Form)> {
        (0..n).map(|i| {
            let a = Address { x: i % 97 - 40, y: i / 97 - 9, seed: 7 + (i % 5) as u32 };
            (a, form(a, None))
        })
    }

    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }

    #[test]
    fn same_address_same_tree() {
        for (a, f) in trees(1000) {
            assert_eq!(f, form(a, None));
            assert_eq!(shoot_leaf(a, 3, 2), shoot_leaf(a, 3, 2));
        }
        let (a, b) = (Address { x: 1, y: 2, seed: 3 }, Address { x: 2, y: 1, seed: 3 });
        assert_ne!(form(a, None), form(b, None));
    }

    #[test]
    fn sizes_are_in_the_table() {
        let all: Vec<Form> = trees(6000).map(|t| t.1).collect();
        for f in &all {
            assert!((6.0..=11.0).contains(&f.height_m));
            let w = f.crown_w_m / f.height_m;
            // Measured trees and photos: 0.75 to 1.84.
            assert!((0.70..=1.85).contains(&w), "{w}");
        }
        // Median of the measured trees and photos 1.03, guides 0.77.
        let m = median(all.iter().map(|f| f.crown_w_m / f.height_m).collect());
        assert!((0.77..=1.03).contains(&m), "{m}");
    }

    #[test]
    fn one_to_four_leaning_trunks() {
        let all: Vec<Form> = trees(6000).map(|t| t.1).collect();
        let mut n = [0; 5];
        let mut leans = Vec::new();
        for f in &all {
            n[f.count as usize] += 1;
            let mut ba = 0.0;
            for s in &f.stems[..f.count as usize] {
                leans.push(s.lean_deg);
                ba += s.dbh_m * s.dbh_m;
                assert!((0.05..0.94).contains(&s.dbh_m), "{}", s.dbh_m);
                assert!(s.lean_deg < if f.sprawls { 70.0 } else { 47.0 }, "{}", s.lean_deg);
            }
            let whole = 0.035 * f.height_m * if f.sprawls { 2.0 } else { 1.0 };
            assert!((ba.sqrt() / whole - 1.0).abs() < 0.01);
        }
        assert_eq!(n[0], 0);
        assert!(n[1..].iter().all(|&k| k > 600), "{n:?}");
        // By eye from 13 photographed trunks: median 25 degrees.
        let m = median(leans);
        assert!((18.0..=30.0).contains(&m), "{m}");
    }

    #[test]
    fn trunks_curve_up_and_lean_to_water() {
        let mut toward = 0;
        for (a, _) in trees(3000) {
            let f = form(a, Some(0.0));
            let (lo, hi) = (f.stem_at(0, 0.5), f.stem_at(0, 1.0));
            let (top, more) = (f.stem_at(0, 0.6 * f.height_m), f.stem_at(0, 0.6 * f.height_m + 0.5));
            assert!((hi[0] - lo[0]).hypot(hi[1] - lo[1]) > (more[0] - top[0]).hypot(more[1] - top[1]));
            let sum: f32 = (0..f.count as usize).map(|i| f.stem_at(i, 3.0)[0]).sum();
            toward += (sum > 0.0) as u32;
        }
        assert!((2200..2700).contains(&toward), "{toward}");
    }

    #[test]
    fn shoots_and_leaves() {
        let (mut len, mut gap, mut blade, mut down, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (a, _) in trees(1000) {
            for k in 0..4 {
                let (l, c) = shoot(a, k);
                assert!((0.15..=1.0).contains(&l) && (6..=42).contains(&c), "{l} {c}");
                len += l / 4000.0;
                gap += 0.85 * l / c as f32 / 4000.0;
                for i in 0..c {
                    let f = shoot_leaf(a, k, i);
                    assert!((0.05..=0.13).contains(&f.blade_m), "{}", f.blade_m);
                    assert!(f.at_m <= l && f.from_down_deg <= 50.0);
                    blade += f.blade_m;
                    down += f.from_down_deg;
                    n += 1.0;
                }
            }
        }
        assert!((0.35..0.50).contains(&len), "{len}");
        assert!((0.015..0.025).contains(&gap), "{gap}");
        assert!((0.085..0.100).contains(&(blade / n)), "{}", blade / n);
        assert!((10.0..25.0).contains(&(down / n)), "{}", down / n);
    }

    /// Mean angle from straight down of a blade in crown.rs (9aa8fb7c, `let blade =`) for a pull.
    fn hang(pull: (f32, f32)) -> f32 {
        let mut sum = 0.0;
        for i in 0..20_000 {
            let a = Address { x: i, y: 0, seed: 1 };
            let r = |c, lo, hi| between(a, c, lo, hi);
            let ball = |c| {
                let (z, t) = (r(c, -1.0f32, 1.0), r(c + 1, 0.0f32, 6.283_185));
                let q = (1.0 - z * z).sqrt();
                [q * t.cos(), q * t.sin(), z]
            };
            // A level shoot along x, leaf direction around it, 0.35 along it, 0.3 of noise.
            let (t, e) = (r(5, 0.0f32, 6.283_185), ball(6));
            let z = 0.8 * t.sin() - r(9, pull.0, pull.1) + 0.3 * e[2];
            let (x, y) = (0.35 + 0.3 * e[0], 0.8 * t.cos() + 0.3 * e[1]);
            sum += x.hypot(y).atan2(-z).to_degrees();
        }
        sum / 20_000.0
    }

    #[test]
    fn the_proposed_pull_hangs_the_leaves() {
        let (now, new) = (hang((0.1, 0.9)), hang(BLADE_PULL));
        println!("blade from straight down: engine {now:.1} deg, proposed {new:.1} deg");
        assert!(now > 45.0, "{now}");
        assert!((10.0..25.0).contains(&new), "{new}");
    }

    #[test]
    fn far_means_match_the_trees() {
        let all: Vec<Form> = trees(40_000).map(|t| t.1).collect();
        let k = 1.0 / all.len() as f32;
        let area: f32 = all.iter().map(|f| f.crown_area_m2() * k).sum();
        assert!((area / mean_crown_area_m2() - 1.0).abs() < 0.03, "{area} {}", mean_crown_area_m2());
        // Placement reads the entry's own mean: it must say the same.
        assert!((ENTRY.mean_crown_area() / mean_crown_area_m2() - 1.0).abs() < 0.03);
        for c in 0..3 {
            let near: f32 = all.iter().map(|f| f.twig[c] * k).sum();
            assert!((near / (0.5 * (TWIG_GOLD[c] + TWIG_BROWN[c])) - 1.0).abs() < 0.03);
        }
    }

    #[test]
    fn leaf_optics_are_the_measured_ones() {
        // measured-optics.md `leaf_willow`, reflectance less 0.02 of gloss.
        for (c, m) in [0.095, 0.118, 0.050].into_iter().enumerate() {
            assert!((ENTRY.leaf_refl[c] + 0.02 - m).abs() < 1e-3);
            assert!(ENTRY.leaf_under[c] + ENTRY.leaf_trans[c] < 0.95);
        }
        // Blades 5 to 10 cm, 3 to 6 times as long as wide.
        assert!((3.0..=6.0).contains(&(1.0 / ENTRY.blade_w)));
    }
}
