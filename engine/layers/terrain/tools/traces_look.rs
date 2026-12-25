//! Lays the trails of `landforms/traces.rs` on a real coarse surface: numbers and a map.
//!     rustc --edition 2024 -O traces_look.rs && ./traces_look COARSE.f32 N DX OUT.f32 SIZE_M
//! COARSE: N x N heights, rows run north, DX metres apart. OUT: SIZE_M squared at 1 m in the middle,
//! two planes: height added, bare share.
#[allow(dead_code)]
#[path = "../src/landforms/traces.rs"]
mod traces;
use traces::{cover, walk, Ground, Net, Site};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (n, dx, size): (usize, f64, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[5].parse().unwrap());
    let h: Vec<f32> = std::fs::read(&a[1]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    // Metre 0 is the middle. Quadratic B-spline: smooth height and gradient, as the interpolated fields have.
    let b2 = |t: f64| [0.5 * (1.0 - t) * (1.0 - t), 0.75 - (t - 0.5) * (t - 0.5), 0.5 * t * t];
    let z = |x: f64, y: f64| {
        let g = |v: f64| (v / dx + n as f64 / 2.0).clamp(2.0, n as f64 - 3.0);
        let (u, v) = (g(x), g(y));
        let (wu, wv) = (b2(u.fract()), b2(v.fract()));
        let mut s = 0.0;
        for q in 0..3 { for p in 0..3 { s += wu[p] * wv[q] * f64::from(h[(v as usize + q - 1) * n + u as usize + p - 1]); } }
        s
    };
    let xy = |i: u32, j: u32| ((f64::from(i) / 16384.0 - 40_000.0) * 32.0, (f64::from(j) / 16384.0 - 40_000.0) * 32.0);
    let height = |i: u32, j: u32| { let (x, y) = xy(i, j); z(x, y) as f32 };
    let site = |i: u32, j: u32| {
        let (x, y) = xy(i, j);
        let e = 1.0;
        let grad = [((z(x + e, y) - z(x - e, y)) / 2.0) as f32, ((z(x, y + e) - z(x, y - e)) / 2.0) as f32];
        Site { i, j, elev: z(x, y) as f32, curv: [0.01; 2], ..Site::flat(0.0, 0.0, grad, Ground::Colluvium) }
    };
    let at = |x: f64| ((x / 32.0 + 40_000.0) * 16384.0) as u32;
    let half = size as f64 / 2.0;
    let (lo, hi) = (at(-half) >> 17, at(half) >> 17);
    let seed = [7, 11, 13, 17];
    let nets: Vec<Net> = (lo..=hi).flat_map(|j| (lo..=hi).map(move |i| (i, j))).map(|(i, j)| Net::new(4, i, j, [[32.0, 0.0], [0.0, 32.0]], seed, &height)).collect();
    let w = (hi - lo + 1) as usize;
    let (mut lost, mut all, mut steps, mut grade, mut ground) = (0, 0, 0usize, vec![], vec![]);
    for (k, t) in nets.iter().enumerate() {
        let c = (lo + (k % w) as u32, lo + (k / w) as u32);
        for e in t.edges.iter().filter(|e| (e.a.i >> 17, e.a.j >> 17) == c) {
            let Some(p) = e.along(&site(e.a.i, e.a.j)) else { continue };
            if e.use_(p.len) < 0.2 { continue; }
            all += 1;
            match walk(e, 1.0, &site) {
                Err(_) => lost += 1,
                Ok(v) => {
                    steps += v.len();
                    for q in v.windows(9).step_by(8) { grade.push((q[8].elev - q[0].elev).abs() / 8.0); ground.push(q[4].slope()); }
                }
            }
        }
    }
    grade.sort_by(f32::total_cmp);
    ground.sort_by(f32::total_cmp);
    let q = |v: &[f32], q: f32| v[(v.len() as f32 * q) as usize];
    println!("trails {all}, lost {lost}, {:.0} m/ha; grade p50 {:.3} p90 {:.3}; ground p50 {:.3} p90 {:.3}",
        steps as f64 / ((w * w) as f64 * 256.0 * 256.0 / 1e4), q(&grade, 0.5), q(&grade, 0.9), q(&ground, 0.5), q(&ground, 0.9));
    // Bare spots more than 9 m from every walked trail are stray pieces.
    let mut near = vec![false; size * size];
    for e in nets.iter().flat_map(|t| &t.edges) { if let Ok(v) = walk(e, 2.0, &site) { for s in v {
        let (x, y) = xy(s.i, s.j);
        let (x, y) = ((x + half) as i32, (y + half) as i32);
        for b in -9..=9 { for a in -9..=9 { if a * a + b * b <= 81 && (0..size as i32).contains(&(x + a)) && (0..size as i32).contains(&(y + b)) { near[(y + b) as usize * size + (x + a) as usize] = true; } } }
    } } }
    let (mut spots, mut stray) = (0, 0);
    let mut out = vec![0f32; size * size * 2];
    for y in 0..size { for x in 0..size {
        let (i, j) = (at(x as f64 - half + 0.5), at(y as f64 - half + 0.5));
        let c = cover(&site(i, j), seed, &nets[((j >> 17) - lo) as usize * w + ((i >> 17) - lo) as usize], 1.0);
        out[y * size + x] = c.dh;
        out[size * size + y * size + x] = c.bare;
        if c.litter < 1.0 && traces::trails(&site(i, j), &nets[((j >> 17) - lo) as usize * w + ((i >> 17) - lo) as usize], 1.0).bare > 0.1 { spots += 1; if !near[y * size + x] { stray += 1; if stray % 40 == 1 { let s = site(i, j); for e in &nets[((j >> 17) - lo) as usize * w + ((i >> 17) - lo) as usize].edges { if let Some(p) = e.along(&s) { if p.d.abs() < 9.0 { println!("stray at {x} {y}: {p:?}, use {:.2}, slope {:?}, walk {:?}", e.use_(p.len), s.grad, walk(e, 2.0, &site).map(|v| v.len())); } } } } } }
    } }
    println!("bare spots {spots}, stray {stray}");
    std::fs::write(&a[4], out.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}
