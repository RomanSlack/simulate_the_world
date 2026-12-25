//! What a landform generator is told about a place, and what it answers (ADR 0350, proposed).
//!
//! A generator adds the relief the survey cannot hold: wavelengths from about 32 m down to 0.5 m.
//! It is a pure function of the integer address, the layer seed and the coarser level's fields.
//! Contract: relief is metres along the ellipsoid normal, its mean over every level-18 cell (about
//! 32 to 38 m) is zero (use [`zero_mean`]), and it is continuous across cell edges. What exists,
//! how many and which kind come from [`hash`] only, never from a float.
//!
//! Needs nothing but `std`, so a generator tests without cargo: `rustc --edition 2024 -O --test`.
#![allow(dead_code)]

/// The level whose cells keep their mean.
pub const COARSE: u32 = 18;
const SHIFT: u32 = 32 - COARSE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground { Quartzite, Granite, Limestone, Shale, Till, Colluvium, Alluvium, LakeBeds, Playa, Sand }

/// Fields come from the level-18 surface and its drainage, interpolated without steps.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub face: u8,
    /// Address at level 32 (about 2.3 mm).
    pub i: u32,
    pub j: u32,
    /// Metres (east, north) per level-18 cell along i and along j.
    pub metric: [[f32; 2]; 2],
    /// Height above sea level, m.
    pub elev: f32,
    /// Uphill gradient (east, north), rise over run.
    pub grad: [f32; 2],
    /// Curvature along and across the fall, 1/m, positive in hollows.
    pub curv: [f32; 2],
    /// Contributing area, m2.
    pub area: f32,
    /// Height above the nearest channel, m.
    pub above_channel: f32,
    /// Height of steep ground (over 40 degrees) above this place within 500 m, m: supply of debris.
    pub cliff_above: f32,
    pub ground: Ground,
    /// Share of bare rock, 0 to 1.
    pub rock: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Relief {
    /// Height added, m, zero mean over a level-18 cell.
    pub dh: f32,
    /// Loose debris lying here, m.
    pub loose: f32,
    /// Median stone size at the surface, m (0: the generator does not say).
    pub d50: f32,
}

impl Site {
    /// A test plane: `x`, `y` metres on a square metric, cells 32 m wide.
    pub fn flat(x: f64, y: f64, grad: [f32; 2], ground: Ground) -> Site {
        let q = |v: f64| ((v / 32.0 + 40_000.0) * f64::from(1u32 << SHIFT)) as u32;
        Site {
            face: 4, i: q(x), j: q(y), metric: [[32.0, 0.0], [0.0, 32.0]], elev: 1800.0, grad,
            curv: [0.0; 2], area: 1000.0, above_channel: 50.0, cliff_above: 0.0, ground, rock: 0.0,
        }
    }
    /// Cell of `level` that holds the place.
    pub fn cell(&self, level: u32) -> (u32, u32) { (self.i >> (32 - level), self.j >> (32 - level)) }
    /// Position inside that cell, 0 to 1.
    pub fn uv(&self, level: u32) -> [f32; 2] {
        let s = 32 - level;
        let f = |v: u32| (v & ((1u32 << s) - 1)) as f32 / (1u32 << s) as f32;
        [f(self.i), f(self.j)]
    }
    /// Metres (east, north) from the middle of any cell of `level`. Exact differences first, so it
    /// is precise anywhere on the planet.
    pub fn from_cell(&self, level: u32, ci: u32, cj: u32) -> [f32; 2] {
        let s = 32 - level;
        let half = 1i64 << (s - 1);
        let d = |v: u32, c: u32| (i64::from(v) - ((i64::from(c) << s) + half)) as f32 / (1u32 << SHIFT) as f32;
        let (a, b) = (d(self.i, ci), d(self.j, cj));
        [a * self.metric[0][0] + b * self.metric[1][0], a * self.metric[0][1] + b * self.metric[1][1]]
    }
    pub fn slope(&self) -> f32 { self.grad[0].hypot(self.grad[1]) }
    /// Unit vector down the fall, or zero on level ground.
    pub fn down(&self) -> [f32; 2] {
        let s = self.slope();
        if s < 1e-6 { [0.0; 2] } else { [-self.grad[0] / s, -self.grad[1] / s] }
    }
    /// Compass direction the ground faces, radians from north, clockwise.
    pub fn aspect(&self) -> f32 { let d = self.down(); d[0].atan2(d[1]) }
    /// The same place moved by whole level-32 steps; fields stay as they are.
    pub fn moved(&self, di: i32, dj: i32) -> Site {
        Site { i: self.i.wrapping_add_signed(di), j: self.j.wrapping_add_signed(dj), ..*self }
    }
}

/// pcg4d (Jarzynski and Olano 2020), the same as `procgen-core::seed::pcg4d`.
pub fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for r in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        if r == 0 { v = v.map(|x| x ^ (x >> 16)); }
    }
    v
}

/// Four random words for a cell. `stream` keeps a generator's draws apart; start yours at the
/// number in your brief times 256.
pub fn hash(seed: [u32; 4], face: u8, level: u32, ci: u32, cj: u32, stream: u32) -> [u32; 4] {
    let s = pcg4d([seed[0] ^ ci, seed[1] ^ cj, seed[2] ^ (u32::from(face) | level << 8), seed[3] ^ stream]);
    pcg4d(s)
}

pub fn unit(w: u32) -> f32 { (w >> 8) as f32 / (1u32 << 24) as f32 }

/// Takes the mean of `f` over the level-18 cell out of `f(s)`. The mean is taken on an 8 x 8 lattice
/// and removed with a bump that is zero, with zero slope, on the cell's edges, so neighbours join.
/// Keep raw means small: a mean of 1 m leaves a bump 3.5 m high.
pub fn zero_mean(s: &Site, f: impl Fn(&Site) -> f32) -> f32 {
    let base = Site { i: s.i >> SHIFT << SHIFT, j: s.j >> SHIFT << SHIFT, ..*s };
    let step = 1i32 << (SHIFT - 3);
    let mut m = 0.0;
    for b in 0..8 { for a in 0..8 { m += f(&base.moved(a * step + step / 2, b * step + step / 2)); } }
    let [u, v] = s.uv(COARSE);
    let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
    f(s) - m / 64.0 * k(u) * k(v)
}

/// The numbers a generator and the lidar are compared by. Same definitions as
/// `tools/landform_stats.py`. `h` is a square grid of side `n`, spacing `dx` metres.
pub mod stats {
    /// Slope in degrees at quantiles 0.1, 0.25, 0.5, 0.75, 0.9, 0.99 (central differences).
    pub fn slopes(h: &[f32], n: usize, dx: f32) -> [f32; 6] {
        let mut s = Vec::with_capacity(n * n);
        for y in 1..n - 1 { for x in 1..n - 1 {
            let gx = (h[y * n + x + 1] - h[y * n + x - 1]) / (2.0 * dx);
            let gy = (h[(y + 1) * n + x] - h[(y - 1) * n + x]) / (2.0 * dx);
            s.push(gx.hypot(gy).atan().to_degrees());
        } }
        s.sort_by(f32::total_cmp);
        [0.1, 0.25, 0.5, 0.75, 0.9, 0.99].map(|q| s[((s.len() - 1) as f64 * q) as usize])
    }
    /// RMS relief per octave, m: block means of side b minus block means of side 2b, for
    /// b = 1, 2, 4, ... cells while 2b divides n. Entry k holds wavelengths of about 2 to 4 b cells.
    pub fn octaves(h: &[f32], n: usize) -> Vec<f32> {
        let (mut a, mut m, mut out) = (h.to_vec(), n, vec![]);
        while m >= 2 && m % 2 == 0 {
            let k = m / 2;
            let b: Vec<f32> = (0..k * k).map(|c| { let (x, y) = (c % k * 2, c / k * 2);
                (a[y * m + x] + a[y * m + x + 1] + a[(y + 1) * m + x] + a[(y + 1) * m + x + 1]) / 4.0 }).collect();
            let e: f64 = (0..m * m).map(|c| f64::from(a[c] - b[c / m / 2 * k + c % m / 2]).powi(2)).sum();
            out.push((e / (m * m) as f64).sqrt() as f32);
            (a, m) = (b, k);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw(s: &Site) -> f32 {
        let (ci, cj) = s.cell(20);
        let mut h = 0.0;
        for b in 0..3 { for a in 0..3 {
            let (x, y) = (ci + a - 1, cj + b - 1);
            let d = s.from_cell(20, x, y);
            let r = 1.0 - (d[0] * d[0] + d[1] * d[1]) / 64.0;
            if r > 0.0 { h += r * r * unit(hash([1, 2, 3, 4], s.face, 20, x, y, 0)[0]); }
        } }
        h
    }
    #[test]
    fn mean_is_kept_and_edges_join() {
        for c in 0..50 {
            let at = |x: f64, y: f64| zero_mean(&Site::flat(f64::from(c) * 32.0 + x, y, [0.3, 0.0], Ground::Till), raw);
            let mut m = 0.0;
            for y in 0..32 { for x in 0..32 { m += at(f64::from(x) + 0.5, f64::from(y) + 0.5); } }
            assert!((m / 1024.0).abs() < 0.01, "cell {c}: mean {}", m / 1024.0);
            assert!((at(31.999, 9.0) - at(32.001, 9.0)).abs() < 0.01);
        }
    }
    #[test]
    fn numbers_of_known_surfaces() {
        let h: Vec<f32> = (0..64 * 64).map(|c| (c % 64) as f32).collect();
        assert!((stats::slopes(&h, 64, 1.0)[2] - 45.0).abs() < 1e-3);
        assert!((stats::octaves(&h, 64)[0] - 0.5).abs() < 1e-6);
    }
}
