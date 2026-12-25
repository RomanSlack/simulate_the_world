//! Ophir Shale (Cambrian), the soft band between the Tintic cliffs and the limestones above.
//!
//! Numbers and sources: `docs/research/rocks/ophir.md`. Two things live here:
//! 1. the ground the shale makes up close: chips, slabs and pencils lying on their own fines,
//!    from integer addresses ([`chip`], [`sample`]), with the mean that far views need
//!    ([`mean_colour`], [`chip_cover`]);
//! 2. how the band shows in the land ([`member_at`], [`band_slope`], [`RELIEF_RATIO`], [`LAND`]).
//!
//! What exists, its size class, habit and colour index come from integer hashes only; positions
//! and sizes inside a class are floats (hard rule 3). Uses `std` only.

use crate::formation::*;

/// Members from the base up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member {
    LowerShale,
    Limestone,
    UpperShale,
}

/// How the shale falls apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habit {
    /// Thin fissile chips: the lower member.
    Flake,
    /// Thin slabs that do not flake: the upper member in the Cottonwoods.
    Slab,
    /// Parallel-sided splinters: the upper member where cleavage crosses the bedding.
    Pencil,
}

/// Undeformed thickness (m) around Mount Olympus: middle of 50 to 75.
pub const THICKNESS_OLYMPUS: f32 = 62.0;
/// Thickness (m) in Big and Little Cottonwood Canyons.
pub const THICKNESS_COTTONWOOD: f32 = 125.0;
/// Member shares of the thickness, base up (240, 80 and 100 of 420 ft).
pub const MEMBER_SHARE: [f32; 3] = [0.571, 0.191, 0.238];

/// The member at `h` metres above the Tintic contact of a band `total` metres thick.
pub fn member_at(h: f32, total: f32) -> Option<Member> {
    let t = h / total;
    match t {
        t if !(0.0..1.0).contains(&t) => None,
        t if t < MEMBER_SHARE[0] => Some(Member::LowerShale),
        t if t < MEMBER_SHARE[0] + MEMBER_SHARE[1] => Some(Member::Limestone),
        _ => Some(Member::UpperShale),
    }
}

// ------------------------------------------------------------------ the band in the land

/// Slope percentiles (deg, 5 10 25 50 75 90 95; 10 m lidar grid, Sugar House quadrangle) of the
/// Tintic Quartzite within 150 m of the band, and of the band itself.
const SLOPE_TINTIC: [f32; 7] = [26.5, 28.9, 32.4, 35.5, 39.0, 42.0, 43.8];
const SLOPE_OPHIR: [f32; 7] = [19.2, 21.2, 24.6, 29.9, 34.8, 38.1, 39.9];

/// The slope (deg) the shale holds where the quartzite beside it holds `tintic` degrees: same
/// percentile of the two measured distributions. For generated terrain, or as a check of a mapped
/// band; surveyed terrain already has it.
pub fn band_slope(tintic: f32) -> f32 {
    let (a, b) = (SLOPE_TINTIC, SLOPE_OPHIR);
    if tintic <= a[0] {
        return tintic * b[0] / a[0];
    }
    for i in 1..7 {
        if tintic <= a[i] {
            return b[i - 1] + (b[i] - b[i - 1]) * (tintic - a[i - 1]) / (a[i] - a[i - 1]);
        }
    }
    b[6] // no steeper: 0.6% of the 1 m cells pass 45 deg, none 50
}

/// Relief of the shale's ground over that of the quartzite beside it (rms height off the local
/// plane) at lags of 1, 2, 4, 8, 16 and 32 m.
pub const RELIEF_RATIO: [f32; 6] = [0.49, 0.48, 0.47, 0.53, 0.59, 0.65];

/// Mean cover of the band and of the quartzite within 150 m of it.
#[derive(Clone, Copy, Debug)]
pub struct Land {
    /// Bare rock share of the ground (engine rock field f over the mapped polygons).
    pub rock: f32,
    /// Lidar columns over 3 m, and 0.5 to 3 m.
    pub tree: f32,
    pub shrub: f32,
    /// Broadleaf and conifer forest shares (NLCD 2021, 30 m).
    pub broadleaf: f32,
    pub conifer: f32,
}
pub const LAND: Land = Land { rock: 0.017, tree: 0.45, shrub: 0.19, broadleaf: 0.62, conifer: 0.28 };
pub const LAND_TINTIC: Land = Land { rock: 0.042, tree: 0.33, shrub: 0.24, broadleaf: 0.23, conifer: 0.74 };

/// Width (m) along the ground of a bed `thick` metres thick; `cos_between` is the cosine between
/// the bed's normal and the ground's.
pub fn outcrop_width(thick: f32, cos_between: f32) -> f32 {
    thick / (1.0 - cos_between * cos_between).max(1e-4).sqrt()
}

// ------------------------------------------------------------------ colours (linear Rec.709)

/// The band's row in the formation table: the lower shale, over half of it and the part that lies
/// on the Tintic. Marks in `docs/research/rocks/ophir.md`, "The row".
pub const FORMATION: Formation = Formation {
    name: "ophir",
    class: 4,
    beds: Some(range(0.002, 0.01, 0.20)),
    bed_dip: Some((47.4, 342.5)),
    joints: [
        Some(JointSet { spacing: range(0.05, 0.15, 0.50), dip_az: 72.5, dip: 90.0, open: range(0.0005, 0.002, 0.01) }),
        Some(JointSet { spacing: range(0.05, 0.20, 0.60), dip_az: 162.5, dip: 42.6, open: range(0.0005, 0.002, 0.01) }),
    ],
    block: range(0.010, 0.017, 0.042),
    block_ratio: [0.59, 0.09],
    block_round: 0.15,
    fresh: [0.1548, 0.2088, 0.1509],
    weathered: [0.2264, 0.1897, 0.1225],
    stained: [0.2111, 0.0958, 0.0496],
    share: Shares { fresh: 0.07, stained: 0.20, varnish: 0.0, lichen_dark: 0.02, lichen_green: 0.01 },
    clasts: None,
    rough: range(0.002, 0.006, 0.015),
};

pub type Rgb = [f32; 3];

/// Chip colours with their weights in 256ths.
pub const LOWER: [(Rgb, u32); 5] = [
    ([0.2207, 0.1921, 0.1203], 97), // light olive gray 5Y 5/2
    ([0.1548, 0.2088, 0.1509], 18), // grayish green 10GY 5/2, least altered
    ([0.1388, 0.1159, 0.0658], 51), // olive gray 5Y 4/2
    ([0.2111, 0.0958, 0.0496], 52), // reddish brown iron oxide coat 5YR 4/4
    ([0.3585, 0.2827, 0.2042], 38), // pale yellowish brown 10YR 6/2
];
pub const UPPER: [(Rgb, u32); 4] = [
    ([0.2884, 0.1762, 0.0777], 90), // moderate yellowish brown 10YR 5/4
    ([0.3585, 0.2827, 0.2042], 77), // pale yellowish brown 10YR 6/2
    ([0.3297, 0.2928, 0.1919], 38), // light olive gray 5Y 6/2, fresh
    ([0.2207, 0.1921, 0.1203], 51), // light olive gray 5Y 5/2
];
/// Grey limestone and its orange-tan silty laminae (10YR 7/4).
pub const LIME: Rgb = [0.268, 0.246, 0.217];
pub const LIME_SILT: Rgb = [0.5724, 0.3959, 0.2131];
/// Dry fines and soil between the chips: the A horizons mapped on the band, by their shares.
pub const FINES: Rgb = [0.227, 0.161, 0.099];

fn palette(m: Member) -> &'static [(Rgb, u32)] {
    if m == Member::UpperShale { &UPPER } else { &LOWER }
}

fn palette_mean(m: Member) -> Rgb {
    let mut c = [0.0; 3];
    for (rgb, w) in palette(m) {
        for k in 0..3 {
            c[k] += rgb[k] * *w as f32 / 256.0;
        }
    }
    c
}

// ------------------------------------------------------------------ the chip surface

/// One size class: chips `max / 2` to `max` mm long, `lay` = chip area laid per ground area.
#[derive(Clone, Copy, Debug)]
pub struct Class {
    pub max: f32,
    pub lay: f32,
}

/// Largest first: larger pieces lie on the smaller ones.
pub fn classes(h: Habit) -> [Class; 5] {
    let lay = match h {
        Habit::Flake => [0.005, 0.02, 0.10, 0.32, 0.50],
        Habit::Slab => [0.05, 0.12, 0.18, 0.25, 0.30],
        Habit::Pencil => [0.02, 0.045, 0.15, 0.40, 0.40],
    };
    let mut c = [Class { max: 256.0, lay: 0.0 }; 5];
    for i in 0..5 {
        c[i] = Class { max: 256.0 / (1u32 << i) as f32, lay: lay[i] };
    }
    c
}

/// Length over width (range), the two opposite corners broken off (share of the half length,
/// depth in half widths), and
/// thickness over width (range) with its limits in mm.
struct Shape {
    lw: (f32, f32),
    end: f32,
    cut: f32,
    tw: (f32, f32),
    mm: (f32, f32),
}
fn shape(h: Habit) -> Shape {
    match h {
        Habit::Flake => Shape { lw: (1.2, 2.4), end: 0.8, cut: 1.0, tw: (0.08, 0.25), mm: (0.5, 5.0) },
        Habit::Slab => Shape { lw: (1.2, 2.2), end: 0.5, cut: 0.7, tw: (0.08, 0.25), mm: (1.0, 20.0) },
        Habit::Pencil => Shape { lw: (2.9, 8.3), end: 0.5, cut: 1.4, tw: (0.6, 1.0), mm: (1.0, 25.0) },
    }
}

const SLOTS: u32 = 8;

/// Mean of area over max length squared: E[L^2] for log-uniform lengths over an octave, times
/// E[W/L] for a log-uniform length over width, times the outline's fill.
fn mean_area(h: Habit) -> f32 {
    let s = shape(h);
    let l2 = 0.75 / (2.0 * std::f32::consts::LN_2);
    let wl = (1.0 / s.lw.0 - 1.0 / s.lw.1) / (s.lw.1 / s.lw.0).ln();
    l2 * wl * (1.0 - 0.25 * s.end * s.cut)
}

fn slot_odds(h: Habit, c: Class) -> u32 {
    let p = c.lay / (SLOTS as f32 * mean_area(h));
    debug_assert!(p <= 1.0);
    (p * 65536.0) as u32
}

/// Integer hash (pcg3d, as in the shaders).
fn pcg3d(mut v: [u32; 3]) -> [u32; 3] {
    for x in &mut v {
        *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    }
    for round in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        for x in &mut v {
            *x ^= if round == 0 { *x >> 16 } else { 0 }; // as procgen-core: none after the last round
        }
    }
    v
}
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

/// Palette index by weight from 8 random bits.
fn pick(m: Member, mut r: u32) -> u8 {
    let p = palette(m);
    for (k, (_, w)) in p.iter().enumerate() {
        if r < *w {
            return k as u8;
        }
        r -= *w;
    }
    p.len() as u8 - 1
}

/// How far a chip's colour is its own; the rest is the bed it came from.
const OWN: f32 = 0.3;

/// Colour index of the bed under a chip cell's `corner` (mm): the nearest of one jittered point
/// per 512 mm square, in integers.
fn patch(m: Member, corner: [i64; 2], seed: u32) -> u8 {
    let c = corner.map(|v| v.div_euclid(512));
    let mut best = (i64::MAX, 0);
    for dj in -1..=1 {
        for di in -1..=1 {
            let r = pcg3d([(c[0] + di) as u32, (c[1] + dj) as u32, seed ^ 0x2545_f491]);
            let x = (c[0] + di) * 512 + (r[0] >> 23) as i64 - corner[0];
            let y = (c[1] + dj) * 512 + (r[1] >> 23) as i64 - corner[1];
            best = best.min((x * x + y * y, r[2] >> 24));
        }
    }
    pick(m, best.1)
}

/// Habit of the shale at 8 m address `(i, j)`: the lower member flakes; the upper is slabs with
/// patches of pencils (2 in 5).
pub fn habit(m: Member, i: i32, j: i32, seed: u32) -> Habit {
    if m != Member::UpperShale {
        return Habit::Flake;
    }
    let r = pcg3d([i as u32, j as u32, seed ^ 0x0f1c_57a1]);
    if r[2] % 5 < 2 { Habit::Pencil } else { Habit::Slab }
}

/// One piece of shale lying on the ground. Lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    pub centre: [f32; 2], // from the cell's corner
    pub length: f32,
    pub width: f32,
    pub thickness: f32,
    pub azimuth: f32, // radians, long axis
    pub tilt: [f32; 2], // slope of its top along and across the long axis
    pub skew: f32,
    /// Which pair of opposite corners is broken off.
    pub flip: bool,
    pub colour: u8, // index into the member's palette
    pub tone: f32,
}

/// The chip in `slot` (0 to 7) of cell `(i, j)` of size class `class`; the cell is the class's
/// `max` on a side.
pub fn chip(m: Member, h: Habit, class: usize, i: i32, j: i32, slot: u32, seed: u32) -> Option<Chip> {
    let c = classes(h)[class];
    let key = seed ^ (class as u32).wrapping_mul(0x9e37_79b9) ^ slot.wrapping_mul(0x3c6e_f372);
    let a = pcg3d([i as u32, j as u32, key]);
    if (a[0] >> 16) >= slot_odds(h, c) {
        return None;
    }
    let b = pcg3d([a[1], a[2], key ^ 0x5bd1_e995]);
    let d = pcg3d([b[2], a[1] ^ 0xa511_e9b3, key]);
    let e = pcg3d([d[2], b[0], key ^ 0x1b56_c4e9]);
    let s = shape(h);
    let length = c.max * 0.5 * 2f32.powf(unit(b[0]));
    let width = length / (s.lw.0 * (s.lw.1 / s.lw.0).powf(unit(b[1])));
    let thickness = (width * (s.tw.0 + (s.tw.1 - s.tw.0) * unit(d[0]))).clamp(s.mm.0, s.mm.1);
    Some(Chip {
        centre: [unit(a[1]) * c.max, unit(a[2]) * c.max],
        length,
        width,
        thickness,
        azimuth: unit(d[1]) * std::f32::consts::PI,
        tilt: [0.36 * (unit(e[1]) - 0.5), 0.36 * (unit(e[2]) - 0.5)],
        skew: 1.2 * (unit(d[2]) - 0.5),
        flip: a[0] & 1 == 1,
        colour: pick(m, e[0] >> 24),
        tone: 0.8 + 0.4 * unit(b[2]),
    })
}

/// Outline test: `(x, y)` mm from the chip's centre.
pub fn inside(h: Habit, c: &Chip, x: f32, y: f32) -> bool {
    let s = shape(h);
    let (sn, cs) = c.azimuth.sin_cos();
    let v = (cs * y - sn * x) * 2.0 / c.width;
    let u = (cs * x + sn * y) * 2.0 / c.length - c.skew * v * c.width / c.length;
    // broken corners: only where u and v have the same (or, flipped, the other) sign
    let side = if (u < 0.0) != c.flip { -v } else { v };
    let taper = 1.0 - s.cut * ((u.abs() - 1.0 + s.end) / s.end).max(0.0);
    u.abs() <= 1.0 && v.abs() <= 1.0 && side <= taper
}

/// What the ground is at a point.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub colour: Rgb,
    /// Height (mm) of the top piece over the fines; 0 on the fines.
    pub height: f32,
    /// Slope of the top piece, in x and y.
    pub slope: [f32; 2],
    pub on_chip: bool,
}

/// The shale ground at `(x, y)` mm of a planet-fixed tangent lattice, seen with a pixel of
/// `footprint` mm. Classes smaller than the pixel become their mean, so the mean colour is the
/// same at every distance. Shale only: for the limestone member see [`limestone_mean`].
pub fn sample(m: Member, h: Habit, x: f64, y: f64, footprint: f32, seed: u32) -> Sample {
    let mut left = 1.0f32; // share of the pixel not yet covered
    let mut o = Sample { colour: [0.0; 3], height: 0.0, slope: [0.0; 2], on_chip: false };
    let pm = palette_mean(m);
    for (k, c) in classes(h).iter().enumerate() {
        if c.max < 2.0 * footprint {
            let cover = left * (1.0 - (-c.lay).exp());
            for q in 0..3 {
                o.colour[q] += cover * pm[q];
            }
            left -= cover;
            continue;
        }
        let s = c.max as f64;
        let (ci, cj) = ((x / s).floor() as i32, (y / s).floor() as i32);
        let mut best = u32::MAX;
        let mut top: Option<(Chip, [i64; 2])> = None;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (i, j) = (ci.wrapping_add(di), cj.wrapping_add(dj));
                for slot in 0..SLOTS {
                    let Some(p) = chip(m, h, k, i, j, slot, seed) else { continue };
                    let dx = (x - i as f64 * s) as f32 - p.centre[0];
                    let dy = (y - j as f64 * s) as f32 - p.centre[1];
                    // which one lies on top is an integer decision
                    let rank = pcg3d([i as u32, j as u32, seed ^ slot ^ 0x7ed5_5d16])[0];
                    if rank < best && inside(h, &p, dx, dy) {
                        best = rank;
                        top = Some((p, [i as i64 * c.max as i64, j as i64 * c.max as i64]));
                    }
                }
            }
        }
        if let Some((p, corner)) = top {
            let (sn, cs) = p.azimuth.sin_cos();
            let own = palette(m)[p.colour as usize].0;
            // chips stray over the border between two beds
            let stray = [corner[0] + (best >> 24) as i64 * 2 - 256, corner[1] + ((best >> 16) & 255) as i64 * 2 - 256];
            let bed = palette(m)[patch(m, stray, seed) as usize].0;
            for q in 0..3 {
                o.colour[q] += left * (OWN * own[q] + (1.0 - OWN) * bed[q]) * p.tone;
            }
            o.height = p.thickness;
            o.slope = [cs * p.tilt[0] - sn * p.tilt[1], sn * p.tilt[0] + cs * p.tilt[1]];
            o.on_chip = true;
            return o;
        }
    }
    for q in 0..3 {
        o.colour[q] += left * FINES[q];
    }
    o
}

/// Share of the bare shale ground that shows a chip (the rest is fines).
pub fn chip_cover(h: Habit) -> f32 {
    1.0 - (-classes(h).iter().map(|c| c.lay).sum::<f32>()).exp()
}

/// Mean colour of bare shale ground: what far views draw.
pub fn mean_colour(m: Member, h: Habit) -> Rgb {
    let (c, p) = (chip_cover(h), palette_mean(m));
    [0, 1, 2].map(|q| c * p[q] + (1.0 - c) * FINES[q])
}

// ------------------------------------------------------------------ the limestone member

/// Silty lamina `k` of the middle limestone: height of its base over `k = 0` and its thickness,
/// mm. About 2 inches apart, a small fraction of an inch thick.
pub fn silt_lamina(k: i32, seed: u32) -> (f64, f32) {
    let r = pcg3d([k as u32, 0x4f50_4849, seed]);
    (k as f64 * 51.0 + (unit(r[0]) as f64 - 0.5) * 25.0, 2.5 + 5.0 * unit(r[1]))
}

/// Mean colour of the limestone's face.
pub fn limestone_mean() -> Rgb {
    let s = 5.0 / 51.0;
    [0, 1, 2].map(|q| (1.0 - s) * LIME[q] + s * LIME_SILT[q])
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [(Member, Habit); 3] =
        [(Member::LowerShale, Habit::Flake), (Member::UpperShale, Habit::Slab), (Member::UpperShale, Habit::Pencil)];

    fn all(m: Member, h: Habit, class: usize, cells: i32, seed: u32) -> Vec<Chip> {
        let mut v = Vec::new();
        for i in 0..cells {
            for j in 0..cells {
                v.extend((0..SLOTS).filter_map(|s| chip(m, h, class, i - cells / 2, j - cells / 2, s, seed)));
            }
        }
        v
    }
    fn pct(mut v: Vec<f32>, p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * p) as usize]
    }

    #[test]
    fn row_agrees_with_the_chips() {
        FORMATION.check().unwrap();
        let (row, chips) = (FORMATION.mean_rgb(), palette_mean(Member::LowerShale));
        for q in 0..3 {
            assert!((row[q] / chips[q] - 1.0).abs() < 0.03, "{row:?} against {chips:?}");
        }
        // the row's block is the chip most of the ground shows, by laid area
        let (mut v, mut area) = (Vec::new(), 0.0);
        for k in 0..5 {
            let n = 1280 / classes(Habit::Flake)[k].max as i32;
            for c in all(Member::LowerShale, Habit::Flake, k, n, 21) {
                area += c.length * c.width;
                v.push((c.length, c.length * c.width));
            }
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |p: f32| {
            let mut sum = 0.0;
            v.iter().find(|c| { sum += c.1; sum >= p * area }).unwrap().0 / 1000.0
        };
        let b = FORMATION.block;
        for (p, want) in [(0.1, b.lo), (0.5, b.mid), (0.9, b.hi)] {
            assert!((0.8..=1.25).contains(&(at(p) / want)), "{p}: {} m, row {want}", at(p));
        }
    }

    #[test]
    fn members_fill_the_band() {
        let n = 100_000;
        let mut c = [0; 3];
        for i in 0..n {
            c[member_at(THICKNESS_COTTONWOOD * i as f32 / n as f32, THICKNESS_COTTONWOOD).unwrap() as usize] += 1;
        }
        // Calkins and Butler: about 240, 80 and 100 ft of 420
        for (got, feet) in c.iter().zip([240.0, 80.0, 100.0]) {
            let t = *got as f32 / n as f32 * 420.0;
            assert!((t - feet).abs() < 2.0, "{t} ft, table {feet}");
        }
        assert_eq!(member_at(-0.1, 62.0), None);
        assert_eq!(member_at(62.0, 62.0), None);
        assert!((50.0..=75.0).contains(&THICKNESS_OLYMPUS));
    }

    #[test]
    fn slope_rule_gives_the_measured_band() {
        for (t, o) in SLOPE_TINTIC.iter().zip(SLOPE_OPHIR) {
            assert!((band_slope(*t) - o).abs() < 0.01);
        }
        let mut last = 0.0;
        for i in 0..900 {
            let s = band_slope(i as f32 * 0.1);
            assert!(s >= last && s <= i as f32 * 0.1 + 1e-3 && s < 40.0);
            last = s;
        }
    }

    #[test]
    fn pencils_have_the_measured_size() {
        // Morris and Lovering 1961: 2 to 4 inches long, 1/4 to 1/2 inch thick; their figure 8,
        // measured: length over width 2.9 to 8.3 (10 to 90%), 20 pieces over 80 mm per m2
        let v = all(Member::UpperShale, Habit::Pencil, 1, 120, 7);
        assert!(v.len() > 1000);
        let common: Vec<_> = v.iter().filter(|c| c.length > 50.0 && c.length < 102.0).collect();
        let d = pct(common.iter().map(|c| (c.width * c.thickness).sqrt()).collect(), 0.5);
        assert!((6.35..=17.0).contains(&d), "diameter {d}");
        let r = pct(v.iter().map(|c| c.length / c.width).collect(), 0.5);
        assert!((4.4..=6.0).contains(&r), "length over width {r}");
        let area = (120.0 * 0.128f32).powi(2);
        let big = v.iter().filter(|c| c.length > 80.0).count() as f32 / area
            + all(Member::UpperShale, Habit::Pencil, 0, 60, 7).len() as f32 / (60.0 * 0.256f32).powi(2);
        assert!((15.0..=30.0).contains(&big), "{big} per m2");
    }

    #[test]
    fn flakes_are_small_and_thin() {
        // shaly and papery splitting: under 10 mm; most of the cover from chips of 1 to 32 mm
        for k in 0..5 {
            for c in all(Member::LowerShale, Habit::Flake, k, 40, 3) {
                assert!(c.thickness >= 0.5 && c.thickness < 10.0 && c.thickness < c.width);
                assert!(c.length <= 256.0 && c.length >= 8.0);
            }
        }
        let c = classes(Habit::Flake);
        assert!(c[3].lay + c[4].lay > 0.8 * c.iter().map(|c| c.lay).sum::<f32>());
    }

    #[test]
    fn laid_area_is_the_classes() {
        for (m, h) in KINDS {
            let s = shape(h);
            for (k, c) in classes(h).iter().enumerate() {
                let n = 160;
                let a: f32 = all(m, h, k, n, 11).iter().map(|p| p.length * p.width * (1.0 - 0.25 * s.end * s.cut)).sum();
                let lay = a / (n as f32 * c.max).powi(2);
                assert!((lay / c.lay - 1.0).abs() < 0.10, "{h:?} {k}: {lay} for {}", c.lay);
            }
        }
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        for (m, h) in KINDS {
            for fp in [0.5f32, 20.0, 200.0] {
                let (n, mut c, mut on) = (150_000u32, [0.0f64; 3], 0);
                for i in 0..n {
                    let r = pcg3d([i, 77, 5]);
                    let s = sample(m, h, unit(r[0]) as f64 * 2e4 - 1e4, unit(r[1]) as f64 * 2e4 - 1e4, fp, 9);
                    on += s.on_chip as u32;
                    for q in 0..3 {
                        c[q] += s.colour[q] as f64 / n as f64;
                    }
                }
                let far = mean_colour(m, h);
                for q in 0..3 {
                    assert!((c[q] as f32 / far[q] - 1.0).abs() < 0.03, "{h:?} {fp} mm: {c:?} against {far:?}");
                }
                if fp < 1.0 {
                    let cover = on as f32 / n as f32;
                    assert!((cover - chip_cover(h)).abs() < 0.03, "{h:?} cover {cover}, mean {}", chip_cover(h));
                }
            }
        }
    }

    #[test]
    fn colours_stay_inside_the_measured_shale() {
        // ECOSTRESS brown and buff shale, 10 to 90% (measured-optics.md)
        for (m, h) in KINDS {
            let c = mean_colour(m, h);
            assert!((0.174..=0.366).contains(&c[0]) && (0.134..=0.307).contains(&c[1]), "{c:?}");
            assert!(c[0] / c[1] < 1.45 && c[0] / c[1] > 1.05);
            assert_eq!(palette(m).iter().map(|p| p.1).sum::<u32>(), 256);
        }
    }

    #[test]
    fn same_address_same_chip() {
        let mut other = 0;
        for i in 0..4000 {
            let f = |seed| chip(Member::UpperShale, Habit::Slab, (i % 5) as usize, i - 2000, -3 * i, 2, seed);
            assert_eq!(f(1), f(1));
            other += (f(1) != f(2)) as u32;
        }
        assert!(other > 500);
        // the address is an integer: a point on either side of zero finds its own cell
        let p = (0..1000).filter(|i| habit(Member::UpperShale, *i, -*i, 4) == Habit::Pencil).count();
        assert!((350..450).contains(&p), "{p}");
    }

    #[test]
    fn laminae_are_two_inches_apart() {
        let n = 2000;
        let (a, b) = (silt_lamina(-n, 1).0, silt_lamina(n, 1).0);
        assert!(((b - a) / (2 * n) as f64 - 51.0).abs() < 1.0);
        for k in -n..n {
            let (y, t) = silt_lamina(k, 1);
            assert!(silt_lamina(k + 1, 1).0 > y + t as f64);
        }
    }
}
