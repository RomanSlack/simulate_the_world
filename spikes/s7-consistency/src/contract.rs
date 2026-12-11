//! CPU measurement of the consistency contract: for many nodes per level,
//! compare the parent node's rendered surface with the union of its four
//! children over the same footprint ("render node and children, downsample,
//! compare"). Surfaces are evaluated exactly as S1 renders them: 9x9 vertex
//! meshes per node, S1's triangle diagonal, central-difference vertex normals,
//! barycentric interpolation, S1's shading (no fog).

use crate::terrain::{Gen, MAX_LEVEL, FINEST_M, mix64};
use serde_json::{Value, json};

pub const SUN: [f64; 3] = [0.5, -0.3, 0.6];
const S: usize = 64; // sample points per node side (4 per child cell)

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
pub fn albedo(h: f64, slope: f64) -> [f64; 3] {
    let grass = [0.22, 0.30, 0.12];
    let dry = [0.50, 0.45, 0.30];
    let rock = [0.42, 0.40, 0.38];
    let snow = [0.92, 0.93, 0.96];
    let mut a = mix3(grass, dry, smoothstep(-400.0, 300.0, h));
    a = mix3(a, rock, smoothstep(0.25, 0.45, slope));
    mix3(a, snow, smoothstep(1300.0, 1600.0, h) * (1.0 - smoothstep(0.3, 0.5, slope)))
}
/// S1's fragment shader without fog; returns (linear albedo luminance, sRGB luma 0..255).
pub fn shade(h: f64, n: [f64; 3]) -> (f64, f64) {
    let sl = (SUN[0] * SUN[0] + SUN[1] * SUN[1] + SUN[2] * SUN[2]).sqrt();
    let sun = [SUN[0] / sl, SUN[1] / sl, SUN[2] / sl];
    let a = albedo(h, 1.0 - n[2]);
    let nd = (n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]).max(0.0);
    let lit = [a[0] * (nd + 0.20), a[1] * (nd * 0.96 + 0.25), a[2] * (nd * 0.88 + 0.32)];
    let y = 0.2126 * srgb(lit[0]) + 0.7152 * srgb(lit[1]) + 0.0722 * srgb(lit[2]);
    (0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2], 255.0 * y)
}

/// A rendered grid: (n+1)^2 vertex heights and unit normals, cell size in metres.
struct Mesh {
    n: usize,
    h: Vec<f64>,
    nrm: Vec<[f64; 3]>,
}

/// Mesh covering the footprint of node (level, ix, iy) drawn at `draw_level`
/// (= level for the parent, level + 1 for the union of the children).
fn mesh(g: &Gen, level: u32, ix: u32, iy: u32, draw_level: u32) -> Mesh {
    let n = 8usize << (draw_level - level); // cells per side over the footprint
    let cell_units = 1u32 << (MAX_LEVEL - draw_level);
    let cell_m = cell_units as f64 * FINEST_M;
    let x0 = (ix * 8) << (MAX_LEVEL - level);
    let y0 = (iy * 8) << (MAX_LEVEL - level);
    let w = n + 3; // vertices plus a one-cell border
    let mut hs = vec![0.0; w * w];
    for j in 0..w {
        for i in 0..w {
            let x = x0.wrapping_add(((i as i64 - 1) * cell_units as i64) as u32);
            let y = y0.wrapping_add(((j as i64 - 1) * cell_units as i64) as u32);
            hs[j * w + i] = g.height(x, y, draw_level);
        }
    }
    let mut h = Vec::with_capacity((n + 1) * (n + 1));
    let mut nrm = Vec::with_capacity((n + 1) * (n + 1));
    for j in 0..=n {
        for i in 0..=n {
            let k = (j + 1) * w + i + 1;
            let dx = (hs[k + 1] - hs[k - 1]) / (2.0 * cell_m);
            let dy = (hs[k + w] - hs[k - w]) / (2.0 * cell_m);
            let l = (dx * dx + dy * dy + 1.0).sqrt();
            h.push(hs[k]);
            nrm.push([-dx / l, -dy / l, 1.0 / l]);
        }
    }
    Mesh { n, h, nrm }
}

/// Barycentric sample at footprint coordinates (u, v) in [0, 1).
fn sample(m: &Mesh, u: f64, v: f64) -> (f64, [f64; 3]) {
    let (pu, pv) = (u * m.n as f64, v * m.n as f64);
    let (i, j) = ((pu as usize).min(m.n - 1), (pv as usize).min(m.n - 1));
    let (fx, fy) = (pu - i as f64, pv - j as f64);
    let s = m.n + 1;
    let v00 = j * s + i;
    let (v10, v11, v01) = (v00 + 1, v00 + s + 1, v00 + s);
    // S1 triangles: (00, 10, 11) where fx >= fy, else (00, 11, 01).
    let (a, b, c, wa, wb, wc) =
        if fx >= fy { (v00, v10, v11, 1.0 - fx, fx - fy, fy) } else { (v00, v11, v01, 1.0 - fy, fx, fy - fx) };
    let h = wa * m.h[a] + wb * m.h[b] + wc * m.h[c];
    let mut nn = [0.0; 3];
    for d in 0..3 {
        nn[d] = wa * m.nrm[a][d] + wb * m.nrm[b][d] + wc * m.nrm[c][d];
    }
    let l = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
    (h, [nn[0] / l, nn[1] / l, nn[2] / l])
}

/// Footprint statistics of one rendered surface.
#[derive(Clone, Copy, Default)]
struct Stats {
    h: f64,
    nbar: [f64; 3], // mean unit normal (not renormalized)
    slope_rms: f64, // RMS of |grad h|
    rock: f64,      // fraction with slope (1 - n.z) above 0.35 (middle of S1's rock ramp)
    albedo: f64,
    luma: f64,
}

fn stats(m: &Mesh) -> Stats {
    let mut st = Stats::default();
    let mut s2 = 0.0;
    for b in 0..S {
        for a in 0..S {
            let (h, n) = sample(m, (a as f64 + 0.5) / S as f64, (b as f64 + 0.5) / S as f64);
            st.h += h;
            for d in 0..3 {
                st.nbar[d] += n[d];
            }
            s2 += (n[0] * n[0] + n[1] * n[1]) / (n[2] * n[2]);
            st.rock += ((1.0 - n[2]) > 0.35) as u32 as f64;
            let (al, y) = shade(h, n);
            st.albedo += al;
            st.luma += y;
        }
    }
    let k = (S * S) as f64;
    st.h /= k;
    for d in 0..3 {
        st.nbar[d] /= k;
    }
    st.slope_rms = (s2 / k).sqrt();
    st.rock /= k;
    st.albedo /= k;
    st.luma /= k;
    st
}

fn angle_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    ((a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb)).clamp(-1.0, 1.0).acos().to_degrees()
}
fn len3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn summary(v: &[f64]) -> Value {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
    let mut a: Vec<f64> = v.iter().map(|x| x.abs()).collect();
    a.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let p95 = a[((a.len() as f64 - 1.0) * 0.95).round() as usize];
    json!({"mean": m, "sd": sd, "se": sd / n.sqrt(), "p95_abs": p95, "max_abs": a[a.len() - 1]})
}

/// Measure parent level `level` against its children for `nodes` sampled nodes.
pub fn measure_level(g: &Gen, level: u32, nodes: usize, target_px: f64) -> Value {
    let side = 1u64 << level;
    let keys: Vec<(u32, u32)> = if side * side <= nodes as u64 {
        (0..side * side).map(|i| ((i % side) as u32, (i / side) as u32)).collect()
    } else {
        (0..nodes as u64)
            .map(|i| {
                let r = mix64(i ^ ((level as u64) << 48));
                (((r & 0xffff_ffff) % side) as u32, ((r >> 32) % side) as u32)
            })
            .collect()
    };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
    let chunk = keys.len().div_ceil(threads);
    let per_node: Vec<(Stats, Stats)> = std::thread::scope(|sc| {
        let hs: Vec<_> = keys
            .chunks(chunk.max(1))
            .map(|ks| sc.spawn(move || ks.iter().map(|&(ix, iy)| (stats(&mesh(g, level, ix, iy, level)), stats(&mesh(g, level, ix, iy, level + 1)))).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let cell_m = (1u32 << (MAX_LEVEL - level)) as f64 * FINEST_M; // parent cell
    let col = |f: &dyn Fn(&Stats, &Stats) -> f64| per_node.iter().map(|(p, c)| f(p, c)).collect::<Vec<f64>>();
    let dh = col(&|p, c| c.h - p.h);
    let dh_px = col(&|p, c| (c.h - p.h) / cell_m * target_px);
    let dn = col(&|p, c| angle_deg(p.nbar, c.nbar));
    let drough = col(&|p, c| (1.0 - len3(c.nbar)) - (1.0 - len3(p.nbar)));
    let dslope = col(&|p, c| c.slope_rms - p.slope_rms);
    let drock = col(&|p, c| c.rock - p.rock);
    let dalb = col(&|p, c| c.albedo - p.albedo);
    let dy = col(&|p, c| c.luma - p.luma);
    let dy_rel = col(&|p, c| (c.luma - p.luma) / p.luma.max(1e-6));
    // Bias of the mean normal over all sampled nodes (aggregate tilt).
    let (mut np, mut nc) = ([0.0; 3], [0.0; 3]);
    for (p, c) in &per_node {
        for d in 0..3 {
            np[d] += p.nbar[d];
            nc[d] += c.nbar[d];
        }
    }
    let mean = |f: &dyn Fn(&Stats) -> f64, child: bool| per_node.iter().map(|(p, c)| f(if child { c } else { p })).sum::<f64>() / per_node.len() as f64;
    json!({
        "level": level, "nodes": per_node.len(), "parent_cell_m": cell_m,
        "parent": {"h": mean(&|s| s.h, false), "rough": mean(&|s| 1.0 - len3(s.nbar), false), "slope_rms": mean(&|s| s.slope_rms, false), "rock": mean(&|s| s.rock, false), "albedo": mean(&|s| s.albedo, false), "luma": mean(&|s| s.luma, false)},
        "child": {"h": mean(&|s| s.h, true), "rough": mean(&|s| 1.0 - len3(s.nbar), true), "slope_rms": mean(&|s| s.slope_rms, true), "rock": mean(&|s| s.rock, true), "albedo": mean(&|s| s.albedo, true), "luma": mean(&|s| s.luma, true)},
        "dh_m": summary(&dh), "dh_px_at_split": summary(&dh_px), "dh_cell_frac": dh.iter().sum::<f64>() / dh.len() as f64 / cell_m,
        "dnormal_deg_per_node": summary(&dn), "dnormal_deg_aggregate": angle_deg(np, nc),
        "drough": summary(&drough), "dslope_rms": summary(&dslope), "drock_frac": summary(&drock),
        "dalbedo": summary(&dalb), "dluma_8bit": summary(&dy), "dluma_rel": summary(&dy_rel),
    })
}
