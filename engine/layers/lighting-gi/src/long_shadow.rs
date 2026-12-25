//! Long shadows at low sun (ADR 0170): one height field for the ground and what stands on it,
//! marched once per pixel toward the sun by `lighting.sun` (`shaders/long_shadow.slang`; the CPU
//! twin [`Field::march`] is what the tests hold against exact rays).
//!
//! The field is four square windows around the camera ([`LEVELS`]), all in one east, north, up
//! frame, so a sun ray is a straight line and the Earth's curvature is in the heights. A cell
//! holds the ground's height; the two fine windows also hold the crowns over it: lowest and
//! highest leaves and leaf extinction, rasterized from the placed trees themselves. Blocks of
//! 4, 16 and 64 cells hold the highest top in them, so a ray jumps over whatever it clears.
//!
//! The sun is a disc of radius r: a blocker `s` metres away blurs over `r s`. Ground is resolved
//! exactly (highest horizon angle against the disc); crowns are read from the window whose cells
//! are about as wide as that blur, so a tree's shadow softens as it lengthens.
//!
//! Windows move in steps of an eighth of their width, on a thread, and a moved window is shown a
//! fixed number of frames later in a replay (what is drawn depends on the flight, never on the
//! machine) and when it is ready in a live flight. A window that lags is still true where it lies.

use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec2, DVec3, Vec3};
use stw_planet_shape::{ecef_to_geodetic, ellipsoid::enu_basis, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::GpuContext;

use crate::horizon::{R0, REFRACTION_K};

/// (cell m, cells a side, holds crowns), finest first.
pub const LEVELS: [(f64, usize, bool); 4] = [(1.0, 1024, true), (4.0, 1024, true), (16.0, 2048, false), (64.0, 1024, false)];
/// Block sizes of the pyramid (cells): 4^1 to 4^3.
pub const MIPS: usize = 3;
/// Steps of a march at most (the shader has the same number).
pub const STEPS: usize = 128;
/// A march starts this many cells out: closer ground is `lighting.sun`'s near march.
const START_CELLS: f32 = 2.0;
/// A receiver inside a crown leaves that crown to the trees' own shading, up to this far (m).
const OWN_CROWN_M: f32 = 14.0;
/// Crown heights are stored in steps of 1/8 m, extinction in 1/64 per m.
const TOP_Q: f32 = 8.0;
const EXT_Q: f32 = 64.0;
/// A started window is shown this many frames later.
const APPLY_AFTER: u64 = 30;
/// The field fades out between these camera heights over the ground (m): from higher up the
/// horizon pages hold the ranges and no tree shadow is a pixel wide.
const HEIGHT_M: [f64; 2] = [3_000.0, 4_000.0];
/// The frame's origin moves when the camera is this far from it (m).
const ANCHOR_M: f64 = 30_000.0;

/// Ground height (ellipsoidal, m) at latitude and longitude (degrees) for cells of the given size (m).
pub type GroundFn = Arc<dyn Fn(f64, f64, f64) -> f64 + Send + Sync>;

/// One crown: an upright ellipsoid of leaves.
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    /// Centre (ECEF).
    pub centre: DVec3,
    /// Horizontal and vertical radius (m).
    pub radius: f32,
    pub half_height: f32,
    /// Leaf extinction per metre of path.
    pub ext: f32,
}

/// A window of the field on the CPU.
pub struct Window {
    pub cell: f64,
    pub n: usize,
    /// Corner of cell (0, 0) in the frame, whole cells.
    pub origin: [i64; 2],
    /// Ground height at the cells' centres (m, frame), then the block tops of each mip.
    pub z: Vec<f32>,
    /// Crowns: lowest and highest leaves over the ground (1/8 m; bits 0..8, 8..16), extinction
    /// (1/64 per m; 16..24). Empty where the level holds none.
    pub plants: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub anchor: DVec3,
    /// East, north, up at the anchor.
    pub enu: DMat3,
}

impl Frame {
    pub fn at(p: DVec3) -> Self {
        let (lat, lon, h) = ecef_to_geodetic(p);
        Self { anchor: geodetic_to_ecef(lat, lon, h), enu: enu_basis(normal_from_geodetic(lat, lon)) }
    }
    pub fn local(&self, p: DVec3) -> DVec3 {
        self.enu.transpose() * (p - self.anchor)
    }
    /// The ground's height in the frame over (e, n).
    fn ground(&self, ground: &GroundFn, q: DVec2, cell: f64) -> f64 {
        // the point of the vertical through (e, n) that lies on the ground: two rounds settle it
        let mut z = -q.length_squared() / (2.0 * R0);
        for _ in 0..2 {
            let (lat, lon, h) = ecef_to_geodetic(self.anchor + self.enu * q.extend(z));
            z += ground(lat.to_degrees(), lon.to_degrees(), cell) - h;
        }
        z
    }
}

/// Runs `f(row)` for every row on a few threads and returns the rows in order.
fn rows(n: usize, f: impl Fn(usize) -> Vec<f32> + Sync) -> Vec<f32> {
    let threads = std::env::var("RAYON_NUM_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(6usize).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut all: Vec<(usize, Vec<f32>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if k >= n {
                            return out;
                        }
                        out.push((k, f(k)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().expect("long shadow row")).collect()
    });
    all.sort_by_key(|r| r.0);
    all.into_iter().flat_map(|r| r.1).collect()
}

/// Cells in the pyramid's levels up to and including mip `k` (mip 0: the cells).
pub fn mip_offset(n: usize, k: usize) -> usize {
    (0..k).map(|m| (n >> (2 * m)).pow(2)).sum()
}

impl Window {
    /// `crowns` lie in the frame already (centre as local coordinates). `old`: a window of the
    /// same level and frame, whose ground is taken over where the two overlap.
    pub fn build(frame: &Frame, ground: &GroundFn, level: usize, origin: [i64; 2], crowns: &[(Vec3, Crown)], old: Option<&Window>) -> Self {
        let (cell, n, planted) = LEVELS[level];
        let at = |x: usize, y: usize| DVec2::new((origin[0] + x as i64) as f64 + 0.5, (origin[1] + y as i64) as f64 + 0.5) * cell;
        let kept = |x: usize, y: usize| {
            let w = old?;
            let (i, j) = (origin[0] + x as i64 - w.origin[0], origin[1] + y as i64 - w.origin[1]);
            (i >= 0 && j >= 0 && i < n as i64 && j < n as i64).then(|| w.z[j as usize * n + i as usize])
        };
        let z = rows(n, |y| (0..n).map(|x| kept(x, y).unwrap_or_else(|| frame.ground(ground, at(x, y), cell) as f32)).collect());
        let mut w = Self { cell, n, origin, z, plants: Vec::new() };
        if planted {
            w.plant(crowns);
        }
        w.pyramid();
        w
    }

    fn plant(&mut self, crowns: &[(Vec3, Crown)]) {
        let (n, cell) = (self.n as i64, self.cell as f32);
        // per cell: leaf area density summed over the height it spans, lowest and highest leaf
        let mut acc = vec![[f32::MAX, 0.0f32, 0.0]; self.n * self.n];
        // Sub-cell samples, so a crown narrower than a cell keeps its leaves.
        let sub = if cell > 2.0 { 4 } else { 2 };
        let step = cell / sub as f32;
        for (c, crown) in crowns {
            let (x0, y0) = (c.x - self.origin[0] as f32 * cell, c.y - self.origin[1] as f32 * cell);
            let r = crown.radius;
            if x0 + r < 0.0 || y0 + r < 0.0 || x0 - r > n as f32 * cell || y0 - r > n as f32 * cell {
                continue;
            }
            let lo = |v: f32| (((v - r) / step).floor()) as i64;
            let hi = |v: f32| (((v + r) / step).ceil()) as i64;
            for sy in lo(y0)..hi(y0) {
                for sx in lo(x0)..hi(x0) {
                    let (ix, iy) = (sx.div_euclid(sub), sy.div_euclid(sub));
                    let (dx, dy) = ((sx as f32 + 0.5) * step - x0, (sy as f32 + 0.5) * step - y0);
                    let q = 1.0 - (dx * dx + dy * dy) / (r * r);
                    if q <= 0.0 || ix < 0 || iy < 0 || ix >= n || iy >= n {
                        continue;
                    }
                    let k = (iy * n + ix) as usize;
                    let h = crown.half_height * q.sqrt();
                    let (low, top) = ((c.z - h - self.z[k]).max(0.0), c.z + h - self.z[k]);
                    if top <= low {
                        continue;
                    }
                    let a = &mut acc[k];
                    a[0] = a[0].min(low);
                    a[1] = a[1].max(top);
                    a[2] += crown.ext * (top - low) / (sub * sub) as f32;
                }
            }
        }
        self.plants = acc
            .iter()
            .map(|a| {
                if a[2] <= 0.0 {
                    return 0;
                }
                let q = |v: f32, s: f32| ((v * s).round() as u32).min(255);
                let (low, top) = (q(a[0], TOP_Q), q(a[1], TOP_Q).max(1));
                let span = (top.saturating_sub(low)).max(1) as f32 / TOP_Q;
                low | top << 8 | q(a[2] / span, EXT_Q) << 16
            })
            .collect();
    }

    /// Highest top in the window (m, frame).
    pub fn highest(&self) -> f32 {
        self.z[mip_offset(self.n, MIPS)..].iter().fold(f32::MIN, |a, b| a.max(*b))
    }

    fn top(&self, k: usize) -> f32 {
        self.z[k] + self.plants.get(k).map_or(0.0, |p| (p >> 8 & 255) as f32 / TOP_Q)
    }

    /// A block holds the nodes its bilinear cells touch, one more than its own on each axis.
    fn pyramid(&mut self) {
        let n = self.n;
        let mut below: Vec<f32> = (0..n * n)
            .map(|k| {
                let (x, y) = (k % n, k / n);
                let (x1, y1) = ((x + 1).min(n - 1), (y + 1).min(n - 1));
                [y * n + x, y * n + x1, y1 * n + x, y1 * n + x1].iter().fold(f32::MIN, |m, &k| m.max(self.top(k)))
            })
            .collect();
        for m in 1..=MIPS {
            let (np, nb) = (n >> (2 * (m - 1)), n >> (2 * m));
            let up: Vec<f32> = (0..nb * nb)
                .map(|b| {
                    let (bx, by) = (b % nb * 4, b / nb * 4);
                    (0..16).fold(f32::MIN, |t, i| t.max(below[(by + i / 4) * np + bx + i % 4]))
                })
                .collect();
            self.z.extend_from_slice(&up);
            below = up;
        }
    }

    fn bilinear(&self, u: f32, v: f32) -> f32 {
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (x, y) = (x as usize, y as usize);
        let r = |y: usize| self.z[y * self.n + x] * (1.0 - fx) + self.z[y * self.n + x + 1] * fx;
        r(y) * (1.0 - fy) + r(y + 1) * fy
    }
}

pub struct Field {
    pub frame: Frame,
    pub windows: Vec<Window>,
}

/// Sun left at a receiver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Share of the disc over the ground's horizon.
    pub ground: f32,
    /// Transmission of the crowns on the way.
    pub crowns: f32,
}

impl Field {
    /// CPU twin of `long_march` in shaders/long_shadow.slang. `p`: receiver (frame, m), `sun`: unit,
    /// `radius`: the disc's angular radius, `footprint`: the pixel's width at `p` (m).
    pub fn march(&self, p: Vec3, sun: Vec3, radius: f32, footprint: f32) -> Sun {
        let dh = sun.truncate().length().max(1e-4);
        let (e, g) = (sun.truncate() / dh, sun.z / dh);
        let coord = |w: &Window, s: f32| {
            let q = p.truncate() + e * s;
            (q.x / w.cell as f32 - w.origin[0] as f32 - 0.5, q.y / w.cell as f32 - w.origin[1] as f32 - 0.5)
        };
        let inside = |w: &Window, (u, v): (f32, f32)| u >= 0.0 && v >= 0.0 && u < (w.n - 1) as f32 && v < (w.n - 1) as f32;
        let mut l = 0;
        while l < self.windows.len() && !(self.windows[l].cell as f32 * 2.0 > footprint && inside(&self.windows[l], coord(&self.windows[l], 0.0))) {
            l += 1;
        }
        if l == self.windows.len() {
            return Sun { ground: 1.0, crowns: 1.0 };
        }
        let w0 = &self.windows[l];
        let (u, v) = coord(w0, 0.0);
        let z0 = w0.bilinear(u, v);
        let h0 = p.z.max(z0);
        let bend = REFRACTION_K as f32 / (2.0 * R0 as f32);
        let mut s = START_CELLS * w0.cell as f32;
        let (mut horizon, mut tau, mut own, mut m, mut it) = (-1e3f32, 0.0f32, p.z - z0 > 0.4, MIPS, 0);
        while it < STEPS && l < self.windows.len() {
            it += 1;
            let w = &self.windows[l];
            let c = coord(w, s);
            // on to the coarser window past this one's edge, and where the sun's blur fills its cells
            if !inside(w, c) || (l + 1 < self.windows.len() && radius * s > w.cell as f32) {
                l += 1;
                m = MIPS;
                continue;
            }
            let (cell, b) = (w.cell as f32, (1usize << (2 * m)) as f32);
            let ray = h0 + g * s - bend * s * s;
            let (bx, by) = ((c.0 / b).floor(), (c.1 / b).floor());
            let nb = w.n >> (2 * m);
            let top = if m == 0 { f32::MAX } else { w.z[mip_offset(w.n, m) + by as usize * nb + bx as usize] };
            if ray - radius * s > top {
                // clear of the whole block: on to where the ray leaves it
                let exit = |c: f32, b0: f32, d: f32| if d > 0.0 { ((b0 + 1.0) * b - c) / d } else if d < 0.0 { (b0 * b - c) / d } else { 1e9 };
                let t = exit(c.0, bx, e.x / cell).min(exit(c.1, by, e.y / cell));
                s += t.max(0.0) + 0.02 * cell;
                m = (m + 1).min(MIPS);
                own = false;
            } else if m > 0 {
                m -= 1;
            } else {
                let ds = cell.max(0.5 * radius * s);
                horizon = horizon.max((w.bilinear(c.0, c.1) - h0 + bend * s * s) / s);
                if let Some(&q) = w.plants.get((c.1 + 0.5) as usize * w.n + (c.0 + 0.5) as usize) {
                    let over = ray - w.z[(c.1 + 0.5) as usize * w.n + (c.0 + 0.5) as usize];
                    let (low, high, ext) = ((q & 255) as f32 / TOP_Q, (q >> 8 & 255) as f32 / TOP_Q, (q >> 16 & 255) as f32 / EXT_Q);
                    // share of this step's rise that lies between the lowest and highest leaves
                    let half = 0.5 * (g * ds).max(0.25);
                    let share = ((over + half).min(high) - (over - half).max(low)).max(0.0) / (2.0 * half);
                    own = own && share > 0.0 && s < OWN_CROWN_M;
                    if !own {
                        tau += ext * share * ds * (1.0 + g * g).sqrt();
                    }
                }
                s += ds;
                m = 1;
            }
            if tau > 6.0 {
                l = self.windows.len();
            }
        }
        let y = (g.atan() - horizon.atan()) / radius;
        Sun { ground: crate::horizon::disc_visible_fraction(y as f64) as f32, crowns: (-tau).exp() }
    }
}

// ---------------------------------------------------------------------------------
// GPU side

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct LongUniform {
    /// Camera-relative ECEF to the frame: rows e, n, u; w: the camera's coordinate.
    pub e: [f32; 4],
    pub n: [f32; 4],
    pub u: [f32; 4],
    /// Unit sun in the frame; w: the field's strength (0: off).
    pub sun: [f32; 4],
    /// Per window: corner of cell (0, 0) (m, frame), cell (m), cells a side.
    pub window: [[f32; 4]; 4],
    /// Per window: first word of its heights and of its crowns; z: 1 when it holds crowns.
    pub at: [[u32; 4]; 4],
    /// Camera-relative ECEF to the trees' sun map (its first two rows), whose ground keeps
    /// the crowns' shadows inside it; zero without one.
    pub map_x: [f32; 4],
    pub map_y: [f32; 4],
    /// x: share of the summer foliage, y: the highest top of the field (m, frame).
    pub misc: [f32; 4],
}

/// What a thread builds: windows of one frame, shown together.
struct Built {
    frame: Frame,
    crowns_id: u64,
    windows: Vec<(usize, Arc<Window>)>,
}

/// The field as `lighting.sun` reads it.
pub struct LongShadows {
    ground: GroundFn,
    frame: Option<Frame>,
    /// The windows on the GPU. One that lags behind the camera is still true where it lies.
    windows: [Option<Arc<Window>>; 4],
    crowns: Arc<Vec<Crown>>,
    crowns_id: u64,
    /// Which set of crowns each window holds.
    planted: [u64; 4],
    job: Option<(u64, mpsc::Receiver<Built>)>,
    ticks: u64,
    /// Wait for a started window so that a replay repeats exactly; a live flight shows it when
    /// it is ready.
    pub deterministic: bool,
    strength: f32,
    leaf: f32,
    pub(crate) heights: wgpu::Buffer,
    pub(crate) plants: wgpu::Buffer,
}

fn starts() -> ([u32; 4], [u32; 4], u64, u64) {
    let (mut z, mut p) = (0usize, 0usize);
    let (mut zs, mut ps) = ([0; 4], [0; 4]);
    for (k, (_, n, planted)) in LEVELS.iter().enumerate() {
        (zs[k], ps[k]) = (z as u32, p as u32);
        z += mip_offset(*n, MIPS + 1);
        p += if *planted { n * n } else { 0 };
    }
    (zs, ps, 4 * z as u64, 4 * p as u64)
}

/// Windows `(level, origin)` of `frame`; `old`: windows of the same frame to take ground from.
fn build(frame: Frame, ground: &GroundFn, crowns: &[Crown], crowns_id: u64, want: &[(usize, [i64; 2])], old: &[Option<Arc<Window>>; 4]) -> Built {
    let t = std::time::Instant::now();
    let local: Vec<(Vec3, Crown)> = crowns.iter().map(|c| (frame.local(c.centre).as_vec3(), *c)).collect();
    let windows = want.iter().map(|&(k, origin)| (k, Arc::new(Window::build(&frame, ground, k, origin, &local, old[k].as_deref())))).collect();
    eprintln!("lighting.long_shadow: windows {:?} with {} crowns in {:.0} ms", want.iter().map(|w| w.0).collect::<Vec<_>>(), crowns.len(), t.elapsed().as_secs_f64() * 1e3);
    Built { frame, crowns_id, windows }
}

impl LongShadows {
    pub fn new(gpu: &GpuContext, ground: GroundFn) -> Self {
        let (_, _, z, p) = starts();
        let buf = |label, size| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        Self {
            ground,
            frame: None,
            windows: Default::default(),
            crowns: Default::default(),
            crowns_id: 0,
            planted: [0; 4],
            job: None,
            ticks: 0,
            deterministic: true,
            strength: 0.0,
            leaf: 1.0,
            heights: buf("lighting.long_shadow.heights", z),
            plants: buf("lighting.long_shadow.crowns", p),
        }
    }

    /// The trees changed.
    pub fn set_crowns(&mut self, crowns: Vec<Crown>) {
        self.crowns = Arc::new(crowns);
        self.crowns_id += 1;
    }

    fn show(&mut self, gpu: &GpuContext, b: Built) {
        let (zs, ps, ..) = starts();
        if self.frame.is_none_or(|f| f.anchor != b.frame.anchor) {
            self.windows = Default::default();
        }
        self.frame = Some(b.frame);
        for (k, w) in b.windows {
            gpu.queue.write_buffer(&self.heights, 4 * zs[k] as u64, bytemuck::cast_slice(&w.z));
            if !w.plants.is_empty() {
                gpu.queue.write_buffer(&self.plants, 4 * ps[k] as u64, bytemuck::cast_slice(&w.plants));
            }
            self.planted[k] = b.crowns_id;
            self.windows[k] = Some(w);
        }
    }

    /// Moves the windows after the camera, one at a time on a thread; only a field at start-up is
    /// built in the frame. `height`: the camera over the ground (m); `leaf`: share of the summer
    /// foliage left.
    pub fn update(&mut self, gpu: &GpuContext, camera: DVec3, height: f64, leaf: f32) {
        self.leaf = leaf;
        self.strength = (1.0 - (height - HEIGHT_M[0]) / (HEIGHT_M[1] - HEIGHT_M[0])).clamp(0.0, 1.0) as f32;
        self.ticks += 1;
        if let Some((_, rx)) = self.job.as_ref().filter(|j| self.ticks >= j.0 + APPLY_AFTER) {
            let built = if self.deterministic { rx.recv().map_err(|_| mpsc::TryRecvError::Disconnected) } else { rx.try_recv() };
            match built {
                Ok(b) => {
                    self.job = None;
                    self.show(gpu, b);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    eprintln!("lighting.long_shadow: a window's thread died, trying again");
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.strength <= 0.0 || self.job.is_some() {
            return;
        }
        let same = self.frame.filter(|f| f.local(camera).truncate().length() < ANCHOR_M);
        let frame = same.unwrap_or_else(|| Frame::at(camera));
        let c = frame.local(camera);
        let origin = |k: usize| {
            let (cell, n, _) = LEVELS[k];
            let step = n as i64 / 8;
            [c.x, c.y].map(|v| (v / cell / step as f64).round() as i64 * step - n as i64 / 2)
        };
        let want: Vec<(usize, [i64; 2])> = if same.is_none() {
            (0..4).map(|k| (k, origin(k))).collect()
        } else {
            let stale = |k: &usize| self.windows[*k].as_ref().is_none_or(|w| w.origin != origin(*k)) || (LEVELS[*k].2 && self.planted[*k] != self.crowns_id);
            (0..4).find(stale).map(|k| (k, origin(k))).into_iter().collect()
        };
        if want.is_empty() {
            return;
        }
        let (ground, crowns, id) = (self.ground.clone(), self.crowns.clone(), self.crowns_id);
        let old = if same.is_some() { self.windows.clone() } else { Default::default() };
        if self.frame.is_none() && (self.deterministic || self.ticks < APPLY_AFTER) {
            let b = build(frame, &ground, &crowns, id, &want, &old);
            self.show(gpu, b);
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(build(frame, &ground, &crowns, id, &want, &old));
        });
        self.job = Some((self.ticks, rx));
    }

    /// `map`: the trees' sun map (camera-relative ECEF to clip).
    pub(crate) fn uniform(&self, camera: DVec3, sun: DVec3, map: Option<glam::DMat4>) -> LongUniform {
        let Some(f) = self.frame else { return LongUniform::zeroed() };
        let c = f.local(camera);
        let row = |a: DVec3, w: f64| [a.x as f32, a.y as f32, a.z as f32, w as f32];
        let (zs, ps, ..) = starts();
        let l = f.enu.transpose() * sun;
        let m = map.unwrap_or(glam::DMat4::ZERO).transpose();
        let highest = self.windows.iter().flatten().fold(f32::MIN, |t, w| t.max(w.highest()));
        LongUniform {
            e: row(f.enu.x_axis, c.x),
            n: row(f.enu.y_axis, c.y),
            u: row(f.enu.z_axis, c.z),
            sun: row(l, self.strength as f64),
            window: std::array::from_fn(|k| {
                // no cells: the march passes on to the next window
                self.windows[k].as_ref().map_or([0.0, 0.0, LEVELS[k].0 as f32, 0.0], |w| [(w.origin[0] as f64 * w.cell) as f32, (w.origin[1] as f64 * w.cell) as f32, w.cell as f32, w.n as f32])
            }),
            at: std::array::from_fn(|k| [zs[k], ps[k], LEVELS[k].2 as u32, 0]),
            map_x: m.x_axis.as_vec4().to_array(),
            map_y: m.y_axis.as_vec4().to_array(),
            misc: [self.leaf, highest, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f32 = 0.004_65;

    fn frame() -> Frame {
        Frame::at(geodetic_to_ecef(40.7f64.to_radians(), (-111.86f64).to_radians(), 1300.0))
    }

    /// Ground given in the frame's own coordinates, as the field asks for it.
    fn ground_of(f: impl Fn(f64, f64) -> f64 + Send + Sync + 'static) -> GroundFn {
        let fr = frame();
        Arc::new(move |lat, lon, _| {
            let mut h = 1300.0;
            for _ in 0..4 {
                let p = fr.local(geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h));
                h += f(p.x, p.y) - p.z;
            }
            h
        })
    }

    fn field(g: GroundFn, crowns: &[Crown]) -> Field {
        let fr = frame();
        let local: Vec<_> = crowns.iter().map(|c| (fr.local(c.centre).as_vec3(), *c)).collect();
        let windows = (0..3).map(|k| { let n = LEVELS[k].1 as i64 / 2; Window::build(&fr, &g, k, [-n, -n], &local, None) }).collect();
        Field { frame: fr, windows }
    }

    fn sun(el_deg: f64) -> Vec3 {
        let (el, az) = (el_deg.to_radians(), 292f64.to_radians());
        DVec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin()).as_vec3()
    }

    /// A ridge 200 m high with flanks of `half_m` across the sun's way: its shadow ends where the sun's centre meets the
    /// crest, 200 / tan(el) away, and its edge is as wide as the disc there.
    #[test]
    fn a_ridge_throws_its_shadow_the_right_length() {
        // Flanks of 30 degrees; then a knife edge of 73, whose crest 16 m cells cut by up to
        // 8 m x 200 / 60 = 27 m: a known limit, held so that it does not grow.
        for (el, half_m, tol) in [(5.0, 350.0, 0.03), (8.0, 350.0, 0.03), (12.0, 350.0, 0.03), (5.0, 60.0, 0.15f64)] {
            let l = sun(el);
            let e = l.truncate().normalize();
            // Flat in the frame, so the expected length is plain trigonometry.
            let g = ground_of(move |x, y| 200.0 * (1.0 - ((x * e.x as f64 + y * e.y as f64 - 1500.0) / half_m).abs()).max(0.0));
            let f = field(g, &[]);
            let want = 200.0 / el.to_radians().tan();
            let vis = |d: f64| { let q = e * (1500.0 - d as f32); f.march(q.extend(0.0), l, RADIUS, 1.0).ground };
            let mut half = 0.0;
            let (mut lo, mut hi) = (f64::MAX, 0.0);
            for k in 0..4000 {
                let d = 100.0 + k as f64;
                let v = vis(d);
                if v < 0.5 { half = d; }
                if v > 0.1 && lo == f64::MAX { lo = d; }
                if v < 0.9 { hi = d; }
            }
            // the disc's whole width along the ground: 2 r x distance / sin(el)
            let wide = 2.0 * RADIUS as f64 * want / el.to_radians().sin();
            println!("el {el}, flank {half_m} m: shadow {half:.0} m, expected {want:.0}; edge {:.0} m, disc {wide:.0}", hi - lo);
            assert!((half - want).abs() < tol * want, "el {el}: {half} for {want}");
            assert!(hi - lo > 0.4 * wide && hi - lo < 1.5 * wide, "el {el}: edge {} for {wide}", hi - lo);
        }
    }

    /// A row of 12 m trees at 10 degrees against exact chords through the same ellipsoids.
    #[test]
    fn a_tree_row_matches_exact_rays() {
        let fr = frame();
        let l = sun(10.0);
        let e = l.truncate().normalize();
        let side = glam::Vec2::new(-e.y, e.x);
        let crowns: Vec<Crown> = (-6..=6)
            .map(|k| {
                let q = e * 30.0 + side * (k as f32 * 17.0);
                Crown { centre: fr.anchor + fr.enu * DVec3::new(q.x as f64, q.y as f64, 7.5), radius: 4.0, half_height: 4.5, ext: 0.5 }
            })
            .collect();
        let f = field(ground_of(|_, _| 0.0), &crowns);
        let exact = |p: Vec3| {
            let (mut sum, n) = (0.0f32, 64);
            let (a, b) = (l.any_orthonormal_vector(), l.cross(l.any_orthonormal_vector()));
            for i in 0..n {
                let (r, t) = (((i as f32 + 0.5) / n as f32).sqrt() * RADIUS, i as f32 * 2.399_963);
                let d = (l + (a * t.cos() + b * t.sin()) * r).normalize();
                let mut tau = 0.0;
                for c in &crowns {
                    let k = Vec3::new(1.0 / c.radius, 1.0 / c.radius, 1.0 / c.half_height);
                    let (o, v) = ((p - fr.local(c.centre).as_vec3()) * k, d * k);
                    let (qa, qb, qc) = (v.length_squared(), o.dot(v), o.length_squared() - 1.0);
                    let disc = qb * qb - qa * qc;
                    if disc > 0.0 { tau += c.ext * 2.0 * disc.sqrt() / qa; }
                }
                sum += (-tau).exp();
            }
            sum / n as f32
        };
        let (mut err, mut mean, mut mean_x, mut n) = (0.0, 0.0, 0.0, 0);
        let (mut end, mut end_x) = (0.0f32, 0.0f32);
        for d in 0..160 {
            for s in -30..30 {
                let q = e * (18.0 - d as f32) + side * (s as f32 * 1.0 + 0.3);
                let p = q.extend(0.0);
                let (v, x) = (f.march(p, l, RADIUS, 0.2).crowns, exact(p));
                err += (v - x).abs();
                mean += v;
                mean_x += x;
                if v < 0.5 { end = d as f32 + 12.0; }
                if x < 0.5 { end_x = d as f32 + 12.0; }
                n += 1;
            }
        }
        let n = n as f32;
        println!("tree row at 10 deg: mean error {:.3}, mean {:.3} against {:.3}, shadow ends {end} m out against {end_x}", err / n, mean / n, mean_x / n);
        assert!(err / n < 0.08 && (mean - mean_x).abs() / n < 0.03 && (end - end_x).abs() < 5.0);
    }

    /// Skipping blocks must not skip a blocker: every height under a block's top.
    #[test]
    fn blocks_hold_their_cells() {
        let f = field(ground_of(|x, y| 30.0 * (x / 40.0).sin() * (y / 27.0).cos()), &[]);
        let w = &f.windows[0];
        for k in 0..20_000usize {
            let (u, v) = ((k * 7919 % 102_300) as f32 / 100.0, (k * 104_729 % 102_300) as f32 / 100.0);
            for m in 1..=MIPS {
                let (b, nb) = (1usize << (2 * m), w.n >> (2 * m));
                assert!(w.bilinear(u, v) <= w.z[mip_offset(w.n, m) + v as usize / b * nb + u as usize / b] + 1e-3);
            }
        }
    }
}
