//! Runs one landform generator over a window of `drainage.py`, which writes FORMS and the forms' modules here.
//!     drainage_forms FORM IN OUT WEST NORTH THREADS      (1 m grid of N x N, rows run south)
//! In: 10 floats per place (elev, grad east, north, curvature along, across, area, above channel, cliff above,
//! rock, ground 0 to 9 or -1 for "the ground this form likes best"). Out: dh and weight per place.
use site::*;

/*FORMS*/

const N: usize = 512;
const GROUNDS: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
    Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
const SEED: [u32; 4] = [11, 22, 33, 48];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f32> = std::fs::read(&a[2]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let (_, relief, weight) = FORMS[a[1].parse::<usize>().unwrap()];
    let (west, north, threads): (f64, f64, usize) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let site = move |x: usize, y: usize| {
        let f = &v[(y * N + x) * 10..][..10];
        let s = Site::flat(west + x as f64 + 0.5, north - y as f64 - 0.5, [f[1], f[2]], Ground::Colluvium);
        let s = Site { elev: f[0], curv: [f[3], f[4]], area: f[5], above_channel: f[6], cliff_above: f[7], rock: f[8], ..s };
        if f[9] >= 0.0 { return Site { ground: GROUNDS[f[9] as usize], ..s }; }
        GROUNDS.map(|ground| Site { ground, ..s }).into_iter().max_by(|a, b| weight(a).total_cmp(&weight(b))).unwrap()
    };
    // The fields at any address of the window, for a cell mean taken once with the real fields.
    let corner = Site::flat(west, north, [0.0; 2], Ground::Till);
    let at = site.clone();
    let _ = FIELDS.set(Box::new(move |i, j| {
        let p = |d: u32| ((d as i32 as f32 / 512.0) as i32).clamp(0, N as i32 - 1) as usize;
        Site { i, j, ..at(p(i.wrapping_sub(corner.i)), p(corner.j.wrapping_sub(j))) }
    }));
    let mut out = vec![[0f32; 2]; N * N];
    std::thread::scope(|t| for (k, part) in out.chunks_mut(N * N.div_ceil(threads)).enumerate() {
        let site = &site;
        t.spawn(move || for (c, o) in part.iter_mut().enumerate() {
            let s = site(c % N, c / N + k * N.div_ceil(threads));
            let w = weight(&s);
            *o = [if w > 0.0 { relief(&s, SEED).dh } else { 0.0 }, w];
        });
    });
    std::fs::write(&a[3], out.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
