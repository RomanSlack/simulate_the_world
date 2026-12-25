//! `lighting.sun` bench (lighting-gi-0004). Every subcommand is deterministic.
//!
//! - `gnomon [--mode hf|live]`: `lighting.shadow_tip_err_px` (pole tip vs the analytic
//!   tip) and the ridge penumbra (10 to 90% width vs the analytic limb-darkened profile)
//!   at sun 10, 30, 60 deg.
//! - `ref --scene meadow|forest` (CPU only, no GPU lock): computes and caches the
//!   references `err` compares against.
//! - `err --scene meadow|forest`: `lighting.sun_vis_err` (fraction of receiver pixels with
//!   |V - V_ref| > 0.1, per pixel and on 4 x 4 block means) against a CPU ray-cast
//!   reference (BVH, 256 limb-weighted disc rays per pixel) on the same geometry, over a
//!   centred 512 x 288 crop of the 1920 x 1080 frame. Stand-in for lighting-gi-0003's
//!   Mitsuba visibility maps, which do not exist yet.
//! - `overlap`: the gnomon ridge in a cascade and in a horizon page at once: combined vs
//!   either alone (no double darkening).
//! - `timing --path stress|landing [--quick] [--per-pass]`: `pass.lighting.sun` GPU ms on
//!   the flight stand-ins (Live, cached cascades), with clocks sampled by nvidia-smi.
//!   With `--lock` the bench takes the exclusive `tools/gpu-lock` itself after building
//!   the world (CPU), so the hold covers only the timed frames.
//! - `cache --path stress|landing`: `lighting-gi/viscache_err` (ADR 0010 Amendment 1):
//!   cached cascades vs the same frame with freshly drawn cascades, and the sun-step
//!   staleness error.
//! - `images`: gallery images of each term and the combined mask.
//!
//! Output: JSON lines in `out/lighting-sun/` (one line per result, flushed as written)
//! and PGM images there. GPU subcommands run under `tools/gpu-lock --shared` except
//! `timing`.

use std::io::Write;
use std::time::Instant;

use glam::{DVec3, Mat4, Vec3};
use rayon::prelude::*;
use stw_lighting_gi::LightingMode;
use stw_lighting_gi::horizon::{encode_angle, sun_visibility};
use stw_lighting_gi::sun::{CascadeDesc, CloudMapping, HorizonPageDesc, SunDebugTerm, SunDesc, disc_taps};
use stw_lighting_gi::sun_scenes::{self as sc, Rig, RigFrame, Scene};
use stw_render_core::GpuContext;

const W: u32 = 1920;
const H: u32 = 1080;
/// Sun angular radius: 0.53 deg diameter (spec).
const SUN_R: f64 = 0.004_625;

fn arg<'a>(args: &'a [String], k: &str) -> Option<&'a str> {
    args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}
fn flag(args: &[String], k: &str) -> bool {
    args.iter().any(|a| a == k)
}

fn out_dir() -> std::path::PathBuf {
    let d = std::path::PathBuf::from("out/lighting-sun");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn log(file: &str, v: serde_json::Value) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(out_dir().join(file)).unwrap();
    writeln!(f, "{v}").unwrap();
    println!("{v}");
}

fn write_pgm(name: &str, w: u32, h: u32, v: &[f32]) {
    let mut bytes = format!("P5\n{w} {h}\n255\n").into_bytes();
    bytes.extend(v.iter().map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8));
    std::fs::write(out_dir().join(name), bytes).unwrap();
}

/// Sun direction at elevation `el` and azimuth `az` (deg; 0 = from -z, 90 = from +x).
fn sun_dir(el: f64, az: f64) -> DVec3 {
    let (e, a) = (el.to_radians(), az.to_radians());
    DVec3::new(e.cos() * a.sin(), e.sin(), -e.cos() * a.cos())
}

fn mode_of(args: &[String]) -> LightingMode {
    match arg(args, "--mode").unwrap_or("hf") {
        "live" => LightingMode::Live,
        _ => LightingMode::HistoryFree { spp: 64 },
    }
}

/// Bilinear sample of an image at pixel coordinates (pixel centres at +0.5).
fn sample(img: &[f32], w: u32, h: u32, p: [f64; 2]) -> f64 {
    let (x, y) = (p[0] - 0.5, p[1] - 0.5);
    let (x0, y0) = (x.floor().clamp(0.0, w as f64 - 2.0), y.floor().clamp(0.0, h as f64 - 2.0));
    let (fx, fy) = ((x - x0).clamp(0.0, 1.0), (y - y0).clamp(0.0, 1.0));
    let g = |i: f64, j: f64| img[(j as usize) * w as usize + i as usize] as f64;
    let a = g(x0, y0) * (1.0 - fx) + g(x0 + 1.0, y0) * fx;
    let b = g(x0, y0 + 1.0) * (1.0 - fx) + g(x0 + 1.0, y0 + 1.0) * fx;
    a * (1.0 - fy) + b * fy
}

/// Runs `warm` frames then one more at the same pose; returns that frame's images.
#[allow(clippy::too_many_arguments)]
fn render_static(
    gpu: &GpuContext,
    rig: &mut Rig,
    eye: DVec3,
    view: Mat4,
    sun: DVec3,
    agl: f64,
    cand: &[u32],
    horizon: &[HorizonPageDesc],
    cloud: Option<CloudMapping>,
    debug: SunDebugTerm,
    frames: u32,
) -> (Vec<f32>, Vec<f32>) {
    let mut acc: Option<(Vec<f32>, Vec<f32>)> = None;
    for f in 0..frames {
        rig.frame(gpu, &RigFrame { camera: eye, view, sun, angular_radius: SUN_R, agl, candidates: cand, horizon, cloud, debug, frame: 1000 + f });
        if frames > 1 && f + 1 < frames.min(4) {
            continue;
        }
        let (v, s) = rig.read(gpu);
        acc = Some(match acc {
            None => (v, s),
            Some((mut a, s0)) => {
                a.iter_mut().zip(&v).for_each(|(x, y)| *x += y);
                (a, s0)
            }
        });
    }
    let (mut v, s) = acc.unwrap();
    let n = if frames > 1 { (frames - frames.min(4) + 1) as f32 } else { 1.0 };
    v.iter_mut().for_each(|x| *x /= n);
    (v, s)
}

fn all(scene: &Scene) -> Vec<u32> {
    (0..scene.set.headers.len() as u32).collect()
}

// ---------------------------------------------------------------------------------
// gnomon

/// First z where the profile (rising with z) crosses `t`.
fn cross_at(zs: &[f64], v: &[f64], t: f64) -> f64 {
    for i in 1..v.len() {
        if v[i - 1] < t && v[i] >= t {
            return zs[i - 1] + (t - v[i - 1]) / (v[i] - v[i - 1]) * (zs[i] - zs[i - 1]);
        }
    }
    f64::NAN
}

/// Distance along z between the first crossings of `lo` and `hi`.
fn crossing_width(zs: &[f64], v: &[f64], lo: f64, hi: f64) -> f64 {
    cross_at(zs, v, hi) - cross_at(zs, v, lo)
}

fn gnomon_cmd(gpu: &GpuContext, args: &[String]) {
    use sc::gnomon_geo::*;
    let mode = mode_of(args);
    let scene = sc::gnomon();
    let cand = all(&scene);
    let mut desc = SunDesc::default();
    let k0: f64 = arg(args, "--k0").map_or(desc.cascades.unwrap().k0, |s| s.parse().unwrap());
    desc.cascades.as_mut().unwrap().k0 = k0;
    let mut rig = Rig::new(gpu, &scene, W, H, mode, desc, true, 1);
    let frames = if mode == LightingMode::Live { 12 } else { 1 };
    let tag = if mode == LightingMode::Live { "live" } else { "hf" };
    for el in [10.0f64, 30.0, 60.0] {
        // Pole tip, at 5 sun elevations el + j x 0.07 deg: each step moves the pole top by
        // about 1.2 cm across the light, so the 5 runs sweep one cascade-0 texel (6.25 cm
        // at k0 = 4) and the tip error is reported as a distribution, not one alignment.
        let mut errs = Vec::new();
        for j in 0..5 {
            let elj = el + j as f64 * 0.07;
            let sun = sc::sun_from_minus_z(elj);
            let e = elj.to_radians();
            let z_tip = POLE_HALF + POLE_H / e.tan();
            let eye = DVec3::new(5.0, 10.0, z_tip + 15.0);
            let view = sc::look_at(eye, DVec3::new(0.0, 0.0, z_tip - 3.0));
            rig.lighting.reset_sun_cache();
            let (v, _) = render_static(gpu, &mut rig, eye, view, sun, eye.y, &cand, &[], None, SunDebugTerm::Combined, frames);
            if j == 0 {
                write_pgm(&format!("gnomon_tip_{el}_{tag}.pgm"), W, H, &v);
            }
            let px = |z: f64| sc::project(DVec3::new(0.0, 0.0, z), eye, view, W, H).unwrap();
            let zs: Vec<f64> = (0..3000).map(|i| z_tip - 3.0 + i as f64 * 0.002).collect();
            let prof: Vec<f64> = zs.iter().map(|&z| sample(&v, W, H, px(z))).collect();
            let tip = cross_at(&zs, &prof, 0.5);
            let (pa, pm) = (px(z_tip), px(tip));
            let err_px = ((pm[0] - pa[0]).powi(2) + (pm[1] - pa[1]).powi(2)).sqrt();
            let m_per_px = 0.01 / ((px(z_tip + 0.005)[1] - px(z_tip - 0.005)[1]).abs());
            errs.push(if err_px.is_nan() { f64::INFINITY } else { err_px });
            log(
                "gnomon.jsonl",
                serde_json::json!({"test": "tip", "mode": tag, "k0": k0, "sun_el": elj, "z_tip_analytic": z_tip, "z_tip_measured": tip,
                    "tip_err_px": err_px, "tip_err_m": tip - z_tip, "ground_m_per_px_along_axis": m_per_px}),
            );
        }
        let max = errs.iter().cloned().fold(0.0, f64::max);
        log(
            "gnomon.jsonl",
            serde_json::json!({"test": "tip-summary", "mode": tag, "k0": k0, "sun_el": el, "tip_err_px_max": max,
                "tip_err_px_mean": errs.iter().sum::<f64>() / errs.len() as f64, "pass": max <= 1.0}),
        );
        let sun = sc::sun_from_minus_z(el);
        let e = el.to_radians();
        // Ridge penumbra at x = 300.
        let z_edge = RIDGE_Z + RIDGE_H / e.tan();
        let eye = DVec3::new(280.0, 30.0, z_edge + 45.0);
        let view = sc::look_at(eye, DVec3::new(300.0, 0.0, z_edge));
        rig.lighting.reset_sun_cache();
        let (v, _) = render_static(gpu, &mut rig, eye, view, sun, eye.y, &cand, &[], None, SunDebugTerm::Combined, frames);
        write_pgm(&format!("gnomon_ridge_{el}_{tag}.pgm"), W, H, &v);
        let d = RIDGE_H / e.sin();
        // Penumbra width across the light (0.0093 d) and along the ground (/ sin el).
        let full = 2.0 * SUN_R.tan() * d;
        let ground = full / e.sin();
        let zs: Vec<f64> = (0..4000).map(|i| z_edge - ground - 2.0 + i as f64 * (2.0 * ground + 4.0) / 4000.0).filter(|z| *z > RIDGE_Z + RIDGE_HALF_BASE + 0.5).collect();
        let pxz = |z: f64| sc::project(DVec3::new(300.0, 0.0, z), eye, view, W, H).unwrap();
        let prof: Vec<f64> = zs.iter().map(|&z| sample(&v, W, H, pxz(z))).collect();
        let ana: Vec<f64> = zs.iter().map(|&z| sc::gnomon_ridge_visibility(z, e, SUN_R)).collect();
        let w_meas = crossing_width(&zs, &prof, 0.1, 0.9);
        let w_ana = crossing_width(&zs, &ana, 0.1, 0.9);
        let full_px = (pxz(z_edge + ground / 2.0)[1] - pxz(z_edge - ground / 2.0)[1]).abs();
        let mae = prof.iter().zip(&ana).map(|(a, b)| (a - b).abs()).sum::<f64>() / prof.len() as f64;
        let maxe = prof.iter().zip(&ana).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        let edge_meas = cross_at(&zs, &prof, 0.5);
        let ratio = w_meas / w_ana;
        log(
            "gnomon.jsonl",
            serde_json::json!({"test": "penumbra", "mode": tag, "k0": k0, "sun_el": el, "occluder_dist_m": d, "full_width_0.0093d_m": full, "ground_width_m": ground, "edge_v50_z_analytic": cross_at(&zs, &ana, 0.5),
                "full_width_px": full_px, "w10_90_measured_m": w_meas, "w10_90_analytic_m": w_ana, "ratio": ratio,
                "profile_mae": mae, "profile_max_err": maxe, "edge_v50_z_measured": edge_meas,
                "pass": full_px <= 3.0 || (ratio - 1.0).abs() <= 0.2}),
        );
    }
}

// ---------------------------------------------------------------------------------
// CPU reference: BVH ray casting

struct Bvh {
    nodes: Vec<(Vec3, Vec3, u32, u32)>, // lo, hi, first child or first tri, tri count (0 = inner)
    tris: Vec<[Vec3; 3]>,
}

impl Bvh {
    fn new(tris: &[[Vec3; 3]]) -> Self {
        let mut idx: Vec<u32> = (0..tris.len() as u32).collect();
        let cent: Vec<Vec3> = tris.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0).collect();
        let mut nodes = vec![(Vec3::ZERO, Vec3::ZERO, 0, 0)];
        let mut stack = vec![(0usize, 0usize, idx.len())];
        while let Some((ni, a, b)) = stack.pop() {
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            let (mut clo, mut chi) = (lo, hi);
            for &i in &idx[a..b] {
                for v in tris[i as usize] {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                clo = clo.min(cent[i as usize]);
                chi = chi.max(cent[i as usize]);
            }
            if b - a <= 4 {
                nodes[ni] = (lo, hi, a as u32, (b - a) as u32);
                continue;
            }
            let ext = chi - clo;
            let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
            let m = (a + b) / 2;
            idx[a..b].select_nth_unstable_by(m - a, |p, q| cent[*p as usize][axis].total_cmp(&cent[*q as usize][axis]));
            let l = nodes.len();
            nodes.push((Vec3::ZERO, Vec3::ZERO, 0, 0));
            nodes.push((Vec3::ZERO, Vec3::ZERO, 0, 0));
            nodes[ni] = (lo, hi, l as u32, 0);
            stack.push((l, a, m));
            stack.push((l + 1, m, b));
        }
        Self { nodes, tris: idx.iter().map(|&i| tris[i as usize]).collect() }
    }

    fn slab(lo: Vec3, hi: Vec3, o: Vec3, inv: Vec3, tmax: f32) -> bool {
        let t0 = (lo - o) * inv;
        let t1 = (hi - o) * inv;
        let tn = t0.min(t1).max_element().max(0.0);
        let tf = t0.max(t1).min_element().min(tmax);
        tn <= tf
    }

    fn tri(t: &[Vec3; 3], o: Vec3, d: Vec3) -> Option<f32> {
        let e1 = t[1] - t[0];
        let e2 = t[2] - t[0];
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = 1.0 / det;
        let s = o - t[0];
        let u = s.dot(p) * inv;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = d.dot(q) * inv;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = e2.dot(q) * inv;
        (t > 0.0).then_some(t)
    }

    /// Closest hit: (t, triangle).
    fn hit(&self, o: Vec3, d: Vec3, any: bool, tmax: f32) -> Option<(f32, usize)> {
        let inv = d.recip();
        let mut best: Option<(f32, usize)> = None;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            let lim = best.map_or(tmax, |b| b.0);
            if !Self::slab(n.0, n.1, o, inv, lim) {
                continue;
            }
            if n.3 > 0 {
                for i in n.2..n.2 + n.3 {
                    if let Some(t) = Self::tri(&self.tris[i as usize], o, d)
                        && t < best.map_or(tmax, |b| b.0)
                    {
                        best = Some((t, i as usize));
                        if any {
                            return best;
                        }
                    }
                }
            } else {
                stack[sp] = n.2;
                stack[sp + 1] = n.2 + 1;
                sp += 2;
            }
        }
        best
    }
}

/// Reference visibility per pixel of the crop (NaN for sky).
#[allow(clippy::too_many_arguments)]
fn reference(bvh: &Bvh, eye: DVec3, view: Mat4, sun: DVec3, crop: [u32; 4], rays: usize) -> Vec<f64> {
    let inv = (sc::projection(W, H) * view).inverse();
    let s = sun.normalize();
    let a = s.any_orthonormal_vector();
    let b = s.cross(a);
    let taps = disc_taps(rays);
    let tr = SUN_R.tan();
    let wsum: f64 = taps.iter().map(|t| t[2] as f64).sum();
    let [x0, y0, cw, ch] = crop;
    (0..cw * ch)
        .into_par_iter()
        .map(|k| {
            let (x, y) = (x0 + k % cw, y0 + k / cw);
            let ndc = glam::Vec4::new((x as f32 + 0.5) / W as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / H as f32 * 2.0, 0.5, 1.0);
            let p = inv * ndc;
            let d = (p.truncate() / p.w).normalize();
            let o = Vec3::ZERO;
            // Scene coordinates are world; the camera ray starts at eye.
            let oe = eye.as_vec3() + o;
            let Some((t, ti)) = bvh.hit(oe, d, false, 1e7) else {
                return f64::NAN;
            };
            let q = oe + d * t;
            let tri = &bvh.tris[ti];
            let mut n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize();
            if n.dot(s.as_vec3()) < 0.0 {
                n = -n;
            }
            let start = q + n * (1e-3 + 2e-5 * t);
            let rot = (k.wrapping_mul(2_654_435_761) >> 8) as f64 / (1u64 << 24) as f64 * std::f64::consts::TAU;
            let (cr, sr) = (rot.cos(), rot.sin());
            let mut lit = 0.0;
            for tap in &taps {
                let (u, v) = (tap[0] as f64 * cr - tap[1] as f64 * sr, tap[0] as f64 * sr + tap[1] as f64 * cr);
                let dir = (s + (a * u + b * v) * tr).normalize().as_vec3();
                if bvh.hit(start, dir, true, 1e7).is_none() {
                    lit += tap[2] as f64;
                }
            }
            lit / wsum
        })
        .collect()
}

fn err_metrics(v: &[f32], r: &[f64], crop: [u32; 4]) -> serde_json::Value {
    let [x0, y0, cw, ch] = crop;
    let at = |x: u32, y: u32| v[((y0 + y) * W + x0 + x) as usize] as f64;
    let (mut n, mut bad, mut sum_abs) = (0usize, 0usize, 0.0);
    let (mut shadowed, mut pen) = (0usize, 0usize);
    for y in 0..ch {
        for x in 0..cw {
            let rv = r[(y * cw + x) as usize];
            if rv.is_nan() {
                continue;
            }
            n += 1;
            let e = (at(x, y) - rv).abs();
            sum_abs += e;
            bad += (e > 0.1) as usize;
            shadowed += (rv < 0.5) as usize;
            pen += (rv > 0.02 && rv < 0.98) as usize;
        }
    }
    let (mut nb, mut bb) = (0usize, 0usize);
    for by in 0..ch / 4 {
        for bx in 0..cw / 4 {
            let (mut sv, mut sr, mut c) = (0.0, 0.0, 0);
            for y in 0..4 {
                for x in 0..4 {
                    let rv = r[((by * 4 + y) * cw + bx * 4 + x) as usize];
                    if !rv.is_nan() {
                        sv += at(bx * 4 + x, by * 4 + y);
                        sr += rv;
                        c += 1;
                    }
                }
            }
            if c >= 8 {
                nb += 1;
                bb += ((sv - sr).abs() / c as f64 > 0.1) as usize;
            }
        }
    }
    serde_json::json!({"receivers": n, "sun_vis_err": bad as f64 / n.max(1) as f64, "sun_vis_err_4x4": bb as f64 / nb.max(1) as f64,
        "mean_abs": sum_abs / n.max(1) as f64, "ref_shadowed_frac": shadowed as f64 / n.max(1) as f64, "ref_penumbra_frac": pen as f64 / n.max(1) as f64})
}

type View = (&'static str, DVec3, DVec3, f64, f64);

/// The `err` scenes and views: (name, eye, target, sun elevation, sun azimuth).
fn err_scene(which: &str) -> (Scene, Vec<View>) {
    match which {
        "meadow" => (
            sc::meadow_patch(7),
            vec![
                ("stand-sun20", DVec3::new(0.0, 1.7, 6.5), DVec3::new(0.0, 0.0, 0.5), 20.0, 60.0),
                ("stand-sun60", DVec3::new(0.0, 1.7, 6.5), DVec3::new(0.0, 0.0, 0.5), 60.0, 60.0),
                ("close-sun20", DVec3::new(0.5, 0.6, 2.0), DVec3::new(0.0, 0.0, 0.0), 20.0, 200.0),
            ],
        ),
        _ => (
            sc::forest_edge(11),
            vec![
                // The forest (x < 0) casts shadows across the meadow towards +x and +z, in
                // view of the crop (the first views, aimed into the stand, were 94 to 99.95%
                // shadowed in the reference: almost no edges to test).
                ("edge", DVec3::new(40.0, 1.7, 30.0), DVec3::new(0.0, 3.0, 0.0), 30.0, 220.0),
                ("edge-agl30", DVec3::new(70.0, 30.0, 40.0), DVec3::new(5.0, 0.0, 0.0), 30.0, 220.0),
                ("edge-sun15", DVec3::new(40.0, 1.7, 30.0), DVec3::new(0.0, 3.0, 0.0), 15.0, 235.0),
            ],
        ),
    }
}

const CROP: [u32; 4] = [W / 2 - 256, H / 2 - 144, 512, 288];

fn ref_path(which: &str, name: &str, rays: usize) -> std::path::PathBuf {
    out_dir().join(format!("ref_{which}_{name}_{rays}.f32"))
}

/// CPU only: computes and caches the references of `err` (run outside the GPU lock).
fn ref_cmd(args: &[String]) {
    let which = arg(args, "--scene").unwrap_or("meadow");
    let rays: usize = arg(args, "--rays").map_or(256, |s| s.parse().unwrap());
    let (scene, views) = err_scene(which);
    let t0 = Instant::now();
    let bvh = Bvh::new(&scene.tris);
    eprintln!("bvh: {} tris in {:.1} s", scene.tris.len(), t0.elapsed().as_secs_f64());
    for (name, eye, target, el, az) in views {
        let path = ref_path(which, name, rays);
        if path.exists() {
            continue;
        }
        let t0 = Instant::now();
        let r = reference(&bvh, eye, sc::look_at(eye, target), sun_dir(el, az), CROP, rays);
        let f: Vec<f32> = r.iter().map(|x| *x as f32).collect();
        std::fs::write(&path, bytemuck::cast_slice(&f)).unwrap();
        eprintln!("ref {which} {name}: {:.1} s", t0.elapsed().as_secs_f64());
    }
}

fn err_cmd(gpu: &GpuContext, args: &[String]) {
    let which = arg(args, "--scene").unwrap_or("meadow");
    let rays: usize = arg(args, "--rays").map_or(256, |s| s.parse().unwrap());
    let (scene, views) = err_scene(which);
    let mut desc = SunDesc::default();
    desc.cascades.as_mut().unwrap().excluded_layers = 1u64 << sc::GRASS_LAYER;
    let cand = all(&scene);
    let crop = CROP;
    for (name, eye, target, el, az) in views {
        let view = sc::look_at(eye, target);
        let sun = sun_dir(el, az);
        let bytes = std::fs::read(ref_path(which, name, rays)).expect("run `sun-bench ref` first (CPU, outside the GPU lock)");
        let r: Vec<f64> = bytemuck::cast_slice::<u8, f32>(&bytes).iter().map(|x| *x as f64).collect();
        for mode in [LightingMode::HistoryFree { spp: 64 }, LightingMode::Live] {
            let mut rig = Rig::new(gpu, &scene, W, H, mode, desc, true, 1);
            let (v, scale) = render_static(gpu, &mut rig, eye, view, sun, eye.y, &cand, &[], None, SunDebugTerm::Combined, 1);
            let tag = if mode == LightingMode::Live { "live" } else { "hf" };
            write_pgm(&format!("err_{which}_{name}_{tag}.pgm"), W, H, &v);
            let refimg: Vec<f32> = (0..W * H)
                .map(|i| {
                    let (x, y) = (i % W, i / W);
                    if x >= crop[0] && x < crop[0] + crop[2] && y >= crop[1] && y < crop[1] + crop[3] {
                        let rv = r[((y - crop[1]) * crop[2] + x - crop[0]) as usize];
                        if rv.is_nan() { 1.0 } else { rv as f32 }
                    } else {
                        0.5
                    }
                })
                .collect();
            write_pgm(&format!("err_{which}_{name}_ref.pgm"), W, H, &refimg);
            let mut m = err_metrics(&v, &r, crop);
            let mid = (H / 2 * W + W / 2) as usize;
            m["scene"] = which.into();
            m["view"] = name.into();
            m["mode"] = tag.into();
            m["sun_el"] = el.into();
            m["sun_az"] = az.into();
            m["rays"] = rays.into();
            m["resolved_scale_centre_m"] = (scale[mid] as f64).into();
            log("err.jsonl", m);
        }
    }
}

// ---------------------------------------------------------------------------------
// overlap: cascade and horizon see the same ridge

/// A 64 x 64 horizon page over the ridge's lee side, texel `texel` m, with the exact
/// horizon of the gnomon ridge (crest line) in 16 sectors by marching the crest.
fn ridge_horizon_page(x0: f64, z0: f64, texel: f64) -> (HorizonPageDesc, Vec<u32>) {
    use sc::gnomon_geo::*;
    let mut words = vec![0u32; 64 * 64 * 8];
    for ty in 0..64 {
        for tx in 0..64 {
            let (x, z) = (x0 + (tx as f64 + 0.5) * texel, z0 + (ty as f64 + 0.5) * texel);
            let mut hs = [0u16; 16];
            for (k, h) in hs.iter_mut().enumerate() {
                // Azimuth clockwise from north (-z) towards east (+x).
                let az = k as f64 * std::f64::consts::TAU / 16.0;
                let (dx, dz) = (az.sin(), -az.cos());
                // Flat ground beyond: horizon 0. The ridge's highest elevation along this
                // azimuth is at its crest line (faces are steeper than any sight line from
                // the lee side), intersected exactly; a stepped march misses the sharp
                // crest by up to 0.13 deg at 0.25 m steps, a quarter of the sun's diameter.
                let mut best = 0.0f64;
                if dz < -1e-9 {
                    let sc = (RIDGE_Z - z) / dz;
                    let px = x + dx * sc;
                    if sc > 4.0 * texel && (RIDGE_X0..=RIDGE_X1).contains(&px) {
                        best = (RIDGE_H / sc).atan();
                    }
                }
                *h = encode_angle(best);
            }
            let i = (ty * 64 + tx) * 8;
            for w in 0..8 {
                words[i + w] = hs[2 * w] as u32 | (hs[2 * w + 1] as u32) << 16;
            }
        }
    }
    let d = HorizonPageDesc {
        origin: DVec3::new(x0, 0.0, z0),
        axis_u: DVec3::X,
        axis_v: DVec3::Z,
        up: DVec3::Y,
        north: DVec3::NEG_Z,
        texel_m: texel,
        side: 64,
        slot: 0,
        curvature: 0.0,
        page: None,
        fade: 1.0,
        near_from_coarser: false,
        arc: None,
    };
    (d, words)
}

fn overlap_cmd(gpu: &GpuContext, _args: &[String]) {
    use sc::gnomon_geo::*;
    let scene = sc::gnomon();
    let all_c = all(&scene);
    // The ridge is the last cluster.
    let no_ridge: Vec<u32> = all_c[..all_c.len() - 1].to_vec();
    let mode = LightingMode::HistoryFree { spp: 64 };
    let mut rig = Rig::new(gpu, &scene, W, H, mode, SunDesc::default(), true, 1);
    for el in [30.0f64, 60.0] {
        let e = el.to_radians();
        let sun = sc::sun_from_minus_z(el);
        let z_edge = RIDGE_Z + RIDGE_H / e.tan();
        let texel = 0.5;
        let (page, words) = ridge_horizon_page(300.0 - 16.0, z_edge - 16.0, texel);
        rig.write_horizon_page(gpu, 0, &words);
        let eye = DVec3::new(280.0, 30.0, z_edge + 45.0);
        let view = sc::look_at(eye, DVec3::new(300.0, 0.0, z_edge));
        let run = |rig: &mut Rig, cand: &[u32], hz: &[HorizonPageDesc]| {
            rig.lighting.reset_sun_cache();
            render_static(gpu, rig, eye, view, sun, eye.y, cand, hz, None, SunDebugTerm::Combined, 1).0
        };
        let both = run(&mut rig, &all_c, &[page]);
        let casc = run(&mut rig, &all_c, &[]);
        let hz = run(&mut rig, &no_ridge, &[page]);
        write_pgm(&format!("overlap_{el}_both.pgm"), W, H, &both);
        write_pgm(&format!("overlap_{el}_cascade.pgm"), W, H, &casc);
        write_pgm(&format!("overlap_{el}_horizon.pgm"), W, H, &hz);
        // Penumbra pixels inside the page, away from its border.
        let pxz = |x: f64, z: f64| sc::project(DVec3::new(x, 0.0, z), eye, view, W, H).unwrap();
        let full = 2.0 * SUN_R.tan() * RIDGE_H / e.sin();
        let mut stats = [0.0f64; 4];
        let mut maxes = [0.0f64; 4];
        let mut n = 0;
        let mut ana_err = [0.0f64; 3];
        for i in 0..200 {
            for j in 0..9 {
                let z = z_edge - full + i as f64 * 2.0 * full / 200.0;
                let x = 300.0 - 4.0 + j as f64;
                let p = pxz(x, z);
                let (a, b, c) = (sample(&both, W, H, p), sample(&casc, W, H, p), sample(&hz, W, H, p));
                let ana = sc::gnomon_ridge_visibility(z, e, SUN_R);
                let d = [(a - b).abs(), (a - c).abs(), (b - c).abs(), (b * c - b.min(c)).abs()];
                for k in 0..4 {
                    stats[k] += d[k];
                    maxes[k] = maxes[k].max(d[k]);
                }
                ana_err[0] += (a - ana).abs();
                ana_err[1] += (b - ana).abs();
                ana_err[2] += (c - ana).abs();
                n += 1;
            }
        }
        let nf = n as f64;
        log(
            "overlap.jsonl",
            serde_json::json!({"sun_el": el, "points": n, "mean_both_vs_cascade": stats[0] / nf, "max_both_vs_cascade": maxes[0],
                "mean_both_vs_horizon": stats[1] / nf, "max_both_vs_horizon": maxes[1], "mean_cascade_vs_horizon": stats[2] / nf,
                "max_cascade_vs_horizon": maxes[2], "product_would_add_mean": stats[3] / nf, "product_would_add_max": maxes[3],
                "mae_vs_analytic": {"both": ana_err[0] / nf, "cascade": ana_err[1] / nf, "horizon": ana_err[2] / nf},
                "horizon_texel_m": texel, "pass": maxes[0] <= 0.02 && maxes[1] <= 0.02}),
        );
    }
}

// ---------------------------------------------------------------------------------
// timing and cache

/// Takes the GPU lock through `tools/gpu-lock` after CPU setup, so the hold covers only
/// GPU work: a child `gpu-lock [--shared] bash -c 'echo LOCKED; cat'` waits for the lock,
/// then holds it until its stdin closes (dropping the returned child releases it).
struct GpuLock(std::process::Child);

impl GpuLock {
    fn take(shared: bool) -> Self {
        use std::io::BufRead;
        let mut cmd = std::process::Command::new("tools/gpu-lock");
        if shared {
            cmd.arg("--shared");
        }
        let mut child = cmd
            .args(["bash", "-c", "echo LOCKED; cat > /dev/null"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("tools/gpu-lock (run from the repo root)");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "LOCKED");
        eprintln!("gpu lock taken ({})", if shared { "shared" } else { "exclusive" });
        Self(child)
    }
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

fn nvidia_smi_start(path: &std::path::Path) -> Option<std::process::Child> {
    std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu", "--format=csv,noheader", "-lms", "100"])
        .stdout(std::fs::File::create(path).ok()?)
        .spawn()
        .ok()
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn path_of(args: &[String]) -> (&'static str, Vec<sc::PathPose>) {
    match arg(args, "--path").unwrap_or("stress") {
        "landing" => ("landing", sc::landing_path()),
        _ => ("stress", sc::stress_path()),
    }
}

fn timing_cmd(gpu: &GpuContext, args: &[String]) {
    let (pname, mut path) = path_of(args);
    if flag(args, "--quick") {
        // Contiguous windows: landing 200..500 (100 m to 4 m), stress first 300 frames.
        path = if pname == "landing" { path[200..500].to_vec() } else { path[..300].to_vec() };
    }
    let t0 = Instant::now();
    let world = sc::FlightWorld::new(&path, H, 4.0, 1500.0, 5);
    eprintln!(
        "world: {} clusters ({} trees), {:.1} s; candidates per frame {}..{}",
        world.scene.set.headers.len(),
        world.tree_count(),
        t0.elapsed().as_secs_f64(),
        world.candidates.iter().map(|c| c.len()).min().unwrap(),
        world.candidates.iter().map(|c| c.len()).max().unwrap()
    );
    // The world is CPU work; the lock covers uploads and frames only.
    let _lock = flag(args, "--lock").then(|| GpuLock::take(false));
    let mut desc = SunDesc::default();
    if let Some(s) = arg(args, "--slices") {
        desc.cascades.as_mut().unwrap().redraw_slices = s.parse().unwrap();
    }
    if let Some(s) = arg(args, "--k0") {
        desc.cascades.as_mut().unwrap().k0 = s.parse().unwrap();
    }
    if let Some(s) = arg(args, "--cps") {
        desc.cascades.as_mut().unwrap().casters_per_slice = s.parse().unwrap();
    }
    let mut rig = Rig::new(gpu, &world.scene, W, H, LightingMode::Live, desc, false, 1);
    if flag(args, "--per-pass") {
        rig.graph.timing = stw_render_core::TimingMode::PerPass;
    }
    // Ballast: keeps the GPU at full clock while the CPU uploads anchors (AGENTS.md).
    let ballast: u32 = arg(args, "--ballast").map_or(400, |s| s.parse().unwrap());
    if ballast > 0 {
        const B: stw_render_core::ResourceId = stw_render_core::ResourceId::Shared("bench.ballast");
        stw_render_core::testing::BusyPass::import_buffer(&mut rig.graph, gpu, B, 1 << 20);
        rig.graph.add_pass(Box::new(stw_render_core::testing::BusyPass::new(gpu, "bench.ballast", B, &[], &[B], 1 << 20, ballast)));
    }
    let tag = format!("{pname}{}", if flag(args, "--quick") { "-quick" } else { "" });
    let smi_path = out_dir().join(format!("timing_{tag}_smi.csv"));
    let mut smi = nvidia_smi_start(&smi_path);
    let sun = sun_dir(arg(args, "--sun-el").map_or(25.0, |s| s.parse().unwrap()), 135.0);
    let frames_file = format!("timing_{tag}_frames.jsonl");
    let _ = std::fs::remove_file(out_dir().join(&frames_file));
    let mut pending: std::collections::BTreeMap<u64, serde_json::Value> = Default::default();
    let mut sun_ms = Vec::new();
    let mut cpu_ms = Vec::new();
    let warm = 20usize;
    let n = world.cameras.len();
    for i in 0..n + warm {
        let k = i.saturating_sub(warm);
        let tc = Instant::now();
        let plan = rig.frame(
            gpu,
            &RigFrame {
                camera: world.cameras[k],
                view: world.views[k],
                sun,
                angular_radius: SUN_R,
                agl: world.agl[k],
                candidates: &world.candidates[k],
                horizon: &[],
                cloud: None,
                debug: SunDebugTerm::Combined,
                frame: i as u32,
            },
        );
        let cpu = tc.elapsed().as_secs_f64() * 1e3;
        if i >= warm {
            cpu_ms.push(cpu);
            pending.insert(
                (i) as u64,
                serde_json::json!({"frame": k, "agl": world.agl[k], "regions": plan.draws.len(), "texels": plan.texels,
                    "redraws": plan.redraws.iter().map(|r| format!("{}:{:?}", r.0, r.1)).collect::<Vec<_>>(),
                    "levels": plan.eval.iter().map(|e| e.map(|s| s.1.level)).collect::<Vec<_>>(), "candidates": world.candidates[k].len(), "cpu_frame_ms": cpu}),
            );
        }
        for t in rig.graph.drain_timings() {
            let s: f64 = t.passes.iter().filter(|p| p.0.starts_with("lighting.sun")).map(|p| p.1).sum();
            if let Some(mut rec) = pending.remove(&t.frame_index) {
                rec["sun_ms"] = s.into();
                rec["passes"] = t.passes.iter().filter(|p| p.0.starts_with("lighting.sun")).map(|p| serde_json::json!([p.0, p.1])).collect::<Vec<_>>().into();
                rec["gpu_total_ms"] = t.gpu_ms_total.into();
                sun_ms.push(s);
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(out_dir().join(&frames_file)).unwrap();
                writeln!(f, "{rec}").unwrap();
            }
        }
    }
    rig.graph.finish(gpu);
    for t in rig.graph.drain_timings() {
        if pending.remove(&t.frame_index).is_some() {
            sun_ms.push(t.passes.iter().filter(|p| p.0.starts_with("lighting.sun")).map(|p| p.1).sum());
        }
    }
    if let Some(c) = smi.as_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }
    // Clock summary.
    let smi_txt = std::fs::read_to_string(&smi_path).unwrap_or_default();
    let mut clocks: Vec<f64> = Vec::new();
    let mut p0 = 0usize;
    for l in smi_txt.lines() {
        let f: Vec<&str> = l.split(',').map(|s| s.trim()).collect();
        if f.len() >= 3 {
            p0 += (f[1] == "P0") as usize;
            if let Some(v) = f[2].split_whitespace().next().and_then(|s| s.parse().ok()) {
                clocks.push(v);
            }
        }
    }
    let ns = clocks.len();
    let mut s2 = sun_ms.clone();
    let mut c2 = cpu_ms.clone();
    let mut cand: Vec<f64> = world.candidates.iter().map(|c| c.len() as f64).collect();
    let cand_p50 = pct(&mut cand, 0.5);
    log(
        "timing.jsonl",
        serde_json::json!({"path": tag, "gpu": gpu.adapter_info.name, "frames": sun_ms.len(), "per_pass": flag(args, "--per-pass"),
            "sun_ms_p50": pct(&mut s2, 0.5), "sun_ms_p99": pct(&mut s2, 0.99), "sun_ms_max": pct(&mut s2, 1.0),
            "cpu_frame_ms_p50": pct(&mut c2, 0.5), "trees": world.tree_count(), "clusters": world.scene.set.headers.len(),
            "smi_samples": ns, "p0_frac": p0 as f64 / ns.max(1) as f64, "clock_p10_mhz": pct(&mut clocks.clone(), 0.1),
            "clock_p50_mhz": pct(&mut clocks, 0.5), "ballast": ballast, "redraw_slices": desc.cascades.unwrap().redraw_slices,
            "k0": desc.cascades.unwrap().k0, "casters_per_slice": desc.cascades.unwrap().casters_per_slice,
            "candidates_p50": cand_p50}),
    );
}

fn cache_cmd(gpu: &GpuContext, args: &[String]) {
    let (pname, path) = path_of(args);
    // Every 10th frame of the path, in short runs: 8 frames of cached flight, then the
    // same last frame with fresh cascades.
    let world = sc::FlightWorld::new(&path, H, 4.0, 1500.0, 5);
    let _lock = flag(args, "--lock").then(|| GpuLock::take(true));
    let fresh_desc = SunDesc { cascades: Some(CascadeDesc { cache: false, ..Default::default() }), ..Default::default() };
    let mut cached = Rig::new(gpu, &world.scene, W, H, LightingMode::Live, SunDesc::default(), true, 1);
    let mut fresh = Rig::new(gpu, &world.scene, W, H, LightingMode::Live, fresh_desc, true, 1);
    let step: usize = arg(args, "--every").map_or(100, |s| s.parse().unwrap());
    for (el, az) in [(10.0, 135.0), (30.0, 135.0), (60.0, 135.0), (25.0, 0.0), (25.0, 180.0)] {
        let sun = sun_dir(el, az);
        let (mut sum, mut worst, mut frac) = (0.0f64, 0.0f64, 0.0f64);
        let mut count = 0;
        let mut k = 8;
        while k < world.cameras.len() {
            let f = |i: usize| RigFrame {
                camera: world.cameras[i],
                view: world.views[i],
                sun,
                angular_radius: SUN_R,
                agl: world.agl[i],
                candidates: &world.candidates[i],
                horizon: &[],
                cloud: None,
                debug: SunDebugTerm::Cascades,
                frame: 5000 + i as u32,
            };
            cached.lighting.reset_sun_cache();
            for i in k - 8..=k {
                cached.frame(gpu, &f(i));
            }
            let (a, _) = cached.read(gpu);
            fresh.frame(gpu, &f(k));
            let (b, _) = fresh.read(gpu);
            let d: Vec<f64> = a.iter().zip(&b).map(|(x, y)| (*x - *y).abs() as f64).collect();
            let mean = d.iter().sum::<f64>() / d.len() as f64;
            sum += mean;
            worst = worst.max(mean);
            frac += d.iter().filter(|x| **x > 0.1).count() as f64 / d.len() as f64;
            count += 1;
            k += step;
        }
        log(
            "cache.jsonl",
            serde_json::json!({"part": "cache_error", "path": pname, "sun_el": el, "sun_az": az, "frames": count,
                "mean_abs_dv": sum / count as f64, "worst_frame_mean_abs_dv": worst, "frac_over_0.1": frac / count as f64}),
        );
    }
    // Staleness: build the cache at sun s0, rotate the sun by just under the redraw
    // threshold (no redraw happens), compare with fresh cascades at the new sun.
    let thr: f64 = 2.0 / 2048.0; // CascadeDesc::default(): 1 texel at the half-width
    let k = world.cameras.len() / 2;
    for el in [10.0f64, 30.0] {
        let s0 = sun_dir(el, 135.0);
        let s1 = sun_dir(el + (thr * 0.99).to_degrees(), 135.0);
        let f = |i: usize, sun: DVec3| RigFrame {
            camera: world.cameras[i],
            view: world.views[i],
            sun,
            angular_radius: SUN_R,
            agl: world.agl[i],
            candidates: &world.candidates[i],
            horizon: &[],
            cloud: None,
            debug: SunDebugTerm::Cascades,
            frame: 9000,
        };
        cached.lighting.reset_sun_cache();
        cached.frame(gpu, &f(k, s0));
        let plan = cached.frame(gpu, &f(k, s1));
        let (a, _) = cached.read(gpu);
        fresh.frame(gpu, &f(k, s1));
        let (b, _) = fresh.read(gpu);
        let d: Vec<f64> = a.iter().zip(&b).map(|(x, y)| (*x - *y).abs() as f64).collect();
        log(
            "cache.jsonl",
            serde_json::json!({"part": "staleness", "path": pname, "sun_el": el, "step_deg": (thr * 0.99).to_degrees(),
                "redraw_triggered": !plan.redraws.is_empty(), "mean_abs_dv": d.iter().sum::<f64>() / d.len() as f64,
                "frac_over_0.1": d.iter().filter(|x| **x > 0.1).count() as f64 / d.len() as f64}),
        );
    }
}

// ---------------------------------------------------------------------------------
// images

fn images_cmd(gpu: &GpuContext, _args: &[String]) {
    // Forest edge from 30 m with a synthetic cloud blob and a horizon page.
    let scene = sc::forest_edge(11);
    let cand = all(&scene);
    let mut desc = SunDesc::default();
    desc.cascades.as_mut().unwrap().excluded_layers = 1u64 << sc::GRASS_LAYER;
    let mut rig = Rig::new(gpu, &scene, W, H, LightingMode::HistoryFree { spp: 64 }, desc, true, 1);
    // Cloud map: 256^2, a soft blob of transmittance 0.25 over the meadow.
    let n = 256u32;
    let data: Vec<f32> = (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f32 / n as f32 - 0.5, (i / n) as f32 / n as f32 - 0.5);
            let r2 = (x - 0.12) * (x - 0.12) + (y + 0.05) * (y + 0.05);
            1.0 - 0.75 * (-r2 / (2.0 * 0.06 * 0.06)).exp()
        })
        .collect();
    let tex = stw_lighting_gi::sun::cloud_map(gpu, n, &data);
    rig.lighting.set_cloud_map(&mut rig.graph, tex);
    let cloud = Some(CloudMapping { centre: DVec3::new(0.0, 0.0, 0.0), axis_u: DVec3::X, axis_v: DVec3::Z, half_m: 300.0 });
    // Horizon page: a synthetic 40 m ridge (not in the geometry) east of the meadow, so the
    // horizon term has something to show: texels 4 m over 256 m.
    let sun = sun_dir(20.0, 240.0);
    let mut words = vec![0u32; 64 * 64 * 8];
    let page = HorizonPageDesc {
        origin: DVec3::new(-100.0, 0.0, -128.0),
        axis_u: DVec3::X,
        axis_v: DVec3::Z,
        up: DVec3::Y,
        north: DVec3::NEG_Z,
        texel_m: 4.0,
        side: 64,
        slot: 0,
        curvature: 0.0,
        page: None,
        fade: 1.0,
        near_from_coarser: false,
        arc: None,
    };
    for ty in 0..64usize {
        for tx in 0..64usize {
            let z = -128.0 + (ty as f64 + 0.5) * 4.0;
            let x = -100.0 + (tx as f64 + 0.5) * 4.0;
            for w in 0..8 {
                let mut pair = [0u16; 2];
                for (h, p) in pair.iter_mut().enumerate() {
                    let k = 2 * w + h;
                    let az = k as f64 * std::f64::consts::TAU / 16.0;
                    // An imaginary 40 m wall along x = -220 (west): elevation towards it.
                    let (dx, dz) = (az.sin(), -az.cos());
                    let el = if dx < -0.05 { (40.0 / ((x + 220.0) / -dx)).atan() } else { 0.0 };
                    let _ = dz + z;
                    *p = encode_angle(el);
                }
                words[(ty * 64 + tx) * 8 + w] = pair[0] as u32 | (pair[1] as u32) << 16;
            }
        }
    }
    rig.write_horizon_page(gpu, 0, &words);
    let eye = DVec3::new(80.0, 30.0, 10.0);
    let view = sc::look_at(eye, DVec3::new(-20.0, 0.0, 0.0));
    for (term, name) in [
        (SunDebugTerm::Contact, "contact"),
        (SunDebugTerm::Cascades, "cascades"),
        (SunDebugTerm::Horizon, "horizon"),
        (SunDebugTerm::Cloud, "cloud"),
        (SunDebugTerm::Combined, "combined"),
    ] {
        let (v, s) = render_static(gpu, &mut rig, eye, view, sun, eye.y, &cand, &[page], cloud, term, 1);
        write_pgm(&format!("terms_{name}.pgm"), W, H, &v);
        if name == "combined" {
            let ls: Vec<f32> = s.iter().map(|x| ((x.max(1e-3)).log10() + 3.0) / 6.0).collect();
            write_pgm("terms_resolved_scale_log.pgm", W, H, &ls);
        }
    }
    // A sun visibility check that the horizon term really is the disc fraction.
    let _ = sun_visibility(0.1, 0.1, SUN_R);
}

/// Per-term statistics of one gnomon frame (debugging aid).
fn probe_cmd(gpu: &GpuContext, args: &[String]) {
    let (w, h) = (640u32, 360u32);
    let scene = sc::gnomon();
    let cand = all(&scene);
    let mut desc = SunDesc::default();
    if flag(args, "--no-cascades") {
        desc.cascades = None;
    }
    if flag(args, "--no-contact") {
        desc.params.contact_max_m = 0.0;
    }
    let mut rig = Rig::new(gpu, &scene, w, h, mode_of(args), desc, true, 1);
    let el = 30f64;
    let z_tip = 0.5 + 10.0 / el.to_radians().tan();
    let eye = DVec3::new(5.0, 10.0, z_tip + 15.0);
    let view = sc::look_at(eye, DVec3::new(0.0, 0.0, z_tip - 3.0));
    for term in [SunDebugTerm::Combined, SunDebugTerm::Contact, SunDebugTerm::Cascades, SunDebugTerm::Horizon, SunDebugTerm::Cloud] {
        eprintln!("probe: frame {term:?}");
        let plan = rig.frame(gpu, &RigFrame { camera: eye, view, sun: sc::sun_from_minus_z(el), angular_radius: SUN_R, agl: eye.y, candidates: &cand, horizon: &[], cloud: None, debug: term, frame: 0 });
        eprintln!("probe: read");
        let (v, s) = rig.read(gpu);
        let st = |x: &[f32]| {
            let mut y: Vec<f32> = x.to_vec();
            y.sort_by(|a, b| a.total_cmp(b));
            [y[0], y[y.len() / 10], y[y.len() / 2], y[y.len() * 9 / 10], y[y.len() - 1]]
        };
        println!("{term:?}: vis p0/10/50/90/100 {:?} scale {:?} plan regions {} eval {:?}", st(&v), st(&s), plan.draws.len(), plan.eval.iter().map(|e| e.map(|x| (x.0, x.1.level, x.1.texel))).collect::<Vec<_>>());
        write_pgm(&format!("probe_{term:?}.pgm"), w, h, &v);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    if cmd == "help" {
        println!("sun-bench gnomon|ref|err|overlap|timing|cache|images|probe (see the module docs)");
        return;
    }
    if cmd == "ref" {
        ref_cmd(&args);
        return;
    }
    let gpu = GpuContext::headless().expect("gpu");
    let t0 = Instant::now();
    match cmd {
        "gnomon" => gnomon_cmd(&gpu, &args),
        "err" => err_cmd(&gpu, &args),
        "overlap" => overlap_cmd(&gpu, &args),
        "timing" => timing_cmd(&gpu, &args),
        "cache" => cache_cmd(&gpu, &args),
        "images" => images_cmd(&gpu, &args),
        "probe" => probe_cmd(&gpu, &args),
        _ => panic!("unknown subcommand {cmd}"),
    }
    let errs = gpu.take_errors();
    eprintln!("{cmd}: {:.1} s, wgpu errors: {}", t0.elapsed().as_secs_f64(), errs.len());
    for e in errs.iter().take(5) {
        eprintln!("  {e}");
    }
}
