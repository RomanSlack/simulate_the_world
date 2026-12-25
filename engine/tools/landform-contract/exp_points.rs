// Error of the 64-point cell mean against a 128 x 128 midpoint mean, by point set and feature.
#[path = "../../layers/terrain/src/landforms/site.rs"] #[allow(dead_code)] mod site;
use site::*;
fn main() {
    let ham = |k: u32| (k << 8 | 128, k.reverse_bits() >> 26 << 8 | 128);
    let r1 = |g: u32| move |k: u32| (k << 8 | 128, (k * g % 64) << 8 | 128);
    let mid = |k: u32| ((k % 8) * 2048 + 1024, (k / 8) * 2048 + 1024);
    let sets: Vec<(&str, Vec<(u32, u32)>)> = vec![("mid", (0..64).map(mid).collect()), ("ham", (0..64).map(ham).collect()), ("r19", (0..64).map(r1(19)).collect()), ("r27", (0..64).map(r1(27)).collect()), ("r11", (0..64).map(r1(11)).collect()), ("r19b", (0..64u32).map(|k| (k << 8 | (k * 27 & 63) << 2 | 2, (k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2)).collect())];
    let blobs = |s: &Site, l: u32, jit: f32| { let mut h = 0.0; let w = 2f32.powi(18 - l as i32) * 32.0; for (x, y) in s.around(l) { let r = hash([1, 2, 3, 4], 4, l, x, y, 0); let d = s.from_cell(l, x, y);
        let (a, b) = (d[0] / w + (unit(r[1]) - 0.5) * jit, d[1] / w + (unit(r[2]) - 0.5) * jit); let q = 1.0 - 2.0 * (a * a + b * b); if q > 0.0 { h += q * q * unit(r[0]); } } h };
    let waves = |s: &Site, w: f32| ((s.i >> 0) as f32 / 512.0 / w * 0.8 + (s.j % (1 << 26)) as f32 / 512.0 / w * 0.6).fract().abs();
    print!("{:14}", "rms error"); for (n, _) in &sets { print!("{n:>8}"); } println!();
    let mut row = |name: String, f: &dyn Fn(&Site) -> f32| {
        print!("{name:14}");
        for (_, p) in &sets { let mut e = 0.0f64; for c in 0..60u32 {
            let at = |a: u32, b: u32| { let mut s = Site::flat(0.0, 0.0, [0.3, 0.0], Ground::Till); s.i = (c * 7 + 3) << 14 | a; s.j = (c * 13 + 5) << 14 | b; f64::from(f(&s)) };
            let t: f64 = (0..128 * 128).map(|k| at(k % 128 * 128 + 64, k / 128 * 128 + 64)).sum::<f64>() / 16384.0;
            let m: f64 = p.iter().map(|&(a, b)| at(a, b)).sum::<f64>() / 64.0; e += (m - t).powi(2); }
            print!("{:8.4}", (e / 60.0).sqrt()); } println!(); };
    for l in 18..26 { for jit in [0.0, 0.5] { row(format!("blob L{l} j{jit}"), &|s| blobs(s, l, jit)); } }
    for w in [40.0, 16.0, 7.0, 3.0, 1.3] { row(format!("saw {w} m"), &|s| waves(s, w)); }
}
