//! Waterfalls, their plunge pools and the steep gorge between them (form-falls, stream 29).
//! Measurements, sources and limits: docs/research/landforms/falls.md.
//!
//! A steep creek does not lose its height evenly: above a slope of about 0.2 a growing share goes at
//! falls of 1 to 6 m. This moves the water line of a [`Channel`] (form-creeks) onto those falls and
//! hands the rest of the slope back to `creeks::creek`, which shapes bed, small steps and banks around
//! the new line. So there is one bed, one water surface and one trough, not two that must agree.
//!
//! Water can only fall downstream: `dW/ds = -S (1 - share) - falls`, never positive. Every 16 steps the
//! falls add up to exactly what they took from the slope, so the line returns to the product's.
#![allow(dead_code)]
use super::creeks::{self, Channel, Creek};
use super::site::{Site, hash, unit};

const STREAM: u32 = 29 * 256;
/// Steps of the river product per group of three falls (about 40 m on a creek 2.5 m wide). `step_cyc`
/// wraps at 4096, a multiple of it.
pub const GROUP: i32 = 16;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the height a creek loses at falls, by its slope (fit on the lidar).
pub fn share(slope: f32) -> f32 { MOST * smooth(0.17, 0.36, slope) }
const MOST: f32 = 0.38;
const UNEVEN: f32 = 6.0;

/// One fall: what water-snow and canyon need for the sheet, the foam and the spray.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fall {
    /// Foot of the fall in steps of the chain (`cyc`). The lip is `run` metres upstream of it.
    pub toe: f32,
    pub height: f32,
    pub run: f32,
    /// Plunge pool: centre `0.8 * radius` metres below the toe, on the centreline. `deep` is 0 where
    /// gravel fills it.
    pub radius: f32,
    pub deep: f32,
}

/// Where toe `k` sits in its cycle: the same as in creeks.rs and `bf_hash01` of bedform.slang.
fn jitter(k: i32) -> f32 {
    let mut h = (k as u32).wrapping_mul(0x8da6_b343) ^ 53u32.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h = (h ^ h >> 16).wrapping_mul(0x7feb_352d);
    h = (h ^ h >> 15).wrapping_mul(0x846c_a68b);
    0.1 + 0.8 * ((h ^ h >> 16) & 0xffff) as f32 / 65536.0
}

/// The three falls of a group. `total` is the height they lose together, m;
/// `uneven` 1 or more: how much of it the highest takes.
pub fn falls(chain: u32, group: i32, total: f32, uneven: f32, len: f32, half_width: f32, seed: [u32; 4]) -> [Fall; 3] {
    let g = (group & (4096 / GROUP - 1)) as u32;
    let (a, b) = (hash(seed, 0, 4, chain, g, STREAM), hash(seed, 0, 4, chain, g, STREAM + 1));
    // A stick broken at two random places: many low falls, few high ones, the sum exact.
    let (p, q) = (unit(a[0].min(a[1])), unit(a[0].max(a[1])));
    // Gentler creeks have fewer falls, not lower ones: the longest part takes the others' share.
    let part = [p, q - p, 1.0 - q].map(|w| w.powf(uneven));
    let sum: f32 = part.iter().sum();
    std::array::from_fn(|i| {
        let height = total * part[i] / sum;
        let (from, n) = [(0, 5), (5, 5), (10, 6)][i];
        let k = group * GROUP + from + ((a[2] >> (10 * i) & 1023) * n >> 10) as i32;
        let u = |shift: usize| (b[i] >> (8 * shift) & 255) as f32 / 255.0;
        // Steepest part of the face, m per m, beside the slope that stays.
        let grade = GRADE[0] * (GRADE[1] * u(0)).exp2();
        let radius = half_width.max(0.5 * height.powf(0.9));
        Fall {
            toe: k as f32 + jitter(k & 4095), height, run: (1.5 * height / grade).clamp(0.3, 7.0 * len), radius,
            deep: if b[3] >> i & 1 == 0 { 0.5 * radius * u(1) * smooth(0.3, 1.0, height) } else { 0.0 },
        }
    })
}
const GRADE: [f32; 2] = [0.33, 1.1];

/// The product's line with the falls in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    /// Water line over the product's, m, and the share of the slope that goes at falls.
    pub rise: f32,
    pub share: f32,
    /// Extra depth on the centreline, m, and extra half width, m, in a plunge pool.
    pub deep: f32,
    pub wide: f32,
}

/// `half`: wavelength of which the finest page here holds half the power (band-30-10): 80 m outside the
/// lidar, 3 m inside, where the falls are in the survey and none are added.
pub fn line(c: &Channel, seed: [u32; 4], half: f32) -> Line {
    let step = c.slope * c.len * GROUP as f32;
    let r = 20.0 / half;
    // A line above the ground would need a dam: no falls where the coarse level holds no trough.
    let share = share(c.slope) / (1.0 + r * r * r * r).sqrt() * smooth(0.0, 0.25 * step, c.fill);
    if share <= 0.0 { return Line::default(); }
    let total = share * step;
    let uneven = 1.0 + UNEVEN * (1.0 - share / MOST);
    let g = (c.cyc / GROUP as f32).floor() as i32;
    let x = c.cyc - (g * GROUP) as f32;
    let mut l = Line { rise: total * (x / GROUP as f32 + MEAN), share, ..Line::default() };
    let hw = c.half_width.max(0.15);
    // A face reaches upstream into the group before, a pool downstream into the next.
    for k in g - i32::from(x < 5.0)..=g + i32::from(x > 8.0) {
        for f in falls(c.chain, k, total, uneven, c.len, hw, seed) {
            let below = (c.cyc - f.toe) * c.len;
            if k >= g { l.rise -= f.height * smooth(-f.run, 0.0, below); }
            let t = below / f.radius - 0.8;
            if t.abs() < 1.0 {
                let b = (1.0 - t * t) * (1.0 - t * t);
                l.deep = l.deep.max(f.deep * b);
                l.wide = l.wide.max((f.radius - hw) * b);
            }
        }
    }
    l
}
/// Takes the mean of the sawtooth out (toes sit at 0.48 of the group on average, faces before them).
const MEAN: f32 = 0.0;

/// Slope that small steps can use. form-creeks is fitted up to 0.15; beyond that its steps would grow with
/// the slope, but the lidar shows evener water between the falls.
fn steps(slope: f32) -> f32 { let a = 0.10; if slope < a { slope } else { a + CAP * (1.0 - (-(slope - a) / CAP).exp()) } }
const CAP: f32 = 0.02;

/// What form-creeks should shape its bed around: the line with the falls.
pub fn channel(c: &Channel, l: &Line) -> Channel {
    Channel { slope: steps(c.slope * (1.0 - l.share)), over: c.over - l.rise, fill: c.fill - l.rise, half_width: c.half_width + l.wide, ..*c }
}

/// `creeks::creek` with falls. The same answer where the creek is too gentle for any.
pub fn creek(s: &Site, c: &Channel, seed: [u32; 4], half: f32) -> Creek {
    let l = line(c, seed, half);
    let n = channel(c, &l);
    let mut o = creeks::creek(s, &n, seed);
    o.water += l.rise;
    let e = c.across / n.half_width.max(0.15);
    if e.abs() < 1.0 {
        let d = l.deep * (1.0 - e * e);
        o.relief.dh -= d;
        o.depth += d;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::super::site::Ground;
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    const AT: [f32; 11] = [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0];

    /// Lidar medians and quartiles of 96 m windows (layers/terrain/tools/fall_stats.py).
    struct Class {
        name: &'static str, s: f32, hw: f32,
        count: [f32; 3], share: [f32; 3], oct: [[f32; 4]; 2],
        /// Fall of the water per metre: quantiles .25 .5 .75 .9 .95 .99.
        drops: [f32; 6],
        over: [f32; 11],
    }
    const FIT_OVER: [f32; 11] = [6.968, 6.982, 7.031, 7.083, 7.163, 7.443, 7.774, 8.617, 9.781, 12.675, 16.224];
    const FIT: [Class; 2] = [
        Class { name: "fit, slope .25 to .32, 10 windows", s: 0.277, hw: 1.04, count: [1.0, 2.0, 2.75], share: [0.12, 0.22, 0.23],
            oct: [[0.07, 0.12, 0.18, 0.20], [0.09, 0.15, 0.24, 0.29]], drops: [0.16, 0.25, 0.36, 0.48, 0.62, 0.81], over: FIT_OVER },
        Class { name: "fit, slope .32 to .5, 10 windows", s: 0.376, hw: 1.09, count: [4.0, 4.0, 5.0], share: [0.33, 0.40, 0.48],
            oct: [[0.10, 0.18, 0.24, 0.29], [0.14, 0.22, 0.38, 0.67]], drops: [0.19, 0.34, 0.50, 0.68, 0.85, 1.05], over: FIT_OVER },
    ];

    fn coarse(k: &Class, y: f32) -> f32 {
        let a = y.abs().min(31.99);
        let i = (1..10).find(|&i| a < AT[i]).unwrap_or(10);
        k.over[i - 1] + (k.over[i] - k.over[i - 1]) * (a - AT[i - 1]) / (AT[i] - AT[i - 1]) + 0.1 * y
    }
    fn channel_at(k: &Class, x: f64, y: f32) -> Channel {
        let len = 2.0 * k.hw;
        Channel { chain: 7, cyc: (x / f64::from(len)).rem_euclid(4096.0) as f32, len, across: y, half_width: k.hw, depth: 0.2, slope: k.s,
            over: coarse(k, y), fill: coarse(k, 0.0) }
    }
    fn site(k: &Class, x: f64, y: f32) -> Site { Site::flat(x, f64::from(y), [-k.s, 0.0], Ground::Colluvium) }
    fn quantile(v: &mut [f32], q: f64) -> f32 { v.sort_by(f32::total_cmp); v[((v.len() - 1) as f64 * q) as usize] }

    struct Numbers { count: f32, share: f32, oct: [f32; 4], drops: [f32; 6], heights: Vec<f32>, falls: Vec<(f64, f64)> }

    /// The same measurement as on the lidar: 1 m samples of the water line, 96 m windows, a fall is a
    /// run steeper than 0.55 that loses 0.8 m or more. `on` false: form-creeks alone.
    fn numbers(k: &Class, on: bool) -> Numbers {
        const W: usize = 60;
        let n = 96 * W + 128;
        let w: Vec<f32> = (0..n).map(|i| {
            let (x, c) = (i as f64, channel_at(k, i as f64, 0.0));
            let s = site(k, x, 0.0);
            (if on { creek(&s, &c, SEED, 80.0) } else { creeks::creek(&s, &c, SEED) }).water
        }).collect();
        let gauss: Vec<f32> = (-64..=64).map(|d| (-0.5 * (d as f32 / 16.0).powi(2)).exp()).collect();
        let total: f32 = gauss.iter().sum();
        let d: Vec<f32> = w.windows(2).map(|p| p[0] - p[1] + k.s).collect();
        let (mut counts, mut shares, mut octs, mut drops) = (vec![], vec![], vec![], vec![]);
        let (mut heights, mut at) = (vec![], vec![]);
        for v in 0..W {
            let lo = 64 + 96 * v;
            let (mut c, mut sum, mut i) = (0.0, 0.0, lo);
            while i < lo + 96 {
                let a = i;
                while i + 1 < n && d[i] > 0.55 { i += 1; }
                let h: f32 = d[a..i].iter().sum();
                if h >= 0.8 { c += 1.0; sum += h; heights.push(h); at.push((a as f64, i as f64)); }
                i += 1;
            }
            counts.push(c);
            shares.push(sum / (95.0 * k.s));
            drops.push([0.25, 0.5, 0.75, 0.9, 0.95, 0.99].map(|q| quantile(&mut d[lo..lo + 95].to_vec(), q)));
            let mut m: Vec<f32> = (lo..lo + 96).map(|a| w[a] - (0..129).map(|j| gauss[j] * w[a + j - 64]).sum::<f32>() / total).collect();
            octs.push(std::array::from_fn::<f32, 4, _>(|_| {
                let b: Vec<f32> = m.chunks(2).map(|p| (p[0] + p[1]) / 2.0).collect();
                let e = (m.iter().enumerate().map(|(i, v)| (v - b[i / 2]).powi(2)).sum::<f32>() / m.len() as f32).sqrt();
                m = b;
                e
            }));
        }
        let md = |v: Vec<f32>| quantile(&mut v.clone(), 0.5);
        Numbers { count: counts.iter().sum::<f32>() / W as f32, share: md(shares), oct: std::array::from_fn(|i| md(octs.iter().map(|o| o[i]).collect())),
            drops: std::array::from_fn(|i| md(drops.iter().map(|o| o[i]).collect())), heights, falls: at }
    }
    fn quartiles(h: &[f32]) -> [f32; 4] { [0.25, 0.5, 0.75, 0.9].map(|q| quantile(&mut h.to_vec(), q)) }

    #[test]
    fn print_fit() {
        for k in &FIT {
            println!("{}\n  lidar count {:?} share {:?} octaves {:?} drops {:?}", k.name, k.count, k.share, k.oct, k.drops);
            for on in [false, true] {
                let n = numbers(k, on);
                println!("  {} count {:.2} share {:.2} octaves {:.2?} drops {:.2?} heights {:.2?}", if on { "falls " } else { "creeks" }, n.count, n.share, n.oct, n.drops,
                    if n.heights.is_empty() { [0.0; 4] } else { quartiles(&n.heights) });
            }
        }
        for s in [0.12, 0.17, 0.22] {
            let n = numbers(&Class { s, ..FIT[0] }, true);
            println!("slope {s}: {:.2} falls per 96 m", n.count);
        }
    }
}
