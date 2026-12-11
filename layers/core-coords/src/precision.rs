//! Precision checker: on-screen error of a position path against f64 truth.
//!
//! Every new position path in any layer must be checked with [`check`]
//! (core-coords guarantee: 0.01 px at 1920x1080, 60 degree field of view).
//! Truth is projected entirely in f64. The path under test supplies the clip
//! coordinates it actually produced, ideally read back from the GPU with
//! [`crate::gpu::GpuClipProbe`]; [`emulate_clip`] is the CPU f32 emulation of
//! the same arithmetic, kept for comparison (it cannot reproduce FMA
//! contraction on the GPU).

use crate::{Anchor, AnchorRte, CameraGpu, CameraState, Ecef, view_proj_rte_f64};
use glam::{DVec2, DVec3, Vec3, Vec4};

/// Result of one precision check.
#[derive(Clone, Debug, PartialEq)]
pub struct PxError {
    pub path: String,
    /// Largest screen-space distance between test and truth, pixels.
    pub max_px: f64,
    /// 99th percentile, pixels.
    pub p99_px: f64,
    /// Samples compared (on screen and in front of the camera).
    pub n: usize,
    /// Samples skipped (behind the camera or off screen).
    pub skipped: usize,
    /// Index into the input slices of the worst sample, if any.
    pub worst: Option<usize>,
}

impl PxError {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path, "max_px": self.max_px, "p99_px": self.p99_px,
            "n": self.n, "skipped": self.skipped,
        })
    }
}

/// Camera-relative f64 truth of an anchor-local point given in f64:
/// `basis * local + (origin - camera)`. Never goes through an absolute ECEF
/// position, which f64 quantizes to 0.93 nm at Earth radius (0.05 px of error
/// at 10 µm camera distance).
pub fn truth_rel(anchor: &Anchor, local: DVec3, cam: &CameraState) -> DVec3 {
    anchor.basis * local + (anchor.origin - cam.pos)
}

/// Camera-relative f64 truth of an absolute ECEF point. Adequate when the
/// camera is more than about 1 mm away (quantization below 1e-3 px).
pub fn truth_rel_ecef(p: Ecef, cam: &CameraState) -> DVec3 {
    p - cam.pos
}

fn clip_to_px(cam: &CameraState, x: f64, y: f64, w: f64) -> Option<DVec2> {
    (w > 0.0).then(|| {
        DVec2::new(
            x / w * cam.viewport.x as f64 * 0.5,
            y / w * cam.viewport.y as f64 * 0.5,
        )
    })
}

/// Compares camera-relative f64 truth positions (see [`truth_rel`]) with the
/// clip coordinates a path produced for them. Samples behind the camera or more than half a screen outside the
/// viewport are skipped. The perspective divide of the test clip values is
/// done in f64 (the hardware divide adds at most about 1e-4 px).
pub fn check(
    path: &str,
    truth_cam_rel: &[DVec3],
    test_clip: &[Vec4],
    cam: &CameraState,
) -> PxError {
    assert_eq!(
        truth_cam_rel.len(),
        test_clip.len(),
        "truth and test lengths differ"
    );
    let vp = view_proj_rte_f64(cam);
    let (hw, hh) = (cam.viewport.x as f64 * 0.5, cam.viewport.y as f64 * 0.5);
    let mut errs = Vec::with_capacity(truth_cam_rel.len());
    let mut worst: Option<(usize, f64)> = None;
    let mut skipped = 0;
    for (i, (p, t)) in truth_cam_rel.iter().zip(test_clip).enumerate() {
        let c = vp * p.extend(1.0);
        let Some(r) = clip_to_px(cam, c.x, c.y, c.w) else {
            skipped += 1;
            continue;
        };
        if r.x.abs() > 2.0 * hw || r.y.abs() > 2.0 * hh {
            skipped += 1;
            continue;
        }
        let tc = t.as_dvec4();
        let e = match clip_to_px(cam, tc.x, tc.y, tc.w) {
            Some(g) => (g - r).length(),
            None => f64::INFINITY,
        };
        if worst.is_none_or(|(_, w)| e > w) {
            worst = Some((i, e));
        }
        errs.push(e);
    }
    errs.sort_by(f64::total_cmp);
    let p99 = if errs.is_empty() {
        0.0
    } else {
        errs[((errs.len() - 1) as f64 * 0.99).round() as usize]
    };
    PxError {
        path: path.to_string(),
        max_px: errs.last().copied().unwrap_or(0.0),
        p99_px: p99,
        n: errs.len(),
        skipped,
        worst: worst.map(|(i, _)| i),
    }
}

/// Largest screen distance, pixels, between two test paths `a` and `b` over
/// the samples [`check`] would compare (in front of the camera, on screen).
pub fn max_px_between(truth_cam_rel: &[DVec3], a: &[Vec4], b: &[Vec4], cam: &CameraState) -> f64 {
    let vp = view_proj_rte_f64(cam);
    let (hw, hh) = (cam.viewport.x as f64 * 0.5, cam.viewport.y as f64 * 0.5);
    let mut worst = 0.0f64;
    for ((p, ca), cb) in truth_cam_rel.iter().zip(a).zip(b) {
        let c = vp * p.extend(1.0);
        match clip_to_px(cam, c.x, c.y, c.w) {
            Some(r) if r.x.abs() <= 2.0 * hw && r.y.abs() <= 2.0 * hh => {}
            _ => continue,
        }
        let (ca, cb) = (ca.as_dvec4(), cb.as_dvec4());
        let d = match (
            clip_to_px(cam, ca.x, ca.y, ca.w),
            clip_to_px(cam, cb.x, cb.y, cb.w),
        ) {
            (Some(pa), Some(pb)) => (pa - pb).length(),
            _ => f64::INFINITY,
        };
        worst = worst.max(d);
    }
    worst
}

/// CPU f32 emulation of `core_coords.rte_clip` with the same operation order
/// and no fused multiply-add.
pub fn emulate_clip(cam: &CameraGpu, a: &AnchorRte, local: Vec3) -> Vec4 {
    let b = |k: usize| Vec3::new(a.basis[k][0], a.basis[k][1], a.basis[k][2]);
    let r = b(0) * local.x + b(1) * local.y + b(2) * local.z;
    let p = r + Vec3::new(a.rel[0], a.rel[1], a.rel[2]);
    let m = |k: usize| Vec4::from_array(cam.view_proj[k]);
    m(0) * p.x + m(1) * p.y + m(2) * p.z + m(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnchorOwner, near_plane};
    use glam::{DMat3, UVec2};

    #[test]
    fn exact_path_has_zero_error_and_naive_fails() {
        // Off-axis point near Twin Peaks, so every ECEF component is large.
        let target = DVec3::new(-1_939_123.4, -4_869_456.7, 4_131_789.1);
        let up = target.normalize();
        let d = 100.0;
        let cam = CameraState::look_to(
            target + up * d,
            -up,
            DVec3::Z,
            60f64.to_radians(),
            UVec2::new(1920, 1080),
            near_plane(d),
        );
        let anchor = Anchor {
            origin: target,
            basis: DMat3::IDENTITY,
            owner: AnchorOwner::Free,
        };
        let locals: Vec<DVec3> = (0..100)
            .map(|i| {
                DVec3::new(
                    0.0,
                    (i % 10) as f64 * 3.1 - 15.0,
                    (i / 10) as f64 * 1.7 - 8.0,
                )
            })
            .collect();
        let truth: Vec<DVec3> = locals
            .iter()
            .map(|l| truth_rel(&anchor, *l, &cam))
            .collect();
        let cg = CameraGpu::new(&cam, DMat3::IDENTITY, 0.0, 0);
        let ar = AnchorRte::new(&anchor, &cam);
        let emu: Vec<Vec4> = locals
            .iter()
            .map(|l| emulate_clip(&cg, &ar, l.as_vec3()))
            .collect();
        let e = check("emulated", &truth, &emu, &cam);
        assert_eq!(e.n, 100);
        assert!(e.max_px < 1e-3, "{e:?}");
        // Naive: absolute ECEF in f32, camera subtracted in f32.
        let vp = crate::view_proj_rte(&cam);
        let naive: Vec<Vec4> = locals
            .iter()
            .map(|l| vp * (anchor.to_world(*l).as_vec3() - cam.pos.as_vec3()).extend(1.0))
            .collect();
        let n = check("naive", &truth, &naive, &cam);
        assert!(n.max_px > 1.0, "naive f32 should fail at 100 m: {n:?}");
    }
}
