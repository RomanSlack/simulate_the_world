//! Truth for `stw_materials::foliage`: a Monte Carlo path tracer over explicit leaves
//! (two-sided Lambert discs) and needles (cylinders), one thread, std only, about 40 s.
//!
//!   foliage-truth [scale of the path counts, default 1] [csv file, its folder must exist]
//!
//! Scenes: a closed canopy (periodic slab, leaf area index 9), one round crown, one needle
//! shoot. Gloss is left out here: its two closed forms are checked by quadrature in
//! `tests/foliage.rs`.

#![allow(clippy::needless_range_loop)] // colour channels index several arrays at once

use std::f32::consts::PI;
use std::fmt::Write;
use stw_materials::foliage as f;

type V = [f32; 3];
fn add(a: V, b: V, s: f32) -> V {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn norm(a: V) -> V {
    mul(a, 1.0 / dot(a, a).sqrt())
}
fn side(n: V) -> V {
    norm(cross(if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, n))
}
fn dir(zenith: f32, azimuth: f32) -> V {
    [zenith.sin() * azimuth.cos(), zenith.sin() * azimuth.sin(), zenith.cos()]
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
    fn sphere(&mut self) -> V {
        let z = 2.0 * self.f() - 1.0;
        let p = 2.0 * PI * self.f();
        let s = (1.0 - z * z).max(0.0).sqrt();
        [s * p.cos(), s * p.sin(), z]
    }
    fn cosine(&mut self, n: V) -> V {
        let q = add(n, self.sphere(), 0.9999);
        norm(q)
    }
}

/// A disc (centre, normal, radius) or, with `len` > 0, an open cylinder (foot, axis, radius).
#[derive(Clone, Copy)]
struct Prim {
    c: V,
    a: V,
    r: f32,
    len: f32,
}

struct Hit {
    t: f32,
    n: V, // toward the ray's origin
    id: u32,
}

/// Primitives in a grid of unit cells, periodic in x and y.
struct Scene {
    prims: Vec<Prim>,
    start: Vec<u32>,
    items: Vec<u32>,
    n: [i32; 3],
    cell: f32,
    periodic: bool,
}

impl Scene {
    fn new(prims: Vec<Prim>, size: V, cell: f32, periodic: bool) -> Self {
        let n: [i32; 3] = std::array::from_fn(|k| (size[k] / cell).round().max(1.0) as i32);
        let mut lists = vec![Vec::new(); (n[0] * n[1] * n[2]) as usize];
        for (i, p) in prims.iter().enumerate() {
            let q = add(p.c, p.a, p.len);
            let lo: [i32; 3] = std::array::from_fn(|k| {
                let e = p.r * (1.0 - p.a[k] * p.a[k]).max(0.0).sqrt();
                ((p.c[k].min(q[k]) - e) / cell).floor() as i32
            });
            let hi: [i32; 3] = std::array::from_fn(|k| {
                let e = p.r * (1.0 - p.a[k] * p.a[k]).max(0.0).sqrt();
                ((p.c[k].max(q[k]) + e) / cell).floor() as i32
            });
            for z in lo[2].max(0)..=hi[2].min(n[2] - 1) {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let inside = (0..n[0]).contains(&x) && (0..n[1]).contains(&y);
                        if periodic || inside {
                            lists[((z * n[1] + y.rem_euclid(n[1])) * n[0] + x.rem_euclid(n[0])) as usize].push(i as u32);
                        }
                    }
                }
            }
        }
        let mut start = vec![0];
        let mut items = Vec::new();
        for l in lists {
            items.extend(l);
            start.push(items.len() as u32);
        }
        Self { prims, start, items, n, cell, periodic }
    }

    fn hit(&self, o: V, d: V, any: bool) -> Option<Hit> {
        let d = d.map(|x| if x.abs() < 1e-6 { 1e-6 } else { x });
        let top = self.n.map(|n| n as f32 * self.cell);
        // enter the grid
        let (mut t0, mut t1) = (0.0f32, f32::MAX);
        for k in if self.periodic { 2..3 } else { 0..3 } {
            let i = 1.0 / d[k];
            let (a, b) = (-o[k] * i, (top[k] - o[k]) * i);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 >= t1 {
            return None;
        }
        let s = add(o, d, t0 + 1e-5);
        let mut c: [i32; 3] = std::array::from_fn(|k| (s[k] / self.cell).floor() as i32);
        c[2] = c[2].clamp(0, self.n[2] - 1);
        let step = d.map(|x| if x > 0.0 { 1 } else { -1 });
        let dt = d.map(|x| (self.cell / x).abs());
        let mut tn: V = std::array::from_fn(|k| ((c[k] + (step[k] > 0) as i32) as f32 * self.cell - o[k]) / d[k]);
        let mut best: Option<Hit> = None;
        loop {
            let k = if tn[0] < tn[1] && tn[0] < tn[2] { 0 } else if tn[1] < tn[2] { 1 } else { 2 };
            let (ix, iy) = (c[0].rem_euclid(self.n[0]), c[1].rem_euclid(self.n[1]));
            let cellid = ((c[2] * self.n[1] + iy) * self.n[0] + ix) as usize;
            // the ray in this cell's copy of the tile
            let shift = [(c[0] - ix) as f32 * self.cell, (c[1] - iy) as f32 * self.cell, 0.0];
            let q = add(o, shift, -1.0);
            for &i in &self.items[self.start[cellid] as usize..self.start[cellid + 1] as usize] {
                let p = &self.prims[i as usize];
                // a leaf over the tile's edge has its other part one tile away
                let mut base = q;
                if self.periodic {
                    for (k, b) in base.iter_mut().enumerate().take(2) {
                        let mid = (c[k].rem_euclid(self.n[k]) as f32 + 0.5) * self.cell;
                        let w = mid - p.c[k];
                        if w > 0.5 * top[k] {
                            *b -= top[k];
                        } else if w < -0.5 * top[k] {
                            *b += top[k];
                        }
                    }
                }
                let lim = best.as_ref().map_or(f32::MAX, |b| b.t);
                if let Some((t, n)) = p.hit(base, d)
                    && t > 1e-4
                    && t < lim
                {
                    best = Some(Hit { t, n, id: i });
                    if any {
                        return best;
                    }
                }
            }
            if best.as_ref().is_some_and(|b| b.t <= tn[k]) || tn[k] > t1 {
                return best;
            }
            c[k] += step[k];
            tn[k] += dt[k];
            if c[2] < 0 || c[2] >= self.n[2] || (!self.periodic && (c[k] < 0 || c[k] >= self.n[k])) {
                return best;
            }
        }
    }

    /// Where light that goes through a leaf or needle comes out.
    fn exit(&self, h: &Hit, p: V) -> V {
        let q = &self.prims[h.id as usize];
        if q.len > 0.0 { add(p, h.n, -2.0 * q.r) } else { p }
    }
}

impl Prim {
    fn hit(&self, o: V, d: V) -> Option<(f32, V)> {
        let w = add(o, self.c, -1.0);
        let da = dot(d, self.a);
        if self.len == 0.0 {
            let t = -dot(w, self.a) / da;
            let q = add(w, d, t);
            return (dot(q, q) < self.r * self.r).then(|| (t, if da > 0.0 { mul(self.a, -1.0) } else { self.a }));
        }
        let wa = dot(w, self.a);
        let (dp, wp) = (add(d, self.a, -da), add(w, self.a, -wa));
        let (a, b, c) = (dot(dp, dp), dot(dp, wp), dot(wp, wp) - self.r * self.r);
        let disc = b * b - a * c;
        if disc <= 0.0 {
            return None;
        }
        let t = (-b - disc.sqrt()) / a;
        let s = wa + t * da;
        (t > 0.0 && s > 0.0 && s < self.len).then(|| (t, mul(add(wp, dp, t), 1.0 / self.r)))
    }
}

/// Blades leaning up to 35 degrees from upright: how far their G is from random leaves to upright.
const ERECT: f32 = 0.37;

/// Leaf optics traced together: (name, r, t).
const MATS: [(&str, V, V); 3] = [
    ("aspen", [0.030, 0.054, 0.013], [0.0535, 0.0753, 0.0037]),
    ("cured grass", [0.275, 0.181, 0.080], [0.165, 0.110, 0.048]),
    ("bright (0.9)", [0.45, 0.60, 0.70], [0.45, 0.30, 0.20]),
];
const NC: usize = 9;
fn mat(c: usize) -> (f32, f32) {
    (MATS[c / 3].1[c % 3], MATS[c / 3].2[c % 3])
}

/// pi x radiance toward the eye from the first hit: per sun (first order, later orders), sky.
struct Shade {
    first: Vec<[f32; NC]>,
    later: Vec<[f32; NC]>,
    sky: [f32; NC],
}

fn shade(s: &Scene, suns: &[V], p0: V, h0: Hit, orders: usize, rng: &mut Rng) -> Shade {
    let mut out = Shade { first: vec![[0.0; NC]; suns.len()], later: vec![[0.0; NC]; suns.len()], sky: [0.0; NC] };
    let mut w = [1.0f32; NC];
    let (mut p, mut h) = (p0, h0);
    for order in 0..orders {
        for (k, l) in suns.iter().enumerate() {
            let nl = dot(h.n, *l);
            let from = if nl > 0.0 { add(p, h.n, 1e-4) } else { add(s.exit(&h, p), h.n, -1e-4) };
            if s.hit(from, *l, true).is_none() {
                let o = if order == 0 { &mut out.first[k] } else { &mut out.later[k] };
                for c in 0..NC {
                    let (r, t) = mat(c);
                    o[c] += w[c] * nl.abs() * if nl > 0.0 { r } else { t };
                }
            }
        }
        let through = rng.f() < 0.5;
        let n = if through { mul(h.n, -1.0) } else { h.n };
        let d = rng.cosine(n);
        let from = add(if through { s.exit(&h, p) } else { p }, n, 1e-4);
        for (c, w) in w.iter_mut().enumerate() {
            *w *= 2.0 * if through { mat(c).1 } else { mat(c).0 };
        }
        match s.hit(from, d, false) {
            None => {
                // over the canopy only: the soil under it is black
                if d[2] > 0.0 {
                    for c in 0..NC {
                        out.sky[c] += w[c];
                    }
                }
                break;
            }
            Some(next) => {
                p = add(from, d, next.t);
                h = next;
            }
        }
    }
    out
}

fn rel(model: f32, truth: f32) -> f32 {
    100.0 * (model / truth - 1.0)
}

fn slab(width: f32, erect: bool, lai: f32, height: f32, rng: &mut Rng) -> Scene {
    let n = (lai * width * width / (PI * 0.25)) as usize;
    let prims = (0..n)
        .map(|_| {
            let a = if erect { let p = 2.0 * PI * rng.f(); [p.cos(), p.sin(), 1.4 * rng.f() - 0.7] } else { rng.sphere() };
            Prim { c: [rng.f() * width, rng.f() * width, 0.5 + rng.f() * (height - 1.0)], a: norm(a), r: 0.5, len: 0.0 }
        })
        .collect();
    Scene::new(prims, [width, width, height], 1.0, true)
}

/// What a canopy is made of, as the model is told.
#[derive(PartialEq)]
enum Leaves {
    Random,
    Upright,
    /// Needle shoots of this recollision probability.
    Shoots(f32),
}

impl Leaves {
    fn optics(&self, j: usize) -> (V, V) {
        let (r, t) = (MATS[j].1, MATS[j].2);
        match self {
            Leaves::Shoots(p) => {
                let k = f::clump(sum(r, t), *p);
                (std::array::from_fn(|i| r[i] * k[i]), std::array::from_fn(|i| t[i] * k[i]))
            }
            _ => (r, t),
        }
    }
    fn one(&self, j: usize, l: V, v: V) -> V {
        let x = dot(l, v);
        let (r, t) = (MATS[j].1, MATS[j].2);
        let a = f::phase(r, t, x);
        match self {
            Leaves::Random => a,
            Leaves::Upright => {
                let b = f::fibre_body([0.0, 0.0, 1.0], l, v, r, t);
                f::lean(a, b, ERECT)
            }
            Leaves::Shoots(p) => times(a, f::clump_one(sum(r, t), *p, x)),
        }
    }
}

fn times(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] * b[i])
}
fn sum(r: V, t: V) -> V {
    add(r, t, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn canopy(name: &str, s: &Scene, leaves: &Leaves, depth: f32, kappa: f32, paths: usize, rng: &mut Rng, csv: &mut String) {
    let width = s.n[0] as f32 * s.cell;
    let height = s.n[2] as f32 * s.cell;
    // single leaves lie half a width inside the slab
    let (p, rim) = if let Leaves::Shoots(p) = leaves { (*p, 0.0) } else { (0.0, 0.5) };
    let suns = [20f32, 45.0, 70.0];
    let sun: Vec<V> = suns.iter().map(|z| dir(z.to_radians(), 0.0)).collect();
    let e = if *leaves == Leaves::Upright { ERECT } else { 0.0 };
    println!("\n== {name}: leaf width x density {kappa}, {} leaves", s.prims.len());
    println!(" sun view  az |  x    | first: truth model err% | aspen green: truth model err% | cured green err% | bright green err%");
    let mut sums = [[0.0f32; 3]; 3];
    let mut n = 0.0;
    // by depth: sun seen, light from later orders, sky (aspen green, sun 45, view 40 all azimuths)
    const B: usize = 8;
    let mut bin = [[0.0f64; 8]; B];
    for (vz, az) in [(0f32, 0f32), (20.0, 0.0), (45.0, 0.0), (70.0, 0.0), (32.0, 0.0), (40.0, 90.0), (70.0, 90.0), (20.0, 180.0), (45.0, 180.0), (70.0, 180.0)] {
        let v = dir((vz + 0.01).to_radians(), az.to_radians());
        let mut acc = vec![[[0.0f64; NC]; 2]; 3];
        let mut sky = [0.0f64; NC];
        for _ in 0..paths {
            let o = [rng.f() * width, rng.f() * width, height];
            let Some(h) = s.hit(o, mul(v, -1.0), false) else { continue };
            let at = add(o, v, -h.t);
            let tau = depth * ((height - rim - at[2]) / (height - 2.0 * rim)).max(0.0);
            let nu = h.n[2];
            let q = shade(s, &sun, at, h, 14, rng);
            for k in 0..3 {
                for c in 0..NC {
                    acc[k][0][c] += q.first[k][c] as f64;
                    acc[k][1][c] += q.later[k][c] as f64;
                }
            }
            for c in 0..NC {
                sky[c] += q.sky[c] as f64;
            }
            let b = &mut bin[((tau * 2.5) as usize).min(B - 1)];
            let m0 = f::mu_leaf(sun[1][2], e);
            let (r, t) = leaves.optics(1);
            let w = sum(r, t);
            let mut fill = f::fill_sun(w, tau, tau / m0);
            let own = f::clump_fill(sum(MATS[1].1, MATS[1].2), p);
            let seen = f::sun_seen(tau / m0, tau / f::mu_leaf(v[2], e), f::hot(m0, f::mu_leaf(v[2], e), dot(v, sun[1]), kappa));
            for i in 0..3 {
                fill[i] += seen * own[i] * (MATS[1].1[i] + MATS[1].2[i]) / w[i];
            }
            let k = f::sky(r, t, nu, tau, p);
            b[0] += 1.0;
            b[1] += q.later[1][4] as f64;
            b[2] += (w[1] * fill[1]) as f64;
            b[3] += q.sky[4] as f64;
            b[4] += k[1] as f64;
            b[5] += q.later[1][3] as f64;
            b[6] += (w[0] * fill[0]) as f64;
        }
        let m = f::mu_leaf(v[2], e);
        for k in 0..3 {
            let x = dot(v, sun[k]);
            let m0 = f::mu_leaf(sun[k][2], e);
            let hot = f::hot(m0, m, x, kappa);
            let mut err = [0.0; 3];
            let mut line = String::new();
            for j in 0..3 {
                let (r, t) = leaves.optics(j);
                let one = leaves.one(j, sun[k], v);
                let model = f::canopy_sun(one, sum(r, t), m0, m, hot);
                let c = 3 * j + 1;
                let truth = ((acc[k][0][c] + acc[k][1][c]) / paths as f64) as f32;
                err[j] = rel(model[1], truth);
                sums[j][0] += err[j].powi(2);
                sums[j][1] += err[j];
                sums[j][2] = sums[j][2].max(err[j].abs());
                if j == 0 {
                    let one = one[1] * m0 / (m0 + m - hot * (m0 * m).sqrt());
                    let t1 = (acc[k][0][c] / paths as f64) as f32;
                    let _ = write!(line, "{t1:.4} {one:.4} {:+5.1} | {truth:.4} {:.4} {:+5.1}", rel(one, t1), model[1], err[0]);
                }
                let _ = writeln!(csv, "{name},{kappa},{},{vz},{az},{m0:.4},{m:.4},{x:.4},{},{:.5},{:.5},{truth:.5},{:.5}", suns[k], MATS[j].0, acc[k][0][c] / paths as f64, one[1], model[1]);
            }
            n += 1.0;
            println!("  {:2}   {vz:2} {az:4} | {x:+.2} | {line} | {:+5.1} | {:+5.1}", suns[k], err[1], err[2]);
        }
        let model: Vec<f32> = (0..3).map(|j| { let (r, t) = leaves.optics(j); f::canopy_sky(r, t, m, e, p)[1] }).collect();
        let t: Vec<f32> = (0..3).map(|j| (sky[3 * j + 1] / paths as f64) as f32).collect();
        println!("  sky  {vz:2} {az:4} | aspen {:.4} {:+5.1}% | cured {:.4} {:+5.1}% | bright {:.4} {:+5.1}%", t[0], rel(model[0], t[0]), t[1], rel(model[1], t[1]), t[2], rel(model[2], t[2]));
    }
    for (j, m) in MATS.iter().enumerate() {
        println!("  {:13} sun: rms {:4.1}%  bias {:+4.1}%  worst {:4.1}%", m.0, (sums[j][0] / n).sqrt(), sums[j][1] / n, sums[j][2]);
    }
    println!("  cured grass by leaf depth (sun 45): depth | later orders red truth model | green truth model | sky green truth model");
    for (i, b) in bin.iter().enumerate() {
        let a = |k: usize| b[k] / b[0].max(1.0);
        println!("   {:.1}-{:.1}  {:.4} {:.4} | {:.4} {:.4} | {:.4} {:.4}", i as f32 / 2.5, (i + 1) as f32 / 2.5, a(5), a(6), a(1), a(2), a(3), a(4));
    }
}

/// Leaves 1 wide in a ball of radius `rc`, `tr` its optical radius.
fn crown(rc: f32, tr: f32, paths: usize, rng: &mut Rng) {
    let u = tr / (0.5 * rc);
    let n = (u * 4.0 / 3.0 * PI * rc.powi(3) / (PI * 0.25)) as usize;
    let size = 2.0 * rc + 2.0;
    let mid = [0.5 * size; 3];
    let mut prims = Vec::new();
    while prims.len() < n {
        let p = [rng.f() * 2.0 - 1.0, rng.f() * 2.0 - 1.0, rng.f() * 2.0 - 1.0];
        if dot(p, p) < 1.0 {
            prims.push(Prim { c: add(mid, p, rc), a: rng.sphere(), r: 0.5, len: 0.0 });
        }
    }
    let s = Scene::new(prims, [size; 3], 1.0, false);
    println!("\n== round crown: {n} leaves, optical radius {tr}, leaf width x density {u:.2}");
    println!(" phase angle | per leaf: aspen green truth model err% | cured green truth model err% | as a face: aspen err% cured err%");
    let path = |p: V, d: V| {
        let q = mul(add(p, mid, -1.0), 1.0 / rc);
        let (b, c) = (dot(q, d), dot(q, q) - 1.0);
        ((b * b - c).max(0.0).sqrt() - b).max(0.0) * tr
    };
    for deg in [0f32, 20.0, 45.0, 70.0, 90.0, 120.0, 150.0, 175.0] {
        let mut a = [[0.0f64; 3]; 2];
        for i in 0..paths {
            let v = rng.sphere();
            let e = side(v);
            let g = cross(v, e);
            let turn = 2.0 * PI * rng.f();
            let l = norm(add(mul(v, deg.to_radians().cos()), add(mul(e, turn.cos()), g, turn.sin()), deg.to_radians().sin()));
            let (rr, ph) = (((i as f32 + rng.f()) / paths as f32).sqrt() * rc, 2.0 * PI * rng.f());
            let o = add(add(add(mid, v, 1.5 * rc), e, rr * ph.cos()), g, rr * ph.sin());
            let Some(h) = s.hit(o, mul(v, -1.0), false) else { continue };
            let p = add(o, v, -h.t);
            let (ts, tv) = (path(p, l), path(p, v));
            let q = add(p, mid, -1.0);
            let tau = (1.0 - dot(q, q).sqrt() / rc).max(0.0) * tr;
            let nl = dot(h.n, l);
            let x = dot(l, v);
            let vis = f::sun_seen(ts, tv, f::hot(0.7, 0.7, x, u));
            // the crown's face where the eye's ray enters it
            let z = (1.0 - (rr / rc).powi(2)).max(0.0).sqrt();
            let nc = norm(add(add(mul(v, z), e, rr / rc * ph.cos()), g, rr / rc * ph.sin()));
            let q = shade(&s, &[l], p, h, 14, rng);
            for (j, a) in a.iter_mut().enumerate() {
                let (r, t) = (MATS[j].1, MATS[j].2);
                let w = std::array::from_fn(|i| r[i] + t[i]);
                let fill = f::fill_sun(w, tau, ts);
                a[0] += (q.first[0][3 * j + 1] + q.later[0][3 * j + 1]) as f64;
                a[1] += (vis * nl.abs() * if nl > 0.0 { r[1] } else { t[1] } + w[1] * fill[1]) as f64;
                let (m0, m) = (f::crown_mu(dot(nc, l), tr), f::crown_mu(z, tr));
                a[2] += f::canopy_sun(f::phase(r, t, x), w, m0, m, f::hot(m0, m, x, u))[1] as f64;
            }
        }
        let e = |j: usize, k: usize| rel(a[j][k] as f32, a[j][0] as f32);
        let m = |j: usize, k: usize| a[j][k] / paths as f64;
        println!("  {deg:4} | {:.4} {:.4} {:+5.1} | {:.4} {:.4} {:+5.1} | {:+5.1} {:+5.1}", m(0, 0), m(0, 1), e(0, 1), m(1, 0), m(1, 1), e(1, 1), e(0, 2), e(1, 2));
    }
}

/// One shoot, its twig along x through the origin (centimetres): needles in a spiral. Also
/// its bounding radius and the area of its needles.
fn needles(len: f32, needle: f32, width: f32, per_cm: f32, angle: f32, rng: &mut Rng) -> (Vec<Prim>, f32, f32) {
    let n = (len * per_cm) as usize;
    let mut prims = Vec::new();
    for i in 0..n {
        let phi = i as f32 * 2.399_963;
        let a = angle * (0.85 + 0.3 * rng.f());
        let out = [0.0, phi.cos(), phi.sin()];
        let z = -0.5 * len + len * (i as f32 + 0.5) / n as f32;
        prims.push(Prim { c: add([z, 0.0, 0.0], out, 0.1), a: norm(add([a.cos(), 0.0, 0.0], out, a.sin())), r: 0.5 * width, len: needle * (0.85 + 0.3 * rng.f()) });
    }
    let area = prims.iter().map(|p| 2.0 * PI * p.r * p.len).sum();
    (prims, 0.5 * (len * len + 4.0 * needle * needle).sqrt() + 0.6, area)
}

fn alone(prims: &[Prim], rb: f32) -> Scene {
    Scene::new(prims.iter().map(|p| Prim { c: add(p.c, [rb; 3], 1.0), ..*p }).collect(), [2.0 * rb; 3], 0.25, false)
}

/// Chance that light leaving a needle, needles lit evenly from everywhere, meets another.
fn recollision(prims: &[Prim], rb: f32, rays: usize, rng: &mut Rng) -> f32 {
    let s = alone(prims, rb);
    let mut again = 0;
    for _ in 0..rays {
        let p = &s.prims[(rng.f() * prims.len() as f32) as usize % prims.len()];
        let e = side(p.a);
        let g = cross(p.a, e);
        let phi = 2.0 * PI * rng.f();
        let nn = add(mul(e, phi.cos()), g, phi.sin());
        let o = add(add(p.c, p.a, rng.f() * p.len), nn, p.r + 1e-4);
        again += s.hit(o, rng.cosine(nn), true).is_some() as usize;
    }
    again as f32 / rays as f32
}

/// `count` copies of a shoot, turned at random, in a periodic slab.
fn forest(one: &[Prim], count: usize, width: f32, height: f32, rng: &mut Rng) -> Scene {
    let mut prims = Vec::new();
    for _ in 0..count {
        let x = rng.sphere();
        let (e, g) = (side(x), cross(x, side(x)));
        let c = [rng.f() * width, rng.f() * width, rng.f() * height];
        let turn = |p: V| add(add(mul(x, p[0]), e, p[1]), g, p[2]);
        for p in one {
            let mut c = add(c, turn(p.c), 1.0);
            c[0] = c[0].rem_euclid(width);
            c[1] = c[1].rem_euclid(width);
            prims.push(Prim { c, a: turn(p.a), ..*p });
        }
    }
    Scene::new(prims, [width, width, height], 0.5, true)
}

fn shoot(name: &str, (prims, rb, area): (Vec<Prim>, f32, f32), paths: usize, rng: &mut Rng) {
    let p = recollision(&prims, rb, 4 * paths, rng);
    let n = prims.len();
    let star = 0.25 * (1.0 - p); // Cauchy: a needle's mean silhouette is a quarter of its area
    let s = alone(&prims, rb);
    let mid = [rb; 3];
    print!("\n== {name}: {n} needles, {area:.0} cm2, recollision p {p:.2} (STAR {star:.3})\n phase angle, truth over model (first order, all orders green 0.12, cured red): ");
    for deg in [0f32, 5.0, 10.0, 20.0, 45.0, 70.0, 90.0, 120.0, 150.0, 175.0] {
        let mut a = [0.0f64; 3];
        let mut seen = 0.0;
        for _ in 0..paths {
            let v = rng.sphere();
            let e = side(v);
            let g = cross(v, e);
            let turn = 2.0 * PI * rng.f();
            let l = norm(add(mul(v, deg.to_radians().cos()), add(mul(e, turn.cos()), g, turn.sin()), deg.to_radians().sin()));
            let (rr, ph) = (rng.f().sqrt() * rb, 2.0 * PI * rng.f());
            let o = add(add(add(mid, v, 2.0 * rb), e, rr * ph.cos()), g, rr * ph.sin());
            let Some(h) = s.hit(o, mul(v, -1.0), false) else { continue };
            seen += 1.0;
            let q = shade(&s, &[l], add(o, v, -h.t), h, 10, rng);
            a[0] += q.first[0][1] as f64;
            a[1] += (q.first[0][1] + q.later[0][1]) as f64;
            a[2] += (q.first[0][3] + q.later[0][3]) as f64;
        }
        let x = deg.to_radians().cos();
        let full = |j: usize, c: usize| {
            let (r, t) = (MATS[j].1, MATS[j].2);
            f::phase(r, t, x)[c] * f::clump_one(sum(r, t), p, x)[c]
        };
        let one = f::phase(MATS[0].1, MATS[0].2, x)[1] * f::clump_one([0.0; 3], p, x)[0];
        print!(" {deg}: {:.2} {:.2} {:.2};", a[0] / seen / one as f64, a[1] / seen / full(0, 1) as f64, a[2] / seen / full(1, 0) as f64);
    }
    println!();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let k: f32 = args.next().map_or(1.0, |s| s.parse().unwrap());
    let n = |x: f32| (x * k) as usize;
    let mut rng = Rng(7);
    let mut csv = String::from("scene,kappa,sun_zenith,view_zenith,azimuth,m0,m,x,leaf,truth_first,phase,truth,model\n");
    let t = std::time::Instant::now();
    for (name, kappa, leaves) in [("broad leaves", 0.2, Leaves::Random), ("small leaves", 0.05, Leaves::Random), ("leaning blades", 0.1, Leaves::Upright)] {
        let height = 9.0 / kappa; // leaves are 1 wide, leaf area index 9
        let s = slab(24.0, leaves == Leaves::Upright, 9.0, height, &mut rng);
        canopy(name, &s, &leaves, 4.5, kappa, n(14_000.0), &mut rng, &mut csv);
    }
    {
        let (one, p, area) = needles(6.0, 1.5, 0.12, 22.0, 0.9, &mut rng);
        let p = recollision(&one, p, 100_000, &mut rng);
        let (width, height, depth) = (40.0f32, 100.0, 4.5);
        let silhouette = 0.25 * (1.0 - p) * area;
        let count = (depth * width * width / silhouette) as usize;
        let s = forest(&one, count, width, height, &mut rng);
        let kappa = (silhouette * 4.0 / PI).sqrt() * 2.0 * depth / height;
        canopy("spruce shoots", &s, &Leaves::Shoots(p), depth, kappa, n(8_000.0), &mut rng, &mut csv);
    }
    crown(12.0, 2.4, n(20_000.0), &mut rng);
    crown(16.0, 1.2, n(20_000.0), &mut rng);
    crown(16.0, 5.0, n(20_000.0), &mut rng);
    let one = needles(6.0, 1.5, 0.12, 22.0, 0.9, &mut rng);
    shoot("spruce shoot", one, n(20_000.0), &mut rng);
    let one = needles(6.0, 2.5, 0.15, 14.0, 1.1, &mut rng);
    shoot("fir shoot", one, n(20_000.0), &mut rng);
    println!("\n{:.0} s", t.elapsed().as_secs_f32());
    if let Some(p) = args.next() {
        std::fs::write(p, csv).unwrap();
    }
}
