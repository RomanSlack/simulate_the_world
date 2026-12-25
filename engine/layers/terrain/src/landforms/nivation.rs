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
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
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
    let foot = ramp(60.0, 250.0, s.cliff_above) * (1.0 - ramp(0.7, 1.0, slope));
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
        // Middles stay in the middle 0.6 of their cells: the next but one is 1.2 cells away.
        Cells { level, reach: 1.2 * s.width(level), down: s.down() }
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
/// Makes up for the soft ends of the curve, so that the break measured over 10 m is the one above.
const STRONG: f32 = 1.3;

/// Hollows of one level, m, the ramparts at their lips, m, and how much of the place is washed floor.
fn hollows(s: &Site, seed: [u32; 4], lasts: f32, level: u32, strong: f32) -> [f32; 3] {
    let c = Cells::new(s, level);
    let (mut h, mut ridge, mut floor) = (0.0, 0.0, 0.0f32);
    // Level ground has no back; its floor cannot fall upward.
    let tilt = ramp(0.05, 0.2, s.slope());
    let wall = ramp(60.0, 200.0, s.cliff_above) * (1.0 - ramp(0.3, 0.5, s.slope()));
    c.each(s, seed, 0, |w, u, v| {
        // Rare where snow goes early, nearly everywhere where it stays: each one fades in at its own date.
        let rare = unit(w[2]);
        let on = ramp(rare - 0.15, rare + 0.15, 0.95 * lasts);
        let size = 0.55 + 0.45 * unit(w[3]);
        let (wide, long) = (0.95 * c.reach * size, 0.6 * c.reach * size);
        // No two face the same way: up to 34 degrees off the fall.
        let turn = 1.2 * (unit(w[3] << 12) - 0.5);
        let (u, v) = (u - turn * v, v + turn * u);
        let q = v / wide;
        // The ends of the back curve down the slope, those of the rampart up.
        let t = u / long - 0.3 * q * q + 0.18 * (5.0 * q + 6.3 * rare).sin();
        h += on * tilt * strong * BREAK * 1.75 * long * t * (1.0 - 0.6 * t) * bell(t) * bell(q);
        floor = floor.max(on * tilt * bell(q) * bell(1.4 * t - 0.1));
        // One patch in six lies long enough under a wall to build one.
        if w[2] % 6 != 0 { return; }
        let r = (u - 0.4 * long + 0.3 * long * q * q) / (0.55 * long);
        ridge += on * tilt * wall * strong * 0.075 * long * bell(r) * bell(q);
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
        let q = v / (0.8 * c.reach * size);
        if q.abs() >= 1.0 { return; }
        let front = 0.55 * c.reach * size * (1.0 - 0.5 * q * q);
        let tail = -0.55 * c.reach * size;
        let high = tall * size * (0.4 + 0.6 * unit(w[3]));
        // At least 2 m from top to foot, or a 1.1 m page cell cannot hold it.
        let riser = (3.0 * high).max(3.0);
        let rise = ((u - tail) / (front - tail)).clamp(0.0, 1.0);
        top = top.max(high * rise * (1.0 - ramp(front - riser, front, u)) * bell(q * q));
    });
    top - 0.05 * tall
}

/// Smooth patches about 60 m wide, 0 to 1: heaved ground lies beside quiet ground.
fn patch(s: &Site, seed: [u32; 4]) -> f32 {
    let (ci, cj) = s.cell(17);
    let [u, v] = s.uv(17).map(|t| ramp(0.0, 1.0, t));
    let f = |a: u32, b: u32| unit(hash(seed, s.face, 17, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 4)[0]);
    (f(0, 0) * (1.0 - u) + f(1, 0) * u) * (1.0 - v) + (f(0, 1) * (1.0 - u) + f(1, 1) * u) * v
}

/// Frost-heaved stones and turf hummocks of one level, m: many low, few tall, long in any direction.
fn lumps(s: &Site, seed: [u32; 4], level: u32, tall: f32) -> f32 {
    let c = Cells { down: [0.0, 1.0], ..Cells::new(s, level) };
    let mut h = 0.0;
    c.each(s, seed, 3, |w, u, v| {
        let (p, q) = (unit(w[2]), 0.45 + 0.5 * unit(w[3]));
        let turn = 2.4 * (unit(w[3] << 12) - 0.5);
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
        let e = 1.0 - (u * u + v * v / (k * k)) / (c.reach * c.reach);
        if e <= 0.0 { return; }
        // The two nearest middles; both fade out at the reach.
        if e > a { b = a; a = e; } else if e > b { b = e; }
    });
    1.0 - ramp(0.0, 0.4, a - b)
}

/// All parts, m: [hollows, ramparts, lobes, nets, lumps].
fn parts(s: &Site, seed: [u32; 4]) -> [f32; 5] {
    let l = lasts(s);
    let slope = s.slope();
    let (a, b) = (hollows(s, seed, l, 18, STRONG), hollows(s, seed, l, 19, 0.5));
    // Soaked soil on 4 to 27 degrees; steeper it slides, flatter it stays.
    let wet = ramp(0.05, 0.35, l) * ramp(0.05, 0.12, slope) * (1.0 - ramp(0.42, 0.6, slope)) * (1.0 - s.rock);
    let lobe = if wet > 0.0 { wet * lobes(s, seed, 19, 0.8) } else { 0.0 };
    let n = nets_here(s);
    let net = if n > 0.0 { n * 0.15 * (nets(s, seed, 21) - 0.4) } else { 0.0 };
    // Meltwater washes the floors smooth.
    // High Wasatch lidar: relief under 16 m falls by half from 10 to 30 degrees.
    let lump = (1.35 - 0.8 * ramp(0.15, 0.65, slope)) * (0.85 + 2.9 * patch(s, seed).powi(2)) * (1.0 - 0.85 * a[2].max(b[2])) * (lumps(s, seed, 19, 0.42) + lumps(s, seed, 20, 0.22) + lumps(s, seed, 21, 0.13));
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

    /// One lidar window: east and north of its middle, height of the walls above it, slope quantiles and
    /// octaves (1, 2, 4, 8 m blocks) of the 1 m survey, heights in dm every 32 m from its north-west corner less 32 m.
    type Window = (u32, u32, f32, [f32; 6], [f32; 4], [i32; 49]);
    /// Test windows of USGS 3DEP 2020 (x43y450, x44y450), 128 m wide, never used to choose a number.
    const WINDOWS: [Window; 6] = [
        // 444224 E 4494240 N, 2947 m
        (444224, 4494240, 187.0, [10.3, 16.4, 27.7, 33.5, 36.0, 39.3], [0.122, 0.223, 0.375, 0.609], [29161, 29094, 29060, 29023, 29038, 29115, 29214, 29263, 29188, 29187, 29164, 29158, 29212, 29337, 29385, 29332, 29363, 29365, 29336, 29363, 29426, 29490, 29501, 29551, 29539, 29519, 29543, 29554, 29598, 29581, 29617, 29572, 29583, 29640, 29668, 29719, 29664, 29657, 29623, 29621, 29691, 29758, 29816, 29752, 29726, 29691, 29680, 29735, 29799]),
        // 443968 E 4495008 N, 2918 m
        (443968, 4495008, 162.0, [12.8, 17.5, 23.6, 27.9, 30.6, 36.0], [0.096, 0.18, 0.313, 0.544], [29574, 29426, 29290, 29135, 29008, 28956, 28891, 29601, 29441, 29309, 29169, 29041, 28986, 28911, 29603, 29442, 29331, 29181, 29038, 28986, 28908, 29561, 29434, 29339, 29193, 29048, 28949, 28856, 29556, 29444, 29314, 29190, 29048, 28918, 28782, 29549, 29420, 29300, 29186, 29037, 28883, 28740, 29493, 29355, 29265, 29157, 29001, 28846, 28720]),
        // 443712 E 4495776 N, 2963 m
        (443712, 4495776, 185.0, [15.9, 20.6, 25.3, 29.6, 33.6, 40.2], [0.104, 0.177, 0.285, 0.418], [29804, 29677, 29562, 29476, 29361, 29226, 29159, 29894, 29765, 29643, 29525, 29419, 29258, 29165, 29968, 29839, 29711, 29584, 29453, 29293, 29192, 30016, 29900, 29791, 29658, 29502, 29352, 29269, 30076, 29942, 29813, 29684, 29544, 29418, 29294, 30160, 29986, 29821, 29699, 29581, 29454, 29335, 30217, 30024, 29845, 29710, 29591, 29467, 29350]),
        // 439855 E 4493984 N, 3062 m
        (439855, 4493984, 295.0, [22.0, 25.1, 28.2, 31.1, 33.6, 39.7], [0.074, 0.118, 0.177, 0.219], [29979, 30053, 30140, 30235, 30319, 30363, 30420, 30145, 30193, 30258, 30333, 30399, 30469, 30521, 30301, 30343, 30393, 30457, 30514, 30583, 30641, 30458, 30509, 30560, 30607, 30656, 30725, 30780, 30629, 30695, 30749, 30780, 30810, 30861, 30896, 30816, 30896, 30951, 30966, 30972, 31003, 31036, 31012, 31103, 31161, 31157, 31152, 31172, 31198]),
        // 444224 E 4494752 N, 2851 m
        (444224, 4494752, 113.0, [11.0, 14.6, 18.8, 23.2, 26.6, 38.3], [0.098, 0.18, 0.288, 0.502], [28532, 28473, 28374, 28289, 28230, 28145, 28069, 28534, 28516, 28432, 28341, 28286, 28207, 28127, 28567, 28572, 28523, 28442, 28376, 28296, 28220, 28637, 28650, 28600, 28520, 28449, 28393, 28323, 28706, 28723, 28661, 28582, 28508, 28446, 28379, 28750, 28780, 28699, 28614, 28548, 28504, 28430, 28784, 28821, 28742, 28666, 28598, 28526, 28504]),
        // 443712 E 4495264 N, 3006 m
        (443712, 4495264, 207.0, [13.1, 18.0, 23.8, 28.8, 31.7, 36.5], [0.079, 0.14, 0.22, 0.371], [30693, 30472, 30261, 30059, 29875, 29728, 29618, 30639, 30424, 30215, 30028, 29878, 29766, 29641, 30586, 30393, 30206, 30032, 29895, 29806, 29680, 30533, 30360, 30198, 30045, 29929, 29852, 29738, 30506, 30333, 30183, 30058, 29961, 29871, 29761, 30504, 30319, 30159, 30046, 29994, 29881, 29745, 30513, 30319, 30158, 30059, 30034, 29905, 29759]),
    ];
    /// Smooth ground through the 32 m heights (Catmull-Rom), metres east and south of the window's corner.
    fn ground(z: &[i32; 49], x: f32, y: f32) -> f32 {
        let w = |t: f32| [(-t * t * t + 2.0 * t * t - t) / 2.0, (3.0 * t * t * t - 5.0 * t * t + 2.0) / 2.0,
                          (-3.0 * t * t * t + 4.0 * t * t + t) / 2.0, (t * t * t - t * t) / 2.0];
        let (a, b) = (((x / 32.0).floor()).clamp(0.0, 3.0), ((y / 32.0).floor()).clamp(0.0, 3.0));
        let (p, q) = (w(x / 32.0 - a), w(y / 32.0 - b));
        (0..16).map(|k| p[k % 4] * q[k / 4] * z[(b as usize + k / 4) * 7 + a as usize + k % 4] as f32 / 10.0).sum()
    }
    /// The place x, y metres east and south of the window's corner, fields over 16 m.
    fn place(w: &Window, x: f32, y: f32) -> Site {
        let g = |a: f32, b: f32| ground(&w.5, x + a, y + b);
        let (gx, gy) = ((g(8.0, 0.0) - g(-8.0, 0.0)) / 16.0, (g(0.0, -8.0) - g(0.0, 8.0)) / 16.0);
        let (c, n) = (g(0.0, 0.0), gx.hypot(gy).max(1e-6));
        let (u, v) = (gx / n, gy / n);
        let bend = |a: f32, b: f32| (g(8.0 * a, -8.0 * b) + g(-8.0 * a, 8.0 * b) - 2.0 * c) / 64.0;
        let at = (f64::from(w.0) - 64.0 + f64::from(x), f64::from(w.1) + 64.0 - f64::from(y));
        Site { elev: c, curv: [bend(u, v), bend(-v, u)], cliff_above: w.2, ..Site::flat(at.0, at.1, [gx, gy], Ground::Till) }
    }

    /// Margins set before the first run: slopes (10% to 90%) within 3 degrees and the steepest 1% within 6,
    /// octaves within 0.65 to 1.4 of the survey, both as means over the windows. The windows differ from
    /// each other by far more than that (steepest octave: 0.22 to 0.61 m).
    #[test]
    fn like_the_test_windows() {
        let (mut ds, mut a, mut b) = ([0.0f32; 6], [0.0f32; 4], [0.0f32; 4]);
        for w in &WINDOWS {
            let at = |k: usize| ((k % 128) as f32 + 0.5, (k / 128) as f32 + 0.5);
            let dh: Vec<f32> = (0..128 * 128).map(|k| { let (x, y) = at(k); relief(&place(w, x, y), SEED).dh }).collect();
            let h: Vec<f32> = (0..128 * 128).map(|k| { let (x, y) = at(k); ground(&w.5, x, y) - w.5[24] as f32 / 10.0 + dh[k] }).collect();
            let (s, o) = (stats::slopes(&h, 128, 1.0), stats::octaves(&dh, 128));
            println!("{} {}: slopes {:.1?} survey {:.1?}\n   octaves {:.3?} survey {:.3?}", w.0, w.1, s, w.3, &o[..4], w.4);
            for k in 0..6 { ds[k] += (s[k] - w.3[k]) / 6.0; }
            for k in 0..4 { a[k] += o[k] * o[k] / 6.0; b[k] += w.4[k] * w.4[k] / 6.0; }
        }
        let r: Vec<f32> = (0..4).map(|k| (a[k] / b[k]).sqrt()).collect();
        println!("slope error {ds:.1?} degrees, octaves {r:.2?} of the survey");
        for k in 0..6 { assert!(ds[k].abs() < if k < 5 { 3.0 } else { 6.0 }, "slope quantile {k}: {}", ds[k]); }
        for k in 0..4 { assert!((0.65..1.4).contains(&r[k]), "octave {k}: {}", r[k]); }
    }

    fn slope_at(elev: f32, grad: [f32; 2]) -> Site { Site { elev, ..Site::flat(0.0, 0.0, grad, Ground::Till) } }

    /// Median melt-out of open ground by height, docs/research/snowline-wasatch.md section 2: N, E, S, W.
    #[test]
    fn snow_leaves_when_landsat_says() {
        for (elev, days) in [(1900.0, [81.0, 65.0, 63.0, 65.0]), (2300.0, [115.0, 97.0, 83.0, 98.0]), (2700.0, [148.0, 137.0, 129.0, 136.0]),
                             (2900.0, [157.0, 151.0, 141.0, 151.0]), (3100.0, [170.0, 158.0, 155.0, 157.0]), (3300.0, [173.0, 164.0, 157.0, 159.0])] {
            for (k, g) in [[0.0, -0.47], [-0.47, 0.0], [0.0, 0.47], [0.47, 0.0]].into_iter().enumerate() {
                // The table is open ground: half of the hollow's gain at zero curvature is not in it.
                let d = melt_day(&Site { curv: [-0.01, 0.0], ..slope_at(elev, g) });
                assert!((d - days[k]).abs() < 10.0, "{elev} m, side {k}: day {d}, measured {}", days[k]);
            }
        }
    }
    #[test]
    fn height_and_aspect_decide() {
        let (north, south) = ([0.0, -0.4], [0.0, 0.4]);
        assert_eq!(weight(&slope_at(2300.0, north)), 0.0);
        assert!(weight(&slope_at(3000.0, north)) > 0.9);
        assert!(lasts(&slope_at(3000.0, north)) > 2.0 * lasts(&slope_at(3000.0, south)));
        assert!(weight(&slope_at(2800.0, south)) < 0.1);
        // The flats: stone nets above 3,500 m only.
        assert!(parts(&slope_at(3700.0, [0.03, 0.0]), SEED)[3].abs() > 0.0 && parts(&slope_at(3200.0, [0.03, 0.0]), SEED)[3] == 0.0);
    }
    /// A hollow's back is steeper and its floor flatter than the hill by about what was measured (4.6 and 5 degrees).
    #[test]
    fn back_steeper_floor_flatter() {
        let g = [0.0f32, -0.45];
        let hill = 0.45f32.atan().to_degrees();
        let (mut back, mut floor, mut n) = (0.0, 0.0, 0.0);
        for c in 0..400 {
            // Down the fall (north) through 60 m, 1 m steps: the lowest point against the hill is the foot of the back.
            let x = f64::from(c) * 37.0;
            let h: Vec<f32> = (0..60).map(|k| hollows(&Site { elev: 3100.0, ..Site::flat(x, f64::from(k), g, Ground::Till) }, SEED, 1.0, 18, STRONG)[0]).collect();
            let foot = (12..46).min_by(|a, b| h[*a].total_cmp(&h[*b])).unwrap();
            if h[foot] > -0.5 { continue; }
            let turn = |d: f32| (0.45 - d).atan().to_degrees();
            back += turn((h[foot] - h[foot - 10]) / 10.0) - hill;
            floor += turn((h[foot + 10] - h[foot]) / 10.0) - hill;
            n += 1.0;
        }
        println!("{n} hollows: back {:+.1}, floor {:+.1} degrees against the hill", back / n, floor / n);
        assert!(n > 40.0 && (back / n - 4.6).abs() < 2.0 && (floor / n + 5.0).abs() < 2.0);
    }
    #[test]
    fn same_place_same_bits_and_no_mean() {
        let s = |x: f64, y: f64| Site { elev: 3100.0, cliff_above: 150.0, ..Site::flat(x, y, [0.1, -0.3], Ground::Till) };
        assert_eq!(raw(&s(100.5, 7.25), SEED).to_bits(), raw(&s(100.5, 7.25), SEED).to_bits());
        for c in 0..12 {
            let at = |x: f64, y: f64| relief(&s(f64::from(c) * 32.0 + x, y), SEED).dh;
            let m: f32 = (0..1024).map(|k| at(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5) / 1024.0).sum();
            assert!(m.abs() < 0.03, "cell {c}: mean {m}");
            for y in 0..32 { let y = f64::from(y); assert!((at(31.999, y) - at(32.001, y)).abs() < 0.01); }
        }
    }
}
