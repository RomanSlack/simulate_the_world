//! Lays a blend of landform generators over a window of `drainage.py`, which writes FORMS and their modules here.
//!     drainage_forms SET IN OUT WEST NORTH THREADS      (1 m grid of N x N, rows run south)
//! SET: numbers in FORMS, joined by commas. Blend as in `landforms/mod.rs`: sum(w raw) / max(1, sum w); drainage.py
//! takes the cell means out. In: 10 floats per place (elev, grad east, north, curvature along, across, area, above
//! channel, cliff above, rock, ground 0 to 9 or -1 for "the ground these forms like best"). Out: height, sum of w.
use site::*;

/*FORMS*/

const N: usize = 512;
const GROUNDS: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
    Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
const SEED: [u32; 4] = [11, 22, 33, 48];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = std::fs::read(&a[2]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let set: Vec<Form> = a[1].split(',').map(|k| FORMS[k.parse::<usize>().unwrap()]).collect();
    let (west, north, threads): (f64, f64, usize) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let sum = |s: &Site| set.iter().map(|f| (f.2)(s)).sum::<f32>();
    let site = |x: usize, y: usize| {
        let f = &v[(y * N + x) * 10..][..10];
        let s = Site::flat(west + x as f64 + 0.5, north - y as f64 - 0.5, [f[1], f[2]], Ground::Colluvium);
        let s = Site { elev: f[0], curv: [f[3], f[4]], area: f[5], above_channel: f[6], cliff_above: f[7], rock: f[8], ..s };
        if f[9] >= 0.0 { return Site { ground: GROUNDS[f[9] as usize], ..s }; }
        GROUNDS.map(|ground| Site { ground, ..s }).into_iter().max_by(|a, b| sum(a).total_cmp(&sum(b))).unwrap()
    };
    let mut out = vec![[0f32; 2]; N * N];
    let next = std::sync::Mutex::new(out.chunks_mut(N).enumerate());
    std::thread::scope(|t| for _ in 0..threads { t.spawn(|| loop {
        let Some((y, row)) = next.lock().unwrap().next() else { break };
        for (x, o) in row.iter_mut().enumerate() {
            let s = site(x, y);
            let (mut h, mut all) = (0.0, 0.0);
            for f in &set { let w = (f.2)(&s); if w > 0.0 { h += w * (f.1)(&s, SEED); all += w; } }
            *o = [h / all.max(1.0), all];
        }
    }); });
    std::fs::write(&a[3], out.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
