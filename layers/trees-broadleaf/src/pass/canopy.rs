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
            });
        }
    }
    eprintln!("canopy: {} patches, {} maxima", patches.len(), stems.len());
    (patches, stems)
}

/// Approximate the effective radius of canopy per local maximum on
/// Wasatch tiles 434_4500, 434_4501 and 435_4500. Includes unresolved stems.
pub(super) fn width(height: f32, radius: f32) -> f32 {
    (0.92 * height.sqrt() / radius).clamp(1.0, 2.8)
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
