//! CPU picture of the grown conifers (ADR 0174): side views, each tree beside ADR 0106's.
//! `cargo run --release -p stw-trees-conifer-stand --example grown_sheet OUT.ppm [px per m]`

use glam::{Vec3, vec3};
use stw_trees_conifer_stand::shoots::{Shoot, Tree, grow};
use stw_trees_conifer_stand::{grown, near::CONIFERS};

const W: usize = 420;

fn unoct(o: [u32; 2]) -> Vec3 {
    let f = o.map(|v| v as f32 / 255.0 * 2.0 - 1.0);
    let mut n = vec3(f[0], f[1], 1.0 - f[0].abs() - f[1].abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

fn draw(t: &Tree, needle: f32, img: &mut [[f32; 3]], h: usize, px: f32) {
    let mut z = vec![f32::MIN; W * h];
    let sun = vec3(0.55, 0.45, 0.70).normalize();
    let at = |p: Vec3| (p.x * px + W as f32 / 2.0, h as f32 - 10.0 - p.z * px);
    for tri in t.arch.bark[0].indices.chunks(3) {
        let v = [0, 1, 2].map(|k| &t.arch.bark[0].vertices[tri[k] as usize]);
        let p = v.map(|v| at(Vec3::from_array(v.pos)));
        let (x0, x1) = (p.iter().map(|p| p.0).fold(f32::MAX, f32::min).max(0.0), p.iter().map(|p| p.0).fold(f32::MIN, f32::max));
        let (y0, y1) = (p.iter().map(|p| p.1).fold(f32::MAX, f32::min).max(0.0), p.iter().map(|p| p.1).fold(f32::MIN, f32::max));
        for y in y0 as usize..=(y1 as usize).min(h - 1) {
            for x in x0 as usize..=(x1 as usize).min(W - 1) {
                let q = (x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
                let s = [e(p[0], p[1]), e(p[1], p[2]), e(p[2], p[0])];
                let near = -v[0].pos[1];
                if (s.iter().all(|&s| s >= 0.0) || s.iter().all(|&s| s <= 0.0)) && near > z[y * W + x] {
                    z[y * W + x] = near;
                    let l = 0.25 + 0.6 * Vec3::from_array(v[0].nrm).dot(sun).max(0.0);
                    img[y * W + x] = [0.42 * l, 0.36 * l, 0.31 * l];
                }
            }
        }
    }
    let (list, unit): (&[Shoot], f32) = if t.sprays.is_empty() { (&t.shoots, 0.0006) } else { (&t.sprays, grown::SPRAY_LEN_UNIT) };
    let mut rnd = 1u32;
    for s in list {
        let p = t.corner + t.edge / 65_535.0 * vec3((s.a & 65_535) as f32, (s.a >> 16) as f32, (s.b & 65_535) as f32);
        let d = unoct([(s.b >> 16) & 255, s.b >> 24]);
        let len = ((s.c >> 8) & 255) as f32 * unit;
        let kind = (s.c >> 16) & 15;
        let leafy = kind <= 1;
        let r = if leafy { needle * 0.8 } else { 0.0006 * 1.3f32.powi(((s.c >> 20) & 15) as i32) };
        let dp: [f32; 6] = std::array::from_fn(|k| ((s.d >> (5 * k)) & 31) as f32 / 8.0);
        let ds = dp[0] * sun.x * sun.x + dp[3] * sun.y * sun.y + dp[4] * sun.z * sun.z;
        let sky = 0.42 * (-0.8 * dp[4]).exp() + 0.125 * dp[..4].iter().map(|v| (-0.8 * v).exp()).sum::<f32>() + 0.08;
        let steps = ((len + if leafy { needle * 0.5 } else { 0.0 }) * px * 1.5).ceil().max(1.0) as usize;
        for k in 0..steps {
            let c = p + d * (len + if leafy { needle * 0.5 } else { 0.0 }) * (k as f32 / steps as f32);
            let (cx, cy) = at(c);
            let (nx, ny) = { let v = (d.z, d.x); let l = v.0.hypot(v.1).max(1e-3); (v.0 / l, v.1 / l) };
            let m = (r * px * 1.5).ceil() as i32;
            for j in -m..=m {
                let f = if m == 0 { 0.0 } else { j as f32 / m as f32 };
                rnd = rnd.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let cover = if leafy { 1.0 - (-1.6 * (1.0 - f * f).max(0.0).sqrt()).exp() } else { (2.0 * r * px).min(1.0) };
                if (rnd >> 8) as f32 / 16_777_216.0 > cover * 0.8 {
                    continue;
                }
                let (x, y) = (cx + nx * f * r * px, cy + ny * f * r * px);
                if x < 0.0 || y < 0.0 || x as usize >= W || y as usize >= h {
                    continue;
                }
                let i = y as usize * W + x as usize;
                if -c.y + 0.02 > z[i] {
                    z[i] = -c.y;
                    let l = 2.2 * (-ds).exp() * (0.6 + 0.4 * f * nx) + 0.55 * sky;
                    img[i] = if leafy { [0.13 * l, 0.19 * l, 0.08 * l] } else { [0.24 * l, 0.21 * l, 0.18 * l] };
                }
            }
        }
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("OUT.ppm");
    let px: f32 = std::env::args().nth(2).map_or(48.0, |v| v.parse().unwrap());
    let cases = [(0u8, 1u32, 17.0f32), (0, 2, 10.0), (1, 1, 17.0), (3, 1, 17.0), (3, 2, 10.0)];
    let h = (17.6 * px) as usize + 20;
    let mut img = vec![[0.62f32, 0.72, 0.85]; W * h * cases.len() * 2];
    let full = W * cases.len() * 2;
    for (k, &(s, v, m)) in cases.iter().enumerate() {
        for new in [false, true] {
            let t0 = std::time::Instant::now();
            let t = if new { grown::grow(s, v, m) } else { grow(s, v, m) };
            eprintln!("{} v{v} {m} m {}: {} shoots, {} sprays, {:.0} m2 leaf, {} wood triangles, {:.0} ms", CONIFERS[s as usize].name, if new { "grown" } else { "drawn" }, t.shoots.len(), t.sprays.len(), t.arch.leaf_area_m2, t.arch.bark[0].triangles(), t0.elapsed().as_secs_f64() * 1e3);
            let mut one = vec![[0.62f32, 0.72, 0.85]; W * h];
            draw(&t, CONIFERS[s as usize].needle_m, &mut one, h, px);
            let x0 = (2 * k + new as usize) * W;
            for y in 0..h {
                img[y * full + x0..y * full + x0 + W].copy_from_slice(&one[y * W..(y + 1) * W]);
            }
        }
    }
    let mut data = format!("P6 {full} {h} 255\n").into_bytes();
    data.extend(img.iter().flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8)));
    std::fs::write(out, data).unwrap();
}
