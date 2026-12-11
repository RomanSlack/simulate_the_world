//! Address index (spec: "Address index"): which nodes have events.
//!
//! * Point targets (objects and parts) are kept as one sorted `u128` per
//!   target, `face << 64 | morton(I, J)` of their finest-unit anchor (the
//!   hermetic `inputs.anchor` if given, else the placement cell's centre).
//!   A cell's footprint is one contiguous Morton range, so "does this node's
//!   subtree contain a point target" is one binary search.
//! * Area targets (`cell` and `region` cells) are kept twice: sorted by the
//!   Morton key of their origin (for "a target cell lies inside this node")
//!   and in a hash set (for "an ancestor of this node is a target cell").
//!   The ancestor walk only visits levels that actually hold area targets
//!   (a 33-bit mask), so with one region level it is one hash lookup.
//!
//! The spec said the ancestor walk is needed "only when the subtree query
//! hits". That is wrong: a node deep inside a level-13 erosion cell is
//! usually not at the cell's origin, so its range does not contain the
//! cell's Morton key. The level mask keeps the walk cheap instead.

use crate::event::{Event, Target};
use rustc_hash::{FxHashMap, FxHashSet};
use stw_procgen_core::{CellKey, ObjectKey, PartKey};

/// Any address an [`crate::EventView`] can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AnyKey {
    Cell(CellKey),
    Object(ObjectKey),
    Part(PartKey),
}

/// Per-node flag word, the GPU form from the spec (one u32 in the node record).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NodeFlags(pub u32);

impl NodeFlags {
    /// A materialized replay state exists for a target in this node (set by the replay side).
    pub const HAS_STATE: u32 = 1 << 0;
    /// This node or an ancestor is the cell of a `cell` or `region` event.
    pub const HAS_REGION_DELTA: u32 = 1 << 1;
    /// The node's subtree contains event targets: a point target's anchor
    /// lies inside it, or a `cell`/`region` target cell is it or a descendant.
    pub const HAS_DESCENDANT_SUMMARY: u32 = 1 << 2;
    /// Replay for a target in this node is not finished (set by the replay side).
    pub const STATE_PENDING: u32 = 1 << 3;

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn has(self, bit: u32) -> bool {
        self.0 & bit != 0
    }
}

/// Spread the 32 bits of `x` to the even bits of a u64.
#[inline]
fn part1by1(x: u32) -> u64 {
    let mut x = x as u64;
    x = (x | (x << 16)) & 0x0000_ffff_0000_ffff;
    x = (x | (x << 8)) & 0x00ff_00ff_00ff_00ff;
    x = (x | (x << 4)) & 0x0f0f_0f0f_0f0f_0f0f;
    x = (x | (x << 2)) & 0x3333_3333_3333_3333;
    (x | (x << 1)) & 0x5555_5555_5555_5555
}

/// Morton code: I on even bits, J on odd bits.
#[inline]
pub fn morton(i: u32, j: u32) -> u64 {
    part1by1(i) | (part1by1(j) << 1)
}

/// Sort key of a finest-unit point.
#[inline]
pub fn sort_key(face: u8, i: u32, j: u32) -> u128 {
    ((face as u128) << 64) | morton(i, j) as u128
}

/// Inclusive Morton range of a cell's footprint.
#[inline]
pub fn cell_range(k: CellKey) -> (u128, u128) {
    let sh = 32 - k.level as u32;
    let i0 = ((k.i as u64) << sh) as u32;
    let j0 = ((k.j as u64) << sh) as u32;
    let lo = sort_key(k.face, i0, j0);
    (lo, lo + ((1u128 << (2 * sh)) - 1))
}

/// Finest-unit centre of a cell (its origin at level 32).
pub fn cell_center(k: CellKey) -> (u8, u32, u32) {
    let (f, i0, j0, size) = k.footprint();
    (f, (i0 + size / 2) as u32, (j0 + size / 2) as u32)
}

/// Point anchors of a target: (face, I, J) per addressed object.
pub fn point_anchors(e: &Event) -> Vec<(u8, u32, u32)> {
    let anchor = e.inputs.anchor().ok().flatten();
    match &e.target {
        Target::Object(_) | Target::Part(_) => match anchor {
            Some(a) => vec![(a.face, a.i, a.j)],
            None => vec![cell_center(e.target.object().unwrap().cell)],
        },
        Target::Objects(os) => os.iter().map(|o| cell_center(o.cell)).collect(),
        Target::Cell(_) | Target::Region(_) => Vec::new(),
    }
}

/// Area cells of a target (`cell` and `region` events).
pub fn area_cells(t: &Target) -> &[CellKey] {
    match t {
        Target::Cell(k) => std::slice::from_ref(k),
        Target::Region(ks) => ks,
        _ => &[],
    }
}

#[derive(Default)]
pub struct AddressIndex {
    points: Vec<u128>,
    areas: Vec<(u128, u8)>,
    area_set: FxHashSet<CellKey>,
    area_levels: u64,
    /// Events whose target is exactly this key (objects of an `objects` target included).
    own: FxHashMap<AnyKey, Vec<u32>>,
    /// Area events by target cell.
    area_events: FxHashMap<CellKey, Vec<u32>>,
}

impl AddressIndex {
    /// Empty index; allocates nothing.
    pub fn new() -> AddressIndex {
        AddressIndex::default()
    }

    /// Index `events`; the u32 handles returned by queries are positions in `events`.
    pub fn build(events: &[Event]) -> AddressIndex {
        let mut ix = AddressIndex::new();
        for (n, e) in events.iter().enumerate() {
            let n = n as u32;
            for (f, i, j) in point_anchors(e) {
                ix.points.push(sort_key(f, i, j));
            }
            for &c in area_cells(&e.target) {
                ix.areas.push((cell_range(c).0, c.level));
                ix.area_set.insert(c);
                ix.area_levels |= 1 << c.level;
                ix.area_events.entry(c).or_default().push(n);
            }
            match &e.target {
                Target::Cell(k) => ix.own.entry(AnyKey::Cell(*k)).or_default().push(n),
                Target::Object(o) => ix.own.entry(AnyKey::Object(*o)).or_default().push(n),
                Target::Part(p) => ix.own.entry(AnyKey::Part(*p)).or_default().push(n),
                Target::Objects(os) => {
                    for o in os {
                        let v = ix.own.entry(AnyKey::Object(*o)).or_default();
                        if v.last() != Some(&n) {
                            v.push(n);
                        }
                    }
                }
                Target::Region(_) => {}
            }
        }
        ix.points.sort_unstable();
        ix.areas.sort_unstable();
        ix
    }

    pub fn len_points(&self) -> usize {
        self.points.len()
    }

    /// Flags for a newly allocated node (no allocation, about 20 comparisons
    /// at 10^6 point targets plus one hash lookup per area level).
    pub fn subtree_flags(&self, key: CellKey) -> NodeFlags {
        let mut f = 0;
        if self.points.is_empty() && self.areas.is_empty() {
            return NodeFlags(0);
        }
        let (lo, hi) = cell_range(key);
        let p = self.points.partition_point(|&x| x < lo);
        if p < self.points.len() && self.points[p] <= hi {
            f |= NodeFlags::HAS_DESCENDANT_SUMMARY;
        }
        if !self.areas.is_empty() {
            if f == 0 {
                let a = self.areas.partition_point(|&(x, _)| x < lo);
                for &(x, level) in &self.areas[a..] {
                    if x > hi {
                        break;
                    }
                    if level >= key.level {
                        f |= NodeFlags::HAS_DESCENDANT_SUMMARY;
                        break;
                    }
                }
            }
            if self.region_ancestor(key).is_some() {
                f |= NodeFlags::HAS_REGION_DELTA;
            }
        }
        NodeFlags(f)
    }

    /// First area-target cell that is `key` or one of its ancestors, finest first.
    fn region_ancestor(&self, key: CellKey) -> Option<CellKey> {
        self.region_ancestors(key).next()
    }

    /// Area-target cells that are `key` or its ancestors, finest first.
    pub fn region_ancestors(&self, key: CellKey) -> impl Iterator<Item = CellKey> + '_ {
        let mask = self.area_levels & ((2u64 << key.level) - 1); // levels 0..=key.level
        (0..=key.level).rev().filter(move |l| mask & (1 << l) != 0).filter_map(move |l| {
            let sh = key.level - l;
            let a = CellKey { face: key.face, level: l, i: key.i >> sh, j: key.j >> sh };
            self.area_set.contains(&a).then_some(a)
        })
    }

    /// Events whose target is exactly `key`.
    pub fn own(&self, key: &AnyKey) -> &[u32] {
        self.own.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Area events on `cell` or its ancestors, coarsest cell first.
    pub fn inherited(&self, cell: CellKey) -> Vec<u32> {
        let mut cells: Vec<CellKey> = self.region_ancestors(cell).collect();
        cells.reverse();
        let mut out = Vec::new();
        for c in cells {
            out.extend_from_slice(&self.area_events[&c]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morton_ranges_are_footprints() {
        assert_eq!(morton(0b11, 0b01), 0b0111);
        let k = CellKey::new(3, 30, 5, 9);
        let (lo, hi) = cell_range(k);
        assert_eq!(hi - lo, 15);
        let (lo0, hi0) = cell_range(CellKey::face_root(5));
        assert_eq!(lo0, 5u128 << 64);
        assert_eq!(hi0, (5u128 << 64) | u64::MAX as u128);
        let leaf = CellKey::new(2, 32, u32::MAX, u32::MAX);
        assert_eq!(cell_range(leaf).0, cell_range(leaf).1);
    }
}
