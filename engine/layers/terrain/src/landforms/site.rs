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
    /// Mixed second derivative, along x across the fall, 1/m ("across" is (-down.y, down.x)). With
    /// `curv` it is the whole second-order surface: the direction of a crest or channel follows from it.
    pub twist: f32,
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
            curv: [0.0; 2], twist: 0.0, area: 1000.0, above_channel: 50.0, cliff_above: 0.0, ground, rock: 0.0,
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
    /// The 3 x 3 cells of `level` (31 or coarser) around the place. Never write `ci + a - 1` yourself: at
    /// a cube-face edge it panics in a debug build. A cell past the edge gets the wrapped address, which
    /// [`from_cell`](Self::from_cell) and [`hash`] accept.
    pub fn around(&self, level: u32) -> [(u32, u32); 9] {
        let (ci, cj) = self.cell(level);
        std::array::from_fn(|k| (ci.wrapping_add(k as u32 % 3).wrapping_sub(1), cj.wrapping_add(k as u32 / 3).wrapping_sub(1)))
    }
    /// Metres (east, north) from the middle of any cell of `level` (31 or coarser). Exact wrapping
    /// differences first, so it is precise anywhere on the planet and right for cells past a face edge.
    pub fn from_cell(&self, level: u32, ci: u32, cj: u32) -> [f32; 2] {
        let s = 32 - level;
        let d = |v: u32, c: u32| v.wrapping_sub(c << s).wrapping_sub(1 << (s - 1)) as i32 as f32 / (1u32 << SHIFT) as f32;
        let (a, b) = (d(self.i, ci), d(self.j, cj));
        [a * self.metric[0][0] + b * self.metric[1][0], a * self.metric[0][1] + b * self.metric[1][1]]
    }
    /// Narrowest width of a cell of `level`, m. Real cells are neither square nor right-angled, so a stamp
    /// sized by one edge is cut off by the 3 x 3 rule: jitter + reach may be at most 1.5 widths.
    pub fn width(&self, level: u32) -> f32 {
        let [a, b] = self.metric;
        (a[0] * b[1] - a[1] * b[0]).abs() / a[0].hypot(a[1]).max(b[0].hypot(b[1])) * (COARSE as f32 - level as f32).exp2()
    }
    pub fn slope(&self) -> f32 { self.grad[0].hypot(self.grad[1]) }
    /// Unit vector down the fall, or zero on level ground.
    pub fn down(&self) -> [f32; 2] {
        let s = self.slope();
        if s < 1e-6 { [0.0; 2] } else { [-self.grad[0] / s, -self.grad[1] / s] }
    }
    /// Compass direction the ground faces, radians from north, clockwise.
    pub fn aspect(&self) -> f32 { let d = self.down(); d[0].atan2(d[1]) }
    /// The place moved by whole level-32 steps. Height, gradient and height above the channel follow the
    /// slope and curvature; the other fields stay.
    pub fn moved(&self, di: i32, dj: i32) -> Site {
        let (a, b) = (di as f32 / (1u32 << SHIFT) as f32, dj as f32 / (1u32 << SHIFT) as f32);
        let x = a * self.metric[0][0] + b * self.metric[1][0];
        let y = a * self.metric[0][1] + b * self.metric[1][1];
        let d = self.down();
        let (u, v) = (x * d[0] + y * d[1], y * d[0] - x * d[1]);
        let (gu, gv) = (self.curv[0] * u + self.twist * v, self.curv[1] * v + self.twist * u);
        let rise = self.grad[0] * x + self.grad[1] * y + 0.5 * (gu * u + gv * v);
        Site {
            i: self.i.wrapping_add_signed(di), j: self.j.wrapping_add_signed(dj),
            elev: self.elev + rise, above_channel: (self.above_channel + rise).max(0.0),
            grad: [self.grad[0] + gu * d[0] - gv * d[1], self.grad[1] + gu * d[1] + gv * d[0]], ..*self
        }
    }
    /// 1 inside a cube face, falling to 0 with zero slope across the last level-18 cell before its edge.
    /// The two faces have different cells and metrics there, so relief cannot join: it fades out.
    pub fn face_fade(&self) -> f32 {
        let f = |v: u32| {
            let t = (v.min(!v) as f32 / (1u32 << SHIFT) as f32).min(1.0);
            t * t * (3.0 - 2.0 * t)
        };
        f(self.i) * f(self.j)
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
    let s = pcg4d([seed[0] ^ ci, seed[1] ^ cj, seed[2] ^ (u32::from(face) | (level << 8)), seed[3] ^ stream]);
    pcg4d(s)
}

pub fn unit(w: u32) -> f32 { (w >> 8) as f32 / (1u32 << 24) as f32 }

/// Takes the mean of `f` over the level-18 cell out of `f(s)`. The mean is taken at 64 points (a
/// rank-1 lattice: on an 8 x 8 grid every point is the middle of a level-21 cell, and features centred
/// in cells were counted at their peaks) and removed with a bump that is zero, with zero
/// slope, on the cell's edges, so neighbours join. Relief fades out at cube-face edges.
/// Keep raw means small: a mean of 1 m leaves a bump 3.5 m high.
pub fn zero_mean(s: &Site, f: impl Fn(&Site) -> f32) -> f32 {
    let g = |p: &Site| f(p) * p.face_fade();
    let low = (1u32 << SHIFT) - 1;
    let to = |v: u32, t: u32| t as i32 - (v & low) as i32;
    let mut m = 0.0;
    for k in 0..64u32 {
        let (a, b) = ((k << 8) | ((k * 27 & 63) << 2) | 2, ((k * 19 & 63) << 8) | ((k * 45 & 63) << 2) | 2);
        m += g(&s.moved(to(s.i, a), to(s.j, b)));
    }
    let [u, v] = s.uv(COARSE);
    let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
    g(s) - m / 64.0 * k(u) * k(v)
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
        let mut h = 0.0;
        for (x, y) in s.around(20) {
            let d = s.from_cell(20, x, y);
            let r = 1.0 - (d[0] * d[0] + d[1] * d[1]) / 64.0;
            if r > 0.0 { h += r * r * unit(hash([1, 2, 3, 4], s.face, 20, x, y, 0)[0]); }
        }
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
    fn mean_is_kept_where_height_decides() {
        // One bench on a 20 degree slope; and bumps in the middle of level-21 cells (4 m).
        let bench = |s: &Site| 2.0 * (-((s.elev - 1800.0) / 6.0).powi(2)).exp();
        let bump = |s: &Site| { let (i, j) = s.cell(21); let d = s.from_cell(21, i, j);
            0.3 * (1.0 - (d[0] * d[0] + d[1] * d[1]) / 4.0).max(0.0) };
        for f in [&bench as &dyn Fn(&Site) -> f32, &bump] { for c in 0..8 {
            let mut m = 0.0;
            for k in 0..4096 {
                let (x, y) = ((k % 64) as f32 * 0.5 + 0.25, (k / 64) as f32 * 0.5 + 0.25);
                let mut s = Site::flat(x.into(), y.into(), [0.36, 0.0], Ground::Till);
                s.elev = 1784.0 + 2.0 * c as f32 + 0.36 * x;
                m += zero_mean(&s, f) / 4096.0;
            }
            assert!(m.abs() < 0.02, "{c}: mean {m}");
        } }
    }
    #[test]
    fn cube_face_edges_are_quiet() {
        for (i, j) in [(0, 9 << 20), (u32::MAX, 9 << 20), (9 << 20, 0), (9 << 20, u32::MAX), (0, 0), (u32::MAX, 0)] {
            let s = Site { i, j, ..Site::flat(0.0, 0.0, [0.3, 0.0], Ground::Till) };
            assert!(zero_mean(&s, raw).abs() < 1e-3);
            let (ci, cj) = s.cell(20);
            let d = s.from_cell(20, ci.wrapping_sub(1), cj.wrapping_add(1));
            let e = s.from_cell(20, ci, cj);
            assert_eq!([d[0], d[1]], [e[0] + 8.0, e[1] - 8.0]);
        }
    }
    #[test]
    fn same_hash_as_procgen_core() {
        assert_eq!(pcg4d([1, 2, 3, 4]), [908250390, 4044648920, 3775961919, 45698095]);
    }
    #[test]
    fn numbers_of_known_surfaces() {
        let h: Vec<f32> = (0..64 * 64).map(|c| (c % 64) as f32).collect();
        assert!((stats::slopes(&h, 64, 1.0)[2] - 45.0).abs() < 1e-3);
        assert!((stats::octaves(&h, 64)[0] - 0.5).abs() < 1e-6);
    }
}
