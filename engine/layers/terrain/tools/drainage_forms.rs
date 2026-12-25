//! Lays a blend of landform generators over a window of `drainage.py`, which writes FORMS and their modules here.
//!     drainage_forms SET IN OUT WEST NORTH THREADS MEAN      (1 m grid of N x N, rows run south)
//! SET: numbers in FORMS, joined by commas. Blend as in `landforms/mod.rs`: sum(w raw) / max(1, sum w), then the
//! mean of every level-18 cell taken out once. MEAN: none, bump (as form-sum does) or scale (the proposal).
//! In: 10 floats per place (elev, grad east, north, curvature along, across, area, above channel, cliff above,
//! rock, ground 0 to 9 or -1 for "the ground these forms like best"). Out: dh and sum of weights per place.
use site::*;

/*FORMS*/

const N: usize = 512;
const CELLS: usize = N / 32;
const GROUNDS: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
    Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
const SEED: [u32; 4] = [11, 22, 33, 48];

/// 1 inside a cell, 0 with zero slope at its edge.
fn window(t: f32) -> f32 { let e = |x: f32| { let x = (x / 0.2).min(1.0); x * x * (3.0 - 2.0 * x) }; e(t) * e(1.0 - t) }
/// What stands above and what is cut below, both 0 or more, joined softly over `e`. Their difference is `h`.
fn split(h: f32, e: f32) -> (f32, f32) { let r = h.hypot(e); (0.5 * (r + h), 0.5 * (r - h)) }

/// Mean, softness, and how much to scale what stands above and what is cut, so that the mean goes.
/// Too low: raise the banks, up to twice, then make the cuts shallower. Too high: lower the banks, then cut deeper.
fn numbers(v: &[(f32, f32); 64]) -> [f32; 4] {
    let m = v.iter().map(|x| x.0).sum::<f32>() / 64.0;
    let e = 0.5 * v.iter().map(|x| x.0.abs()).sum::<f32>() / 64.0;
    if e < 1e-6 { return [0.0; 4]; }
    let (mut p, mut q) = (1e-9, 1e-9);
    for &(h, w) in v { let (a, b) = split(h, e); p += w * a / 64.0; q += w * b / 64.0; }
    let up = (-m / p).clamp(-0.9, 1.0);
    [m, e, up, ((-m - up * p) / q).clamp(-1.0, 0.95)]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = std::fs::read(&a[2]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let set: Vec<Form> = a[1].split(',').map(|k| FORMS[k.parse::<usize>().unwrap()]).collect();
    let (west, north, threads): (f64, f64, usize) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let mean = a[7].as_str();
    let sum = |s: &Site| set.iter().map(|f| (f.2)(s)).sum::<f32>();
    let blend = |s: &Site| {
        let (mut h, mut all) = (0.0, 0.0);
        for f in &set { let w = (f.2)(s); if w > 0.0 { h += w * (f.1)(s, SEED); all += w; } }
        (h / all.max(1.0), all)
    };
    let site = |x: usize, y: usize| {
        let f = &v[(y * N + x) * 10..][..10];
        let s = Site::flat(west + x as f64 + 0.5, north - y as f64 - 0.5, [f[1], f[2]], Ground::Colluvium);
        let s = Site { elev: f[0], curv: [f[3], f[4]], area: f[5], above_channel: f[6], cliff_above: f[7], rock: f[8], ..s };
        if f[9] >= 0.0 { return Site { ground: GROUNDS[f[9] as usize], ..s }; }
        GROUNDS.map(|ground| Site { ground, ..s }).into_iter().max_by(|a, b| sum(a).total_cmp(&sum(b))).unwrap()
    };
    let mut out = vec![[0f32; 2]; N * N];
    // One band of level-18 cells at a time.
    let next = std::sync::Mutex::new(out.chunks_mut(N * 32).enumerate());
    std::thread::scope(|t| for _ in 0..threads { t.spawn(|| loop {
        let Some((cy, part)) = next.lock().unwrap().next() else { break };
        for cx in 0..CELLS {
            let n = numbers(&std::array::from_fn(|k| {
                let (x, y) = (k as u32 * 256 + 2 + 4 * (k as u32 * 27 & 63), (k as u32 * 19 & 63) * 256 + 2 + 4 * (k as u32 * 45 & 63));
                let s = site(cx * 32 + (x / 512) as usize, cy * 32 + (y / 512) as usize);
                (blend(&s).0, window(x as f32 / 16384.0) * window(y as f32 / 16384.0))
            }));
            for y in 0..32 { for x in 0..32 {
                let s = site(cx * 32 + x, cy * 32 + y);
                let (h, all) = blend(&s);
                let [u, v] = s.uv(COARSE);
                let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
                let (a, b) = split(h, n[1]);
                part[y * N + cx * 32 + x] = [match mean {
                    "none" => h,
                    "bump" => h - n[0] * k(u) * k(v),
                    _ => h + window(u) * window(v) * (n[2] * a + n[3] * b),
                }, all];
            } }
        }
    }); });
    std::fs::write(&a[3], out.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
