use crate::formation::*;

// Little Cottonwood stock (lithology 5, granitic): joint blocks, sheets and crystals.
//
// Numbers and sources: `docs/research/rocks/granite.md`. Three pure functions:
// 1. [`block`]: the joint block a surface point lies on, and how many sheets the rock has shed
//    there. Two joint sets cut the face, sheets lie parallel to the slope; there are no beds.
// 2. [`crystal`]: the mineral at a point, with feldspar megacrysts and mafic inclusions.
// 3. [`stone`]: the three axes of a fallen block cut from the same joints and sheets.
//
// What exists comes from integer hashes of integer addresses, and every joint plane is an
// integer (hard rule 3). Uses `std` only.

pub const FORMATION: Formation = Formation {
    name: "Little Cottonwood stock",
    class: 5,
    beds: None, // sheets instead: `sheet`, `parting`
    bed_dip: None,
    joints: [
        Some(JointSet { spacing: range(1.3, 3.2, 8.0), dip_az: 263.0, dip: 56.0, open: range(0.001, 0.004, 0.25) }),
        Some(JointSet { spacing: range(2.0, 4.8, 12.0), dip_az: 148.0, dip: 77.0, open: range(0.001, 0.003, 0.08) }),
    ],
    block: range(0.5, 1.32, 4.4),
    block_ratio: [0.82, 0.62],
    block_round: 0.35,
    fresh: MEAN,
    weathered: MEAN_WEATHERED,
    stained: [0.300, 0.215, 0.140],
    share: Shares { fresh: 0.05, stained: 0.06, varnish: 0.02, lichen_dark: 0.12, lichen_green: 0.03 },
    clasts: None,
    rough: range(0.002, 0.012, 0.030),
};

pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

/// Index of `r` (0..sum) in a list of weights.
fn pick(weights: &[u32], mut r: u32) -> usize {
    for (k, &w) in weights.iter().enumerate() {
        if r < w {
            return k;
        }
        r -= w;
    }
    weights.len() - 1
}

// ------------------------------------------------------------------ joints

/// Unit vectors are in 2^-14, axes east, north, up.
pub type Dir = [i32; 3];
const ONE: i64 = 1 << 14;

/// Steep joint sets of the stock (plane normals): dip 56 toward 263 (the leaning ribs of the north
/// wall), dip 77 toward 148, dip 66 toward 21.
pub const STEEP: [Dir; 3] = [[-13482, -1655, 9162], [8460, -13538, 3686], [5364, 13973, 6664]];

fn dot(a: Dir, b: Dir) -> i64 {
    (0..3).map(|k| a[k] as i64 * b[k] as i64).sum::<i64>() >> 14
}
fn cross(a: Dir, b: Dir) -> Dir {
    [1, 2, 0].map(|i: usize| ((a[i] as i64 * b[(i + 1) % 3] as i64 - a[(i + 1) % 3] as i64 * b[i] as i64) >> 14) as i32)
}

/// The slope of a structural domain, snapped to 8 azimuths and 3 dips (25, 50, 75 degrees), so
/// that neighbouring cells of one face share their joint planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    pub azimuth: u8,
    pub dip: u8,
}

const AZ: [[i32; 2]; 8] =
    [[0, 16384], [11585, 11585], [16384, 0], [11585, -11585], [0, -16384], [-11585, -11585], [-16384, 0], [-11585, 11585]];
const DIP: [[i32; 2]; 3] = [[6924, 14849], [12551, 10531], [15826, 4240]]; // sine, cosine

impl Face {
    /// From the outward normal of the 100 m slope (any integer scale up to 2^14).
    pub fn of(n: Dir) -> Face {
        let along = |a: [i32; 2]| n[0] as i64 * a[0] as i64 + n[1] as i64 * a[1] as i64;
        let azimuth = (0..8).max_by_key(|&k| (along(AZ[k]), 8 - k)).unwrap_or(0);
        let h2 = (n[0] as i64).pow(2) + (n[1] as i64).pow(2);
        let u2 = (n[2].max(0) as i64).pow(2);
        // class borders at 37.5 and 62.5 degrees: tangent squared 0.589 and 3.690
        let dip = (h2 * 1000 > u2 * 589) as u8 + (h2 * 1000 > u2 * 3690) as u8;
        Face { azimuth: azimuth as u8, dip }
    }
    pub fn normal(self) -> Dir {
        let (a, d) = (AZ[self.azimuth as usize], DIP[self.dip as usize]);
        [(a[0] * (d[0] >> 2)) >> 12, (a[1] * (d[0] >> 2)) >> 12, d[1]]
    }
    /// Straight down the slope.
    pub fn fall(self) -> Dir {
        let (a, d) = (AZ[self.azimuth as usize], DIP[self.dip as usize]);
        [(a[0] * (d[1] >> 2)) >> 12, (a[1] * (d[1] >> 2)) >> 12, -d[0]]
    }
    /// The two joint sets that cut this face: the steep set that meets it most
    /// squarely, and the next one if it is at least 40 degrees off the face and
    /// its trace at least 30 degrees off the first; else cross joints, square to the fall line.
    /// The set that runs more nearly down the slope comes first.
    pub fn sets(self) -> [Dir; 2] {
        let n = self.normal();
        let mut s = STEEP;
        s.sort_by_key(|&a| dot(a, n).abs());
        let (d0, d1) = (dot(s[0], n), dot(s[1], n));
        let triple = dot(n, cross(s[0], s[1])) as i128;
        let one = ONE as i128;
        let apart = 4 * triple * triple * one * one >= (one * one - (d0 * d0) as i128) * (one * one - (d1 * d1) as i128);
        let second = if d1.abs() < 12551 && apart { s[1] } else { self.fall() };
        let across = |a: Dir| dot(a, self.fall()).abs();
        if across(s[0]) <= across(second) { [s[0], second] } else { [second, s[0]] }
    }
}

/// Mean spacing (2^-8 m) of the master joints of the first and second set: 16 m, 24 m.
pub const MASTER: [i64; 2] = [4096, 6144];
/// How many parts a master interval is cut into, and the weight of each: ribs without a joint
/// stand beside closely broken zones.
const PARTS: [i64; 6] = [1, 2, 3, 5, 8, 12];
const PART_WEIGHT: [u32; 6] = [72, 48, 56, 48, 24, 8]; // of 256
/// Depth (m) of the cleft weathered out along a master joint of each set, at cumulative shares (of 1024):
/// solved from how often the 1 m lidar meets clefts on level lines and down the slope of the north
/// wall of Little Cottonwood Canyon.
const CLEFT: [[(f32, f32); 6]; 2] = [
    [(0.0, 0.02), (393.0, 0.3), (596.0, 0.6), (780.0, 1.0), (950.0, 2.0), (1024.0, 4.0)],
    [(0.0, 0.02), (814.0, 0.3), (1006.0, 0.6), (1019.0, 1.0), (1023.0, 2.0), (1024.0, 3.0)],
];

fn cleft(word: u32, set: usize) -> f32 {
    let t = &CLEFT[set];
    let u = (word & 1023) as f32;
    let k = t.iter().skip(1).position(|c| u < c.0).unwrap_or(4);
    let (a, b) = (t[k], t[k + 1]);
    a.1 + (b.1 - a.1) * (u - a.0) / (b.0 - a.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    /// Name of the block; equal for every point on it.
    pub id: u32,
    /// Name of the plate between master joints: one sheet edge can cross many blocks.
    pub plate: u32,
    /// Size across each joint set (2^-8 m).
    pub size: [i32; 2],
    /// Distance to the nearest joint of each set (2^-8 m), measured along its normal.
    pub edge: [i32; 2],
    /// Depth of the cleft along that joint (m). A width of a third of it is an estimate.
    pub cleft: [f32; 2],
    /// Sheets gone from this block.
    pub lost: u8,
    /// Height of the block's face over the smooth ground along the slope normal (2^-8 m); mean 0.
    pub relief: i32,
}

struct Cut {
    index: [u32; 2], // master interval, part
    size: i64,
    edge: i64,
    cleft: f32,
}

/// Cuts the line at `u` by the master joints of a set and then into parts. `key` names the line:
/// a younger joint ends on the older one because the key holds the older block.
fn cut(u: i64, set: usize, key: u32, shift: i64) -> Cut {
    let span = MASTER[set];
    let word = |i: i64| pcg3d([i as u32, key, 0x6a01])[0];
    let at = |i: i64| i * span + shift + (((word(i) >> 16) as i64 * span * 6 / 10) >> 16) - span * 3 / 10;
    let mut i = (u - shift).div_euclid(span);
    if u < at(i) {
        i -= 1;
    } else if u >= at(i + 1) {
        i += 1;
    }
    let (lo, hi) = (at(i), at(i + 1));
    let h = pcg3d([i as u32, key, 0x6a02]);
    let m = PARTS[pick(&PART_WEIGHT, h[0] & 255)];
    let d = hi - lo;
    let split = |k: i64| match k {
        0 => lo,
        k if k == m => hi,
        k => lo + (k * d + (((pcg3d([i as u32, key, 0x6b00 + k as u32])[0] >> 16) as i64 * d * 6 / 10) >> 16) - d * 3 / 10) / m,
    };
    let mut k = ((u - lo) * m / d).clamp(0, m - 1);
    if u < split(k) {
        k -= 1;
    } else if u >= split(k + 1) {
        k += 1;
    }
    let (a, b) = (split(k), split(k + 1));
    let near = if u - a < b - u { (k, i) } else { (k + 1, i + 1) };
    let master = near.0 == 0 || near.0 == m;
    let w = if near.0 == 0 { word(i) } else if near.0 == m { word(i + 1) } else { pcg3d([i as u32, key, 0x6c00 + near.0 as u32])[1] };
    // joints inside a plate are hairlines to shallow grooves
    let cleft = if master { cleft(w, set) } else { 0.01 + 0.14 * ((w & 1023) as f32 / 1024.0).powi(2) };
    Cut { index: [i as u32, k as u32], size: b - a, edge: (u - a).min(b - u), cleft }
}

/// The joint block at `p` (metres from the domain's anchor, 2^-8 m units, east north up) on a
/// slope of the given face. Domains with another `face` or `seed` meet along a cleft.
pub fn block(p: [i32; 3], face: Face, seed: u32) -> Block {
    let s = face.sets();
    let key = pcg3d([seed, face.azimuth as u32, face.dip as u32])[0];
    let a = cut(dot(p, s[0]), 0, key, 0);
    // the second set starts anywhere along the older joint it ends on
    let kb = pcg3d([key, a.index[0], 0x6d])[0];
    let b = cut(dot(p, s[1]), 1, kb, kb as i64 % MASTER[1]);
    let plate = pcg3d([key, a.index[0], b.index[0]])[1];
    let id = pcg3d([plate, a.index[1], b.index[1]])[2];
    let lost = pick(&LOST_WEIGHT, plate >> 24);
    Block {
        id,
        plate,
        size: [a.size as i32, b.size as i32],
        edge: [a.edge as i32, b.edge as i32],
        cleft: [a.cleft, b.cleft],
        lost: lost as u8,
        relief: MEAN_LOSS - parting(plate, lost),
    }
}

// ------------------------------------------------------------------ sheets

/// Depth (2^-8 m) of the partings below the smooth ground: each sheet is 0.30 m plus 0.32 of its
/// depth thick (Crotch Island, Maine: 1 to 25 ft thick over a depth of 75 ft).
pub const PARTING: [i32; 13] = [0, 77, 178, 312, 489, 722, 1030, 1436, 1973, 2681, 3616, 4850, 6478];
/// Plates that have shed 0, 1, 2, ... sheets, of 256.
const LOST_WEIGHT: [u32; 7] = [64, 64, 48, 40, 24, 12, 4];
/// Mean depth shed (2^-8 m).
pub const MEAN_LOSS: i32 = 197;

/// Parting `i` under one plate. Sheets are lenses: a parting lies up to a fifth of the sheet
/// above it higher or lower than its mean.
pub fn parting(plate: u32, i: usize) -> i32 {
    if i == 0 {
        return 0;
    }
    let t = (PARTING[i] - PARTING[i - 1]) as i64;
    PARTING[i] + (((pcg3d([plate, i as u32, 0x5e])[0] >> 16) as i64 * 2 * t / 5) >> 16) as i32 - (t / 5) as i32
}

/// The sheet at `depth` (2^-8 m under the smooth ground) on a cut side of the plate: its number,
/// top and bottom. `None` below the deepest parting (25 m), where the rock is massive.
pub fn sheet(plate: u32, depth: i32) -> Option<(usize, i32, i32)> {
    (1..PARTING.len()).find(|&i| depth < parting(plate, i)).map(|i| (i - 1, parting(plate, i - 1), parting(plate, i)))
}

// ------------------------------------------------------------------ crystals

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mineral {
    Quartz,
    Plagioclase,
    KFeldspar,
    Biotite,
    Hornblende,
    Accessory,
    /// A K-feldspar megacryst.
    Megacryst,
    /// Fine dark rock of a mafic inclusion.
    Inclusion,
}
use Mineral::*;

/// Reflectance (linear Rec.709) of the polished to fresh-broken minerals.
pub fn colour(m: Mineral) -> [f32; 3] {
    match m {
        Quartz => [0.177, 0.177, 0.166],
        Plagioclase => [0.289, 0.280, 0.254],
        KFeldspar | Megacryst => [0.308, 0.275, 0.231],
        Biotite => [0.033, 0.030, 0.028],
        Hornblende => [0.037, 0.042, 0.037],
        Accessory => [0.056, 0.042, 0.028],
        Inclusion => [0.090, 0.088, 0.083],
    }
}

/// Mean colour of fresh rock: the measured `rock_granite`, which the minerals add up to.
pub const MEAN: [f32; 3] = [0.236, 0.225, 0.201];
/// Mean colour of bare weathered faces: a thin buff film. Lichen and streaks come on top.
pub const MEAN_WEATHERED: [f32; 3] = [0.250, 0.225, 0.181];

/// Volume shares: quartz, plagioclase, all K-feldspar, biotite, hornblende, accessories.
pub const SHARE: [f32; 6] = [0.26, 0.41, 0.22, 0.09, 0.01, 0.01];
/// Share of the rock in megacrysts, and in inclusions.
pub const SHARE_MEGACRYST: f32 = 0.0246;
pub const SHARE_INCLUSION: f32 = 0.002;
const GROUND: [Mineral; 6] = [Quartz, Plagioclase, KFeldspar, Biotite, Hornblende, Accessory];
const GROUND_WEIGHT: [u32; 6] = [1092, 1722, 820, 378, 42, 42]; // of 4096, without megacrysts

/// Long axis (mm) and short over long axis (of 256) of the 29 inclusions Szymanski measured at Silver Lake.
const INCLUSION: [(u16, u16); 29] = [
    (121, 123), (84, 137), (72, 124), (124, 180), (126, 169), (61, 155), (97, 137), (98, 112), (134, 97), (102, 123),
    (80, 141), (118, 100), (71, 105), (117, 127), (81, 164), (328, 189), (121, 129), (82, 131), (63, 81), (52, 103),
    (70, 139), (142, 108), (108, 116), (45, 171), (40, 166), (49, 204), (94, 212), (160, 194), (73, 154),
];

/// The 27 lattice cells of 2^w units around `p`: hash of each, and `p` less its jittered centre (units).
fn around(p: [i32; 3], w: u32, salt: u32) -> impl Iterator<Item = ([u32; 3], [f32; 3])> {
    let size = (1i64 << w) as f32;
    (0..27).map(move |k| {
        let c = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
        let cell = [0, 1, 2].map(|a| (p[a] >> w).wrapping_add(c[a]));
        let h = pcg3d([cell[0] as u32 ^ salt, cell[1] as u32, cell[2] as u32]);
        let f = [0, 1, 2].map(|a| (p[a] & ((1 << w) - 1)) as f32 - (c[a] as f32 + (h[a] >> 16) as f32 / 65536.0) * size);
        (h, f)
    })
}

/// A right-handed frame from a hash.
fn frame(h: u32) -> [[f32; 3]; 3] {
    let z = (h & 0xffff) as f32 / 32768.0 - 1.0;
    let (s, c) = ((h >> 16) as f32 / 65536.0 * std::f32::consts::TAU).sin_cos();
    let r = (1.0 - z * z).max(0.0).sqrt();
    let (u, v) = ([r * c, r * s, z], [-s, c, 0.0]);
    [u, v, [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]]
}

fn local(f: [f32; 3], h: u32) -> [f32; 3] {
    frame(h).map(|a| a[0] * f[0] + a[1] * f[1] + a[2] * f[2])
}

/// Units per millimetre of the crystal lattice (2^-12 m, 0.24 mm).
const MM: f32 = 4.096;

/// The mineral at `p` (2^-12 m units), and the hash of its grain: cleavage direction and tone.
pub fn crystal(p: [i32; 3], seed: u32) -> (Mineral, u32) {
    // inclusions: one in every second cell of 0.5 m
    for (h, f) in around(p, 11, seed ^ 0x1c) {
        let g = pcg3d([h[0], h[1], h[2] ^ 0x77]);
        if g[0] & 1 == 0 {
            let (long, flat) = INCLUSION[(g[1] >> 8) as usize % INCLUSION.len()];
            let a = long as f32 * 0.5 * MM;
            let c = a * flat as f32 / 256.0;
            let q = local(f, g[2]);
            if (q[0] / a).powi(2) + (q[1] / c).powi(2) + (q[2] / c).powi(2) < 1.0 {
                return (Inclusion, g[1]);
            }
        }
    }
    // megacrysts: tablets 20 to 60 mm long, half as wide, a third as thick, one in two cells of 62.5 mm
    for (h, f) in around(p, 8, seed ^ 0x2d) {
        let g = pcg3d([h[0], h[1], h[2] ^ 0x77]);
        if g[0] & 1 == 0 {
            let a = (20 + (g[1] >> 8) % 41) as f32 * 0.5 * MM;
            let q = local(f, g[2]);
            if q[0].abs() < a && q[1].abs() < 0.5 * a && q[2].abs() < 0.3 * a {
                return (Megacryst, g[1]);
            }
        }
    }
    // groundmass: grains of about 4 mm
    let (mut best, mut grain) = (f32::MAX, 0);
    for (h, f) in around(p, 4, seed ^ 0x3e) {
        let d = f[0] * f[0] + f[1] * f[1] + f[2] * f[2];
        if d < best {
            (best, grain) = (d, pcg3d([h[0], h[1], h[2] ^ 0x77])[0]);
        }
    }
    (GROUND[pick(&GROUND_WEIGHT, grain & 4095)], grain)
}

/// Colour of fresh rock for a footprint `fp` (m): single grains below 1 mm, the mean from 8 mm on.
pub fn fresh(p: [i32; 3], seed: u32, fp: f32) -> [f32; 3] {
    let t = ((0.008 - fp) / 0.007).clamp(0.0, 1.0);
    if t == 0.0 {
        return MEAN;
    }
    let c = colour(crystal(p, seed).0);
    [0, 1, 2].map(|k| MEAN[k] + (c[k] - MEAN[k]) * t)
}

// ------------------------------------------------------------------ fallen blocks

/// Axes a >= b >= c (m) of a fallen block: joint spacings by the thickness of one or more sheets, broken across
/// the long side until none is over twice the shortest or over 14 m (the largest boulders measured
/// in Yosemite's talus hold 3000 m3). Large and squarish.
pub fn stone(address: [i32; 3], seed: u32) -> [f32; 3] {
    let h = pcg3d(address.map(|x| x as u32 ^ seed));
    let part = |w: u32, k: usize| {
        let m = PARTS[pick(&PART_WEIGHT, w & 255)];
        MASTER[k] as f32 / 256.0 / m as f32 * (0.7 + 0.6 * (w >> 16) as f32 / 65536.0)
    };
    let i = 1 + pick(&LOST_WEIGHT, h[2] & 255);
    // half the blocks are one sheet, a quarter two, ... : the great blocks hold several
    let j = i + (h[0] >> 8 & 255).trailing_zeros().min(5) as usize;
    let plate = h[2] >> 8;
    let mut s = [part(h[0], 0), part(h[1], 1), (parting(plate, j) - parting(plate, i - 1)) as f32 / 256.0];
    s.sort_by(|a, b| b.total_cmp(a));
    while s[0] > 2.0 * s[2] || s[0] > 14.0 {
        s[0] *= 0.5;
        s.sort_by(|a, b| b.total_cmp(a));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread(n: u32, salt: u32, half: i32) -> impl Iterator<Item = [i32; 3]> {
        (0..n).map(move |i| pcg3d([i, salt, 9]).map(|x| (x >> 4) as i32 % (2 * half) - half))
    }
    const WALL: Face = Face { azimuth: 4, dip: 1 }; // faces south at 50 degrees, as the lidar wall

    #[test]
    fn directions_are_unit_and_faces_snap() {
        let len = |d: Dir| (dot(d, d) as f64 / ONE as f64).sqrt();
        for s in STEEP {
            assert!((len(s) - 1.0).abs() < 1e-3);
        }
        for azimuth in 0..8 {
            for dip in 0..3 {
                let f = Face { azimuth, dip };
                assert!((len(f.normal()) - 1.0).abs() < 2e-3 && (len(f.fall()) - 1.0).abs() < 2e-3 && dot(f.normal(), f.fall()).abs() < 20);
                assert_eq!(Face::of(f.normal()), f);
                // both sets really cut the face
                for s in f.sets() {
                    assert!(dot(s, f.normal()).abs() < 12600, "{f:?}");
                }
            }
        }
    }

    /// Clefts deeper than 0.3, 0.6, 1.0, 2.0 m in the lidar: every 29, 46, 86, 305 m on level
    /// lines over the wall, every 47, 99, 263, 2060 m down the slope. Two sets cannot give the last
    /// two: the leaning set alone crosses the fall line more often. The test holds the other six.
    #[test]
    fn clefts_come_as_often_as_in_the_lidar() {
        let f = WALL.fall();
        for (level, want) in [(true, [29.0, 46.0, 86.0, 305.0].as_slice()), (false, &[47.0, 99.0])] {
            let (mut count, mut metres) = ([0u32; 4], 0.0);
            for row in 0..240 {
                let mut last = [0; 2];
                for x in 0..16_000 {
                    // 0.125 m steps, east on the wall or down it
                    let (e, d) = if level { (x * 32, row * 11_000) } else { (row * 9000, x * 32) };
                    let down = |a: usize| ((d as i64 * f[a] as i64) >> 14) as i32;
                    let b = block([e, down(1), down(2)], WALL, row as u32 / 8);
                    for k in 0..2 {
                        let name = b.cleft[k].to_bits();
                        if b.edge[k] <= 20 && b.cleft[k] > 0.15 && name != last[k] {
                            last[k] = name;
                            for (c, deep) in count.iter_mut().zip([0.3, 0.6, 1.0, 2.0]) {
                                *c += (b.cleft[k] > deep) as u32;
                            }
                        }
                    }
                    metres += 0.125;
                }
            }
            let every = count.map(|c| metres / c.max(1) as f64);
            println!("level {level}: clefts every {every:.0?} m");
            for (e, want) in every.iter().zip(want) {
                assert!((e / want - 1.0).abs() < 0.2, "{e} for {want}");
            }
        }
    }

    /// The row says what the functions make.
    #[test]
    fn row_agrees_with_the_form() {
        FORMATION.check().unwrap();
        for (m, want) in FORMATION.mean_rgb().into_iter().zip([0.233, 0.207, 0.162]) {
            assert!((m / want - 1.0).abs() < 0.02, "far colour {m} for {want}");
        }
        println!("far colour of a natural face {:.3?}", FORMATION.mean_rgb());
        let q = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            [0.1, 0.5, 0.9].map(|f| v[(f * v.len() as f32) as usize])
        };
        let mut size: [Vec<f32>; 2] = Default::default();
        for i in 0..20_000 {
            for (k, v) in size.iter_mut().enumerate() {
                // one draw per joint interval: a point falls in a block as often as it is long
                let c = cut(i * MASTER[k] + 7, k, 11, 0);
                for j in 0..12 {
                    let h = pcg3d([c.index[0], 11, 0x6a02]);
                    if j < PARTS[pick(&PART_WEIGHT, h[0] & 255)] {
                        v.push(MASTER[k] as f32 / 256.0 / PARTS[pick(&PART_WEIGHT, h[0] & 255)] as f32);
                    }
                }
            }
        }
        for (k, v) in size.into_iter().enumerate() {
            let (s, r) = (q(v), FORMATION.joints[k].unwrap().spacing);
            println!("spacing {k}: {s:.2?}");
            assert!((r.mid / s[1] - 1.0).abs() < 0.3 && (r.lo / s[0] - 1.0).abs() < 0.3 && (r.hi / s[2] - 1.0).abs() < 0.3);
        }
        let v: Vec<[f32; 3]> = spread(20_000, 6, 1 << 24).map(|a| stone(a, 1)).collect();
        let (a, ba, ca) = (q(v.iter().map(|s| s[0]).collect()), q(v.iter().map(|s| s[1] / s[0]).collect()), q(v.iter().map(|s| s[2] / s[0]).collect()));
        println!("long axis {a:.2?}, b/a {ba:.2?}, c/a {ca:.2?}");
        let r = FORMATION.block;
        assert!((r.lo / a[0] - 1.0).abs() < 0.1 && (r.mid / a[1] - 1.0).abs() < 0.1 && (r.hi / a[2] - 1.0).abs() < 0.1);
        assert!((FORMATION.block_ratio[0] - ba[1]).abs() < 0.03 && (FORMATION.block_ratio[1] - ca[1]).abs() < 0.03);
    }

    #[test]
    fn a_block_is_one_block_and_blocks_tile() {
        for (i, p) in spread(20_000, 1, 1 << 20).enumerate() {
            let face = Face { azimuth: (i % 8) as u8, dip: (i % 3) as u8 };
            let a = block(p, face, 3);
            assert_eq!(a, block(p, face, 3));
            assert!(a.size.iter().all(|&s| s > 0) && (0..2).all(|k| a.edge[k] >= 0 && 2 * a.edge[k] <= a.size[k]));
            // a step shorter than the distance to every joint stays on the block
            let step = (a.edge[0].min(a.edge[1]) - 2) / 2;
            if step > 0 {
                let q = [p[0] + step, p[1], p[2] + step / 2];
                assert_eq!(block(q, face, 3).id, a.id);
            }
        }
    }

    #[test]
    fn sheets_follow_the_quarry_and_keep_the_ground() {
        let mut d = 0.0f64;
        for p in PARTING {
            assert!((p as f64 / 256.0 - d).abs() < 0.02 * d.max(0.3), "{p} {d}");
            d += 0.30 + 0.32 * d;
        }
        let mean: f64 = LOST_WEIGHT.iter().zip(PARTING).map(|(&w, p)| w as f64 * p as f64).sum::<f64>() / 256.0;
        assert!((mean - MEAN_LOSS as f64).abs() < 1.0, "{mean}");
        // area mean of the relief is zero, its rms between the lidar's down the slope and across
        let (mut s, mut s2, n) = (0.0f64, 0.0, 200_000);
        for p in spread(n, 2, 1 << 22) {
            let r = block(p, WALL, 5).relief as f64 / 256.0;
            s += r;
            s2 += r * r;
        }
        let (mean, rms) = (s / n as f64, (s2 / n as f64).sqrt());
        println!("relief mean {mean:.3} m, rms {rms:.2} m");
        assert!(mean.abs() < 0.02 && (0.66..1.10).contains(&rms));
        for plate in 0..2000 {
            for i in 1..PARTING.len() {
                assert!(parting(plate, i) > parting(plate, i - 1));
            }
            let (i, top, bottom) = sheet(plate, 500).unwrap();
            assert!(top <= 500 && 500 < bottom && i < 6);
            assert!(sheet(plate, 9000).is_none());
        }
    }

    #[test]
    fn minerals_add_up_to_the_rock() {
        let n = 200_000;
        let mut count = [0u32; 8];
        let mut sum = [0.0f64; 3];
        for p in spread(n, 4, 1 << 24) {
            let (m, _) = crystal(p, 7);
            count[m as usize] += 1;
            for (s, c) in sum.iter_mut().zip(colour(m)) {
                *s += c as f64 / n as f64;
            }
        }
        let share = count.map(|c| c as f32 / n as f32);
        println!("shares {share:.4?}, mean {sum:.4?}");
        for (k, want) in [(0, SHARE[0]), (1, SHARE[1]), (3, SHARE[3])] {
            assert!((share[k] / want - 1.0).abs() < 0.03, "{k}: {} for {want}", share[k]);
        }
        assert!(((share[2] + share[6]) / SHARE[2] - 1.0).abs() < 0.03);
        assert!((share[6] / SHARE_MEGACRYST - 1.0).abs() < 0.08);
        assert!((share[7] / SHARE_INCLUSION - 1.0).abs() < 0.25);
        // far mean equals near mean (rule 4)
        for k in 0..3 {
            assert!((sum[k] as f32 / MEAN[k] - 1.0).abs() < 0.03);
            assert_eq!(fresh([5, 6, 7], 7, 0.02)[k], MEAN[k]);
        }
    }

    #[test]
    fn stones_are_large_and_squarish() {
        let mut v: Vec<[f32; 3]> = spread(20_000, 6, 1 << 24).map(|a| stone(a, 1)).collect();
        for s in &v {
            assert!(s[0] >= s[1] && s[1] >= s[2] && s[2] > 0.15 && s[0] <= 2.0 * s[2]);
        }
        assert_eq!(stone([1, 2, 3], 1), stone([1, 2, 3], 1));
        v.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let q = |f: f32| v[(f * v.len() as f32) as usize];
        println!("b axis p10 {:.2} median {:.2} p90 {:.2} m", q(0.1)[1], q(0.5)[1], q(0.9)[1]);
        let volume = v.iter().map(|s| s[0] * s[1] * s[2]).fold((f32::MAX, 0.0f32), |a, x| (a.0.min(x), a.1.max(x)));
        println!("volumes {volume:?} m3");
        assert!((0.5..1.5).contains(&q(0.5)[1]) && volume.0 > 0.003 && (100.0..3000.0).contains(&volume.1));
    }
}
