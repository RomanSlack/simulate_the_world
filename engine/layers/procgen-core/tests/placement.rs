//! procgen-core-0008: refinement-stable placement.
//!
//! Scene `procgen-placement-zoom`: a fixed level-14 patch (about 560 m) of
//! face 4 with a density gradient, zoomed from a B2-like view (one level-14
//! node, 1/256 of the trees kept) to B4 (level-30 nodes, about 8.6 mm), with
//! two classes: trees placed at level 22 (2.2 m cells) and a grass-like class
//! placed at level 28 (3.4 cm cells, active from level 23). Metric
//! `procgen-core/placement_moves`: objects that change position between
//! frames, positions claimed by two keys, objects that vanish when the view
//! refines, and nodes whose objects differ from their four children's.

mod common;
use common::*;
use std::collections::{BTreeMap, BTreeSet};
use stw_procgen_core::placement::*;
use stw_procgen_core::{CellKey, Dir, LayerSeed, ObjectKey, WorldSeeds};

const SPEC: PlacementSpec = PlacementSpec {
    layer: 30,
    level: 22,
    log2_count: 2,
    stream: 0,
};

const GRASS: PlacementSpec = PlacementSpec {
    layer: 31,
    level: 28,
    log2_count: 2,
    stream: 0,
};

fn pls() -> LayerSeed {
    LayerSeed::placement(GOLDEN_WORLD, SPEC.layer, 1)
}

const PATCH: CellKey = CellKey {
    face: 4,
    level: 14,
    i: 5_000,
    j: 9_000,
};

/// Density gradient across the patch: p = 0 at its west edge to 1 at its east edge.
fn p_gradient(c: &Candidate) -> f32 {
    let (_, i0, _, size) = PATCH.footprint();
    ((c.i as u64 - i0) as f64 / size as f64) as f32
}

/// Fraction kept by a view at `level` for a class that is fully shown from
/// `full_level` on: 1/4 per level above it.
fn keep_at(level: u8, full_level: u8) -> f32 {
    (4f32).powi(level as i32 - full_level as i32).min(1.0)
}

/// View nodes of a frame at `level`: the whole patch at that level while it
/// has at most 16 x 16 nodes, then a 16 x 16 window around the zoom target.
fn frame_nodes(level: u8) -> Vec<CellKey> {
    let d = level - PATCH.level;
    let target = (0x3_5a7c_u64, 0x1_c2e4_u64); // finest-unit offset inside the patch
    let (_, i0, j0, size) = PATCH.footprint();
    let cells = 1u64 << d;
    let (lo_i, lo_j, n) = if cells <= 16 {
        (0, 0, cells)
    } else {
        let cs = size >> d;
        let ci = (target.0 / cs).saturating_sub(8).min(cells - 16);
        let cj = (target.1 / cs).saturating_sub(8).min(cells - 16);
        (ci, cj, 16)
    };
    let mut out = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let (fi, fj) = (
                i0 + (((lo_i + x) * size) >> d),
                j0 + (((lo_j + y) * size) >> d),
            );
            out.push(CellKey::new(
                4,
                level,
                (fi >> (32 - level)) as u32,
                (fj >> (32 - level)) as u32,
            ));
        }
    }
    out
}

#[derive(Default)]
struct ZoomStats {
    moves: u64,
    renames: u64,
    vanished: u64,
    refine_mismatch: u64,
    distinct: usize,
    object_frames: usize,
}

/// Runs the zoom for one class over frames `levels`; checks every frame.
fn zoom(spec: &PlacementSpec, levels: std::ops::RangeInclusive<u8>, full_level: u8) -> ZoomStats {
    let pls = LayerSeed::placement(GOLDEN_WORLD, spec.layer, 1);
    let mut st = ZoomStats::default();
    let mut pos: BTreeMap<ObjectKey, (u32, u32)> = BTreeMap::new();
    let mut owner: BTreeMap<(u32, u32), ObjectKey> = BTreeMap::new();
    let mut prev: Option<(f32, BTreeSet<ObjectKey>)> = None;
    for level in levels {
        let keep = keep_at(level, full_level);
        let nodes = frame_nodes(level);
        let mut visible = BTreeSet::new();
        for node in &nodes {
            for (c, _) in objects_in_node(&pls, spec, *node, keep, p_gradient) {
                match pos.insert(c.key, (c.i, c.j)) {
                    Some(old) if old != (c.i, c.j) => st.moves += 1,
                    _ => {}
                }
                match owner.insert((c.i, c.j), c.key) {
                    Some(k) if k != c.key => st.renames += 1,
                    _ => {}
                }
                visible.insert(c.key);
            }
        }
        // Refining with keep not decreasing: everything visible before that
        // lies inside this frame's window must still be visible.
        if let Some((pkeep, pvis)) = &prev {
            assert!(keep >= *pkeep);
            for k in pvis {
                let (i, j) = pos[k];
                let inside = nodes.iter().any(|n| {
                    let (_, i0, j0, s) = n.footprint();
                    (i as u64) >= i0
                        && (i as u64) < i0 + s
                        && (j as u64) >= j0
                        && (j as u64) < j0 + s
                });
                if inside && !visible.contains(k) {
                    st.vanished += 1;
                }
            }
        }
        // A node shows exactly the objects of its four children.
        for node in nodes.iter().take(8) {
            let mine: BTreeSet<_> = objects_in_node(&pls, spec, *node, keep, p_gradient)
                .into_iter()
                .map(|(c, _)| c.key)
                .collect();
            let kids: BTreeSet<_> = node
                .children()
                .iter()
                .flat_map(|ch| objects_in_node(&pls, spec, *ch, keep, p_gradient))
                .map(|(c, _)| c.key)
                .collect();
            st.refine_mismatch += mine.symmetric_difference(&kids).count() as u64;
        }
        println!(
            "layer {} (placement level {}) frame level {level:2}: {:4} nodes, keep {keep:.4}, {:6} objects visible",
            spec.layer,
            spec.level,
            nodes.len(),
            visible.len()
        );
        st.object_frames += visible.len();
        prev = Some((keep, visible));
    }
    st.distinct = pos.len();
    st
}

#[test]
fn placement_zoom_never_moves_or_renames() {
    let trees = zoom(&SPEC, 14..=30, 18);
    let grass = zoom(&GRASS, 23..=30, 25);
    let mut total = 0;
    for (name, s) in [("trees", &trees), ("grass", &grass)] {
        let t = s.moves + s.renames + s.vanished + s.refine_mismatch;
        println!(
            "{name}: moves {}, renamed positions {}, vanished on refinement {}, node vs children mismatches {}; {} distinct objects, {} object-frames",
            s.moves, s.renames, s.vanished, s.refine_mismatch, s.distinct, s.object_frames
        );
        assert!(
            s.object_frames > 10_000,
            "{name}: scene too sparse to mean anything"
        );
        total += t;
    }
    println!("procgen-core/placement_moves = {total}");
    assert_eq!(total, 0);
}

#[test]
fn bookmarked_key_recomputes_the_same_object() {
    let pls = pls();
    let mut rng = Rng::new(0x0b_0008);
    for _ in 0..10_000 {
        let level = (rng.next() % 33) as u8;
        let k = (rng.next() % (2 * (32 - level as u64) + 1).min(12)) as u32;
        let spec = PlacementSpec {
            layer: 3,
            level,
            log2_count: k,
            stream: 0,
        };
        let cell = random_key(&mut rng, level);
        let all: Vec<_> = candidates(&pls, &spec, cell).collect();
        let n = (rng.next() % all.len() as u64) as usize;
        assert_eq!(candidate(&pls, &spec, all[n].key), all[n]);
        // Every candidate inside its cell, one per sub-cell.
        let (_, i0, j0, size) = cell.footprint();
        let (kx, ky) = (k.div_ceil(2), k / 2);
        let mut subs = BTreeSet::new();
        for c in &all {
            let (di, dj) = (c.i as u64 - i0, c.j as u64 - j0);
            assert!(di < size && dj < size, "{c:?} outside {cell:?}");
            assert!(subs.insert((di / (size >> kx), dj / (size >> ky))));
        }
    }
}

#[test]
fn generator_version_does_not_move_objects() {
    let base = WorldSeeds {
        world_seed: GOLDEN_WORLD,
        generator_version: vec![1; 40],
        placement_version: vec![1; 40],
    };
    let mut gen_bumped = base.clone();
    gen_bumped.generator_version[SPEC.layer as usize] = 2;
    let mut place_bumped = base.clone();
    place_bumped.placement_version[SPEC.layer as usize] = 2;
    let mut rng = Rng::new(0x9e_0008);
    let (mut same_after_gen, mut moved_after_place, mut n) = (0, 0, 0);
    for _ in 0..2_000 {
        let cell = random_key(&mut rng, SPEC.level);
        let a: Vec<_> = candidates(&base.placement(SPEC.layer), &SPEC, cell).collect();
        let b: Vec<_> = candidates(&gen_bumped.placement(SPEC.layer), &SPEC, cell).collect();
        let c: Vec<_> = candidates(&place_bumped.placement(SPEC.layer), &SPEC, cell).collect();
        for k in 0..a.len() {
            same_after_gen += (a[k] == b[k]) as u32;
            moved_after_place += ((a[k].i, a[k].j) != (c[k].i, c[k].j)) as u32;
            n += 1;
        }
        // Placement seeds never equal the generator seeds of the same key.
        let gseed = base.layer(SPEC.layer, 5);
        assert_ne!(gseed.seed4(&a[0].key.words(), 0), a[0].seed);
    }
    println!(
        "generator_version bump: {same_after_gen}/{n} candidates unchanged; placement_version bump: {moved_after_place}/{n} moved"
    );
    assert_eq!(same_after_gen, n);
    assert!(moved_after_place as f64 > 0.99 * n as f64);
}

#[test]
fn placed_density_matches_input_within_2_percent() {
    // 10^4 placement cells (100 x 100) with a density gradient (p = 0.05 to
    // 0.95 across x) and 4 candidates per cell.
    let pls = pls();
    let (mut expected, mut placed) = (0f64, 0u64);
    let mut bins = [(0f64, 0u64); 10];
    for y in 0..100u32 {
        for x in 0..100u32 {
            let cell = CellKey::new(4, SPEC.level, 1_200_000 + x, 2_300_000 + y);
            let p = 0.05 + 0.9 * (x as f32 + 0.5) / 100.0;
            for c in candidates(&pls, &SPEC, cell) {
                expected += p as f64;
                let s = survives(c.seed[2], p) as u64;
                placed += s;
                let b = &mut bins[(x / 10) as usize];
                b.0 += p as f64;
                b.1 += s;
            }
        }
    }
    let rel = placed as f64 / expected - 1.0;
    let worst_bin = bins
        .iter()
        .map(|b| (b.1 as f64 / b.0 - 1.0).abs())
        .fold(0.0, f64::max);
    println!(
        "placed density over 10^4 cells: {placed} placed, {expected:.0} expected, {:+.2}%; worst of 10 density bins {:.2}% (1 s.e. of a bin about {:.1}%)",
        rel * 100.0,
        worst_bin * 100.0,
        100.0 / (bins[0].0).sqrt()
    );
    assert!(rel.abs() <= 0.02);
}

/// Placement cells along a face edge, and the cells across it.
fn edge_strip(face: u8, level: u8, d: Dir, n: u32) -> Vec<CellKey> {
    let max = (1u64 << level) as u32 - 1;
    (0..n)
        .map(|t| {
            let p = max / 2 - n / 2 + t;
            match d {
                Dir::E => CellKey::new(face, level, max, p),
                Dir::W => CellKey::new(face, level, 0, p),
                Dir::N => CellKey::new(face, level, p, max),
                Dir::S => CellKey::new(face, level, p, 0),
            }
        })
        .collect()
}

#[test]
fn same_objects_from_both_sides_of_every_face_edge() {
    let pls = pls();
    let spec = PlacementSpec { level: 20, ..SPEC };
    let p = |_: &Candidate| 0.6f32;
    let mut checked = 0;
    for face in 0..6u8 {
        for d in Dir::ALL {
            // From this side: the edge strip's 3 x 3 neighbourhoods.
            let mine = edge_strip(face, spec.level, d, 32);
            let theirs: Vec<CellKey> = mine.iter().map(|c| c.neighbor(d).key).collect();
            let band: BTreeSet<CellKey> = mine.iter().chain(theirs.iter()).cloned().collect();
            let gather = |cells: &[CellKey]| -> BTreeSet<(ObjectKey, u8, u32, u32)> {
                let mut out = BTreeSet::new();
                for c in cells {
                    for nb in neighborhood(*c) {
                        if !band.contains(&nb) {
                            continue;
                        }
                        for o in candidates(&pls, &spec, nb) {
                            if survives(o.seed[2], p(&o)) {
                                out.insert((o.key, o.key.cell.face, o.i, o.j));
                            }
                        }
                    }
                }
                out
            };
            let a = gather(&mine);
            let b = gather(&theirs);
            assert!(!a.is_empty());
            assert_eq!(a, b, "face {face} dir {d:?}");
            checked += a.len();
        }
    }
    println!("face edges: {checked} objects seen identically from both sides (24 face-edge views)");
}

#[test]
fn neighborhoods_are_symmetric_and_corners_have_8_cells() {
    for level in [0u8, 1, 2, 3, 10, 32] {
        let n = 1u32 << level.min(3);
        let mut cells = Vec::new();
        for face in 0..6u8 {
            let max = ((1u64 << level) - 1) as u32;
            let coords: Vec<u32> = if level <= 3 {
                (0..n).collect()
            } else {
                vec![0, 1, max / 2, max - 1, max]
            };
            for &i in &coords {
                for &j in &coords {
                    cells.push(CellKey::new(face, level, i, j));
                }
            }
        }
        for c in &cells {
            let nb = neighborhood(*c);
            let max = ((1u64 << c.level) - 1) as u32;
            let corner = (c.i == 0 || c.i == max) && (c.j == 0 || c.j == max);
            let expect = match level {
                0 => 5, // a face root: itself and its 4 neighbouring faces
                _ if corner => 8,
                _ => 9,
            };
            assert_eq!(nb.len(), expect, "{c:?}: {nb:?}");
            for d in &nb {
                assert!(neighborhood(*d).contains(c), "{c:?} not in N({d:?})");
            }
        }
    }
}
