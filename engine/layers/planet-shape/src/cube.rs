//! Cube-sphere mapping with S2 geometry conventions (`planet-shape-0003`).
//!
//! Faces, face axes and the quadratic st-to-uv projection follow S2
//! (`s2coords.h`), so S2 libraries are an exact oracle. The engine key is the
//! plain `CellKey` of `procgen-core` (Addressing point 1), finest unit = one
//! level-32 cell: a vertex at finest-unit coordinates (face, I, J) has
//! s = I / 2^32, t = J / 2^32, u = quadratic(s), v = quadratic(t), cube point
//! c = face frame (S2 `FaceUVtoXYZ`) applied to (u, v), and unit direction
//! n = c / |c|. **n is the geodetic normal** (Mapping point 2): the surface
//! point is `WGS84.surface_from_normal(n)`, heights are along n.
//!
//! Vertex exactness: a vertex on a face edge or corner gets bit-identical
//! results from every face that contains it, without any canonicalization
//! table. The quadratic is evaluated from the integer so that
//! `u(2^32 - I) == -u(I)` exactly, and `|c|^2` is formed as `1 + (u^2 + v^2)`,
//! which is order-independent across faces.

use crate::ellipsoid::WGS84;
use glam::{DVec2, DVec3};
use stw_core_coords::Ecef;

/// Finest units per face edge (level 32).
pub const FINEST: u64 = 1 << 32;
/// Deepest key level.
pub const MAX_LEVEL: u8 = 32;

/// Cube-sphere cell key. Mirrors `procgen-core` Addressing point 1 field for
/// field; replace with a re-export of `stw_procgen_core::CellKey` once that
/// crate lands. `i` runs along S2's u axis (s), `j` along v (t).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellKey {
    pub face: u8,
    pub level: u8,
    pub i: u32,
    pub j: u32,
}

impl CellKey {
    pub fn new(face: u8, level: u8, i: u32, j: u32) -> Self {
        debug_assert!(face < 6 && level <= MAX_LEVEL);
        debug_assert!(level == 32 || (i as u64) < (1u64 << level) && (j as u64) < (1u64 << level));
        CellKey { face, level, i, j }
    }

    /// Finest-unit footprint: (I0, J0, size).
    pub fn footprint(&self) -> (u64, u64, u64) {
        let shift = MAX_LEVEL - self.level;
        (
            (self.i as u64) << shift,
            (self.j as u64) << shift,
            1u64 << shift,
        )
    }
}

/// S2 quadratic projection, st in [0, 1] to uv in [-1, 1] (`STtoUV`).
pub fn quadratic_st_to_uv(s: f64) -> f64 {
    if s >= 0.5 {
        (1.0 / 3.0) * (4.0 * s * s - 1.0)
    } else {
        (1.0 / 3.0) * (1.0 - 4.0 * (1.0 - s) * (1.0 - s))
    }
}

/// Inverse of [`quadratic_st_to_uv`] (`UVtoST`).
pub fn quadratic_uv_to_st(u: f64) -> f64 {
    if u >= 0.0 {
        0.5 * (1.0 + 3.0 * u).sqrt()
    } else {
        1.0 - 0.5 * (1.0 - 3.0 * u).sqrt()
    }
}

/// uv of a finest-unit coordinate I in [0, 2^32], antisymmetric bit for bit:
/// `finest_to_uv(2^32 - I) == -finest_to_uv(I)`. Equal to
/// `quadratic_st_to_uv(I / 2^32)` (both branches are exact in their inputs).
pub fn finest_to_uv(i: u64) -> f64 {
    debug_assert!(i <= FINEST);
    let half = FINEST / 2;
    if i >= half {
        let s = i as f64 / FINEST as f64;
        (1.0 / 3.0) * (4.0 * s * s - 1.0)
    } else {
        let s = (FINEST - i) as f64 / FINEST as f64;
        (1.0 / 3.0) * (1.0 - 4.0 * s * s)
    }
}

/// S2 `FaceUVtoXYZ`: the cube point of (u, v) on `face` (not unit length).
pub fn face_uv_to_xyz(face: u8, u: f64, v: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1.0, u, v),
        1 => DVec3::new(-u, 1.0, v),
        2 => DVec3::new(-u, -v, 1.0),
        3 => DVec3::new(-1.0, -v, -u),
        4 => DVec3::new(v, -1.0, -u),
        5 => DVec3::new(v, u, -1.0),
        _ => panic!("face {face} out of range"),
    }
}

/// S2 `GetFace`: the face whose axis is the largest component of `p`
/// (ties go to the higher axis, as in S2).
pub fn face_of(p: DVec3) -> u8 {
    let a = p.abs();
    let axis = if a.x > a.y {
        if a.x > a.z { 0 } else { 2 }
    } else if a.y > a.z {
        1
    } else {
        2
    };
    if p[axis] < 0.0 {
        axis as u8 + 3
    } else {
        axis as u8
    }
}

/// (u, v) of direction `p` projected onto `face` (S2 `ValidFaceXYZtoUV`).
pub fn face_xyz_to_uv(face: u8, p: DVec3) -> DVec2 {
    match face {
        0 => DVec2::new(p.y / p.x, p.z / p.x),
        1 => DVec2::new(-p.x / p.y, p.z / p.y),
        2 => DVec2::new(-p.x / p.z, -p.y / p.z),
        3 => DVec2::new(p.z / p.x, p.y / p.x),
        4 => DVec2::new(p.z / p.y, -p.x / p.y),
        5 => DVec2::new(-p.y / p.z, -p.x / p.z),
        _ => panic!("face {face} out of range"),
    }
}

/// Unit direction (= geodetic normal) of face-local (u, v): the S2 face frame
/// applied to (inv, u inv, v inv) with inv = 1 / sqrt(1 + (u^2 + v^2)). Every
/// component is rounded once, and a vertex shared by two faces has the same
/// inv and the same components up to exact negation.
fn uv_to_normal(face: u8, u: f64, v: f64) -> DVec3 {
    let inv = 1.0 / (1.0 + (u * u + v * v)).sqrt();
    let (a, b, c) = (inv, u * inv, v * inv);
    match face {
        0 => DVec3::new(a, b, c),
        1 => DVec3::new(-b, a, c),
        2 => DVec3::new(-b, -c, a),
        3 => DVec3::new(-a, -c, -b),
        4 => DVec3::new(c, -a, -b),
        5 => DVec3::new(c, b, -a),
        _ => panic!("face {face} out of range"),
    }
}

/// Unit geodetic normal at finest-unit vertex (face, I, J), I and J in
/// [0, 2^32]. Vertex-exact across face edges and corners.
pub fn finest_to_normal(face: u8, i: u64, j: u64) -> DVec3 {
    uv_to_normal(face, finest_to_uv(i), finest_to_uv(j))
}

/// Unit geodetic normal at face-local (s, t) in [0, 1].
pub fn st_to_normal(face: u8, s: f64, t: f64) -> DVec3 {
    uv_to_normal(face, quadratic_st_to_uv(s), quadratic_st_to_uv(t))
}

/// Unit geodetic normal at the centre of a cell.
pub fn key_center_normal(k: CellKey) -> DVec3 {
    let scale = 1.0 / (1u64 << k.level) as f64;
    st_to_normal(
        k.face,
        (k.i as f64 + 0.5) * scale,
        (k.j as f64 + 0.5) * scale,
    )
}

/// ECEF of the cell centre at ellipsoidal height `h`.
pub fn key_point(k: CellKey, h: f64) -> Ecef {
    WGS84.point_from_normal(key_center_normal(k), h)
}

/// The cell containing direction `n` (any nonzero vector; read as the
/// geodetic normal) at `level`, and the position inside it, (s, t) * 2^level
/// minus (i, j), in [0, 1). Matches S2's `S2CellId(S2Point)` at levels <= 30.
pub fn normal_to_key(n: DVec3, level: u8) -> (CellKey, DVec2) {
    assert!(level <= MAX_LEVEL);
    let face = face_of(n);
    let uv = face_xyz_to_uv(face, n);
    let scale = (1u64 << level) as f64;
    let max = (1u64 << level) - 1;
    let st = DVec2::new(quadratic_uv_to_st(uv.x), quadratic_uv_to_st(uv.y)) * scale;
    let i = (st.x.floor().max(0.0) as u64).min(max);
    let j = (st.y.floor().max(0.0) as u64).min(max);
    let frac = st - DVec2::new(i as f64, j as f64);
    (CellKey::new(face, level, i as u32, j as u32), frac)
}

/// Ground metrics of a cell at height 0: edge length along s and along t
/// (chord between the midpoints of opposite edges, metres) and the angle
/// between those two directions (radians; pi/2 means no shear).
pub fn cell_metrics(k: CellKey) -> (f64, f64, f64) {
    let scale = 1.0 / (1u64 << k.level) as f64;
    let (s0, t0) = (k.i as f64 * scale, k.j as f64 * scale);
    let p = |s: f64, t: f64| WGS84.surface_from_normal(st_to_normal(k.face, s, t));
    let ds = p(s0 + scale, t0 + 0.5 * scale) - p(s0, t0 + 0.5 * scale);
    let dt = p(s0 + 0.5 * scale, t0 + scale) - p(s0 + 0.5 * scale, t0);
    (ds.length(), dt.length(), ds.angle_between(dt))
}

/// A bounding sphere in f64 ECEF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundingSphere {
    pub center: Ecef,
    pub radius: f64,
}

/// Samples per cell edge used by [`bounds`].
const BOUND_GRID: usize = 17;

/// Conservative bounding sphere of a cell between heights `h_min` and
/// `h_max`. Built from a 17 x 17 grid of surface points at both heights; the
/// radius is padded by the longest sub-quad diagonal plus the sagitta of the
/// most curved section, which bounds the distance from any point of a
/// sub-quad to its nearest sampled corner. Points at intermediate heights lie
/// on segments between sampled heights, inside the (convex) ball.
pub fn bounds(k: CellKey, h_min: f64, h_max: f64) -> BoundingSphere {
    let g = BOUND_GRID;
    let scale = 1.0 / (1u64 << k.level) as f64;
    let (s0, t0) = (k.i as f64 * scale, k.j as f64 * scale);
    let mut pts = Vec::with_capacity(2 * g * g);
    for h in [h_min, h_max] {
        for b in 0..g {
            for a in 0..g {
                let s = s0 + scale * a as f64 / (g - 1) as f64;
                let t = t0 + scale * b as f64 / (g - 1) as f64;
                pts.push(WGS84.point_from_normal(st_to_normal(k.face, s, t), h));
            }
        }
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in &pts {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let center = (lo + hi) * 0.5;
    let mut r = 0.0f64;
    let mut diag = 0.0f64;
    for layer in 0..2 {
        let base = layer * g * g;
        for b in 0..g - 1 {
            for a in 0..g - 1 {
                let q = |x: usize, y: usize| pts[base + y * g + x];
                diag = diag
                    .max((q(a + 1, b + 1) - q(a, b)).length())
                    .max((q(a, b + 1) - q(a + 1, b)).length());
            }
        }
    }
    for p in &pts {
        r = r.max((*p - center).length());
    }
    // Sagitta of a chord of length `diag` on the tightest curvature radius
    // (b^2 / a, the meridian radius at the equator), plus headroom.
    let r_min = WGS84.b * WGS84.b / WGS84.a + h_min.min(0.0);
    let sagitta = diag * diag / (8.0 * r_min.max(1.0));
    BoundingSphere {
        center,
        radius: r + diag + sagitta,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadratic_roundtrip_and_symmetry() {
        for k in 0..=1000 {
            let s = k as f64 / 1000.0;
            assert!((quadratic_uv_to_st(quadratic_st_to_uv(s)) - s).abs() < 1e-15);
        }
        for i in [
            0u64,
            1,
            12345,
            FINEST / 2 - 1,
            FINEST / 2,
            FINEST / 3,
            FINEST - 1,
            FINEST,
        ] {
            assert_eq!(finest_to_uv(FINEST - i), -finest_to_uv(i), "I = {i}");
            assert_eq!(
                finest_to_uv(i),
                quadratic_st_to_uv(i as f64 / FINEST as f64),
                "I = {i}"
            );
        }
        assert_eq!(finest_to_uv(0), -1.0);
        assert_eq!(finest_to_uv(FINEST), 1.0);
    }

    #[test]
    fn normals_are_unit_and_on_their_face() {
        for face in 0..6u8 {
            for (i, j) in [
                (0, 0),
                (FINEST / 2, FINEST / 2),
                (FINEST / 7, FINEST - 5),
                (FINEST, 3),
            ] {
                let n = finest_to_normal(face, i, j);
                assert!((n.length() - 1.0).abs() < 4e-16);
                let c = face_uv_to_xyz(face, finest_to_uv(i), finest_to_uv(j));
                assert!((n - c.normalize()).length() < 4e-16);
            }
            let n = finest_to_normal(face, FINEST / 2, FINEST / 2);
            assert_eq!(face_of(n), face);
        }
    }

    #[test]
    fn normal_to_key_inverts_centres() {
        for face in 0..6u8 {
            for level in [0u8, 1, 10, 24, 30, 32] {
                let m = ((1u64 << level) - 1) as u32;
                for (i, j) in [(0, 0), (m, m), (m / 3, (m / 2 + 1).min(m))] {
                    let k = CellKey::new(face, level, i, j);
                    let (k2, frac) = normal_to_key(key_center_normal(k), level);
                    assert_eq!(k, k2);
                    assert!(
                        (frac - DVec2::splat(0.5)).abs().max_element() < 1e-5,
                        "{frac}"
                    );
                }
            }
        }
    }

    #[test]
    fn bounds_contain_dense_samples() {
        let mut tight = Vec::new();
        for (face, level, i, j) in [
            (4u8, 0u8, 0u32, 0u32),
            (2, 1, 1, 0),
            (4, 6, 17, 59),
            (0, 20, 5, 999_999),
            (4, 32, 7, 7),
        ] {
            let k = CellKey::new(face, level, i, j);
            let (h0, h1) = (-500.0, 9000.0);
            let b = bounds(k, h0, h1);
            let scale = 1.0 / (1u64 << level) as f64;
            let mut far = 0.0f64;
            for a in 0..=64 {
                for c in 0..=64 {
                    for h in [h0, 0.5 * (h0 + h1), h1] {
                        let s = (i as f64 + a as f64 / 64.0) * scale;
                        let t = (j as f64 + c as f64 / 64.0) * scale;
                        let p = WGS84.point_from_normal(st_to_normal(face, s, t), h);
                        far = far.max((p - b.center).length());
                    }
                }
            }
            assert!(far <= b.radius, "{k:?}: {far} > {}", b.radius);
            tight.push(b.radius / far);
        }
        // The padding costs at most about 30% of radius.
        assert!(tight.iter().all(|t| *t < 1.3), "{tight:?}");
    }
}
