//! Refinement-stable jittered placement (spec: Placement, procgen-core-0008).
//!
//! Every placeable class of a layer has a fixed **placement level** P (a
//! per-layer constant, never the render LOD) and 2^k candidates per level-P
//! cell. Candidate `index` of cell `c` is the object
//! `ObjectKey { cell: c, layer, index }` (ADR 0006 point 6). Everything about
//! a candidate comes from that key alone through
//! `seed4(ObjectKey words, placement layer seed, stream)`:
//!
//! * position: a stratified jitter, integer finest units on `c.face`
//!   (sub-cell n of a 2^ceil(k/2) x 2^floor(k/2) grid plus a uniform integer
//!   offset inside it; seed words 0 and 1);
//! * existence: `survives(seed[2], p)` with p = density x cell area / 2^k;
//! * coarse-view thinning: `lod_weight(seed[3], keep)`, nested in `keep`.
//!
//! So an object never moves or changes identity when the view refines, a
//! bookmark or world-state event that stores an `ObjectKey` can recompute the
//! object without enumerating its cell ([`candidate`]), and views from either
//! side of a face edge enumerate the same cells (cross-face `neighbor`).
//! The seeds use the layer's `placement_version`, not its generator version
//! (see [`crate::seed::WorldSeeds`]).

use crate::key::{CellKey, Dir, MAX_LEVEL, ObjectKey};
use crate::seed::{LayerSeed, rand01};

/// Placement constants of one layer and class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementSpec {
    pub layer: u16,
    /// Fixed placement level P (0..=32).
    pub level: u8,
    /// k: 2^k candidates per placement cell; k <= 2 (32 - P).
    pub log2_count: u32,
    /// Seed stream (0 unless a layer places several independent classes).
    pub stream: u32,
}

impl PlacementSpec {
    pub fn count(&self) -> u32 {
        1 << self.log2_count
    }

    fn check(&self) {
        assert!(self.level <= MAX_LEVEL, "placement level > 32");
        assert!(
            self.log2_count < 32 && self.log2_count <= 2 * (32 - self.level as u32),
            "more candidates than finest units in a placement cell"
        );
    }
}

/// One candidate: its key, absolute position on `key.cell.face` in finest
/// units, and its four seed words (jitter x, jitter y, survival, LOD rank).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Candidate {
    pub key: ObjectKey,
    pub i: u32,
    pub j: u32,
    pub seed: [u32; 4],
}

/// `(1 << e) - 1` without overflow at e = 32.
#[inline]
pub fn low_mask(e: u32) -> u32 {
    if e >= 32 { u32::MAX } else { (1u32 << e) - 1 }
}

/// Offset of candidate `index` inside its cell, in finest units, from its
/// seed words 0 and 1: sub-cell (index mod 2^kx, index >> kx) of a
/// 2^kx x 2^ky grid (kx = ceil(k/2), ky = floor(k/2)), jittered uniformly
/// inside the sub-cell. Integer only.
#[inline]
pub fn candidate_offset(level: u8, log2_count: u32, index: u32, seed: [u32; 4]) -> (u32, u32) {
    let e = 32 - level as u32;
    let (kx, ky) = (log2_count.div_ceil(2), log2_count / 2);
    let (ex, ey) = (e - kx, e - ky);
    let nx = index & low_mask(kx);
    let ny = index >> kx;
    let di = nx.checked_shl(ex).unwrap_or(0) | (seed[0] & low_mask(ex));
    let dj = ny.checked_shl(ey).unwrap_or(0) | (seed[1] & low_mask(ey));
    (di, dj)
}

/// The candidate addressed by `key` (its cell must be at `spec.level`).
/// `pls` is the layer's placement seed state ([`LayerSeed::placement`]).
pub fn candidate(pls: &LayerSeed, spec: &PlacementSpec, key: ObjectKey) -> Candidate {
    spec.check();
    assert_eq!(
        key.cell.level, spec.level,
        "ObjectKey not at the placement level"
    );
    assert_eq!(key.layer, spec.layer);
    assert!(key.index < spec.count());
    let seed = pls.seed4(&key.words(), spec.stream);
    let (di, dj) = candidate_offset(spec.level, spec.log2_count, key.index, seed);
    let (_, i0, j0, _) = key.cell.footprint();
    Candidate {
        key,
        i: i0 as u32 + di,
        j: j0 as u32 + dj,
        seed,
    }
}

/// All 2^k candidates of a placement cell, in index order.
pub fn candidates<'a>(
    pls: &'a LayerSeed,
    spec: &'a PlacementSpec,
    cell: CellKey,
) -> impl Iterator<Item = Candidate> + 'a {
    (0..spec.count()).map(move |index| {
        candidate(
            pls,
            spec,
            ObjectKey {
                cell,
                layer: spec.layer,
                index,
            },
        )
    })
}

/// Existence test: `rand01(s) < p` with p = density x cell area / count.
/// Exact on every device for the same p; p computed from float fields can
/// differ between devices and flip the result at the boundary (spec, Open
/// questions 3); use [`survives_q`] with an integer threshold to avoid that.
#[inline]
pub fn survives(s: u32, p: f32) -> bool {
    rand01(s) < p
}

/// Integer existence test: survive iff the top 24 bits of `s` are below
/// `threshold_24` (p = threshold_24 / 2^24). Bit-identical everywhere.
#[inline]
pub fn survives_q(s: u32, threshold_24: u32) -> bool {
    (s >> 8) < threshold_24
}

/// Coarse-view thinning: fade weight in [0, 1] of an object whose rank word
/// is `s` when a view keeps a fraction `keep` of all objects. The object is
/// shown (weight > 0) iff rand01(s) < keep, so raising `keep` while zooming
/// in only ever adds objects, smallest rank first; it fades in over a rank
/// band of width `band` (0 for a hard cut). The last `band` of the ranks is still fading at
/// `keep = 1`; the full view is `keep = 1 + band`.
#[inline]
pub fn lod_weight(s: u32, keep: f32, band: f32) -> f32 {
    let r = rand01(s);
    if r >= keep {
        0.0
    } else if band <= 0.0 {
        1.0
    } else {
        ((keep - r) / band).min(1.0)
    }
}

/// Placement cells under or around a render node: for a node at or above
/// the placement level, its descendants at the placement level; for a finer
/// node, its ancestor at the placement level. Returns placement-level keys.
pub fn placement_cells(node: CellKey, level: u8) -> Vec<CellKey> {
    if node.level >= level {
        let sh = node.level - level;
        return vec![CellKey {
            face: node.face,
            level,
            i: node.i >> sh,
            j: node.j >> sh,
        }];
    }
    let d = level - node.level;
    assert!(d <= 12, "node {} levels above the placement level", d);
    let n = 1u32 << d;
    let mut out = Vec::with_capacity((n * n) as usize);
    for y in 0..n {
        for x in 0..n {
            out.push(CellKey {
                face: node.face,
                level,
                i: (node.i << d) | x,
                j: (node.j << d) | y,
            });
        }
    }
    out
}

/// The cell plus its edge neighbours and their neighbours along the other
/// axis (the 3 x 3 block, crossing face edges). At a cube corner the block
/// has 8 cells, not 9: the diagonal there does not exist (valence 3); the
/// two-step path around the corner lands on the third face's corner cell,
/// which is already an edge neighbour. Sorted, no
/// duplicates.
pub fn neighborhood(c: CellKey) -> Vec<CellKey> {
    let mut out = vec![c];
    for d in Dir::ALL {
        let nb = c.neighbor(d);
        out.push(nb.key);
        // Turn left from d, expressed in the neighbour's axes.
        let side = Dir::from_index(d as u8 + 1).rotated(nb.rot);
        out.push(nb.key.neighbor(side).key);
    }
    out.sort();
    out.dedup();
    out
}

/// Objects of a render node at fade `keep`, the reference query a layer runs
/// per node: candidates of [`placement_cells`] that survive with
/// `p(candidate)`, lie inside the node's footprint, and have
/// `lod_weight > 0`. Returned with their weight, in cell then index order.
pub fn objects_in_node(
    pls: &LayerSeed,
    spec: &PlacementSpec,
    node: CellKey,
    keep: f32,
    p: impl Fn(&Candidate) -> f32,
) -> Vec<(Candidate, f32)> {
    let (_, i0, j0, size) = node.footprint();
    let inside = |c: &Candidate| {
        let (i, j) = (c.i as u64, c.j as u64);
        i >= i0 && i < i0 + size && j >= j0 && j < j0 + size
    };
    let mut out = Vec::new();
    for cell in placement_cells(node, spec.level) {
        for c in candidates(pls, spec, cell) {
            if !inside(&c) || !survives(c.seed[2], p(&c)) {
                continue;
            }
            let w = lod_weight(c.seed[3], keep, 0.0);
            if w > 0.0 {
                out.push((c, w));
            }
        }
    }
    out
}
