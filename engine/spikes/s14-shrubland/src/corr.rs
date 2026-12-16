//! S14b: CPU measurements of the L1 crown statistics the L2 aggregate crown must reproduce
//! (no GPU needed, so this is the fast exploration loop):
//!   s14 corr pairs     gap correlation c(delta) of two parallel rays through L1 crowns
//!   s14 corr sunlit    single-crown sunlit-visible scattering vs phase angle, L1 vs medium models

use crate::plants::*;
use crate::*;
use rayon::prelude::*;

pub fn dirv(zen_deg: f32, az_deg: f32) -> [f32; 3] {
    let (z, a) = (zen_deg.to_radians(), az_deg.to_radians());
    [z.sin() * a.cos(), z.sin() * a.sin(), z.cos()]
}
fn basis(w: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let t = if w[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let e1 = nrm(cross(w, t));
    (e1, cross(w, e1))
}
fn h01(a: u32, b: u32, c: u32, d: u32) -> [f32; 4] {
    let h = stw_procgen_core::pcg4d([a, b, c, d]);
    h.map(rand01)
}
fn rand01(x: u32) -> f32 {
    stw_procgen_core::rand01(x)
}

/// Shader mirror of gn(): linear interpolation over NMU bins.
pub fn gn(o: &Optics, mu: f32) -> f32 {
    let x = ((mu + 1.0) * 0.5 * NMU as f32 - 0.5).clamp(0.0, NMU as f32 - 1.001);
    let i = x as usize;
    let f = x - i as f32;
    o.gn[i] * (1.0 - f) + o.gn[(i + 1).min(NMU - 1)] * f
}
/// Shader mirror of sct() in luma: wi, wo propagation directions.
pub fn sct(o: &Optics, opt: [f32; 3], wi: [f32; 3], wo: [f32; 3]) -> f32 {
    let i = (((wi[2] + 1.0) * 0.5 * NMU as f32) as usize).min(NMU - 1);
    let j = (((wo[2] + 1.0) * 0.5 * NMU as f32) as usize).min(NMU - 1);
    let (li, lo) = ((wi[0] * wi[0] + wi[1] * wi[1]).sqrt(), (wo[0] * wo[0] + wo[1] * wo[1]).sqrt());
    let mut cphi = 1.0f32;
    if li > 1e-6 && lo > 1e-6 {
        cphi = ((wi[0] * wo[0] + wi[1] * wo[1]) / (li * lo)).clamp(-1.0, 1.0);
    }
    let k = ((cphi.acos() / std::f32::consts::PI * NPHI as f32) as usize).min(NPHI - 1);
    let n3 = NMU * NMU * NPHI;
    let ix = (i * NMU + j) * NPHI + k;
    opt[0] * o.s[ix] + opt[1] * o.s[n3 + ix] + opt[2] * o.s[2 * n3 + ix]
}
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
/// Luma optics (rho, tau, rho_wood) of a species.
pub fn optl(oak: bool) -> [f32; 3] {
    if oak { [lum(RHO_OAK), lum(TAU_OAK), lum(RHO_WOOD)] } else { [lum(RHO_SAGE), lum(TAU_SAGE), lum(RHO_WOOD)] }
}

fn ell_chord(v: &Variant, o: [f32; 3], d: [f32; 3]) -> Option<(f32, f32)> {
    ray_ellipsoid(sub(o, v.ell_c), d, v.ell_a, v.ell_b)
}

// ---- gap correlation of parallel ray pairs ------------------------------------------------

pub const NDELTA: usize = 20;
/// Separations (m) of the correlation table: log spaced 2 mm .. 2 m.
pub fn delta_of(i: usize) -> f32 {
    0.002 * (1000.0f32).powf(i as f32 / (NDELTA - 1) as f32)
}

/// c(delta) for one species: per separation, the value that makes the medium's conditional
/// gap probability P(ray 2 free | ray 1 free) equal L1's, with the medium joint gap
/// probability exp(-sigma (L1 + L2) + sigma c overlap) (Kuusk 1985 form).
pub fn measure_c(lib: &Library, oak: bool, quick: bool) -> Vec<f32> {
    let o = &lib.optics[oak as usize];
    let vars: Vec<usize> = (0..NVAR).step_by(if quick { 4 } else { 2 }).map(|i| i + oak as usize * NVAR).collect();
    let npair = if quick { 6000 } else { 20000 };
    let zens = [0.0f32, 30.0, 50.0, 65.0, 78.0];
    let mut out = vec![];
    for di in 0..NDELTA {
        let delta = delta_of(di);
        // (n1 free, n11 both free, model terms per pair)
        let rows: Vec<(f32, f32, f32, f32, f32)> = vars
            .par_iter()
            .flat_map(|&vi| {
                let v = &lib.vars[vi];
                let c0 = mul(add(v.bmin, v.bmax), 0.5);
                let r = len(sub(v.bmax, v.bmin)) * 0.5 + 0.05;
                let mut rows = vec![];
                for (zi, &z) in zens.iter().enumerate() {
                    for az in 0..3u32 {
                        let wv = dirv(z, 40.0 + 120.0 * az as f32);
                        let w = mul(wv, -1.0);
                        let (e1, e2) = basis(w);
                        let sig = v.sig * gn(o, w[2]);
                        for k in 0..npair / (zens.len() * 3) {
                            let h = h01(k as u32, vi as u32, (zi * 3) as u32 + az, di as u32 + 1000);
                            let rr = r * h[0].sqrt();
                            let ph = h[1] * std::f32::consts::TAU;
                            let o1 = add(add(sub(c0, mul(w, 2.0 * r)), mul(e1, rr * ph.cos())), mul(e2, rr * ph.sin()));
                            let pa = h[2] * std::f32::consts::TAU;
                            let o2 = add(o1, add(mul(e1, delta * pa.cos()), mul(e2, delta * pa.sin())));
                            let f1 = trace_bvh(&v.nodes[2], &v.prims[2], o1, w, 4.0 * r, 1.0, 2.0).is_none();
                            let f2 = trace_bvh(&v.nodes[2], &v.prims[2], o2, w, 4.0 * r, 1.0, 2.0).is_none();
                            let c1 = ell_chord(v, o1, w);
                            let c2 = ell_chord(v, o2, w);
                            let l1 = c1.map_or(0.0, |c| c.1 - c.0);
                            let l2 = c2.map_or(0.0, |c| c.1 - c.0);
                            let ov = match (c1, c2) {
                                (Some(a), Some(b)) => (a.1.min(b.1) - a.0.max(b.0)).max(0.0),
                                _ => 0.0,
                            };
                            rows.push((f1 as u32 as f32, (f1 && f2) as u32 as f32, sig * l1, sig * l2, sig * ov));
                        }
                    }
                }
                rows
            })
            .collect();
        let n1: f32 = rows.iter().map(|r| r.0).sum();
        let n11: f32 = rows.iter().map(|r| r.1).sum();
        let target = n11 / n1.max(1.0);
        let m1: f32 = rows.iter().map(|r| (-r.2).exp()).sum();
        let model = |c: f32| rows.iter().map(|r| (-r.2 - r.3 + c * r.4).exp()).sum::<f32>() / m1;
        let (mut lo, mut hi) = (-1.0f32, 1.5f32);
        for _ in 0..40 {
            let m = 0.5 * (lo + hi);
            if model(m) < target { lo = m } else { hi = m }
        }
        let c = 0.5 * (lo + hi);
        eprintln!("  {} delta {:.4} m: P1 L1 {:.4} medium {:.4}  P(2|1) L1 {:.4} indep {:.4}  c {:.3}", if oak { "oak" } else { "sage" }, delta, n1 / rows.len() as f32, m1 / rows.len() as f32, target, model(0.0), c);
        out.push(c);
    }
    out
}

/// Integral of c over [0, x] (c piecewise linear in delta with c(0) = 1, constant beyond the
/// last entry).
pub fn cint(c: &[f32], x: f32) -> f32 {
    let mut acc = 0.0;
    let (mut x0, mut c0) = (0.0f32, 1.0f32);
    for (i, &ci) in c.iter().enumerate() {
        let x1 = delta_of(i);
        if x <= x1 {
            let cx = c0 + (ci - c0) * (x - x0) / (x1 - x0);
            return acc + 0.5 * (c0 + cx) * (x - x0);
        }
        acc += 0.5 * (c0 + ci) * (x1 - x0);
        x0 = x1;
        c0 = ci;
    }
    acc + c0 * (x - x0)
}

// ---- single-crown sunlit-visible scattering ----------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Model {
    Indep,
    Kuusk,
}

/// (coverage, scattering area) of L1 and of the medium for one variant, view wv, sun ws.
fn crown_stats(lib: &Library, vi: usize, wv: [f32; 3], ws: [f32; 3], n: usize, model: Model, c: &[f32]) -> [f64; 6] {
    let v = &lib.vars[vi];
    let oak = matches!(v.species, Species::Oak);
    let o = &lib.optics[oak as usize];
    let opt = optl(oak);
    let w = mul(wv, -1.0);
    let (e1, e2) = basis(w);
    let c0 = mul(add(v.bmin, v.bmax), 0.5);
    let r = len(sub(v.bmax, v.bmin)) * 0.5 + 0.05;
    let step = 2.0 * r / n as f32;
    let sv = v.sig * gn(o, w[2]);
    let ss = v.sig * gn(o, ws[2]);
    let phase = sct(o, opt, mul(ws, -1.0), wv) / gn(o, w[2]);
    let k = len(sub(wv, ws));
    let sbar = (sv * ss).sqrt();
    let acc: [f64; 6] = (0..n * n)
        .into_par_iter()
        .map(|ix| {
            let (i, j) = (ix / n, ix % n);
            let h = h01(ix as u32, vi as u32, 5, 6);
            let x = -r + (i as f32 + h[0]) * step;
            let y = -r + (j as f32 + h[1]) * step;
            let og = add(add(sub(c0, mul(w, 2.0 * r)), mul(e1, x)), mul(e2, y));
            let mut out = [0.0f64; 6];
            if let Some((t, pi)) = trace_bvh(&v.nodes[2], &v.prims[2], og, w, 4.0 * r, 1.0, 2.0) {
                out[0] = 1.0;
                let p = add(og, mul(w, t));
                let pr = &v.prims[2][pi as usize];
                let (f, nn) = if pr.kind == KIND_WOOD {
                    let ab = sub(pr.b, pr.a);
                    let q = sub(p, pr.a);
                    let nl = nrm(sub(q, mul(ab, dot(q, ab) / dot(ab, ab))));
                    let cs = dot(nl, ws);
                    (if cs > 0.0 { opt[2] * cs } else { 0.0 }, nl)
                } else {
                    let mut nl = leaf_normal(pr);
                    if dot(nl, wv) < 0.0 {
                        nl = mul(nl, -1.0);
                    }
                    let cs = dot(nl, ws);
                    ((if cs > 0.0 { opt[0] } else { opt[1] }) * cs.abs() * pr.alb, if cs > 0.0 { nl } else { mul(nl, -1.0) })
                };
                let ps = add(p, mul(nn, 1e-4));
                if trace_bvh(&v.nodes[2], &v.prims[2], ps, ws, 4.0 * r, 1.0, 2.0).is_none() {
                    out[1] = (f / std::f32::consts::PI) as f64;
                    out[4] = 1.0;
                }
            }
            if let Some((a, b)) = ell_chord(v, og, w) {
                let l = b - a;
                let ph = 1.0 - (-sv * l).exp();
                out[2] = ph as f64;
                let kq = 16;
                let mut tm = 0.0f32;
                for q in 0..kq {
                    let u = (q as f32 + 0.5) / kq as f32;
                    let tt = -(1.0 - u * ph).ln() / sv;
                    let p = add(og, mul(w, a + tt));
                    let ls = ell_chord(v, p, ws).map_or(0.0, |c| c.1.max(0.0));
                    let mut lt = -ss * ls;
                    if model == Model::Kuusk {
                        let xm = ls.min(tt);
                        lt += sbar * if k > 1e-6 { cint(c, k * xm) / k } else { xm };
                    }
                    tm += lt.exp();
                }
                out[3] = (ph * phase * tm / kq as f32) as f64;
                out[5] = (ph * tm / kq as f32) as f64;
            }
            out
        })
        .reduce(|| [0.0; 6], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3], a[4] + b[4], a[5] + b[5]]);
    acc.map(|x| x * (step * step) as f64)
}

pub fn cmd_corr(a: &[&str]) {
    let quick = a.contains(&"quick");
    let lib = library();
    let cpath = data_dir().join("corr-c.json");
    let mut cs: Vec<Vec<f32>> = std::fs::read(&cpath).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if a.contains(&"pairs") || cs.len() != 2 {
        cs = vec![measure_c(&lib, false, quick), measure_c(&lib, true, quick)];
        std::fs::write(&cpath, serde_json::to_string(&cs).unwrap()).unwrap();
    }
    for (s, c) in cs.iter().enumerate() {
        let t: Vec<String> = c.iter().enumerate().map(|(i, x)| format!("{:.3}:{:.2}", delta_of(i), x)).collect();
        println!("c(delta) {}: {}", ["sage", "oak"][s], t.join(" "));
    }
    if a.contains(&"sunlit") {
        let n = if quick { 160 } else { 320 };
        let offs = [0.0f32, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
        for oak in [false, true] {
            let vars: Vec<usize> = (0..NVAR).step_by(if quick { 4 } else { 2 }).map(|i| i + oak as usize * NVAR).collect();
            let c = &cs[oak as usize];
            let mut cfgs: Vec<(f32, f32, f32)> = offs.iter().map(|&o| (40.0, 40.0 + o, 0.0)).collect();
            for &(tv, az) in &[(60.0, 90.0), (60.0, 180.0), (85.0, 90.0), (85.0, 180.0), (85.0, 0.0), (0.0, 0.0)] {
                cfgs.push((40.0, tv, az));
            }
            for (ts, tv, az) in cfgs {
                let ws = dirv(ts, 0.0);
                let wv = dirv(tv, az);
                let xi = dot(ws, wv).clamp(-1.0, 1.0).acos().to_degrees();
                let mut s = [[0.0f64; 6]; 2];
                for (mi, m) in [Model::Indep, Model::Kuusk].into_iter().enumerate() {
                    for &vi in &vars {
                        let r = crown_stats(&lib, vi, wv, ws, n, m, c);
                        for q in 0..6 {
                            s[mi][q] += r[q];
                        }
                    }
                }
                println!(
                    "{} sun {ts:.0} view {tv:.1} az {az:.0} (xi {xi:5.1}): cov L1 {:.3} med {:.3} sunlit/hit L1 {:.3} indep {:.3} kuusk {:.3}  R L1 {:.5}  indep {:.5} ({:+.1}%)  kuusk {:.5} ({:+.1}%)",
                    if oak { "oak " } else { "sage" },
                    s[0][0],
                    s[0][2],
                    s[0][4] / s[0][0],
                    s[0][5] / s[0][2],
                    s[1][5] / s[1][2],
                    s[0][1],
                    s[0][3],
                    100.0 * (s[0][3] / s[0][1] - 1.0),
                    s[1][3],
                    100.0 * (s[1][3] / s[1][1] - 1.0)
                );
            }
        }
    }
}

// ---- clump correction table M (S14b) -----------------------------------------------------

/// Monotone non-increasing, non-negative c(delta) (the raw fit is noisy where the two chords
/// barely overlap).
pub fn clean_c(c: &[f32]) -> Vec<f32> {
    let mut out = vec![];
    let mut prev = 1.0f32;
    for &x in c {
        prev = x.clamp(0.0, prev);
        out.push(prev);
    }
    out
}

/// Shader mirror of one scattering component c of sct().
pub fn sct_c(o: &Optics, c: usize, wi: [f32; 3], wo: [f32; 3]) -> f32 {
    let mut opt = [0.0f32; 3];
    opt[c] = 1.0;
    sct(o, opt, wi, wo)
}

pub const NT: usize = 19;
pub const NX: usize = 16;
pub const MT_TH: [f32; NT] = [0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 89.0];
pub const MT_XI: [f32; NX] = [0.0, 1.0, 2.0, 4.0, 8.0, 16.0, 24.0, 32.0, 45.0, 60.0, 75.0, 90.0, 110.0, 130.0, 155.0, 180.0];
pub const MT_PER: usize = 3 * NT * NT * NX;
fn mix_ix(q: usize, is: usize, iv: usize, ix: usize) -> usize {
    ((q * NT + is) * NT + iv) * NX + ix
}

/// Per-hit sunlit-visible scattering of L1 crowns and of the medium (Kuusk-correlated own-crown
/// transmittance), per optical component: [C_L1, L1_0, L1_1, L1_2, C_med, med_0, med_1, med_2]
/// summed over the variants. `m` (if given) multiplies the medium components (verification).
pub fn crown_comp(lib: &Library, vars: &[usize], wv: [f32; 3], ws: [f32; 3], n: usize, c: &[f32], m: Option<[f32; 3]>) -> [f64; 8] {
    let mut tot = [0.0f64; 8];
    for &vi in vars {
        let v = &lib.vars[vi];
        let oak = matches!(v.species, Species::Oak);
        let o = &lib.optics[oak as usize];
        let w = mul(wv, -1.0);
        let (e1, e2) = basis(w);
        let c0 = mul(add(v.bmin, v.bmax), 0.5);
        let r = len(sub(v.bmax, v.bmin)) * 0.5 + 0.05;
        let step = 2.0 * r / n as f32;
        let sv = v.sig * gn(o, w[2]);
        let ss = v.sig * gn(o, ws[2]);
        let mm = m.unwrap_or([1.0; 3]);
        let ph: [f32; 3] = std::array::from_fn(|k| sct_c(o, k, mul(ws, -1.0), wv) / gn(o, w[2]) * mm[k]);
        let k = len(sub(wv, ws));
        let sbar = (sv * ss).sqrt();
        let acc: [f64; 8] = (0..n * n)
            .into_par_iter()
            .map(|ix| {
                let (i, j) = (ix / n, ix % n);
                let h = h01(ix as u32, vi as u32, 5, 6);
                let x = -r + (i as f32 + h[0]) * step;
                let y = -r + (j as f32 + h[1]) * step;
                let og = add(add(sub(c0, mul(w, 2.0 * r)), mul(e1, x)), mul(e2, y));
                let mut out = [0.0f64; 8];
                if let Some((t, pi)) = trace_bvh(&v.nodes[2], &v.prims[2], og, w, 4.0 * r, 1.0, 2.0) {
                    out[0] = 1.0;
                    let p = add(og, mul(w, t));
                    let pr = &v.prims[2][pi as usize];
                    let (comp, f, nn) = if pr.kind == KIND_WOOD {
                        let ab = sub(pr.b, pr.a);
                        let q = sub(p, pr.a);
                        let nl = nrm(sub(q, mul(ab, dot(q, ab) / dot(ab, ab))));
                        (2, dot(nl, ws).max(0.0), nl)
                    } else {
                        let mut nl = leaf_normal(pr);
                        if dot(nl, wv) < 0.0 {
                            nl = mul(nl, -1.0);
                        }
                        let cs = dot(nl, ws);
                        (if cs > 0.0 { 0 } else { 1 }, cs.abs() * pr.alb, if cs > 0.0 { nl } else { mul(nl, -1.0) })
                    };
                    if f > 0.0 && trace_bvh(&v.nodes[2], &v.prims[2], add(p, mul(nn, 1e-4)), ws, 4.0 * r, 1.0, 2.0).is_none() {
                        out[1 + comp] = (f / std::f32::consts::PI) as f64;
                    }
                }
                if let Some((a, b)) = ell_chord(v, og, w) {
                    let phit = 1.0 - (-sv * (b - a)).exp();
                    out[4] = phit as f64;
                    let kq = 16;
                    let mut tm = 0.0f32;
                    for q in 0..kq {
                        let u = (q as f32 + 0.5) / kq as f32;
                        let tt = -(1.0 - u * phit).ln() / sv;
                        let p = add(og, mul(w, a + tt));
                        let ls = ell_chord(v, p, ws).map_or(0.0, |c| c.1.max(0.0));
                        let xm = ls.min(tt);
                        let lt = -ss * ls + sbar * if k > 1e-6 { cint(c, k * xm) / k } else { xm };
                        tm += lt.exp();
                    }
                    let tm = (phit * tm / kq as f32) as f64;
                    for q in 0..3 {
                        out[5 + q] = tm * ph[q] as f64;
                    }
                }
                out
            })
            .reduce(|| [0.0; 8], |a, b| std::array::from_fn(|q| a[q] + b[q]));
        for q in 0..8 {
            tot[q] += acc[q] * (step * step) as f64;
        }
    }
    tot
}

/// M_c = (L1 per-hit component scattering) / (medium per-hit component scattering).
pub fn m_of(s: &[f64; 8]) -> [f32; 3] {
    let (c1, cm) = (s[0].max(1e-12), s[4].max(1e-12));
    let tl = (s[1] + s[2] + s[3]) / c1;
    let tm = (s[5] + s[6] + s[7]) / cm;
    let mt = if tm > 1e-12 { (tl / tm) as f32 } else { 1.0 };
    std::array::from_fn(|q| {
        let (l, md) = (s[1 + q] / c1, s[5 + q] / cm);
        // a component carrying under 2% of the medium total takes the total ratio
        if md < 0.02 * tm { mt } else { (l / md) as f32 }
    })
}

/// Relative azimuth (deg) that gives phase angle xi for zeniths ts, tv (clamped to feasible).
pub fn az_for(ts: f32, tv: f32, xi: f32) -> f32 {
    let (a, b) = (ts.to_radians(), tv.to_radians());
    let den = a.sin() * b.sin();
    if den < 1e-6 {
        return 0.0;
    }
    let c = ((xi.to_radians().cos() - a.cos() * b.cos()) / den).clamp(-1.0, 1.0);
    c.acos().to_degrees()
}

/// M tables for both species, layout [species][comp][is][iv][ix].
pub fn build_mtab(lib: &Library, cs: &[Vec<f32>], quick: bool) -> Vec<f32> {
    let n = if quick { 64 } else { 96 };
    let mut out = vec![1.0f32; 2 * MT_PER];
    for oak in [false, true] {
        let vars: Vec<usize> = (0..NVAR).step_by(if quick { 4 } else { 2 }).map(|i| i + oak as usize * NVAR).collect();
        let c = clean_c(&cs[oak as usize]);
        let t0 = std::time::Instant::now();
        for (is, &ts) in MT_TH.iter().enumerate() {
            for (iv, &tv) in MT_TH.iter().enumerate() {
                let mut cache: std::collections::HashMap<i32, [f32; 3]> = Default::default();
                for (ix, &xi) in MT_XI.iter().enumerate() {
                    let az = az_for(ts, tv, xi);
                    let m = *cache.entry((az * 100.0).round() as i32).or_insert_with(|| m_of(&crown_comp(lib, &vars, dirv(tv, az), dirv(ts, 0.0), n, &c, None)));
                    for q in 0..3 {
                        out[oak as usize * MT_PER + mix_ix(q, is, iv, ix)] = m[q];
                    }
                }
            }
            eprintln!("  mtab {} sun {ts}: {:.0} s", if oak { "oak" } else { "sage" }, t0.elapsed().as_secs_f64());
        }
    }
    out
}

fn th_bin(th: f32) -> f32 {
    if th <= 0.0 {
        return 0.0;
    }
    for i in 0..NT - 1 {
        if th < MT_TH[i + 1] {
            return i as f32 + (th - MT_TH[i]) / (MT_TH[i + 1] - MT_TH[i]);
        }
    }
    (NT - 1) as f32
}
fn xi_bin(x: f32) -> f32 {
    for i in 0..NX - 1 {
        if x < MT_XI[i + 1] {
            return i as f32 + (x - MT_XI[i]) / (MT_XI[i + 1] - MT_XI[i]);
        }
    }
    (NX - 1) as f32
}
/// Shader mirror: trilinear M lookup.
pub fn m_lookup(t: &[f32], oak: bool, ws: [f32; 3], wv: [f32; 3]) -> [f32; 3] {
    let ts = ws[2].clamp(-1.0, 1.0).acos().to_degrees();
    let tv = wv[2].clamp(-1.0, 1.0).acos().to_degrees();
    let xi = dot(ws, wv).clamp(-1.0, 1.0).acos().to_degrees();
    let (fs, fv, fx) = (th_bin(ts), th_bin(tv), xi_bin(xi));
    let (is0, iv0, ix0) = ((fs as usize).min(NT - 2), (fv as usize).min(NT - 2), (fx as usize).min(NX - 2));
    let (a, b, cc) = (fs - is0 as f32, fv - iv0 as f32, fx - ix0 as f32);
    std::array::from_fn(|q| {
        let mut acc = 0.0;
        for (da, wa) in [(0, 1.0 - a), (1, a)] {
            for (db, wb) in [(0, 1.0 - b), (1, b)] {
                for (dc, wc) in [(0, 1.0 - cc), (1, cc)] {
                    acc += wa * wb * wc * t[oak as usize * MT_PER + mix_ix(q, is0 + da, iv0 + db, ix0 + dc)];
                }
            }
        }
        acc
    })
}

pub fn mtab_path(quick: bool) -> std::path::PathBuf {
    data_dir().join(if quick { "mtab2-quick.bin" } else { "mtab2.bin" })
}

pub fn cmd_mtab(a: &[&str]) {
    let quick = a.contains(&"quick");
    let lib = library();
    let cs: Vec<Vec<f32>> = serde_json::from_slice(&std::fs::read(data_dir().join("corr-c.json")).expect("run `corr pairs` first")).unwrap();
    let p = mtab_path(quick);
    let t: Vec<f32> = match std::fs::read(&p) {
        Ok(b) if !a.contains(&"rebuild") => bytemuck::pod_collect_to_vec(&b),
        _ => {
            let t = build_mtab(&lib, &cs, quick);
            std::fs::write(&p, bytemuck::cast_slice(&t)).unwrap();
            t
        }
    };
    // print the leaf-reflection component at sun 35, view 60 by phase angle, and a check at
    // off-node directions: medium with M looked up vs L1 (per-hit total scattering)
    for oak in [false, true] {
        let row: Vec<String> = (0..NX).map(|ix| format!("{}:{:.2}", MT_XI[ix], t[oak as usize * MT_PER + mix_ix(0, 8, 8, ix)])).collect();
        println!("M refl {} sun 40 view 40 by xi: {}", if oak { "oak" } else { "sage" }, row.join(" "));
        let vars: Vec<usize> = (1..NVAR).step_by(4).map(|i| i + oak as usize * NVAR).collect();
        let c = clean_c(&cs[oak as usize]);
        for &(ts, tv, az) in &[(40.0f32, 40.0f32, 0.0f32), (40.0, 41.0, 0.0), (40.0, 44.0, 0.0), (40.0, 52.0, 0.0), (40.0, 65.0, 90.0), (40.0, 65.0, 180.0), (40.0, 85.0, 120.0), (62.0, 27.0, 45.0), (25.0, 10.0, 150.0), (37.0, 33.0, 3.0), (57.0, 72.0, 30.0)] {
            let (ws, wv) = (dirv(ts, 0.0), dirv(tv, az));
            let m = m_lookup(&t, oak, ws, wv);
            let s0 = crown_comp(&lib, &vars, wv, ws, 96, &c, None);
            let s1 = crown_comp(&lib, &vars, wv, ws, 96, &c, Some(m));
            let l1 = (s0[1] + s0[2] + s0[3]) / s0[0];
            let m0 = (s0[5] + s0[6] + s0[7]) / s0[4];
            let m1 = (s1[5] + s1[6] + s1[7]) / s1[4];
            println!("  {} sun {ts} view {tv} az {az}: per-hit L1 {l1:.5}  kuusk {m0:.5} ({:+.1}%)  kuusk+M {m1:.5} ({:+.1}%)  M {:.2} {:.2} {:.2}", if oak { "oak " } else { "sage" }, 100.0 * (m0 / l1 - 1.0), 100.0 * (m1 / l1 - 1.0), m[0], m[1], m[2]);
        }
    }
}
