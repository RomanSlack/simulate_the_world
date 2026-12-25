//! Native common reed (Phragmites australis subsp. americanus, PHAUA7) and alkali
//! cordgrass (SPGR): where their clones stand, how many shoots, and the stem, leaves and head of
//! one shoot.
//! Numbers and sources: docs/research/species/phragmites-cordgrass.md.
//!
//! What exists comes from integers only: (plane millimetres, water depth in mm, salt in mg/l,
//! seed). Lengths and angles are floats made from the same hashes. The introduced reed
//! of today's shore is left out on purpose (ADR 0004: native plants only).

use std::f32::consts::{FRAC_2_PI, FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Reed = 0,
    Cordgrass = 1,
}
pub const KINDS: [Kind; 2] = [Kind::Reed, Kind::Cordgrass];

/// A range that is drawn from evenly; its middle is the mean.
type Range = [f32; 2];

#[derive(Clone, Copy, Debug)]
pub struct Plant {
    pub code: &'static str,
    pub name: &'static str,
    /// Thousandths of the marsh (reed) or wet saline meadow (cordgrass) inside its clones.
    pub share: u32,
    /// One clone at most per square cell this wide, and its radius, least and most (mm).
    pub cell_mm: i32,
    pub radius_mm: [i32; 2],
    /// Water over the bed (mm), driest and deepest. Negative: water table below ground.
    pub depth_mm: [i32; 2],
    /// Salt (mg/l): full stand up to, none from.
    pub salt: [i32; 2],
    /// Live and standing dead shoots per m^2 inside a clone, least and most.
    pub live: [u32; 2],
    pub dead: [u32; 2],
    /// Full height with the head (m), and what is left of a dead shoot.
    pub height_m: Range,
    pub dead_height: Range,
    pub stem_m: Range,
    pub leaves: [u32; 2],
    pub leaf_m: Range,
    pub leaf_w_m: Range,
    /// Leaf angle from the vertical (rad), and where leaves sit on the shoot (share of height).
    pub leaf_lean: Range,
    pub leaf_from: Range,
    /// Live and dead shoots with a head, thousandths.
    pub headed: [u32; 2],
    /// Heads: number, length and width of one (m), and how much of its outline is filled.
    pub heads: [u32; 2],
    pub head_m: [Range; 2],
    pub head_fill: f32,
    /// Leaves left through the winter, and on dead shoots, thousandths.
    pub winter_leaves: [u32; 2],
    pub leaf: [f32; 3],
    /// Leaf colour halfway to straw, stem, head in flower, head in seed.
    pub yellow: [f32; 3],
    pub stem: [f32; 3],
    pub head: [[f32; 3]; 2],
    /// Days of the year: first shoots, full height, first yellow, all straw.
    pub days: [f32; 4],
    /// First and last heads out.
    pub bloom: [f32; 2],
}

pub const PHAUA7: Plant = Plant {
    code: "PHAUA7",
    name: "common reed, native",
    share: 10,
    cell_mm: 100_000,
    radius_mm: [4_000, 16_000],
    depth_mm: [-600, 500],
    salt: [5_000, 26_000],
    live: [30, 60],
    dead: [10, 24],
    height_m: [1.5, 2.9],
    dead_height: [0.45, 0.95],
    stem_m: [0.005, 0.008],
    leaves: [12, 16],
    leaf_m: [0.20, 0.40],
    leaf_w_m: [0.018, 0.030],
    leaf_lean: [0.60, 1.20],
    leaf_from: [0.18, 0.88],
    headed: [610, 300],
    heads: [1, 1],
    head_m: [[0.15, 0.30], [0.04, 0.08]],
    head_fill: 0.40,
    winter_leaves: [150, 0],
    leaf: [0.111, 0.147, 0.056],
    yellow: [0.260, 0.205, 0.070],
    stem: [0.120, 0.060, 0.035],
    head: [[0.110, 0.075, 0.060], [0.200, 0.135, 0.080]],
    days: [105.0, 213.0, 228.0, 288.0],
    bloom: [205.0, 230.0],
};

pub const SPGR: Plant = Plant {
    code: "SPGR",
    name: "alkali cordgrass",
    share: 50,
    cell_mm: 40_000,
    radius_mm: [3_000, 12_000],
    depth_mm: [-600, 50],
    salt: [10_000, 30_000],
    live: [120, 260],
    dead: [50, 110],
    height_m: [0.45, 0.90],
    dead_height: [0.35, 0.90],
    stem_m: [0.0020, 0.0035],
    leaves: [4, 6],
    leaf_m: [0.15, 0.30],
    leaf_w_m: [0.0025, 0.0060],
    leaf_lean: [0.17, 0.61],
    leaf_from: [0.05, 0.60],
    headed: [300, 200],
    heads: [3, 9],
    head_m: [[0.02, 0.05], [0.003, 0.005]],
    head_fill: 0.90,
    winter_leaves: [700, 400],
    leaf: [0.111, 0.140, 0.060],
    yellow: [0.205, 0.175, 0.080],
    stem: [0.110, 0.125, 0.060],
    head: [[0.150, 0.130, 0.075], [0.240, 0.175, 0.095]],
    days: [125.0, 200.0, 245.0, 288.0],
    bloom: [185.0, 215.0],
};

pub const PLANTS: [Plant; 2] = [PHAUA7, SPGR];

/// Straw in its first winter, and after a year of sun and rain. Old shoots are a mix of both.
pub const STRAW: [[f32; 3]; 2] = [[0.295, 0.201, 0.100], [0.221, 0.159, 0.081]];
/// A tapering leaf and stem against their widest place.
const LEAF_FILL: f32 = 0.70;
const STEM_FILL: f32 = 0.80;
/// Clone edge: ragged by this share of the squared radius, over lumps this wide.
const RAGGED: i64 = 300;
const LUMP_MM: i32 = 5_000;
/// Young shoots at the rim are this short, in thousandths; full height from this far inside.
const RIM_HEIGHT: i32 = 600;
const RIM_MM: i64 = 3_000;

fn hash(a: i32, b: i32, c: u32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [a as u32, b as u32, c] {
        h = (h ^ v).wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

fn permille(h: u32) -> u32 {
    (h >> 8) % 1000
}

fn within(r: Range, h: u32) -> f32 {
    r[0] + (r[1] - r[0]) * ((h >> 8) as f32 / 16_777_215.0)
}

fn count(r: [u32; 2], h: u32) -> u32 {
    r[0] + (h >> 8) % (r[1] - r[0] + 1)
}

fn mid(r: Range) -> f32 {
    0.5 * (r[0] + r[1])
}

fn mid_u(r: [u32; 2]) -> f32 {
    0.5 * (r[0] + r[1]) as f32
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

/// Smooth lumps from -1000 to 1000, in integers.
fn lumps(x: i32, y: i32, seed: u32) -> i64 {
    let (i, j) = (x.div_euclid(LUMP_MM), y.div_euclid(LUMP_MM));
    let (u, v) = (i64::from(x.rem_euclid(LUMP_MM)), i64::from(y.rem_euclid(LUMP_MM)));
    let at = |a: i32, b: i32| i64::from(hash(i + a, j + b, 5, seed) % 2001) - 1000;
    let w = i64::from(LUMP_MM);
    ((at(0, 0) * (w - u) + at(1, 0) * u) * (w - v) + (at(0, 1) * (w - u) + at(1, 1) * u) * v) / (w * w)
}

/// Thousandths of the cells that hold a clone, in 1/1000, so that clones cover `share`:
/// share * cell^2 / (pi * mean squared radius).
fn cells_with_clone(p: &Plant) -> u32 {
    let [a, b] = p.radius_mm.map(i64::from);
    let area = 355 * (a * a + a * b + b * b) / (3 * 113);
    (i64::from(p.share) * 1000 * i64::from(p.cell_mm) * i64::from(p.cell_mm) / area) as u32
}

/// Inside a clone of this plant: how tall shoots grow here, thousandths (`RIM_HEIGHT` at its
/// rim, 1000 inside). None: no clone here, or too deep, too dry or too salty for it.
/// Ask it only on marsh (reed) or wet saline meadow (cordgrass): `share` counts those.
pub fn clone_at(kind: Kind, x_mm: i32, y_mm: i32, depth_mm: i32, salt: i32, seed: u32) -> Option<u32> {
    let p = &PLANTS[kind as usize];
    if depth_mm < p.depth_mm[0] || depth_mm > p.depth_mm[1] {
        return None;
    }
    let s = seed ^ (kind as u32 + 1).wrapping_mul(0x6c07_8965);
    let (i, j) = (x_mm.div_euclid(p.cell_mm), y_mm.div_euclid(p.cell_mm));
    if hash(i, j, 1, s) % 1_000_000 >= cells_with_clone(p) {
        return None;
    }
    // Salt shrinks the clone: its area falls to nothing at the limit.
    let vigour = (1000 * i64::from(p.salt[1] - salt) / i64::from(p.salt[1] - p.salt[0])).clamp(0, 1000);
    let [least, most] = p.radius_mm;
    let r = i64::from(least + (hash(i, j, 2, s) % (most - least + 1) as u32) as i32);
    // The ragged rim reaches at most 1.15 radii out and stays inside the cell.
    let margin = most + most * 15 / 100;
    let place = |c: u32| margin + (hash(i, j, c, s) % (p.cell_mm - 2 * margin) as u32) as i32;
    let dx = i64::from(x_mm - i * p.cell_mm - place(3));
    let dy = i64::from(y_mm - j * p.cell_mm - place(4));
    let r2 = r * r / 1000 * vigour / 1000 * (1000 + RAGGED * lumps(x_mm, y_mm, s) / 1000);
    let left = r2 - (dx * dx + dy * dy);
    // Distance to the rim, near enough: (r^2 - d^2) / 2r.
    (left > 0).then(|| (i64::from(RIM_HEIGHT) + i64::from(1000 - RIM_HEIGHT) * (left / (2 * r)).min(RIM_MM) / RIM_MM) as u32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoot {
    pub kind: Kind,
    /// Place inside its 1 m cell (mm).
    pub at_mm: [u32; 2],
    pub dead: bool,
    pub head: bool,
    /// Height when full grown (dead: what still stands), m. Multiply by `clone_at` / 1000.
    pub height_m: f32,
    pub id: u32,
}

/// All shoots of one 1 m cell inside a clone, live ones first.
pub fn shoots(cell: [i32; 2], kind: Kind, seed: u32) -> Vec<Shoot> {
    let p = &PLANTS[kind as usize];
    let s = seed ^ (kind as u32 + 1).wrapping_mul(0x6c07_8965);
    let live = count(p.live, hash(cell[0], cell[1], 21, s));
    let dead = count(p.dead, hash(cell[0], cell[1], 22, s));
    (0..live + dead)
        .map(|k| {
            let id = hash(cell[0], cell[1], 32 + k, s);
            let h = |n: u32| hash(id as i32, n as i32, 23, s);
            let old = k >= live;
            let full = within(p.height_m, h(0));
            Shoot {
                kind,
                at_mm: [h(1) % 1000, h(2) % 1000],
                dead: old,
                head: permille(h(3)) < p.headed[usize::from(old)],
                height_m: if old { full * within(p.dead_height, h(4)) } else { full },
                id,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Stem,
    Leaf,
    /// Reed: the plume. Cordgrass: one of the spikes along the top of the stem.
    Head,
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub kind: PartKind,
    /// Height of its foot on the shoot, length along itself, full width (m).
    pub from_m: f32,
    pub length_m: f32,
    pub width_m: f32,
    /// Facing (rad) and angle from the vertical (rad), the mean over its bend.
    pub azimuth: f32,
    pub lean: f32,
}

/// Shares of the height taken by the row of cordgrass spikes.
const SPIKE_ROW: Range = [0.80, 0.94];
/// A plume nods this far.
const NOD: Range = [0.10, 0.70];
const SPIKE_LEAN: Range = [0.05, 0.25];

fn head_from(kind: Kind, height: f32, long: f32, k: u32, n: u32) -> f32 {
    match kind {
        Kind::Cordgrass => height * (SPIKE_ROW[0] + (SPIKE_ROW[1] - SPIKE_ROW[0]) * (k as f32 + 0.5) / n as f32),
        _ => height - long,
    }
}

fn head_lean(kind: Kind) -> Range {
    if kind == Kind::Cordgrass { SPIKE_LEAN } else { NOD }
}

/// Stem, leaves and head of a shoot at full size on this day. `lee` is the direction the
/// prevailing wind blows to (rad): plumes nod to it and reed leaves turn toward it.
pub fn parts(s: &Shoot, day: f32, lee: f32) -> Vec<Part> {
    let p = &PLANTS[s.kind as usize];
    let h = |n: u32| hash(s.id as i32, n as i32, 41, 7);
    let first = within([0.0, TAU], h(1));
    let mut out = vec![Part { kind: PartKind::Stem, from_m: 0.0, length_m: s.height_m, width_m: within(p.stem_m, h(2)), azimuth: first, lean: within([0.0, 0.10], h(3)) }];
    let n = count(p.leaves, h(4));
    let width = within(p.leaf_w_m, h(5));
    for k in 0..n {
        let c = 16 * (k + 1);
        if permille(h(c)) >= leaves_left(s.kind, s.dead, day) {
            continue;
        }
        // Two opposite ranks up the stem; loose reed sheaths let half of the leaves swing to the lee.
        let mut azimuth = first + PI * k as f32 + within([-0.4, 0.4], h(c + 1));
        if s.kind != Kind::Cordgrass && permille(h(c + 2)) < 500 {
            azimuth = lee + within([-0.8, 0.8], h(c + 1));
        }
        out.push(Part {
            kind: PartKind::Leaf,
            from_m: s.height_m * (p.leaf_from[0] + (p.leaf_from[1] - p.leaf_from[0]) * (k as f32 + 0.5) / n as f32),
            length_m: within(p.leaf_m, h(c + 3)),
            width_m: width,
            azimuth,
            lean: within(p.leaf_lean, h(c + 4)),
        });
    }
    if s.head && permille(h(6)) < heads_out(s.kind, s.dead, day) {
        let n = count(p.heads, h(7));
        let (long, wide) = (within(p.head_m[0], h(8)), within(p.head_m[1], h(9)));
        for k in 0..n {
            out.push(Part {
                kind: PartKind::Head,
                from_m: head_from(s.kind, s.height_m, long, k, n),
                length_m: long,
                width_m: wide,
                azimuth: if s.kind == Kind::Cordgrass { first + PI * k as f32 } else { lee + within([-0.6, 0.6], h(10)) },
                lean: within(head_lean(s.kind), h(11 + k)),
            });
        }
    }
    out
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Thousandths of the leaves still on a shoot: all in summer, few after the winter.
fn leaves_left(kind: Kind, dead: bool, day: f32) -> u32 {
    let p = &PLANTS[kind as usize];
    let [winter, old] = p.winter_leaves;
    if dead {
        old
    } else if day < p.days[0] {
        winter
    } else {
        1000 - ((1000 - winter) as f32 * step(p.days[3] - 20.0, 365.0, day)) as u32
    }
}

/// Thousandths of the headed shoots whose head is out: none from spring until they bloom.
fn heads_out(kind: Kind, dead: bool, day: f32) -> u32 {
    let p = &PLANTS[kind as usize];
    if dead || day < p.days[0] { 1000 } else { (1000.0 * step(p.bloom[0], p.bloom[1], day)) as u32 }
}

/// Share of its full height a live shoot has on this day (0 to 365). Until the new shoots come
/// up, its place is held by last summer's shoot, which falls on a day of its own.
pub fn grown(s: &Shoot, day: f32) -> f32 {
    let d = PLANTS[s.kind as usize].days;
    if s.dead {
        1.0
    } else if day < d[0] {
        f32::from(u8::from(permille(hash(s.id as i32, 9, 23, 7)) as f32 >= 1000.0 * day / d[0]))
    } else {
        step(d[0], d[1], day)
    }
}

/// Mean of `grown` over all live shoots.
pub fn grown_mean(kind: Kind, day: f32) -> f32 {
    let d = PLANTS[kind as usize].days;
    if day < d[0] { 1.0 - day / d[0] } else { step(d[0], d[1], day) }
}

/// How far live shoots have turned to straw, 0 to 1 (before the new ones come up: last summer's, 1).
pub fn brown(kind: Kind, day: f32) -> f32 {
    let d = PLANTS[kind as usize].days;
    if day < d[0] { 1.0 } else { ((day - d[2]) / (d[3] - d[2])).clamp(0.0, 1.0) }
}

/// Reflectance of a part on this day. Dead shoots are from earlier years.
pub fn colour(kind: Kind, part: PartKind, dead: bool, day: f32) -> [f32; 3] {
    let p = &PLANTS[kind as usize];
    let old = mix(STRAW[0], STRAW[1], 0.5);
    let b = brown(kind, day);
    match (part, dead) {
        (PartKind::Head, true) => mix(p.head[1], old, 0.5),
        (PartKind::Head, false) if day < p.days[0] => p.head[1],
        (PartKind::Head, false) => mix(p.head[0], p.head[1], step(p.bloom[1], p.bloom[1] + 30.0, day)),
        (_, true) => old,
        (PartKind::Leaf, false) if b < 0.5 => mix(p.leaf, p.yellow, 2.0 * b),
        (PartKind::Leaf, false) => mix(p.yellow, STRAW[0], 2.0 * b - 1.0),
        (PartKind::Stem, false) => mix(p.stem, STRAW[0], b),
    }
}

/// Area a flat blade shows to a sight line `up` (rad) above the horizon, per area of the blade,
/// averaged over all facings. `slope` is the blade's angle from the horizontal (rad).
fn blade_shows(slope: f32, up: f32) -> f32 {
    if slope <= up {
        return slope.cos() * up.sin();
    }
    if up <= 0.0 {
        return FRAC_2_PI * slope.sin();
    }
    let psi = (up.tan() / slope.tan()).acos();
    slope.cos() * up.sin() * (1.0 + FRAC_2_PI * (psi.tan() - psi))
}

/// Area one part shows to that sight line (m^2).
fn shown(p: &Plant, kind: PartKind, length: f32, width: f32, lean: f32, up: f32) -> f32 {
    length
        * width
        * match kind {
            PartKind::Stem => STEM_FILL * up.cos(),
            PartKind::Leaf => LEAF_FILL * blade_shows(FRAC_PI_2 - lean, up),
            PartKind::Head => p.head_fill,
        }
}

/// Heights at which the stand is sampled, and values per range in the sums below.
const SLICES: usize = 60;
const STEPS: usize = 12;
type Layers = [(f32, [f32; 3]); SLICES];

fn top(p: &Plant) -> f32 {
    p.height_m[1] + p.leaf_m[1]
}

fn spread(layers: &mut Layers, top: f32, from: f32, long: f32, area: f32, c: [f32; 3]) {
    let cell = top / SLICES as f32;
    let (a, b) = ((from / cell) as usize, ((from + long) / cell) as usize + 1);
    for (i, l) in layers.iter_mut().enumerate().take(b).skip(a) {
        let z = i as f32 * cell;
        let part = ((from + long).min(z + cell) - from.max(z)).max(0.0) / long.max(1e-6) * area;
        l.0 += part;
        (0..3).for_each(|j| l.1[j] += part * c[j]);
    }
}

/// The far form of a clone: what a sight line `up` (rad above the horizon) meets.
#[derive(Clone, Copy, Debug)]
pub struct Far {
    /// Area shown to it per m^2 of ground (m^2).
    pub area: f32,
    /// Share of the ground hidden along it, 0 to 1.
    pub cover: f32,
    /// Mean reflectance of what it meets first, without the shade between the parts.
    pub colour: [f32; 3],
}

/// Tops hide what stands below them. At `up` = 0 all heights count alike, as at a clone's edge.
fn see(layers: &Layers, up: f32) -> Far {
    let path = if up > 0.0 { 1.0 / up.sin() } else { 0.0 };
    let (mut above, mut weight, mut sum) = (0.0f32, 0.0f32, [0.0f32; 3]);
    for (a, c) in layers.iter().rev() {
        let left = (-(above + 0.5 * a) * path).exp();
        above += a;
        weight += a * left;
        (0..3).for_each(|j| sum[j] += c[j] * left);
    }
    Far { area: above, cover: if up > 0.0 { 1.0 - (-above * path).exp() } else { 1.0 }, colour: sum.map(|c| c / weight.max(1e-9)) }
}

/// Summed from the table; no shoot is drawn.
pub fn far(kind: Kind, day: f32, up: f32) -> Far {
    let p = &PLANTS[kind as usize];
    let mut layers: Layers = [(0.0, [0.0; 3]); SLICES];
    let at = |r: Range, i: usize| r[0] + (r[1] - r[0]) * (i as f32 + 0.5) / STEPS as f32;
    let g = grown_mean(kind, day);
    for i in 0..STEPS {
        for j in 0..STEPS {
            for dead in [false, true] {
                let n = mid_u(if dead { p.dead } else { p.live }) / (STEPS * STEPS) as f32;
                let full = at(p.height_m, i) * if dead { at(p.dead_height, j) } else { 1.0 };
                // Shoots of last summer are there or not; growing ones are all there, but smaller.
                let (n, size) = if dead { (n, 1.0) } else if day < p.days[0] { (n * g, 1.0) } else { (n, g) };
                let mut add = |kind_of: PartKind, from: f32, length: f32, width: f32, lean: f32, odds: f32| {
                    let area = n * odds * size * shown(p, kind_of, length, width, lean, up);
                    spread(&mut layers, top(p), from * size, length * lean.cos() * size, area, colour(kind, kind_of, dead, day));
                };
                add(PartKind::Stem, 0.0, full, mid(p.stem_m), 0.0, 1.0);
                let left = leaves_left(kind, dead, day) as f32 / 1000.0;
                for n in p.leaves[0]..=p.leaves[1] {
                    let odds = left / (p.leaves[1] - p.leaves[0] + 1) as f32;
                    for k in 0..n {
                        let from = full * (p.leaf_from[0] + (p.leaf_from[1] - p.leaf_from[0]) * (k as f32 + 0.5) / n as f32);
                        add(PartKind::Leaf, from, mid(p.leaf_m), mid(p.leaf_w_m), at(p.leaf_lean, (5 * i + j) % STEPS), odds);
                    }
                }
                let out = p.headed[usize::from(dead)] as f32 / 1000.0 * heads_out(kind, dead, day) as f32 / 1000.0;
                for n in p.heads[0]..=p.heads[1] {
                    let odds = out / (p.heads[1] - p.heads[0] + 1) as f32;
                    for k in 0..n {
                        let long = mid(p.head_m[0]);
                        add(PartKind::Head, head_from(kind, full, long, k, n), long, mid(p.head_m[1]), at(head_lean(kind), j), odds);
                    }
                }
            }
        }
    }
    see(&layers, up)
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: i32 = 1500;

    fn stand(kind: Kind) -> Vec<Shoot> {
        cells(kind, N)
    }

    fn cells(kind: Kind, n: i32) -> Vec<Shoot> {
        (0..n).flat_map(|i| shoots([i * 7 - 3000, i * 13 + 11], kind, 5)).collect()
    }

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (n, s) = v.fold((0.0f64, 0.0f64), |(n, s), x| (n + 1.0, s + f64::from(x)));
        (s / n) as f32
    }

    /// Share of a million points, 34 by 38 m apart, that lie in a clone.
    fn share(kind: Kind, depth: i32, salt: i32) -> f32 {
        let n = (0..1000).flat_map(|j| (0..1000).map(move |i| (i * 34_011 - 9_000_000, j * 38_013 - 11_000_000))).filter(|&(x, y)| clone_at(kind, x, y, depth, salt, 3).is_some()).count();
        n as f32 / 1.0e6
    }

    #[test]
    fn clones_cover_the_measured_share() {
        // Bear River refuge: 1 % of the marsh in 1937.
        let (native, grass) = (share(Kind::Reed, 100, 1_000), share(Kind::Cordgrass, -200, 5_000));
        println!("share: reed {native:.4} cordgrass {grass:.4}");
        assert!((0.009..0.011).contains(&native), "{native}");
        assert!((grass - 0.05).abs() < 0.003);
    }

    #[test]
    fn deep_water_and_salt_keep_reed_out() {
        for (depth, salt) in [(501, 0), (-611, 0), (0, 26_000)] {
            assert_eq!(share(Kind::Reed, depth, salt), 0.0);
        }
        let (fresh, half) = (share(Kind::Reed, 0, 5_000), share(Kind::Reed, 0, 15_500));
        assert!((half / fresh - 0.5).abs() < 0.04, "{half} {fresh}");
        assert_eq!(share(Kind::Cordgrass, 100, 0), 0.0);
    }

    #[test]
    fn clones_have_the_size_of_the_table_and_a_low_rim() {
        for k in KINDS {
            let p = PLANTS[k as usize];
            let mut found = 0;
            for c in 0..40_000 {
                let (x0, y0) = (c % 200 * p.cell_mm, c / 200 * p.cell_mm);
                // Sample one cell on a 1/64 grid.
                let s = p.cell_mm / 64;
                let hits: Vec<(i32, i32, u32)> = (0..4096).filter_map(|q| clone_at(k, x0 + q % 64 * s, y0 + q / 64 * s, 0, 0, 3).map(|h| (q % 64, q / 64, h))).collect();
                if hits.is_empty() {
                    continue;
                }
                found += 1;
                let r = (hits.len() as f32 / PI).sqrt() * s as f32;
                assert!(r > 0.65 * p.radius_mm[0] as f32 && r < 1.2 * p.radius_mm[1] as f32, "{k:?} {r}");
                assert!(hits.iter().all(|h| h.0 > 0 && h.0 < 63 && h.1 > 0 && h.1 < 63 && (600..=1000).contains(&h.2)));
                if found == 1000 {
                    break;
                }
            }
            assert!(found >= 390, "{k:?} {found}");
        }
    }

    #[test]
    fn shoots_match_the_counts() {
        let per = |k: Kind| stand(k).iter().filter(|s| !s.dead).count() as f32 / N as f32;
        // Delta Marsh 44.7.
        assert!((per(Kind::Reed) - 44.7).abs() < 1.5, "{}", per(Kind::Reed));
        for k in KINDS {
            let p = PLANTS[k as usize];
            for i in 0..N {
                let c = shoots([i, -i], k, 9);
                let live = c.iter().filter(|s| !s.dead).count() as u32;
                assert!((p.live[0]..=p.live[1]).contains(&live) && (p.dead[0]..=p.dead[1]).contains(&(c.len() as u32 - live)));
            }
        }
        let live: Vec<Shoot> = stand(Kind::Reed).into_iter().filter(|s| !s.dead).collect();
        let plumed = live.iter().filter(|s| s.head).count() as f32 / live.len() as f32;
        assert!((plumed - 27.2 / 44.7).abs() < 0.01, "{plumed}");
    }

    #[test]
    fn sizes_stay_in_the_sources() {
        // Height, stem, leaf length, leaf width, leaves, head length: ranges of the table's sources.
        for (k, tall, stem, long, wide, leaves, head) in [
            (Kind::Reed, [1.0, 3.66], [0.005, 0.015], [0.10, 0.60], [0.010, 0.040], [12, 16], [0.15, 0.35]),
            (Kind::Cordgrass, [0.15, 1.0], [0.001, 0.005], [0.0, 0.305], [0.0, 0.0064], [4, 6], [0.015, 0.08]),
        ] {
            for s in stand(k).iter().filter(|s| !s.dead) {
                assert!((tall[0]..=tall[1]).contains(&s.height_m));
                let ps = parts(s, 235.0, 0.0);
                let n = ps.iter().filter(|p| p.kind == PartKind::Leaf).count();
                assert!((leaves[0]..=leaves[1]).contains(&n), "{n}");
                let heads = ps.iter().filter(|p| p.kind == PartKind::Head).count();
                assert!(if !s.head { heads == 0 } else if k == Kind::Cordgrass { (2..=10).contains(&heads) } else { heads == 1 });
                for p in ps {
                    let ok = match p.kind {
                        PartKind::Stem => (stem[0]..=stem[1]).contains(&p.width_m) && p.length_m == s.height_m,
                        PartKind::Leaf => (long[0]..=long[1]).contains(&p.length_m) && (wide[0]..=wide[1]).contains(&p.width_m) && p.from_m < s.height_m,
                        PartKind::Head => (head[0]..=head[1]).contains(&p.length_m) && p.from_m + p.length_m <= s.height_m * 1.06,
                    };
                    assert!(ok, "{k:?} {p:?}");
                }
            }
        }
        // Fish Springs, unburned, end of the season: 247, 190 and 218 cm.
        let tall = mean(stand(Kind::Reed).iter().filter(|s| !s.dead).map(|s| s.height_m));
        assert!((tall - 2.183).abs() < 0.05, "{tall}");
    }

    #[test]
    fn growth_and_colour_follow_the_year() {
        // Fish Springs: 138, 114 and 144 cm in June of 247, 190 and 218 cm at the end.
        let june = grown_mean(Kind::Reed, 166.0);
        assert!((june - 396.0 / 655.0).abs() < 0.03, "{june}");
        let red = |k: Kind, day: f32| {
            let c = far(k, day, 0.5).colour;
            c[0] / c[1]
        };
        // The native reed yellows from mid August and is plainly yellow in September.
        assert!(red(Kind::Reed, 225.0) < 1.0 && red(Kind::Reed, 258.0) > 1.15, "{} {}", red(Kind::Reed, 225.0), red(Kind::Reed, 258.0));
        for k in KINDS {
            assert!(red(k, 195.0) < 1.0 && red(k, 15.0) > 1.3, "{k:?} {} {}", red(k, 195.0), red(k, 15.0));
            // No jump at New Year.
            let (a, b) = (far(k, 365.0, 0.1), far(k, 0.0, 0.1));
            assert!((a.area / b.area - 1.0).abs() < 2e-3 && (0..3).all(|j| (a.colour[j] / b.colour[j] - 1.0).abs() < 0.01), "{a:?} {b:?}");
        }
    }

    #[test]
    fn same_address_same_plants() {
        for k in KINDS {
            assert_eq!(shoots([-41, 977], k, 5), shoots([-41, 977], k, 5));
            assert_ne!(shoots([-41, 977], k, 5), shoots([-40, 977], k, 5));
            assert_ne!(shoots([-41, 977], k, 5), shoots([-41, 977], k, 6));
            let row = |seed: u32| (0..20_000).map(|i| clone_at(k, i * 911, i * 37, 0, 0, seed)).collect::<Vec<_>>();
            assert_eq!(row(3), row(3));
            assert_ne!(row(3), row(4));
        }
    }

    #[test]
    fn blade_projection_is_the_mean_over_all_facings() {
        for (slope, up) in [(0.4f32, 0.1f32), (0.9, 0.5), (0.5, 0.9), (1.4, 0.02), (1.0, 1.5)] {
            let n = 100_000;
            let sum: f64 = (0..n).map(|i| f64::from((slope.cos() * up.sin() + slope.sin() * up.cos() * (TAU * i as f32 / n as f32).cos()).abs())).sum();
            assert!((sum / f64::from(n) / f64::from(blade_shows(slope, up)) - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn far_form_is_the_mean_of_the_near_form() {
        for k in KINDS {
            let (p, near) = (&PLANTS[k as usize], cells(k, 1000));
            for day in [15.0, 166.0, 201.0, 257.0] {
                for degrees in [0.0f32, 5.0, 90.0] {
                    let up = degrees.to_radians();
                    let mut layers: Layers = [(0.0, [0.0; 3]); SLICES];
                    for s in &near {
                        let g = grown(s, day);
                        for q in parts(s, day, 1.0).iter().filter(|_| g > 0.0) {
                            let area = g * shown(p, q.kind, q.length_m, q.width_m, q.lean, up) / 1000.0;
                            spread(&mut layers, top(p), q.from_m * g, q.length_m * q.lean.cos() * g, area, colour(k, q.kind, s.dead, day));
                        }
                    }
                    let (a, b) = (see(&layers, up), far(k, day, up));
                    assert!((a.area / b.area - 1.0).abs() < 0.03 && (a.cover / b.cover - 1.0).abs() < 0.03, "{k:?} day {day} at {degrees}: {a:?} {b:?}");
                    for j in 0..3 {
                        assert!((a.colour[j] / b.colour[j] - 1.0).abs() < 0.03, "{k:?} day {day} at {degrees}: {a:?} {b:?}");
                    }
                    println!("{:6} day {day:3} up {degrees:2}: area {:.2} cover {:.3} colour {:.3} {:.3} {:.3}", p.code, b.area, b.cover, b.colour[0], b.colour[1], b.colour[2]);
                }
            }
        }
    }
}
