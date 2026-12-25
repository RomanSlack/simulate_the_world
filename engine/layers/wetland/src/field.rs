//! The wet field: 256 m tiles of 4 m texels along the river, built once from the planform.

use half::f16;
use rayon::prelude::*;
use stw_water_rivers::{Rivers, planform::hash01};

pub const TILE_M: f64 = 256.0;
pub const TEXEL_M: f64 = 4.0;
/// Texels per tile side, with one gutter texel on each side.
pub const N: usize = 66;
/// Ground sample spacing (m).
const GROUND_M: f64 = 32.0;

/// One point of the field. Heights are ellipsoidal metres.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wet {
    /// Distance outside the river's waterline (negative in the channel), m.
    pub sd: f32,
    pub river_h: f32,
    /// Width of the bank from the waterline to the plain (m): under 5 m a cut bank, narrow where
    /// it stands and wide where it has slumped; above 9 m the gentle bar inside a bend.
    pub run: f32,
    /// Distance outside still water (negative inside), m.
    pub still: f32,
    pub still_h: f32,
    pub ground: f32,
    /// Emergent plant density, 0 to 1.
    pub marsh: f32,
    /// Wet meadow (sedge) density, 0 to 1.
    pub meadow: f32,
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Wet {
    /// 1 on a cut bank, 0 on a bar.
    pub fn cut(&self) -> f32 {
        1.0 - smooth(5.0, 14.0, self.run)
    }

    /// Width of the bank here: a high one needs more room.
    pub fn width(&self) -> f32 {
        self.run.max(1.2 * (self.ground - self.river_h - 2.2))
    }

    /// Height of the bank at `x` of its width, as a share of the rise to the plain. A standing
    /// bank is one steep scarp; a slumped one has a bench of fallen earth at its foot and the
    /// scarp behind it. Twin of `bank` in shaders/wetland.slang.
    fn bank(&self, x: f32) -> f32 {
        let soft = x * (0.55 + 0.45 * x);
        let run = self.width();
        // Under a bluff only the top 2 m stand; below them the slope lies at its angle of rest.
        let toe = (0.46 * smooth(0.8, 2.4, self.run)).max(1.0 - 2.2 / (self.ground - self.river_h).max(2.2));
        let back = (1.0 - 0.75 / run).max(0.1);
        let steep = toe * (x / back).min(1.0).powf(0.7) + (1.0 - toe) * smooth(back, 1.0, x);
        soft + (steep - soft) * self.cut()
    }

    /// Share of the ground this layer covers with its own plants or keeps bare.
    pub fn cover(&self) -> f32 {
        let cut = self.cut();
        // Turf grows to the lip of a cut bank and comes down a bar.
        // The lip wanders by a metre (face_lump in the shader): no grass where it may be cut away.
        let run = self.width();
        let at = |bar: f32, lip: f32| bar * run + (run + lip - bar * run) * cut;
        let bare = if self.sd > 0.0 { 1.0 - smooth(at(0.3, 0.2), at(0.8, 1.2), self.sd) } else { 0.0 };
        self.marsh.max(self.meadow).max(bare)
    }

    /// Ground after the river, its banks and the basins are cut into the plain, without the
    /// fine lumps the shader adds. Twin of `carve` in shaders/wetland.slang.
    pub fn bed(&self) -> f32 {
        let cut = self.cut();
        let rise = self.ground - self.river_h;
        let river = if self.sd > 0.0 {
            self.river_h + rise * self.bank((self.sd / self.width()).min(1.0))
        } else {
            self.river_h - (-self.sd * (0.16 + 0.34 * cut)).min(1.9)
        };
        let still = if self.still > 0.0 {
            self.still_h + (self.ground - self.still_h) * smooth(0.0, 5.0, self.still)
        } else {
            self.still_h - (-self.still * 0.09).min(0.8)
        };
        self.ground.min(river).min(still)
    }

    fn lerp(a: &Wet, b: &Wet, t: f32) -> Wet {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Wet {
            sd: l(a.sd, b.sd),
            river_h: l(a.river_h, b.river_h),
            run: l(a.run, b.run),
            still: l(a.still, b.still),
            still_h: l(a.still_h, b.still_h),
            ground: l(a.ground, b.ground),
            marsh: l(a.marsh, b.marsh),
            meadow: l(a.meadow, b.meadow),
        }
    }
}

pub struct WetField {
    /// Tile grid origin (tile units of [`TILE_M`] in the river plane) and size.
    pub i0: i32,
    pub j0: i32,
    pub cols: usize,
    pub rows: usize,
    /// Per grid cell: tile number + 1, 0 without wet ground.
    pub slots: Vec<u32>,
    pub base: Vec<f32>,
    pub a: Vec<[f16; 4]>,
    pub b: Vec<[f16; 4]>,
    /// Largest marsh or meadow density per tile, to skip dry ones.
    pub peak: Vec<f32>,
}

pub fn noise(x: f64, y: f64, s: u32) -> f64 {
    // Each seed has its own lattice direction, so octaves do not share the grid's axes.
    let (sin, cos) = (f64::from(s) * 2.4).sin_cos();
    let (x, y) = (x * cos - y * sin, x * sin + y * cos);
    let (i, j) = (x.floor(), y.floor());
    let (f, g) = (x - i, y - j);
    let q = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (q(f), q(g));
    let h = |a: f64, b: f64| hash01(a as i64, b as i64, s);
    let lo = h(i, j) * (1.0 - u) + h(i + 1.0, j) * u;
    let hi = h(i, j + 1.0) * (1.0 - u) + h(i + 1.0, j + 1.0) * u;
    lo * (1.0 - v) + hi * v
}

fn step(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Seg {
    p: [f64; 2],
    q: [f64; 2],
    h: [f64; 2],
    hw: f64,
    bend: f64,
}

impl Seg {
    /// Distance outside the waterline, position along the segment, and whether the point is on its left.
    fn near(&self, e: f64, n: f64) -> (f64, f64, bool) {
        let d = [self.q[0] - self.p[0], self.q[1] - self.p[1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
        let r = [e - self.p[0], n - self.p[1]];
        let t = ((r[0] * d[0] + r[1] * d[1]) / l2).clamp(0.0, 1.0);
        let (x, y) = (r[0] - d[0] * t, r[1] - d[1] * t);
        (x.hypot(y) - self.hw, t, d[0] * r[1] - d[1] * r[0] > 0.0)
    }
}

/// One piece of a cut-off loop.
struct Disc {
    e: f64,
    n: f64,
    w: f64,
    h: f64,
    fill: f64,
}

impl Disc {
    fn near(&self, e: f64, n: f64) -> f64 {
        (self.e - e).hypot(self.n - n) - self.w
    }
}

/// Those of `all` whose distance `d` is within `spread` of the smallest, in the same order.
fn pick<T>(all: &[T], spread: f64, d: impl Fn(&T) -> f64) -> Vec<&T> {
    let d: Vec<f64> = all.iter().map(d).collect();
    let best = d.iter().copied().fold(f64::MAX, f64::min) + spread;
    all.iter().zip(d).filter(|v| v.1 <= best).map(|v| v.0).collect()
}

impl WetField {
    pub fn build(r: &Rivers, ground: &(dyn Fn(f64, f64) -> f64 + Sync)) -> Self {
        let course = &r.natural.course;
        let key = |x: f64| (x / TILE_M).floor() as i32;
        let mut tiles = std::collections::BTreeSet::new();
        for p in course.iter().step_by(12) {
            // The lowest plain floods widely: the river's old delta.
            let reach = 380.0 + 420.0 * step(17_000.0, 23_000.0, p.n);
            for j in key(p.n - reach)..=key(p.n + reach) {
                for i in key(p.e - reach)..=key(p.e + reach) {
                    tiles.insert((i, j));
                }
            }
        }
        let tiles: Vec<(i32, i32)> = tiles.into_iter().collect();
        if tiles.is_empty() {
            return WetField { i0: 0, j0: 0, cols: 1, rows: 1, slots: vec![0], base: vec![], a: vec![], b: vec![], peak: vec![] };
        }
        let i0 = tiles.iter().map(|t| t.0).min().unwrap();
        let j0 = tiles.iter().map(|t| t.1).min().unwrap();
        let cols = (tiles.iter().map(|t| t.0).max().unwrap() - i0 + 1) as usize;
        let rows = (tiles.iter().map(|t| t.1).max().unwrap() - j0 + 1) as usize;
        let mut slots = vec![0u32; cols * rows];
        for (k, t) in tiles.iter().enumerate() {
            slots[(t.1 - j0) as usize * cols + (t.0 - i0) as usize] = k as u32 + 1;
        }
        // River segments bucketed by tile, with everything within 300 m.
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); tiles.len()];
        for (k, p) in course.iter().enumerate() {
            for j in key(p.n - 300.0)..=key(p.n + 300.0) {
                for i in key(p.e - 300.0)..=key(p.e + 300.0) {
                    if i >= i0 && j >= j0 && ((i - i0) as usize) < cols && ((j - j0) as usize) < rows {
                        let s = slots[(j - j0) as usize * cols + (i - i0) as usize];
                        if s > 0 {
                            near[s as usize - 1].push(k as u32);
                        }
                    }
                }
            }
        }
        // An old loop holds level water close under the ground around it, whatever the river has
        // cut down to since. Loops that would climb a bluff or a dyke are left out.
        let loops: Vec<_> = r
            .natural
            .oxbows
            .par_iter()
            .filter_map(|o| {
                let (lo, hi) = o.pts.iter().step_by(4).map(|p| ground(p.0, p.1)).fold((f64::MAX, f64::MIN), |m, g| (m.0.min(g), m.1.max(g)));
                let mut o = o.clone();
                o.h = o.h.max(lo - 0.7);
                (hi - o.h < 2.5).then_some(o)
            })
            .collect();
        // Ground and distance to the river on one 32 m lattice, which neighbouring tiles share.
        const G: usize = 11;
        const PER_TILE: usize = (TILE_M / GROUND_M) as usize;
        let lattice = cols * PER_TILE + 3;
        let point = |ti: i32, tj: i32, k: usize| ((tj - j0) as usize * PER_TILE + k / G) * lattice + (ti - i0) as usize * PER_TILE + k % G;
        let mut wanted = vec![false; lattice * (rows * PER_TILE + 3)];
        for &(ti, tj) in &tiles {
            (0..G * G).for_each(|k| wanted[point(ti, tj, k)] = true);
        }
        let sparse: Vec<_> = course.iter().step_by(8).collect();
        let mut by_tile: std::collections::HashMap<(i32, i32), Vec<(f64, f64)>> = Default::default();
        for c in &sparse {
            by_tile.entry((key(c.e), key(c.n))).or_default().push((c.e, c.n));
        }
        let lattice_at: Vec<(f64, f64)> = wanted
            .par_iter()
            .enumerate()
            .map(|(k, &w)| {
                if !w {
                    return (0.0, 0.0);
                }
                let e = f64::from(i0) * TILE_M + ((k % lattice) as f64 - 1.0) * GROUND_M;
                let n = f64::from(j0) * TILE_M + ((k / lattice) as f64 - 1.0) * GROUND_M;
                // The corridor is at most 800 m wide on each side.
                let mut d = f64::MAX;
                for j in key(n - 800.0)..=key(n + 800.0) {
                    for i in key(e - 800.0)..=key(e + 800.0) {
                        d = by_tile.get(&(i, j)).into_iter().flatten().map(|c| (c.0 - e).hypot(c.1 - n)).fold(d, f64::min);
                    }
                }
                (ground(e, n), d)
            })
            .collect();
        let built: Vec<_> = tiles
            .par_iter()
            .zip(near)
            .map(|(&(ti, tj), near)| {
                let (e0, n0) = (ti as f64 * TILE_M, tj as f64 * TILE_M);
                let segs: Vec<Seg> = near
                    .iter()
                    .filter(|&&k| (k as usize) + 1 < course.len())
                    .map(|&k| {
                        let (a, b) = (&course[k as usize], &course[k as usize + 1]);
                        Seg { p: [a.e, a.n], q: [b.e, b.n], h: [a.h, b.h], hw: 0.5 * (a.half_width + b.half_width), bend: 0.5 * (a.bend + b.bend) }
                    })
                    .collect();
                let mid = [e0 + 128.0, n0 + 128.0];
                let oxbows: Vec<_> = loops.iter().filter(|o| {
                    let c = o.pts[o.pts.len() / 2];
                    (c.0 - mid[0]).abs().max((c.1 - mid[1]).abs()) < 480.0
                }).collect();
                let near_h = sparse.iter().min_by(|a, b| (a.e - mid[0]).hypot(a.n - mid[1]).total_cmp(&(b.e - mid[0]).hypot(b.n - mid[1]))).unwrap().h;
                let at_lattice: [(f64, f64); G * G] = std::array::from_fn(|k| lattice_at[point(ti, tj, k)]);
                let g = at_lattice.map(|v| v.0);
                let grid = |g: &[f64], e: f64, n: f64| {
                    let (x, y) = ((e - e0) / GROUND_M + 1.0, (n - n0) / GROUND_M + 1.0);
                    let (i, j) = ((x.floor() as usize).min(G - 2), (y.floor() as usize).min(G - 2));
                    let (f, h) = (x - i as f64, y - j as f64);
                    let at = |i: usize, j: usize| g[j * G + i];
                    (at(i, j) * (1.0 - f) + at(i + 1, j) * f) * (1.0 - h) + (at(i, j + 1) * (1.0 - f) + at(i + 1, j + 1) * f) * h
                };
                // Share of basins left toward the edge of the mapped corridor.
                let reach = 380.0 + 420.0 * step(17_000.0, 23_000.0, mid[1]);
                let edge = at_lattice.map(|v| step(0.55 * reach, reach - 40.0, v.1));
                // Basins need level ground: none on dykes, terrace risers and bluffs.
                let level: Vec<f64> = (0..G * G)
                    .map(|k| {
                        let (i, j) = (k % G, k / G);
                        let around = (j.saturating_sub(1)..=(j + 1).min(G - 1)).flat_map(|j| (i.saturating_sub(1)..=(i + 1).min(G - 1)).map(move |i| j * G + i));
                        let (lo, hi) = around.fold((f64::MAX, f64::MIN), |m, k| (m.0.min(g[k]), m.1.max(g[k])));
                        step(0.5, 1.4, hi - lo)
                    })
                    .collect();
                let edge: Vec<f64> = edge.iter().zip(&level).map(|(a, b)| a.max(*b)).collect();
                let base = near_h.floor();
                // Only what can be nearest somewhere in a block of 11 x 11 texels is looked at there.
                const B: usize = 11;
                let half = (B / 2) as f64 * TEXEL_M;
                let discs: Vec<Disc> = oxbows.iter().flat_map(|o| o.pts.iter().map(|&(e, n, w)| Disc { e, n, w, h: o.h, fill: o.fill })).collect();
                let blocks: Vec<(Vec<&Seg>, Vec<&Disc>)> = (0..(N / B) * (N / B))
                    .map(|k| {
                        let c = |i: usize| ((i * B + B / 2) as f64 - 0.5) * TEXEL_M;
                        let (e, n) = (e0 + c(k % (N / B)), n0 + c(k / (N / B)));
                        let spread = 2.0 * half * std::f64::consts::SQRT_2 + 0.01;
                        (pick(&segs, spread, |s| s.near(e, n).0), pick(&discs, spread, |o| o.near(e, n)))
                    })
                    .collect();
                let mut a = Vec::with_capacity(N * N);
                let mut b = Vec::with_capacity(N * N);
                let mut peak = 0.0f32;
                for y in 0..N {
                    for x in 0..N {
                        let e = e0 + (x as f64 - 0.5) * TEXEL_M;
                        let n = n0 + (y as f64 - 0.5) * TEXEL_M;
                        let (segs, discs) = &blocks[y / B * (N / B) + x / B];
                        let w = evaluate(e, n, segs, discs, near_h, grid(&g, e, n), grid(&edge, e, n));
                        peak = peak.max(w.marsh).max(w.meadow);
                        let f = f16::from_f32;
                        let rel = |h: f32| f((f64::from(h) - base) as f32);
                        a.push([f(w.sd), rel(w.river_h), f(w.run), f(w.still)]);
                        b.push([rel(w.still_h), rel(w.ground), f(w.marsh), f(w.meadow)]);
                    }
                }
                (base as f32, a, b, peak)
            })
            .collect();
        let mut out = WetField { i0, j0, cols, rows, slots, base: vec![], a: vec![], b: vec![], peak: vec![] };
        for (base, a, b, peak) in built {
            out.base.push(base);
            out.a.extend(a);
            out.b.extend(b);
            out.peak.push(peak);
        }
        out
    }

    fn slot(&self, e: f64, n: f64) -> Option<usize> {
        let (i, j) = ((e / TILE_M).floor() as i32 - self.i0, (n / TILE_M).floor() as i32 - self.j0);
        if i < 0 || j < 0 || i as usize >= self.cols || j as usize >= self.rows {
            return None;
        }
        (self.slots[j as usize * self.cols + i as usize] as usize).checked_sub(1)
    }

    pub fn peak_at(&self, e: f64, n: f64) -> f32 {
        self.slot(e, n).map_or(0.0, |s| self.peak[s])
    }

    /// Bilinear sample, the CPU twin of `field_at` in shaders/wetland.slang.
    pub fn at(&self, e: f64, n: f64) -> Option<Wet> {
        let s = self.slot(e, n)?;
        let x = (e - (e / TILE_M).floor() * TILE_M) / TEXEL_M + 0.5;
        let y = (n - (n / TILE_M).floor() * TILE_M) / TEXEL_M + 0.5;
        let (i, j) = ((x as usize).min(N - 2), (y as usize).min(N - 2));
        let get = |i: usize, j: usize| {
            let k = s * N * N + j * N + i;
            let (a, b, h) = (self.a[k], self.b[k], self.base[s]);
            let v = |f: f16| f.to_f32();
            Wet { sd: v(a[0]), river_h: v(a[1]) + h, run: v(a[2]), still: v(a[3]), still_h: v(b[0]) + h, ground: v(b[1]) + h, marsh: v(b[2]), meadow: v(b[3]) }
        };
        let (f, g) = ((x - i as f64) as f32, (y - j as f64) as f32);
        Some(Wet::lerp(&Wet::lerp(&get(i, j), &get(i + 1, j), f), &Wet::lerp(&get(i, j + 1), &get(i + 1, j + 1), f), g))
    }
}

fn evaluate(e: f64, n: f64, segs: &[&Seg], discs: &[&Disc], near_h: f64, ground: f64, edge: f64) -> Wet {
    let (mut sd, mut river_h, mut bend) = (300.0f64, near_h, 0.0f64);
    for s in segs {
        let (v, t, left) = s.near(e, n);
        if v < sd {
            sd = v;
            river_h = s.h[0] + (s.h[1] - s.h[0]) * t;
            // A left turn puts its cut bank on the right.
            bend = if left { -s.bend } else { s.bend };
        }
    }
    // A cut bank fails in bites: long stretches stand, others have slid back over their own foot.
    let bite = 0.62 * noise(e / 17.0, n / 17.0, 955) + 0.38 * noise(e / 8.5, n / 8.5, 957);
    let stand = 1.2 + 3.1 * step(0.44, 0.66, bite);
    let bar = 9.0 + 95.0 * (-bend).clamp(0.0, 0.3);
    let run = bar + (stand - bar) * step(-0.14, 0.03, bend);
    let fbm = |l: f64, s: u32| 0.62 * noise(e / l, n / l, s) + 0.38 * noise(e / l * 2.3 + 7.1, n / l * 2.3 - 3.7, s + 1);
    // Cut-off loops.
    let (mut still, mut still_h, mut fill) = (300.0f64, ground - 0.35, 0.0f64);
    for o in discs {
        let v = o.near(e, n);
        if v < still {
            (still, still_h, fill) = (v, o.h, o.fill);
        }
    }
    // A loop ends where the ground climbs out of the flood plain.
    still += 12.0 * (ground - still_h - 1.8).max(0.0);
    still_h = still_h.min(ground - 0.25);
    // Backswamp basins: rare up the valley, half of the ground by the lake.
    let north = step(9_000.0, 24_000.0, n);
    let cover = fbm(150.0, 961) + 0.14 * (noise(e / 31.0, n / 31.0, 963) - 0.5);
    // Only on the flood plain: a basin on a bluff would be a sloping pool.
    let dry = 60.0 * step(1.9, 3.0, ground - river_h);
    let basin = ((0.71 - 0.20 * north) + 0.5 * edge - cover) * 95.0 + 16.0 * step(30.0, 0.0, sd) + dry;
    if basin < still {
        // Join the two waters where a loop crosses a basin.
        let t = step(-6.0, 6.0, still - basin);
        still_h += (ground - 0.33 - still_h) * t;
        fill += (0.35 + 0.65 * noise(e / 60.0, n / 60.0, 965) - fill) * t;
        still = basin;
    }
    // Ragged shoreline.
    still += 2.6 * (noise(e / 9.0, n / 9.0, 967) - 0.5) + 4.0 * (noise(e / 27.0, n / 27.0, 968) - 0.5);
    let patch = fbm(17.0, 971);
    let gap = noise(e / 46.0, n / 46.0, 973);
    // Emergent plants root from the wet margin out to a depth of about 0.7 m; a loop that
    // has silted up is covered all over, with a few pools left.
    let width = 2.0 + 6.5 * gap + 60.0 * step(0.60, 0.85, fill);
    let fringe = step(2.2, -0.6, still) * step(-width - 3.0, -width + 2.0, still);
    let pools = 1.0 - step(0.54, 0.72, 0.6 * noise(e / 21.0, n / 21.0, 975) + 0.4 * noise(e / 9.0, n / 9.0, 976)) * step(0.0, -7.0, still);
    let mut marsh = fringe * step(-0.5, 2.0, sd) * pools * step(0.22, 0.42, patch);
    // Quiet water on the inside of bends carries a narrow broken fringe.
    let slack = step(0.03, 0.12, -bend) * step(0.50, 0.62, noise(e / 38.0, n / 38.0, 977));
    marsh = marsh.max(slack * step(-3.4, -1.6, sd) * step(1.6, 0.4, sd) * step(0.25, 0.5, patch));
    // Sedge meadow on the damp ground around still water and behind the river's bars.
    let damp = step(16.0, 1.0, still).max(0.6 * step(26.0, 9.0, sd) * step(3.0, 7.0, sd));
    let meadow = damp * step(-0.4, 1.6, still) * step(0.8, 3.0, sd) * step(0.25, 0.5, fbm(12.0, 981)) * (1.0 - marsh);
    Wet {
        sd: sd as f32,
        river_h: river_h as f32,
        run: run as f32,
        still: still.clamp(-300.0, 300.0) as f32,
        still_h: still_h as f32,
        ground: ground as f32,
        marsh: marsh as f32,
        meadow: meadow as f32,
    }
}
