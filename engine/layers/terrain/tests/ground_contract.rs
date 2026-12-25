//! Exploration (to be replaced).
use glam::DVec2;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_terrain::morph::{cell_len, face_x, morph_factor};

/// 1080 lines, 60 degrees, 4 px target.
const K: f64 = 233.8;

/// Height terrain draws at (i, j) seen from `d` metres: the mesh of the selected level, morphed
/// as `cs_generate` and `vs_main` do.
fn drawn(t: &Terrain, face: u8, i: u64, j: u64, d: f64, g: f64) -> f64 {
    let (x, y) = (face_x(i), face_x(j));
    let mut v = 9u8;
    while v < 32 && cell_len(x, y, v as u32) * g / d > 1.0 / K {
        v += 1;
    }
    let h = |a: u64, b: u64, v: u8| t.height_at_key(face, a, b, DVec2::ZERO, v).0;
    let step = 1u64 << (32 - v);
    let m = morph_factor(d, x, y, v as u32, K);
    let vertex = |a: u64, b: u64| {
        let p = 2 * step;
        let (a0, b0) = (a / p * p, b / p * p);
        let (a1, b1) = (a0 + if a > a0 { p } else { 0 }, b0 + if b > b0 { p } else { 0 });
        let hc = 0.5 * (h(a0, b0, v - 1) + h(a1, b1, v - 1));
        h(a, b, v) * (1.0 - m) + m * hc
    };
    let (a, b) = (i / step * step, j / step * step);
    let (u, w) = ((i - a) as f64 / step as f64, (j - b) as f64 / step as f64);
    let (h00, h11) = (vertex(a, b), vertex(a + step, b + step));
    if u > w {
        let h10 = vertex(a + step, b);
        h00 + u * (h10 - h00) + w * (h11 - h10)
    } else {
        let h01 = vertex(a, b + step);
        h00 + w * (h01 - h00) + u * (h11 - h01)
    }
}

fn grid(t: &Terrain, face: u8, i: u64, j: u64, shift: u32, half: bool, level: u8) -> f64 {
    let s = 1u64 << shift;
    let o = if half { s / 2 } else { 0 };
    let (a, b) = ((i - o) / s * s + o, (j - o) / s * s + o);
    let (u, w) = ((i - a) as f64 / s as f64, (j - b) as f64 / s as f64);
    let h = |x: u64, y: u64| t.height_at_key(face, x, y, DVec2::ZERO, level).0;
    (h(a, b) * (1.0 - u) + h(a + s, b) * u) * (1.0 - w) + (h(a, b + s) * (1.0 - u) + h(a + s, b + s) * u) * w
}

#[test]
fn explore() {
    let t = Terrain::open_default().unwrap();
    println!("pages {}", t.store.root.display());
    let sites = [("olympus", 40.6576, -111.773), ("twin", 40.594, -111.721), ("blanche", 40.606, -111.6926), ("foothill", 40.66, -111.80), ("valley", 40.60, -111.90)];
    for (name, lat, lon) in sites {
        let (k, _) = normal_to_key(normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon)), 32);
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
        let pts: Vec<(u64, u64)> = (0..600).map(|_| (k.i as u64 - (1 << 18) + rnd() % (1 << 19), k.j as u64 - (1 << 18) + rnd() % (1 << 19))).collect();
        for (lo, hi) in [(0.94, 1.01), (0.70, 0.94), (0.0, 0.70)] {
            let sel: Vec<_> = pts.iter().copied().filter(|&(i, j)| {
                let c = t.height_at_key(k.face, i, j, DVec2::ZERO, 22).1.dot(stw_planet_shape::finest_to_normal(k.face, i, j));
                c >= lo && c < hi
            }).collect();
            if sel.len() < 20 { continue }
            for d in [8.0, 40.0, 150.0] {
                type F<'a> = (&'a str, Box<dyn Fn(u64, u64) -> f64 + 'a>);
                let f = k.face;
                let tr = &t;
                let calls: Vec<F> = vec![
                    ("pt22", Box::new(move |i, j| tr.height_at_key(f, i, j, DVec2::ZERO, 22).0)),
                    ("pt23", Box::new(move |i, j| tr.height_at_key(f, i, j, DVec2::ZERO, 23).0)),
                    ("pt24", Box::new(move |i, j| tr.height_at_key(f, i, j, DVec2::ZERO, 24).0)),
                    ("pt26", Box::new(move |i, j| tr.height_at_key(f, i, j, DVec2::ZERO, 26).0)),
                    ("con21c22", Box::new(move |i, j| grid(tr, f, i, j, 11, true, 22))),
                    ("con21c26", Box::new(move |i, j| grid(tr, f, i, j, 11, true, 26))),
                    ("shr22", Box::new(move |i, j| grid(tr, f, i, j, 10, false, 22))),
                    ("shr26", Box::new(move |i, j| grid(tr, f, i, j, 10, false, 26))),
                    ("grass", Box::new(move |i, j| grid(tr, f, i, j, 8, false, 26))),
                ];
                let mut line = format!("{name:9} cos>{lo:.2} n={:3} d={d:3}", sel.len());
                for (c, h) in &calls {
                    let mut e: Vec<f64> = sel.iter().map(|&(i, j)| h(i, j) - drawn(tr, f, i, j, d, 1.0)).collect();
                    e.sort_by(f64::total_cmp);
                    let q = |p: f64| e[((e.len() - 1) as f64 * p) as usize];
                    line += &format!(" | {c} {:+.2} {:+.2} {:+.2}", q(0.5), q(0.95), q(1.0));
                }
                println!("{line}");
            }
        }
    }
}
