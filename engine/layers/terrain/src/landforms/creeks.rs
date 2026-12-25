//! Creek channels (form-creeks, stream 14): bed, steps, pools, banks, bars and the flat strip beside
//! the bed, 32 m down to 0.5 m. Measurements, sources and limits: docs/research/landforms/creeks.md.
//!
//! The river product (`water-rivers`) already says where a creek runs, how wide and deep it is and
//! where its steps are (`step_cyc`). This shapes the ground around that same line, so the foam of
//! `water-rivers/shaders/bedform.slang` lies at the foot of a real step. It finds no channel itself:
//! `Site` has no line to follow, so the caller passes a [`Channel`].
//!
//! Water can only fall downstream: inside a unit the surface keeps a share of the reach's slope and
//! the rest is lost at the lip, `dW/ds = -S (1 - sum of shares) - lips`, never positive.
#![allow(dead_code)]
#[path = "site.rs"]
mod site;
use site::{Ground, Relief, Site, hash, unit};

const STREAM: u32 = 14 * 256;

/// The nearest creek at a place, as `river_surface.slang` finds it. Join `len`, `half_width`, `depth`
/// and `slope` linearly between segment middles: a jump in them is a jump in the bed.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub chain: u32,
    /// Steps passed since the head of the chain (`step_cyc`, wraps at 4096), and metres per step.
    pub cyc: f32,
    pub len: f32,
    /// Metres from the centreline, positive to the right looking downstream.
    pub across: f32,
    pub half_width: f32,
    /// Mean depth of the section, m, and fall of the water, m per m.
    pub depth: f32,
    pub slope: f32,
    /// The coarse ground here, and the coarse ground on the centreline, minus the product's water
    /// surface at the nearest point of the line, m. `fill` is how far the coarse level fills the
    /// trough: about 2 to 5 m at level 18, near zero where the pages hold 1 m lidar.
    pub over: f32,
    pub fill: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Creek {
    pub relief: Relief,
    /// Water surface over the product's, m: the June stage and the steps. Draw the water here.
    pub water: f32,
    /// Water depth, m (0 on land).
    pub depth: f32,
}

/// Share of the fall that units of 1, 2, 4 and 8 steps lose at their lips (fit on the lidar).
const SHARE: [f32; 4] = [0.22, 0.20, 0.26, 0.26];
/// Riffles are 6 widths apart: ribs of cobbles, eight to a riffle, step the water between them.
const RIBS: f32 = 8.0;
/// Lip length over step length, beside 1.1 m that every lip has.
const LIP: f32 = 0.25;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where toe `k` sits in its cycle: `bf_hash01` of bedform.slang, so ground and foam agree.
fn jitter(k: i32) -> f32 {
    let mut h = (k as u32).wrapping_mul(0x8da6_b343) ^ 53u32.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h = (h ^ h >> 16).wrapping_mul(0x7feb_352d);
    h = (h ^ h >> 15).wrapping_mul(0x846c_a68b);
    0.1 + 0.8 * ((h ^ h >> 16) & 0xffff) as f32 / 65536.0
}

/// Depth range of the pools by slope: pool-riffle, plane bed, then steps, joined without a jump. The
/// first two are the amplitudes of bedform.slang. Its 1.1 for step-pools makes steps 2.8 times as
/// steep as the reach; 0.5 gives the 1 to 2 measured in the field (see the research note).
fn amplitude(slope: f32) -> f32 {
    let step = smooth(0.022, 0.035, slope);
    (0.95 + (0.25 - 0.95) * smooth(0.012, 0.02, slope)) * (1.0 - step) + 0.5 * step
}

/// Water surface about the smooth line (m, zero mean along the creek), and the place in the unit:
/// 0 at the toe to 1 at the next, with the toe's number.
fn steps(c: &Channel, cyc: f32, seed: [u32; 4]) -> (f32, f32, i32) {
    let mut p = 0.0;
    // Cascades tumble over single stones: less of their fall waits for a lip.
    let slope = c.slope * (1.0 - 0.2 * smooth(0.06, 0.1, c.slope));
    // One toe of every group of `n` is the big one, so large and small steps share a foot.
    let mut fall = |cyc: f32, len: f32, l: usize, share: f32, stream: u32| {
        let n = 1i32 << l;
        let pos = |g: i32| {
            let pick = if l == 0 { 0 } else { hash(seed, 0, l as u32, c.chain, (g & (4096 / n - 1)) as u32, STREAM + stream)[0] as i32 & (n - 1) };
            let k = g * n + pick;
            (k as f32 + jitter(k & 4095), k)
        };
        let nf = n as f32;
        let g = (cyc / nf).floor() as i32;
        let here = pos(g);
        let (from, to) = if cyc >= here.0 { (here, pos(g + 1)) } else { (pos(g - 1), here) };
        let (gap, x) = ((to.0 - from.0) * len, (cyc - from.0) * len);
        let lip = (LIP * len + 1.1).min(0.6 * len);
        let mean = 0.5 * (len * (nf + ((nf * nf - 1.0) / 6.0 + 0.107) / nf) - lip);
        let lip = lip.min(0.8 * gap);
        p += share * slope * (x - gap * smooth(gap - lip, gap, x) - mean);
        (x / gap, from.1)
    };
    let long = smooth(3.0, 6.0, c.len / c.half_width.max(0.25)); // 0 steps, 1 riffles
    let (at, toe) = fall(cyc, c.len, 0, SHARE[0], 0);
    for (l, share) in SHARE.iter().enumerate().skip(1) {
        let fade = 1.0 - smooth(30.0, 60.0, (1 << l) as f32 * c.len);
        if fade > 0.0 { fall(cyc, c.len, l, share * fade, 0); }
    }
    if long > 0.0 {
        let (cyc, len) = ((cyc * RIBS).rem_euclid(4096.0), c.len / RIBS);
        fall(cyc, len, 0, 0.3 * long, 1);
        fall(cyc, len, 2, 0.4 * long, 1);
    }
    (p, at, toe)
}

/// Four value noises, -1 to 1, one lattice step per cell of `level`, fixed to the planet.
fn noise(s: &Site, seed: [u32; 4], level: u32) -> [f32; 4] {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let at = |a, b| hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 2).map(|w| 2.0 * unit(w) - 1.0);
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    [0, 1, 2, 3].map(|k| { let (x, y) = (a[k] + (b[k] - a[k]) * u, c[k] + (d[k] - c[k]) * u); x + (y - x) * v })
}

/// How far a creek reaches past its water's edge at most, m.
pub const REACH: f32 = 32.0; // `pad_m` of the river product's cell lists

/// 0 where no creek shapes the ground, 1 in and beside one.
pub fn weight(c: &Channel) -> f32 { 1.0 - smooth(0.5, 1.0, (c.across.abs() - c.half_width) / REACH) }

pub fn creek(s: &Site, c: &Channel, seed: [u32; 4]) -> Creek {
    let (n19, n20, n21) = (noise(s, seed, 19), noise(s, seed, 20), noise(s, seed, 21));
    // The banks pinch and widen by place, each on its own; the mean width is 0.92 of the product's.
    let hw = c.half_width.max(0.15) * (0.92 + 0.22 * n20[2] + 0.14 * n21[1]);
    let eta = (c.across / hw).clamp(-1.0, 1.0);
    let t = c.across.abs() - hw;
    // Lips bow upstream in the middle.
    let (p, at, toe) = steps(c, c.cyc + 0.12 * (c.across / c.half_width.max(0.15)).clamp(-1.0, 1.0).powi(2), seed);
    let a = amplitude(c.slope);
    // Pool: deepest a third of the way, against one bank, then the other (bedform.slang).
    let g = 6.75 * at * (1.0 - at) * (1.0 - at);
    let skew = g * if toe & 1 == 0 { 1.0 } else { -1.0 } * (0.8 - 0.4 * smooth(0.012, 0.03, c.slope));
    let ratio = 1.0 + a * (g - 0.5625);
    // The lidar was flown at low water: June stands this much higher.
    let stage = 0.85 * 1.5 * c.depth * (1.0 - 0.5625 * a);
    // bind-sorting's fit to 33 creeks, 0.096 (square miles)^0.365 slope^0.4, with the area taken from the
    // width (width = 1.1 km2^0.43, from the gauged creeks of research 10).
    let d50 = (0.063 * (2.0 * c.half_width).powf(0.85) * c.slope.max(1e-4).powf(0.4)).clamp(0.023, 0.207);
    if t <= 0.0 {
        let stones = noise(s, seed, 23)[0] + 0.6 * noise(s, seed, 24)[0];
        let deep = 1.5 * c.depth * (1.0 - eta * eta) * ratio * (1.0 + skew * eta);
        let deep = deep + (0.25 * d50).min(0.3 * deep) * stones;
        return Creek { relief: Relief { dh: stage + p - deep - c.over, loose: 2.0 * d50, d50 }, water: stage + p, depth: deep };
    }
    // Bank: the trough closes over `r` metres, steeper and flatter by place, a bar on the shallow side.
    let wide = smooth(1.5, 3.5, c.half_width);
    // Where one bank is steep the other lies back.
    let side = n19[0] * c.across.signum();
    let r = (REACH + (16.0 - REACH) * wide) * (-(1.8 + 0.4 * wide) * side - 0.7 * n20[0]).exp2();
    let r = r.clamp(7.0, REACH);
    let near = 1.0 - smooth(0.0, 2.5, t); // beyond it nothing may ask how far along the creek it is
    let bar = 0.5 * hw * near * (-skew * eta).max(0.0);
    let u = ((t - bar).max(0.0) / r).min(1.0);
    let f = (1.0 - u.powf(1.15)).powf(3.5);
    let rise = c.over - c.fill * f;
    // A flat strip at bank height, a steeper bank below it. Cascades have none.
    let bank = 0.56 * c.half_width * (1.0 + 0.3 * n19[1]);
    let filled = smooth(0.0, 1.0, c.fill);
    let strip = 0.8 * filled * smooth(0.0, 0.5, f) * smooth(0.0, 0.05, rise) * (1.0 - smooth(0.06, 0.1, c.slope)) * (1.0 - smooth(1.1, 1.6, rise / bank));
    let rise = rise + strip * bank / std::f32::consts::PI * (std::f32::consts::PI * rise / bank).sin();
    let patch = (1.2 * n20[1]).exp2();
    let rough = patch * c.fill.clamp(0.0, 3.0).sqrt() * (0.2 * side + 0.13 * n21[0] + 0.11 * noise(s, seed, 22)[0] + 0.08 * noise(s, seed, 23)[0]);
    let edge = 1.0 - smooth(0.0, 1.0, t);
    let ground = rise * (1.0 - edge) + (stage + p) * edge + (1.0 - edge) * (stage * f + p * near) * filled + rough * (t / 1.5).min(1.0) * f.min(4.0 * (1.0 - f));
    Creek { relief: Relief { dh: ground - c.over, loose: 2.0 * d50 * f, d50 }, water: stage + p, depth: 0.0 }
}

/// Takes the cell's mean out of the dry ground only: the water and its bed stay where they are.
/// `at` gives the creek at any place of the cell. Use it where the coarse ground already holds the
/// valley (`fill` near zero); a trough 2 m deep belongs in the coarse level, not in a bump beside it.
pub fn settled(s: &Site, at: impl Fn(&Site) -> Channel, seed: [u32; 4]) -> Creek {
    let shift = 32 - site::COARSE;
    let base = Site { i: s.i >> shift << shift, j: s.j >> shift << shift, ..*s };
    let step = 1i32 << (shift - 5);
    let bump = |s: &Site, c: &Channel| {
        let [u, v] = s.uv(site::COARSE);
        let k = |t: f32| 16.0 * t * t * (1.0 - t) * (1.0 - t);
        k(u) * k(v) * smooth(0.0, 3.0, c.across.abs() - 1.3 * c.half_width)
    };
    let (mut m, mut n) = (0.0, 0.0);
    for b in 0..32 { for a in 0..32 {
        let q = base.moved(a * step + step / 2, b * step + step / 2);
        let c = at(&q);
        m += creek(&q, &c, seed).relief.dh;
        n += bump(&q, &c);
    } }
    let c = at(s);
    let mut o = creek(s, &c, seed);
    if n > 4.0 { o.relief.dh -= m / n * bump(s, &c); }
    o
}

#[cfg(test)]
#[allow(clippy::type_complexity, clippy::approx_constant, clippy::needless_range_loop)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// Median of the 64 m windows of a class. `sec`: lidar over the low water, `res`:
    /// lidar minus coarse ground, both at `AT` metres either side (mean of the two sides). `tilt`: fall of
    /// the coarse ground across the creek.
    struct Class {
        name: &'static str, s: f32, hw: f32, d: f32, len: f32,
        sec: [f32; 9], res: [f32; 9],
        tilt: f32, line: [f32; 5], drops: [f32; 7], slopes: [f32; 6], oct: [f32; 4],
    }
    const AT: [f32; 9] = [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
    /// `split` = "fit" windows: what the constants above were chosen on (`print_fit` shows the match).
    const FIT: [Class; 5] = [
        Class { name: "step-pool 7 m", s: 0.041, hw: 3.51, d: 0.46, len: 7.6,
            sec: [0.0, 0.028, 0.129, 0.332, 0.602, 1.211, 1.799, 2.434, 2.963], res: [-2.762, -2.747, -2.623, -2.344, -1.985, -1.291, -0.786, -0.487, -0.280],
            tilt: 0.043, line: [0.023, 0.036, 0.052, 0.065, 0.072], drops: [-0.008, 0.0, 0.013, 0.034, 0.063, 0.095, 0.124],
            slopes: [2.86, 5.37, 11.18, 19.74, 30.11, 41.24], oct: [0.165, 0.302, 0.590, 0.353] },
        Class { name: "step-pool 2.8 m", s: 0.059, hw: 1.38, d: 0.21, len: 5.3,
            sec: [0.0, 0.078, 0.274, 0.508, 0.722, 1.004, 1.188, 1.427, 2.140], res: [-2.214, -2.179, -2.006, -1.878, -1.740, -1.455, -1.095, -0.750, -0.491],
            tilt: 0.058, line: [0.028, 0.043, 0.061, 0.074, 0.074], drops: [-0.012, 0.009, 0.029, 0.056, 0.084, 0.119, 0.154],
            slopes: [3.78, 5.96, 10.19, 16.86, 22.86, 35.10], oct: [0.128, 0.251, 0.412, 0.271] },
        Class { name: "cascade 2.6 m", s: 0.120, hw: 1.31, d: 0.20, len: 2.62,
            sec: [0.0, 0.088, 0.321, 0.641, 0.969, 1.446, 1.988, 3.544, 5.344], res: [-4.838, -4.718, -4.439, -4.019, -3.722, -3.124, -2.288, -1.430, -0.583],
            tilt: 0.059, line: [0.049, 0.082, 0.110, 0.138, 0.137], drops: [0.015, 0.032, 0.067, 0.108, 0.163, 0.237, 0.287],
            slopes: [6.85, 10.31, 16.86, 26.34, 35.14, 46.46], oct: [0.194, 0.370, 0.680, 0.383] },
        Class { name: "plane bed 7.3 m", s: 0.021, hw: 3.65, d: 0.46, len: 43.8,
            sec: [0.0, 0.028, 0.105, 0.291, 0.561, 1.266, 1.815, 2.105, 2.202], res: [-2.101, -2.092, -1.921, -1.536, -1.212, -0.517, -0.093, 0.132, 0.160],
            tilt: 0.017, line: [0.015, 0.024, 0.034, 0.043, 0.044], drops: [-0.023, -0.011, 0.004, 0.019, 0.037, 0.053, 0.076],
            slopes: [2.17, 4.19, 11.37, 20.87, 28.49, 38.49], oct: [0.151, 0.282, 0.544, 0.270] },
        Class { name: "pool-riffle 7.2 m", s: 0.012, hw: 3.58, d: 0.46, len: 43.0,
            sec: [0.0, 0.018, 0.094, 0.274, 0.579, 1.320, 1.973, 2.691, 2.901], res: [-2.529, -2.475, -2.354, -2.117, -1.850, -1.105, -0.407, 0.217, 0.244],
            tilt: 0.022, line: [0.011, 0.015, 0.020, 0.028, 0.026], drops: [-0.019, -0.016, -0.001, 0.011, 0.023, 0.037, 0.050],
            slopes: [1.57, 3.92, 11.09, 21.52, 31.25, 39.53], oct: [0.170, 0.313, 0.616, 0.302] },
    ];

    fn over(k: &Class, y: f32) -> f32 { lerp_at(&k.sec, y.abs()) - lerp_at(&k.res, y.abs()) + k.tilt * y }
    fn lerp_at(v: &[f32; 9], x: f32) -> f32 {
        let k = (1..8).find(|&k| x < AT[k]).unwrap_or(8);
        v[k - 1] + (v[k] - v[k - 1]) * (x.abs() - AT[k - 1]) / (AT[k] - AT[k - 1])
    }

    /// A straight creek running along +x of the test plane, in the class's own median valley.
    fn channel(k: &Class, x: f64, y: f32) -> Channel {
        Channel { chain: 5, cyc: (x / f64::from(k.len)) as f32, len: k.len, across: y, half_width: k.hw, depth: k.d, slope: k.s,
            over: over(k, y), fill: over(k, 0.0) }
    }

    /// What the lidar would see of our creek, over the smooth low-water line: ground, or low water.
    fn seen(k: &Class, x: f64, y: f32) -> f32 {
        let c = channel(k, x, y);
        let o = creek(&Site::flat(x, f64::from(y), [-k.s, 0.0], Ground::Alluvium), &c, SEED);
        let ground = o.relief.dh + c.over;
        if o.depth > 0.0 { ground.max(o.water - 0.85 * 1.5 * k.d * (1.0 - 0.5625 * amplitude(k.s))) } else { ground }
    }

    fn quantile(v: &mut [f32], q: f64) -> f32 { v.sort_by(f32::total_cmp); v[((v.len() - 1) as f64 * q) as usize] }
    fn median(v: &[Vec<f32>]) -> Vec<f32> {
        (0..v[0].len()).map(|k| quantile(&mut v.iter().map(|w| w[k]).collect::<Vec<_>>(), 0.5)).collect()
    }

    /// The numbers of `tools/creek_stats.py`, medians over 40 windows of 64 m.
    fn numbers(k: &Class) -> [Vec<f32>; 5] {
        let (mut line, mut drops, mut slopes, mut oct, mut sec) = (vec![], vec![], vec![], vec![], vec![]);
        for w in 0..40 {
            let x0 = 170.0 + 97.0 * f64::from(w);
            let long: Vec<f32> = (-64..128).map(|a| seen(k, x0 + f64::from(a), 0.0) - k.s * a as f32).collect();
            let z = &long[64..128];
            let mut d: Vec<f32> = z.windows(2).map(|p| p[0] - p[1]).collect();
            drops.push([0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95].map(|q| quantile(&mut d, q)).to_vec());
            // About its own 16 m Gaussian: the smooth product line carries the rest.
            let gauss: Vec<f32> = (-64..=64).map(|d| (-0.5 * (d as f32 / 16.0).powi(2)).exp()).collect();
            let total: f32 = gauss.iter().sum();
            let mut m: Vec<f32> = (0..64).map(|a| z[a] + k.s * a as f32 - (0..129).filter(|d| a + d < 192).map(|d| gauss[d] * (long[a + d] + k.s * (a as f32 + d as f32 - 64.0))).sum::<f32>() / total).collect();
            let mut l = vec![];
            for _ in 0..5 {
                let c: Vec<f32> = m.chunks(2).map(|p| (p[0] + p[1]) / 2.0).collect();
                l.push((m.iter().enumerate().map(|(i, v)| (v - c[i / 2]).powi(2)).sum::<f32>() / m.len() as f32).sqrt());
                m = c;
            }
            line.push(l);
            let (mut sl, mut oc) = (vec![], vec![0.0f32; 4]);
            for q in 0..4 {
                let at = |i: i32, j: i32| (x0 + f64::from(q * 16 + i), j as f32 - 7.5);
                let h: Vec<f32> = (0..256).map(|c| { let (x, y) = at(c % 16, c / 16); seen(k, x, y) - k.s * (x - x0) as f32 }).collect();
                let r: Vec<f32> = (0..256).map(|c| { let y = at(0, c / 16).1; h[c as usize] - over(k, y) + k.s * (c % 16) as f32 }).collect();
                for y in 1..15 { for x in 1..15 {
                    sl.push(((h[y * 16 + x + 1] - h[y * 16 + x - 1]) / 2.0).hypot((h[y * 16 + 16 + x] - h[y * 16 - 16 + x]) / 2.0).atan().to_degrees());
                } }
                for (o, v) in oc.iter_mut().zip(stats::octaves(&r, 16)) { *o += v * v / 4.0; }
            }
            slopes.push([0.1, 0.25, 0.5, 0.75, 0.9, 0.99].map(|q| quantile(&mut sl, q)).to_vec());
            oct.push(oc.iter().map(|v| v.sqrt()).collect());
            let z0 = |a: i32| z[a as usize] + k.s * a as f32;
            sec.push(AT.iter().map(|&y| {
                quantile(&mut (0..64).flat_map(|a| [y, -y].map(|y| seen(k, x0 + f64::from(a), y) - z0(a))).collect::<Vec<_>>(), 0.5)
            }).collect());
        }
        [median(&line), median(&drops), median(&slopes), median(&oct), median(&sec)]
    }

    #[test]
    fn print_fit() {
        for k in &FIT {
            let n = numbers(k);
            println!("{}", k.name);
            for (what, want, got) in [("line", &k.line[..], &n[0]), ("drops", &k.drops[..], &n[1]), ("slopes", &k.slopes[..], &n[2]), ("oct", &k.oct[..], &n[3]), ("sec", &k.sec[..], &n[4])] {
                println!("  {what:7} lidar {}\n          ours  {}", want.iter().map(|v| format!("{v:7.3}")).collect::<String>(), got.iter().map(|v| format!("{v:7.3}")).collect::<String>());
            }
        }
    }

    /// `split` = "test" windows of `tools/creek_stats.py`: 1 km squares with (E + N) % 3 == 0, medians
    /// and quartiles; the first window of each class is at the UTM 12 N metres in the name.
    const TEST: [(Class, [[f32; 4]; 2], [[f32; 5]; 2]); 5] = [
        (Class { name: "step-pool 7.5 m, 48 windows, 431398 4498601", s: 0.041, hw: 3.74, d: 0.48, len: 7.62, tilt: 0.041,
            sec: [0.0, 0.025, 0.132, 0.333, 0.629, 1.323, 1.873, 2.569, 3.331], res: [-2.774, -2.722, -2.598, -2.476, -2.195, -1.539, -1.176, -0.354, 0.038],
            line: [0.022, 0.033, 0.044, 0.057, 0.067], drops: [-0.005, 0.002, 0.015, 0.034, 0.062, 0.098, 0.115],
            slopes: [2.78, 5.64, 12.74, 21.42, 28.07, 40.82], oct: [0.162, 0.301, 0.593, 0.302] },
            [[0.125, 0.215, 0.393, 0.233], [0.215, 0.417, 0.760, 0.423]], [[0.015, 0.024, 0.035, 0.043, 0.041], [0.032, 0.057, 0.090, 0.085, 0.111]]),
        (Class { name: "step-pool 2.5 m, 26 windows, 432000 4494004", s: 0.059, hw: 1.27, d: 0.20, len: 5.08, tilt: 0.067,
            sec: [0.0, 0.084, 0.286, 0.472, 0.669, 0.883, 1.010, 1.381, 1.934], res: [-2.135, -2.048, -1.842, -1.673, -1.552, -1.320, -0.967, -0.536, -0.366],
            line: [0.036, 0.055, 0.067, 0.103, 0.103], drops: [-0.028, -0.002, 0.025, 0.053, 0.091, 0.136, 0.171],
            slopes: [3.95, 6.48, 10.33, 14.60, 20.91, 33.16], oct: [0.119, 0.224, 0.351, 0.235] },
            [[0.104, 0.194, 0.261, 0.176], [0.142, 0.287, 0.465, 0.390]], [[0.025, 0.039, 0.049, 0.055, 0.058], [0.053, 0.075, 0.099, 0.127, 0.127]]),
        (Class { name: "cascade 2.6 m, 90 windows, 433413 4493774", s: 0.149, hw: 1.31, d: 0.20, len: 2.62, tilt: 0.076,
            sec: [0.0, 0.104, 0.373, 0.723, 1.058, 1.692, 2.258, 3.747, 5.097], res: [-4.555, -4.353, -4.070, -3.549, -3.214, -2.511, -2.001, -0.997, -0.499],
            line: [0.055, 0.082, 0.123, 0.136, 0.159], drops: [0.019, 0.033, 0.075, 0.130, 0.205, 0.281, 0.337],
            slopes: [8.09, 12.15, 19.46, 27.85, 36.50, 46.64], oct: [0.189, 0.367, 0.658, 0.441] },
            [[0.158, 0.294, 0.527, 0.318], [0.251, 0.477, 0.909, 0.674]], [[0.040, 0.065, 0.082, 0.093, 0.100], [0.083, 0.141, 0.200, 0.268, 0.281]]),
        (Class { name: "plane bed 8.3 m, 32 windows, 431583 4498439", s: 0.023, hw: 4.13, d: 0.50, len: 49.6, tilt: 0.025,
            sec: [0.0, 0.019, 0.094, 0.282, 0.555, 1.056, 1.594, 2.210, 2.415], res: [-2.108, -2.063, -1.928, -1.733, -1.372, -0.772, -0.340, 0.017, 0.046],
            line: [0.014, 0.022, 0.030, 0.042, 0.040], drops: [-0.010, -0.005, 0.005, 0.020, 0.038, 0.060, 0.071],
            slopes: [2.12, 4.69, 10.52, 17.67, 25.78, 36.13], oct: [0.139, 0.259, 0.477, 0.194] },
            [[0.110, 0.197, 0.366, 0.171], [0.174, 0.325, 0.648, 0.270]], [[0.012, 0.017, 0.022, 0.032, 0.029], [0.018, 0.028, 0.038, 0.058, 0.069]]),
        (Class { name: "pool-riffle 7.2 m, 19 windows, 431284 4498781", s: 0.012, hw: 3.58, d: 0.46, len: 43.0, tilt: 0.015,
            sec: [0.0, 0.018, 0.109, 0.299, 0.553, 0.861, 0.972, 1.258, 1.355], res: [-1.576, -1.547, -1.451, -1.032, -0.929, -0.804, -0.658, -0.355, -0.196],
            line: [0.010, 0.017, 0.022, 0.037, 0.041], drops: [-0.014, -0.009, -0.001, 0.009, 0.022, 0.034, 0.046],
            slopes: [1.65, 3.89, 7.77, 14.14, 22.72, 32.66], oct: [0.117, 0.198, 0.437, 0.222] },
            [[0.093, 0.160, 0.299, 0.181], [0.159, 0.279, 0.537, 0.331]], [[0.007, 0.013, 0.016, 0.025, 0.025], [0.026, 0.038, 0.053, 0.071, 0.059]]),
    ];

    /// Margins, set before the first run on these windows: octaves inside the middle half of the lidar
    /// windows (a typical creek must look typical), slope quantiles 0.25 to 0.9 within 5 degrees and
    /// 0.99 within 8 (one large stone moves it), section within 0.35 m or a fifth. The 0.1 slope
    /// quantile and the lowest drops are the water itself, where the survey's own noise is the size of
    /// the signal: printed, not judged.
    fn misses(k: &Class, oct: &[[f32; 4]; 2], line: &[[f32; 5]; 2]) -> Vec<String> {
        let n = numbers(k);
        let mut out = vec![];
        let mut check = |what: &str, i: usize, got: f32, lo: f32, hi: f32| {
            if got < lo || got > hi { out.push(format!("{}: {what}[{i}] {got:.3}, lidar {lo:.3} to {hi:.3}", k.name)); }
        };
        for i in 0..5 { check("water octave", i, n[0][i], line[0][i], line[1][i]); }
        for i in 1..6 { let m = if i == 5 { 8.0 } else { 5.0 }; check("slope", i, n[2][i], k.slopes[i] - m, k.slopes[i] + m); }
        for i in 0..4 { check("relief octave", i, n[3][i], oct[0][i], oct[1][i]); }
        for i in 0..9 { let m = 0.35f32.max(0.2 * k.sec[i]); check("section", i, n[4][i], k.sec[i] - m, k.sec[i] + m); }
        out
    }

    #[test]
    fn test_windows_agree() {
        // KNOWN: 15 of 115 miss (2026-12-25, listed in the research note: mostly the 8 m relief octave, too
        // low, and banks 6 to 8 m from wide creeks, too high). The margins stay; the count may only fall.
        const KNOWN: usize = 15;
        let all: Vec<String> = TEST.iter().flat_map(|(k, o, l)| misses(k, o, l)).collect();
        println!("{} of 115 numbers outside:\n{}", all.len(), all.join("\n"));
        assert!(all.len() <= KNOWN);
    }

    const PLACES: [(f32, f32, f32, f32); 7] = [(0.002, 5.0, 0.6, 60.0), (0.012, 3.6, 0.46, 43.0), (0.022, 3.6, 0.46, 43.0),
        (0.041, 3.5, 0.46, 7.6), (0.059, 1.4, 0.2, 5.3), (0.12, 1.3, 0.2, 2.6), (0.30, 0.6, 0.1, 1.2)];
    fn place(k: usize, x: f64, y: f32, fill: f32) -> Channel {
        let (slope, half_width, depth, len) = PLACES[k];
        let bank = (y.abs() - half_width).max(0.0);
        Channel { chain: k as u32, cyc: ((x / f64::from(len)).rem_euclid(4096.0)) as f32, len, across: y, half_width, depth, slope, over: fill + 0.15 * bank, fill }
    }
    fn at(k: usize, x: f64, y: f32, fill: f32) -> Creek {
        creek(&Site::flat(x, f64::from(y), [-PLACES[k].0, 0.0], Ground::Alluvium), &place(k, x, y, fill), SEED)
    }

    #[test]
    fn water_never_rises_and_covers_every_lip() {
        for k in 0..PLACES.len() {
            let (s, hw, d, len) = PLACES[k];
            for y in [0.0, 0.7 * hw] {
                // Across the wrap of `cyc` at 4096 as well.
                let x0 = 4000.0 * f64::from(len);
                let mut last = f32::INFINITY;
                for i in 0..40_000 {
                    let x = f64::from(i) * 0.05;
                    let o = at(k, x0 + x, y, 2.0);
                    let w = (f64::from(o.water) - x * f64::from(s)) as f32;
                    assert!(w <= last + 5e-4, "slope {s}, {x} m: water rises {} m", w - last);
                    last = w;
                    let bed = o.relief.dh + 2.0 - o.water;
                    assert!(o.depth == 0.0 && y > 0.0 || bed < 0.0 && bed > -6.0 * d, "slope {s}, {x} m: bed {bed} m from the water");
                }
            }
        }
    }

    #[test]
    fn steps_keep_the_profile_and_match_measured_steepness() {
        for k in 0..PLACES.len() {
            let (s, _, d, len) = PLACES[k];
            let n = 200_000;
            let x = |i: i32| f64::from(i) * f64::from(len) * 4096.0 / f64::from(n);
            let stage = 0.85 * 1.5 * d * (1.0 - 0.5625 * amplitude(s));
            let m = (0..n).map(|i| f64::from(at(k, x(i), 0.0, 2.0).water - stage)).sum::<f64>() / f64::from(n);
            assert!(m.abs() < 0.03 * f64::from(s * len) + 1e-3, "slope {s}: steps lift the water by {m} m");
        }
        // H / L / S of step-pool beds: crest of a lip to the floor of the pool below, over spacing and slope.
        for k in [3, 4] {
            let (s, _, _, len) = PLACES[k];
            let bed = |x: f32| at(k, f64::from(x), 0.0, 2.0).relief.dh - s * x;
            let mut h = 0.0;
            for u in 0..500 {
                let (a, b) = ((u as f32 + jitter(u)) * len, (u as f32 + 1.0 + jitter(u + 1)) * len);
                let crest = (0..40).map(|i| bed(a - 0.5 * len * i as f32 / 40.0)).fold(f32::MIN, f32::max);
                h += (crest - (0..40).map(|i| bed(a + (b - a) * i as f32 / 40.0)).fold(f32::MAX, f32::min)) / 500.0;
            }
            println!("slope {s}: mean step {h:.2} m every {len} m, H/L/S {:.2}", h / len / s);
            assert!((1.0..2.0).contains(&(h / len / s)), "H/L/S {}", h / len / s);
        }
    }

    #[test]
    fn joined_across_bank_reach_and_cells() {
        for k in 0..PLACES.len() {
            for fill in [0.0, 2.5] {
                for i in 0..3000 {
                    let x = 200.0 + f64::from(i) * 0.37;
                    let hw = PLACES[k].1;
                    for y in [hw, -hw, hw + 1.0, -(hw + 20.0), 0.0] {
                        let (a, b) = (at(k, x, y - 5e-4, fill).relief.dh, at(k, x, y + 5e-4, fill).relief.dh);
                        assert!((a - b).abs() < 0.02, "place {k}, x {x}, y {y}: {a} and {b}");
                    }
                    let edge = 224.0 + 32.0 * f64::from(i % 20);
                    let y = i as f32 * 0.01 - 15.0;
                    let (a, b) = (at(k, edge - 5e-4, y, fill).relief.dh, at(k, edge + 5e-4, y, fill).relief.dh);
                    assert!((a - b).abs() < 0.02, "place {k}, edge {edge}, y {y}: {a} and {b}");
                }
                let far = at(k, 300.0, 1.3 * PLACES[k].1 + REACH, fill).relief.dh;
                assert!(far.abs() < 1e-3, "place {k}: {far} m beyond its reach");
            }
        }
    }

    /// Where the coarse ground already holds the valley the cell keeps its mean and the water stays put.
    #[test]
    fn mean_is_kept_and_edges_join() {
        std::thread::scope(|t| for k in 0..PLACES.len() {
            t.spawn(move || for cell in 1..2 {
                // The creek runs 7 m off the middle of the cell.
                let site = |x: f64, y: f64| Site::flat(f64::from(cell) * 32.0 + 320.0 + x, y, [-PLACES[k].0, 0.0], Ground::Alluvium);
                let zero = site(0.0, 0.0);
                let ch = |s: &Site| {
                    let (dx, dy) = ((f64::from(s.i) - f64::from(zero.i)) / 512.0, (f64::from(s.j) - f64::from(zero.j)) / 512.0);
                    place(k, f64::from(cell) * 32.0 + 320.0 + dx, dy as f32 - 9.0, 0.0)
                };
                let go = |x: f64, y: f64| { let s = site(x, y); (settled(&s, ch, SEED), creek(&s, &ch(&s), SEED)) };
                let (mut m, mut raw) = (0.0, 0.0);
                for y in 0..24 { for x in 0..24 {
                    let (o, r) = go((f64::from(x) + 0.5) * 4.0 / 3.0, (f64::from(y) + 0.5) * 4.0 / 3.0);
                    m += o.relief.dh / 576.0;
                    raw += r.relief.dh / 576.0;
                    if o.depth > 0.0 { assert!(o == r, "settling moved the bed"); }
                } }
                let deep = (0..576).map(|q| at(k, 320.0 + f64::from(q % 24) * 4.0 / 3.0, (q / 24) as f32 * 4.0 / 3.0 - 9.0, 2.5).relief.dh).sum::<f32>() / 576.0;
                println!("place {k}: raw mean {raw:.3} m, settled {m:.4} m; with 2.5 m of trough to cut {deep:.2} m");
                assert!(m.abs() < 0.015, "place {k} cell {cell}: mean {m}, raw {raw}");
                let (a, b) = (go(5.0, 31.9995).0.relief.dh, creek(&site(5.0, 32.0005), &ch(&site(5.0, 32.0005)), SEED).relief.dh);
                assert!((a - b).abs() < 0.02, "place {k}: edge {a} {b}");
            });
        });
    }

    #[test]
    fn same_address_same_bits() {
        // Toes are those of water-rivers (`hash01(k)`, k = 0, 1, 4095) and the big ones never move.
        let toes: Vec<u32> = [0, 1, 4095].map(|k| ((jitter(k) - 0.1) / 0.8 * 65536.0).round() as u32).to_vec();
        let picks: Vec<u32> = (0..8).map(|g| hash(SEED, 0, 2, 5, g, STREAM)[0] & 3).collect();
        println!("toes {toes:?} picks {picks:?}");
        assert_eq!((toes, picks), (vec![60241, 17307, 64129], vec![0, 1, 1, 0, 2, 1, 0, 1]));
        let (a, b) = (at(3, 777.7, 4.4, 2.0), at(3, 777.7, 4.4, 2.0));
        assert_eq!(a.relief.dh.to_bits(), b.relief.dh.to_bits());
    }

    /// `creek_stats.py --patch` writes a real place, this adds our relief, `--shade` draws both.
    #[test]
    #[ignore = "needs CREEK_PATCH, a file of creek_stats.py --patch"]
    fn draw_patch() {
        let f = std::env::var("CREEK_PATCH").unwrap();
        let v: Vec<f32> = std::fs::read(&f).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let out: Vec<u8> = v.chunks_exact(10).flat_map(|p| {
            let c = Channel { chain: 1, cyc: p[2], len: p[3], across: p[4], half_width: p[5], depth: p[6], slope: p[7], over: p[8], fill: p[9] };
            let o = creek(&Site::flat(f64::from(p[0]), f64::from(p[1]), [0.0; 2], Ground::Alluvium), &c, SEED);
            let stage = 0.85 * 1.5 * c.depth * (1.0 - 0.5625 * amplitude(c.slope));
            let low = o.relief.dh.max(if o.depth > 0.0 { o.water - stage - c.over } else { f32::MIN });
            [o.relief.dh, low, o.depth].into_iter().flat_map(f32::to_le_bytes)
        }).collect();
        std::fs::write(f + ".out", out).unwrap();
    }
}
