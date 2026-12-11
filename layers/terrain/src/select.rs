//! CPU cluster selection on the cube-sphere (terrain-0002 allows CPU selection;
//! GPU-driven selection is terrain-0003). A cluster is keyed by its footprint cell at
//! level L and holds the 8 x 8 cells of level V = L + 3 (S1's layout).
//!
//! Split rule: S1's (cell size / distance x px per radian > target px), with the
//! distance to a conservative bounding sphere built from the data page's height range
//! plus the refinement octaves' amplitude. Culling: frustum planes and a spherical
//! horizon occluder.

use glam::{DMat4, DVec2, DVec3, DVec4};
use stw_core_coords::{CameraState, view_proj_rte_f64};
use stw_planet_shape::WGS84;
use stw_planet_shape::cube::finest_to_normal;
use stw_procgen_core::CellKey;

use crate::height::{Terrain, octave_amp, page_finest_m};
use crate::pages::{BORDER, PAGE_CELLS, PageKey};

/// One selected cluster.
#[derive(Clone, Copy, Debug)]
pub struct Selected {
    pub key: CellKey,
    /// Data page the cluster samples (level P <= V).
    pub page: PageKey,
    /// Reference height (m): the page sample nearest the cluster centre.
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
const OCCLUDER_R: f64 = 6_356_752.3 - 11_000.0;

pub fn frustum_planes(cam: &CameraState) -> [DVec4; 5] {
    let vp: DMat4 = view_proj_rte_f64(cam);
    let r = |i: usize| vp.row(i);
    [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2)].map(|p| p / p.truncate().length())
}

/// Selects the clusters to draw for `cam`.
pub fn select(t: &Terrain, cam: &CameraState, p: &SelectParams, out: &mut Vec<Selected>) -> SelectStats {
    out.clear();
    let mut st = SelectStats { per_level: vec![0; 33], ..Default::default() };
    let planes = frustum_planes(cam);
    let ppr = cam.px_per_rad();
    let e = cam.pos;
    let dh = (e.length_squared() - OCCLUDER_R * OCCLUDER_R).max(0.0).sqrt();
    let mut stack: Vec<CellKey> = (0..6).map(CellKey::face_root).collect();
    while let Some(k) = stack.pop() {
        st.visited += 1;
        let v = (k.level + 3).min(32);
        let (face, i0, j0, size) = k.footprint();
        let (ic, jc) = (i0 + size / 2, j0 + size / 2);
        let page = t.page_for(face, ic, jc, v);
        let pr = t.store.get(page).unwrap();
        let fm = page_finest_m(page);
        let pad = refinement_pad(page.level, fm);
        // height range of the page samples under the node, plus 2 cells for the C1 interpolant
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
        let (mut hmin, mut hmax) = (o + s * qmin - pad, o + s * qmax + pad);
        if size <= 4u64 << sh {
            // Nodes within a few data samples: the sample stencil spans metres of
            // height on steep ground, so near the camera the sphere was far too big
            // (65,000 clusters at 4 m above ground). Bound the data interpolant at
            // the 3 x 3 node points instead, with a margin for its curvature between them.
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
        let mut n = 0;
        for b in 0..3u64 {
            for a in 0..3u64 {
                let nn = finest_to_normal(face, i0 + a * size / 2, j0 + b * size / 2);
                pts[n] = WGS84.point_from_normal(nn, hmin);
                pts[n + 1] = WGS84.point_from_normal(nn, hmax);
                n += 2;
            }
        }
        let c = pts.iter().fold(DVec3::ZERO, |s, q| s + *q) / 18.0;
        let edge = (pts[4] - pts[0]).length().max((pts[12] - pts[0]).length());
        let rad = pts.iter().map(|q| (*q - c).length()).fold(0.0, f64::max) + edge * edge / (4.0 * 6.3e6);
        let rel = c - e;
        if planes.iter().any(|pl| pl.truncate().dot(rel) + pl.w < -rad) {
            st.culled_frustum += 1;
            continue;
        }
        let cl = c.length();
        let beyond = ((cl + rad).max(OCCLUDER_R).powi(2) - OCCLUDER_R * OCCLUDER_R).sqrt();
        if rel.length() - rad > dh + beyond {
            st.culled_horizon += 1;
            continue;
        }
        let d = (rel.length() - rad).max(1e-3);
        let cell_m = edge / 8.0;
        let split = k.level < p.min_level || (k.level < p.max_level && cell_m / d * ppr > p.target_px);
        if split {
            stack.extend(k.children());
        } else {
            let x = px(ic, page.pi).clamp(0, 67);
            let y = px(jc, page.pj).clamp(0, 67);
            st.per_level[k.level as usize] += 1;
            out.push(Selected { key: k, page, h_ref: pr.h_at(x, y), cell_m, dist: d });
        }
    }
    st
}
