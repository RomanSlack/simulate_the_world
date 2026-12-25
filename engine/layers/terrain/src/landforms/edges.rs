//! Where rock, soil, grass and brush begin, on places of about 1 m (bind-edges; extends ADR 0172).
//!
//! No new rule for how much there is of anything: the caller brings the shares of the level-18 cells
//! (the rock share, and the soil table of ADR 0172 for the ground between the rocks), and [`split`]
//! only says where inside a cell each cover lies. A place's share of cover k is
//! `softmax((ln a_k + W_k . x + o_k + noise_k) * SHARP + c_k * inside)`:
//! - `x`: how the refined ground differs here from the ground around it ([`Local`]);
//! - `W`: measured on 1 m lidar and images (docs/research/landforms/edges.md);
//! - `a`: the coarse shares, blended between cells, so covers join across cell edges;
//! - `o`: keeps the mean over the 33 m around at `a` whatever the relief. It moves with the place: with
//!   one offset per cell alone the rims of the cells were twice as rocky as their middles;
//! - `c`: one number per cover and cell, solved so that the mean over the cell is the coarse share.
//!
//! The answer averages to the coarse shares exactly, so a mip of it is what the coarser level shows
//! (hard rule 4). It belongs where the heights are made (form-sum's pages), not in a pixel shader.
#![allow(dead_code)]
mod site;
use site::{hash, unit};

/// Rock, gravel and bare soil, bunchgrass, low shrub and forbs, brush: rock, then the order of `geology.ground`.
pub const COVERS: usize = 5;
pub type Shares = [f32; COVERS];
const STREAM: u32 = 49 * 256;

/// Places along a level-18 cell: level 23, about 1.1 m, the spacing the weights were measured at.
pub const SIDE: usize = 32;
/// Cells that [`split`] needs around the ones it answers for.
pub const RIM: usize = 2;
const LEVEL: u32 = 18;
const PLACE: u32 = 23;

/// How the refined ground differs at a place from the ground around it. All zero on even ground.
#[derive(Clone, Copy, Debug, Default)]
struct Local {
    /// Sine of the slope less its mean over the 33 m around.
    steep: f32,
    /// Height above the mean of about 3 m around, m.
    crest: f32,
    /// Height of those 3 m above the mean of about 10 m around, m.
    rib: f32,
}

impl Local {
    /// Only steeper and higher ground differs from its surroundings in the survey: hollows and treads
    /// hold what the cell holds, and the area draining through a place says nearly nothing inside a cell
    /// (wetness belongs in the coarse shares). Past the limits there was too little ground to measure.
    fn terms(&self) -> [f32; 3] {
        [(self.steep - 0.05).clamp(0.0, 0.30) / 0.10, (self.crest - 0.10).clamp(0.0, 0.60) / 0.30,
         (self.rib - 0.30).clamp(0.0, 1.70) / 0.80]
    }
}

/// [`Local`] of every place of a square of heights, `dx` metres apart, rows along j. A value reaches 25 m.
fn locals(h: &[f32], n: usize, dx: f32) -> Vec<Local> {
    let gauss = |v: &[f32], sigma: f32| {
        let r = (2.5 * sigma / dx).ceil() as i64;
        blur(v, n, &(-r..=r).map(|k| (-0.5 * (k as f32 * dx / sigma).powi(2)).exp()).collect::<Vec<_>>())
    };
    let (a, b, c) = (gauss(h, 1.0), gauss(h, 3.0), gauss(h, 10.0));
    let sine: Vec<f32> = (0..n * n).map(|q| {
        let (x, y) = (q % n, q / n);
        let d = |lo: usize, hi: usize, step: usize| (a[hi] - a[lo]) / ((hi - lo) / step).max(1) as f32 / dx;
        let g = d(q - usize::from(x > 0), q + usize::from(x < n - 1), 1).hypot(d(if y > 0 { q - n } else { q }, if y < n - 1 { q + n } else { q }, n));
        g / (1.0 + g * g).sqrt()
    }).collect();
    let mean = blur(&sine, n, &AROUND);
    (0..n * n).map(|k| Local { steep: sine[k] - mean[k], crest: a[k] - b[k], rib: b[k] - c[k] }).collect()
}

/// The 33 places around, all alike.
const AROUND: [f32; 33] = [1.0; 33];

/// Separable blur with the weights `w` (odd count); the edge value goes on past the edge.
fn blur(v: &[f32], n: usize, w: &[f32]) -> Vec<f32> {
    let (r, sum) = ((w.len() / 2) as i64, w.iter().sum::<f32>());
    let pass = |v: &[f32], along: bool| -> Vec<f32> {
        (0..n * n).map(|q| {
            let (x, y) = ((q % n) as i64, (q / n) as i64);
            let at = |k: i64| { let c = |t: i64| t.clamp(0, n as i64 - 1) as usize; if along { c(y) * n + c(x + k) } else { c(y + k) * n + c(x) } };
            w.iter().enumerate().map(|(k, w)| w * v[at(k as i64 - r)]).sum::<f32>() / sum
        }).collect()
    };
    pass(&pass(v, true), false)
}

/// Change of the log share per unit of [`Local::terms`]. Measured, see docs/research/landforms/edges.md.
const W: [[f32; 3]; COVERS] = [
    [0.90, 0.50, 0.30],
    [-1.35, -1.10, -0.25],
    [0.35, 0.35, 0.10],
    [0.10, 0.20, 0.05],
    [0.10, 0.10, -0.15],
];
/// What relief does not explain: the spread that turns the measured odds into places.
const NOISE_SD: f32 = 1.28;
/// How much crisper a border is than those odds.
const SHARP: f32 = 8.0;
/// Amplitude of an octave of the noise over that of the octave twice as long.
const FALL: f32 = 0.6;

/// Ragged borders: five octaves of value noise, cells of 18 m to 1.1 m, one for each cover.
fn noise(seed: [u32; 4], face: u8, i: u32, j: u32) -> Shares {
    let mut out = [0.0; COVERS];
    let (mut amp, mut power) = (1.0f32, 0.0);
    for level in 19..24u32 {
        let s = 32 - level;
        let f = |v: u32| { let t = (v & ((1 << s) - 1)) as f32 / (1u32 << s) as f32; t * t * (3.0 - 2.0 * t) };
        // Every octave has its own shift, or all lattices would share their lines with the cells' edges.
        let o = hash(seed, face, level, 0, 0, STREAM + 1);
        let (i, j) = (i.wrapping_add(o[0]), j.wrapping_add(o[1]));
        let (u, v) = (f(i), f(j));
        for (di, dj, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let h = hash(seed, face, level, (i >> s).wrapping_add(di), (j >> s).wrapping_add(dj), STREAM);
            for (k, o) in out.iter_mut().enumerate() { *o += amp * w * (unit(h[k % 4].rotate_left(k as u32 / 4 * 16)) - 0.5); }
        }
        power += amp * amp;
        amp *= FALL;
    }
    // One octave of this noise has a standard deviation of 0.214.
    out.map(|o| o * NOISE_SD / (0.214 * power.sqrt()))
}

fn softmax(e: Shares) -> Shares {
    let top = e.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let p = e.map(|v| (v - top).exp());
    let sum: f32 = p.iter().sum();
    p.map(|v| v / sum)
}

/// Shares of every place of `count` x `count` level-18 cells from cell `first`, rows along j. With
/// n = `count` + 2 [`RIM`]: `coarse` has the shares of n x n cells (each summing to 1) and `h` the refined
/// heights of their places, `dx` metres apart. The mean over the places of a cell is its coarse share.
pub fn split(seed: [u32; 4], face: u8, first: (u32, u32), count: usize, coarse: &[Shares], h: &[f32], dx: f32) -> Vec<Shares> {
    let cells = count + 2 * RIM;
    let n = cells * SIDE;
    assert!(coarse.len() == cells * cells && h.len() == n * n);
    // At a corner a cover weighs the geometric mean of the four cells: nothing where one of them has none.
    let corners: Vec<Shares> = (0..(cells + 1) * (cells + 1)).map(|q| {
        let at = |v: usize| v.min(cells - 1);
        let (x, y) = (q % (cells + 1), q / (cells + 1));
        let c = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| coarse[at((y + j).saturating_sub(1)) * cells + at((x + i).saturating_sub(1))]);
        let p: Shares = std::array::from_fn(|k| c.iter().map(|s| s[k]).product::<f32>().powf(0.25));
        let sum: f32 = p.iter().sum();
        if sum > 0.0 { p.map(|v| v / sum) } else { [0.0; COVERS] }
    }).collect();
    let mid = |v: usize| ((v % SIDE) as f32 + 0.5) / SIDE as f32;
    let a: Vec<Shares> = (0..n * n).map(|q| {
        let (x, y) = (q % n, q / n);
        let (u, v, c) = (mid(x), mid(y), y / SIDE * (cells + 1) + x / SIDE);
        let own = coarse[y / SIDE * cells + x / SIDE];
        let b = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
        let a: Shares = std::array::from_fn(|k| b.iter().zip([c, c + 1, c + cells + 1, c + cells + 2]).map(|(b, c)| b * corners[c][k]).sum());
        // cells that share no cover: the data itself has a step there
        let a = if a.iter().zip(&own).all(|(a, w)| *a <= 0.0 || *w <= 0.0) { own } else { a };
        let sum: f32 = a.iter().sum();
        a.map(|v| v / sum)
    }).collect();
    // Log odds with the relief, balanced so that the mean over the 33 m around stays that of `a`. Two
    // rounds: a place depends on 25 + 2 x 16 places around it, less than the rim.
    let mut e: Vec<Shares> = a.iter().zip(locals(h, n, dx)).map(|(a, l)| {
        let f = l.terms();
        std::array::from_fn(|k| if a[k] <= 0.0 { f32::NEG_INFINITY } else { a[k].ln() + (0..3).map(|m| W[k][m] * f[m]).sum::<f32>() })
    }).collect();
    for _ in 0..2 {
        let p: Vec<Shares> = e.iter().map(|e| softmax(*e)).collect();
        for k in 0..COVERS {
            let mean = |v: &[Shares]| blur(&v.iter().map(|v| v[k]).collect::<Vec<_>>(), n, &AROUND);
            for ((e, want), have) in e.iter_mut().zip(mean(&a)).zip(mean(&p)) { e[k] += (want.max(1e-9) / have.max(1e-9)).ln(); }
        }
    }
    let ramp = |t: f32| { let r = (t.min(1.0 - t) * 6.0).min(1.0); r * r * (3.0 - 2.0 * r) };
    let mut out = vec![[0.0; COVERS]; (count * SIDE).pow(2)];
    for cell in 0..count * count {
        let (ci, cj) = (cell % count, cell / count);
        let want = coarse[(cj + RIM) * cells + ci + RIM];
        // What each place wants before the correction, and how much of the correction it takes.
        let base: Vec<(Shares, f32)> = (0..SIDE * SIDE).map(|q| {
            let (px, py) = (q % SIDE, q / SIDE);
            let e = e[((cj + RIM) * SIDE + py) * n + (ci + RIM) * SIDE + px];
            let at = |c: u32, p: usize| c << (32 - LEVEL) | (p as u32) << (32 - PLACE) | 1 << (31 - PLACE);
            let z = noise(seed, face, at(first.0 + ci as u32, px), at(first.1 + cj as u32, py));
            (std::array::from_fn(|k| if want[k] <= 0.0 { f32::NEG_INFINITY } else { SHARP * (e[k].max(-14.0) + z[k]) }), ramp(mid(px)) * ramp(mid(py)))
        }).collect();
        let c = solve(&base, want, base.len() as f32);
        let mut p: Vec<Shares> = base.iter().map(|(e, r)| softmax(std::array::from_fn(|k| e[k] + c[k] * r))).collect();
        settle(&mut p, want);
        for (q, p) in p.into_iter().enumerate() { out[(cj * SIDE + q / SIDE) * count * SIDE + ci * SIDE + q % SIDE] = p; }
    }
    out
}

/// The offsets that give the means `want`: Newton on a convex function, with step halving.
fn solve(base: &[(Shares, f32)], want: Shares, count: f32) -> Shares {
    let cost = |c: &Shares| -> f64 {
        base.iter().map(|(e, r)| {
            let t: Shares = std::array::from_fn(|k| e[k] + c[k] * r);
            let top = t.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            f64::from((top + t.iter().map(|v| (v - top).exp()).sum::<f32>().ln()) / r)
        }).sum::<f64>() - (0..COVERS).map(|k| f64::from(c[k] * want[k] * count)).sum::<f64>()
    };
    let mut c = [0.0; COVERS];
    let mut now = cost(&c);
    for _ in 0..24 {
        let mut g = want.map(|w| w * count);
        let mut a = [[0.0f32; COVERS]; COVERS];
        for (e, r) in base {
            let p = softmax(std::array::from_fn(|k| e[k] + c[k] * r));
            for k in 0..COVERS {
                g[k] -= p[k];
                for m in 0..COVERS { a[k][m] += r * p[k] * (f32::from(k == m) - p[m]); }
            }
        }
        if g.iter().all(|v| v.abs() < 2e-4 * count) { break; }
        for k in 0..COVERS { a[k][k] += 1e-4 * count; }
        let step = linear(a, g);
        let mut t = 1.0;
        loop {
            let next: Shares = std::array::from_fn(|k| c[k] + t * step[k].clamp(-20.0, 20.0));
            let then = cost(&next);
            if then < now { (c, now) = (next, then); break; }
            t *= 0.5;
            if t < 1e-3 { return c; }
        }
    }
    c
}

/// Solves `a x = b` for a symmetric positive matrix.
fn linear(mut a: [[f32; COVERS]; COVERS], mut b: Shares) -> Shares {
    for k in 0..COVERS { for r in k + 1..COVERS {
        let f = a[r][k] / a[k][k];
        for m in k..COVERS { a[r][m] -= f * a[k][m]; }
        b[r] -= f * b[k];
    } }
    for k in (0..COVERS).rev() { b[k] = (b[k] - (k + 1..COVERS).map(|m| a[k][m] * b[m]).sum::<f32>()) / a[k][k]; }
    b
}

/// Moves the last rest so that the means are `want` to rounding: covers with too much shrink
/// everywhere by the same factor, and what that frees goes to the others.
fn settle(p: &mut [Shares], want: Shares) {
    let count = p.len() as f64;
    let mut have = [0f64; COVERS];
    for q in p.iter() { for k in 0..COVERS { have[k] += f64::from(q[k]) / count; } }
    let lack: [f64; COVERS] = std::array::from_fn(|k| (f64::from(want[k]) - have[k]).max(0.0));
    let total: f64 = lack.iter().sum();
    if total <= 0.0 { return; }
    for q in p {
        let keep: Shares = std::array::from_fn(|k| if have[k] > f64::from(want[k]) { q[k] * (f64::from(want[k]) / have[k]) as f32 } else { q[k] });
        let free = (1.0 - keep.iter().sum::<f32>()).max(0.0);
        *q = std::array::from_fn(|k| keep[k] + free * (lack[k] / total) as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [1, 2, 3, 4];

    /// `count` x `count` cells of places 1 m apart from one height function, and their relief.
    fn field(count: usize, share: impl Fn(i64, i64) -> Shares, height: impl Fn(f32, f32) -> f32) -> (Vec<Shares>, Vec<Local>) {
        let (cells, r) = (count + 2 * RIM, RIM as i64);
        let n = cells * SIDE;
        let h: Vec<f32> = (0..n * n).map(|q| height((q % n) as f32 - (RIM * SIDE) as f32, (q / n) as f32 - (RIM * SIDE) as f32)).collect();
        let coarse: Vec<Shares> = (0..cells * cells).map(|c| share((c % cells) as i64 - r, (c / cells) as i64 - r)).collect();
        let x = locals(&h, n, 1.0);
        let m = count * SIDE;
        (split(SEED, 4, (40_000, 50_000), count, &coarse, &h, 1.0), (0..m * m).map(|q| x[(q / m + RIM * SIDE) * n + q % m + RIM * SIDE]).collect())
    }
    /// Random shares, some of them zero, that sum to 1.
    fn any(i: i64, j: i64) -> Shares {
        let h = hash([9; 4], 0, 18, i as u32, j as u32, 7);
        let mut s: Shares = std::array::from_fn(|k| { let u = unit(h[k % 4].rotate_left(k as u32 * 7)); if u < 0.2 { 0.0 } else { u * u } });
        s[2] += 0.05;
        let t: f32 = s.iter().sum();
        s.map(|v| v / t)
    }
    /// 30 degrees with a bench and a riser every 9 m of height.
    fn ledges(x: f32, y: f32) -> f32 {
        let t = 0.577 * x + 0.8 * (y * 0.13).sin();
        t + 1.0 * (t * std::f32::consts::TAU / 6.0).sin()
    }

    #[test]
    fn a_cell_keeps_its_shares_exactly() {
        let t = std::time::Instant::now();
        let (p, _) = field(8, any, ledges);
        println!("{:.2} us per place", t.elapsed().as_secs_f64() * 1e6 / p.len() as f64);
        for c in 0..64 {
            let mut mean = [0f64; COVERS];
            for q in 0..SIDE * SIDE {
                let v = p[(c / 8 * SIDE + q / SIDE) * 8 * SIDE + c % 8 * SIDE + q % SIDE];
                assert!(v.iter().all(|v| (0.0..=1.0001).contains(v)) && (v.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{v:?}");
                for k in 0..COVERS { mean[k] += f64::from(v[k]) / 1024.0; }
            }
            let want = any((c % 8) as i64, (c / 8) as i64);
            for k in 0..COVERS { assert!((mean[k] - f64::from(want[k])).abs() < 2e-6, "cell {c} cover {k}: {} for {}", mean[k], want[k]); }
        }
    }

    /// A place has the same shares, bit for bit, whichever region it was made in.
    #[test]
    fn regions_agree() {
        let make = |i: usize, j: usize| {
            let n = 6 * SIDE;
            let h: Vec<f32> = (0..n * n).map(|q| ledges((q % n + i * SIDE) as f32, (q / n + j * SIDE) as f32)).collect();
            let coarse: Vec<Shares> = (0..36).map(|c| any((c % 6 + i) as i64, (c / 6 + j) as i64)).collect();
            split(SEED, 4, (7 + i as u32, 9 + j as u32), 2, &coarse, &h, 1.0)
        };
        let (a, b) = (make(0, 0), make(1, 1));
        for q in 0..SIDE * SIDE { assert_eq!(a[(q / SIDE + SIDE) * 2 * SIDE + q % SIDE + SIDE], b[q / SIDE * 2 * SIDE + q % SIDE]); }
    }

    /// Across a cell edge a share changes no more than between two places inside a cell, even
    /// where the coarse shares of the two cells differ.
    #[test]
    fn cells_join() {
        let grade = |i: i64, _: i64| { let r = 0.10 + 0.06 * i.rem_euclid(8) as f32; [r, 0.1, 0.5 - 0.5 * r, 0.1, 0.3 - 0.5 * r] };
        let (p, _) = field(8, grade, ledges);
        let n = 8 * SIDE;
        let (mut edge, mut inside) = ((0.0, 0), (0.0, 0));
        for q in 0..n * n {
            if q % n == n - 1 { continue; }
            let d: f32 = (0..COVERS).map(|k| (p[q + 1][k] - p[q][k]).powi(2)).sum();
            let t = if q % SIDE == SIDE - 1 { &mut edge } else { &mut inside };
            *t = (t.0 + d, t.1 + 1);
        }
        let (e, i) = ((edge.0 / edge.1 as f32).sqrt(), (inside.0 / inside.1 as f32).sqrt());
        println!("step across cell edges {e:.3}, inside cells {i:.3}");
        assert!(e < 1.15 * i, "edge {e}, inside {i}");
        // Cells with 20% and 70% rock side by side: the mean share must not jump at their edge.
        let two = |i: i64, _: i64| if i.rem_euclid(2) == 0 { [0.2, 0.0, 0.8, 0.0, 0.0] } else { [0.7, 0.0, 0.3, 0.0, 0.0] };
        let (p, _) = field(8, two, |x, _| 0.5 * x);
        let mut jump = (0.0, 0);
        for q in (0..n * n).filter(|q| q % n < n - 1 && q % SIDE == SIDE - 1) {
            let up = if q % n / SIDE % 2 == 0 { 1.0 } else { -1.0 };
            jump = (jump.0 + up * (p[q + 1][0] - p[q][0]), jump.1 + 1);
        }
        let jump = jump.0 / jump.1 as f32;
        println!("mean jump between cells of 20% and 70%: {jump:+.3}");
        assert!(jump.abs() < 0.08);
    }

    /// No quilt: on ledges with the same shares everywhere, the rim of the cells holds as much of every
    /// cover as their middle.
    #[test]
    fn rims_are_like_middles() {
        let s = [0.26, 0.04, 0.27, 0.15, 0.28];
        let (p, _) = field(16, |_, _| s, ledges);
        let n = 16 * SIDE;
        let mut t = [[0.0f64; COVERS + 1]; 2];
        for (q, p) in p.iter().enumerate() {
            let r = [q % n, q / n].map(|v| (v % SIDE).min(SIDE - 1 - v % SIDE)).into_iter().min().unwrap();
            let t = if r < 2 { &mut t[0] } else if r >= 6 { &mut t[1] } else { continue };
            for k in 0..COVERS { t[k] += f64::from(p[k]); }
            t[COVERS] += 1.0;
        }
        for k in 0..COVERS {
            let (rim, middle) = (t[0][k] / t[0][COVERS], t[1][k] / t[1][COVERS]);
            println!("cover {k}: rim {rim:.3}, middle {middle:.3}");
        }
        for k in 0..COVERS { assert!((t[0][k] / t[0][COVERS] - t[1][k] / t[1][COVERS]).abs() < 0.03); }
    }

    /// 80 to 20% width of the borders of a cover, m: logistic fit across a strip of 2 `strip` + 1 m, as
    /// scout-coverpattern measured real ones (docs/research/cover-pattern.md). Median and quartiles.
    fn border(f: &[f32], n: usize, strip: i32) -> [f32; 3] {
        let w: Vec<f32> = (-20..=20).map(|k| (-0.5 * (k as f32 / 8.0).powi(2)).exp()).collect();
        let g = blur(f, n, &w);
        let mut out = vec![];
        for q in (0..n * n).step_by(7) {
            let (x, y) = (q % n, q / n);
            if x < 46 || y < 46 || x >= n - 46 || y >= n - 46 || (g[q] - 0.5).abs() > 0.08 { continue; }
            let (gx, gy) = (g[q + 1] - g[q - 1], g[q + n] - g[q - n]);
            let l = gx.hypot(gy).max(1e-9);
            let (ux, uy) = (-gx / l, -gy / l); // from dense to thin
            let line: Vec<f32> = (-30..=30).map(|k| (-strip..=strip).map(|t| {
                let (k, t) = (k as f32, t as f32);
                f[(y as f32 + k * uy + t * ux).round() as usize * n + (x as f32 + k * ux - t * uy).round() as usize]
            }).sum::<f32>() / (2 * strip + 1) as f32).collect();
            if line[5..15].iter().sum::<f32>() < 8.0 || line[46..56].iter().sum::<f32>() > 2.0 { continue; }
            let mut best = (f32::MAX, 0.0);
            for s in [0.3f32, 0.5, 0.8, 1.2, 1.7, 2.4, 3.3, 4.5, 6.0, 8.0, 11.0] { for c in -10..=10 {
                let e = line.iter().enumerate().map(|(k, v)| (v - 0.05 - 0.9 / (1.0 + ((k as f32 - 30.0 - c as f32) / s).exp())).powi(2)).sum::<f32>();
                if e < best.0 { best = (e, 2.77 * s); }
            } }
            out.push(best.1);
        }
        assert!(out.len() > 30, "only {} borders", out.len());
        out.sort_by(f32::total_cmp);
        println!("{} borders", out.len());
        [0.25, 0.5, 0.75].map(|q| out[((out.len() - 1) as f32 * q) as usize])
    }

    /// Real borders of bare ground: 1.4 / 4.7 / 16.6 m across a 9 m strip on Olympus and 1.4 / 3.3 / 12.5 m
    /// at Red Butte, brush 1.4 / 4.7 / 12.5 m in both; along one line 0.8 m, the limit of the image.
    #[test]
    fn borders_are_as_sharp_as_real_ones() {
        let (p, _) = field(16, |_, _| [0.5, 0.0, 0.5, 0.0, 0.0], |x, _| 0.5 * x);
        let f: Vec<f32> = p.iter().map(|p| p[0]).collect();
        let bands: Vec<f32> = [1.0f32, 2.0, 4.0, 8.0, 16.0, 32.0].iter().map(|s| (*s, (2.5 * s) as i32)).map(|(s, r)| blur(&f, 16 * SIDE, &(-r..=r).map(|k| (-0.5 * (k as f32 / s).powi(2)).exp()).collect::<Vec<_>>()))
            .collect::<Vec<_>>().windows(2).map(|w| w[0].iter().zip(&w[1]).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / f.len() as f32).collect();
        println!("share of variance at 1, 2, 4, 8, 16 m {:.2?}", bands.iter().map(|b| b / bands.iter().sum::<f32>()).collect::<Vec<_>>());
        let (wide, line) = (border(&f, 16 * SIDE, 4), border(&f, 16 * SIDE, 0));
        println!("border across 9 m {wide:.1?}, along a line {line:.1?}");
        assert!((3.3..=4.8).contains(&wide[1]) && line[1] < 2.4);
    }

    /// Bare ground (rock and soil) moves to risers from treads. How much is checked on real ground below.
    #[test]
    fn rock_shows_on_risers() {
        let (p, x) = field(12, |_, _| [0.26, 0.04, 0.27, 0.15, 0.28], ledges);
        for (a, z) in [(-1.0, -0.1), (-0.1, 0.03), (0.03, 0.1), (0.1, 0.2), (0.2, 0.3), (0.3, 1.0)] {
            let mut t = (0.0, 0);
            for (p, x) in p.iter().zip(&x) { if x.steep >= a && x.steep < z { t = (t.0 + p[0] + p[1] - 0.30, t.1 + 1); } }
            let shift = t.0 / t.1.max(1) as f32;
            println!("steeper by {a} to {z}: {} places, bare {shift:+.3}", t.1);
            if z <= 0.1 { assert!(shift < -0.04); }
            if a == 0.2 { assert!(shift > 0.10); }
        }
    }

    /// The function on real ground it was not fitted on, against the image's classes there. Files from
    /// tools/cover_edges_real.py: `EDGES=path cargo test real_ground -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs lidar and image data"]
    fn real_ground() {
        let path = std::env::var("EDGES").unwrap();
        let read = |e: &str| std::fs::read(format!("{path}.{e}")).unwrap();
        let h: Vec<f32> = read("ground").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let y = read("cover");
        let n = 16 * SIDE;
        let shares = |i: i64, j: i64| -> Shares {
            let (i, j) = (i.clamp(0, 15) as usize, j.clamp(0, 15) as usize);
            let mut s = [0.0; COVERS];
            for q in 0..SIDE * SIDE { let c = y[(j * SIDE + q / SIDE) * n + i * SIDE + q % SIDE] as usize; if c < COVERS { s[c] += 1.0; } }
            let t: f32 = s.iter().sum();
            s.map(|v| v / t.max(1.0))
        };
        let r = RIM * SIDE;
        let (p, x) = field(16, shares, |x, y| h[((y + r as f32) as usize) * (n + 2 * r) + (x + r as f32) as usize]);
        let (mut hit, mut chance, mut all) = (0.0, 0.0, 0);
        for (name, of, cuts) in [("steeper", 0, [-1.0f32, -0.1, 0.03, 0.1, 0.2, 0.3, 1.0]), ("crest", 1, [-9.0, -0.5, -0.1, 0.1, 0.3, 0.6, 9.0])] {
            for c in cuts.windows(2) {
                let mut t = [0.0f64; 3];
                for q in 0..n * n {
                    let v = if of == 0 { x[q].steep } else { x[q].crest };
                    if v < c[0] || v >= c[1] || y[q] as usize >= COVERS { continue; }
                    let s = shares((q % n / SIDE) as i64, (q / n / SIDE) as i64);
                    let bare = f64::from(s[0] + s[1]);
                    t = [t[0] + f64::from(u8::from(y[q] < 2)) - bare, t[1] + f64::from(p[q][0] + p[q][1]) - bare, t[2] + 1.0];
                    if of == 0 { hit += p[q][y[q] as usize]; chance += s[y[q] as usize]; all += 1; }
                }
                // The images of two windows differ by up to 0.02 below 0.3 and by 0.18 above it; allow 0.05.
                if of == 0 && c[1] <= 0.3 { assert!((t[0] - t[1]).abs() / t[2] < 0.05); }
                println!("{name:8} {:5} to {:4}: {:6} places, bare: image {:+.3}, split {:+.3}", c[0], c[1], t[2], t[0] / t[2].max(1.0), t[1] / t[2].max(1.0));
            }
        }
        println!("right cover at the place {:.3}, by chance {:.3}", hit / all as f32, chance / all as f32);
        let bare = |v: Vec<f32>, name: &str| println!("{name}: bare border across 9 m {:.1?}, along a line {:.1?}", border(&v, n, 4), border(&v, n, 0));
        bare(y.iter().map(|c| f32::from(u8::from(*c < 2))).collect(), "image");
        bare(p.iter().map(|p| p[0] + p[1]).collect(), "split");
        std::fs::write(format!("{path}.split"), p.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
}
