#[path = "../formation.rs"] mod formation;
use formation::*;
// The dikes around Alta as planes fixed to the ground, the foliation of the Little Willow gneiss at
// the mouth of Little Cottonwood Canyon, and the rows of the Alta and Clayton Peak stocks, the baked
// marble and the hornfels. Sources and the status of every number: docs/research/rocks/alta.md.
//
// Frame: east, north, up from the rock anchor (40.6566, -111.7712), integers of 2^-8 m. What exists,
// how many, of which kind and which entry of a measured table come from integer hashes; floats only
// place and shape what the hash chose.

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

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise in [-1, 1] along a line, lattice step 1. Rms slope 0.894.
fn wave(x: f32, key: u32) -> f32 {
    let i = x.floor();
    let v = |k: i32| 2.0 * unit(hash(k, 0, 0x7f4a_7c15, key)[0]) - 1.0;
    let (a, b) = (v(i as i32), v(i as i32 + 1));
    a + (b - a) * smooth(x - i)
}

// ------------------------------------------------------------------------------- dikes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Grey diorite, granodiorite and monzonite porphyry: three dikes in four.
    Intermediate,
    /// Cream-white alaskite porphyry.
    Silicic,
    /// Dark greenish grey, micaceous or with hornblende.
    Lamprophyre,
}

/// What a dike cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// Quartzite, shale and limestone around Alta.
    Wall,
    /// Little Cottonwood granite above Maybird, Red Pine and White Pine.
    Granite,
}

/// Cell of the dike map: 1024 m.
const CELL: i32 = units(1024);
/// Dikes per cell of bedrock, counted on the 1:24,000 maps. One entry per cell, drawn by hash.
const COUNT_WALL: [u8; 29] = [21, 12, 7, 6, 4, 4, 3, 3, 3, 3, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const COUNT_GRANITE: [u8; 12] = [3, 2, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0];

/// Sixteen equal shares of a distribution, lowest first.
type Table = [f32; 16];
/// Mapped lengths (m).
const LEN: [Table; 3] = [
    [73.0, 99.0, 111.0, 127.0, 138.0, 151.0, 165.0, 182.0, 191.0, 209.0, 248.0, 312.0, 351.0, 505.0, 671.0, 1226.0],
    [140.0, 144.0, 162.0, 181.0, 229.0, 305.0, 374.0, 430.0, 472.0, 502.0, 542.0, 862.0, 1087.0, 1164.0, 1256.0, 1310.0],
    [211.0, 247.0, 282.0, 316.0, 350.0, 385.0, 422.0, 459.0, 528.0, 629.0, 730.0, 777.0, 814.0, 899.0, 1223.0, 1547.0],
];
/// Mapped strikes (degrees east of north).
const STRIKE_WALL: [Table; 3] = [
    [18.0, 27.0, 36.0, 39.0, 42.0, 47.0, 49.0, 51.0, 53.0, 55.0, 57.0, 58.0, 61.0, 66.0, 73.0, 91.0],
    [3.0, 18.0, 32.0, 45.0, 58.0, 59.0, 59.0, 60.0, 61.0, 63.0, 66.0, 68.0, 70.0, 72.0, 76.0, 81.0],
    [41.0, 42.0, 44.0, 46.0, 47.0, 49.0, 51.0, 52.0, 53.0, 54.0, 54.0, 54.0, 55.0, 55.0, 55.0, 56.0],
];
const STRIKE_GRANITE: [Table; 3] = [
    STRIKE_WALL[0],
    [-35.0, -9.0, 18.0, 44.0, 57.0, 58.0, 58.0, 59.0, 60.0, 61.0, 63.0, 64.0, 67.0, 71.0, 74.0, 78.0],
    [-56.0, -48.0, -41.0, -33.0, -25.0, -19.0, -18.0, -17.0, -17.0, -16.0, -15.0, -13.0, -11.0, -9.0, -7.0, -5.0],
];
/// Widths at the middle (m): published widths are single dikes, the spread between them is estimated.
const WIDTH_WALL: [Table; 3] = [
    [1.5, 1.9, 2.2, 2.5, 2.8, 3.0, 3.3, 3.5, 3.7, 4.0, 4.4, 5.0, 6.0, 8.0, 12.0, 20.0],
    [3.0, 4.0, 5.0, 5.5, 6.0, 6.5, 7.0, 7.6, 8.0, 9.0, 10.0, 11.0, 13.0, 15.0, 18.0, 25.0],
    [1.2, 1.5, 1.8, 2.1, 2.4, 2.7, 3.0, 3.2, 3.4, 3.7, 4.0, 4.4, 4.8, 5.3, 6.1, 7.0],
];
const WIDTH_GRANITE: [Table; 3] = [
    WIDTH_WALL[0],
    [6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0, 32.0, 34.0, 35.0],
    WIDTH_WALL[2],
];
/// One intermediate dike in 64 is a great one, as wide as the altered diorite dike (180 ft).
const GREAT: f32 = 55.0;
/// Rms angle between the trace and its chord (degrees), and the length it bends over (m).
const BEND: [f32; 3] = [9.0, 15.0, 15.0];
const BEND_OVER: f32 = 160.0;
/// Lowest dip (degrees): "steep" in the sources.
const DIP_MIN: f32 = 75.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dike {
    pub id: u32,
    pub kind: Kind,
    /// Middle of the trace at anchor height (2^-8 m east and north).
    pub centre: [i32; 2],
    /// Direction of the trace, east and north.
    pub along: [f32; 2],
    /// Metres the plane moves to the right of `along` per metre up.
    pub lean: f32,
    pub len: f32,
    /// Thickness at the middle, square to the walls (m).
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Distance from the middle plane, square to it (m); the sign tells the side.
    pub across: f32,
    /// Half the thickness here (m). Inside where `across.abs() < half`.
    pub half: f32,
}

/// Which rock the dikes of a map cell cut; `None` outside the district.
pub fn host(cell: [i32; 2]) -> Option<Host> {
    match cell {
        [9..=16, -12..=-4] => Some(Host::Wall),
        [5..=8, -12..=-8] => Some(Host::Granite),
        _ => None,
    }
}

pub fn dike_count(cell: [i32; 2], host: Host, seed: u32) -> u32 {
    let h = hash(cell[0], cell[1], 0x0d1c_e001, seed)[0];
    match host {
        Host::Wall => COUNT_WALL[h as usize % COUNT_WALL.len()] as u32,
        Host::Granite => COUNT_GRANITE[h as usize % COUNT_GRANITE.len()] as u32,
    }
}

/// Dike `k` of a cell.
pub fn dike(cell: [i32; 2], k: u32, host: Host, seed: u32) -> Dike {
    let a = hash(cell[0], cell[1], 0x0d1c_e100 + k, seed);
    let b = pcg3d(a);
    let c = pcg3d(b);
    let (strike, width, kind) = match host {
        // 68 : 8 : 3 of 79 mapped, and 5 : 4 of 9
        Host::Wall => (&STRIKE_WALL, &WIDTH_WALL, match a[2] % 79 { 0..=67 => 0, 68..=75 => 1, _ => 2 }),
        Host::Granite => (&STRIKE_GRANITE, &WIDTH_GRANITE, if a[2] % 9 < 5 { 1 } else { 2 }),
    };
    let pick = |t: &Table, h: u32| t[(h >> 28) as usize];
    let jitter = |h: u32| 0.94 + 0.12 * unit(h << 4);
    let s = (pick(&strike[kind], b[0]) + 4.0 * unit(b[0] << 4) - 2.0).to_radians();
    let great = kind == 0 && c[1].is_multiple_of(64);
    let dip = DIP_MIN + (90.0 - DIP_MIN) * unit(c[0]);
    Dike {
        id: c[2],
        kind: [Kind::Intermediate, Kind::Silicic, Kind::Lamprophyre][kind],
        centre: [cell[0] * CELL + (a[0] >> 14) as i32, cell[1] * CELL + (a[1] >> 14) as i32],
        along: [s.sin(), s.cos()],
        lean: if c[0] & 1 == 0 { 1.0 } else { -1.0 } / dip.to_radians().tan(),
        len: pick(&LEN[kind], b[1]) * jitter(b[1]),
        width: if great { GREAT } else { pick(&width[kind], b[2]) * jitter(b[2]) },
    }
}

/// Every dike of the district, once: about 200.
pub fn district(seed: u32) -> Vec<Dike> {
    let mut out = Vec::new();
    for n in -12..=-4 {
        for e in 5..=16 {
            if let Some(h) = host([e, n]) {
                out.extend((0..dike_count([e, n], h, seed)).map(|k| dike([e, n], k, h, seed)));
            }
        }
    }
    out
}

impl Dike {
    /// Side step of the trace at `s` metres from the middle (m).
    fn bend(&self, s: f32) -> f32 {
        let amp = BEND_OVER * BEND[self.kind as usize].to_radians().tan() / 0.894;
        amp * wave(s / BEND_OVER, self.id)
    }

    /// Half thickness at `s` metres from the middle (m): pinches, swells and ends in a point.
    pub fn half(&self, s: f32) -> f32 {
        let t = 2.0 * s / self.len;
        if t.abs() >= 1.0 { 0.0 } else { 0.5 * self.width * (1.0 - t * t).sqrt() * (1.0 + 0.3 * wave(s / 24.0, self.id ^ 0x55)) }
    }

    /// The point against this dike; `None` beyond its ends.
    pub fn hit(&self, p: [i32; 3]) -> Option<Hit> {
        let [e, n] = [0, 1].map(|k| p[k].wrapping_sub(self.centre[k]) as f32 * UNIT);
        let s = e * self.along[0] + n * self.along[1];
        let half = self.half(s);
        if half <= 0.0 {
            return None;
        }
        let right = e * self.along[1] - n * self.along[0] - self.lean * p[2] as f32 * UNIT - self.bend(s);
        // level distance to true thickness
        Some(Hit { across: right / (1.0 + self.lean * self.lean).sqrt(), half })
    }
}

impl Hit {
    /// Share of a footprint `fp` metres wide that is dike.
    pub fn cover(&self, fp: f32) -> f32 {
        let (a, b) = ((self.across - 0.5 * fp).max(-self.half), (self.across + 0.5 * fp).min(self.half));
        ((b - a) / fp).clamp(0.0, 1.0)
    }
}

fn mean(t: &Table) -> f32 {
    t.iter().sum::<f32>() / 16.0
}

/// Share of level ground that is dike: the far value.
pub fn mean_cover(host: Host) -> f32 {
    let (counts, shares, width): (&[u8], [f32; 3], _) = match host {
        Host::Wall => (&COUNT_WALL, [68.0 / 79.0, 8.0 / 79.0, 3.0 / 79.0], &WIDTH_WALL),
        Host::Granite => (&COUNT_GRANITE, [0.0, 5.0 / 9.0, 4.0 / 9.0], &WIDTH_GRANITE),
    };
    let count = counts.iter().map(|c| *c as f32).sum::<f32>() / counts.len() as f32;
    let area: f32 = (0..3)
        .map(|k| {
            let w = if k == 0 { (63.0 * mean(&width[k]) + GREAT) / 64.0 } else { mean(&width[k]) };
            shares[k] * mean(&LEN[k]) * w
        })
        .sum();
    // the outline is an ellipse; a leaning sheet is cut a little wider (mean of 1 / sin dip, 75 to 90)
    count * area * std::f32::consts::FRAC_PI_4 * 1.0115 / (1024.0 * 1024.0)
}

/// Area mean of the weathered dike.
pub const fn dike_rgb(kind: Kind) -> [f32; 3] {
    match kind {
        Kind::Intermediate => [0.200, 0.180, 0.145],
        Kind::Silicic => [0.500, 0.435, 0.325],
        Kind::Lamprophyre => [0.097, 0.090, 0.077],
    }
}

/// Fresh break.
pub const fn dike_fresh(kind: Kind) -> [f32; 3] {
    match kind {
        Kind::Intermediate => [0.220, 0.205, 0.173],
        Kind::Silicic => [0.541, 0.494, 0.392],
        Kind::Lamprophyre => [0.085, 0.084, 0.081],
    }
}

/// Height of the dike over the rock beside it (m): the dark ones wear into notches, the white
/// alaskite stands out. Direction from the sources, depth estimated.
pub fn relief(kind: Kind, width: f32) -> f32 {
    match kind {
        Kind::Intermediate => -(0.10 * width).min(0.8),
        Kind::Silicic => (0.08 * width).min(0.8),
        Kind::Lamprophyre => -(0.20 * width).min(1.2),
    }
}

// --------------------------------------------------------------- foliation of the gneiss

/// Dip and dip azimuth (degrees): typical rock, and the migmatite beside the granite.
pub const FOLIATION: (f32, f32) = (40.0, 295.0);
pub const FOLIATION_MIGMATITE: (f32, f32) = (60.0, 290.0);

/// Rows of 2^-14: along the strike, and up across the layers, for `FOLIATION` and
/// `FOLIATION_MIGMATITE`. Integers, so that which layer a point is in is the same everywhere.
const STRIKE_Q: [[i64; 3]; 2] = [[6924, 14849, 0], [5604, 15396, 0]];
const ACROSS_Q: [[i64; 3]; 2] = [[-9545, 4451, 12551], [-13333, 4853, 8192]];

/// (along the strike, across the layers) in 2^-8 m, the layers gently folded.
pub fn foliation(p: [i32; 3], migmatite: bool, seed: u32) -> [i32; 2] {
    let dot = |r: &[i64; 3]| ((0..3).map(|k| r[k] * p[k] as i64).sum::<i64>() >> 14) as i32;
    let (s, h) = (dot(&STRIKE_Q[migmatite as usize]), dot(&ACROSS_Q[migmatite as usize]));
    let m = s as f32 * UNIT;
    let fold = 2.0 * wave(m / 64.0, seed ^ 1) + 0.25 * wave(m / 7.0, seed ^ 2);
    [s, h + (fold / UNIT) as i32]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belt {
    Gneiss,
    /// Dark mica-rich lens in the gneiss.
    DarkLens,
    Schist,
    Amphibolite,
}

/// Amphibolite and gneiss belts: 100 to 200 m.
const BELT: i32 = units(150);
/// Schist lenses: cell along the strike and across, and dark lenses in the gneiss.
const SCHIST: [i32; 2] = [units(64), units(8)];
const DARK: [i32; 2] = [units(8), units(1)];

/// Is the point in the lens of its cell? Lens length and thickness between `len` and `thick`
/// (shares of the cell, in 256ths); `odds` of 100 cells hold one.
fn lens(q: [i32; 2], cell: [i32; 2], len: [u32; 2], thick: [u32; 2], odds: u32, salt: u32, seed: u32) -> bool {
    // rows are shifted against each other, like bricks
    let row = q[1].div_euclid(cell[1]);
    let s = q[0].wrapping_add((hash(row, 0, salt ^ 1, seed)[0] % cell[0] as u32) as i32);
    let col = s.div_euclid(cell[0]);
    let a = hash(col, row, salt, seed);
    if a[0] % 100 >= odds {
        return false;
    }
    let b = pcg3d(a);
    let size = |r: [u32; 2], h: u32| (r[0] + h % (r[1] - r[0] + 1)) as f32 / 256.0;
    let (l, t) = (size(len, a[1]), size(thick, a[2]));
    let x = s.rem_euclid(cell[0]) as f32 / cell[0] as f32 - 0.5 - (1.0 - l) * (unit(b[0]) - 0.5);
    let y = q[1].rem_euclid(cell[1]) as f32 / cell[1] as f32 - 0.5 - (1.0 - t) * (unit(b[1]) - 0.5);
    let (x, y) = (2.0 * x / l, 2.0 * y / t);
    x * x + y * y < 1.0
}

/// Belt and the hash of its amphibolite or gneiss package. `q` from [`foliation`].
pub fn belt_at(q: [i32; 2], seed: u32) -> Belt {
    // borders move by up to a sixth of the cell
    let edge = |k: i32| k * BELT + (hash(k, 0, 0xbe17, seed)[0] % (BELT as u32 / 3)) as i32 - BELT / 6;
    let mut k = q[1].div_euclid(BELT);
    if q[1] < edge(k) {
        k -= 1;
    } else if q[1] >= edge(k + 1) {
        k += 1;
    }
    if hash(k, 1, 0xbe17, seed)[1].is_multiple_of(5) {
        Belt::Amphibolite
    } else if lens(q, SCHIST, [160, 256], [64, 256], 78, 0x5c41, seed) {
        Belt::Schist
    } else if lens(q, DARK, [96, 256], [26, 154], 50, 0xda4c, seed) {
        Belt::DarkLens
    } else {
        Belt::Gneiss
    }
}

pub const fn belt_rgb(b: Belt) -> [f32; 3] {
    match b {
        Belt::Gneiss => [0.255, 0.215, 0.168],
        Belt::DarkLens | Belt::Schist => [0.158, 0.135, 0.106],
        Belt::Amphibolite => [0.095, 0.080, 0.062],
    }
}

/// One layer of the migmatite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub dark: bool,
    /// Bottom and top across the layers (2^-8 m).
    pub from: i32,
    pub to: i32,
    pub id: u32,
}

/// Layer at height `h` across the foliation: a metre is cut again and again by hash.
pub fn layer_at(h: i32, seed: u32) -> Layer {
    const METRE: i32 = 256;
    let cell = h.div_euclid(METRE);
    let (mut from, mut to) = (cell * METRE, (cell + 1) * METRE);
    let mut key = hash(cell, 0, 0x1a7e, seed);
    loop {
        let t = to - from;
        // above 10 cm nearly every piece is cut again, below it every other one, under 4 cm none
        let stop = if t > 26 { key[0] & 31 == 0 } else { t < 10 || key[0] & 1 == 0 };
        if stop {
            return Layer { dark: key[1] % 5 < 2, from, to, id: key[2] };
        }
        let cut = from + t / 4 + (key[1] % (t as u32 / 2 + 1)) as i32;
        let above = h >= cut;
        if above { from = cut } else { to = cut }
        key = pcg3d([key[0] ^ above as u32, key[1], key[2]]);
    }
}

pub const fn layer_rgb(dark: bool) -> [f32; 3] {
    if dark { [0.150, 0.122, 0.092] } else { [0.385, 0.345, 0.285] }
}

// ------------------------------------------------------------------------ baked limestone

/// How far the Alta stock baked the rocks around it (m).
pub const AUREOLE: f32 = 1250.0;

/// Share of the limestone that is white marble at `d` metres from the granodiorite. Both ends are
/// measured, the curve between them is estimated.
pub fn bleach(d: f32) -> f32 {
    1.0 - smooth(d / AUREOLE)
}

/// Is the bed with this id white at `d` metres? Beds whiten one by one: blue-grey and white bands.
pub fn is_white(bed: i32, d: f32, seed: u32) -> bool {
    (hash(bed, 0, 0xb1ea, seed)[0] >> 16) < (bleach(d) * 65536.0) as u32
}

// ---------------------------------------------------------------------------------- rows

const fn set(lo: f32, mid: f32, hi: f32, dip_az: f32, dip: f32) -> Option<JointSet> {
    Some(JointSet { spacing: range(lo, mid, hi), dip_az, dip, open: range(0.0, 0.001, 0.01) })
}

/// Gneiss, schist and amphibolite together; `weathered` is the area mean of the belts.
pub const LITTLE_WILLOW: Formation = Formation {
    name: "little-willow",
    class: 7,
    beds: Some(range(0.02, 0.06, 0.40)),
    bed_dip: Some(FOLIATION),
    joints: [set(0.15, 0.5, 1.5, 115.0, 50.0), set(0.2, 0.7, 2.0, 25.0, 80.0)],
    block: range(0.1, 0.3, 1.0),
    block_ratio: [0.65, 0.35],
    block_round: 0.2,
    fresh: [0.225, 0.199, 0.169],
    weathered: [0.194, 0.164, 0.128],
    stained: [0.230, 0.150, 0.090],
    share: Shares { fresh: 0.03, stained: 0.15, varnish: 0.02, lichen_dark: 0.08, lichen_green: 0.03 },
    clasts: None,
    rough: range(0.004, 0.010, 0.025),
};

/// Granodiorite, Alta to Brighton.
pub const ALTA: Formation = Formation {
    name: "alta",
    class: 5,
    beds: None,
    bed_dip: None,
    joints: [set(0.05, 0.4, 1.2, 305.0, 80.0), set(0.08, 0.6, 1.5, 355.0, 80.0)],
    block: range(0.2, 0.6, 1.8),
    block_ratio: [0.75, 0.55],
    block_round: 0.25,
    fresh: [0.220, 0.214, 0.188],
    weathered: [0.225, 0.205, 0.168],
    stained: [0.250, 0.170, 0.105],
    share: Shares { fresh: 0.05, stained: 0.08, varnish: 0.0, lichen_dark: 0.12, lichen_green: 0.05 },
    clasts: None,
    rough: range(0.002, 0.005, 0.012),
};

/// Dark diorite east of Brighton.
pub const CLAYTON_PEAK: Formation = Formation {
    name: "clayton-peak",
    fresh: [0.106, 0.116, 0.108],
    weathered: [0.135, 0.128, 0.108],
    stained: [0.190, 0.125, 0.080],
    ..ALTA
};

/// Limestone and dolomite whitened by the stock.
pub const MARBLE: Formation = Formation {
    name: "alta-marble",
    class: 3,
    beds: Some(range(0.15, 0.6, 2.0)),
    bed_dip: None,
    joints: [set(0.2, 0.7, 2.0, 305.0, 80.0), set(0.3, 0.9, 2.5, 355.0, 80.0)],
    block: range(0.15, 0.5, 1.5),
    block_ratio: [0.7, 0.45],
    block_round: 0.3,
    fresh: [0.632, 0.606, 0.543],
    weathered: [0.520, 0.490, 0.420],
    stained: [0.420, 0.310, 0.200],
    share: Shares { fresh: 0.05, stained: 0.06, varnish: 0.0, lichen_dark: 0.05, lichen_green: 0.0 },
    clasts: None,
    rough: range(0.003, 0.008, 0.020),
};

/// Baked lower Ophir Shale.
pub const HORNFELS: Formation = Formation {
    name: "alta-hornfels",
    class: 4,
    beds: Some(range(0.01, 0.05, 0.30)),
    bed_dip: None,
    joints: [set(0.05, 0.15, 0.5, 305.0, 80.0), set(0.05, 0.2, 0.6, 355.0, 80.0)],
    block: range(0.05, 0.15, 0.4),
    block_ratio: [0.7, 0.5],
    block_round: 0.1,
    fresh: [0.110, 0.110, 0.103],
    weathered: [0.115, 0.095, 0.075],
    stained: [0.185, 0.110, 0.065],
    share: Shares { fresh: 0.05, stained: 0.20, varnish: 0.0, lichen_dark: 0.05, lichen_green: 0.02 },
    clasts: None,
    rough: range(0.001, 0.003, 0.008),
};

pub const FORMATIONS: [Formation; 5] = [LITTLE_WILLOW, ALTA, CLAYTON_PEAK, MARBLE, HORNFELS];

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: u32 = 1000;

    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a - b).abs() <= rel * b.abs(), "{what}: {a} against {b}");
    }

    fn all() -> Vec<Dike> {
        (0..SEEDS).flat_map(district).collect()
    }

    fn quantile(mut v: Vec<f32>, q: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * q) as usize]
    }

    #[test]
    fn rows_are_sound() {
        for f in FORMATIONS {
            f.check().unwrap();
        }
    }

    #[test]
    fn dikes_match_the_map() {
        let d = all();
        // 72 wall cells at 79 / 29 and 20 granite cells at 9 / 12
        near(d.len() as f32 / SEEDS as f32, 72.0 * 79.0 / 29.0 + 20.0 * 0.75, 0.03, "dikes in the district");
        for (kind, median, p90, strike, spread) in [(Kind::Intermediate, 189.0, 669.0, 54.0, 20.0), (Kind::Silicic, 457.0, 1247.0, 58.0, 27.0)] {
            let of: Vec<Dike> = d.iter().filter(|x| x.kind == kind).copied().collect();
            near(quantile(of.iter().map(|x| x.len).collect(), 0.5), median, 0.12, "median length");
            near(quantile(of.iter().map(|x| x.len).collect(), 0.9), p90, 0.12, "p90 length");
            // axial mean and spread, by length
            let (mut c, mut s, mut w) = (0.0f64, 0.0f64, 0.0f64);
            for x in &of {
                let a = 2.0 * (x.along[0] as f64).atan2(x.along[1] as f64);
                (c, s, w) = (c + x.len as f64 * a.cos(), s + x.len as f64 * a.sin(), w + x.len as f64);
            }
            let dir = (s.atan2(c) / 2.0).to_degrees() as f32;
            let wide = ((-2.0 * (c.hypot(s) / w).ln()).sqrt() / 2.0).to_degrees() as f32;
            println!("{kind:?}: {} dikes, strike {dir:.1}, spread {wide:.1}", of.len());
            assert!((dir - strike).abs() < 5.0 && (wide - spread).abs() < 6.0, "{kind:?} strike {dir} spread {wide}");
        }
        for x in &d {
            let widest = if x.kind == Kind::Lamprophyre { 7.5 } else { GREAT };
            assert!((1.0..=widest).contains(&x.width) && (60.0..=1700.0).contains(&x.len), "{x:?}");
            assert!(x.lean.abs() <= 1.0 / DIP_MIN.to_radians().tan() + 1e-4);
        }
        // published: altered diorite dike 180 ft, most porphyry dikes 10 to 12 ft
        let widest = d.iter().map(|x| x.width).fold(0.0, f32::max);
        near(widest, 180.0 * 0.3048, 0.01, "widest dike");
        let porphyry = d.iter().filter(|x| x.kind == Kind::Intermediate).map(|x| x.width).collect();
        assert!((3.0..=4.2).contains(&quantile(porphyry, 0.5)));
        let grey = d.iter().filter(|x| x.kind == Kind::Intermediate).count() as f32 / d.len() as f32;
        assert!((0.70..0.85).contains(&grey), "share of grey dikes {grey}");
    }

    #[test]
    fn same_address_same_dike() {
        assert_eq!(district(7), district(7));
        assert_ne!(district(7), district(8));
        assert_eq!(host([0, 0]), None); // none on Mount Olympus
        let d = district(3)[5];
        assert_eq!(d.hit([d.centre[0], d.centre[1], 0]), d.hit([d.centre[0], d.centre[1], 0]));
    }

    #[test]
    fn far_cover_is_near_cover() {
        // outlines of all dikes, integrated along the trace, over the cells they come from
        for (h, cells) in [(Host::Wall, 72.0), (Host::Granite, 20.0)] {
            let mut area = 0.0f64;
            for seed in 0..SEEDS {
                for n in -12..=-4 {
                    for e in 5..=16 {
                        if host([e, n]) != Some(h) {
                            continue;
                        }
                        for k in 0..dike_count([e, n], h, seed) {
                            let d = dike([e, n], k, h, seed);
                            let ds = d.len / 24.0;
                            let sum: f32 = (0..24).map(|i| 2.0 * d.half((i as f32 - 11.5) * ds) * ds).sum();
                            area += (sum * (1.0 + d.lean * d.lean).sqrt()) as f64;
                        }
                    }
                }
            }
            let got = (area / (SEEDS as f64 * cells * 1024.0 * 1024.0)) as f32;
            println!("{h:?}: cover {got:.5}, far {:.5}", mean_cover(h));
            near(got, mean_cover(h), 0.03, "cover");
        }
    }

    #[test]
    fn hit_finds_the_sheet_at_every_height_and_footprint() {
        // the most tilted of the wide ones: at 700 m up its trace lies some 150 m to the side
        let d = district(1).into_iter().filter(|d| d.width > 12.0).max_by(|a, b| a.lean.abs().total_cmp(&b.lean.abs())).unwrap();
        assert!(d.lean.abs() > 0.2);
        for up in [-400, 0, 700] {
            // a grid over the dike's box, moved with the lean
            let (mut inside, mut soft, step) = (0u32, 0.0f32, 1.0f32);
            let reach = 60.0 + d.width;
            for i in 0..(d.len / step) as i32 {
                for j in 0..(2.0 * reach / step) as i32 {
                    let (s, r) = ((i as f32 + 0.5) * step - 0.5 * d.len, (j as f32 + 0.5) * step - reach + d.lean * up as f32);
                    let e = s * d.along[0] + r * d.along[1];
                    let n = s * d.along[1] - r * d.along[0];
                    if let Some(h) = d.hit([d.centre[0] + (e / UNIT) as i32, d.centre[1] + (n / UNIT) as i32, units(up)]) {
                        inside += (h.across.abs() < h.half) as u32;
                        soft += h.cover(16.0);
                    }
                }
            }
            let n = 400;
            let want: f32 = (0..n).map(|i| 2.0 * d.half(((i as f32 + 0.5) / n as f32 - 0.5) * d.len) * d.len / n as f32).sum::<f32>() * (1.0 + d.lean * d.lean).sqrt();
            near(inside as f32 * step * step, want, 0.03, "area hit");
            near(soft * step * step, want, 0.03, "area prefiltered over 16 m");
        }
    }

    #[test]
    fn traces_bend_as_mapped() {
        for kind in [Kind::Intermediate, Kind::Silicic] {
            let (mut sum, mut n) = (0.0f64, 0.0f64);
            for d in all().into_iter().filter(|d| d.kind == kind && d.len > 300.0) {
                for i in 0..20 {
                    let s = (i as f32 / 20.0 - 0.5) * d.len;
                    let a = ((d.bend(s + 1.0) - d.bend(s)) as f64).atan().to_degrees();
                    (sum, n) = (sum + a * a, n + 1.0);
                }
            }
            let rms = (sum / n).sqrt() as f32;
            println!("{kind:?}: bends {rms:.1} deg rms");
            near(rms, BEND[kind as usize], 0.15, "bend");
        }
    }

    #[test]
    fn foliation_axes_match_the_attitude() {
        for (k, (dip, az)) in [FOLIATION, FOLIATION_MIGMATITE].into_iter().enumerate() {
            let (d, a) = (dip.to_radians(), az.to_radians());
            let across = [d.sin() * a.sin(), d.sin() * a.cos(), d.cos()];
            let strike = [-a.cos(), a.sin(), 0.0].map(|x: f32| x.abs());
            for i in 0..3 {
                assert!((across[i] * 16384.0 - ACROSS_Q[k][i] as f32).abs() < 2.0, "across {k} {i}: {}", across[i] * 16384.0);
                assert!((strike[i] * 16384.0 - STRIKE_Q[k][i].abs() as f32).abs() < 2.0, "strike {k} {i}: {}", strike[i] * 16384.0);
            }
            assert!((0..3).map(|i| ACROSS_Q[k][i] * STRIKE_Q[k][i]).sum::<i64>().abs() < 40_000, "not square");
        }
    }

    #[test]
    fn belts_have_the_mapped_shares_and_the_far_colour() {
        let (mut n, mut rgb, total) = ([0u32; 4], [0.0f64; 3], 1_500_000u32);
        for i in 0..total {
            let h = pcg3d([i, 11, 5]);
            let q = [(h[0] % units(2000) as u32) as i32, (h[1] % units(2000) as u32) as i32];
            let b = belt_at(q, h[2] % SEEDS);
            n[b as usize] += 1;
            for k in 0..3 {
                rgb[k] += belt_rgb(b)[k] as f64;
            }
        }
        let share = n.map(|x| x as f32 / total as f32);
        println!("gneiss, dark lens, schist, amphibolite: {share:?}");
        assert!((share[3] - 0.20).abs() < 0.02 && (share[2] - 0.25).abs() < 0.02, "{share:?}");
        for k in 0..3 {
            near((rgb[k] / total as f64) as f32, LITTLE_WILLOW.weathered[k], 0.03, "colour of the belts");
        }
    }

    #[test]
    fn layers_are_a_hand_wide() {
        let (mut t, mut dark, mut at) = (Vec::new(), 0i64, 0);
        while at < units(4000) {
            let l = layer_at(at, 9);
            assert!(l.from == at && l.to > at && l == layer_at(l.to - 1, 9), "gap or overlap at {at}: {l:?}");
            t.push((l.to - l.from) as f32 * UNIT);
            dark += if l.dark { (l.to - l.from) as i64 } else { 0 };
            at = l.to;
        }
        let (lo, mid, hi, top) = (quantile(t.clone(), 0.1), quantile(t.clone(), 0.5), quantile(t.clone(), 0.9), quantile(t.clone(), 1.0));
        println!("{} layers: {lo:.3} {mid:.3} {hi:.3} max {top:.2} m", t.len());
        assert!(lo >= 0.01 && (0.02..=0.10).contains(&mid) && hi <= 0.10 && (0.4..=1.0).contains(&top));
        near(dark as f32 / at as f32, 0.4, 0.05, "dark share");
    }

    #[test]
    fn marble_whitens_towards_the_stock() {
        assert!(bleach(0.0) == 1.0 && bleach(AUREOLE) == 0.0);
        for d in [100.0, 400.0, 900.0] {
            let white = (0..100_000).filter(|b| is_white(*b, d, 4)).count() as f32 / 1e5;
            assert!((white - bleach(d)).abs() < 0.01, "{white} at {d}");
        }
    }
}
