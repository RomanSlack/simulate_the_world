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
use std::sync::mpsc::{Receiver, TryRecvError};

use glam::DVec3;
use stw_planet_shape::cube::normal_to_key;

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
                stw_planet_shape::cube::finest_to_normal(w.face, i as u64, j as u64) * 6.371e6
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
    /// The window on show. None until its texels are there, also when there are no pages to read:
    /// the shader is neutral without one.
    pub window: Option<Window>,
    /// In live flight a late rebuild never holds up a frame (as `Trees::set_deterministic(false)`).
    pub live: bool,
    pending: Option<(Window, u64, Receiver<Texels>)>,
    failed: Option<Window>,
}

type Texels = Vec<[u8; 4]>;

/// Frames between starting a rebuild and showing it (the build takes under a second).
const SWAP_FRAMES: u64 = 90;

impl Drainage {
    /// New texels to upload this frame, if any. The first window is waited for.
    pub fn update(&mut self, root: &Path, pos: DVec3, frame: u64) -> Option<Texels> {
        let root = root.to_path_buf();
        self.step(pos, frame, move |w| Ok(build(&PageStore::open(&root)?, w)))
    }

    fn step(&mut self, pos: DVec3, frame: u64, make: impl FnOnce(Window) -> Result<Texels, String> + Send + 'static) -> Option<Texels> {
        if self.pending.is_none() {
            let want = Window::around(pos, self.window);
            if self.window != Some(want) && self.failed != Some(want) {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || match make(want) {
                    Ok(px) => drop(tx.send(px)),
                    Err(e) => eprintln!("stw-terrain: no drainage window: {e}"),
                });
                self.pending = Some((want, frame, rx));
            }
        }
        let (want, start, rx) = self.pending.as_ref()?;
        if self.window.is_some() && frame < start + SWAP_FRAMES {
            return None;
        }
        let px = if self.live && self.window.is_some() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                r => r.ok(),
            }
        } else {
            let t = std::time::Instant::now();
            let px = rx.recv().ok();
            if self.window.is_none() {
                eprintln!("stw-terrain: waited {:.0} ms for the first drainage window", t.elapsed().as_secs_f64() * 1e3);
            }
            px
        };
        // Without texels the old window stays: it is still right for its own ground.
        *(if px.is_some() { &mut self.window } else { &mut self.failed }) = Some(*want);
        self.pending = None;
        px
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

    /// Flight swaps one window for the next in a single frame. Where both are shown at full weight they
    /// must agree, although each one cuts the streams that enter through its own edge. Counted where the
    /// cover grows: on the flats the filled surface drains to whichever edge is near.
    #[test]
    fn a_swap_keeps_the_ground_between_the_windows() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let step = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mut worst = [0.0f32; 2];
        for (name, lat, lon) in [("Olympus", 40.656f64, -111.79f64), ("Big Cottonwood", 40.63, -111.66), ("Alta", 40.59, -111.60)] {
            let p = stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 1500.0);
            let a = Window::around(p, None);
            let ta = build(&store, a);
            for (di, dj) in [(SNAP, 0), (0, SNAP), (-SNAP, 0), (0, -SNAP)] {
                let tb = build(&store, Window { i0: a.i0 + di, j0: a.j0 + dj, ..a });
                let edge = N as i64 / 10; // the shader fades to neutral here
                let (mut wet, mut rest, mut n) = ([0u32; 3], 0i32, 0u32);
                let (mut all, mut close, mut n_close) = (0u32, 0u32, 0u32);
                // the camera at the swap: 3/16 of the width off the old middle
                let eye = [di, dj].map(|d| N as i64 / 2 + d.signum() * 3 * N as i64 / 16);
                for y in 0..N as i64 {
                    for x in 0..N as i64 {
                        let (u, v) = (x - di, y - dj);
                        if [x, y, u, v].iter().any(|c| !(edge..N as i64 - edge).contains(c)) {
                            continue;
                        }
                        let (i, j) = ((y * N as i64 + x) as usize, (v * N as i64 + u) as usize);
                        // slope_cover.slang's `wet` without its noise
                        let w = [ta[i][0], tb[j][0]].map(|r| step(3.0, 7.5, r as f32 / 255.0 * 16.0));
                        let raw = (w[0] - w[1]).abs();
                        let d = raw * ta[i + N * N][0] as f32 / 255.0;
                        all += (raw > 0.1) as u32;
                        if (x - eye[0]).pow(2) + (y - eye[1]).pow(2) < 160 * 160 {
                            n_close += 1;
                            close += (d > 0.1) as u32;
                        }
                        for (k, t) in [0.02, 0.1, 0.5].iter().enumerate() {
                            wet[k] += (d > *t) as u32;
                        }
                        for c in 1..4 {
                            rest = rest.max((ta[i][c] as i32 - tb[j][c] as i32).abs());
                        }
                        rest = rest.max((ta[i + N * N][0] as i32 - tb[j + N * N][0] as i32).abs());
                        n += 1;
                    }
                }
                let pc = |c: u32, n: u32| 100.0 * c as f32 / n as f32;
                eprintln!(
                    "{name} ({di}, {dj}): wetness of the cover differs by over 0.02 / 0.1 / 0.5 on {:.3} / {:.3} / {:.3} % of cells, by over 0.1 within 3 km of the camera on {:.3} %, flats included on {:.3} %; other channels by at most {rest} of 255",
                    pc(wet[0], n), pc(wet[1], n), pc(wet[2], n), pc(close, n_close), pc(all, n)
                );
                worst = [worst[0].max(pc(wet[1], n)), worst[1].max(pc(close, n_close))];
                assert!(rest <= 2, "{name}: relief or fall line jumps at a swap");
            }
        }
        assert!(worst[0] < 0.5 && worst[1] < 0.1, "worst shares {worst:?} %");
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

    fn eye(lat: f64) -> DVec3 {
        stw_planet_shape::geodetic_to_ecef(lat.to_radians(), (-111.79f64).to_radians(), 1500.0)
    }

    #[test]
    fn without_pages_there_is_no_window() {
        let mut d = Drainage::default();
        for frame in 0..3 {
            assert!(d.update(Path::new("/nonexistent"), eye(40.656), frame).is_none());
            assert_eq!(d.window, None);
            assert!(d.pending.is_none());
        }
        // a later failure keeps the window that is there
        assert!(d.step(eye(40.656 + 0.5), 3, |_| Ok(vec![])).is_some());
        let w = d.window;
        assert!(w.is_some());
        for frame in 4..4 + 2 * SWAP_FRAMES {
            assert!(d.step(eye(40.656), frame, |_| Err("gone".into())).is_none());
        }
        assert_eq!(d.window, w);
    }

    #[test]
    fn a_late_window_holds_up_replays_but_no_live_frame() {
        for live in [false, true] {
            let mut d = Drainage { live, ..Default::default() };
            assert!(d.step(eye(40.0), 0, |_| Ok(vec![[1; 4]])).is_some());
            let old = d.window;
            let (go, wait) = std::sync::mpsc::channel::<()>();
            assert!(d.step(eye(40.5), 1, move |_| wait.recv().map(|_| vec![[2; 4]]).map_err(|e| e.to_string())).is_none());
            if live {
                // the worker is still busy when the window is due
                assert!(d.step(eye(40.5), 1 + SWAP_FRAMES, |_| unreachable!()).is_none());
                assert_eq!(d.window, old);
            }
            go.send(()).unwrap();
            let mut frame = 1 + SWAP_FRAMES;
            let px = loop {
                match d.step(eye(40.5), frame, |_| unreachable!()) {
                    Some(px) => break px,
                    None => assert!(live, "a replay swaps on the frame it is due"),
                }
                frame += 1;
                std::thread::sleep(std::time::Duration::from_millis(1));
            };
            assert_eq!(px, [[2; 4]]);
            assert_ne!(d.window, old);
        }
    }
}
