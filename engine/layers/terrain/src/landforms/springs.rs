//! Wet meadows, seeps and beaver ponds (form-springs, stream 31). Measurements, sources, limits and
//! failed tries: docs/research/landforms/springs.md.
//!
//! Two parts, because they obey different rules:
//! * [`raw`] is the ground of wet valley floors: islands of turf between small sunken channels, over
//!   low swells. It is relief like every other landform.
//! * [`Dam`] is a beaver pond, a thing with one water level. Its ground is an absolute height, so it
//!   goes in last, after the cell means are taken out: a bump of 10 cm would drown the dam.
#![allow(dead_code)]
#[path = "site.rs"]
mod site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 31 * 256;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a wave (m) that a page lacks whose half-power wavelength is `half` (band-30-10, held.rs).
fn lacks(wave: f32, half: f32) -> f32 {
    let r = (wave / half) * (wave / half);
    1.0 / (1.0 + r * r).sqrt()
}
/// Outside the lidar: level-19 pages from 30 m radar.
const HALF: f32 = 80.0;

/// Two smooth noises, about -1 to 1, zero on the corners of the cells of `level` with a hashed tilt there
/// (gradient noise: value noise showed its grid in the hillshade), and their gradients per metre
/// (east, north).
fn noise(s: &Site, seed: [u32; 4], level: u32) -> [[f32; 3]; 2] {
    let (ci, cj) = s.cell(level);
    let p = s.uv(level);
    let w = p.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let dw = p.map(|t| 30.0 * t * t * (1.0 - t) * (1.0 - t));
    let at = |a, b| hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM).map(|x| 4.0 * unit(x) - 2.0);
    let c = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
    // Metres per cell, inverted, turns the slope per cell into a slope per metre.
    let m = s.metric;
    let k = (level as f32 - site::COARSE as f32).exp2() / (m[0][0] * m[1][1] - m[0][1] * m[1][0]);
    std::array::from_fn(|q| {
        let v: [f32; 4] = std::array::from_fn(|n| c[n][2 * q] * (p[0] - (n & 1) as f32) + c[n][2 * q + 1] * (p[1] - (n >> 1) as f32));
        let mix = |x: [f32; 4]| { let (a, b) = (x[0] + (x[1] - x[0]) * w[0], x[2] + (x[3] - x[2]) * w[0]); a + (b - a) * w[1] };
        let du = mix(c.map(|c| c[2 * q])) + ((v[1] - v[0]) * (1.0 - w[1]) + (v[3] - v[2]) * w[1]) * dw[0];
        let dv = mix(c.map(|c| c[2 * q + 1])) + ((v[2] - v[0]) * (1.0 - w[0]) + (v[3] - v[1]) * w[0]) * dw[1];
        [mix(v), k * (du * m[1][1] - dv * m[0][1]), k * (dv * m[0][0] - du * m[1][0])]
    })
}

/// Channels run where a noise is zero: they wind, close round islands and never end in the open. Answers
/// the distance to the nearest one, m, and the cut, 0 to 1. One along the fall carries the water and is
/// deeper than one across it.
fn thread(n: [f32; 3], down: [f32; 2], width: f32) -> (f32, f32) {
    let steep = n[1].hypot(n[2]);
    let x = n[0].abs() / (steep + 0.02);
    let across = (n[1] * down[0] + n[2] * down[1]) / (steep + 1e-4);
    let t = (x / width).min(1.0);
    (x, (1.0 - t * t) * (1.0 - t * t) * (1.0 - 0.5 * across * across))
}

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] { std::array::from_fn(|q| a[q] + k * b[q]) }

/// Heights of the swells and lumps by level 19 to 23, m, and depth and half width of the large and the
/// small channels, m, fit on the `fit` windows.
const SWELL: [f32; 5] = [0.50, 0.10, 0.102, 0.064, 0.028];
const CUT: [[f32; 2]; 2] = [[0.80, 2.7], [0.30, 1.6]];
/// Depth, m, of the wide hollow, 24 m across, that a large channel lies in.
const HOLLOW: f32 = 0.85;

/// How rough wet ground is here, 1 on a mountain valley floor. The still ground of old lake beds is
/// ten to twenty times smoother; it gains with slope, because only moving water cuts.
fn strength(s: &Site) -> f32 {
    let g = s.slope();
    match s.ground {
        Ground::LakeBeds | Ground::Playa | Ground::Sand => 0.05 + 0.15 * smooth(0.002, 0.03, g),
        _ => 0.05 + 0.95 * smooth(0.0, 0.02, g),
    }
}

/// Height added to a wet valley floor, m, before the cell mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, HALF) }

/// The same over a page that already holds waves longer than `half` m.
pub fn raw_at(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    let down = s.down();
    let cell = s.metric[0][0].hypot(s.metric[0][1]);
    let wide = noise(s, seed, 18)[0];
    let n: [_; 5] = std::array::from_fn(|k| noise(s, seed, 19 + k as u32));
    let page = |k: usize| lacks(cell / (1 << k) as f32, half);
    // Finer noise makes the channels wind.
    let (far, large) = thread(add(add(wide, n[0][0], 0.35), n[1][0], 0.16), down, CUT[0][1]);
    let (near, small) = thread(add(add(n[0][1], n[1][1], 0.35), n[2][1], 0.12), down, CUT[1][1]);
    // Rougher and quieter floors take turns every 100 to 200 m: the middle half of the windows spans a
    // factor of 2. On the quiet ones the channels run out.
    let place = noise(s, seed, 16);
    let run = smooth(-0.25, 0.3, place[1][0]);
    // Broken ground lies along the channels, smooth lawns between them.
    let broken = run / (1.0 + (far / 9.0) * (far / 9.0));
    let small = small * smooth(0.15, 0.6, broken);
    let fine = 0.42 + 1.0 * broken + 0.4 / (1.0 + near * near);
    let t = (far / 12.0).min(1.0);
    let swell = SWELL[0] * n[0][0][0] * page(0) + SWELL[1] * n[1][0][0] * page(1) 
        // Less its usual share of the ground, or the cell mean would have to lift the whole floor.
        - HOLLOW * run * ((1.0 - t * t) * (1.0 - t * t) - 0.35) * page(0);
    let cut = (CUT[0][0] * run * large * page(2)).max(CUT[1][0] * small * page(3));
    let lumps = SWELL[2] * n[2][0][0] * page(2) + SWELL[3] * n[3][0][0] * page(3) + SWELL[4] * n[4][0][0] * page(4);
    let p = place[0][0].clamp(-1.0, 1.0);
    strength(s) * (swell * (1.0 + 0.3 * p) + (fine * lumps - cut) * (1.0 + 0.6 * p))
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

/// How much a place is a wet valley floor: gentle, a few metres above its creek, no bare rock.
pub fn weight(s: &Site) -> f32 {
    let g = s.slope();
    let dry = match s.ground { Ground::Sand | Ground::Playa => 0.0, _ => 1.0 };
    dry * (1.0 - smooth(0.10, 0.18, g)) * (1.0 - smooth(1.5, 4.0, s.above_channel)) * (1.0 - smooth(0.05, 0.2, s.rock))
        // Only the ground that its creek can keep wet: a crest or a dry plain has no water of its own.
        * smooth(-0.004, -0.001, s.curv[1])
}

/// A beaver dam and its pond. The caller places it on a creek line and gives the coarse ground there.
#[derive(Clone, Copy, Debug)]
pub struct Dam {
    pub face: u8,
    /// Level-31 cell of the middle of the crest.
    pub i: u32,
    pub j: u32,
    /// Unit vector down the valley (east, north).
    pub down: [f32; 2],
    /// Deepest water, m; half the length of the dam, m; length of the pond up the valley, m.
    pub depth: f32,
    pub half: f32,
    pub back: f32,
    /// The water surface, metres above sea level: the one number the water must be drawn at.
    pub level: f32,
    pub seed: [u32; 4],
}

/// Top of the dam over the water, m, its width, m (two cells of a level-23 page, or it leaks), and the
/// fall of its front, m per m.
const FREEBOARD: f32 = 0.12;
const CREST: f32 = 2.5;
const FRONT: f32 = 0.7;

/// Four words to one normal draw (the sum of four even draws).
fn normal(w: [u32; 4]) -> f32 { (w.iter().map(|&x| unit(x)).sum::<f32>() - 2.0) * 1.732 }

/// Depth and half length of dam `n` on creek `chain`, m, after 21 ponds at Logan, Utah. One dam in seven
/// is a primary one, half as deep again: it holds the lodge.
pub fn size(seed: [u32; 4], chain: u32, n: u32) -> (f32, f32) {
    let a = normal(hash(seed, 0, 0, chain, n, STREAM + 1));
    let b = normal(hash(seed, 0, 0, chain, n, STREAM + 2));
    let main = if hash(seed, 0, 0, chain, n, STREAM + 3)[0] % 20 < 3 { 1.5 } else { 1.0 };
    ((0.56 * main * (0.42 * a).exp()).min(1.8), (6.3 * main * (0.5 * a + 0.75 * b).exp()).clamp(2.5, 45.0))
}

impl Dam {
    /// `at` is the coarse ground on the creek line, `room` the half width of the valley floor, m. `n`
    /// counts dams along the creek. `None` where the creek is too steep or the floor too narrow.
    pub fn new(at: &Site, seed: [u32; 4], chain: u32, n: u32, room: f32) -> Option<Dam> {
        let (mut depth, half) = size(seed, chain, n);
        let slope = at.slope();
        // Height fades out by slope and room, so no float switches a full-sized dam on or off.
        depth *= (1.0 - smooth(0.12, 0.2, slope)) * smooth(1.5, 4.0, room);
        if depth < 0.15 { return None; }
        let half = half.min(room);
        let back = (depth / slope.max(1e-3)).min(4.0 * half).clamp(3.0, 60.0);
        let mut d = Dam { face: at.face, i: at.i >> 1, j: at.j >> 1, down: at.down(), depth, half, back, level: 0.0, seed };
        // Raise the water until dam and pond hold as much ground as they take: the mean stays.
        let sum = |level: f32| {
            let (mut t, m) = (0.0, 48);
            let (x0, x1, y1) = (-CREST - 3.0 * depth - 2.0, back + 6.0, half + CREST + 3.0 * depth + 2.0);
            for a in 0..m { for b in 0..m {
                let u = x0 + (x1 - x0) * (a as f32 + 0.5) / m as f32;
                let v = y1 * (2.0 * (b as f32 + 0.5) / m as f32 - 1.0);
                let plane = slope * u;
                t += d.shape(u, v, 0.0, plane - level) + level - plane;
            } }
            t
        };
        let (mut lo, mut hi) = (0.0, slope * back + depth);
        for _ in 0..14 {
            let mid = 0.5 * (lo + hi);
            if sum(mid) > 0.0 { hi = mid } else { lo = mid }
        }
        d.level = at.elev + 0.5 * (lo + hi);
        Some(d)
    }
    /// Metres up the valley from the crest, and across, of a place, bent a little so that no shore is a
    /// drawn curve; and the unevenness of the crest, 0 to 1.
    fn local(&self, s: &Site) -> [f32; 3] {
        let d = s.from_cell(31, self.i, self.j);
        let [a, b] = noise(s, self.seed, 20);
        let k = (0.12 * self.half.min(self.back)).min(1.2);
        [k * a[0] - (d[0] * self.down[0] + d[1] * self.down[1]), k * b[0] + d[1] * self.down[0] - d[0] * self.down[1], a[0] * a[0]]
    }
    /// Metres inside the shoreline (negative outside), and 0 to 1 from the shore to the deepest place.
    fn shore(&self, u: f32, v: f32) -> (f32, f32) {
        let y = v / self.half;
        let e = 1.0 - u / self.back - y * y;
        let g = (1.0 / self.back).hypot(2.0 * y / self.half);
        // The dam bows down the valley in its middle.
        let inside = (e / g).min(u + 0.2 * self.half * (1.0 - y * y).max(-3.0));
        // Far away the first two guess too near: the box around the pond is a safe bound.
        (inside.min(self.back - u).min(self.half - v.abs()), e.clamp(0.0, 1.0))
    }
    /// Ground over the water level, m, where the ground without the pond is `natural` over it.
    fn shape(&self, u: f32, v: f32, rough: f32, natural: f32) -> f32 {
        let (inside, e) = self.shore(u, v);
        if inside > 0.0 {
            // e^1.4 gives the median depth-area curve of 40 surveyed ponds (p = 0.91).
            return -(self.depth * e.powf(1.4)).min(0.8 * inside);
        }
        let out = -inside;
        let lip = (FREEBOARD + 0.2 * rough) * (out / 0.3).min(1.0);
        natural.clamp(lip - FRONT * (out - CREST).max(0.0), lip + 0.5 * out)
    }
    /// Ground at a place, metres above sea level, where it would be `natural` without the pond.
    pub fn ground(&self, s: &Site, natural: f32) -> f32 {
        let [u, v, rough] = self.local(s);
        self.level + self.shape(u, v, rough, natural - self.level)
    }
    /// Water depth at a place, m, 0 on land. The surface is at `level` everywhere.
    pub fn water(&self, s: &Site) -> f32 {
        let [u, v, _] = self.local(s);
        if self.shore(u, v).0 > 0.0 { -self.shape(u, v, 0.0, 0.0) } else { 0.0 }
    }
    /// No ground is changed farther than this from the crest, m, if the natural ground stays within
    /// 2 m of the slope it was built on.
    pub fn reach(&self) -> f32 { self.back.hypot(self.half) + CREST + 3.0 * self.depth + 9.0 }
}

/// Metres of creek that hold one dam complex or none.
pub const BLOCK: f32 = 512.0;

/// The dams of block `k` of a creek. `walk` gives the coarse ground on the creek line, `m` metres up the
/// creek from its mouth, and the half width of the valley floor there, m; `None` past its source. A
/// quarter of the blocks (estimate) is lived in; a complex has 1 to 14 dams, on average about 5.
pub fn complex(seed: [u32; 4], chain: u32, k: u32, walk: impl Fn(f32) -> Option<(Site, f32)>) -> Vec<Dam> {
    let w = hash(seed, 0, 1, chain, k, STREAM + 4);
    let mut out = vec![];
    if w[0] % 4 != 0 { return out; }
    const COUNT: [u32; 16] = [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 8, 10, 14];
    let mut m = 0.4 * BLOCK * unit(w[2]);
    for q in 0..COUNT[w[1] as usize % 16] {
        // The last pond ends inside the block, so complexes never meet.
        let Some((at, room)) = walk(k as f32 * BLOCK + m).filter(|_| m < BLOCK - 70.0) else { break };
        let gap = 4.0 + 16.0 * unit(hash(seed, 0, 1, chain, k << 4 | q, STREAM + 5)[0]);
        if let Some(d) = Dam::new(&at, seed, chain, k << 4 | q, room) {
            m += d.back + d.depth * 3.0 + CREST;
            out.push(d);
        }
        m += gap;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [1, 2, 3, 4];
    fn floor(x: f64, y: f64, g: f32) -> Site { Site { above_channel: 1.0, ..Site::flat(x, y, [g * 0.6, g * 0.8], Ground::Colluvium) } }

    /// 128 m of generator on a plane at 1 m, as lidar cells; the middle 64 m less a Catmull-Rom surface
    /// through its 32 m means, exactly as docs/research/landforms/springs.md measures the lidar.
    fn window(n: u32, g: f32, ground: Ground) -> (Vec<f32>, Vec<f32>) {
        let (ox, oy) = (f64::from(n % 7) * 900.0 + 13.0, f64::from(n / 7) * 1100.0 + 5.0);
        let mut h = vec![0.0f32; 128 * 128];
        for y in 0..128 { for x in 0..128 {
            let mut t = 0.0;
            for k in 0..4 {
                let (px, py) = (x as f64 + 0.25 + 0.5 * f64::from(k & 1), y as f64 + 0.25 + 0.5 * f64::from(k >> 1));
                let mut s = floor(ox + px, oy + py, g);
                s.ground = ground;
                t += raw(&s, SEED) / 4.0 + g * (0.6 * px + 0.8 * py) as f32 / 4.0;
            }
            h[y * 128 + x] = t;
        } }
        let mut b = [[0.0f32; 4]; 4];
        for y in 0..128 { for x in 0..128 { b[y / 32][x / 32] += h[y * 128 + x] / 1024.0; } }
        let w = |t: f32| [-0.5 * t + t * t - 0.5 * t * t * t, 1.0 - 2.5 * t * t + 1.5 * t * t * t, 0.5 * t + 2.0 * t * t - 1.5 * t * t * t, -0.5 * t * t + 0.5 * t * t * t];
        let row = |k: usize| { let t = (k as f32 + 0.5) / 32.0 + 0.5; let i = t.floor(); let mut m = [0.0f32; 4];
            for (q, v) in w(t - i).iter().enumerate() { m[(i as i32 - 1 + q as i32).clamp(0, 3) as usize] += v; } m };
        let (mut d, mut mid) = (vec![], vec![]);
        for y in 0..64 { for x in 0..64 {
            let (a, c) = (row(y), row(x));
            let coarse: f32 = (0..16).map(|k| a[k / 4] * b[k / 4][k % 4] * c[k % 4]).sum();
            let v = h[(y + 32) * 128 + x + 32];
            mid.push(v);
            d.push(v - coarse);
        } }
        (d, mid)
    }
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); v[v.len() / 2] }
    fn numbers(g: f32, ground: Ground) -> ([f32; 5], [f32; 6]) {
        let w: Vec<_> = (0..21).map(|n| window(n, g, ground)).collect();
        (std::array::from_fn(|k| median(w.iter().map(|w| stats::octaves(&w.0, 64)[k]).collect())),
         std::array::from_fn(|k| median(w.iter().map(|w| stats::slopes(&w.1, 64, 1.0)[k]).collect())))
    }
    fn close(name: &str, got: &[f32], want: &[f32], margin: f32) {
        println!("{name}: got {got:.3?} want {want:.3?}");
        for (g, w) in got.iter().zip(want) { assert!((g / w).ln().abs() < (1.0 + margin).ln(), "{name}: {g} against {w}"); }
    }
    /// Medians of 19 test windows (64 m) of valley floors 0.03 to 0.06 steep, UTM 12 N 441 to 450 km E,
    /// 4498 to 4500 km N, 2100 to 2600 m. Margin 25%, set beforehand: the middle half of those windows
    /// spans -30% to +40%, and the medians of fit and test differ by up to 15%.
    #[test]
    fn mountain_floors_like_the_test_windows() {
        let (o, s) = numbers(0.045, Ground::Colluvium);
        println!("octaves {o:.3?} slopes {s:.1?}");
        // The fifth octave, waves of 32 to 64 m (0.315 m in the lidar), is the coarse level's, not ours.
        close("octaves", &o[..4], &[0.074, 0.126, 0.181, 0.241], 0.25);
        close("slopes", &s[1..5], &[3.0, 5.2, 8.8, 13.5], 0.25);
    }
    /// Upper quartiles of 155 test windows (medians .010 .009 .008 .009 .010 m) under 0.004 steep on the bed of Lake Bonneville by Utah Lake, 422 to
    /// 426 km E, 4430 to 4435 km N. The lidar's own noise is about 0.01 m, so only an upper bound.
    #[test]
    fn old_lake_beds_stay_smooth() {
        let (o, _) = numbers(0.002, Ground::LakeBeds);
        println!("lake bed {o:.4?}");
        for (g, w) in o.iter().zip([0.012, 0.013, 0.013, 0.016, 0.020]) { assert!(*g < w); }
    }
    #[test]
    fn mean_is_kept_and_edges_join() {
        for c in 0..10 {
            let at = |x: f64, y: f64| relief(&floor(f64::from(c) * 32.0 + x, y, 0.045), SEED).dh;
            let mut m = 0.0;
            for k in 0..1024 { m += at(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5) / 1024.0; }
            // landform-contract's bound: 64 samples see the mean to about a tenth of the rms (0.35 m here).
            assert!(m.abs() < 0.055, "cell {c}: {m}");
            for y in 0..32 { let y = f64::from(y) + 0.3; assert!((at(31.9995, y) - at(32.0005, y)).abs() < 0.003); }
        }
    }
    #[test]
    fn gradient_is_the_slope_of_the_noise() {
        let s = Site { metric: [[33.0, 4.0], [-7.0, 36.0]], ..floor(700.3, 911.7, 0.05) };
        let g = noise(&s, SEED, 20);
        for (di, dj) in [(16, 0), (0, 16)] {
            let (x, y) = ((33.0 * di as f32 - 7.0 * dj as f32) / 16384.0, (4.0 * di as f32 + 36.0 * dj as f32) / 16384.0);
            let (b, a) = (noise(&s.moved(di, dj), SEED, 20), noise(&s.moved(-di, -dj), SEED, 20));
            for q in 0..2 {
                let (got, want) = (b[q][0] - a[q][0], 2.0 * (g[q][1] * x + g[q][2] * y));
                assert!((got - want).abs() < 0.03 * want.abs() + 2e-6, "{got} {want}");
            }
        }
    }
    /// Real field values from form-place, docs/research/landforms/fields.md: slope, across, above, rock.
    #[test]
    fn belongs_on_wet_floors_only() {
        let w = |g: f32, across: f32, above: f32, rock: f32| weight(&Site { grad: [g, 0.0], curv: [0.0, across], above_channel: above, rock, ..floor(0.0, 0.0, 0.0) });
        assert!(w(0.098, 0.00255, 0.2, 0.0) > 0.9, "floor of a glacial trough");
        assert!(w(0.082, 0.00073, 1.0, 0.0) > 0.9, "cirque floor beside a lake");
        for (name, v) in [("gully line", w(0.389, 0.0179, 0.8, 0.013)), ("talus cone", w(0.411, -0.00089, 15.6, 0.001)), ("debris-flow cone", w(0.224, 0.00102, 1.4, 0.0)),
            ("soil slope", w(0.551, -0.00096, 74.4, 0.0)), ("terrace tread", w(0.054, 0.00014, 20.4, 0.0)), ("crest", w(0.704, -0.00673, 399.0, 0.222))] { assert!(v < 0.02, "{name}: {v}"); }
    }

    fn dams() -> impl Iterator<Item = (Site, f32, Dam)> {
        (0..200u32).filter_map(|n| {
            let g = [0.01, 0.025, 0.05, 0.08][n as usize % 4];
            let at = floor(f64::from(n) * 211.0 + 16.0, 4000.0, g);
            Dam::new(&at, SEED, 77, n, 30.0).map(|d| (at, g, d))
        })
    }
    /// Pages of level 23: 1.1 m cells. Water at `level` may not find a way out through the cells, on
    /// ground with the relief of [`raw`], nor may any dry cell lie under it by the shore.
    #[test]
    fn dams_hold_level_water() {
        let mut count = 0;
        for (at, _, d) in dams() {
            let r = (d.reach() / 1.1) as i32 + 3;
            let w = (2 * r + 1) as usize;
            let k = (1.1 / 32.0 * 16384.0) as i32;
            let (mut h, mut wet) = (vec![0.0f32; w * w], vec![false; w * w]);
            for b in -r..=r { for a in -r..=r {
                let s = at.moved(a * k, b * k);
                let c = ((b + r) as usize) * w + (a + r) as usize;
                h[c] = d.ground(&s, s.elev + raw(&s, SEED));
                wet[c] = d.water(&s) > 0.0;
                if wet[c] { assert!((h[c] + d.water(&s) - d.level).abs() < 1e-3); }
            } }
            let mut stack: Vec<usize> = (0..w * w).filter(|&c| wet[c]).collect();
            let start = stack.len();
            let mut seen = wet.clone();
            while let Some(c) = stack.pop() {
                let (x, y) = (c % w, c / w);
                assert!(x > 0 && y > 0 && x < w - 1 && y < w - 1, "water runs out of {d:?} natural slope {}", at.slope());
                for q in [c - 1, c + 1, c - w, c + w, c - w - 1, c - w + 1, c + w - 1, c + w + 1] {
                    if !seen[q] && h[q] < d.level - 1e-3 { seen[q] = true; stack.push(q); }
                }
            }
            let all = seen.iter().filter(|&&v| v).count();
            assert!(all <= start + start / 50 + 1, "{start} cells of water became {all}: {d:?}");
            count += 1;
        }
        assert!(count > 150, "{count}");
    }
    /// Karran et al. 2017, table 2: the 21 ponds of Logan, Utah (14 to 34), and p of all 40.
    #[test]
    fn ponds_like_those_of_logan() {
        let v: Vec<_> = (0..4000).map(|n| size(SEED, 5, n)).collect();
        let q = |f: &dyn Fn(&(f32, f32)) -> f32, t: f32| { let mut x: Vec<f32> = v.iter().map(f).collect(); x.sort_by(f32::total_cmp); x[(t * 3999.0) as usize] };
        println!("depth {:.2} {:.2} {:.2} length {:.1} {:.1} {:.1}", q(&|v| v.0, 0.1), q(&|v| v.0, 0.5), q(&|v| v.0, 0.9), q(&|v| 2.0 * v.1, 0.1), q(&|v| 2.0 * v.1, 0.5), q(&|v| 2.0 * v.1, 0.9));
        assert!((q(&|v| v.0, 0.5) - 0.60).abs() < 0.05);
        assert!((q(&|v| 2.0 * v.1, 0.5) - 13.0).abs() < 1.5);
        let mut p = vec![];
        for (at, _, d) in dams() {
            let (r, mut area, mut vol, mut deep) = ((d.reach() / 0.5) as i32, 0.0f32, 0.0f32, 0.0f32);
            for b in -r..=r { for a in -r..=r {
                let w = d.water(&at.moved(a * 256, b * 256));
                if w > 0.0 { area += 0.25; vol += 0.25 * w; deep = deep.max(w); }
            } }
            // V = A h / (1 + 2 / p)
            p.push(2.0 / (area * deep / vol - 1.0));
        }
        let m = median(p);
        println!("p {m:.2}");
        assert!((0.7..1.2).contains(&m), "p {m}, measured median 0.91, range 0.45 to 2.58");
    }
    /// The coarse mean: a pond takes from its cells what it gives, on the slope it was built for.
    #[test]
    fn ponds_keep_the_mean() {
        let (mut total, mut worst, mut n) = (0.0f32, 0.0f32, 0);
        for (at, _, d) in dams() {
            let r = d.reach() as i32 + 1;
            let mut cells = std::collections::HashMap::new();
            for b in -2 * r..=2 * r { for a in -2 * r..=2 * r {
                let s = at.moved(a * 256, b * 256);
                *cells.entry(s.cell(18)).or_insert(0.0f32) += (d.ground(&s, s.elev) - s.elev) / 4096.0;
            } }
            total += cells.values().sum::<f32>().abs();
            worst = cells.values().fold(worst, |m, v| m.max(v.abs()));
            n += 1;
        }
        println!("mean left over: whole pond {:.3} m of one cell on average, worst single cell {worst:.3} m", total / n as f32);
        assert!(total / (n as f32) < 0.02, "{}", total / n as f32);
    }
    /// Nothing changes past `reach`, on the plane or on the relief of [`raw`].
    #[test]
    fn ponds_end() {
        for (at, _, d) in dams() {
            for k in 0..360 {
                let t = (k as f32).to_radians();
                for far in [1.0, 1.5, 4.0] {
                    let q = d.reach() * far * 512.0;
                    let s = at.moved((q * t.cos()) as i32, (q * t.sin()) as i32);
                    for h in [s.elev, s.elev + raw(&s, SEED)] { assert_eq!(d.ground(&s, h), h, "{d:?} {k} {far}"); }
                }
            }
        }
    }
    /// Hafen et al. 2020: 82 complexes of 500 dams in Utah and Idaho have 6.1 dams on average (lognormal
    /// mean 4.7), 1 to 21; 15% are primary dams.
    #[test]
    fn complexes_do_not_overlap() {
        let g = 0.03;
        let walk = |m: f32| Some((Site { elev: 1800.0 + g * m, ..floor(5000.0, 5000.0 + f64::from(m), 0.0) }, 25.0)).map(|(s, r)| (Site { grad: [0.0, g], ..s }, r));
        let (mut n, mut lived) = (0, 0);
        for k in 0..60 {
            let d = complex(SEED, 12, k, walk);
            for (a, b) in d.iter().zip(d.iter().skip(1)) {
                assert!(b.level > a.level + 0.05, "a pond upstream stands higher");
                let far = (b.j - a.j) as f32 / 256.0;
                assert!(far > a.back, "{far} {}", a.back);
            }
            n += d.len();
            lived += usize::from(!d.is_empty());
        }
        println!("{lived} of 60 blocks lived in, {:.1} dams each", n as f32 / lived as f32);
        assert!((8..24).contains(&lived) && (3..=7).contains(&(n / lived)));
    }
    #[test]
    fn same_place_same_answer() {
        let s = floor(123.4, 567.8, 0.04);
        assert_eq!(relief(&s, SEED).dh.to_bits(), relief(&s, SEED).dh.to_bits());
        assert_eq!(size(SEED, 9, 4).0.to_bits(), size(SEED, 9, 4).0.to_bits());
        assert_ne!(size(SEED, 9, 4), size(SEED, 9, 5));
        assert_ne!(raw(&s, SEED), raw(&s, [1, 2, 3, 5]));
    }
    #[test]
    fn cost() {
        let t = std::time::Instant::now();
        let mut h = 0.0;
        for k in 0..200_000 { h += raw(&floor(f64::from(k) * 0.37, 9.0, 0.04), SEED); }
        println!("raw {:.2} us ({h:.1})", t.elapsed().as_secs_f64() * 5.0);
    }
    /// Pictures: `OUT=dir`, writes 256 m of plane, raw and one pond line as f32 grids at 1 m.
    #[test]
    fn dump() {
        let Ok(out) = std::env::var("OUT") else { return };
        let g = 0.045;
        let place = |x: f64, y: f64| Site { elev: 1800.0 + g * (0.6 * x + 0.8 * y) as f32, ..floor(9000.0 + x, 7000.0 + y, g) };
        // The creek runs down the fall through the middle; take the first full complex.
        let walk = |m: f32| { let u = f64::from(m % BLOCK) - 20.0; Some((place(80.0 + 0.6 * u, 20.0 + 0.8 * u), 22.0)) };
        let dams = (0..200).map(|k| complex(SEED, 3, k, walk)).find(|d| d.len() > 4 && d.iter().any(|d| d.half > 12.0)).unwrap();
        let (mut a, mut b, mut c) = (vec![], vec![], vec![]);
        for y in 0..256 { for x in 0..256 {
            let s = place(x as f64 + 0.5, (255 - y) as f64 + 0.5);
            let h = s.elev + raw(&s, SEED);
            let p = dams.iter().fold(h, |h, d| d.ground(&s, h));
            a.extend(h.to_le_bytes());
            b.extend(p.to_le_bytes());
            c.extend(dams.iter().map(|d| if d.water(&s) > 0.0 { d.level } else { 0.0 }).fold(0.0, f32::max).to_le_bytes());
        } }
        for (n, v) in [("raw", a), ("pond", b), ("water", c)] { std::fs::write(format!("{out}/{n}.f32"), v).unwrap(); }
    }
}
