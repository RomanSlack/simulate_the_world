//! Channel lines: where the nearest channel runs, from the drainage of the height pages (ADR 0351,
//! proposed). A prototype, not wired: `Site` needs a field for it first.
//!
//! Each level-19 cell drains to its steepest lower neighbour on the filled surface. Where more than
//! [`START`] gathers there is a channel, and each such cell is a point joined to the next one down,
//! so a line can only end at the rim of the grid. The points are then smoothed along the line, which
//! takes the 45 degree corners of the grid out. Lines are made once, on level 19: every finer level
//! reads the same line, so a channel keeps its place when the ground refines.
//!
//! Needs only `std`: `rustc --edition 2024 -O --test lines.rs`.

#[cfg(not(feature = "in_crate"))]
#[path = "fields.rs"]
mod fields;
#[cfg(not(feature = "in_crate"))]
use fields::{around, flood};
#[cfg(feature = "in_crate")]
use super::fields::{around, flood};

/// Contributing area from which a line is drawn, m2 (where form-washes begins).
pub const START: f32 = 3e4;
/// Rounds of 1-2-1 along the line: about 1.6 cells (27 m) either way.
const ROUNDS: usize = 5;
/// Lines further than this are not found, m.
pub const REACH: f32 = 30.0;

/// Lines on an n x n grid of cells of `len` metres.
pub struct Lines {
    n: usize,
    len: [f32; 2],
    /// Per cell: its point, in cells from the grid's corner; the cell downstream; area, m2 (0: no channel).
    at: Vec<[f32; 2]>,
    to: Vec<u32>,
    area: Vec<f32>,
}

/// The nearest line from a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// From the place to the line, along i and j, m.
    pub vector: [f32; 2],
    /// Unit vector down the line, along i and j.
    pub down: [f32; 2],
    /// Contributing area there, m2.
    pub area: f32,
}

impl Lines {
    pub fn new(h: &[f32], n: usize, len: [f32; 2]) -> Lines {
        let (z, order) = flood(h, n);
        let mut to: Vec<u32> = (0..n * n).map(|c| {
            let mut best = (0.0, c);
            for (k, l) in around(c, n, len) {
                let s = (z[c] - z[k]) as f32 / l;
                if s > best.0 {
                    best = (s, k);
                }
            }
            best.1 as u32
        }).collect();
        let mut area = vec![len[0] * len[1]; n * n];
        for &c in order.iter().rev() {
            if to[c] as usize != c {
                area[to[c] as usize] += area[c];
            }
        }
        for c in 0..n * n {
            if area[c] < START {
                (area[c], to[c]) = (0.0, c as u32);
            }
        }
        // the largest channel that runs into each cell
        let mut from: Vec<usize> = (0..n * n).collect();
        for c in 0..n * n {
            let t = to[c] as usize;
            if t != c && (from[t] == t || area[c] > area[from[t]]) {
                from[t] = c;
            }
        }
        let mut at: Vec<[f32; 2]> = (0..n * n).map(|c| [(c % n) as f32 + 0.5, (c / n) as f32 + 0.5]).collect();
        for _ in 0..ROUNDS {
            at = (0..n * n).map(|c| {
                let (a, b) = (from[c], to[c] as usize);
                if a == c || b == c { at[c] } else { [0, 1].map(|q| 0.25 * (at[a][q] + at[b][q]) + 0.5 * at[c][q]) }
            }).collect();
        }
        Lines { n, len, at, to, area }
    }

    /// The nearest line to a place, given in cells from the grid's corner, if one is within [`REACH`].
    pub fn near(&self, x: f64, y: f64) -> Option<Near> {
        let (ci, cj, n) = (x.floor() as i64, y.floor() as i64, self.n as i64);
        // a point has moved by up to about a cell and a half, a piece is up to two cells long
        let r = |l: f32| (REACH / l).ceil() as i64 + 3;
        let mut best: Option<(f32, Near)> = None;
        for b in (cj - r(self.len[1])).max(0)..=(cj + r(self.len[1])).min(n - 1) {
            for a in (ci - r(self.len[0])).max(0)..=(ci + r(self.len[0])).min(n - 1) {
                let c = (b * n + a) as usize;
                let t = self.to[c] as usize;
                if t == c {
                    continue;
                }
                let m = |p: [f32; 2]| [((f64::from(p[0]) - x) as f32) * self.len[0], ((f64::from(p[1]) - y) as f32) * self.len[1]];
                let (p, q) = (m(self.at[c]), m(self.at[t]));
                let d = [q[0] - p[0], q[1] - p[1]];
                let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
                let k = (-(p[0] * d[0] + p[1] * d[1]) / l2).clamp(0.0, 1.0);
                let v = [p[0] + k * d[0], p[1] + k * d[1]];
                let e = v[0].hypot(v[1]);
                if e < REACH && best.is_none_or(|b| e < b.0) {
                    // the trunk's area only counts from where the line joins it
                    best = Some((e, Near { vector: v, down: d.map(|v| v / l2.sqrt()), area: self.area[c] }));
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// The gradient without the knolls: 1-4-6-4-1 both ways over level-19 cells, which with the fit in
/// `fields.rs` is a mean over about 45 m. For patterns that run down a fan or a slope as a whole.
pub fn broad(g: &[[f32; 2]], n: usize) -> Vec<[f32; 2]> {
    const W: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let pass = |src: &[[f32; 2]], step: usize| -> Vec<[f32; 2]> {
        (0..n * n).map(|c| {
            let (k, base) = if step == 1 { (c % n, c - c % n) } else { (c / n, c % n) };
            [0, 1].map(|q| (0..5).map(|o| W[o] * src[base + (k + o).saturating_sub(2).min(n - 1) * step][q]).sum())
        }).collect()
    };
    pass(&pass(g, 1), n)
}

#[cfg(test)]
mod tests {
    use super::*;
    const LEN: [f32; 2] = [18.0, 15.0];

    /// Hills and valleys on a slope, from integer cells.
    fn hills(i0: usize, j0: usize, n: usize) -> Vec<f32> {
        (0..n * n).map(|k| {
            let (x, y) = ((i0 + k % n) as f32, (j0 + k / n) as f32);
            1500.0 + 1.1 * x + 0.4 * y + 60.0 * (x * 0.031 + 1.3 * (y * 0.021).sin()).sin() * (y * 0.043).cos() + 9.0 * (x * 0.19 + y * 0.11).sin()
        }).collect()
    }

    /// Both grids know the ground 256 cells and more around the border between them. A place on the
    /// border must see the same line from either side.
    #[test]
    fn lines_do_not_jump_at_a_border() {
        let (a, b) = (Lines::new(&hills(0, 0, 768), 768, LEN), Lines::new(&hills(256, 0, 768), 768, LEN));
        let (mut seen, mut worst) = (0, 0.0f32);
        for k in 0..4000 {
            let y = 256.0 + 256.0 * f64::from(k) / 4000.0;
            match (a.near(512.0, y), b.near(256.0, y)) {
                (None, None) => {}
                (Some(p), Some(q)) => {
                    seen += 1;
                    worst = worst.max((p.vector[0] - q.vector[0]).hypot(p.vector[1] - q.vector[1]));
                }
                (p, q) => panic!("row {y}: {p:?} {q:?}"),
            }
        }
        assert!(seen > 100 && worst < 0.01, "{seen} places see a line, worst {worst} m");
    }

    #[test]
    fn a_line_never_breaks_off() {
        let l = Lines::new(&hills(0, 0, 512), 512, LEN);
        let mut points = 0;
        for c in (0..512 * 512).filter(|&c| l.area[c] > 0.0) {
            points += 1;
            let t = l.to[c] as usize;
            let rim = c % 512 == 0 || c / 512 == 0 || c % 512 == 511 || c / 512 == 511;
            assert!(rim || (t != c && l.area[t] >= l.area[c]), "ends inside at {} {}", c % 512, c / 512);
        }
        assert!(points > 1000, "{points}");
    }

    #[test]
    fn the_line_lies_in_the_valley_and_the_distance_is_right() {
        // a straight valley at 30 degrees to the grid, floor along u = 0, flanks 700 m wide: short
        // enough that they carry no channel of their own
        let n = 256;
        let (s, c) = 30f32.to_radians().sin_cos();
        let u = |x: f32, y: f32| -s * (x - 128.0) * LEN[0] + c * (y - 128.0) * LEN[1];
        let h: Vec<f32> = (0..n * n).map(|k| {
            let (x, y) = ((k % n) as f32 + 0.5, (k / n) as f32 + 0.5);
            1000.0 + 0.3 * (700.0 - (700.0 - u(x, y).abs()).abs()) + 0.05 * (c * x * LEN[0] + s * y * LEN[1])
        }).collect();
        let l = Lines::new(&h, n, LEN);
        for k in 0..200 {
            let along = -600.0 + 6.0 * k as f32;
            for off in [0.0f32, 12.0, -20.0] {
                let (x, y) = (128.0 + (c * along - s * off) / LEN[0], 128.0 + (s * along + c * off) / LEN[1]);
                let near = l.near(f64::from(x), f64::from(y)).expect("a line within 30 m");
                let d = near.vector[0].hypot(near.vector[1]);
                assert!((d - off.abs()).abs() < 9.0, "{along} {off}: {d}");
                assert!(-(near.down[0] * c + near.down[1] * s) > 0.8, "runs {:?}", near.down);
            }
        }
    }

    #[test]
    fn the_broad_fall_ignores_a_knoll_and_keeps_a_plane() {
        let n = 32;
        let mut g = vec![[0.1f32, -0.05]; n * n];
        assert!(broad(&g, n).iter().all(|v| (v[0] - 0.1).abs() < 1e-6 && (v[1] + 0.05).abs() < 1e-6));
        g[16 * n + 15] = [0.4, 0.0];
        g[16 * n + 17] = [-0.2, 0.0];
        assert!((broad(&g, n)[16 * n + 15][0] - 0.1).abs() < 0.05);
    }
}
