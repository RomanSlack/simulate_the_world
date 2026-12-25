//! Per-cell coverage calibration (coverage-preserving downscaling, clouds-0005).
//!
//! The coverage threshold is exact in expectation (noise.rs), but one 0.25 deg cell holds only
//! about a dozen independent 8 km noise blobs, so its realized cloud fraction scatters around
//! the snapshot cover (synthetic test before calibration: MAE 0.057 to 0.065, max 0.17 to
//! 0.23). Shrinking the octaves until the scatter fits max 0.10 over a million cells would
//! leave no structure larger than about 1 km. Instead, two derived per-node fields are solved
//! once per snapshot:
//!
//! * `noise_offset` (delta, noise units, two slots): per-node shift of the coverage threshold
//!   for which the generated cloud fraction of each cell, at the profile core (c = 1),
//!   equals the snapshot cover: slot 0 at state 1 (only the 8 km octave resolved, 2 km
//!   footprint), slot 1 at state 2 (8 and 4 km, the 1 km reference footprint), reused by the
//!   finer states whose octaves average out within a cell (residual 0.35% at 500 m). One
//!   offset for all states left a 1.4% mean-extinction step at the 2 km footprint over a
//!   4 x 4 cell box, from the realized mean of the 4 km octave. Newton steps with each cell's
//!   realized slope (measured in the same pass), floored at the global D_0 density; each
//!   step's per-cell correction is deconvolved through the bilinear cell-mean stencil so
//!   neighbouring nodes do not fight. Four iterations per state reach max 0.060 over all
//!   cells of era5-2012-06-25T18, poles included (clouds-0009).
//! * `cover_lod0` (f#): the cover used where no coverage octave is resolved (state 0, where
//!   p = f# c exactly). Solved so that state 0 has the same mean extinction per cell as the
//!   generated field: its bilinear cell mean equals (1/C) integral of the generated cell
//!   fraction over the height profile c(hn), not the snapshot cover (calibrating to c = 1
//!   only left a 1.7 to 2.1% mean-extinction step at the state 0 transition, because the
//!   thresholded fraction is not linear in c; experiments.jsonl).
//!
//! Both are continuous functions of the snapshot and the noise; each Jacobi update reads only
//! the previous iterate, so the result does not depend on thread count.

use glam::DVec3;
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

use crate::density::{PROFILE_INTEGRAL, R_COV};
use crate::noise::CloudNoise;
use crate::snapshot::{GRID_DEG, N_LAYERS, NLAT, NLON, Snapshot, bilinear_taps};

/// Inner iterations of the cell-mean stencil inversion.
const STENCIL_ITERS: usize = 10;

/// 6-point Gauss-Legendre nodes and weights on [0, 1].
const GL_T: [f64; 6] = [
    0.033_765_242_898_424,
    0.169_395_306_766_868,
    0.380_690_406_958_402,
    0.619_309_593_041_598,
    0.830_604_693_233_132,
    0.966_234_757_101_576,
];
const GL_W: [f64; 6] = [
    0.085_662_246_189_585,
    0.180_380_786_524_069,
    0.233_956_967_286_346,
    0.233_956_967_286_346,
    0.180_380_786_524_069,
    0.085_662_246_189_585,
];

fn idx(i: usize, j: usize) -> usize {
    i * NLON + j
}

/// Latitude weights (north neighbour, own row, south neighbour) of the bilinear interpolant's
/// mean over a cell of row `i`, with the metric's cos(lat) area weight over lat_c +- 0.125 deg
/// (clamped at the poles). Within 0.003 of [1/8, 3/4, 1/8] equatorward of 85 deg; [0.083,
/// 0.75, 0.167] in row 1 and [0, 0.67, 0.33] in the pole row, whose cells are half cells that
/// shrink to a point (clouds-0009: the flat stencil left the pole row the globe's worst).
fn lat_stencil(i: usize) -> [f64; 3] {
    static T: std::sync::OnceLock<Vec<[f64; 3]>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        (0..NLAT)
            .map(|i| {
                const N: usize = 512;
                let lat_c = 90.0 - GRID_DEG * i as f64;
                let (mut sw, mut wn, mut ws) = (0.0, 0.0, 0.0);
                for a in 0..N {
                    let t = (a as f64 + 0.5) / N as f64 - 0.5; // cell units, north positive
                    let lat = lat_c + GRID_DEG * t;
                    if lat.abs() > 90.0 {
                        continue;
                    }
                    let w = lat.to_radians().cos();
                    sw += w;
                    if t > 0.0 {
                        wn += w * t;
                    } else {
                        ws -= w * t;
                    }
                }
                [wn / sw, 1.0 - (wn + ws) / sw, ws / sw]
            })
            .collect()
    })[i]
}

/// Bilinear-interpolant mean over cell (i, j): separable stencil, [1/8, 3/4, 1/8] in
/// longitude and `lat_stencil` in latitude.
fn stencil_mean(g: &[f64], i: usize, j: usize) -> f64 {
    let w = [0.125, 0.75, 0.125];
    let mut m = 0.0;
    for (a, wa) in lat_stencil(i).iter().enumerate() {
        let ii = (i + a).saturating_sub(1).min(NLAT - 1);
        for (b, wb) in w.iter().enumerate() {
            let jj = (j + NLON + b - 1) % NLON;
            m += wa * wb * g[idx(ii, jj)];
        }
    }
    m
}

/// Jacobi solve of stencil_mean(g) = target on `nodes` (others fixed), clamped to [lo, hi].
fn solve_cell_means(g: &mut [f64], nodes: &[(usize, usize)], target: &[f64], lo: f64, hi: f64) {
    for _ in 0..STENCIL_ITERS {
        let cur = g.to_vec();
        for (n, &(i, j)) in nodes.iter().enumerate() {
            let k = idx(i, j);
            g[k] = (cur[k] + target[n] - stencil_mean(&cur, i, j)).clamp(lo, hi);
        }
    }
}

/// Whether cell (i, j) of layer `l` is exactly clear (all 3 x 3 nodes whose bilinear patches
/// touch the cell have cover 0) or exactly overcast (all 1). Such cells generate p = 0 or 1
/// everywhere (at c = 1), so measuring them is skipped.
fn trivial_cover(s: &Snapshot, l: usize, i: usize, j: usize) -> Option<f64> {
    let c = &s.layers[l].cover;
    let v0 = c[idx(i, j)];
    if v0 != 0.0 && v0 != 1.0 {
        return None;
    }
    for a in 0..3 {
        let ii = (i + a).saturating_sub(1).min(NLAT - 1);
        for b in 0..3 {
            if c[idx(ii, (j + NLON + b - 1) % NLON)] != v0 {
                return None;
            }
        }
    }
    Some(v0 as f64)
}

/// Generated cell fraction per layer over cell (i, j) at `footprint_m` for each height-profile
/// factor in `cs` (target fraction cover x c), sampled on the grid of `metrics::cell_cover`
/// with spacing `spacing_m`. Layers with `active[l] == false` are not evaluated. Entry
/// `cs.len()` of each layer is the cell's realized slope -d(fraction)/d(offset) at `cs[0]`
/// (offset shifted uniformly over the cell).
#[allow(clippy::too_many_arguments)]
fn cell_fractions(
    s: &Snapshot,
    noise: &CloudNoise,
    i: usize,
    j: usize,
    cs: &[f64],
    footprint_m: f64,
    spacing_m: f64,
    active: [bool; N_LAYERS],
) -> [Vec<f64>; N_LAYERS] {
    let lat_c = 90.0 - GRID_DEG * i as f64;
    let lon_c = GRID_DEG * (j % NLON) as f64;
    let deg_m = 111_195.0;
    let n_lat = ((GRID_DEG * deg_m / spacing_m).round() as usize).max(1);
    let mut sum_w = 0.0;
    let mut sum: [Vec<f64>; N_LAYERS] = std::array::from_fn(|_| vec![0.0; cs.len() + 1]);
    let mut fcs = vec![0.0; cs.len()];
    let mut out = vec![0.0; cs.len()];
    let mut dout = vec![0.0; cs.len()];
    for a in 0..n_lat {
        let lat = (lat_c - GRID_DEG / 2.0 + GRID_DEG * (a as f64 + 0.5) / n_lat as f64).clamp(-90.0, 90.0);
        let cl = lat.to_radians().cos();
        // At least 4 samples per row: near the poles a cell is narrower than the spacing,
        // and a single central sample would miss the cell's longitude extent (the cell mean
        // of the bilinear interpolant that calibration inverts).
        let n_lon = ((GRID_DEG * deg_m * cl / spacing_m).round() as usize).max(4);
        for b in 0..n_lon {
            let lon = lon_c - GRID_DEG / 2.0 + GRID_DEG * (b as f64 + 0.5) / n_lon as f64;
            let pos: DVec3 = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
            let x = (pos / pos.length() * R_COV).to_array();
            let (taps, tw) = bilinear_taps(lat, lon);
            let w = cl / n_lon as f64;
            sum_w += w;
            for (l, acc) in sum.iter_mut().enumerate() {
                if !active[l] {
                    continue;
                }
                let g = &s.layers[l];
                let interp = |v: &[f32]| -> f64 { (0..4).map(|k| tw[k] * v[taps[k]] as f64).sum() };
                let cover = interp(&g.cover);
                let off = [interp(&g.noise_offset[0]), interp(&g.noise_offset[1])];
                for (f, cv) in fcs.iter_mut().zip(cs) {
                    *f = cover * cv;
                }
                noise.coverage_resolved_many(l, x, &fcs, off, footprint_m, &mut out, Some(&mut dout));
                for (a, p) in acc.iter_mut().zip(&out) {
                    *a += w * p;
                }
                acc[cs.len()] += w * dout[0];
            }
        }
    }
    sum.map(|v| v.iter().map(|x| x / sum_w).collect())
}

/// Per node, per layer: cell fractions at `cs`, on `threads` threads (dynamic scheduling in
/// blocks of 256 nodes; the result does not depend on the thread count). `skip_trivial`
/// fills exactly clear or overcast cells without evaluating them (valid when cs = [1]; for
/// clear cells at any c).
fn measure(
    s: &Snapshot,
    noise: &CloudNoise,
    nodes: &[(usize, usize)],
    cs: &[f64],
    footprint_m: f64,
    spacing_m: f64,
    threads: usize,
) -> Vec<[Vec<f64>; N_LAYERS]> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    const BLOCK: usize = 256;
    let only_core = cs.iter().all(|&c| c == 1.0);
    let res: Vec<Mutex<[Vec<f64>; N_LAYERS]>> =
        (0..nodes.len()).map(|_| Mutex::new(Default::default())).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..threads.max(1) {
            sc.spawn(|| {
                loop {
                    let start = next.fetch_add(BLOCK, Ordering::Relaxed);
                    if start >= nodes.len() {
                        break;
                    }
                    for (n, &(i, j)) in nodes.iter().enumerate().skip(start).take(BLOCK) {
                        let triv: [Option<f64>; N_LAYERS] = std::array::from_fn(|l| {
                            trivial_cover(s, l, i, j).filter(|&v| v == 0.0 || only_core)
                        });
                        let active = triv.map(|t| t.is_none());
                        let mut r = if active.iter().any(|&a| a) {
                            cell_fractions(s, noise, i, j, cs, footprint_m, spacing_m, active)
                        } else {
                            std::array::from_fn(|_| vec![0.0; cs.len() + 1])
                        };
                        for (l, t) in triv.iter().enumerate() {
                            if let Some(v) = t {
                                r[l] = vec![*v; cs.len() + 1];
                                r[l][cs.len()] = 0.0;
                            }
                        }
                        *res[n].lock().unwrap() = r;
                    }
                }
            });
        }
    });
    res.into_iter().map(|m| m.into_inner().unwrap()).collect()
}

/// Footprints at which exactly state 1 (8 km octave) and state 2 (plus 4 km) are resolved
/// with no octave fading in; index = `noise_offset` slot. Each state is measured with sample
/// spacing equal to its footprint (state 2 at 1 km is the `clouds.cover_vs_source` sampling).
pub const STATE_FOOTPRINTS_M: [f64; 2] = [2000.0, 1000.0];

/// Per-iteration statistics of generated minus snapshot cover per layer: (MAE, max, mean).
pub type CalStats = [(f64, f64, f64); N_LAYERS];

/// Solve `noise_offset` and `cover_lod0` for nodes in rows `rows` and columns `cols` (columns
/// wrap modulo 1440). Nodes outside keep their current values (zero offset and the raw cover
/// by default). Returns the c = 1 error statistics before each offset iteration and after
/// the last.
pub fn calibrate(
    s: &mut Snapshot,
    noise: &CloudNoise,
    rows: std::ops::Range<usize>,
    cols: std::ops::Range<usize>,
    iterations: usize,
    threads: usize,
) -> Vec<(usize, CalStats)> {
    let rows = rows.start..rows.end.min(NLAT);
    let nodes: Vec<(usize, usize)> = rows
        .clone()
        .flat_map(|i| cols.clone().map(move |j| (i, j % NLON)))
        .collect();
    let nn = nodes.len().max(1) as f64;
    let mut history = Vec::new();
    for (slot, &fp) in STATE_FOOTPRINTS_M.iter().enumerate() {
    for it in 0..=iterations {
        let m = measure(s, noise, &nodes, &[1.0], fp, fp, threads);
        let mut stats = [(0.0, 0.0, 0.0); N_LAYERS];
        for (l, st) in stats.iter_mut().enumerate() {
            let errs: Vec<f64> = nodes
                .iter()
                .zip(&m)
                .map(|(&(i, j), r)| r[l][0] - s.layers[l].cover[idx(i, j)] as f64)
                .collect();
            let mae = errs.iter().map(|e| e.abs()).sum::<f64>() / nn;
            let max = errs.iter().fold(0f64, |a, e| a.max(e.abs()));
            *st = (mae, max, errs.iter().sum::<f64>() / nn);
            if it == iterations {
                continue;
            }
            // Raising the threshold by d lowers the cell's cover by its realized slope x d. The
            // global slope pdf_D0(thr) is right on average but not per cell: a small cell (near
            // the poles, 28 km x under 2.4 km) sees a narrow sample of the coarse octaves, and
            // its realized slope reached 3.5x the global one, so the step overshot by more than
            // 2x and never converged (clouds-0009). Use the realized slope, but never below the
            // global one: a cell in a flat tail (slope near 0) would otherwise jump to the
            // opposite tail (experiments.jsonl).
            let rhs: Vec<f64> = nodes
                .iter()
                .zip(&m)
                .zip(&errs)
                .map(|((&(i, j), r), e)| {
                    let t = (s.layers[l].cover[idx(i, j)] as f64).clamp(0.02, 0.98);
                    let global = noise.pdf0(noise.inv_cdf(1.0 - t)).max(0.05);
                    e / r[l][1].max(global)
                })
                .collect();
            let mut delta = vec![0.0; NLAT * NLON];
            solve_cell_means(&mut delta, &nodes, &rhs, -2.0, 2.0);
            for &(i, j) in &nodes {
                let k = idx(i, j);
                let v = (s.layers[l].noise_offset[slot][k] as f64 + delta[k]).clamp(-4.0, 4.0);
                s.layers[l].noise_offset[slot][k] = v as f32;
            }
        }
        history.push((slot + 1, stats));
    }
    }
    // State 0 cover: same per-cell mean extinction as the generated field. Over the profile,
    // integral of g(c(hn)) dhn = 0.4 g(1) + 0.6 integral_0^1 g(S(t)) dt (smoothstep S; rise
    // and fall map to the same c values).
    let mut cs: Vec<f64> = GL_T.iter().map(|t| t * t * (3.0 - 2.0 * t)).collect();
    cs.push(1.0);
    let m = measure(s, noise, &nodes, &cs, STATE_FOOTPRINTS_M[0], STATE_FOOTPRINTS_M[0], threads);
    for l in 0..N_LAYERS {
        let target: Vec<f64> = m
            .iter()
            .map(|r| {
                let g = &r[l];
                let ramp: f64 = GL_W.iter().zip(g).map(|(w, v)| w * v).sum();
                (0.4 * g[6] + 0.6 * ramp) / PROFILE_INTEGRAL
            })
            .collect();
        let mut g: Vec<f64> = s.layers[l].cover_lod0.iter().map(|&v| v as f64).collect();
        solve_cell_means(&mut g, &nodes, &target, 0.0, 1.0);
        for &(i, j) in &nodes {
            s.layers[l].cover_lod0[idx(i, j)] = g[idx(i, j)] as f32;
        }
    }
    history
}

/// FNV-1a 64 over bytes (cache keys only).
fn fnv1a64(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

const MAGIC: &[u8; 8] = b"STWCAL1\0";

fn cache_path(s: &Snapshot, noise: &CloudNoise, dir: &std::path::Path, iterations: usize) -> std::path::PathBuf {
    let basis = 0xcbf2_9ce4_8422_2325u64;
    let hs = s.layers.iter().fold(basis, |h, g| fnv1a64(h, bytemuck::cast_slice(&g.cover)));
    let mut hn = fnv1a64(basis, &noise.texels);
    for c in &noise.cdf {
        for v in &c.v {
            hn = fnv1a64(hn, &v.to_le_bytes());
        }
    }
    dir.join(format!("{}-it{iterations}-{hn:016x}-{hs:016x}.cal", s.id))
}

/// Load only an exact match. A local weather overlay must not trigger
/// minutes of global calibration while the observer is waiting.
pub fn load_cached(s: &mut Snapshot, noise: &CloudNoise, dir: &std::path::Path, iterations: usize) -> bool {
    let n = NLAT * NLON;
    let path = cache_path(s, noise, dir, iterations);
    if let Ok(bytes) = std::fs::read(path)
        && bytes.len() == 8 + 9 * n * 4
        && &bytes[..8] == MAGIC
    {
        let mut chunks = bytes[8..].chunks_exact(4 * n);
        for g in s.layers.iter_mut() {
            let [o0, o1] = &mut g.noise_offset;
            for dst in [&mut g.cover_lod0, o0, o1] {
                let c = chunks.next().expect("length checked");
                *dst = c.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            }
        }
        return true;
    }
    false
}

/// [`calibrate`] over every node of the globe, cached as a file in `dir` (clouds-0006: the
/// render passes need the whole globe, and solving it takes minutes). The file name carries
/// the snapshot id, the iteration count and digests of the snapshot's covers and of the noise
/// (texels and CDF tables), so a changed input never reuses a stale result. The result does
/// not depend on `threads`. Returns true if the cache was used.
pub fn calibrate_cached(
    s: &mut Snapshot,
    noise: &CloudNoise,
    dir: &std::path::Path,
    iterations: usize,
    threads: usize,
) -> std::io::Result<bool> {
    if load_cached(s, noise, dir, iterations) {
        return Ok(true);
    }
    let n = NLAT * NLON;
    let path = cache_path(s, noise, dir, iterations);
    let state = if path.exists() { "cut short or damaged" } else { "missing" };
    eprintln!("stw: clouds calibration {} is {state}: solving it now, which takes minutes; the picture will be right", path.display());
    calibrate(s, noise, 0..NLAT, 0..NLON, iterations, threads);
    std::fs::create_dir_all(dir)?;
    let mut out = Vec::with_capacity(8 + 9 * n * 4);
    out.extend_from_slice(MAGIC);
    for g in &s.layers {
        for v in [&g.cover_lod0, &g.noise_offset[0], &g.noise_offset[1]] {
            for x in v {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &out)?;
    std::fs::rename(&tmp, &path)?;
    Ok(false)
}
