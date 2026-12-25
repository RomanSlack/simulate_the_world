#[path = "../formation.rs"] mod formation;
use formation::*;
// Keetley Volcanics (Park City to Heber) and the volcanic rocks of the Traverse Mountains: the loose
// boulders on their soil, the straight lines across their hills, the stack of lava flows, and the
// rows of the rocks. Sources and the status of every number: docs/research/rocks/volcanic.md.
//
// Frame: east, north, up from the rock anchor (40.6566, -111.7712), integers of 2^-8 m. What exists,
// how many, of which kind and which entry of a table come from integer hashes; floats only place and
// shape what the hash chose.

const UNIT: f32 = 1.0 / 256.0;

const fn units(m: i32) -> i32 {
    m * 256
}

/// The materials' hash (`stw_procgen_core::noise::pcg3d`).
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let mix = |v: &mut [u32; 3]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    };
    mix(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    mix(&mut v);
    v
}

fn hash(a: i32, b: i32, salt: u32, seed: u32) -> [u32; 3] {
    pcg3d([a as u32 ^ seed, b as u32 ^ seed.rotate_left(11), salt])
}

/// [0, 1).
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Sixteen equal shares of a distribution, lowest first.
type Table = [f32; 16];

fn pick(t: &Table, h: u32) -> f32 {
    t[(h >> 28) as usize]
}

fn mean(t: &Table) -> f32 {
    t.iter().sum::<f32>() / 16.0
}

// ---------------------------------------------------------------------------- boulders

/// What the ground is made of. The maps give the boulders to the breccia and deny them to the tuff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Mudflow breccia of Silver Creek and Coyote Canyon.
    Breccia,
    /// White basal tuff: no boulders.
    Tuff,
    Lava,
    /// Block and ash-flow tuff of the Traverse Mountains: smaller blocks.
    Traverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Light to medium grey andesite and dacite porphyry.
    Grey,
    /// Greyish red.
    Red,
    /// Dark grey.
    Dark,
}

/// Cell of the boulder field: 8 m.
const CELL: i32 = units(8);
/// Boulders per cell, one entry per sixteenth of the cells: they lie in groups. Estimated.
const COUNT: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 5, 9];
/// Long axis (m). The upper end is measured (1.5 to 3 m), the rest estimated.
const SIZE: Table = [0.25, 0.28, 0.31, 0.34, 0.38, 0.42, 0.46, 0.50, 0.56, 0.63, 0.72, 0.84, 1.00, 1.25, 1.70, 2.60];
/// Blocks in the Traverse tuffs reach 2 m, not 3.
const TRAVERSE_SIZE: f32 = 0.7;
/// Middle axis over the long one, least and most.
const RATIO: [f32; 2] = [0.62, 0.88];
/// Kinds in sixteenths: grey, red, dark. Estimated.
const KINDS: [u32; 3] = [10, 4, 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boulder {
    pub id: u32,
    pub kind: Kind,
    /// Middle, east and north (2^-8 m).
    pub at: [i32; 2],
    /// Long, middle and short axis (m).
    pub axes: [f32; 3],
    /// Direction of the long axis (radians from north).
    pub yaw: f32,
    /// Share of the short axis under the ground.
    pub buried: f32,
}

pub fn boulder_count(cell: [i32; 2], ground: Ground, seed: u32) -> u32 {
    match ground {
        Ground::Tuff => 0,
        _ => COUNT[(hash(cell[0], cell[1], 0xb01d_0001, seed)[0] >> 28) as usize] as u32,
    }
}

/// Boulder `k` of a cell.
pub fn boulder(cell: [i32; 2], k: u32, ground: Ground, seed: u32) -> Boulder {
    let a = hash(cell[0], cell[1], 0xb01d_0100 + k, seed);
    let b = pcg3d(a);
    let c = pcg3d(b);
    let kind = c[2] >> 28;
    let long = pick(&SIZE, b[0]) * (0.94 + 0.12 * unit(b[0] << 4)) * if ground == Ground::Traverse { TRAVERSE_SIZE } else { 1.0 };
    let mid = long * (RATIO[0] + (RATIO[1] - RATIO[0]) * unit(b[1]));
    Boulder {
        id: a[2],
        kind: if kind < KINDS[0] { Kind::Grey } else if kind < KINDS[0] + KINDS[1] { Kind::Red } else { Kind::Dark },
        at: [cell[0] * CELL + (a[0] % CELL as u32) as i32, cell[1] * CELL + (a[1] % CELL as u32) as i32],
        axes: [long, mid, mid * (0.65 + 0.25 * unit(b[2]))],
        yaw: std::f32::consts::PI * unit(c[0]),
        buried: 0.25 + 0.35 * unit(c[1]),
    }
}

/// Share of the ground under boulders, seen from above: the far value.
pub fn boulder_cover(ground: Ground) -> f32 {
    let scale = match ground {
        Ground::Tuff => return 0.0,
        Ground::Traverse => TRAVERSE_SIZE,
        _ => 1.0,
    };
    let count = COUNT.iter().map(|c| *c as f32).sum::<f32>() / 16.0;
    // 1.0012 is the mean square of the 6 % jitter
    let square = SIZE.iter().map(|d| d * d).sum::<f32>() / 16.0 * 1.0012 * scale * scale;
    count * square * 0.5 * (RATIO[0] + RATIO[1]) * std::f32::consts::FRAC_PI_4 / 64.0
}

pub const fn boulder_rgb(kind: Kind) -> [f32; 3] {
    match kind {
        // mean of andesite breccia, andesite porphyry and dacite porphyry (ECOSTRESS)
        Kind::Grey => [0.205, 0.204, 0.170],
        // reddish rhyolite
        Kind::Red => [0.166, 0.107, 0.093],
        // mean of two dark andesites
        Kind::Dark => [0.091, 0.087, 0.079],
    }
}

/// Mean colour of the boulders and of the stones in the breccia, by `KINDS`: the far value.
pub const STONES: [f32; 3] = [0.181, 0.165, 0.139];

// -------------------------------------------------------------------------- lineaments

/// Cell of the lineament map: 1024 m.
const MAP: i32 = units(1024);
/// Lines per 1024 m cell of breccia, one entry per cell, drawn by hash: the mapped mean, and grouped as
/// on the map (8 of 19 cells have none, one has 17).
const LINES: [u8; 19] = [17, 14, 11, 9, 7, 6, 4, 3, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0];
/// Mapped lengths (m) and strikes (degrees east of north).
const LENGTH: Table = [78.0, 93.0, 110.0, 126.0, 143.0, 163.0, 178.0, 194.0, 201.0, 235.0, 257.0, 278.0, 318.0, 376.0, 446.0, 780.0];
const STRIKE: Table = [-38.0, -21.0, -11.0, 4.0, 14.0, 18.0, 21.0, 25.0, 28.0, 34.0, 39.0, 45.0, 53.0, 61.0, 67.0, 86.0];
/// Long lines keep closer to the mean direction: deviation from it for the 5 shortest, 7 middle and
/// 4 longest sixteenths, fitted to the mapped resultants.
const MEAN_STRIKE: f32 = 25.0;
const STRAY: [f32; 3] = [1.30, 0.97, 0.78];

/// Width of the stripe of denser brush (m): estimated.
const STRIPE: [f32; 2] = [1.5, 6.0];

/// A straight joint line across a hill: a shallow, greener stripe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lineament {
    pub id: u32,
    pub centre: [i32; 2],
    /// Direction, east and north.
    pub along: [f32; 2],
    pub len: f32,
    pub width: f32,
}

pub fn lineament_count(cell: [i32; 2], seed: u32) -> u32 {
    LINES[hash(cell[0], cell[1], 0x11ea_0001, seed)[0] as usize % LINES.len()] as u32
}

/// Line `k` of a 1024 m cell.
pub fn lineament(cell: [i32; 2], k: u32, seed: u32) -> Lineament {
    let a = hash(cell[0], cell[1], 0x11ea_0100 + k, seed);
    let b = pcg3d(a);
    let stray = STRAY[match b[1] >> 28 { 0..=4 => 0, 5..=11 => 1, _ => 2 }];
    let s = (MEAN_STRIKE + stray * (pick(&STRIKE, b[0]) + 4.0 * unit(b[0] << 4) - 2.0 - MEAN_STRIKE)).to_radians();
    Lineament {
        id: a[2],
        centre: [cell[0] * MAP + (a[0] >> 14) as i32, cell[1] * MAP + (a[1] >> 14) as i32],
        along: [s.sin(), s.cos()],
        len: pick(&LENGTH, b[1]) * (0.94 + 0.12 * unit(b[1] << 4)),
        width: STRIPE[0] + (STRIPE[1] - STRIPE[0]) * unit(b[2]),
    }
}

impl Lineament {
    /// Share of a footprint `fp` metres wide that lies on the stripe.
    pub fn cover(&self, p: [i32; 2], fp: f32) -> f32 {
        let [e, n] = [0, 1].map(|k| p[k].wrapping_sub(self.centre[k]) as f32 * UNIT);
        let (s, r) = (e * self.along[0] + n * self.along[1], e * self.along[1] - n * self.along[0]);
        if s.abs() > 0.5 * self.len {
            return 0.0;
        }
        ((r + 0.5 * fp).min(0.5 * self.width) - (r - 0.5 * fp).max(-0.5 * self.width)).clamp(0.0, fp) / fp
    }
}

/// Share of breccia ground under the stripes: the far value.
pub fn lineament_cover() -> f32 {
    let count = LINES.iter().map(|c| *c as f32).sum::<f32>() / LINES.len() as f32;
    count * mean(&LENGTH) * 0.5 * (STRIPE[0] + STRIPE[1]) / (1024.0 * 1024.0)
}

// -------------------------------------------------------------------------- lava flows

/// Flows of Neel Hollow are 10 to 13 m thick.
const FLOW: i32 = 2944;
const FLOW_EDGE: i32 = 192;
/// Vesicular scoria pinches out after 300 to 400 m.
const SCORIA_RUN: i32 = units(350);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// Bottom and top (2^-8 m).
    pub from: i32,
    pub to: i32,
    pub id: u32,
    /// Bubbly top of the flow, weaker than the rest.
    pub scoria: bool,
}

/// Flow at height `h` across the stack, `s` along it (2^-8 m).
pub fn flow_at(s: i32, h: i32, seed: u32) -> Flow {
    let edge = |k: i32| k * FLOW + (hash(k, 0, 0xf10e, seed)[0] % (2 * FLOW_EDGE as u32 + 1)) as i32 - FLOW_EDGE;
    let mut k = h.div_euclid(FLOW);
    if h < edge(k) {
        k -= 1;
    } else if h >= edge(k + 1) {
        k += 1;
    }
    let (from, to) = (edge(k), edge(k + 1));
    let row = hash(k, 1, 0xf10e, seed);
    let run = hash(k, s.wrapping_add((row[0] % SCORIA_RUN as u32) as i32).div_euclid(SCORIA_RUN), 0x5c0e, seed);
    // half of the runs have 1 to 2 m of it: estimated
    Flow { from, to, id: row[2], scoria: run[0] & 1 == 0 && h >= to - 256 - (run[1] % 257) as i32 }
}

// -------------------------------------------------------------------------------- rows

const fn set(lo: f32, mid: f32, hi: f32, dip_az: f32, dip: f32) -> Option<JointSet> {
    Some(JointSet { spacing: range(lo, mid, hi), dip_az, dip, open: range(0.0, 0.002, 0.015) })
}

/// Mudflow breccia: stones of andesite in a light grey sandy matrix. `fresh`, `weathered` and
/// `stained` are the matrix.
pub const KEETLEY_BRECCIA: Formation = Formation {
    name: "keetley-breccia",
    class: 6,
    beds: None,
    bed_dip: None,
    // square to the mapped lineaments
    joints: [set(3.0, 8.0, 25.0, 115.0, 85.0), None],
    block: range(0.28, 0.50, 1.7),
    block_ratio: [0.75, 0.58],
    block_round: 0.45,
    fresh: [0.260, 0.245, 0.205],
    weathered: [0.245, 0.215, 0.165],
    stained: [0.230, 0.150, 0.090],
    share: Shares { fresh: 0.05, stained: 0.08, varnish: 0.0, lichen_dark: 0.08, lichen_green: 0.03 },
    clasts: Some(Clasts { cover: 0.35, size: range(0.02, 0.15, 1.5), round: 0.45, rgb: STONES }),
    rough: range(0.010, 0.030, 0.080),
};

/// White to yellowish grey fine tuff and tuffaceous mudstone; makes slopes, not faces.
pub const KEETLEY_TUFF: Formation = Formation {
    name: "keetley-tuff",
    joints: [None, None],
    block: range(0.03, 0.08, 0.25),
    block_ratio: [0.7, 0.45],
    block_round: 0.3,
    fresh: [0.500, 0.480, 0.420],
    weathered: [0.420, 0.385, 0.300],
    stained: [0.360, 0.270, 0.160],
    share: Shares { fresh: 0.10, stained: 0.08, varnish: 0.0, lichen_dark: 0.0, lichen_green: 0.0 },
    clasts: None,
    rough: range(0.003, 0.008, 0.020),
    ..KEETLEY_BRECCIA
};

/// Porphyry lava, medium grey to greyish red, in upright columns.
pub const KEETLEY_LAVA: Formation = Formation {
    name: "keetley-lava",
    beds: Some(range(10.3, 11.5, 12.7)),
    // mean plane of 33 mapped bedding dips; single ones are tilted 6 to 39 degrees
    bed_dip: Some((3.0, 68.0)),
    joints: [set(0.3, 0.6, 1.2, 115.0, 90.0), set(0.3, 0.6, 1.2, 55.0, 90.0)],
    block: range(0.25, 0.6, 1.5),
    block_ratio: [0.75, 0.55],
    block_round: 0.2,
    fresh: [0.205, 0.204, 0.170],
    weathered: [0.185, 0.162, 0.128],
    stained: [0.166, 0.107, 0.093],
    share: Shares { fresh: 0.04, stained: 0.20, varnish: 0.02, lichen_dark: 0.12, lichen_green: 0.04 },
    clasts: None,
    rough: range(0.003, 0.008, 0.020),
    ..KEETLEY_BRECCIA
};

/// Grey, brownish and pinkish grey block and ash-flow tuff.
pub const TRAVERSE_TUFF: Formation = Formation {
    name: "traverse-tuff",
    joints: [None, None],
    block: range(0.20, 0.35, 1.2),
    fresh: [0.290, 0.255, 0.215],
    weathered: [0.260, 0.215, 0.165],
    stained: [0.250, 0.165, 0.100],
    clasts: Some(Clasts { cover: 0.25, size: range(0.02, 0.12, 1.0), round: 0.45, rgb: STONES }),
    ..KEETLEY_BRECCIA
};

pub const FORMATIONS: [Formation; 4] = [KEETLEY_BRECCIA, KEETLEY_TUFF, KEETLEY_LAVA, TRAVERSE_TUFF];

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: u32 = 1000;

    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a - b).abs() <= rel * b.abs(), "{what}: {a} against {b}");
    }

    fn quantile(mut v: Vec<f32>, q: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * q) as usize]
    }

    /// Every boulder of 16 x 16 cells for each seed.
    fn field(ground: Ground) -> Vec<Boulder> {
        let mut out = Vec::new();
        for seed in 0..SEEDS {
            for c in 0..256 {
                let cell = [c % 16 - 8, c / 16 - 8];
                out.extend((0..boulder_count(cell, ground, seed)).map(|k| boulder(cell, k, ground, seed)));
            }
        }
        out
    }

    fn lines() -> Vec<Lineament> {
        let mut out = Vec::new();
        for seed in 0..SEEDS {
            for c in 0..36 {
                let cell = [c % 6 - 3, c / 6 - 3];
                out.extend((0..lineament_count(cell, seed)).map(|k| lineament(cell, k, seed)));
            }
        }
        out
    }

    #[test]
    fn rows_are_sound() {
        for f in FORMATIONS {
            f.check().unwrap();
            assert_eq!(f.class, 6);
        }
        // order of brightness in the maps' words: white tuff, light grey breccia, medium grey lava
        let y = |f: &Formation| f.mean_rgb()[1];
        assert!(y(&KEETLEY_TUFF) > 1.4 * y(&KEETLEY_BRECCIA) && y(&KEETLEY_BRECCIA) > 1.1 * y(&KEETLEY_LAVA));
        assert!(KEETLEY_TUFF.fresh.iter().all(|x| *x > 0.4), "white to light grey");
        // pinkish and brownish grey: redder than the grey breccia matrix
        assert!(TRAVERSE_TUFF.fresh[0] / TRAVERSE_TUFF.fresh[1] > KEETLEY_BRECCIA.fresh[0] / KEETLEY_BRECCIA.fresh[1] + 0.03);
        // matrix supported
        for f in [KEETLEY_BRECCIA, TRAVERSE_TUFF] {
            assert!((0.05..0.5).contains(&f.clasts.unwrap().cover));
        }
        // measured spectra: the fresh lava is the grey boulder
        assert_eq!(KEETLEY_LAVA.fresh, boulder_rgb(Kind::Grey));
        let eco = [[0.217, 0.230, 0.189], [0.223, 0.201, 0.154], [0.175, 0.180, 0.166]];
        for k in 0..3 {
            near(boulder_rgb(Kind::Grey)[k], eco.iter().map(|e| e[k]).sum::<f32>() / 3.0, 0.005, "grey boulder");
        }
    }

    #[test]
    fn boulders_are_as_large_as_the_maps_say() {
        // 5 to 10 feet are "common" large clasts in Keetley, 6 feet and more in the Traverse Mountains
        for (ground, top) in [(Ground::Breccia, [1.52, 3.05]), (Ground::Lava, [1.52, 3.05]), (Ground::Traverse, [1.0, 2.0])] {
            let b = field(ground);
            let long: Vec<f32> = b.iter().map(|b| b.axes[0]).collect();
            let big = long.iter().filter(|d| **d >= top[0]).count() as f32 / long.len() as f32;
            assert!((0.08..0.16).contains(&big), "{ground:?}: {big} of them large");
            let (p50, p95, max) = (quantile(long.clone(), 0.5), quantile(long.clone(), 0.95), quantile(long, 1.0));
            println!("{ground:?}: {} boulders, median {p50:.2}, p95 {p95:.2}, max {max:.2} m", b.len());
            assert!(max <= top[1] && max > 0.85 * top[1], "{ground:?} largest {max}");
            assert!((top[0]..=top[1]).contains(&p95), "{ground:?} p95 {p95}");
            for b in &b {
                assert!(b.axes[2] < b.axes[1] && b.axes[1] < b.axes[0] && b.axes[2] > 0.35 * b.axes[0] && b.axes[0] >= 0.15, "{b:?}");
                assert!((0.2..=0.65).contains(&b.buried));
            }
        }
        assert!(field(Ground::Tuff).is_empty(), "the tuff has no boulders");
    }

    #[test]
    fn far_boulders_are_near_boulders() {
        for ground in [Ground::Breccia, Ground::Traverse] {
            let b = field(ground);
            let ground_area = SEEDS as f32 * 256.0 * 64.0;
            let area: f64 = b.iter().map(|b| (b.axes[0] * b.axes[1] * std::f32::consts::FRAC_PI_4) as f64).sum();
            println!("{ground:?}: cover {:.5}, far {:.5}", area as f32 / ground_area, boulder_cover(ground));
            near(area as f32 / ground_area, boulder_cover(ground), 0.03, "cover");
            assert!((0.004..0.03).contains(&boulder_cover(ground)), "a lag, not a block field");
            for k in 0..3 {
                let c: f64 = b.iter().map(|b| boulder_rgb(b.kind)[k] as f64).sum::<f64>() / b.len() as f64;
                near(c as f32, STONES[k], 0.03, "colour of the stones");
            }
        }
        assert_eq!(KEETLEY_BRECCIA.clasts.unwrap().rgb, STONES);
    }

    #[test]
    fn boulders_lie_in_their_cell_and_repeat() {
        for seed in 0..SEEDS {
            let cell = [seed as i32 % 37 - 18, seed as i32 % 23 - 11];
            let b = boulder(cell, 3, Ground::Breccia, seed);
            assert_eq!(b, boulder(cell, 3, Ground::Breccia, seed));
            assert_ne!(b, boulder(cell, 3, Ground::Breccia, seed + 1));
            assert_eq!([b.at[0].div_euclid(CELL), b.at[1].div_euclid(CELL)], cell);
            let l = lineament(cell, 1, seed);
            assert_eq!(l, lineament(cell, 1, seed));
            assert_eq!([l.centre[0].div_euclid(MAP), l.centre[1].div_euclid(MAP)], cell);
        }
    }

    #[test]
    fn lineaments_match_the_map() {
        let l = lines();
        let km2 = SEEDS as f32 * 36.0 * 1.048576;
        near(l.len() as f32 / km2, 171.0 / 44.88, 0.03, "lines per km2");
        // grouped as on the map: 8 of 19 cells empty, 17 in the fullest
        let n: Vec<u32> = (0..19_000).map(|i| lineament_count([i % 100, i / 100], 3)).collect();
        near(n.iter().filter(|n| **n == 0).count() as f32 / 19_000.0, 8.0 / 19.0, 0.04, "empty cells");
        assert_eq!(n.iter().max(), Some(&17));
        let len: Vec<f32> = l.iter().map(|l| l.len).collect();
        near(len.iter().sum::<f32>() / 1000.0 / km2, 41.05 / 44.88, 0.05, "km per km2");
        near(len.iter().sum::<f32>() / len.len() as f32, 57645.0 / 231.0, 0.02, "mean length");
        for (q, want) in [(0.1, 96.0), (0.5, 197.0), (0.9, 435.0)] {
            near(quantile(len.clone(), q), want, 0.08, "length");
        }
        assert!(quantile(len.clone(), 1.0) < 1304.0);
        let (mut c, mut s, mut w, mut band) = (0.0f64, 0.0f64, 0.0f64, 0u32);
        for l in &l {
            let a = (l.along[0] as f64).atan2(l.along[1] as f64);
            band += (15.0..60.0).contains(&a.to_degrees()) as u32;
            (c, s, w) = (c + l.len as f64 * (2.0 * a).cos(), s + l.len as f64 * (2.0 * a).sin(), w + l.len as f64);
        }
        let (dir, r) = ((s.atan2(c) / 2.0).to_degrees(), c.hypot(s) / w);
        println!("{} lines, strike {dir:.1}, resultant {r:.2}", l.len());
        assert!((dir - 25.2).abs() < 4.0 && (r - 0.60).abs() < 0.08, "strike {dir}, resultant {r}");
        // resultant and direction of short, middle and long lines on the map
        for (from, to, want, dir) in [(0.0, 150.0, 0.386, 34.0), (150.0, 300.0, 0.547, 25.2), (300.0, 9999.0, 0.663, 24.8)] {
            let (mut c, mut s, mut n) = (0.0f64, 0.0f64, 0.0f64);
            for l in l.iter().filter(|l| (from..to).contains(&l.len)) {
                let a = 2.0 * (l.along[0] as f64).atan2(l.along[1] as f64);
                (c, s, n) = (c + a.cos(), s + a.sin(), n + 1.0);
            }
            let (r, d) = (c.hypot(s) / n, (s.atan2(c) / 2.0).to_degrees());
            println!("{from} m and longer: strike {d:.1}, resultant {r:.3}");
            assert!((r - want).abs() < 0.06 && (d - dir).abs() < 7.0, "lines from {from} m: {d}, {r}");
        }
        near(band as f32 / l.len() as f32, 127.0 / 231.0, 0.06, "share between N 15 E and N 60 E");
    }

    #[test]
    fn far_stripes_are_near_stripes() {
        let l = lines();
        let area: f64 = l.iter().map(|l| (l.len * l.width) as f64).sum();
        near((area / (SEEDS as f64 * 36.0 * 1024.0 * 1024.0)) as f32, lineament_cover(), 0.03, "cover");
        // the pixel test finds the same area, sharp and over 12 m
        let l = l[17];
        for fp in [0.5f32, 12.0] {
            let (mut sum, step) = (0.0f64, 0.5f32);
            let side = (l.len + 40.0) / step;
            for i in 0..side as i32 {
                for j in 0..(60.0 / step) as i32 {
                    let (s, r) = ((i as f32 + 0.5 - 0.5 * side) * step, (j as f32 + 0.5) * step - 30.0);
                    let (e, n) = (s * l.along[0] + r * l.along[1], s * l.along[1] - r * l.along[0]);
                    sum += l.cover([l.centre[0] + (e / UNIT) as i32, l.centre[1] + (n / UNIT) as i32], fp) as f64;
                }
            }
            near(sum as f32 * step * step, l.len * l.width, 0.03, "area on the stripe");
        }
    }

    #[test]
    fn flows_are_ten_to_thirteen_metres_thick() {
        let (mut t, mut at, mut scoria, mut all) = (Vec::new(), 0, 0u32, 0u32);
        at -= units(3000);
        at = flow_at(0, at, 5).from;
        while at < units(9000) {
            let f = flow_at(0, at, 5);
            assert!(f.from == at && f.to > at && flow_at(0, f.to - 1, 5).from == at, "gap or overlap at {at}: {f:?}");
            t.push((f.to - f.from) as f32 * UNIT);
            for i in 0..32 {
                scoria += flow_at(at * 7, at + (f.to - f.from) * (2 * i + 1) / 64, 5).scoria as u32;
                all += 1;
            }
            at = f.to;
        }
        let (lo, hi) = (quantile(t.clone(), 0.0), quantile(t.clone(), 1.0));
        println!("{} flows, {lo:.2} to {hi:.2} m, scoria {:.3}", t.len(), scoria as f32 / all as f32);
        assert!((10.0..10.4).contains(&lo) && (12.6..=13.0).contains(&hi), "{lo} to {hi}");
        near(scoria as f32 / all as f32, 0.5 * 1.5 / 11.5, 0.15, "scoria share");
        // one scoria bed reaches 350 m
        let (mut runs, mut last) = (0, None);
        for m in 0..35_000 {
            let s = flow_at(units(m), flow_at(0, 0, 5).to - 1, 5).scoria;
            runs += (last.is_some() && last != Some(s)) as u32;
            last = Some(s);
        }
        assert!((30..=70).contains(&runs), "{runs} changes in 35 km, 50 expected");
    }
}
