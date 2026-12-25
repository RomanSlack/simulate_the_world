//! Light inside a leafy crown as a table, made by our own Monte Carlo (proposed ADR 0188).
//!
//! A generated crown (a unit sphere of small two-sided discs in clumps) is lit by the sun or by a
//! uniform sky dome, and photons are followed from leaf to leaf. Every hit adds to the irradiance
//! of the leaves in its cell of the crown: radius, angle between the place in the crown and the
//! light, and the crown's optical radius. Two things keep it small and fit for every colour:
//!
//! - Orders of scattering are kept apart. A leaf that scatters the share `w` of its light scales
//!   order k by w^k, so one table serves every colour, species, season and tint.
//! - The field at a leaf is a mean and a flux vector, so the leaf's own direction is free:
//!   `E(n) = a + n . F / 2`, with F in the plane of the light and the place.
//!
//! Units: irradiance per unit normal sun irradiance, or per unit dome irradiance on open ground.
//! Light from sunlit ground is the dome turned upside down.
//!
//! [`Hot`] is the share of leaf area in the sun among the area the eye sees, by the angle between
//! sun and eye and both depths: near the sun's direction the eye looks through the sun's gaps.

use std::f32::consts::PI;

/// Optical radii of the crowns traced: leaf area density x 0.5 x radius.
pub const RADII: [f32; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];
/// Cells of the crown radius (edges), and of the cosine to the light (even).
const RHO_EDGE: [f32; 6] = [0.0, 0.45, 0.65, 0.80, 0.92, 9.0];
pub const RHO_AT: [f32; 5] = [0.34, 0.56, 0.73, 0.86, 0.96];
pub const N_RHO: usize = 5;
pub const N_MU: usize = 8;
/// Hot spot: angles (degrees) between sun and eye, and depth cells toward sun and eye.
pub const HOT_DEG: [f32; 8] = [0.0, 4.0, 9.0, 17.0, 30.0, 50.0, 90.0, 180.0];
const HOT_TS: [f32; 8] = [0.0, 0.25, 0.5, 1.0, 1.5, 2.5, 4.0, 99.0];
pub const HOT_TS_AT: [f32; 7] = [0.12, 0.37, 0.74, 1.24, 1.95, 3.15, 5.0];
const HOT_TE: [f32; 5] = [0.0, 0.3, 0.8, 2.0, 99.0];
pub const HOT_TE_AT: [f32; 4] = [0.14, 0.52, 1.3, 2.8];

type V = [f32; 3];
fn add(a: V, b: V, s: f32) -> V {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V) -> V {
    let s = 1.0 / dot(a, a).sqrt().max(1e-9);
    a.map(|x| x * s)
}
fn frame(n: V) -> (V, V) {
    let s = if n[2] < 0.0 { -1.0 } else { 1.0 };
    let (a, b) = (-1.0 / (s + n[2]), n[0] * n[1] * -1.0 / (s + n[2]));
    ([1.0 + s * n[0] * n[0] * a, s * b, -s * n[0]], [b, s + n[1] * n[1] * a, -n[1]])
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
    fn ball(&mut self) -> V {
        let r = self.f().cbrt();
        self.sphere().map(|x| x * r)
    }
}

/// What the crown is made of.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub name: &'static str,
    /// Disc radius, discs per clump, clump radius (crown radius = 1).
    pub leaf: f32,
    pub clump: usize,
    pub clump_r: f32,
    /// How far leaves face out of the crown, 0 to 1.
    pub outward: f32,
    /// Share of the scattered light that comes back from the lit side, r / (r + t).
    pub back: f32,
}

/// Optics from docs/research/measured-optics.md (green channel, gloss taken off).
pub const BROAD: Kind = Kind { name: "broad leaf", leaf: 0.035, clump: 9, clump_r: 0.13, outward: 0.45, back: 0.49 };
/// A shoot of 60 needles catches 0.46 of its own scattered light, as measured shoots do.
pub const NEEDLE: Kind = Kind { name: "needle shoot", leaf: 0.014, clump: 60, clump_r: 0.076, outward: 0.0, back: 0.72 };
/// Felted leaves: white hairs reflect, little goes through (0.06 is a guess: not measured).
pub const SAGE: Kind = Kind { name: "sagebrush", leaf: 0.025, clump: 14, clump_r: 0.09, outward: 0.25, back: 0.83 };

struct Crown {
    discs: Vec<(V, V)>,
    r: f32,
    start: Vec<u32>,
    items: Vec<u32>,
    n: i32,
    cell: f32,
}

const HALF: f32 = 1.16;

impl Crown {
    fn new(k: &Kind, tau: f32, rng: &mut Rng) -> Self {
        // leaf area = 2 tau x volume of the unit sphere
        let count = (2.0 * tau * 4.0 / 3.0 / (k.leaf * k.leaf)) as usize;
        let mut discs = Vec::with_capacity(count);
        let (mut c, mut left) = ([0.0; 3], 0);
        while discs.len() < count {
            if left == 0 {
                c = rng.ball().map(|x| x * (1.0 - 0.6 * k.clump_r));
                left = k.clump;
            }
            left -= 1;
            let p = add(c, rng.ball(), k.clump_r);
            let u = rng.sphere();
            discs.push((p, norm(add(u, norm(p), k.outward))));
        }
        let cell = (2.0 * k.leaf).max(0.05);
        let n = (2.0 * HALF / cell).ceil() as i32;
        let mut lists = vec![Vec::new(); (n * n * n) as usize];
        for (i, (p, a)) in discs.iter().enumerate() {
            let e: V = std::array::from_fn(|j| k.leaf * (1.0 - a[j] * a[j]).max(0.0).sqrt());
            let lo: [i32; 3] = std::array::from_fn(|j| (((p[j] - e[j] + HALF) / cell) as i32).clamp(0, n - 1));
            let hi: [i32; 3] = std::array::from_fn(|j| (((p[j] + e[j] + HALF) / cell) as i32).clamp(0, n - 1));
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        lists[((z * n + y) * n + x) as usize].push(i as u32);
                    }
                }
            }
        }
        let (mut start, mut items) = (vec![0], Vec::new());
        for l in lists {
            items.extend(l);
            start.push(items.len() as u32);
        }
        Self { discs, r: k.leaf, start, items, n, cell }
    }

    /// First disc on the way: distance and index. With `any`, any disc.
    fn hit(&self, o: V, d: V, skip: u32, any: bool) -> Option<(f32, u32)> {
        let d = d.map(|x| if x.abs() < 1e-6 { 1e-6 } else { x });
        let inv = d.map(|x| 1.0 / x);
        let (mut t0, mut t1) = (0.0f32, f32::MAX);
        for k in 0..3 {
            let (a, b) = ((-HALF - o[k]) * inv[k], (HALF - o[k]) * inv[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 >= t1 {
            return None;
        }
        let s = add(o, d, t0);
        let mut c: [i32; 3] = std::array::from_fn(|k| (((s[k] + HALF) / self.cell) as i32).clamp(0, self.n - 1));
        let mut tn: V = std::array::from_fn(|k| ((c[k] + (d[k] > 0.0) as i32) as f32 * self.cell - HALF - o[k]) * inv[k]);
        let dt = inv.map(|x| (self.cell * x).abs());
        let mut best = (f32::MAX, u32::MAX);
        loop {
            let id = ((c[2] * self.n + c[1]) * self.n + c[0]) as usize;
            for &i in &self.items[self.start[id] as usize..self.start[id + 1] as usize] {
                let (p, a) = &self.discs[i as usize];
                let t = dot(add(*p, o, -1.0), *a) / dot(d, *a);
                if t > 1e-5 && t < best.0 && i != skip {
                    let q = add(add(o, d, t), *p, -1.0);
                    if dot(q, q) < self.r * self.r {
                        best = (t, i);
                        if any {
                            return Some(best);
                        }
                    }
                }
            }
            let k = if tn[0] < tn[1] && tn[0] < tn[2] { 0 } else if tn[1] < tn[2] { 1 } else { 2 };
            if best.0 <= tn[k] {
                return Some(best);
            }
            c[k] += if d[k] > 0.0 { 1 } else { -1 };
            tn[k] += dt[k];
            if c[k] < 0 || c[k] >= self.n {
                return (best.1 != u32::MAX).then_some(best);
            }
        }
    }
}

fn cell_of(p: V, axis: V) -> usize {
    let r = dot(p, p).sqrt();
    let i = (1..N_RHO).take_while(|&i| r >= RHO_EDGE[i]).count();
    let mu = dot(p, axis) / r.max(1e-6);
    i * N_MU + (((mu + 1.0) * 0.5 * N_MU as f32) as usize).min(N_MU - 1)
}

/// Orders kept: the light itself, then what met 1, 2, 3, ... leaves.
const ORDERS: usize = 7;
/// Per cell and order: mean irradiance `a`, flux out of the crown, flux along the light's way in.
type Cells = Vec<[[f64; 3]; ORDERS]>;

/// One light, one crown shape. `out` counts what leaves the crown, per order (energy check).
pub struct Field {
    pub cells: Vec<[[f32; 3]; ORDERS]>,
    /// Power caught from the source, and leaving the crown after order k, per unit crown section.
    pub caught: f32,
    pub leaves: [f32; ORDERS],
}

fn trace(k: &Kind, tau: f32, dome: bool, photons: usize, seed: u64) -> (Cells, Vec<f64>, f64, [f64; ORDERS]) {
    let mut rng = Rng(seed);
    let crown = Crown::new(k, tau, &mut rng);
    let z = [0.0, 0.0, 1.0];
    let mut sum: Cells = vec![[[0.0; 3]; ORDERS]; N_RHO * N_MU];
    let mut area = vec![0.0f64; N_RHO * N_MU];
    for (p, a) in &crown.discs {
        let (u, v) = frame(*a);
        for _ in 0..4 {
            let (s, t) = (k.leaf * rng.f().sqrt(), 2.0 * PI * rng.f());
            area[cell_of(add(add(*p, u, s * t.cos()), v, s * t.sin()), z)] += (PI * k.leaf * k.leaf) as f64 * 0.25;
        }
    }
    let rim = HALF;
    let power = (PI * rim * rim) as f64 / photons as f64 * if dome { 2.0 } else { 1.0 };
    let (mut caught, mut out) = (0.0, [0.0; ORDERS]);
    for _ in 0..photons {
        let from = if dome { let mut d = rng.sphere(); d[2] = d[2].abs(); d } else { z };
        let (u, v) = frame(from);
        let (s, t) = (rim * rng.f().sqrt(), 2.0 * PI * rng.f());
        let mut o = add(add(from.map(|x| x * 3.0), u, s * t.cos()), v, s * t.sin());
        let mut d = from.map(|x| -x);
        let mut skip = u32::MAX;
        for order in 0..ORDERS {
            let Some((t, i)) = crown.hit(o, d, skip, false) else {
                if order > 0 {
                    out[order] += power;
                }
                break;
            };
            if order == 0 {
                caught += power;
            }
            o = add(o, d, t);
            skip = i;
            let q = &mut sum[cell_of(o, z)][order];
            q[0] += power;
            let rad = norm(o);
            // the flux in the skewed axes (outward, light): solve against the plane of both
            let (dr, ds, c) = (dot(d, rad) as f64, d[2] as f64, rad[2] as f64);
            let det = (1.0 - c * c).max(0.04);
            q[1] -= power * (dr - c * ds) / det;
            q[2] -= power * (ds - c * dr) / det;
            // Lambert from the lit or the far side
            let a = crown.discs[i as usize].1;
            let lit = if dot(a, d) < 0.0 { a } else { a.map(|x| -x) };
            let n = if rng.f() < k.back { lit } else { lit.map(|x| -x) };
            d = norm(add(n, rng.sphere(), 0.9999));
        }
    }
    (sum, area, caught, out)
}

/// Mean of `crowns` generated crowns, `photons` each.
pub fn field(k: &Kind, tau: f32, dome: bool, photons: usize, crowns: u64, seed: u64) -> Field {
    let mut sum: Cells = vec![[[0.0; 3]; ORDERS]; N_RHO * N_MU];
    let mut area = vec![0.0f64; N_RHO * N_MU];
    let (mut caught, mut leaves) = (0.0, [0.0f64; ORDERS]);
    let parts: Vec<_> = std::thread::scope(|s| {
        let h: Vec<_> = (0..crowns).map(|c| s.spawn(move || trace(k, tau, dome, photons, seed.wrapping_mul(0x9e37_79b9).wrapping_add(c * 7919 + tau.to_bits() as u64)))).collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (s, a, c, o) in parts {
        for (x, y) in sum.iter_mut().flatten().flatten().zip(s.iter().flatten().flatten()) {
            *x += y;
        }
        for (x, y) in area.iter_mut().zip(a) {
            *x += y;
        }
        caught += c;
        for (x, y) in leaves.iter_mut().zip(o) {
            *x += y;
        }
    }
    // A leaf area A turned every way under the flux F and the mean intensity catches 2 a A, and
    // its hits weighted by their direction add up to F A / 2.
    let cells = sum.iter().zip(&area).map(|(c, &a)| c.map(|o| [o[0] / (2.0 * a), 2.0 * o[1] / a, 2.0 * o[2] / a].map(|x| x as f32))).collect();
    let unit = 1.0 / (PI as f64 * crowns as f64);
    Field { cells, caught: (caught * unit) as f32, leaves: leaves.map(|x| (x * unit) as f32) }
}

/// Eight numbers per cell: `o1` (a, Fr, Fs), `o2` (a, Fr, Fs), `o3` a, ratio q of later orders.
/// Sun: o1 is what met one leaf. Dome: o1 is the sky itself, which met none.
pub fn pack(f: &Field, dome: bool) -> Vec<[f32; 8]> {
    let b = if dome { 0 } else { 1 };
    f.cells
        .iter()
        .map(|c| {
            let q = (c[b + 3][0] / c[b + 2][0].max(1e-6)).clamp(0.0, 0.95);
            [c[b][0], c[b][1], c[b][2], c[b + 1][0], c[b + 1][1], c[b + 1][2], c[b + 2][0], q]
        })
        .collect()
}

/// Share in the sun of the leaf area the eye sees: `[angle][ts][te]`.
pub type Hot = [[[f32; 4]; 7]; 8];

pub fn hot(k: &Kind, rays: usize, crowns: u64, seed: u64) -> Hot {
    let mut n = vec![[0u32; 2]; 8 * 7 * 4];
    let parts: Vec<_> = std::thread::scope(|s| {
        let h: Vec<_> = (0..crowns)
            .map(|c| {
                s.spawn(move || {
                    let tau = [2.0, 4.0, 6.0][c as usize % 3];
                    let mut rng = Rng(seed + c * 104_729);
                    let crown = Crown::new(k, tau, &mut rng);
                    let mut n = vec![[0u32; 2]; 8 * 7 * 4];
                    let depth = |p: V, d: V| {
                        let b = dot(p, d);
                        let c = dot(p, p) - 1.0;
                        if c >= 0.0 { 0.0 } else { tau * ((b * b - c).sqrt() - b) }
                    };
                    for _ in 0..rays {
                        let i = ((rng.f() * crown.discs.len() as f32) as usize).min(crown.discs.len() - 1);
                        let (c, a) = crown.discs[i];
                        let (u, v) = frame(a);
                        let (s, t) = (k.leaf * rng.f().sqrt(), 2.0 * PI * rng.f());
                        let p = add(add(c, u, s * t.cos()), v, s * t.sin());
                        let e = rng.sphere();
                        // seen area is what the eye projects
                        if rng.f() > dot(a, e).abs() || crown.hit(p, e, i as u32, true).is_some() {
                            continue;
                        }
                        let te = depth(p, e);
                        let y = (0..3).take_while(|&j| te >= HOT_TE[j + 1]).count();
                        let (u, v) = frame(e);
                        for (x, deg) in HOT_DEG.iter().enumerate() {
                            let (th, ph) = (deg.to_radians(), 2.0 * PI * rng.f());
                            let l = add(add(e.map(|q| q * th.cos()), u, th.sin() * ph.cos()), v, th.sin() * ph.sin());
                            let ts = depth(p, l);
                            let z = (0..6).take_while(|&j| ts >= HOT_TS[j + 1]).count();
                            let q = &mut n[(x * 7 + z) * 4 + y];
                            q[0] += 1;
                            q[1] += (crown.hit(p, l, i as u32, true).is_none()) as u32;
                        }
                    }
                    n
                })
            })
            .collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for p in parts {
        for (a, b) in n.iter_mut().zip(p) {
            a[0] += b[0];
            a[1] += b[1];
        }
    }
    let mut out: Hot = std::array::from_fn(|x| {
        std::array::from_fn(|z| {
            std::array::from_fn(|y| {
                let q = n[(x * 7 + z) * 4 + y];
                if q[0] < 200 { f32::NAN } else { q[1] as f32 / q[0] as f32 }
            })
        })
    });
    // Cells that cannot occur (at angle 0 both depths are equal) take the nearest one toward the eye's side.
    for t in out.iter_mut() {
        for (z, row) in t.iter_mut().enumerate() {
            let known: Vec<(usize, f32)> = row.iter().copied().enumerate().filter(|v| !v.1.is_nan()).collect();
            for (y, v) in row.iter_mut().enumerate() {
                if v.is_nan() {
                    *v = known.iter().min_by_key(|k| k.0.abs_diff(y)).map_or((-HOT_TS_AT[z]).exp(), |k| k.1);
                }
            }
        }
    }
    out
}
