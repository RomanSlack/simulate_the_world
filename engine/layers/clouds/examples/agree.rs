//! Do the forms of one cloud agree (agree-clouds)? CPU twin of the march (march.slang `march_seg`,
//! `cl_light`) and of the shadow map (shadow.slang `layer_tau`) on the crate's own density, for one
//! column that is the same everywhere, so that every difference comes from the form and not the weather.
//! Tables: docs/research/agree-clouds-2026-12-25.md.
//!
//!   agree forms|fit|shadow|slab|dist|step|sky [--threads N] [--n RAYS]
//!
//! forms: optical depth and opaque share by footprint. shadow: the map against the beam through the
//! near form. slab: reflected plus transmitted sunlight of a uniform slab, against DISORT. dist: one
//! cloud field seen from 2, 20 and 200 km. step: the same with 1/8 of the step. sky: owner pose, the
//! sky light under the clouds, to compare the twin with the engine.
use glam::DVec3;
use stw_clouds::density::{CloudParams, cloud_column, density_at, east_north, far_tau, profile};
use stw_clouds::snapshot::{CloudColumn, LayerColumn, Snapshot};
use stw_clouds::{CloudNoise, NP_WORLD_SEED, layer_seed};
use stw_planet_shape::WGS84;

const PI: f64 = std::f64::consts::PI;

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn hash(i: u64) -> f64 {
    let mut z = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}
fn par<T: Send>(n: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let f = &f;
    let mut v: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|t| s.spawn(move || (t..n).step_by(threads).map(|i| (i, f(i))).collect::<Vec<_>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

struct Field<'a> {
    noise: &'a CloudNoise,
    p: CloudParams,
    col: CloudColumn,
    snap: Option<&'a Snapshot>,
    /// Uniform slab of this extinction in layer 0 instead of the noise.
    slab: Option<f64>,
}

/// Layer as the shader sees it: base, top, extinction at full cover, optical depth.
#[derive(Clone, Copy, Default)]
struct Lay {
    z0: f64,
    z1: f64,
    sl: f64,
    tau: f64,
    cover: f64,
}

struct Col {
    c: CloudColumn,
    l: [Lay; 3],
}

impl Field<'_> {
    fn column(&self, q: DVec3) -> Col {
        let c = self.snap.map_or(self.col, |s| cloud_column(q, s));
        let l = std::array::from_fn(|i| {
            let a = &c.layers[i];
            if a.cover <= 0.0 || a.top_m <= a.base_m {
                return Lay::default();
            }
            let tau = far_tau(i, a, c.land, &self.p);
            let sl = self.slab.unwrap_or(tau / ((a.top_m - a.base_m) * 0.7));
            Lay { z0: a.base_m, z1: a.top_m, sl, tau, cover: a.cover }
        });
        Col { c, l }
    }
    /// (extinction, ice fraction, height in the dominant layer, height)
    fn sample(&self, q: DVec3, c: &Col, fp: f64) -> (f64, f64, f64, f64) {
        let (lat, lon, h) = WGS84.ecef_to_geodetic(q);
        let (mut best, mut hn) = (0.0, 0.0);
        for l in &c.l {
            if l.sl > 0.0 && h > l.z0 && h < l.z1 {
                let x = (h - l.z0) / (l.z1 - l.z0);
                if l.sl * profile(x) > best {
                    (best, hn) = (l.sl * profile(x), x);
                }
            }
        }
        if best <= 0.0 {
            return (0.0, 0.0, 0.0, h);
        }
        if let Some(s) = self.slab {
            return (s, 0.0, hn, h);
        }
        let s = density_at(q, lat, lon, h, &c.c, 0.0, fp, &self.p, self.noise);
        (f64::from(s.sigma_t_per_m), f64::from(s.ice_fraction), hn, h)
    }
}

/// CloudSettings plus the per-frame numbers the march reads.
#[derive(Clone, Copy)]
struct Cfg {
    steps: f64,
    sun_n: u32,
    thick: bool,
    slab_near: bool,
    pa: f64,
    ica: f64,
    /// Forces this many steps (converged reference).
    fine: Option<f64>,
}
const VALLEY: Cfg = Cfg { steps: 128.0, sun_n: 4, thick: true, slab_near: true, pa: 1.727e-3, ica: 1000.0, fine: None };
const DIVE: Cfg = Cfg { steps: 24.0, sun_n: 2, thick: false, slab_near: true, pa: 1.727e-3, ica: 1000.0, fine: None };

struct Sun {
    dir: DVec3,
    /// Sky light on a level card per unit of sun, and ground albedo.
    sky: f64,
    albedo: f64,
}

fn hg(c: f64, g: f64) -> f64 {
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * c).max(1e-6).powf(1.5))
}
fn jd(c: f64, d: f64, gs: f64) -> f64 {
    let g_hg = (-0.0990567 / (d - 1.67154)).exp() * gs;
    let g_d = (-2.20679 / (d + 3.91029) - 0.428934).exp() * gs;
    let a = (3.62489 - 8.29288 / (d + 5.52825)).exp();
    let w = (-0.599085 / (d - 0.641583) - 0.665888).exp();
    let dr = hg(c, g_d) * (1.0 + a * c * c) / (1.0 + a * (1.0 + 2.0 * g_d * g_d) / 3.0);
    lerp(hg(c, g_hg), dr, w)
}
fn slab_r(tc: f64, m: f64, e: f64) -> f64 {
    ((0.15 * tc + (2.0 / 3.0 - m) * (1.0 - e)) / (4.0 / 3.0 + 0.15 * tc)).clamp(0.0, 1.0)
}
fn slab_source(tc: f64, mu0: f64, face: f64) -> f64 {
    let m = mu0.max(0.02);
    let e = (-tc / m).exp();
    let r = slab_r(tc, m, e);
    lerp((1.0 - r - e).max(0.0), r, face) * mu0.max(0.0) / PI / (1.0 - (-tc).exp()).max(0.1)
}
fn local_path(k: &Cfg, tc: f64, sig: f64, full: f64, face: f64) -> f64 {
    if !k.thick || full <= 0.0 { tc } else { tc * lerp(1.0, (sig / full).clamp(0.0, 1.0).sqrt(), smooth(0.5, 0.8, face)) }
}

/// Radiance per unit sun irradiance (march.slang `cl_light`), without the storm and rain branches.
#[allow(clippy::too_many_arguments)]
fn light(f: &Field, k: &Cfg, s: &Sun, q: DVec3, c: &Col, cos: f64, fp: f64, icef: f64, hn: f64, h: f64, sig: f64, tsc: f64, slab_w: f64, slab_tc: f64, face: f64) -> f64 {
    let up = q.normalize();
    let mu0 = up.dot(s.dir);
    let fwd = smooth(0.82, 0.995, cos);
    let (mut tau, mut dist, mut ds) = (0.0f64, 0.0f64, fp.max(30.0));
    let ice = if h > c.l[1].z1 && h > c.l[2].z0 && k.sun_n > 0 { 1.0 - smooth(30.0, 60.0, ds) } else { 0.0 };
    let mut j = 0;
    if ice >= 1.0 {
        tau = sig * ds;
        dist = ds;
        ds *= 2.0;
        j = 1;
    }
    while j < k.sun_n && (j < 2 || ds < 4000.0) {
        let mut x = f.sample(q + s.dir * (dist + 0.5 * ds), c, fp.max(ds)).0;
        if j == 0 {
            x = lerp(x, sig, lerp(0.25 * fwd, 1.0, ice));
        }
        if j >= 2 {
            x *= 1.0 - smooth(2000.0, 4000.0, ds);
        }
        tau += x * ds;
        dist += ds;
        ds *= 2.0;
        j += 1;
    }
    tau *= tsc;
    let d = 2.0 * lerp(11.8, 8.5, c.c.land);
    let ph = |g: f64| lerp(jd(cos, d, g), hg(cos, 0.75 * g), icef);
    let mut ms = (0..3).map(|n| 0.5f64.powi(n) * ph(0.5f64.powi(n)) * (-0.5f64.powi(n) * tau).exp()).sum::<f64>();
    let single = ph(1.0) * (-tau).exp();
    if k.thick {
        let hgt = hn.clamp(0.0, 1.0);
        let mut dprob = 0.05 + (sig / 0.08).clamp(0.0, 1.0).powf(lerp(0.5, 2.0, ((hgt - 0.3) / 0.55).clamp(0.0, 1.0)));
        let parcel = (1.0 - (-210.0 * sig).exp()) * smooth(0.12, 0.45, icef);
        dprob = dprob.max(parcel * smooth(0.35, 0.7, hgt));
        let vprob = lerp(0.5, 1.0, ((hgt - 0.07) / 0.07).clamp(0.0, 1.0)).powf(0.8);
        let projected = lerp(mu0.clamp(0.0, 1.0), 1.0, smooth(0.25, 0.8, hgt));
        ms = single + 0.25 * projected / (1.0 + 0.1125 * tau) * dprob.min(1.0) * vprob;
    }
    if slab_w > 0.0 {
        let resolved = smooth(0.5, 0.8, face) * (1.0 - smooth(64.0, 500.0, fp));
        let mut diffuse = slab_source(slab_tc, mu0, face);
        diffuse = lerp(diffuse, 0.25f64.min(diffuse * 1.22) / (1.0 + 0.1125 * tau), resolved);
        ms = lerp(ms, single + diffuse, slab_w);
    }
    if face > 0.5 && mu0 > 0.0 && c.l[1].tau > 0.0 && h >= c.l[1].z1 && h > c.l[2].z0 && h < c.l[2].z1 {
        let m = mu0.max(0.02);
        let path = lerp(c.l[2].tau, slab_tc, slab_w);
        let trans = 1.0 - slab_r(path, m, (-path / m).exp());
        let direct = (-path).exp();
        let ret = ((trans * trans - direct) / (1.0 - direct).max(0.1)).clamp(0.0, 1.0);
        let t1 = c.l[1].tau;
        ms += smooth(0.5, 0.85, face) * c.l[1].cover * slab_r(t1, m, (-t1 / m).exp()) * ret * (mu0 / PI - ms).max(0.0);
    }
    let e_up = s.sky;
    let e_dn = s.albedo * (mu0.max(0.0) + e_up);
    let amb = lerp(e_dn + 0.5 * e_up, e_up, hn.clamp(0.0, 1.0)) / (4.0 * PI) + e_up * 0.5 * (-tau).exp() * (1.0 - hn.clamp(0.0, 1.0)) / (4.0 * PI);
    ms + amb
}

/// (radiance, transmittance) of the ray cam + t dir, t in [ta, tb] (march.slang `march_seg`).
#[allow(clippy::too_many_arguments)]
fn march(f: &Field, k: &Cfg, s: &Sun, cam: DVec3, dir: DVec3, ta: f64, tb: f64, j: f64) -> (f64, f64) {
    let (mut l, mut tr) = (0.0f64, 1.0f64);
    if tb <= ta {
        return (l, tr);
    }
    let cos = dir.dot(s.dir);
    let stop = lerp(0.01, 1e-6, smooth(0.9994, 0.99985, cos));
    let len = tb - ta;
    let base = ta.max(50.0);
    let steps = k.fine.unwrap_or((len / (ta.max(1.0) * k.pa).max(1.0)).clamp(4.0, k.steps));
    let (kk, ek) = ((1.0 + len / base).ln(), len / base);
    let tmap = |x: f64| if kk < 1e-3 { ta + len * x } else { ta + len * ((kk * x).exp() - 1.0) / ek };
    let mut c = f.column(cam + dir * ta);
    let mut c_at = ta;
    let (mut prev, mut t_prev) = (0.0, ta);
    // open run of coarse cloudy samples: radiance, transmittance, cloudy fraction, start
    let mut run: Option<(f64, f64, f64, f64)> = None;
    let close = |run: &mut Option<(f64, f64, f64, f64)>, l: &mut f64, tr: &mut f64| {
        if let Some((rl, rt, rp, _)) = run.take() {
            *l += rl * *tr * rp;
            *tr *= 1.0 - rp * (1.0 - rt);
        }
    };
    for i in 0..steps.ceil() as usize {
        let (t0, t1) = (tmap(i as f64 / steps), tmap(((i + 1) as f64 / steps).min(1.0)));
        if t1 <= t0 {
            continue;
        }
        let (t, dt) = (lerp(t0, t1, j), t1 - t0);
        if (t - c_at).abs() > 2000f64.max(dt) {
            c = f.column(cam + dir * t);
            c_at = t;
        }
        let fp = t * k.pa;
        let w0 = if k.ica > 0.0 { smooth(250.0, k.ica, fp) } else { 0.0 };
        let (sig, icef, hn, h) = f.sample(cam + dir * t, &c, fp);
        let mut lit = |t: f64, (sig, icef, hn, h): (f64, f64, f64, f64), len: f64, l: &mut f64, tr: &mut f64| {
            let q = cam + dir * t;
            let face = 0.5 - 0.5 * dir.dot(q.normalize());
            let mut ws = if k.slab_near && !k.thick { 1.0 } else { w0 };
            if k.thick {
                ws = w0.max(smooth(0.5, 0.9, face) * smooth(0.0, 4.0, (fp.max(16.0) / 16.0).log2()));
            }
            let (mut sf, mut tc) = (0.0f64, 0.0f64);
            for y in &c.l {
                if y.sl > 0.0 && h > y.z0 && h < y.z1 {
                    sf += y.sl;
                    tc += y.tau;
                }
            }
            if w0 <= 0.0 {
                let li = light(f, k, s, q, &c, cos, fp, icef, hn, h, sig, 1.0, ws, local_path(k, tc, sig, sf, face), face);
                let a = (-sig * len).exp();
                *l += li * *tr * (1.0 - a);
                *tr *= a;
            } else {
                let pp = if sf > 0.0 { (sig / sf).clamp(0.02, 1.0) } else { 1.0 };
                let pe = lerp(1.0, pp, w0);
                let si = sig / pe;
                let li = light(f, k, s, q, &c, cos, fp, icef, hn, h, si, 1.0 / pe, w0.max(ws), local_path(k, tc, si, sf, face), face);
                let r = run.get_or_insert((0.0, 1.0, 0.0, t));
                let a = (-si * len).exp();
                r.0 += li * r.1 * (1.0 - a);
                r.1 *= a;
                r.2 = r.2.max(pe);
                if t - r.3 > 8000f64.max(4.0 * fp) {
                    close(&mut run, l, tr);
                }
            }
        };
        let mut next = sig;
        let mut tt = 0.0f64;
        if sig > 0.0 && (k.thick || (-dir.dot((cam + dir * t).normalize()) > 0.1 && fp < 500.0)) && prev <= 0.0 && sig * dt > 0.25 && dt > 6f64.max(2.0 * fp) {
            let (mut lo, mut hi) = (t_prev, t);
            for _ in 0..6 {
                let m = 0.5 * (lo + hi);
                if f.sample(cam + dir * m, &c, fp).0 > 0.0 { hi = m } else { lo = m }
            }
            let skin = 6f64.max(2.0 * fp);
            let refine = smooth(skin, 2.0 * skin, dt);
            tt = lerp(t0, lo, refine);
            let mut ls = lerp(dt, skin, refine);
            let mut n = 0;
            while n < 8 && tt < t1 && tr >= stop {
                let l2 = ls.min(t1 - tt);
                let mut ts = tt + 0.5 * l2;
                if n == 0 {
                    ts = lerp(t, ts, refine);
                }
                let v = f.sample(cam + dir * ts, &c, fp);
                if v.0 > 0.0 {
                    lit(ts, v, l2, &mut l, &mut tr);
                }
                next = v.0;
                tt += l2;
                ls *= 1.6;
                n += 1;
            }
            if tt < t1 && tr >= stop {
                lit(t, (sig, icef, hn, h), t1 - tt, &mut l, &mut tr);
                next = sig;
            }
        } else if sig > 0.0 {
            lit(t, (sig, icef, hn, h), dt, &mut l, &mut tr);
        } else {
            close(&mut run, &mut l, &mut tr);
        }
        prev = next;
        t_prev = t.max(tt);
        if tr < stop || run.is_some_and(|r| tr * (1.0 - r.2 * (1.0 - r.1)) < stop) {
            break;
        }
    }
    close(&mut run, &mut l, &mut tr);
    (l, tr)
}

/// Frame at the test place: east, north, up and the ellipsoid point.
struct Place {
    e: DVec3,
    n: DVec3,
    u: DVec3,
    o: DVec3,
}
fn place(lat: f64, lon: f64) -> Place {
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    let (e, n) = east_north(lat, lon);
    Place { e, n, u: e.cross(n), o: WGS84.geodetic_to_ecef(lat, lon, 0.0) }
}
impl Place {
    fn at(&self, x: f64, y: f64, h: f64) -> DVec3 {
        let q = self.o + self.e * x + self.n * y;
        let (lat, lon, _) = WGS84.ecef_to_geodetic(q);
        WGS84.geodetic_to_ecef(lat, lon, h)
    }
    fn dir(&self, el: f64, az: f64) -> DVec3 {
        let (el, az) = (el.to_radians(), az.to_radians());
        self.e * (el.cos() * az.sin()) + self.n * (el.cos() * az.cos()) + self.u * el.sin()
    }
}

fn layer(l: usize, cover: f64, z0: f64, z1: f64, path: f64, ice: f64, land: f64) -> CloudColumn {
    let mut c = CloudColumn { land, ..CloudColumn::default() };
    c.layers[l] = LayerColumn { cover, cover_lod0: cover, base_m: z0, top_m: z1, water_path_g_m2: path, ice_fraction: ice, ..LayerColumn::default() };
    c
}
/// Name, column, bottom and top of the layer.
fn scenes() -> Vec<(&'static str, CloudColumn, f64, f64)> {
    vec![
        ("cumulus, land, cover 0.35", layer(0, 0.35, 2700.0, 5200.0, 80.0, 0.0, 1.0), 2700.0, 5200.0),
        ("cumulus, land, cover 0.15", layer(0, 0.15, 2700.0, 5200.0, 80.0, 0.0, 1.0), 2700.0, 5200.0),
        ("stratocumulus, sea, cover 0.7", layer(0, 0.7, 600.0, 1100.0, 80.0, 0.0, 0.0), 600.0, 1100.0),
        ("cold deck, cover 0.7", layer(1, 0.7, 4000.0, 6500.0, 90.0, 0.4, 1.0), 4000.0, 6500.0),
        ("cirrus, cover 0.35", layer(2, 0.35, 9000.0, 11000.0, 25.0, 1.0, 1.0), 9000.0, 11000.0),
        ("cirrostratus, cover 0.95", layer(2, 0.95, 9000.0, 11000.0, 25.0, 1.0, 1.0), 9000.0, 11000.0),
    ]
}

const FPS: [f64; 13] = [3.0, 12.0, 30.0, 60.0, 94.0, 150.0, 200.0, 250.0, 330.0, 500.0, 750.0, 1000.0, 3000.0];

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let threads: usize = val("--threads").map_or(6, |v| v.parse().unwrap());
    let n: usize = val("--n").map_or(48, |v| v.parse().unwrap());
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let field = |col: CloudColumn| Field { noise: &noise, p: p.clone(), col, snap: None, slab: None };
    let pl = place(40.6, -111.8);
    let box_m = 48_000.0;
    let xy = |i: usize| (((i % n) as f64 + hash(i as u64)) / n as f64 * box_m, ((i / n) as f64 + hash(i as u64 + 77_777)) / n as f64 * box_m);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let ica: f64 = val("--ica").map_or(1000.0, |v| v.parse().unwrap());
    let only = val("--scene");
    let scenes: Vec<_> = scenes().into_iter().filter(|s| only.as_ref().is_none_or(|o| s.0.starts_with(o.as_str()))).collect();
    match a.first().map(String::as_str) {
        Some("forms") => {
            println!("| scene | footprint m | mean optical depth | columns over 0.3 | light lost, plain | light lost, as marched |");
            for (name, col, z0, z1) in &scenes {
                let f = field(*col);
                for fp in FPS {
                    let r = par(n * n, threads, |i| {
                        let (x, y) = xy(i);
                        let c = f.column(pl.at(x, y, *z0));
                        let m = 96;
                        let dz = (z1 - z0) / m as f64;
                        let w = smooth(250.0, ica, fp);
                        let (mut tau, mut ti, mut pm) = (0.0f64, 0.0f64, 0.0f64);
                        let sf: f64 = c.l.iter().map(|l| l.sl).sum();
                        for k in 0..m {
                            let s = f.sample(pl.at(x, y, z0 + (k as f64 + 0.5) * dz), &c, fp).0;
                            if s > 0.0 {
                                let pe = lerp(1.0, (s / sf).clamp(0.02, 1.0), w);
                                tau += s * dz;
                                ti += s / pe * dz;
                                pm = pm.max(pe);
                            }
                        }
                        [tau, f64::from(tau > 0.3), 1.0 - (-tau).exp(), pm * (1.0 - (-ti).exp())]
                    });
                    let g = |k: usize| mean(&r.iter().map(|v| v[k]).collect::<Vec<_>>());
                    println!("| {name} | {fp:.0} | {:.3} | {:.3} | {:.3} | {:.3} |", g(0), g(1), g(2), g(3));
                }
            }
        }
        Some("fit") => {
            // depth of the near cumulus for the coarse form: optical depth per cloudy area, by cover and layer depth
            println!("| cover | layer depth m | cloudy columns | optical depth per cover | per unit of sig1 x km |");
            for cover in [0.1, 0.2, 0.35, 0.5, 0.6] {
                for thick in [800.0, 1500.0, 2500.0, 4000.0] {
                    let f = field(layer(0, cover, 2700.0, 2700.0 + thick, 80.0, 0.0, 1.0));
                    let r = par(n * n, threads, |i| {
                        let (x, y) = xy(i);
                        let c = f.column(pl.at(x, y, 2700.0));
                        (0..64).map(|k| f.sample(pl.at(x, y, 2700.0 + (k as f64 + 0.5) / 64.0 * thick), &c, 30.0).0 * thick / 64.0).sum::<f64>()
                    });
                    let share = r.iter().filter(|t| **t > 0.3).count() as f64 / r.len() as f64;
                    println!("| {cover} | {thick} | {share:.3} | {:.1} | {:.4} |", mean(&r) / cover, mean(&r) / cover / 105.88);
                }
            }
        }
        Some("shadow") => {
            println!("| scene | sun deg | texel m | light through, near form | light through, map | mean error of a point | darkest tenth near, map | correlation |");
            for (name, col, z0, z1) in &scenes {
                let f = field(*col);
                for el in [65.0, 45.0, 20.0, 10.0] {
                    for texel in [93.75, 187.5, 750.0] {
                        let s = pl.dir(el, 200.0);
                        let r = par(n * n, threads, |i| {
                            let (x, y) = xy(i);
                            let b = pl.at(x, y, 1400.0);
                            let hit = |z: f64| {
                                let mut t = (z - 1400.0) / s.dot(b.normalize());
                                for _ in 0..4 {
                                    let q = b + s * t;
                                    t += (z - WGS84.ecef_to_geodetic(q).2) / s.dot(q.normalize());
                                }
                                t
                            };
                            let (t0, t1) = (hit(*z0), hit(*z1));
                            let line = |m: usize, fp: f64| {
                                let dt = (t1 - t0) / m as f64;
                                (0..m).map(|k| { let q = b + s * (t0 + (k as f64 + 0.5) * dt); f.sample(q, &f.column(q), fp).0 * dt }).sum::<f64>()
                            };
                            let near = (-line(((t1 - t0) / 20.0) as usize, 5.0)).exp();
                            (near, (-line((((t1 - t0) / 150.0).ceil() as usize).clamp(4, 64), texel)).exp())
                        });
                        let (a, b): (Vec<f64>, Vec<f64>) = r.iter().copied().unzip();
                        let (ma, mb) = (mean(&a), mean(&b));
                        let cov = r.iter().map(|v| (v.0 - ma) * (v.1 - mb)).sum::<f64>();
                        let (va, vb) = (a.iter().map(|x| (x - ma).powi(2)).sum::<f64>(), b.iter().map(|x| (x - mb).powi(2)).sum::<f64>());
                        let low = |v: &[f64]| { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); mean(&v[..v.len() / 10]) };
                        println!("| {name} | {el} | {texel} | {ma:.3} | {mb:.3} | {:.3} | {:.3}, {:.3} | {:.3} |", mean(&r.iter().map(|v| (v.0 - v.1).abs()).collect::<Vec<_>>()), low(&a), low(&b), cov / (va * vb).sqrt());
                    }
                }
            }
        }
        Some("slab") => {
            // near, near seen at 128 m per pixel, far, Dive profile; share of the sun on a level card
            println!("| optical depth | sun zenith deg | form | reflected | through, scattered | through, direct | sum |");
            let ellip = pl.at(0.0, 0.0, 3000.0);
            for tau in [1.0, 4.0, 16.0, 64.0] {
                for sza in [0.0, 60.0] {
                    let mut col = layer(0, 0.5, 3000.0, 4000.0, 1.0, 0.0, 1.0);
                    col.layers[0].water_path_g_m2 = tau * 1000.0 * 1000.0 * 8.5e-6 / 1.5;
                    let f = Field { slab: Some(tau / 1000.0), ..field(col) };
                    let s = Sun { dir: pl.dir(90.0 - sza, 0.0), sky: 0.0, albedo: 0.0 };
                    let mu0 = sza.to_radians().cos();
                    for (form, k, d) in [("near", VALLEY, 2000.0), ("near, 32 m", VALLEY, 18_530.0), ("near, 128 m", VALLEY, 74_100.0), ("far, 2 km", VALLEY, 1.158e6), ("dive, near", DIVE, 2000.0), ("dive, far", DIVE, 1.158e6)] {
                        let flux = |down: bool| {
                            let v = par(16 * 24, threads, |i| {
                                let mu = (((i / 24) as f64 + 0.5) / 16.0).sqrt();
                                let el = mu.asin().to_degrees() * if down { -1.0 } else { 1.0 };
                                let dir = pl.dir(el, (i % 24) as f64 * 15.0 + 7.5);
                                let q = if down { pl.at(0.0, 0.0, 4000.0) } else { ellip };
                                // through the slab, flat: curvature is under 1 m at these paths
                                march(&f, &k, &s, q - dir * d, dir, d, d + 1000.0 / mu, hash(i as u64)).0
                            });
                            mean(&v) * PI / mu0
                        };
                        let (r, t, e) = (flux(true), flux(false), (-tau / mu0).exp());
                        println!("| {tau} | {sza} | {form} | {r:.3} | {t:.3} | {e:.3} | {:.3} |", r + t + e);
                    }
                }
            }
        }
        Some(m @ ("dist" | "step")) => {
            println!("| scene | view | sun deg | sun is | km | m per pixel | cloud share | brightness of the view | brightness of the cloud |");
            let dist = [2_000.0, 20_000.0, 60_000.0, 200_000.0, 800_000.0];
            for (name, col, z0, z1) in &scenes {
                let f = field(*col);
                // the shell also spans the empty levels up to 12 km, as over a real region
                let (lo, hi) = (*z0, z1.max(12_000.0));
                for (view, el) in [("up 25", 25.0), ("down 35", -35.0), ("straight down", -89.9)] {
                    for sun_el in [20.0, 45.0, 65.0] {
                        for (side, az) in [("behind", 180.0), ("in front", 0.0)] {
                            if m == "step" && (sun_el != 45.0 || side == "in front") {
                                continue;
                            }
                            // sky light per unit of sun: 0.10 at 64 deg (engine, owner pose), taken as constant
                            let s = Sun { dir: pl.dir(sun_el, az), sky: 0.1, albedo: 0.15 };
                            let dir = pl.dir(el, 0.0);
                            for d in dist {
                                for fine in if m == "step" { vec![None, Some(64.0), Some(1024.0)] } else { vec![None] } {
                                    let k = Cfg { fine, ica, ..VALLEY };
                                    let r = par(n * n, threads, |i| {
                                        let (x, y) = xy(i);
                                        let q = pl.at(x, y, if el > 0.0 { lo } else { hi });
                                        let end = (hi - lo) / el.abs().to_radians().sin();
                                        march(&f, &k, &s, q - dir * d, dir, d, d + end, hash(i as u64 * 31 + 5))
                                    });
                                    let (l, t) = (mean(&r.iter().map(|v| v.0).collect::<Vec<_>>()), mean(&r.iter().map(|v| v.1).collect::<Vec<_>>()));
                                    println!("| {name} | {view} | {sun_el} | {side} | {:.0}{} | {:.0} | {:.3} | {l:.4} | {:.4} |", d / 1000.0, fine.map_or(String::new(), |f| format!(" ({f} steps)")), d * k.pa, 1.0 - t, l / (1.0 - t).max(1e-6));
                                }
                            }
                        }
                    }
                }
            }
        }
        Some("sky") => {
            let vec = |k: &str| { let v: Vec<f64> = val(k).unwrap().split(',').map(|x| x.parse().unwrap()).collect(); DVec3::new(v[0], v[1], v[2]) };
            let num = |k: &str| val(k).unwrap().parse::<f64>().unwrap();
            let data = std::path::PathBuf::from(std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into()));
            let mut snap = Snapshot::read_file(&data.join("derived/clouds/snapshots/era5-2012-06-25T21-blcu.stwc")).unwrap();
            stw_clouds::calibrate::calibrate_cached(&mut snap, &noise, &data.join("derived/clouds/calibration"), 4, threads).unwrap();
            let f = Field { snap: Some(&snap), ..field(CloudColumn::default()) };
            let (cam, e_sun, e_clear) = (vec("--cam"), num("--e-sun"), num("--e-clear"));
            let (lat, lon, h) = WGS84.ecef_to_geodetic(cam);
            let pl = place(lat.to_degrees(), lon.to_degrees());
            let s = Sun { dir: vec("--sun").normalize(), sky: e_clear / e_sun, albedo: num("--albedo") };
            let r = par(16 * 64, threads, |i| {
                let mu = (1.0 - ((i / 64) as f64 + 0.5) / 16.0).sqrt();
                let dir = pl.dir(mu.asin().to_degrees(), (i % 64) as f64 * 5.625);
                let hit = |z: f64| { let (r, b) = (6_371_000.0 + h, (6_371_000.0 + h) * mu); let c = r * r - (6_371_000.0 + z).powi(2); -b + (b * b - c).sqrt() };
                let (l, t) = march(&f, &VALLEY, &s, cam, dir, hit(2000.0), hit(16_000.0), hash(i as u64));
                (l * e_sun, t, dir.dot(s.dir).acos().to_degrees())
            });
            println!("sky light on a level card {:.2}, sky open {:.3}", PI * mean(&r.iter().map(|v| v.0 + v.1 * e_clear / PI).collect::<Vec<_>>()), mean(&r.iter().map(|v| v.1).collect::<Vec<_>>()));
            for w in [0.0, 15.0, 30.0, 45.0, 60.0, 90.0].windows(2) {
                let v: Vec<f64> = r.iter().filter(|v| v.1 < 0.1 && v.2 >= w[0] && v.2 < w[1]).map(|v| v.0).collect();
                println!("opaque cloud {} to {} deg from the sun: {:.1} ({} directions)", w[0], w[1], mean(&v), v.len());
            }
        }
        _ => eprintln!("see the head of examples/agree.rs"),
    }
}
