//! Ledges and cliff bands on bedded rock, 32 m down to 0.6 m beds (form-ledges, hash stream 3 x 256).
//!
//! Hard and weak beds take turns. Where the ground cuts across them, a hard bed stands up as a riser
//! and a weak one lies back as a tread, so the fall between two bedding planes is not spread evenly
//! but dropped at one edge. That is all this does: inside each bed it moves the fall the coarse
//! surface already has into a riser, and joints break every bed into bricks of their own strength,
//! so a ledge ends or changes height after two to three times its spacing. Where a face lies along
//! the beds they never reach the surface: it stays a clean slab, broken only by the joint square to
//! the beds. Measurements, sources and limits: docs/research/landforms/ledges.md.
//!
//! No plane is anchored to a cell of the size it draws, so nothing follows the grid.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 3 * 256;
/// Planes are measured from the middle of a level-14 cell (about 512 m): near enough for f32.
const HOME: u32 = 14;
/// Two homes blend over this share of a cell (about 15 m) on each side of their edge.
const SEAM: f32 = 0.03;
/// Thickness of the sets of beds, m. The first three follow the 32, 8 and 2.5 m sets of
/// `geology/src/joints.rs` closely enough that a drawn crack and a ledge are of one size.
const BEDS: [f32; 5] = [30.0, 11.0, 4.2, 1.6, 0.6];
/// Share of the fall a set may move into its risers, strongest brick.
const MOVES: [f32; 5] = [1.0, 0.90, 0.60, 0.42, 0.35];
/// Levels whose cells (64, 32, 8, 4, 1 m) bend each set.
const BENDS: [u32; 5] = [17, 18, 20, 21, 23];
/// How far a set bends, and how far its bricks stand out or back, as shares of its thickness.
const BEND: f32 = 0.30;
const PROUD: f32 = 0.09;
/// Spacing of the samples [`raw`] is made for, m: level-23 height pages.
const PAGE: f32 = 1.2;
/// Riser width as a share of the bed.
const RISER: f32 = 0.30;
/// Rise over run no riser passes: 78 degrees. A height field smears anything steeper.
const STEEPEST: f32 = 4.7;
/// Brick length along the strike over bed thickness.
const BRICK: f32 = 1.6;

/// Dip and compass direction of the dip, degrees, and how strongly beds show, by rock.
fn attitude(g: Ground) -> (f32, f32, f32) {
    match g {
        // Mount Olympus: scout-fracture, lidar facets and the UGS Sugar House map.
        Ground::Quartzite => (52.7, 340.1, 1.0),
        // Cascade Mountain above Provo: this lane, from the ledges in the lidar.
        Ground::Limestone => (18.0, 350.0, 1.25),
        // Shale is the weak bed itself: few ledges, all low (estimate).
        Ground::Shale => (52.7, 340.1, 0.3),
        // Granite has sheets, not beds: form-slabs. Loose ground has neither.
        _ => (0.0, 0.0, 0.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The irregular slab that holds `x` (mean thickness 1): its faces, its own words, and those of
/// the slab above. A face belongs to the slab above it.
fn slab(x: f32, seed: [u32; 4], s: &Site, key: u32, stream: u32) -> (f32, f32, [u32; 4], [u32; 4]) {
    let word = |k: i32| hash(seed, s.face, 0, k as u32, key, stream);
    let at = |k: i32, w: [u32; 4]| k as f32 + 0.7 * unit(w[0]);
    let k = x.floor() as i32;
    let w = word(k);
    let e = at(k, w);
    if x < e { let v = word(k - 1); (at(k - 1, v), e, v, w) } else { let v = word(k + 1); (e, at(k + 1, v), w, v) }
}

/// Smooth value noise, -1 to 1, on the cells of `level`.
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

/// The ground as the sets so far have left it.
struct Shape { z: f32, grad: [f32; 2] }

/// One set of parallel planes: `n` its unit normal, `along` the unit vector its bricks run along.
/// Moves the fall of `now` into this set's risers.
#[allow(clippy::too_many_arguments)]
fn set(now: &mut Shape, s: &Site, seed: [u32; 4], p: [f32; 2], n: [f32; 3], along: [f32; 3], bend: [f32; 2], key: u32, stream: u32, thick: f32, amount: f32, cell: f32) {
    let g = [n[0] + n[2] * now.grad[0], n[1] + n[2] * now.grad[1]];
    let rate = g[0].hypot(g[1]);
    let sin = rate / (1.0 + now.grad[0] * now.grad[0] + now.grad[1] * now.grad[1]).sqrt();
    // narrower than the samples: it would only be noise
    let run = thick / rate.max(1e-3);
    let live = amount * smooth(0.08, 0.6, sin) * smooth(1.5 * cell, 3.0 * cell, run);
    if live <= 0.0 { return; }
    let dot = |a: [f32; 3]| a[0] * p[0] + a[1] * p[1] + a[2] * now.z;
    let (q, c) = ((dot(n) + bend[0]) / thick, (dot(along) + bend[1]) / (BRICK * thick));
    let (lo, hi, bed, _) = slab(q, seed, s, key, stream);
    let (size, t) = ((hi - lo) * thick, (q - lo) / (hi - lo));
    // joints: each bed is cut on its own, so they stop at its faces as bricks do
    // They lean by up to 40 degrees, each bed its own way
    let c = c + 1.7 * (unit(bed[2]) - 0.5) * (t - 0.5) * size / (BRICK * thick);
    let (a, b, brick, next) = slab(c, seed, s, bed[1], stream + 1);
    let x = (c - a) / (b - a);
    // strength and riser place belong to the brick; at a joint both sides meet in the joint's own
    let edge = if x < 0.5 { brick } else { next };
    let side = 0.5 - (x - 0.5).abs();
    let near = smooth(0.22, 0.0, side);
    let mix = |a: f32, b: f32| a + (b - a) * near;
    let move_ = (live * mix(smooth(0.1, 0.8, unit(brick[1])), 0.5 * unit(edge[2]))).min(1.0);
    // rise of the coarse ground per metre across the traces, and per metre through the beds. Not of
    // `now`: that turns within a metre at a riser, and a thick bed would leap with it
    // (a set wider than the coarse cells on this slope is in the survey already)
    let e = [n[0] + n[2] * s.grad[0], n[1] + n[2] * s.grad[1]];
    let flat = e[0].hypot(e[1]).max(1e-3);
    let up = (s.grad[0] * e[0] + s.grad[1] * e[1]) / flat;
    let gain = up / flat * smooth(56.0, 28.0, thick / flat);
    let fall = up.abs();
    let wide = RISER.max(1.2 * cell * rate / size).max(1.5 * move_ * fall / (STEEPEST - fall * (1.0 - move_)).max(0.1)).min(0.95);
    // all the fall of the bed at one place, none at its faces: zero there, and zero on average
    let place = 0.5 + 0.45 * (1.0 - wide) * (2.0 * mix(unit(brick[3]), unit(edge[3])) - 1.0);
    let r = ((t - place) / wide + 0.5).clamp(0.0, 1.0);
    // the whole brick stands a little out of the face, or back
    let proud = PROUD * live * size * (2.0 * unit(brick[2]) - 1.0) * smooth(0.0, 0.30, side) * smooth(0.0, 0.30, 0.5 - (t - 0.5).abs());
    now.z += move_ * gain * size * (r * r * (3.0 - 2.0 * r) - t) + proud;
    // the slope the next set sees; it jumps where beds of unlike strength meet, so let it go there
    let turn = move_ * gain * (6.0 * r * (1.0 - r) / wide - 1.0) * smooth(0.0, 0.12, 0.5 - (t - 0.5).abs());
    now.grad = [now.grad[0] + g[0] * turn, now.grad[1] + g[1] * turn];
}

/// Height the ledges add before the mean of the level-18 cell is taken out, m.
/// `s.elev` and `s.grad` must be those of the coarse surface at this very place. `cell` is the spacing
/// of the samples, m: sets of beds too thin for it fade out, down to 0.6 m beds at 0.2 m.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32) -> f32 {
    let (dip, az, shows) = attitude(s.ground);
    let rock = s.rock.clamp(0.0, 1.0);
    if shows * rock <= 0.0 || s.slope() < 0.1 { return 0.0; }
    let ((sd, cd), (sa, ca)) = (dip.to_radians().sin_cos(), az.to_radians().sin_cos());
    let bed = [sa * sd, ca * sd, cd];
    let strike = [-ca, sa, 0.0];
    // square to the beds and to the strike: the only planes that step a bed-parallel face
    let cross = [-sa * cd, -ca * cd, sd];
    let w: [[f32; 3]; 5] = std::array::from_fn(|k| wander(s, seed, BENDS[k], STREAM + 128 + k as u32));
    // bare rock comes in outcrops: noise over the quantile that leaves the share `rock` bare
    let lumps = 0.45 * w[0][2] + 0.40 * w[1][2] + 0.25 * w[2][2];
    let cut = 0.15 * ((1.0 - rock).max(0.01) / rock.max(0.01)).ln();
    let (hi, hj) = s.cell(HOME);
    let uv = s.uv(HOME);
    // share of the neighbour across the nearest edge, half at the edge itself
    let side = |t: f32| if t < 0.5 { (-1i32, 0.5 * smooth(SEAM, 0.0, t)) } else { (1, 0.5 * smooth(1.0 - SEAM, 1.0, t)) };
    let ((di, wi), (dj, wj)) = (side(uv[0]), side(uv[1]));
    let mut dh = 0.0;
    for (a, b, share) in [(0, 0, (1.0 - wi) * (1.0 - wj)), (di, 0, wi * (1.0 - wj)), (0, dj, (1.0 - wi) * wj), (di, dj, wi * wj)] {
        if share <= 0.0 { continue; }
        let (ci, cj) = (hi.wrapping_add_signed(a), hj.wrapping_add_signed(b));
        let p = s.from_cell(HOME, ci, cj);
        let home = hash(seed, s.face, HOME, ci, cj, STREAM)[0];
        let mut now = Shape { z: s.elev, grad: s.grad };
        let mut bend = [0.0; 2];
        for (k, &thick) in BEDS.iter().enumerate() {
            for c in 0..2 { bend[c] += BEND * thick * w[k][c]; }
            // the next finer noise frays the edges
            let fray = w[(k + 1).min(4)];
            let edge = [bend[0] + 0.14 * thick * fray[1], bend[1] + 0.3 * thick * fray[0]];
            // stone and soil lie on what the larger beds left flat, and their risers stay bare
            let lean = now.grad[0].hypot(now.grad[1]);
            let bare = smooth(-0.18, 0.18, lumps - cut + 0.25 * (lean - s.slope())) * smooth(0.3, 0.7, lean);
            let amount = MOVES[k] * shows * bare * rock.sqrt();
            let st = STREAM + k as u32 * 8;
            set(&mut now, s, seed, p, bed, strike, edge, home, st, thick, amount, cell);
            set(&mut now, s, seed, p, cross, strike, [edge[1], edge[0]], home, st + 4, thick, 0.35 * amount, cell);
        }
        dh += share * (now.z - s.elev);
    }
    dh
}

/// [`raw_at`] for height pages.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |t| raw(t, seed)), ..Relief::default() }
}

/// How much ledges belong here: bare bedded rock steeper than loose stone lies. `raw` already grows
/// with the share of rock, so this is only the edge of the landform's ground.
pub fn weight(s: &Site) -> f32 {
    let shows = attitude(s.ground).2.min(1.0);
    shows * smooth(0.45, 0.75, s.slope()) * smooth(0.02, 0.15, s.rock)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "in_crate")]
    use super::super::site::stats;
    #[cfg(not(feature = "in_crate"))]
    use super::site::stats;

    /// Mean of the ledges over the level-18 cell of `s`, on the true coarse surface.
    fn cell_mean(s: &Site, at: impl Fn(&Site) -> Site) -> f32 {
        let base = Site { i: s.i >> 14 << 14, j: s.j >> 14 << 14, ..*s };
        (0..256).map(|c| raw_at(&at(&base.moved(c % 16 * 1024 + 512, c / 16 * 1024 + 512)), SEED, 1.0)).sum::<f32>() / 256.0
    }
    fn bump(s: &Site) -> f32 {
        let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        let [u, v] = s.uv(18);
        k(u) * k(v)
    }

    const SEED: [u32; 4] = [0x5eed, 7, 11, 13];

    /// A coarse surface: quadratic B-spline over 32 m control points, south row first.
    struct Coarse<'a> { c: &'a [f32], m: usize, base: f32, ground: Ground, rock: f32 }
    impl Coarse<'_> {
        /// Height and gradient (east, north) `x`, `y` metres from the south-west corner of the inner
        /// blocks (one block of margin all round).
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
        /// Coarse plus ledges, and the ledges alone, at 1 m, south row first.
        fn grid(&self) -> (Vec<f32>, Vec<f32>, usize) {
            let n = (self.m - 2) * 32;
            let o = Site::flat(0.0, 0.0, [0.0; 2], self.ground);
            let back = |s: &Site| { let d = |a: u32, b: u32| f64::from(a.wrapping_sub(b)) * 32.0 / f64::from(1u32 << 14);
                self.site(d(s.i, o.i), d(s.j, o.j)) };
            let means: Vec<f32> = (0..(self.m - 2) * (self.m - 2)).map(|c|
                cell_mean(&self.site((c % (self.m - 2)) as f64 * 32.0 + 16.0, (c / (self.m - 2)) as f64 * 32.0 + 16.0), back)).collect();
            let r: Vec<f32> = (0..n * n).map(|c| { let (x, y) = (c % n, c / n);
                let s = self.site(x as f64 + 0.5, y as f64 + 0.5);
                raw_at(&s, SEED, 1.0) - means[y / 32 * (self.m - 2) + x / 32] * bump(&s) }).collect();
            let h = (0..n * n).map(|c| r[c] + self.at((c % n) as f64 + 0.5, (c / n) as f64 + 0.5).0).collect();
            (h, r, n)
        }
        /// RMS slope of `r` along the coarse fall and across it.
        fn grades(&self, r: &[f32], n: usize) -> [f32; 2] {
            let (mut a, mut b) = (0.0, 0.0);
            for y in 1..n - 1 { for x in 1..n - 1 {
                let g = self.at(x as f64 + 0.5, y as f64 + 0.5).1;
                let s = g[0].hypot(g[1]).max(1e-6);
                let (dx, dy) = ((r[y * n + x + 1] - r[y * n + x - 1]) / 2.0, (r[(y + 1) * n + x] - r[(y - 1) * n + x]) / 2.0);
                a += ((dx * g[0] + dy * g[1]) / s).powi(2); b += ((dy * g[0] - dx * g[1]) / s).powi(2);
            } }
            let k = ((n - 2) * (n - 2)) as f32;
            [(a / k).sqrt(), (b / k).sqrt()]
        }
    }
    /// An even slope of `deg` facing `aspect`, 256 m square.
    fn plane(deg: f32, aspect: f32) -> Vec<f32> {
        let (s, a) = (deg.to_radians().tan(), aspect.to_radians());
        (0..100).map(|c| -s * 32.0 * ((c % 10) as f32 * a.sin() + (c / 10) as f32 * a.cos())).collect()
    }
    fn on_plane(deg: f32, aspect: f32, ground: Ground, rock: f32) -> ([f32; 2], Vec<f32>, [f32; 6]) {
        let mut sum = ([0.0; 2], vec![0.0; 4], [0.0; 6]);
        for base in [1500.0, 1931.0, 2407.0, 2950.0] {
            let c = plane(deg, aspect);
            let k = Coarse { c: &c, m: 10, base, ground, rock };
            let (h, r, n) = k.grid();
            let (g, o, q) = (k.grades(&r, n), stats::octaves(&r, n), stats::slopes(&h, n, 1.0));
            for a in 0..2 { sum.0[a] += g[a] / 4.0; }
            for a in 0..4 { sum.1[a] += o[a] / 4.0; }
            for a in 0..6 { sum.2[a] += q[a] / 4.0; }
        }
        sum
    }

    #[test]
    fn numbers() {
        for (name, d, a, g, r) in [("level beds", 43.9, 155.0, Ground::Quartzite, 0.49), ("slab", 45.6, 335.0, Ground::Quartzite, 0.74),
            ("beds down the fall", 40.0, 70.0, Ground::Quartzite, 0.5), ("provo", 44.3, 190.0, Ground::Limestone, 0.47), ("steep", 56.0, 155.0, Ground::Quartzite, 0.9)] {
            let (g, o, q) = on_plane(d, a, g, r);
            println!("{name}: fall {:.2} across {:.2} octaves {o:.2?} slopes {q:.1?}", g[0], g[1]);
        }
    }
    /// `FL_IN=control.f32 FL_OUT=heights.f32 FL_ROCK=0.5`: a surface to look at, not a check.
    #[test]
    fn picture() {
        let Ok(path) = std::env::var("FL_IN") else { return };
        let c: Vec<f32> = std::fs::read(path).unwrap().chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let ground = if std::env::var("FL_LIMESTONE").is_ok() { Ground::Limestone } else { Ground::Quartzite };
        let k = Coarse { c: &c, m: (c.len() as f64).sqrt() as usize, base: 0.0, ground, rock: std::env::var("FL_ROCK").unwrap().parse().unwrap() };
        let (h, _, _) = k.grid();
        std::fs::write(std::env::var("FL_OUT").unwrap(), h.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
}
