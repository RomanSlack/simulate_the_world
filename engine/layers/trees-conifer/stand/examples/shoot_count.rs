//! Counts what near conifers cost: shoots, chunks and wood per archetype, and how many of the
//! shoots drawn as single triangles show at least one pixel (own crown only, still air).
//! `cargo run --release --example shoot_count`.
use glam::Vec3;
use stw_trees_conifer_stand::shoots::library;

const PX: f32 = 0.00107; // 60 degrees over 1080 rows
const NEEDLE: [f32; 5] = [0.025, 0.046, 0.025, 0.022, 0.02];

fn unoct(x: u32, y: u32) -> Vec3 {
    let f = [x, y].map(|v| v as f32 / 255.0 * 2.0 - 1.0);
    let mut n = Vec3::new(f[0], f[1], 1.0 - f[0].abs() - f[1].abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

fn main() {
    let lib = library();
    for (k, t) in lib.iter().enumerate() {
        let mut kinds = [0u32; 5];
        t.shoots.iter().for_each(|s| kinds[(s.c >> 16 & 15) as usize] += 1);
        println!("arch {k:2} species {} h {:4.1}: shoots {:6} wood tris {:?} live, tip, bare, dead, cone {kinds:?}", t.arch.species, t.arch.height_m, t.shoots.len(), t.arch.bark.each_ref().map(|m| m.indices.len() / 3));
    }
    println!("species h  dist  drawn  shown%  covered px  overdraw | by optical depth to the eye 0-1,1-2,2-3,3+: share drawn%, share of them shown%");
    for t in lib.iter().filter(|t| t.arch.species < 4 && t.arch.variant == 1 && t.arch.height_m >= 10.0) {
        for d in [20.0f32, 30.0, 60.0, 120.0, 250.0] {
            let full = t.shoots.len() as f32;
            let k = (full * ((0.058 * 0.030) / (PX * d * PX * d) / 2.5).min(1.0)).max(24.0f32.min(full));
            let stride = 7919usize;
            let (mut drawn, mut shown, mut px_sum, mut cover) = (0u32, 0u32, 0f64, 0u32);
            let (mut bin, mut bin_shown) = ([0u32; 4], [0u32; 4]);
            for az in 0..4 {
                let a = az as f32 * std::f32::consts::FRAC_PI_2 + 0.3;
                let eye = Vec3::new(a.cos() * d, a.sin() * d, 1.7);
                let fwd = Vec3::new(-a.cos(), -a.sin(), 0.0);
                let right = Vec3::new(-fwd.y, fwd.x, 0.0) * -1.0;
                let (w, h) = ((10.0 / d / PX) as i32, (24.0 / d / PX) as i32);
                let mut z = vec![(0f32, u32::MAX); (w * h) as usize];
                let mut depths = Vec::new();
                for r in 0..k.ceil() as usize {
                    let s = t.shoots[(r * stride) % t.shoots.len()];
                    let nl = NEEDLE[t.arch.species as usize];
                    let p = t.corner + t.edge * Vec3::new((s.a & 65535) as f32, (s.a >> 16) as f32, (s.b & 65535) as f32) / 65535.0;
                    let ax = unoct((s.b >> 16) & 255, s.b >> 24);
                    let len = ((s.c >> 8) & 255) as f32 * 0.0006;
                    let kind = (s.c >> 16) & 15;
                    let to = (eye - p).normalize();
                    let area = full / k;
                    let (e0, el, ew, taper) = if kind <= 1 {
                        let (l, fan) = (len + 0.55 * nl, 1.1 * nl + 0.002);
                        let el = l.max((l * fan * area).sqrt());
                        (p + ax * 0.5 * (len - el), el, l * fan * area / el * 0.8, 0.55)
                    } else {
                        (p, len, (0.0012 * 1.3f32.powi((s.c >> 20 & 15) as i32) * area.min(6.0)).max(0.55 * PX * d), 0.9)
                    };
                    let side = ax.cross(to).normalize_or(right);
                    let e0 = e0 + ax * ((0.5 - (1.0 - taper) / (6.0 * (1.0 + taper)) - 0.4) * el);
                    let (el, ew) = (el * 1.2, ew * (1.0 + taper) / 1.2);
                    let v = [e0 - side * 0.5 * ew, e0 + side * 0.5 * ew, e0 + ax * el].map(|q| {
                        let c = q - eye;
                        let f = c.dot(fwd);
                        Vec3::new(c.dot(right) / f / PX + 0.5 * w as f32, (c.z / f) / PX + 0.12 * h as f32, 1.0 / f)
                    });
                    let l = [(to.x, 0), (to.y, 2), (to.z, 4)];
                    let tau: f32 = l.iter().map(|&(c, o)| c * c * ((s.d >> (5 * (o + (c < 0.0) as u32))) & 31) as f32 / 8.0).sum();
                    let id = depths.len() as u32;
                    depths.push((tau.min(3.0) as usize, false));
                    let e = |a: Vec3, b: Vec3, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
                    let area2 = e(v[0], v[1], v[2].x, v[2].y);
                    px_sum += 0.5 * area2.abs() as f64;
                    let lo = v[0].min(v[1]).min(v[2]).floor();
                    let hi = v[0].max(v[1]).max(v[2]).ceil();
                    for y in (lo.y as i32).max(0)..(hi.y as i32).min(h) {
                        for x in (lo.x as i32).max(0)..(hi.x as i32).min(w) {
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let b = [e(v[1], v[2], px, py) / area2, e(v[2], v[0], px, py) / area2, e(v[0], v[1], px, py) / area2];
                            if b.iter().all(|&b| b >= 0.0) {
                                let zz = b[0] * v[0].z + b[1] * v[1].z + b[2] * v[2].z;
                                let c = &mut z[(y * w + x) as usize];
                                if zz > c.0 {
                                    *c = (zz, id);
                                }
                            }
                        }
                    }
                }
                for c in z.iter().filter(|c| c.1 != u32::MAX) {
                    cover += 1;
                    depths[c.1 as usize].1 = true;
                }
                for &(b, s) in &depths {
                    drawn += 1;
                    shown += s as u32;
                    bin[b] += 1;
                    bin_shown[b] += s as u32;
                }
            }
            let shares: Vec<String> = (0..4).map(|b| format!("{:.0}/{:.0}", 100.0 * bin[b] as f32 / drawn as f32, 100.0 * bin_shown[b] as f32 / bin[b].max(1) as f32)).collect();
            println!("{} {:4.1} {d:4.0} {:6} {:5.1} {:7} {:5.2} | {}", t.arch.species, t.arch.height_m, drawn / 4, 100.0 * shown as f32 / drawn as f32, cover / 4, px_sum / cover.max(1) as f64, shares.join(" "));
        }
    }
}
