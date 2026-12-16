// Per-tree directional coverage C(w) = 1 - mean transmittance over the tree's projected box,
// for full geometry (G0, G1, G2 BVHs) and for the voxel volume at every mip, sampled nearest
// (what the engine does) or trilinear. C along the sun direction is 1 - T of ADR 0010.

use crate::forest;
use rayon::prelude::*;

pub fn any_hit(v: &forest::Variant, lvl: usize, o: [f32; 3], d: [f32; 3]) -> bool {
    let nodes = &v.nodes[lvl];
    let prims = &v.prims[lvl];
    let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
    let mut stack = vec![0usize];
    while let Some(ni) = stack.pop() {
        let n = nodes[ni];
        let (mut t0, mut t1) = (0.0f32, 1e30f32);
        for k in 0..3 {
            let (a, b) = ((n.min[k] - o[k]) * inv[k], (n.max[k] - o[k]) * inv[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 > t1 {
            continue;
        }
        if n.n > 0 {
            for p in &prims[n.a as usize..(n.a + n.n) as usize] {
                if forest::hit_prim(p, o, d, 1e-6, 1e30).is_some() {
                    return true;
                }
            }
        } else {
            stack.push(n.a as usize);
            stack.push(n.a as usize + 1);
        }
    }
    false
}

pub fn vol_sigma(vol: &forest::Volume, m: usize, p: [f32; 3], dz: f32, linear: bool) -> f32 {
    let s = forest::S0 * (1u32 << m) as f32;
    let dims = vol.dims[m];
    let g = |x: i64, y: i64, z: i64| -> [f32; 2] {
        if x < 0 || y < 0 || z < 0 || x >= dims[0] as i64 || y >= dims[1] as i64 || z >= dims[2] as i64 {
            return [0.0, 0.0];
        }
        let d = vol.data[m][x as usize + dims[0] * (y as usize + dims[1] * z as usize)];
        [(d[0] + d[1]) * 0.5, d[2]]
    };
    let q = [(p[0] - vol.origin[0]) / s, (p[1] - vol.origin[1]) / s, (p[2] - vol.origin[2]) / s];
    let sv = if linear {
        let b = [q[0] - 0.5, q[1] - 0.5, q[2] - 0.5];
        let i = [b[0].floor(), b[1].floor(), b[2].floor()];
        let f = [b[0] - i[0], b[1] - i[1], b[2] - i[2]];
        let mut acc = [0.0f32; 2];
        for k in 0..8usize {
            let (dx, dy, dzz) = (k & 1, (k >> 1) & 1, k >> 2);
            let w = (if dx == 1 { f[0] } else { 1.0 - f[0] }) * (if dy == 1 { f[1] } else { 1.0 - f[1] }) * (if dzz == 1 { f[2] } else { 1.0 - f[2] });
            let v = g(i[0] as i64 + dx as i64, i[1] as i64 + dy as i64, i[2] as i64 + dzz as i64);
            acc[0] += w * v[0];
            acc[1] += w * v[1];
        }
        acc
    } else {
        g(q[0].floor() as i64, q[1].floor() as i64, q[2].floor() as i64)
    };
    (sv[0] * sv[0] * (1.0 - dz * dz) + sv[1] * sv[1] * dz * dz).sqrt()
}

pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

pub fn run(lib: &forest::Library, nv: usize, out: &std::path::Path) {
    let spacing = 0.02f32;
    let mut rows = String::new();
    for vi in 0..nv.min(lib.variants.len()) {
        let v = &lib.variants[vi];
        let vol = &lib.vols[vi];
        for &zen in &[0.0f32, 30.0, 50.0, 65.0, 80.0] {
            for &az in &[0.0f32, 45.0] {
                if zen < 1.0 && az > 0.0 {
                    continue;
                }
                let (zr, ar) = (zen.to_radians(), az.to_radians());
                let d = norm([zr.sin() * ar.cos() + 1e-7, zr.sin() * ar.sin() + 1e-7, -zr.cos()]);
                let up = if zen < 1.0 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
                let e1 = norm(cross(d, up));
                let e2 = cross(e1, d);
                let ctr = [(v.bmin[0] + v.bmax[0]) * 0.5, (v.bmin[1] + v.bmax[1]) * 0.5, (v.bmin[2] + v.bmax[2]) * 0.5];
                let (mut lo1, mut hi1, mut lo2, mut hi2) = (1e9f32, -1e9f32, 1e9f32, -1e9f32);
                for k in 0..8 {
                    let c = [
                        if k & 1 == 0 { v.bmin[0] } else { v.bmax[0] } - ctr[0],
                        if k & 2 == 0 { v.bmin[1] } else { v.bmax[1] } - ctr[1],
                        if k & 4 == 0 { v.bmin[2] } else { v.bmax[2] } - ctr[2],
                    ];
                    let a = c[0] * e1[0] + c[1] * e1[1] + c[2] * e1[2];
                    let b = c[0] * e2[0] + c[1] * e2[1] + c[2] * e2[2];
                    lo1 = lo1.min(a);
                    hi1 = hi1.max(a);
                    lo2 = lo2.min(b);
                    hi2 = hi2.max(b);
                }
                let n1 = ((hi1 - lo1) / spacing).ceil() as usize;
                let n2 = ((hi2 - lo2) / spacing).ceil() as usize;
                let back = 40.0f32;
                let origin = |k: usize| {
                    let a = lo1 + ((k % n1) as f32 + 0.5) * spacing;
                    let b = lo2 + ((k / n1) as f32 + 0.5) * spacing;
                    [ctr[0] + e1[0] * a + e2[0] * b - d[0] * back, ctr[1] + e1[1] * a + e2[1] * b - d[1] * back, ctr[2] + e1[2] * a + e2[2] * b - d[2] * back]
                };
                let n = n1 * n2;
                let geo: Vec<f64> = (0..3).map(|l| (0..n).into_par_iter().filter(|&k| any_hit(v, l, origin(k), d)).count() as f64 / n as f64).collect();
                let mut cn = Vec::new();
                let mut cl = Vec::new();
                for m in 0..forest::NMIP {
                    let st = forest::S0 * (1u32 << m) as f32 * 0.25;
                    for lin in [false, true] {
                        let sum: f64 = (0..n)
                            .into_par_iter()
                            .map(|k| {
                                let o = origin(k);
                                let mut tau = 0.0f32;
                                // jittered start removes step aliasing against the voxel grid
                                let mut t = back - 20.0 + st * ((forest::pcg(k as u32 * 7919 + m as u32) & 0xffff) as f32 / 65536.0);
                                while t < back + 20.0 {
                                    let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
                                    tau += vol_sigma(vol, m, p, d[2], lin) * st;
                                    t += st;
                                }
                                1.0 - (-tau as f64).exp()
                            })
                            .sum();
                        if lin { cl.push(sum / n as f64) } else { cn.push(sum / n as f64) }
                    }
                }
                let row = serde_json::json!({"variant": vi, "zenith": zen, "az": az, "rays": n, "C_geo": geo, "C_vol_nearest": cn, "C_vol_linear": cl});
                println!("{row}");
                rows.push_str(&format!("{row}\n"));
                std::fs::write(out, &rows).unwrap();
            }
        }
    }
}
