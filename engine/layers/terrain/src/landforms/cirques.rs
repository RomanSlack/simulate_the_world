//! Glacial cirques below the survey's 32 m: plucked headwalls and scoured floors.
//!
//! The bowl itself is in the survey. Two processes add what is finer (docs/research/landforms/cirques.md):
//! - **Floor:** ice ground the up-ice side of every bump smooth and pulled joint blocks off its
//!   down-ice side. Rounded, elongated humps at 16, 8, 4 and 2 m cells, all along one ice direction,
//!   with a scour hollow between them that holds the small basins behind rock lips.
//! - **Headwall:** joint blocks fell out one by one. Every block leans back from the fall and drops
//!   to the next, so the fall is kept but is spent in risers.
//!
//! Hash stream 7 x 256.
#[path = "site.rs"]
pub mod site;
use site::{COARSE, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 7 * 256;

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Turned lattices, one per level, so that no two levels line up and none follows the planet's grid:
/// (a, b, c) with a^2 + b^2 = c^2, exact in whole numbers.
const TURN: [(i32, i32, i32); 7] = [(24, 7, 25), (4, 3, 5), (12, 5, 13), (3, 4, 5), (15, 8, 17), (8, 15, 17), (5, 12, 13)];

/// A place on the turned lattice of one level.
struct Turned {
    cell: [i32; 2],
    /// Place inside the cell, 0 to 1.
    at: [f32; 2],
    /// Metres (east, north) along one cell edge.
    edge: [[f32; 2]; 2],
    /// A shape no longer than this from its middle stays inside the 3 x 3 cells, m.
    reach: f32,
}

impl Turned {
    /// 32 bit integers only, so that a shader does the same: the address without its last 5 bits is
    /// turned exactly, the last 5 bits (7 cm) only move the place inside the cell.
    fn new(s: &Site, level: u32) -> Turned {
        let (a, b, c) = TURN[(level - 17) as usize];
        let hi = |v: u32| (v >> 5) as i32 - (1 << 26);
        let lo = |v: u32| (v & 31) as f32 / 32.0;
        let (i, j) = (hi(s.i), hi(s.j));
        let n = c << (27 - level);
        let (p, q) = (a * i + b * j, a * j - b * i);
        let (fa, fb) = (a as f32, b as f32);
        let at = [(p.rem_euclid(n) as f32 + fa * lo(s.i) + fb * lo(s.j)) / n as f32,
                  (q.rem_euclid(n) as f32 + fa * lo(s.j) - fb * lo(s.i)) / n as f32];
        let k = 2.0 / ((1u32 << (level - 17)) as f32 * c as f32);
        let m = |x: f32, y: f32| [k * (x * s.metric[0][0] + y * s.metric[1][0]), k * (x * s.metric[0][1] + y * s.metric[1][1])];
        let edge = [m(fa, fb), m(-fb, fa)];
        let area = (edge[0][0] * edge[1][1] - edge[0][1] * edge[1][0]).abs();
        let long = edge[0][0].hypot(edge[0][1]).max(edge[1][0].hypot(edge[1][1]));
        // `at` can pass 1 by the last 5 bits: keep a little back.
        Turned { cell: [p.div_euclid(n), q.div_euclid(n)], at, edge, reach: 0.97 * area / long }
    }
    /// Random words of the neighbour (x, y in -1 to 1) and metres from its middle, which lies
    /// anywhere in the middle `wide` of its cell.
    fn near(&self, s: &Site, seed: [u32; 4], level: u32, x: i32, y: i32, stream: u32, wide: f32) -> ([u32; 4], [f32; 2]) {
        let h = hash(seed, s.face, level, (self.cell[0] + x) as u32, (self.cell[1] + y) as u32, STREAM + stream);
        let (p, q) = (self.at[0] - x as f32 - 0.5 - wide * (unit(h[0]) - 0.5), self.at[1] - y as f32 - 0.5 - wide * (unit(h[1]) - 0.5));
        (h, [p * self.edge[0][0] + q * self.edge[1][0], p * self.edge[0][1] + q * self.edge[1][1]])
    }
}

/// How much of the ground is scoured floor: 1 up to 29 degrees, 0 above 37 (rubble leans there).
fn floor(s: &Site) -> f32 { 1.0 - ramp(0.55, 0.75, s.slope()) }

/// How much of the ground is headwall: 0 below 36 degrees, 1 above 46.
fn headwall(s: &Site) -> f32 { ramp(0.73, 1.04, s.slope()) }

/// Roches moutonnees of one level: height in cells (about zero on average) and how far towards the
/// broken end (0 to 1). The rock is cut into pieces about [`LONG`] times longer along the ice than
/// across. Each has its own height, rises gently down-ice, is round across, and ends in a joint
/// where the next piece begins. `ice` points down-ice; its length (0 to 1) says how clearly.
fn humps(s: &Site, seed: [u32; 4], ice: [f32; 2], level: u32) -> [f32; 2] {
    let l = Turned::new(s, level);
    let n = ice[0].hypot(ice[1]);
    let u = if n > 1e-6 { [ice[0] / n, ice[1] / n] } else { [0.0, 1.0] };
    let long = 1.0 + (LONG - 1.0) * n;
    let (mut h, mut lee, mut w) = (0.0f32, 0.0f32, 1e-20f32);
    for y in -1..=1 { for x in -1..=1 {
        let (r, d) = l.near(s, seed, level, x, y, 0, 0.8);
        let (t, q) = ((d[0] * u[0] + d[1] * u[1]) / l.reach, (d[0] * u[1] - d[1] * u[0]) / l.reach);
        // The first factor ends every piece inside the 3 x 3 cells, the second picks the nearest
        // middle, measured in pieces that are long along the ice.
        let inside = (1.0 - (t * t + q * q) / 1.21).max(0.0);
        let near = 1.0 / (0.03 + t * t / long + q * q * long);
        let e = inside * inside * near * near * near * near * near * near;
        h += e * (1.1 * (unit(r[2]) - 0.5) + n * 0.35 * t - 0.9 * (q * q - 0.05));
        lee += e * n * ramp(0.1, 0.5, t);
        w += e;
    } }
    [h / w, lee / w]
}
/// Length over width of a piece. Single humps measure 2.08 on average (Jonkman 2019); here pieces
/// also join into ridges, and 3.4 gives the grain of the lidar.
const LONG: f32 = 3.4;

/// Joint blocks of one level, m: facets that lean back from the uphill gradient `lean` and drop to
/// the next one in a steep joint. `odd` is how far single blocks stand out, in cells.
fn blocks(s: &Site, seed: [u32; 4], lean: [f32; 2], odd: f32, level: u32) -> f32 {
    let l = Turned::new(s, level);
    // With middles in the middle 0.6 of their cells one is always within 1.13 cells, and none
    // outside the 3 x 3 cells comes nearer than 1.2.
    let r = 1.2 * l.reach;
    let (mut sum, mut w) = (0.0f32, 1e-20f32);
    for y in -1..=1 { for x in -1..=1 {
        let (h, d) = l.near(s, seed, level, x, y, 1, 0.6);
        let e = (1.0 - (d[0] * d[0] + d[1] * d[1]) / (r * r)).max(0.0);
        let e4 = e * e * e * e;
        let e12 = e4 * e4 * e4;
        let share = 0.2 + 0.7 * unit(h[2]);
        sum += e12 * (odd * l.reach * (unit(h[3]) - 0.5) - share * (d[0] * lean[0] + d[1] * lean[1]));
        w += e12;
    } }
    sum / w
}

/// Smooth noise, 0 to 1, about 16 m wide patches.
fn patches(s: &Site, seed: [u32; 4]) -> f32 {
    let l = Turned::new(s, 19);
    let f = |x: i32, y: i32| unit(hash(seed, s.face, 19, (l.cell[0] + x) as u32, (l.cell[1] + y) as u32, STREAM + 2)[0]);
    let (u, v) = (ramp(0.0, 1.0, l.at[0]), ramp(0.0, 1.0, l.at[1]));
    (f(0, 0) * (1.0 - u) + f(1, 0) * u) * (1.0 - v) + (f(0, 1) * (1.0 - u) + f(1, 1) * u) * v
}

/// Humps, m, and what lies on them: [height, share of bare rock, broken side].
fn large(s: &Site, seed: [u32; 4], ice: [f32; 2]) -> [f32; 3] {
    let floor = floor(s);
    let (z, a) = (humps(s, seed, ice, 17), humps(s, seed, ice, 18));
    let (b, c) = (humps(s, seed, ice, 19), humps(s, seed, ice, 20));
    let h = HUMP * (0.9 * z[0] + a[0] + 0.6 * b[0] + 0.32 * c[0]);
    // Till and turf fill the low ground between them and leave a clear edge.
    let fill = HUMP * (0.3 - 0.5 * s.rock);
    let bare = ramp(fill, fill + 0.2 * HUMP, h) * floor;
    let h = if h < fill { fill + 0.15 * (h - fill) } else { h };
    // Rock shows where the wall is steep; rubble and turf lie on the rest.
    let wall = ramp(-0.06, 0.06, s.slope() - 0.84 + 0.35 * (patches(s, seed) - 0.5));
    [h * floor, bare.max(wall), a[1].max(b[1]) * floor]
}
/// Height that goes with a 32 m cell, m.
const HUMP: f32 = 4.0;

/// Joint blocks of the levels `from` to `to`; `gain` is what each finer level keeps.
fn steps(s: &Site, seed: [u32; 4], ice: [f32; 2], lee: f32, from: u32, to: u32) -> f32 {
    let w = headwall(s);
    let k = (1.0 - w) * (0.08 + 0.35 * lee);
    let lean = [w * s.grad[0] - k * ice[0], w * s.grad[1] - k * ice[1]];
    let mut h = 0.0;
    for level in from..=to {
        let fine = 0.72f32.powi(level as i32 - 19);
        h += fine * blocks(s, seed, lean, 0.10 + 0.28 * w, level);
    }
    0.65 * h
}

/// Relief of the 8 m cells and larger, whose mean has to be taken out.
pub fn big(s: &Site, seed: [u32; 4], ice: [f32; 2]) -> f32 {
    let [h, bare, lee] = large(s, seed, ice);
    h + foot(s) + bare * steps(s, seed, ice, lee, 18, 20)
}

/// Relief of the 4 m cells and smaller. Its mean over 32 m is near zero by itself.
pub fn small(s: &Site, seed: [u32; 4], ice: [f32; 2]) -> f32 {
    let [_, bare, lee] = large(s, seed, ice);
    (0.12 + 0.88 * bare) * steps(s, seed, ice, lee, 21, 23)
}

/// The foot of the headwall: the survey rounds the bend from wall to floor over 32 m, the ice and
/// the bergschrund cut it sharp. Bending all of it within one line lowers the ground there by this.
fn foot(s: &Site) -> f32 {
    const HALF: f32 = 12.0;
    let k = s.curv[0].clamp(0.0, 0.03);
    if k <= 0.0 { return 0.0; }
    let x = ((s.slope() - 0.84) / k / HALF).abs();
    if x >= 1.0 { return 0.0; }
    -0.5 * k * (HALF * (1.0 - x)).powi(2) * FOOT_SHARE
}
const FOOT_SHARE: f32 = 0.5;

/// Relief for a known ice direction (east, north; down-ice; length 0 to 1).
pub fn relief_along(s: &Site, seed: [u32; 4], ice: [f32; 2]) -> Relief {
    let h = zero_mean(s, |p| big(p, seed, ice));
    Relief { dh: h + small(s, seed, ice), loose: 0.0, d50: 0.0 }
}

/// Ice followed the fall of the bowl. The local fall stands in for it until `Site` knows better.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let g = s.slope();
    let n = g / (g + 0.06);
    let d = s.down();
    relief_along(s, seed, [d[0] * n, d[1] * n])
}

/// How much this ground is a cirque, 0 to 1.
pub fn weight(s: &Site) -> f32 {
    // Lowest scoured floors measured near 2450 m, most above 2600 m.
    let high = ramp(2400.0, 2700.0, s.elev);
    // Walls that face the sun carried little ice; floors may drain any way.
    let north = 0.5 + 0.5 * (s.aspect() - 0.35).cos();
    let shade = 1.0 - headwall(s) * (1.0 - ramp(0.1, 0.6, north));
    // A bowl is hollow: crests and spurs belong to other landforms.
    let hollow = ramp(-0.016, -0.004, s.curv[0].min(s.curv[1]));
    high * shade * hollow
}
