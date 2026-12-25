#[path = "../formation.rs"] mod formation;
use formation::*;
// Farmington Canyon Complex: the layered gneiss of the range north of Salt Lake City and of Antelope
// Island. Foliation that turns every 260 m or so, layers, white stringers, and the pegmatite, amphibolite
// and green sheared bodies in it. Sources and the status of every number:
// docs/research/rocks/farmington.md.
//
// Frame: east, north, up from the rock anchor (40.6566, -111.7712), integers of 2^-8 m. What exists,
// of which kind, and which layer or panel a point is in is integer arithmetic only; floats place the
// edges of bodies.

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

/// One in 2^14 units. Sine of whole degrees after Bhaskara, within 0.002: the same on every machine.
const ONE: i64 = 1 << 14;
fn sin_q(deg: i32) -> i64 {
    let d = deg.rem_euclid(360) as i64;
    let (x, sign) = if d < 180 { (d, 1) } else { (d - 180, -1) };
    sign * 4 * x * (180 - x) * ONE / (40500 - x * (180 - x))
}

/// Value noise in [-ONE, ONE] along a line, lattice step `step`.
fn wave_q(x: i32, step: i32, key: u32) -> i64 {
    let i = x.div_euclid(step);
    let v = |k: i32| (hash(k, 0, 0x7f4a_7c15, key)[0] >> 17) as i64 - ONE;
    let t = x.rem_euclid(step) as i64 * ONE / step as i64;
    let s = (t * t >> 14) * (3 * ONE - 2 * t) >> 14;
    v(i) + ((v(i + 1) - v(i)) * s >> 14)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Wasatch front from Bountiful north.
    Wasatch,
    AntelopeIsland,
}

// -------------------------------------------------------------------------- foliation

/// Measured (dip azimuth, dip) in degrees: eight equal shares by azimuth, four by dip in each.
const ATTITUDE: [[(i16, i16); 32]; 2] = [
    [
        (15, 15), (14, 30), (21, 45), (30, 70), (125, 10), (108, 20), (70, 40), (38, 70),
        (211, 10), (154, 30), (207, 50), (210, 75), (235, 25), (237, 35), (234, 45), (241, 65),
        (251, 15), (251, 30), (255, 40), (243, 65), (265, 15), (271, 30), (263, 40), (270, 55),
        (283, 10), (293, 25), (277, 35), (309, 50), (334, 15), (321, 30), (329, 35), (341, 50),
    ],
    [
        (1, 40), (16, 59), (26, 75), (49, 90), (86, 48), (99, 60), (87, 80), (99, 85),
        (105, 47), (113, 56), (106, 75), (110, 82), (129, 42), (130, 57), (115, 70), (126, 84),
        (140, 32), (136, 60), (145, 73), (132, 80), (247, 38), (215, 48), (182, 65), (230, 87),
        (283, 39), (281, 69), (298, 85), (291, 90), (341, 40), (319, 60), (309, 76), (318, 85),
    ],
];

/// Panels of one attitude (jittered cells): neighbours 250 m apart must differ as measured.
const PANEL: i32 = units(260);
/// Trend of the fold axes: N 70 W, and along the main foliation on the island (degrees).
const FOLD_TREND: [i32; 2] = [290, 18];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foliation {
    pub panel: u32,
    pub dip_az: i32,
    pub dip: i32,
    /// Along the strike and up across the layers (2^-8 m), folded.
    pub q: [i32; 2],
}

/// Which way the layers lie at a point.
pub fn foliation(p: [i32; 3], place: Place, seed: u32) -> Foliation {
    let (ci, cj) = (p[0].div_euclid(PANEL), p[1].div_euclid(PANEL));
    let (mut best, mut key) = (i64::MAX, [0u32; 3]);
    for j in cj - 1..=cj + 1 {
        for i in ci - 1..=ci + 1 {
            let h = hash(i, j, 0xfa4e_0000 + place as u32, seed);
            let e = (i as i64 * PANEL as i64) + (h[0] % PANEL as u32) as i64 - p[0] as i64;
            let n = (j as i64 * PANEL as i64) + (h[1] % PANEL as u32) as i64 - p[1] as i64;
            if e * e + n * n < best {
                (best, key) = (e * e + n * n, h);
            }
        }
    }
    let k = pcg3d(key);
    let (az, dip) = ATTITUDE[place as usize][(k[0] >> 27) as usize];
    let (az, dip) = (az as i32, dip as i32);
    let (sa, ca, sd, cd) = (sin_q(az), sin_q(az + 90), sin_q(dip), sin_q(dip + 90));
    let [e, n, u] = p.map(|x| x as i64);
    let along = (ca * e - sa * n) >> 14;
    let across = ((sa * e + ca * n >> 14) * sd + u * cd) >> 14;
    // small folds: waves across the fold axis, about 8 m and 1 m long
    let t = FOLD_TREND[place as usize];
    let x = ((sin_q(t + 90) * e - sin_q(t) * n) >> 14) as i32;
    let fold = (wave_q(x, units(4), k[1]) * 256 + wave_q(x, 128, k[2]) * 24) >> 14;
    Foliation { panel: k[2], dip_az: az, dip, q: [along as i32, (across + fold) as i32] }
}

// ----------------------------------------------------------------------------- layers

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    /// Quartz and feldspar gneiss.
    Light,
    /// Biotite gneiss.
    Dark,
    Schist,
    Quartzite,
    Amphibolite,
    Pegmatite,
    /// Sheared and altered, full of chlorite.
    Sheared,
}
const LAYERS: [Rock; 5] = [Rock::Light, Rock::Dark, Rock::Schist, Rock::Quartzite, Rock::Amphibolite];

/// Shares of the layer rocks, of 100, in the order of `LAYERS`.
const SHARE: [[u32; 5]; 2] = [[42, 28, 15, 10, 5], [55, 25, 5, 3, 12]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub rock: Rock,
    /// Bottom and top across the layers (2^-8 m).
    pub from: i32,
    pub to: i32,
    pub id: u32,
}

/// Thickest layer 2 m, thinnest 13 / 256 = 0.05 m.
const THICKEST: i32 = units(2);
const STACK: i32 = units(4);
/// Length of one layer along the strike before its rock can change.
const RUN: i32 = units(48);

/// Layer at a point: 4 m of rock cut again and again by hash.
pub fn layer_at(f: &Foliation, place: Place, seed: u32) -> Layer {
    let cell = f.q[1].div_euclid(STACK);
    let (mut from, mut to) = (cell * STACK, (cell + 1) * STACK);
    let mut key = hash(cell, f.panel as i32, 0x1a7e, seed);
    loop {
        let t = to - from;
        if t <= THICKEST && (t < 52 || key[0] % 5 < 2) {
            break;
        }
        let cut = from + t / 4 + (key[1] % (t as u32 / 2 + 1)) as i32;
        let above = f.q[1] >= cut;
        if above { from = cut } else { to = cut }
        key = pcg3d([key[0] ^ above as u32, key[1], key[2]]);
    }
    let run = f.q[0].wrapping_add((key[2] % RUN as u32) as i32).div_euclid(RUN);
    let h = hash(run, key[2] as i32, 0x4c1d, seed);
    let mut d = h[0] % 100;
    let mut rock = Rock::Light;
    for (r, s) in LAYERS.into_iter().zip(SHARE[place as usize]) {
        if d < s {
            rock = r;
            break;
        }
        d -= s;
    }
    Layer { rock, from, to, id: h[1] }
}

/// White stringers along the foliation: six cells of ten hold one, 1 to 3 m long, 1 to 10 cm thick.
const STRINGER: [i32; 2] = [units(3), 64];
const STRINGER_ODDS: u32 = 60;
pub fn in_stringer(f: &Foliation, seed: u32) -> bool {
    let row = f.q[1].div_euclid(STRINGER[1]);
    let s = f.q[0].wrapping_add((hash(row, f.panel as i32, 0x57a1, seed)[0] % STRINGER[0] as u32) as i32);
    let a = hash(s.div_euclid(STRINGER[0]), row, 0x57a2 ^ f.panel, seed);
    if a[0] % 100 >= STRINGER_ODDS {
        return false;
    }
    let b = pcg3d(a);
    let len = units(1) + (a[1] % (units(2) as u32 + 1)) as i32;
    let thick = 3 + (a[2] % 24) as i32;
    // twice the distance from the middle, in the units of the cell
    let x = 2 * s.rem_euclid(STRINGER[0]) - len - 2 * (b[0] % (STRINGER[0] - len + 1) as u32) as i32;
    let y = 2 * f.q[1].rem_euclid(STRINGER[1]) + 1 - thick - 2 * (b[1] % (STRINGER[1] - thick + 1) as u32) as i32;
    let (x, y, l, t) = (x as i64, y as i64, len as i64, thick as i64);
    x * x * t * t + y * y * l * l < l * l * t * t
}
/// Share of a face that is stringer.
pub const STRINGER_COVER: f32 = 0.6 * std::f32::consts::FRAC_PI_4 * (2.0 / 3.0) * (14.5 / 64.0);

// ----------------------------------------------------------------------------- bodies

/// A mapped body: length and width of the ellipse of the same area (m), strike (degrees).
type Mapped = (u16, u16, u8);
const PEGMATITE_W: [Mapped; 8] = [
    (75, 19, 95), (215, 143, 164), (246, 59, 100), (397, 197, 116), (442, 91, 124), (547, 58, 137), (768, 274, 116), (1510, 258, 108),
];
const AMPHIBOLITE_W: [Mapped; 5] = [(106, 69, 13), (175, 65, 173), (293, 104, 158), (420, 92, 105), (757, 265, 155)];
const SHEARED_W: [Mapped; 31] = [
    (18, 6, 4), (59, 27, 153), (83, 38, 56), (117, 70, 62), (137, 37, 171), (159, 71, 135), (182, 31, 112), (191, 124, 90),
    (193, 46, 162), (198, 84, 27), (224, 74, 18), (246, 33, 163), (260, 115, 56), (265, 35, 175), (272, 82, 173), (324, 112, 105),
    (348, 135, 88), (408, 53, 115), (422, 101, 65), (610, 302, 121), (681, 223, 147), (817, 403, 113), (1103, 382, 169),
    (1109, 217, 144), (1118, 466, 178), (1342, 465, 6), (1523, 214, 149), (1771, 520, 67), (2114, 583, 145), (2546, 523, 145),
    (3124, 602, 130),
];
const PEGMATITE_A: [Mapped; 38] = [
    (41, 26, 156), (46, 31, 69), (48, 26, 97), (64, 32, 130), (88, 45, 21), (97, 73, 64), (100, 42, 92), (106, 47, 59),
    (110, 32, 171), (119, 69, 46), (127, 83, 13), (129, 59, 5), (135, 98, 96), (138, 20, 99), (144, 95, 21), (145, 69, 101),
    (153, 95, 2), (162, 49, 65), (171, 33, 4), (195, 41, 179), (195, 114, 77), (203, 122, 61), (216, 46, 9), (227, 23, 6),
    (248, 43, 22), (252, 75, 146), (275, 102, 46), (352, 61, 167), (383, 114, 162), (386, 159, 38), (428, 49, 177),
    (488, 235, 48), (547, 37, 92), (561, 124, 178), (664, 265, 139), (670, 51, 75), (689, 390, 24), (1030, 76, 155),
];
const AMPHIBOLITE_A: [Mapped; 42] = [
    (48, 26, 167), (48, 30, 71), (48, 35, 46), (59, 33, 49), (66, 36, 175), (72, 24, 34), (73, 14, 23), (81, 41, 112),
    (82, 25, 35), (84, 26, 24), (84, 27, 152), (89, 32, 178), (94, 50, 100), (95, 41, 19), (96, 31, 70), (99, 30, 58),
    (101, 26, 162), (101, 49, 14), (104, 21, 20), (114, 51, 159), (116, 57, 55), (117, 31, 30), (119, 35, 173),
    (122, 39, 157), (123, 64, 114), (128, 41, 28), (136, 26, 30), (136, 32, 73), (141, 18, 16), (145, 36, 31), (187, 89, 71),
    (210, 74, 52), (224, 44, 19), (237, 117, 69), (265, 26, 86), (287, 58, 22), (370, 61, 12), (374, 69, 42), (420, 91, 177),
    (444, 36, 39), (495, 30, 25), (739, 91, 1),
];
const SHEARED_A: [Mapped; 81] = [
    (31, 19, 22), (36, 22, 77), (36, 24, 19), (38, 25, 43), (40, 26, 97), (40, 30, 159), (45, 36, 107), (46, 29, 111),
    (51, 34, 115), (57, 32, 92), (58, 32, 139), (59, 29, 33), (62, 42, 85), (64, 37, 31), (64, 39, 30), (66, 42, 119),
    (68, 26, 16), (68, 37, 17), (69, 33, 115), (70, 30, 3), (72, 46, 100), (73, 25, 123), (92, 42, 75), (102, 66, 99),
    (106, 33, 141), (117, 63, 12), (120, 73, 39), (120, 77, 38), (131, 26, 115), (134, 41, 63), (136, 41, 85), (171, 87, 36),
    (172, 43, 93), (192, 30, 171), (206, 62, 17), (222, 31, 93), (226, 130, 65), (230, 60, 173), (240, 99, 57),
    (243, 119, 122), (247, 91, 88), (259, 81, 73), (263, 46, 127), (266, 181, 85), (289, 62, 18), (294, 101, 127),
    (302, 148, 21), (335, 140, 150), (348, 150, 44), (364, 193, 26), (381, 141, 125), (398, 245, 43), (439, 60, 125),
    (446, 98, 75), (448, 100, 29), (462, 103, 27), (467, 56, 171), (473, 232, 59), (477, 98, 0), (535, 95, 157),
    (537, 194, 82), (537, 225, 38), (602, 357, 33), (674, 55, 19), (714, 180, 8), (725, 68, 79), (793, 80, 114),
    (794, 103, 89), (808, 296, 7), (894, 144, 111), (940, 380, 173), (958, 229, 94), (963, 207, 54), (1003, 203, 61),
    (1103, 240, 43), (1146, 188, 1), (1268, 344, 48), (1403, 232, 52), (1522, 466, 123), (2291, 99, 158), (3557, 663, 175),
];
/// Mapped area of the complex on the two quadrangles (km2).
const MAPPED_KM2: [f32; 2] = [61.5, 22.0];

/// Rock kinds that come as bodies, uppermost first where they overlap.
pub const BODY_ROCKS: [Rock; 3] = [Rock::Pegmatite, Rock::Amphibolite, Rock::Sheared];

const fn mapped(place: Place, rock: usize) -> &'static [Mapped] {
    match (place, rock) {
        (Place::Wasatch, 0) => &PEGMATITE_W,
        (Place::Wasatch, 1) => &AMPHIBOLITE_W,
        (Place::Wasatch, _) => &SHEARED_W,
        (Place::AntelopeIsland, 0) => &PEGMATITE_A,
        (Place::AntelopeIsland, 1) => &AMPHIBOLITE_A,
        (Place::AntelopeIsland, _) => &SHEARED_A,
    }
}

/// Cells of the mapped bodies and of the small ones the map leaves out.
const BIG: i32 = units(1024);
const SMALL: i32 = units(64);
/// Every cell has this many places for a body; `odds` of 65536 are taken.
const SLOTS: u32 = 8;

fn odds(place: Place, rock: usize) -> u32 {
    // bodies per cell, 1.048576 km2, over the slots
    (mapped(place, rock).len() as f32 / MAPPED_KM2[place as usize] * 1.048_576 / SLOTS as f32 * 65536.0) as u32
}

/// Thickness of small dikes and pods (2^-8 m), eight equal shares, and length over thickness.
const SMALL_WIDTH: [[[u32; 8]; 2]; 2] = [
    // Wasatch: many dikes 1 to 3 m, some 10 m; amphibolite typically 1 to 3 m
    [[64, 128, 256, 333, 435, 563, 768, 2048], [180, 256, 320, 384, 448, 540, 660, 768]],
    // island: 0.01 to 1 m; 0.1 to 3 m
    [[4, 13, 26, 51, 77, 128, 180, 256], [26, 51, 90, 128, 230, 384, 580, 768]],
];
const SMALL_RATIO: [i32; 2] = [12, 3];
/// Small bodies per 64 m cell: pegmatite, amphibolite. Estimated: the sources say "ubiquitous".
const SMALL_COUNT: [u32; 2] = [2, 1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub rock: Rock,
    pub id: u32,
    /// Middle, east and north (2^-8 m).
    pub centre: [i32; 2],
    /// Strike (degrees east of north), length and width in plan (2^-8 m).
    pub strike: i32,
    pub len: i32,
    pub width: i32,
}

impl Body {
    /// Share of a footprint `fp` metres wide that is this body (plan view: the ground cuts it so on the map).
    pub fn cover(&self, p: [i32; 2], fp: f32) -> f32 {
        let (s, c) = (sin_q(self.strike) as f32 / ONE as f32, sin_q(self.strike + 90) as f32 / ONE as f32);
        let [e, n] = [0, 1].map(|k| p[k].wrapping_sub(self.centre[k]) as f32 * UNIT);
        let (l, w) = (0.5 * self.len as f32 * UNIT, 0.5 * self.width as f32 * UNIT);
        let t = (e * s + n * c) / l;
        if t.abs() >= 1.0 {
            return 0.0;
        }
        let (r, half) = (e * c - n * s, w * (1.0 - t * t).sqrt());
        let (a, b) = ((r - 0.5 * fp).max(-half), (r + 0.5 * fp).min(half));
        ((b - a) / fp).clamp(0.0, 1.0)
    }
}

/// Bodies of rock `BODY_ROCKS[rock]` that start in a 1024 m cell: those a 1:24,000 map shows.
pub fn big_bodies(cell: [i32; 2], rock: usize, place: Place, seed: u32) -> impl Iterator<Item = Body> {
    let (of, odds) = (mapped(place, rock), odds(place, rock));
    (0..SLOTS).filter_map(move |k| {
        let a = hash(cell[0], cell[1], 0xb0d1_0000 + 64 * rock as u32 + 8 * place as u32 + k, seed);
        if a[0] & 0xffff >= odds {
            return None;
        }
        let b = pcg3d(a);
        let (l, w, strike) = of[b[0] as usize % of.len()];
        Some(Body {
            rock: BODY_ROCKS[rock],
            id: b[2],
            centre: [cell[0] * BIG + (a[1] >> 14) as i32, cell[1] * BIG + (a[2] >> 14) as i32],
            strike: strike as i32 + (b[1] % 21) as i32 - 10,
            len: units(l as i32),
            width: units(w as i32),
        })
    })
}

/// Dikes and pods of a 64 m cell that no map shows: pegmatite (0) in any direction, amphibolite (1)
/// along the foliation.
pub fn small_bodies(cell: [i32; 2], rock: usize, place: Place, seed: u32) -> impl Iterator<Item = Body> {
    (0..SLOTS).filter_map(move |k| {
        let a = hash(cell[0], cell[1], 0x5a11_0000 + 64 * rock as u32 + 8 * place as u32 + k, seed);
        if a[0] % SLOTS >= SMALL_COUNT[rock] {
            return None;
        }
        let b = pcg3d(a);
        let centre = [cell[0] * SMALL + (a[1] >> 18) as i32, cell[1] * SMALL + (a[2] >> 18) as i32];
        let width = SMALL_WIDTH[place as usize][rock][(b[0] >> 29) as usize] as i32;
        let strike = if rock == 0 { (b[1] % 180) as i32 } else { foliation([centre[0], centre[1], 0], place, seed).dip_az + 90 };
        Some(Body { rock: BODY_ROCKS[rock], id: b[2], centre, strike, len: width * SMALL_RATIO[rock], width })
    })
}

/// Share of level ground under bodies of `BODY_ROCKS[rock]`, overlaps counted once: the far value.
pub fn body_cover(rock: usize, place: Place) -> f32 {
    let quarter_pi = std::f32::consts::FRAC_PI_4;
    let of = mapped(place, rock);
    let area = of.iter().map(|b| b.0 as f32 * b.1 as f32).sum::<f32>() * quarter_pi;
    let mut sum = area / (MAPPED_KM2[place as usize] * 1e6);
    if rock < 2 {
        let w2 = SMALL_WIDTH[place as usize][rock].iter().map(|w| (*w as f32 * UNIT).powi(2)).sum::<f32>() / 8.0;
        sum += SMALL_COUNT[rock] as f32 * w2 * SMALL_RATIO[rock] as f32 * quarter_pi / 4096.0;
    }
    1.0 - (-sum).exp()
}

/// The rock at a point.
pub fn rock_at(p: [i32; 3], place: Place, seed: u32) -> Rock {
    let at = [p[0], p[1]];
    let reach = |cell: i32, r: i32| {
        let (i, j) = (p[0].div_euclid(cell), p[1].div_euclid(cell));
        (j - r..=j + r).flat_map(move |j| (i - r..=i + r).map(move |i| [i, j]))
    };
    for k in 0..3 {
        // the longest mapped body is 3.6 km, the longest small one 96 m
        let small = k < 2 && reach(SMALL, 1).any(|c| small_bodies(c, k, place, seed).any(|b| b.cover(at, 0.01) > 0.5));
        if small || reach(BIG, 2).any(|c| big_bodies(c, k, place, seed).any(|b| b.cover(at, 0.01) > 0.5)) {
            return BODY_ROCKS[k];
        }
    }
    let f = foliation(p, place, seed);
    if in_stringer(&f, seed) { Rock::Pegmatite } else { layer_at(&f, place, seed).rock }
}

// ---------------------------------------------------------------------------- colours

/// Area mean of the weathered rock (linear Rec.709).
pub const fn rock_rgb(r: Rock) -> [f32; 3] {
    match r {
        Rock::Light => [0.290, 0.245, 0.195],
        Rock::Dark => [0.150, 0.128, 0.100],
        Rock::Schist => [0.158, 0.135, 0.106],
        Rock::Quartzite => [0.360, 0.320, 0.260],
        Rock::Amphibolite => [0.095, 0.080, 0.062],
        Rock::Pegmatite => [0.480, 0.420, 0.330],
        Rock::Sheared => [0.165, 0.175, 0.145],
    }
}

/// Height against the gneiss beside it (m). Pegmatite and quartzite stand out, schist and
/// amphibolite wear back: direction from the sources, depth estimated.
pub fn relief(r: Rock, width: f32) -> f32 {
    match r {
        Rock::Pegmatite => (0.10 * width).min(1.5),
        Rock::Quartzite => (0.10 * width).min(0.5),
        Rock::Amphibolite => -(0.10 * width).min(1.0),
        Rock::Schist => -(0.15 * width).min(0.4),
        Rock::Light | Rock::Dark | Rock::Sheared => 0.0,
    }
}

/// Mean of the layers and their stringers.
const fn layered_rgb(place: Place) -> [f32; 3] {
    let mut out = [0.0; 3];
    let mut k = 0;
    while k < 3 {
        let mut i = 0;
        while i < 5 {
            out[k] += SHARE[place as usize][i] as f32 / 100.0 * rock_rgb(LAYERS[i])[k];
            i += 1;
        }
        out[k] += STRINGER_COVER * (rock_rgb(Rock::Pegmatite)[k] - out[k]);
        k += 1;
    }
    out
}

/// Everything together, bodies included: the far colour of clean rock.
pub fn far_rgb(place: Place) -> [f32; 3] {
    let mut c = layered_rgb(place);
    for k in [2, 1, 0] {
        let (a, over) = (body_cover(k, place), rock_rgb(BODY_ROCKS[k]));
        for i in 0..3 {
            c[i] += a * (over[i] - c[i]);
        }
    }
    c
}

// ------------------------------------------------------------------------------- rows

const fn set(lo: f32, mid: f32, hi: f32, dip_az: f32, dip: f32) -> Option<JointSet> {
    Some(JointSet { spacing: range(lo, mid, hi), dip_az, dip, open: range(0.0, 0.001, 0.01) })
}

/// Gneiss and schist of the Wasatch front. `bed_dip` is the middle of a wide spread: use
/// [`foliation`] where the place matters. Joint sets: square to that foliation, estimated.
pub const WASATCH: Formation = Formation {
    name: "farmington-gneiss",
    class: 7,
    beds: Some(range(0.15, 0.75, 1.7)),
    bed_dip: Some((35.0, 250.0)),
    joints: [set(0.2, 0.6, 1.8, 70.0, 55.0), set(0.3, 0.9, 2.5, 340.0, 85.0)],
    block: range(0.12, 0.35, 1.1),
    block_ratio: [0.7, 0.4],
    block_round: 0.2,
    fresh: [0.250, 0.221, 0.188],
    weathered: layered_rgb(Place::Wasatch),
    stained: [0.250, 0.160, 0.095],
    share: Shares { fresh: 0.03, stained: 0.10, varnish: 0.0, lichen_dark: 0.10, lichen_green: 0.04 },
    clasts: None,
    rough: range(0.004, 0.010, 0.025),
};

/// Mixed and migmatitic gneiss of Antelope Island.
pub const ANTELOPE: Formation = Formation {
    name: "antelope-gneiss",
    bed_dip: Some((67.0, 113.0)),
    joints: [set(0.3, 1.0, 3.0, 293.0, 25.0), set(0.4, 1.3, 3.5, 23.0, 85.0)],
    block: range(0.2, 0.6, 1.8),
    block_ratio: [0.75, 0.5],
    weathered: layered_rgb(Place::AntelopeIsland),
    share: Shares { fresh: 0.03, stained: 0.10, varnish: 0.03, lichen_dark: 0.10, lichen_green: 0.03 },
    ..WASATCH
};

/// Red granitic gneiss of the west side: massive, large blocks, jagged cliffs.
pub const RED_ROCKS: Formation = Formation {
    name: "antelope-red-gneiss",
    beds: None,
    bed_dip: None,
    joints: [set(0.6, 1.8, 5.0, 293.0, 80.0), set(0.6, 2.0, 5.0, 23.0, 80.0)],
    block: range(0.4, 1.2, 3.5),
    block_ratio: [0.75, 0.55],
    fresh: [0.340, 0.240, 0.185],
    weathered: [0.300, 0.195, 0.140],
    stained: [0.270, 0.130, 0.080],
    ..ANTELOPE
};

/// Sheared, green rock of both places: shattered, cleaved.
pub const SHEARED: Formation = Formation {
    name: "farmington-sheared",
    beds: Some(range(0.01, 0.05, 0.20)),
    bed_dip: Some((30.0, 250.0)),
    joints: [set(0.05, 0.2, 0.7, 70.0, 60.0), set(0.08, 0.3, 0.9, 340.0, 85.0)],
    block: range(0.05, 0.15, 0.5),
    block_ratio: [0.65, 0.3],
    block_round: 0.15,
    fresh: [0.150, 0.165, 0.140],
    weathered: rock_rgb(Rock::Sheared),
    stained: [0.190, 0.100, 0.070],
    ..WASATCH
};

pub const FORMATIONS: [Formation; 4] = [WASATCH, ANTELOPE, RED_ROCKS, SHEARED];

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: [Place; 2] = [Place::Wasatch, Place::AntelopeIsland];

    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a - b).abs() <= rel * b.abs(), "{what}: {a} against {b}");
    }

    fn quantile(v: &mut [f32], q: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * q).round() as usize]
    }

    /// Point `k` of a seed, within 8 km.
    fn point(k: i32, seed: u32) -> [i32; 3] {
        hash(k, 77, 0xabcd, seed).map(|h| (h >> 11) as i32 - (1 << 20))
    }

    fn pole(f: &Foliation) -> [f32; 3] {
        let (a, d) = ((f.dip_az as f32).to_radians(), (f.dip as f32).to_radians());
        [a.sin() * d.sin(), a.cos() * d.sin(), d.cos()]
    }

    #[test]
    fn rows_are_sound() {
        for f in FORMATIONS {
            f.check().unwrap();
        }
    }

    #[test]
    fn whole_degree_sine() {
        for d in -400..400 {
            assert!((sin_q(d) as f32 / ONE as f32 - (d as f32).to_radians().sin()).abs() < 0.002, "{d}");
        }
    }

    #[test]
    fn dips_match_the_maps() {
        // table 3: p10, p25, median, p75, p90. The Wasatch row is all 314 readings
        for (place, want) in [(Place::Wasatch, [15.0, 25.0, 35.0, 50.0, 65.0]), (Place::AntelopeIsland, [38.0, 50.0, 67.0, 80.0, 87.0])] {
            let f: Vec<Foliation> = (0..20_000).map(|k| foliation(point(k, 5), place, k as u32 % 1000)).collect();
            let mut dip: Vec<f32> = f.iter().map(|x| x.dip as f32).collect();
            let got = [0.1, 0.25, 0.5, 0.75, 0.9].map(|q| quantile(&mut dip, q));
            println!("{place:?}: dips {got:?}");
            for (g, w) in got.into_iter().zip(want) {
                assert!((g - w).abs() <= 5.0, "{place:?}: dips {got:?} against {want:?}");
            }
            let (lo, hi, share) = if place == Place::Wasatch { (210, 270, 99.0 / 233.0) } else { (90, 150, 156.0 / 356.0) };
            let main = f.iter().filter(|x| (lo..hi).contains(&x.dip_az)).count() as f32 / f.len() as f32;
            println!("{place:?}: main direction {main:.3}, map {share:.3}");
            assert!((main - share).abs() < 0.08);
        }
    }

    #[test]
    fn foliation_turns_as_fast_as_mapped() {
        for (place, close, far) in [(Place::Wasatch, 29.0, 40.0), (Place::AntelopeIsland, 29.0, 49.0)] {
            let angle = |reach: f32, k: i32| {
                let (p, h) = (point(k, 9), hash(k, 3, 3, 3));
                let (r, a) = (reach * unit(h[0]).sqrt() / UNIT, unit(h[1]) * std::f32::consts::TAU);
                let q = [p[0] + (r * a.sin()) as i32, p[1] + (r * a.cos()) as i32, p[2]];
                let (u, v) = (pole(&foliation(p, place, k as u32 % 1000)), pole(&foliation(q, place, k as u32 % 1000)));
                (0..3).map(|i| u[i] * v[i]).sum::<f32>().abs().min(1.0).acos().to_degrees()
            };
            let mid = |reach: f32| quantile(&mut (0..20_000).map(|k| angle(reach, k)).collect::<Vec<_>>(), 0.5);
            let (a, b) = (mid(250.0), mid(4000.0));
            println!("{place:?}: angle {a:.1} within 250 m, {b:.1} within 4 km");
            assert!((a - close).abs() < 7.0 && (b - far).abs() < 7.0);
        }
    }

    #[test]
    fn layers_lie_as_the_attitude_says() {
        for place in PLACES {
            // mean step of (along, across) for 4 m along the strike, down the dip and square to the layers
            let (mut sum, mut n) = ([[0.0f64; 2]; 3], 0);
            for k in 0..60_000 {
                let (p, seed) = (point(k, 31), k as u32 % 1000);
                let f = foliation(p, place, seed);
                let (a, d) = ((f.dip_az as f32).to_radians(), (f.dip as f32).to_radians());
                let steps = [[a.cos(), -a.sin(), 0.0], [a.sin() * d.cos(), a.cos() * d.cos(), -d.sin()], pole(&f)];
                let to = steps.map(|s| foliation([0, 1, 2].map(|i| p[i] + (s[i] * 1024.0).round() as i32), place, seed));
                if to.iter().any(|t| t.panel != f.panel) {
                    continue;
                }
                n += 1;
                for i in 0..3 {
                    for j in 0..2 {
                        sum[i][j] += (to[i].q[j] - f.q[j]) as f64 / 1024.0;
                    }
                }
            }
            let got = sum.map(|s| s.map(|x| (x / n as f64) as f32));
            println!("{place:?}: steps {got:.3?}");
            for (g, w) in got.into_iter().zip([[1.0, 0.0], [0.0, 0.0], [0.0, 1.0]]) {
                assert!((g[0] - w[0]).abs() < 0.02 && (g[1] - w[1]).abs() < 0.02, "{place:?}: {got:?}");
            }
        }
    }

    #[test]
    fn layers_keep_thickness_and_shares() {
        for place in PLACES {
            let (mut sum, mut thick, mut white, n) = ([0u32; 5], Vec::new(), 0, 100_000);
            for k in 0..n {
                let seed = k as u32 % 1000;
                let f = foliation(point(k, 11), place, seed);
                let l = layer_at(&f, place, seed);
                assert!(l.from <= f.q[1] && f.q[1] < l.to && (13..=512).contains(&(l.to - l.from)), "{l:?}");
                sum[LAYERS.iter().position(|r| *r == l.rock).unwrap()] += 1;
                thick.push((l.to - l.from) as f32 * UNIT);
                white += in_stringer(&f, seed) as u32;
            }
            for i in 0..5 {
                near(sum[i] as f32 / n as f32, SHARE[place as usize][i] as f32 / 100.0, 0.05, "layer share");
            }
            near(white as f32 / n as f32, STRINGER_COVER, 0.03, "stringers");
            let t = [0.1, 0.5, 0.9].map(|q| quantile(&mut thick, q));
            println!("{place:?}: layer thickness by area {t:.2?} m, stringers {:.4}", white as f32 / n as f32);
            // the row's beds are these
            let b = WASATCH.beds.unwrap();
            for (g, w) in t.into_iter().zip([b.lo, b.mid, b.hi]) {
                near(g, w, 0.15, "layer thickness");
            }
        }
    }

    #[test]
    fn bodies_match_the_maps() {
        for (place, shares) in [(Place::Wasatch, [0.0102, 0.0037, 0.106]), (Place::AntelopeIsland, [0.0414, 0.0136, 0.279])] {
            for k in 0..3 {
                let (mut n, mut area, mut cells) = (0u32, 0.0f64, 0u32);
                for seed in 0..1000 {
                    for i in 0..64 {
                        cells += 1;
                        for b in big_bodies([i % 8 - 30, i / 8 + 20], k, place, seed) {
                            n += 1;
                            area += b.len as f64 * b.width as f64 / 65536.0 * std::f64::consts::FRAC_PI_4;
                        }
                    }
                }
                let km2 = cells as f32 * 1.048_576;
                let (count, share) = (n as f32 / km2, (area / 1e6) as f32 / km2);
                println!("{place:?} {:?}: {count:.3} per km2, share {share:.4}", BODY_ROCKS[k]);
                near(count, mapped(place, k).len() as f32 / MAPPED_KM2[place as usize], 0.03, "bodies per km2");
                near(share, shares[k], 0.05, "share of the ground");
            }
        }
    }

    #[test]
    fn small_bodies_have_the_published_thickness() {
        for (place, rock, lo, hi) in [(Place::Wasatch, 0, 0.1, 20.0), (Place::Wasatch, 1, 0.5, 3.0), (Place::AntelopeIsland, 0, 0.01, 1.0), (Place::AntelopeIsland, 1, 0.1, 3.0)] {
            let mut n = 0;
            for seed in 0..1000 {
                for i in 0..16 {
                    for b in small_bodies([i, -i], rock, place, seed) {
                        n += 1;
                        let w = b.width as f32 * UNIT;
                        assert!((lo..=hi).contains(&w) && b.len as f32 * UNIT < 128.0, "{b:?}");
                    }
                }
            }
            near(n as f32 / 16_000.0, SMALL_COUNT[rock] as f32, 0.03, "small bodies per cell");
        }
    }

    #[test]
    fn same_address_same_rock() {
        let all = |seed: u32| (0..500).map(|k| rock_at(point(k, 1), Place::Wasatch, seed)).collect::<Vec<_>>();
        assert_eq!(all(7), all(7));
        assert_ne!(all(7), all(8));
    }

    #[test]
    fn far_colour_is_near_colour() {
        for place in PLACES {
            let (mut sum, n) = ([0.0f64; 3], 100_000);
            for k in 0..n {
                let c = rock_rgb(rock_at(point(k, 21), place, k as u32 % 2000));
                for i in 0..3 {
                    sum[i] += c[i] as f64;
                }
            }
            let got = sum.map(|s| (s / n as f64) as f32);
            println!("{place:?}: near {got:.4?}, far {:.4?}", far_rgb(place));
            for i in 0..3 {
                near(got[i], far_rgb(place)[i], 0.03, "colour");
            }
        }
    }

    #[test]
    fn soft_edge_keeps_the_area() {
        let b = Body { rock: Rock::Pegmatite, id: 0, centre: [5000, -900], strike: 30, len: units(80), width: units(9) };
        for fp in [0.1f32, 6.0] {
            let mut sum = 0.0;
            for i in 0..400 {
                for j in 0..400 {
                    sum += b.cover([b.centre[0] + (i - 200) * 64, b.centre[1] + (j - 200) * 64], fp) / 16.0;
                }
            }
            near(sum, 80.0 * 9.0 * std::f32::consts::FRAC_PI_4, 0.02, "area");
        }
    }
}
