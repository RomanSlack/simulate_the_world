//! Indian ricegrass (ACHY) and needle-and-thread (HECO26) of sandy and gravelly benches.
//!
//! Numbers and sources: docs/research/species/ricegrass-needle.md. The table entries carry the
//! tuft; [`achy_head`] and [`heco_head`] grow one seed head each, which no entry can: ricegrass
//! forks into hair-thin pairs with one cream spikelet per tip, needle-and-thread carries a few
//! spikelets with 10 to 16 cm awns that stand straight in June and curl as they ripen in July.
//! Pure functions of (integer address, seed); every count comes from `pcg4d` integers.

use super::spec::*;
use std::f32::consts::{PI, TAU};

/// Rolled bunchgrass leaf: Idaho fescue, the closest measured one (measured-optics.md).
const THREAD_GREEN: [f32; 3] = [0.085, 0.107, 0.046];

pub const ACHY: Species = Species { code: "ACHY", name: "Indian ricegrass", green: THREAD_GREEN, green_t: 0.058, cured: [0.330, 0.240, 0.118], cured_share: 0.38, head: ACHY_RIPE, leaf_m: 0.26, culm_m: 0.47, width_m: 0.0007, base_r_m: 0.05, lean: [0.10, 0.60], droop: 0.6, crown_r_m: 0.20, leaves: 100, culms: 12, involute: true, head_type: 2 };
pub const HECO26: Species = Species { code: "HECO26", name: "needle-and-thread", green: THREAD_GREEN, green_t: 0.058, cured: [0.330, 0.235, 0.112], cured_share: 0.45, head: HECO_RIPE, leaf_m: 0.28, culm_m: 0.60, width_m: 0.0010, base_r_m: 0.04, lean: [0.20, 0.95], droop: 0.5, crown_r_m: 0.18, leaves: 80, culms: 6, involute: true, head_type: 3 };

/// Ripe heads: cream papery glumes (ricegrass), silver glumes and awns (needle-and-thread).
/// Hue from photos, brightness an estimate. On 25 June both are ripe at 1,400 m (Blaisdell 1958, table 1).
pub const ACHY_RIPE: [f32; 3] = [0.41, 0.345, 0.235];
pub const HECO_RIPE: [f32; 3] = [0.42, 0.375, 0.270];
/// The stalk below the head is still green while the head is already cream (photos).
pub const CULM_GREEN: [f32; 3] = [0.110, 0.139, 0.060];
/// Leaves of earlier years (the engine's `WEATHERED`, `WEATHERED_SHARE`).
const WEATHERED: [f32; 3] = [0.195, 0.155, 0.112];
const WEATHERED_SHARE: f32 = 0.20;

/// Days later per metre of climb: 4 days per 122 m (Hopkins, in Vitasse et al. 2018).
const DAYS_PER_M: f32 = 4.0 / 122.0;

pub const ACHY_EXTRA: Extra = Extra { head_len_m: 0.145, head_width_m: 0.110, nod_rad: 0.15, awn_m: 0.0, spikelets: 34, pheno: [76.0, 146.0, 162.0, 179.0, 196.0], leaf_range_m: [0.05, 0.30], culm_range_m: [0.25, 0.70], stands: &[("Semi-Desert Grassland", 2.5, 0.27), ("Semi-Desert Shrub-Steppe", 1.5, 0.17), ("Big Sagebrush", 1.0, 0.12)] };
pub const HECO_EXTRA: Extra = Extra { head_len_m: 0.295, head_width_m: 0.235, nod_rad: 0.45, awn_m: 0.130, spikelets: 15, pheno: [72.0, 147.0, 160.0, 177.0, 191.0], leaf_range_m: [0.10, 0.30], culm_range_m: [0.30, 0.91], stands: &[("Semi-Desert Grassland", 2.0, 0.18), ("Big Sagebrush", 1.0, 0.10), ("Semi-Desert Shrub-Steppe", 1.0, 0.10)] };

fn lanes(addr: [u32; 3], seed: u32, lane: u32) -> [u32; 4] {
    let a = pcg4d([addr[0], addr[1], addr[2], seed]);
    pcg4d([a[0], a[1], a[2], a[3] ^ lane])
}

fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// State of the heads and leaves on a day of the year at an elevation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    /// Heads out of the sheath, ripe (cream or silver; awns curled), seeds fallen, leaves cured.
    pub out: f32,
    pub ripe: f32,
    pub shed: f32,
    pub cured: f32,
}

pub fn phase(e: &Extra, day: f32, elev_m: f32) -> Phase {
    let d = day - (elev_m - 1400.0) * DAYS_PER_M;
    let [_, out, ripe, half, all] = e.pheno;
    Phase {
        out: smooth(out - 8.0, out + 8.0, d),
        ripe: smooth(ripe - 16.0, ripe + 6.0, d),
        shed: smooth(ripe + 2.0, ripe + 30.0, d),
        // 5% at the mirror day, 95% at `all`
        cured: 1.0 / (1.0 + (3.0 * (half - d) / (all - half)).exp()),
    }
}

/// Head colour on that day; for the engine's `head`.
pub fn heco_head_color(day: f32, elev_m: f32) -> [f32; 3] {
    mix(HECO_UNRIPE, HECO_RIPE, phase(&HECO_EXTRA, day, elev_m).ripe)
}
const HECO_UNRIPE: [f32; 3] = [0.250, 0.250, 0.130];

fn tuft(s: &Species, leaves: u32, culms: u32, size: f32) -> Tuft {
    Tuft { leaves, culms, leaf_m: s.leaf_m * size, culm_m: s.culm_m * size, base_r_m: s.base_r_m * size, crown_r_m: s.crown_r_m * size }
}

/// Plant size 0.75 to 1.25, as the engine draws it.
pub fn achy_tuft(addr: [u32; 3], seed: u32) -> Tuft {
    let h = lanes(addr, seed, 0xac41);
    tuft(&ACHY, 60 + h[0] % 81, 2 + h[1] % 11 + h[2] % 11, 0.75 + 0.5 * unit(h[3]))
}

pub fn heco_tuft(addr: [u32; 3], seed: u32) -> Tuft {
    let h = lanes(addr, seed, 0x4ec0);
    tuft(&HECO26, 40 + h[0] % 81, h[1] % 7 + h[2] % 7, 0.75 + 0.5 * unit(h[3]))
}

type V3 = [f32; 3];
fn add(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * k)
}
fn norm(a: V3) -> V3 {
    let l = a.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    a.map(|x| x / l)
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `d` tilted by `angle` towards azimuth `az` around itself.
fn tilt(d: V3, angle: f32, az: f32) -> V3 {
    let e = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = norm(cross(d, e));
    let v = cross(d, u);
    let (s, c) = angle.sin_cos();
    norm(add(add(d.map(|x| x * c), u, s * az.cos()), v, s * az.sin()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Rachis,
    Branch,
    Glume,
    Seed,
    /// Twisted dark lower third of the awn, then its pale limb.
    AwnColumn,
    AwnLimb,
}

/// A straight piece of a head: z up the stalk, origin at the lowest node, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: V3,
    pub b: V3,
    pub width_m: f32,
    pub part: Part,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub segs: Vec<Seg>,
    pub spikelets: u32,
}

impl Head {
    /// (length along the stalk, largest width across it), metres.
    pub fn envelope(&self) -> (f32, f32) {
        let (mut lo, mut hi, mut r) = (f32::MAX, f32::MIN, 0.0f32);
        for p in self.segs.iter().flat_map(|s| [s.a, s.b]) {
            lo = lo.min(p[2]);
            hi = hi.max(p[2]);
            r = r.max(p[0].hypot(p[1]));
        }
        (hi - lo, 2.0 * r)
    }

    /// Area seen from the side (mean of 8 directions), m^2, without overlap.
    pub fn side_area(&self) -> f32 {
        self.segs
            .iter()
            .map(|s| {
                let d = add(s.b, s.a, -1.0);
                (0..8).map(|k| (k as f32 * PI / 8.0).sin_cos()).map(|(sn, cs)| (d[0] * cs + d[1] * sn).hypot(d[2])).sum::<f32>() / 8.0 * s.width_m
            })
            .sum()
    }
}

/// Hair-thin panicle branch, awn limb and column widths (estimates from photos).
const BRANCH_W: f32 = 0.00025;
const AWN_W: f32 = 0.00025;
const COLUMN_W: f32 = 0.00045;
const ACHY_GLUME_M: f32 = 0.0065;

struct Tip {
    at: V3,
    dir: V3,
}

struct Grow {
    addr: [u32; 3],
    seed: u32,
    lane: u32,
    segs: Vec<Seg>,
    tips: Vec<Tip>,
}

impl Grow {
    fn next(&mut self) -> [f32; 4] {
        self.lane += 1;
        lanes(self.addr, self.seed, self.lane).map(unit)
    }

    /// A ricegrass branch with `tips` spikelets: forks in two until each hair holds one.
    fn fork(&mut self, from: V3, dir: V3, len: f32, tips: u32) {
        let u = self.next();
        // kinked where it forks
        let d = tilt(dir, 0.25 * u[0], TAU * u[1]);
        let to = add(from, d, len);
        self.segs.push(Seg { a: from, b: to, width_m: BRANCH_W, part: Part::Branch });
        if tips < 2 {
            self.tips.push(Tip { at: to, dir: d });
            return;
        }
        let (half, az) = (0.45 + 0.40 * u[2], TAU * u[3]);
        // the shorter pedicel of a pair is half as long as the longer (Barkworth)
        let short = if tips == 2 { 0.5 } else { 0.85 };
        self.fork(to, tilt(d, half, az), 0.62 * len, tips.div_ceil(2));
        self.fork(to, tilt(d, half, az + PI), 0.62 * len * short, tips / 2);
    }
}

/// One ricegrass panicle: 5 to 7 nodes, two branches each, 4 or 3 spikelets on the lower
/// branches and 2 or 1 on the upper, cream glumes gaping round one dark seed.
pub fn achy_head(addr: [u32; 3], seed: u32, p: &Phase) -> Head {
    let h = lanes(addr, seed, 0x9a1c);
    let (len, width) = (0.09 + 0.11 * unit(h[0]), 0.08 + 0.06 * unit(h[1]));
    let nodes = 5 + h[2] % 3;
    let mut g = Grow { addr, seed, lane: 0x1000, segs: vec![], tips: vec![] };
    let top = 0.72 * len;
    g.segs.push(Seg { a: [0.0; 3], b: [0.0, 0.0, top], width_m: 0.0006, part: Part::Rachis });
    for i in 0..nodes {
        let v = i as f32 / (nodes - 1) as f32;
        for side in 0..2u32 {
            let q = lanes(addr, seed, 0x2000 + i * 2 + side);
            let tips = if 2 * i < nodes { 4 - (q[0] & 7 < 3) as u32 } else { 2 - (q[0] & 7 < 2) as u32 };
            // ascending to strongly spreading: 35 to 80 degrees from the stalk
            let angle = 0.61 + 0.78 * unit(q[1]);
            let az = 2.4 * i as f32 + PI * side as f32 + 0.6 * unit(q[2]);
            let l = (0.36 - 0.14 * v) * width * (0.8 + 0.4 * unit(q[3]));
            g.fork([0.0, 0.0, top * v], tilt([0.0, 0.0, 1.0], angle, az), l, tips);
        }
    }
    // The drawn length and width are the measured ones: stretch the sketch to them.
    let (l0, w0) = Head { segs: g.segs.clone(), spikelets: 0 }.envelope();
    let fit = |q: V3| [q[0] * width / w0, q[1] * width / w0, q[2] * len / l0];
    for s in &mut g.segs {
        (s.a, s.b) = (fit(s.a), fit(s.b));
    }
    let spikelets = g.tips.len() as u32;
    let gape = 0.08 + 0.35 * p.ripe;
    for (k, t) in g.tips.iter().enumerate() {
        let (at, q) = (fit(t.at), lanes(addr, seed, 0x3000 + k as u32));
        let az = TAU * unit(q[0]);
        for side in 0..2 {
            let d = tilt(t.dir, gape, az + PI * side as f32);
            g.segs.push(Seg { a: at, b: add(at, d, ACHY_GLUME_M), width_m: 0.0013, part: Part::Glume });
        }
        if q[1] >> 16 >= (p.shed * 65536.0) as u32 {
            g.segs.push(Seg { a: at, b: add(at, t.dir, 0.003), width_m: 0.0024, part: Part::Seed });
        }
    }
    Head { segs: g.segs, spikelets }
}

/// One needle-and-thread panicle: 4 to 6 nodes, two ascending branches each with one or two
/// spikelets; the awn is straight while unripe and its limb curls up to one turn when ripe.
pub fn heco_head(addr: [u32; 3], seed: u32, p: &Phase) -> Head {
    let h = lanes(addr, seed, 0x7eed);
    let rachis = 0.10 + 0.10 * unit(h[0]);
    let nodes = 4 + h[1] % 3;
    let mut segs = vec![Seg { a: [0.0; 3], b: [0.0, 0.0, 0.85 * rachis], width_m: 0.0007, part: Part::Rachis }];
    let mut spikelets = 0;
    for i in 0..nodes {
        let from = [0.0, 0.0, 0.85 * rachis * i as f32 / (nodes - 1) as f32];
        for side in 0..2u32 {
            let q = lanes(addr, seed, 0x4000 + i * 2 + side);
            let az = 2.4 * i as f32 + PI * side as f32 + 0.8 * unit(q[1]);
            let dir = tilt([0.0, 0.0, 1.0], 0.30 + 0.45 * unit(q[2]), az);
            let fork = add(from, dir, 0.015 + 0.020 * unit(q[3]));
            segs.push(Seg { a: from, b: fork, width_m: BRANCH_W, part: Part::Branch });
            let n = 1 + (q[0] & 1);
            for k in 0..n {
                spikelets += 1;
                let r = lanes(addr, seed, 0x5000 + (i * 2 + side) * 2 + k);
                let u = r.map(unit);
                let d = tilt(dir, 0.10 + 0.20 * u[0], TAU * u[1]);
                let foot = add(fork, d, 0.008);
                segs.push(Seg { a: fork, b: foot, width_m: BRANCH_W, part: Part::Branch });
                let glume = 0.019 + 0.006 * u[2];
                for s in [-1.0, 1.0] {
                    segs.push(Seg { a: foot, b: add(foot, tilt(d, 0.05 + 0.15 * p.ripe, az + s * PI * 0.5), glume), width_m: 0.0012, part: Part::Glume });
                }
                if r[3] >> 16 < (p.shed * 65536.0) as u32 {
                    continue; // the seed leaves with its awn, the glumes stay
                }
                let v = lanes(addr, seed, 0x6000 + (i * 2 + side) * 2 + k).map(unit);
                let awn = 0.10 + 0.06 * v[0];
                let mut at = add(foot, d, 0.010);
                segs.push(Seg { a: foot, b: at, width_m: 0.0010, part: Part::Seed });
                // unripe awns bend up towards the light
                let mut t = norm(add(d, [0.0, 0.0, 1.0], 0.35));
                let to = add(at, t, awn / 3.0);
                segs.push(Seg { a: at, b: to, width_m: COLUMN_W, part: Part::AwnColumn });
                at = to;
                let axis = tilt(t, PI * 0.5, TAU * v[1]);
                let turn = 0.4 + (TAU - 0.4) * (0.15 + 0.85 * v[2]) * p.ripe;
                for _ in 0..12 {
                    // rotate the heading about a fixed axis: a loose coil
                    let (s, c) = (turn / 12.0).sin_cos();
                    t = norm(add(t.map(|x| x * c), cross(axis, t), s));
                    let to = add(at, t, awn * 2.0 / 3.0 / 12.0);
                    segs.push(Seg { a: at, b: to, width_m: AWN_W, part: Part::AwnLimb });
                    at = to;
                }
            }
        }
    }
    Head { segs, spikelets }
}

/// Mean side area of one head (m^2) on 25 June, the far twin of the grown heads.
pub const ACHY_HEAD_AREA: f32 = 8.06e-4;
pub const HECO_HEAD_AREA: f32 = 1.25e-3;
/// Mean area of leaves and culms of one tuft seen from straight above (m^2).
pub const ACHY_TOP_AREA: f32 = 0.0153;
pub const HECO_TOP_AREA: f32 = 0.0163;

/// Areas of one tuft seen from the side and from above: (leaves, stalks, heads), m^2, for its
/// mean blade: the engine's length 0.38 to 1.22, width 0.6 to 1.3, taper 1 - t^3.
fn areas(s: &Species, e: &Extra, t: &Tuft, head_area: f32) -> ([f32; 3], [f32; 3]) {
    let lean = 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
    let leaf = t.leaves as f32 * t.leaf_m * 0.80 * s.width_m * 0.95 * 0.75;
    let stalk = t.culms as f32 * (t.culm_m * 0.895 - e.head_len_m).max(0.05) * 0.0012;
    let heads = t.culms as f32 * head_area;
    // an open head shows about as much from above as from the side
    ([leaf * lean.cos(), stalk * 0.95, heads], [leaf * lean.sin(), stalk * 0.30, heads])
}

fn mean_tuft(s: &Species) -> Tuft {
    tuft(s, s.leaves, s.culms, 1.0)
}

fn colour(s: &Species, e: &Extra, t: &Tuft, head_area: f32) -> [f32; 3] {
    let a = areas(s, e, t, head_area).0;
    let leaf = mix(mix(s.green, s.cured, s.cured_share), WEATHERED, WEATHERED_SHARE);
    std::array::from_fn(|c| (leaf[c] * a[0] + CULM_GREEN[c] * a[1] + s.head[c] * a[2]) / (a[0] + a[1] + a[2]))
}

/// Mean reflectance of what a tuft shows from the side on 25 June at 1,400 m.
pub fn achy_mean_reflectance() -> [f32; 3] {
    colour(&ACHY, &ACHY_EXTRA, &mean_tuft(&ACHY), ACHY_HEAD_AREA)
}
pub fn heco_mean_reflectance() -> [f32; 3] {
    colour(&HECO26, &HECO_EXTRA, &mean_tuft(&HECO26), HECO_HEAD_AREA)
}

/// Ground hidden by the blades themselves from straight above, for `n` tufts per m^2.
pub fn achy_cover(n: f32) -> f32 {
    1.0 - (-n * ACHY_TOP_AREA).exp()
}
pub fn heco_cover(n: f32) -> f32 {
    1.0 - (-n * HECO_TOP_AREA).exp()
}
/// Ground inside the tufts' outlines (canopy cover as range surveys mean it).
pub fn outline_cover(s: &Species, n: f32) -> f32 {
    1.0 - (-n * PI * s.crown_r_m * s.crown_r_m).exp()
}

#[cfg(test)]
#[allow(clippy::needless_range_loop, clippy::assertions_on_constants)]
mod tests {
    use super::*;

    const N: u32 = 2000;
    const JUNE25: f32 = 176.0;

    fn mean(f: impl Fn(u32) -> f32) -> f32 {
        (0..N).map(f).sum::<f32>() / N as f32
    }
    fn near(a: f32, b: f32, tol: f32, what: &str) {
        assert!((a / b - 1.0).abs() < tol, "{what}: {a} against {b}");
    }
    fn at(i: u32) -> [u32; 3] {
        [i, 7 * i + 3, 26]
    }

    #[test]
    fn tufts_stay_in_the_table() {
        for (s, e, f) in [(&ACHY, &ACHY_EXTRA, achy_tuft as fn([u32; 3], u32) -> Tuft), (&HECO26, &HECO_EXTRA, heco_tuft)] {
            near(mean(|i| f(at(i), 1).leaves as f32), s.leaves as f32, 0.03, "leaves");
            near(mean(|i| f(at(i), 1).culms as f32), s.culms as f32, 0.04, "culms");
            for i in 0..N {
                let t = f(at(i), 1);
                assert_eq!(t, f(at(i), 1));
                // the engine draws leaves at 0.8 and culms at 0.895 of the entry on average
                let (l, c) = (t.leaf_m * 0.8, t.culm_m * 0.895);
                assert!(l >= e.leaf_range_m[0] && l <= e.leaf_range_m[1], "leaf {l}");
                assert!(c >= e.culm_range_m[0] && c <= e.culm_range_m[1], "culm {c}");
                assert!(t.leaves + t.culms <= 190 && t.crown_r_m < t.culm_m);
            }
        }
        assert!(ACHY.width_m * 1.3 <= 0.001 && ACHY.width_m * 0.6 >= 0.0001); // 0.1 to 1 mm
        assert!(HECO26.base_r_m * 1.25 <= 0.0508); // 4 inches across at most
        assert!(ACHY.leaves + ACHY.culms <= 128 && HECO26.leaves + HECO26.culms <= 128);
    }

    #[test]
    fn ricegrass_heads_match_the_flora() {
        let p = phase(&ACHY_EXTRA, JUNE25, 1400.0);
        let (mut n, mut lo, mut hi, mut angles) = (0, u32::MAX, 0, vec![]);
        for i in 0..N {
            let h = achy_head(at(i), 5, &p);
            assert_eq!(h, achy_head(at(i), 5, &p));
            let branches = Head { segs: h.segs.iter().filter(|s| matches!(s.part, Part::Branch | Part::Rachis)).copied().collect(), spikelets: 0 };
            let (l, w) = branches.envelope();
            assert!((0.0899..=0.2001).contains(&l) && (0.0799..=0.1401).contains(&w), "{l} {w}");
            n += h.spikelets;
            lo = lo.min(h.spikelets);
            hi = hi.max(h.spikelets);
            for s in h.segs.iter().filter(|s| s.part == Part::Branch && s.a[0].hypot(s.a[1]) < 1e-6) {
                let d = norm(add(s.b, s.a, -1.0));
                angles.push(d[2].acos().to_degrees());
            }
        }
        near(n as f32 / N as f32, ACHY_EXTRA.spikelets as f32, 0.03, "spikelets");
        assert!(lo >= 20 && hi <= 50, "{lo} {hi}");
        near(mean(|i| achy_head(at(i), 5, &p).envelope().0), ACHY_EXTRA.head_len_m, 0.06, "head length");
        angles.sort_by(f32::total_cmp);
        let q = |f: f32| angles[(f * angles.len() as f32) as usize];
        println!("ACHY spikelets {lo} to {hi}, branch angle p5 {} p50 {} p95 {}", q(0.05), q(0.5), q(0.95));
        assert!(q(0.05) > 25.0 && q(0.5) > 45.0 && q(0.5) < 70.0 && q(0.95) < 95.0);
    }

    #[test]
    fn needle_awns_match_the_sources() {
        let p = phase(&HECO_EXTRA, 146.0, 1400.0);
        let ripe = Phase { out: 1.0, ripe: 1.0, shed: 0.0, cured: 0.3 };
        let awn = |h: &Head| -> Vec<(f32, f32)> {
            // (arc length, distance end to end) of each awn
            h.segs.chunk_by(|_, b| matches!(b.part, Part::AwnLimb)).filter(|c| c[0].part == Part::AwnColumn).map(|c| {
                let l = c.iter().map(|s| add(s.b, s.a, -1.0).iter().map(|x| x * x).sum::<f32>().sqrt()).sum();
                (l, add(c[c.len() - 1].b, c[0].a, -1.0).iter().map(|x| x * x).sum::<f32>().sqrt())
            }).collect()
        };
        let (mut june, mut july, mut count) = ((0.0, 0.0), (0.0, 0.0), 0u32);
        let (mut env, mut spikes) = ((0.0, 0.0), 0);
        for i in 0..N {
            let (a, b) = (heco_head(at(i), 9, &p), heco_head(at(i), 9, &ripe));
            assert_eq!(a, heco_head(at(i), 9, &p));
            assert!((8..=24).contains(&a.spikelets));
            spikes += a.spikelets;
            assert_eq!(awn(&b).len() as u32, b.spikelets);
            for (l, e) in awn(&a) {
                assert!((0.099..=0.161).contains(&l), "awn {l}");
                june = (june.0 + l, june.1 + e);
            }
            for (l, e) in awn(&b) {
                july = (july.0 + l, july.1 + e);
                count += 1;
            }
            let e = a.envelope();
            env = (env.0 + e.0 / N as f32, env.1 + e.1 / N as f32);
        }
        near(july.0 / count as f32, HECO_EXTRA.awn_m, 0.02, "awn length");
        near(spikes as f32 / N as f32, HECO_EXTRA.spikelets as f32, 0.03, "spikelets");
        println!("HECO head envelope {env:?}, awn chord over length June {} ripe {}", june.1 / june.0, july.1 / july.0);
        near(env.0, HECO_EXTRA.head_len_m, 0.05, "head length");
        near(env.1, HECO_EXTRA.head_width_m, 0.10, "head width");
        assert!(june.1 / june.0 > 0.95 && july.1 / july.0 < 0.75, "straight in June, curled when ripe");
    }

    #[test]
    fn calendar() {
        let (a, h) = (phase(&ACHY_EXTRA, JUNE25, 1400.0), phase(&HECO_EXTRA, JUNE25, 1400.0));
        println!("25 June: {a:?} {h:?}");
        assert!(a.out == 1.0 && a.ripe == 1.0 && h.out == 1.0 && h.ripe == 1.0);
        assert!((a.cured - ACHY.cured_share).abs() < 0.03 && (h.cured - HECO26.cured_share).abs() < 0.03);
        // needle-and-thread at 1,400 m: silver and still awned in mid June, bare glumes in mid July
        let j = phase(&HECO_EXTRA, 162.0, 1400.0);
        assert!(j.ripe > 0.8 && j.shed < 0.4 && phase(&HECO_EXTRA, 192.0, 1400.0).shed == 1.0);
        // later upslope, by Hopkins' rule
        let up = phase(&HECO_EXTRA, 162.0 + 13.1148, 1800.0);
        assert!((up.ripe - j.ripe).abs() < 1e-3);
        let c = heco_head_color(JUNE25, 1400.0);
        for k in 0..3 {
            near(c[k], HECO26.head[k], 0.02, "unripe head colour");
        }
    }

    #[test]
    fn far_equals_near() {
        let (pa, ph) = (phase(&ACHY_EXTRA, JUNE25, 1400.0), phase(&HECO_EXTRA, JUNE25, 1400.0));
        let (ha, hh) = (mean(|i| achy_head(at(i), 5, &pa).side_area()), mean(|i| heco_head(at(i), 9, &ph).side_area()));
        println!("head side area ACHY {ha:e} HECO {hh:e}; share of the envelope {} {}", ha / (0.145 * 0.110), hh / (0.295 * 0.235));
        let run = |s: &Species, e: &Extra, f: fn([u32; 3], u32) -> Tuft, head: &dyn Fn([u32; 3]) -> f32| {
            // every tuft with its own heads (two grown per tuft stand for all of them)
            let (mut side, mut top) = ([0.0f32; 3], 0.0f32);
            for i in 0..N {
                let t = f(at(i), 1);
                let (a, b) = areas(s, e, &t, 0.5 * (head(at(2 * i)) + head(at(2 * i + 1))));
                for k in 0..3 {
                    side[k] += a[k] / N as f32;
                }
                top += b.iter().sum::<f32>() / N as f32;
            }
            let leaf = mix(mix(s.green, s.cured, s.cured_share), WEATHERED, WEATHERED_SHARE);
            let c: [f32; 3] = std::array::from_fn(|c| (leaf[c] * side[0] + CULM_GREEN[c] * side[1] + s.head[c] * side[2]) / side.iter().sum::<f32>());
            (c, top)
        };
        let a = run(&ACHY, &ACHY_EXTRA, achy_tuft, &|x| achy_head(x, 5, &pa).side_area());
        let h = run(&HECO26, &HECO_EXTRA, heco_tuft, &|x| heco_head(x, 9, &ph).side_area());
        println!("near mean and top area: ACHY {a:?} HECO {h:?}; far {:?} {:?}", achy_mean_reflectance(), heco_mean_reflectance());
        println!("blade cover at 1 per m2: {} {}; outline {} {}", achy_cover(1.0), heco_cover(1.0), outline_cover(&ACHY, 1.0), outline_cover(&HECO26, 1.0));
        near(ha, ACHY_HEAD_AREA, 0.03, "ACHY head area");
        near(hh, HECO_HEAD_AREA, 0.03, "HECO head area");
        for k in 0..3 {
            near(a.0[k], achy_mean_reflectance()[k], 0.03, "ACHY colour");
            near(h.0[k], heco_mean_reflectance()[k], 0.03, "HECO colour");
        }
        near(a.1, ACHY_TOP_AREA, 0.03, "ACHY top area");
        near(h.1, HECO_TOP_AREA, 0.03, "HECO top area");
        for (s, e) in [(&ACHY, &ACHY_EXTRA), (&HECO26, &HECO_EXTRA)] {
            for (name, n, cover) in e.stands {
                assert!((outline_cover(s, *n) - cover).abs() < 0.01, "{name} {}", outline_cover(s, *n));
            }
        }
    }
}
