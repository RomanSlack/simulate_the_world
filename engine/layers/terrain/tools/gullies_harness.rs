//! Lays the gully generator on the windows cut by landform_gullies.py and measures lidar and
//! generator the same way: `harness FILE.f32 ...`, one mean line per split
//! (LAW=1: also the lidar's gully slope against the bend and slope of the hill). Build: rustc --edition 2024 -O. Fields: elev, gx, gy, along,
//! across, log2 area, lidar; 256 x 256 at 1 m, rows run south.
#[path = "../src/landforms/gullies.rs"]
mod gullies;
use gullies::site::*;
use std::collections::BTreeMap;

const N: usize = 256;

/// Adds one bilinear sample; `None` outside.
fn at(h: &[f32], x: f32, y: f32) -> Option<f32> {
    let (i, j) = (x.floor(), y.floor());
    if i < 0.0 || j < 0.0 || i >= (N - 1) as f32 || j >= (N - 1) as f32 { return None; }
    let (u, v, k) = (x - i, y - j, j as usize * N + i as usize);
    Some((h[k] * (1.0 - u) + h[k + 1] * u) * (1.0 - v) + (h[k + N] * (1.0 - u) + h[k + N + 1] * u) * v)
}

/// Share of the ground under more than 5 cm of water, and the deepest pit (priority flood).
fn pits(h: &[f32]) -> (f32, f32) {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let key = |v: f32| (v * 1024.0) as i64;
    let mut w = vec![f32::MAX; N * N];
    let mut heap = BinaryHeap::new();
    for k in 0..N * N {
        if k % N == 0 || k % N == N - 1 || k < N || k >= N * N - N { w[k] = h[k]; heap.push(Reverse((key(h[k]), k))); }
    }
    while let Some(Reverse((_, k))) = heap.pop() {
        for (dx, dy) in [(-1i32, -1i32), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (x, y) = ((k % N) as i32 + dx, (k / N) as i32 + dy);
            if x < 0 || y < 0 || x >= N as i32 || y >= N as i32 { continue; }
            let q = y as usize * N + x as usize;
            if w[q] == f32::MAX { w[q] = h[q].max(w[k]); heap.push(Reverse((key(w[q]), q))); }
        }
    }
    let d = |k: usize| w[k] - h[k];
    ((0..N * N).filter(|&k| d(k) > 0.05).count() as f32 / (N * N) as f32, (0..N * N).map(d).fold(0.0, f32::max))
}

/// slopes 6 | octaves of the rest 5 | per lag 1 2 4 8 16 m: slope across the fall beyond along it, and along |
/// p50 p75 p90 over 32 m cells of the lag 4 m excess, as slope | valleys deeper than 0.25 m per 100 m | pits, deepest
fn numbers(f: &[f32], h: &[f32]) -> Vec<f32> {
    let r: Vec<f32> = (0..N * N).map(|k| h[k] - f[k]).collect();
    let mut out = stats::slopes(h, N, 1.0).to_vec();
    out.extend(&stats::octaves(&r, N)[..5]);
    let root = |v: f32| v.signum() * v.abs().sqrt();
    let mut cells = vec![(0.0f32, 0.0f32); 64];
    for lag in [1.0f32, 2.0, 4.0, 8.0, 16.0] {
        let (mut ac, mut al, mut n) = (0.0f64, 0.0f64, 0.0f64);
        for k in (0..N * N).step_by(3) {
            let (gx, gy) = (f[N * N + k], f[2 * N * N + k]);
            let s = gx.hypot(gy).max(1e-6);
            let (x, y, u) = ((k % N) as f32, (k / N) as f32, [gx / s, -gy / s]); // uphill in columns, rows
            let d = |a: f32, b: f32| Some((at(&r, x + a * lag, y + b * lag)? - at(&r, x - a * lag, y - b * lag)?) / (2.0 * lag));
            if let (Some(p), Some(q)) = (d(-u[1], u[0]), d(u[0], u[1])) {
                (ac, al, n) = (ac + f64::from(p * p), al + f64::from(q * q), n + 1.0);
                if lag == 4.0 { let c = &mut cells[k / N / 32 * 8 + k % N / 32]; *c = (c.0 + p * p - q * q, c.1 + 1.0); }
            }
        }
        out.extend([root(((ac - al) / n) as f32), root((al / n) as f32)]);
    }
    let mut c: Vec<f32> = cells.iter().filter(|c| c.1 > 0.0).map(|c| root(c.0 / c.1)).collect();
    c.sort_by(f32::total_cmp);
    out.extend([0.5, 0.75, 0.9].map(|q| c[((c.len() - 1) as f32 * q) as usize]));
    // Valleys on straight lines across the mean fall.
    let g = [1, 2].map(|k| f[k * N * N..(k + 1) * N * N].iter().sum::<f32>());
    let s = g[0].hypot(g[1]);
    let (t, u) = ([g[1] / s, g[0] / s], [g[0] / s, -g[1] / s]);
    let (mut found, mut len) = (0, 0);
    for a in (-88..88).step_by(4) {
        let z: Vec<f32> = (-88..88).filter_map(|b| at(&r, 128.0 + a as f32 * u[0] + b as f32 * t[0], 128.0 + a as f32 * u[1] + b as f32 * t[1])).collect();
        len += z.len();
        // Turning points with a dead band of 0.25 m.
        let (mut low, mut high, mut falling) = (z[0], z[0], false);
        for v in z {
            if falling { low = low.min(v); if v > low + 0.25 { found += 1; falling = false; high = v; } }
            else { high = high.max(v); if v < high - 0.25 { falling = true; low = v; } }
        }
    }
    out.push(found as f32 / len as f32 * 100.0);
    let p = pits(h);
    out.extend([p.0 * 100.0, p.1]);
    out
}

/// Hillshade, light from 70 degrees beside the mean fall.
fn shade(f: &[f32], h: &[f32]) -> Vec<u8> {
    let g = [1, 2].map(|k| f[k * N * N..(k + 1) * N * N].iter().sum::<f32>());
    let az = (-g[0]).atan2(-g[1]) + 70f32.to_radians();
    (0..N * N).map(|k| {
        let (r, c) = ((k / N).clamp(1, N - 2), (k % N).clamp(1, N - 2));
        let (gx, gy) = ((h[r * N + c + 1] - h[r * N + c - 1]) / 2.0, (h[(r - 1) * N + c] - h[(r + 1) * N + c]) / 2.0);
        ((1.0 - gx * az.sin() - gy * az.cos()) * 0.5f32.sqrt() / (1.0 + gx * gx + gy * gy).sqrt() * 255.0).clamp(0.0, 255.0) as u8
    }).collect()
}

fn main() {
    let mut law: Vec<(f32, [f32; 6])> = vec![];
    let mut sheet: Vec<Vec<u8>> = vec![];
    let mut tot: BTreeMap<String, (f32, Vec<f32>)> = BTreeMap::new();
    for path in std::env::args().skip(1).filter(|p| !p.ends_with(".dh.f32")) {
        let v: Vec<f32> = std::fs::read(&path).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let f = |k: usize, r: usize, c: usize| v[(k * N + r) * N + c];
        let name = path.trim_end_matches(".f32");
        let (e, north) = name.rsplit('/').next().unwrap().split_once('_').unwrap();
        let (e, north): (f64, f64) = (e.parse().unwrap(), north.parse().unwrap());
        let (x0, y0) = ((e / 32.0).floor() * 32.0 - 440_000.0, (north / 32.0).floor() * 32.0 - 4_500_000.0);
        let site = |r: usize, c: usize| {
            let mut s = Site::flat(x0 + c as f64 + 0.5, y0 + (N - 1 - r) as f64 + 0.5, [f(1, r, c), f(2, r, c)], Ground::Colluvium);
            (s.elev, s.curv, s.area) = (f(0, r, c), [f(3, r, c), f(4, r, c)], f(5, r, c).exp2());
            // Mixed second derivative from the gradient fields.
            let (a, b) = (r.clamp(1, N - 2), c.clamp(1, N - 2));
            let d = |k: usize| [(f(k, a, b + 1) - f(k, a, b - 1)) / 2.0, (f(k, a - 1, b) - f(k, a + 1, b)) / 2.0];
            let ([xx, xy], [_, yy], [p, q]) = (d(1), d(2), s.down());
            s.twist = -p * q * xx + (p * p - q * q) * xy + p * q * yy;
            s
        };
        let split = if ((e / 1000.0) as i64 + (north / 1000.0) as i64) % 3 == 0 { "test" } else { "fit" };
        if std::env::var("LAW").is_ok() && split == "fit" {
            let l = &v[6 * N * N..];
            for q in 0..64 {
                let (mut n, mut e, mut p) = (0.0f32, 0.0f32, [0.0f32; 6]);
                for t in (0..1024).step_by(5) {
                    let (r, c) = (q / 8 * 32 + t / 32, q % 8 * 32 + t % 32);
                    let s = site(r, c);
                    let (x, y, d) = (c as f32, r as f32, s.down());
                    let z = |a: f32, b: f32| Some((at(l, x + a, y + b)? - at(l, x - a, y - b)? - at(&v, x + a, y + b)? + at(&v, x - a, y - b)?) / 8.0);
                    if let (Some(ac), Some(al)) = (z(-4.0 * d[1], -4.0 * d[0]), z(4.0 * d[0], -4.0 * d[1])) {
                        n += 1.0; e += ac * ac - al * al;
                        let k = s.curv[1].hypot(s.twist);
                        for (o, w) in p.iter_mut().zip([s.slope(), s.curv[1].abs(), s.twist.abs(), k, k.hypot(s.curv[0]), s.curv[1]]) { *o += w; }
                    }
                }
                if n > 0.0 { law.push((e / n, p.map(|w| w / n))); }
            }
        }
        // The mean of each cell once, every sample with its own fields (what the engine should do).
        let k = |t: usize| { let t = (t % 32) as f32 / 32.0 + 1.0 / 64.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        let raw: Vec<f32> = (0..N * N).map(|q| { let s = site(q / N, q % N); gullies::raw(&s, [1, 2, 3, 4]) * gullies::weight(&s) }).collect();
        let mean = |r: usize, c: usize| (0..1024).map(|q| raw[(r + q / 32) * N + c + q % 32]).sum::<f32>() / 1024.0;
        let m: Vec<f32> = (0..64).map(|q| mean(q / 8 * 32, q % 8 * 32)).collect();
        let dh: Vec<f32> = (0..N * N).map(|q| raw[q] - m[q / N / 32 * 8 + q % N / 32] * k(q / N) * k(q % N)).collect();
        let ours: Vec<f32> = (0..N * N).map(|q| v[q] + dh[q]).collect();
        for (who, h) in [("lidar", &v[6 * N * N..]), ("ours", &ours[..]), ("coarse", &v[..N * N])] {
            let a = numbers(&v, h);
            let t = tot.entry(format!("{split} {who}")).or_insert((0.0, vec![0.0; a.len()]));
            t.0 += 1.0;
            for (x, y) in t.1.iter_mut().zip(a) { *x += y; }
        }
        if sheet.len() < 36 { sheet.extend([shade(&v, &v[6 * N * N..]), shade(&v, &ours), shade(&v, &v[..N * N])]); }
        std::fs::write(format!("{name}.dh.f32"), dh.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
    // LAW=1: gully slope of the lidar by eighths of each predictor, on ground of 20 to 48 degrees.
    law.retain(|l| l.1[0] > 0.36 && l.1[0] < 1.1);
    for (k, name) in ["slope", "|across|", "|twist|", "across,twist", "all three", "across"].iter().enumerate() {
        if law.is_empty() { break; }
        law.sort_by(|a, b| a.1[k].total_cmp(&b.1[k]));
        let n = law.len() / 8;
        println!("{name:12} {}", law.chunks(n).take(8).map(|c| { let m = c.iter().map(|v| v.0).sum::<f32>() / n as f32;
            format!("{:.4}:{:.3}", c[n / 2].1[k], m.signum() * m.abs().sqrt()) }).collect::<Vec<_>>().join(" "));
    }
    // Lidar, coarse with gullies, coarse; two places a row.
    let rows = sheet.len() / 6;
    let mut pgm = format!("P5 {} {} 255\n", 6 * N, rows * N).into_bytes();
    for y in 0..rows * N { for s in &sheet[y / N * 6..y / N * 6 + 6] { pgm.extend(&s[y % N * N..(y % N + 1) * N]); } }
    std::fs::write("sheet.pgm", pgm).unwrap();
    for (k, (n, a)) in tot {
        let a: Vec<String> = a.iter().map(|v| format!("{:.*}", if v / n >= 10.0 { 1 } else { 3 }, v / n)).collect();
        println!("{k:12} {n:3} slopes {} | oct {} | lag {} | cells {} | valleys {} | pits% {} deepest {}", a[..6].join(" "), a[6..11].join(" "),
            a[11..21].chunks(2).map(|c| c.join("/")).collect::<Vec<_>>().join(" "), a[21..24].join(" "), a[24], a[25], a[26]);
    }
}
