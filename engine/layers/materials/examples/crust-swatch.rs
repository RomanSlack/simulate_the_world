//! Draws crust.slang's twin on a flat sunlit face, without a GPU: four squares side by side, 40,
//! 8, 1.6 and 0.32 m wide. `cargo run --release -p stw-materials --example crust-swatch -- OUT.ppm
//! HOST SLOPE AZIMUTH HIGH DAMP [LUSH]` (host: geology lithology code, 16 bark, 17 dead wood).

use glam::Vec3;
use stw_materials::crust;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3, octave_seed3};

const N: usize = 640;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: Vec<f32> = a[1..].iter().map(|x| x.parse().expect("a number")).collect();
    let up = Vec3::new(-0.281_33, -0.703_9, 0.652_2).normalize();
    let east = Vec3::new(-up.y, up.x, 0.0).normalize();
    let north = up.cross(east);
    let (s, az) = (v[1].to_radians(), v[2].to_radians());
    let n = (up * s.cos() + (east * az.sin() + north * az.cos()) * s.sin()).normalize();
    let down = (n * n.dot(up) - up).normalize();
    let side = n.cross(down);
    let site = crust::site(v[0] as u32, n, up, v[3], v[4], 1.0);
    let bare = Vec3::new(0.38, 0.28, 0.22);
    let sun = (n + 0.6 * side - 0.5 * down).normalize();
    println!("{site:?}\nmean over bare {:.3}", crust::mean(&site, bare) / bare);
    let ls = LayerSeed::new(1, stw_materials::LAYER_ID, 1, 3);
    let seeds: Vec<_> = [13, 11, 9, 7, 5, 3, 2, 1].map(|w| (w, octave_seed3(&ls, w, 99))).to_vec();
    let var = |i: usize| (0..200_000).map(|k| { let h = stw_procgen_core::pcg4d([k, 1, 2, 3]); gnoise3(&LatticePoint3 { p: [h[0] as i32 / 4, h[1] as i32 / 4, h[2] as i32 / 4], sub: [0.0; 3] }, seeds[i].0, &seeds[i].1).v.powi(2) }).sum::<f32>() / 200_000.0;
    println!("noise std {} {}", var(0).sqrt(), var(4).sqrt());
    let widths = [40.0f32, 8.0, 1.6, 0.32];
    let mut img = vec![0u8; 3 * N * N * widths.len()];
    for (k, width) in widths.into_iter().enumerate() {
        let fp = width / N as f32;
        for y in 0..N {
            for x in 0..N {
                let p = (side.as_dvec3() * (x as f64 / N as f64 - 0.5) + down.as_dvec3() * (y as f64 / N as f64 - 0.5)) * width as f64;
                let at = |p: glam::DVec3| LatticePoint3::from_metres([p.x - 1_828_830.25, p.y - 4_604_470.5, p.z + 4_126_500.75]);
                let q = at(p);
                let g = |i: usize| {
                    let (w, s) = &seeds[i];
                    let t = (0.5 * (1u32 << w) as f32 / 256.0 / fp - 1.0).clamp(0.0, 1.0);
                    if t > 0.0 { t * gnoise3(&q, *w, s).v } else { 0.0 }
                };
                // the stands geology's rockface.slang gives them
                let stand = 1.8 * g(0) + 2.0 * g(1) + 2.4 * g(2) + 1.4 * g(3);
                let lush = v.get(5).copied().unwrap_or((stand - 0.5).exp());
                let grain = (g(4) + g(5) + g(6) + g(7)).clamp(-0.5, 0.5);
                let run = crust::run(&at(p - down.as_dvec3() * p.dot(down.as_dvec3()) * 0.875), fp);
                let (c, tilt) = crust::crust(bare * (1.0 + 0.3 * grain), &site, &q, n, fp, lush, run);
                let c = c * (n + tilt).normalize().dot(sun).max(0.0) * 1.8;
                let i = 3 * (y * N * widths.len() + k * N + x);
                for (o, c) in img[i..i + 3].iter_mut().zip(c.to_array()) {
                    *o = (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                }
            }
        }
    }
    let mut out = format!("P6\n{} {N}\n255\n", N * widths.len()).into_bytes();
    out.extend(img);
    std::fs::write(&a[0], out).expect("write");
}
