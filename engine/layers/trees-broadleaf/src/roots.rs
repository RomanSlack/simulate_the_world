//! Roots laid bare around a trunk: which ones, how thick, and how far they stand out of the soil.
//!
//! A pure function of the tree's own seed, its kind, the radius of its collar and the soil lost at
//! the point (a worn path, a cut bank, sheet erosion). It evaluates one point from the 3 nearest
//! main roots, so a shader can call it per pixel; `fp` is the pixel footprint, and a wide one gets
//! the mean of what a narrow one shows. Sources, and which numbers are estimates:
//! docs/research/landforms/roots.md. How many roots and forks there are comes from integers only.
//!
//! Needs nothing but `std`: `rustc --edition 2024 -O --test layers/trees-broadleaf/src/roots.rs`.
#![allow(dead_code)]

use std::f32::consts::TAU;

/// Lane bind-cracks, stream 52.
const STREAM: u32 = 52 * 256;

/// Root habit. Taper, forks and reach are the mature rows of Kalliokoski et al. 2008, tables 4, 6, 7.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Fewest main roots near the surface, and how many counts there are.
    pub n: [u32; 2],
    /// Sum of their squared diameters over the squared diameter of the collar.
    pub area: f32,
    /// Diameter over its start after x metres: 1 / (1 + a x + b x^2), along main and side roots.
    pub main: [f32; 2],
    pub side: [f32; 2],
    /// Metres between forks.
    pub fork: f32,
    /// Mean reach of a grown tree, m.
    pub reach: f32,
    /// Depth of the top of a running root: least, and the range above it, m (estimate).
    pub depth: [f32; 2],
}

/// Norway spruce, for Engelmann spruce and the firs: shallow plates.
pub const SPRUCE: Kind = Kind { n: [6, 5], area: 0.95, main: [1.739, -0.043], side: [1.409, -0.095], fork: 0.57, reach: 8.7, depth: [0.01, 0.20] };
/// Scots pine on dry ground, for lodgepole and limber pine: half of the wood is in deep roots.
pub const PINE: Kind = Kind { n: [5, 4], area: 0.60, main: [1.216, 1.990], side: [1.790, -0.356], fork: 0.47, reach: 6.0, depth: [0.04, 0.25] };
/// Silver birch, for aspen, cottonwood, maple and oak: many thin roots that run far.
pub const BROAD: Kind = Kind { n: [7, 5], area: 0.50, main: [1.112, -0.022], side: [1.801, -0.462], fork: 0.73, reach: 11.6, depth: [0.03, 0.30] };

#[derive(Clone, Copy, Debug)]
pub struct Trunk {
    /// `Tree::look`, or the seed of an `ExtTree` with three zeros.
    pub seed: [u32; 4],
    pub kind: Kind,
    /// Radius of the stem at the ground, m (`root_contacts` w).
    pub collar: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bare {
    /// Height over the soil, m, mean over the footprint.
    pub up: f32,
    /// Share of the footprint that is root.
    pub cover: f32,
    /// Of the root that covers most: radius (m), unit direction it runs in, metres from the
    /// collar, and an id for its bark. Zero where there is none.
    pub radius: f32,
    pub dir: [f32; 2],
    pub along: f32,
    pub id: u32,
}

/// pcg4d (Jarzynski and Olano 2020), the same as `procgen-core::seed::pcg4d`.
fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for r in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        if r == 0 { v = v.map(|x| x ^ (x >> 16)); }
    }
    v
}

fn hash(t: &Trunk, root: u32, fork: u32) -> [u32; 4] {
    pcg4d(pcg4d([t.seed[0] ^ root, t.seed[1] ^ fork, t.seed[2], t.seed[3] ^ STREAM]))
}

/// Low and high half of a word, each in [0, 1).
fn halves(w: u32) -> [f32; 2] { [(w & 0xffff) as f32 / 65536.0, (w >> 16) as f32 / 65536.0] }

fn taper(c: [f32; 2], x: f32) -> f32 { 1.0 / (1.0 + c[0] * x + c[1] * x * x) }

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Trunk {
    pub fn count(&self) -> u32 { self.kind.n[0] + hash(self, u32::MAX, 0)[0] % self.kind.n[1] }
    /// Where the roots end: 38 trunk diameters (Day et al. 2010), no further than a grown tree's.
    pub fn reach(&self) -> f32 { (38.0 * 2.0 * self.collar / 1.3).min(self.kind.reach) }
}

/// A main root: everything but the distance along it.
struct Main { theta: f32, d0: f32, depth: f32, phase: [f32; 4], len: [f32; 3] }

fn main_root(t: &Trunk, k: u32, n: u32) -> Main {
    let h = hash(t, k, 0);
    let ([a, b], [c, d], [e, f], [g, _]) = (halves(h[0]), halves(h[1]), halves(h[2]), halves(h[3]));
    Main {
        theta: TAU * (k as f32 + 0.5 + 0.6 * (a - 0.5)) / n as f32,
        d0: 2.0 * t.collar * (t.kind.area * (0.5 + b) / n as f32).sqrt(),
        depth: t.kind.depth[0] + t.kind.depth[1] * c * c,
        phase: [TAU * d, TAU * e, TAU * f, TAU * g],
        len: [7.0 + 3.0 * b, 2.0 + 1.5 * d, 0.7 + 0.4 * e],
    }
}

impl Main {
    /// Diameter s metres from the collar.
    fn d(&self, t: &Trunk, s: f32) -> f32 {
        let end = t.reach();
        self.d0 * taper(t.kind.main, s) * (1.0 - smooth(0.8 * end, end, s))
    }
    /// How far it has wandered sideways (m), and the slope of that.
    fn wander(&self, s: f32) -> (f32, f32) {
        let (mut w, mut dw) = (0.0, 0.0);
        for (i, a) in [0.03f32, 0.04, 0.04].into_iter().enumerate() {
            let l = self.len[i];
            let (sn, cs) = (TAU * s / l + self.phase[i]).sin_cos();
            w += a * l * sn;
            dw += a * TAU * cs;
        }
        let r = s / (s + 1.0);
        (w * r, dw * r + w / ((s + 1.0) * (s + 1.0)))
    }
    /// Height of its top over the soil as it was before anything washed away, m.
    fn top(&self, t: &Trunk, s: f32) -> f32 {
        let near = (-s / (1.9 * t.collar)).exp(); // the zone of rapid taper ends at 2.5 trunk diameters
        let wave = 0.35 * self.depth * (TAU * s / (0.5 * self.len[1]) + self.phase[3]).sin();
        0.5 * self.d0 * near + (wave - self.depth) * (1.0 - near)
    }
}

/// Adds one root to the answer. y: distance from its middle line; half axes a (across), b (up);
/// zc: height of its middle over the soil.
fn lay(o: &mut Bare, y: f32, a: f32, b: f32, zc: f32, fp: f32, tag: (f32, [f32; 2], f32, u32)) {
    if zc + b <= 0.0 || a <= 1e-5 { return; }
    let w = if zc >= 0.0 { a } else { a * (1.0 - (zc / b) * (zc / b)).max(0.0).sqrt() };
    let fp = fp.max(0.02 * a);
    let (lo, hi) = ((y - 0.5 * fp).max(-w), (y + 0.5 * fp).min(w));
    if hi <= lo { return; }
    let cover = (hi - lo) / fp;
    // the area under the ellipse between lo and hi
    let f = |y: f32| { let q = (y / a).clamp(-1.0, 1.0); 0.5 * a * b * (q * (1.0 - q * q).max(0.0).sqrt() + q.asin()) };
    let up = ((zc * (hi - lo) + f(hi) - f(lo)) / fp).max(0.0);
    // where roots cross, the higher one shows; side by side in a wide footprint they add up
    let add = (0.25 * fp / w).min(1.0);
    if cover > o.cover { (o.radius, o.dir, o.along, o.id) = tag; }
    o.up = o.up.max(up) + add * o.up.min(up);
    o.cover = 1.0 - (1.0 - o.cover) * (1.0 - cover);
}

fn root(t: &Trunk, k: u32, n: u32, [r, theta]: [f32; 2], bared: f32, fp: f32, o: &mut Bare) {
    let m = main_root(t, k, n);
    let s = r - t.collar;
    let mut a = theta - m.theta;
    a -= TAU * (a / TAU).round();
    let (w, dw) = m.wander(s);
    let slope = dw - w / r;
    let y = r * a - w;
    let run = |slope: f32| { // unit direction of a root that leaves the ray at this slope
        let ((sn, cs), l) = (theta.sin_cos(), (1.0 + slope * slope).sqrt());
        [(cs - slope * sn) / l, (sn + slope * cs) / l]
    };
    let rad = 0.5 * m.d(t, s);
    let b = rad * (1.0 + (-s / (1.9 * t.collar)).exp());
    let id = hash(t, k, 0)[3];
    lay(o, y / (1.0 + slope * slope).sqrt(), rad, b, m.top(t, s) + bared - b, fp, (rad, run(slope), s, id));
    // side roots: one leaves in every cell of fork length but the first
    let cell = (s / t.kind.fork) as u32;
    for c in cell.saturating_sub(2).max(1)..=cell {
        let h = hash(t, k, c);
        let ([u, v], [p, q], [e, _]) = (halves(h[0]), halves(h[1]), halves(h[2]));
        let s0 = (c as f32 + 0.25 + 0.5 * u) * t.kind.fork;
        let x = s - s0;
        let end = 2.2 * t.kind.fork;
        if x <= 0.0 || x >= end { continue; }
        // it takes the cross-section the main root loses between two forks, and is never the thicker one
        let (d0, d1) = (m.d(t, s0 - 0.5 * t.kind.fork), m.d(t, s0 + 0.5 * t.kind.fork));
        let start = (d0 * d0 - d1 * d1).max(0.0).sqrt().min(d1);
        let rb = 0.5 * start * taper(t.kind.side, x) * (1.0 - smooth(0.6 * end, end, x));
        let turn = if h[3] & 1 == 0 { 1.0 } else { -1.0 } * (0.5 + 0.5 * v);
        let far = 0.35 + 0.35 * p;
        let drop = (-x * turn.abs() / far).exp();
        let off = turn.signum() * far * (1.0 - drop);
        let sl = slope + turn * drop - off / r;
        let zs = m.top(t, s0) - 0.5 * m.d(t, s0) + 0.5 * start;
        let deep = t.kind.depth[0] + t.kind.depth[1] * q * e;
        let top = zs + (-deep - zs) * (1.0 - (-x / 0.3).exp());
        lay(o, (y - off) / (1.0 + sl * sl).sqrt(), rb, rb, top + bared - rb, fp, (rb, run(sl), s, h[3]));
    }
}

/// The roots at p, metres (east, north) from the middle of the trunk, along the ground.
/// `bared`: soil lost here since the tree stood in it, m. `fp`: width of a pixel on the ground, m.
pub fn at(t: &Trunk, p: [f32; 2], bared: f32, fp: f32) -> Bare {
    let r = p[0].hypot(p[1]);
    let mut o = Bare::default();
    if r <= t.collar || r >= t.collar + t.reach() { return o; }
    let n = t.count();
    let theta = p[1].atan2(p[0]);
    // a footprint wider than the gap between two roots sees their mean, not more of them
    let fp = fp.min(TAU * r / n as f32);
    let k = ((theta / TAU).rem_euclid(1.0) * n as f32) as u32 % n;
    for d in [n - 1, 0, 1] { root(t, (k + d) % n, n, [r, theta], bared, fp, &mut o); }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(i: u32, kind: Kind, collar: f32) -> Trunk { Trunk { seed: pcg4d([i, 7, 11, 13]), kind, collar } }
    fn polar(r: f32, a: f32) -> [f32; 2] { [r * a.cos(), r * a.sin()] }
    const KINDS: [Kind; 3] = [SPRUCE, PINE, BROAD];

    #[test]
    fn same_tree_same_roots() {
        assert_eq!(pcg4d([1, 2, 3, 4]), [908250390, 4044648920, 3775961919, 45698095]);
        let (a, b) = (tree(1, SPRUCE, 0.2), tree(2, SPRUCE, 0.2));
        let mut differ = 0;
        for i in 0..2000 {
            let p = polar(0.3 + 0.001 * i as f32, 0.7 * i as f32);
            assert_eq!(at(&a, p, 0.1, 0.002), at(&a, p, 0.1, 0.002));
            differ += (at(&a, p, 0.1, 0.002).cover != at(&b, p, 0.1, 0.002).cover) as u32;
        }
        assert!(differ > 200, "{differ}");
    }

    /// The three roots of the neighbouring sectors are all that can reach a point.
    #[test]
    fn three_roots_are_enough() {
        for i in 0..90 {
            let t = tree(i, KINDS[i as usize % 3], 0.05 + 0.005 * i as f32);
            let n = t.count();
            for j in 0..4000 {
                let (r, a) = (t.collar + 0.002 + (j % 200) as f32 * 0.03, j as f32 * 2.399_963);
                if r >= t.collar + t.reach() { continue; }
                let p = polar(r, a);
                let th = p[1].atan2(p[0]);
                let mut all = Bare::default();
                let k0 = ((th / TAU).rem_euclid(1.0) * n as f32) as u32 % n + n - 1; // same order, so rounding is the same
                for k in k0..k0 + n { root(&t, k % n, n, [p[0].hypot(p[1]), th], 0.5, 0.004, &mut all); }
                let got = at(&t, p, 0.5, 0.004);
                assert!((all.cover - got.cover).abs() < 1e-5 && (all.up - got.up).abs() < 1e-5, "tree {i} r {r}: {all:?} {got:?}");
            }
        }
    }

    /// Diameters read back from the field (all soil gone) against the measured taper, and against
    /// Perry 1982: 10 to 25 mm at 1 to 4 m.
    #[test]
    fn roots_thin_outward_as_measured() {
        for (kind, name) in KINDS.into_iter().zip(["spruce", "pine", "broad"]) {
            let collar = 0.146; // the mature sample trees: 29 to 30 cm at the stump
            let mut last = f32::MAX;
            for s in [0.1f32, 1.0, 2.0, 4.0] {
                let (mut sum, mut want, mut roots) = (0.0f64, 0.0f64, 0);
                for i in 0..60 {
                    let t = tree(i, kind, collar);
                    let n = t.count();
                    for k in 0..n {
                        let m = main_root(&t, k, n);
                        let r = collar + s;
                        let (w, _) = m.wander(s);
                        // width of this root alone, by sampling across it
                        let mut hit = 0;
                        for q in -2000..2000 {
                            let y = q as f32 * 1e-4 + 5e-5;
                            let mut o = Bare::default();
                            root(&t, k, n, [r, m.theta + (w + y) / r], 2.0, 1e-5, &mut o);
                            if o.cover > 0.5 && o.id == hash(&t, k, 0)[3] { hit += 1; }
                        }
                        let slope = { let (w, dw) = m.wander(s); dw - w / r };
                        sum += f64::from(hit as f32 * 1e-4 / (1.0 + slope * slope).sqrt());
                        want += f64::from(m.d0 * taper(kind.main, s));
                        roots += 1;
                    }
                }
                let (got, want) = ((sum / roots as f64) as f32, (want / roots as f64) as f32);
                println!("{name} {s} m: mean {:.1} mm, measured taper {:.1} mm", got * 1e3, want * 1e3);
                assert!((got / want - 1.0).abs() < 0.12, "{name} at {s} m: {got} {want}");
                assert!(got < last);
                last = got;
            }
        }
    }

    /// Counts and basal sizes against excavations: 4 to 11 major roots (Perry 1982), 5 to 15 (Day et
    /// al. 2010); mean basal diameter within one standard deviation of the mature trees' (table 3).
    #[test]
    fn counts_and_sizes_are_those_of_dug_out_trees() {
        for (kind, mean, sd, all) in [(SPRUCE, 6.4, 3.7, 1.31), (PINE, 5.4, 3.5, 1.05), (BROAD, 5.0, 2.9, 0.88)] {
            let (mut d, mut roots, mut area) = (0.0, 0, 0.0);
            for i in 0..400 {
                let t = tree(i, kind, 0.146);
                let n = t.count();
                assert!((4..=11).contains(&n));
                for k in 0..n { let x = main_root(&t, k, n).d0; d += x; roots += 1; area += x * x / (0.292 * 0.292) / 400.0; }
            }
            let d = 100.0 * d / roots as f32;
            println!("basal {d:.1} cm (dug out {mean} +- {sd}), {:.1} roots a tree, area {area:.2} of {all}", roots as f32 / 400.0);
            assert!((d - mean).abs() < sd, "{d}");
            assert!(area < all, "surface roots hold more than all roots: {area}");
        }
    }

    /// A side root carries what the main root loses, so the cross-section is kept at every fork past
    /// the zone of rapid taper. Pine is the exception: it thins faster than one side root can take
    /// up, the rest goes down in sinkers, which are not drawn.
    #[test]
    fn forks_keep_the_cross_section() {
        for (kind, least) in [(SPRUCE, 0.85), (PINE, 0.5), (BROAD, 0.85)] { for i in 0..50 {
            let t = tree(i, kind, 0.146);
            let m = main_root(&t, 0, t.count());
            for c in 2..5 {
                let s = c as f32 * kind.fork;
                let (a, b) = (m.d(&t, s - 0.5 * kind.fork), m.d(&t, s + 0.5 * kind.fork));
                let side = (a * a - b * b).sqrt().min(b);
                let kept = (b * b + side * side) / (a * a);
                assert!(kept > least && kept < 1.001, "{s}: {kept}");
            }
        } }
    }

    /// The same roots at every distance: a wide pixel shows the mean of the narrow ones in it.
    #[test]
    fn levels_agree() {
        for kind in KINDS { for (wide, tol) in [(0.016f32, 0.1f32), (0.064, 0.1), (0.256, 0.15)] {
            let (mut fine, mut coarse, mut hf, mut hc, mut off, mut cells) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0);
            for i in 0..8 {
                let t = tree(i, kind, 0.2);
                for j in 0..300 {
                    let p = polar(0.6 + 3.0 * (j as f32 / 300.0), j as f32 * 2.399_963);
                    let n = 16;
                    let (mut c, mut h) = (0.0f64, 0.0f64);
                    for q in 0..n * n {
                        let g = |v: i32| ((v as f32 + 0.5) / n as f32 - 0.5) * wide;
                        let b = at(&t, [p[0] + g(q % n), p[1] + g(q / n)], 0.12, wide / n as f32);
                        c += f64::from(b.cover) / f64::from(n * n);
                        h += f64::from(b.up) / f64::from(n * n);
                    }
                    let b = at(&t, p, 0.12, wide);
                    fine += c; coarse += f64::from(b.cover);
                    hf += h; hc += f64::from(b.up);
                    off += (c - f64::from(b.cover)).abs();
                    cells += 1;
                }
            }
            println!("footprint {wide}: cover {:.4} against {:.4}, height {:.2} mm against {:.2}, mean miss {:.4}",
                coarse / cells as f64, fine / cells as f64, 1e3 * hc / cells as f64, 1e3 * hf / cells as f64, off / cells as f64);
            assert!((coarse / fine - 1.0).abs() < f64::from(tol), "cover {coarse} {fine}");
            assert!((hc / hf - 1.0).abs() < f64::from(tol), "height {hc} {hf}");
        } }
    }

    /// Whole ground keeps its roots; soil lost lays them bare, more with every centimetre, most by the trunk.
    #[test]
    fn soil_covers_them_until_it_is_gone() {
        for kind in KINDS {
            let ring = |r: f32, bared: f32| {
                let mut c = 0.0;
                for i in 0..40 { let t = tree(i, kind, 0.2); for j in 0..720 { c += at(&t, polar(r, j as f32 * TAU / 720.0), bared, 0.003).cover / 28_800.0; } }
                c
            };
            let t: Vec<Vec<f32>> = [0.0, 0.05, 0.15, 0.4].iter().map(|&b| [0.25, 0.5, 1.0, 2.0, 4.0].iter().map(|&r| ring(r, b)).collect()).collect();
            println!("cover at r 0.25 0.5 1 2 4 m, bared 0 5 15 40 cm: {t:.3?}");
            for w in t.windows(2) { for (a, b) in w[0].iter().zip(&w[1]) { assert!(b >= a); } }
            for row in &t { for w in row.windows(2) { assert!(w[1] <= w[0] + 0.002, "{row:?}"); } }
            assert!(t[0][2] < 0.06, "unworn soil 1 m out shows {}", t[0][2]);
            assert!(t[2][2] > 0.02);
        }
    }

    /// Points and answers for tools/roots_check, which runs the shader on them.
    #[test]
    #[ignore]
    fn points_for_the_shader() {
        let mut out = Vec::new();
        for i in 0..200_000u32 {
            let kind = i % 3;
            let t = tree(i / 500, KINDS[kind as usize], 0.05 + 0.001 * (i / 500 % 300) as f32);
            let u = pcg4d([i, 1, 2, 3]).map(|w| (w >> 8) as f32 / 16_777_216.0);
            let (p, bared, fp) = (polar(t.collar + 6.0 * u[0] * u[0], TAU * u[1]), 0.3 * u[2], 0.001 + 0.2 * u[3].powi(4));
            let b = at(&t, p, bared, fp);
            for w in t.seed.into_iter().chain([kind]).chain([t.collar, p[0], p[1], bared, fp, b.up, b.cover, b.radius, b.dir[0], b.dir[1], b.along].map(f32::to_bits)).chain([b.id]) { out.extend(w.to_le_bytes()); }
        }
        std::fs::write(std::env::var("ROOTS_OUT").unwrap() + "/points.bin", out).unwrap();
    }

    /// cargo test (or the rustc binary) -- --ignored: height maps to look at, 6 x 6 m at 6 mm, as PGM in ROOTS_OUT.
    #[test]
    #[ignore]
    fn picture() {
        let dir = std::env::var("ROOTS_OUT").unwrap();
        let n = 1000;
        for (k, (kind, name)) in KINDS.into_iter().zip(["spruce", "pine", "broad"]).enumerate() { for bared in [0.0f32, 0.05, 0.15] {
            let t = tree(5 + k as u32, kind, 0.2);
            let mut px = format!("P5 {n} {n} 65535\n").into_bytes();
            for c in 0..n * n {
                let p = [((c % n) as f32 / n as f32 - 0.5) * 6.0, (0.5 - (c / n) as f32 / n as f32) * 6.0];
                let up = if p[0].hypot(p[1]) < 0.2 { 0.4 } else { at(&t, p, bared, 0.006).up };
                px.extend((((up / 0.5).min(1.0) * 65535.0) as u16).to_be_bytes().iter());
            }
            std::fs::write(format!("{dir}/{name}-{:02}.pgm", (bared * 100.0) as u32), px).unwrap();
        } }
    }
}
