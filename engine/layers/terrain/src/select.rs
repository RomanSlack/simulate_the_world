//! Cluster selection on the cube-sphere: the f64 CPU reference of the GPU-driven
//! selection (`shaders/select.slang`, terrain-0003), also used by the CPU-driven
//! render path. A cluster is keyed by its footprint cell at level L and holds the
//! 8 x 8 cells of level V = L + 3 (S1's layout).
//!
//! The traversal starts at the 384 level-3 nodes (the GPU path pins their clusters).
//! Per node:
//! - **Page:** the deepest page level `<= V` holding the node centre.
//! - **Height bounds:** min/max of the page samples the node covers plus the 2-sample
//!   Catmull-Rom support (the GPU reads the same integer ranges from precomputed
//!   tables), widened by 0.28125 of their range (the interpolant's overshoot bound:
//!   negative Catmull-Rom lobes, 2 x 0.125 x 1.125 in 2D) and by the refinement
//!   octaves' amplitude sum. Nodes within 4 samples also bound the interpolant at
//!   their 3 x 3 node points with a quarter-node margin (terrain-0002's near-camera fix).
//! - **Sphere:** 3 x 3 node points at both heights, centre = mean, plus the sagitta.
//! - **Culling:** frustum side planes, then a horizon sphere of radius `OCCLUDER_R`.
//! - **Split:** while (node edge / 8) / distance x px per radian > target px, up to
//!   `max_level`.

use glam::{DMat4, DVec2, DVec3, DVec4};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_planet_shape::WGS84;
use stw_planet_shape::cube::finest_to_normal;
use stw_procgen_core::CellKey;

use crate::gpu::quantize_href;
use crate::height::{SLOPE_REF, Terrain, octave_amp, page_finest_m, refine_noise};
use crate::pages::{BORDER, PAGE_CELLS, PageKey};

/// Coarsest level the traversal visits; its 384 clusters are always resident.
pub const ROOT_LEVEL: u8 = 3;
/// Overshoot bound of the 2D Catmull-Rom interpolant, as a fraction of the sample range.
pub const CR_OVERSHOOT: f64 = 0.28125;

/// One selected cluster.
#[derive(Clone, Copy, Debug)]
pub struct Selected {
    pub key: CellKey,
    /// Data page the cluster samples (level P <= V).
    pub page: PageKey,
    /// Reference height (m): the page sample nearest the cluster centre, rounded to 1/256 m.
    pub h_ref: f64,
    /// Mean edge of one vertex cell (level V), metres.
    pub cell_m: f64,
    pub dist: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct SelectParams {
    pub target_px: f64,
    pub min_level: u8,
    pub max_level: u8,
}

/// geology-0014: incidence-aware split. A node's projected cell is compressed along one
/// screen axis by the cosine of the view incidence; on ground seen at a grazing angle (the
/// valley floor from a standpoint, a long lens) the isotropic rule refined that axis to
/// sub-pixel cells and filled the cluster pool, so the far mountain faces were drawn from
/// level-17 stand-ins (vv001). The split test multiplies the projected cell by
/// g = clamp(k c_inc, g_min, 1), with c_inc the same upper bound on the incidence cosine as
/// the normal-tile test (`fine_ok`): the radial elevation of the node plus the sine of its
/// steepest slope. Steep faces (c_inc >= 1 / k) are unchanged. `STW_TERRAIN_INC=k,g_min`
/// (`0`: off, the isotropic rule).
pub fn incidence() -> (f64, f64) {
    static INC: std::sync::OnceLock<(f64, f64)> = std::sync::OnceLock::new();
    *INC.get_or_init(|| match std::env::var("STW_TERRAIN_INC") {
        Ok(v) if v.trim() == "0" => (0.0, 1.0),
        Ok(v) => {
            let x: Vec<f64> = v.split(',').map(|s| s.trim().parse().expect("STW_TERRAIN_INC=k,g_min")).collect();
            (x[0], x[1])
        }
        Err(_) => (1.0, 0.25),
    })
}

/// The incidence factor g for a node (see `incidence`): `c` node centre from the eye, `up`
/// the local up there, `rise` its height range over its width.
pub fn incidence_factor(c: DVec3, up: DVec3, rise: f64) -> f64 {
    let (k, gmin) = incidence();
    if k <= 0.0 {
        return 1.0;
    }
    let c_inc = (c.dot(up).abs() / c.length() + rise / (1.0 + rise * rise).sqrt()).min(1.0);
    (k * c_inc).clamp(gmin, 1.0)
}

impl Default for SelectParams {
    fn default() -> Self {
        SelectParams { target_px: 4.0, min_level: 3, max_level: 29 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SelectStats {
    pub visited: u32,
    pub culled_frustum: u32,
    pub culled_horizon: u32,
    pub per_level: Vec<u32>,
}

/// Largest refinement amplitude sum below data level `p` (bounds padding).
pub fn refinement_pad(p: u8, finest_m: f64) -> f64 {
    (1..=(32 - p as u32)).map(|w| octave_amp(w, finest_m, 1.0)).sum()
}

/// Max |gradient| of the refinement noise per lattice cell of its octave: 2.92 measured
/// over 2 x 10^7 points (`examples/noise_bounds.rs`), with margin. Its max |value| is 1.
pub const NOISE_GRAD_MAX: f64 = 3.5;

/// terrain-0019: interval of the refinement term `f(x) sum_w amp_w n_w(x)` over a node of
/// `size` finest units centred on (ic, jc), for nodes at least 4x finer than their data
/// cells (`size * 4 <= 2^(32 - p)`). `h3` are the data heights at the node's 3 x 3 points.
/// Octaves of wavelength >= 4 node sizes are evaluated at the centre and bounded by their
/// gradient over the half diagonal; finer ones by their amplitude; the slope factor f by
/// the data gradients of the four quadrants, widened by their spread. Replaces the full
/// `refinement_pad` (4.7 m on 1 arc-second data), which near a camera 1.7 m above ground
/// kept centimetre nodes below the frame inside the frustum (67,000 missing nodes, the
/// request list full every frame at the Valley View).
#[allow(clippy::too_many_arguments)]
pub fn refinement_interval(t: &Terrain, face: u8, ic: u64, jc: u64, size: u64, level: u8, p: u8, fm: f64, h3: &[[f64; 3]; 3]) -> (f64, f64) {
    let half_m = 0.5 * size as f64 * fm;
    let (mut smin, mut smax) = (f64::MAX, 0.0f64);
    for qb in 0..2 {
        for qa in 0..2 {
            let gx = 0.5 * ((h3[qb][qa + 1] - h3[qb][qa]) + (h3[qb + 1][qa + 1] - h3[qb + 1][qa])) / half_m;
            let gy = 0.5 * ((h3[qb + 1][qa] - h3[qb][qa]) + (h3[qb + 1][qa + 1] - h3[qb][qa + 1])) / half_m;
            let sl = gx.hypot(gy);
            smin = smin.min(sl);
            smax = smax.max(sl);
        }
    }
    let spread = smax - smin;
    let f_lo = ((smin - spread).max(0.0) / SLOPE_REF).clamp(0.1, 1.0);
    let f_hi = ((smax + spread) / SLOPE_REF).clamp(0.1, 1.0);
    let w_coarse = 34u32.saturating_sub(level as u32).max(1);
    let r_units = 0.5 * std::f64::consts::SQRT_2 * size as f64;
    let (mut nc, mut e) = (0.0, 0.0);
    let (iu, ju) = (ic.min(u32::MAX as u64) as u32, jc.min(u32::MAX as u64) as u32);
    for w in 1..=(32 - p as u32) {
        let amp = octave_amp(w, fm, 1.0);
        if w >= w_coarse {
            nc += amp * refine_noise(&t.ls, face, iu, ju, DVec2::ZERO, w).v;
            e += amp * (NOISE_GRAD_MAX * r_units / (w as f64).exp2()).min(2.0);
        } else {
            e += amp;
        }
    }
    let (n_lo, n_hi) = (nc - e, nc + e);
    ((f_lo * n_lo).min(f_hi * n_lo), (f_lo * n_hi).max(f_hi * n_hi))
}

/// Smallest geocentric radius of the solid surface, used as the horizon occluder:
/// the polar radius minus 11 km (deepest trench).
pub const OCCLUDER_R: f64 = 6_356_752.3 - 11_000.0;

/// The four side planes of the view frustum (camera-relative ECEF axes, unit normals;
/// inside if `n . x + w >= 0`). The reversed-Z infinite projection has no usable near
/// or far plane; behind-camera nodes fail one of the side pairs.
pub fn frustum_planes(cam: &CameraState) -> [DVec4; 4] {
    let vp: DMat4 = view_proj_rte_f64(cam);
    let r = |i: usize| vp.row(i);
    [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1)].map(|p| p / p.truncate().length())
}

/// Per-view constants of the selection.
pub struct View {
    pub planes: [DVec4; 4],
    pub ppr: f64,
    pub eye: DVec3,
    /// Distance from the eye to the occluder sphere's horizon.
    pub dh: f64,
}

impl View {
    pub fn new(cam: &CameraState) -> Self {
        let e = cam.pos;
        View { planes: frustum_planes(cam), ppr: cam.px_per_rad(), eye: e, dh: (e.length_squared() - OCCLUDER_R * OCCLUDER_R).max(0.0).sqrt() }
    }
}

/// Outcome of one node test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    CulledFrustum,
    CulledHorizon,
    /// Visible; `ratio` = projected cell size / target (split if > 1 and below max level).
    Visible { ratio: f64 },
}

#[derive(Clone, Copy, Debug)]
pub struct NodeEval {
    pub page: PageKey,
    pub hmin: f64,
    pub hmax: f64,
    pub cell_m: f64,
    pub dist: f64,
    pub fate: Fate,
    /// How far inside the culling tests the sphere is, relative to its radius
    /// (negative: culled): min over the side planes of (signed distance + radius),
    /// and the horizon test's margin. For reporting CPU and GPU disagreements.
    pub frustum_slack: f64,
    pub horizon_slack: f64,
    /// Pixels one cell spans in the direction the view compresses (the GPU's `fine_ok` is
    /// over 1 px: the drawn cluster gets a normal tile from the two finer page levels).
    pub fine_px: f64,
}

/// Bounds, sphere, culling and split ratio of one node (the GPU's `eval_child`).
pub fn eval_node(t: &Terrain, view: &View, k: CellKey, target_px: f64) -> NodeEval {
    let v = (k.level + 3).min(32);
    let (face, i0, j0, size) = k.footprint();
    let (ic, jc) = (i0 + size / 2, j0 + size / 2);
    let page = t.page_for(face, ic, jc, v);
    let pr = t.store.get(page).unwrap();
    let fm = page_finest_m(page);
    let pad = refinement_pad(page.level, fm);
    // samples under the node plus the 2-sample Catmull-Rom support
    let sh = 32 - page.level as u32;
    let px = |c: u64, p0: u32| (c >> sh) as i64 - (p0 * PAGE_CELLS) as i64 + BORDER as i64;
    let (xa, xb) = ((px(i0, page.pi) - 2).max(0), (px(i0 + size - 1, page.pi) + 2).min(67));
    let (ya, yb) = ((px(j0, page.pj) - 2).max(0), (px(j0 + size - 1, page.pj) + 2).min(67));
    let (mut qmin, mut qmax) = (f64::MAX, f64::MIN);
    for y in ya..=yb {
        for x in xa..=xb {
            let q = pr.q_at(x, y);
            qmin = qmin.min(q);
            qmax = qmax.max(q);
        }
    }
    let (o, s) = (pr.dir.offset as f64, pr.dir.scale as f64);
    let over = CR_OVERSHOOT * s * (qmax - qmin);
    let (mut hmin, mut hmax) = (o + s * qmin - over - pad, o + s * qmax + over + pad);
    if size <= 4u64 << sh {
        // Nodes within a few data samples: the sample stencil spans metres of height on
        // steep ground, so near the camera the sphere was far too big (65,000 clusters
        // at 4 m above ground, terrain-0002). Bound the data interpolant at the 3 x 3
        // node points instead, with a margin for its curvature between them.
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        let mut h3 = [[0.0; 3]; 3];
        for b in 0..3u64 {
            for a in 0..3u64 {
                let h = t.eval(&pr, fm, face, i0 + a * size / 2, j0 + b * size / 2, DVec2::ZERO, page.level, 0.0).h_rel;
                h3[b as usize][a as usize] = h;
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        let node_m = size as f64 * fm;
        let (r_lo, r_hi) = if size * 4 <= 1u64 << sh {
            refinement_interval(t, face, ic, jc, size, k.level, page.level, fm, &h3)
        } else {
            (-pad, pad)
        };
        hmin = hmin.max(lo + r_lo - 0.25 * node_m);
        hmax = hmax.min(hi + r_hi + 0.25 * node_m);
    }
    // bounding sphere: 3 x 3 grid of points at both heights, padded by the sagitta
    let mut pts = [DVec3::ZERO; 18];
    for b in 0..3u64 {
        for a in 0..3u64 {
            let n = 2 * (b * 3 + a) as usize;
            let nn = finest_to_normal(face, i0 + a * size / 2, j0 + b * size / 2);
            pts[n] = WGS84.point_from_normal(nn, hmin) - view.eye;
            pts[n + 1] = WGS84.point_from_normal(nn, hmax) - view.eye;
        }
    }
    let c = pts.iter().fold(DVec3::ZERO, |s, q| s + *q) / 18.0;
    let edge = (pts[4] - pts[0]).length().max((pts[12] - pts[0]).length());
    let rad = pts.iter().map(|q| (*q - c).length()).fold(0.0, f64::max) + edge * edge / (4.0 * 6.3e6);
    let cell_m = edge / 8.0;
    let dist = c.length();
    let frustum_slack = view.planes.iter().map(|pl| (pl.truncate().dot(c) + pl.w + rad) / rad).fold(f64::INFINITY, f64::min);
    let cl = (c + view.eye).length();
    let beyond = ((cl + rad).max(OCCLUDER_R).powi(2) - OCCLUDER_R * OCCLUDER_R).sqrt();
    let horizon_slack = (view.dh + beyond - (dist - rad)) / rad;
    // terrain-0004: also the distance to the vertical cylinder around the same points (the
    // GPU's `eval_child`): a tall pad (240 m on level 11 data) no longer splits every node
    // near a camera flying below it. Both shapes contain the node.
    let up = (c + view.eye).normalize();
    let (mut hv, mut hh) = (0.0f64, 0.0f64);
    for q in &pts {
        let d = *q - c;
        let v = d.dot(up);
        hv = hv.max(v.abs());
        hh = hh.max((d - v * up).length());
    }
    let sag = edge * edge / (4.0 * 6.3e6);
    let qv = -c.dot(up);
    let qh = (-c - qv * up).length();
    let cyl = (qh - hh - sag).max(0.0).hypot((qv.abs() - hv - sag).max(0.0));
    let mut ev = NodeEval { page, hmin, hmax, cell_m, dist: (dist - rad).max(cyl).max(1e-3), fate: Fate::CulledFrustum, frustum_slack, horizon_slack, fine_px: 0.0 };
    let s_up = (hmax - hmin) / (size as f64 * fm).max(1e-3);
    ev.fine_px = cell_m / ev.dist * view.ppr * (c.dot(up).abs() / dist + s_up / (1.0 + s_up * s_up).sqrt()).min(1.0);
    if frustum_slack < 0.0 {
        return ev;
    }
    if horizon_slack < 0.0 {
        ev.fate = Fate::CulledHorizon;
        return ev;
    }
    // the data's own rise over the stencil, without pads (GPU: `rise_data` in select.slang)
    let sample_m = fm * (1u64 << sh) as f64;
    let g = incidence_factor(c, up, s * (qmax - qmin) / (size as f64 * fm).max(5.0 * sample_m).max(1e-3));
    ev.fate = Fate::Visible { ratio: cell_m / ev.dist * view.ppr * g / target_px };
    ev
}

/// The 384 level-3 roots, face-major then j then i (the GPU's `root_slots` order).
pub fn roots() -> impl Iterator<Item = CellKey> {
    (0..6u8).flat_map(|f| (0..8u32).flat_map(move |j| (0..8u32).map(move |i| CellKey::new(f, ROOT_LEVEL, i, j))))
}

/// Selects the clusters to draw for `cam`.
pub fn select(t: &Terrain, cam: &CameraState, p: &SelectParams, out: &mut Vec<Selected>) -> SelectStats {
    out.clear();
    let mut st = SelectStats { per_level: vec![0; 33], ..Default::default() };
    let view = View::new(cam);
    let mut stack: Vec<CellKey> = roots().collect();
    while let Some(k) = stack.pop() {
        st.visited += 1;
        let ev = eval_node(t, &view, k, p.target_px);
        let ratio = match ev.fate {
            Fate::CulledFrustum => {
                st.culled_frustum += 1;
                continue;
            }
            Fate::CulledHorizon => {
                st.culled_horizon += 1;
                continue;
            }
            Fate::Visible { ratio } => ratio,
        };
        let split = k.level < p.min_level || (k.level < p.max_level && ratio > 1.0);
        if split {
            stack.extend(k.children());
        } else {
            st.per_level[k.level as usize] += 1;
            out.push(Selected { key: k, page: ev.page, h_ref: cluster_href(t, k, ev.page), cell_m: ev.cell_m, dist: ev.dist });
        }
    }
    st
}

/// Reference height of cluster `k` on page `page`: the sample nearest the centre,
/// rounded to 1/256 m (exact in f32).
pub fn cluster_href(t: &Terrain, k: CellKey, page: PageKey) -> f64 {
    let (_, i0, j0, size) = k.footprint();
    let (ic, jc) = (i0 + size / 2, j0 + size / 2);
    let pr = t.store.get(page).unwrap();
    let sh = 32 - page.level as u32;
    let px = |c: u64, p0: u32| (c >> sh) as i64 - (p0 * PAGE_CELLS) as i64 + BORDER as i64;
    quantize_href(pr.h_at(px(ic, page.pi).clamp(0, 67), px(jc, page.pj).clamp(0, 67)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_planet_shape::cube::normal_to_key;

    /// terrain-0019: the tightened node bounds still contain the full-resolution surface
    /// (every refinement octave, the node's data page) at random points of small nodes on
    /// 1 arc-second data (the Valley View floor on main's pages, Olympus' face) and on lidar.
    /// Skipped when the pages have not been built.
    #[test]
    fn node_bounds_contain_refined_surface() {
        let Ok(t) = Terrain::open_default() else {
            eprintln!("pages not built, skipped");
            return;
        };
        let view = View { planes: [DVec4::ZERO; 4], ppr: 1000.0, eye: DVec3::ZERO, dh: 0.0 };
        let mut x: u64 = 0x2545_f491_4f6c_dd1d;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let (mut checked, mut worst) = (0u32, f64::MAX);
        for &(lat, lon) in &[(40.701214f64, -111.858794f64), (40.6545, -111.7760), (40.6100, -111.7600), (40.5980, -111.7900)] {
            let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
            for level in 12..=29u8 {
                let (pk, _) = normal_to_key(n, level);
                let k = CellKey::new(pk.face, pk.level, pk.i, pk.j);
                let ev = eval_node(&t, &view, k, 4.0);
                let pr = t.store.get(ev.page).unwrap();
                let fm = page_finest_m(ev.page);
                let (face, i0, j0, size) = k.footprint();
                for _ in 0..200 {
                    let (i, j) = (i0 + (rnd() * size as f64) as u64, j0 + (rnd() * size as f64) as u64);
                    let h = t.eval(&pr, fm, face, i, j, DVec2::ZERO, 32, 0.0).h_rel;
                    assert!(h >= ev.hmin && h <= ev.hmax, "level {level} at {lat},{lon}: h {h} outside [{}, {}]", ev.hmin, ev.hmax);
                    worst = worst.min((h - ev.hmin).min(ev.hmax - h));
                    checked += 1;
                }
            }
        }
        eprintln!("{checked} points inside, closest to a bound {worst:.4} m");
    }
}
