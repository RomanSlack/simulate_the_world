//! What talus looks like from far away, measured on the real blocks: settles a patch of a 30 deg
//! slope under a constant supply, draws it orthographically, and writes per pixel what
//! `tools/agree/stones.py` shades with the real shaders (docs/research/agree-talus-2026-12-25.md).
//! `STW_AGREE_OUT=DIR cargo test --release -p stw-terrain-micro agree_dump -- --ignored`

use super::*;
use crate::block_shape::mesh;
use rayon::prelude::*;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};

const SLOPE: f64 = 30.0;
const HALF_M: f64 = 7.0; // blocks are made this far from the middle
const SEEN_M: f64 = 4.2; // and seen this far
const PX: usize = 224;
const SUN_PX: usize = 2048;

struct Placed {
    b: Block,
    class: u8,
    c: DVec3, // centre, east north up (m)
    ax: DMat3,
}

/// Depth image along `d` (towards the viewer), window `half` metres each way.
struct Ortho {
    r: DVec3,
    u: DVec3,
    d: DVec3,
    half: f64,
    n: usize,
    z: Vec<f32>,
    id: Vec<u32>, // block << 8 | triangle
}

impl Ortho {
    fn new(d: DVec3, half: f64, n: usize) -> Self {
        let r = (if d.z.abs() > 0.99 { DVec3::X } else { DVec3::Z.cross(d) }).normalize();
        Ortho { r, u: d.cross(r), d, half, n, z: vec![f32::MIN; n * n], id: vec![u32::MAX; n * n] }
    }
    fn px(&self, p: DVec3) -> (f64, f64, f64) {
        let s = self.n as f64 / (2.0 * self.half);
        ((p.dot(self.r) + self.half) * s, (p.dot(self.u) + self.half) * s, p.dot(self.d))
    }
    fn draw(&mut self, blocks: &[Placed], shapes: &[Vec<crate::block_shape::Vertex>], kmin: u8) {
        for (k, o) in blocks.iter().enumerate().filter(|o| o.1.class >= kmin) {
            for (t, v) in shapes[o.b.kind as usize].chunks_exact(3).enumerate() {
                let p = [0, 1, 2].map(|i| self.px(o.c + o.ax * (DVec3::new(v[i].p[0] as f64, v[i].p[1] as f64, v[i].p[2] as f64) * o.b.half)));
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area <= 1e-12 {
                    continue;
                }
                let lim = |a: f64| a.clamp(0.0, self.n as f64) as usize;
                let (x0, x1) = (lim((p[0].0.min(p[1].0).min(p[2].0) - 0.5).ceil()), lim((p[0].0.max(p[1].0).max(p[2].0) + 0.5).floor()));
                let (y0, y1) = (lim((p[0].1.min(p[1].1).min(p[2].1) - 0.5).ceil()), lim((p[0].1.max(p[1].1).max(p[2].1) + 0.5).floor()));
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                        let e = |a: usize, b: usize| (p[b].0 - p[a].0) * (fy - p[a].1) - (fx - p[a].0) * (p[b].1 - p[a].1);
                        let w = [e(1, 2) / area, e(2, 0) / area, e(0, 1) / area];
                        if w.iter().any(|&w| w < 0.0) {
                            continue;
                        }
                        let z = (w[0] * p[0].2 + w[1] * p[1].2 + w[2] * p[2].2) as f32;
                        if z > self.z[y * self.n + x] {
                            self.z[y * self.n + x] = z;
                            self.id[y * self.n + x] = (k as u32) << 8 | t as u32;
                        }
                    }
                }
            }
        }
    }
}

/// Blocks around a point of a plane that falls to the south, under constant cover.
fn patch(small: f64, big: f64, lith: u8, at: u32) -> Vec<Placed> {
    let (lat, lon) = (40.6576f64.to_radians(), (-111.773 + 0.004 * at as f64).to_radians());
    let up = normal_from_geodetic(lat, lon);
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let o = geodetic_to_ecef(lat, lon, 2500.0);
    let (sn, cs) = SLOPE.to_radians().sin_cos();
    let ground: GroundFn = Arc::new(move |face, i, j, _| {
        let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
        let y = (geodetic_to_ecef(la, lo, 2500.0) - o).dot(north);
        (2500.0 + y * sn / cs, up * cs - north * sn)
    });
    let t = Talus::new(ground, Arc::new(move |_, _, _| (1.0, lith)));
    let (key, _) = normal_to_key(up, 32);
    let (ti, tj) = (key.i >> (32 - SUPPLY), key.j >> (32 - SUPPLY));
    for k in 0..9 {
        t.supply.get((key.face, ti + k % 3 - 1, tj + k / 3 - 1), || Supply { small: vec![small as f32; N * N], big: vec![big as f32; N * N], lith: vec![lith; N * N], peak: 1.0 });
    }
    let reach = (1.5 * HALF_M / 0.0023) as u32;
    let mut keys = Vec::new();
    for m in 0..LAYERS as u8 {
        let s = 32 - tile_level(m);
        for a in (key.i - reach) >> s..=(key.i + reach) >> s {
            for b in (key.j - reach) >> s..=(key.j + reach) >> s {
                keys.push((m, key.face, a, b));
            }
        }
    }
    keys.par_iter()
        .rev()
        .flat_map_iter(|&k| {
            t.tile(k)
                .iter()
                .map(|b| {
                    let rel = b.centre - o;
                    let local = DMat3::from_cols(east, north, up).transpose();
                    Placed { b: *b, class: size_class(k.0), c: local * rel, ax: local * b.axes }
                })
                .filter(|p| p.c.x.abs() < HALF_M + p.b.half.x && p.c.y.abs() < HALF_M + p.b.half.x)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
#[ignore = "measurement, writes STW_AGREE_OUT"]
fn agree_dump() {
    let dir = std::env::var("STW_AGREE_OUT").expect("STW_AGREE_OUT");
    let shapes: Vec<_> = (0..ARCHETYPES).map(|k| mesh(k, 2)).collect();
    let (sn, cs) = SLOPE.to_radians().sin_cos();
    let ground = DVec3::new(0.0, -sn, cs);
    let dir_of = |az: f64, el: f64| DVec3::new(az.to_radians().sin() * el.to_radians().cos(), az.to_radians().cos() * el.to_radians().cos(), el.to_radians().sin());
    // seen from above, and from across a valley to the south; suns behind the viewer and in front
    let views = [dir_of(180.0, 90.0), dir_of(180.0, 10.0)];
    let suns: Vec<DVec3> = [20.0, 45.0, 65.0].iter().flat_map(|&e| [dir_of(150.0, e), dir_of(330.0, e)]).collect();
    let covers = [(0.9, 0.0), (0.5, 0.3), (0.2, 0.7)];
    for (ci, &(small, big)) in covers.iter().enumerate() {
        let patches: Vec<_> = (0..6).map(|a| patch(small, big, 2, a)).collect();
        eprintln!("cover {small} {big}: {} blocks", patches.iter().map(|p| p.len()).sum::<usize>());
        for kmin in 0..CLASSES as u8 {
            let rows: Vec<Vec<f32>> = patches
                .par_iter()
                .map(|p| {
                    let shade: Vec<Ortho> = suns
                        .iter()
                        .map(|&s| {
                            let mut m = Ortho::new(s, HALF_M, SUN_PX);
                            m.draw(p, &shapes, kmin);
                            m
                        })
                        .collect();
                    let mut out = Vec::new();
                    for (vi, &v) in views.iter().enumerate() {
                        let mut m = Ortho::new(v, SEEN_M, PX);
                        m.draw(p, &shapes, kmin);
                        for y in 0..PX {
                            for x in 0..PX {
                                let k = y * PX + x;
                                let s = 2.0 * SEEN_M / PX as f64;
                                let base = m.r * ((x as f64 + 0.5) * s - SEEN_M) + m.u * ((y as f64 + 0.5) * s - SEEN_M);
                                let zg = -base.dot(ground) / v.dot(ground);
                                let hit = m.id[k] != u32::MAX && m.z[k] as f64 > zg;
                                let pos = base + v * if hit { m.z[k] as f64 } else { zg };
                                let mut r = [0f32; 16];
                                r[0] = vi as f32;
                                r[1] = -1.0;
                                let mut n = ground;
                                if hit {
                                    let o = &p[(m.id[k] >> 8) as usize];
                                    let vt = &shapes[o.b.kind as usize][3 * (m.id[k] & 255) as usize];
                                    n = (o.ax * (DVec3::new(vt.n[0] as f64, vt.n[1] as f64, vt.n[2] as f64) / o.b.half)).normalize();
                                    r[1] = o.class as f32;
                                    r[5] = (hash(o.b.seed ^ 0xa5) & 255) as f32 / 255.0;
                                    r[6] = vt.p[3];
                                    r[7] = vt.n[3];
                                    r[8] = o.b.age;
                                }
                                (r[2], r[3], r[4]) = (n.x as f32, n.y as f32, n.z as f32);
                                for (q, sm) in shade.iter().enumerate() {
                                    let (a, b, z) = sm.px(pos + n * 0.006);
                                    let inside = a >= 0.0 && b >= 0.0 && (a as usize) < SUN_PX && (b as usize) < SUN_PX;
                                    r[9 + q] = if inside && (sm.z[b as usize * SUN_PX + a as usize] as f64) > z + 0.004 { 0.0 } else { 1.0 };
                                }
                                r[15] = kmin as f32;
                                out.extend(r);
                            }
                        }
                    }
                    out
                })
                .collect();
            std::fs::write(format!("{dir}/c{ci}_k{kmin}.f32"), bytemuck::cast_slice(&rows.concat())).unwrap();
        }
    }
}
