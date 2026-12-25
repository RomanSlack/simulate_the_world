//! Drainage window for the slope cover (ADR 0104): what the shape of the mountain does to its
//! plants. 1024 x 1024 cells of the height pages at level 19 (about 19 m, 19 km across) around the
//! camera: contributing area, height against the surroundings, and the downhill direction, one
//! `Rgba8Unorm` texture (`terrain.drainage`) sampled in planet-fixed cell coordinates.
//!
//! Pure function of the pages and the window's integer address: depressions are filled (priority
//! flood, Barnes et al. 2014, with an epsilon so flats drain) and area is routed to every lower
//! neighbour in proportion to slope (multiple flow, Freeman 1991), so hillslopes stay smooth and
//! only valleys gather. The window moves in steps of [`SNAP`] cells, so a place keeps its values
//! until it nears the edge, where the shader fades to neutral.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::Path;
use std::sync::mpsc::Receiver;

use glam::DVec3;
use stw_planet_shape::cube::{self, normal_to_key};

use crate::pages::{PageKey, PageStore, PAGE_CELLS};

pub const LEVEL: u8 = 19;
/// Cells per side (a multiple of 64).
pub const N: usize = 1024;
/// The window's origin is a multiple of this many cells.
pub const SNAP: i64 = 256;
const SHIFT: u32 = 32 - LEVEL as u32;

/// Window address: face and the level-19 cell of texel (0, 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub face: u8,
    pub i0: i64,
    pub j0: i64,
}

impl Window {
    /// The window around an ECEF point; stays put while the point is within 3/16 of its width from
    /// the middle. Cells are addressed by the ellipsoid's normal, up to 0.19 deg (21 km) off the
    /// direction from the Earth's centre.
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

    /// The camera in this window, for `drain_uv` (terrain.slang): the ellipsoid's normal at (x, y, z)
    /// and height h points along (x, y, k z), k = (N + h) / (N (1 - e2) + h).
    pub fn place(&self, pos: DVec3) -> [[f32; 4]; 3] {
        const A: f64 = 6_378_137.0;
        const E2: f64 = 0.006_694_379_990_141_32;
        let (lat, _, h) = stw_planet_shape::ecef_to_geodetic(pos);
        let n = A / (1.0 - E2 * lat.sin() * lat.sin()).sqrt();
        let lower = n * (1.0 - E2) + h;
        let k = (n + h) / lower;
        let q = DVec3::new(pos.x, pos.y, k * pos.z);
        let axis = |u: f64, v: f64| cube::face_uv_to_xyz(self.face, u, v);
        let o = axis(0.0, 0.0);
        let along = q.dot(o);
        let (u, v) = (q.dot(axis(1.0, 0.0) - o) / along, q.dot(axis(0.0, 1.0) - o) / along);
        let cells = (1u64 << LEVEL) as f64;
        let at = |u: f64, i0: i64| ((cube::quadratic_uv_to_st(u) * cells - i0 as f64) / N as f64) as f32;
        [
            [along as f32, u as f32, v as f32, if along > 0.0 { self.face as f32 } else { -1.0 }],
            [at(u, self.i0), at(v, self.j0), (cells / N as f64) as f32, 0.0],
            [k as f32, (-E2 * n / (lower * lower) * pos.z) as f32, 0.0, 0.0],
        ]
    }
}

/// Cell-mean heights of the window (m), rows along j. Off the face or without pages: the nearest
/// row or column on it.
pub fn heights(p: &PageStore, w: Window) -> Vec<f32> {
    let mut h = vec![0.0f32; N * N];
    let side = PAGE_CELLS as usize;
    let max = (1i64 << LEVEL) - 1;
    for bj in 0..N / side {
        for bi in 0..N / side {
            let ci = (w.i0 + (bi * side) as i64).clamp(0, max);
            let cj = (w.j0 + (bj * side) as i64).clamp(0, max);
            let Some(key) = p.deepest(w.face, (ci as u64) << SHIFT, (cj as u64) << SHIFT, LEVEL) else { continue };
            let page = p.get(key).expect("deepest page exists");
            let d = LEVEL - key.level;
            for y in 0..side {
                for x in 0..side {
                    let gi = (w.i0 + (bi * side + x) as i64).clamp(0, max);
                    let gj = (w.j0 + (bj * side + y) as i64).clamp(0, max);
                    h[(bj * side + y) * N + bi * side + x] = sample(&page, key, gi, gj, d) as f32;
                }
            }
        }
    }
    h
}

/// Bilinear height of level-19 cell centre (gi, gj) in a page `d` levels coarser.
fn sample(page: &crate::pages::PageRef, key: PageKey, gi: i64, gj: i64, d: u8) -> f64 {
    let s = 1.0 / (1u64 << d) as f64;
    let x = (gi as f64 + 0.5) * s - 0.5 - (key.pi as i64 * PAGE_CELLS as i64) as f64 + 2.0;
    let y = (gj as f64 + 0.5) * s - 0.5 - (key.pj as i64 * PAGE_CELLS as i64) as f64 + 2.0;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (a, b) = (x0 as i64, y0 as i64);
    (page.h_at(a, b) * (1.0 - fx) + page.h_at(a + 1, b) * fx) * (1.0 - fy) + (page.h_at(a, b + 1) * (1.0 - fx) + page.h_at(a + 1, b + 1) * fx) * fy
}

const NB: [(i64, i64, f32); 8] =
    [(1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 1.414), (1, -1, 1.414), (-1, 1, 1.414), (-1, -1, 1.414)];

fn neighbours(c: usize) -> impl Iterator<Item = (usize, f32)> {
    let (x, y) = ((c % N) as i64, (c / N) as i64);
    NB.iter().filter_map(move |&(dx, dy, l)| {
        let (a, b) = (x + dx, y + dy);
        (a >= 0 && b >= 0 && a < N as i64 && b < N as i64).then_some(((b * N as i64 + a) as usize, l))
    })
}

/// Contributing area in cells (at least 1), multiple flow on the filled surface.
pub fn accumulate(h: &[f32]) -> Vec<f32> {
    // Heights as integer 0.1 mm keep the heap's order exact.
    let q = |v: f32| (v as f64 * 1e4) as i64;
    let mut z = vec![i64::MAX; N * N];
    let mut heap = BinaryHeap::with_capacity(4 * N);
    for c in 0..N * N {
        let (x, y) = (c % N, c / N);
        if x == 0 || y == 0 || x == N - 1 || y == N - 1 {
            z[c] = q(h[c]);
            heap.push(Reverse((z[c], c)));
        }
    }
    let mut order = Vec::with_capacity(N * N);
    while let Some(Reverse((zc, c))) = heap.pop() {
        order.push(c as u32);
        for (n, _) in neighbours(c) {
            if z[n] == i64::MAX {
                z[n] = q(h[n]).max(zc + 1);
                heap.push(Reverse((z[n], n)));
            }
        }
    }
    let mut a = vec![1.0f32; N * N];
    for &c in order.iter().rev() {
        let c = c as usize;
        let mut w = [(0usize, 0.0f32); 8];
        let (mut n_out, mut sum) = (0, 0.0);
        for (n, l) in neighbours(c) {
            if z[n] < z[c] {
                let s = ((z[c] - z[n]) as f32 / l).powf(1.3);
                w[n_out] = (n, s);
                n_out += 1;
                sum += s;
            }
        }
        for &(n, s) in &w[..n_out] {
            a[n] += a[c] * s / sum;
        }
    }
    a
}

/// Box mean of radius `r` cells (edge cells repeat).
fn box_mean(h: &[f32], r: usize) -> Vec<f32> {
    let pass = |src: &[f32], stride: usize, line: usize| {
        let mut out = vec![0.0f32; N * N];
        for l in 0..N {
            let at = |k: i64| src[l * line + (k.clamp(0, N as i64 - 1) as usize) * stride] as f64;
            let mut s: f64 = (-(r as i64)..=r as i64).map(at).sum();
            for k in 0..N as i64 {
                out[l * line + k as usize * stride] = (s / (2 * r + 1) as f64) as f32;
                s += at(k + r as i64 + 1) - at(k - r as i64);
            }
        }
        out
    };
    pass(&pass(h, 1, N), N, 1)
}

/// 1 on mountain slopes, 0 on the flats with their small banks: the spread of the heights within
/// 115 m. A plane of 8 % spreads by 5 m, one of 18 % by 12 m; a river bank 8 m high by 4 m.
fn hillside(h: &[f32]) -> Vec<f32> {
    let base = h[0];
    let (d, sq): (Vec<f32>, Vec<f32>) = h.iter().map(|v| (v - base, (v - base) * (v - base))).unzip();
    let (mean, sq) = (box_mean(&d, 6), box_mean(&sq, 6));
    mean.iter().zip(&sq).map(|(m, s)| ((s - m * m).max(0.0).sqrt() - 5.0) / 7.0).map(|t| t.clamp(0.0, 1.0)).map(|t| t * t * (3.0 - 2.0 * t)).collect()
}

/// The texture, two squares of N x N below each other. First: r log2(area in cells) / 16; g 0.5 + (height above the 150 m surroundings) / 80 m;
/// b, a the downhill direction (east, north; 0.5 + 0.5 x) of the surface smoothed over 100 m.
/// Second: r [`hillside`], where the cover may grow.
pub fn build(p: &PageStore, w: Window) -> Vec<[u8; 4]> {
    let h = heights(p, w);
    let area = accumulate(&h);
    let wide = box_mean(&box_mean(&h, 6), 6);
    let smooth = box_mean(&box_mean(&h, 1), 1);
    let u8_of = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = vec![[0u8; 4]; N * N];
    const B: usize = 32; // the lattice's frame is constant over a block (600 m)
    for bj in 0..N / B {
        for bi in 0..N / B {
            let at = |di: i64, dj: i64| {
                let m = (1i64 << 32) - 1;
                let i = ((w.i0 + (bi * B + B / 2) as i64 + di) << SHIFT).clamp(0, m);
                let j = ((w.j0 + (bj * B + B / 2) as i64 + dj) << SHIFT).clamp(0, m);
                cube::finest_to_normal(w.face, i as u64, j as u64) * 6.371e6
            };
            let up = at(0, 0).normalize();
            let east = DVec3::Z.cross(up).normalize();
            let north = up.cross(east);
            let (ti, tj) = ((at(4, 0) - at(-4, 0)) / 8.0, (at(0, 4) - at(0, -4)) / 8.0);
            let (a, b, c, d) = (ti.dot(east), ti.dot(north), tj.dot(east), tj.dot(north));
            let det = a * d - b * c;
            for y in bj * B..(bj + 1) * B {
                for x in bi * B..(bi + 1) * B {
                    let v = |x: usize, y: usize| smooth[y.min(N - 1) * N + x.min(N - 1)] as f64;
                    let gi = 0.5 * (v(x + 1, y) - v(x.saturating_sub(1), y));
                    let gj = 0.5 * (v(x, y + 1) - v(x, y.saturating_sub(1)));
                    let (ge, gn) = ((d * gi - b * gj) / det, (a * gj - c * gi) / det);
                    let l = ge.hypot(gn).max(0.02);
                    let k = y * N + x;
                    out[k] = [
                        u8_of(area[k].log2() / 16.0),
                        u8_of(0.5 + (h[k] - wide[k]) / 80.0),
                        u8_of((0.5 - 0.5 * ge / l) as f32),
                        u8_of((0.5 - 0.5 * gn / l) as f32),
                    ];
                }
            }
        }
    }
    out.extend(hillside(&h).iter().map(|v| [u8_of(*v), 0, 0, 0]));
    out
}

/// The window on the GPU's side: rebuilt on a worker when the camera leaves its middle and swapped
/// in a fixed number of frames later, so a replay shows the same frames.
#[derive(Default)]
pub struct Drainage {
    pub window: Option<Window>,
    pending: Option<(Window, u64, Receiver<Texels>)>,
}

type Texels = Vec<[u8; 4]>;

/// Frames between starting a rebuild and showing it (the build takes under a second).
const SWAP_FRAMES: u64 = 90;

impl Drainage {
    /// New texels to upload this frame, if any. The first window is waited for.
    pub fn update(&mut self, root: &Path, pos: DVec3, frame: u64) -> Option<Texels> {
        if self.pending.is_none() {
            let want = Window::around(pos, self.window);
            if self.window != Some(want) {
                let (tx, rx) = std::sync::mpsc::channel();
                let root = root.to_path_buf();
                std::thread::spawn(move || {
                    if let Ok(p) = PageStore::open(&root) {
                        let _ = tx.send(build(&p, want));
                    }
                });
                self.pending = Some((want, frame, rx));
            }
        }
        let due = self.pending.as_ref().is_some_and(|(_, start, _)| self.window.is_none() || frame >= start + SWAP_FRAMES);
        if !due {
            return None;
        }
        let (w, _, rx) = self.pending.take().expect("due");
        self.window = Some(w);
        rx.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_valley_gathers_all_its_water() {
        // V valley along x, falling toward x = 0
        let h: Vec<f32> = (0..N * N).map(|c| ((c / N) as f32 - 512.0).abs() * 5.0 + (c % N) as f32).collect();
        let a = accumulate(&h);
        assert!(a.iter().all(|v| *v >= 1.0));
        assert!(a[512 * N + 2] > 0.5 * (N * N) as f32, "outlet {}", a[512 * N + 2]);
        assert!(a[200 * N + 512] < 1000.0, "hillslope {}", a[200 * N + 512]);
    }

    #[test]
    fn a_river_bank_is_no_hillside() {
        let at = |f: fn(f32) -> f32| hillside(&(0..N * N).map(|c| 1300.0 + f(((c % N) as f32 - 512.0) * 19.0)).collect::<Vec<_>>())[512 * N + 512];
        assert_eq!(at(|x| if x > 0.0 { 8.0 } else { 0.0 }), 0.0); // a bank 8 m high
        assert_eq!(at(|x| 0.03 * x), 0.0); // an alluvial fan
        assert!(at(|x| 0.30 * x) > 0.99); // a mountain slope
        assert!(at(|x| -0.5 * x.abs()) > 0.9); // and its crest
    }

    /// `drain_uv` of terrain.slang in f32.
    fn drain_uv(p: [[f32; 4]; 3], face: u8, up: glam::Vec3, rel: glam::Vec3) -> [f32; 2] {
        let f = |u: f64, v: f64| cube::face_uv_to_xyz(face, u, v);
        let (o, a, b) = (f(0.0, 0.0), (f(1.0, 0.0) - f(0.0, 0.0)), (f(0.0, 1.0) - f(0.0, 0.0)));
        let dh = rel.dot(up) + (rel - up * rel.dot(up)).dot(rel) / 12_742_000.0;
        let d = glam::Vec3::new(rel.x, rel.y, p[2][0] * rel.z + p[2][1] * dh);
        let l = [o, a, b].map(|v| v.as_vec3().dot(d));
        let len = p[0][0] + l[0];
        std::array::from_fn(|k| {
            let u0 = p[0][1 + k];
            let du = (l[1 + k] - u0 * l[0]) / len;
            let u = u0 + du;
            let (q0, q) = ((1.0 + 3.0 * u0.abs()).sqrt(), (1.0 + 3.0 * u.abs()).sqrt());
            let dx = if u * u0 < 0.0 { 0.5 * (u.signum() * (q - 1.0) - u0.signum() * (q0 - 1.0)) } else { 1.5 * du / (q + q0) };
            p[1][k] + dx * p[1][2]
        })
    }

    #[test]
    fn the_cover_pass_finds_the_cells_of_the_window() {
        let at = |lat: f64, lon: f64, h: f64| stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h);
        for (lat, lon, h) in [(40.656, -111.79, 1_800.0), (40.684, -111.798, 1_500.0), (-33.0, 0.02, 9_000.0), (89.0, 40.0, 100.0)] {
            let cam = at(lat, lon, h);
            let w = Window::around(cam, None);
            let (place, up) = (w.place(cam), cam.normalize().as_vec3());
            let mut worst = 0.0f64;
            for (de, dn, hp) in [(0.0, 0.0, 0.0), (9_000.0, 2_000.0, 3_400.0), (-6_000.0, -8_000.0, 1_200.0), (300.0, 40.0, 1_700.0), (-9_000.0, 9_000.0, 0.0)] {
                let b = stw_planet_shape::enu_basis(cam.normalize());
                let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(cam + b.x_axis * de + b.y_axis * dn);
                let p = stw_planet_shape::geodetic_to_ecef(la, lo, hp);
                let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(la, lo), 32);
                if k.face != w.face {
                    continue;
                }
                let uv = drain_uv(place, w.face, up, (p - cam).as_vec3());
                for (c, o, g) in [(k.i, w.i0, uv[0]), (k.j, w.j0, uv[1])] {
                    let cell = (c as f64 + 0.5) / (1u64 << SHIFT) as f64 - o as f64;
                    worst = worst.max((g as f64 * N as f64 - cell).abs());
                }
            }
            assert!(worst < 0.05, "{worst} cells at {lat} {lon}");
        }
    }

    #[test]
    fn the_window_stays_until_the_camera_leaves_its_middle() {
        let p = stw_planet_shape::geodetic_to_ecef(40.656f64.to_radians(), (-111.79f64).to_radians(), 1500.0);
        let w = Window::around(p, None);
        let q = stw_planet_shape::geodetic_to_ecef(40.660f64.to_radians(), (-111.79f64).to_radians(), 1500.0);
        assert_eq!(Window::around(q, Some(w)), w);
        assert_eq!(w.i0 % SNAP, 0);
        // the ground below the camera lies in the window's middle half
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(40.656f64.to_radians(), (-111.79f64).to_radians()), 32);
        for (c, o) in [(k.i, w.i0), (k.j, w.j0)] {
            assert!((N as i64 / 4..3 * N as i64 / 4 + 1).contains(&((c as i64 >> SHIFT) - o)), "{c} {o}");
        }
    }
}
