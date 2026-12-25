//! Sunrise in the Salt Lake Valley from the engine's CPU code (lane hour-0630). Evaluation
//! only: never part of the engine.
//!
//! ```text
//! cargo run --release -p stw-lighting-gi --example sunrise -- [stands|edge|sectors|air ...]
//! ```
//! `stands`: sun height (celestial, refracted), terrain horizon and beam at each review stand.
//! `edge`: the mountain shadow on the valley floor, exact horizon against the 16 sectors of
//! `light.horizon_pages`. `air`: skylight and haze at the valley stand, with all air sunlit
//! (the engine) and with the air below the crest's shadow plane unlit.
//! Times are MDT on 15 July 2026.

use std::f64::consts::PI;

use glam::DVec3;
use rayon::prelude::*;
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::{AtmosphereParams, sun_irradiance_at};
use stw_celestial::spectral::rec709_to_photometric;
use stw_celestial::time::{EarthOrientation, Tt};
use stw_celestial::{SkyState, az_el};
use stw_lighting_gi::horizon::{SECTORS, elevation, euler_radius, interp_sectors, sector_azimuth, sun_visibility};
use stw_lighting_gi::sun::refraction;
use stw_planet_shape::{WGS84, enu_basis, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;

/// Review stands: name, lat, lon, eye above the ground (m).
const STANDS: [(&str, f64, f64, f64); 4] = [
    ("vv014", 40.684627, -111.79797, 5.0),
    ("vv001", 40.604731, -111.93496, 1.7),
    ("owner", 40.701214, -111.858794, 1.7),
    ("olympus-air", 40.6560, -111.7900, 300.0),
];
/// Aerosol of `natural_present_slc_clean_summer`, which `stw --stand` uses.
const CLEAR_SUMMER_AOD: f32 = 0.05;

/// `min` minutes after midnight MDT, 15 July 2026.
fn sky(min: f64) -> SkyState {
    let tt = Tt::from_utc(2026, 7, 15, 6, 0, min * 60.0);
    SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).unwrap()
}

fn hhmm(min: f64) -> String {
    format!("{:02}:{:04.1}", (min / 60.0) as u32, min % 60.0)
}

fn height(t: &Terrain, n: DVec3, level: u8) -> f64 {
    let (k, frac) = normal_to_key(n, 32);
    t.height_at_key(k.face, k.i as u64, k.j as u64, frac, level).0
}

/// Horizon elevation along `az` (as `horizon_ref`, coarser data with distance) and the
/// distance of the point that makes it.
fn horizon(t: &Terrain, n_obs: DVec3, h_obs: f64, az: f64, r0: f64) -> (f64, f64) {
    let enu = enu_basis(n_obs);
    let dir = enu.x_axis * az.sin() + enu.y_axis * az.cos();
    let r = euler_radius(n_obs.z.atan2(n_obs.x.hypot(n_obs.y)), az);
    let po = WGS84.point_from_normal(n_obs, h_obs);
    let (mut best, mut at, mut d) = (-0.5 * PI, 0.0, r0);
    while d < 120_000.0 {
        let n = n_obs * (d / r).cos() + dir * (d / r).sin();
        let level = if d < 4_000.0 { 20 } else { 18 };
        let e = elevation(WGS84.point_from_normal(n, height(t, n, level)) - po, n_obs);
        if e > best {
            (best, at) = (e, d);
        }
        d += (0.002 * d).max(5.0);
    }
    (best, at)
}

/// Sun azimuth, geometric and refracted elevation, angular radius at a point.
fn sun_at(s: &SkyState, lat: f64, lon: f64, h: f64) -> (f64, f64, f64, f64) {
    let p = WGS84.point_from_normal(normal_from_geodetic(lat, lon), h);
    let (az, el) = az_el(lat, lon, p, s.sun.pos_ecef);
    (az, el, el + refraction(el, h), s.sun_angular_radius(p))
}

/// The minute after 05:30 when the disc has risen to `y` radii above the terrain.
fn clears(t: &Terrain, lat: f64, lon: f64, h: f64, y: f64) -> f64 {
    let n = normal_from_geodetic(lat, lon);
    let up = |m: f64| {
        let (az, _, el, r) = sun_at(&sky(m), lat, lon, h);
        (el - horizon(t, n, h, az, 5.0).0) / r > y
    };
    // the first minute above, then bisect to a second
    let mut m = 330.0;
    while !up(m) {
        m += 1.0;
    }
    let (mut a, mut b) = (m - 1.0, m);
    for _ in 0..6 {
        let c = 0.5 * (a + b);
        if up(c) { b = c } else { a = c }
    }
    b
}

fn stands(t: &Terrain) {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    for (name, lat, lon, eye) in STANDS {
        let (lat, lon) = (lat.to_radians(), lon.to_radians());
        let n = normal_from_geodetic(lat, lon);
        let h = height(t, n, 20) + eye;
        let c: Vec<String> = [-1.0, 0.0, 1.0].map(|y| hhmm(clears(t, lat, lon, h, y))).to_vec();
        println!("\n{name}: eye {h:.0} m (ellipsoid). Sun over the terrain: first limb {}, centre {}, full disc {}", c[0], c[1], c[2]);
        println!("MDT    az     el_geo  el_app  horizon  at_km  seen | beam W/m2 r g b, r/g b/g, klx normal, klx level");
        for m in (360..=480).step_by(10) {
            let s = sky(m as f64);
            let (az, el, app, r) = sun_at(&s, lat, lon, h);
            let (hz, d) = horizon(t, n, h, az, 5.0);
            let q = p.bottom_radius_m as f64 + h - 1300.0 + 15.0; // geoid is about 15 m below the ellipsoid here
            let e = sun_irradiance_at([0.0, 0.0, q], [el.cos(), 0.0, el.sin()], s.sun_irradiance_toa, &p).map(f64::from);
            let lx = rec709_to_photometric(e) / 1e3;
            println!(
                "{} {:6.2} {:6.2} {:7.2} {:7.2} {:7.1} {:5.2} | {:6.1} {:6.1} {:6.1}  {:5.2} {:5.2} {:6.2} {:6.2}",
                hhmm(m as f64), az.to_degrees(), el.to_degrees(), app.to_degrees(), hz.to_degrees(), d / 1e3, sun_visibility(app, hz, r),
                e[0], e[1], e[2], e[0] / e[1], e[2] / e[1], lx, lx * app.sin().max(0.0)
            );
        }
    }
    println!("\nfirst sun on the western crest (first limb):");
    for (name, lat, lon) in [("Farnsworth Peak", 40.6592f64, -112.2019f64), ("Kessler Peak, Oquirrh", 40.6147, -112.2205), ("Antelope Island, Frary Peak", 40.9950, -112.2030)] {
        let n = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        println!("  {name}: {}", hhmm(clears(t, lat.to_radians(), lon.to_radians(), height(t, n, 20) + 1.7, -1.0)));
    }
}

fn edge(t: &Terrain) {
    // A 750 m grid over the valley floor (below 1,500 m).
    let mut pts = Vec::new();
    for j in 0..42 {
        for i in 0..34 {
            let (lat, lon) = ((40.48 + 0.00675 * j as f64).to_radians(), (-112.08 + 0.0089 * i as f64).to_radians());
            let n = normal_from_geodetic(lat, lon);
            let h = height(t, n, 18);
            if h < 1500.0 {
                pts.push((lat, lon, n, h));
            }
        }
    }
    // The four sectors the sun passes between 45 and 112.5 deg, per point.
    let sec: Vec<[f64; SECTORS]> = pts.par_iter().map(|&(_, _, n, h)| {
        let mut a = [0.0; SECTORS];
        for (k, a) in a.iter_mut().enumerate().take(6).skip(2) {
            *a = horizon(t, n, h, sector_azimuth(k), 200.0).0;
        }
        a
    }).collect();
    println!("\nvalley floor below 1,500 m, {} points: share in direct sun, exact and with 16 sectors", pts.len());
    println!("MDT    lit    lit_16  wrong_side | horizon error deg: mean, rms, p95 abs; as time: rms min");
    for m in (370..=470).step_by(10) {
        let s = sky(m as f64);
        let q: Vec<(f64, f64, f64)> = pts.par_iter().zip(&sec).map(|(&(lat, lon, n, h), a)| {
            let (az, _, app, r) = sun_at(&s, lat, lon, h);
            let hz = horizon(t, n, h, az, 200.0).0;
            let h16 = interp_sectors(a, az);
            (sun_visibility(app, hz, r), sun_visibility(app, h16, r), (h16 - hz).to_degrees())
        }).collect();
        let k = q.len() as f64;
        let mean = |f: &dyn Fn(&(f64, f64, f64)) -> f64| q.iter().map(f).sum::<f64>() / k;
        let mut e: Vec<f64> = q.iter().map(|x| x.2.abs()).collect();
        e.sort_by(f64::total_cmp);
        let rms = mean(&|x| x.2 * x.2).sqrt();
        println!("{} {:6.3} {:6.3} {:6.3} | {:6.3} {:6.3} {:6.3}; {:5.1}", hhmm(m as f64), mean(&|x| x.0), mean(&|x| x.1), mean(&|x| (x.0 - x.1).abs()), mean(&|x| x.2), rms, e[(0.95 * k) as usize], rms / 0.187);
    }
    println!("\neastern edge of the sunlit floor along a parallel (100 m steps from the west; every change shadow/sun), exact | 16 sectors, km east of 112.05 W");
    for lat_d in [40.6047f64, 40.6600, 40.7012] {
        println!("lat {lat_d}");
        let row: Vec<_> = (0..200).into_par_iter().map(|i| {
            let (lat, lon) = (lat_d.to_radians(), (-112.05 + i as f64 * 100.0 / (111_320.0 * lat_d.to_radians().cos())).to_radians());
            let n = normal_from_geodetic(lat, lon);
            let h = height(t, n, 18);
            let mut a = [0.0; SECTORS];
            for (k, a) in a.iter_mut().enumerate().take(6).skip(2) {
                *a = horizon(t, n, h, sector_azimuth(k), 200.0).0;
            }
            (lat, lon, n, h, a)
        }).collect();
        for m in (370..=460).step_by(5) {
            let s = sky(m as f64);
            let v: Vec<(bool, bool)> = row.par_iter().map(|&(lat, lon, n, h, a)| {
                let (az, _, app, r) = sun_at(&s, lat, lon, h);
                (sun_visibility(app, horizon(t, n, h, az, 200.0).0, r) > 0.5, sun_visibility(app, interp_sectors(&a, az), r) > 0.5)
            }).collect();
            let flips = |f: &dyn Fn(&(bool, bool)) -> bool| -> String {
                let l: Vec<bool> = v.iter().map(f).collect();
                let c: Vec<String> = (1..l.len()).filter(|&i| l[i] != l[i - 1]).map(|i| format!("{}{:.1}", if l[i] { "+" } else { "-" }, i as f64 * 0.1)).collect();
                format!("{}{}", if l[0] { "sun " } else { "shade " }, c.join(" "))
            };
            println!("  {}  {} | {}", hhmm(m as f64), flips(&|x| x.0), flips(&|x| x.1));
        }
    }
}

/// The same floor with other sector counts, by sun azimuth: morning, and the evening when the
/// Oquirrh Mountains cast the shadow.
fn sectors(t: &Terrain) {
    let mut pts = Vec::new();
    for j in 0..32 {
        for i in 0..26 {
            let (lat, lon) = ((40.48 + 0.0089 * j as f64).to_radians(), (-112.08 + 0.0116 * i as f64).to_radians());
            let n = normal_from_geodetic(lat, lon);
            let h = height(t, n, 18);
            if h < 1500.0 {
                pts.push((lat, lon, n, h));
            }
        }
    }
    const N: [usize; 5] = [16, 24, 32, 64, 256];
    println!("\nsector count, {} points: sunlit share, then mean |visibility error| and rms horizon error (deg) for {N:?} sectors", pts.len());
    for m in [380, 390, 400, 410, 440, 1200, 1210, 1220, 1230, 1240] {
        let s = sky(m as f64);
        let q: Vec<(f64, [(f64, f64); 5])> = pts.par_iter().map(|&(lat, lon, n, h)| {
            let (az, _, app, r) = sun_at(&s, lat, lon, h);
            let hz = horizon(t, n, h, az, 200.0).0;
            let v = sun_visibility(app, hz, r);
            (v, N.map(|c| {
                let w = 2.0 * PI / c as f64;
                let (k, f) = ((az / w).floor(), (az / w).fract());
                let e = horizon(t, n, h, k * w, 200.0).0 * (1.0 - f) + horizon(t, n, h, (k + 1.0) * w, 200.0).0 * f;
                ((sun_visibility(app, e, r) - v).abs(), (e - hz).to_degrees())
            }))
        }).collect();
        let k = q.len() as f64;
        let c: Vec<String> = (0..5).map(|i| format!("{:.3} {:.2}", q.iter().map(|x| x.1[i].0).sum::<f64>() / k, (q.iter().map(|x| x.1[i].1.powi(2)).sum::<f64>() / k).sqrt())).collect();
        let (az, _, app, _) = sun_at(&s, 0.7105, -1.9535, 1300.0);
        println!("{} az {:5.1} el {:4.1} lit {:.3} | {}", hhmm(m as f64), az.to_degrees(), app.to_degrees(), q.iter().map(|x| x.0).sum::<f64>() / k, c.join(" | "));
    }
}

fn air(t: &Terrain) {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let mut m = Model::new(&p);
    m.albedo = [0.15; 3];
    let tr = build_transmittance_lut(&p, 512, 128, 500);
    let (ms, ms_a) = build_multiscatter_lut(&p, &tr, 32, 32, 8, 20);
    let luts = Luts { transmittance: tr, multiscatter: ms, multiscatter_albedo: ms_a };
    let (name, lat, lon, eye) = STANDS[1];
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    let n = normal_from_geodetic(lat, lon);
    let h = height(t, n, 20) + eye;
    let hz: Vec<f64> = (0..72).into_par_iter().map(|k| horizon(t, n, h, k as f64 * PI / 36.0, 5.0).0).collect();
    let q = [0.0, 0.0, p.bottom_radius_m as f64 + (h + 15.0 - 1300.0).max(2.0)];
    println!("\n{name}: light of the clear sky (AOD {CLEAR_SUMMER_AOD}), all air sunlit as in the engine's sky");
    println!("MDT   el_app | sky W/m2 r g b level, klx | over the terrain, share | beam level klx, sky/total | zenith cd/m2, r/g b/g | to sun 10 deg up | away 10 deg up | EV100 shade, sun");
    for min in [370, 380, 390, 400, 410, 420, 430, 440, 450] {
        let s = sky(min as f64);
        let (az, el, app, _) = sun_at(&s, lat, lon, h);
        let toa = s.sun_irradiance_toa.map(f64::from);
        let sun = [app.cos() * az.sin(), app.cos() * az.cos(), app.sin()];
        let look = |a: f64, e: f64| -> [f64; 3] {
            let l = sky_radiance(&m, &luts, q, [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()], sun, 64);
            std::array::from_fn(|c| l[c] * toa[c])
        };
        let (ne, na) = (24, 72);
        let mut e = [[0.0f64; 3]; 2];
        for i in 0..ne {
            let el = (i as f64 + 0.5) / ne as f64 * 0.5 * PI;
            for (k, &hk) in hz.iter().enumerate() {
                let l = look(k as f64 * 2.0 * PI / na as f64, el);
                let w = el.sin() * el.cos() * (0.5 * PI / ne as f64) * (2.0 * PI / na as f64);
                for c in 0..3 {
                    e[0][c] += w * l[c];
                    e[1][c] += w * l[c] * f64::from(el > hk);
                }
            }
        }
        let b = sun_irradiance_at(q, [el.cos(), 0.0, el.sin()], s.sun_irradiance_toa, &p).map(f64::from);
        let (es, eo, bl) = (rec709_to_photometric(e[0]), rec709_to_photometric(e[1]), rec709_to_photometric(b) * app.sin().max(0.0));
        let show = |l: [f64; 3]| format!("{:6.0} {:4.2} {:4.2}", rec709_to_photometric(l), l[0] / l[1], l[2] / l[1]);
        println!(
            "{} {:5.2} | {:5.2} {:5.2} {:5.2} {:5.2} | {:5.2} {:4.2} | {:6.2} {:4.2} | {} | {} | {} | {:4.1} {:4.1}",
            hhmm(min as f64), app.to_degrees(), e[0][0], e[0][1], e[0][2], es / 1e3, eo / 1e3, eo / es, bl / 1e3, es / (es + bl),
            show(look(0.0, 0.5 * PI)), show(look(az, 10f64.to_radians())), show(look(az + PI, 10f64.to_radians())),
            (eo / 2.5).log2(), ((eo + bl) / 2.5).log2()
        );
    }
    println!("\nhaze between {name} and a slope on the sun's side: engine (all air sunlit) and with the beam blocked (multiple scattering only)");
    println!("MDT    azimuth off sun, km | haze cd/m2 lit, shaded, ratio | sky just above 6 deg up | (haze + 0.05 rock)/sky lit, shaded");
    for min in [380, 390, 400, 410, 420] {
        let s = sky(min as f64);
        let (az, _, app, _) = sun_at(&s, lat, lon, h);
        let toa = s.sun_irradiance_toa.map(f64::from);
        let sun = [app.cos() * az.sin(), app.cos() * az.cos(), app.sin()];
        let far_sun = |_: ()| {
            // the same air without its direct beam: the single-scatter terms are linear in the
            // sun transmittance, so a transmittance LUT of "opaque" leaves psi alone
            let mut dark = Luts { transmittance: luts.transmittance.clone(), multiscatter: luts.multiscatter.clone(), multiscatter_albedo: luts.multiscatter_albedo.clone() };
            for d in &mut dark.transmittance.data {
                *d = [9.0; 4];
            }
            dark
        };
        let dark = far_sun(());
        for off in [0.0f64, 30.0] {
            for km in [5.0, 15.0] {
                let a = az + off.to_radians();
                let e = 3f64.to_radians();
                let v = [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()];
                let ph = |l: [f64; 3]| rec709_to_photometric(std::array::from_fn(|c| l[c] * toa[c]));
                let lit = ph(aerial_perspective(&m, &luts, q, v, sun, km * 1e3, 64).0);
                let shade = ph(aerial_perspective(&m, &dark, q, v, sun, km * 1e3, 64).0);
                let e6 = 6f64.to_radians();
                let skyl = ph(sky_radiance(&m, &luts, q, [e6.cos() * a.sin(), e6.cos() * a.cos(), e6.sin()], sun, 64));
                println!("{} {:4.0} {:4.0} | {:7.0} {:7.0} {:5.3} | {:7.0} | {:5.3} {:5.3}", hhmm(min as f64), off, km, lit, shade, shade / lit, skyl, lit / skyl, shade / skyl);
            }
        }
    }
}

fn main() {
    let t = Terrain::open_default().unwrap();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let on = |n: &str| a.is_empty() || a.iter().any(|x| x == n);
    if on("stands") {
        stands(&t);
    }
    if on("edge") {
        edge(&t);
    }
    if on("sectors") {
        sectors(&t);
    }
    if on("air") {
        air(&t);
    }
}
