//! Scarlet gilia (IPAG), Utah sweetvetch (HEBO) and scarlet globemallow (SPCO): table entries,
//! the plant at an address, and its far mean. Sources and the kind of every number:
//! docs/research/species/gilia-sweetvetch-globemallow.md.
//! Every count and class comes from integer hashes; floats only shape what exists (rule 3).

use super::spec::*;

pub const IPAG: Species = Species {
    code: "IPAG",
    name: "scarlet gilia",
    // nearest builder: trumpets on a wand; the leaves need `leaflet` below
    form: Form::Penstemon,
    stem_m: 0.55,
    stems: 1,
    leaves: 26,
    leaf_m: [0.044, 0.018],
    head_m: 0.25,
    parts: 14,
    density: 0.56,
    drift_share: 0.12,
    elev: [1400., 1550., 2900., 3300.],
    habitat: [0.7, 0.9, 0.7, 0.3, 0.15, 0.0],
    bloom: [128., 139., 160., 190.],
    rgbt: [[0.100, 0.130, 0.062, 0.40], [0.560, 0.048, 0.047, 0.45], [0.60, 0.30, 0.22, 0.3], [0.160, 0.120, 0.070, 0.2], [0.420, 0.040, 0.035, 0.3]],
};

pub const HEBO: Species = Species {
    code: "HEBO",
    name: "Utah sweetvetch",
    // nearest builder: pea flowers on a spike; the leaves are feathers, not hands
    form: Form::Lupine,
    stem_m: 0.40,
    stems: 8,
    leaves: 52,
    leaf_m: [0.018, 0.0065],
    head_m: 0.11,
    parts: 25,
    density: 0.8,
    drift_share: 0.15,
    elev: [1219., 1400., 2250., 2440.],
    habitat: [0.8, 1.0, 0.3, 0.1, 0.0, 0.0],
    bloom: [127., 138., 156., 174.],
    rgbt: [[0.105, 0.140, 0.068, 0.50], [0.480, 0.117, 0.392, 0.45], [0.400, 0.130, 0.360, 0.4], [0.115, 0.150, 0.065, 0.2], [0.300, 0.110, 0.280, 0.4]],
};

pub const SPCO: Species = Species {
    code: "SPCO",
    name: "scarlet globemallow",
    form: Form::Mallow,
    stem_m: 0.21,
    stems: 3,
    leaves: 23,
    leaf_m: [0.028, 0.031],
    head_m: 0.065,
    parts: 3,
    density: 2.0,
    drift_share: 0.35,
    elev: [1270., 1290., 1850., 2400.],
    habitat: [1.0, 0.25, 0.0, 0.0, 0.0, 0.0],
    bloom: [125., 136., 158., 180.],
    rgbt: [[0.150, 0.180, 0.100, 0.30], [0.640, 0.150, 0.040, 0.45], [0.62, 0.40, 0.06, 0.2], [0.13, 0.14, 0.10, 0.1], [0.42, 0.06, 0.02, 0.4]],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Gilia,
    Sweetvetch,
    Globemallow,
}
use Which::{Gilia, Globemallow, Sweetvetch};

pub fn entry(w: Which) -> &'static Species {
    match w {
        Gilia => &IPAG,
        Sweetvetch => &HEBO,
        Globemallow => &SPCO,
    }
}

// ------------------------------------------------------------------ hashes

fn h(a: [u32; 3], seed: u32, tag: u32, k: u32) -> [u32; 4] {
    let p = pcg4d([a[0], a[1], a[2], seed]);
    pcg4d([p[0], p[1], p[2] ^ tag, k])
}
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn mix(r: [f32; 2], x: u32) -> f32 {
    r[0] + (r[1] - r[0]) * unit(x)
}
/// Whole number in lo..=hi.
fn count(r: [u32; 2], x: u32) -> u32 {
    r[0] + ((x as u64 * (r[1] - r[0] + 1) as u64) >> 32) as u32
}

// ------------------------------------------------------------------ the plant

/// Young, grown and old plants, in 100.
pub const CLASS_PERCENT: [u32; 3] = [30, 45, 25];

struct Class {
    stems: [u32; 2],
    height: [f32; 2],
    /// How far the stem tips stand out from the root (m).
    reach: [f32; 2],
}
const CLASSES: [[Class; 3]; 3] = [
    [
        Class { stems: [1, 1], height: [0.32, 0.46], reach: [0.01, 0.04] },
        Class { stems: [1, 1], height: [0.46, 0.64], reach: [0.01, 0.06] },
        Class { stems: [1, 1], height: [0.60, 0.92], reach: [0.02, 0.09] },
    ],
    [
        Class { stems: [2, 5], height: [0.22, 0.36], reach: [0.05, 0.09] },
        Class { stems: [6, 10], height: [0.32, 0.50], reach: [0.08, 0.14] },
        Class { stems: [11, 16], height: [0.42, 0.62], reach: [0.13, 0.19] },
    ],
    [
        Class { stems: [1, 2], height: [0.12, 0.18], reach: [0.02, 0.05] },
        Class { stems: [2, 4], height: [0.16, 0.26], reach: [0.04, 0.08] },
        Class { stems: [4, 6], height: [0.22, 0.34], reach: [0.06, 0.12] },
    ],
];

/// Tenths of a gilia population by flowers in the whole season; mean 84 as measured. The
/// measured range runs on to 703, which this leaves out.
const GILIA_FLOWERS: [u32; 11] = [3, 14, 22, 32, 44, 58, 76, 100, 138, 200, 309];

pub fn class(a: [u32; 3], seed: u32) -> usize {
    let p = h(a, seed, 0x6c61, 0)[3] % 100;
    if p < CLASS_PERCENT[0] { 0 } else if p < CLASS_PERCENT[0] + CLASS_PERCENT[1] { 1 } else { 2 }
}

/// Flowers of a gilia over its whole season.
pub fn gilia_flowers(a: [u32; 3], seed: u32) -> u32 {
    let r = h(a, seed, 0x666c, 0);
    let t = (r[0] % 10) as usize;
    count([GILIA_FLOWERS[t], GILIA_FLOWERS[t + 1]], r[1])
}

/// `parts`: flowers on one stem (gilia: open at once; sweetvetch: on the spike; mallow: open).
pub fn herb(w: Which, a: [u32; 3], seed: u32) -> Herb {
    let c = &CLASSES[w as usize][class(a, seed)];
    let r = h(a, seed, 0x6862, 0);
    let s = h(a, seed, 0x6862, 1);
    let mut stems = count(c.stems, r[0]);
    let (leaves, parts) = match w {
        Gilia => {
            // one in eight was grazed and came back with two or three stems
            if r[1] % 8 == 0 {
                stems = 2 + (s[0] & 1);
            }
            (count([20, 32], r[2]), (gilia_flowers(a, seed) / 6 / stems).max(1))
        }
        Sweetvetch => (stems * count([5, 8], r[2]), count([12, 38], s[1])),
        Globemallow => (stems * count([6, 9], r[2]), count([2, 4], s[1])),
    };
    Herb { stems, leaves, parts, height_m: mix(c.height, r[3]), crown_r_m: mix(c.reach, s[2]) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub az: f32,
    /// Horizontal distance of the tip from the root (m).
    pub reach_m: f32,
    pub height_m: f32,
    /// Length of the flowering part at the top (m).
    pub spike_m: f32,
}

pub fn stem(w: Which, a: [u32; 3], seed: u32, k: u32) -> Stem {
    let p = herb(w, a, seed);
    let r = h(a, seed, 0x7374, k);
    let height_m = p.height_m * if k == 0 { 1.0 } else { mix([0.80, 1.0], r[0]) };
    let spike_m = match w {
        Gilia => height_m * mix([0.36, 0.54], r[1]),
        Sweetvetch => (height_m * mix([0.20, 0.34], r[1])).max(0.05),
        Globemallow => (height_m * mix([0.24, 0.38], r[1])).clamp(0.03, 0.10),
    };
    let az = unit(h(a, seed, 0x617a, 0)[0]) * std::f32::consts::TAU + k as f32 * 2.399_963 + mix([-0.3, 0.3], r[2]);
    // the first stem stands, the others fill the crown evenly
    let reach_m = p.crown_r_m * ((k as f32 + 0.5) / p.stems as f32).sqrt();
    Stem { az, reach_m, height_m, spike_m }
}

impl Stem {
    /// Point at share `v` of the height: stems bend outward low down and rise.
    pub fn at(&self, v: f32) -> [f32; 3] {
        let r = self.reach_m * v * (2.0 - v);
        [r * self.az.cos(), r * self.az.sin(), self.height_m * v]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    pub base: [f32; 3],
    pub az: f32,
    /// Angle of the leaf above level (radians).
    pub rise: f32,
    pub len_m: f32,
    pub width_m: f32,
    /// Side segments (gilia), leaflets (sweetvetch), lobes (globemallow).
    pub parts: u32,
}

/// Leaves of the gilia's ground rosette; the rest climb the stem.
pub fn rosette(p: &Herb) -> u32 {
    p.leaves * 2 / 5
}

pub fn leaf(w: Which, a: [u32; 3], seed: u32, k: u32) -> Leaf {
    let p = herb(w, a, seed);
    let r = h(a, seed, 0x6c66, k);
    let s = h(a, seed, 0x6c66, k | 0x8000_0000);
    let st = stem(w, a, seed, k % p.stems);
    let i = k / p.stems;
    let turn = i as f32 * 2.399_963 + st.az + mix([-0.4, 0.4], r[0]);
    match w {
        Gilia if k < rosette(&p) => {
            let len_m = mix([0.045, 0.076], r[1]);
            Leaf { base: [0.0, 0.0, 0.005], az: k as f32 * 2.399_963 + unit(r[0]), rise: mix([0.1, 0.6], r[2]), len_m, width_m: len_m * mix([0.34, 0.46], r[3]), parts: count([8, 12], s[0]) }
        }
        Gilia => {
            let v = mix([0.10, 0.55], r[2]);
            let len_m = mix([0.028, 0.044], r[1]) * (1.15 - 0.5 * v);
            Leaf { base: st.at(v), az: turn, rise: mix([0.3, 0.9], s[1]), len_m, width_m: len_m * mix([0.34, 0.46], r[3]), parts: count([4, 8], s[0]) }
        }
        Sweetvetch => {
            // the bush is leafy below its spikes
            let top = 1.0 - st.spike_m / st.height_m;
            let v = mix([0.12, 0.92], r[2]) * top;
            Leaf { base: st.at(v), az: turn, rise: mix([0.1, 0.8], s[1]), len_m: mix([0.060, 0.110], r[1]), width_m: mix([0.014, 0.022], r[3]) * 2.0, parts: 2 * count([2, 7], s[0]) + 1 }
        }
        Globemallow => {
            let v = mix([0.08, 0.78], r[2]);
            let len_m = mix([0.021, 0.035], r[1]);
            Leaf { base: st.at(v), az: turn, rise: mix([0.0, 0.7], s[1]), len_m, width_m: len_m * mix([1.05, 1.18], r[3]), parts: 3 }
        }
    }
}

/// A flat oval, seen from above: centre, direction, length and width (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oval {
    pub c: [f32; 2],
    pub az: f32,
    pub len_m: f32,
    pub width_m: f32,
}

/// Part `j` in 0..=parts of a leaf from above; the last one is the midrib or leaf stalk.
pub fn leaflet(w: Which, l: &Leaf, j: u32) -> Oval {
    let flat = l.rise.cos();
    let place = |along: f32, side: f32, az: f32, len_m: f32, width_m: f32| {
        // `along` and `side` in metres on the leaf, the part starts there and points along `az`
        let (c, s) = (l.az.cos(), l.az.sin());
        let (x, y) = (along + 0.5 * len_m * az.cos(), side + 0.5 * len_m * az.sin());
        Oval { c: [l.base[0] + (c * x) * flat - s * y, l.base[1] + (s * x) * flat + c * y], az: l.az + az, len_m, width_m }
    };
    if j >= l.parts {
        let stalk = if w == Globemallow { 0.5 } else { 1.0 };
        return place(0.0, 0.0, 0.0, l.len_m * stalk, 0.0016);
    }
    let sgn = if j & 1 == 0 { 1.0 } else { -1.0 };
    match w {
        Gilia => {
            // narrow teeth, longest in the middle
            let t = (j / 2) as f32 / (l.parts / 2).max(1) as f32;
            place(l.len_m * (0.25 + 0.65 * t), 0.0, sgn * 0.75, 0.5 * l.width_m * (1.3 - 0.5 * t), 0.0016)
        }
        Sweetvetch => {
            let pairs = l.parts / 2;
            let (len_m, width_m) = (0.5 * l.width_m, 0.5 * l.width_m * 0.36);
            if j == l.parts - 1 {
                return place(l.len_m - len_m, 0.0, 0.0, len_m, width_m);
            }
            let t = ((j / 2) as f32 + 0.5) / pairs as f32;
            place(l.len_m * (0.2 + 0.62 * t), 0.0, sgn * 1.15, len_m, width_m)
        }
        Globemallow => {
            let side = [0.0, 1.0, -1.0][j as usize];
            let len_m = if j == 0 { l.len_m } else { 0.5 * l.width_m / 0.96 };
            // the blade starts at the end of a stalk half its length
            place(0.5 * l.len_m, 0.0, side * 1.15, len_m, 0.42 * l.len_m)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    pub at: [f32; 3],
    pub az: f32,
    /// Trumpet or pea flower: length and width. Cup: both are the width of the flower.
    pub len_m: f32,
    pub width_m: f32,
}

/// Open flower `i` of `herb(..).parts` on stem `k`.
pub fn flower(w: Which, a: [u32; 3], seed: u32, k: u32, i: u32) -> Flower {
    let n = herb(w, a, seed).parts;
    let st = stem(w, a, seed, k);
    let r = h(a, seed, 0x666f ^ (k << 16), i);
    let v0 = 1.0 - st.spike_m / st.height_m;
    let v = v0 + (1.0 - v0) * (i as f32 + 0.5) / n as f32;
    let turn = i as f32 * 2.399_963 + st.az;
    match w {
        // all to one side of the wand
        Gilia => Flower { at: st.at(v), az: unit(h(a, seed, 0x7365, 0)[1]) * std::f32::consts::TAU + mix([-0.9, 0.9], r[0]), len_m: mix([0.025, 0.040], r[1]), width_m: mix([0.019, 0.025], r[2]) },
        Sweetvetch => Flower { at: st.at(v), az: turn, len_m: mix([0.012, 0.018], r[1]), width_m: 0.006 },
        Globemallow => {
            let d = mix([0.023, 0.027], r[1]);
            Flower { at: st.at(v), az: turn, len_m: d, width_m: d }
        }
    }
}

// ------------------------------------------------------------------ far mean

/// Ground one mean plant hides at full bloom, from straight above: [leaves, flowers] in m^2.
/// Held to the plants above by `far_means_match_the_plants`.
pub const HIDES_M2: [[f32; 2]; 3] = [[0.00255, 0.00117], [0.02483, 0.00551], [0.00442, 0.00382]];

/// Share of ground hidden by `plants` per m^2 thrown at random.
pub fn cover(w: Which, plants: f32) -> f32 {
    let a = HIDES_M2[w as usize];
    1.0 - (-plants * (a[0] + a[1])).exp()
}

/// Mean linear Rec.709 reflectance of one plant at full bloom, from above, without shadows.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    let (a, s) = (HIDES_M2[w as usize], entry(w));
    [0, 1, 2].map(|c| (a[0] * s.rgbt[0][c] + a[1] * s.rgbt[1][c]) / (a[0] + a[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 2000;
    const ALL: [Which; 3] = [Gilia, Sweetvetch, Globemallow];

    /// The research table, typed again on purpose: neither the entries nor the form feed it.
    struct Table {
        /// Mean and single-plant height (m).
        mean_height: [f32; 2],
        height: [f32; 2],
        leaf: [f32; 2],
        flower: [f32; 2],
        /// Flowers per stem.
        flowers: [u32; 2],
        spike: [f32; 2],
        /// Flowering records at 1,500 m, day of year: 2.5, 10, 50, 90, 97.5 percent.
        days: [f32; 5],
        /// The same records unshifted: elevation band (m) and median day there.
        uphill: [f32; 3],
        elev: [f32; 2],
        green_over_red: [f32; 2],
        blue_over_red: [f32; 2],
    }
    const TABLE: [Table; 3] = [
        Table {
            mean_height: [0.50, 0.60],
            height: [0.30, 1.00],
            leaf: [0.019, 0.076],
            flower: [0.015, 0.050],
            flowers: [1, 703],
            spike: [0.0, 0.55],
            days: [126.7, 132.5, 151.3, 214.1, 256.0],
            uphill: [2200., 2600., 185.],
            elev: [1100., 3300.],
            green_over_red: [0.062, 0.104],
            blue_over_red: [0.061, 0.135],
        },
        Table {
            mean_height: [0.36, 0.46],
            height: [0.17, 0.70],
            leaf: [0.03, 0.12],
            flower: [0.010, 0.019],
            flowers: [5, 50],
            spike: [0.05, 0.28],
            days: [118.0, 126.8, 147.7, 174.1, 183.7],
            uphill: [1600., 1900., 147.],
            elev: [1219., 2438.],
            green_over_red: [0.217, 0.297],
            blue_over_red: [0.696, 0.939],
        },
        Table {
            mean_height: [0.18, 0.25],
            height: [0.09, 0.40],
            leaf: [0.020, 0.036],
            flower: [0.022, 0.028],
            flowers: [2, 4],
            spike: [0.02, 0.10],
            days: [113.0, 124.9, 148.2, 258.2, 321.1],
            uphill: [1250., 1600., 148.],
            elev: [920., 2750.],
            green_over_red: [0.20, 0.27],
            blue_over_red: [0.04, 0.10],
        },
    ];

    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }
    fn inside(r: [f32; 2], x: f32) -> bool {
        (r[0]..=r[1]).contains(&x)
    }

    #[test]
    fn plants_and_entries_stay_inside_the_table() {
        for w in ALL {
            let (s, t) = (entry(w), &TABLE[w as usize]);
            let (mut top, mut stems, mut leaves, mut parts, mut spike, mut ns) = (0f32, 0, 0, 0, 0f32, 0);
            let (mut len, mut wid, mut nl, mut wide) = (0f32, 0f32, 0, 0f32);
            for q in 0..N {
                let p = herb(w, at(q), 1);
                assert!(inside(t.height, p.height_m), "{w:?} {p:?}");
                top += p.height_m;
                stems += p.stems;
                leaves += p.leaves;
                parts += p.parts * if w == Gilia { p.stems } else { 1 };
                for k in 0..p.stems {
                    let x = stem(w, at(q), 1, k);
                    assert!(inside(t.spike, x.spike_m) && x.spike_m < 0.6 * x.height_m, "{w:?} {x:?}");
                    assert!(x.height_m >= t.height[0] * 0.8 && x.height_m <= p.height_m, "{w:?} {x:?}");
                    spike += x.spike_m;
                    ns += 1;
                    assert!((t.flowers[0]..=t.flowers[1]).contains(&p.parts));
                    for i in 0..p.parts {
                        let f = flower(w, at(q), 1, k, i);
                        assert!(inside(t.flower, f.len_m), "{w:?} {f:?}");
                        assert!(f.at[2] > 0.4 * x.height_m && f.at[2] < x.height_m);
                    }
                }
                let mut r = 0f32;
                for k in 0..p.leaves {
                    let l = leaf(w, at(q), 1, k);
                    assert!(inside(t.leaf, l.len_m), "{w:?} {l:?}");
                    let (a, b) = match w {
                        Sweetvetch => {
                            let o = leaflet(w, &l, 0);
                            assert!(inside([0.007, 0.035], o.len_m) && inside([0.002, 0.019], o.width_m) && (5..=15).contains(&l.parts), "{o:?}");
                            (o.len_m, o.width_m)
                        }
                        Globemallow => {
                            assert!(l.width_m > l.len_m && l.width_m < 1.25 * l.len_m, "slightly wider than long");
                            (l.len_m, l.width_m)
                        }
                        Gilia => (l.len_m, l.width_m),
                    };
                    len += a;
                    wid += b;
                    nl += 1;
                    for j in 0..=l.parts {
                        let o = leaflet(w, &l, j);
                        r = r.max((o.c[0].powi(2) + o.c[1].powi(2)).sqrt() + 0.5 * o.len_m);
                    }
                }
                wide += 2.0 * r / N as f32;
            }
            let near = |what: &str, have: f32, want: f32, tol: f32| {
                println!("{} {what}: {have:.4} (entry {want:.4})", s.code);
                assert!((have / want - 1.0).abs() < tol, "{} {what}: {have} against {want}", s.code);
            };
            let n = N as f32;
            assert!(inside(t.mean_height, s.stem_m) && inside(t.mean_height, top / n), "{} height {}", s.code, top / n);
            near("height", top / n, s.stem_m, 0.05);
            near("stems", stems as f32 / n, s.stems as f32, if w == Gilia { 0.25 } else { 0.06 });
            near("leaves", leaves as f32 / n, s.leaves as f32, 0.06);
            near("leaf length", len / nl as f32, s.leaf_m[0], 0.06);
            near("leaf width", wid / nl as f32, s.leaf_m[1], 0.06);
            near("flowers", parts as f32 / n, s.parts as f32, 0.06);
            near("spike", spike / ns as f32, s.head_m, 0.06);
            println!("{} plant width {wide:.3} m", s.code);
            if w == Sweetvetch {
                assert!((wide - 0.305).abs() < 0.05, "spread is one foot, not {wide}");
            }
            // colour ratios of the petals, from photos
            let p = s.rgbt[1];
            assert!(inside(t.green_over_red, p[1] / p[0]) && inside(t.blue_over_red, p[2] / p[0]), "{} petal", s.code);
        }
    }

    #[test]
    fn gilia_carries_as_many_flowers_as_were_counted() {
        let f: Vec<u32> = (0..4 * N).map(|q| gilia_flowers(at(q), 1)).collect();
        let mean = f.iter().sum::<u32>() as f32 / f.len() as f32;
        println!("gilia flowers per season {mean:.1}");
        assert!((mean - 84.0).abs() < 4.0, "{mean}");
        assert!(f.iter().all(|&x| (3..=703).contains(&x)));
        // five flowering plants in 3 x 3 m
        assert!((IPAG.density - 5.0 / 9.0).abs() < 0.01);
        let one = (0..N).filter(|&q| herb(Gilia, at(q), 1).stems == 1).count() as f32 / N as f32;
        assert!((0.80..0.95).contains(&one), "usually one stem: {one}");
    }

    /// Same curve as src/species.rs.
    fn in_flower(s: &Species, doy: f32, elev: f32) -> f32 {
        let f = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let d = doy - (elev - 1500.0) / 100.0 * 3.3;
        f(s.bloom[0], s.bloom[1], d) * (1.0 - f(s.bloom[2], s.bloom[3], d))
    }
    fn median_day(s: &Species, elev: f32) -> f32 {
        let all: f32 = (0..3650).map(|i| in_flower(s, i as f32 * 0.1, elev)).sum();
        let mut sum = 0.0;
        for i in 0..3650 {
            sum += in_flower(s, i as f32 * 0.1, elev);
            if sum >= 0.5 * all {
                return i as f32 * 0.1;
            }
        }
        unreachable!()
    }

    #[test]
    fn bloom_sits_on_the_records() {
        for w in ALL {
            let (s, t) = (entry(w), &TABLE[w as usize]);
            let m = median_day(s, 1500.0);
            println!("{} median day {m:.1}, records {}", s.code, t.days[2]);
            assert!((m - t.days[2]).abs() < 4.0, "{}: {m} against {}", s.code, t.days[2]);
            assert!(s.bloom[0] >= t.days[0] && s.bloom[3] <= t.days[4], "{} {:?}", s.code, s.bloom);
            assert!(in_flower(s, t.days[1], 1500.0) < 0.5, "{} too early", s.code);
            let up = median_day(s, 0.5 * (t.uphill[0] + t.uphill[1]));
            println!("{} median day uphill {up:.1}, records {}", s.code, t.uphill[2]);
            assert!((up - t.uphill[2]).abs() < 12.0, "{} uphill: {up}", s.code);
            assert!(s.elev[0] >= t.elev[0] && s.elev[3] <= t.elev[1] + 5.0, "{} {:?}", s.code, s.elev);
        }
    }

    /// Ground hidden by one plant's leaves and flowers: a 2 mm grid, flowers on top.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 2] {
        const G: i32 = 400;
        let cell = 0.002f32;
        let mut g = vec![0u8; (G * G) as usize];
        let mut put = |o: Oval, v: u8| {
            let (c, s) = (o.az.cos(), o.az.sin());
            let e = 0.5 * o.len_m.max(o.width_m);
            let lo = |x: f32| ((x - e) / cell).floor() as i32 + G / 2;
            let hi = |x: f32| ((x + e) / cell).ceil() as i32 + G / 2;
            assert!(lo(o.c[0]).min(lo(o.c[1])) >= 0 && hi(o.c[0]).max(hi(o.c[1])) < G, "plant wider than the grid");
            for j in lo(o.c[1])..=hi(o.c[1]) {
                for i in lo(o.c[0])..=hi(o.c[0]) {
                    let (x, y) = (((i - G / 2) as f32 + 0.5) * cell - o.c[0], ((j - G / 2) as f32 + 0.5) * cell - o.c[1]);
                    let (u, t) = ((x * c + y * s) / (0.5 * o.len_m), (y * c - x * s) / (0.5 * o.width_m));
                    if u * u + t * t < 1.0 {
                        let q = &mut g[(j * G + i) as usize];
                        *q = (*q).max(v);
                    }
                }
            }
        };
        let p = herb(w, a, 1);
        for k in 0..p.leaves {
            let l = leaf(w, a, 1, k);
            for j in 0..=l.parts {
                put(leaflet(w, &l, j), 1);
            }
        }
        for k in 0..p.stems {
            for i in 0..p.parts {
                let f = flower(w, a, 1, k, i);
                let out = |d: f32| [f.at[0] + d * f.az.cos(), f.at[1] + d * f.az.sin()];
                if w == Gilia {
                    // a level tube 4 mm thick with its star seen edge on at the mouth
                    put(Oval { c: out(0.5 * f.len_m), az: f.az, len_m: f.len_m, width_m: 0.004 }, 2);
                    put(Oval { c: out(f.len_m), az: f.az, len_m: 0.006, width_m: f.width_m }, 2);
                } else {
                    put(Oval { c: out(0.5 * f.len_m), az: f.az, len_m: f.len_m, width_m: f.width_m }, 2);
                }
            }
        }
        let n = |v: u8| g.iter().filter(|&&c| c == v).count() as f32 * cell * cell;
        [n(1), n(2)]
    }

    #[test]
    fn far_means_match_the_plants() {
        let mut bad = false;
        for w in ALL {
            let m = 1000;
            let mut a = [0.0f32; 2];
            for q in 0..m {
                let x = hidden(w, at(q + 9000));
                a = [a[0] + x[0] / m as f32, a[1] + x[1] / m as f32];
            }
            let (want, s) = (HIDES_M2[w as usize], entry(w));
            println!("{w:?} hides {a:?}, mean {:?}", mean_reflectance(w));
            bad |= (0..2).any(|i| (a[i] / want[i] - 1.0).abs() >= 0.03);
            for c in 0..3 {
                let near = (a[0] * s.rgbt[0][c] + a[1] * s.rgbt[1][c]) / (a[0] + a[1]);
                bad |= (near / mean_reflectance(w)[c] - 1.0).abs() >= 0.03;
            }
            println!("{w:?} cover in a patch {:.4}, in its best habitat {:.4}", cover(w, s.density), cover(w, s.density * s.drift_share));
        }
        assert!(!bad, "HIDES_M2 is not what the plants hide");
        // canopy cover measured in Utah, unburned to burned: 0.4 to 0.9 percent
        let c = cover(Globemallow, SPCO.density * SPCO.drift_share * SPCO.habitat[0]);
        assert!((0.004..=0.009).contains(&c), "{c}");
        // plants per m^2 counted in North Dakota
        assert!((1.5..=2.6).contains(&SPCO.density));
    }

    #[test]
    fn one_address_one_plant() {
        let mut differ = 0;
        for q in 0..N {
            for w in ALL {
                assert_eq!(herb(w, at(q), 1), herb(w, at(q), 1));
                assert_eq!(leaf(w, at(q), 1, 3), leaf(w, at(q), 1, 3));
                assert_eq!(flower(w, at(q), 1, 0, 0), flower(w, at(q), 1, 0, 0));
            }
            differ += u32::from(herb(Sweetvetch, at(q), 1) != herb(Sweetvetch, at(q), 2));
        }
        assert!(differ > N * 9 / 10);
        for (c, &want) in CLASS_PERCENT.iter().enumerate() {
            let share = (0..N).filter(|&q| class(at(q), 1) == c).count() as f32 / N as f32 * 100.0;
            assert!((share - want as f32).abs() < 3.0, "class {c}: {share}");
        }
        // pinned: a changed hash or table order changes every meadow
        let p = ALL.map(|w| herb(w, at(5), 1)).map(|p| [p.stems, p.leaves, p.parts]);
        assert_eq!(p, [[1, 31, 17], [7, 56, 26], [3, 27, 3]]);
    }
}
