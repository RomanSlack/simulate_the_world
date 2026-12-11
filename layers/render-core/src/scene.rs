//! Deterministic test scenes for render-core benches and tests.
//!
//! - [`fixed_clusters`]: bench scene `bench/scenes/render-core/fixed-clusters`, the
//!   reference for `render.vis_mismatch_frac`.
//! - [`terrain_grid`]: a heightfield seen from 100 m at 15 degrees down with cells of
//!   a fixed pixel size, the load of S1's "4 px" stress case.
//!
//! Every discrete choice comes from an integer hash of (seed, cluster index), so the
//! cluster set is a pure function of its parameters.

use glam::{Mat4, Vec3};

use crate::vis::{ClusterHeader, ClusterSet};

/// Vertical field of view used by both scenes.
pub const FOV_Y_DEG: f32 = 60.0;
/// Near plane of the reversed-Z infinite projection, metres.
pub const NEAR_M: f32 = 0.1;

fn hash(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// Uniform in [0, 1) from (seed, index, channel).
fn unit(seed: u32, i: u32, ch: u32) -> f32 {
    let h = hash(seed ^ hash(i.wrapping_mul(0x9e37_79b9) ^ hash(ch.wrapping_add(0x68e3_1da4))));
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Reversed-Z infinite projection used by the scenes.
pub fn projection(width: u32, height: u32) -> Mat4 {
    Mat4::perspective_infinite_reverse_rh(FOV_Y_DEG.to_radians(), width as f32 / height as f32, NEAR_M)
}

/// Triangle list of a 9 x 9 vertex grid: 128 triangles, 8-bit local indices packed in a u32.
fn grid_triangles() -> Vec<u32> {
    let mut t = Vec::with_capacity(128);
    for j in 0..8u32 {
        for i in 0..8u32 {
            let a = j * 9 + i;
            t.push(a | ((a + 1) << 8) | ((a + 10) << 16));
            t.push(a | ((a + 10) << 8) | ((a + 9) << 16));
        }
    }
    t
}

fn push_cluster(set: &mut ClusterSet, anchor: Vec3, verts: &[Vec3], material_id: u16, tris: &[u32]) {
    let radius = verts.iter().map(|v| v.length()).fold(0.0f32, f32::max);
    set.headers.push(ClusterHeader {
        anchor_slot: set.anchors.len() as u32,
        center: [0.0; 3],
        radius,
        lod_error_m: 0.0,
        parent_error_m: 0.0,
        vertex_offset: set.vertices.len() as u32,
        vertex_count: verts.len() as u32,
        index_offset: set.triangles.len() as u32,
        triangle_count: tris.len() as u32,
        material_id,
        layer_id: 0,
    });
    set.anchors.push(anchor.extend(0.0).to_array());
    set.vertices.extend(verts.iter().map(|v| v.extend(0.0).to_array()));
    set.triangles.extend_from_slice(tris);
}

/// `fixed-clusters`: `count` clusters of 128 triangles (9 x 9 vertex patches, slightly
/// bumpy, tilted up to 60 degrees) scattered over the view at 5 to 1,000 m, with
/// triangle edges log-uniform from 0.5 to 50 px. The camera sits at the origin looking
/// down -Z. Returns the clusters and the view-projection.
pub fn fixed_clusters(seed: u32, count: u32, width: u32, height: u32) -> (ClusterSet, Mat4) {
    let proj = projection(width, height);
    let tan_half = (FOV_Y_DEG.to_radians() * 0.5).tan();
    let aspect = width as f32 / height as f32;
    let tris = grid_triangles();
    let mut set = ClusterSet::default();
    for k in 0..count {
        let u = |ch| unit(seed, k, ch);
        let edge_px = 0.5 * 100f32.powf(u(0));
        let depth = 5.0 * 200f32.powf(u(1));
        // Screen position over [-0.1, 1.1] so some clusters straddle the borders.
        let sx = u(2) * 1.2 - 0.1;
        let sy = u(3) * 1.2 - 0.1;
        let dir = Vec3::new((sx * 2.0 - 1.0) * tan_half * aspect, (1.0 - sy * 2.0) * tan_half, -1.0);
        let center = dir * depth;
        // The clamp keeps every patch in front of the camera at low test resolutions; it
        // never binds at 1080p (50 px is 0.053 x depth there).
        let cell = (edge_px * depth * 2.0 * tan_half / height as f32).min(0.08 * depth);
        // Normal towards the camera, tilted by up to 60 degrees.
        let to_cam = -center.normalize();
        let side = to_cam.any_orthonormal_vector();
        let up = to_cam.cross(side);
        let (a, tilt) = (u(4) * std::f32::consts::TAU, u(5) * 60f32.to_radians());
        let n = (to_cam * tilt.cos() + (side * a.cos() + up * a.sin()) * tilt.sin()).normalize();
        let bu = n.any_orthonormal_vector();
        let bv = n.cross(bu);
        let mut verts = Vec::with_capacity(81);
        for j in 0..9u32 {
            for i in 0..9u32 {
                let bump = (unit(seed ^ 0x5bd1_e995, k * 81 + j * 9 + i, 6) - 0.5) * 0.6 * cell;
                verts.push(bu * ((i as f32 - 4.0) * cell) + bv * ((j as f32 - 4.0) * cell) + n * bump);
            }
        }
        push_cluster(&mut set, center, &verts, (k % 7) as u16 + 1, &tris);
    }
    (set, proj)
}

/// Ground height of [`terrain_grid`] at camera-relative (x, z), metres below the camera.
fn ground(x: f32, z: f32) -> f32 {
    -100.0 + 30.0 * (x * 0.01).sin() * (z * 0.013).cos() + 8.0 * (x * 0.05 + z * 0.031).sin()
}

/// A heightfield seen from 100 m above the ground, pitched 15 degrees down, split into
/// 8 x 8-cell clusters whose cells project to about `cell_px` pixels (quadtree on the
/// nearest distance), frustum culled, out to `max_dist_m`. S1's stress case used 4 px.
pub fn terrain_grid(width: u32, height: u32, cell_px: f32, max_dist_m: f32) -> (ClusterSet, Mat4) {
    let view = Mat4::from_rotation_x(15f32.to_radians());
    let view_proj = projection(width, height) * view;
    let rows = [view_proj.row(0), view_proj.row(1), view_proj.row(3)];
    let planes = [rows[2] + rows[0], rows[2] - rows[0], rows[2] + rows[1], rows[2] - rows[1]];
    let px_angle = 2.0 * (FOV_Y_DEG.to_radians() * 0.5).tan() / height as f32;
    let tris = grid_triangles();
    let mut set = ClusterSet::default();
    let mut stack = vec![(-32768.0f32, -32768.0f32, 65536.0f32)];
    while let Some((x0, z0, size)) = stack.pop() {
        let (ymin, ymax) = (-140.0f32, -60.0f32);
        let near = Vec3::new(
            0f32.clamp(x0, x0 + size),
            0f32.clamp(ymin, ymax),
            0f32.clamp(z0, z0 + size),
        );
        let dist = near.length();
        if dist > max_dist_m {
            continue;
        }
        let corners = (0..8).map(|c| {
            Vec3::new(
                if c & 1 == 0 { x0 } else { x0 + size },
                if c & 2 == 0 { ymin } else { ymax },
                if c & 4 == 0 { z0 } else { z0 + size },
            )
        });
        let corners: Vec<Vec3> = corners.collect();
        if planes.iter().any(|p| corners.iter().all(|c| p.dot(c.extend(1.0)) < 0.0)) {
            continue;
        }
        let cell = size / 8.0;
        if cell / (dist.max(1.0) * px_angle) > cell_px && size > 1.0 {
            let h = size / 2.0;
            stack.extend([(x0, z0, h), (x0 + h, z0, h), (x0, z0 + h, h), (x0 + h, z0 + h, h)]);
            continue;
        }
        let anchor = Vec3::new(x0 + size / 2.0, ground(x0 + size / 2.0, z0 + size / 2.0), z0 + size / 2.0);
        let mut verts = Vec::with_capacity(81);
        for j in 0..9 {
            for i in 0..9 {
                let (x, z) = (x0 + i as f32 * cell, z0 + j as f32 * cell);
                verts.push(Vec3::new(x, ground(x, z), z) - anchor);
            }
        }
        push_cluster(&mut set, anchor, &verts, 1, &tris);
    }
    (set, view_proj)
}
