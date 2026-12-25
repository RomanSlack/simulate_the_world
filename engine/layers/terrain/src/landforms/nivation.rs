//! Ground shaped by late snow, above about 2,600 m (docs/research/landforms/nivation.md).
//!
//! Where a patch lies into summer, meltwater rots the ground under its upper edge and carries the
//! fines away over the wet floor. Four forms, all along the fall and all gone where snow leaves early:
//! - **Hollows:** crescents across the slope with a steeper back and a flatter floor.
//! - **Ramparts:** a ridge of rubble that slid over the patch, below walls only.
//! - **Lobes:** soaked soil creeping as tongues with a steep front.
//! - **Stone nets:** sorted polygons on gentle summit flats above the tree line (Uinta), longer on slopes.
//!
//! [`melt_day`] and [`lasts`] say where snow lies longest: other lanes may ask them.
//! Hash stream 21 x 256.
#![allow(clippy::approx_constant, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 21 * 256;

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Day of the year on which snow leaves the ground here in a median year. Height and aspect follow the
/// measured table of docs/research/snowline-wasatch.md (Landsat, 2013 to 2026) within 8 days (north and
/// south) up to 3,400 m; what hollows and wall feet add is an estimate.
pub fn melt_day(s: &Site) -> f32 {
    let open = 60.0 + 104.0 * ramp(1600.0, 3350.0, s.elev) + 0.02 * (s.elev - 3350.0).max(0.0);
    // North component of the way down, full from 24 degrees on (the table holds 10 to 45 degrees).
    let slope = s.slope();
    let north = -s.grad[1] / slope.max(0.45);
    let hollow = ramp(-0.002, 0.012, s.curv[0] + s.curv[1]);
    let foot = ramp(10.0, 80.0, s.cliff_above) * (1.0 - ramp(0.7, 1.0, slope));
    open + 11.0 * north + 22.0 * hollow + 16.0 * foot
}

/// How long snow lies, 0 (gone by the middle of May) to 1 (still there in July).
pub fn lasts(s: &Site) -> f32 { ramp(135.0, 190.0, melt_day(s)) }

/// Share of summit flats with stone nets: gentle, above the tree line and never under ice.
fn nets_here(s: &Site) -> f32 { ramp(3300.0, 3500.0, s.elev) * (1.0 - ramp(0.16, 0.32, s.slope())) }

/// How much this landform belongs here, 0 to 1.
pub fn weight(s: &Site) -> f32 {
    let snow = ramp(2450.0, 2750.0, s.elev) * ramp(0.03, 0.35, lasts(s));
    let ground = (1.0 - ramp(0.6, 0.85, s.slope())) * (1.0 - 0.8 * s.rock);
    snow.max(nets_here(s)) * ground
}

/// The feature cells of one level around a place, seen along the fall.
struct Cells {
    level: u32,
    /// No feature may reach further from its middle than this, m.
    reach: f32,
    down: [f32; 2],
}

impl Cells {
    fn new(s: &Site, level: u32) -> Cells {
        let [a, b] = s.metric;
        let area = (a[0] * b[1] - a[1] * b[0]).abs();
        let long = a[0].hypot(a[1]).max(b[0].hypot(b[1]));
        // Middles stay in the middle 0.6 of their cells: the next but one is 1.2 cells away.
        Cells { level, reach: 1.2 * area / long / (1u32 << (level - site::COARSE)) as f32, down: s.down() }
    }
    /// Random words, metres down the fall and metres across it from the feature's middle.
    fn each(&self, s: &Site, seed: [u32; 4], stream: u32, mut f: impl FnMut([u32; 4], f32, f32)) {
        let k = 0.6 / (1u32 << (self.level - site::COARSE)) as f32;
        for (ci, cj) in s.around(self.level) {
            let h = hash(seed, s.face, self.level, ci, cj, STREAM + stream);
            let (a, b) = (k * (unit(h[0]) - 0.5), k * (unit(h[1]) - 0.5));
            let d = s.from_cell(self.level, ci, cj);
            let x = d[0] - a * s.metric[0][0] - b * s.metric[1][0];
            let y = d[1] - a * s.metric[0][1] - b * s.metric[1][1];
            if x * x + y * y >= self.reach * self.reach { continue; }
            f(h, x * self.down[0] + y * self.down[1], y * self.down[0] - x * self.down[1]);
        }
    }
}

/// (1 - t^2)^2 inside -1 to 1.
fn bell(t: f32) -> f32 { let e = (1.0 - t * t).max(0.0); e * e }

/// Extra slope of back and floor against the hill (rise over run): Hart Mountain has backs 4.6 degrees
/// steeper and floors 5 degrees flatter at 25 degrees; high Wasatch lidar 4.7 and 4.9.
const BREAK: f32 = 0.09;

/// Hollows of one level, m, the ramparts at their lips, m, and how much of the place is washed floor.
fn hollows(s: &Site, seed: [u32; 4], lasts: f32, level: u32, strong: f32) -> [f32; 3] {
    let c = Cells::new(s, level);
    let (mut h, mut ridge, mut floor) = (0.0, 0.0, 0.0f32);
    // Level ground has no back; its floor cannot fall upward.
    let tilt = ramp(0.05, 0.2, s.slope());
    let wall = ramp(15.0, 90.0, s.cliff_above) * (1.0 - ramp(0.3, 0.5, s.slope()));
    c.each(s, seed, 0, |w, u, v| {
        // Rare where snow goes early, everywhere where it stays: each one fades in at its own date.
        let rare = unit(w[2]);
        let on = ramp(rare - 0.2, rare + 0.2, 1.2 * lasts);
        let size = 0.55 + 0.45 * unit(w[3]);
        let (wide, long) = (0.95 * c.reach * size, 0.6 * c.reach * size);
        // No two face the same way: up to 34 degrees off the fall.
        let turn = 1.2 * (unit(w[3] << 12) - 0.5);
        let (u, v) = (u - turn * v, v + turn * u);
        let q = v / wide;
        // The ends of the back curve down the slope, those of the rampart up.
        let t = u / long - 0.3 * q * q + 0.18 * (5.0 * q + 6.3 * rare).sin();
        h += on * tilt * strong * BREAK * 1.75 * long * t * bell(t) * bell(q);
        floor = floor.max(on * tilt * bell(q) * bell(1.4 * t - 0.1));
        // One patch in six lies long enough under a wall to build one.
        if w[2] % 6 != 0 { return; }
        let r = (u - 0.4 * long + 0.3 * long * q * q) / (0.55 * long);
        ridge += on * wall * strong * 0.075 * long * bell(r) * bell(q);
    });
    [h, ridge, floor]
}

/// Creeping tongues of one level, m: a tread flatter than the hill, then a steep front.
fn lobes(s: &Site, seed: [u32; 4], level: u32, tall: f32) -> f32 {
    let c = Cells::new(s, level);
    let mut top = 0.0f32;
    c.each(s, seed, 1, |w, u, v| {
        // One cell in four has a tongue.
        if w[2] % 4 != 0 { return; }
        let size = 0.6 + 0.4 * unit(w[2]);
        let turn = 0.9 * (unit(w[3] << 12) - 0.5);
        let (u, v) = (u - turn * v, v + turn * u);
        let q = v / (0.66 * c.reach * size);
        if q.abs() >= 1.0 { return; }
        let front = 0.6 * c.reach * size * (1.0 - 0.8 * q * q);
        let tail = -0.75 * c.reach * size;
        let high = tall * size * (0.4 + 0.6 * unit(w[3]));
        // At least 2 m from top to foot, or a 1.1 m page cell cannot hold it.
        let riser = (2.5 * high).max(2.5);
        let rise = ((u - tail) / (front - tail)).clamp(0.0, 1.0);
        top = top.max(high * rise * (1.0 - ramp(front - riser, front, u)) * (1.0 - q * q * q * q));
    });
    top - 0.05 * tall
}

/// Frost-heaved stones and turf hummocks of one level, m: many low, few tall.
fn lumps(s: &Site, seed: [u32; 4], level: u32, tall: f32) -> f32 {
    let c = Cells::new(s, level);
    let mut h = 0.0;
    c.each(s, seed, 3, |w, u, v| {
        let (p, q) = (unit(w[2]), 0.45 + 0.5 * unit(w[3]));
        let turn = unit(w[3] << 12) - 0.5;
        let (u, v) = ((u - turn * v) / (0.6 * q), (v + turn * u) / q);
        h += (3.0 * p * p * p - 0.35) * bell((u * u + v * v).sqrt() / (0.8 * c.reach));
    });
    tall * h
}

/// Stone borders of sorted polygons, 0 (soil in the middle) to 1 (stones), longer down the fall on slopes.
fn nets(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let c = Cells::new(s, level);
    let k = 1.0 - 0.45 * ramp(0.05, 0.16, s.slope());
    let (mut a, mut b) = (0.0f32, 0.0f32);
    c.each(s, seed, 2, |_, u, v| {
        let e = 1.0 - (k * k * u * u + v * v) / (c.reach * c.reach);
        // The two nearest middles; both fade out at the reach.
        if e > a { b = a; a = e; } else if e > b { b = e; }
    });
    1.0 - ramp(0.0, 0.4, a - b)
}

/// All parts, m: [hollows, ramparts, lobes, nets, lumps].
fn parts(s: &Site, seed: [u32; 4]) -> [f32; 5] {
    let l = lasts(s);
    let slope = s.slope();
    let (a, b) = (hollows(s, seed, l, 18, 1.7), hollows(s, seed, l, 19, 0.6));
    // Soaked soil on 4 to 27 degrees; steeper it slides, flatter it stays.
    let wet = ramp(0.05, 0.35, l) * ramp(0.05, 0.12, slope) * (1.0 - ramp(0.42, 0.6, slope)) * (1.0 - s.rock);
    let lobe = if wet > 0.0 { wet * (lobes(s, seed, 19, 0.6) + lobes(s, seed, 20, 0.35)) } else { 0.0 };
    let n = nets_here(s);
    let net = if n > 0.0 { n * 0.15 * (nets(s, seed, 21) - 0.4) } else { 0.0 };
    // Meltwater washes the floors smooth.
    let lump = (1.0 - 0.85 * a[2].max(b[2])) * (lumps(s, seed, 19, 0.2) + lumps(s, seed, 20, 0.22) + lumps(s, seed, 21, 0.13));
    [a[0] + b[0], a[1] + b[1], lobe, net, lump]
}

/// Height added, m, before the mean of the level-18 cell is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { parts(s, seed).iter().sum() }

/// Relief with the cell's mean taken out; rubble on ramparts and stone borders.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let [_, ridge, _, net, _] = parts(s, seed);
    let (rubble, stones) = (ridge.max(0.0), ramp(0.0, 0.06, net));
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: rubble, d50: (0.3 * ramp(0.05, 0.3, rubble)).max(0.2 * stones) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::{Ground, stats};
    const SEED: [u32; 4] = [7, 1, 8, 2];

    /// Reads square windows of coarse fields, writes the relief: `STW_NIV=in.f32,out.f32,n`.
    /// Seven f32 per metre: east, north, elev, grad east, grad north, curv along, curv across.
    #[test]
    fn lay() {
        let Ok(v) = std::env::var("STW_NIV") else { return };
        let v: Vec<&str> = v.split(',').collect();
        let b = std::fs::read(v[0]).unwrap();
        let x: Vec<f32> = b.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let t = std::time::Instant::now();
        let out: Vec<u8> = x.chunks(8).flat_map(|p| {
            let s = Site { elev: p[2], curv: [p[5], p[6]], cliff_above: p[7], ..Site::flat(p[0].into(), p[1].into(), [p[3], p[4]], Ground::Till) };
            raw(&s, SEED).to_le_bytes()
        }).collect();
        println!("{:.2} us per call", t.elapsed().as_secs_f64() * 1e6 / (x.len() / 8) as f64);
        std::fs::write(v[1], out).unwrap();
    }
    #[test]
    fn stats_exist() { assert_eq!(stats::octaves(&[0.0; 64], 8).len(), 3); }
}
