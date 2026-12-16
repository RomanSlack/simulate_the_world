//! CDLOD-style morphing (terrain-0004; spec point 7): the f64 twin of the vertex
//! shader's morph factor in `shaders/terrain.slang` and its constants.
//!
//! Each vertex of a cluster of vertex level V stores its own height `h_f` and the
//! height `h_c` of the parent level's surface at the same point (generation pass): at
//! even vertices the height function at level V - 1 (one octave fewer, or the level
//! V - 1 page when V is a data level), at odd vertices the linear interpolation of
//! the two even neighbours along the parent's triangle edge or diagonal. The vertex
//! shader draws `h_f + m (h_c - h_f)` (normals likewise), so at m = 1 a cluster is
//! exactly its parent's mesh: shared edges with a coarser neighbour match, and a split
//! shows no change. Positions only move along the up vector.
//!
//! The morph factor is a function of the vertex alone (distance d to the selection
//! camera, its face coordinates), so neighbours agree on shared vertices:
//!
//! `m = clamp((d / D1 - S0) / (S1 - S0), 0, 1)`, `D1 = cell_len(V - 1) px_per_rad / target_px`
//!
//! `D1` is the distance at which the selection splits a node of the parent level
//! (split while `cell_m / dist > target / ppr`). A level-L leaf next to a coarser
//! leaf B: B did not split, so every vertex of B is at least `cell_B ppr / target`
//! away, which is `>= S1 D1` when `S1 <= cell_B / cell_len(V - 1)`: m = 1 on the
//! shared edge. A node that just split shows its parent's surface (children at
//! `d ~ D1`, m = 1) while the parent itself is still at m = 0 (`d ~ D1 / 2`, below
//! `S0`). The margins are measured by the test `morph_margins`.

use stw_planet_shape::cube::finest_to_normal;
use stw_planet_shape::WGS84;

/// Start of the morph ramp, in units of the parent level's split distance.
pub const S0: f64 = 0.60;
/// End of the ramp (m = 1).
pub const S1: f64 = 0.85;
/// Radius of the closed-form cell length (mean Earth radius; the ellipsoid's radii
/// of curvature differ by at most 0.7%, inside the margins).
pub const R_MEAN: f64 = 6_371_000.0;

/// Face coordinate x = s - 1/2 of finest unit `i` (s in [0, 1]).
pub fn face_x(i: u64) -> f64 {
    i as f64 / 4_294_967_296.0 - 0.5
}

/// Edge length (m) of a level-`level` cell at face coordinates (x, y) in
/// [-1/2, 1/2]: the larger of the two lattice directions, from the derivatives of
/// the quadratic face transform u = 4/3 (x + x |x|) and the gnomonic projection on a
/// sphere of radius `R_MEAN`. Twin of `cell_len` in `shaders/terrain.slang`.
pub fn cell_len(x: f64, y: f64, level: u32) -> f64 {
    let u = 4.0 / 3.0 * (x + x * x.abs());
    let v = 4.0 / 3.0 * (y + y * y.abs());
    let r2 = 1.0 + u * u + v * v;
    let fi = 4.0 / 3.0 * (1.0 + 2.0 * x.abs()) * (1.0 + v * v).sqrt() / r2;
    let fj = 4.0 / 3.0 * (1.0 + 2.0 * y.abs()) * (1.0 + u * u).sqrt() / r2;
    R_MEAN * fi.max(fj) * (-(level as f64)).exp2()
}

/// Morph factor of a vertex of a cluster with vertex level `v` at face coordinates
/// (x, y) and distance `d` (m) from the selection camera; `k` = px per radian / target px.
pub fn morph_factor(d: f64, x: f64, y: f64, v: u32, k: f64) -> f64 {
    let d1 = cell_len(x, y, v - 1) * k;
    ((d / d1 - S0) / (S1 - S0)).clamp(0.0, 1.0)
}

/// IEEE half-precision bits to f64 (the vertex pool stores h_parent - h as f16).
pub fn f16_to_f64(b: u16) -> f64 {
    let sign = if b & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((b >> 10) & 0x1f) as i32;
    let m = (b & 0x3ff) as f64;
    sign * match e {
        0 => m * (-24f64).exp2(),
        31 => if m == 0.0 { f64::INFINITY } else { f64::NAN },
        _ => (1.0 + m / 1024.0) * ((e - 15) as f64).exp2(),
    }
}

/// The selection's cell size of node (face, level, i, j) at ellipsoidal height `h`:
/// the longer of its two edges through the first corner, over 8 (`select::eval_node`).
pub fn selection_cell(face: u8, level: u8, i: u32, j: u32, h: f64) -> f64 {
    let size = 1u64 << (32 - level);
    let (i0, j0) = ((i as u64) << (32 - level), (j as u64) << (32 - level));
    let p = |a: u64, b: u64| WGS84.point_from_normal(finest_to_normal(face, a, b), h);
    let p0 = p(i0, j0);
    (p(i0 + size, j0) - p0).length().max((p(i0, j0 + size) - p0).length()) / 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// rho = selection cell of a node / closed-form cell at points on its boundary
    /// (same level), over random nodes of every level. The morph is crack-free against
    /// a coarser neighbour if S1 <= min rho, and shows no pop at a split (and no gap
    /// against a finer neighbour) if S0 >= (1 + eps) max rho / 2, with eps the node's
    /// extent over its distance at the split (about 3%).
    #[test]
    fn morph_margins() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        let (mut lo_all, mut hi_all) = (f64::MAX, 0.0f64);
        for level in 3u8..=24 {
            let (mut lo, mut hi) = (f64::MAX, 0.0f64);
            for _ in 0..400 {
                let face = rnd(6) as u8;
                let n = 1u64 << level;
                let (i, j) = (rnd(n) as u32, rnd(n) as u32);
                let cs = selection_cell(face, level, i, j, 0.0);
                let v = level as u32 + 3;
                let size = 1u64 << (32 - level);
                let (i0, j0) = ((i as u64) << (32 - level), (j as u64) << (32 - level));
                for t in 0..=16u64 {
                    let o = t * size / 16;
                    for (a, b) in [(i0 + o, j0), (i0 + o, j0 + size), (i0, j0 + o), (i0 + size, j0 + o)] {
                        let rho = cs / cell_len(face_x(a), face_x(b), v);
                        lo = lo.min(rho);
                        hi = hi.max(rho);
                    }
                }
            }
            eprintln!("node level {level}: rho {lo:.4} .. {hi:.4}");
            lo_all = lo_all.min(lo);
            hi_all = hi_all.max(hi);
        }
        eprintln!("all levels: rho {lo_all:.4} .. {hi_all:.4}; S1 {S1}, S0 {S0}");
        assert!(S1 <= lo_all, "S1 {S1} above min rho {lo_all}");
        assert!(S0 >= 1.03 * hi_all / 2.0, "S0 {S0} below 1.03 max rho / 2 = {}", 1.03 * hi_all / 2.0);
    }

    #[test]
    fn cell_len_matches_lattice() {
        // the closed form against chords of one cell at a few places and levels
        for (face, x, y) in [(4u8, 0.1, -0.3), (2, -0.45, 0.45), (0, 0.0, 0.0)] {
            for level in [8u32, 16, 24] {
                let s = |c: f64| ((c + 0.5) * 4_294_967_296.0) as u64;
                let (i, j) = (s(x), s(y));
                let step = 1u64 << (32 - level);
                let p = |a: u64, b: u64| WGS84.point_from_normal(finest_to_normal(face, a, b), 0.0);
                let ci = (p(i + step / 2, j) - p(i - step / 2, j)).length();
                let cj = (p(i, j + step / 2) - p(i, j - step / 2)).length();
                let c = cell_len(face_x(i), face_x(j), level);
                let r = c / ci.max(cj);
                assert!((r - 1.0).abs() < 0.008, "face {face} ({x}, {y}) level {level}: closed form / chord {r}");
            }
        }
    }
}
