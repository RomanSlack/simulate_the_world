// Sub-voxel self-shadowing of the volume level, measured on full needle geometry (G0).
// The engine's sun cone starts at d0 = max(footprint / 2, S0) from the shaded point, so
// occluders closer than d0 are not seen by the cone. Geometry levels trace them as contact
// shadows; the volume level gets this table instead: for camera rays from v hitting G0, the
// shading-weighted fraction of hit points whose sun ray toward l is clear for d0,
//   S(mu_l, mu_v, dphi, m) = sum f(n, l, v) vis(d0 = S0 2^m) / sum f(n, l, v),
// f = bi-Lambertian green-channel needle/bark response. It carries the needle-scale hotspot
// (visible points are lit when l = v). Fitted against the finer level (ADR 0010 rule 9).

use crate::ctest::{cross, norm};
use crate::forest;
use rayon::prelude::*;

pub const SL: usize = 8; // mu_l bins (i + 0.5) / 8
pub const SV: usize = 8; // mu_v bins (i + 0.5) / 8 (camera above the hit)
pub const SP: usize = 5; // dphi = i / 4 * pi
pub const SM: usize = forest::NMIP; // d0 = S0 2^m

fn closest(v: &forest::Variant, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, u32)> {
    let nodes = &v.nodes[0];
    let prims = &v.prims[0];
    let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
    let mut best: Option<(f32, u32)> = None;
    let mut stack = vec![0usize];
    while let Some(ni) = stack.pop() {
        let n = nodes[ni];
        let tb = best.map(|b| b.0).unwrap_or(tmax);
        let (mut t0, mut t1) = (0.0f32, tb);
        for k in 0..3 {
            let (a, b) = ((n.min[k] - o[k]) * inv[k], (n.max[k] - o[k]) * inv[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 > t1 {
            continue;
        }
        if n.n > 0 {
            for i in n.a..n.a + n.n {
                let tm = best.map(|b| b.0).unwrap_or(tmax);
                // hit_prim reports a ray starting inside a cylinder as t = tmin: a shading point
                // offset off a twig surface can land inside an overlapping twig, which is not an
                // occluder (WGSL hit_prim has no such case), so skip it
                if let Some(t) = forest::hit_prim(&prims[i as usize], o, d, 1e-5, tm) {
                    if t > 1.5e-5 {
                        best = Some((t, i));
                    }
                }
            }
        } else {
            stack.push(n.a as usize);
            stack.push(n.a as usize + 1);
        }
    }
    best
}

fn normal(p: &forest::Prim, x: [f32; 3]) -> [f32; 3] {
    if p.kind == 0 {
        norm(cross(p.b, p.c))
    } else {
        let ba = [p.b[0] - p.a[0], p.b[1] - p.a[1], p.b[2] - p.a[2]];
        let q = [x[0] - p.a[0], x[1] - p.a[1], x[2] - p.a[2]];
        let s = (q[0] * ba[0] + q[1] * ba[1] + q[2] * ba[2]) / (ba[0] * ba[0] + ba[1] * ba[1] + ba[2] * ba[2]);
        norm([q[0] - ba[0] * s, q[1] - ba[1] * s, q[2] - ba[2] * s])
    }
}

/// Visible-facet shading tables measured on G0 first hits, pooled over the first `nv` variants:
/// [m][dphi][mu_v][mu_l] x 4 = (needle same-side, needle opposite-side, bark) mean of
/// |n.l| vis(d0) / pi over the needle (bark) hits seen from v, then [mu_v] x 4 = sky factors
/// (needle (1 + n_z) / 2, needle (1 - n_z) / 2, bark (1 + n_z) / 2). Cached at `path`.
pub fn sfit(lib: &forest::Library, nv: usize, path: &std::path::Path) -> Vec<f32> {
    let n = SL * SV * SP * SM;
    let len = (n + SV) * 4;
    if let Ok(b) = std::fs::read(path) {
        if b.len() == len * 4 {
            return bytemuck::cast_slice::<u8, f32>(&b).to_vec();
        }
    }
    let t0 = std::time::Instant::now();
    let mut q = vec![[0f64; 3]; n];
    let mut cnt = vec![[0f64; 2]; SV]; // needle hits, bark hits
    let mut sky = vec![[0f64; 3]; SV];
    let mut albs = vec![0f64; SV];
    let spacing = 0.04f32;
    for vi in 0..nv.min(lib.variants.len()) {
        let var = &lib.variants[vi];
        for iv in 0..SV {
            let muv = (iv as f32 + 0.5) / SV as f32;
            let sv = (1.0 - muv * muv).sqrt();
            for az in [0.0f32, 90.0] {
                let ar = az.to_radians();
                let vdir = [sv * ar.cos(), sv * ar.sin(), muv]; // toward the camera
                let d = [-vdir[0], -vdir[1], -vdir[2]];
                let up = if muv > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
                let e1 = norm(cross(d, up));
                let e2 = cross(e1, d);
                let ctr = [0.0f32, 0.0, (var.bmin[2] + var.bmax[2]) * 0.5];
                let ext = (var.bmax[2] - var.bmin[2]).max(var.bmax[0] - var.bmin[0]) * 0.6;
                let nn = (2.0 * ext / spacing) as usize;
                let hits: Vec<([f32; 3], [f32; 3], u32, f32)> = (0..nn * nn)
                    .into_par_iter()
                    .filter_map(|k| {
                        let a = -ext + ((k % nn) as f32 + 0.5) * spacing;
                        let b = -ext + ((k / nn) as f32 + 0.5) * spacing;
                        let o = [ctr[0] + e1[0] * a + e2[0] * b - d[0] * 40.0, ctr[1] + e1[1] * a + e2[1] * b - d[1] * 40.0, ctr[2] + e1[2] * a + e2[2] * b - d[2] * 40.0];
                        let (t, pi) = closest(var, o, d, 1e9)?;
                        let x = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
                        let p = &var.prims[0][pi as usize];
                        let mut nrm = normal(p, x);
                        if nrm[0] * vdir[0] + nrm[1] * vdir[1] + nrm[2] * vdir[2] < 0.0 {
                            nrm = [-nrm[0], -nrm[1], -nrm[2]];
                        }
                        Some((x, nrm, p.kind, p.alb))
                    })
                    .collect();
                for (_, nr, kind, alb) in &hits {
                    if *kind == 1 {
                        cnt[iv][1] += 1.0;
                        sky[iv][2] += (1.0 + nr[2] as f64) * 0.5;
                    } else {
                        cnt[iv][0] += 1.0;
                        albs[iv] += *alb as f64;
                        sky[iv][0] += (1.0 + nr[2] as f64) * 0.5;
                        sky[iv][1] += (1.0 - nr[2] as f64) * 0.5;
                    }
                }
                for il in 0..SL {
                    let mul = (il as f32 + 0.5) / SL as f32;
                    let sl = (1.0 - mul * mul).sqrt();
                    for ip in 0..SP {
                        let ph = ar + ip as f32 / (SP - 1) as f32 * std::f32::consts::PI;
                        let l = [sl * ph.cos(), sl * ph.sin(), mul];
                        // (channel, |n.l|, first blocking distance toward the sun)
                        let res: Vec<(usize, f64, f32)> = hits
                            .par_iter()
                            .map(|(x, nr, kind, _)| {
                                let nl = nr[0] * l[0] + nr[1] * l[1] + nr[2] * l[2];
                                let ch = if *kind == 1 { 2 } else if nl > 0.0 { 0 } else { 1 };
                                if *kind == 1 && nl <= 0.0 {
                                    return (2, 0.0, 1e9);
                                }
                                let side = if nl > 0.0 { 1.0 } else { -1.0 };
                                let o = [x[0] + nr[0] * side * 1e-4 + l[0] * 1e-4, x[1] + nr[1] * side * 1e-4 + l[1] * 1e-4, x[2] + nr[2] * side * 1e-4 + l[2] * 1e-4];
                                let tb = closest(var, o, l, forest::S0 * 32.0).map(|h| h.0).unwrap_or(1e9);
                                (ch, nl.abs() as f64, tb)
                            })
                            .collect();
                        for m in 0..SM {
                            let d0 = forest::S0 * (1u32 << m) as f32;
                            let i = il + SL * (iv + SV * (ip + SP * m));
                            for (ch, f, tb) in &res {
                                if *tb > d0 {
                                    q[i][*ch] += f / std::f64::consts::PI;
                                }
                            }
                        }
                    }
                }
            }
            eprintln!("sfit variant {vi} mu_v {muv:.3}  {:.0} s", t0.elapsed().as_secs_f64());
        }
    }
    for iv in 0..SV {
        eprintln!("  mu_v bin {iv}: needle hits {} bark hits {} bark share {:.3} needle albedo factor {:.3}", cnt[iv][0], cnt[iv][1], cnt[iv][1] / (cnt[iv][0] + cnt[iv][1]).max(1.0), albs[iv] / cnt[iv][0].max(1.0));
    }
    let mut tab = vec![0f32; len];
    for i in 0..n {
        let iv = (i / SL) % SV;
        let (cn, cw) = (cnt[iv][0].max(1.0), cnt[iv][1].max(1.0));
        tab[i * 4] = (q[i][0] / cn) as f32;
        tab[i * 4 + 1] = (q[i][1] / cn) as f32;
        tab[i * 4 + 2] = (q[i][2] / cw) as f32;
    }
    for iv in 0..SV {
        let (cn, cw) = (cnt[iv][0].max(1.0), cnt[iv][1].max(1.0));
        let o = (n + iv) * 4;
        tab[o] = (sky[iv][0] / cn) as f32;
        tab[o + 1] = (sky[iv][1] / cn) as f32;
        tab[o + 2] = (sky[iv][2] / cw) as f32;
    }
    std::fs::write(path, bytemuck::cast_slice(&tab)).unwrap();
    eprintln!("sfit done in {:.0} s", t0.elapsed().as_secs_f64());
    tab
}

/// Wood share of what is seen, per voxel and mip: the area share puts the trunk and branches
/// inside a crown on equal footing with the needles that hide them, which makes the volume
/// level too red (bark 0.16 vs needle 0.04 reflectance, e12). First hits of G0 from outside the
/// tree (8 zenith bins above the horizon, 4 azimuths, 4 cm grid) are counted per mip-0 voxel
/// by kind and summed up the mips; the stored share is (wood hits + area share) / (hits + 1),
/// so voxels never hit first keep the area share.
pub fn visible_wood(var: &forest::Variant, vol: &mut forest::Volume) {
    let spacing = 0.04f32;
    let d0 = vol.dims[0];
    let mut cnt = vec![[0f32; 2]; d0[0] * d0[1] * d0[2]]; // wood hits, all hits
    for iv in 0..8 {
        let muv = (iv as f32 + 0.5) / 8.0;
        let sv = (1.0 - muv * muv).sqrt();
        for ia in 0..4 {
            let ar = (ia as f32 * 90.0 + 22.5 * iv as f32).to_radians();
            let vdir = [sv * ar.cos(), sv * ar.sin(), muv];
            let d = [-vdir[0], -vdir[1], -vdir[2]];
            let e1 = norm(cross(d, [0.0, 0.0, 1.0]));
            let e2 = cross(e1, d);
            let ctr = [0.0f32, 0.0, (var.bmin[2] + var.bmax[2]) * 0.5];
            let ext = (var.bmax[2] - var.bmin[2]).max(var.bmax[0] - var.bmin[0]) * 0.6;
            let nn = (2.0 * ext / spacing) as usize;
            let hits: Vec<(usize, bool)> = (0..nn * nn)
                .into_par_iter()
                .filter_map(|k| {
                    let a = -ext + ((k % nn) as f32 + 0.5) * spacing;
                    let b = -ext + ((k / nn) as f32 + 0.5) * spacing;
                    let o = [ctr[0] + e1[0] * a + e2[0] * b - d[0] * 40.0, ctr[1] + e1[1] * a + e2[1] * b - d[1] * 40.0, ctr[2] + e1[2] * a + e2[2] * b - d[2] * 40.0];
                    let (t, pi) = closest(var, o, d, 1e9)?;
                    let x = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
                    let mut idx = [0usize; 3];
                    for k in 0..3 {
                        idx[k] = (((x[k] - vol.origin[k]) / forest::S0).floor().max(0.0) as usize).min(d0[k] - 1);
                    }
                    Some((idx[0] + d0[0] * (idx[1] + d0[1] * idx[2]), var.prims[0][pi as usize].kind == 1))
                })
                .collect();
            for (i, w) in hits {
                cnt[i][1] += 1.0;
                if w {
                    cnt[i][0] += 1.0;
                }
            }
        }
    }
    let (mut tw, mut th) = (0.0f64, 0.0f64);
    for c in &cnt {
        tw += c[0] as f64;
        th += c[1] as f64;
    }
    let mut c = cnt;
    for m in 0..vol.dims.len() {
        let dm = vol.dims[m];
        if m > 0 {
            let pd = vol.dims[m - 1];
            let mut nc = vec![[0f32; 2]; dm[0] * dm[1] * dm[2]];
            for z in 0..pd[2] {
                for y in 0..pd[1] {
                    for x in 0..pd[0] {
                        let s = c[x + pd[0] * (y + pd[1] * z)];
                        let o = &mut nc[x / 2 + dm[0] * (y / 2 + dm[1] * (z / 2))];
                        o[0] += s[0];
                        o[1] += s[1];
                    }
                }
            }
            c = nc;
        }
        for (t, h) in vol.data[m].iter_mut().zip(&c) {
            t[3] = (h[0] + t[3]) / (h[1] + 1.0);
        }
    }
    eprintln!("visible wood: {:.3} of {} first hits", tw / th.max(1.0), th);
}
