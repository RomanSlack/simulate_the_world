//! Lays a blend of landform generators over a window of `drainage.py`, which writes FORMS and their modules here.
//!     drainage_forms SET IN OUT WEST NORTH THREADS      (2 m grid of N x N, rows run south)
//! SET: numbers in FORMS, joined by commas. drainage.py blends as `landforms/mod.rs` does, sum(w raw) / max(1, sum w), and
//! takes the cell means out. In: 10 floats per place (elev, grad east, north, curvature along, across, area, above
//! channel, cliff above, rock, ground 0 to 9 or -1 for "the ground these forms like best"). Out: raw, w per form.
use site::*;

/*FORMS*/

const N: usize = 256;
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
        let s = Site::flat(west + 2.0 * x as f64 + 1.0, north - 2.0 * y as f64 - 1.0, [f[1], f[2]], Ground::Colluvium);
        let s = Site { elev: f[0], curv: [f[3], f[4]], area: f[5], above_channel: f[6], cliff_above: f[7], rock: f[8], ..s };
        if f[9] >= 0.0 { return Site { ground: GROUNDS[f[9] as usize], ..s }; }
        GROUNDS.map(|ground| Site { ground, ..s }).into_iter().max_by(|a, b| sum(a).total_cmp(&sum(b))).unwrap()
    };
    // One form that hardly belongs here is not worth its time: python leaves windows under 0.2 out.
    if set.len() == 1 && (0..256).map(|k| sum(&site(k % 16 * 16 + 8, k / 16 * 16 + 8))).sum::<f32>() < 0.15 * 256.0 {
        return std::fs::write(&a[3], vec![0u8; N * N * 8]).unwrap();
    }
    let mut out = vec![0f32; N * N * 2 * set.len()];
    let next = std::sync::Mutex::new(out.chunks_mut(N * 2 * set.len()).enumerate());
    std::thread::scope(|t| for _ in 0..threads { t.spawn(|| loop {
        let Some((y, row)) = next.lock().unwrap().next() else { break };
        for (x, o) in row.chunks_mut(2 * set.len()).enumerate() {
            let s = site(x, y);
            for (o, f) in o.chunks_mut(2).zip(&set) {
                let w = (f.2)(&s);
                o.copy_from_slice(&[if w > 0.0 { (f.1)(&s, SEED) } else { 0.0 }, w]);
            }
        }
    }); });
    std::fs::write(&a[3], out.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
