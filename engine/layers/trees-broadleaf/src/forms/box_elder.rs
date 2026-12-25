//! Box elder (Acer negundo, ACNE2) on Wasatch creeks: what the species entry cannot carry.
//! Leaning trunks divided near the ground, sprouts from the base, fallen trunks that carry a
//! row of upright stems, leaves of three (now and then five or seven) leaflets in opposite
//! pairs, and the tan seed clusters of the female trees.
//! Numbers and sources: docs/research/species/box-elder.md. Lengths in metres, tree-local axes
//! x east, y north, z up. Which, how many and which kind come from integer hashes only.
#![allow(dead_code)]

#[path = "kind.rs"]
pub mod kind;
use kind::{LeafShape, Species};
use std::f32::consts::{PI, TAU};

pub const ENTRY: Species = Species {
    name: "box elder",
    symbol: "ACNE2",
    height_m: (5.5, 14.5),
    crown_w_over_h: 0.9,
    crown_base: 0.28,
    crown_top_exp: 2.2,
    fork: 0.15,
    stems: (1, 3),
    stem_spread: 0.0,
    scaffolds: (3, 4),
    scaffold_deg: 44.0,
    child_deg: 45.0,
    children: 4,
    levels: 3,
    droop: 0.03,
    dbh_over_h: 0.027,
    crown_lai: 4.2,
    leaf: LeafShape::Leaflet,
    leaf_len: 0.15,
    leaf_refl: [0.060, 0.090, 0.020],
    leaf_trans: [0.103, 0.134, 0.015],
    leaf_under: [0.120, 0.160, 0.095],
    blade_m: 0.085,
    blade_w: 0.60,
    blade_at: 0.38,
    bark: [0.165, 0.145, 0.115],
    furrow: 0.5,
};

/// Where the tree stands: within about a metre of the channel, on the bank, or on dry ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Streamside,
    Bank,
    Dry,
}

impl Site {
    /// Female trees per mille.
    pub const fn female(self) -> u32 {
        match self {
            Site::Streamside => 606,
            Site::Bank => 500,
            Site::Dry => 382,
        }
    }
}

/// Fallen trunks that grew on, per mille of the trees.
pub const TOPPLED: u32 = 80;
/// Trees with one, two and three trunks from the ground, per mille.
pub const TRUNKS: [u32; 3] = [400, 350, 250];
/// Trees with sprouts at the base, per mille.
pub const SPROUTING: u32 = 600;
/// Leaves of three, five and seven leaflets, per mille.
pub const LEAFLETS: [u32; 3] = [820, 160, 20];
/// Seed clusters of a female tree per 1,000 m2 of crown, poorest and richest tree.
pub const CROP: (u32, u32) = (3_000, 21_000);

/// Uniform integers of one address: `id` is the engine's appearance seed.
struct Hash(u64);

impl Hash {
    fn new(id: [u32; 4], seed: u32, stream: u32) -> Self {
        let mut h = Hash((seed as u64) << 32 | stream as u64);
        for w in id {
            h.0 = h.0.rotate_left(23) ^ w as u64;
            h.0 = h.bits();
        }
        h
    }
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u32) -> u32 {
        ((self.bits() >> 32) * n as u64 >> 32) as u32
    }
    fn count(&mut self, (lo, hi): (u32, u32)) -> u32 {
        lo + self.below(hi - lo + 1)
    }
    fn pick(&mut self, per_mille: &[u32]) -> u32 {
        let mut x = self.below(1000);
        for (i, &w) in per_mille.iter().enumerate() {
            if x < w {
                return i as u32;
            }
            x -= w;
        }
        per_mille.len() as u32 - 1
    }
    fn range(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * (self.bits() >> 40) as f32 / (1u32 << 24) as f32
    }
}

pub fn female(id: [u32; 4], seed: u32, site: Site) -> bool {
    Hash::new(id, seed, 1).below(1000) < site.female()
}

pub fn toppled(id: [u32; 4], seed: u32) -> bool {
    Hash::new(id, seed, 2).below(1000) < TOPPLED
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Stem of the crown.
    Trunk,
    /// Thin shoot from the root collar or burl.
    Sprout,
    /// Trunk lying on the ground.
    Log,
    /// Upright stem from a log.
    Riser,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub role: Role,
    pub foot: [f32; 3],
    /// Direction it leans to, and its angle from the vertical at the foot (rad).
    pub az: f32,
    pub lean: f32,
    /// Length along the stem.
    pub len: f32,
    /// Radius at breast height (a sprout's: at its foot).
    pub r: f32,
}

impl Stem {
    /// Point at `t` (0 foot, 1 tip). A leaning stem turns up toward the light: its angle
    /// from the vertical falls to 0.4 of the foot's at the tip. A log lies straight.
    pub fn at(&self, t: f32) -> [f32; 3] {
        const N: u32 = 8;
        let ds = self.len * t / N as f32;
        let mut p = self.foot;
        for i in 0..N {
            let s = t * (i as f32 + 0.5) / N as f32;
            let a = if self.role == Role::Log { self.lean } else { self.lean * (1.0 - 0.6 * s) };
            p[0] += ds * a.sin() * self.az.cos();
            p[1] += ds * a.sin() * self.az.sin();
            p[2] += ds * a.cos();
        }
        p
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub toppled: bool,
    pub stems: Vec<Stem>,
    /// Centre of the crown's outline on the ground plane.
    pub crown: [f32; 2],
    outline: [(f32, f32); 3],
    radius: f32,
}

impl Tree {
    /// Crown reach from its centre toward azimuth `az`: uneven, and of area pi r^2 whatever
    /// the unevenness.
    pub fn reach(&self, az: f32) -> f32 {
        let mut r = 1.0;
        let mut area = 1.0;
        for (k, (a, ph)) in [2.0, 3.0, 5.0].into_iter().zip(self.outline) {
            r += a * (k * az + ph).cos();
            area += 0.5 * a * a;
        }
        self.radius * r / f32::sqrt(area)
    }
}

/// The tree of this address, `h` metres tall.
pub fn tree(id: [u32; 4], seed: u32, h: f32) -> Tree {
    grow(toppled(id, seed), id, seed, h)
}

/// A tree of a given form: for a small library of shapes, where the shape is chosen first.
pub fn grow(toppled: bool, id: [u32; 4], seed: u32, h: f32) -> Tree {
    let mut g = Hash::new(id, seed, 3);
    let radius = ENTRY.crown_radius(h);
    // FIA stems: diameter over height .0112 / .0185 / .0242 (10 / 50 / 90%).
    let stem_r = |g: &mut Hash, len: f32| 0.5 * len * g.range((0.0115, 0.0255));
    let mut stems = Vec::new();
    let to = g.range((0.0, TAU));
    let crown;
    if toppled {
        let len = h * g.range((0.6, 0.9));
        let r = stem_r(&mut g, h) * 1.2;
        let log = Stem { role: Role::Log, foot: [0.0, 0.0, 0.8 * r], az: to, lean: g.range((80.0f32, 89.0)).to_radians(), len, r };
        stems.push(log);
        let n = g.count((4, 10));
        for i in 0..n {
            let t = 0.12 + 0.84 * (i as f32 + g.range((0.2, 0.8))) / n as f32;
            let up = h * g.range((0.35, 0.7));
            stems.push(Stem { role: Role::Riser, foot: log.at(t), az: g.range((0.0, TAU)), lean: g.range((0.0f32, 14.0)).to_radians(), len: up, r: stem_r(&mut g, up).min(0.8 * r) });
        }
        let mid = log.at(0.54);
        crown = [mid[0], mid[1]];
    } else {
        let n = 1 + g.pick(&TRUNKS);
        for i in 0..n {
            // One trunk leans; several lean apart, and all of them a little to the same side.
            let (az, lean) = if n == 1 { (to, g.range((3.0, 27.0))) } else { (to + (i as f32 + g.range((-0.25, 0.25))) * TAU / n as f32, g.range((9.0, 27.0))) };
            let len = h * if i == 0 { 1.0 } else { g.range((0.75, 1.0)) };
            let r = stem_r(&mut g, len);
            let off = if n == 1 { 0.0 } else { 1.1 * r + 0.004 * h };
            stems.push(Stem { role: Role::Trunk, foot: [off * az.cos(), off * az.sin(), 0.0], az, lean: lean.to_radians(), len, r });
        }
        let d = radius * g.range((0.25, 0.75));
        crown = [d * to.cos(), d * to.sin()];
    }
    if g.below(1000) < SPROUTING {
        let collar = stems[0].r * 1.6;
        for _ in 0..g.count((4, 14)) {
            let az = g.range((0.0, TAU));
            let d = collar + g.range((0.0, 0.35));
            let len = g.range((0.5, 2.5));
            stems.push(Stem { role: Role::Sprout, foot: [d * az.cos(), d * az.sin(), 0.0], az, lean: g.range((4.0f32, 32.0)).to_radians(), len, r: 0.005 * len.max(0.8) });
        }
    }
    let outline = [0.24, 0.22, 0.14].map(|a| (g.range((0.0, a)), g.range((0.0, TAU))));
    Tree { toppled, stems, crown, outline, radius }
}

/// One leaflet in its leaf's plane: x from the shoot out along the leaf stalk, y to its left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub foot: [f32; 2],
    /// Angle of the blade from the leaf stalk (rad), its length and width.
    pub angle: f32,
    pub len: f32,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    /// Azimuth about the shoot (rad): leaves stand in opposite pairs, each pair across the last.
    pub az: f32,
    pub petiole: f32,
    pub leaflets: Vec<Leaflet>,
}

impl Leaf {
    /// Length from the shoot to the tip of the end leaflet.
    pub fn length(&self) -> f32 {
        self.leaflets[0].foot[0] + self.leaflets[0].len
    }
    /// Blade area as the engine counts it (half of length times width).
    pub fn area(&self) -> f32 {
        self.leaflets.iter().map(|l| 0.5 * l.len * l.width).sum()
    }
}

/// Leaf `k` of a shoot (0 and 1 at the first node). The end leaflet comes first.
pub fn leaf(shoot: [u32; 4], seed: u32, k: u32) -> Leaf {
    let mut g = Hash::new(shoot, seed, 16 + k);
    let pairs = 1 + g.pick(&LEAFLETS);
    let petiole = g.range((0.045, 0.105));
    let end = g.range((0.070, 0.120));
    let step = g.range((0.022, 0.036));
    let tip = petiole + step * (pairs - 1) as f32;
    let blade = |g: &mut Hash, foot, angle: f32, len: f32| Leaflet { foot, angle, len, width: len * g.range((0.50, 0.70)) };
    let mut leaflets = vec![blade(&mut g, [tip + 0.2 * end, 0.0], 0.0, end)];
    for p in 0..pairs {
        let x = tip - step * p as f32;
        for side in [1.0f32, -1.0] {
            let angle = side * g.range((42.0f32, 66.0)).to_radians();
            let len = end * g.range((0.72, 0.95));
            let stalk = 0.06 * end;
            leaflets.push(blade(&mut g, [x + stalk * angle.cos(), stalk * angle.sin()], angle, len));
        }
    }
    Leaf { az: PI * (k % 2) as f32 + 0.5 * PI * (k / 2 % 2) as f32, petiole, leaflets }
}

/// Mean leaflets of a leaf.
pub fn mean_leaflets() -> f32 {
    (3 * LEAFLETS[0] + 5 * LEAFLETS[1] + 7 * LEAFLETS[2]) as f32 / 1000.0
}

/// One hanging cluster: paired winged seeds along a drooping stalk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cluster {
    pub pairs: u32,
    pub len: f32,
    /// Length and width of one winged seed, and the angle between the two of a pair (rad).
    pub wing: f32,
    pub wing_w: f32,
    pub spread: f32,
}

pub fn cluster(id: [u32; 4], seed: u32, k: u32) -> Cluster {
    let mut g = Hash::new(id, seed, 0x4000_0000 | k);
    let pairs = g.count((6, 22));
    Cluster { pairs, len: 0.055 + 0.0062 * pairs as f32, wing: g.range((0.025, 0.040)), wing_w: g.range((0.008, 0.011)), spread: g.range((20.0f32, 60.0)).to_radians() }
}

/// Seed clusters on a tree `h_dm` decimetres tall at the full crop; 0 on male trees.
pub fn clusters(id: [u32; 4], seed: u32, site: Site, h_dm: u32) -> u32 {
    if !female(id, seed, site) {
        return 0;
    }
    let per_1000_m2 = Hash::new(id, seed, 4).count(CROP);
    // Crown area pi (0.45 h)^2 = 0.6362 h^2.
    (h_dm as u64 * h_dm as u64 * 6362 * per_1000_m2 as u64 / 1_000_000_000) as u32
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the crop on the tree at a day of the year: set in May, ripe in September, shed by
/// the wind until spring. Draw the first `share * clusters` of them.
pub fn seeds_held(doy: f32) -> f32 {
    let winter = if doy < 120.0 { doy + 365.0 } else { doy };
    // Shed from mid September (258) to the end of March (455), fastest at first.
    let shed = ((winter - 258.0) / 197.0).clamp(0.0, 1.0);
    ramp(125.0, 165.0, winter) * (1.0 - shed) * (1.0 - 0.35 * shed)
}

/// Reflectance of the seeds: yellow-green until August, tan from late September.
pub fn seed_colour(doy: f32) -> [f32; 3] {
    let tan = if doy < 120.0 { 1.0 } else { ramp(225.0, 268.0, doy) };
    let (g, t) = ([0.150, 0.185, 0.045], SEED_TAN);
    [0, 1, 2].map(|i| g[i] + (t[i] - g[i]) * tan)
}
pub const SEED_TAN: [f32; 3] = [0.295, 0.201, 0.100];

/// Mean area one cluster hides, seen from any side (m2).
pub fn cluster_area(c: &Cluster) -> f32 {
    // Wings fill 0.7 of length times width and hang at every angle (mean projection 0.5).
    c.pairs as f32 * 2.0 * c.wing * c.wing_w * 0.7 * 0.5
}
pub const MEAN_CLUSTER_AREA: f32 = 14.0 * 2.0 * 0.0325 * 0.0095 * 0.7 * 0.5;

/// Far view: mean share of a crown's face that its seeds cover, over both sexes.
pub fn mean_seed_cover(site: Site, doy: f32) -> f32 {
    let per_m2 = 0.5 * (CROP.0 + CROP.1) as f32 / 1000.0;
    site.female() as f32 / 1000.0 * per_m2 * MEAN_CLUSTER_AREA * seeds_held(doy)
}

/// Far view: a crown of colour `under` (leaves or bare twigs) with its seeds.
pub fn mean_colour(under: [f32; 3], site: Site, doy: f32) -> [f32; 3] {
    let s = mean_seed_cover(site, doy);
    let c = seed_colour(doy);
    [0, 1, 2].map(|i| under[i] + (c[i] - under[i]) * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 4000;
    fn id(i: u32) -> [u32; 4] {
        [i, i ^ 0x5a5a, 7, 0]
    }
    fn height(i: u32) -> f32 {
        ENTRY.height_m.0 + (ENTRY.height_m.1 - ENTRY.height_m.0) * (i as f32 + 0.5) / N as f32
    }
    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0u32), |(s, n), x| (s + x as f64, n + 1));
        (s / n as f64) as f32
    }
    fn near(a: f32, b: f32, rel: f32) {
        assert!((a - b).abs() <= rel * b.abs(), "{a} is not within {rel} of {b}");
    }

    #[test]
    fn same_address_same_tree() {
        for i in 0..1000 {
            assert_eq!(tree(id(i), 3, 9.0), tree(id(i), 3, 9.0));
            assert_eq!(leaf(id(i), 3, 5), leaf(id(i), 3, 5));
            assert_eq!(cluster(id(i), 3, 5), cluster(id(i), 3, 5));
        }
        assert_ne!(tree(id(1), 3, 9.0), tree(id(2), 3, 9.0));
        assert_ne!(tree(id(1), 3, 9.0), tree(id(1), 4, 9.0));
    }

    #[test]
    fn sexes_follow_the_water() {
        // Males over females: 0.65 beside the stream, 1.62 on dry ground (Dawson and Ehleringer 1993).
        for (site, m_over_f) in [(Site::Streamside, 0.65), (Site::Bank, 1.0), (Site::Dry, 1.62)] {
            let f = (0..20_000).filter(|&i| female(id(i), 1, site)).count() as f32;
            near((20_000.0 - f) / f, m_over_f, 0.05);
        }
    }

    #[test]
    fn trunks_lean_and_divide() {
        let (mut single, mut fallen, mut ratio) = (0, 0, Vec::new());
        for i in 0..N {
            let h = height(i);
            let t = tree(id(i), 1, h);
            let trunks: Vec<_> = t.stems.iter().filter(|s| s.role == Role::Trunk).collect();
            fallen += t.toppled as u32;
            single += (trunks.len() == 1) as u32;
            assert!(trunks.len() <= 3 && t.toppled == trunks.is_empty());
            for s in &trunks {
                let lean = s.lean.to_degrees();
                assert!((2.9..=27.1).contains(&lean), "lean {lean}");
                assert!(s.at(1.0)[2] > 0.68 * h && s.at(1.0)[2] <= h * 1.001, "{} of {h}", s.at(1.0)[2]);
                ratio.push(2.0 * s.r / s.len);
            }
            let sprouts = t.stems.iter().filter(|s| s.role == Role::Sprout).count();
            assert!(sprouts == 0 || (4..=14).contains(&sprouts));
        }
        near(fallen as f32 / N as f32, 0.08, 0.15);
        near(single as f32 / (N - fallen) as f32, 0.40, 0.08);
        // FIA Utah, 29 stems: median diameter over height 0.0185.
        ratio.sort_by(f32::total_cmp);
        near(ratio[ratio.len() / 2], 0.0185, 0.03);
        assert!(ratio[ratio.len() / 10] > 0.0112 && ratio[ratio.len() * 9 / 10] < 0.0245);
    }

    #[test]
    fn logs_carry_a_row_of_stems() {
        for i in 0..1000 {
            let t = grow(true, id(i), 1, 10.0);
            let log = t.stems[0];
            assert_eq!(log.role, Role::Log);
            assert!(log.at(1.0)[2] < 1.8, "a log lies down: {}", log.at(1.0)[2]);
            let row: Vec<_> = t.stems.iter().filter(|s| s.role == Role::Riser).collect();
            assert!((4..=10).contains(&row.len()));
            for (a, b) in row.iter().zip(&row[1..]) {
                let d = (a.foot[0] - b.foot[0]).hypot(a.foot[1] - b.foot[1]);
                assert!(d > 0.15 && d < 3.1, "spacing {d}");
            }
            assert!(row.iter().all(|s| s.lean.to_degrees() <= 14.1 && s.r <= log.r));
        }
    }

    #[test]
    fn crowns_are_uneven_and_off_the_trunk() {
        let (mut area, mut off, mut uneven) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..N {
            let h = height(i);
            let t = grow(false, id(i), 1, h);
            let r: Vec<f32> = (0..64).map(|k| t.reach(k as f32 * TAU / 64.0)).collect();
            let own = mean(r.iter().map(|r| PI * r * r));
            near(own, PI * ENTRY.crown_radius(h).powi(2), 0.005);
            area.push(own);
            off.push(t.crown[0].hypot(t.crown[1]) / ENTRY.crown_radius(h));
            let (lo, hi) = r.iter().fold((f32::MAX, 0.0f32), |(a, b), &r| (a.min(r), b.max(r)));
            assert!(lo > 0.3 * ENTRY.crown_radius(h) && hi < 1.7 * ENTRY.crown_radius(h));
            uneven.push(lo / hi);
        }
        // Rule 4: the crowns drawn near cover what the far view assumes.
        near(mean(area.into_iter()), ENTRY.mean_crown_area(), 0.03);
        near(mean(off.into_iter()), 0.5, 0.03);
        assert!((0.4..0.8).contains(&mean(uneven.into_iter())));
    }

    #[test]
    fn leaves_are_compound() {
        let (mut n, mut length, mut len, mut wid) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for i in 0..N {
            let l = leaf(id(i), 1, i % 8);
            assert!([3, 5, 7].contains(&l.leaflets.len()));
            n.push(l.leaflets.len() as f32);
            // 13 to 20 cm (USDA), 15 to 38 cm (FEIS).
            assert!((0.12..0.38).contains(&l.length()), "{}", l.length());
            length.push(l.length());
            for b in &l.leaflets {
                assert!((0.04..=0.135).contains(&b.len) && (0.024..=0.085).contains(&b.width));
                len.push(b.len);
                wid.push(b.width);
            }
        }
        // 14 of 17 leaves in Wasatch photos have three leaflets.
        near(n.iter().filter(|&&n| n == 3.0).count() as f32 / N as f32, 14.0 / 17.0, 0.03);
        near(mean(n.into_iter()), mean_leaflets(), 0.03);
        assert!((0.15..0.25).contains(&mean(length.into_iter())));
        let (len, wid) = (mean(len.into_iter()), mean(wid.into_iter()));
        near(len, ENTRY.blade_m, 0.05);
        near(wid / len, ENTRY.blade_w, 0.05);
        // Opposite pairs, each across the last.
        let az: Vec<f32> = (0..4).map(|k| leaf(id(1), 1, k).az).collect();
        near(az[1] - az[0], PI, 1e-5);
        near(az[2] - az[0], 0.5 * PI, 1e-5);
    }

    #[test]
    fn seeds_hang_through_winter() {
        assert_eq!(seeds_held(110.0), 0.0);
        assert_eq!(seeds_held(240.0), 1.0);
        assert!(seeds_held(15.0) > 0.2 && seeds_held(15.0) < 0.5, "mid January {}", seeds_held(15.0));
        assert!((seeds_held(365.0) - seeds_held(0.0)).abs() < 1e-3);
        assert!(seeds_held(89.0) < 0.01);
        let (summer, winter) = (seed_colour(200.0), seed_colour(20.0));
        assert!(summer[1] > summer[0] && winter[0] > winter[1]);
        for i in 0..1000 {
            let c = cluster(id(i), 1, i);
            assert!((6..=22).contains(&c.pairs) && (0.09..0.20).contains(&c.len));
        }
    }

    #[test]
    fn far_seeds_match_near_seeds() {
        for site in [Site::Streamside, Site::Dry] {
            for doy in [20.0, 200.0, 300.0] {
                let (mut hidden, mut ground) = (0.0f64, 0.0f64);
                for i in 0..N {
                    let h_dm = (height(i) * 10.0) as u32;
                    let n = clusters(id(i), 1, site, h_dm);
                    // The mean cluster from a sample of this tree's own.
                    let one = mean((0..12).map(|k| cluster_area(&cluster(id(i), 1, k))));
                    hidden += (n as f32 * seeds_held(doy) * one) as f64;
                    ground += 0.6362 * (h_dm as f64 * 0.1).powi(2);
                }
                let s = (hidden / ground) as f32;
                let (under, c) = ([0.05, 0.045, 0.03], seed_colour(doy));
                let far = mean_colour(under, site, doy);
                for k in 0..3 {
                    near(under[k] + (c[k] - under[k]) * s, far[k], 0.03);
                }
                near(s, mean_seed_cover(site, doy), 0.06);
            }
        }
    }
}
