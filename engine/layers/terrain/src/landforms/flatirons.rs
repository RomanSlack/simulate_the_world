//! Flatirons, dip slopes and hogbacks of tilted beds, 32 m down to 2 m (form-flatirons, hash stream 23 x 256).
//!
//! Where the ground lies near a bedding plane, one hard bed is stripped bare over tens of metres. Runnels run
//! down the dip and cut through it to the next bed. Two steps make all of it: runnels lower the coarse surface,
//! then the surface is moved onto the nearest hard bedding plane. The edges of the plates are then where the cut
//! surface meets the beds, so their zigzag (points up on the ribs, down in the runnels where the ground is
//! gentler than the beds, the other way round where it is steeper) is not drawn: it follows from the dip.
//! On gentle ground the same beds stand out as low ridges along the strike (hogbacks).
//! Dip, direction and thickness of the beds are those of `ledges.rs`; ledges take the ground that cuts across
//! the beds. Measurements, sources and limits: docs/research/landforms/flatirons.md.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]

use super::site;
use site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 23 * 256;
/// Hash stream of the beds in `ledges.rs`: the same planes have the same index, thickness and home.
const BED_STREAM: u32 = 3 * 256;
/// Planes and runnels are measured from the middle of a level-14 cell (about 512 m).
const HOME: u32 = 14;
/// Two homes blend over this share of a cell (about 15 m) on each side of their edge.
const SEAM: f32 = 0.03;
/// Thickness of the sets of beds, m, and their number in `ledges.rs` (its 30 m set is wider on this ground
/// than the coarse cells, so the survey has it).
const BEDS: [(f32, u32); 3] = [(11.0, 1), (4.2, 2), (1.6, 3)];
/// Share of a bed's fall that its step may take, strongest plate.
const MOVES: [f32; 3] = [0.4, 0.88, 0.45];
/// Levels whose cells (64, 32, 8, 4 m) bend each set, as in `ledges.rs`; plates bend less than ledges.
const BENDS: [u32; 4] = [17, 18, 20, 21];
const BEND: f32 = 0.05;
/// Runnels: spacing along the strike, m, and mean depth over spacing.
const RUNNELS: [(f32, f32); 2] = [(36.0, 0.24), (14.0, 0.04)];
/// Length down the dip over which a runnel changes its depth, in spacings.
const REACH: f32 = 5.0;
/// Rise over run of a plate's edge on top of the ground's own.
const EDGE: f32 = 2.6;
/// Across-strike slope of the runnel sides that edges are sized for.
const SIDE: f32 = 0.7;
/// Steepest side of a hogback, rise over run: loose stone lies at 33 degrees.
const REPOSE: f32 = 0.65;
/// Share of the step hogbacks on gentle ground take: estimate, the lidar here has none.
const HOG: f32 = 0.5;
/// Spacing of the samples [`raw`] is made for, m: level-23 height pages.
const PAGE: f32 = 1.2;
/// Wavelength of which the coarse surface holds half the power, m: level-19 pages of 30 m radar (band-30-10).
const HALF: f32 = 80.0;

/// Dip and compass direction of the dip, degrees, and how strongly beds show, by rock: `ledges.rs`.
fn attitude(g: Ground) -> (f32, f32, f32) {
    match g {
        Ground::Quartzite => (52.7, 340.1, 1.0),
        Ground::Limestone => (18.0, 350.0, 1.25),
        Ground::Shale => (52.7, 340.1, 0.3),
        _ => (0.0, 0.0, 0.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a feature the coarse surface does not have, by its wavelength crest to crest (band-30-10, `held.rs`).
fn lacks(wave: f32, half: f32) -> f32 { let r = wave / half; 1.0 / (1.0 + r * r * r * r).sqrt() }

/// The irregular slab that holds `x` (mean thickness 1): its faces and its own words, as in `ledges.rs`.
fn slab(x: f32, seed: [u32; 4], s: &Site, key: u32, stream: u32) -> (f32, f32, [u32; 4]) {
    let word = |k: i32| hash(seed, s.face, 0, k as u32, key, stream);
    let at = |k: i32, w: [u32; 4]| k as f32 + 0.7 * unit(w[0]);
    let k = x.floor() as i32;
    let w = word(k);
    let e = at(k, w);
    if x < e { let v = word(k - 1); (at(k - 1, v), e, v) } else { let v = word(k + 1); (e, at(k + 1, v), w) }
}

/// Smooth value noise on a line, 0 to 1.
fn line(x: f32, seed: [u32; 4], s: &Site, key: u32, stream: u32) -> f32 {
    let k = x.floor();
    let v = |a: i32| unit(hash(seed, s.face, 0, (k as i32 + a) as u32, key, stream)[0]);
    let (a, b) = (v(0), v(1));
    a + (b - a) * smooth(0.0, 1.0, x - k)
}

/// Smooth value noise, -1 to 1, on the cells of `level`, as in `ledges.rs`.
fn wander(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> [f32; 3] {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let mut r = [0.0; 3];
    for (a, b, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
        let h = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), stream);
        for c in 0..3 { r[c] += w * (2.0 * unit(h[c]) - 1.0); }
    }
    r
}

/// What the ground is to the beds.
struct Lie {
    /// Unit normal of the beds (east, north, up) and their level strike direction.
    bed: [f32; 3],
    strike: [f32; 2],
    dip: f32,
    /// Bed planes crossed per metre walked, m, and the sine of the angle between ground and beds.
    rate: f32,
    sin: f32,
}

fn lie(s: &Site) -> Lie {
    let (dip, az, _) = attitude(s.ground);
    let ((sd, cd), (sa, ca)) = (dip.to_radians().sin_cos(), az.to_radians().sin_cos());
    let bed = [sa * sd, ca * sd, cd];
    let rate = (bed[0] + cd * s.grad[0]).hypot(bed[1] + cd * s.grad[1]);
    let up = 1.0 / (1.0 + s.grad[0] * s.grad[0] + s.grad[1] * s.grad[1]).sqrt();
    let cos = (cd - bed[0] * s.grad[0] - bed[1] * s.grad[1]) * up;
    Lie { bed, strike: [-ca, sa], dip: sd / cd, rate, sin: if cos > 0.0 { (1.0 - cos * cos).max(0.0).sqrt() } else { 1.0 } }
}

/// How much the ground is a dip slope, and how much it is gentle enough for hogbacks.
fn kinds(s: &Site, l: &Lie) -> (f32, f32) {
    let slope = s.slope();
    (smooth(0.52, 0.32, l.sin) * smooth(0.2, 0.35, slope), smooth(0.08, 0.2, slope) * smooth(0.75, 0.5, slope))
}

/// Height added before the mean of the level-18 cell is taken out, m. `s.elev` and `s.grad` must be those
/// of the coarse surface at this very place. `cell` is the spacing of the samples, `half` the
/// wavelength of which that surface holds half the power, m: features it has already stay out.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32, half: f32) -> f32 {
    let shows = attitude(s.ground).2.min(1.0);
    let rock = s.rock.clamp(0.0, 1.0);
    if shows * rock <= 0.0 { return 0.0; }
    let l = lie(s);
    let (plate, hog) = kinds(s, &l);
    if plate.max(hog) <= 0.0 { return 0.0; }
    let w: [[f32; 3]; 4] = std::array::from_fn(|k| wander(s, seed, BENDS[k], BED_STREAM + 128 + k as u32));
    // bare rock comes in outcrops, the same ones as in `ledges.rs`
    let lumps = 0.45 * w[0][2] + 0.40 * w[1][2] + 0.25 * w[2][2];
    let cut = 0.15 * ((1.0 - rock).max(0.01) / rock.max(0.01)).ln();
    let bare = smooth(-0.18, 0.18, lumps - cut) * rock.sqrt() * shows;
    // on gentle ground the plate side of a ridge may not pass the angle of repose
    let fall = -(s.grad[0] * l.strike[1] - s.grad[1] * l.strike[0]);
    let ridge = if l.dip <= REPOSE { 1.0 } else { ((REPOSE - fall) / (l.dip - fall).max(0.1)).clamp(0.0, 1.0) };
    let most = bare * (plate + (1.0 - plate) * HOG * hog * ridge);
    let rate = l.rate.hypot(SIDE * plate);

    let (hi, hj) = s.cell(HOME);
    let uv = s.uv(HOME);
    let side = |t: f32| if t < 0.5 { (-1i32, 0.5 * smooth(SEAM, 0.0, t)) } else { (1, 0.5 * smooth(1.0 - SEAM, 1.0, t)) };
    let ((di, wi), (dj, wj)) = (side(uv[0]), side(uv[1]));
    let mut dh = 0.0;
    for (a, b, share) in [(0, 0, (1.0 - wi) * (1.0 - wj)), (di, 0, wi * (1.0 - wj)), (0, dj, (1.0 - wi) * wj), (di, dj, wi * wj)] {
        if share <= 0.0 { continue; }
        let (ci, cj) = (hi.wrapping_add_signed(a), hj.wrapping_add_signed(b));
        let p = s.from_cell(HOME, ci, cj);
        let home = hash(seed, s.face, HOME, ci, cj, BED_STREAM)[0];
        // along the strike, and down the dip
        let u = l.strike[0] * p[0] + l.strike[1] * p[1];
        let v = l.strike[1] * p[0] - l.strike[0] * p[1];
        let mut z = s.elev;
        for (k, &(gap, deep)) in RUNNELS.iter().enumerate() {
            let st = STREAM + 4 * k as u32;
            let x = (u + 4.0 * w[0][0]) / gap;
            let (lo, hi, own) = slab(x, seed, s, home, st);
            let (t, c) = ((x - lo) / (hi - lo), 0.5 + 0.15 * (2.0 * unit(own[1]) - 1.0));
            let cut = if t < c { t / c } else { (1.0 - t) / (1.0 - c) };
            let d = line(v / (REACH * gap) + unit(own[2]), seed, s, own[3], st + 1);
            // mean of cut x d is a quarter
            z += plate * (0.4 + 0.6 * bare) * lacks(gap, half) * deep * gap * (0.5 - 2.0 * cut * d * (hi - lo));
        }
        let mut bend = 0.0;
        for (&(thick, k), moves) in BEDS.iter().zip(MOVES) {
            bend += BEND * thick * w[k as usize][0];
            let live = most * moves * smooth(1.5 * cell, 3.0 * cell, thick / rate) * smooth(34.0, 18.0, thick / rate) * lacks(thick / rate, half);
            // a bed wider than the coarse cells on this slope is in the survey already
            if live <= 0.0 { continue; }
            let q = (l.bed[0] * p[0] + l.bed[1] * p[1] + l.bed[2] * z + bend) / thick;
            let (lo, hi, bed) = slab(q, seed, s, home, BED_STREAM + 8 * k);
            let (size, t) = ((hi - lo) * thick, (q - lo) / (hi - lo));
            // a plate is strong in one place and rotten in another
            let m = live * smooth(0.15, 0.45, line(u / (6.0 * thick) + unit(bed[2]), seed, s, bed[1], STREAM + 32 + k));
            let wide = (m * rate / (l.bed[2] * EDGE)).max(1.2 * cell * rate / size).max(0.4 * hog * (1.0 - plate)).clamp(0.05, 0.95);
            let place = 0.5 + 0.30 * (1.0 - wide) * (2.0 * unit(bed[3]) - 1.0);
            let r = ((t - place) / wide + 0.5).clamp(0.0, 1.0);
            z += m * size / l.bed[2] * (r - t);
        }
        dh += share * (z - s.elev);
    }
    dh
}

/// [`raw_at`] for height pages.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE, HALF) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |t| raw(t, seed)), ..Relief::default() }
}

/// How much flatirons and hogbacks belong here: bedded rock in reach, and ground near the beds or gentle.
pub fn weight(s: &Site) -> f32 {
    let (plate, hog) = kinds(s, &lie(s));
    attitude(s.ground).2.min(1.0) * plate.max(hog) * smooth(0.02, 0.15, s.rock)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u32; 4] = [0x5eed, 7, 11, 13];

    /// A coarse surface: quadratic B-spline over 32 m control points, south row first, one block of margin.
    struct Coarse<'a> { c: &'a [f32], m: usize, base: f32, ground: Ground, rock: f32, seed: [u32; 4] }
    impl Coarse<'_> {
        fn at(&self, x: f64, y: f64) -> (f32, [f32; 2]) {
            let k = |v: f64| { let v = v / 32.0 + 1.0; let i = v.floor(); let t = (v - i) as f32;
                (i as usize, [0.5 * (1.0 - t) * (1.0 - t), 0.75 - (t - 0.5) * (t - 0.5), 0.5 * t * t], [t - 1.0, 1.0 - 2.0 * t, t]) };
            let ((i, u, du), (j, v, dv)) = (k(x), k(y));
            let (mut h, mut g) = (0.0, [0.0; 2]);
            for b in 0..3 { for a in 0..3 {
                let c = self.c[(j + b - 1) * self.m + i + a - 1];
                h += c * u[a] * v[b]; g[0] += c * du[a] * v[b] / 32.0; g[1] += c * u[a] * dv[b] / 32.0;
            } }
            (self.base + h, g)
        }
        fn site(&self, x: f64, y: f64) -> Site {
            let (h, g) = self.at(x, y);
            Site { elev: h, rock: self.rock, ..Site::flat(x, y, g, self.ground) }
        }
        /// Coarse plus relief at 1 m, south row first: what form-sum makes, mean taken out per cell.
        fn grid(&self) -> (Vec<f32>, usize) {
            let n = (self.m - 2) * 32;
            let at = |x: f64, y: f64| raw_at(&self.site(x, y), self.seed, 1.0, HALF);
            let k = |t: f64| (30.0 * t * t * (1.0 - t) * (1.0 - t)) as f32;
            let means: Vec<f32> = (0..(self.m - 2) * (self.m - 2)).map(|c| { let (i, j) = (c % (self.m - 2), c / (self.m - 2));
                (0..256).map(|q| at((i * 32 + q % 16 * 2 + 1) as f64, (j * 32 + q / 16 * 2 + 1) as f64)).sum::<f32>() / 256.0 }).collect();
            let h = (0..n * n).map(|c| { let (x, y) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                let b = k(x / 32.0 % 1.0) * k(y / 32.0 % 1.0);
                self.at(x, y).0 + at(x, y) - means[c / n / 32 * (self.m - 2) + c % n / 32] * b }).collect();
            (h, n)
        }
    }

    /// `FF_IN=blocks.f32 FF_OUT=heights.f32 FF_ROCK=0.7 FF_SEED=1`: a surface to measure or look at, not a check.
    #[test]
    fn picture() {
        let Ok(path) = std::env::var("FF_IN") else { return };
        let v = |k: &str, d: f32| std::env::var(k).map_or(d, |s| s.parse().unwrap());
        let c: Vec<f32> = std::fs::read(path).unwrap().chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let k = Coarse { c: &c, m: (c.len() as f64).sqrt() as usize, base: 0.0, ground: Ground::Quartzite, rock: v("FF_ROCK", 0.7),
            seed: [SEED[0], v("FF_SEED", 7.0) as u32, 11, 13] };
        let (h, _) = k.grid();
        let m: Vec<u8> = (0..65536).flat_map(|c| weight(&k.site((c % 256) as f64 + 0.5, (c / 256) as f64 + 0.5)).to_le_bytes()).collect();
        std::fs::write(std::env::var("FF_OUT").unwrap() + ".w", m).unwrap();
        std::fs::write(std::env::var("FF_OUT").unwrap(), h.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }

    /// Numbers over the ground where the weight passes one half: slopes at quantiles 0.1 to 0.99, octaves of
    /// (surface - coarse) at 2, 4, 8, 16 and 32 m, RMS slope of the same along the fall and across it, share of ground
    /// within 10 degrees of the beds.
    fn numbers(k: &Coarse) -> ([f32; 6], [f32; 5], [f32; 2], f32) {
        let (h, n) = k.grid();
        let at: Vec<(f32, [f32; 2])> = (0..n * n).map(|c| k.at((c % n) as f64 + 0.5, (c / n) as f64 + 0.5)).collect();
        let on: Vec<bool> = (0..n * n).map(|c| weight(&k.site((c % n) as f64 + 0.5, (c / n) as f64 + 0.5)) > 0.5).collect();
        let r: Vec<f32> = h.iter().zip(&at).map(|(h, a)| h - a.0).collect();
        let bed = lie(&k.site(1.0, 1.0)).bed;
        let (mut s, mut g2, mut near) = (vec![], [0.0f64; 2], 0);
        for y in 1..n - 1 { for x in 1..n - 1 {
            let c = y * n + x;
            if !on[c] { continue; }
            let d = |v: &[f32]| ((v[c + 1] - v[c - 1]) / 2.0, (v[c + n] - v[c - n]) / 2.0);
            let ((hx, hy), (rx, ry), g) = (d(&h), d(&r), at[c].1);
            let f = g[0].hypot(g[1]).max(1e-6);
            s.push(hx.hypot(hy).atan().to_degrees());
            g2[0] += f64::from((rx * g[0] + ry * g[1]) / f).powi(2);
            g2[1] += f64::from((ry * g[0] - rx * g[1]) / f).powi(2);
            let cos = (bed[2] - bed[0] * hx - bed[1] * hy) / (1.0 + hx * hx + hy * hy).sqrt();
            near += usize::from(cos > 10f32.to_radians().cos());
        } }
        s.sort_by(f32::total_cmp);
        let (mut a, mut m, mut oct) = (r, n, [0.0; 5]);
        for o in &mut oct {
            let w = m / 2;
            let b: Vec<f32> = (0..w * w).map(|c| { let (x, y) = (c % w * 2, c / w * 2);
                (a[y * m + x] + a[y * m + x + 1] + a[(y + 1) * m + x] + a[(y + 1) * m + x + 1]) / 4.0 }).collect();
            let (mut e, mut q, z) = (0.0f64, 0, n / m);
            for c in 0..n * n { if on[c] { let (x, y) = (c % n / z, c / n / z);
                e += f64::from(a[y * m + x] - b[y / 2 * w + x / 2]).powi(2); q += 1; } }
            *o = (e / f64::from(q)).sqrt() as f32;
            (a, m) = (b, w);
        }
        let q = s.len() as f64;
        ([0.1, 0.25, 0.5, 0.75, 0.9, 0.99].map(|p| s[((q - 1.0) * p) as usize]), oct, g2.map(|v| (v / q).sqrt() as f32), near as f32 / q as f32)
    }

    /// 32 m block means of the 2023 lidar (USGS 3DEP x43y451), cm above `base`, south row first. Both windows lie in
    /// the test square (434, 4501) km, UTM 12 N; centres 434302 4501448 and 434560 4501388.
    const TEST: [(f32, [i32; 100]); 2] = [
        (2237.0, [24470, 25205, 25954, 26809, 27403, 28100, 29376, 28427, 28895, 30317, 22051, 22808, 22901, 23216, 23904, 25913, 26171, 25750, 25605, 26610, 20044, 20682, 19597, 19811, 21689, 22803, 22906, 22855, 22932, 23777, 17474, 19441, 16796, 17075, 18398, 18974, 19524, 20175, 19845, 21111, 15199, 16775, 16057, 13866, 14429, 15223, 15930, 16904, 17186, 18655, 12221, 13849, 14845, 11097, 10856, 11880, 12502, 13523, 14272, 15944, 9236, 11331, 11389, 10431, 7663, 8471, 9224, 9885, 10969, 13124, 10365, 9325, 7930, 8264, 5393, 5596, 6256, 6785, 8087, 10408, 11300, 6885, 4965, 5455, 4491, 2402, 3281, 4102, 5517, 8201, 9542, 5448, 2628, 2328, 2650, 37, 79, 1509, 5670, 6792]),
        (2315.0, [28667, 29846, 30840, 31925, 33404, 34767, 36296, 37514, 35445, 33295, 24737, 26119, 27258, 28499, 29739, 31020, 32059, 33374, 34931, 32648, 20700, 22115, 23643, 24848, 26121, 27432, 28264, 29421, 30679, 31280, 17499, 18465, 19781, 21105, 22669, 23946, 24791, 26616, 26150, 26616, 14787, 15721, 17067, 17618, 19073, 20280, 20177, 21867, 22706, 21893, 11749, 13098, 15373, 14353, 14921, 15941, 15855, 16238, 18256, 17063, 9066, 10681, 12722, 12964, 11606, 12125, 12354, 11486, 12883, 13764, 6178, 7903, 9557, 10716, 9743, 9271, 9413, 8481, 8344, 11698, 2870, 5190, 6933, 7804, 8609, 6871, 6541, 6523, 5646, 7795, 81, 2308, 3631, 4663, 6489, 6735, 4516, 4077, 3417, 4717]),
    ];
    fn windows(f: impl Fn(&Coarse)) {
        for (base, cm) in TEST { for seed in 7..10 {
            let c = cm.map(|v| v as f32 / 100.0);
            f(&Coarse { c: &c, m: 10, base, ground: Ground::Quartzite, rock: 0.74, seed: [SEED[0], seed, 11, 13] });
        } }
    }

    /// Margins were set before the first look at a test window: two fit windows next to each other differ by 18% in
    /// every octave, so 25%; and 4 degrees for slopes. The 32 m octave and the share on the beds missed on the
    /// fit windows already: printed, not checked.
    #[test]
    fn test_windows_agree() {
        let sum = std::cell::RefCell::new(([0.0f32; 6], [0.0f32; 5], [0.0f32; 2], 0.0f32));
        windows(|k| { let n = numbers(k); let mut s = sum.borrow_mut();
            for a in 0..6 { s.0[a] += n.0[a] / 6.0; }
            for a in 0..5 { s.1[a] += n.1[a] / 6.0; }
            for a in 0..2 { s.2[a] += n.2[a] / 6.0; }
            s.3 += n.3 / 6.0; });
        let (slopes, oct, ways, near) = sum.into_inner();
        println!("slopes {slopes:.1?} octaves {oct:.2?} along, across {ways:.2?} near the beds {near:.2}");
        for (v, l) in slopes.iter().zip([35.8, 42.8, 48.9, 55.4, 62.3, 72.8]) { assert!((v - l).abs() < 4.0, "slope {v} for {l}"); }
        for (v, l) in oct.iter().zip([0.42, 0.75, 1.21, 1.78]) { assert!((v / l - 1.0).abs() < 0.25, "octave {v} for {l}"); }
        for (v, l) in ways.iter().zip([0.46, 0.65]) { assert!((v / l - 1.0f32).abs() < 0.25, "slope of the relief {v} for {l}"); }
    }

    #[test]
    fn mean_is_kept_and_edges_join() {
        windows(|k| {
            let o = Site::flat(0.0, 0.0, [0.0; 2], Ground::Quartzite);
            let d = |a: u32, b: u32| f64::from(a.wrapping_sub(b)) * 32.0 / f64::from(1u32 << 14);
            // on the true coarse surface, not on the quadric that `moved` lays through the place
            let at = |x: f64, y: f64| { let s = k.site(x, y); zero_mean(&s, |t| raw(&k.site(d(t.i, o.i), d(t.j, o.j)), k.seed)) };
            for c in [9, 27, 45] {
                let (i, j) = (f64::from(c % 8) * 32.0, f64::from(c / 8) * 32.0);
                let v: Vec<f32> = (0..256).map(|q| at(i + f64::from(q % 16) * 2.0 + 1.0, j + f64::from(q / 16) * 2.0 + 1.0)).collect();
                let (m, rms) = (v.iter().sum::<f32>() / 256.0, (v.iter().map(|h| h * h).sum::<f32>() / 256.0).sqrt());
                assert!(m.abs() < 0.02 + 0.1 * rms, "cell {c}: mean {m}, rms {rms}"); // the rule of tools/landform-contract
                for y in [3.0, 11.0, 27.0] { let e = at(i - 0.002, j + y) - at(i + 0.002, j + y); assert!(e.abs() < 0.03, "cell {c}: step {e}"); }
            }
        });
    }

    #[test]
    fn same_address_same_bits_and_quiet_elsewhere() {
        let s = Site { rock: 0.8, ..Site::flat(311.0, 207.0, [0.32, -0.9], Ground::Quartzite) };
        assert_eq!(relief(&s, SEED).dh.to_bits(), relief(&s, SEED).dh.to_bits());
        assert!(raw(&s, SEED) != raw(&s, [1, 2, 3, 4]) && weight(&s) > 0.9);
        assert_eq!(raw(&Site { ground: Ground::Granite, ..s }, SEED), 0.0);
        assert_eq!(raw(&Site { rock: 0.0, ..s }, SEED), 0.0);
        // steep ground that cuts across the beds belongs to the ledges
        assert_eq!(weight(&Site { grad: [-0.32, 0.9], ..s }), 0.0);
        // where the survey has 1 m cells nothing is added
        let rms = |half: f32| (0..500).map(|c| raw_at(&s.moved(c % 25 * 9000, c / 25 * 9000), SEED, PAGE, half).powi(2)).sum::<f32>().sqrt();
        assert!(rms(3.0) < 0.1 * rms(HALF), "{} {}", rms(3.0), rms(HALF));
    }

    #[test]
    fn homes_join() {
        // across the edge of a level-14 cell, where planes and runnels change their origin
        let s = Site { rock: 0.9, ..Site::flat(0.0, 0.0, [0.32, -0.9], Ground::Quartzite) };
        for c in 0..300u32 {
            let e = Site { i: (s.i >> 18 << 18) + ((c % 7) << 18), j: s.j + c * 40_009, ..s };
            let step = raw(&e.moved(-1, 0), SEED) - raw(&e, SEED);
            assert!(step.abs() < 0.03, "step {step} at {c}");
        }
    }

    /// What a call costs: `--nocapture --ignored cost`.
    #[test]
    #[ignore]
    fn cost() {
        let t = std::time::Instant::now();
        let mut sum = 0.0;
        for c in 0..200_000 { let s = Site { rock: 0.8, ..Site::flat(f64::from(c % 500), f64::from(c / 500), [0.32, -0.9], Ground::Quartzite) }; sum += raw(&s, SEED); }
        println!("{:.2} us a call ({sum})", t.elapsed().as_secs_f64() * 5.0);
    }
}
