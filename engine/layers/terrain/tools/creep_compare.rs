//! Lays soil-slope generators on the coarse fields of lidar windows, for `creep_compare.py`, which
//! copies site.rs and the generators beside this file with `mod site;` made public.
//!     ./creep_compare FIELDS.f32 N WINDOWS OUT.f32 SEED
//! FIELDS: per window five N x N planes (gradient east, north, curvature along, across, height), rows run
//! south, 1 m apart. OUT: per window one plane per generator. The mean of each 32 m cell is taken out
//! once, over its 1024 points, with the bump of `site::zero_mean`, as form-sum does in pages.
mod creep_b2;
#[cfg(rival)]
mod creep;

macro_rules! lay {
    ($g:ident, $f:expr, $n:expr, $w:expr, $seed:expr) => {{
        let (f, n, w): (&[f32], usize, usize) = ($f, $n, $w);
        let p = |k: usize, c: usize| f[k * n * n + c];
        let t = std::time::Instant::now();
        let mut h = (0..n * n).map(|c| {
            let (x, y) = ((c % n) as f64 + 0.5 + 4096.0 * w as f64, 8192.0 - ((c / n) as f64 + 0.5));
            let mut s = $g::site::Site::flat(x, y, [p(0, c), p(1, c)], $g::site::Ground::Colluvium);
            s.curv = [p(2, c), p(3, c)];
            s.elev = p(4, c);
            $g::raw(&s, [2026, 12, 25, $seed])
        }).collect::<Vec<f32>>();
        if w == 0 { println!("{}: {:.2} us per call", stringify!($g), t.elapsed().as_secs_f64() * 1e6 / (n * n) as f64); }
        let k = |t: usize| { let t = (t % 32) as f32 / 32.0 + 1.0 / 64.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        for q in 0..n * n / 1024 {
            let (x, y) = (q % (n / 32) * 32, q / (n / 32) * 32);
            let m = (0..1024).map(|c| h[(y + c / 32) * n + x + c % 32]).sum::<f32>() / 1024.0;
            for c in 0..1024 { h[(y + c / 32) * n + x + c % 32] -= m * k(c / 32) * k(c); }
        }
        h
    }};
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (n, m): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let f: Vec<f32> = std::fs::read(&a[1]).unwrap().chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let seed: u32 = a[5].parse().unwrap();
    let mut out = vec![];
    for w in 0..m {
        let g = &f[w * 5 * n * n..(w + 1) * 5 * n * n];
        out.extend(lay!(creep_b2, g, n, w, seed));
        #[cfg(rival)]
        out.extend(lay!(creep, g, n, w, seed));
    }
    std::fs::write(&a[4], out.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}
