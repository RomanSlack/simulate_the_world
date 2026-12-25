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
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{COARSE, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 7 * 256;

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Turned lattices, one per level, so that no two levels line up and none follows the planet's grid:
/// (a, b, c) with a^2 + b^2 = c^2, exact in whole numbers.
const TURN: [(i32, i32, i32); 8] = [(7, 24, 25), (24, 7, 25), (4, 3, 5), (12, 5, 13), (3, 4, 5), (15, 8, 17), (8, 15, 17), (5, 12, 13)];

/// A place on the turned lattice of one level.
struct Turned {
    cell: [i32; 2],
    /// Place inside the cell, 0 to 1.
    at: [f32; 2],
    /// Metres (east, north) along one cell edge.
    edge: [[f32; 2]; 2],
    /// Width of the cell, m: how large the shapes are.
    width: f32,
}

impl Turned {
    /// 32 bit integers only, so that a shader does the same: the address without its last 5 bits is
    /// turned exactly, the last 5 bits (7 cm) only move the place inside the cell.
    fn new(s: &Site, level: u32) -> Turned {
        let (a, b, c) = TURN[(level - 16) as usize];
        let hi = |v: u32| (v >> 5) as i32 - (1 << 26);
        let lo = |v: u32| (v & 31) as f32 / 32.0;
        let (i, j) = (hi(s.i), hi(s.j));
        let n = c << (27 - level);
        let (p, q) = (a * i + b * j, a * j - b * i);
        let (fa, fb) = (a as f32, b as f32);
        let at = [(p.rem_euclid(n) as f32 + fa * lo(s.i) + fb * lo(s.j)) / n as f32,
                  (q.rem_euclid(n) as f32 + fa * lo(s.j) - fb * lo(s.i)) / n as f32];
        let k = 4.0 / ((1u32 << (level - 16)) as f32 * c as f32);
        let m = |x: f32, y: f32| [k * (x * s.metric[0][0] + y * s.metric[1][0]), k * (x * s.metric[0][1] + y * s.metric[1][1])];
        let edge = [m(fa, fb), m(-fb, fa)];
        let area = (edge[0][0] * edge[1][1] - edge[0][1] * edge[1][0]).abs();
        let long = edge[0][0].hypot(edge[0][1]).max(edge[1][0].hypot(edge[1][1]));
        Turned { cell: [p.div_euclid(n), q.div_euclid(n)], at, edge, width: area / long }
    }
    /// Random words of the neighbour (x, y in -1 to 1), metres from its middle, and the square of
    /// that distance in cells (real cells are askew, so only this one says who reaches here). The
    /// middle lies
    /// anywhere in the middle `wide` of its cell.
    fn near(&self, s: &Site, seed: [u32; 4], level: u32, x: i32, y: i32, stream: u32, wide: f32) -> ([u32; 4], [f32; 2], f32) {
        let h = hash(seed, s.face, level, (self.cell[0] + x) as u32, (self.cell[1] + y) as u32, STREAM + stream);
        let (p, q) = (self.at[0] - x as f32 - 0.5 - wide * (unit(h[0]) - 0.5), self.at[1] - y as f32 - 0.5 - wide * (unit(h[1]) - 0.5));
        (h, [p * self.edge[0][0] + q * self.edge[1][0], p * self.edge[0][1] + q * self.edge[1][1]], p * p + q * q)
    }
}

/// How much of the ground is scoured floor: 1 up to 26 degrees, 0 above 33 (rubble leans there).
fn floor(s: &Site) -> f32 { 1.0 - ramp(0.5, 0.65, s.slope()) }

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
        let (r, d, far) = l.near(s, seed, level, x, y, 0, 0.8);
        let (t, q) = ((d[0] * u[0] + d[1] * u[1]) / l.width, (d[0] * u[1] - d[1] * u[0]) / l.width);
        // The first factor ends every piece inside the 3 x 3 cells, the second picks the nearest
        // middle, measured in pieces that are long along the ice.
        let inside = (1.0 - far / 1.21).max(0.0);
        let near = 1.0 / (0.03 + t * t / long + q * q * long);
        let e = inside * inside * near * near * near * near;
        h += e * (1.1 * (unit(r[2]) - 0.5) + n * 0.35 * t - 0.9 * (q * q - 0.05));
        lee += e * n * ramp(0.1, 0.5, t);
        w += e;
    } }
    [h / w, lee / w]
}
/// Length over width of a piece. Single humps measure 2.08 on average (Jonkman 2019); here pieces
/// also join into ridges, and 3.4 gives the grain of the lidar.
const LONG: f32 = 3.4;

/// Ribs and grooves along the ice, about -0.7 to 0.3: rounded backs 14 to 25 m and 7 to 10 m
/// wide with sharp clefts, 40 to 60 m long. Every 32 m cell brings its own set, and the sets fade
/// into each other. `bend` pushes them aside, in cells.
fn ribs(s: &Site, seed: [u32; 4], ice: [f32; 2], bend: f32) -> f32 {
    let l = Turned::new(s, 18);
    let n = ice[0].hypot(ice[1]);
    if n < 1e-3 { return 0.0; }
    let (mut sum, mut w) = (0.0f32, 1e-20f32);
    for y in -1..=1 { for x in -1..=1 {
        let (r, d, far) = l.near(s, seed, 18, x, y, 3, 0.8);
        let q = (d[0] * ice[1] - d[1] * ice[0]) / (n * l.width) + bend;
        let e = (1.0 - far / 1.21).max(0.0);
        let e = e * e * e;
        let back = |x: f32| { let f = 2.0 * (x - x.floor()) - 1.0; 1.0 / 3.0 - f * f };
        let (a, b) = (unit(r[2]), unit(r[3]));
        sum += e * (0.7 * back(q * (1.3 + 0.9 * a) + 7.0 * b) + 0.3 * back(q * (3.1 + 1.4 * b) + 7.0 * a));
        w += e;
    } }
    n * n * sum / w
}

/// Joint blocks of one level, m: facets that lean back from the uphill gradient `lean` and drop to
/// the next one in a steep joint. `odd` is how far single blocks stand out, in cells.
fn blocks(s: &Site, seed: [u32; 4], lean: [f32; 2], odd: f32, level: u32) -> f32 {
    let l = Turned::new(s, level);
    // With middles in the middle 0.6 of their cells one is always within 1.13 cells, and none
    // outside the 3 x 3 cells comes nearer than 1.2.
    let (mut sum, mut w) = (0.0f32, 1e-20f32);
    for y in -1..=1 { for x in -1..=1 {
        let (h, d, far) = l.near(s, seed, level, x, y, 1, 0.6);
        let e = (1.0 - far / 1.44).max(0.0);
        let e4 = e * e * e * e;
        let e12 = e4 * e4 * e4;
        let share = 0.15 + 0.6 * unit(h[2]);
        sum += e12 * (odd * l.width * (unit(h[3]) - 0.5) - share * (d[0] * lean[0] + d[1] * lean[1]));
        w += e12;
    } }
    sum / w
}

/// Smooth noise, 0 to 1, one value per cell of `level`.
fn patches(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let l = Turned::new(s, level);
    let f = |x: i32, y: i32| unit(hash(seed, s.face, level, (l.cell[0] + x) as u32, (l.cell[1] + y) as u32, STREAM + 2)[0]);
    let (u, v) = (ramp(0.0, 1.0, l.at[0]), ramp(0.0, 1.0, l.at[1]));
    (f(0, 0) * (1.0 - u) + f(1, 0) * u) * (1.0 - v) + (f(0, 1) * (1.0 - u) + f(1, 1) * u) * v
}

/// Share of a wave the pages at this place do not hold (the rule of band-30-10, `held.rs`).
fn lacks(wave: f32) -> f32 {
    let r = wave / HALF_WAVE;
    1.0 / (1.0 + r * r * r * r).sqrt()
}
/// Wavelength of which the finest page holds half the power, m: 80 on level 19 pages, 3 inside the
/// 1 m lidar. A field of `Site` should replace it.
pub const HALF_WAVE: f32 = 80.0;

/// Distance between the middles of `level`, m.
fn wave(level: u32) -> f32 { 32.0 / (1u32 << (level - COARSE)) as f32 }

/// Humps, m, and what lies on them: [height, share of bare rock, broken side].
fn large(s: &Site, seed: [u32; 4], ice: [f32; 2], scoured: f32) -> [f32; 3] {
    let floor = floor(s);
    let mut h = 0.0;
    let mut lee = 0.0f32;
    // No `s.rock` here: the map calls every cirque floor soil (0.00 to 0.02), the lidar shows rock.
    let fill = HUMP * (-0.6 + 0.6 * patches(s, seed, 17) + 0.75 * (1.0 - scoured));
    if floor > 0.0 {
        let mut bend = 0.0;
        for level in 18..=19 {
            let [a, b] = humps(s, seed, ice, level);
            h += HUMP * [0.3, 0.75][(level - 18) as usize] * lacks(wave(level)) * a;
            lee = lee.max(b);
            bend = 0.15 * a;
        }
        h += RIB * lacks(10.0) * ribs(s, seed, ice, bend);
    }
    let bare = ramp(fill, fill + 0.2 * HUMP, h) * floor;
    // Till and turf fill the low ground between them and leave a clear edge.
    if h < fill { h = fill + 0.08 * (h - fill); }
    // The filling lifts the mean by about this much; what is left goes out in `zero_mean`.
    h -= 0.5 * (fill + (fill * fill + 0.8).sqrt());
    // Rock shows where the wall is steep; rubble and turf lie on the rest.
    let wall = ramp(-0.06, 0.06, s.slope() - 0.84 + 0.35 * (patches(s, seed, 19) - 0.5));
    // Gentle floors have half the relief (0.34 m against 0.67 m in the 8 m octave at 11 and 17
    // degrees), and next to no closed hollows: sediment and turf have filled them.
    let drained = ramp(0.0, 0.42, s.slope());
    [h * floor * drained, bare.max(wall), lee * floor]
}
/// Height that goes with a 32 m cell, m. Fitted to the lidar.
const HUMP: f32 = 6.2;
/// Height of the ribs, m. Fitted to the lidar.
const RIB: f32 = 3.0;

/// Joint blocks on bare rock, m; `gain` is what each finer level keeps.
fn steps(s: &Site, seed: [u32; 4], ice: [f32; 2], bare: f32, lee: f32) -> f32 {
    const GAIN: f32 = 0.72;
    let w = headwall(s);
    // On the floor the blocks lean up-ice, so the broken sides look down-ice, most of all at the
    // broken end of a hump.
    let k = (1.0 - w) * (0.08 + 0.35 * lee);
    // Rubble fills every tread to its angle of rest: on the walls one tenth of the ground lies
    // under 31 to 33 degrees, however steep the wall.
    let g = s.slope();
    let back = w * (1.25 * (g - 0.55) / g.max(0.1)).clamp(0.0, 1.0) * (2.5 / g.max(2.5));
    let lean = [back * s.grad[0] - k * ice[0], back * s.grad[1] - k * ice[1]];
    let mut h = 0.0;
    let mut gain = 0.65 / GAIN;
    for level in 18..=23 {
        // Large blocks belong to the wall; soil keeps a trace of the small ones.
        let share = if level <= 20 { bare * w.max(0.35 * lee) } else { (0.12 + 0.88 * bare) * (0.7 + 0.3 * w) };
        if share > 0.0 { h += share * gain * lacks(wave(level)) * blocks(s, seed, lean, 0.10 + 0.40 * w, level); }
        gain *= GAIN;
    }
    h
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

/// Relief before its mean is taken out, m. `ice` (east, north) points down-ice, length 0 to 1: the
/// fall of the survey smoothed over 600 m. In the lidar the grain of the floors follows that within
/// 11 degrees (median, test squares), and the fall of the 32 m surface only within 33.
/// `scoured` is 1 on floors of bare rock and 0 where till and turf hide it.
pub fn raw_along(s: &Site, seed: [u32; 4], ice: [f32; 2], scoured: f32) -> f32 {
    let [h, bare, lee] = large(s, seed, ice, scoured);
    h + foot(s) + steps(s, seed, ice, bare, lee)
}

/// The same with the local fall in place of the ice, until `Site` knows better.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_along(s, seed, local_ice(s), scoured(s, seed)) }

/// Bare or covered, in patches of about 130 m: nothing in `Site` tells them apart. Of eight random
/// cirque floors in the lidar six are half as rough as the scoured ones or less.
pub fn scoured(s: &Site, seed: [u32; 4]) -> f32 { ramp(0.25, 0.85, patches(s, seed, 16)) }

fn local_ice(s: &Site) -> [f32; 2] { let n = s.slope() + 0.06; [-s.grad[0] / n, -s.grad[1] / n] }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

/// How much this ground is a cirque, 0 to 1.
pub fn weight(s: &Site) -> f32 {
    // Lowest scoured floors measured near 2450 m, most above 2600 m.
    let high = ramp(2400.0, 2700.0, s.elev);
    // Walls that face the sun carried little ice; floors may drain any way.
    let north = 0.5 + 0.5 * (s.aspect() - 0.35).cos();
    let shade = 1.0 - headwall(s) * (1.0 - ramp(0.1, 0.6, north));
    // A bowl is hollow: crests and spurs belong to other landforms.
    let hollow = ramp(-0.008, -0.002, s.curv[0].min(s.curv[1]));
    // Every cirque floor lies below a wall.
    let wall = ramp(20.0, 100.0, s.cliff_above);
    high * shade * hollow * wall
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::{Ground, stats};
    const SEED: [u32; 4] = [1, 2, 3, 4];
    const NORTH: [f32; 2] = [0.0, 1.0];

    /// 128 m windows of the 2020 survey in "test" squares, never used to fit: 32 m block means
    /// (rows run south, one ring of two cells round the window), and the numbers of the 1 m lidar:
    /// slope quantiles, and relief per octave (2 to 4, 4 to 8, 8 to 16, 16 to 32 m) after the
    /// smooth surface through the block means is taken off.
    struct Place { wall: bool, east: f64, north: f64, elev: f32, ice: [f32; 2], slopes: [f32; 6], octaves: [f32; 4], z: [f32; 64] }
    #[rustfmt::skip]
    const PLACES: [Place; 6] = [
        Place { wall: false, east: 440704.0, north: 4495744.0, elev: 2452.0, ice: [-0.380, 0.925],
            slopes: [10.7, 15.9, 21.9, 29.7, 37.4, 55.7], octaves: [0.169, 0.293, 0.498, 0.678],
            z: [-76.4, -60.1, -36.6, -31.9, -22.7, -14.9, -10.3, 0.9,
                -65.6, -57.6, -27.3, -17.8, -12.7, -9.5, -5.5, 5.0,
                -47.7, -47.4, -23.0, -9.8, -6.9, -4.6, 0.1, 11.2,
                -32.2, -32.4, -19.1, -4.4, 2.2, 3.1, 10.8, 17.7,
                -22.4, -21.5, -15.5, -2.1, 10.5, 15.1, 22.2, 24.1,
                -11.9, -11.4, -4.2, 7.3, 18.6, 25.1, 32.4, 33.1,
                -0.6, 2.8, 17.7, 30.7, 32.2, 33.4, 42.0, 45.3,
                14.6, 17.6, 37.1, 53.7, 50.1, 47.4, 54.0, 56.6] },
        Place { wall: false, east: 441344.0, north: 4494592.0, elev: 2819.0, ice: [-0.266, 0.964],
            slopes: [14.1, 20.0, 26.4, 33.7, 42.0, 60.8], octaves: [0.221, 0.370, 0.645, 0.854],
            z: [-75.9, -64.4, -51.6, -39.7, -27.9, -13.5, -9.5, -15.7,
                -65.1, -54.6, -42.4, -28.2, -18.5, -3.3, 4.3, -0.0,
                -52.2, -43.1, -28.2, -16.4, -6.2, 8.4, 14.6, 11.6,
                -45.6, -31.5, -11.8, -1.4, 8.0, 19.1, 23.7, 20.5,
                -34.9, -17.5, 1.1, 11.4, 18.3, 26.3, 30.5, 27.1,
                -24.6, -6.9, 11.8, 22.4, 27.6, 29.6, 31.7, 31.5,
                -12.9, 3.9, 22.3, 32.0, 35.2, 34.6, 33.3, 33.7,
                -0.1, 15.0, 31.7, 38.8, 42.5, 40.2, 37.7, 37.0] },
        Place { wall: false, east: 441312.0, north: 4494752.0, elev: 2762.0, ice: [-0.307, 0.952],
            slopes: [10.5, 17.1, 23.9, 32.7, 45.0, 66.3], octaves: [0.262, 0.480, 0.752, 1.231],
            z: [-67.8, -43.4, -25.2, -17.1, -10.6, -10.1, -10.8, -6.3,
                -63.5, -37.9, -16.0, -10.0, -4.3, 1.4, -1.3, -2.0,
                -57.7, -39.3, -12.8, -2.4, 1.0, 5.3, 7.2, 5.7,
                -53.2, -37.4, -22.0, -2.8, 4.9, 13.4, 19.4, 17.7,
                -48.4, -33.9, -20.5, -1.6, 8.9, 21.0, 32.8, 31.6,
                -36.4, -18.9, -7.4, 5.4, 17.3, 29.1, 43.5, 47.5,
                -21.2, -8.1, 2.4, 14.6, 28.8, 38.5, 53.7, 61.3,
                -7.7, 4.8, 13.9, 28.8, 40.6, 50.8, 65.4, 71.6] },
        Place { wall: true, east: 441920.0, north: 4494592.0, elev: 2957.0, ice: [-0.532, 0.847],
            slopes: [30.7, 32.7, 36.1, 55.2, 68.6, 80.0], octaves: [0.537, 0.942, 1.508, 1.996],
            z: [-54.3, -73.7, -84.4, -91.6, -91.7, -93.2, -96.9, -106.6,
                -6.5, -51.5, -66.1, -71.3, -71.1, -73.0, -79.7, -90.8,
                41.9, 4.7, -37.5, -50.3, -50.1, -53.2, -61.8, -73.2,
                69.5, 52.2, 23.7, -17.9, -29.5, -34.2, -44.1, -58.2,
                94.8, 77.0, 63.3, 29.5, -5.7, -16.3, -30.6, -44.2,
                93.0, 104.3, 81.7, 51.2, 19.8, 7.2, -14.8, -27.2,
                66.9, 97.0, 98.9, 72.5, 53.2, 53.5, 27.0, -5.4,
                45.7, 67.2, 104.5, 99.4, 85.8, 88.3, 79.9, 32.9] },
        Place { wall: true, east: 443040.0, north: 4494112.0, elev: 3164.0, ice: [-0.627, 0.779],
            slopes: [28.6, 33.4, 39.4, 55.7, 70.7, 80.7], octaves: [0.583, 1.087, 1.730, 2.593],
            z: [-63.9, -66.9, -63.3, -58.6, -54.8, -50.9, -43.5, -33.0,
                -58.0, -58.1, -55.3, -50.1, -46.2, -45.9, -40.6, -31.5,
                -42.4, -37.9, -37.7, -34.4, -31.0, -30.1, -24.6, -24.8,
                -22.6, -16.8, -15.8, -14.0, -11.4, -7.3, -2.2, -9.6,
                -8.2, 21.2, 44.6, 55.4, 46.1, 40.7, 26.1, 5.7,
                -15.2, 11.9, 58.1, 89.1, 87.8, 70.2, 43.4, 17.8,
                -26.2, -7.0, 21.0, 58.5, 99.5, 83.4, 58.5, 31.9,
                -37.0, -16.9, 1.8, 42.3, 91.2, 93.8, 70.6, 46.5] },
        Place { wall: true, east: 442304.0, north: 4493536.0, elev: 3258.0, ice: [-0.094, -0.996],
            slopes: [34.7, 37.6, 42.2, 49.7, 57.8, 70.2], octaves: [0.341, 0.588, 0.949, 1.348],
            z: [-96.6, -70.3, -32.4, 7.2, 22.7, -3.0, -34.2, -54.0,
                -94.8, -68.7, -30.6, 5.7, 30.3, 21.6, -8.8, -34.1,
                -89.2, -64.9, -31.9, 4.4, 32.1, 47.3, 18.9, -9.1,
                -83.5, -60.8, -27.5, 9.8, 36.6, 60.4, 54.8, 26.6,
                -75.0, -53.0, -20.2, 13.0, 38.6, 64.2, 86.8, 70.9,
                -65.1, -43.3, -9.9, 20.2, 46.8, 73.0, 90.9, 83.4,
                -51.7, -29.4, 3.0, 29.8, 50.3, 63.5, 54.9, 45.9,
                -34.0, -10.5, 15.1, 19.7, 15.4, 22.5, 9.7, 0.3] },
    ];

    impl Place {
        /// Fields as `form-place` makes them: differences of the block means, interpolated.
        /// `x` east, `y` south, in metres from the north-west corner of the 256 m square.
        fn site(&self, x: f64, y: f64) -> Site {
            let z = |i: i32, j: i32| self.z[(j.clamp(0, 7) * 8 + i.clamp(0, 7)) as usize];
            let node = |i: i32, j: i32| -> [f32; 6] {
                let g = [(z(i + 1, j) - z(i - 1, j)) / 64.0, (z(i, j - 1) - z(i, j + 1)) / 64.0];
                let (xx, yy) = ((z(i + 1, j) - 2.0 * z(i, j) + z(i - 1, j)) / 1024.0, (z(i, j + 1) - 2.0 * z(i, j) + z(i, j - 1)) / 1024.0);
                let xy = (z(i + 1, j - 1) - z(i - 1, j - 1) - z(i + 1, j + 1) + z(i - 1, j + 1)) / 4096.0;
                let s2 = g[0] * g[0] + g[1] * g[1] + 1e-9;
                [g[0], g[1], (g[0] * g[0] * xx + 2.0 * g[0] * g[1] * xy + g[1] * g[1] * yy) / s2,
                 (g[1] * g[1] * xx - 2.0 * g[0] * g[1] * xy + g[0] * g[0] * yy) / s2,
                 (g[0] * g[1] * (yy - xx) + (g[0] * g[0] - g[1] * g[1]) * xy) / s2, z(i, j)]
            };
            let (cx, cy) = (x / 32.0 - 0.5, y / 32.0 - 0.5);
            let (i, j) = (cx.floor() as i32, cy.floor() as i32);
            let (u, v) = ((cx - cx.floor()) as f32, (cy - cy.floor()) as f32);
            let (a, b, c, d) = (node(i, j), node(i + 1, j), node(i, j + 1), node(i + 1, j + 1));
            let f: [f32; 6] = std::array::from_fn(|k| (a[k] * (1.0 - u) + b[k] * u) * (1.0 - v) + (c[k] * (1.0 - u) + d[k] * u) * v);
            Site { curv: [f[2], f[3]], twist: f[4], elev: self.elev + f[5], cliff_above: 200.0,
                ..Site::flat(self.east - 128.0 + x, self.north + 128.0 - y, [f[0], f[1]], Ground::Colluvium) }
        }
    }

    /// Smooth surface (Catmull-Rom) through 8 x 8 block means, 1 m apart.
    fn smooth(m: &[f32]) -> Vec<f32> {
        let w = |p: usize| {
            let c = (p as f32 + 0.5) / 32.0 - 0.5;
            let (i, t) = (c.floor(), c - c.floor());
            let (t2, t3) = (t * t, t * t * t);
            (i as i32, [-0.5 * t + t2 - 0.5 * t3, 1.0 - 2.5 * t2 + 1.5 * t3, 0.5 * t + 2.0 * t2 - 1.5 * t3, -0.5 * t2 + 0.5 * t3])
        };
        (0..256 * 256).map(|c| {
            let ((i, a), (j, b)) = (w(c % 256), w(c / 256));
            let mut h = 0.0;
            for (l, wb) in b.iter().enumerate() { for (k, wa) in a.iter().enumerate() {
                h += wa * wb * m[((j + l as i32 - 1).clamp(0, 7) * 8 + (i + k as i32 - 1).clamp(0, 7)) as usize];
            } }
            h
        }).collect()
    }

    fn inner(h: &[f32]) -> Vec<f32> { (0..128 * 128).map(|c| h[(c / 128 + 64) * 256 + c % 128 + 64]).collect() }

    /// Slope quantiles and octaves of the coarse surface with this relief on it.
    fn made(p: &Place) -> ([f32; 6], Vec<f32>) {
        let coarse = smooth(&p.z);
        let at = |x: f64, y: f64| raw_along(&p.site(x, y), SEED, p.ice, 1.0);
        let mut mean = [0.0f32; 64];
        for (c, m) in mean.iter_mut().enumerate() { for k in 0..64 {
            *m += at((c % 8 * 32) as f64 + 0.5 * f64::from(k) + 0.25, (c / 8 * 32) as f64 + 0.5 * f64::from(k * 27 & 63) + 0.25) / 64.0;
        } }
        let bump = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        let h: Vec<f32> = (0..256 * 256).map(|c| {
            let (x, y) = (c % 256, c / 256);
            let k = bump((x % 32) as f32 / 32.0 + 1.0 / 64.0) * bump((y % 32) as f32 / 32.0 + 1.0 / 64.0);
            coarse[c] + at(x as f64 + 0.5, y as f64 + 0.5) - mean[y / 32 * 8 + x / 32] * k
        }).collect();
        let mut m = [0.0f32; 64];
        for (c, v) in h.iter().enumerate() { m[c / 256 / 32 * 8 + c % 256 / 32] += v / 1024.0; }
        let s = smooth(&m);
        let rest: Vec<f32> = h.iter().zip(&s).map(|(a, b)| a - b).collect();
        (stats::slopes(&inner(&h), 128, 1.0), stats::octaves(&inner(&rest), 128))
    }

    /// Margins set before the first look at these windows, from the spread among the fit windows:
    /// 6 degrees on the middle quantiles, 9 on the last, relief within 0.65 to 1.5 times.
    #[test]
    fn looks_like_the_test_windows() {
        for wall in [false, true] {
            let (mut a, mut b, mut oa, mut ob, mut n) = ([0.0f32; 6], [0.0f32; 6], [0.0f32; 4], [0.0f32; 4], 0.0);
            for p in PLACES.iter().filter(|p| p.wall == wall) {
                let (s, o) = made(p);
                for k in 0..6 { a[k] += p.slopes[k]; b[k] += s[k]; }
                for k in 0..4 { oa[k] += p.octaves[k]; ob[k] += o[k]; }
                n += 1.0;
            }
            let (a, b) = (a.map(|v| v / n), b.map(|v| v / n));
            let ratio: [f32; 4] = std::array::from_fn(|k| ob[k] / oa[k]);
            println!("wall {wall}: slopes lidar {a:.1?} made {b:.1?}, relief made / lidar {ratio:.2?}");
            for k in 0..6 { assert!((a[k] - b[k]).abs() < if k == 5 { 9.0 } else { 6.0 }, "wall {wall} quantile {k}: {} against {}", b[k], a[k]); }
            for r in ratio { assert!((0.65..1.5).contains(&r), "wall {wall} relief {ratio:?}"); }
        }
    }

    fn grounds() -> impl Iterator<Item = Site> {
        (0..60).map(|k| {
            let a = k as f32 * 2.4;
            let g = 0.05 + 0.025 * k as f32;
            Site::flat(440_992.0 + 32.0 * f64::from(k), 4_494_016.0, [g * a.cos(), g * a.sin()], Ground::Quartzite)
        })
    }

    #[test]
    fn mean_is_zero_and_edges_join() {
        let (mut sum, mut worst) = (0.0f32, 0.0f32);
        for s in grounds() {
            let step = 1 << 14 >> 5;
            let mut m = 0.0;
            for y in 0..32 { for x in 0..32 { m += relief(&s.moved(x * step + step / 2, y * step + step / 2), SEED).dh / 1024.0; } }
            sum += m * m / 60.0;
            worst = worst.max(m.abs());
            for y in [900, 8000, 15000] {
                let (a, b) = (relief(&s.moved((1 << 14) - 1, y), SEED).dh, relief(&s.moved(1 << 14, y), SEED).dh);
                assert!((a - b).abs() < 0.03, "edge {a} {b}");
            }
        }
        // What is left is the error of the 64 samples in `zero_mean`: joints are sharp.
        println!("cell means left: rms {:.3} m, worst {worst:.3} m", sum.sqrt());
        assert!(sum.sqrt() < 0.1 && worst < 0.3);
    }

    /// No cell of any level may show: steps of 9 mm never jump.
    #[test]
    fn no_jumps() {
        for s in grounds() {
            let mut last = raw(&s, SEED);
            for k in 1..12_000 {
                let h = raw(&s.moved(4 * k, 3 * k), SEED);
                assert!((h - last).abs() < 0.15, "jump {last} to {h} at {k}");
                last = h;
            }
        }
    }

    #[test]
    fn same_place_same_bits() {
        let sum = |seed| grounds().fold(0u32, |a, s| a.rotate_left(5) ^ relief(&s, seed).dh.to_bits());
        assert_eq!(sum(SEED), sum(SEED));
        assert_ne!(sum(SEED), sum([1, 2, 3, 5]));
    }

    /// Down-ice the ground rises gently and drops steeply, and it changes faster across the ice.
    #[test]
    fn humps_point_down_the_ice() {
        let lean = |ice: [f32; 2]| {
            let (mut c, mut v, mut w) = (0.0f64, 0.0f64, 0.0f64);
            for k in 0..20_000u32 {
                let s = Site::flat(441_000.0 + f64::from(k % 141) * 3.7, 4_494_000.0 + f64::from(k / 141) * 3.7, [0.0, -0.2], Ground::Quartzite);
                let d = 1 << 9;
                let (n, e) = (f64::from(raw_along(&s.moved(0, d), SEED, ice, 1.0) - raw_along(&s.moved(0, -d), SEED, ice, 1.0)),
                              f64::from(raw_along(&s.moved(d, 0), SEED, ice, 1.0) - raw_along(&s.moved(-d, 0), SEED, ice, 1.0)));
                c += n.powi(3); v += n * n; w += e * e;
            }
            (c / 20_000.0 / (v / 20_000.0).powf(1.5), (w / v).sqrt())
        };
        let (skew, grain) = lean(NORTH);
        let (back, _) = lean([0.0, -1.0]);
        println!("skew {skew:.2} and {back:.2}, across / along {grain:.2}");
        assert!(skew < -0.2 && back > 0.2 && grain > 1.4);
    }

    /// Fields measured by form-place at known places (docs/research/landforms/fields.md).
    #[test]
    fn weight_knows_a_cirque() {
        let w = |elev: f32, slope: f32, curv: [f32; 2], cliff_above: f32| {
            // Facing north, where the ice was.
            weight(&Site { elev, curv, cliff_above, ..Site::flat(0.0, 0.0, [0.0, -slope], Ground::Colluvium) })
        };
        for (name, v) in [("floor beside a lake", w(2674.8, 0.082, [0.00329, 0.00073], 164.2)),
                          ("hummocky floor", w(2846.4, 0.286, [0.0054, 0.00631], 192.9)),
                          ("wall above a cirque", w(3004.6, 0.984, [0.00024, 0.00527], 74.5))] {
            assert!(v > 0.7, "{name}: {v}");
        }
        for (name, v) in [("talus apron", w(2033.4, 0.736, [0.00114, 0.00134], 282.7)), ("high soil slope", w(2665.2, 0.546, [-0.00067, 0.00144], 8.4)),
                          ("ridge crest", w(2610.2, 0.704, [-0.0029, -0.00673], 111.0)), ("floor of a trough", w(2292.8, 0.098, [0.00082, 0.00255], 291.7)),
                          ("flank between gullies", w(1928.2, 0.822, [-0.0001, 0.01518], 242.7)), ("old lake bed", w(1298.3, 0.008, [0.00025, 0.00023], 0.0))] {
            assert!(v < 0.15, "{name}: {v}");
        }
    }
}
