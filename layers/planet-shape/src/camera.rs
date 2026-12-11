//! Camera cell and per-face camera anchors for the GPU-driven path
//! (`core-coords-0004`; core-coords Precision model point 3).
//!
//! When node selection runs on the GPU, the CPU never sees most nodes and
//! cannot compute their anchor offsets. Instead it uploads, once per view:
//!
//! - the **camera cell**: the level-`Lc` cell containing the camera's nadir
//!   (`CameraState.cell`), and the camera's offset from that cell's anchor
//!   (`CameraState.in_cell`), in that anchor's ENU basis (`cell_basis`);
//! - **one camera anchor per cube face** ([`CameraFacesGpu`]). `rel_offset`
//!   works from integer offsets (dI, dJ) on one face, so a node on face 2
//!   cannot be offset from an anchor on face 4. Face f's anchor is the finest
//!   vertex of face f nearest the camera's nadir (for the camera's own face:
//!   the camera cell's centre vertex; for the others: the gnomonic projection
//!   of the nadir onto face f's plane, clamped to the face, so it lies on or
//!   near the shared edge). All six use the camera cell's basis, so every
//!   GPU result lands in one frame, and each carries the camera's offset from
//!   it (`in_cell`, f64 on the CPU, then f32).
//!
//! On the GPU a vertex at (face, I, J) is then at
//! `rel_offset(anchor[face], I - I0, J - J0, sub, h_rel) - in_cell[face]`
//! relative to the camera, in the cell basis (`camera_rel` in
//! `shaders/planet_shape.slang`). Integer differences are exact; the error is
//! a few f32 roundings of the offset from the face anchor, so it stays a
//! fixed fraction of the vertex's distance from the camera as long as the
//! anchor is not much farther from the camera than the vertex is (the choice
//! of `Lc`, measured in `core-coords-0004`).
//!
//! A face anchor is unusable when the nadir is more than about 78 degrees
//! from the face axis (`valid = false`; such faces are beyond the horizon
//! below about 1,000 km altitude), and integer offsets must stay below 2^31
//! finest units (about 4,600 km at mid-face): the GPU culls nodes outside
//! that range.

use crate::cube::{
    CellKey, FINEST, MAX_LEVEL, face_of, face_xyz_to_uv, normal_to_key, quadratic_uv_to_st,
};
use crate::ellipsoid::{WGS84, enu_basis, normal_from_geodetic};
use crate::offset::{AnchorGpu, OffsetAnchor};
use glam::{DMat3, DVec3};
use stw_core_coords::{CameraState, Ecef, PackedCellKey};

/// Reference level of the camera cell. Chosen by measurement
/// (`core-coords-0004`, `coords-lateral-447 --lc-sweep`): see the core-coords
/// README, Precision model point 3.
pub const CAMERA_CELL_LEVEL: u8 = 30;

/// Smallest cosine between the nadir and a face axis for which that face's
/// anchor is built (about 78 degrees).
const FACE_VALID_COS: f64 = 0.2;

/// S2 face axes (unit vectors), indexed by face.
fn face_axis(face: u8) -> DVec3 {
    match face {
        0 => DVec3::X,
        1 => DVec3::Y,
        2 => DVec3::Z,
        3 => DVec3::NEG_X,
        4 => DVec3::NEG_Y,
        5 => DVec3::NEG_Z,
        _ => panic!("face {face} out of range"),
    }
}

/// One face's camera anchor and the camera's offset from it.
#[derive(Clone, Copy, Debug)]
pub struct FaceAnchor {
    pub anchor: OffsetAnchor,
    /// Camera position minus anchor origin, metres, in the camera cell basis.
    pub in_cell: DVec3,
    pub valid: bool,
}

/// The camera cell and the six face anchors for one view.
#[derive(Clone, Copy, Debug)]
pub struct CameraCell {
    /// Level-`Lc` cell containing the camera's nadir.
    pub key: CellKey,
    /// ENU basis at the cell's anchor (columns in ECEF); `CameraGpu.cell_basis`.
    pub basis: DMat3,
    pub faces: [FaceAnchor; 6],
}

/// Per-view GPU record of the six face anchors. 768 bytes; must match
/// `CameraFacesGpu` in `shaders/planet_shape.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraFacesGpu {
    pub anchor: [AnchorGpu; 6],
    /// xyz: `in_cell` of each face (metres, cell basis); w: 1 if valid, else 0.
    pub in_cell: [[f32; 4]; 6],
}

/// Finest vertex at the centre of a cell (level <= 31).
fn cell_center_vertex(k: CellKey) -> (u64, u64) {
    let (i0, j0, size) = k.footprint();
    (i0 + size / 2, j0 + size / 2)
}

/// Finest coordinate (clamped to [0, 2^32 - 1]) of face-local u.
fn u_to_finest(u: f64) -> u64 {
    let s = quadratic_uv_to_st(u.clamp(-1.0, 1.0));
    ((s * FINEST as f64).round() as u64).min(FINEST - 1)
}

impl CameraCell {
    /// Camera cell at level `lc` (<= 31) for a camera at `pos`, with the face
    /// anchors at ellipsoidal height `h_ref` (for terrain: a height near the
    /// ground under the camera, so relative heights stay small).
    pub fn new(pos: Ecef, lc: u8, h_ref: f64) -> Self {
        assert!(lc < MAX_LEVEL, "camera cell level must be <= 31");
        let (lat, lon, _) = WGS84.ecef_to_geodetic(pos);
        let n = normal_from_geodetic(lat, lon);
        let (key, _) = normal_to_key(n, lc);
        let (ci, cj) = cell_center_vertex(key);
        let own = OffsetAnchor::enu(key.face, ci, cj, h_ref);
        let basis = own.basis;
        let face0 = face_of(n);
        debug_assert_eq!(face0, key.face);
        let faces = std::array::from_fn(|f| {
            let f = f as u8;
            let (anchor, valid) = if f == key.face {
                (own, true)
            } else {
                let c = n.dot(face_axis(f));
                let (i0, j0) = if c > FACE_VALID_COS {
                    let uv = face_xyz_to_uv(f, n);
                    (u_to_finest(uv.x), u_to_finest(uv.y))
                } else {
                    (FINEST / 2, FINEST / 2)
                };
                (
                    OffsetAnchor {
                        face: f,
                        i0,
                        j0,
                        h_ref,
                        basis,
                    },
                    c > FACE_VALID_COS,
                )
            };
            FaceAnchor {
                anchor,
                in_cell: basis.transpose() * (pos - anchor.origin()),
                valid,
            }
        });
        CameraCell { key, basis, faces }
    }

    /// `procgen-core` GPU packing: (face << 8 | level, i, j).
    pub fn packed_key(&self) -> PackedCellKey {
        [
            (self.key.face as u32) << 8 | self.key.level as u32,
            self.key.i,
            self.key.j,
        ]
    }

    /// Fills `cam.cell` and `cam.in_cell` (the camera's own face).
    pub fn apply(&self, cam: &mut CameraState) {
        cam.cell = self.packed_key();
        cam.in_cell = self.faces[self.key.face as usize].in_cell;
    }

    pub fn gpu(&self) -> CameraFacesGpu {
        CameraFacesGpu {
            anchor: std::array::from_fn(|f| self.faces[f].anchor.gpu()),
            in_cell: std::array::from_fn(|f| {
                let v = self.faces[f].in_cell.as_vec3();
                [v.x, v.y, v.z, if self.faces[f].valid { 1.0 } else { 0.0 }]
            }),
        }
    }
}

/// ENU basis at the camera cell anchor of a camera at `pos` (convenience for
/// callers that only need `cell_basis`).
pub fn cell_basis(pos: Ecef, lc: u8) -> DMat3 {
    let (lat, lon, _) = WGS84.ecef_to_geodetic(pos);
    let (key, _) = normal_to_key(normal_from_geodetic(lat, lon), lc);
    let (ci, cj) = cell_center_vertex(key);
    enu_basis(crate::cube::finest_to_normal(key.face, ci, cj))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offset::rel_offset_f64_ecef;

    #[test]
    fn layout() {
        assert_eq!(std::mem::size_of::<CameraFacesGpu>(), 6 * 112 + 6 * 16);
    }

    /// The camera's offset from each valid face anchor, plus the f64 offset
    /// of a vertex from that anchor, gives the vertex's camera-relative
    /// position from any face that contains it.
    #[test]
    fn face_anchors_agree_on_edge_vertices() {
        // Camera 100 m above the face 4 / face 2 edge near The Dive.
        let lat = 42.730f64.to_radians();
        let lon = (-112.52f64).to_radians();
        let pos = WGS84.point_from_normal(normal_from_geodetic(lat, lon), 100.0);
        let cc = CameraCell::new(pos, 16, 0.0);
        assert!(cc.faces[4].valid && cc.faces[2].valid);
        // A finest vertex on the shared edge: face 4 at I = 0 is face 2 at J = 2^32.
        let n = normal_from_geodetic(lat, lon);
        let uv = face_xyz_to_uv(4, n);
        let j4 = u_to_finest(uv.y);
        let v4 = crate::cube::finest_to_normal(4, 0, j4);
        let truth = WGS84.point_from_normal(v4, 0.0) - pos;
        for f in [4u8, 2] {
            let fa = &cc.faces[f as usize];
            // Find (I, J) of the same vertex on face f.
            let uvf = face_xyz_to_uv(f, v4);
            let (i, j) = (
                (quadratic_uv_to_st(uvf.x) * FINEST as f64).round() as i64,
                (quadratic_uv_to_st(uvf.y) * FINEST as f64).round() as i64,
            );
            let off = rel_offset_f64_ecef(
                &fa.anchor,
                i - fa.anchor.i0 as i64,
                j - fa.anchor.j0 as i64,
                Default::default(),
                0.0,
            );
            let cam_rel = off - cc.basis * fa.in_cell;
            assert!(
                (cam_rel - truth).length() < 1e-6,
                "face {f}: {:?} vs {:?}",
                cam_rel,
                truth
            );
        }
    }
}
