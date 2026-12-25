//! Oak and maple brush as clones (ADR 0167): the CPU twin of `shaders/clones.slang`, function for
//! function, and the split table it reads (`examples/clone_split.rs` writes it).

use glam::{DVec3, IVec3, Vec3};
use stw_procgen_core::noise::pcg3d;

/// Clone lattice in 2^-8 m units: 24 m, so cuts of the cells are 10 to 40 m wide.
pub const CLONE_CELL: i32 = 6144;
/// Length of the slow rise of the canopy inside a border, and of its leafy edge (m): fitted to the mean
/// canopy height by distance from openings, 10 NEON tiles (docs/research/species/gambel-oak.md, swarm/sp-gambel-oak).
pub const CLONE_EDGE_M: f32 = 0.8;
pub const CLONE_RIM_M: f32 = 7.0;
/// Largest crown radius (m); the lattice cell is 2 m and holds its seed in the middle 0.6, so
/// the 8 cells around a point hold every crown that can cover it.
pub const LUMP_R: f32 = 1.4;
/// Leaf mass between the crowns inside a clone, as a share of the dome.
pub const LUMP_FILL: f32 = 0.42;
/// Mean canopy top over the dome height, where crowns are not drawn.
pub const DOME_K: f32 = 0.8;
/// Crowns read their clone up to half this far away: borders fray.
pub const FRAY_M: f32 = 3.6;
pub const CLONE_N: usize = 5;
/// Growth for a share of the ground of 0, 1/8 .. 1, estimated from four points of port-brush's C++ port
/// (0.08, 0.31, 0.56, 0.81 of the ground at 0.05, 0.17, 0.43, 0.66). Measured since: it holds up to 0.06 too much or too
/// little; the fit is [-1.20, 0.02, 0.14, 0.27, 0.39, 0.52, 0.63, 0.76, 1.00]. Change both files AND rebuild the split table.
pub const GROW: [f32; 9] = [-0.3, 0.07, 0.13, 0.22, 0.34, 0.46, 0.57, 0.69, 1.0];

/// Slabs, sun, view and azimuth nodes of the split table.
pub const SPLIT: [usize; 4] = [6, 6, 6, 5];
/// Cumulative class shares of the whole-stand slabs, and the share of the ground they hold.
pub const STAND_CUM: [f32; 3] = [0.15, 0.45, 0.95];
pub const STAND_SHARE: [f32; 3] = [0.30, 0.65, 1.0];
pub const SLAB_H: [f32; 3] = [1.2, 2.5, 5.0];

/// `STW_CLONES=1` draws oak and maple brush this way (exploring, ADR 0167).
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("STW_CLONES").as_deref() == Ok("1"))
}

pub fn split_table() -> Vec<[f32; 4]> {
    // `STW_CLONE_SPLIT`: a table not built in yet (tools/clones_all.sh)
    let text = std::env::var("STW_CLONE_SPLIT").ok().and_then(|p| std::fs::read_to_string(p).ok());
    let v: Vec<f32> = text.as_deref().unwrap_or(include_str!("clone_split.txt")).split_whitespace().map(|x| x.parse().expect("number")).collect();
    let t: Vec<[f32; 4]> = v.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    assert_eq!(t.len(), SPLIT.iter().product::<usize>());
    t
}

fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = sat((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}
fn unit24(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn hash(c: IVec3, s: [u32; 3]) -> [u32; 3] {
    pcg3d([c.x as u32 ^ s[0], c.y as u32 ^ s[1], c.z as u32 ^ s[2]])
}
fn cell(k: i32) -> IVec3 {
    IVec3::new(k % 3 - 1, (k / 3) % 3 - 1, k / 9 - 1)
}

pub fn clone_height(cum: [f32; 3], u: f32) -> f32 {
    if u < cum[0] {
        mix(0.7, 2.0, u / cum[0].max(1e-3))
    } else if u < cum[1] {
        mix(2.0, 3.0, (u - cum[0]) / (cum[1] - cum[0]).max(1e-3))
    } else if u < cum[2] {
        mix(3.0, 6.0, (u - cum[1]) / (cum[2] - cum[1]).max(1e-3))
    } else {
        mix(6.0, 7.0, (u - cum[2]) / (1.0 - cum[2]).max(1e-3))
    }
}

pub fn clone_grow(share: f32) -> f32 {
    let f = sat(share) * 8.0;
    let i = (f as usize).min(7);
    mix(GROW[i], GROW[i + 1], f - i as f32)
}

/// Lattice position (2^-8 m units, fraction) of a point in ECEF metres.
pub fn lattice(p: DVec3) -> (IVec3, Vec3) {
    let u = p * 256.0;
    (u.floor().as_ivec3(), (u - u.floor()).as_vec3())
}

#[derive(Clone, Copy, Debug)]
pub struct Clones {
    pub s: [(Vec3, f32); CLONE_N],
    /// Shrink, top height, brightness, tone.
    pub a: [[f32; 4]; CLONE_N],
    /// Tests and the table: an endless clone of this height.
    pub inside: Option<f32>,
}

impl Clones {
    pub fn near(p: IVec3, sub: Vec3, c: Vec3, grow: f32, cum: [f32; 3], seed: [u32; 3]) -> Clones {
        let u = sub + c * 256.0;
        let pt = p + u.floor().as_ivec3();
        let cc = pt.div_euclid(IVec3::splat(CLONE_CELL));
        let off = c - ((pt - cc * CLONE_CELL).as_vec3() + (u - u.floor())) / 256.0;
        let seed_a = [seed[1], seed[0], seed[2]];
        let at = |k: i32| {
            let o = cell(k);
            let h = hash(cc + o, seed_a);
            (off + (o.as_vec3() + Vec3::new(unit24(h[0]), unit24(h[1]), unit24(h[2]))) * 24.0, 5.0 * (h[0] & 255) as f32 / 255.0, h)
        };
        let mut d: Vec<(f32, i32)> = (0..27).map(|k| ((at(k).0 - c).length() - at(k).1, k)).collect();
        d.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut cl = Clones { s: [(Vec3::ZERO, 0.0); CLONE_N], a: [[0.0; 4]; CLONE_N], inside: None };
        for i in 0..CLONE_N {
            let (q, w, h) = at(d[i].1);
            let g = pcg3d([h[0] ^ seed[0], h[1] ^ seed[1], h[2] ^ seed[2]]);
            cl.s[i] = (q, w);
            cl.a[i] = [
                0.1 + 0.8 * (g[1] & 255) as f32 / 255.0 + 20.0 * (unit24(g[0]) - grow).max(0.0),
                clone_height(cum, unit24(g[1])),
                0.84 + 0.32 * (g[0] & 255) as f32 / 255.0,
                unit24(g[2]),
            ];
        }
        cl
    }

    pub fn margin(&self, q: Vec3) -> (f32, usize, usize) {
        if self.inside.is_some() {
            return (50.0, 0, 1);
        }
        let (mut d1, mut d2, mut i1, mut i2) = (1e9f32, 1e9f32, 0, 0);
        for (i, (s, w)) in self.s.iter().enumerate() {
            let d = (q - *s).length() - w;
            if d < d1 {
                (d2, i2, d1, i1) = (d1, i1, d, i);
            } else if d < d2 {
                (d2, i2) = (d, i);
            }
        }
        (0.5 * (d2 - d1) - self.a[i1][0], i1, i2)
    }

    fn top_of(&self, i: usize) -> f32 {
        self.inside.unwrap_or(self.a[i][1])
    }
}

pub fn dome_height(m: f32, top: f32) -> f32 {
    let d = m.max(0.0);
    top * (1.0 - 0.45 * (-d / CLONE_EDGE_M).exp() - 0.22 * (-d / CLONE_RIM_M).exp())
}

#[derive(Clone, Copy, Debug)]
pub struct Top {
    pub h: f32,
    pub hk: f32,
    pub m: f32,
    pub grad: Vec3,
    pub lum: f32,
    pub tone: f32,
}

/// A point of the ground: lattice position, crown seed.
#[derive(Clone, Copy)]
pub struct At {
    pub p: IVec3,
    pub sub: Vec3,
    pub seed: [u32; 3],
}

pub fn canopy_top(cl: &Clones, at: &At, q: Vec3, wl: f32) -> Top {
    let (m, i1, i2) = cl.margin(q);
    let hd = dome_height(m, cl.top_of(i1));
    let inside = step(-0.2, 0.8, m);
    let gm = 0.5 * ((q - cl.s[i2].0).normalize_or_zero() - (q - cl.s[i1].0).normalize_or_zero());
    let slope = if m > 0.0 { DOME_K * cl.top_of(i1) * (0.45 / CLONE_EDGE_M * (-m / CLONE_EDGE_M).exp() + 0.22 / CLONE_RIM_M * (-m / CLONE_RIM_M).exp()) } else { 0.0 };
    let hdome = DOME_K * hd * inside;
    let mut t = Top { h: hdome, hk: hd, m, grad: gm * slope, lum: cl.a[i1][2], tone: cl.a[i1][3] };
    if wl > 0.0 && m > -4.6 {
        let (mut best, mut grad, mut hk1, mut lum1, mut tone1) = (LUMP_FILL * hd * inside, Vec3::ZERO, hd, t.lum * 0.95, t.tone);
        let u = at.sub + q * 256.0;
        let pt = at.p + u.floor().as_ivec3();
        let c: IVec3 = (pt - IVec3::splat(256)).div_euclid(IVec3::splat(512));
        let in_cell = ((pt - c * 512).as_vec3() + (u - u.floor())) / 256.0;
        let seed_c = [at.seed[2], at.seed[1], at.seed[0]];
        for k in 0..8 {
            let o = IVec3::new(k & 1, (k >> 1) & 1, k >> 2);
            let h = hash(c + o, seed_c);
            let v = |f: &dyn Fn(u32) -> f32| Vec3::new(f(h[0]), f(h[1]), f(h[2]));
            let dv = in_cell - (o.as_vec3() + 0.2 + 0.6 * v(&|x| (x >> 18) as f32 / 16384.0)) * 2.0;
            let r2 = dv.length_squared();
            if r2 >= LUMP_R * LUMP_R {
                continue;
            }
            let uo = v(&|x| ((x >> 9) & 511) as f32 / 511.0);
            let uz = v(&|x| (x & 511) as f32 / 511.0);
            let (mk, ik, _) = cl.margin(q - dv + (uo - 0.5) * FRAY_M);
            if mk <= 0.0 {
                continue;
            }
            let hk = dome_height(mk, cl.top_of(ik)) * (0.72 + 0.45 * uz.x) * sat(mk / 0.7);
            let rk = LUMP_R * (0.74 + 0.26 * uz.y) * mix(0.5, 1.0, sat(hk / 1.8));
            let x: f32 = 1.0 - r2 / (rk * rk);
            if x <= 0.0 {
                continue;
            }
            let z = hk * (0.42 + 0.58 * x.sqrt());
            if z > best {
                (best, hk1) = (z, hk);
                grad = -dv * (0.58 * hk / (rk * rk * x.sqrt().max(0.12)));
                lum1 = cl.a[ik][2] * (0.88 + 0.24 * uz.z);
                tone1 = cl.a[ik][3];
            }
        }
        t = Top { h: mix(hdome, best, wl), hk: mix(hd, hk1, wl), m, grad: t.grad.lerp(grad, wl), lum: mix(t.lum, lum1, wl), tone: mix(t.tone, tone1, wl) };
    }
    t
}

pub fn canopy_enter(cl: &Clones, at: &At, x: Vec3, dt: Vec3, top: f32, wl: f32) -> f32 {
    let run = top * dt.length();
    let n = (run / mix(2.0, 0.42, wl)).ceil().clamp(mix(4.0, 7.0, wl), mix(10.0, 26.0, wl)) as i32;
    let (mut hi, mut lo) = (top, -1.0f32);
    for i in 1..=n {
        let h = top * (1.0 - (i as f32 - 0.25) / n as f32);
        if canopy_top(cl, at, x - dt * h, wl).h > h {
            lo = h;
            break;
        }
        hi = h;
    }
    if lo >= 0.0 {
        for _ in 0..4 {
            let h = 0.5 * (lo + hi);
            if canopy_top(cl, at, x - dt * h, wl).h > h { lo = h } else { hi = h }
        }
    }
    lo
}

pub fn canopy_sun(cl: &Clones, at: &At, x: Vec3, h: f32, dt: Vec3, slant: f32, top: f32, wl: f32) -> f32 {
    let a = h + 0.06;
    let span = (top - a).max(0.0);
    let mut path = 0.0;
    for i in 0..7 {
        let (f0, f1) = (i as f32 / 7.0, (i + 1) as f32 / 7.0);
        let (h0, h1) = (a + span * f0 * f0, a + span * f1 * f1);
        let hm = 0.5 * (h0 + h1);
        let over = canopy_top(cl, at, x + dt * (hm - h), wl).h - hm;
        path += sat(over / 0.3) * (h1 - h0) * slant;
    }
    (-0.8 * path).exp()
}

/// Lateral run per metre of height and ray length per metre, of a direction `d` over the plane.
pub fn run_of(d: Vec3, n: Vec3) -> (Vec3, f32) {
    let up = d.dot(n).max(0.05);
    ((d - n * d.dot(n)) / up, 1.0 / up)
}

/// What a drawn crown pixel shows: sunlit and skylit factors (the shader's `clone_crown`).
pub fn crown_light(t: &Top, h: f32, n: Vec3, l: Vec3, lit: f32) -> [f32; 2] {
    let g = t.grad - n * t.grad.dot(n);
    let nc = (n - g).normalize();
    let up_h = sat(h / t.hk.max(0.3));
    let ao = mix(0.42, 1.0, up_h);
    [sat((nc.dot(l) + 0.3) / 1.3) * lit + 0.16 * (1.0 - lit) * ao, (0.55 + 0.45 * nc.dot(n)) * ao]
}

/// Light a shaded ground point still gets from the sky, by the clone margin.
pub fn ground_sky(m: f32) -> f32 {
    mix(1.0, 0.6, step(-2.5, 0.5, m))
}

/// The four components of one pixel with every crown drawn: sunlit crown, skylit crown, sunlit
/// ground, ground (`split` averages them). `v` from the surface to the eye.
pub fn trace(cl: &Clones, at: &At, x: Vec3, n: Vec3, v: Vec3, l: Vec3, top: f32) -> [f32; 4] {
    let (dv, _) = run_of(v, n);
    let (ds, slant) = run_of(l, n);
    let h = canopy_enter(cl, at, x, -dv, top, 1.0);
    if h >= 0.0 {
        let q = x + dv * h;
        let t = canopy_top(cl, at, q, 1.0);
        let c = crown_light(&t, h, n, l, canopy_sun(cl, at, q, h, ds, slant, top, 1.0));
        [c[0], c[1], 0.0, 0.0]
    } else {
        [0.0, 0.0, canopy_sun(cl, at, x, 0.0, ds, slant, top, 1.0), 1.0]
    }
}

/// Mean split over a planet-fixed patch of ground. `share` None: inside an endless clone of
/// height `h`; else a stand of clones that holds this share of the ground.
#[allow(clippy::too_many_arguments)]
pub fn split(origin: DVec3, n: Vec3, l: Vec3, v: Vec3, h: f32, share: Option<f32>, half: f32, m: usize, seed: [u32; 3]) -> [f32; 4] {
    let e = n.any_orthonormal_vector();
    let g = n.cross(e);
    let mut sum = [0f64; 4];
    for k in 0..m * m {
        let (i, j) = ((k % m) as f32 + 0.5, (k / m) as f32 + 0.5);
        let p = origin + (e * ((i / m as f32 - 0.5) * 2.0 * half) + g * ((j / m as f32 - 0.5) * 2.0 * half)).as_dvec3();
        let (lp, sub) = lattice(p);
        let at = At { p: lp, sub, seed };
        let mut cl = Clones::near(lp, sub, Vec3::ZERO, clone_grow(share.unwrap_or(1.0)), STAND_CUM, seed);
        if share.is_none() {
            cl.inside = Some(h);
        }
        let top = 1.17 * if share.is_none() { h } else { cl.a.iter().map(|a| a[1]).fold(0.0, f32::max) };
        let r = trace(&cl, &at, Vec3::ZERO, n, v, l, top);
        (0..4).for_each(|c| sum[c] += r[c] as f64);
    }
    sum.map(|s| (s / (m * m) as f64) as f32)
}

/// Directions of table node (sun, view, azimuth) over the normal `n`.
pub fn node_dirs(n: Vec3, s: usize, v: usize, a: usize) -> (Vec3, Vec3) {
    let e = n.any_orthonormal_vector();
    let g = n.cross(e);
    let mu = |i: usize| 0.08 + 0.92 * i as f32 / 5.0;
    let dir = |m: f32, az: f32| n * m + (e * az.cos() + g * az.sin()) * (1.0 - m * m).max(0.0).sqrt();
    (dir(mu(s), 0.0), dir(mu(v), a as f32 * std::f32::consts::FRAC_PI_4))
}

/// The shader's `split_at` with its low-sun fade (`split_dir`).
pub fn split_dir(table: &[[f32; 4]], slab: f32, n: Vec3, l: Vec3, v: Vec3) -> [f32; 4] {
    let (mus, muv) = (n.dot(l), n.dot(v).max(0.08));
    let (a, b) = (l - n * mus, v - n * n.dot(v));
    let az = (a.dot(b) / (a.length() * b.length()).max(1e-5)).clamp(-1.0, 1.0).acos();
    let f = [
        (az / std::f32::consts::FRAC_PI_4).clamp(0.0, 3.999),
        ((muv - 0.08) / 0.92 * 5.0).clamp(0.0, 4.999),
        ((mus.max(0.08) - 0.08) / 0.92 * 5.0).clamp(0.0, 4.999),
        if slab >= 3.0 { slab.min(4.999) } else { slab.clamp(0.0, 1.999) },
    ];
    let mut r = [0f32; 4];
    for i in 0..16usize {
        let o = [i & 1, (i >> 1) & 1, (i >> 2) & 1, i >> 3];
        let w: f32 = (0..4).map(|k| if o[k] == 1 { f[k].fract() } else { 1.0 - f[k].fract() }).product();
        let c: [usize; 4] = std::array::from_fn(|k| f[k] as usize + o[k]);
        let e = table[((c[3] * 6 + c[2]) * 6 + c[1]) * 5 + c[0]];
        (0..4).for_each(|k| r[k] += e[k] * w);
    }
    let low = sat(mus / 0.08);
    [r[0] * low, r[1], r[2] * low, r[3]]
}

pub fn height_slab(h: f32) -> f32 {
    (if h < 2.5 { (h - 1.2) / 1.3 } else { 1.0 + (h - 2.5) / 2.5 }).min(2.0)
}

/// The four components of one pixel past the crowns: the domes traced, their crowns from the
/// table over the dome's own slope (the shader's far branch, clones resolved).
pub fn trace_domes(table: &[[f32; 4]], cl: &Clones, at: &At, x: Vec3, n: Vec3, v: Vec3, l: Vec3, top: f32) -> [f32; 4] {
    let (dv, _) = run_of(v, n);
    let (ds, slant) = run_of(l, n);
    let h = canopy_enter(cl, at, x, -dv, top, 0.0).max(0.0);
    let q = x + dv * h;
    let t = canopy_top(cl, at, q, 0.0);
    let lit = canopy_sun(cl, at, q, h, ds, slant, top, 0.0);
    let g = t.grad - n * t.grad.dot(n);
    let s = split_dir(table, height_slab(t.hk), (n - g).normalize(), l, v);
    let c = fray_cover(t.m);
    [c * s[0] * lit, c * s[1], (1.0 - c) * lit + c * s[2] * lit, (1.0 - c) + c * s[3]]
}

/// Share of the ground the crowns hold at a margin: the frayed border, unresolved.
pub fn fray_cover(m: f32) -> f32 {
    step(-1.6, 1.4, m)
}

/// A crown of the 2 m lattice as the ground cuts it.
pub struct Cut {
    pub h: f32,
    pub r: f32,
    pub tint: [f32; 3],
    /// Handover hash (`shrubs.near` draws the crown while this is under the fade).
    pub u: f32,
    pub seed: u32,
    pub closed: f32,
}

/// Seed point of crown cell `c` (ECEF m) and its hash.
pub fn crown_seed_point(c: IVec3, seed: [u32; 3]) -> (DVec3, [u32; 3]) {
    let h = hash(c, [seed[2], seed[1], seed[0]]);
    let f = |x: u32| 0.2 + 0.6 * (x >> 18) as f64 / 16384.0;
    ((c.as_dvec3() + DVec3::new(f(h[0]), f(h[1]), f(h[2]))) * 2.0, h)
}

/// The crown at `q` whose seed stands `off` (m) from the ground; None where it does not grow.
pub fn cut_crown(q: DVec3, h: [u32; 3], off: f32, grow: f32, cum: [f32; 3], seed: [u32; 3]) -> Option<Cut> {
    let (p, sub) = lattice(q);
    let cl = Clones::near(p, sub, Vec3::ZERO, grow, cum, seed);
    let v = |f: &dyn Fn(u32) -> f32| Vec3::new(f(h[0]), f(h[1]), f(h[2]));
    let uo = v(&|x| ((x >> 9) & 511) as f32 / 511.0);
    let uz = v(&|x| (x & 511) as f32 / 511.0);
    let (mk, ik, _) = cl.margin((uo - 0.5) * FRAY_M);
    if mk <= 0.0 {
        return None;
    }
    let hk = dome_height(mk, cl.a[ik][1]) * (0.72 + 0.45 * uz.x) * sat(mk / 0.7);
    let rk = LUMP_R * (0.74 + 0.26 * uz.y) * mix(0.5, 1.0, sat(hk / 1.8));
    let x = 1.0 - off * off / (rk * rk);
    if x <= 0.0 || hk < 0.25 {
        return None;
    }
    let (lum, tone) = (cl.a[ik][2] * (0.88 + 0.24 * uz.z), cl.a[ik][3]);
    Some(Cut {
        h: hk * (0.42 + 0.58 * x.sqrt()),
        r: rk * x.sqrt(),
        tint: [lum * (0.90 + 0.20 * tone), lum * (0.98 + 0.04 * tone), lum * (1.04 - 0.10 * tone)],
        u: (((h[0] >> 9) ^ h[2]) & 511) as f32 / 512.0,
        seed: h[0] ^ h[1],
        closed: sat(mk / 2.5),
    })
}

/// Share of a 800 m square of planet-fixed ground inside clones at a growth.
pub fn held_share(origin: DVec3, n: Vec3, seed: [u32; 3], grow: f32) -> f32 {
    let e = n.any_orthonormal_vector();
    let m = 160i32;
    let held = (0..m * m)
        .filter(|k| {
            let p = origin + ((e * (k % m) as f32 + n.cross(e) * (k / m) as f32) * 5.0).as_dvec3();
            let (lp, sub) = lattice(p);
            Clones::near(lp, sub, Vec3::ZERO, grow, STAND_CUM, seed).margin(Vec3::ZERO).0 > 0.0
        })
        .count();
    held as f32 / (m * m) as f32
}

/// Growth that holds i / 8 of what full growth holds: what `GROW` must be.
pub fn grow_fit(origin: DVec3, n: Vec3, seed: [u32; 3]) -> (f32, Vec<f32>) {
    let full = held_share(origin, n, seed, 1.0);
    let fit = (0..=8)
        .map(|i| {
            let (mut a, mut b) = (-1.2f32, 1.0f32);
            for _ in 0..14 {
                let c = 0.5 * (a + b);
                if held_share(origin, n, seed, c) < full * i as f32 / 8.0 { a = c } else { b = c }
            }
            0.5 * (a + b)
        })
        .collect();
    (full, fit)
}

/// Radiance (r, g) of a split under a sun of weight 1 and a sky of weight 0.25, for the measured
/// oak canopy over cured grass.
fn colour(s: [f32; 4], cos_sun: f32, r: [f32; 2]) -> [f32; 2] {
    let (oak, straw) = ([0.033f32, 0.043], [0.099f32, 0.075]);
    std::array::from_fn(|k| oak[k] / r[0] * s[0] + 0.25 * oak[k] / r[1] * s[1] + straw[k] * (cos_sun * s[2] + 0.2 * s[3]))
}

/// Mean radiance of both far forms over that of the traced crowns, on 240 m of ground at sun
/// heights of 20, 40 and 65 degrees and two azimuths: (sun, azimuth, domes r g, stand r g).
pub fn far_over_near(table: &[[f32; 4]], origin: DVec3, n: Vec3, seed: [u32; 3]) -> Vec<(f32, f32, [f32; 2], [f32; 2])> {
    let e = n.any_orthonormal_vector();
    let dir = |el: f32, az: f32| n * el.to_radians().sin() + (e * az.cos() + n.cross(e) * az.sin()) * el.to_radians().cos();
    let reference = split_dir(table, 1.0, n, dir(70.0, 0.0), n);
    let norm = [reference[0] / 0.94, reference[1]].map(|x| x / (1.0 - reference[3]));
    let mut out = Vec::new();
    for sun in [20.0f32, 40.0, 65.0] {
        for az in [0.6f32, 2.4] {
            let (l, v) = (dir(sun, 0.0), dir(35.0, az));
            let (mut near, mut far) = ([0f64; 4], [0f64; 4]);
            let m = 90i32;
            for k in 0..m * m {
                let p = origin + ((e * ((k % m) as f32 / m as f32 - 0.5) + n.cross(e) * ((k / m) as f32 / m as f32 - 0.5)) * 240.0).as_dvec3();
                let (lp, sub) = lattice(p);
                let at = At { p: lp, sub, seed };
                let cl = Clones::near(lp, sub, Vec3::ZERO, clone_grow(0.65), STAND_CUM, seed);
                let top = 1.17 * cl.a.iter().map(|a| a[1]).fold(0.0, f32::max);
                let (a, b) = (trace(&cl, &at, Vec3::ZERO, n, v, l, top), trace_domes(table, &cl, &at, Vec3::ZERO, n, v, l, top));
                for c in 0..4 {
                    near[c] += a[c] as f64 / (m * m) as f64;
                    far[c] += b[c] as f64 / (m * m) as f64;
                }
            }
            let stand = split_dir(table, 4.0, n, l, v);
            println!("sun {sun:2.0} az {az:.1}: near {near:.3?} domes {far:.3?} stand {stand:.3?}");
            let sin = sun.to_radians().sin();
            let [a, b, c] = [near.map(|x| x as f32), far.map(|x| x as f32), stand].map(|s| colour(s, sin, norm));
            out.push((sun, az, [b[0] / a[0], b[1] / a[1]], [c[0] / a[0], c[1] / a[1]]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> (DVec3, Vec3, [u32; 3]) {
        let n = stw_planet_shape::normal_from_geodetic(40.67f64.to_radians(), (-111.79f64).to_radians());
        (stw_planet_shape::geodetic_to_ecef(40.67f64.to_radians(), (-111.79f64).to_radians(), 1700.0), n.as_vec3(), crate::pass::seeds().1)
    }

    #[test]
    fn the_far_mean_is_the_near_mean() {
        let (o, n, seed) = site();
        for (sun, az, domes, stand) in far_over_near(&split_table(), o, n, seed) {
            for x in domes.iter().chain(&stand) {
                assert!((x - 1.0).abs() < 0.05, "sun {sun} azimuth {az}: domes {domes:?} stand {stand:?}");
            }
        }
    }

    /// `GROW` gives the share of the ground it is asked for.
    #[test]
    fn clones_hold_their_share() {
        let (o, n, seed) = site();
        let full = held_share(o, n, seed, 1.0);
        for (i, g) in GROW.iter().enumerate() {
            let (got, want) = (held_share(o, n, seed, *g), full * i as f32 / 8.0);
            assert!((got - want).abs() < 0.03, "{i}: {got} for {want}; {:?}", grow_fit(o, n, seed));
        }
    }

    /// The five clones kept for a ray are enough for points 6 m from its middle.
    #[test]
    fn neighbours_agree_on_the_canopy() {
        let (o, n, seed) = site();
        let e = n.any_orthonormal_vector();
        let (mut off, mut m) = (0, 0);
        for k in 0..4000 {
            let p = o + (e * (k % 80) as f32 * 3.1 + n.cross(e) * (k / 80) as f32 * 3.7).as_dvec3();
            let q = e * 6.0;
            let (a, sa) = lattice(p);
            let (b, sb) = lattice(p + q.as_dvec3());
            let ta = canopy_top(&Clones::near(a, sa, Vec3::ZERO, 0.6, STAND_CUM, seed), &At { p: a, sub: sa, seed }, q, 1.0);
            let tb = canopy_top(&Clones::near(b, sb, Vec3::ZERO, 0.6, STAND_CUM, seed), &At { p: b, sub: sb, seed }, Vec3::ZERO, 1.0);
            m += 1;
            off += ((ta.h - tb.h).abs() > 0.05) as i32;
        }
        println!("{off} of {m} points differ");
        assert!(off * 100 < m, "{off} of {m}");
    }

    /// A table that was not rebuilt (all zeros) would paint far brush black.
    #[test]
    fn every_lit_row_has_light() {
        for (i, r) in split_table().iter().enumerate() {
            assert!(r[0] + r[2] > 0.0 && r[1] + r[3] > 0.0 && r[3] <= 1.0, "row {i}: {r:?}");
        }
    }

    /// slangc accepts what naga then rejects when the app loads the shader.
    #[test]
    fn naga_reads_the_shader() {
        let opts = wgpu::naga::front::spv::Options { adjust_coordinate_space: false, strict_capabilities: true, block_ctx_dump_prefix: None };
        let module = wgpu::naga::front::spv::parse_u8_slice(crate::pass::SPIRV, &opts).expect("naga parses shrubs.spv");
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).expect("valid module");
    }

    #[test]
    fn shader_constants_match() {
        let src = include_str!("../shaders/clones.slang");
        let get = |name: &str| -> f32 {
            let line = src.lines().find(|l| l.starts_with("static const") && l.contains(&format!(" {name} = "))).unwrap_or_else(|| panic!("no {name}"));
            line.split_once('=').unwrap().1.split(';').next().unwrap().trim().parse().unwrap()
        };
        assert_eq!(get("CLONE_CELL"), CLONE_CELL as f32);
        assert_eq!(get("CLONE_RIM_M"), CLONE_RIM_M);
        assert_eq!(get("CLONE_EDGE_M"), CLONE_EDGE_M);
        assert_eq!(get("LUMP_R"), LUMP_R);
        assert_eq!(get("LUMP_FILL"), LUMP_FILL);
        assert_eq!(get("DOME_K"), DOME_K);
        assert_eq!(get("FRAY_M"), FRAY_M);
        assert_eq!(get("CLONE_N"), CLONE_N as f32);
        let line = src.lines().find(|l| l.contains("float G[9]")).unwrap();
        let g: Vec<f32> = line.split_once("= {").unwrap().1.split('}').next().unwrap().split(',').map(|x| x.trim().parse().unwrap()).collect();
        assert_eq!(g, GROW);
    }
}
