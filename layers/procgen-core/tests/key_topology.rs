//! procgen-core-0003: CellKey topology against the S2 oracle (Rust `s2`
//! crate, a port of S2's Go library) for levels 0 to 30, and by consistency
//! for levels 31 and 32. Metric: `procgen-core/key_topology_s2_mismatch`.

use s2::cellid::CellID;
use stw_procgen_core::key::{fold_rot, neighbor_table, FACE_UNITS, ORPHAN_CORNERS};
use stw_procgen_core::{canonicalize, CellKey, Dir};

mod common;
use common::{random_key, table_neighbor, Rng};

fn oracle(k: &CellKey) -> CellID {
    let sh = 30 - k.level as u32;
    CellID::from_face_ij(k.face, (k.i << sh) as i32, (k.j << sh) as i32).parent(k.level as u64)
}

fn s2(k: &CellKey) -> u64 {
    k.to_s2_cell_id().expect("level <= 30")
}

/// Compare one key with the oracle; returns the number of mismatches.
fn check_against_s2(k: &CellKey) -> u64 {
    let o = oracle(k);
    let mut bad = 0;
    if s2(k) != o.0 {
        bad += 1;
    }
    if k.level > 0 && s2(&k.parent()) != o.immediate_parent().0 {
        bad += 1;
    }
    if k.level < 30 {
        let mut ours: Vec<u64> = k.children().iter().map(s2).collect();
        let mut theirs: Vec<u64> = o.children().iter().map(|c| c.0).collect();
        ours.sort_unstable();
        theirs.sort_unstable();
        if ours != theirs {
            bad += 1;
        }
    }
    let on = o.edge_neighbors();
    for d in Dir::ALL {
        if s2(&k.neighbor(d).key) != on[d as usize].0 {
            bad += 1;
        }
    }
    bad + check_rot_via_oracle(k)
}

/// Rotation check that uses only oracle topology: let B = neighbour of A in
/// direction d (across a face edge, rotation r). Step from A along the edge
/// (direction e, staying on A's face) to A', and cross again to B'. Then B'
/// must be B's neighbour in direction e.rotated(r).
fn check_rot_via_oracle(a: &CellKey) -> u64 {
    let mut bad = 0;
    for d in Dir::ALL {
        let nb = a.neighbor(d);
        if nb.key.face == a.face {
            continue;
        }
        for e in [d.rotated(1), d.rotated(3)] {
            let a2 = a.neighbor(e);
            if a2.key.face != a.face {
                continue; // corner cell: the step along the edge leaves the face too
            }
            let b2 = oracle(&a2.key).edge_neighbors()[d as usize];
            let expect = oracle(&nb.key).edge_neighbors()[e.rotated(nb.rot) as usize];
            if b2 != expect {
                bad += 1;
            }
        }
    }
    bad
}

/// Consistency checks valid at every level (used alone for 31 and 32).
fn check_consistency(k: &CellKey) -> u64 {
    let mut bad = 0;
    if !k.is_valid() {
        return 1;
    }
    for q in 0..4 {
        if k.level < 32 && k.child(q).parent() != *k {
            bad += 1;
        }
    }
    for d in Dir::ALL {
        let nb = k.neighbor(d);
        if !nb.key.is_valid() || nb.key == *k {
            bad += 1;
        }
        let back = nb.key.neighbor(d.rotated(nb.rot + 2));
        if back.key != *k || !(back.rot + nb.rot).is_multiple_of(4) {
            bad += 1;
        }
        // Refinement commutes with neighbours.
        if k.level > 0 {
            let p = k.parent();
            let pn = nb.key.parent();
            if pn != p && pn != p.neighbor(d).key {
                bad += 1;
            }
        }
        // The shader's table formulation agrees with the fold.
        if table_neighbor(k, d) != (nb.key, nb.rot) {
            bad += 1;
        }
    }
    let (f, i0, j0, size) = k.footprint();
    if f != k.face
        || i0 % size != 0
        || j0 % size != 0
        || i0 + size > FACE_UNITS
        || j0 + size > FACE_UNITS
    {
        bad += 1;
    }
    if CellKey::unpack_gpu(k.pack_gpu()) != Some(*k)
        || CellKey::unpack_u128(k.pack_u128()) != Some(*k)
    {
        bad += 1;
    }
    bad
}

#[test]
fn face_table_is_right_handed_and_folds_are_rotations() {
    use stw_procgen_core::key::FACE_AXES;
    for (f, &[n, u, v]) in FACE_AXES.iter().enumerate() {
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        assert_eq!(cross, n, "face {f}");
    }
    // fold_rot(a, b) and fold_rot(b, a) are inverse.
    for a in 0..6u8 {
        for b in 0..6u8 {
            let na = FACE_AXES[a as usize][0];
            let nb = FACE_AXES[b as usize][0];
            if a != b && na.iter().zip(nb).map(|(x, y)| x * y).sum::<i64>() == 0 {
                assert!(
                    (fold_rot(a, b) + fold_rot(b, a)).is_multiple_of(4),
                    "{a}->{b}"
                );
            }
        }
    }
}

#[test]
fn exhaustive_levels_0_to_6_match_s2() {
    let mut bad = 0u64;
    let mut n = 0u64;
    for face in 0..6u8 {
        for level in 0..=6u8 {
            for i in 0..(1u32 << level) {
                for j in 0..(1u32 << level) {
                    let k = CellKey::new(face, level, i, j);
                    bad += check_against_s2(&k) + check_consistency(&k);
                    n += 1;
                }
            }
        }
    }
    assert_eq!(n, 6 * 5461);
    println!("procgen-core/key_topology_s2_mismatch (exhaustive L0-6, {n} keys) = {bad}");
    assert_eq!(bad, 0);
}

#[test]
fn random_levels_7_to_30_match_s2() {
    let count: u64 = std::env::var("STW_KEY_SAMPLES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1_000_000);
    let mut rng = Rng::new(0x5eed_0003);
    let (mut bad, mut edge_keys) = (0u64, 0u64);
    for _ in 0..count {
        let level = 7 + (rng.next() % 24) as u8;
        let k = random_key(&mut rng, level);
        let n = (1u64 << level) - 1;
        if k.i as u64 == 0 || k.j as u64 == 0 || k.i as u64 == n || k.j as u64 == n {
            edge_keys += 1;
        }
        bad += check_against_s2(&k) + check_consistency(&k);
    }
    println!(
        "procgen-core/key_topology_s2_mismatch (random L7-30, {count} keys, {edge_keys} on face edges) = {bad}"
    );
    assert_eq!(bad, 0);
}

#[test]
fn levels_31_and_32_are_consistent() {
    let mut rng = Rng::new(0x5eed_3132);
    let mut bad = 0u64;
    for n in 0..200_000u64 {
        let level = 31 + (n % 2) as u8;
        bad += check_consistency(&random_key(&mut rng, level));
    }
    // Every corner cell of every face at 31 and 32.
    for face in 0..6u8 {
        for level in [31u8, 32] {
            let m = ((1u64 << level) - 1) as u32;
            for (i, j) in [(0, 0), (m, 0), (0, m), (m, m)] {
                bad += check_consistency(&CellKey::new(face, level, i, j));
            }
        }
    }
    assert_eq!(bad, 0);
}

#[test]
fn neighbor_table_matches_shader_literal() {
    // The packed literal in shaders/procgen.slang must equal the derived table (entry
    // face * 4 + dir is byte dir of word face), and so must the selects that read it.
    let src = include_str!("../shaders/procgen.slang");
    let t = neighbor_table();
    let words: Vec<u32> = t
        .iter()
        .map(|f| {
            f.iter()
                .enumerate()
                .fold(0u32, |w, (d, &v)| w | v << (8 * d))
        })
        .collect();
    let literal = words
        .iter()
        .map(|w| format!("0x{w:08x}u"))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(
        src.contains(&format!("NEIGHBOR_WORDS = {{ {literal} }}")),
        "NEIGHBOR_WORDS in procgen.slang is stale; expected: {literal}"
    );
    for (f, w) in words.iter().enumerate() {
        let sel = if f < 5 {
            format!("face == {f}u ? 0x{w:08x}u")
        } else {
            format!(": 0x{w:08x}u)")
        };
        assert!(
            src.contains(&sel),
            "neighbor_entry word {f} in procgen.slang is stale"
        );
    }
}

fn canon_all_reps(face: u8, i: u64, j: u64) -> Vec<(u8, u32, u32)> {
    // The same 3D point expressed on every face that touches it.
    use stw_procgen_core::key::FACE_AXES;
    let m = FACE_UNITS as i64;
    let [n, u, v] = FACE_AXES[face as usize];
    let p: Vec<i64> = (0..3)
        .map(|c| m * n[c] + (2 * i as i64 - m) * u[c] + (2 * j as i64 - m) * v[c])
        .collect();
    let mut out = Vec::new();
    for g in 0..6u8 {
        let [ng, ug, vg] = FACE_AXES[g as usize];
        let d = |a: [i64; 3]| a.iter().zip(&p).map(|(x, y)| x * y).sum::<i64>();
        if d(ng) == m {
            let c = canonicalize(g, ((m + d(ug)) / 2) as u64, ((m + d(vg)) / 2) as u64);
            out.push((c.face, c.i, c.j));
        }
    }
    out
}

#[test]
fn canonicalize_is_unique_and_idempotent() {
    let m = FACE_UNITS;
    // All 8 corners: one canonical point each, all distinct.
    let mut corners = Vec::new();
    for face in 0..6u8 {
        for (i, j) in [(0, 0), (m, 0), (0, m), (m, m)] {
            let reps = canon_all_reps(face, i, j);
            assert_eq!(reps.len(), 3);
            assert!(
                reps.iter().all(|r| *r == reps[0]),
                "corner {face} {i} {j}: {reps:?}"
            );
            corners.push(reps[0]);
        }
    }
    corners.sort_unstable();
    corners.dedup();
    assert_eq!(corners.len(), 8);
    assert_eq!(
        corners.iter().filter(|c| c.0 >= 6).count(),
        ORPHAN_CORNERS.len()
    );
    // Edge points at many positions on all 12 edges, from both faces.
    let mut rng = Rng::new(0xed9e);
    for face in 0..6u8 {
        for _ in 0..2000 {
            let t = rng.next() % m;
            for (i, j) in [(0, t), (m, t), (t, 0), (t, m)] {
                let reps = canon_all_reps(face, i, j);
                assert!(
                    reps.iter().all(|r| *r == reps[0]),
                    "{face} {i} {j}: {reps:?}"
                );
                let c = canonicalize(face, i, j);
                if c.face < 6 {
                    let again = canonicalize(c.face, c.i as u64, c.j as u64);
                    assert_eq!(
                        (again.face, again.i, again.j, again.rot),
                        (c.face, c.i, c.j, 0)
                    );
                }
            }
        }
    }
    // Interior points are untouched.
    let c = canonicalize(4, 123, 456);
    assert_eq!((c.face, c.i, c.j, c.rot), (4, 123, 456, 0));
}

#[test]
fn level_counts_and_footprints() {
    let k = CellKey::face_root(3);
    assert_eq!(k.footprint(), (3, 0, 0, FACE_UNITS));
    assert_eq!(k.parent(), k);
    let leaf = CellKey::new(2, 32, u32::MAX, 7);
    assert_eq!(leaf.child(0), leaf);
    assert_eq!(leaf.footprint(), (2, u32::MAX as u64, 7, 1));
    assert_eq!(
        CellKey::face_root(0).to_s2_cell_id(),
        Some(0x1000000000000000)
    );
    assert_eq!(
        CellKey::face_root(5).to_s2_cell_id(),
        Some(0xb000000000000000)
    );
}
