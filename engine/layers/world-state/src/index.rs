//! Address index (spec: "Address index"): which nodes have events.
//!
//! * Point targets (objects and parts) are kept as sorted Morton codes
//!   `morton(I, J)` of their finest-unit anchor (the hermetic
//!   `inputs.anchor` if given, else the placement cell's centre), one array
//!   per face (the spec's `face << 64 | morton` order, split by face). A
//!   cell's footprint is one contiguous Morton range, so "does this node's
//!   subtree contain a point target" is one two-level search.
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

/// Sorted Morton codes per face with a radix table over their top bits.
///
/// Measured at 10^6 points, load average 17 to 36 (experiments.jsonl): a
/// plain binary search over u128 keys (16 MB) gave isolated-query p50 927 ns,
/// p99 3,159 ns (about 20 dependent cache misses); per-face u64 arrays with
/// a 1/16 top level gave p50 382 ns, p99 1,161 ns. The radix table maps the
/// top `bits` of a code (about log2 of the face's point count, at most 16)
/// to the first index with that prefix, so the first code >= lo is found
/// with one table read and a search inside one small bucket.
#[derive(Default)]
struct PointSet {
    faces: [Vec<u64>; 6],
    starts: [Vec<u32>; 6],
    bits: [u32; 6],
    len: usize,
}

impl PointSet {
    fn push(&mut self, face: u8, i: u32, j: u32) {
        self.faces[face as usize].push(morton(i, j));
        self.len += 1;
    }
    fn finish(&mut self) {
        for f in 0..6 {
            let a = &mut self.faces[f];
            a.sort_unstable();
            if a.is_empty() {
                continue;
            }
            let bits = (usize::BITS - a.len().leading_zeros()).clamp(1, 16);
            let n = 1usize << bits;
            let mut starts = vec![0u32; n + 1];
            for &x in a.iter() {
                starts[(x >> (64 - bits)) as usize + 1] += 1;
            }
            for k in 0..n {
                starts[k + 1] += starts[k];
            }
            self.bits[f] = bits;
            self.starts[f] = starts;
        }
    }
    /// Is any code of `face` in `lo..=hi`?
    #[inline]
    fn any_in(&self, face: u8, lo: u64, hi: u64) -> bool {
        let f = face as usize;
        let a = &self.faces[f];
        if a.is_empty() {
            return false;
        }
        let sh = 64 - self.bits[f];
        let (b, bh) = ((lo >> sh) as usize, (hi >> sh) as usize);
        // Codes with a prefix in b..=bh are a[s..e].
        let (s, e) = (self.starts[f][b] as usize, self.starts[f][bh + 1] as usize);
        if s == e {
            return false; // the common case for fine nodes: an empty bucket, table only
        }
        let m = (1u64 << sh) - 1;
        if lo & m == 0 && hi & m == m {
            return true; // the range is whole buckets and they are not empty
        }
        let x = s + a[s..e].partition_point(|&x| x < lo);
        x < e && a[x] <= hi
    }
}

#[derive(Default)]
pub struct AddressIndex {
    points: PointSet,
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
                ix.points.push(f, i, j);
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
        ix.points.finish();
        ix.areas.sort_unstable();
        ix
    }

    /// Put the events of every key in the order of `key` (they start in the order of `events`).
    pub fn sort_events_by_key<K: Ord>(&mut self, key: impl Fn(u32) -> K) {
        for list in self.own.values_mut().chain(self.area_events.values_mut()) {
            list.sort_by_key(|&n| key(n));
        }
    }

    pub fn len_points(&self) -> usize {
        self.points.len
    }

    /// Flags for a newly allocated node (no allocation; a two-level search
    /// over point targets plus one hash lookup per level holding area targets).
    pub fn subtree_flags(&self, key: CellKey) -> NodeFlags {
        let mut f = 0;
        if self.points.len == 0 && self.areas.is_empty() {
            return NodeFlags(0);
        }
        let (lo, hi) = cell_range(key);
        if self.points.any_in(key.face, lo as u64, hi as u64) {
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
            let sh = (key.level - l) as u32; // up to 32: checked_shr, a plain >> 32 overflows
            let a = CellKey { face: key.face, level: l, i: key.i.checked_shr(sh).unwrap_or(0), j: key.j.checked_shr(sh).unwrap_or(0) };
            self.area_set.contains(&a).then_some(a)
        })
    }

    /// Events whose target is exactly `key`.
    pub fn own(&self, key: &AnyKey) -> &[u32] {
        self.own.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Area events on `cell` or its ancestors, coarsest cell first, one cell's in list order.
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
