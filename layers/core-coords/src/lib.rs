//! `stw-core-coords`: where things are, and the single blessed path from f64
//! world positions to f32 GPU positions.
//!
//! Spec: `layers/core-coords/README.md` (Precision model, Outputs).
//!
//! - World state is f64 ECEF metres ([`Ecef`]), ITRF2020 at epoch 2020.0.
//! - Everything drawn has an [`Anchor`]; vertices are stored relative to it in
//!   f32, in the anchor's basis.
//! - [`rel`] is the only f64 to f32 crossing for positions: the difference is
//!   formed in f64 first, then cast.
//! - [`view_proj_rte`] is rotation plus reversed-Z infinite projection, with
//!   no translation.
//! - [`precision`] checks any position path against f64 truth in pixels;
//!   [`gpu::GpuClipProbe`] reads the GPU's own result back from a render target.
//! - [`time`]: [`SimTime`] (integer microseconds since J2000.0 TT), exact
//!   phases and the GPU's rebased `t_rel`.

pub mod depth;
pub mod gpu;
pub mod precision;
pub mod time;

pub use time::{FIXED_STEP_US, SimTime, TimeAnchor};

use glam::{DMat3, DMat4, DQuat, DVec3, Mat4, UVec2, Vec3};

/// f64 Earth-centred, Earth-fixed position in metres (ITRF2020 at epoch 2020.0).
pub type Ecef = DVec3;

/// Packed `CellKey` in `procgen-core`'s GPU packing (`w0 = face << 8 | level`,
/// `w1 = i`, `w2 = j`). `core-coords` treats it as opaque.
pub type PackedCellKey = [u32; 3];

/// Who an anchor belongs to. Object and part owners are added when
/// `stw-procgen-core` publishes `ObjectKey` and `PartKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorOwner {
    Cell(PackedCellKey),
    Free,
}

/// A local frame: f64 ECEF origin plus an orthonormal basis whose columns are
/// the local axes expressed in ECEF (for terrain: east, north, up).
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub origin: Ecef,
    pub basis: DMat3,
    pub owner: AnchorOwner,
}

impl Anchor {
    /// Exact f64 ECEF position of an anchor-local point given in f64.
    pub fn to_world(&self, local: DVec3) -> Ecef {
        self.origin + self.basis * local
    }

    /// Anchor-local coordinates of an ECEF point, in f64.
    pub fn to_local(&self, p: Ecef) -> DVec3 {
        self.basis.transpose() * (p - self.origin)
    }
}

/// Camera pose and projection parameters. `rot` maps camera axes to ECEF axes;
/// the camera looks along its -Z axis with +Y up (right-handed).
#[derive(Clone, Copy, Debug)]
pub struct CameraState {
    pub pos: Ecef,
    pub rot: DQuat,
    /// Vertical field of view, radians.
    pub fov_y: f64,
    pub viewport: UVec2,
    /// Near plane distance, metres (see [`near_plane`]).
    pub near: f64,
    /// Camera cell at reference level Lc (GPU-driven path). Filled by the
    /// caller from `planet-shape`'s `normal_to_key`; `core-coords` cannot
    /// depend on `planet-shape` (that crate depends on this one).
    pub cell: PackedCellKey,
    /// Camera offset from the camera cell's anchor, metres, in that anchor's basis.
    pub in_cell: DVec3,
}

impl CameraState {
    /// Camera at `pos` looking along `dir` with `up` as the approximate up
    /// vector. `cell` and `in_cell` are zero (CPU-driven path only).
    pub fn look_to(
        pos: Ecef,
        dir: DVec3,
        up: DVec3,
        fov_y: f64,
        viewport: UVec2,
        near: f64,
    ) -> Self {
        let back = -dir.normalize();
        let right = up.cross(back).normalize();
        let true_up = back.cross(right);
        let rot = DQuat::from_mat3(&DMat3::from_cols(right, true_up, back));
        CameraState {
            pos,
            rot,
            fov_y,
            viewport,
            near,
            cell: [0; 3],
            in_cell: DVec3::ZERO,
        }
    }

    pub fn aspect(&self) -> f64 {
        self.viewport.x as f64 / self.viewport.y as f64
    }

    /// Pixels per radian at the image centre.
    pub fn px_per_rad(&self) -> f64 {
        (self.viewport.y as f64 * 0.5) / (self.fov_y * 0.5).tan()
    }
}

/// The only f64 to f32 crossing for positions: `(anchor.origin - camera.pos)`
/// formed in f64, then cast to f32.
pub fn rel(anchor: &Anchor, cam: &CameraState) -> Vec3 {
    (anchor.origin - cam.pos).as_vec3()
}

/// Near plane for reversed-Z: 5% of the distance to the nearest surface,
/// clamped to [1e-7 m, 50 m] (Precision model point 6).
pub fn near_plane(d_nearest: f64) -> f64 {
    (0.05 * d_nearest).clamp(1e-7, 50.0)
}

/// Rotation plus reversed-Z infinite projection in f64 (no translation).
/// This is the truth used by [`precision`].
pub fn view_proj_rte_f64(cam: &CameraState) -> DMat4 {
    let view = DMat4::from_quat(cam.rot.inverse());
    let proj = DMat4::perspective_infinite_reverse_rh(cam.fov_y, cam.aspect(), cam.near);
    proj * view
}

/// Rotation plus reversed-Z infinite projection, no translation, f32. Built in
/// f64 and cast once.
pub fn view_proj_rte(cam: &CameraState) -> Mat4 {
    view_proj_rte_f64(cam).as_mat4()
}

/// Per-view GPU uniform. 160 bytes, std140; must match `CameraGpu` in
/// `shaders/core_coords.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraGpu {
    pub view_proj: [[f32; 4]; 4],
    pub cell: [u32; 3],
    pub pad0: u32,
    pub in_cell: [f32; 3],
    pub pad1: f32,
    pub cell_basis: [[f32; 4]; 3],
    pub t_rel: f32,
    pub frame: u32,
    pub near: f32,
    pub px_per_rad: f32,
}

impl CameraGpu {
    /// Builds the uniform. `cell_basis` is the camera cell anchor's basis
    /// (identity when the GPU-driven path is not in use).
    pub fn new(cam: &CameraState, cell_basis: DMat3, t_rel: f32, frame: u32) -> Self {
        let b = cell_basis.as_mat3();
        let col = |v: Vec3| [v.x, v.y, v.z, 0.0];
        CameraGpu {
            view_proj: view_proj_rte(cam).to_cols_array_2d(),
            cell: cam.cell,
            pad0: 0,
            in_cell: cam.in_cell.as_vec3().to_array(),
            pad1: 0.0,
            cell_basis: [col(b.x_axis), col(b.y_axis), col(b.z_axis)],
            t_rel,
            frame,
            near: cam.near as f32,
            px_per_rad: cam.px_per_rad() as f32,
        }
    }
}

/// Per-anchor GPU record on the CPU-driven path. 64 bytes; must match
/// `AnchorRte` in `shaders/core_coords.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AnchorRte {
    pub rel: [f32; 4],
    pub basis: [[f32; 4]; 3],
}

impl AnchorRte {
    pub fn new(anchor: &Anchor, cam: &CameraState) -> Self {
        let r = rel(anchor, cam);
        let b = anchor.basis.as_mat3();
        let col = |v: Vec3| [v.x, v.y, v.z, 0.0];
        AnchorRte {
            rel: [r.x, r.y, r.z, 0.0],
            basis: [col(b.x_axis), col(b.y_axis), col(b.z_axis)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R_EARTH: f64 = 6_378_137.0;

    fn cam_at(pos: DVec3, look: DVec3) -> CameraState {
        let dir = look - pos;
        let up = if dir.cross(DVec3::Z).length() > 1e-9 * dir.length() {
            DVec3::Z
        } else {
            DVec3::X
        };
        CameraState::look_to(
            pos,
            dir,
            up,
            60f64.to_radians(),
            UVec2::new(1920, 1080),
            near_plane(dir.length()),
        )
    }

    /// Angular error of the f32 offset seen from the camera, in pixels.
    fn rel_err_px(a: &Anchor, cam: &CameraState) -> f64 {
        let exact = a.origin - cam.pos;
        let got = rel(a, cam).as_dvec3();
        (got - exact).length() / exact.length() * cam.px_per_rad()
    }

    fn free(origin: DVec3) -> Anchor {
        Anchor {
            origin,
            basis: DMat3::IDENTITY,
            owner: AnchorOwner::Free,
        }
    }

    #[test]
    fn rel_at_earth_radius() {
        // Anchor on the surface, camera 1 m away: f32 of a 1 m vector is exact
        // to 2^-24 relative, far below 0.01 px.
        let origin = DVec3::new(R_EARTH * 0.6, -R_EARTH * 0.64, R_EARTH * 0.48);
        let cam = cam_at(origin + DVec3::new(0.3, 0.4, 0.866), origin);
        let a = free(origin);
        assert!(rel_err_px(&a, &cam) < 1e-4, "{}", rel_err_px(&a, &cam));
        // Naive absolute f32 for contrast: positions quantized to 0.5 m.
        let naive = (origin.as_vec3() - cam.pos.as_vec3()).as_dvec3();
        let naive_err = (naive - (origin - cam.pos)).length();
        assert!(
            naive_err > 0.05,
            "naive f32 should be visibly wrong at 1 m: {naive_err}"
        );
    }

    #[test]
    fn rel_at_geostationary_range() {
        // Camera 10^8 m out (beyond geostationary), anchor on the surface.
        let origin = DVec3::new(R_EARTH, 12.345, -6.789);
        let cam = cam_at(DVec3::new(1.0e8, 2.0e7, 3.0e6), origin);
        let a = free(origin);
        let e = rel_err_px(&a, &cam);
        assert!(e < 1e-3, "angular error {e} px");
    }

    #[test]
    fn rel_at_ten_micrometres() {
        // Anchor and camera both at Earth radius, 10 µm apart. The f64
        // difference is exact (Sterbenz), so only the f32 cast rounds.
        let origin = DVec3::new(R_EARTH, 0.0, 0.0);
        let cam = cam_at(origin + DVec3::new(1.0e-5, 3.0e-6, -2.0e-6), origin);
        let a = free(origin);
        let exact = a.origin - cam.pos;
        let got = rel(&a, &cam).as_dvec3();
        assert!(((got - exact).length() / exact.length()) < 1.2e-7);
        assert!(rel_err_px(&a, &cam) < 1e-3);
    }

    #[test]
    fn near_plane_policy() {
        assert_eq!(near_plane(100.0), 5.0);
        assert_eq!(near_plane(1e9), 50.0);
        assert_eq!(near_plane(1e-9), 1e-7);
    }

    #[test]
    fn camera_gpu_layout() {
        assert_eq!(std::mem::size_of::<CameraGpu>(), 160);
        assert_eq!(std::mem::offset_of!(CameraGpu, cell), 64);
        assert_eq!(std::mem::offset_of!(CameraGpu, in_cell), 80);
        assert_eq!(std::mem::offset_of!(CameraGpu, cell_basis), 96);
        assert_eq!(std::mem::offset_of!(CameraGpu, t_rel), 144);
        assert_eq!(std::mem::size_of::<AnchorRte>(), 64);
    }

    #[test]
    fn view_proj_centre_and_depth() {
        let target = DVec3::new(R_EARTH, 0.0, 0.0);
        let cam = cam_at(target + DVec3::new(1000.0, 0.0, 0.0), target);
        let vp = view_proj_rte_f64(&cam);
        let c = vp * (target - cam.pos).extend(1.0);
        // Target on the optical axis: centre of the image.
        assert!((c.x / c.w).abs() < 1e-12 && (c.y / c.w).abs() < 1e-12);
        // Reversed-Z infinite: depth = near / distance.
        assert!((c.z / c.w - cam.near / 1000.0).abs() < 1e-12);
    }
}
