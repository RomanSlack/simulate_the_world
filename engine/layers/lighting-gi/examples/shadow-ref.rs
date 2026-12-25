//! CPU reference for mountain cast shadows seen from the valley (lighting-gi-0014).
//! Evaluation only: never part of the engine.
//!
//! ```text
//! cargo run --release -p stw-lighting-gi --example shadow-ref -- DUMP_STEM [--stride S] [--rows Y0:Y1] [--min-dist M]
//!     [--ss N] [--fp-level K] [--occ] [--suffix S] [--sectors] [--far-level L --far-from M] [--emulate LP]
//! ```
//! `--ss N`: footprint-filtered truth, the mean over N x N receivers in the pixel; plane 3
//! then holds the mean of max(n.l, 0) x V over them (n of the finest data).
//! Attribution variants (lighting-gi-0014): `--sectors` (16-sector azimuth interpolation),
//! `--far-level`/`--far-from` (area-mean heights beyond a distance), `--emulate LP` (the
//! engine's representation at clipmap page level LP: near march on the footprint data level,
//! far horizon bilinear over texel observers). The output goes to `STEM.ref{suffix}.f32`.
//! `DUMP_STEM` is a shot written with `STW_DUMP_LIGHT` (apps/stw): `STEM.view.json` (camera
//! ECEF, relative-to-eye view-projection, key-light direction) and `STEM.depth.f32`. For
//! every `stride`-th pixel farther than `--min-dist` (default 2 km) the receiver is the
//! engine's depth position moved onto the finest data surface (terrain's own `eval` of the
//! deepest page, lidar where present, no refinement octaves), raised 0.3 m. Its sun
//! visibility is the limb-darkened 0.53 deg disc above the f64 horizon in the sun's
//! azimuth (`horizon::elevation`: curvature and refraction), marched from 1 m to 60 km
//! (steps 0.5 m, then 0.1% of the distance), stopping once the disc is fully hidden.
//! Also written per pixel: n.l of the data surface at three levels (the footprint level
//! and 2 and 4 finer, the finer ones averaged over a 4 x 4 grid inside the pixel's
//! footprint on the ground), the render-minus-data height and the distance.
//!
//! Output `STEM.ref.f32`: 6 planes of w x h f32 (NaN where not computed):
//! V_ref, n.l at the footprint level, mean n.l 2 levels finer, mean n.l 4 levels finer,
//! h_render - h_data (m) (with `--occ`: distance of the highest horizon sample), distance (m).

use glam::{DMat4, DVec3, DVec4};
use rayon::prelude::*;
use stw_lighting_gi::horizon::{R0, REFRACTION_K, euler_radius, sun_visibility};
use stw_planet_shape::{WGS84, ecef_to_geodetic, enu_basis, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;

/// June 25 Sun: 959.63 arcsec at 1 AU over 1.0166 AU.
const SUN_RADIUS: f64 = 944.0 / 3600.0 * std::f64::consts::PI / 180.0;

fn data_height(t: &Terrain, n: DVec3, level: u8) -> (f64, DVec3) {
    let (k, frac) = normal_to_key(n, 32);
    t.height_at_key(k.face, k.i as u64, k.j as u64, frac, level)
}

/// Horizon march toward azimuth `az` from (n_obs, h_obs); returns the sun visibility of a
/// disc at elevation `sun_el`, stopping early once the disc is fully covered.
/// Attribution variants (`--far-level L`: heights beyond `far_from` metres from data level
/// L, the area-mean level of a horizon page; `--sectors`: the horizon in the sun's azimuth
/// is the linear interpolation of the horizons at the two bracketing 22.5 deg sectors).
#[derive(Clone, Copy)]
struct Variant {
    far_level: u8,
    far_from: f64,
    sectors: bool,
    /// data level of the receivers and occluders (23: the finest; `--fp-level K`: the
    /// pixel's footprint level + K, the geometry a pixel-resolved method can see)
    level: u8,
}

fn horizon(t: &Terrain, n_obs: DVec3, h_obs: f64, az: f64, stop: f64, va: Variant) -> f64 {
    horizon_range(t, n_obs, h_obs, az, stop, va, 1.0, 60_000.0, va.level)
}

#[allow(clippy::too_many_arguments)]
fn horizon_range(t: &Terrain, n_obs: DVec3, h_obs: f64, az: f64, stop: f64, va: Variant, r0: f64, r1: f64, level: u8) -> f64 {
    let enu = enu_basis(n_obs);
    let tdir = enu.x_axis * az.sin() + enu.y_axis * az.cos();
    let lat = n_obs.z.atan2(n_obs.x.hypot(n_obs.y));
    let r = euler_radius(lat, az);
    let po = WGS84.point_from_normal(n_obs, h_obs);
    let mut best = -std::f64::consts::FRAC_PI_2;
    let mut d = r0;
    while d <= r1 {
        let th = d / r;
        let n = n_obs * th.cos() + tdir * th.sin();
        let (h, _) = data_height(t, n, if d > va.far_from { va.far_level } else { level });
        let v = WGS84.point_from_normal(n, h) - po;
        let vu = v.dot(n_obs);
        let vh = (v - n_obs * vu).length();
        let e = vu.atan2(vh) + REFRACTION_K * vh / (2.0 * R0);
        if e > best {
            best = e;
            OCC_D.set(d);
        }
        if best >= stop {
            return best;
        }
        d += (1e-3 * d).max(0.5);
    }
    best
}

thread_local! {
    /// Distance (m) of the highest horizon sample of the last march (`--occ`).
    static OCC_D: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NAN) };
}

/// The engine's representation at clipmap page level `lp` (`--emulate LP`): near march from
/// the receiver on the data level whose cell is at least one footprint (at most 4 below
/// `lp`), from max(cell, footprint) to 4.4 page texels; far horizon from r_h = 4 texels,
/// bilinear over the 4 nearest texel observers (texel centre at the level-`lp` height).
fn sun_vis_emulated(t: &Terrain, n: DVec3, az: f64, sun_el: f64, lp: u8, foot: f64) -> f64 {
    let va = Variant { far_level: 23, far_from: f64::INFINITY, sectors: false, level: 23 };
    let cell = 1.19 * (1u64 << (23 - lp)) as f64;
    let nlev = (cell / foot).log2().floor().clamp(0.0, 4.0) as u8;
    let ln = (lp + nlev).min(23);
    let cn = 1.19 * (1u64 << (23 - ln)) as f64;
    let (h0, _) = data_height(t, n, ln);
    let near = horizon_range(t, n, h0, az, f64::INFINITY, va, cn.max(foot), 4.4 * cell, ln);
    let (k, frac) = normal_to_key(n, 32);
    let sh = 32 - lp as u32;
    let unit = (1u64 << sh) as f64;
    let x = (k.i as f64 + frac.x) / unit - 0.5;
    let y = (k.j as f64 + frac.y) / unit - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut far = 0.0;
    for (dx, dy, w) in [(0.0, 0.0, (1.0 - fx) * (1.0 - fy)), (1.0, 0.0, fx * (1.0 - fy)), (0.0, 1.0, (1.0 - fx) * fy), (1.0, 1.0, fx * fy)] {
        let ti = ((x0 + dx) * unit + unit / 2.0) as u64;
        let tj = ((y0 + dy) * unit + unit / 2.0) as u64;
        let nt = stw_planet_shape::finest_to_normal(k.face, ti, tj);
        let (ht, _) = data_height(t, nt, lp);
        far += w * horizon_range(t, nt, ht, az, f64::INFINITY, va, 4.0 * cell, 60_000.0, lp);
    }
    sun_visibility(sun_el, near.max(far), SUN_RADIUS)
}

fn sun_vis_variant(t: &Terrain, n_obs: DVec3, h_obs: f64, az: f64, sun_el: f64, va: Variant) -> f64 {
    let hz = if va.sectors {
        let sec = std::f64::consts::TAU / 16.0;
        let x = az.rem_euclid(std::f64::consts::TAU) / sec;
        let k = x.floor();
        let f = x - k;
        let a = horizon(t, n_obs, h_obs, k * sec, f64::INFINITY, va);
        let b = horizon(t, n_obs, h_obs, (k + 1.0) * sec, f64::INFINITY, va);
        a * (1.0 - f) + b * f
    } else {
        horizon(t, n_obs, h_obs, az, sun_el + SUN_RADIUS, va)
    };
    sun_visibility(sun_el, hz, SUN_RADIUS)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let stem = args.get(1).expect("DUMP_STEM").clone();
    let val = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let stride: usize = val("--stride").map_or(1, |s| s.parse().unwrap());
    let min_dist: f64 = val("--min-dist").map_or(2_000.0, |s| s.parse().unwrap());
    let va = Variant {
        far_level: val("--far-level").map_or(23, |s| s.parse().unwrap()),
        far_from: val("--far-from").map_or(0.0, |s| s.parse().unwrap()),
        sectors: args.iter().any(|a| a == "--sectors"),
        level: 23,
    };
    let suffix = val("--suffix").unwrap_or_default();
    let fp_level: Option<u8> = val("--fp-level").map(|s| s.parse().unwrap());
    let ss: usize = val("--ss").map_or(1, |s| s.parse().unwrap());
    let occ = args.iter().any(|a| a == "--occ");
    let emulate: Option<u8> = val("--emulate").map(|s| s.parse().unwrap());
    let view: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{stem}.view.json")).unwrap()).unwrap();
    let (w, h) = (view["w"].as_u64().unwrap() as usize, view["h"].as_u64().unwrap() as usize);
    let (y0, y1) = val("--rows").map_or((0, h), |s| {
        let (a, b) = s.split_once(':').unwrap();
        (a.parse().unwrap(), b.parse().unwrap())
    });
    let f = |k: &str| -> Vec<f64> { view[k].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    let cam = DVec3::from_slice(&f("camera_ecef"));
    let sun = DVec3::from_slice(&f("sun_dir")).normalize();
    let vp: [f64; 16] = f("view_proj_rte_cols").try_into().unwrap();
    let inv = DMat4::from_cols_array(&vp).inverse();
    let depth: Vec<f32> = std::fs::read(format!("{stem}.depth.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(depth.len(), w * h);
    let t = Terrain::open_default().expect("terrain pages");
    let unproject = |x: f64, y: f64, d: f64| -> DVec3 {
        let ndc = DVec4::new(x / w as f64 * 2.0 - 1.0, 1.0 - y / h as f64 * 2.0, d, 1.0);
        let p = inv * ndc;
        p.truncate() / p.w
    };
    // pixel angle (rad): vertical extent of one pixel at the centre
    let px_angle = (unproject(w as f64 / 2.0, h as f64 / 2.0 + 0.5, 1.0).normalize().angle_between(unproject(w as f64 / 2.0, h as f64 / 2.0 - 0.5, 1.0).normalize())).abs();
    let pixels: Vec<(usize, usize)> = (y0..y1).step_by(stride).flat_map(|y| (0..w).step_by(stride).map(move |x| (x, y))).collect();
    let t0 = std::time::Instant::now();
    let res: Vec<[f32; 6]> = pixels
        .par_iter()
        .map(|&(x, y)| {
            let d = depth[y * w + x] as f64;
            let nan = [f32::NAN; 6];
            if d <= 0.0 {
                return nan;
            }
            let rel = unproject(x as f64 + 0.5, y as f64 + 0.5, d);
            let dist = rel.length();
            if dist < min_dist {
                return nan;
            }
            let p = cam + rel;
            let (lat, lon, h_r) = ecef_to_geodetic(p);
            let n = normal_from_geodetic(lat, lon);
            let (h_d, _) = data_height(&t, n, 23);
            let enu = enu_basis(n);
            let (se, sn, su) = (sun.dot(enu.x_axis), sun.dot(enu.y_axis), sun.dot(enu.z_axis));
            let az = se.atan2(sn);
            let el = su.clamp(-1.0, 1.0).asin();
            // footprint level: data cell about one pixel footprint (cell at level L about
            // 2^(23 - L) x 1.19 m here)
            let fp = dist * px_angle;
            let lf = (23.0 - (fp / 1.19).log2().max(0.0)).round().clamp(10.0, 23.0) as u8;
            let (_, nf) = data_height(&t, n, lf);
            let mut va = va;
            if let Some(k) = fp_level {
                va.level = (lf + k).min(23);
                va.far_level = va.level;
            }
            // `--ss N`: mean over N x N receivers inside the pixel's footprint (rays to the
            // plane through p with the footprint-level normal), the footprint-filtered truth
            // with `--ss`: mean of max(n.l, 0) x V over the receivers (the direct light the
            // footprint gets, attached and cast shadow together), written to plane 3
            let mut lit_acc = f64::NAN;
            let v = match emulate {
                Some(lp) => sun_vis_emulated(&t, n, az, el, lp, fp),
                None if ss > 1 => {
                    let mut acc = 0.0;
                    lit_acc = 0.0;
                    for sy in 0..ss {
                        for sx in 0..ss {
                            let r = unproject(x as f64 + (sx as f64 + 0.5) / ss as f64, y as f64 + (sy as f64 + 0.5) / ss as f64, 1.0).normalize();
                            let den = r.dot(nf);
                            let q = if den.abs() > 1e-6 { cam + r * (rel.dot(nf) / den) } else { p };
                            let (la, lo, _) = ecef_to_geodetic(q);
                            let nq = normal_from_geodetic(la, lo);
                            let (hq, nn) = data_height(&t, nq, va.level);
                            let vq = sun_vis_variant(&t, nq, hq + 0.3, az, el, va);
                            acc += vq;
                            lit_acc += nn.dot(sun).max(0.0) * vq;
                        }
                    }
                    lit_acc /= (ss * ss) as f64;
                    acc / (ss * ss) as f64
                }
                None => sun_vis_variant(&t, n, data_height(&t, n, va.level).0 + 0.3, az, el, va),
            };
            // finer levels: mean n.l over a 4 x 4 grid of the pixel's footprint, rays cast to
            // the plane through p with the footprint-level normal
            let mean_nl = |lv: u8| -> f64 {
                let mut acc = 0.0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let r = unproject(x as f64 + (sx as f64 + 0.5) / 4.0, y as f64 + (sy as f64 + 0.5) / 4.0, 1.0).normalize();
                        let den = r.dot(nf);
                        let q = if den.abs() > 1e-6 { cam + r * (rel.dot(nf) / den) } else { p };
                        let (la, lo, _) = ecef_to_geodetic(q);
                        let (_, nq) = data_height(&t, normal_from_geodetic(la, lo), lv);
                        acc += nq.dot(sun).max(0.0);
                    }
                }
                acc / 16.0
            };
            [v as f32, nf.dot(sun).max(0.0) as f32, mean_nl((lf + 2).min(23)) as f32, if lit_acc.is_nan() { mean_nl((lf + 4).min(23)) as f32 } else { lit_acc as f32 }, if occ { OCC_D.get() as f32 } else { (h_r - h_d) as f32 }, dist as f32]
        })
        .collect();
    eprintln!("shadow-ref: {} pixels in {:.1} s (px angle {:.3e} rad)", pixels.len(), t0.elapsed().as_secs_f64(), px_angle);
    let mut planes = vec![f32::NAN; 6 * w * h];
    for (&(x, y), r) in pixels.iter().zip(&res) {
        for (k, v) in r.iter().enumerate() {
            planes[k * w * h + y * w + x] = *v;
        }
    }
    let bytes: Vec<u8> = planes.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(format!("{stem}.ref{suffix}.f32"), bytes).unwrap();
}
