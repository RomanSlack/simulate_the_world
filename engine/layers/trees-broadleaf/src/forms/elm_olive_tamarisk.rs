//! Not for the Natural Present (ADR 0004); kept as reference only. Not wired, do not wire.
//!
//! The three planted and escaped trees of the valley streams: Russian olive (Elaeagnus
//! angustifolia, ELAN), Siberian elm (Ulmus pumila, ULPU) and tamarisk (Tamarix, TAMAR2).
//!
//! [`ENTRIES`] are the species table rows. [`form`] gives what a row cannot say: how many stems
//! of which size, how they lean, how wide this one tree is. [`Season`] holds the leaf dates.
//! Numbers and sources: `docs/research/species/elm-olive-tamarisk.md`.
//!
//! Pure functions of (integer address, seed). Kinds and counts come from integer hashing only.

#[path = "kind.rs"]
pub mod kind;

use kind::{LeafShape, Species};

/// Index into [`ENTRIES`], [`SHAPES`] and [`SEASONS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Tree {
    RussianOlive = 0,
    SiberianElm = 1,
    Tamarisk = 2,
}

pub const ENTRIES: [Species; 3] = [
    Species {
        name: "Russian olive",
        symbol: "ELAN",
        height_m: (3.5, 9.0),
        crown_w_over_h: 1.1,
        crown_base: 0.08,
        crown_top_exp: 2.2,
        fork: 0.1,
        stems: (2, 6),
        stem_spread: 0.0,
        scaffolds: (2, 4),
        scaffold_deg: 40.0,
        child_deg: 48.0,
        children: 4,
        levels: 3,
        droop: 0.05,
        dbh_over_h: 0.043,
        crown_lai: 3.0,
        leaf: LeafShape::Lance,
        leaf_len: 0.15,
        leaf_refl: [0.139, 0.161, 0.089],
        leaf_trans: [0.045, 0.060, 0.003],
        leaf_under: [0.288, 0.307, 0.228],
        blade_m: 0.064,
        blade_w: 0.28,
        blade_at: 0.45,
        bark: [0.116, 0.090, 0.069],
        furrow: 0.7,
    },
    Species {
        name: "Siberian elm",
        symbol: "ULPU",
        height_m: (9.0, 18.0),
        crown_w_over_h: 0.75,
        crown_base: 0.15,
        crown_top_exp: 2.4,
        fork: 0.2,
        stems: (1, 2),
        stem_spread: 0.0,
        scaffolds: (3, 5),
        scaffold_deg: 32.0,
        child_deg: 42.0,
        children: 4,
        levels: 3,
        droop: 0.03,
        dbh_over_h: 0.035,
        crown_lai: 3.5,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.12,
        leaf_refl: [0.048, 0.077, 0.019],
        leaf_trans: [0.075, 0.105, 0.003],
        leaf_under: [0.115, 0.150, 0.090],
        blade_m: 0.044,
        blade_w: 0.42,
        blade_at: 0.42,
        bark: [0.150, 0.132, 0.108],
        furrow: 0.8,
    },
    Species {
        name: "tamarisk",
        symbol: "TAMAR2",
        height_m: (2.0, 6.0),
        crown_w_over_h: 0.95,
        crown_base: 0.03,
        crown_top_exp: 2.0,
        fork: 0.3,
        stems: (6, 14),
        stem_spread: 0.12,
        scaffolds: (1, 3),
        scaffold_deg: 22.0,
        child_deg: 32.0,
        children: 4,
        levels: 2,
        droop: 0.04,
        dbh_over_h: 0.03,
        crown_lai: 3.2,
        leaf: LeafShape::Needles,
        leaf_len: 0.16,
        leaf_refl: [0.110, 0.140, 0.062],
        leaf_trans: [0.030, 0.040, 0.003],
        leaf_under: [0.130, 0.160, 0.082],
        blade_m: 0.05,
        blade_w: 0.3,
        blade_at: 0.5,
        bark: [0.140, 0.070, 0.048],
        furrow: 0.2,
    },
];

/// Downward pull on a blade in `crown.rs` (`- Vec3::Z * rng.range(a, b)`), summer: the olive's
/// leaves hang in rows from late June, the elm's lie flat along the shoot.
pub const BLADE_PULL: [(f32, f32); 3] = [(1.0, 2.4), (0.1, 0.9), (0.0, 0.5)];

/// Young twigs, linear reflectance: olive scaly silver, elm grey, tamarisk red-brown.
pub const TWIG: [[f32; 3]; 3] = [[0.29, 0.28, 0.22], [0.20, 0.18, 0.145], [0.150, 0.058, 0.042]];

/// Tamarisk flower sprays, 15 May to September (estimate).
pub const TAMARISK_PINK: [f32; 3] = [0.55, 0.30, 0.42];

/// What varies from tree to tree.
pub struct Shape {
    /// Crown width over height.
    pub width: (f32, f32),
    /// Trees per hundred with `first_count`, `first_count + 1`, ... stems.
    pub first_count: u32,
    pub percent: &'static [u32],
    /// Lean from vertical (deg) of a lone trunk and of each stem of a clump.
    pub lean_one: (f32, f32),
    pub lean_many: (f32, f32),
}

pub const SHAPES: [Shape; 3] = [
    Shape { width: (0.80, 1.40), first_count: 1, percent: &[8, 15, 25, 20, 15, 10, 7], lean_one: (3.0, 28.0), lean_many: (12.0, 45.0) },
    Shape { width: (0.60, 0.90), first_count: 1, percent: &[75, 15, 7, 3], lean_one: (0.0, 10.0), lean_many: (6.0, 22.0) },
    Shape { width: (0.70, 1.20), first_count: 6, percent: &[8, 10, 12, 14, 14, 13, 11, 10, 8], lean_one: (0.0, 0.0), lean_many: (4.0, 42.0) },
];

/// Days of the year on the valley floor (1,300 m).
#[derive(Clone, Copy, Debug)]
pub struct Season {
    /// First green, full leaf, first turning leaves, bare.
    pub out: f32,
    pub full: f32,
    pub turn: f32,
    pub bare: f32,
    /// Colour of the leaf when turned, linear.
    pub autumn: [f32; 3],
}

pub const SEASONS: [Season; 3] = [
    // Grey-green until it falls: a few yellow leaves in November, tan ones to the month's end.
    Season { out: 97.0, full: 120.0, turn: 305.0, bare: 338.0, autumn: [0.26, 0.20, 0.10] },
    Season { out: 92.0, full: 120.0, turn: 288.0, bare: 320.0, autumn: [0.326, 0.280, 0.031] },
    Season { out: 112.0, full: 140.0, turn: 280.0, bare: 320.0, autumn: [0.36, 0.24, 0.04] },
];

impl Season {
    /// Share of the leaves on the tree, 0 to 1.
    pub fn leaves(&self, day: f32) -> f32 {
        // Leaves turn first and fall in the later half.
        let fall = 0.5 * (self.turn + self.bare);
        (((day - self.out) / (self.full - self.out)).min((self.bare - day) / (self.bare - fall))).clamp(0.0, 1.0)
    }

    /// Share of the leaves still on the tree that have turned.
    pub fn turned(&self, day: f32) -> f32 {
        ((day - self.turn) / (0.6 * (self.bare - self.turn))).clamp(0.0, 1.0)
    }
}

/// One plant: where it stands (integer lattice address) and the layer seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    pub x: i32,
    pub y: i32,
    pub seed: u32,
}

/// Integer hash of an address and a channel (murmur3 finaliser per word).
pub fn hash(a: Address, channel: u32) -> u32 {
    let mut h = a.seed ^ 0x3e1a_9c57;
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

fn between(a: Address, channel: u32, (lo, hi): (f32, f32)) -> f32 {
    lo + (hi - lo) * ((hash(a, channel) >> 8) as f32 / (1u32 << 24) as f32)
}

/// One stem from the ground: it leaves at `lean_deg` from vertical toward `azimuth` (radians,
/// from east to north) and curves up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stem {
    pub azimuth: f32,
    pub lean_deg: f32,
    /// Diameter at breast height (m).
    pub dbh_m: f32,
}

pub const MAX_STEMS: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub height_m: f32,
    /// Mean crown width (m).
    pub crown_w_m: f32,
    pub count: u32,
    /// The first `count` are stems, the thickest first.
    pub stems: [Stem; MAX_STEMS],
    /// Leaf brightness of this tree over the table's.
    pub tone: f32,
}

/// The tree of kind `t` at `a`.
pub fn form(t: Tree, a: Address) -> Form {
    let (e, s) = (&ENTRIES[t as usize], &SHAPES[t as usize]);
    let height_m = between(a, 1, e.height_m);
    let mut roll = hash(a, 2) % 100;
    let mut count = s.first_count;
    for &p in s.percent {
        if roll < p {
            break;
        }
        roll -= p;
        count += 1;
    }
    let tau = std::f32::consts::TAU;
    let first = between(a, 3, (0.0, tau));
    let mut stems = [Stem::default(); MAX_STEMS];
    let mut squares = 0.0;
    for (i, m) in stems.iter_mut().take(count as usize).enumerate() {
        let c = 16 + 8 * i as u32;
        // Olive and elm: one trunk with thinner stems from its foot. Tamarisk: near equals.
        let thick = if i == 0 { 1.0 } else if t == Tree::Tamarisk { between(a, c, (0.5, 1.0)) } else { between(a, c, (0.35, 0.8)) };
        squares += thick * thick;
        *m = Stem {
            azimuth: first + (i as f32 + between(a, c + 1, (-0.3, 0.3))) * tau / count as f32,
            lean_deg: between(a, c + 2, if count == 1 { s.lean_one } else { s.lean_many }),
            dbh_m: thick,
        };
    }
    // All stems together carry the basal area of the table's one diameter.
    let k = e.dbh_over_h * height_m / squares.sqrt();
    stems.iter_mut().for_each(|m| m.dbh_m *= k);
    Form { height_m, crown_w_m: height_m * between(a, 4, s.width), count, stems, tone: between(a, 5, (0.86, 1.14)) }
}

/// Mean leaf reflectance of a crown for far views: as many lower as upper sides show.
pub fn mean_leaf(t: Tree) -> [f32; 3] {
    let e = &ENTRIES[t as usize];
    std::array::from_fn(|c| 0.5 * (e.leaf_refl[c] + e.leaf_under[c]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Tree; 3] = [Tree::RussianOlive, Tree::SiberianElm, Tree::Tamarisk];

    fn trees(t: Tree, n: i32) -> Vec<Form> {
        (0..n).map(|i| form(t, Address { x: i % 97 - 40, y: i / 97 - 9, seed: 7 + (i % 5) as u32 })).collect()
    }

    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }

    #[test]
    fn same_address_same_tree() {
        let (a, b) = (Address { x: 1, y: 2, seed: 3 }, Address { x: 2, y: 1, seed: 3 });
        for t in ALL {
            assert_eq!(trees(t, 1000), trees(t, 1000));
            assert_ne!(form(t, a), form(t, b));
        }
    }

    #[test]
    fn sizes_are_in_the_table() {
        // Measured or printed limits: height (m), and photographed width over height.
        let limits = [((1.8, 9.7), (0.79, 1.45)), ((9.0, 21.4), (0.60, 0.95)), ((1.5, 7.9), (0.60, 1.20))];
        for t in ALL {
            let ((h0, h1), (w0, w1)) = limits[t as usize];
            for f in trees(t, 5000) {
                assert!((h0..=h1).contains(&f.height_m), "{t:?} {}", f.height_m);
                let w = f.crown_w_m / f.height_m;
                assert!((w0..=w1).contains(&w), "{t:?} {w}");
            }
        }
        let m = |t| median(trees(t, 5000).iter().map(|f| f.crown_w_m / f.height_m).collect());
        assert!((1.0..=1.16).contains(&m(Tree::RussianOlive)));
        assert!((0.70..=0.81).contains(&m(Tree::SiberianElm)));
        assert!((0.90..=1.0).contains(&m(Tree::Tamarisk)));
    }

    #[test]
    fn olive_stems_as_in_the_montana_shelterbelts() {
        let all = trees(Tree::RussianOlive, 20_000);
        let mut n = [0usize; 8];
        for f in &all {
            n[f.count as usize] += 1;
        }
        // Zhou et al. 2007: over 92% of trees have several stems, three is the commonest number.
        assert!((0.90..0.94).contains(&(1.0 - n[1] as f32 / all.len() as f32)), "{n:?}");
        assert_eq!((0..8).max_by_key(|&k| n[k]), Some(3), "{n:?}");
        // Table 1 there: trunk diameter over height, plot means 1.3 to 3.7 cm per m, median 2.8.
        let trunk = median(all.iter().map(|f| 100.0 * f.stems[0].dbh_m / f.height_m).collect());
        assert!((2.3..3.3).contains(&trunk), "{trunk}");
    }

    #[test]
    fn stems_share_the_basal_area() {
        for t in ALL {
            for f in trees(t, 3000) {
                let s = &f.stems[..f.count as usize];
                assert!(s.iter().all(|m| m.dbh_m > 0.0 && m.dbh_m <= s[0].dbh_m && m.lean_deg <= 45.0));
                assert!(f.stems[f.count as usize..].iter().all(|m| *m == Stem { azimuth: 0.0, lean_deg: 0.0, dbh_m: 0.0 }));
                let whole = s.iter().map(|m| m.dbh_m * m.dbh_m).sum::<f32>().sqrt();
                assert!((whole / (ENTRIES[t as usize].dbh_over_h * f.height_m) - 1.0).abs() < 0.01);
            }
        }
        assert!(trees(Tree::Tamarisk, 3000).iter().all(|f| (6..=14).contains(&f.count)));
        assert!(SHAPES.iter().all(|s| s.percent.iter().sum::<u32>() == 100));
    }

    #[test]
    fn far_means_match_the_trees() {
        for t in ALL {
            let all = trees(t, 40_000);
            let k = 1.0 / all.len() as f32;
            let area: f32 = all.iter().map(|f| std::f32::consts::FRAC_PI_4 * f.crown_w_m * f.crown_w_m * k).sum();
            let far = ENTRIES[t as usize].mean_crown_area();
            assert!((area / far - 1.0).abs() < 0.03, "{t:?} {area} {far}");
            let tone: f32 = all.iter().map(|f| f.tone * k).sum();
            assert!((tone - 1.0).abs() < 0.03, "{t:?} {tone}");
        }
    }

    #[test]
    fn leaf_colours_against_measured_leaves() {
        // measured-optics.md: willow, big sagebrush, Fremont cottonwood.
        let (willow, sage, cottonwood) = ([0.095, 0.118, 0.050], [0.288, 0.307, 0.228], [0.087f32, 0.121, 0.053]);
        let [olive, elm, tamarisk] = &ENTRIES;
        for c in 0..3 {
            // Olive upper side: a third of the way from willow to sagebrush, less 0.02 of gloss.
            let upper = willow[c] + (sage[c] - willow[c]) / 3.0 - 0.02;
            assert!((olive.leaf_refl[c] - upper).abs() < 0.002, "{c} {upper}");
            assert!((olive.leaf_under[c] - sage[c]).abs() < 1e-6);
            assert!(olive.leaf_refl[c] > tamarisk.leaf_refl[c] && tamarisk.leaf_refl[c] > cottonwood[c] - 0.02);
            assert!(elm.leaf_refl[c] < cottonwood[c]);
            for e in &ENTRIES {
                assert!(e.leaf_under[c] + e.leaf_trans[c] < 0.95);
            }
        }
        // Silver: the olive's crown is at least twice as bright as the elm's and far less green.
        let (o, e) = (mean_leaf(Tree::RussianOlive), mean_leaf(Tree::SiberianElm));
        assert!(o[1] > 2.0 * e[1] && o[1] / o[0] < 1.15 && e[1] / e[0] > 1.3, "{o:?} {e:?}");
    }

    #[test]
    fn seasons_match_the_dated_photos() {
        let [olive, elm, tamarisk] = &SEASONS;
        // Olive: small leaves on 10 April, full on 18 May, mostly green on 14 November, thin and
        // tan on 25 November.
        assert!((0.05..0.5).contains(&olive.leaves(100.0)) && olive.leaves(138.0) == 1.0);
        assert!(olive.leaves(318.0) > 0.9 && olive.turned(318.0) < 0.7);
        assert!((0.1..0.9).contains(&olive.leaves(329.0)));
        // Elm: no leaves on 23 March, leaves on 10 April, green 18 October, yellow 31 October.
        assert!(elm.leaves(82.0) == 0.0 && elm.leaves(100.0) > 0.2);
        assert!(elm.turned(291.0) < 0.3 && elm.turned(304.0) > 0.7);
        // Tamarisk: bare 22 April, green 28 April, yellow 17 October, orange 13 November, bare 16.
        assert!(tamarisk.leaves(112.0) == 0.0 && tamarisk.leaves(118.0) > 0.1);
        assert!((0.3..0.8).contains(&tamarisk.turned(290.0)) && tamarisk.turned(317.0) == 1.0);
        assert!(tamarisk.leaves(320.0) == 0.0);
        // The olive keeps its leaves longest.
        assert!(olive.bare > elm.bare && olive.bare > tamarisk.bare);
    }
}
