//! Bounded CHM replay. The surface shares depth and lighting with individual trees.
use super::{DVec3, ExtTree, Range, Vertex};
use std::io::{Cursor, Read};
use std::path::Path;

pub(super) struct Patch {
    pub center: DVec3,
    pub radius: f64,
    pub range: Range,
}

fn read<const N: usize>(src: &mut impl Read) -> [u8; N] {
    let mut b = [0; N];
    src.read_exact(&mut b).expect("truncated canopy tile");
    b
}

/// Little-endian records from tools/canopy.py. The zero patch separates the
/// exterior mesh from the measured maxima used for nearby stems.
pub(super) fn load(dir: &Path, verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, variants: u32) -> (Vec<Patch>, Vec<ExtTree>) {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "roof")).collect();
    files.sort();
    assert!(!files.is_empty(), "no canopy tiles");
    let mut patches = Vec::new();
    let mut stems = Vec::new();
    for file in files {
        let mut src = Cursor::new(std::fs::read(file).unwrap());
        loop {
            let center = DVec3::from_array(std::array::from_fn(|_| f64::from_le_bytes(read(&mut src))));
            let radius = f32::from_le_bytes(read(&mut src)) as f64;
            let n = u32::from_le_bytes(read(&mut src));
            let count = u32::from_le_bytes(read(&mut src));
            if n == 0 {
                break;
            }
            let range = Range { first: indices.len() as u32, count, base_vertex: verts.len() as i32 };
            for _ in 0..n {
                let mut value = || f32::from_le_bytes(read(&mut src));
                verts.push(Vertex {
                    pos: std::array::from_fn(|_| value()),
                    nrm: std::array::from_fn(|_| value()),
                    uv: [value(), value()],
                    meta: 0,
                });
            }
            for v in &mut verts[range.base_vertex as usize..] {
                v.meta = u32::from_le_bytes(read(&mut src));
            }
            indices.extend((0..count).map(|_| u32::from_le_bytes(read(&mut src))));
            patches.push(Patch { center, radius, range });
        }
        while src.position() < src.get_ref().len() as u64 {
            let base = DVec3::from_array(std::array::from_fn(|_| f64::from_le_bytes(read(&mut src))));
            let height_m = f32::from_le_bytes(read(&mut src));
            let seed = u32::from_le_bytes(read(&mut src));
            let h = stw_procgen_core::noise::pcg3d([seed, 7, 19]);
            stems.push(ExtTree {
                base, height_m, seed,
                archetype: h[0] % variants,
                yaw: stw_procgen_core::rand01(h[1]) * std::f32::consts::TAU,
                fade_u: stw_procgen_core::rand01(h[2]),
                form: [0; 2],
            });
        }
    }
    eprintln!("canopy: {} patches, {} maxima", patches.len(), stems.len());
    for (i, patch) in patches.iter().enumerate() {
        let end = patches.get(i + 1).map_or(verts.len(), |p| p.range.base_vertex as usize);
        match_pigment(patch, &mut verts[patch.range.base_vertex as usize..end], &stems);
    }
    recruit(&mut stems, variants);
    (patches, stems)
}

// Match each canopy sample to a measured stem in plan view. Carry the
// low 24 seed bits exactly in UV.y, otherwise unused by the canopy pass.
fn match_pigment(patch: &Patch, verts: &mut [Vertex], stems: &[ExtTree]) {
    let up = patch.center.normalize();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let xy = |p: DVec3| glam::Vec2::new(p.dot(east) as f32, p.dot(north) as f32);
    let nearby: Vec<_> = stems.iter()
        .filter(|s| s.base.distance_squared(patch.center) < (patch.radius + 50.0).powi(2))
        .map(|s| (xy(s.base - patch.center), s.seed))
        .collect();
    for v in verts {
        let pos = xy(glam::Vec3::from_array(v.pos).as_dvec3());
        let mut best = f32::INFINITY;
        for &(base, seed) in &nearby {
            let d = base.distance_squared(pos);
            if d < best {
                best = d;
                v.uv[1] = (seed & 0xffffff) as f32;
            }
        }
    }
}

// Top-return maxima omit regeneration under a taller neighbour. Infer
// irregular cohorts along chords between measured adults in the same
// 16 m cell. Skip isolated crowns and keep recruitment off open ground.
fn recruit(stems: &mut Vec<ExtTree>, variants: u32) {
    use stw_procgen_core::{noise::pcg3d, rand01};
    let mut adults = std::collections::BTreeMap::new();
    for i in 0..stems.len() {
        let tree = stems[i];
        if tree.height_m < 10.0 {
            continue;
        }
        let cell = (tree.base / 16.0).floor().as_ivec3().to_array();
        let Some(prev) = adults.insert(cell, tree) else { continue };
        let pair = pcg3d([tree.seed, prev.seed, 9173]);
        let count = pair[0] % 5;
        let side = tree.base.cross(prev.base).normalize_or_zero();
        for j in 0..count {
            let [seed, size, offset] = pcg3d([pair[1], pair[2], j]);
            let h = pcg3d([seed, 7, 19]);
            let t = 0.5 + 0.4 * (rand01(offset) as f64 - 0.5);
            let across = 1.4 * (j as f64 - (count - 1) as f64 * 0.5);
            stems.push(ExtTree {
                base: tree.base.lerp(prev.base, t) + side * across,
                height_m: 1.5 + 5.8 * rand01(size).powi(2),
                seed,
                archetype: h[0] % variants,
                yaw: rand01(h[1]) * std::f32::consts::TAU,
                fade_u: rand01(h[2]),
                form: [0; 2],
            });
        }
    }
}

/// Approximate the effective radius of canopy per local maximum on
/// Wasatch tiles 434_4500, 434_4501 and 435_4500. Includes unresolved stems.
pub(super) fn width(height: f32, radius: f32, seed: u32) -> f32 {
    let aspect = 0.69 + 0.45 * stw_procgen_core::rand01(seed.rotate_left(9));
    (aspect * height.sqrt().min(0.31 * height) / radius).clamp(1.0, 3.1)
}

/// Split each close spray into a pair of smaller shoots from the same
/// attachment point. Retain total card area and keep both bases attached.
pub(super) fn fork_sprays(mesh: &mut crate::grow::Mesh) {
    use glam::Vec3;
    use std::f32::consts::FRAC_1_SQRT_2;
    let source = std::mem::take(&mut mesh.vertices);
    mesh.indices.clear();
    mesh.vertices.reserve(2 * source.len());
    for card in source.chunks_exact(4) {
        let [p, q, _, r] = std::array::from_fn(|i| Vec3::from_array(card[i].pos));
        let u = q - p;
        let v = r - p;
        let n = Vec3::from_array(card[0].nrm);
        let root = p + 0.5 * u + 0.15 * v;
        for (side, seed) in [(-1.0, card[0].meta), (1.0, card[0].meta ^ 0x25afbe91)] {
            let (a, b) = (0.27 + 0.47 * stw_procgen_core::rand01(seed)).sin_cos();
            let dir = (b * v + side * a * u) * FRAC_1_SQRT_2;
            let (tilt, flat) = (1.2 * (stw_procgen_core::rand01(seed.rotate_left(11)) - 0.5)).sin_cos();
            let across = ((b * u - side * a * v) * flat + n * u.length() * tilt) * FRAC_1_SQRT_2;
            let nrm = across.cross(dir).normalize().to_array();
            let base = mesh.vertices.len() as u32;
            for vert in card {
                let pos = root + across * (vert.uv[0] - 0.5) + dir * (vert.uv[1] - 0.15);
                mesh.vertices.push(Vertex { pos: pos.to_array(), nrm, uv: vert.uv, meta: seed });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + base));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn regeneration_is_local_and_repeatable() {
        let tree = ExtTree {
            base: DVec3::new(6_400_000.0, 1.0, 1.0),
            archetype: 0, height_m: 18.0, yaw: 0.0, seed: 1, fade_u: 0.0, form: [0; 2],
        };
        let mut stems = vec![tree];
        recruit(&mut stems, 4);
        assert_eq!(stems.len(), 1);
        for k in 2..=6 {
            stems.push(ExtTree { seed: k, base: tree.base + 2.0 * k as f64 * DVec3::Y, ..tree });
        }
        let mut replay = stems.clone();
        recruit(&mut stems, 4);
        recruit(&mut replay, 4);
        assert!(stems.len() > 6);
        assert_eq!(stems.len(), replay.len());
        for (a, b) in stems.iter().zip(&replay).skip(6) {
            assert_eq!((a.base, a.seed, a.height_m), (b.base, b.seed, b.height_m));
            assert!((1.5..=7.3).contains(&a.height_m) && a.archetype < 4);
            assert!((1.0..13.0).contains(&a.base.y));
        }
    }

    #[test]
    fn fork_preserves_attachment_and_area() {
        let mut mesh = crate::grow::Mesh::default();
        for uv in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            mesh.vertices.push(Vertex { pos: [uv[0], uv[1], 0.], nrm: [0., 0., 1.], uv, meta: 17 });
        }
        fork_sprays(&mut mesh);
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.triangles(), 4);
        for card in mesh.vertices.chunks_exact(4) {
            let p = Vec3::from_array(card[0].pos);
            let u = Vec3::from_array(card[1].pos) - p;
            let v = Vec3::from_array(card[3].pos) - p;
            let n = Vec3::from_array(card[0].nrm);
            assert!((u.cross(v).dot(n) - 0.5).abs() < 1e-6);
            assert!((p + 0.5 * u + 0.15 * v).distance(Vec3::new(0.5, 0.15, 0.)) < 1e-6);
        }
    }
}
