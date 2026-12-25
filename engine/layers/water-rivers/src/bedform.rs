//! Pools, riffles and steps inside a reach (water-rivers-0034): CPU twin of
//! `shaders/bedform.slang`, which has the model and its sources.

const MEAN: f32 = 0.5625;
const G: f32 = 9.80665;

#[derive(Clone, Copy, Debug)]
pub struct Bedform {
    /// Metres downstream of the last toe, and from that toe to the next.
    pub x: f32,
    pub gap: f32,
    /// Local depth over the reach mean; the speed ratio is its inverse.
    pub ratio: f32,
    /// Travel time beyond the reach mean's (s).
    pub lag_s: f32,
    pub skew: f32,
    /// 0 smooth or undular, 1 fully breaking jump.
    pub brk: f32,
    pub roller: f32,
    pub tail: f32,
}

/// The reach means a unit is built from. `bed`: bake code (1 cascade, 2 step-pool, 3 plane,
/// 4 pool-riffle, 5 dune-ripple).
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub len: f32,
    pub bed: u32,
    pub slope: f32,
    pub u: f32,
    pub d: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash01(k: f32) -> f32 {
    let mut h = (k as i32 as u32).wrapping_mul(0x8da6_b343) ^ 53u32.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65536.0
}

pub fn amp(bed: u32) -> f32 {
    match bed {
        2 => 1.1,
        4 => 0.95,
        1 => 0.75,
        5 => 0.35,
        _ => 0.25,
    }
}

impl Unit {
    pub fn at(&self, cyc: f32) -> Bedform {
        let k = cyc.floor();
        let f = cyc - k;
        let here = 0.1 + 0.8 * hash01(k);
        let past = f >= here;
        let from = if past { here } else { 0.1 + 0.8 * hash01(k - 1.0) - 1.0 };
        let to = if past { 1.1 + 0.8 * hash01(k + 1.0) } else { here };
        let (gap, x) = ((to - from) * self.len, (f - from) * self.len);
        let t = (x / gap).clamp(0.0, 1.0);
        let a = amp(self.bed);
        let g = 6.75 * t * (1.0 - t) * (1.0 - t);
        let gi = 6.75 * t * t * (0.5 + t * (0.25 * t - 2.0 / 3.0));
        let u = self.u.max(0.05);
        let toe = if past { k } else { k - 1.0 } as i32;
        let side = if toe & 1 == 0 { 1.0 } else { -1.0 };
        let q = u * self.d.max(0.02);
        let lip = u / (1.0 - a * MEAN);
        let u1 = (lip * lip + 2.0 * G * 0.3 * self.slope.clamp(0.0, 0.8) * gap).sqrt();
        let d1 = q / u1;
        let f1 = u1 / (G * d1).sqrt();
        Bedform {
            x,
            gap,
            ratio: 1.0 + a * (g - MEAN),
            lag_s: gap / u * a * (gi - MEAN * t),
            skew: side * g * [0.4, 0.4, 0.4, 0.4, 0.8, 0.6][self.bed.min(5) as usize],
            brk: if self.bed == 5 { 0.0 } else { smooth(1.2, 2.6, f1) },
            roller: (4.7 * d1 * (0.5 * (1.0 + 8.0 * f1 * f1).sqrt() - 1.5)).max(0.15),
            tail: u * (0.7 + (self.d / 0.25).min(2.0)),
        }
    }
}

impl Bedform {
    /// Depth and speed factors at `eta` = across / half width.
    pub fn section(&self, eta: f32) -> (f32, f32) {
        let lean = 1.0 + self.skew * eta.clamp(-1.0, 1.0);
        (self.ratio * lean, lean.powf(2.0 / 3.0) / (self.ratio * (1.0 + 0.095 * self.skew * self.skew)))
    }

    /// Foam share at `x`: dense roller, trail.
    pub fn foam(&self, x: f32) -> (f32, f32) {
        let s = x / self.roller;
        let d = (s - 0.35).max(0.0);
        let trail = 0.34 * smooth(0.2, 1.0, s) * (-(x - self.roller).max(0.0) / self.tail).exp();
        (self.brk * 0.86 * smooth(-0.08, 0.10, s) * (-1.5 * d * d).exp(), self.brk * trail)
    }

    pub fn foam_mean(&self) -> f32 {
        let left = (self.gap - self.roller).max(0.0);
        let body = 0.86 * (1.065 * self.roller).min(self.gap);
        let trail = 0.34 * (0.4 * self.roller.min(self.gap) + self.tail * (1.0 - (-left / self.tail).exp()));
        self.brk * ((body + 0.85 * trail) / self.gap).min(0.9)
    }
}

/// Coverage with mean `p` over a unit normal `n` at any softness (shader `probit_cover`).
pub fn probit_cover(n: f32, p: f32, soft2: f32, lost: f32) -> f32 {
    if p <= 0.0 {
        return 0.0;
    }
    let zp = (2.0 * p.clamp(0.001, 0.999) - 1.0).atanh() / 0.851;
    0.5 + 0.5 * (0.851 * (n + zp * (1.0 + soft2).sqrt()) / (soft2 + lost).sqrt()).tanh()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Big Cottonwood Creek at the canyon mouth in late June.
    const BCC: Unit = Unit { len: 8.7, bed: 2, slope: 0.057, u: 1.36, d: 0.52 };
    const LOW_STEP: Unit = Unit { len: 3.5, bed: 2, slope: 0.049, u: 0.40, d: 0.167 };
    const RIFFLE: Unit = Unit { len: 22.0, bed: 4, slope: 0.006, u: 0.35, d: 0.20 };

    #[test]
    fn units_keep_depth_discharge_and_travel_time() {
        for unit in [BCC, LOW_STEP, RIFFLE, Unit { bed: 1, ..LOW_STEP }, Unit { bed: 3, ..RIFFLE }, Unit { bed: 5, ..RIFFLE }] {
            let n = 400_000;
            let ds = 200.0 / n as f32;
            let (mut depth, mut time, mut worst) = (0.0f64, 0.0f64, 0.0f64);
            let start = unit.at(0.0);
            for i in 0..n {
                let cyc = (i as f32 + 0.5) * ds;
                let b = unit.at(cyc);
                assert!(b.ratio > 0.35 && b.x >= 0.0 && b.x <= b.gap * 1.0001);
                depth += b.ratio as f64;
                // Marched travel time against the closed form.
                time += (ds * unit.len * b.ratio / unit.u) as f64;
                let closed = ((cyc + 0.5 * ds) * unit.len / unit.u) as f64 + unit.at(cyc + 0.5 * ds).lag_s as f64 - start.lag_s as f64;
                worst = worst.max((time - closed).abs());
            }
            assert!((depth / n as f64 - 1.0).abs() < 0.02, "{unit:?}: {}", depth / n as f64);
            assert!(worst < 0.03 * (unit.len / unit.u) as f64, "{unit:?}: {worst} s");
        }
    }

    #[test]
    fn a_leaning_section_carries_the_same_water() {
        for skew in [-0.8f32, -0.3, 0.0, 0.5, 0.8] {
            let b = Bedform { ratio: 1.3, skew, ..BCC.at(0.4) };
            let n = 2000;
            let (mut area, mut q, mut q0) = (0.0, 0.0, 0.0);
            for i in 0..n {
                let eta = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let d = 1.5 * (1.0 - eta * eta);
                let u = d.powf(2.0 / 3.0) / 1.117_606;
                let (kd, ku) = b.section(eta);
                area += d * kd / n as f32;
                q += d * kd * u * ku / n as f32;
                q0 += d * u / n as f32;
            }
            assert!((area / 1.3 - 1.0).abs() < 0.01, "area {area}");
            assert!((q / q0 - 1.0).abs() < 0.01, "skew {skew}: discharge {}", q / q0);
        }
    }

    /// Reach foam shares: measured fully aerated fractions run 0.07 to 0.43 on steep mountain
    /// reaches (Dufficy, Eaton and Moore 2024); a small pool-riffle creek at summer flow is glassy.
    #[test]
    fn foam_follows_the_jump() {
        let mean = |u: &Unit| {
            let n = 200_000;
            (0..n)
                .map(|i| {
                    let b = u.at((i as f32 + 0.5) / n as f32 * 300.0);
                    let (c, t) = b.foam(b.x);
                    (1.0 - (1.0 - c) * (1.0 - t), b.foam_mean())
                })
                .fold((0.0, 0.0), |a, v| (a.0 + v.0 / n as f32, a.1 + v.1 / n as f32))
        };
        let (bcc, low, riffle) = (mean(&BCC), mean(&LOW_STEP), mean(&RIFFLE));
        eprintln!("near, far foam: BCC {bcc:?}, low step-pool {low:?}, pool-riffle {riffle:?}");
        assert!((0.2..0.45).contains(&bcc.0), "{bcc:?}");
        assert!((0.05..0.35).contains(&low.0), "{low:?}");
        assert!(riffle.0 < 0.03, "{riffle:?}");
        for (near, far) in [bcc, low, riffle] {
            assert!((near - far).abs() < 0.03, "near {near} far {far}");
        }
        // White starts at the toe and is gone from the pool's tail.
        let b = BCC.at(0.95);
        assert!(b.foam(0.3 * b.roller).0 > 0.7 && b.foam(b.gap).0 < 0.05);
    }

    #[test]
    fn soft_coverage_keeps_its_mean_when_detail_is_lost() {
        // A unit normal split into a resolved part and a part averaged away.
        let normal = |i: usize, n: usize| {
            let p = (i as f64 + 0.5) / n as f64;
            // Beasley-Springer tail-free inverse by bisection of the logistic twin is not normal
            // enough: use the sum of 12 shuffled uniforms instead.
            let mut s = 0.0;
            let mut x = (p * 4_294_967_296.0) as u64 | 1;
            for _ in 0..12 {
                x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                s += (x >> 40) as f64 / 16_777_216.0;
            }
            (s - 6.0) as f32
        };
        for p in [0.05f32, 0.2, 0.5, 0.8] {
            for lost in [0.0f32, 0.3, 0.8] {
                let n = 100_000;
                let m = (0..n).map(|i| probit_cover(normal(i, n) * (1.0 - lost).sqrt(), p, 0.2, lost)).sum::<f32>() / n as f32;
                assert!((m - p).abs() < 0.015, "p {p} lost {lost}: {m}");
            }
        }
    }
}
