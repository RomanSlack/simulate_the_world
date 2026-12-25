/// Appended to form-place's fields.rs by check_forms.sh: the same functions on a plain 16 m grid.
pub mod check {
    use super::*;
    /// `x0`, `y0`: south-west corner in m from 440000 4500000. `map`: form-place's geologic map of Utah.
    pub fn grid(h: &[f32], n: usize, x0: f64, y0: f64, map: &[u8]) -> Vec<f32> {
        let map = GroundMap::read(map).expect("ground map");
        let m = [[16.0f64, 0.0], [0.0, 16.0]];
        let (area, above) = drain(h, n, [16.0, 16.0]);
        let river = riverside(h, &area, n, [16.0, 16.0]);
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
            let (i, j) = address(x0 + x as f64 * 16.0 + 440_008.0, y0 + y as f64 * 16.0 + 4_500_008.0);
            let mapped = map.at(4, i >> 14, j >> 14).unwrap_or(if slope > 0.35 { Ground::Limestone } else { Ground::Alluvium });
            let kind = ground(mapped, rock, slope, river[c]);
            out.extend([h[c], g[0], g[1], q[0], q[1], m2.log2(), above[c], cliff, rock, 32.0, 0.0, 0.0, 32.0, t]);
            out.push(KINDS.iter().position(|v| *v == kind).unwrap() as f32);
        }
        out
    }
    pub fn load(v: &[f32], n: usize, i0: i64, j0: i64) -> Fields {
        let cells = v.chunks_exact(15).map(|c| (std::array::from_fn(|k| c[k]), c[14] as u8)).collect();
        Fields { face: 4, i0: i0 + 1, j0: j0 + 1, n: n - 2, cells }
    }
    /// Address on cube face 4 of UTM zone 12 metres (inverse transverse Mercator, Snyder 1987).
    fn address(east: f64, north: f64) -> (u32, u32) {
        let (a, e2) = (6_378_137.0f64, 0.006_694_379_990_14f64);
        let ep = e2 / (1.0 - e2);
        let mu = north / 0.9996 / (a * (1.0 - e2 / 4.0 - 3.0 * e2 * e2 / 64.0));
        let e1 = (1.0 - (1.0 - e2).sqrt()) / (1.0 + (1.0 - e2).sqrt());
        let p = mu + 1.5 * e1 * (2.0 * mu).sin() + 21.0 / 16.0 * e1 * e1 * (4.0 * mu).sin();
        let (sp, cp) = p.sin_cos();
        let (t, c) = ((sp / cp).powi(2), ep * cp * cp);
        let (n, r) = (a / (1.0 - e2 * sp * sp).sqrt(), a * (1.0 - e2) / (1.0 - e2 * sp * sp).powf(1.5));
        let d = (east - 500_000.0) / (n * 0.9996);
        let lat = p - n * sp / cp / r * (d * d / 2.0 - (5.0 + 3.0 * t + 10.0 * c) * d.powi(4) / 24.0);
        let lon = (-111.0f64).to_radians() + (d - (1.0 + 2.0 * t + c) * d.powi(3) / 6.0) / cp;
        let v = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
        let w = -v[1];
        let q = |u: f64| if u >= 0.0 { (3.0 * u + 1.0).sqrt() / 2.0 } else { 1.0 - (1.0 - 3.0 * u).sqrt() / 2.0 };
        ((q(-v[2] / w) * 4_294_967_296.0) as u32, (q(v[0] / w) * 4_294_967_296.0) as u32)
    }
    /// The same place at its true address, for forms that ask where on the planet they are.
    pub fn real(s: Site, east: f64, north: f64) -> Site {
        let (i, j) = address(east, north);
        let m = metric(4, i64::from(i >> SHIFT), i64::from(j >> SHIFT)).map(|r| r.map(|x| 2.0 * x as f32));
        Site { i, j, metric: m, ..s }
    }
}
