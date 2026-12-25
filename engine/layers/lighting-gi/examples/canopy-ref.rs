//! Truth reference for light inside a bunchgrass stand (ADR 0115): a CPU path tracer over
//! explicit two-sided blades on soil, a periodic 2.4 m tile. Prints, per height in the tuft,
//! what the shaders approximate: sun visibility, sky visibility and the gain of light that
//! scattered more than once, per colour channel.
//!
//!   canopy-ref [paths per scene, default 400000]
//!
//! Units: sky irradiance 1 on open level ground, sun reported separately per unit normal irradiance.

use rayon::prelude::*;
use std::f32::consts::PI;
use stw_procgen_core::seed::pcg4d;

pub type V = glam::Vec3;
pub const TILE: f32 = 2.4;

pub struct Rng([u32; 4]);
impl Rng {
    pub fn new(a: u32, b: u32) -> Self {
        Self([a, b, 0x6361, 0])
    }
    pub fn f(&mut self) -> f32 {
        self.0[3] = self.0[3].wrapping_add(1);
        (pcg4d(self.0)[0] >> 8) as f32 / 16_777_216.0
    }
}

#[derive(Clone, Copy)]
struct Tri {
    a: V,
    e1: V,
    e2: V,
}

struct Node {
    lo: V,
    hi: V,
    /// Leaf: first triangle and count; inner: left child index, count 0 (right = `right`).
    first: u32,
    count: u32,
    right: u32,
}

pub struct Scene {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    pub height: f32,
    /// Root x, y, crown radius and height (0.8 of the leaf length) of each tuft of the tile.
    pub tufts: Vec<[f32; 4]>,
}

fn build(tris: &mut [Tri], base: u32, nodes: &mut Vec<Node>) -> u32 {
    let (mut lo, mut hi) = (V::INFINITY, V::NEG_INFINITY);
    for t in tris.iter() {
        for p in [t.a, t.a + t.e1, t.a + t.e2] {
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    let me = nodes.len() as u32;
    nodes.push(Node { lo, hi, first: base, count: tris.len() as u32, right: 0 });
    if tris.len() > 4 {
        let d = hi - lo;
        let ax = if d.x > d.y && d.x > d.z { 0 } else if d.y > d.z { 1 } else { 2 };
        tris.sort_by(|p, q| (p.a[ax] + (p.e1[ax] + p.e2[ax]) / 3.0).total_cmp(&(q.a[ax] + (q.e1[ax] + q.e2[ax]) / 3.0)));
        let m = tris.len() / 2;
        let (l, r) = tris.split_at_mut(m);
        build(l, base, nodes);
        let right = build(r, base + m as u32, nodes);
        nodes[me as usize].count = 0;
        nodes[me as usize].right = right;
    }
    me
}

impl Scene {
    /// Tufts as in stw-grass's drained-flat profile: `density` per m^2, `leaves` blades each.
    pub fn grass(density: f32, leaves: u32, len: f32, width: f32, base_r: f32, seed: u32) -> Self {
        let mut r = Rng::new(seed, 7);
        let mut tris = Vec::new();
        let mut tufts = Vec::new();
        for _ in 0..(density * TILE * TILE) as u32 {
            let c = V::new(r.f() * TILE, r.f() * TILE, 0.0);
            let size = 0.7 + 0.6 * r.f();
            let mut reach = 0.0;
            for _ in 0..leaves {
                let (phi, rad) = (2.0 * PI * r.f(), base_r * r.f().sqrt());
                let out = V::new(phi.cos(), phi.sin(), 0.0);
                let side = V::new(-out.y, out.x, 0.0);
                let l = len * size * (0.6 + 0.4 * r.f());
                let mut lean = 0.15 + 0.5 * r.f();
                let droop = 0.5 * r.f();
                let mut p = c + out * rad;
                let n = 4;
                for k in 0..n {
                    let dir = V::Z * lean.cos() + out * lean.sin();
                    let q = p + dir * (l / n as f32);
                    let w0 = side * (0.5 * width * (1.0 - k as f32 / n as f32 * 0.8));
                    let w1 = side * (0.5 * width * (1.0 - (k + 1) as f32 / n as f32 * 0.8));
                    tris.push(Tri { a: p - w0, e1: w0 * 2.0, e2: q + w1 - (p - w0) });
                    tris.push(Tri { a: p - w0, e1: q + w1 - (p - w0), e2: q - w1 - (p - w0) });
                    p = q;
                    lean += droop / n as f32 * 1.5;
                }
                reach += (p - c).truncate().length() / leaves as f32;
            }
            tufts.push([c.x, c.y, reach, 0.8 * len * size]);
        }
        // Periodic: copies of the tile around it.
        let own = tris.clone();
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx != 0 || dy != 0 {
                    let o = V::new(dx as f32 * TILE, dy as f32 * TILE, 0.0);
                    tris.extend(own.iter().map(|t| Tri { a: t.a + o, ..*t }));
                }
            }
        }
        let mut nodes = Vec::new();
        build(&mut tris, 0, &mut nodes);
        let height = nodes[0].hi.z;
        Self { tris, nodes, height, tufts }
    }

    /// Nearest hit in the endless periodic stand, soil included (`false`: soil).
    pub fn hit_endless(&self, o: V, d: V) -> Option<(f32, V, bool)> {
        let ground = if d.z < 0.0 { -o.z / d.z } else { f32::MAX };
        let mut t = if o.z > self.height { if d.z >= 0.0 { return None } else { (self.height - o.z) / d.z } } else { 0.0 };
        // The copies reach one tile past the middle one, so each stage is good for one tile.
        let step = TILE / d.x.abs().max(d.y.abs()).max(1e-3);
        while t < ground && (o + d * t).z <= self.height + 1e-3 {
            if let Some((l, n)) = self.hit(wrap(o + d * t), d)
                && l <= step
            {
                return if t + l < ground { Some((t + l, n, true)) } else { Some((ground, V::Z, false)) };
            }
            t += step;
            if t > 400.0 {
                break;
            }
        }
        (ground < f32::MAX).then_some((ground, V::Z, false))
    }

    /// Nearest hit: distance and unit normal (either side).
    fn hit(&self, o: V, d: V) -> Option<(f32, V)> {
        let inv = d.recip();
        let mut best = f32::MAX;
        let mut n = V::ZERO;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            let (a, b) = ((node.lo - o) * inv, (node.hi - o) * inv);
            let (t0, t1) = (a.min(b).max_element(), a.max(b).min_element());
            if t1 < t0.max(0.0) || t0 > best {
                continue;
            }
            if node.count == 0 {
                let me = stack[sp];
                stack[sp] = node.right;
                stack[sp + 1] = me + 1;
                sp += 2;
                continue;
            }
            for t in &self.tris[node.first as usize..(node.first + node.count) as usize] {
                let p = d.cross(t.e2);
                let det = t.e1.dot(p);
                if det.abs() < 1e-14 {
                    continue;
                }
                let s = o - t.a;
                let u = s.dot(p) / det;
                let q = s.cross(t.e1);
                let v = d.dot(q) / det;
                let l = t.e2.dot(q) / det;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && l > 1e-5 && l < best {
                    best = l;
                    n = t.e1.cross(t.e2);
                }
            }
        }
        (best < f32::MAX).then(|| (best, n.normalize()))
    }
}

fn cos_dir(n: V, r: &mut Rng) -> V {
    let (u, p) = (r.f(), 2.0 * PI * r.f());
    let t = n.any_orthonormal_vector();
    let s = u.sqrt();
    (t * (s * p.cos()) + n.cross(t) * (s * p.sin()) + n * (1.0 - u).sqrt()).normalize()
}

/// Wraps a point into the middle tile, so long paths stay among blades.
fn wrap(p: V) -> V {
    V::new(p.x.rem_euclid(TILE), p.y.rem_euclid(TILE), p.z)
}

const BINS: usize = 6;

#[derive(Clone, Copy, Default)]
struct Bin {
    n: f64,
    sun_vis: f64,
    sky_vis: f64,
    /// Radiance x pi per channel: sun first scattering, sun later, sky first, sky later.
    l: [[f64; 3]; 4],
    /// What the same light gives with nothing in the way: sun and sky first scattering.
    open: [[f64; 3]; 2],
}

fn main() {
    let paths: u32 = std::env::args().nth(1).map_or(400_000, |s| s.parse().unwrap());
    let soil = V::new(0.22, 0.18, 0.125);
    let straw = V::new(0.36, 0.28, 0.10);
    let green = V::new(0.060, 0.105, 0.050);
    // (name, reflectance, transmittance, density, leaves, length)
    let scenes = [
        ("cured, T 0.6 R", straw, straw * 0.6, 16.0, 60, 0.36),
        ("cured, T 0.1 R", straw, straw * 0.1, 16.0, 60, 0.36),
        ("cured dense", straw, straw * 0.6, 28.0, 90, 0.36),
        ("green, T 0.8 R", green, green * 0.8, 16.0, 60, 0.36),
    ];
    for (name, rho, tau, density, leaves, len) in scenes {
        let s = Scene::grass(density, leaves, len, 0.003, 0.06, 11);
        for sun_el in [65f32, 20.0] {
            let sun = V::new(0.0, sun_el.to_radians().cos(), sun_el.to_radians().sin());
            // Seen from 15 deg above the horizon, from the side, 1/3 toward the light.
            let view = V::new(0.9, -0.3, 0.27).normalize();
            let sum = (0..64u32)
                .into_par_iter()
                .map(|job| {
                    let mut r = Rng::new(job, 1);
                    let mut bins = [Bin::default(); BINS + 1];
                    for _ in 0..paths / 64 {
                        // Start on a horizontal plane over the stand.
                        let start = V::new(r.f() * TILE, r.f() * TILE, 0.0);
                        let mut o = start + view * (s.height * 1.01 / view.z);
                        let mut d = -view;
                        // March in tile space: shift the origin back so the ray crosses the middle tiles.
                        let reach = (o.x - start.x).abs().max((o.y - start.y).abs());
                        if reach > TILE {
                            continue;
                        }
                        let mut w = V::ONE;
                        let mut b = 0usize;
                        let mut first = true;
                        for depth in 0..14 {
                            let h = s.hit(o, d);
                            let ground = if d.z < 0.0 { -o.z / d.z } else { f32::MAX };
                            let (t, n, r_, t_) = match h {
                                Some((t, n)) if t < ground => (t, if n.dot(d) > 0.0 { -n } else { n }, rho, tau),
                                _ if ground < f32::MAX => (ground, V::Z, soil, V::ZERO),
                                _ => {
                                    // The sky: radiance 1 / pi per unit horizontal irradiance.
                                    let k = if depth == 1 { 2 } else { 3 };
                                    for c in 0..3 {
                                        bins[b].l[k][c] += w[c] as f64;
                                    }
                                    if depth == 1 {
                                        bins[b].sky_vis += 1.0;
                                    }
                                    break;
                                }
                            };
                            let p = wrap(o + d * t);
                            if first {
                                b = if n == V::Z { BINS } else { ((p.z / s.height * BINS as f32) as usize).min(BINS - 1) };
                                bins[b].n += 1.0;
                            }
                            let nl = n.dot(sun);
                            let alb = if nl > 0.0 { r_ } else { t_ };
                            let e = p + n * (1e-4 * nl.signum());
                            let seen = s.hit(e, sun).is_none();
                            for c in 0..3 {
                                let x = (w[c] * alb[c] * nl.abs()) as f64;
                                if seen {
                                    bins[b].l[if first { 0 } else { 1 }][c] += x;
                                }
                                if first {
                                    bins[b].open[0][c] += x;
                                    bins[b].open[1][c] += (r_[c] * (0.5 + 0.5 * n.z) + t_[c] * (0.5 - 0.5 * n.z)) as f64;
                                }
                            }
                            if first && seen {
                                bins[b].sun_vis += 1.0;
                            }
                            first = false;
                            // Next direction: reflect or transmit in proportion to their mean.
                            let pr = r_.element_sum() / (r_ + t_).element_sum();
                            let refl = r.f() < pr;
                            d = cos_dir(if refl { n } else { -n }, &mut r);
                            w *= if refl { r_ / pr } else { t_ / (1.0 - pr) };
                            o = p + d * 1e-4;
                        }
                    }
                    bins
                })
                .reduce(
                    || [Bin::default(); BINS + 1],
                    |mut a, b| {
                        for (x, y) in a.iter_mut().zip(&b) {
                            x.n += y.n;
                            x.sun_vis += y.sun_vis;
                            x.sky_vis += y.sky_vis;
                            for k in 0..4 {
                                for c in 0..3 {
                                    x.l[k][c] += y.l[k][c];
                                    if k < 2 {
                                        x.open[k][c] += y.open[k][c];
                                    }
                                }
                            }
                        }
                        a
                    },
                );
            println!("\n{name}, {density}/m2 x {leaves} blades, sun {sun_el} deg, height {:.2} m", s.height);
            println!("  hf         share  sun_vis  sky_vis | sun: first/open  all/first (r g b)    | sky: first/open  all/first (r g b)");
            for (i, b) in sum.iter().enumerate() {
                if b.n < 200.0 {
                    continue;
                }
                let total: f64 = sum.iter().map(|b| b.n).sum();
                let g = |k: usize| (0..3).map(|c| 1.0 + b.l[2 * k + 1][c] / b.l[2 * k][c].max(1e-9)).collect::<Vec<_>>();
                let (u, v) = (g(0), g(1));
                let label = if i == BINS { "ground   ".into() } else { format!("{:.2}-{:.2}", i as f32 / BINS as f32, (i + 1) as f32 / BINS as f32) };
                println!(
                    "  {label}  {:5.3}  {:5.3}    {:5.3}   | {:5.3}           {:5.2} {:5.2} {:5.2}      | {:5.3}           {:5.2} {:5.2} {:5.2}",
                    b.n / total, b.sun_vis / b.n, b.sky_vis / b.n,
                    b.l[0][1] / b.open[0][1].max(1e-9), u[0], u[1], u[2],
                    b.l[2][1] / b.open[1][1].max(1e-9), v[0], v[1], v[2]
                );
            }
        }
    }
}
