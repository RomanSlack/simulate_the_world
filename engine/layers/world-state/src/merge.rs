//! Merging several contributors' logs into one history (spec:
//! "Multi-contributor logs and merging", `world-state-0006`).
//!
//! Input: the manifest's logs, lowest precedence first. Output: every
//! distinct event (by id) is either **applied** (in the merged history) or
//! **excluded** with a reason, so nothing disappears silently:
//!
//! 1. **Duplicates** (same id) collapse. If copies differ outside the id
//!    (`expect`, `sig`), the copy from the highest-precedence log is kept,
//!    then the bytewise smallest canonical line; the id is reported.
//! 2. **Rejected**: the event's simulation is registered and refuses it
//!    (`Sim::validate`), or its cost estimate is above the manifest's cap.
//! 3. **Orphaned**: some ancestor in the `after` graph is not in this world
//!    at all. The event was authored against a history this world does not
//!    have, so even its concurrency with other events is unknowable.
//! 4. **Conflicted**: among the remaining (eligible) events of one replay
//!    group, two events are concurrent when neither is an ancestor of the
//!    other. A concurrent pair conflicts unless both name the same
//!    registered simulation and it declares that they commute (asked both
//!    ways round). Of a conflicting pair, the event from the
//!    higher-precedence log wins; within one precedence, the earlier world
//!    time, then the smaller id. An event loses if **any** eligible event
//!    beats it ("dominance"), whether or not that event itself is applied.
//!
//! Dominance rather than greedy acceptance in rank order: greedy would
//! apply an event whose only conflict is with an already-beaten event, but
//! then swapping two logs changes the fate of events in a third log, and
//! adding one high-precedence event can flip statuses far away. With
//! dominance an event's fate depends only on the events it disagrees with,
//! and swapping two adjacent logs flips exactly the conflicts between them
//! (property-tested). The cost is conservatism: an event that disagrees
//! with a higher-precedence contribution is never applied, even if that
//! contribution lost elsewhere; it is reported and its author can rebase.
//!
//! Losing a conflict does not cascade to descendants: per the spec's Ana
//! and Ben example, a `break-limb` authored after a losing `grow` still
//! applies to the winning tree if its simulation declares the two commute,
//! and replay then checks its precondition (an orphan at replay if the
//! limb does not exist). Only missing history cascades (rule 3).
//!
//! Every decision is a function of the set of (log precedence, event)
//! pairs: file order, line order, file names and hash-map order never
//! enter. Cost: pairwise per replay group, O(k^2) for k eligible events on
//! one target; fine for hand-made histories (k < 100), revisit for very
//! long ones.

use crate::event::{Event, EventId, SimTime, Target};
use crate::log::Log;
use crate::replay::SimRegistry;
use crate::world::replay_key;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Why an event is not in the merged history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exclusion {
    /// Beaten in at least one conflict (all of them are in [`Merged::conflicts`]).
    Conflicted,
    /// `missing` is an ancestor id that is not in this world.
    Orphaned { missing: EventId },
    /// Refused by its simulation or over the cost cap.
    Rejected(String),
}

/// Which rule decided a conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// The winner comes from a higher-precedence log.
    Precedence,
    /// Same precedence: the winner starts earlier in world time.
    EarlierTime,
    /// Same precedence and time: the winner has the smaller id.
    SmallerId,
}

impl Rule {
    pub fn name(self) -> &'static str {
        match self {
            Rule::Precedence => "precedence",
            Rule::EarlierTime => "same-precedence-earlier-t",
            Rule::SmallerId => "same-precedence-smaller-id",
        }
    }
}

/// One conflicting pair (both eligible, concurrent, not commuting).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Conflict {
    /// Replay group (a part's events belong to its object).
    pub group: Target,
    pub loser: EventId,
    pub winner: EventId,
    pub rule: Rule,
}

/// Events whose simulation is not registered in this build: merged
/// conservatively (they commute with nothing), not validated, not replayed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unverified {
    pub sim: String,
    pub events: usize,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Merged {
    /// The merged history's events, sorted by id.
    pub applied: Vec<Event>,
    /// Every other distinct event with its reason, sorted by id.
    pub excluded: Vec<(Event, Exclusion)>,
    /// Sorted by (group, loser, winner).
    pub conflicts: Vec<Conflict>,
    /// Highest precedence of a log holding each distinct event (lookup only).
    pub precedence: FxHashMap<EventId, u32>,
    /// Event lines read from all logs.
    pub lines_in: usize,
    /// Lines that repeated an id already seen.
    pub duplicates_collapsed: usize,
    /// Ids whose copies differ outside the id (`expect`, `sig`), sorted.
    pub duplicates_differing: Vec<EventId>,
    /// Sorted by sim.
    pub unverified: Vec<Unverified>,
}

struct Copy<'a> {
    prec: u32,
    line: String,
    ev: &'a Event,
    differ: bool,
}

/// Merge `logs` (lowest precedence first). `cost_cap_cpu_ms` applies to
/// events whose simulation is registered in `reg`.
pub fn merge(logs: &[Log], reg: &SimRegistry, cost_cap_cpu_ms: u64) -> Merged {
    let mut out = Merged::default();

    // 1. Duplicates.
    let mut copies: BTreeMap<EventId, Copy> = BTreeMap::new();
    for (p, log) in logs.iter().enumerate() {
        let p = p as u32;
        for e in &log.events {
            out.lines_in += 1;
            let line = e.canonical_json();
            match copies.entry(e.id) {
                Entry::Vacant(v) => {
                    v.insert(Copy { prec: p, line, ev: e, differ: false });
                }
                Entry::Occupied(mut o) => {
                    out.duplicates_collapsed += 1;
                    let c = o.get_mut();
                    if line != c.line {
                        c.differ = true;
                    }
                    if p > c.prec || (p == c.prec && line < c.line) {
                        c.prec = p;
                        c.line = line;
                        c.ev = e;
                    }
                }
            }
        }
    }
    let unique: Vec<(&Event, u32)> = copies.values().map(|c| (c.ev, c.prec)).collect();
    out.duplicates_differing = copies.iter().filter(|(_, c)| c.differ).map(|(id, _)| *id).collect();
    drop(copies);
    let n = unique.len();
    let idx: FxHashMap<EventId, u32> = unique.iter().enumerate().map(|(k, (e, _))| (e.id, k as u32)).collect();
    out.precedence = unique.iter().map(|(e, p)| (e.id, *p)).collect();

    // 2. Rejected, and simulations this build cannot check.
    let mut status: Vec<Option<Exclusion>> = vec![None; n];
    let mut unverified: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (k, (e, _)) in unique.iter().enumerate() {
        match reg.resolve(&e.sim) {
            Ok(sim) => match sim.validate(e) {
                Err(msg) => status[k] = Some(Exclusion::Rejected(format!("invalid: {msg}"))),
                Ok(c) if c.cpu_ms > cost_cap_cpu_ms => {
                    status[k] = Some(Exclusion::Rejected(format!("cost estimate {} ms over the cap {} ms", c.cpu_ms, cost_cap_cpu_ms)))
                }
                Ok(_) => {}
            },
            Err(err) => {
                let u = unverified.entry(e.sim.to_string()).or_insert((0, err.to_string()));
                u.0 += 1;
            }
        }
    }
    out.unverified = unverified.into_iter().map(|(sim, (events, reason))| Unverified { sim, events, reason }).collect();

    // 3. Missing history, propagated down the after graph (iterative DFS:
    //    a long linear history must not overflow the stack).
    let missing = missing_ancestors(&unique, &idx);
    for k in 0..n {
        if status[k].is_none()
            && let Some(m) = missing[k] {
                status[k] = Some(Exclusion::Orphaned { missing: m });
            }
    }

    // 4. Conflicts among eligible events, per replay group.
    let mut groups: BTreeMap<Target, Vec<u32>> = BTreeMap::new();
    for (k, (e, _)) in unique.iter().enumerate() {
        if status[k].is_none() {
            groups.entry(replay_key(&e.target)).or_default().push(k as u32);
        }
    }
    let rank = |k: u32| -> (Reverse<u32>, SimTime, EventId) {
        let (e, p) = unique[k as usize];
        (Reverse(p), e.t, e.id)
    };
    let mut beaten = vec![false; n];
    for (group, members) in &groups {
        if members.len() < 2 {
            continue;
        }
        let anc: Vec<FxHashSet<u32>> = members.iter().map(|&m| ancestors(m, &unique, &idx)).collect();
        for a in 0..members.len() {
            for b in a + 1..members.len() {
                let (x, y) = (members[a], members[b]);
                if anc[b].contains(&x) || anc[a].contains(&y) {
                    continue; // causally ordered
                }
                let (ex, ey) = (unique[x as usize].0, unique[y as usize].0);
                let commute = ex.sim == ey.sim && reg.resolve(&ex.sim).is_ok_and(|s| s.commutes(ex, ey) && s.commutes(ey, ex));
                if commute {
                    continue;
                }
                let (w, l) = if rank(x) < rank(y) { (x, y) } else { (y, x) };
                let (ew, el) = (unique[w as usize], unique[l as usize]);
                let rule = if ew.1 != el.1 {
                    Rule::Precedence
                } else if ew.0.t != el.0.t {
                    Rule::EarlierTime
                } else {
                    Rule::SmallerId
                };
                beaten[l as usize] = true;
                out.conflicts.push(Conflict { group: group.clone(), loser: el.0.id, winner: ew.0.id, rule });
            }
        }
    }
    out.conflicts.sort();
    for k in 0..n {
        if beaten[k] {
            status[k] = Some(Exclusion::Conflicted);
        }
    }

    for (k, s) in status.into_iter().enumerate() {
        let e = unique[k].0.clone();
        match s {
            None => out.applied.push(e),
            Some(x) => out.excluded.push((e, x)),
        }
    }
    out
}

/// For each event, an ancestor id that is not in the world (the first
/// missing parent in `after` order, else the first parent's), or None.
fn missing_ancestors(unique: &[(&Event, u32)], idx: &FxHashMap<EventId, u32>) -> Vec<Option<EventId>> {
    let n = unique.len();
    let mut done = vec![false; n];
    let mut seen = vec![false; n];
    let mut missing: Vec<Option<EventId>> = vec![None; n];
    let mut stack: Vec<(u32, usize)> = Vec::new();
    for root in 0..n as u32 {
        if seen[root as usize] {
            continue;
        }
        seen[root as usize] = true;
        stack.push((root, 0));
        while let Some(&(v, k)) = stack.last() {
            let after = &unique[v as usize].0.after;
            if k < after.len() {
                stack.last_mut().unwrap().1 += 1;
                if let Some(&p) = idx.get(&after[k])
                    && !seen[p as usize] {
                        seen[p as usize] = true;
                        stack.push((p, 0));
                    }
                continue;
            }
            // All parents finished (ids are content hashes, so there is no cycle).
            let mut m = after.iter().find(|a| !idx.contains_key(a)).copied();
            if m.is_none() {
                m = after.iter().filter_map(|a| idx.get(a)).find_map(|&p| if done[p as usize] { missing[p as usize] } else { None });
            }
            missing[v as usize] = m;
            done[v as usize] = true;
            stack.pop();
        }
    }
    missing
}

/// Every ancestor of `k` present in the world, across replay groups.
fn ancestors(k: u32, unique: &[(&Event, u32)], idx: &FxHashMap<EventId, u32>) -> FxHashSet<u32> {
    let mut set = FxHashSet::default();
    let mut stack = vec![k];
    while let Some(v) = stack.pop() {
        for a in &unique[v as usize].0.after {
            if let Some(&p) = idx.get(a)
                && set.insert(p) {
                    stack.push(p);
                }
        }
    }
    set
}
