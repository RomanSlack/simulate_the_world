// FROZEN COPY of spikes/s9-cloud-raymarch/src/noise.rs from spike S9 (commit d643574, sha256
// 63403aba261762da40a46867bb01ba8437567d48517c224442e776f66c1eb250), unmodified below this header.
// It is the CPU mirror of the density S9 renders, used here only so the Mitsuba reference sees
// exactly what S9 marches. Replace with stw_clouds::cloud_density when clouds-0005 lands.
#![allow(dead_code)]
//! CPU side of the cloud density function: tiling 3D noise volumes generated
//! with integer hashing (bit-identical on every machine), the synthetic
//! weather snapshot (stand-in for ERA5, clearly labelled), the coverage
//! threshold tables, and a CPU mirror of the shader's density for the
//! coverage metric and for picking camera targets.
use glam::DVec3;

pub const R_EARTH: f64 = 6_371_000.0;
/// Tiling periods (m) of the three coverage octaves and two erosion octaves.
pub const PERIODS: [f64; 5] = [240e3, 37e3, 7.3e3, 2.0e3, 0.35e3];
/// Amplitudes of the coverage octaves (sum 1).
pub const COV_AMP: [f64; 3] = [0.55, 0.30, 0.15];

/// Coverage amplitudes; the CPU coverage experiment can override them with
/// S9_COV_AMP=a,b,c (the GPU shader always uses COV_AMP).
pub fn cov_amp() -> [f64; 3] {
    std::env::var("S9_COV_AMP")
        .ok()
        .map(|s| {
            let v: Vec<f64> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            [v[0], v[1], v[2]]
        })
        .unwrap_or(COV_AMP)
}
/// Width of the soft ramp above the coverage threshold (noise units).
pub const SOFT: f64 = 0.06;
pub const SHAPE_N: usize = 128;
pub const DETAIL_N: usize = 32;
pub const WX_W: usize = 1440;
pub const WX_H: usize = 720;

// ---- hashing ---------------------------------------------------------------

pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = [
        v[0].wrapping_mul(1664525).wrapping_add(1013904223),
        v[1].wrapping_mul(1664525).wrapping_add(1013904223),
        v[2].wrapping_mul(1664525).wrapping_add(1013904223),
    ];
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    for x in v.iter_mut() {
        *x ^= *x >> 16;
    }
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

fn hash_cell(c: [i64; 3], f: i64, seed: u32) -> [u32; 3] {
    let w = |x: i64| x.rem_euclid(f) as u32;
    pcg3d([w(c[0]) ^ seed.wrapping_mul(0x9E37_79B9), w(c[1]).wrapping_add(seed), w(c[2]) ^ (seed << 7)])
}

// ---- tiling noise ------------------------------------------------------------

const GRAD: [[f64; 3]; 12] = [
    [1., 1., 0.], [-1., 1., 0.], [1., -1., 0.], [-1., -1., 0.],
    [1., 0., 1.], [-1., 0., 1.], [1., 0., -1.], [-1., 0., -1.],
    [0., 1., 1.], [0., -1., 1.], [0., 1., -1.], [0., -1., -1.],
];

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Tiling gradient noise at `f` cells per unit, roughly in [-1, 1].
fn perlin(p: [f64; 3], f: i64, seed: u32) -> f64 {
    let x = [p[0] * f as f64, p[1] * f as f64, p[2] * f as f64];
    let i = [x[0].floor(), x[1].floor(), x[2].floor()];
    let r = [x[0] - i[0], x[1] - i[1], x[2] - i[2]];
    let ii = [i[0] as i64, i[1] as i64, i[2] as i64];
    let mut v = [0.0f64; 8];
    for (k, vk) in v.iter_mut().enumerate() {
        let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
        let h = hash_cell([ii[0] + o[0], ii[1] + o[1], ii[2] + o[2]], f, seed);
        let g = GRAD[(h[0] % 12) as usize];
        let d = [r[0] - o[0] as f64, r[1] - o[1] as f64, r[2] - o[2] as f64];
        *vk = g[0] * d[0] + g[1] * d[1] + g[2] * d[2];
    }
    let (u, w, t) = (fade(r[0]), fade(r[1]), fade(r[2]));
    let l = |a: f64, b: f64, s: f64| a + (b - a) * s;
    let x00 = l(v[0], v[1], u);
    let x10 = l(v[2], v[3], u);
    let x01 = l(v[4], v[5], u);
    let x11 = l(v[6], v[7], u);
    l(l(x00, x10, w), l(x01, x11, w), t)
}

/// Inverted tiling Worley F1 at `f` cells per unit, in [0, 1] (1 at feature points).
fn worley(p: [f64; 3], f: i64, seed: u32) -> f64 {
    let x = [p[0] * f as f64, p[1] * f as f64, p[2] * f as f64];
    let i = [x[0].floor() as i64, x[1].floor() as i64, x[2].floor() as i64];
    let mut best = 9.0f64;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = [i[0] + dx, i[1] + dy, i[2] + dz];
                let h = hash_cell(c, f, seed);
                let s = 1.0 / 4294967296.0;
                let fp = [c[0] as f64 + h[0] as f64 * s, c[1] as f64 + h[1] as f64 * s, c[2] as f64 + h[2] as f64 * s];
                let d = [fp[0] - x[0], fp[1] - x[1], fp[2] - x[2]];
                best = best.min(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
            }
        }
    }
    1.0 - best.sqrt().min(1.0)
}

pub struct Volume {
    pub n: usize,
    pub data: Vec<u8>, // RGBA8, x fastest
}

fn gen_volume(n: usize, f: impl Fn([f64; 3]) -> [f64; 4] + Sync) -> Vec<[f64; 4]> {
    let mut out = vec![[0.0f64; 4]; n * n * n];
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4);
    let chunk = (n * n * n).div_ceil(threads);
    std::thread::scope(|s| {
        for (ci, part) in out.chunks_mut(chunk).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (k, v) in part.iter_mut().enumerate() {
                    let idx = ci * chunk + k;
                    let (x, y, z) = (idx % n, (idx / n) % n, idx / (n * n));
                    let p = [(x as f64 + 0.5) / n as f64, (y as f64 + 0.5) / n as f64, (z as f64 + 0.5) / n as f64];
                    *v = f(p);
                }
            });
        }
    });
    out
}

fn quantize(v: &[[f64; 4]]) -> Vec<u8> {
    v.iter().flat_map(|c| c.iter().map(|&x| (x.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
}

/// Shape volume, 128^3: R = gradient-noise fbm (coverage), G/B/A = inverted
/// Worley at 4/8/16 cells (erosion).
pub fn shape_volume(seed: u32) -> Volume {
    let n = SHAPE_N;
    let mut v = gen_volume(n, |p| {
        let mut fbm = 0.0;
        let mut a = 0.5;
        for (k, f) in [4i64, 8, 16, 32].iter().enumerate() {
            fbm += a * perlin(p, *f, seed + k as u32);
            a *= 0.5;
        }
        [fbm, worley(p, 4, seed + 11), worley(p, 8, seed + 12), worley(p, 16, seed + 13)]
    });
    // normalize the fbm channel to [0, 1] over its 0.1 and 99.9 percentiles
    let mut r: Vec<f64> = v.iter().map(|c| c[0]).collect();
    r.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (lo, hi) = (r[r.len() / 1000], r[r.len() - 1 - r.len() / 1000]);
    for c in v.iter_mut() {
        c[0] = (c[0] - lo) / (hi - lo);
    }
    Volume { n, data: quantize(&v) }
}

/// Detail volume, 32^3: inverted Worley at 4/8/16 cells.
pub fn detail_volume(seed: u32) -> Volume {
    let n = DETAIL_N;
    let v = gen_volume(n, |p| [worley(p, 4, seed + 21), worley(p, 8, seed + 22), worley(p, 16, seed + 23), 0.0]);
    Volume { n, data: quantize(&v) }
}

impl Volume {
    /// Trilinear sample with wrap, texel centres at (i + 0.5) / n, like the GPU sampler.
    pub fn sample(&self, u: [f64; 3]) -> [f64; 4] {
        let n = self.n as i64;
        let mut i0 = [0i64; 3];
        let mut fr = [0.0f64; 3];
        for a in 0..3 {
            let x = u[a] * n as f64 - 0.5;
            let f = x.floor();
            i0[a] = f as i64;
            fr[a] = x - f;
        }
        let mut out = [0.0f64; 4];
        for k in 0..8 {
            let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
            let w = (0..3).map(|a| if o[a] == 1 { fr[a] } else { 1.0 - fr[a] }).product::<f64>();
            let ix = (i0[0] + o[0]).rem_euclid(n) as usize;
            let iy = (i0[1] + o[1]).rem_euclid(n) as usize;
            let iz = (i0[2] + o[2]).rem_euclid(n) as usize;
            let base = 4 * (ix + self.n * (iy + self.n * iz));
            for c in 0..4 {
                out[c] += w * self.data[base + c] as f64 / 255.0;
            }
        }
        out
    }
    pub fn channel_mean(&self, c: usize) -> f64 {
        self.data.iter().skip(c).step_by(4).map(|&x| x as f64 / 255.0).sum::<f64>() / (self.data.len() / 4) as f64
    }
}

// ---- octave frames -----------------------------------------------------------

/// Fixed rotation per octave so the lattices of different octaves never align
/// (breaks visible tiling from orbit). Constant, so deterministic.
pub fn octave_rot(k: usize) -> glam::DMat3 {
    let a = [0.0, 0.61, 1.37, 2.11, 0.93][k];
    let b = [0.0, 0.83, 0.29, 1.71, 2.47][k];
    glam::DMat3::from_rotation_z(a) * glam::DMat3::from_rotation_x(b)
}

/// Texture coordinate of an absolute ECEF point for octave k (f64, reference).
pub fn octave_uvw(k: usize, x: DVec3) -> [f64; 3] {
    let q = octave_rot(k) * x / PERIODS[k];
    [q.x.rem_euclid(1.0), q.y.rem_euclid(1.0), q.z.rem_euclid(1.0)]
}

// ---- synthetic weather snapshot (stand-in for ERA5; procedural, labelled) ----

pub fn unit_from_latlon(lat_deg: f64, lon_deg: f64) -> DVec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin())
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// RGBA8 equirectangular 1440 x 720 (0.25 deg): R cover, G type (0 stratiform,
/// 1 cumuliform), B base / 6000 m, A thickness / 8000 m.
/// Features: global noise field, one Pacific front, one stratocumulus deck off
/// California, one cumulus field over 40.6 N 111.7 W.
pub fn weather_map(shape: &Volume) -> Vec<u8> {
    let mut out = vec![0u8; WX_W * WX_H * 4];
    let front_a = unit_from_latlon(52.0, -155.0);
    let front_b = unit_from_latlon(33.0, -118.0);
    let front_n = front_a.cross(front_b).normalize();
    let sc = unit_from_latlon(27.0, -130.0);
    let cu = unit_from_latlon(40.6, -111.7);
    for j in 0..WX_H {
        for i in 0..WX_W {
            let lat = 90.0 - (j as f64 + 0.5) * 180.0 / WX_H as f64;
            let lon = -180.0 + (i as f64 + 0.5) * 360.0 / WX_W as f64;
            let u = unit_from_latlon(lat, lon);
            let s = |sc: f64, o: f64| shape.sample([u.x * sc + o, u.y * sc + o * 0.7, u.z * sc + o * 0.3])[0];
            let na = s(1.1, 0.13);
            let nb = s(3.7, 0.41);
            let mut cover = (0.55 + 1.8 * (na - 0.5) + 0.9 * (nb - 0.5)).clamp(0.0, 1.0);
            let mut ty = smoothstep(0.45, 0.62, s(2.3, 0.77));
            let mut base = 800.0 + 1400.0 * ty + 600.0 * (nb - 0.5);
            let mut thick = 700.0 + 2100.0 * ty;
            // front: band within 150 to 350 km of the great circle between its ends
            let d_plane = u.dot(front_n).abs() * R_EARTH;
            let between = u.cross(front_a).dot(front_n) <= 0.05 && front_b.cross(u).dot(front_n) <= 0.05;
            let wf = if between { 1.0 - smoothstep(150e3, 350e3, d_plane) } else { 0.0 };
            let mix = |a: f64, b: f64, w: f64| a + (b - a) * w;
            cover = mix(cover, 0.95, wf);
            ty = mix(ty, 0.0, wf);
            base = mix(base, 1500.0, wf);
            thick = mix(thick, 6000.0, wf);
            let ang = |c: DVec3| u.dot(c).clamp(-1.0, 1.0).acos() * R_EARTH;
            let ws = 1.0 - smoothstep(1000e3, 1300e3, ang(sc));
            cover = mix(cover, 0.85, ws);
            ty = mix(ty, 0.15, ws);
            base = mix(base, 500.0, ws);
            thick = mix(thick, 450.0, ws);
            let wc = 1.0 - smoothstep(220e3, 340e3, ang(cu));
            cover = mix(cover, 0.40, wc);
            ty = mix(ty, 1.0, wc);
            base = mix(base, 2400.0, wc);
            thick = mix(thick, 3000.0, wc);
            let o = 4 * (i + WX_W * j);
            out[o] = (cover * 255.0).round() as u8;
            out[o + 1] = (ty * 255.0).round() as u8;
            out[o + 2] = (base / 6000.0 * 255.0).round().clamp(0.0, 255.0) as u8;
            out[o + 3] = (thick / 8000.0 * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub cover: f64,
    pub ty: f64,
    pub base: f64,
    pub thick: f64,
}

/// Bilinear lookup like the GPU sampler (u repeats, v clamps).
pub fn column(wx: &[u8], u: DVec3) -> Column {
    let lat = u.z.clamp(-1.0, 1.0).asin().to_degrees();
    let lon = u.y.atan2(u.x).to_degrees();
    let x = (lon + 180.0) / 360.0 * WX_W as f64 - 0.5;
    let y = ((90.0 - lat) / 180.0 * WX_H as f64 - 0.5).clamp(0.0, WX_H as f64 - 1.0);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut c = [0.0f64; 4];
    for k in 0..4 {
        let (ox, oy) = (k & 1, k >> 1);
        let w = (if ox == 1 { fx } else { 1.0 - fx }) * (if oy == 1 { fy } else { 1.0 - fy });
        let ix = (x0 as i64 + ox as i64).rem_euclid(WX_W as i64) as usize;
        let iy = ((y0 as i64 + oy as i64).min(WX_H as i64 - 1)) as usize;
        for ch in 0..4 {
            c[ch] += w * wx[4 * (ix + WX_W * iy) + ch] as f64 / 255.0;
        }
    }
    Column { cover: c[0], ty: c[1], base: c[2] * 6000.0, thick: c[3] * 8000.0 }
}

// ---- coverage-preserving thresholds -------------------------------------------

pub const THR_N: usize = 64;

/// Threshold tables thr[state][i] = F_n^-1(1 - i / 63) for the band-limited
/// coverage noise in three LOD states: octave 1 only, octaves 1+2, all three
/// (dropped octaves replaced by their mean, as the shader does).
pub fn threshold_tables(shape: &Volume) -> [[f64; THR_N]; 3] {
    let m = shape.channel_mean(0);
    let ns = 1 << 20;
    let mut samples = [Vec::with_capacity(ns), Vec::with_capacity(ns), Vec::with_capacity(ns)];
    for i in 0..ns as u32 {
        let r = |k: u32| {
            let h = pcg3d([i, k, 0x5139]);
            [h[0] as f64 / 4294967296.0, h[1] as f64 / 4294967296.0, h[2] as f64 / 4294967296.0]
        };
        let n1 = shape.sample(r(1))[0];
        let n2 = shape.sample(r(2))[0];
        let n3 = shape.sample(r(3))[0];
        let a = cov_amp();
        samples[0].push(a[0] * n1 + a[1] * m + a[2] * m);
        samples[1].push(a[0] * n1 + a[1] * n2 + a[2] * m);
        samples[2].push(a[0] * n1 + a[1] * n2 + a[2] * n3);
    }
    let mut out = [[0.0f64; THR_N]; 3];
    for s in 0..3 {
        samples[s].sort_by(|a, b| a.partial_cmp(b).unwrap());
        for i in 0..THR_N {
            let f = i as f64 / (THR_N - 1) as f64;
            let q = ((1.0 - f) * (ns - 1) as f64).round() as usize;
            out[s][i] = samples[s][q];
        }
    }
    out
}

pub fn thr_lookup(t: &[[f64; THR_N]; 3], s: usize, f: f64) -> f64 {
    let x = f.clamp(0.0, 1.0) * (THR_N - 1) as f64;
    let i = (x.floor() as usize).min(THR_N - 2);
    let fr = x - i as f64;
    t[s][i] * (1.0 - fr) + t[s][i + 1] * fr
}

// ---- CPU density mirror (full detail) ------------------------------------------

pub struct Field {
    pub shape: Volume,
    pub detail: Volume,
    pub wx: Vec<u8>,
    pub thr: [[f64; THR_N]; 3],
    pub means: [f64; 5],
}

impl Field {
    pub fn new(seed: u32) -> Field {
        let shape = shape_volume(seed);
        let detail = detail_volume(seed);
        let wx = weather_map(&shape);
        let thr = threshold_tables(&shape);
        let ero1 = |c: &Volume| 0.625 * c.channel_mean(1) + 0.25 * c.channel_mean(2) + 0.125 * c.channel_mean(3);
        let ero2 = 0.625 * detail.channel_mean(0) + 0.25 * detail.channel_mean(1) + 0.125 * detail.channel_mean(2);
        let m0 = shape.channel_mean(0);
        let means = [m0, m0, m0, ero1(&shape), ero2];
        Field { shape, detail, wx, thr, means }
    }

    /// Coverage value before thresholding: returns (dc, column). `dc` > 0 means cloudy.
    pub fn coverage(&self, x: DVec3) -> (f64, Column) {
        let col = column(&self.wx, x.normalize());
        let a = cov_amp();
        // S9_COV_2D=1 (CPU experiment): coverage noise sampled on the ground
        // sphere below x, so it is constant along each column
        let x = if std::env::var("S9_COV_2D").is_ok() { x.normalize() * R_EARTH } else { x };
        let n = a[0] * self.shape.sample(octave_uvw(0, x))[0]
            + a[1] * self.shape.sample(octave_uvw(1, x))[0]
            + a[2] * self.shape.sample(octave_uvw(2, x))[0];
        let thr = thr_lookup(&self.thr, 2, col.cover);
        (((n - thr) / SOFT).clamp(0.0, 1.0), col)
    }

    /// Normalized density in [0, 1] at full detail, and sigma_max for the column.
    pub fn density(&self, x: DVec3) -> (f64, f64) {
        let z = x.length() - R_EARTH;
        let col = column(&self.wx, x.normalize());
        if z < col.base || z > col.base + col.thick || col.cover <= 0.0 {
            return (0.0, 0.0);
        }
        let (dc, _) = self.coverage(x);
        if dc <= 0.0 {
            return (0.0, 0.0);
        }
        let h = (z - col.base) / col.thick;
        let sat = |v: f64| v.clamp(0.0, 1.0);
        let strat = sat(h / 0.15) * sat((1.0 - h) / 0.2);
        let cu = sat(h / 0.08) * sat((dc.sqrt() * 1.1 - h) / 0.25);
        let p = strat + (cu - strat) * col.ty;
        let d0 = dc * p;
        let s1 = self.shape.sample(octave_uvw(3, x));
        let s2 = self.detail.sample(octave_uvw(4, x));
        let e = 0.7 * (0.625 * s1[1] + 0.25 * s1[2] + 0.125 * s1[3]) + 0.3 * (0.625 * s2[0] + 0.25 * s2[1] + 0.125 * s2[2]);
        let ke = 0.35 + 0.2 * col.ty;
        let d = sat((d0 - ke * e) / (1.0 - ke * e));
        (d, 0.03 + 0.02 * col.ty)
    }
}
