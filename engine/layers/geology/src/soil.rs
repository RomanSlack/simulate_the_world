//! Soil window (ADR 0172): how deep the soil lies on each 9.5 m cell of the mountain, how wet it
//! is, how much rubble rolls over it and how much sun it takes, from the shape of the ground alone.
//!
//! Steady state (Heimsath 1997, Roering 1999): rock turns to soil at `P0 exp(-h / H0)`, soil
//! creeps downhill at `K S / (1 - (S / SC)^2)`, so a cell that must shed `E` metres of ground a
//! year holds `H0 ln(P0 / E)` of soil: ribs and steep ground are bare, hollows are deep. Wash and
//! slides thin it on steep ground, and past 35 degrees only what roots hold stays.
//! Wetness is the area that drains through the cell and rubble what rolls down from bare ground
//! above, both within [`REACH`] cells, along the steepest way.
//!
//! Every value depends on the heights within `REACH + 8` cells of its integer address, so windows
//! agree wherever they overlap, except in the margin that `ground_shares.slang` fades out.

use std::path::Path;
use std::sync::mpsc::Receiver;

use glam::DVec3;
use rayon::prelude::*;
use stw_planet_shape::cube::{finest_to_normal, normal_to_key};
use stw_terrain::pages::{PAGE_CELLS, PageStore};

pub const LEVEL: u8 = 20;
/// Cells per side (19.6 km).
pub const N: usize = 2048;
/// Mip levels of the texture (down to 32 cells of 611 m).
pub const MIPS: u32 = 7;
const SNAP: i64 = 256;
const SHIFT: u32 = 32 - LEVEL as u32;
const REACH: usize = 32;
/// Soil production on bare rock (m / year), its depth scale (m), creep (m^2 / year) and the slope
/// at which creep runs away. SC is above the 35 degrees of loose rubble because roots hold the
/// soil: the lidar's soil slopes here have their 75th percentile at 36 degrees.
const P0: f32 = 2.0e-4;
const H0: f32 = 0.5;
const K: f32 = 2.1e-3;
const SC: f32 = 0.90;
/// Wash and slides take `WASH * P0 * (S / REPOSE)^4` from even ground too, and above the angle of
/// repose of loose rubble (35 degrees) only what roots can hold stays: an infinite slope with a
/// cohesion of `ROOTS` metres of soil.
const WASH: f32 = 0.6;
const REPOSE: f32 = 0.70;
const ROOTS: f32 = 0.06;

pub type Texels = Vec<[u8; 4]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub face: u8,
    pub i0: i64,
    pub j0: i64,
}

impl Window {
    /// The window around an ECEF point. It stays put while the point is in its middle.
    pub fn around(pos: DVec3, current: Option<Window>) -> Window {
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(pos);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let (i, j) = (k.i as i64 >> SHIFT, k.j as i64 >> SHIFT);
        let half = N as i64 / 2;
        let near = |a: i64, a0: i64| (a - a0 - half).abs() < 3 * N as i64 / 16;
        if let Some(w) = current.filter(|w| w.face == k.face && near(i, w.i0) && near(j, w.j0)) {
            return w;
        }
        Window { face: k.face, i0: (i - half).div_euclid(SNAP) * SNAP, j0: (j - half).div_euclid(SNAP) * SNAP }
    }
}

/// Cell-mean heights (m), rows along j.
fn heights(p: &PageStore, w: Window) -> Vec<f32> {
    let mut h = vec![0.0f32; N * N];
    let side = PAGE_CELLS as usize;
    let max = (1i64 << LEVEL) - 1;
    for bj in 0..N / side {
        for bi in 0..N / side {
            let ci = (w.i0 + (bi * side) as i64).clamp(0, max);
            let cj = (w.j0 + (bj * side) as i64).clamp(0, max);
            let Some(key) = p.deepest(w.face, (ci as u64) << SHIFT, (cj as u64) << SHIFT, LEVEL) else { continue };
            let page = p.get(key).expect("deepest page exists");
            let s = 1.0 / (1u64 << (LEVEL - key.level)) as f64;
            for y in 0..side {
                for x in 0..side {
                    // bilinear between the page's cell centres (exact on a level-20 page)
                    let u = (ci as f64 + x as f64 + 0.5) * s - 0.5 - (key.pi as i64 * side as i64) as f64 + 2.0;
                    let v = (cj as f64 + y as f64 + 0.5) * s - 0.5 - (key.pj as i64 * side as i64) as f64 + 2.0;
                    let (a, b) = (u.floor(), v.floor());
                    let (fx, fy) = (u - a, v - b);
                    let q = |i: i64, j: i64| page.h_at(a as i64 + i, b as i64 + j);
                    h[(bj * side + y) * N + bi * side + x] = ((q(0, 0) * (1.0 - fx) + q(1, 0) * fx) * (1.0 - fy) + (q(0, 1) * (1.0 - fx) + q(1, 1) * fx) * fy) as f32;
                }
            }
        }
    }
    h
}

/// 1-2-1 tent in both directions, twice (about 10 m standard deviation): lidar noise and single blocks go.
fn smooth(h: &[f32]) -> Vec<f32> {
    let tent = |v: &[f32], d: usize| -> Vec<f32> {
        (0..N * N).into_par_iter().map(|k| {
            let at = if d == 1 { k % N } else { k / N };
            0.25 * (v[if at == 0 { k } else { k - d }] + v[if at == N - 1 { k } else { k + d }]) + 0.5 * v[k]
        }).collect()
    };
    (0..2).fold(h.to_vec(), |a, _| tent(&tent(&a, 1), N))
}

/// Steady soil depth (m, 0 on bare rock, at most 2) of a surface with cells of `c` metres.
pub fn depth(h: &[f32], c: f32) -> Vec<f32> {
    let g = |k: usize, d: usize| (h[k + d] - h[k - d]) / (2.0 * c);
    let mut e = vec![0.0f32; N * N];
    let flux = |s: f32, o: f32| -K * s / (1.0 - (s * s + o * o) / (SC * SC)).max(0.08);
    for y in 1..N - 2 {
        for x in 1..N - 2 {
            let k = y * N + x;
            let qx = flux((h[k + 1] - h[k]) / c, 0.5 * (g(k, N) + g(k + 1, N)));
            let qy = flux((h[k + N] - h[k]) / c, 0.5 * (g(k, 1) + g(k + N, 1)));
            e[k] += qx / c;
            e[k + 1] -= qx / c;
            e[k + N] -= qy / c;
            e[k] += qy / c;
        }
    }
    (0..N * N).into_par_iter().map(|k| {
        let (x, y) = (k % N, k / N);
        if x == 0 || y == 0 || x == N - 1 || y == N - 1 {
            return 0.0;
        }
        let s = g(k, 1).hypot(g(k, N));
        let shed = e[k] + WASH * P0 * (s / REPOSE).powi(4);
        let held = ROOTS * (1.0 + s * s) / (s - REPOSE).max(0.03);
        (H0 * (P0 / shed.max(0.02 * P0)).ln()).clamp(0.0, 2.0).min(held)
    }).collect()
}

/// Steepest lower neighbour of every cell (itself in a pit) and the slope to it.
fn receivers(h: &[f32], c: f32) -> (Vec<u32>, Vec<f32>) {
    (0..N * N).into_par_iter().map(|k| {
        let (x, y) = (k % N, k / N);
        let mut best = (k as u32, 0.0f32);
        if x > 0 && y > 0 && x < N - 1 && y < N - 1 {
            for (n, l) in [(k + 1, 1.0), (k - 1, 1.0), (k + N, 1.0), (k - N, 1.0), (k + N + 1, 1.414), (k + N - 1, 1.414), (k - N + 1, 1.414), (k - N - 1, 1.414)] {
                let s = (h[k] - h[n]) / (l * c);
                if s > best.1 {
                    best = (n as u32, s);
                }
            }
        }
        best
    }).unzip()
}

/// `source` summed over what drains through each cell within [`REACH`] steps; `keep` of it passes on.
fn gather(source: &[f32], to: &[u32], keep: &[f32]) -> Vec<f32> {
    let mut a = source.to_vec();
    for _ in 0..REACH {
        let mut b = source.to_vec();
        for (k, &n) in to.iter().enumerate() {
            if n as usize != k {
                b[n as usize] += a[k] * keep[k];
            }
        }
        a = b;
    }
    a
}

/// Colours of gravel, bunchgrass, low shrub and brush (linear, ground_shares.slang).
const COLOUR: [[f32; 3]; 4] = [[0.150, 0.125, 0.092], [0.112, 0.116, 0.042], [0.070, 0.068, 0.036], [0.036, 0.046, 0.019]];

/// Twin of `ground_shares` for a texel t (0 to 1) without rock around.
fn shares(t: [f32; 4], fray: f32, sharp: f32) -> [f32; 4] {
    let sig = |x: f32| 1.0 / (1.0 + (-x * sharp).exp());
    let x = ((2.0 * t[0] * t[0]).max(0.06) / 0.30).log2() + 2.5 * fray;
    let moist = 1.1 * (t[1] - 0.22) - 1.5 * (t[3] - 0.62) + 0.22 * fray;
    let gravel = sig(2.6 * (-3.0 - x) + 3.6 * (t[2] - 0.45) - 2.0 * moist);
    let brush = sig(1.7 * (x - 0.6) + 7.0 * moist);
    let shrub = sig(1.9 * (x + 1.8) + 4.0 * moist);
    [gravel, (1.0 - gravel) * (1.0 - brush) * (1.0 - shrub), (1.0 - gravel) * (1.0 - brush) * shrub, (1.0 - gravel) * brush]
}

/// Mean colour and brush share of a cell over the fray (standard deviation [`FRAY_SD`]).
fn cell_mean(t: [u8; 4]) -> [f32; 4] {
    let t = t.map(|v| v as f32 / 255.0);
    let mut m = [0.0; 4];
    for (z, w) in [(0.0, 2.0 / 3.0), (3f32.sqrt(), 1.0 / 6.0), (-(3f32.sqrt()), 1.0 / 6.0)] {
        let s = shares(t, z * FRAY_SD, 1.0);
        for c in 0..3 {
            m[c] += w * (0..4).map(|k| s[k] * COLOUR[k][c]).sum::<f32>();
        }
        m[3] += w * s[3];
    }
    m
}

/// Standard deviation of the shader's nine octaves of value noise together.
const FRAY_SD: f32 = 0.49;
/// Cells per texel of the mean: 153 m.
pub const MEAN: usize = 16;

/// Mean colour x 4 and brush share over 16 x 16 cells: what the shares' colour is a ratio to.
/// Below them a second square: r 1 on mountain slopes, 0 on flats with small banks (standard
/// deviation of the heights around the texel, 5 to 12 m; a plane of 18 percent has 12 m).
fn means(cells: &[[u8; 4]], h: &[f32]) -> Texels {
    let n = N / MEAN;
    let hill = (0..n * n).into_par_iter().map(|k| {
        let (x0, y0) = ((k % n * MEAN).saturating_sub(4), (k / n * MEAN).saturating_sub(4));
        let (mut a, mut b, mut c) = (0.0f64, 0.0f64, 0.0f64);
        for y in (y0..(y0 + MEAN + 8).min(N)).step_by(2) {
            for x in (x0..(x0 + MEAN + 8).min(N)).step_by(2) {
                let v = (h[y * N + x] - h[y0 * N + x0]) as f64;
                a += v;
                b += v * v;
                c += 1.0;
            }
        }
        let t = (((b / c - (a / c) * (a / c)).max(0.0).sqrt() - 5.0) / 7.0).clamp(0.0, 1.0);
        [(t * t * (3.0 - 2.0 * t) * 255.0 + 0.5) as u8, 0, 0, 0]
    });
    (0..n * n).into_par_iter().map(|k| {
        let mut m = [0.0f32; 4];
        for y in 0..MEAN {
            for x in 0..MEAN {
                let c = cell_mean(cells[(k / n * MEAN + y) * N + k % n * MEAN + x]);
                (0..4).for_each(|i| m[i] += c[i] / (MEAN * MEAN) as f32);
            }
        }
        [m[0] * 4.0, m[1] * 4.0, m[2] * 4.0, m[3]].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
    }).chain(hill).collect()
}

/// What a window holds: the soil texels with their mips, finest first, and the means.
pub struct Built {
    pub mips: Vec<Texels>,
    pub mean: Texels,
}

/// Texels: r sqrt(depth / 2 m); g log2(drained cells) / 10; b rubble; a sun load.
pub fn build(p: &PageStore, w: Window) -> Built {
    let h = smooth(&heights(p, w));
    let up_at = |i: i64, j: i64| {
        let m = (1i64 << 32) - 1;
        finest_to_normal(w.face, ((w.i0 + i) << SHIFT).clamp(0, m) as u64, ((w.j0 + j) << SHIFT).clamp(0, m) as u64)
    };
    let mid = N as i64 / 2;
    // Cell size of the level at this latitude, rounded to 5 cm so neighbouring windows use the same.
    let c = ((up_at(mid + 8, mid) - up_at(mid - 8, mid)).length().midpoint((up_at(mid, mid + 8) - up_at(mid, mid - 8)).length()) / 16.0 * 6.371e6 * 20.0).round() as f32 / 20.0;
    let d = depth(&h, c);
    let (to, slope) = receivers(&h, c);
    let shed: Vec<f32> = d.iter().zip(&slope).map(|(d, s)| if *d <= 0.0 && *s > 0.6 { 1.0 } else { 0.0 }).collect();
    let roll: Vec<f32> = slope.iter().map(|s| 0.55 + 0.41 * ((s - 0.45) / 0.35).clamp(0.0, 1.0)).collect();
    let (area, rubble) = rayon::join(|| gather(&vec![1.0; N * N], &to, &vec![1.0; N * N]), || gather(&shed, &to, &roll));
    let u8_of = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = vec![[0u8; 4]; N * N];
    const B: usize = 32; // the lattice's frame is constant over a block (300 m)
    for bj in 0..N / B {
        for bi in 0..N / B {
            let (i, j) = ((bi * B + B / 2) as i64, (bj * B + B / 2) as i64);
            let up = up_at(i, j);
            let east = DVec3::Z.cross(up).normalize();
            let north = up.cross(east);
            let (ti, tj) = ((up_at(i + 4, j) - up_at(i - 4, j)) * (6.371e6 / 8.0), (up_at(i, j + 4) - up_at(i, j - 4)) * (6.371e6 / 8.0));
            let (a, b, cc, dd) = (ti.dot(east), ti.dot(north), tj.dot(east), tj.dot(north));
            let det = a * dd - b * cc;
            for y in bj * B..(bj + 1) * B {
                for x in bi * B..(bi + 1) * B {
                    let v = |x: usize, y: usize| h[y.min(N - 1) * N + x.min(N - 1)] as f64;
                    let gi = 0.5 * (v(x + 1, y) - v(x.saturating_sub(1), y));
                    let gj = 0.5 * (v(x, y + 1) - v(x, y.saturating_sub(1)));
                    let n = DVec3::new(-(dd * gi - b * gj) / det, -(a * gj - cc * gi) / det, 1.0).normalize();
                    // the sun of a summer day, later rather than earlier: south-west ground is the driest
                    let load = n.dot(DVec3::new(-0.40, -0.66, 0.64));
                    let k = y * N + x;
                    out[k] = [u8_of((d[k] / 2.0).sqrt()), u8_of(area[k].log2() / 10.0), u8_of(1.0 - (-0.35 * rubble[k] * (1.0 - shed[k])).exp()), u8_of(load as f32)];
                }
            }
        }
    }
    let mean = means(&out, &h);
    let mut mips = vec![out];
    for m in 1..MIPS as usize {
        let (n, src) = (N >> m, &mips[m - 1]);
        mips.push((0..n * n).map(|k| {
            let (x, y) = (2 * (k % n), 2 * (k / n));
            std::array::from_fn(|c| ([(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(i, j)| src[(y + j) * 2 * n + x + i][c] as u32).sum::<u32>() + 2).div_euclid(4) as u8)
        }).collect());
    }
    Built { mips, mean }
}

/// Rebuilt on a worker when the camera leaves the window's middle and swapped in a fixed number of
/// frames later, so a replay shows the same frames.
#[derive(Default)]
pub struct Soil {
    pub window: Option<Window>,
    pending: Option<(Window, u64, Receiver<Option<Built>>)>,
    frame: u64,
    /// The height pages could not be read: no window, and no second try.
    failed: bool,
}

/// The build takes one to three seconds, 600 frames at 100 FPS are six.
const SWAP_FRAMES: u64 = 600;

impl Soil {
    /// New mips to upload this frame, if any. The first window is waited for.
    pub fn update(&mut self, root: &Path, pos: DVec3) -> Option<Built> {
        self.frame += 1;
        if self.failed {
            return None;
        }
        if self.pending.is_none() {
            let want = Window::around(pos, self.window);
            if self.window != Some(want) {
                let (tx, rx) = std::sync::mpsc::channel();
                let root = root.to_path_buf();
                std::thread::spawn(move || {
                    let t = std::time::Instant::now();
                    let built = PageStore::open(&root).map_err(|e| eprintln!("stw: no soil window: {e}")).ok().map(|p| build(&p, want));
                    eprintln!("stw: soil window built in {:.1} s", t.elapsed().as_secs_f32());
                    drop(tx.send(built));
                });
                self.pending = Some((want, self.frame, rx));
            }
        }
        if !self.pending.as_ref().is_some_and(|(_, start, _)| self.window.is_none() || self.frame >= start + SWAP_FRAMES) {
            return None;
        }
        let (w, _, rx) = self.pending.take().expect("due");
        let built = rx.recv().ok().flatten();
        self.failed = built.is_none();
        if !self.failed {
            self.window = Some(w);
        }
        built
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribs_are_bare_and_hollows_deep() {
        // a 30 degree slope along y with ribs and hollows of 8 m across x, 57 m apart
        let h: Vec<f32> = (0..N * N).map(|k| 0.55 * 9.5 * (k / N) as f32 + 8.0 * ((k % N) as f32 * std::f32::consts::TAU / 6.0).cos()).collect();
        let d = depth(&h, 9.5);
        let row = 1000 * N;
        let (rib, hollow) = (d[row + 1002], d[row + 1005]);
        assert!(rib < 0.05 && hollow > 1.0, "rib {rib}, hollow {hollow}");
        // an even slope keeps a mantle, thinner where it steepens downhill
        let even = depth(&(0..N * N).map(|k| 0.55 * 9.5 * (k / N) as f32).collect::<Vec<_>>(), 9.5);
        assert!(even[row + 1000] > 0.5);
    }

    /// The colour ratio keeps the measured mean: what a far pixel computes from the averaged
    /// fray is the mean the ratio divides by, over random soil.
    #[test]
    fn far_shares_keep_the_mean_colour() {
        let mut sum = [[0.0f32; 4]; 2];
        for k in 0..4096u32 {
            let h = k.wrapping_mul(0x9e37_79b9).rotate_left(13).wrapping_mul(0x85eb_ca6b);
            let t = [(h & 255) as u8, 20 + (h >> 8 & 63) as u8, (h >> 14 & 63) as u8, 90 + (h >> 20 & 127) as u8];
            let near = cell_mean(t);
            let far = shares(t.map(|v| v as f32 / 255.0), 0.0, 1.0 / (1.0f32 + 2.3 * 1.316).sqrt());
            for c in 0..3 {
                sum[0][c] += near[c];
                sum[1][c] += (0..4).map(|s| far[s] * COLOUR[s][c]).sum::<f32>();
            }
        }
        for c in 0..3 {
            let r = sum[1][c] / sum[0][c];
            assert!((r - 1.0).abs() < 0.02, "channel {c}: {r}");
        }
    }

    #[test]
    fn a_fall_line_gathers_within_reach() {
        let h: Vec<f32> = (0..N * N).map(|k| (k / N) as f32 * 5.0 + 0.5 * ((k % N) as f32 - 1000.0).abs()).collect();
        let (to, _) = receivers(&h, 9.5);
        let a = gather(&vec![1.0; N * N], &to, &vec![1.0; N * N]);
        assert!(a[900 * N + 1000] > REACH as f32 && a[900 * N + 1000] <= (2 * REACH * REACH) as f32);
    }

    #[test]
    fn the_window_holds_the_ground_below_the_camera() {
        let p = stw_planet_shape::geodetic_to_ecef(40.656f64.to_radians(), (-111.79f64).to_radians(), 1500.0);
        let w = Window::around(p, None);
        let (_, i, j) = crate::cube_key_f64(p);
        for (c, o) in [(i, w.i0), (j, w.j0)] {
            assert!((N as i64 / 4..=3 * N as i64 / 4).contains(&((c as i64 >> SHIFT) - o)));
        }
        assert_eq!(Window::around(p, Some(w)), w);
    }
}
