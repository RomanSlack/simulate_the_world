//! Point-pattern statistics of a stem map: pair correlation, nearest neighbour, count variance
//! by quadrat size, height likeness of neighbours, and tree tops of a canopy height raster.
//! For tests and tools only, never for a frame.
//!
//! Estimators: translation edge correction for the pair correlation (Illian, Penttinen, Stoyan
//! and Stoyan 2008, "Statistical Analysis and Modelling of Spatial Point Patterns", section
//! 4.3), a box kernel (the distance bins themselves), a border strip for nearest neighbours.

/// A stem: position (m) in a window `[0, w) x [0, h)`, and height (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

/// Uniform buckets for neighbour queries.
pub struct Grid<'a> {
    pub pts: &'a [Pt],
    cell: f32,
    nx: usize,
    ny: usize,
    start: Vec<u32>,
    order: Vec<u32>,
}

impl<'a> Grid<'a> {
    pub fn new(pts: &'a [Pt], w: f32, h: f32, cell: f32) -> Self {
        let (nx, ny) = ((w / cell).ceil().max(1.0) as usize, (h / cell).ceil().max(1.0) as usize);
        let at = |p: &Pt| ((p.y / cell) as usize).min(ny - 1) * nx + ((p.x / cell) as usize).min(nx - 1);
        let mut start = vec![0u32; nx * ny + 1];
        for p in pts {
            start[at(p) + 1] += 1;
        }
        for k in 0..nx * ny {
            start[k + 1] += start[k];
        }
        let mut next = start.clone();
        let mut order = vec![0u32; pts.len()];
        for (k, p) in pts.iter().enumerate() {
            let c = &mut next[at(p)];
            order[*c as usize] = k as u32;
            *c += 1;
        }
        Grid { pts, cell, nx, ny, start, order }
    }

    /// Calls `f(index, distance)` for the points within `r` of (x, y).
    pub fn near(&self, x: f32, y: f32, r: f32, mut f: impl FnMut(usize, f32)) {
        let lo = |v: f32| ((v - r) / self.cell).floor().max(0.0) as usize;
        let hi = |v: f32, n: usize| (((v + r) / self.cell).floor().max(0.0) as usize).min(n - 1);
        for cy in lo(y)..=hi(y, self.ny) {
            for cx in lo(x)..=hi(x, self.nx) {
                let c = cy * self.nx + cx;
                for &k in &self.order[self.start[c] as usize..self.start[c + 1] as usize] {
                    let q = &self.pts[k as usize];
                    let d = ((q.x - x).powi(2) + (q.y - y).powi(2)).sqrt();
                    if d <= r {
                        f(k as usize, d);
                    }
                }
            }
        }
    }
}

/// Pair correlation of `b` around `a` in the distance bins between consecutive `edges`: 1 for
/// independent points, below 1 where they keep apart, above 1 where they gather. Pass the same
/// slice twice for one pattern (a point is not its own neighbour).
pub fn pair_correlation(a: &[Pt], b: &[Pt], w: f32, h: f32, edges: &[f32]) -> Vec<f64> {
    let same = std::ptr::eq(a, b);
    let g = Grid::new(b, w, h, edges[edges.len() - 1].max(1.0) / 2.0);
    let mut sum = vec![0.0f64; edges.len() - 1];
    for (k, p) in a.iter().enumerate() {
        g.near(p.x, p.y, edges[edges.len() - 1], |q, d| {
            if same && q == k {
                return;
            }
            if let Some(bin) = edges.windows(2).position(|e| d >= e[0] && d < e[1]) {
                let o = &b[q];
                sum[bin] += 1.0 / ((w - (o.x - p.x).abs()) as f64 * (h - (o.y - p.y).abs()) as f64);
            }
        });
    }
    let area = w as f64 * h as f64;
    let (la, lb) = (a.len() as f64 / area, b.len() as f64 / area);
    sum.iter()
        .zip(edges.windows(2))
        .map(|(s, e)| s / (la * lb * std::f64::consts::PI * (e[1] * e[1] - e[0] * e[0]) as f64))
        .collect()
}

/// Correlation of the heights of pairs in each distance bin (0: unrelated, 1: equal).
pub fn height_correlation(p: &[Pt], w: f32, h: f32, edges: &[f32]) -> Vec<f64> {
    let g = Grid::new(p, w, h, edges[edges.len() - 1].max(1.0) / 2.0);
    let n = p.len() as f64;
    let mean = p.iter().map(|q| q.h as f64).sum::<f64>() / n;
    let var = p.iter().map(|q| (q.h as f64 - mean).powi(2)).sum::<f64>() / n;
    let mut acc = vec![(0.0f64, 0u64); edges.len() - 1];
    for (k, q) in p.iter().enumerate() {
        g.near(q.x, q.y, edges[edges.len() - 1], |o, d| {
            if o != k && let Some(bin) = edges.windows(2).position(|e| d >= e[0] && d < e[1]) {
                acc[bin].0 += (q.h as f64 - mean) * (p[o].h as f64 - mean);
                acc[bin].1 += 1;
            }
        });
    }
    acc.iter().map(|&(s, c)| s / (c.max(1) as f64 * var)).collect()
}

/// Clark and Evans (1954) ratio: mean nearest-neighbour distance over that of independent points
/// of the same mean density, from points at least `border` inside the window. 1 is independent,
/// less is gathered, more is spaced.
pub fn clark_evans(p: &[Pt], w: f32, h: f32, border: f32) -> f64 {
    let g = Grid::new(p, w, h, border / 2.0);
    let (mut s, mut n) = (0.0f64, 0u64);
    for (k, q) in p.iter().enumerate() {
        if q.x < border || q.y < border || q.x > w - border || q.y > h - border {
            continue;
        }
        let mut best = border;
        g.near(q.x, q.y, border, |o, d| {
            if o != k {
                best = best.min(d);
            }
        });
        s += best as f64;
        n += 1;
    }
    let lambda = p.len() as f64 / (w as f64 * h as f64);
    s / n.max(1) as f64 * 2.0 * lambda.sqrt()
}

/// Variance over mean of the counts in square quadrats of side `q` (1 for independent points).
pub fn count_dispersion(p: &[Pt], w: f32, h: f32, q: f32) -> f64 {
    let (nx, ny) = ((w / q) as usize, (h / q) as usize);
    let mut c = vec![0u32; nx * ny];
    for t in p {
        let (x, y) = ((t.x / q) as usize, (t.y / q) as usize);
        if x < nx && y < ny {
            c[y * nx + x] += 1;
        }
    }
    let n = c.len() as f64;
    let mean = c.iter().map(|&v| v as f64).sum::<f64>() / n;
    c.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / (n - 1.0) / mean
}

/// Variance over mean of the stem counts of the four subplots (7.32 m radius, 36.6 m apart) of the
/// national forest inventory's plot, pooled over plots with at least 8 stems laid over the map
/// (Bechtold and Patterson 2005 give the plot design). Independent stems at one density give 1.
pub fn plot_dispersion(p: &[Pt], w: f32, h: f32) -> f64 {
    const R: f32 = 7.32;
    let g = Grid::new(p, w, h, R);
    let (mut var, mut mean) = (0.0f64, 0.0f64);
    let mut y = 45.0;
    while y < h - 45.0 {
        let mut x = 45.0;
        while x < w - 45.0 {
            let c = [(0.0, 0.0), (0.0, 36.58), (31.68, -18.29), (-31.68, -18.29)].map(|(dx, dy)| {
                let mut k = 0u32;
                g.near(x + dx, y + dy, R, |_, _| k += 1);
                k as f64
            });
            let m = c.iter().sum::<f64>() / 4.0;
            if m >= 2.0 {
                mean += m;
                var += c.iter().map(|v| (v - m).powi(2)).sum::<f64>() / 3.0;
            }
            x += 25.0;
        }
        y += 25.0;
    }
    var / mean
}

/// Share of the stems with 0, 1 to 3, 4 to 8 and 9 or more other stems in their clump, where a
/// clump is linked by gaps of at most `gap` m (6 m: Larson and Churchill 2012).
pub fn clump_shares(p: &[Pt], w: f32, h: f32, gap: f32) -> [f64; 4] {
    let g = Grid::new(p, w, h, gap);
    let mut seen = vec![false; p.len()];
    let mut out = [0.0f64; 4];
    for k in 0..p.len() {
        if seen[k] {
            continue;
        }
        seen[k] = true;
        let (mut stack, mut size) = (vec![k], 0usize);
        while let Some(q) = stack.pop() {
            size += 1;
            g.near(p[q].x, p[q].y, gap, |o, _| {
                if !seen[o] {
                    seen[o] = true;
                    stack.push(o);
                }
            });
        }
        out[match size {
            1 => 0,
            2..=4 => 1,
            5..=9 => 2,
            _ => 3,
        }] += size as f64 / p.len() as f64;
    }
    out
}

/// Heights at the given shares of the sorted stems.
pub fn height_quantiles(p: &[Pt], q: &[f64]) -> Vec<f32> {
    let mut h: Vec<f32> = p.iter().map(|t| t.h).collect();
    h.sort_by(f32::total_cmp);
    q.iter().map(|&v| h.get(((h.len() - 1) as f64 * v).round() as usize).copied().unwrap_or(0.0)).collect()
}

/// Canopy height raster (1 m cells, row major) of a stem map: narrow conifer crowns.
pub fn canopy(p: &[Pt], w: usize, h: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; w * h];
    for t in p {
        let r = crown_radius(t.h);
        for y in (t.y - r).floor().max(0.0) as usize..=((t.y + r) as usize).min(h - 1) {
            for x in (t.x - r).floor().max(0.0) as usize..=((t.x + r) as usize).min(w - 1) {
                let d = ((x as f32 + 0.5 - t.x).powi(2) + (y as f32 + 0.5 - t.y).powi(2)).sqrt() / r;
                if d < 1.0 {
                    let v = t.h * (1.0 - 0.75 * d.powf(1.3));
                    c[y * w + x] = c[y * w + x].max(v);
                }
            }
        }
    }
    c
}

/// Crown radius (m) of a conifer of height `h` here.
pub fn crown_radius(h: f32) -> f32 {
    0.8 + 0.12 * h
}

/// Tree tops of a 1 m canopy height raster: cells of at least `min_h` that are the highest within
/// a window that widens with height (Popescu and Wynne 2004), placed at the cell centre. It
/// misses trees under larger crowns, so compare maps only after the same raster and search.
pub fn tree_tops(c: &[f32], w: usize, h: usize, min_h: f32) -> Vec<Pt> {
    // 3 x 3 smoothing (1 2 1): single lidar returns are rough
    let at = |x: i64, y: i64| c[y.clamp(0, h as i64 - 1) as usize * w + x.clamp(0, w as i64 - 1) as usize];
    let mut s = vec![0.0f32; w * h];
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let mut v = 0.0;
            for (dy, wy) in [(-1, 1.0), (0, 2.0), (1, 1.0)] {
                for (dx, wx) in [(-1, 1.0), (0, 2.0), (1, 1.0)] {
                    v += wx * wy * at(x + dx, y + dy);
                }
            }
            s[y as usize * w + x as usize] = v / 16.0;
        }
    }
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let v = s[y * w + x];
            let top = c[y * w + x].max(v);
            if top < min_h {
                continue;
            }
            let r = 1.0 + 0.055 * top;
            let k = r.ceil() as i64;
            let best = (-k..=k).all(|dy| {
                (-k..=k).all(|dx| {
                    let (a, b) = (x as i64 + dx, y as i64 + dy);
                    if (dx == 0 && dy == 0) || ((dx * dx + dy * dy) as f32) > r * r || a < 0 || b < 0 || a >= w as i64 || b >= h as i64 {
                        return true;
                    }
                    let o = s[b as usize * w + a as usize];
                    o < v || (o == v && (b, a) > (y as i64, x as i64))
                })
            });
            if best {
                out.push(Pt { x: x as f32 + 0.5, y: y as f32 + 0.5, h: top });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_procgen_core::{pcg4d, rand01};

    fn random(n: u32, side: f32) -> Vec<Pt> {
        (0..n)
            .map(|k| {
                let r = pcg4d([k, 7, 11, 13]);
                Pt { x: rand01(r[0]) * side, y: rand01(r[1]) * side, h: 5.0 + 10.0 * rand01(r[2]) }
            })
            .collect()
    }

    #[test]
    fn independent_points_read_as_independent() {
        let p = random(20_000, 1000.0);
        for g in pair_correlation(&p, &p, 1000.0, 1000.0, &[1.0, 3.0, 6.0, 12.0, 25.0]) {
            assert!((g - 1.0).abs() < 0.05, "g {g}");
        }
        assert!((clark_evans(&p, 1000.0, 1000.0, 30.0) - 1.0).abs() < 0.03);
        assert!((count_dispersion(&p, 1000.0, 1000.0, 20.0) - 1.0).abs() < 0.1);
        assert!(height_correlation(&p, 1000.0, 1000.0, &[1.0, 6.0])[0].abs() < 0.03);
    }

    #[test]
    fn a_lattice_reads_as_spaced() {
        let p: Vec<Pt> = (0..2500).map(|k| Pt { x: (k % 50) as f32 * 10.0 + 5.0, y: (k / 50) as f32 * 10.0 + 5.0, h: 10.0 }).collect();
        assert!(clark_evans(&p, 500.0, 500.0, 25.0) > 1.95);
        assert_eq!(pair_correlation(&p, &p, 500.0, 500.0, &[1.0, 9.0])[0], 0.0);
        assert!(count_dispersion(&p, 500.0, 500.0, 50.0) < 0.01);
    }

    #[test]
    fn tops_of_a_drawn_canopy_are_its_trees() {
        let p: Vec<Pt> = (0..400).map(|k| Pt { x: (k % 20) as f32 * 9.0 + 5.3, y: (k / 20) as f32 * 9.0 + 4.6, h: 8.0 + (k % 7) as f32 }).collect();
        let t = tree_tops(&canopy(&p, 180, 180), 180, 180, 4.0);
        assert_eq!(t.len(), 400);
        assert!(t.iter().zip(&p).all(|(a, b)| (a.x - b.x).abs() < 1.5 && (a.h - b.h).abs() < 2.5));
    }
}
