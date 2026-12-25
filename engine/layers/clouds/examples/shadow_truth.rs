//! Cloud shadows on the ground: what the sun map can hold against the full march (lane
//! air-cloudshadow, docs/research/air/air-cloudshadow.md). CPU only.
//!
//! `cargo run --release -p stw-clouds --example shadow_truth [--snapshot FILE] [--el DEG] [--km KM]`
//!
//! Along lines over the Valley View floor, the transmittance of direct sun: `truth` (10 m
//! footprint, averaged over the Sun's disc) and `map` (the sun map's texels and finer ones,
//! linear between them, as `clouds.shadow` and `lighting.sun` do). Prints the wind and height of
//! the clouds, the shaded share and the width of the shadow edges (90% to 10%).

use glam::DVec3;
use std::path::PathBuf;
use stw_clouds::density::{CloudParams, cloud_density, east_north};
use stw_clouds::shadow::{Deck, HALF_M, SIZE};
use stw_clouds::{CloudNoise, NP_WORLD_SEED, Snapshot, cloud_column, layer_seed};
use stw_planet_shape::ellipsoid::WGS84;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let val = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let num = |k: &str, d: f64| val(k).map_or(d, |s| s.parse().unwrap());
    let data = PathBuf::from(std::env::var("STW_DATA").unwrap_or("/data/stw".into()));
    let path = val("--snapshot").map_or(data.join("derived/clouds/snapshots/era5-2012-06-25T18.stwc"), PathBuf::from);
    let mut snap = Snapshot::read_file(&path).unwrap();
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    stw_clouds::calibrate::calibrate_cached(&mut snap, &noise, &data.join("derived/clouds/calibration"), 4, 3).unwrap();
    let params = CloudParams { fine_shapes: true, ..Default::default() };
    let (lat, lon) = (40.701214f64.to_radians(), (-111.858794f64).to_radians());
    let cam = WGS84.geodetic_to_ecef(lat, lon, 1_300.0);
    let (e, n) = east_north(lat, lon);
    let col = cloud_column(cam, &snap);
    let deck = Deck::over(cam, &col, &params);
    println!("clouds at {:.0} m, wind {:.1} east {:.1} north m/s", (deck.point - cam).dot(deck.up) + 1_300.0, deck.wind.dot(e), deck.wind.dot(n));
    for (l, c) in col.layers.iter().enumerate() {
        println!("  layer {l}: cover {:.2}, {:.0} to {:.0} m, wind {:.1} {:.1}", c.cover, c.base_m, c.top_m, c.wind_u, c.wind_v);
    }
    let el = num("--el", 60.0).to_radians();
    let sun = (deck.up * el.sin() + (-n * 0.8 - e * 0.6) * el.cos()).normalize();
    let (z0, z1) = col.layers.iter().filter(|c| c.cover > 0.0).fold((f64::MAX, 0f64), |a, c| (a.0.min(c.base_m), a.1.max(c.top_m)));
    let trans = |p: DVec3, s: DVec3, fp: f64, dt: f64| {
        let (t0, t1) = ((z0 - 1_400.0) / el.sin(), (z1 - 1_200.0) / el.sin());
        let k = ((t1 - t0) / dt).ceil() as usize;
        let tau: f64 = (0..k).map(|i| f64::from(cloud_density(p + s * (t0 + (i as f64 + 0.5) * dt), 0.0, fp, &params, &snap, &noise).sigma_t_per_m) * dt).sum();
        (-tau).exp()
    };
    // Points of equal area on the Sun's disc (radius 0.2666 deg).
    let u = sun.cross(deck.up).normalize();
    let disc: Vec<DVec3> = (0..12).map(|k| {
        let (r, a) = (0.004653 * ((k as f64 + 0.5) / 12.0).sqrt(), 2.399963 * k as f64);
        (sun + (u * a.cos() + sun.cross(u) * a.sin()) * r).normalize()
    }).collect();
    let (step, len) = (10.0, num("--km", 12.0) * 1000.0);
    let count = (len / step) as usize;
    // Lines along u are perpendicular to the sun, so ground metres are map metres.
    let at = |line: usize, x: f64| cam + deck.up.cross(u) * (line as f64 * 5_000.0 - 7_500.0) + u * (x - 0.5 * len);
    let lines = |f: &dyn Fn(usize) -> Vec<f64>| -> Vec<Vec<f64>> { (0..4).map(f).collect() };
    let truth = lines(&|l| par(count, |i| disc.iter().map(|&s| trans(at(l, i as f64 * step), s, 10.0, 25.0)).sum::<f64>() / 12.0));
    println!("sun {:.0} deg", el.to_degrees());
    let report = |name: &str, t: &[Vec<f64>]| {
        let mut w: Vec<f64> = t.iter().flat_map(|l| edges(l, step)).collect();
        w.sort_by(f64::total_cmp);
        let q = |f: f64| w.get((w.len().saturating_sub(1) as f64 * f) as usize).copied().unwrap_or(f64::NAN);
        let n = (4 * count) as f64;
        let mean = t.iter().flatten().sum::<f64>() / n;
        let err = t.iter().flatten().zip(truth.iter().flatten()).map(|(a, b)| (a - b).abs()).sum::<f64>() / n;
        println!("{name}: {} edges, width 25/50/75% {:.0} / {:.0} / {:.0} m, mean {mean:.3}, mean error {err:.4}", w.len(), q(0.25), q(0.5), q(0.75));
    };
    report("truth", &truth);
    report("point sun", &lines(&|l| par(count, |i| trans(at(l, i as f64 * step), sun, 10.0, 25.0))));
    let texel = 2.0 * HALF_M / f64::from(SIZE);
    for (scale, fp) in [(1.0, 1.0), (1.0, 0.5), (1.0, 0.25), (0.5, 1.0), (0.5, 0.5), (0.25, 1.0)] {
        let texel = texel * scale;
        let map = lines(&|l| {
            let texels = par((len / texel) as usize + 2, |i| trans(at(l, i as f64 * texel), sun, texel * fp, 50.0));
            par(count, |i| {
                let x = i as f64 * step / texel;
                let (k, f) = (x as usize, x.fract());
                texels[k] * (1.0 - f) + texels[k + 1] * f
            })
        });
        report(&format!("map, texel {texel:.0} m, footprint {:.0} m", texel * fp), &map);
    }
}

/// `f(0..n)` on 6 threads.
fn par(n: usize, f: impl Fn(usize) -> f64 + Sync) -> Vec<f64> {
    let mut out = vec![0.0; n];
    let chunk = n.div_ceil(6);
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(chunk).enumerate() {
            let f = &f;
            s.spawn(move || part.iter_mut().enumerate().for_each(|(i, x)| *x = f(k * chunk + i)));
        }
    });
    out
}

/// Lengths of the passages between 0.9 and 0.1, either way, without a turn back in between.
fn edges(t: &[f64], step: f64) -> Vec<f64> {
    let mut out = vec![];
    let mut from: Option<(bool, usize)> = None;
    for (i, &x) in t.iter().enumerate() {
        let side = if x >= 0.9 { Some(true) } else if x <= 0.1 { Some(false) } else { None };
        if let Some(s) = side {
            if let Some((s0, i0)) = from && s0 != s {
                out.push((i - i0) as f64 * step);
            }
            from = Some((s, i));
        }
    }
    out
}
