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
use crate::height::{Terrain, octave_amp, page_finest_m};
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
        for b in 0..3u64 {
            for a in 0..3u64 {
                let h = t.eval(&pr, fm, face, i0 + a * size / 2, j0 + b * size / 2, DVec2::ZERO, page.level, 0.0).h_rel;
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        let node_m = size as f64 * fm;
        hmin = hmin.max(lo - pad - 0.25 * node_m);
        hmax = hmax.min(hi + pad + 0.25 * node_m);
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
    let mut ev = NodeEval { page, hmin, hmax, cell_m, dist: (dist - rad).max(cyl).max(1e-3), fate: Fate::CulledFrustum, frustum_slack, horizon_slack };
    if frustum_slack < 0.0 {
        return ev;
    }
    if horizon_slack < 0.0 {
        ev.fate = Fate::CulledHorizon;
        return ev;
    }
    ev.fate = Fate::Visible { ratio: cell_m / ev.dist * view.ppr / target_px };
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
