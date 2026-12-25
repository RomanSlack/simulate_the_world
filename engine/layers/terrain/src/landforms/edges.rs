//! Where rock, soil, grass and brush begin, on places of about 1 m (bind-edges; extends ADR 0172).
//!
//! No new rule for how much there is of anything: the caller brings the shares of a coarse cell (the
//! rock share, times the soil table of ADR 0172 for the ground between the rocks), and [`split`] only
//! says where inside the cell each cover lies. A place's share of cover k is
//! `softmax((ln a_k + W_k . x + noise_k) * SHARP + c_k * inside)`:
//! - `x`: how the refined ground differs here from the ground around it ([`Local`]);
//! - `W`: measured on 1 m lidar and images (docs/research/landforms/edges.md);
//! - `a`: the coarse shares, blended between cells, so covers join across cell edges;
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

/// How the refined ground differs at a place from the ground around it. All zero on even ground.
#[derive(Clone, Copy, Debug, Default)]
pub struct Local {
    /// Sine of the slope less its mean over the 33 m around.
    pub steep: f32,
    /// Height above the mean of about 3 m around, m.
    pub crest: f32,
    /// Height of those 3 m above the mean of about 10 m around, m.
    pub rib: f32,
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

/// Places of margin that [`locals`] needs on every side.
pub const MARGIN: usize = 24;

/// [`Local`] for `side` x `side` places from the heights of a grid with [`MARGIN`] more on every side,
/// rows along j, spacing `dx` metres (about 1 m: the weights were measured there).
pub fn locals(h: &[f32], side: usize, dx: f32) -> Vec<Local> {
    let n = side + 2 * MARGIN;
    assert_eq!(h.len(), n * n);
    let gauss = |v: &[f32], sigma: f32| {
        let r = ((2.5 * sigma / dx).ceil() as usize).min(MARGIN) as i64;
        blur(v, n, &(-r..=r).map(|k| (-0.5 * (k as f32 * dx / sigma).powi(2)).exp()).collect::<Vec<_>>())
    };
    let (a, b, c) = (gauss(h, 1.0), gauss(h, 3.0), gauss(h, 10.0));
    let mut sine = vec![0.0; n * n];
    for q in 0..n * n {
        let (x, y) = (q % n, q / n);
        let d = |lo: usize, hi: usize, step: usize| (a[hi] - a[lo]) / ((hi - lo) / step) as f32 / dx;
        let g = d(q - usize::from(x > 0), q + usize::from(x < n - 1), 1).hypot(d(if y > 0 { q - n } else { q }, if y < n - 1 { q + n } else { q }, n));
        sine[q] = g / (1.0 + g * g).sqrt();
    }
    let mean = blur(&sine, n, &vec![1.0; 2 * ((16.0 / dx) as usize).min(MARGIN) + 1]);
    (0..side * side).map(|q| {
        let k = (q / side + MARGIN) * n + q % side + MARGIN;
        Local { steep: sine[k] - mean[k], crest: a[k] - b[k], rib: b[k] - c[k] }
    }).collect()
}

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

/// Shares of every place of one coarse cell, rows along j. `cell` is the cell's address on `level`,
/// `around` the shares of the 3 x 3 cells around it (its own in the middle, each summing to 1), and
/// `x` has 2^(place_level - level) squared places. The mean over the places is `around[4]`.
pub fn split(seed: [u32; 4], face: u8, level: u32, cell: (u32, u32), place_level: u32, around: &[Shares; 9], x: &[Local]) -> Vec<Shares> {
    let n = 1usize << (place_level - level);
    assert_eq!(x.len(), n * n);
    let want = around[4];
    // At a corner a cover weighs the geometric mean of the four cells: nothing where one of them has none.
    let corner = |a: usize| {
        let c = [a, a + 1, a + 3, a + 4].map(|k| around[k]);
        let p: Shares = std::array::from_fn(|k| c.iter().map(|s| s[k]).product::<f32>().powf(0.25));
        let sum: f32 = p.iter().sum();
        if sum > 0.0 { p.map(|v| v / sum) } else { [0.0; COVERS] }
    };
    let corners = [corner(0), corner(1), corner(3), corner(4)];
    let ramp = |t: f32| { let r = (t.min(1.0 - t) * 6.0).min(1.0); r * r * (3.0 - 2.0 * r) };
    let half = 1u32 << (31 - place_level);
    // What each place wants before the correction, and how much of the correction it takes.
    let base: Vec<(Shares, f32)> = x.iter().enumerate().map(|(q, l)| {
        let (px, py) = (q % n, q / n);
        let (u, v) = ((px as f32 + 0.5) / n as f32, (py as f32 + 0.5) / n as f32);
        let at = |c: u32, p: usize| (c << (32 - level)) | (p as u32) << (32 - place_level) | half;
        let z = noise(seed, face, at(cell.0, px), at(cell.1, py));
        let b = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
        let mut a: Shares = std::array::from_fn(|k| (0..4).map(|c| b[c] * corners[c][k]).sum());
        // cells that share no cover: the data itself has a step there
        if a.iter().zip(&want).all(|(a, w)| *a <= 0.0 || *w <= 0.0) { a = want; }
        let f = l.terms();
        let e = std::array::from_fn(|k| if want[k] <= 0.0 { f32::NEG_INFINITY } else {
            SHARP * (a[k].max(1e-6).ln() + (0..3).map(|m| W[k][m] * f[m]).sum::<f32>() + z[k])
        });
        (e, ramp(u) * ramp(v))
    }).collect();
    let shares = |c: &Shares| -> Vec<Shares> { base.iter().map(|(e, r)| softmax(std::array::from_fn(|k| e[k] + c[k] * r))).collect() };
    let c = solve(&base, want, (n * n) as f32);
    let mut out = shares(&c);
    settle(&mut out, want);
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
    const SIDE: usize = 32;

    /// `count` x `count` level-18 cells of 32 places (1 m), cut from one height function.
    fn field(count: usize, share: impl Fn(i64, i64) -> Shares, height: impl Fn(f32, f32) -> f32) -> (Vec<Shares>, Vec<Local>) {
        let n = count * SIDE;
        let m = n + 2 * MARGIN;
        let h: Vec<f32> = (0..m * m).map(|q| height((q % m) as f32 - MARGIN as f32, (q / m) as f32 - MARGIN as f32)).collect();
        let x = locals(&h, n, 1.0);
        let mut out = vec![[0.0; COVERS]; n * n];
        for c in 0..count * count {
            let (ci, cj) = (c % count, c / count);
            let around = std::array::from_fn(|k| share((ci + k % 3) as i64 - 1, (cj + k / 3) as i64 - 1));
            let at = |q: usize| (cj * SIDE + q / SIDE) * n + ci * SIDE + q % SIDE;
            let l: Vec<Local> = (0..SIDE * SIDE).map(|q| x[at(q)]).collect();
            let p = split(SEED, 4, 18, (40_000 + ci as u32, 50_000 + cj as u32), 23, &around, &l);
            for (q, p) in p.into_iter().enumerate() { out[at(q)] = p; }
        }
        (out, x)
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
        let m = n + 2 * MARGIN;
        let (p, x) = field(16, shares, |x, y| h[(y as usize + MARGIN) * m + (x + MARGIN as f32) as usize]);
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
