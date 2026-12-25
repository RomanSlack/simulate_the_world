//! Reference for `clouds.sky` (shade-truth): the light a level card gets under the drawn cloud
//! field, by backward Monte Carlo through the CPU density (all scattering orders, light that
//! bounces between ground and cloud included).
//!
//!   sky_truth --cam X,Y,Z --sun X,Y,Z --dt S --e-sun W --e-clear W --albedo A --out FILE.json
//!             [--snapshot era5-2012-06-25T21-blcu] [--box-km 40] [--dx 80] [--dz 60] [--paths 400] [--points 0] [--view AZ,PITCH,FOV,W,H]
//!
//! `cam` ECEF (m), `sun` ECEF unit vector, `dt` seconds since the snapshot, `e_sun` normal to
//! the beam at the ground, `e_clear` the clear sky on a level card (one channel). The field is
//! baked into a periodic box around the camera. Phase: Henyey-Greenstein, g 0.86 liquid, 0.75 ice.
//! The clear sky is taken as uniform (its irradiance is right, its gradient is not). No air
//! between the clouds. Writes one radiance per direction (16 rings of equal cosine weight x 32
//! azimuths from north to east), with its cloud optical depth, and with `--points N` the direct
//! and diffuse light at N places in the box.

use std::path::PathBuf;

use glam::DVec3;
use stw_clouds::density::{cloud_column, density_at, east_north};
use stw_clouds::noise::CloudNoise;
use stw_clouds::{CloudParams, Snapshot};
use stw_planet_shape::WGS84;

const RINGS: usize = 16;
const AZ: usize = 32;
const B: usize = 8;

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Extinction on a box, periodic in x (east) and y (north), z = height above the ellipsoid.
struct Grid {
    n: [usize; 3],
    dx: f64,
    dz: f64,
    z0: f64,
    s: Vec<f32>,
    ice: Vec<u8>,
    /// 1 where a block of B^3 voxels holds cloud.
    block: Vec<u8>,
}

impl Grid {
    fn z1(&self) -> f64 {
        self.z0 + self.n[2] as f64 * self.dz
    }
    /// Walks from p along d until the optical depth `target` is used up. Returns (point, true)
    /// at a collision, or (end point, false) at the top, the bottom or the ground.
    fn walk(&self, mut p: DVec3, d: DVec3, target: f64, ground: f64, ice: &mut bool, tau: &mut f64) -> (DVec3, bool) {
        let (nx, ny) = (self.n[0] as f64 * self.dx, self.n[1] as f64 * self.dx);
        if p.z < self.z0 {
            if d.z <= 0.0 {
                return (p + d * ((ground - p.z) / d.z.min(-1e-9)).max(0.0), false);
            }
            p += d * ((self.z0 - p.z) / d.z + 1e-6);
        }
        if p.z > self.z1() {
            if d.z >= 0.0 {
                return (p, false);
            }
            p += d * ((self.z1() - p.z) / d.z + 1e-6);
        }
        let step = 0.5 * self.dx.min(self.dz);
        loop {
            if p.z < self.z0 {
                return (p + d * ((ground - p.z) / d.z.min(-1e-9)).max(0.0), false);
            }
            if p.z >= self.z1() {
                return (p, false);
            }
            let (x, y) = (p.x.rem_euclid(nx) / self.dx, p.y.rem_euclid(ny) / self.dx);
            let z = (p.z - self.z0) / self.dz;
            let (i, j, k) = ((x as usize).min(self.n[0] - 1), (y as usize).min(self.n[1] - 1), (z as usize).min(self.n[2] - 1));
            let bn = [self.n[0] / B, self.n[1] / B];
            if self.block[(k / B * bn[1] + j / B) * bn[0] + i / B] == 0 {
                // to the exit of the empty block
                let exit = |q: f64, v: f64, h: f64| {
                    let f = q / B as f64;
                    if v > 0.0 { (f.floor() + 1.0 - f) * B as f64 * h / v } else if v < 0.0 { (f.floor() - f) * B as f64 * h / v } else { 1e9 }
                };
                p += d * (exit(x, d.x, self.dx).min(exit(y, d.y, self.dx)).min(exit(z, d.z, self.dz)) + 0.01);
                continue;
            }
            let o = (k * self.n[1] + j) * self.n[0] + i;
            let s = self.s[o] as f64;
            if *tau + s * step >= target {
                p += d * ((target - *tau) / s);
                *ice = self.ice[o] != 0;
                *tau = target;
                return (p, true);
            }
            *tau += s * step;
            p += d * step;
        }
    }
    fn trans(&self, p: DVec3, d: DVec3) -> f64 {
        let (mut ice, mut tau) = (false, 0.0);
        if self.walk(p, d, 14.0, -1e9, &mut ice, &mut tau).1 { 0.0 } else { (-tau).exp() }
    }
}

fn hg(c: f64, g: f64) -> f64 {
    (1.0 - g * g) / (4.0 * std::f64::consts::PI * (1.0 + g * g - 2.0 * g * c).powf(1.5))
}

fn turn(d: DVec3, c: f64, phi: f64) -> DVec3 {
    let a = if d.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
    let u = d.cross(a).normalize();
    let v = d.cross(u);
    let s = (1.0 - c * c).max(0.0).sqrt();
    (d * c + u * (s * phi.cos()) + v * (s * phi.sin())).normalize()
}

struct Light {
    sun: DVec3,
    e_sun: f64,
    l_clear: f64,
    albedo: f64,
    ground: f64,
}

/// Radiance arriving at p from direction d: [through or beside the cloud, scattered by it].
fn trace(g: &Grid, l: &Light, mut p: DVec3, mut d: DVec3, r: &mut Rng) -> f64 {
    let (mut w, mut out) = (1.0, 0.0);
    for _ in 0..20_000 {
        let (mut ice, mut tau) = (false, 0.0);
        let (q, hit) = g.walk(p, d, -(1.0 - r.f()).ln(), l.ground, &mut ice, &mut tau);
        if hit {
            let a = if ice { 0.75 } else { 0.86 };
            out += w * l.e_sun * hg(d.dot(l.sun), a) * g.trans(q, l.sun);
            let x = (1.0 - a * a) / (1.0 - a + 2.0 * a * r.f());
            d = turn(d, ((1.0 + a * a - x * x) / (2.0 * a)).clamp(-1.0, 1.0), std::f64::consts::TAU * r.f());
            p = q;
        } else if d.z > 0.0 {
            return out + w * l.l_clear;
        } else {
            let q = DVec3::new(q.x, q.y, l.ground + 0.01);
            w *= l.albedo;
            out += w * l.e_sun * l.sun.z.max(0.0) / std::f64::consts::PI * g.trans(q, l.sun);
            d = turn(DVec3::Z, r.f().sqrt(), std::f64::consts::TAU * r.f());
            p = q;
            if w < 1e-4 {
                return out;
            }
        }
    }
    out
}

// ---- the engine's cloud light (march.slang cl_light, near path with `thick_light`) on the same grid

fn jd_phase(c: f64, d_um: f64) -> f64 {
    let g_hg = (-0.0990567 / (d_um - 1.67154)).exp();
    let g_d = (-2.20679 / (d_um + 3.91029) - 0.428934).exp();
    let alpha = (3.62489 - 8.29288 / (d_um + 5.52825)).exp();
    let w_d = (-0.599085 / (d_um - 0.641583) - 0.665888).exp();
    let dr = hg(c, g_d) * (1.0 + alpha * c * c) / (1.0 + alpha * (1.0 + 2.0 * g_d * g_d) / 3.0);
    hg(c, g_hg) * (1.0 - w_d) + dr * w_d
}

fn sstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Radiance the engine's formula gives along d. `v`: bits of the variant under test.
fn model(g: &Grid, l: &Light, layers: &[(f64, f64, f64, f64)], p0: DVec3, d: DVec3, v: u32, j: f64) -> f64 {
    let step = 0.5 * g.dx.min(g.dz);
    let (nx, ny) = (g.n[0] as f64 * g.dx, g.n[1] as f64 * g.dx);
    let at = |p: DVec3| -> f64 {
        if p.z < g.z0 || p.z >= g.z1() { return 0.0; }
        let (i, j, k) = ((p.x.rem_euclid(nx) / g.dx) as usize, (p.y.rem_euclid(ny) / g.dx) as usize, ((p.z - g.z0) / g.dz) as usize);
        g.s[(k.min(g.n[2] - 1) * g.n[1] + j.min(g.n[1] - 1)) * g.n[0] + i.min(g.n[0] - 1)] as f64
    };
    let e_up = l.l_clear * std::f64::consts::PI;
    let mu = l.sun.z;
    let e_dn = l.albedo * (l.e_sun * mu.max(0.0) + e_up);
    let c = d.dot(l.sun);
    let (pl, pi) = (jd_phase(c, 17.0), hg(c, 0.75));
    let (mut t, mut out) = (1.0, 0.0);
    let mut x = (g.z0 - p0.z) / d.z + j * step;
    while p0.z + d.z * x < g.z1() && t > 0.01 && x < 80_000.0 {
        let p = p0 + d * x;
        let sig = at(p);
        x += step;
        if sig <= 0.0 { continue; }
        let Some(&(b, top, icef, tc)) = layers.iter().find(|q| p.z > q.0 && p.z < q.1) else { continue };
        let hn = (p.z - b) / (top - b);
        let taps = if v & 64 != 0 { 7 } else { 4 };
        let (mut tau, mut dist, mut ds) = (0.0, 0.0, 30.0);
        let mut last = sig;
        for k in 0..taps {
            let mut e = at(p + l.sun * (dist + 0.5 * ds));
            if k == 0 { e += (sig - e) * 0.25 * sstep(0.82, 0.995, c); }
            last = e;
            tau += e * ds;
            dist += ds;
            ds *= 2.0;
        }
        if v & 4 != 0 { tau += 0.5 * sig.min(tau / dist) * ((top - p.z) / mu.max(0.1) - dist).max(0.0); }
        if v & 128 != 0 { tau += last * ((top - p.z) / mu.max(0.1) - dist).max(0.0) * 0.5; }
        let mut dprob = 0.05 + (sig / 0.08).min(1.0).powf(0.5 + 1.5 * ((hn - 0.3) / 0.55).clamp(0.0, 1.0));
        dprob = dprob.max((1.0 - (-210.0 * sig).exp()) * sstep(0.12, 0.45, icef) * sstep(0.35, 0.7, hn));
        let mut vprob = (0.5 + 0.5 * ((hn - 0.07) / 0.07).clamp(0.0, 1.0)).powf(0.8);
        if v & 1 != 0 { dprob = 1.0; }
        if v & 2 != 0 { vprob = 1.0; }
        if v & 16 != 0 { dprob = 1.0 - (-500.0 * sig).exp(); }
        if v & 1024 != 0 { dprob = 1.0 - (-0.5 * sig * (top - b)).exp(); }
        if v & 2048 != 0 { dprob = 1.0 - (-0.25 * sig * (top - b)).exp(); }
        if v & 4096 != 0 { dprob = 1.0 - (-250.0 * sig).exp(); }
        let mut projected = mu.max(0.0) + (1.0 - mu.max(0.0)) * sstep(0.25, 0.8, hn);
        if v & 512 != 0 { projected = 1.0; }
        let mut ms = 0.25 * projected / (1.0 + 0.1125 * tau) * dprob.min(1.0) * vprob;
        if v & 256 != 0 {
            // two-stream slab: F (1 - R) (2/3 + s) 3 / 4 pi, s = scaled depth above the base
            let m = mu.max(0.02);
            let e = (-tc / m).exp();
            let r = ((0.15 * tc + (2.0 / 3.0 - m) * (1.0 - e)) / (4.0 / 3.0 + 0.15 * tc)).clamp(0.0, 1.0);
            ms = 3.0 / (4.0 * std::f64::consts::PI) * mu * (1.0 - r) * (2.0 / 3.0 + 0.15 * tc * hn) ;
        }
        let ss = (pl + (pi - pl) * icef) * (-tau).exp();
        let mut amb = (e_dn + 0.5 * e_up) * (1.0 - hn) + e_up * hn;
        amb = (amb + 0.5 * e_up * (-tau).exp() * (1.0 - hn)) / (4.0 * std::f64::consts::PI);
        if v & 8 != 0 { amb = ((1.5 * e_dn + 0.5 * e_up) * (1.0 - hn) + (0.5 * e_dn + 1.5 * e_up) * hn) / (2.0 * std::f64::consts::PI); }
        if v & 8192 != 0 {
            // clouds lane, 94df50ff: flanks with little cloud toward the sun take full sun, a low sun slants
            let sunlit = (-0.25 * tau).exp() * (1.0 - icef);
            let deep = (1.0 - icef) * (1.0 - (-0.05 * tau).exp());
            let base_dim = if v & 16384 != 0 { 1.0 } else { 1.0 - 0.5 * deep * (1.0 - sstep(0.1, 0.8, hn)) };
            let up = mu.clamp(0.0, 1.0);
            let mut projected = up + (1.0 - up) * sstep(0.25, 0.8, hn).max(sunlit);
            let low_sun = (1.0 - sstep(0.22, 0.4, mu)) * (1.0 - icef);
            projected *= 1.0 + low_sun * (0.68 * (2.0 / (1.0 + tau)).min(1.0).sqrt() - 1.0);
            let scatter = (dprob.min(1.0) * vprob).max(0.55 * sunlit);
            let gain = if v & 32768 != 0 { 0.17 } else if v & 65536 != 0 { 0.2 } else { 0.25 };
            ms = gain * projected / (1.0 + 0.1125 * tau) * scatter * base_dim;
            if v & 8 == 0 {
                amb = base_dim * ((e_dn + (0.5 - 0.35 * deep) * e_up) * (1.0 - hn) + e_up * hn) / (4.0 * std::f64::consts::PI)
                    + 0.5 * e_up * (-tau).exp() * (1.0 - hn) / (4.0 * std::f64::consts::PI);
            }
        }
        let tr = (-sig * step).exp();
        out += t * (1.0 - tr) * (l.e_sun * (ss + ms) + amb);
        t *= tr;
    }
    out + t * l.l_clear
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let val = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let num = |n: &str, d: f64| val(n).map_or(d, |v| v.parse().unwrap());
    let vec = |n: &str| {
        let v: Vec<f64> = val(n).unwrap_or_else(|| panic!("{n} X,Y,Z")).split(',').map(|x| x.parse().unwrap()).collect();
        DVec3::new(v[0], v[1], v[2])
    };
    let (cam, sun_ecef, dt) = (vec("--cam"), vec("--sun").normalize(), num("--dt", 0.0));
    let data = PathBuf::from(std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into()));
    let threads = num("--threads", 8.0) as usize;
    let mut snap = Snapshot::read_file(&data.join(format!("derived/clouds/snapshots/{}.stwc", val("--snapshot").unwrap_or_else(|| "era5-2012-06-25T21-blcu".into())))).expect("snapshot");
    let noise = CloudNoise::new(&stw_clouds::layer_seed(stw_clouds::NP_WORLD_SEED));
    stw_clouds::calibrate::calibrate_cached(&mut snap, &noise, &data.join("derived/clouds/calibration"), 4, threads).expect("calibration");
    let params = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let ridge = stw_clouds::orography::Orography::load();
    let (lat, lon, h_cam) = WGS84.ecef_to_geodetic(cam);
    let (e, n) = east_north(lat, lon);
    let up = WGS84.geodetic_to_ecef(lat, lon, 1.0) - WGS84.geodetic_to_ecef(lat, lon, 0.0);
    let sun = DVec3::new(sun_ecef.dot(e), sun_ecef.dot(n), sun_ecef.dot(up));

    let col = cloud_column(cam, &snap);
    let (mut z0, mut z1) = (1e9f64, 0.0f64);
    for l in &col.layers {
        eprintln!("layer cover {:.3} base {:.0} top {:.0} m, water {:.0} g/m2, ice {:.2}", l.cover, l.base_m, l.top_m, l.water_path_g_m2, l.ice_fraction);
        if l.cover > 0.0 && l.top_m > l.base_m {
            (z0, z1) = (z0.min(l.base_m - 100.0), z1.max(l.top_m + 100.0));
        }
    }
    let (dx, dz) = (num("--dx", 80.0), num("--dz", 60.0));
    let nx = (num("--box-km", 40.0) * 1e3 / dx) as usize / B * B;
    let nz = (((z1 - z0) / dz) as usize / B + 1) * B;
    let half = nx as f64 * dx * 0.5;
    let t0 = std::time::Instant::now();
    let mut s = vec![0f32; nx * nx * nz];
    let mut ice = vec![0u8; nx * nx * nz];
    // rows of (z, y), interleaved over the threads
    type Row<'a> = (usize, (&'a mut [f32], &'a mut [u8]));
    let rows: Vec<Row> = s.chunks_mut(nx).zip(ice.chunks_mut(nx)).enumerate().collect();
    let mut lanes: Vec<Vec<_>> = (0..threads).map(|_| Vec::new()).collect();
    for r in rows {
        lanes[r.0 % threads].push(r);
    }
    std::thread::scope(|sc| {
        for lane in lanes {
            let (snap, noise, params, ridge) = (&snap, &noise, &params, &ridge);
            sc.spawn(move || {
                for (o, (row, irow)) in lane {
                    let (y, h) = (((o % nx) as f64 + 0.5) * dx - half, z0 + ((o / nx) as f64 + 0.5) * dz);
                    for i in 0..nx {
                        let x = (i as f64 + 0.5) * dx - half;
                        let q = cam + e * x + n * y;
                        let (la, lo, _) = WGS84.ecef_to_geodetic(q);
                        let q = WGS84.geodetic_to_ecef(la, lo, h);
                        let mut c = snap.column(la.to_degrees(), lo.to_degrees());
                        c.ridge_km = ridge.as_ref().map_or(0.0, |r| r.at(q));
                        let v = density_at(q, la, lo, h, &c, dt, dx, params, noise);
                        row[i] = v.sigma_t_per_m;
                        irow[i] = u8::from(v.ice_fraction > 0.5);
                    }
                }
            });
        }
    });
    // --slab TAU: a uniform liquid slab instead, to check the tracer against DISORT
    // (bench/refs/public/clouds/slab_disort_rgb.csv, T_dif).
    if let Some(tau) = val("--slab") {
        s.fill((tau.parse::<f64>().unwrap() / (nz as f64 * dz)) as f32);
        ice.fill(0);
    }
    let bn = [nx / B, nx / B, nz / B];
    let mut block = vec![0u8; bn[0] * bn[1] * bn[2]];
    for (o, v) in s.iter().enumerate() {
        if *v > 0.0 {
            let (i, j, k) = (o % nx, o / nx % nx, o / nx / nx);
            block[(k / B * bn[1] + j / B) * bn[0] + i / B] = 1;
        }
    }
    let cover = (0..nx * nx).filter(|c| (0..nz).map(|k| s[k * nx * nx + c] as f64 * dz).sum::<f64>() > 1.0).count() as f64 / (nx * nx) as f64;
    let g = Grid { n: [nx, nx, nz], dx, dz, z0, s, ice, block };
    eprintln!("grid {nx} x {nx} x {nz} in {:.1} s, columns with tau over 1: {cover:.3}", t0.elapsed().as_secs_f64());

    let l = Light { sun, e_sun: num("--e-sun", 156.0), l_clear: num("--e-clear", 15.5) / std::f64::consts::PI, albedo: num("--albedo", 0.15), ground: h_cam - 1.7 };
    let start = |x: f64, y: f64| DVec3::new(half + x, half + y, h_cam);
    let paths = num("--paths", 400.0) as usize;
    let eye = start(0.0, 0.0);
    let dir = |ring: f64, az: f64| {
        let (ct, phi) = ((1.0 - ring / RINGS as f64).sqrt(), az / AZ as f64 * std::f64::consts::TAU);
        let st = (1.0 - ct * ct).sqrt();
        DVec3::new(st * phi.sin(), st * phi.cos(), ct)
    };
    // --view AZ,PITCH,FOV_V,W,H (deg, pixels): the radiance of a camera image instead of the dome,
    // [mean, standard error, beam through the cloud] per pixel, rows from the top.
    if let Some(v) = val("--view") {
        let v: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let (az, pitch, t, w, h) = (v[0].to_radians(), v[1].to_radians(), (0.5 * v[2].to_radians()).tan(), v[3] as usize, v[4] as usize);
        let fwd = DVec3::new(az.sin() * pitch.cos(), az.cos() * pitch.cos(), pitch.sin());
        let right = fwd.cross(DVec3::Z).normalize();
        let vup = right.cross(fwd);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut px = vec![[0.0f64; 3]; w * h];
        std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|_| {
                    sc.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= w * h {
                                return out;
                            }
                            let mut r = Rng(i as u64 * 7919 + 17);
                            let (mut m, mut m2, mut open) = (0.0, 0.0, 0.0);
                            for _ in 0..paths {
                                let x = (((i % w) as f64 + r.f()) / w as f64 * 2.0 - 1.0) * t * w as f64 / h as f64;
                                let y = (1.0 - ((i / w) as f64 + r.f()) / h as f64 * 2.0) * t;
                                let d = (fwd + right * x + vup * y).normalize();
                                let q = trace(&g, &l, eye, d, &mut r);
                                open += g.trans(eye, d);
                                m += q;
                                m2 += q * q;
                            }
                            let k = paths as f64;
                            out.push((i, [m / k, ((m2 / k - (m / k).powi(2)).max(0.0) / k).sqrt(), open / k]));
                        }
                    })
                })
                .collect();
            for h in hs {
                for (i, v) in h.join().unwrap() {
                    px[i] = v;
                }
            }
        });
        let layers: Vec<(f64, f64, f64, f64)> = col.layers.iter().filter(|q| q.cover > 0.0 && q.top_m > q.base_m).map(|q| (q.base_m, q.top_m, q.ice_fraction, stw_clouds::density::layer_tau(q, col.land, &params))).collect();
        let models: Vec<Vec<f64>> = val("--models").unwrap_or_default().split(',').filter(|x| !x.is_empty()).map(|x| x.parse::<u32>().unwrap()).map(|bits| {
            (0..w * h).map(|i| {
                let mut r = Rng(i as u64);
                (0..12).map(|_| {
                    let x = (((i % w) as f64 + r.f()) / w as f64 * 2.0 - 1.0) * t * w as f64 / h as f64;
                    let y = (1.0 - ((i / w) as f64 + r.f()) / h as f64 * 2.0) * t;
                    let d = (fwd + right * x + vup * y).normalize();
                    if d.z < 0.02 { 0.0 } else { model(&g, &l, &layers, eye, d, bits, r.f()) }
                }).sum::<f64>() / 12.0
            }).collect()
        }).collect();
        let j = serde_json::json!({"w": w, "h": h, "e_sun": l.e_sun, "sun_enu": sun.to_array(), "px": px, "models": models});
        std::fs::write(val("--out").expect("--out FILE"), j.to_string()).unwrap();
        return;
    }
    let bins: Vec<[f64; 4]> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let (g, l) = (&g, &l);
                sc.spawn(move || {
                    (t..RINGS * AZ).step_by(threads).map(|b| {
                        let mut r = Rng(b as u64 * 7919 + 17);
                        let (mut m, mut m2, mut open) = (0.0, 0.0, 0.0);
                        for _ in 0..paths {
                            let d = dir((b / AZ) as f64 + r.f(), (b % AZ) as f64 + r.f());
                            let v = trace(g, l, eye, d, &mut r);
                            open += g.trans(eye, d);
                            m += v;
                            m2 += v * v;
                        }
                        let k = paths as f64;
                        (b, [m / k, ((m2 / k - (m / k).powi(2)).max(0.0) / k).sqrt(), open / k, 0.0])
                    }).collect::<Vec<_>>()
                })
            })
            .collect();
        let mut out = vec![[0.0; 4]; RINGS * AZ];
        for h in hs {
            for (b, v) in h.join().unwrap() {
                out[b] = v;
            }
        }
        out
    });
    let e_sky = std::f64::consts::PI * bins.iter().map(|b| b[0]).sum::<f64>() / bins.len() as f64;
    let err = std::f64::consts::PI * bins.iter().map(|b| b[1] * b[1]).sum::<f64>().sqrt() / bins.len() as f64;
    eprintln!("camera: sky on a level card {e_sky:.2} +- {err:.2}, beam through the clouds {:.3}, sky open {:.3}, {:.0} s", g.trans(eye, sun), bins.iter().map(|b| b[2]).sum::<f64>() / bins.len() as f64, t0.elapsed().as_secs_f64());

    let layers: Vec<(f64, f64, f64, f64)> = col.layers.iter().filter(|q| q.cover > 0.0 && q.top_m > q.base_m).map(|q| (q.base_m, q.top_m, q.ice_fraction, stw_clouds::density::layer_tau(q, col.land, &params))).collect();
    eprintln!("layers (base, top, ice, tau) {layers:?}");
    let op: Vec<usize> = (0..bins.len()).filter(|&b| bins[b][2] < 0.1).collect();
    let pct = |f: &dyn Fn(usize) -> f64| { let mut v: Vec<f64> = op.iter().map(|&b| f(b)).collect(); v.sort_by(f64::total_cmp); [0.1, 0.5, 0.9].map(|q| v.get((q * v.len() as f64) as usize).copied().unwrap_or(0.0)) };
    eprintln!("truth        e {e_sky:6.2} opaque p10 p50 p90 {:.1?}", pct(&|b| bins[b][0]));
    for v in val("--models").unwrap_or_default().split(',').filter(|x| !x.is_empty()).map(|x| x.parse::<u32>().unwrap()) {
        let m: Vec<f64> = (0..RINGS * AZ).map(|b| {
            let mut r = Rng(b as u64);
            (0..12).map(|_| { let d = dir((b / AZ) as f64 + r.f(), (b % AZ) as f64 + r.f()); model(&g, &l, &layers, eye, d, v, r.f()) }).sum::<f64>() / 12.0
        }).collect();
        let e = std::f64::consts::PI * m.iter().sum::<f64>() / m.len() as f64;
        // spread of log(model / truth) over the opaque bins: how well the pattern matches
        let lr: Vec<f64> = op.iter().map(|&b| (m[b] / bins[b][0]).ln()).collect();
        let (n, mean) = (lr.len().max(1) as f64, lr.iter().sum::<f64>() / lr.len().max(1) as f64);
        let sd = (lr.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
        let band = |lo: f64, hi: f64| { let q: Vec<usize> = (0..bins.len()).filter(|&b| bins[b][2] >= lo && bins[b][2] < hi).collect(); q.iter().map(|&b| m[b]).sum::<f64>() / q.iter().map(|&b| bins[b][0]).sum::<f64>().max(1e-9) };
        eprintln!("model {v:5}  e {e:6.2} ({:.2}) by view transmittance 0-.1 {:.2} .1-.5 {:.2} .5-.9 {:.2} opaque p10 p50 p90 {:.1?} mean ratio {:.2} log sd {sd:.2}", e / e_sky, band(0.0, 0.1), band(0.1, 0.5), band(0.5, 0.9), pct(&|b| m[b]), mean.exp());
    }

    let points = num("--points", 0.0) as usize;
    let pts: Vec<[f64; 4]> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let (g, l) = (&g, &l);
                sc.spawn(move || {
                    (t..points).step_by(threads).map(|i| {
                        let mut r = Rng(i as u64 * 104_729 + 5);
                        let (x, y) = ((r.f() - 0.5) * 2.0 * half, (r.f() - 0.5) * 2.0 * half);
                        let p = start(x, y);
                        let k = paths * 4;
                        let m: f64 = (0..k).map(|_| { let d = dir(r.f() * RINGS as f64, r.f() * AZ as f64); trace(g, l, p, d, &mut r) }).sum();
                        [x, y, g.trans(p, l.sun), std::f64::consts::PI * m / k as f64]
                    }).collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let j = serde_json::json!({"e_sky": e_sky, "err": err, "beam": g.trans(eye, sun), "rings": RINGS, "az": AZ, "bins": bins, "points": pts, "sun_enu": sun.to_array(), "e_sun": l.e_sun, "albedo": l.albedo, "cover": cover});
    std::fs::write(val("--out").expect("--out FILE"), j.to_string()).unwrap();
}
