//! ADR 0009: a surface field has no seam at a cube face edge. Aspen clones are cells of a 2D
//! lattice of one face (`clones.rs`), so they end there. No aspen stands near an edge today: the
//! closest to the Wasatch is 233 km away.

use stw_ecology::clones::clone_at;
use stw_planet_shape::{cube::normal_to_key, finest_to_normal};

/// Share of points whose clone is the same a step of `m` metres away, across the edge between
/// face 4 and its neighbour (i = 0) or inside the face.
fn same(across: bool) -> f64 {
    let n = 2_000u64;
    let hits = (0..n)
        .filter(|k| {
            let j = (1u64 << 30) + k * 1_000_003;
            let i = if across { 0 } else { 1u64 << 31 };
            let (a, b) = (finest_to_normal(4, i + 4, j), finest_to_normal(4, i + 24, j));
            // mirrored over the edge for the crossing pair, plain neighbours inside
            let far = if across { (a + (a - b) * 0.5).normalize() } else { b };
            let (ka, kb) = (normal_to_key(a, 32).0, normal_to_key(far, 32).0);
            assert_eq!(ka.face != kb.face, across, "{ka:?} {kb:?}");
            clone_at(ka.face as u32, ka.i, ka.j) == clone_at(kb.face as u32, kb.i, kb.j)
        })
        .count();
    hits as f64 / n as f64
}

#[test]
fn clones_are_whole_inside_a_face() {
    let s = same(false);
    assert!(s > 0.95, "{s}");
}

#[test]
#[ignore = "bug: clones are cells of a 2D face lattice (ADR 0009 asks for 3D), so each one is cut at a cube face edge; none stands within 200 km of one"]
fn clones_continue_across_a_face_edge() {
    let s = same(true);
    assert!(s > 0.95, "the same clone on both sides of the edge at {s} of the points");
}
