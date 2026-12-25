//! Arrowleaf balsamroot (BASA3) and silvery lupine (LUAR3): corrected table entries, the
//! plant at an address, and its year. Sources: docs/research/species/balsamroot-lupine.md.
//! Every count and class comes from integer hashes; floats only shape what exists (rule 3).

use super::spec::*;

pub const BASA3: Species = Species {
    code: "BASA3",
    name: "arrowleaf balsamroot",
    form: Form::Composite,
    stem_m: 0.45,
    stems: 7,
    leaves: 15,
    leaf_m: [0.24, 0.112],
    head_m: 0.082,
    parts: 15,
    density: 2.4,
    drift_share: 0.42,
    elev: [1340., 1420., 2500., 3020.],
    habitat: [0.8, 0.9, 0.5, 0.02, 0.0, 0.0],
    bloom: [88., 104., 134., 148.],
    rgbt: [BASA3_LEAF, [0.720, 0.460, 0.012, 0.55], [0.50, 0.27, 0.012, 0.1], [0.135, 0.165, 0.095, 0.15], [0.150, 0.180, 0.110, 0.2]],
};
const BASA3_LEAF: [f32; 4] = [0.225, 0.245, 0.175, 0.40];

pub const LUAR3: Species = Species {
    code: "LUAR3",
    name: "silvery lupine",
    form: Form::Lupine,
    stem_m: 0.50,
    stems: 7,
    leaves: 70,
    leaf_m: [0.046, 0.009],
    head_m: 0.135,
    parts: 45,
    density: 5.0,
    drift_share: 0.50,
    elev: [1400., 1600., 3100., 3350.],
    habitat: [0.5, 0.36, 1.0, 0.12, 0.18, 0.2],
    bloom: [132., 150., 174., 200.],
    rgbt: [LUAR3_LEAF, [0.160, 0.148, 0.355, 0.45], [0.22, 0.17, 0.38, 0.4], [0.140, 0.120, 0.075, 0.20], [0.64, 0.62, 0.66, 0.4]],
};
const LUAR3_LEAF: [f32; 4] = [0.108, 0.140, 0.070, 0.40];

/// A withered leaf still standing: measured broadleaf litter (measured-optics.md).
pub const DRY_LEAF: [f32; 3] = [0.227, 0.157, 0.096];

pub const BASA3_EXTRA: Extra = Extra {
    leafy: [70., 104., 160., 230.],
    height_range_m: [0.15, 0.80],
    leaf_range_m: [0.05, 0.45],
    crown_r_m: 0.37,
    open_per_stem: 1,
    stands: &[("Sagebrush", 0.81, 0.12), ("Gambel Oak", 0.91, 0.13), ("Meadow", 0.50, 0.08), ("Aspen", 0.02, 0.003)],
};

pub const LUAR3_EXTRA: Extra = Extra {
    leafy: [95., 135., 215., 260.],
    height_range_m: [0.18, 0.91],
    leaf_range_m: [0.02, 0.07],
    crown_r_m: 0.26,
    open_per_stem: 28,
    stands: &[("Sagebrush", 1.25, 0.09), ("Gambel Oak", 0.90, 0.07), ("Meadow", 2.50, 0.18), ("Aspen", 0.30, 0.023)],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Balsamroot,
    Lupine,
}
use Which::{Balsamroot, Lupine};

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

/// Young, grown and old plants: 30, 45 and 25 in 100. The class sets how many stems and
/// leaves there are; heads and flowers keep nearly one size, so a big plant is not a small
/// plant scaled up. A mesh variant per class carries this.
pub const CLASS_PERCENT: [u32; 3] = [30, 45, 25];

struct Class {
    stems: [u32; 2],
    leaves: [u32; 2],
    height: [f32; 2],
    leaf: [f32; 2],
}
const BASA3_CLASS: [Class; 3] = [
    Class { stems: [0, 3], leaves: [4, 8], height: [0.23, 0.36], leaf: [0.12, 0.20] },
    Class { stems: [4, 9], leaves: [10, 18], height: [0.32, 0.50], leaf: [0.18, 0.28] },
    Class { stems: [10, 16], leaves: [20, 32], height: [0.42, 0.61], leaf: [0.22, 0.34] },
];
/// Lupine leaves are per stem.
const LUAR3_CLASS: [Class; 3] = [
    Class { stems: [2, 4], leaves: [7, 11], height: [0.28, 0.44], leaf: [0.036, 0.050] },
    Class { stems: [5, 9], leaves: [8, 12], height: [0.36, 0.58], leaf: [0.038, 0.054] },
    Class { stems: [10, 18], leaves: [8, 12], height: [0.45, 0.70], leaf: [0.038, 0.056] },
];
fn table(w: Which) -> &'static [Class; 3] {
    match w {
        Balsamroot => &BASA3_CLASS,
        Lupine => &LUAR3_CLASS,
    }
}

pub fn class(addr: [u32; 3], seed: u32) -> usize {
    let p = h(addr, seed, 0x636c, 0)[0] % 100;
    usize::from(p >= CLASS_PERCENT[0]) + usize::from(p >= CLASS_PERCENT[0] + CLASS_PERCENT[1])
}

pub fn herb(w: Which, addr: [u32; 3], seed: u32) -> Herb {
    let (c, x) = (&table(w)[class(addr, seed)], h(addr, seed, 0x6865, 0));
    let stems = count(c.stems, x[0]);
    let leaves = count(c.leaves, x[1]) * if w == Lupine { stems } else { 1 };
    let height_m = (0..stems).map(|k| stem(w, addr, seed, k).height_m).fold(0.0, f32::max);
    let crown_r_m = (0..leaves).map(|k| reach(&leaf(w, addr, seed, k))).fold(0.0, f32::max);
    Herb { stems, leaves, parts: if w == Balsamroot { BASA3.parts } else { LUPINE_LEAFLETS }, height_m, crown_r_m }
}
/// Middle leaflet count; [`leaflets`] gives each leaf its own.
const LUPINE_LEAFLETS: u32 = 7;

/// A flowering stem: balsamroot's bare stalk with one head, or lupine's leafy stem with one
/// spike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Azimuth and lean from upright (rad), height of the top (m).
    pub az: f32,
    pub lean: f32,
    pub height_m: f32,
    /// Head diameter or spike length (m).
    pub head_m: f32,
    /// Rays, or flowers in whorls of [`WHORL`].
    pub parts: u32,
}

pub const WHORL: u32 = 5;
/// Distance between whorls: 5 flowers at 3.3 flowers per cm of spike.
pub const WHORL_STEP_M: f32 = 0.015;

pub fn stem(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Stem {
    let c = &table(w)[class(addr, seed)];
    let (x, y) = (h(addr, seed, 0x7374, k), h(addr, seed, 0x7375, k));
    let az = k as f32 * 2.399_963 + mix([-0.4, 0.4], x[0]);
    let height_m = mix(c.height, x[2]);
    match w {
        // outer stalks lean more; rays: 13 is the commonest, 13 to 21 the usual span
        Balsamroot => Stem {
            az,
            lean: mix([0.08, 0.50], x[1]),
            height_m,
            head_m: mix([0.065, 0.099], x[3]),
            parts: [13, 13, 13, 13, 14, 14, 15, 16, 16, 17, 18, 19, 20, 21, 12, 10][(y[0] >> 28) as usize],
        },
        Lupine => {
            let whorls = count([6, 12], y[0]);
            Stem { az, lean: mix([0.08, 0.62], x[1]), height_m, head_m: whorls as f32 * WHORL_STEP_M, parts: whorls * WHORL }
        }
    }
}

/// One leaf: balsamroot's from the root crown, lupine's from a stem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    /// Where the leaf stalk starts, relative to the root (m).
    pub base: [f32; 3],
    pub az: f32,
    /// Angle of stalk and blade above the ground (rad), and the blade's bend over its length.
    pub rise: f32,
    pub droop: f32,
    pub stalk_m: f32,
    /// Blade, or middle leaflet.
    pub len_m: f32,
    pub width_m: f32,
    /// 1, or a lupine's leaflets.
    pub leaflets: u32,
}

pub fn leaf(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Leaf {
    let c = &table(w)[class(addr, seed)];
    let (x, y) = (h(addr, seed, 0x6c66, k), h(addr, seed, 0x6c67, k));
    let len_m = mix(c.leaf, x[0]);
    match w {
        // inner leaves stand up, outer ones spread: a mound
        Balsamroot => Leaf {
            base: [0.0; 3],
            az: k as f32 * 2.399_963 + mix([-0.3, 0.3], x[1]),
            rise: mix([0.55, 1.25], x[2]),
            droop: mix([0.3, 1.0], x[3]),
            stalk_m: len_m * mix([0.45, 0.85], y[0]),
            len_m,
            width_m: (len_m * mix([0.42, 0.50], y[1])).min(0.15),
            leaflets: 1,
        },
        Lupine => {
            let stems = herb_stems(addr, seed);
            let (s, i) = (k % stems, k / stems);
            let st = stem(w, addr, seed, s);
            let per = count(c.leaves, h(addr, seed, 0x6865, 0)[1]);
            // the leafy part ends below the spike; lower stalks are longer
            let v = (i as f32 + 0.5) / per as f32;
            let z = 0.03 + (st.height_m - st.head_m - 0.04) * v;
            let r = z * st.lean.tan();
            Leaf {
                base: [r * st.az.cos(), r * st.az.sin(), z],
                az: st.az + i as f32 * 2.399_963 + mix([-0.4, 0.4], x[1]),
                rise: mix([0.35, 0.95], x[2]),
                droop: mix([0.2, 0.6], x[3]),
                stalk_m: 0.075 - 0.050 * v + mix([-0.008, 0.005], y[0]),
                len_m,
                width_m: mix([0.0075, 0.0100], y[1]),
                leaflets: leaflets(addr, seed, k),
            }
        }
    }
}
fn herb_stems(addr: [u32; 3], seed: u32) -> u32 {
    count(LUAR3_CLASS[class(addr, seed)].stems, h(addr, seed, 0x6865, 0)[0])
}

/// Leaflets of a lupine leaf: 6 to 9, mostly 7 and 8.
pub fn leaflets(addr: [u32; 3], seed: u32, k: u32) -> u32 {
    [6, 6, 6, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 9, 9][(h(addr, seed, 0x6c74, k)[0] >> 28) as usize]
}

fn reach(l: &Leaf) -> f32 {
    let b = (l.base[0].powi(2) + l.base[1].powi(2)).sqrt();
    b + l.stalk_m * l.rise.cos() + l.len_m * (l.rise - 0.5 * l.droop).cos()
}

/// Half width of balsamroot's blade over its largest, base 0 to tip 1 (same as mesh.rs); the
/// two basal lobes point back by [`LOBE`] blade lengths.
pub fn arrow(v: f32) -> f32 {
    (v * 14.0 + 0.10).min(1.0) * (1.0 - v.powf(1.7)).max(0.0).powf(0.85)
}
pub const LOBE: f32 = 0.17;

/// Half width of a lupine leaflet: widest beyond the middle, short point.
pub fn leaflet(v: f32) -> f32 {
    (0.30 + 1.15 * v).min(1.0) * (1.0 - ((v - 0.62) / 0.38).max(0.0).powi(2))
}

/// What a spike shows at height `q` (0 lowest whorl, 1 tip) when a share `opened` of its
/// whorls has opened: it flowers from the bottom up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bloom {
    /// Withered or pod: green-brown, half the flower's size.
    Past,
    Open,
    /// Closed, upright, darker and smaller toward the tip.
    Bud,
}
pub fn spike(q: f32, opened: f32) -> Bloom {
    if q > opened {
        Bloom::Bud
    } else if q < opened - OPEN_SHARE {
        Bloom::Past
    } else {
        Bloom::Open
    }
}
/// Share of a spike in open flower at once.
pub const OPEN_SHARE: f32 = 0.62;

/// Dew on a lupine leaf: one drop (radius, m) where the leaflets meet and a smaller one at
/// the tip of leaflet `tip`. Silky hairs keep both round. Draw only when the leaf is wet.
pub fn dew(addr: [u32; 3], seed: u32, k: u32) -> ([f32; 2], u32) {
    let x = h(addr, seed, 0x6465, k);
    ([mix([0.0014, 0.0026], x[0]), mix([0.0004, 0.0009], x[1])], count([0, leaflets(addr, seed, k) - 1], x[2]))
}

// ------------------------------------------------------------------ the year

/// Leaves on day `d` (day of year brought down to 1,500 m, as in `species::bloom`): size as a
/// share of full size, and the withered share, which stands brown until it crumbles.
pub fn leaves_on(w: Which, d: f32) -> [f32; 2] {
    let e = if w == Balsamroot { BASA3_EXTRA.leafy } else { LUAR3_EXTRA.leafy };
    let s = |a: f32, b: f32| {
        let t = ((d - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let turn = if w == Balsamroot { 11.0 } else { 25.0 };
    [s(e[0], e[1]) * (1.0 - s(e[3] - 30.0, e[3])), s(e[2] - turn, e[2] + turn)]
}

/// Leaf colour at a withered share.
pub fn leaf_colour(w: Which, dry: f32) -> [f32; 3] {
    let g = if w == Balsamroot { BASA3_LEAF } else { LUAR3_LEAF };
    std::array::from_fn(|c| g[c] + (DRY_LEAF[c] - g[c]) * dry)
}

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above in full bloom: leaves, flowers (m^2).
/// Measured on the forms themselves (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 2]; 2] = [[0.134, 0.0252], [0.0658, 0.0122]];

/// Share of the ground hidden by plants standing at random at `plants_per_m2`.
pub fn cover(w: Which, plants_per_m2: f32) -> f32 {
    let a = HIDES_M2[w as usize];
    1.0 - (-plants_per_m2 * (a[0] + a[1])).exp()
}

/// Mean one-leaf and one-petal reflectance of a plant in full bloom, from straight above,
/// weighted by visible area. No shadows in it.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    let (a, s) = (HIDES_M2[w as usize], if w == Balsamroot { &BASA3 } else { &LUAR3 });
    std::array::from_fn(|c| (a[0] * s.rgbt[LEAF as usize][c] + a[1] * s.rgbt[PETAL as usize][c]) / (a[0] + a[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 3000;
    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }

    /// Ground hidden by one plant's leaves and flowers, by marking 4 mm squares.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 2] {
        const G: i32 = 360;
        let cell = 0.004f32;
        let mut g = vec![0u8; (G * G) as usize];
        let mut put = |x: f32, y: f32, v: u8| {
            let (i, j) = ((x / cell).floor() as i32 + G / 2, (y / cell).floor() as i32 + G / 2);
            assert!(i >= 0 && j >= 0 && i < G && j < G, "plant wider than the grid");
            let c = &mut g[(j * G + i) as usize];
            *c = (*c).max(v);
        };
        let p = herb(w, a, 1);
        for k in 0..p.leaves {
            let l = leaf(w, a, 1, k);
            let (c, s) = (l.az.cos(), l.az.sin());
            let r0 = l.stalk_m * l.rise.cos();
            let hub = [l.base[0] + c * r0, l.base[1] + s * r0];
            for m in 0..l.leaflets {
                // leaflets fan round a hub that faces up, a third of a radian above level
                let (dc, ds, rise, back) = if w == Balsamroot {
                    (c, s, l.rise, LOBE)
                } else {
                    let t = l.az + m as f32 / l.leaflets as f32 * std::f32::consts::TAU;
                    (t.cos(), t.sin(), 0.35, 0.0)
                };
                let nv = (l.len_m / 0.002).ceil() as i32;
                let nu = (l.width_m / 0.004).ceil() as i32 + 1;
                let mut along = 0.0;
                for i in 0..nv {
                    let v = (i as f32 + 0.5) / nv as f32;
                    along += l.len_m / nv as f32 * (rise - l.droop * v).cos();
                    let hw = 0.5 * l.width_m * if w == Balsamroot { arrow(v) } else { leaflet(v) };
                    for j in -nu..=nu {
                        let u = j as f32 / nu as f32;
                        let t = along - back * l.len_m * u * u * (1.0 - v).powi(3);
                        put(hub[0] + dc * t - ds * u * hw, hub[1] + ds * t + dc * u * hw, 1);
                    }
                }
            }
        }
        for k in 0..p.stems {
            let s = stem(w, a, 1, k);
            let r = s.height_m * s.lean.tan();
            let (cx, cy) = (r * s.az.cos(), r * s.az.sin());
            // a head tilted 40 degrees to the light; a spike seen along its lean
            let (len, wid, tilt) = match w {
                Balsamroot => (s.head_m, s.head_m, 40f32.to_radians().cos()),
                Lupine => (s.head_m * s.lean.sin() + 0.026, 0.026, 1.0),
            };
            let n = 40;
            for i in 0..n {
                for j in 0..n {
                    let (u, v) = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0, (j as f32 + 0.5) / n as f32 * 2.0 - 1.0);
                    if u * u + v * v < 0.92 {
                        let (x, y) = (u * 0.5 * len * tilt, v * 0.5 * wid);
                        let (c, s) = (s.az.cos(), s.az.sin());
                        put(cx + c * x - s * y, cy + s * x + c * y, 2);
                    }
                }
            }
        }
        let n = |v: u8| g.iter().filter(|&&c| c == v).count() as f32 * cell * cell;
        [n(1), n(2)]
    }

    #[test]
    fn far_means_match_the_plants() {
        for w in [Balsamroot, Lupine] {
            let m = 1500;
            let mut a = [0.0f32; 2];
            for q in 0..m {
                let x = hidden(w, at(q + 9000));
                a = [a[0] + x[0] / m as f32, a[1] + x[1] / m as f32];
            }
            println!("{w:?} hides {a:?}");
            let want = HIDES_M2[w as usize];
            assert!(((a[0] + a[1]) / (want[0] + want[1]) - 1.0).abs() < 0.03, "{w:?} area {a:?} {want:?}");
            let s = if w == Balsamroot { &BASA3 } else { &LUAR3 };
            for c in 0..3 {
                let near = (a[0] * s.rgbt[0][c] + a[1] * s.rgbt[1][c]) / (a[0] + a[1]);
                assert!((near / mean_reflectance(w)[c] - 1.0).abs() < 0.03, "{w:?} colour {c}");
            }
        }
    }

    #[test]
    fn plants_stay_inside_the_table() {
        for (w, s, e) in [(Balsamroot, &BASA3, &BASA3_EXTRA), (Lupine, &LUAR3, &LUAR3_EXTRA)] {
            let (mut stems, mut leaves, mut top, mut crown, mut len, mut wid, mut head, mut parts, mut nl, mut ns) = (0, 0, 0f32, 0f32, 0f32, 0f32, 0f32, 0, 0, 0);
            let mut flowering = 0;
            for q in 0..N {
                let p = herb(w, at(q), 1);
                stems += p.stems;
                leaves += p.leaves;
                crown += p.crown_r_m / N as f32;
                for k in 0..p.stems {
                    let t = stem(w, at(q), 1, k);
                    assert!((e.height_range_m[0]..=e.height_range_m[1]).contains(&t.height_m), "{t:?}");
                    match w {
                        Balsamroot => assert!((0.063..=0.100).contains(&t.head_m) && (8..=25).contains(&t.parts), "{t:?}"),
                        Lupine => {
                            assert!((0.05..=0.24).contains(&t.head_m) && t.head_m < 0.75 * t.height_m, "{t:?}");
                            let per_cm = t.parts as f32 / (t.head_m * 100.0);
                            assert!((3.2..=3.4).contains(&per_cm), "{per_cm} flowers per cm");
                        }
                    }
                    top += t.height_m;
                    head += t.head_m;
                    parts += t.parts;
                    ns += 1;
                }
                flowering += u32::from(p.stems > 0);
                for k in 0..p.leaves {
                    let l = leaf(w, at(q), 1, k);
                    assert!((e.leaf_range_m[0]..=e.leaf_range_m[1]).contains(&l.len_m), "{l:?}");
                    match w {
                        Balsamroot => assert!((0.015..=0.15).contains(&l.width_m), "{l:?}"),
                        Lupine => assert!((0.006..=0.010).contains(&l.width_m) && (0.015..=0.08).contains(&l.stalk_m) && (6..=9).contains(&l.leaflets), "{l:?}"),
                    }
                    len += l.len_m;
                    wid += l.width_m;
                    nl += 1;
                }
            }
            let near = |what: &str, have: f32, want: f32, tol: f32| {
                println!("{} {what}: {have:.4} (entry {want:.4})", s.code);
                assert!((have / want - 1.0).abs() < tol, "{} {what}: {have} against {want}", s.code);
            };
            let n = N as f32;
            near("stems", stems as f32 / n, s.stems as f32, 0.12);
            near("leaves", leaves as f32 / n, s.leaves as f32, 0.12);
            near("height", top / ns as f32, s.stem_m, 0.15);
            near("leaf length", len / nl as f32, s.leaf_m[0], 0.12);
            near("leaf width", wid / nl as f32, s.leaf_m[1], 0.12);
            near("head", head / ns as f32, s.head_m, 0.05);
            near("parts", parts as f32 / ns as f32, s.parts as f32, 0.05);
            near("crown radius", crown, e.crown_r_m, 0.08);
            println!("{} plants in flower {:.2}", s.code, flowering as f32 / n);
            for &(name, d, c) in e.stands {
                assert!((cover(w, d) - c).abs() < 0.015, "{} {name}: cover {} against {c}", s.code, cover(w, d));
            }
        }
        // cover measured in intact grassland and steppe: 6.8 to 15.4 percent
        let c = cover(Balsamroot, BASA3.density * BASA3.drift_share * BASA3.habitat[0]);
        assert!((0.068..=0.154).contains(&c), "{c}");
    }

    #[test]
    fn one_address_one_plant() {
        let mut differ = 0;
        for q in 0..N {
            for w in [Balsamroot, Lupine] {
                assert_eq!(herb(w, at(q), 1), herb(w, at(q), 1));
                assert_eq!(leaf(w, at(q), 1, 3), leaf(w, at(q), 1, 3));
            }
            differ += u32::from(herb(Lupine, at(q), 1) != herb(Lupine, at(q), 2));
        }
        assert!(differ > N * 9 / 10);
        let share = |c: usize| (0..N).filter(|&q| class(at(q), 1) == c).count() as f32 / N as f32 * 100.0;
        for (c, &want) in CLASS_PERCENT.iter().enumerate() {
            assert!((share(c) - want as f32).abs() < 3.0, "class {c}: {}", share(c));
        }
    }

    /// Flowering records on the Wasatch front, brought to 1,500 m at 3.3 days per 100 m.
    #[test]
    fn bloom_sits_on_the_records() {
        for (s, median, span) in [(&BASA3, 116.5, [77.1, 147.6]), (&LUAR3, 161.4, [127.1, 202.1])] {
            let b = s.bloom;
            let mid = 0.25 * (b[0] + b[1] + b[2] + b[3]);
            assert!((mid - median).abs() < 4.0, "{}: {mid} against {median}", s.code);
            assert!(b[0] >= span[0] && b[3] <= span[1] + 1.0, "{} {b:?}", s.code);
        }
    }

    #[test]
    fn leaves_come_before_the_flowers_and_wither_after_them() {
        let b = |d| leaves_on(Balsamroot, d);
        assert!(b(60.)[0] == 0.0 && b(88.)[0] > 0.4 && b(104.)[0] == 1.0);
        assert!(b(134.)[1] == 0.0 && b(148.)[1] < 0.01, "green through bloom");
        assert!(b(172.)[1] == 1.0 && b(172.)[0] == 1.0, "brown and standing");
        assert!(b(231.)[0] == 0.0);
        assert!(leaves_on(Lupine, 174.)[1] == 0.0);
        assert_eq!(leaf_colour(Balsamroot, 1.0), DRY_LEAF);
    }

    #[test]
    fn spikes_open_from_the_bottom_and_dew_stays_a_drop() {
        assert_eq!([spike(0.0, 0.8), spike(0.5, 0.8), spike(0.9, 0.8)], [Bloom::Past, Bloom::Open, Bloom::Bud]);
        for q in 0..N {
            let (r, tip) = dew(at(q), 1, q % 9);
            // below the capillary length of water, 2.7 mm, a drop stays round
            assert!(r[0] < 0.0027 && r[1] < r[0] && tip < leaflets(at(q), 1, q % 9));
        }
    }
}
