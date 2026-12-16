//! Cancellation-free relative vertex offsets on the curved ellipsoid
//! (`planet-shape-0004`, Mapping point 3).
//!
//! A vertex at finest-unit coordinates (face, I0 + dI, J0 + dJ) plus a sub-unit
//! offset, at ellipsoidal height h_ref + h_rel, is placed relative to an anchor
//! at (face, I0, J0), height h_ref:
//!
//! `offset = P(n) + h n - (P(n0) + h_ref n0)`
//!
//! computed only from small quantities, so no absolute ECEF position (f32
//! spacing 0.5 m at Earth radius) is ever formed. The same algorithm runs
//! here in f32 (CPU emulation of the shader), in f64 (truth), and on the GPU
//! (`shaders/planet_shape.slang`, `rel_offset`).
//!
//! Steps, in face-local cube axes (1, u, v):
//! 1. S2's quadratic is `u = (4/3) x (1 + |x|)` with `x = s - 1/2`, so for
//!    `x = x0 + dx` on the same side of the face midline
//!    `du = (4/3) dx (1 + |x| + |x0|)`, and across it
//!    `du = (4/3) (dx + x|x| - x0|x0|)` (no cancellation in either).
//! 2. `dc = (0, du, dv)`, `delta = |c|^2 - |c0|^2 = du (2 u0 + du) + dv (2 v0 + dv)`,
//!    `1/|c| - 1/|c0| = -delta / (|c| |c0| (|c| + |c0|))`,
//!    `dn = dc / |c| + c0 (1/|c| - 1/|c0|)`.
//! 3. Ellipsoid factor `g(z) = (1 - e^2 z^2)^(-1/2)`, z the ECEF z component
//!    of the normal: `w - w0 = -e^2 dz (2 z0 + dz)`,
//!    `g - g0 = -((w - w0) / (sqrt w + sqrt w0)) / (sqrt w sqrt w0)`.
//! 4. `P(n) - P(n0) = a D (dn g + n0 (g - g0))`, `D = I - e^2 z z^T`.
//! 5. `offset = dP + (h_ref + h_rel) dn + h_rel n0`, rotated into the anchor
//!    basis by `M = basis^T F` (F: face frame, a signed permutation).
//!
//! No series expansion is needed; every step is exact algebra, so the error is
//! a few f32 roundings relative to the offset itself.

use crate::cube::{FINEST, face_uv_to_xyz, finest_to_normal, finest_to_uv};
use crate::ellipsoid::WGS84;
use glam::{DMat3, DVec2, DVec3, Mat3, Vec2, Vec3};
use stw_core_coords::Ecef;

/// Per-anchor GPU record for `rel_offset`. 112 bytes; must match `AnchorGpu`
/// in `shaders/planet_shape.slang`. All values are computed in f64 on the CPU
/// and rounded once.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AnchorGpu {
    /// Columns of `M = basis^T F`: face-local cube axes (1, u, v) to anchor
    /// basis axes (xyz used).
    pub m: [[f32; 4]; 3],
    /// (x0, y0, u0, v0): x0 = s0 - 1/2, y0 = t0 - 1/2, u0 = quadratic(s0).
    pub xy0: [f32; 4],
    /// (zrow.xyz, z0): the ECEF z axis in face-local cube axes, and the ECEF
    /// z component of the anchor normal n0.
    pub zrow: [f32; 4],
    /// (|c0|, h_ref, sqrt(1 - e^2 z0^2), 0).
    pub misc: [f32; 4],
    /// (I0, J0, face, 0).
    pub ij: [u32; 4],
}

/// An anchor on the cube-sphere: a finest-unit vertex, a reference height and
/// a basis (columns in ECEF). Holds the f64 values the GPU record is built from.
#[derive(Clone, Copy, Debug)]
pub struct OffsetAnchor {
    pub face: u8,
    pub i0: u64,
    pub j0: u64,
    pub h_ref: f64,
    pub basis: DMat3,
}

/// Face frame F as a matrix: ECEF cube point = F (1, u, v).
pub fn face_frame(face: u8) -> DMat3 {
    let c0 = face_uv_to_xyz(face, 0.0, 0.0);
    DMat3::from_cols(
        c0,
        face_uv_to_xyz(face, 1.0, 0.0) - c0,
        face_uv_to_xyz(face, 0.0, 1.0) - c0,
    )
}

/// x = s - 1/2 of a finest-unit coordinate, exact in f64.
fn finest_to_x(i: u64) -> f64 {
    (i as f64 - (FINEST / 2) as f64) / FINEST as f64
}

impl OffsetAnchor {
    /// Anchor at finest vertex (face, i0, j0), height `h_ref`, with the
    /// east-north-up basis at its normal.
    pub fn enu(face: u8, i0: u64, j0: u64, h_ref: f64) -> Self {
        let n0 = finest_to_normal(face, i0, j0);
        OffsetAnchor {
            face,
            i0,
            j0,
            h_ref,
            basis: crate::enu_basis(n0),
        }
    }

    pub fn normal(&self) -> DVec3 {
        finest_to_normal(self.face, self.i0, self.j0)
    }

    /// f64 ECEF origin: `P(n0) + h_ref n0`.
    pub fn origin(&self) -> Ecef {
        WGS84.point_from_normal(self.normal(), self.h_ref)
    }

    /// The GPU record. `i0` and `j0` must be below 2^32.
    pub fn gpu(&self) -> AnchorGpu {
        assert!(self.i0 < FINEST && self.j0 < FINEST);
        let f = face_frame(self.face);
        let m = (self.basis.transpose() * f).as_mat3();
        let (u0, v0) = (finest_to_uv(self.i0), finest_to_uv(self.j0));
        let zrow = f.row(2);
        let z0 = self.normal().z;
        let r0 = (1.0 + (u0 * u0 + v0 * v0)).sqrt();
        let sw0 = (1.0 - WGS84.e2 * z0 * z0).sqrt();
        let col = |v: Vec3| [v.x, v.y, v.z, 0.0];
        AnchorGpu {
            m: [col(m.x_axis), col(m.y_axis), col(m.z_axis)],
            xy0: [
                finest_to_x(self.i0) as f32,
                finest_to_x(self.j0) as f32,
                u0 as f32,
                v0 as f32,
            ],
            zrow: [zrow.x as f32, zrow.y as f32, zrow.z as f32, z0 as f32],
            misc: [r0 as f32, self.h_ref as f32, sw0 as f32, 0.0],
            ij: [self.i0 as u32, self.j0 as u32, self.face as u32, 0],
        }
    }
}

/// The offset algorithm in one float type (f32 for the shader emulation, f64
/// for truth). Inputs are anchor constants; output is in face-local cube axes.
macro_rules! offset_local {
    ($name:ident, $t:ty, $v:ty) => {
        /// Offset in face-local cube axes (see module docs). `dx`, `dy` are
        /// the st offsets (finest units / 2^32).
        #[allow(clippy::too_many_arguments)]
        pub fn $name(
            x0: $t,
            y0: $t,
            u0: $t,
            v0: $t,
            zrow: $v,
            z0: $t,
            r0: $t,
            sw0: $t,
            h_ref: $t,
            dx: $t,
            dy: $t,
            h_rel: $t,
        ) -> $v {
            const K43: $t = 4.0 / 3.0;
            let a = WGS84.a as $t;
            let e2 = WGS84.e2 as $t;
            let du_axis = |x0: $t, dx: $t| -> $t {
                let x = x0 + dx;
                if (x >= 0.0) == (x0 >= 0.0) {
                    K43 * dx * (1.0 + x.abs() + x0.abs())
                } else {
                    K43 * (dx + x * x.abs() - x0 * x0.abs())
                }
            };
            let du = du_axis(x0, dx);
            let dv = du_axis(y0, dy);
            let c0 = <$v>::new(1.0, u0, v0);
            let dc = <$v>::new(0.0, du, dv);
            let delta = du * (2.0 * u0 + du) + dv * (2.0 * v0 + dv);
            let r = (r0 * r0 + delta).sqrt();
            let k = -delta / (r * r0 * (r + r0));
            let dn = dc / r + c0 * k;
            let n0 = c0 / r0;
            let dz = zrow.dot(dn);
            let dw = -e2 * dz * (2.0 * z0 + dz);
            let sw = (sw0 * sw0 + dw).sqrt();
            let dg = -(dw / (sw + sw0)) / (sw * sw0);
            let g = 1.0 / sw;
            let dir = dn * g + n0 * dg;
            let dp = (dir - zrow * (e2 * zrow.dot(dir))) * a;
            dp + dn * (h_ref + h_rel) + n0 * h_rel
        }
    };
}

offset_local!(offset_local_f32, f32, Vec3);
offset_local!(offset_local_f64, f64, DVec3);

/// Splits a finest-unit offset into (integer, sub) so the integer fits in
/// i32: an offset of exactly +2^31 (the far edge of a level-0 node from its
/// centre) becomes (2^31 - 1, sub + 1).
pub fn split_offset(d: i64, sub: f64) -> (i32, f32) {
    if d == 1 << 31 {
        (i32::MAX, (sub + 1.0) as f32)
    } else {
        (i32::try_from(d).expect("offset beyond i32"), sub as f32)
    }
}

/// CPU f32 emulation of the shader's `rel_offset` (same operation order, no
/// fused multiply-add). Metres, anchor basis.
pub fn rel_offset_emulated(a: &AnchorGpu, di: i32, dj: i32, sub: Vec2, h_rel: f32) -> Vec3 {
    const INV_FINEST: f32 = 1.0 / 4_294_967_296.0;
    let dx = (di as f32 + sub.x) * INV_FINEST;
    let dy = (dj as f32 + sub.y) * INV_FINEST;
    let l = offset_local_f32(
        a.xy0[0],
        a.xy0[1],
        a.xy0[2],
        a.xy0[3],
        Vec3::new(a.zrow[0], a.zrow[1], a.zrow[2]),
        a.zrow[3],
        a.misc[0],
        a.misc[2],
        a.misc[1],
        dx,
        dy,
        h_rel,
    );
    let m = Mat3::from_cols(
        Vec3::from_slice(&a.m[0][..3]),
        Vec3::from_slice(&a.m[1][..3]),
        Vec3::from_slice(&a.m[2][..3]),
    );
    m * l
}

/// f64 truth by the same cancellation-free algebra, in ECEF axes. `di`, `dj`
/// are any integers (the vertex may lie anywhere on the face's plane), `sub`
/// a sub-unit offset in finest units. Verified against the absolute f64
/// difference and a 60-digit mpmath reference (tests/rel_offset.rs).
pub fn rel_offset_f64_ecef(a: &OffsetAnchor, di: i64, dj: i64, sub: DVec2, h_rel: f64) -> DVec3 {
    let f = face_frame(a.face);
    let (u0, v0) = (finest_to_uv(a.i0), finest_to_uv(a.j0));
    let z0 = a.normal().z;
    let l = offset_local_f64(
        finest_to_x(a.i0),
        finest_to_x(a.j0),
        u0,
        v0,
        f.row(2),
        z0,
        (1.0 + (u0 * u0 + v0 * v0)).sqrt(),
        (1.0 - WGS84.e2 * z0 * z0).sqrt(),
        a.h_ref,
        (di as f64 + sub.x) / FINEST as f64,
        (dj as f64 + sub.y) / FINEST as f64,
        h_rel,
    );
    f * l
}

/// f64 truth in the anchor basis.
pub fn rel_offset_f64(a: &OffsetAnchor, di: i64, dj: i64, sub: DVec2, h_rel: f64) -> DVec3 {
    a.basis.transpose() * rel_offset_f64_ecef(a, di, dj, sub, h_rel)
}

/// The naive formula (negative control): absolute ECEF positions of vertex
/// and anchor formed in f32 from f32 normals, then subtracted. Metres, anchor
/// basis (rotation done in f64 so only the f32 positions are blamed).
pub fn rel_offset_naive_f32(a: &OffsetAnchor, di: i64, dj: i64, sub: DVec2, h_rel: f64) -> DVec3 {
    let f = face_frame(a.face).as_mat3();
    let pos = |x: f32, y: f32, h: f32| -> Vec3 {
        let q = |x: f32| (4.0 / 3.0) * x * (1.0 + x.abs());
        let c = f * Vec3::new(1.0, q(x), q(y));
        let n = c / c.length();
        let e2 = WGS84.e2 as f32;
        let k = WGS84.a as f32 / (1.0 - e2 * n.z * n.z).sqrt();
        Vec3::new(k * n.x, k * n.y, k * (1.0 - e2) * n.z) + n * h
    };
    let (x0, y0) = (finest_to_x(a.i0) as f32, finest_to_x(a.j0) as f32);
    let dx = ((di as f64 + sub.x) / FINEST as f64) as f32;
    let dy = ((dj as f64 + sub.y) / FINEST as f64) as f32;
    let h0 = a.h_ref as f32;
    let p = pos(x0 + dx, y0 + dy, (a.h_ref + h_rel) as f32);
    let p0 = pos(x0, y0, h0);
    a.basis.transpose() * (p - p0).as_dvec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!(std::mem::size_of::<AnchorGpu>(), 112);
    }

    #[test]
    fn face_frame_matches_s2() {
        for face in 0..6u8 {
            let f = face_frame(face);
            for (u, v) in [(0.3, -0.7), (-1.0, 1.0), (0.0, 0.25)] {
                let d = f * DVec3::new(1.0, u, v) - face_uv_to_xyz(face, u, v);
                assert!(d.length() == 0.0);
            }
        }
    }

    #[test]
    fn quadratic_in_x() {
        // u = (4/3) x (1 + |x|) equals S2's quadratic.
        for i in [0u64, 1, 1 << 20, FINEST / 3, FINEST / 2, FINEST - 7] {
            let x = finest_to_x(i);
            let u = 4.0 / 3.0 * x * (1.0 + x.abs());
            assert!((u - finest_to_uv(i)).abs() < 3e-16, "{i}");
        }
    }

    #[test]
    fn emulation_close_to_truth() {
        let a = OffsetAnchor::enu(4, 133_000_000, 1_150_000_000, 1_300.0);
        let g = a.gpu();
        for (di, dj, h) in [
            (0i64, 0i64, 0.0),
            (1, 0, 0.0),
            (-4096, 77, 3.5),
            (1 << 24, -(1 << 23), -900.0),
        ] {
            let t = rel_offset_f64(&a, di, dj, DVec2::new(0.25, 0.5), h);
            let (i, si) = split_offset(di, 0.25);
            let (j, sj) = split_offset(dj, 0.5);
            let e = rel_offset_emulated(&g, i, j, Vec2::new(si, sj), h as f32).as_dvec3();
            let err = (e - t).length();
            assert!(
                err <= 1e-6 * t.length() + 1e-9,
                "{di} {dj}: {err} of {}",
                t.length()
            );
        }
    }
}
