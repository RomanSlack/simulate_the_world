//! world-state-0003: address index and EventView against brute force.

use rustc_hash::FxHashSet;
use stw_procgen_core::{CellKey, ObjectKey, PartKey};
use stw_world_state::index::{area_cells, point_anchors};
use stw_world_state::json::{Map, Value};
use stw_world_state::{AddressIndex, AnyKey, B3, Event, Inputs, Kind, NodeFlags, SimId, SimTime, Target, World};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// Coordinate in [0, 2^level), biased to the face edges.
    fn coord(&mut self, level: u8) -> u32 {
        let max = ((1u64 << level) - 1) as u32;
        match self.below(6) {
            0 => 0,
            1 => max,
            2 => (self.below(3) as u32).min(max),
            3 => max - (self.below(3) as u32).min(max),
            _ => (self.next() as u32) & max,
        }
    }
    fn cell_at(&mut self, level: u8) -> CellKey {
        CellKey::new(self.below(6) as u8, level, self.coord(level), self.coord(level))
    }
    fn cell(&mut self) -> CellKey {
        let l = self.below(33) as u8;
        self.cell_at(l)
    }
}

fn anchored(rng: &mut Rng, cell: CellKey) -> Inputs {
    let mut inputs = Inputs::hermetic();
    if rng.below(2) == 0 {
        let (f, i0, j0, size) = cell.footprint();
        let i = i0 + rng.next() % size;
        let j = j0 + rng.next() % size;
        inputs.fields.insert("anchor".into(), Value::Arr(vec![Value::Int(f as i64), Value::str(i.to_string()), Value::str(j.to_string())]));
    }
    inputs
}

/// Random events: 78% object, 10% objects, 10% part, 1.5% cell (levels 8 to 24),
/// 0.5% region (levels 6 to 19), so area targets cover a minority of keys.
fn random_events(rng: &mut Rng, n: usize) -> Vec<Event> {
    let sim = SimId::new("world-state", "toy-walk", 1);
    (0..n)
        .map(|k| {
            let obj = |rng: &mut Rng| {
                let l = 14 + rng.below(13) as u8;
                ObjectKey { cell: rng.cell_at(l), layer: 27, index: rng.below(64) as u32 }
            };
            let r = rng.below(1000);
            let (target, inputs) = if r < 780 {
                let o = obj(rng);
                (Target::Object(o), anchored(rng, o.cell))
            } else if r < 880 {
                (Target::Objects((0..1 + rng.below(4)).map(|_| obj(rng)).collect()), Inputs::hermetic())
            } else if r < 980 {
                let o = obj(rng);
                (Target::Part(PartKey { object: o, path: rng.below(1000), surf_level: 0, u: 0, v: 0 }), anchored(rng, o.cell))
            } else if r < 995 {
                {
                let l = 8 + rng.below(17) as u8;
                (Target::Cell(rng.cell_at(l)), Inputs::hermetic())
            }
            } else {
                (
                    Target::Region((0..1 + rng.below(3)).map(|_| {
                        let l = 6 + rng.below(14) as u8;
                        rng.cell_at(l)
                    }).collect()),
                    Inputs::hermetic(),
                )
            };
            let mut p = Map::new();
            p.insert("n".into(), Value::Int(k as i64));
            // Not a genesis kind: random targets may repeat, and two genesis events on
            // one target are a merge conflict (world-state-0006), not an index question.
            Event::new(target, SimTime(rng.below(1000) as i64), Kind::BreakLimb, sim.clone(), p, inputs, vec![], "test")
        })
        .collect()
}

fn contains_point(q: CellKey, (f, i, j): (u8, u32, u32)) -> bool {
    let (qf, i0, j0, size) = q.footprint();
    qf == f && (i as u64) >= i0 && (i as u64) < i0 + size && (j as u64) >= j0 && (j as u64) < j0 + size
}

fn is_desc_or_self(c: CellKey, q: CellKey) -> bool {
    c.face == q.face && c.level >= q.level && ancestor(c, q.level) == q
}

/// Literal brute force: scan every event (anchors precomputed per event).
fn brute(events: &[Event], anchors: &[Vec<(u8, u32, u32)>], q: CellKey) -> NodeFlags {
    let mut f = 0;
    for (e, a) in events.iter().zip(anchors) {
        if a.iter().any(|&p| contains_point(q, p)) {
            f |= NodeFlags::HAS_DESCENDANT_SUMMARY;
        }
        for &c in area_cells(&e.target) {
            if is_desc_or_self(c, q) {
                f |= NodeFlags::HAS_DESCENDANT_SUMMARY;
            }
            if is_desc_or_self(q, c) {
                f |= NodeFlags::HAS_REGION_DELTA;
            }
        }
    }
    NodeFlags(f)
}

fn ancestor(c: CellKey, level: u8) -> CellKey {
    let sh = (c.level - level) as u32;
    CellKey { face: c.face, level, i: c.i.checked_shr(sh).unwrap_or(0), j: c.j.checked_shr(sh).unwrap_or(0) }
}

/// Independent oracle: every ancestor of every target, enumerated into hash sets.
struct Closure {
    desc: FxHashSet<CellKey>,
    region: FxHashSet<CellKey>,
}

impl Closure {
    fn new(events: &[Event]) -> Closure {
        let mut desc = FxHashSet::default();
        let mut region = FxHashSet::default();
        for e in events {
            for (f, i, j) in point_anchors(e) {
                let leaf = CellKey::new(f, 32, i, j);
                for l in 0..=32 {
                    desc.insert(ancestor(leaf, l));
                }
            }
            for &c in area_cells(&e.target) {
                region.insert(c);
                for l in 0..=c.level {
                    desc.insert(ancestor(c, l));
                }
            }
        }
        Closure { desc, region }
    }
    fn flags(&self, q: CellKey) -> NodeFlags {
        let mut f = 0;
        if self.desc.contains(&q) {
            f |= NodeFlags::HAS_DESCENDANT_SUMMARY;
        }
        if (0..=q.level).any(|l| self.region.contains(&ancestor(q, l))) {
            f |= NodeFlags::HAS_REGION_DELTA;
        }
        NodeFlags(f)
    }
}

/// Query keys: half random, half derived from event targets (ancestors,
/// descendants and edge neighbours of anchors and area cells).
fn queries(rng: &mut Rng, events: &[Event], n: usize) -> Vec<CellKey> {
    (0..n)
        .map(|_| {
            if rng.below(2) == 0 {
                return rng.cell();
            }
            let e = &events[rng.below(events.len() as u64) as usize];
            let level = rng.below(33) as u8;
            let mut k = match (point_anchors(e).first(), area_cells(&e.target).first()) {
                (Some(&(f, i, j)), _) => ancestor(CellKey::new(f, 32, i, j), level),
                (None, Some(&c)) if level <= c.level => ancestor(c, level),
                (None, Some(&c)) => {
                    // A descendant of the area cell.
                    let sh = level - c.level;
                    let i = ((c.i as u64) << sh) | (rng.next() & ((1u64 << sh) - 1));
                    let j = ((c.j as u64) << sh) | (rng.next() & ((1u64 << sh) - 1));
                    CellKey::new(c.face, level, i as u32, j as u32)
                }
                _ => unreachable!(),
            };
            if rng.below(4) == 0 {
                // Same-face neighbour (clamped at the face edge).
                let max = ((1u64 << k.level) - 1) as u32;
                k.i = (k.i as i64 + rng.below(3) as i64 - 1).clamp(0, max as i64) as u32;
            }
            k
        })
        .collect()
}

#[test]
fn index_matches_brute_force() {
    let mut rng = Rng(7);
    let events = random_events(&mut rng, 100_000);
    let ix = AddressIndex::build(&events);
    let qs = queries(&mut rng, &events, 1_000_000);

    // Literal scan on a subset (10^5 events x 2,000 keys = 2 x 10^8 checks).
    let anchors: Vec<_> = events.iter().map(point_anchors).collect();
    let mut hits = 0;
    for &q in &qs[..2_000] {
        let want = brute(&events, &anchors, q);
        assert_eq!(ix.subtree_flags(q), want, "{q:?}");
        hits += !want.is_empty() as usize;
    }
    assert!(hits > 500, "brute-force subset exercises positives ({hits})");

    // Independent closure oracle on all 10^6 keys.
    let cl = Closure::new(&events);
    let (mut mismatches, mut desc, mut region, mut edge) = (0, 0, 0, 0);
    for &q in &qs {
        let got = ix.subtree_flags(q);
        let want = cl.flags(q);
        mismatches += (got != want) as usize;
        desc += want.has(NodeFlags::HAS_DESCENDANT_SUMMARY) as usize;
        region += want.has(NodeFlags::HAS_REGION_DELTA) as usize;
        let max = ((1u64 << q.level) - 1) as u32;
        edge += (q.i == 0 || q.j == 0 || q.i == max || q.j == max) as usize;
    }
    println!("10^6 keys: {mismatches} mismatches; {desc} with descendants, {region} under a region, {edge} on a face edge");
    assert_eq!(mismatches, 0);
    assert!(desc > 300_000 && region > 10_000 && region < 900_000 && edge > 100_000);
}

#[test]
fn region_and_object_events_found_from_every_level() {
    let mut rng = Rng(11);
    let events = random_events(&mut rng, 20_000);
    let world = World::from_events(events.clone(), SimTime(i64::MAX), B3::default()).unwrap();
    let t = SimTime(i64::MAX);
    // Unrelated events on one target are concurrent and conflict
    // (world-state-0006); only the merged history is visible to generators.
    assert!(world.merge.excluded.iter().all(|(_, x)| *x == stw_world_state::Exclusion::Conflicted));
    assert_eq!(world.events().len() + world.merge.excluded.len(), events.len());
    let applied = world.events().to_vec();
    let mut checked = (0, 0);
    for e in applied.iter().take(5_000) {
        match &e.target {
            Target::Region(_) | Target::Cell(_) => {
                for &c in cells_of(&e.target) {
                    for level in c.level..=32 {
                        let sh = level - c.level;
                        let i = ((c.i as u64) << sh) | (rng.next() & ((1u64 << sh) - 1));
                        let j = ((c.j as u64) << sh) | (rng.next() & ((1u64 << sh) - 1));
                        let d = CellKey::new(c.face, level, i as u32, j as u32);
                        assert!(world.subtree_has_events(d).has(NodeFlags::HAS_REGION_DELTA));
                        let v = world.view(AnyKey::Cell(d), t);
                        let found = v.inherited.iter().any(|x| x.id == e.id) || v.own.iter().any(|x| x.id == e.id);
                        assert!(found, "region event not seen from descendant {d:?}");
                        checked.0 += 1;
                    }
                }
            }
            Target::Object(o) => {
                let (f, i, j) = point_anchors(e)[0];
                let leaf = CellKey::new(f, 32, i, j);
                for l in 0..=32 {
                    assert!(world.subtree_has_events(ancestor(leaf, l)).has(NodeFlags::HAS_DESCENDANT_SUMMARY));
                }
                for l in 0..=o.cell.level {
                    assert!(world.subtree_has_events(ancestor(o.cell, l)).has(NodeFlags::HAS_DESCENDANT_SUMMARY));
                }
                assert!(world.view(AnyKey::Object(*o), t).own.iter().any(|x| x.id == e.id));
                checked.1 += 1;
            }
            _ => {}
        }
    }
    println!("region descendants checked {}, objects checked {}", checked.0, checked.1);
    assert!(checked.0 > 300 && checked.1 > 3_000);
}

fn cells_of(t: &Target) -> &[CellKey] {
    area_cells(t)
}

#[test]
fn view_respects_time_and_ownership() {
    let o = ObjectKey { cell: CellKey::new(4, 20, 30930, 271673), layer: 27, index: 37 };
    let sim = SimId::new("world-state", "toy-walk", 1);
    let grow = Event::new(Target::Object(o), SimTime(100), Kind::Grow, sim.clone(), Map::new(), Inputs::hermetic(), vec![], "a");
    let part = PartKey { object: o, path: 17, surf_level: 0, u: 0, v: 0 };
    let brk = Event::new(Target::Part(part), SimTime(200), Kind::BreakLimb, sim.clone(), Map::new(), Inputs::hermetic(), vec![grow.id], "a");
    let region = Event::new(Target::Region(vec![ancestor(o.cell, 13)]), SimTime(50), Kind::Erode, sim.clone(), Map::new(), Inputs::hermetic(), vec![], "a");
    let w = World::from_events(vec![brk.clone(), region.clone(), grow.clone()], SimTime(1000), B3::default()).unwrap();
    let v = w.view(AnyKey::Object(o), SimTime(150));
    assert_eq!(v.own.iter().map(|e| e.id).collect::<Vec<_>>(), vec![grow.id]);
    assert_eq!(v.inherited.iter().map(|e| e.id).collect::<Vec<_>>(), vec![region.id]);
    assert!(w.view(AnyKey::Object(o), SimTime(99)).own.is_empty());
    assert_eq!(w.view(AnyKey::Part(part), SimTime(1000)).own[0].id, brk.id);
    // The part replays with its object.
    let h: Vec<_> = w.history(&Target::Part(part)).iter().map(|e| e.id).collect();
    assert_eq!(h, vec![grow.id, brk.id]);
    // A node outside everything: empty view, zero flags.
    let far = CellKey::new(1, 20, 5, 5);
    assert!(w.view(AnyKey::Cell(far), SimTime(1000)).is_empty());
    assert!(w.subtree_has_events(far).is_empty());
}
