//! Draws the joint network on a plain surface, no GPU and no engine: a quick look at
//! `joints.rs` while tuning its table. One light bounce free: sun with cast shadows of the
//! height, constant sky, block tones.
//!
//! cargo run --release -p stw-geology --example joints_preview -- OUT.ppm WIDTH_M [slab|wall|ridge] [footprint_m]

use glam::{DVec3, Vec3};
use stw_geology::joints::{JointIn, JointOut, joint_frame, joints};
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, split_metres};
use stw_procgen_core::noise::OctaveSeed;

fn main() {
    let arg: Vec<String> = std::env::args().collect();
    let (nx, ny) = (1200usize, 800usize);
    let width: f64 = arg[2].parse().unwrap();
    let px = width / nx as f64;
    let fp: f64 = arg.get(4).map_or(px, |v| v.parse().unwrap());
    // axes: east, north, up; outward normals by azimuth and dip
    let dir = |az: f64, dip: f64| {
        let (a, d) = (az.to_radians(), dip.to_radians());
        DVec3::new(a.sin() * d.sin(), a.cos() * d.sin(), d.cos())
    };
    let n = match arg.get(3).map(String::as_str) {
        Some("wall") => dir(262.0, 68.0),
        Some("ridge") => dir(300.0, 55.0),
        _ => dir(334.0, 49.0),
    };
    let right = -DVec3::Z.cross(n).normalize();
    let up = right.cross(-n).normalize();
    let up = if up.z < 0.0 { -up } else { up };
    let sun = dir(285.0, 90.0 - 21.2);
    let frame = joint_frame(DVec3::X, DVec3::Y, DVec3::Z);
    let seed = |k: u32| OctaveSeed3 { s: [k, k * 7 + 1, k * 13 + 5], off: OctaveSeed([k * 0x9e37_79b9, k * 0x85eb_ca77, k]) };
    let noise = |x: DVec3, w: u32| {
        let s = gnoise3(&LatticePoint3::from_metres(x.to_array()), w, &seed(w));
        (s.v, Vec3::from_array(s.d) * 256.0)
    };
    let eval = |x: usize, y: usize| -> (JointOut, Vec3) {
        let at = right * ((x as f64 - 0.5 * nx as f64) * px) + up * ((0.5 * ny as f64 - y as f64) * px) + DVec3::new(311.0, -207.0, 95.0);
        let j = DVec3::new(frame[0].dot(at), frame[1].dot(at), frame[2].dot(at));
        let (p, sub) = split_metres(j.to_array());
        let fade = |s: f64| ((s / fp - 2.0) / 2.0).clamp(0.0, 1.0) as f32;
        let (b, w, p8) = (noise(at, 13), noise(at, 9), noise(at, 11));
        let i = JointIn {
            p,
            sub: DVec3::from_array(sub).as_vec3(),
            frame: frame.map(|v| v.as_vec3()),
            n: n.as_vec3(),
            fall: -up.as_vec3(),
            sun: sun.as_vec3(),
            fp: fp as f32,
            levels: stw_geology::joints::LEVELS,
            bend: b,
            wiggle: (w.0 * fade(2.0), w.1 * fade(2.0)),
            pinch: (p8.0 * fade(8.0), p8.1 * fade(8.0)),
            skew: Vec3::ZERO,
            seed: 1,
        };
        (joints(&i), noise(at, 15).1)
    };
    let threads = 4;
    let t0 = std::time::Instant::now();
    let rows: Vec<Vec<(JointOut, Vec3)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| sc.spawn(move || (ny * t / threads..ny * (t + 1) / threads).map(|y| (0..nx).map(|x| eval(x, y)).collect()).collect::<Vec<Vec<_>>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    eprintln!("{:.0} ns per point and thread", t0.elapsed().as_nanos() as f64 * threads as f64 / (nx * ny) as f64);
    let (nf, sunf) = (n.as_vec3(), sun.as_vec3());
    let (sx, sy, sz) = (sun.dot(right), -sun.dot(up), sun.dot(n));
    let run = (sx * sx + sy * sy).sqrt().max(1e-6);
    let mut out = format!("P6\n{nx} {ny}\n255\n").into_bytes();
    let (mut gap, mut ao) = (0.0f64, 0.0f64);
    for y in 0..ny {
        for x in 0..nx {
            let (o, _) = rows[y][x];
            gap += o.gap as f64;
            ao += o.ao as f64;
            let mut lit = 1.0f64;
            for k in 1..220 {
                let (qx, qy) = (x as f64 + sx / run * k as f64, y as f64 + sy / run * k as f64);
                if qx < 0.0 || qy < 0.0 || qx >= nx as f64 - 1.0 || qy >= ny as f64 - 1.0 {
                    break;
                }
                let h = |dx: usize, dy: usize| rows[qy as usize + dy][qx as usize + dx].0.height as f64;
                let (tx, ty) = (qx.fract(), qy.fract());
                let hq = (h(0, 0) * (1.0 - tx) + h(1, 0) * tx) * (1.0 - ty) + (h(0, 1) * (1.0 - tx) + h(1, 1) * tx) * ty;
                let over = hq - o.height as f64 - k as f64 * px * sz / run;
                lit = lit.min(1.0 - (over / px * 0.7).clamp(0.0, 1.0));
            }
            let g = o.grad - nf * o.grad.dot(nf);
            let m = (nf - g).normalize();
            let e = m.dot(sunf).max(0.0) * lit as f32 * 1.0 + 0.16 * (0.6 + 0.4 * m.z) * (1.0 - o.ao);
            let e = e * (1.0 - 0.93 * o.gap);
            let t = 1.0 + 0.45 * o.tone;
            let c = Vec3::new(0.40 + 0.03 * o.stain, 0.335, 0.28 - 0.04 * o.stain) * t * e * 1.5;
            out.extend(c.to_array().map(|v| (255.0 * v.clamp(0.0, 1.0).powf(1.0 / 2.2)) as u8));
        }
    }
    let area = (nx * ny) as f64;
    eprintln!("mean gap {:.4} ao {:.4}", gap / area, ao / area);
    std::fs::write(&arg[1], out).unwrap();
}
