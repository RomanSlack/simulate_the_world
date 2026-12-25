//! Broadleaf cattail (TYLA), hardstem bulrush (SCAC3) and alkali bulrush (BOMA7): which plant
//! stands at which water depth, how many shoots, and the blades, stems and heads of one shoot.
//! Numbers and sources: docs/research/species/cattail-bulrush.md.
//!
//! What exists comes from integers only: (plane millimetres, water depth in mm, salt in mg/l,
//! seed). Lengths and angles are floats made from the same hashes. The day of the year changes
//! only size and colour, never which plants exist.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cattail = 0,
    Hardstem = 1,
    Alkali = 2,
}
pub const KINDS: [Kind; 3] = [Kind::Cattail, Kind::Hardstem, Kind::Alkali];

/// A range that is drawn from evenly; its middle is the mean.
type Range = [f32; 2];

#[derive(Clone, Copy, Debug)]
pub struct Emergent {
    pub code: &'static str,
    pub name: &'static str,
    /// Growing season water over the bed (mm): driest, best, deepest. Negative: water table below ground.
    pub depth_mm: [i32; 3],
    /// Salt (mg/l): full vigour from, full vigour to, none beyond.
    pub salt: [i32; 3],
    /// Vigour in fresh water, thousandths (alkali bulrush gives way to the others there).
    pub fresh: i32,
    /// Live and standing dead shoots per m^2 in a closed stand, least and most.
    pub live: [u32; 2],
    pub dead: [u32; 2],
    /// Full height of a live shoot over the bed (m), and what is left of a dead one.
    pub height_m: Range,
    pub dead_height: Range,
    /// Green and dead leaves on a live shoot.
    pub leaves: [u32; 2],
    pub old_leaves: [u32; 2],
    /// Leaf width, and stem thickness at the base (m).
    pub leaf_w_m: Range,
    pub stem_m: Range,
    /// Turns of a leaf about its own axis (rad per m of leaf).
    pub twist: Range,
    /// Live and dead shoots that carry a head, thousandths.
    pub headed: [u32; 2],
    /// Head length and thickness (m).
    pub head_m: [Range; 2],
    pub green: [f32; 3],
    pub head: [f32; 3],
    /// Days of the year: first shoots, full height, first browning, all brown.
    pub days: [f32; 4],
}

pub const TYLA: Emergent = Emergent {
    code: "TYLA",
    name: "broadleaf cattail",
    depth_mm: [-100, 220, 750],
    salt: [0, 4_000, 11_300],
    fresh: 1000,
    live: [10, 32],
    dead: [8, 20],
    height_m: [1.5, 2.7],
    dead_height: [0.55, 0.90],
    leaves: [7, 9],
    old_leaves: [4, 5],
    leaf_w_m: [0.010, 0.020],
    stem_m: [0.007, 0.011],
    twist: [3.4, 5.5],
    headed: [80, 120],
    head_m: [[0.11, 0.19], [0.020, 0.032]],
    green: [0.086, 0.117, 0.061],
    head: [0.095, 0.050, 0.025],
    days: [100.0, 182.0, 240.0, 298.0],
};

pub const SCAC3: Emergent = Emergent {
    code: "SCAC3",
    name: "hardstem bulrush",
    depth_mm: [-100, 600, 1500],
    salt: [0, 5_000, 15_000],
    fresh: 1000,
    live: [38, 59],
    dead: [56, 80],
    height_m: [1.6, 3.0],
    dead_height: [0.50, 0.95],
    leaves: [0, 0],
    old_leaves: [0, 0],
    leaf_w_m: [0.0, 0.0],
    stem_m: [0.008, 0.014],
    twist: [0.0, 0.0],
    headed: [600, 350],
    head_m: [[0.04, 0.08], [0.025, 0.045]],
    green: [0.062, 0.088, 0.046],
    head: [0.140, 0.085, 0.045],
    days: [110.0, 191.0, 253.0, 309.0],
};

pub const BOMA7: Emergent = Emergent {
    code: "BOMA7",
    name: "alkali bulrush",
    depth_mm: [-300, 50, 500],
    salt: [3_000, 7_000, 22_000],
    fresh: 100,
    live: [60, 140],
    dead: [25, 55],
    height_m: [0.6, 1.4],
    dead_height: [0.35, 0.85],
    leaves: [3, 6],
    old_leaves: [0, 1],
    leaf_w_m: [0.007, 0.012],
    stem_m: [0.006, 0.010],
    twist: [0.0, 0.5],
    headed: [550, 250],
    head_m: [[0.020, 0.035], [0.020, 0.035]],
    green: [0.111, 0.140, 0.052],
    head: [0.210, 0.135, 0.070],
    days: [115.0, 181.0, 232.0, 288.0],
};

pub const EMERGENTS: [Emergent; 3] = [TYLA, SCAC3, BOMA7];

/// Straw in its first winter, and after a year of sun and rain. Old shoots are a mix of both.
pub const STRAW: [[f32; 3]; 2] = [[0.295, 0.201, 0.100], [0.221, 0.159, 0.081]];
/// A new clone covers 54 to 58 m^2 after two summers: cells 7.5 m wide.
const CLONE_MM: i32 = 7_500;
/// Muskrat houses: one cell of 100 m in two has one, where the water is deep enough to swim.
const HOUSE_CELL_MM: i32 = 100_000;
const HOUSE_SHARE: u32 = 500;
pub const HOUSE_MIN_DEPTH_MM: i32 = 300;
/// House radius, cleared water around it (its outer radius, least and most), feeding range (mm).
pub const HOUSE_R_MM: i32 = 750;
pub const CLEAR_R_MM: [i32; 2] = [2_600, 4_400];
pub const FEED_R_MM: i32 = 15_000;

fn hash(a: i32, b: i32, c: u32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [a as u32, b as u32, c] {
        h = (h ^ v).wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_215.0
}

fn within(r: Range, h: u32) -> f32 {
    r[0] + (r[1] - r[0]) * unit(h)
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

/// How well a plant does at this depth and salt, 0 to 1000.
pub fn vigour(kind: Kind, depth_mm: i32, salt: i32) -> i32 {
    let e = &EMERGENTS[kind as usize];
    let [dry, best, deep] = e.depth_mm;
    if depth_mm <= dry || depth_mm >= deep {
        return 0;
    }
    let d = if depth_mm < best { 1000 * (depth_mm - dry) / (best - dry) } else { 1000 * (deep - depth_mm) / (deep - best) };
    let [from, to, none] = e.salt;
    let s = if salt < from {
        e.fresh + (1000 - e.fresh) * salt.max(0) / from.max(1)
    } else if salt <= to {
        1000
    } else {
        (1000 * (none - salt) / (none - to)).max(0)
    };
    d * s / 1000
}

/// The plant that holds this spot. Clones a few metres wide shift the borders between the belts.
pub fn kind_at(x_mm: i32, y_mm: i32, depth_mm: i32, salt: i32, seed: u32) -> Option<Kind> {
    let (cx, cy) = (x_mm.div_euclid(CLONE_MM), y_mm.div_euclid(CLONE_MM));
    let mut near = (i64::MAX, 0u32);
    for j in cy - 1..=cy + 1 {
        for i in cx - 1..=cx + 1 {
            let h = hash(i, j, 1, seed);
            let px = i64::from(i) * i64::from(CLONE_MM) + i64::from(h % CLONE_MM as u32) - i64::from(x_mm);
            let py = i64::from(j) * i64::from(CLONE_MM) + i64::from(hash(i, j, 2, seed) % CLONE_MM as u32) - i64::from(y_mm);
            near = near.min((px * px + py * py, h));
        }
    }
    KINDS
        .into_iter()
        .map(|k| (vigour(k, depth_mm, salt), k))
        .filter(|&(v, _)| v > 0)
        .max_by_key(|&(v, k)| (v + (hash(near.1 as i32, k as i32, 3, seed) % 300) as i32, k as u32))
        .map(|(_, k)| k)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muskrat {
    None,
    House,
    Water,
    /// Eaten thin: this many of 1000 shoots are left.
    Thinned(u32),
}

/// What muskrats left of the stand here.
pub fn muskrat(x_mm: i32, y_mm: i32, depth_mm: i32, seed: u32) -> Muskrat {
    if depth_mm < HOUSE_MIN_DEPTH_MM {
        return Muskrat::None;
    }
    let (i, j) = (x_mm.div_euclid(HOUSE_CELL_MM), y_mm.div_euclid(HOUSE_CELL_MM));
    if (hash(i, j, 11, seed) >> 8) % 1000 >= HOUSE_SHARE {
        return Muskrat::None;
    }
    // The feeding range stays inside the cell.
    let place = |s: u32| FEED_R_MM + (hash(i, j, s, seed) % (HOUSE_CELL_MM - 2 * FEED_R_MM) as u32) as i32;
    let dx = i64::from(x_mm - i * HOUSE_CELL_MM - place(12));
    let dy = i64::from(y_mm - j * HOUSE_CELL_MM - place(13));
    let d2 = dx * dx + dy * dy;
    let clear = CLEAR_R_MM[0] + (hash(i, j, 14, seed) % (CLEAR_R_MM[1] - CLEAR_R_MM[0] + 1) as u32) as i32;
    let sq = |r: i32| i64::from(r) * i64::from(r);
    if d2 < sq(HOUSE_R_MM) {
        Muskrat::House
    } else if d2 < sq(clear) {
        Muskrat::Water
    } else if d2 < sq(FEED_R_MM) {
        Muskrat::Thinned((1000 * (d2 - sq(clear)) / (sq(FEED_R_MM) - sq(clear))) as u32)
    } else {
        Muskrat::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoot {
    pub kind: Kind,
    /// Place inside its 1 m cell (mm).
    pub at_mm: [u32; 2],
    pub dead: bool,
    pub head: bool,
    /// Height over the bed when full grown (dead: what still stands), m.
    pub height_m: f32,
    /// Direction the first leaf faces (rad).
    pub azimuth: f32,
    pub id: u32,
}

/// All shoots of one 1 m cell of a closed stand, live ones first. Keep a shoot where its own
/// `kind_at` agrees, `thin` holds and `muskrat` leaves it.
pub fn shoots(cell: [i32; 2], kind: Kind, seed: u32) -> Vec<Shoot> {
    let e = &EMERGENTS[kind as usize];
    let s = seed ^ (kind as u32 + 1).wrapping_mul(0x6c07_8965);
    let live = count(e.live, hash(cell[0], cell[1], 21, s));
    let dead = count(e.dead, hash(cell[0], cell[1], 22, s));
    (0..live + dead)
        .map(|k| {
            let id = hash(cell[0], cell[1], 32 + k, s);
            let h = |n: u32| hash(id as i32, n as i32, 23, s);
            let old = k >= live;
            let full = within(e.height_m, h(0));
            Shoot {
                kind,
                at_mm: [h(1) % 1000, h(2) % 1000],
                dead: old,
                head: (h(3) >> 8) % 1000 < e.headed[usize::from(old)],
                height_m: if old { full * within(e.dead_height, h(4)) } else { full },
                azimuth: unit(h(5)) * std::f32::consts::TAU,
                id,
            }
        })
        .collect()
}

/// Whether a shoot survives at the edge of its range: thins out over the last quarter of vigour.
pub fn thin(shoot: u32, vigour: i32) -> bool {
    ((shoot >> 8) % 1000) as i32 <= vigour * 4
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// Flat strap (cattail) or keeled leaf (alkali bulrush).
    Leaf,
    /// Round stem; three-sided in alkali bulrush.
    Stem,
    /// Cattail spike: a cylinder with blunt round ends. Bulrush: the cluster of spikelets.
    Head,
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub kind: PartKind,
    /// Height of its foot on the shoot, length, full width (m).
    pub from_m: f32,
    pub length_m: f32,
    pub width_m: f32,
    /// Facing (rad), lean from vertical (rad), twist over the whole length (rad).
    pub azimuth: f32,
    pub lean: f32,
    pub twist: f32,
    pub dead: bool,
    /// Where it is broken (share of its length) and how far it hangs over (rad).
    pub broken: Option<[f32; 2]>,
}

/// Leaf `k` counted from the innermost, as a share of the shoot's height.
fn leaf_share(kind: Kind, k: u32) -> f32 {
    match kind {
        Kind::Cattail => 1.0 - 0.05 * k as f32,
        // Stem leaves sit along the lower two thirds and stay under 0.4 m.
        _ => 0.30 - 0.02 * k as f32,
    }
}
/// Dead leaves at the foot of a live cattail, share of its height.
const OLD_LEAF: Range = [0.35, 0.75];
/// Mean width of a tapering leaf and stem against its widest place.
const LEAF_FILL: f32 = 0.86;
const STEM_FILL: f32 = 0.78;

pub fn parts(s: &Shoot) -> Vec<Part> {
    let e = &EMERGENTS[s.kind as usize];
    let h = |n: u32| hash(s.id as i32, n as i32, 41, 7);
    let mut out = Vec::new();
    // Live stems stand straight; dead ones lean, and two in three have snapped.
    let snap = |n: u32| (s.dead && (h(n) >> 8) % 1000 < 650).then(|| [within([0.28, 0.78], h(n + 1)), within([1.4, 2.7], h(n + 2))]);
    let lean = if s.dead { within([0.03, 0.45], h(1)) } else { within([0.01, 0.12], h(1)) };
    let width = within(e.leaf_w_m, h(2));
    let green = count(e.leaves, h(3));
    let old = if s.dead { 0 } else { count(e.old_leaves, h(4)) };
    for k in 0..green + if e.leaves[1] > 0 { old } else { 0 } {
        let n = 16 * (k + 1);
        let fallen = k >= green;
        let share = if fallen { within(OLD_LEAF, h(n)) * if s.kind == Kind::Cattail { 1.0 } else { 0.4 } } else { leaf_share(s.kind, k) * within([0.95, 1.05], h(n)) };
        let length = s.height_m * share;
        out.push(Part {
            kind: PartKind::Leaf,
            from_m: if s.kind == Kind::Cattail { 0.0 } else { s.height_m * 0.66 * (1.0 - k as f32 / (green + old) as f32) },
            length_m: length,
            width_m: width,
            // Two opposite ranks (cattail), three (sedges).
            azimuth: s.azimuth + k as f32 * if s.kind == Kind::Cattail { std::f32::consts::PI } else { 2.094 } + within([-0.35, 0.35], h(n + 1)),
            lean: lean + if s.kind == Kind::Cattail { within([0.0, 0.03], h(n + 2)) * k as f32 } else { within([0.25, 0.7], h(n + 2)) },
            twist: within(e.twist, h(n + 3)) * length,
            dead: s.dead || fallen,
            broken: if fallen { Some([within([0.2, 0.6], h(n + 4)), within([1.4, 2.7], h(n + 5))]) } else { snap(n + 6) },
        });
    }
    let stem = within(e.stem_m, h(5));
    let (long, thick) = (within(e.head_m[0], h(6)), within(e.head_m[1], h(7)));
    if s.head || s.kind != Kind::Cattail {
        out.push(Part { kind: PartKind::Stem, from_m: 0.0, length_m: s.height_m, width_m: stem, azimuth: s.azimuth, lean, twist: 0.0, dead: s.dead, broken: if s.head { None } else { snap(8) } });
    }
    if s.head {
        // The thin male tip above the cattail's spike is 8 to 13 cm of bare stalk once it has shed.
        let above = if s.kind == Kind::Cattail { 0.10 } else { 0.0 };
        out.push(Part { kind: PartKind::Head, from_m: s.height_m - above - long, length_m: long, width_m: thick, azimuth: s.azimuth, lean, twist: 0.0, dead: s.dead, broken: None });
    }
    out
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of its full height a live shoot has on this day (0 to 365). Until the new shoots come
/// up, its place is held by last summer's shoot, which falls on a day of its own.
pub fn grown(s: &Shoot, day: f32) -> f32 {
    let d = EMERGENTS[s.kind as usize].days;
    if s.dead {
        1.0
    } else if day < d[0] {
        f32::from(u8::from(unit(hash(s.id as i32, 9, 23, 7)) >= day / d[0]))
    } else {
        step(d[0], d[1], day)
    }
}

/// Mean of `grown` over all live shoots.
pub fn grown_mean(kind: Kind, day: f32) -> f32 {
    let d = EMERGENTS[kind as usize].days;
    if day < d[0] { 1.0 - day / d[0] } else { step(d[0], d[1], day) }
}

/// How brown live shoots are on this day, 0 to 1 (before the new ones come up: last summer's, 1).
pub fn brown(kind: Kind, day: f32) -> f32 {
    let d = EMERGENTS[kind as usize].days;
    if day < d[0] { 1.0 } else { step(d[2], d[3], day) }
}

/// Reflectance of a leaf, stem or head on this day. Dead shoots are from earlier years.
pub fn colour(kind: Kind, part: PartKind, dead: bool, day: f32) -> [f32; 3] {
    let e = &EMERGENTS[kind as usize];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t);
    match (part, dead) {
        (PartKind::Head, false) => e.head,
        (PartKind::Head, true) => mix(e.head, STRAW[0], 0.7),
        (_, true) => mix(STRAW[0], STRAW[1], 0.5),
        (_, false) => mix(e.green, STRAW[0], brown(kind, day)),
    }
}

/// Width seen from the side, averaged over all facings: a flat blade shows 2/pi of its width.
fn shown(p: PartKind) -> f32 {
    match p {
        PartKind::Leaf => LEAF_FILL * std::f32::consts::FRAC_2_PI,
        PartKind::Stem => STEM_FILL,
        PartKind::Head => 0.95,
    }
}

/// Heights at which the stand is sampled, and values per range in the sums below.
const SLICES: usize = 60;
const STEPS: usize = 12;

/// The far form: area shown to the side (m^2 per m^2 of ground, closed stand) and the mean colour
/// seen from `elevation` (rad) above the horizon, where the tops hide what is below them. At 0
/// all heights count alike, as at the edge of a stand. Summed from the table, no shoot is drawn.
pub fn far_mean(kind: Kind, day: f32, elevation: f32) -> (f32, [f32; 3]) {
    let e = &EMERGENTS[kind as usize];
    let top = e.height_m[1] * 1.06;
    let mut layers = [(0.0f32, [0.0f32; 3]); SLICES];
    let at = |r: Range, i: usize| r[0] + (r[1] - r[0]) * (i as f32 + 0.5) / STEPS as f32;
    for i in 0..STEPS {
        for j in 0..STEPS {
            for dead in [false, true] {
                let n = mid_u(if dead { e.dead } else { e.live }) / (STEPS * STEPS) as f32;
                let full = at(e.height_m, i) * if dead { at(e.dead_height, j) } else { 1.0 };
                // Shoots of last summer are there or not; growing ones are all there, but shorter.
                let (n, size) = if dead { (n, full) } else if day < e.days[0] { (n * grown_mean(kind, day), full) } else { (n, full * grown_mean(kind, day)) };
                let mut add = |from: f32, long: f32, area: f32, part: PartKind, old: bool| {
                    spread(&mut layers, top, from, long, n * area, colour(kind, part, dead || old, day));
                };
                let leaf = mid(e.leaf_w_m) * shown(PartKind::Leaf);
                let cat = kind == Kind::Cattail;
                for green in e.leaves[0]..=e.leaves[1] {
                    let old = if dead || green == 0 { [0, 0] } else { e.old_leaves };
                    let odds = 1.0 / ((e.leaves[1] - e.leaves[0] + 1) * (old[1] - old[0] + 1)) as f32;
                    for fallen in old[0]..=old[1] {
                        for k in 0..green + fallen {
                            let share = if k < green { leaf_share(kind, k) } else { at(OLD_LEAF, j) * if cat { 1.0 } else { 0.4 } };
                            let from = if cat { 0.0 } else { size * 0.66 * (1.0 - k as f32 / (green + fallen) as f32) };
                            add(from, size * share, size * share * leaf * odds, PartKind::Leaf, k >= green);
                        }
                    }
                }
                let headed = e.headed[usize::from(dead)] as f32 / 1000.0;
                add(0.0, size, size * mid(e.stem_m) * shown(PartKind::Stem) * if cat { headed } else { 1.0 }, PartKind::Stem, false);
                let long = mid(e.head_m[0]) * size / full;
                add(size - long - if cat { 0.10 } else { 0.0 }, long, headed * long * mid(e.head_m[1]) * shown(PartKind::Head), PartKind::Head, false);
            }
        }
    }
    see(&layers, elevation)
}

fn spread(layers: &mut [(f32, [f32; 3]); SLICES], top: f32, from: f32, long: f32, area: f32, c: [f32; 3]) {
    let cell = top / SLICES as f32;
    for (i, l) in layers.iter_mut().enumerate() {
        let z = i as f32 * cell;
        let part = ((from + long).min(z + cell) - from.max(z)).max(0.0) / long.max(1e-6) * area;
        l.0 += part;
        (0..3).for_each(|j| l.1[j] += part * c[j]);
    }
}

/// Upright blades hide what stands below them by their side area times the tangent of the elevation's complement.
fn see(layers: &[(f32, [f32; 3]); SLICES], elevation: f32) -> (f32, [f32; 3]) {
    let cot = if elevation > 0.0 { 1.0 / elevation.tan() } else { 0.0 };
    let (mut above, mut weight, mut sum) = (0.0f32, 0.0f32, [0.0f32; 3]);
    for (a, c) in layers.iter().rev() {
        let left = (-(above + 0.5 * a) * cot).exp();
        above += a;
        weight += a * left;
        (0..3).for_each(|j| sum[j] += c[j] * left);
    }
    (above, sum.map(|c| c / weight.max(1e-9)))
}

/// Share of a horizontal sight line that meets the stand within `run_m`, for a stand this high.
pub fn cover_side(area: f32, height_m: f32, run_m: f32) -> f32 {
    1.0 - (-area * run_m / height_m).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: i32 = 1500;

    fn stand(kind: Kind) -> Vec<Shoot> {
        (0..N).flat_map(|i| shoots([i * 7 - 3000, i * 13 + 11], kind, 5)).collect()
    }

    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (n, s) = v.fold((0.0f64, 0.0f64), |(n, s), x| (n + 1.0, s + f64::from(x)));
        (s / n) as f32
    }

    #[test]
    fn shoots_per_square_metre_match_the_counts() {
        let per = |k: Kind, dead: bool| stand(k).iter().filter(|s| s.dead == dead).count() as f32 / N as f32;
        // Monotypic cattail 21 per m^2 (Grace and Wetzel); hardstem at Bear River 48 green, 68 dead (Bray).
        assert!((per(Kind::Cattail, false) - 21.0).abs() < 1.0);
        assert!((per(Kind::Hardstem, false) - 48.2).abs() < 1.5);
        assert!((per(Kind::Hardstem, true) - 68.1).abs() < 1.5);
        for k in KINDS {
            for i in 0..N {
                let c = shoots([i, -i], k, 9);
                let live = c.iter().filter(|s| !s.dead).count() as u32;
                let e = EMERGENTS[k as usize];
                assert!((e.live[0]..=e.live[1]).contains(&live) && (e.dead[0]..=e.dead[1]).contains(&(c.len() as u32 - live)));
            }
        }
    }

    #[test]
    fn heights_widths_and_heads_stay_in_the_sources() {
        for (k, tall, wide, thick) in [(Kind::Cattail, [1.0, 3.0], [0.006, 0.029], [0.018, 0.050]), (Kind::Hardstem, [1.0, 3.0], [0.0, 0.0], [0.0, 0.1]), (Kind::Alkali, [0.4, 1.5], [0.007, 0.012], [0.0, 0.1])] {
            for s in stand(k) {
                assert!(s.dead || (tall[0]..=tall[1]).contains(&s.height_m), "{s:?}");
                for p in parts(&s) {
                    match p.kind {
                        PartKind::Leaf => assert!((wide[0]..=wide[1]).contains(&p.width_m)),
                        PartKind::Head => {
                            assert!((thick[0]..=thick[1]).contains(&p.width_m) && p.from_m > 0.0 && p.from_m + p.length_m <= s.height_m + 1e-4);
                        }
                        PartKind::Stem => assert!((0.005..=0.02).contains(&p.width_m)),
                    }
                    assert!(p.length_m <= s.height_m * 1.06);
                }
            }
        }
        let cat = stand(Kind::Cattail);
        let width = mean(cat.iter().flat_map(parts).filter(|p| p.kind == PartKind::Leaf).map(|p| p.width_m));
        assert!((width - 0.01505).abs() < 0.0005, "{width}");
        let heads: Vec<Part> = cat.iter().flat_map(parts).filter(|p| p.kind == PartKind::Head).collect();
        let ratio = mean(heads.iter().map(|p| p.length_m)) / mean(heads.iter().map(|p| p.width_m));
        assert!((5.0..7.0).contains(&ratio), "{ratio}");
    }

    #[test]
    fn cattail_leaves_by_count_and_twist() {
        let live: Vec<Shoot> = stand(Kind::Cattail).into_iter().filter(|s| !s.dead).collect();
        let leaves = |s: &Shoot, dead: bool| parts(s).iter().filter(|p| p.kind == PartKind::Leaf && p.dead == dead).count() as f32;
        let green = mean(live.iter().map(|s| leaves(s, false)));
        let all = green + mean(live.iter().map(|s| leaves(s, true)));
        // Dickerman: 7.5 and 9.1 green leaves, 12.3 and 13.6 in all, in two summers.
        assert!((7.5..=9.1).contains(&green) && (12.3..=13.6).contains(&all), "{green} {all}");
        // Zhao et al.: 675 degrees on 2.63 m, standard deviation 160.
        let per_m = mean(live.iter().flat_map(parts).filter(|p| p.kind == PartKind::Leaf).map(|p| p.twist / p.length_m)).to_degrees();
        assert!((per_m - 674.9 / 2.628).abs() < 6.0, "{per_m}");
    }

    #[test]
    fn belts_follow_the_water() {
        let share = |k: Kind, depth: i32, salt: i32| (0..4000).filter(|&i| kind_at(i * 3_700, i * 1_900, depth, salt, 3) == Some(k)).count() as f32 / 4000.0;
        let fresh = 600;
        assert!(share(Kind::Cattail, 220, fresh) > 0.95);
        assert!(share(Kind::Cattail, 800, fresh) == 0.0 && share(Kind::Hardstem, 800, fresh) == 1.0);
        let border = share(Kind::Cattail, 380, fresh);
        assert!((0.3..0.7).contains(&border), "{border}");
        assert!(share(Kind::Alkali, 50, fresh) < 0.15 && share(Kind::Alkali, 0, fresh) < 0.4);
        assert!(share(Kind::Alkali, 50, 7_000) > 0.6 && share(Kind::Alkali, 0, 12_000) == 1.0);
        assert!(KINDS.iter().all(|&k| share(k, 1_600, fresh) == 0.0));
    }

    #[test]
    fn muskrats_open_a_little_of_the_deep_marsh() {
        let (mut clear, mut lost, mut n) = (0.0, 0.0, 0.0);
        for j in 0..1200 {
            for i in 0..1200 {
                n += 1.0;
                match muskrat(i * 1_013, j * 1_009, 500, 8) {
                    Muskrat::House | Muskrat::Water => (clear, lost) = (clear + 1.0, lost + 1.0),
                    Muskrat::Thinned(left) => lost += 1.0 - f64::from(left) / 1000.0,
                    Muskrat::None => {}
                }
            }
        }
        // Half a house per hectare: mean cleared disc 39 m^2, thinning about half of the rest.
        assert!((0.0010..0.0030).contains(&(clear / n)), "{}", clear / n);
        assert!((0.012..0.026).contains(&(lost / n)), "{}", lost / n);
        assert!((0..500).all(|i| muskrat(i * 997, i * 499, 200, 8) == Muskrat::None));
    }

    #[test]
    fn same_address_same_shoots() {
        for k in KINDS {
            assert_eq!(shoots([-41, 977], k, 5), shoots([-41, 977], k, 5));
            assert_ne!(shoots([-41, 977], k, 5), shoots([-40, 977], k, 5));
            assert_ne!(shoots([-41, 977], k, 5), shoots([-41, 977], k, 6));
        }
    }

    #[test]
    fn far_form_is_the_mean_of_the_near_form() {
        for k in KINDS {
            let near = stand(k);
            let top = EMERGENTS[k as usize].height_m[1] * 1.06;
            for day in [15.0, 105.0, 135.0, 176.0, 201.0, 265.0, 330.0] {
                let mut layers = [(0.0f32, [0.0f32; 3]); SLICES];
                for s in &near {
                    let g = grown(s, day);
                    for p in parts(s).iter().filter(|_| g > 0.0) {
                        let long = p.length_m * g;
                        let from = if p.kind == PartKind::Head { p.from_m - s.height_m * (1.0 - g) + p.length_m * (1.0 - g) } else { p.from_m * g };
                        spread(&mut layers, top, from, long, long * p.width_m * shown(p.kind) / N as f32, colour(k, p.kind, p.dead, day));
                    }
                }
                for degrees in [0.0f32, 5.0, 30.0] {
                    let (a, c) = see(&layers, degrees.to_radians());
                    let (far, tint) = far_mean(k, day, degrees.to_radians());
                    assert!((a / far - 1.0).abs() < 0.03, "{k:?} day {day}: {a} {far}");
                    for j in 0..3 {
                        assert!((c[j] / tint[j] - 1.0).abs() < 0.03, "{k:?} day {day} at {degrees}: {c:?} {tint:?}");
                    }
                    println!("{:5} day {day:3} from {degrees:2}: area {far:.2} colour {:.3} {:.3} {:.3}", EMERGENTS[k as usize].code, tint[0], tint[1], tint[2]);
                }
            }
        }
    }

    #[test]
    fn year_runs_from_straw_to_green_to_straw() {
        for k in KINDS {
            let ratio = |day| {
                let (_, c) = far_mean(k, day, 0.1);
                c[1] / c[0]
            };
            assert!(grown_mean(k, 200.0) == 1.0 && brown(k, 320.0) == 1.0 && brown(k, 200.0) == 0.0);
            assert!(ratio(15.0) < 0.75 && ratio(200.0) > 0.9 && ratio(200.0) > ratio(285.0));
            // No jump at New Year.
            let ((a, c), (b, d)) = (far_mean(k, 365.0, 0.1), far_mean(k, 0.0, 0.1));
            assert!((a / b - 1.0).abs() < 1e-3 && (0..3).all(|j| (c[j] / d[j] - 1.0).abs() < 1e-3));
        }
    }
}
