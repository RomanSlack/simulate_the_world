//! Lays the gully generator on the windows cut by landform_gullies.py: `harness FILE.f32 ...`.
#[path = "gullies.rs"]
mod gullies;
use gullies::site::*;

fn main() {
    for path in std::env::args().skip(1) {
        let v: Vec<f32> = std::fs::read(&path).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let n = 256;
        let f = |k: usize, r: usize, c: usize| v[(k * n + r) * n + c];
        let name = path.trim_end_matches(".f32");
        let (e, north) = name.rsplit('/').next().unwrap().split_once('_').unwrap();
        let (e, north): (f64, f64) = (e.parse().unwrap(), north.parse().unwrap());
        let (x0, y0) = ((e / 32.0).floor() * 32.0 - 440_000.0, (north / 32.0).floor() * 32.0 - 4_500_000.0);
        let at = |r: usize, c: usize| {
            let mut s = Site::flat(x0 + c as f64 + 0.5, y0 + (n - 1 - r) as f64 + 0.5, [f(1, r, c), f(2, r, c)], Ground::Colluvium);
            (s.elev, s.curv, s.area) = (f(0, r, c), [f(3, r, c), f(4, r, c)], f(5, r, c).exp2());
            s
        };
        // The mean of each cell once, every sample with its own fields (what the engine should do).
        let k = |t: usize| { let t = (t % 32) as f32 / 32.0 + 1.0 / 64.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        let raw: Vec<f32> = (0..n * n).map(|q| gullies::raw(&at(q / n, q % n), [1, 2, 3, 4])).collect();
        let mean = |r: usize, c: usize| (0..1024).map(|q| raw[(r / 32 * 32 + q / 32) * n + c / 32 * 32 + q % 32]).sum::<f32>() / 1024.0;
        let m: Vec<f32> = (0..64).map(|q| mean(q / 8 * 32, q % 8 * 32)).collect();
        println!("{name} cell mean rms {:.2}", (m.iter().map(|v| v * v).sum::<f32>() / 64.0).sqrt());
        let out: Vec<u8> = (0..n * n).flat_map(|q| (raw[q] - m[q / n / 32 * 8 + q % n / 32] * k(q / n) * k(q % n)).to_le_bytes()).collect();
        std::fs::write(format!("{name}.dh.f32"), out).unwrap();
    }
}
