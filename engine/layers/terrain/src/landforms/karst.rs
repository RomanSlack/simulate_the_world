//! Limestone ground, 32 m down to 0.5 m (form-karst, hash stream 25 x 256): the broken pavement of
//! clints and grikes, and sinkholes. Ledges on limestone walls are form-ledges'.
//!
//! Rain widens the joints of bare limestone into clefts (grikes) and leaves the blocks between them
//! (clints). Ice and frost took some blocks lower than their neighbours. So the ground is bricks along
//! two joint sets, at four sizes: each brick stands higher or lower than the coarse surface, lies
//! flatter than it, and ends at a cleft. Where water goes down through a joint, a sinkhole opens.
//! Sinkholes are closed pits on purpose. Rock runs under soil, so bricks fade with the share of bare
//! rock, sinkholes do not. Measurements, sources and limits: docs/research/landforms/karst.md.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site, COARSE};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site, COARSE};

const STREAM: u32 = 25 * 256;
/// Joints are measured from the middle of a level-14 cell (about 512 m), as in ledges.rs.
const HOME: u32 = 14;
/// Two homes blend over this share of a cell (about 15 m) on each side of their edge.
const SEAM: f32 = 0.03;
/// Strike of the first joint set, degrees from north (lidar above Tony Grove); the second is square to it.
const STRIKE: f32 = 37.0;
/// Mean spacing of the joints that bound bricks of each size, m. Grikes proper are the first two.
const SPACING: [f32; 4] = [2.4, 5.5, 13.0, 30.0];
/// Levels whose cells (8, 16, 32, 64 m) bend each size.
const BENDS: [u32; 4] = [20, 19, 18, 17];
/// How far a brick stands up or down, as a share of its spacing (fit on the "fit" windows).
const STAND: [f32; 4] = [0.20, 0.19, 0.20, 0.27];
/// Width of a brick's rounded edge as a share of its spacing, and how far its joints turn from [`STRIKE`],
/// degrees: small clints are knobs, large ones keep the lines seen in the lidar (by eye).
const ROUND: [f32; 4] = [0.45, 0.38, 0.24, 0.16];
const TURN: [f32; 4] = [-24.0, 17.0, -8.0, 0.0];
/// Share of its own fall a brick loses at most: treads lie flatter than the hill.
const TREAD: f32 = 0.8;
/// Deepest hollow as a share of the fall across the brick (fit on the number of closed pits in the lidar).
const SPILL: f32 = 0.25;
/// Brick length over width.
const LONG: f32 = 1.8;
/// Of 256 busy corners, how many hold a sinkhole; and of 4 level-15 cells (256 m), how many are busy.
const PITS: u32 = 15;
const BUSY: u32 = 2;
/// Sample spacing [`raw`] is made for, m, and the wavelength of which the page under it holds half
/// (band-30-10's rule, held.rs: 80 m outside the lidar, 3 m inside).
const PAGE: f32 = 1.2;
const HALF: f32 = 80.0;

/// Share of the height at wavelength `wave` that the page does not hold. As `lacks` in held.rs.
fn lacks(wave: f32, half: f32) -> f32 { let r = wave / half; let r2 = r * r; 1.0 / (1.0 + r2 * r2).sqrt() }

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The interval of irregular length (mean 1) that holds `x`, and its own words.
fn slab(x: f32, seed: [u32; 4], s: &Site, key: u32, stream: u32) -> (f32, f32, [u32; 4]) {
    let word = |k: i32| hash(seed, s.face, 0, k as u32, key, stream);
    let at = |k: i32, w: [u32; 4]| k as f32 + 0.7 * unit(w[0]);
    let k = x.floor() as i32;
    let w = word(k);
    let e = at(k, w);
    if x < e { let v = word(k - 1); (at(k - 1, v), e, v) } else { (e, at(k + 1, word(k + 1)), w) }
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

/// Bricks of all four sizes at `p` metres from the middle of home `key`.
fn bricks(s: &Site, seed: [u32; 4], p: [f32; 2], key: u32, w: &[[f32; 3]; 4], amount: [f32; 4], cell: f32) -> f32 {
    let mut h = 0.0;
    for (k, &t) in SPACING.iter().enumerate() {
        if amount[k] <= 0.0 { continue; }
        // metres across the first joints and along them, and the fall of the ground in the same axes
        let (sn, cs) = (STRIKE + TURN[k]).to_radians().sin_cos();
        let (x, y) = (p[0] * cs - p[1] * sn, p[0] * sn + p[1] * cs);
        let g = [s.grad[0] * cs - s.grad[1] * sn, s.grad[0] * sn + s.grad[1] * cs];
        // the next finer noise frays the edges
        let fray = if k == 0 { [0.0; 3] } else { w[k - 1] };
        let st = STREAM + k as u32 * 8;
        let q = x / t + 0.60 * w[k][0] + 0.12 * fray[1];
        let (lo, hi, row) = slab(q, seed, s, key, st);
        let r = y / (LONG * t) + 0.45 * w[k][1] + 0.12 * fray[0];
        let (a, b, own) = slab(r, seed, s, row[1], st + 1);
        // metres to the nearest joint of either set
        let (dx, dy) = ((q - lo).min(hi - q) * t, (r - a).min(b - r) * LONG * t);
        let ramp = (ROUND[k] * t).max(1.2 * cell);
        let edge = smooth(0.0, ramp, dx) * smooth(0.0, ramp, dy);
        // the brick's own height, and its top turned back towards level
        let c = 2.0 * unit(own[1]) - 1.0;
        let up = STAND[k] * t * c * c.abs();
        let flat = TREAD * unit(own[2]) * (g[0] * (q - 0.5 * (lo + hi)) * t + g[1] * (r - 0.5 * (a + b)) * LONG * t);
        // Soil and rubble fill a low brick until its water spills over the lower edge: a hollow is no deeper
        // than the ground falls across part of it. No brick stands off the slope by more than half its width
        let spill = SPILL * (g[0].abs() * (hi - lo) + g[1].abs() * (b - a) * LONG) * t;
        h += amount[k] * edge * (up - flat).clamp(-spill.min(0.5 * t), 0.5 * t);
    }
    h
}

/// Sinkholes. They hang on the corners of level-18 cells, where taking out the cell's mean moves nothing:
/// in the middle of a cell it would fill a third of the pit again. Four corners reach every pit.
fn sinkholes(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    let gentle = smooth(0.30, 0.14, s.slope());
    if gentle <= 0.0 { return 0.0; }
    let (ci, cj) = s.cell(COARSE);
    let mut h = 0.0;
    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let (i, j) = (ci.wrapping_add(a), cj.wrapping_add(b));
        // clusters: whole numbers only decide what is there
        if hash(seed, s.face, 15, i >> 3, j >> 3, STREAM + 64)[0] & 3 >= BUSY { continue; }
        let w = hash(seed, s.face, COARSE, i, j, STREAM + 65);
        if w[0] & 255 >= PITS { continue; }
        let v = hash(seed, s.face, COARSE, i, j, STREAM + 66);
        let c = s.from_cell(COARSE, i, j);
        let (u, t) = (0.5 + 0.5 * (unit(w[1]) - 0.5), 0.5 + 0.5 * (unit(w[2]) - 0.5));
        let m = s.metric;
        // from_cell measures from the middle of the cell whose lower corner this is
        let d = [c[0] + u * m[0][0] + t * m[1][0], c[1] + u * m[0][1] + t * m[1][1]];
        // widths 8 to 38 m, median 15
        let wide = (15.0 * ((unit(v[0]) - 0.5) * 1.9).exp()).min(1.18 * s.width(COARSE));
        let (sn, cs) = (std::f32::consts::PI * unit(v[1])).sin_cos();
        let long = 1.0 + 0.25 * unit(v[2]);
        let (x, y) = ((d[0] * cs + d[1] * sn) / long, (d[1] * cs - d[0] * sn) * long);
        let r2 = (x * x + y * y) * 4.0 / (wide * wide);
        if r2 < 1.0 {
            // depth over width 0.10 to 0.28: a bowl when shallow, a funnel when deep; the deepest
            // of the wide ones in the lidar is about 4 m
            let deep = 0.10 + 0.18 * unit(v[3]) * unit(v[3]);
            h -= (deep * wide).min(4.5) * (1.0 - r2) * (1.0 - r2) * lacks(2.0 * wide, half);
        }
    }
    gentle * h
}

/// Height before the mean of the level-18 cell is taken out, m, for samples `cell` metres apart on a
/// page that holds half the power at wavelength `half` m.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32, half: f32) -> f32 {
    if s.ground != Ground::Limestone { return 0.0; }
    let mut dh = sinkholes(s, seed, half);
    let rock = s.rock.clamp(0.0, 1.0);
    if rock <= 0.0 { return dh; }
    // too narrow for the samples: it would only be noise
    let amount: [f32; 4] = std::array::from_fn(|k| lacks(2.0 * SPACING[k], half) * smooth(1.2 * cell, 2.4 * cell, SPACING[k]));
    let w: [[f32; 3]; 4] = std::array::from_fn(|k| wander(s, seed, BENDS[k], STREAM + 72 + k as u32));
    // bare rock comes in outcrops: noise over the quantile that leaves the share `rock` bare.
    // The first factor lets the last outcrops sink in instead of switching off at rock = 0
    let lumps = 0.50 * w[3][2] + 0.40 * w[2][2] + 0.25 * w[1][2] + 0.12 * w[0][2];
    let bare = smooth(0.0, 0.3, rock) * smooth(-0.32, 0.32, lumps - 0.15 * ((1.0 - rock).max(0.01) / rock.max(0.01)).ln());
    if bare <= 0.0 { return dh; }
    let (hi, hj) = s.cell(HOME);
    let uv = s.uv(HOME);
    let side = |t: f32| if t < 0.5 { (-1i32, 0.5 * smooth(SEAM, 0.0, t)) } else { (1, 0.5 * smooth(1.0 - SEAM, 1.0, t)) };
    let ((di, wi), (dj, wj)) = (side(uv[0]), side(uv[1]));
    for (a, b, share) in [(0, 0, (1.0 - wi) * (1.0 - wj)), (di, 0, wi * (1.0 - wj)), (0, dj, (1.0 - wi) * wj), (di, dj, wi * wj)] {
        if share <= 0.0 { continue; }
        let (ci, cj) = (hi.wrapping_add_signed(a), hj.wrapping_add_signed(b));
        let key = hash(seed, s.face, HOME, ci, cj, STREAM + 80)[0];
        dh += bare * share * bricks(s, seed, s.from_cell(HOME, ci, cj), key, &w, amount, cell);
    }
    dh
}

/// [`raw_at`] for height pages outside the lidar.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE, HALF) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |t| raw(t, seed)), ..Relief::default() }
}

/// How much this belongs here: limestone, handing over to form-ledges between 27 and 37 degrees.
pub fn weight(s: &Site) -> f32 {
    if s.ground == Ground::Limestone { smooth(0.75, 0.50, s.slope()) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "in_crate")]
    use super::super::site::stats;
    #[cfg(not(feature = "in_crate"))]
    use super::site::stats;

    /// A 128 m window of 1 m lidar on bare dolomite pavement above Tony Grove Lake (UTM 12 N, middle).
    /// `c`: means of its 32 m blocks and one block around, less `z`, south row first. `oct`: RMS per
    /// octave from 2 to 4 m up, of the height less the quadratic B-spline over `c`. `slopes`: whole height. `rock`: share of
    /// bare rock judged by eye from the hillshade (estimate): 0.6 where outcrop leads, 0.35 where grass does.
    struct W { rock: f32, e: u32, n: u32, test: bool, z: f32, oct: [f32; 5], slopes: [f32; 6], c: [f32; 36] }
    const WINDOWS: [W; 6] = [
        W { rock: 0.6, e: 444969, n: 4638992, test: true, z: 2822.9, oct: [0.23, 0.419, 0.72, 1.213, 1.579], slopes: [7.7, 10.6, 16.0, 28.4, 40.8, 61.1],
            c: [-8.4, -8.4, -17.2, -17.6, -22.3, -32.2, 0.8, 0.1, -4.0, -10.7, -13.7, -24.8, 12.4, 7.7, 7.3, 0.1, -6.0, -17.3, 18.8, 14.5, 13.9, 11.1, 0.1, -6.1, 27.9, 21.0, 17.1, 12.3, 2.8, -8.6, 37.1, 17.8, 1.1, -1.5, -6.3, -18.8] },
        W { rock: 0.6, e: 444841, n: 4638800, test: true, z: 2798.6, oct: [0.236, 0.418, 0.72, 1.216, 1.667], slopes: [4.2, 6.5, 13.7, 27.3, 40.7, 60.4],
            c: [7.5, 6.1, 2.8, -6.4, -10.1, -18.4, 7.2, 1.9, -4.0, -12.1, -16.6, -18.0, 7.2, 0.5, -0.5, -7.7, -16.1, -17.8, 9.6, 3.9, 0.4, 0.9, -10.6, -15.2, 16.6, 11.5, 5.1, 5.7, 0.9, -8.2, 22.6, 18.9, 12.1, 8.7, 9.3, 2.2] },
        W { rock: 0.35, e: 444393, n: 4641365, test: true, z: 2796.7, oct: [0.135, 0.252, 0.439, 0.783, 1.112], slopes: [5.2, 8.5, 12.9, 20.4, 28.2, 41.9],
            c: [9.9, 10.6, 15.2, 12.3, 6.4, 0.0, 10.5, 8.0, 9.1, 4.9, 0.4, -4.6, 0.8, -1.6, 5.3, 5.2, 0.7, -3.7, 1.6, -3.2, -2.3, 3.5, -0.3, -6.0, 3.8, -3.6, -7.7, -7.6, -6.2, -10.4, 2.4, -4.4, -8.0, -10.0, -13.3, -17.5] },
        W { rock: 0.6, e: 444671, n: 4640324, test: false, z: 2873.6, oct: [0.275, 0.494, 0.806, 1.499, 1.81], slopes: [9.0, 13.8, 19.4, 25.8, 35.7, 71.1],
            c: [-4.9, -5.0, -8.1, -13.4, -19.0, -18.0, -0.4, 4.5, 0.1, -8.2, -11.5, -3.8, 6.7, 10.9, 6.3, -1.6, -3.4, 3.7, 13.9, 15.1, 13.6, 8.5, 6.1, 7.4, 20.2, 21.7, 20.0, 13.5, 0.1, -14.1, 24.8, 19.5, 2.6, -27.3, -38.4, -42.0] },
        W { rock: 0.6, e: 444799, n: 4640516, test: false, z: 2802.6, oct: [0.256, 0.462, 0.803, 1.405, 1.513], slopes: [4.6, 8.6, 14.1, 25.0, 37.6, 68.6],
            c: [15.0, 12.1, 14.2, 28.7, 48.0, 46.1, 3.8, 1.7, 1.3, 5.2, 12.7, 13.1, -0.2, -2.4, -2.5, -3.1, -4.8, -1.6, -3.0, -4.9, -3.4, -3.8, -7.1, -2.6, -1.8, -4.7, -5.5, -5.9, -7.5, -10.6, -5.5, -8.3, -22.7, -28.8, -30.5, -30.9] },
        W { rock: 0.35, e: 444841, n: 4639568, test: false, z: 2755.5, oct: [0.179, 0.316, 0.566, 0.85, 1.338], slopes: [7.4, 12.9, 21.8, 29.0, 35.0, 53.4],
            c: [24.8, 23.6, 26.1, 17.0, 7.4, -2.5, 21.8, 22.8, 20.3, 11.8, 4.7, -3.9, 11.5, 12.2, 10.7, 8.5, 10.2, 0.4, -0.3, -5.7, -6.3, -6.1, -4.0, -6.4, -7.2, -12.4, -16.0, -16.9, -18.6, -21.3, -4.7, -10.1, -16.6, -21.0, -25.1, -28.7] },
    ];

    /// Height and gradient (east, north) of the B-spline, `x`, `y` metres from the window's south-west corner.
    fn coarse(c: &[f32; 36], x: f64, y: f64) -> (f32, [f32; 2]) {
        let k = |v: f64| { let v = v / 32.0 + 1.0; let i = v.floor(); let t = (v - i) as f32;
            (i as usize, [0.5 * (1.0 - t) * (1.0 - t), 0.75 - (t - 0.5) * (t - 0.5), 0.5 * t * t], [t - 1.0, 1.0 - 2.0 * t, t]) };
        let ((i, u, du), (j, v, dv)) = (k(x), k(y));
        let (mut h, mut g) = (0.0, [0.0; 2]);
        for b in 0..3 { for a in 0..3 {
            let c = c[(j + b - 1) * 6 + i + a - 1];
            h += c * u[a] * v[b]; g[0] += c * du[a] * v[b] / 32.0; g[1] += c * u[a] * dv[b] / 32.0;
        } }
        (h, g)
    }
    /// The generator on `m` x `m` level-18 cells of the coarse surface `at`: relief alone, and coarse plus
    /// relief, 1 m, south row first. The mean of each cell is taken out as `zero_mean` does it.
    fn lay(at: &dyn Fn(f64, f64) -> Site, m: usize, seed: [u32; 4]) -> (Vec<f32>, Vec<f32>) {
        let f = |s: &Site| raw_at(s, seed, 1.0, HALF);
        let means: Vec<f32> = (0..m * m).map(|c| (0..64).map(|k| f(&at((c % m) as f64 * 32.0 + (k as f64 + 0.5) / 2.0, (c / m) as f64 * 32.0 + ((k * 27 % 64) as f64 + 0.5) / 2.0))).sum::<f32>() / 64.0).collect();
        let bump = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        let n = m * 32;
        (0..n * n).map(|c| { let (x, y) = (c % n, c / n); let s = at(x as f64 + 0.5, y as f64 + 0.5); let [u, v] = s.uv(COARSE);
            let r = f(&s) - means[y / 32 * m + x / 32] * bump(u) * bump(v); (r, s.elev + r) }).unzip()
    }
    fn window(w: &W, seed: [u32; 4]) -> (Vec<f32>, Vec<f32>) {
        lay(&|x, y| { let (h, g) = coarse(&w.c, x, y); Site { elev: h, rock: w.rock, ..Site::flat(x, y, g, Ground::Limestone) } }, 4, seed)
    }
    /// Mean over four seeds: octaves of the relief, slopes of the whole.
    fn numbers(w: &W) -> (Vec<f32>, [f32; 6]) {
        let (mut o, mut q) = (vec![0.0; 5], [0.0; 6]);
        for k in 0..4 {
            let (r, h) = window(w, [k, 7, 11, 13]);
            for (a, b) in o.iter_mut().zip(stats::octaves(&r, 128)) { *a += b / 4.0; }
            for (a, b) in q.iter_mut().zip(stats::slopes(&h, 128, 1.0)) { *a += b / 4.0; }
        }
        (o, q)
    }
    /// Accepted: octaves from 2 to 32 m within 30%, the median slope within 6 degrees and the steepest tenth
    /// within 8. The rocky windows of the lidar differ from each other by about as much. The octave above
    /// 32 m is not judged: most of it is the coarse surface's business.
    #[test]
    fn rough_as_the_lidar() {
        for w in &WINDOWS { let (o, q) = numbers(w);
            println!("{} E{} N{}\n  octaves {:.2?}\n   lidar  {:.2?}\n  slopes {:.0?}\n   lidar {:.0?}", if w.test { "test" } else { "fit" }, w.e, w.n, o, w.oct, q, w.slopes);
        }
        for w in WINDOWS.iter().filter(|w| w.test) { let (o, q) = numbers(w);
            for k in 0..4 { assert!((o[k] / w.oct[k] - 1.0).abs() < 0.30, "E{} octave {k}: {} against {}", w.e, o[k], w.oct[k]); }
            assert!((q[2] - w.slopes[2]).abs() < 6.0 && (q[4] - w.slopes[4]).abs() < 8.0, "E{}: slopes", w.e);
        }
    }
    /// `FK_OUT=dir`: heights of each window, south row first, to look at. Not a check.
    #[test]
    fn picture() {
        let Ok(dir) = std::env::var("FK_OUT") else { return };
        for w in &WINDOWS {
            let h = window(w, [w.e, w.n, 3, 5]).1;
            std::fs::write(format!("{dir}/g_{}_{}.f32", w.e, w.n), h.iter().flat_map(|v| (v + w.z).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }

    /// Closed pits at least 0.3 m deep and 12 m2 wide, found as in the lidar: fill from the edge inwards.
    /// Returns (width of the circle of equal area, depth over that width).
    fn pits(h: &[f32], n: usize) -> Vec<(f32, f32)> {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let z: Vec<i64> = h.iter().map(|v| (v * 1000.0) as i64).collect();
        let near = |c: usize| { let (x, y) = ((c % n) as i64, (c / n) as i64);
            (0..9).map(move |k| (x + k % 3 - 1, y + k / 3 - 1)).filter(move |&(a, b)| a >= 0 && b >= 0 && a < n as i64 && b < n as i64).map(move |(a, b)| b as usize * n + a as usize) };
        let mut full = vec![i64::MAX; n * n];
        let mut q = BinaryHeap::new();
        for c in 0..n * n { if c % n == 0 || c % n == n - 1 || c < n || c >= n * (n - 1) { full[c] = z[c]; q.push(Reverse((z[c], c))); } }
        while let Some(Reverse((l, c))) = q.pop() {
            for d in near(c) { if full[d] == i64::MAX { full[d] = l.max(z[d]); q.push(Reverse((full[d], d))); } }
        }
        let mut seen = vec![false; n * n];
        let mut out = vec![];
        for c in 0..n * n {
            if seen[c] || full[c] - z[c] <= 50 { continue; }
            let (mut todo, mut area, mut deep) = (vec![c], 0, 0);
            seen[c] = true;
            while let Some(c) = todo.pop() {
                area += 1; deep = deep.max(full[c] - z[c]);
                for d in near(c) { if !seen[d] && full[d] - z[d] > 50 { seen[d] = true; todo.push(d); } }
            }
            let wide = (area as f32 * 4.0 / std::f32::consts::PI).sqrt();
            if deep >= 300 && area >= 12 { out.push((wide, deep as f32 / 1000.0 / wide)); }
        }
        out
    }
    /// An even slope of `deg` with long low swells, `rock` bare, 1,024 m square.
    fn hill(deg: f32, rock: f32) -> impl Fn(f64, f64) -> Site {
        let t = deg.to_radians().tan();
        move |x, y| { let (a, b) = (x as f32 / 60.0, y as f32 / 75.0);
            let g = [t * 0.8 + 2.0 / 60.0 * a.cos(), t * 0.6 - 2.0 / 75.0 * b.sin()];
            Site { elev: t * (0.8 * x as f32 + 0.6 * y as f32) + 2.0 * a.sin() + 2.0 * b.cos(), rock, ..Site::flat(x, y, g, Ground::Limestone) } }
    }
    #[test]
    fn mean_edges_and_ground() {
        let seed = [0x5eed, 7, 11, 13];
        let at = |x: f64, y: f64, g| Site { rock: 0.6, ..Site::flat(x, y, [0.12, 0.08], g) };
        let mut most = 0.0f32;
        for c in 0..12 {
            let (x0, y0) = (f64::from(c) * 32.0, f64::from(c % 5) * 32.0);
            let (mut m, mut r) = (0.0, 0.0);
            for k in 0..1024 {
                let s = at(x0 + f64::from(k % 32) + 0.5, y0 + f64::from(k / 32) + 0.5, Ground::Limestone);
                let d = relief(&s, seed).dh;
                assert_eq!(d.to_bits(), relief(&s, seed).dh.to_bits());
                m += d / 1024.0; r += d * d / 1024.0; most = most.max(d.abs());
            }
            assert!(m.abs() < 0.1 * r.sqrt().max(0.05), "cell {c}: mean {m}, rms {}", r.sqrt()); // as landform-contract
            for y in 0..8 { let y = y0 + f64::from(y) * 4.0;
                let step = relief(&at(x0 - 0.002, y, Ground::Limestone), seed).dh - relief(&at(x0 + 0.002, y, Ground::Limestone), seed).dh;
                assert!(step.abs() < 0.03, "edge {c}: {step}"); }
        }
        assert!(most > 0.5 && most < 12.0, "{most}");
        let s = at(100.0, 50.0, Ground::Quartzite);
        assert!(raw(&s, seed) == 0.0 && weight(&s) == 0.0);
    }
    #[test]
    fn print_pits() {
        for (deg, rock, m) in [(5.0, 0.0, 32), (9.0, 0.35, 12), (14.0, 0.6, 12)] {
            let mut p: Vec<(f32, f32)> = (0..2).flat_map(|k| pits(&lay(&hill(deg, rock), m, [k, 7, 11, 13]).1, m * 32)).collect();
            let q = |p: &mut Vec<(f32, f32)>, f: fn(&(f32, f32)) -> f32| { p.sort_by(|a, b| f(a).total_cmp(&f(b))); [0.1, 0.5, 0.9].map(|t| p.get((p.len() as f32 * t) as usize).map_or(0.0, f)) };
            println!("{deg} deg, rock {rock}: {:.0} per km2, width {:.0?}, depth/width {:.2?}", p.len() as f32 / (2.0 * (m as f32 * 0.032).powi(2)), q(&mut p, |v| v.0), q(&mut p, |v| v.1));
        }
    }
}
