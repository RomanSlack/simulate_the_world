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

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site};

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
const MOVES: [f32; 3] = [0.5, 1.0, 0.9];
/// Levels whose cells (64, 32, 8, 4 m) bend each set, as in `ledges.rs`; plates bend less than ledges.
const BENDS: [u32; 4] = [17, 18, 20, 21];
const BEND: f32 = 0.05;
/// Runnels: spacing along the strike, m, and mean depth over spacing.
const RUNNELS: [(f32, f32); 2] = [(36.0, 0.22), (14.0, 0.07)];
/// Length down the dip over which a runnel changes its depth, in spacings.
const REACH: f32 = 5.0;
/// Rise over run of a plate's edge on top of the ground's own.
const EDGE: f32 = 3.0;
/// Across-strike slope of the runnel sides that edges are sized for.
const SIDE: f32 = 0.35;
/// Steepest side of a hogback, rise over run: loose stone lies at 33 degrees.
const REPOSE: f32 = 0.65;
/// Spacing of the samples [`raw`] is made for, m: level-23 height pages.
const PAGE: f32 = 1.2;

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
/// of the coarse surface at this very place. `cell` is the spacing of the samples, m.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32) -> f32 {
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
    let ridge = ((REPOSE - fall) / (l.dip - fall).max(0.1)).clamp(0.0, 1.0);
    let most = bare * (plate + (1.0 - plate) * hog * ridge);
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
            let (t, c) = ((x - lo) / (hi - lo), 0.5 + 0.35 * (2.0 * unit(own[1]) - 1.0));
            let cut = if t < c { t / c } else { (1.0 - t) / (1.0 - c) };
            let d = line(v / (REACH * gap) + unit(own[2]), seed, s, own[3], st + 1);
            // mean of cut x d is a quarter
            z += plate * (0.4 + 0.6 * bare) * deep * gap * (0.5 - 2.0 * cut * d * (hi - lo));
        }
        let mut bend = 0.0;
        for (&(thick, k), moves) in BEDS.iter().zip(MOVES) {
            bend += BEND * thick * w[k as usize][0];
            let live = most * moves * smooth(1.5 * cell, 3.0 * cell, thick / rate) * smooth(34.0, 18.0, thick / rate);
            // a bed wider than the coarse cells on this slope is in the survey already
            if live <= 0.0 { continue; }
            let q = (l.bed[0] * p[0] + l.bed[1] * p[1] + l.bed[2] * z + bend) / thick;
            let (lo, hi, bed) = slab(q, seed, s, home, BED_STREAM + 8 * k);
            let (size, t) = ((hi - lo) * thick, (q - lo) / (hi - lo));
            // a plate is strong in one place and rotten in another
            let m = live * smooth(0.38, 0.68, line(u / (6.0 * thick) + unit(bed[2]), seed, s, bed[1], STREAM + 32 + k));
            let wide = (m * rate / (l.bed[2] * EDGE)).max(1.2 * cell * rate / size).max(0.4 * hog * (1.0 - plate)).clamp(0.05, 0.95);
            let place = 0.5 + 0.45 * (1.0 - wide) * (2.0 * unit(bed[3]) - 1.0);
            let r = ((t - place) / wide + 0.5).clamp(0.0, 1.0);
            z += m * size / l.bed[2] * (r * r * (3.0 - 2.0 * r) - t);
        }
        dh += share * (z - s.elev);
    }
    dh
}

/// [`raw_at`] for height pages.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE) }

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
            let at = |x: f64, y: f64| raw_at(&self.site(x, y), self.seed, 1.0);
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
}
