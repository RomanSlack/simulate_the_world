// How well zero_mean keeps the cell mean: which fields it holds, where it samples.
#[path = "../../layers/terrain/src/landforms/site.rs"] #[allow(dead_code)] mod site;
use site::*;
const S: u32 = 14;
fn land(i: u32, j: u32) -> Site { // smooth hills: elevation with gradient and curvature
    let mut s = Site::flat(0.0, 0.0, [0.0; 2], Ground::Limestone); s.i = i; s.j = j;
    let (x, y) = (f64::from(i) / 512.0, f64::from(j) / 512.0); // metres, 32 m cells
    let (mut e, mut g, mut h) = (1800.0, [0.0f64; 2], [0.0f64; 3]);
    for (l, a, t) in [(700.0, 90.0, 0.3f64), (330.0, 25.0, 1.4), (150.0, 6.0, 2.5), (90.0, 2.0, 0.9)] {
        let k = [std::f64::consts::TAU / l * t.cos(), std::f64::consts::TAU / l * t.sin()];
        let p = (k[0] * x + k[1] * y) % std::f64::consts::TAU; let (sn, cs) = p.sin_cos();
        e += a * sn; g[0] += a * k[0] * cs; g[1] += a * k[1] * cs;
        h[0] -= a * k[0] * k[0] * sn; h[1] -= a * k[0] * k[1] * sn; h[2] -= a * k[1] * k[1] * sn;
    }
    let n = g[0].hypot(g[1]).max(1e-9); let d = [-g[0] / n, -g[1] / n];
    s.elev = e as f32; s.grad = [g[0] as f32, g[1] as f32];
    s.curv = [(h[0]*d[0]*d[0] + 2.0*h[1]*d[0]*d[1] + h[2]*d[1]*d[1]) as f32, (h[0]*d[1]*d[1] - 2.0*h[1]*d[0]*d[1] + h[2]*d[0]*d[0]) as f32];
    s
}
fn carry(s: &Site, i: u32, j: u32, order: u32) -> Site {
    let (a, b) = (i.wrapping_sub(s.i) as i32 as f32 / 512.0, j.wrapping_sub(s.j) as i32 as f32 / 512.0);
    let mut p = Site { i, j, ..*s };
    if order >= 1 { p.elev += s.grad[0] * a + s.grad[1] * b; }
    if order >= 2 { let d = s.down(); let (u, v) = (a*d[0] + b*d[1], -a*d[1] + b*d[0]);
        p.elev += 0.5 * (s.curv[0]*u*u + s.curv[1]*v*v);
        p.grad[0] += s.curv[0]*u*d[0] - s.curv[1]*v*d[1]; p.grad[1] += s.curv[0]*u*d[1] + s.curv[1]*v*d[0]; }
    p
}
fn pts(kind: u32) -> Vec<(u32, u32)> { (0..64u32).map(|k| if kind == 0 { ((k % 8) * 2048 + 1024, (k / 8) * 2048 + 1024) } else { (k << 8 | 128, k.reverse_bits() >> 26 << 8 | 128) }).collect() }
fn ledge(s: &Site) -> f32 { let t = (s.elev / 4.0).rem_euclid(1.0); 0.6 * ((t * 8.0).min((1.0 - t) * 1.14) - 0.5) }
fn gully(s: &Site) -> f32 { let mut h = 0.0; let d = s.down(); let (ci, cj) = s.cell(19);
    for b in 0..3 { for a in 0..3 { let (x, y) = (ci + a - 1, cj + b - 1); let o = s.from_cell(19, x, y);
        let v = o[0] * d[1] - o[1] * d[0]; let r = 1.0 - (o[0]*o[0] + o[1]*o[1]) / 256.0;
        if r > 0.0 { h -= r * r * (1.0 - v.abs() / 3.0).max(0.0) * unit(hash([1,2,3,4], 4, 19, x, y, 0)[0]) * s.slope(); } } } h }
fn bumps(s: &Site) -> f32 { let mut h = 0.0; let (ci, cj) = s.cell(21); let o = s.from_cell(21, ci, cj); let r = 1.0 - (o[0]*o[0] + o[1]*o[1]) / 4.0; if r > 0.0 { h += 0.3 * r * r; } h }
fn bench(s: &Site) -> f32 { let t = (s.elev - 1800.0) / 6.0; 2.0 * (-t * t).exp() }
fn main() {
    let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
    for (name, f) in [("ledge", ledge as fn(&Site) -> f32), ("gully", gully), ("bench", bench), ("bumps L21", bumps)] {
        for lat in 0..2 { let pt = pts(lat); for order in 0..4 {
            let (mut e2, mut worst, mut r2) = (0.0f64, 0.0f64, 0.0f64); let nc = 60;
            for c in 0..nc { let (i0, j0) = ((40_000 + c * 7) << S, (39_000 + c * 13) << S);
                let exact: f32 = pt.iter().map(|&(a, b)| f(&land(i0 + a, j0 + b))).sum::<f32>() / 64.0;
                let mut m = 0.0f64;
                for y in 0..40 { for x in 0..40 { let (a, b) = (x * 409 + 200, y * 409 + 210); let s = land(i0 + a, j0 + b);
                    let mean = if order == 3 { exact } else { pt.iter().map(|&(a, b)| f(&carry(&s, i0 + a, j0 + b, order))).sum::<f32>() / 64.0 };
                    let v = f64::from(f(&s) - mean * k(a as f32 / 16384.0) * k(b as f32 / 16384.0)); m += v; r2 += v * v; } }
                m /= 1600.0; e2 += m * m; worst = worst.max(m.abs()); }
            println!("{name:10} lattice {} fields {:9} mean rms {:.4} worst {:.4} relief rms {:.3}", ["8x8", "ham"][lat as usize], ["held", "linear", "quadratic", "per cell"][order as usize], (e2 / f64::from(nc)).sqrt(), worst, (r2 / f64::from(nc * 1600)).sqrt());
        } }
    }
}
