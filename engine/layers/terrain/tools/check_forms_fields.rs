/// Appended to form-place's fields.rs by check_forms.sh: the same functions on a plain 16 m grid.
pub mod check {
    use super::*;
    pub fn grid(h: &[f32], n: usize, lith: u8) -> Vec<f32> {
        let m = [[16.0f64, 0.0], [0.0, 16.0]];
        let (area, above) = drain(h, n, [16.0, 16.0]);
        let z = |x: i64, y: i64| h[y.clamp(0, n as i64 - 1) as usize * n + x.clamp(0, n as i64 - 1) as usize];
        let at = |x: i64, y: i64| {
            let r = |y: i64| 0.25 * (z(x - 1, y) + z(x + 1, y)) + 0.5 * z(x, y);
            0.25 * (r(y - 1) + r(y + 1)) + 0.5 * r(y)
        };
        let form = |x: i64, y: i64| shape(std::array::from_fn(|b| std::array::from_fn(|a| at(x + a as i64 - 1, y + b as i64 - 1))), m);
        let f: Vec<_> = (0..n * n).map(|c| form((c % n) as i64, (c / n) as i64)).collect();
        let k = n / 2;
        let four = |c: usize| { let o = c / k * 2 * n + c % k * 2; [o, o + 1, o + n, o + n + 1] };
        let hc: Vec<f32> = (0..k * k).map(|c| four(c).iter().map(|&o| h[o]).sum::<f32>() / 4.0).collect();
        let gc: Vec<[f32; 2]> = (0..k * k).map(|c| [0, 1].map(|q| four(c).iter().map(|&o| f[o].0[q]).sum::<f32>() / 4.0)).collect();
        let cl = cliffs(&hc, &gc, k, [[32.0, 0.0], [0.0, 32.0]]);
        let mut out = Vec::with_capacity(n * n * 15);
        for c in 0..n * n {
            let (x, y) = (c % n, c / n);
            let near = |v: usize| (v / 2, if v % 2 == 0 { (v / 2).saturating_sub(1) } else { (v / 2 + 1).min(k - 1) });
            let ((a, a1), (b, b1)) = (near(x), near(y));
            let cliff = 0.5625 * cl[b * k + a] + 0.1875 * (cl[b * k + a1] + cl[b1 * k + a]) + 0.0625 * cl[b1 * k + a1];
            let (g, q, t) = f[c];
            let slope = g[0].hypot(g[1]);
            let rock = 0.6 * smooth(0.7, 1.2, slope);
            let m2 = area[c] * 256.0;
            let kind = ground(lith, rock, slope, h[c], m2, above[c]);
            out.extend([h[c], g[0], g[1], q[0], q[1], m2.log2(), above[c], cliff, rock, 32.0, 0.0, 0.0, 32.0, t]);
            out.push(KINDS.iter().position(|v| *v == kind).unwrap() as f32);
        }
        out
    }
    pub fn load(v: &[f32], n: usize, i0: i64, j0: i64) -> Fields {
        let cells = v.chunks_exact(15).map(|c| (std::array::from_fn(|k| c[k]), c[14] as u8)).collect();
        Fields { face: 4, i0: i0 + 1, j0: j0 + 1, n: n - 2, cells }
    }
}
