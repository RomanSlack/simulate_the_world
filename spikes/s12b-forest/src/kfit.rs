// Directional coverage fit of the voxel level to full geometry (ADR 0010 rule 9: fitted against
// the finer level, never hand-tuned). Per variant, per mip and per view-zenith bin, a scale k on
// sigma such that the tree's mean coverage over its projected box, 1 - mean(exp(-k tau)),
// equals the coverage of the G0 needle geometry. This absorbs the SGGX-ellipsoid shape error and
// the between-voxel gap correlation that a per-voxel exponential cannot represent.

use crate::ctest::{any_hit, cross, norm, vol_sigma};
use crate::forest;
use rayon::prelude::*;

pub const KBINS: usize = 8; // |cos zenith| bins, centres (i + 0.5) / 8

fn grid(v: &forest::Variant, d: [f32; 3], spacing: f32) -> Vec<[f32; 3]> {
    let up = if d[2].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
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
    let back = 30.0f32;
    (0..n1 * n2)
        .map(|k| {
            let a = lo1 + ((k % n1) as f32 + 0.5) * spacing;
            let b = lo2 + ((k / n1) as f32 + 0.5) * spacing;
            [ctr[0] + e1[0] * a + e2[0] * b - d[0] * back, ctr[1] + e1[1] * a + e2[1] * b - d[1] * back, ctr[2] + e1[2] * a + e2[2] * b - d[2] * back]
        })
        .collect()
}

/// Optical depth through the volume at mip m along each ray (nearest sampling, jittered steps).
fn taus(vol: &forest::Volume, v: &forest::Variant, m: usize, org: &[[f32; 3]], d: [f32; 3]) -> Vec<f32> {
    let vs = forest::S0 * (1u32 << m) as f32;
    let st = vs * 0.25;
    let (lo, hi) = (v.bmin, v.bmax);
    org.par_iter()
        .enumerate()
        .map(|(k, o)| {
            let (mut t0, mut t1) = (0.0f32, 1e30f32);
            for a in 0..3 {
                let inv = 1.0 / d[a];
                let (x, y) = ((lo[a] - vs - o[a]) * inv, (hi[a] + vs - o[a]) * inv);
                t0 = t0.max(x.min(y));
                t1 = t1.min(x.max(y));
            }
            let mut tau = 0.0f32;
            let mut t = t0 + st * ((forest::pcg(k as u32 * 7919 + m as u32) & 0xffff) as f32 / 65536.0);
            while t < t1 {
                tau += vol_sigma(vol, m, [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t], d[2], false) * st;
                t += st;
            }
            tau
        })
        .collect()
}

/// Returns (k[mip][bin], unfitted relative coverage error[mip][bin], C_geo[bin]).
fn fit_variant(v: &forest::Variant, vol: &forest::Volume, spacing: f32) -> (Vec<[f32; KBINS]>, Vec<[f64; KBINS]>, [f64; KBINS]) {
    let mut k = vec![[1.0f32; KBINS]; forest::NMIP];
    let mut err = vec![[0.0f64; KBINS]; forest::NMIP];
    let mut cgeo = [0.0f64; KBINS];
    for b in 0..KBINS {
        let mu = (b as f32 + 0.5) / KBINS as f32;
        let s = (1.0 - mu * mu).sqrt();
        let mut org = Vec::new();
        let mut dirs = Vec::new();
        for az in [0.0f32, 45.0] {
            let d = norm([s * az.to_radians().cos() + 1e-7, s * az.to_radians().sin() + 1e-7, -mu]);
            let g = grid(v, d, spacing);
            dirs.push((org.len(), org.len() + g.len(), d));
            org.extend(g);
        }
        let hit: usize = dirs.iter().map(|&(a, e, d)| org[a..e].par_iter().filter(|o| any_hit(v, 0, **o, d)).count()).sum();
        let c_geo = hit as f64 / org.len() as f64;
        cgeo[b] = c_geo;
        for m in 0..forest::NMIP {
            let mut ta = Vec::with_capacity(org.len());
            for &(a, e, d) in &dirs {
                ta.extend(taus(vol, v, m, &org[a..e], d));
            }
            let cov = |kk: f64| ta.par_iter().map(|&t| 1.0 - (-(t as f64) * kk).exp()).sum::<f64>() / ta.len() as f64;
            let (mut lo, mut hi) = (0.05f64, 20.0f64);
            for _ in 0..30 {
                let mid = (lo * hi).sqrt();
                if cov(mid) < c_geo {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            k[m][b] = (lo * hi).sqrt() as f32;
            err[m][b] = cov(1.0) / c_geo - 1.0;
        }
        eprintln!("  bin {b} mu {mu:.3} C_geo {c_geo:.4} k {:?}", (0..forest::NMIP).map(|m| (k[m][b] * 1000.0).round() / 1000.0).collect::<Vec<_>>());
    }
    (k, err, cgeo)
}

/// k tables for all variants, cached next to the library (flat f32: variant, mip, bin).
pub fn kfit(lib: &forest::Library, path: &std::path::Path) -> Vec<f32> {
    let n = lib.variants.len() * forest::NMIP * KBINS;
    if let Ok(b) = std::fs::read(path) {
        if b.len() == n * 4 {
            return bytemuck::cast_slice::<u8, f32>(&b).to_vec();
        }
    }
    let t0 = std::time::Instant::now();
    let mut flat: Vec<f32> = Vec::new();
    let mut log = String::new();
    for (vi, v) in lib.variants.iter().enumerate() {
        eprintln!("kfit variant {vi}");
        let (k, err, cgeo) = fit_variant(v, &lib.vols[vi], 0.03);
        for r in &k {
            flat.extend_from_slice(r);
        }
        log.push_str(&format!("{}\n", serde_json::json!({"variant": vi, "k": k, "C_vol_rel_err_unfitted": err, "C_geo": cgeo})));
        std::fs::write(path.with_extension("jsonl"), &log).unwrap();
    }
    std::fs::write(path, bytemuck::cast_slice(&flat)).unwrap();
    eprintln!("kfit done in {:.0} s", t0.elapsed().as_secs_f64());
    flat
}
