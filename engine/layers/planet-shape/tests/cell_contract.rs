//! The promises of ADR 0002 (refinement tree) and ADR 0006 (cell keys) about the ground a key
//! names, held here because `planet-shape` turns keys into places. Each promise and its test:
//!
//! | ADR | Promise | Test |
//! |---|---|---|
//! | 0006.1 | a key (face, level, i, j), level 0 to 32, names one cell | `a_key_and_its_place_agree_at_all_levels` |
//! | 0006.1 | parent (i >> 1, j >> 1), children (2i + di, 2j + dj) | `every_level_names_the_same_ground` |
//! | 0002.4 | children together are the parent (here: its ground) | `children_cover_exactly_their_parent` |
//! | 0006.2 | finest unit 2.1 mm mean, 1.4 to 2.5 mm | `the_finest_cell_has_the_stated_size` |
//! | 0006.2 | vertices on edges and corners have one owner | `procgen-core/tests/key_topology.rs`, `cube.rs` here |
//! | 0006.3 | `to_s2_cell_id` exact to level 30 | `procgen-core/tests/key_topology.rs`, `cube.rs` here |
//! | 0006.4 | packings are lossless | `packing_is_lossless_at_all_levels` |
//! | 0006.5 | neighbours across a face edge, with rotation | `neighbours_share_their_edge_on_the_ground` |
//! | 0006.6 | an object's key does not depend on the view | `procgen-core/tests/placement.rs` |
//! | 0006.7 | no 64-bit integers in key shaders | not on a CPU: `procgen-core/tests/gpu_keys.rs` runs the shader |
//! | 0002.2 | randomness is a hash of key, layer, seed | `procgen-core/tests/seeds.rs` |
//! | 0002.3 | generators are pure, no clock | no test can show it for all layers; each layer's determinism test |
//! | 0002.4 | height, cover, albedo of children average to the parent | one test per generator, `procgen-core/tests/zero_mean.rs` for the noise |
//! | 0002.5 | the parent keeps rendering when the budget is spent | GPU pools: needs a render |

use glam::DVec3;
use stw_planet_shape::cube::{CellKey as ShapeKey, FINEST};
use stw_planet_shape::{
    WGS84, cell_metrics, ecef_to_geodetic, finest_to_normal, key_center_normal, key_point,
    normal_from_geodetic, normal_to_key,
};
use stw_procgen_core::key::{CellKey, Dir};

/// The two crates each have a `CellKey` with the same fields.
fn shape(k: CellKey) -> ShapeKey {
    ShapeKey::new(k.face, k.level, k.i, k.j)
}

fn procgen(k: ShapeKey) -> CellKey {
    CellKey::new(k.face, k.level, k.i, k.j)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Poles, date line, face edges, cube corners, far side, and 3,000 places at random.
fn places() -> Vec<DVec3> {
    let mut out = Vec::new();
    let corner = (1.0f64 / 3.0).sqrt().asin().to_degrees();
    for lat in [-90.0, -89.999_999_9, -45.0, -corner, -1e-9, 0.0, 40.7, corner, 45.0, 89.999_999_9, 90.0] {
        for lon in [-180.0, -179.999_999_9, -135.0, -111.96, -90.0, -45.0, 0.0, 1e-9, 45.0, 68.04, 135.0, 179.999_999_9, 180.0] {
            out.push(normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon)));
        }
    }
    let mut r = Rng(1);
    for _ in 0..3000 {
        let (z, a) = (2.0 * r.unit() - 1.0, std::f64::consts::TAU * r.unit());
        let s = (1.0 - z * z).sqrt();
        out.push(DVec3::new(s * a.cos(), s * a.sin(), z));
    }
    out
}

/// Keys at `level`: the cells at the face's corners and middle, and some at random.
fn keys(level: u8, r: &mut Rng) -> Vec<CellKey> {
    let max = ((1u64 << level) - 1) as u32;
    let mut out = Vec::new();
    for face in 0..6 {
        for i in [0, max / 2, max] {
            for j in [0, max / 2, max] {
                out.push(CellKey::new(face, level, i, j));
            }
        }
        for _ in 0..12 {
            let (i, j) = (r.next() as u32 & max, r.next() as u32 & max);
            out.extend([CellKey::new(face, level, i, j), CellKey::new(face, level, max, j), CellKey::new(face, level, i, 0)]);
        }
    }
    out
}

/// Key to place and back is the same key at every level, through the direction and through a
/// position in metres (f64 ECEF, geodetic and back) from below the sea to orbit.
#[test]
fn a_key_and_its_place_agree_at_all_levels() {
    for n in places() {
        for level in 0..=32 {
            let (k, frac) = normal_to_key(n, level);
            assert!(frac.min_element() >= 0.0 && frac.max_element() <= 1.0, "{k:?} {frac}");
            assert_eq!(normal_to_key(key_center_normal(k), level).0, k);
            for h in [-400.0, 4_000.0, 400_000.0] {
                let (lat, lon, _) = ecef_to_geodetic(key_point(k, h));
                assert_eq!(normal_to_key(normal_from_geodetic(lat, lon), level).0, k, "through ECEF at {h} m");
            }
        }
    }
}

/// The cell of a place at level L is the ancestor of its cell at level 32.
#[test]
fn every_level_names_the_same_ground() {
    for n in places() {
        let mut k = procgen(normal_to_key(n, 32).0);
        for level in (0..32).rev() {
            k = k.parent();
            assert_eq!(shape(k), normal_to_key(n, level).0, "level {level}");
        }
    }
}

/// Solid angle of a cell's normals. Lines of constant i or j are great circles, so the two
/// triangles are exact (Van Oosterom and Strackee 1983).
fn solid_angle(k: CellKey) -> f64 {
    let (f, i, j, s) = k.footprint();
    let [a, b, c, d] = [(i, j), (i + s, j), (i + s, j + s), (i, j + s)].map(|(i, j)| finest_to_normal(f, i, j));
    let tri = |a: DVec3, b: DVec3, c: DVec3| 2.0 * a.dot((b - a).cross(c - a)).atan2(1.0 + a.dot(b) + b.dot(c) + c.dot(a));
    tri(a, b, c) + tri(a, c, d)
}

/// The four children tile the parent: whole numbers of finest units, no overlap, no gap, the
/// same area on the planet; any finest cell in the parent is in the child its place says.
#[test]
fn children_cover_exactly_their_parent() {
    let sum: f64 = (0..6).map(|f| solid_angle(CellKey::face_root(f))).sum();
    assert!((sum / (4.0 * std::f64::consts::PI) - 1.0).abs() < 1e-14, "six faces are {sum} sr");
    let mut r = Rng(2);
    for level in 0..32 {
        for k in keys(level, &mut r) {
            let (face, i0, j0, size) = k.footprint();
            let kids = k.children();
            let half = size / 2;
            for (q, c) in kids.iter().enumerate() {
                let (di, dj) = (q as u64 & 1, q as u64 >> 1);
                assert_eq!(c.footprint(), (face, i0 + di * half, j0 + dj * half, half), "child {q} of {k:?}");
                assert_eq!(c.parent(), k);
                let (i, j, s) = shape(*c).footprint();
                assert_eq!((face, i, j, s), c.footprint(), "planet-shape and procgen-core differ");
            }
            // Four neighbouring points of a cell below level 16 are the same to 1e-10 of it.
            if level < 16 {
                let (whole, parts) = (solid_angle(k), kids.map(solid_angle).iter().sum::<f64>());
                assert!((parts / whole - 1.0).abs() < 1e-9, "{k:?}: children {parts} sr of {whole}");
            }
            let (i, j) = (i0 + r.next() % size, j0 + r.next() % size);
            let n = key_center_normal(ShapeKey::new(face, 32, i as u32, j as u32));
            let child = procgen(normal_to_key(n, level + 1).0);
            assert!(kids.contains(&child), "{child:?} is no child of {k:?}");
        }
    }
}

/// Both cells at an edge have the same two corners there, to the last bit of the position in
/// metres, also where the edge is between two faces and the axes turn.
#[test]
fn neighbours_share_their_edge_on_the_ground() {
    let edge = |k: CellKey, d: Dir| {
        let (f, i, j, s) = k.footprint();
        let ends = match d {
            Dir::S => [(i, j), (i + s, j)],
            Dir::E => [(i + s, j), (i + s, j + s)],
            Dir::N => [(i + s, j + s), (i, j + s)],
            Dir::W => [(i, j + s), (i, j)],
        };
        ends.map(|(i, j)| WGS84.point_from_normal(finest_to_normal(f, i, j), 1_300.0))
    };
    let (mut r, mut crossed) = (Rng(3), 0);
    for level in 0..=32 {
        for k in keys(level, &mut r) {
            for d in Dir::ALL {
                let n = k.neighbor(d);
                let [a, b] = edge(k, d);
                // walked the other way round from the other side
                assert_eq!([b, a], edge(n.key, d.rotated(n.rot + 2)), "{k:?} {d:?} -> {n:?}");
                crossed += usize::from(n.key.face != k.face);
            }
        }
    }
    assert!(crossed > 1000, "only {crossed} face crossings");
}

#[test]
fn packing_is_lossless_at_all_levels() {
    let mut r = Rng(4);
    for level in 0..=32 {
        for k in keys(level, &mut r) {
            assert_eq!(k.pack_gpu()[0], ((k.face as u32) << 8) | level as u32);
            assert_eq!(CellKey::unpack_gpu(k.pack_gpu()), Some(k));
            assert_eq!(CellKey::unpack_u128(k.pack_u128()), Some(k));
        }
    }
}

/// ADR 0006: a mean cell edge of 9,220 km / 2^level, so 2.1 mm at level 32, 1.4 to 2.5 mm over
/// a face, and 8.6 mm at level 30.
#[test]
fn the_finest_cell_has_the_stated_size() {
    let n = 64;
    let (mut lo, mut hi, mut area) = (f64::INFINITY, 0.0f64, 0.0);
    for face in 0..6 {
        for a in 0..n {
            for b in 0..n {
                let at = |a: u64| ((2 * a + 1) * (FINEST / (2 * n))) as u32;
                // level 16, 65,536 times larger: the size of a level-32 cell is lost in f64
                let (x, y, angle) = cell_metrics(ShapeKey::new(face, 16, at(a) >> 16, at(b) >> 16));
                let k = 1e3 / 65_536.0;
                (lo, hi) = (lo.min(x.min(y) * k), hi.max(x.max(y) * k));
                area += x * y * angle.sin() * k * k / (6 * n * n) as f64;
            }
        }
    }
    let mean = area.sqrt();
    assert!((mean - 2.147).abs() < 0.01, "mean edge {mean} mm");
    assert!((1.35..1.45).contains(&lo) && (2.4..2.6).contains(&hi), "{lo} to {hi} mm");
}
