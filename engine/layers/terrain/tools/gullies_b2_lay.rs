//! Lays a gully generator (raw x weight, cell means out) on windows cut by landform_gullies.py:
//! `lay FILE.f32 ...` writes FILE.dh.f32. Fields: elev, gx, gy, along, across, log2 area, lidar; 1 m, rows run south.
#[path = "gullies.rs"]
mod gullies;
use gullies::site::*;

const N: usize = 256;

fn main() {
    for path in std::env::args().skip(1) {
        let v: Vec<f32> = std::fs::read(&path).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let f = |k: usize, r: usize, c: usize| v[(k * N + r) * N + c];
        let name = path.trim_end_matches(".f32");
        let (e, north) = name.rsplit('/').next().unwrap().split_once('_').unwrap();
        let (e, north): (f64, f64) = (e.parse().unwrap(), north.parse().unwrap());
        let (x0, y0) = ((e / 32.0).floor() * 32.0 - 440_000.0, (north / 32.0).floor() * 32.0 - 4_500_000.0);
        let raw: Vec<f32> = (0..N * N).map(|q| {
            let (r, c) = (q / N, q % N);
            let mut s = Site::flat(x0 + c as f64 + 0.5, y0 + (N - 1 - r) as f64 + 0.5, [f(1, r, c), f(2, r, c)], Ground::Colluvium);
            (s.elev, s.curv, s.area) = (f(0, r, c), [f(3, r, c), f(4, r, c)], f(5, r, c).exp2());
            // Mixed second derivative from the gradient fields (as in gullies_harness.rs of form-gullies).
            let (a, b) = (r.clamp(1, N - 2), c.clamp(1, N - 2));
            let d = |k: usize| [(f(k, a, b + 1) - f(k, a, b - 1)) / 2.0, (f(k, a - 1, b) - f(k, a + 1, b)) / 2.0];
            let ([xx, xy], [_, yy], [p, q]) = (d(1), d(2), s.down());
            s.twist = -p * q * xx + (p * p - q * q) * xy + p * q * yy;
            gullies::raw(&s, [1, 2, 3, 4]) * gullies::weight(&s)
        }).collect();
        let k = |t: usize| { let t = (t % 32) as f32 / 32.0 + 1.0 / 64.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        let mean = |r: usize, c: usize| (0..1024).map(|q| raw[(r + q / 32) * N + c + q % 32]).sum::<f32>() / 1024.0;
        let m: Vec<f32> = (0..64).map(|q| mean(q / 8 * 32, q % 8 * 32)).collect();
        let out: Vec<u8> = (0..N * N).flat_map(|q| (raw[q] - m[q / N / 32 * 8 + q % N / 32] * k(q / N) * k(q % N)).to_le_bytes()).collect();
        std::fs::write(format!("{name}.dh.f32"), out).unwrap();
    }
}
