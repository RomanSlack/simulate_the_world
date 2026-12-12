//! `qz_niche` (ADR 0029): the chance that a crown's root zone at a point of quartzite rock
//! hits a niche (an open crack or chute), and the frame the GPU version needs. The f64 twin
//! of `shaders/rock_niche.slang`; the cracks are the material's (`qz_crack_terms` in
//! `layers/materials/shaders/include/quartzite.slang`), so every constant here mirrors one
//! there. Version 1: cracks only (ledges follow the measured bed dip).

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use stw_procgen_core::noise::OctaveSeed;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3_ref, lattice_coord, split_metres};

use crate::{SPACING_JA, SPACING_JB, attitude};

const QZ_CRA: f64 = 8.0;
const QZ_CRB: f64 = 7.0;
const QZ_CR_W0: f64 = 0.6;
const QZ_CR_W1: f64 = 1.8;
const QZ_SLOT_WARP: usize = 0;
const QZ_SLOT_CRMASK: usize = 19;
/// Root zone (m) and the floor of the mean, as in rock_niche.slang.
pub const QZ_NICHE_ROOT: f64 = 3.5;
pub const QZ_NICHE_MEAN: f64 = 0.4;
const QZ_NICHE_HIT_A: f64 = 0.994; // measured (test niche_mean_holds)
const QZ_NICHE_HIT_B: f64 = 1.010;

/// The GPU frame (rock_niche_frame.slang's `NicheFrame`), filled once per frame.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct NicheFrame {
    pub n_ja: [f32; 4],
    pub n_jb: [f32; 4],
    pub up: [f32; 4],
    pub cam_q: [i32; 4],
    pub cam_sub: [f32; 4],
    pub warp_s: [u32; 4],
    pub warp_off: [u32; 4],
    pub mask_s: [u32; 4],
    pub mask_off: [u32; 4],
}

/// The frame for a camera at `cam` (ECEF, m, f64).
pub fn niche_frame(cam: DVec3) -> NicheFrame {
    let [anchor, up, _, n_ja, n_jb] = attitude();
    let rel = cam - anchor;
    let seeds = stw_materials::quartzite_seeds();
    let (q, sub) = split_metres([cam.x, cam.y, cam.z]);
    let ph = |n: DVec3, sp: f64| -> [f32; 4] { [n.x as f32, n.y as f32, n.z as f32, n.dot(rel).rem_euclid(64.0 * sp) as f32] };
    NicheFrame {
        n_ja: ph(n_ja, SPACING_JA),
        n_jb: ph(n_jb, SPACING_JB),
        up: [up.x as f32, up.y as f32, up.z as f32, 0.0],
        cam_q: [q[0], q[1], q[2], 0],
        cam_sub: [sub[0] as f32, sub[1] as f32, sub[2] as f32, 0.0],
        warp_s: seeds[2 * QZ_SLOT_WARP],
        warp_off: seeds[2 * QZ_SLOT_WARP + 1],
        mask_s: seeds[2 * QZ_SLOT_CRMASK],
        mask_off: seeds[2 * QZ_SLOT_CRMASK + 1],
    }
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn qz_w(s: f64, fp: f64) -> f64 {
    smooth(2.0, 4.0, s / fp.max(1e-5))
}

fn wrap(k: i32, n: i32) -> i32 {
    k.rem_euclid(n)
}

fn qz_hash(k: i32, salt: u32) -> u32 {
    let mut h = (k as u32).wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca77);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

fn qz_cracks(u: f64, sp: f64, period: i32, salt: u32, fp: f64) -> f64 {
    // the hit share (quartzite.slang's qz_cracks with hit = true)
    let k = u.floor();
    let mut cov: f64 = 0.0;
    for dk in -1..=1 {
        let h = qz_hash(wrap(k as i32 + dk, period), salt);
        let ctr = k + dk as f64 + 0.15 + 0.7 * (h & 0xffff) as f64 / 65535.0;
        let wc = QZ_CR_W0 + QZ_CR_W1 * (h >> 16) as f64 / 65535.0;
        let d = (u - ctr).abs() * sp;
        let c = (((d + 0.5 * fp).min(0.5 * wc) - (d - 0.5 * fp).max(-0.5 * wc)) / fp.min(wc)).clamp(0.0, 1.0);
        cov = cov.max(c);
    }
    cov
}

fn qz_cr_steep(nj: DVec3, n: DVec3, up: DVec3) -> f64 {
    let t = nj.cross(n);
    let l = t.length();
    let slope = n.cross(up).length();
    let c = if l > 1e-4 { t.dot(up).abs() / (l * slope.max(1e-3)) } else { 0.0 };
    smooth(0.8, 0.93, c) * smooth(0.5, 0.8, slope)
}

fn seed(slot: usize) -> OctaveSeed3 {
    let s = stw_materials::quartzite_seeds();
    let (a, b) = (s[2 * slot], s[2 * slot + 1]);
    OctaveSeed3 { s: [a[0], a[1], a[2]], off: OctaveSeed([b[0], b[1], b[2]]) }
}

fn noise(q: &LatticePoint3, sub: [f64; 3], w: u32, slot: usize) -> f64 {
    gnoise3_ref(q.p.map(lattice_coord), sub, w, &seed(slot)).v
}

/// (niche, mean, niche / mean) at `p` (ECEF, m) on a surface of normal `n` (ECEF, unit):
/// the f64 twin of rock_niche.slang's `qz_niche`.
pub fn qz_niche(p: DVec3, n: DVec3) -> [f64; 3] {
    let [anchor, up, _, n_ja, n_jb] = attitude();
    let (pi, sub) = split_metres([p.x, p.y, p.z]);
    let q = LatticePoint3 { p: pi, sub: sub.map(|s| s as f32) };
    let rel = p - anchor;
    let ja = n_ja.dot(rel).rem_euclid(64.0 * SPACING_JA);
    let jb = n_jb.dot(rel).rem_euclid(64.0 * SPACING_JB);
    let warp = noise(&q, sub, 11, QZ_SLOT_WARP);
    let blk = q.p.map(|c| c >> 15);
    let sblk = qz_hash(blk[0].wrapping_mul(73856093) ^ blk[1].wrapping_mul(19349663) ^ blk[2].wrapping_mul(83492791), 0x1f2b);
    let fp = QZ_NICHE_ROOT;
    let mc = 0.5 + 0.5 * (2.5 * noise(&q, sub, 13, QZ_SLOT_CRMASK)).clamp(-1.0, 1.0);
    let mc = 0.5 + (mc - 0.5) * qz_w(64.0, fp);
    let sa = qz_cr_steep(n_ja, n, up);
    let sb = qz_cr_steep(n_jb, n, up);
    let ca = if sa > 0.0 { qz_cracks(ja / QZ_CRA + 0.08 * warp, QZ_CRA, 16, sblk ^ 0x4c3b, fp) } else { 0.0 };
    let cb = if sb > 0.0 { qz_cracks(jb / QZ_CRB + 0.08 * warp, QZ_CRB, 32, sblk ^ 0x7a91, fp) } else { 0.0 };
    let cov = (sa * mc * ca).max(sb * (1.0 - mc) * cb);
    let m = niche_mean(n);
    let e = expected_cover(n);
    let b = (m - e) / (1.0 - e);
    let niche = b + (1.0 - b) * cov;
    [niche, m, niche / m]
}

fn expected_cover(n: DVec3) -> f64 {
    let [_, up, _, n_ja, n_jb] = attitude();
    let ea = qz_cr_steep(n_ja, n, up) * 0.5 * QZ_NICHE_HIT_A * QZ_NICHE_ROOT / QZ_CRA;
    let eb = qz_cr_steep(n_jb, n, up) * 0.5 * QZ_NICHE_HIT_B * QZ_NICHE_ROOT / QZ_CRB;
    // the masks of A and B are complements, so the two sets rarely hold a zone together
    (ea + eb).min(1.0)
}

/// The mean of `qz_niche`'s niche over positions on a surface of normal `n` (at least
/// [`QZ_NICHE_MEAN`]).
pub fn niche_mean(n: DVec3) -> f64 {
    expected_cover(n).max(QZ_NICHE_MEAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faces near the anchor whose joint-set trace runs down the fall line (normal tilted 60 deg
    /// from the vertical toward a horizontal direction in the set's plane): set A, set B.
    fn faces() -> [(DVec3, DVec3); 2] {
        let [anchor, up, _, n_ja, n_jb] = attitude();
        let f = |nj: DVec3| {
            let along = up.cross(nj).normalize();
            (anchor, (up * 60f64.to_radians().cos() + along * 60f64.to_radians().sin()).normalize())
        };
        [f(n_ja), f(n_jb)]
    }

    #[test]
    fn niche_mean_holds() {
        for (o, n) in faces() {
            let t1 = n.cross(attitude()[1]).normalize();
            let t2 = n.cross(t1);
            let mut h = 0x9e37_79b9u32;
            let mut r = || {
                h ^= h << 13;
                h ^= h >> 17;
                h ^= h << 5;
                h as f64 / u32::MAX as f64
            };
            let (mut sum, mut max) = (0.0, 0.0f64);
            let k = 200_000;
            for _ in 0..k {
                // points over a 2 km x 2 km patch of the face
                let p = o + t1 * (r() - 0.5) * 2000.0 + t2 * (r() - 0.5) * 2000.0;
                let ratio = qz_niche(p, n)[2];
                sum += ratio;
                max = max.max(ratio);
            }
            let mean_ratio = sum / k as f64;
            eprintln!("mean ratio {mean_ratio:.4}, max {max:.3}, expected cover {:.4}", expected_cover(n));
            assert!((mean_ratio - 1.0).abs() < 0.01, "mean of niche / mean {mean_ratio}");
            assert!(max <= 1.0 / QZ_NICHE_MEAN + 1e-9);
            assert!(max > 2.0, "the niche must cluster ({max})");
        }
    }

    #[test]
    fn frame_phases_reduce() {
        let f = niche_frame(attitude()[0] + DVec3::new(1000.0, -500.0, 250.0));
        assert!(f.n_ja[3] >= 0.0 && f.n_ja[3] < 128.0 && f.n_jb[3] >= 0.0 && f.n_jb[3] < 224.0);
    }
}
