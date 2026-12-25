//! The `Sim` contract, world-time replay, `state_id`/`state_hash` and prefix
//! checkpoints (spec: Event model sections 4 to 6, Determinism rules).
//!
//! Replay of one target: events with `t <= T`, in (t, topological rank, id)
//! order (the caller passes them sorted, see [`crate::World::history`]),
//! `advance(state, t)` before each event, `apply(state, event)` at it,
//! `advance(state, T)` at the end. An event whose precondition fails is an
//! orphan: skipped, recorded, never a panic.
//!
//! Checkpoints: the replay is a fixed plan of advance/apply operations with a
//! checkpoint after every event and every `checkpoint_every` simulation steps
//! (10 years for growth). Each checkpoint has its own `state_id` over the
//! events attempted so far and its quantized time. Before running, the plan
//! is scanned from the end for the latest checkpoint already in the cache,
//! and replay resumes there. Inserting an event earlier in world time
//! changes only the ids of checkpoints after it.

use crate::cache::{Cache, Entry};
use crate::event::{B3, Event, EventId, Kind, SimId, SimTime, StateHash, StateId, Target};
use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// A simulation's in-memory state, owned by the simulation that made it.
pub type State = Box<dyn Any + Send>;

/// Fixed-size published summary of a state (spec: Consistency).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Summary {
    pub height_mm: i64,
    pub crown_radius_mm: i64,
    pub crown_base_mm: i64,
    pub leaf_area_cm2: i64,
    /// min x, min y, min z, max x, max y, max z, millimetres, target-local east-north-up.
    pub bbox_mm: [i64; 6],
    pub layer_slots: [u32; 8],
}

/// Why an event could not be applied at replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostEstimate {
    /// Expected single-core replay time on the reference machine, milliseconds.
    pub cpu_ms: u64,
}

/// A versioned deterministic simulation, implemented by its owning layer.
///
/// Rules (spec, Determinism rules): the whole state is bit-exact on every
/// machine and thread count; integers anywhere, CPU f64 only with + - * /
/// sqrt and versioned helpers; randomness only from integer hashes; no
/// clock, no thread count, no hash-map iteration order in the state.
pub trait Sim: Send + Sync {
    /// `"<layer>/<name>@<N>"`. N covers code, tables, helpers and encoding.
    fn id(&self) -> SimId;
    fn kinds(&self) -> &[Kind];
    /// World-time quantum of `advance`, ticks (one year for growth).
    fn step_ticks(&self) -> i64;
    /// Checkpoint spacing inside long processes, in steps.
    fn checkpoint_every(&self) -> u32 {
        10
    }
    /// Whether two concurrent events on one target commute (merge rule 3).
    fn commutes(&self, a: &Event, b: &Event) -> bool;
    /// Parameter schema and bounds; the cost feeds the manifest's cost cap.
    fn validate(&self, ev: &Event) -> Result<CostEstimate, String>;
    /// Empty state for a target (before its first event).
    fn init(&self, target: &Target) -> State;
    /// End of the process an event starts (`t + years` for `grow`); `t` for
    /// instantaneous kinds. After every started process has ended, `advance`
    /// must not change the state.
    fn process_end(&self, ev: &Event) -> SimTime {
        ev.t
    }
    /// Advance processes to world time `to`, each in whole steps from the event that started it.
    fn advance(&self, s: &mut State, to: SimTime);
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan>;
    /// Canonical, integer-only encoding; `state_hash` = BLAKE3 of it.
    fn encode(&self, s: &State) -> Vec<u8>;
    /// Inverse of `encode` (checkpoints resume from it).
    fn decode(&self, target: &Target, bytes: &[u8]) -> Result<State, String>;
    fn summary(&self, s: &State) -> Summary;
}

/// Registered simulations (no global mutable state: the engine owns one).
#[derive(Default)]
pub struct SimRegistry {
    sims: Vec<Box<dyn Sim>>,
}

impl SimRegistry {
    pub fn new() -> SimRegistry {
        SimRegistry::default()
    }
    pub fn register(&mut self, sim: Box<dyn Sim>) {
        let id = sim.id();
        assert!(self.sims.iter().all(|s| s.id() != id), "{id} registered twice");
        self.sims.push(sim);
    }
    /// Exact version, or a version mismatch / unknown simulation error.
    pub fn resolve(&self, id: &SimId) -> Result<&dyn Sim, ReplayError> {
        if let Some(s) = self.sims.iter().find(|s| s.id() == *id) {
            return Ok(s.as_ref());
        }
        let family: Vec<SimId> = self.sims.iter().map(|s| s.id()).filter(|s| s.family() == id.family()).collect();
        if family.is_empty() {
            Err(ReplayError::UnknownSim(id.clone()))
        } else {
            Err(ReplayError::VersionMismatch { requested: id.clone(), registered: family })
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// No event with `t <= T` on this target.
    EmptyHistory,
    UnknownSim(SimId),
    /// The family is registered, but not this version (a saved world needs an old frozen module).
    VersionMismatch { requested: SimId, registered: Vec<SimId> },
    /// Parameters rejected by the simulation's validation.
    Invalid { event: EventId, msg: String },
    Decode(String),
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplayError::EmptyHistory => write!(f, "no events at or before the requested time"),
            ReplayError::UnknownSim(s) => write!(f, "unknown simulation {s}"),
            ReplayError::VersionMismatch { requested, registered } => {
                let r: Vec<String> = registered.iter().map(|s| s.to_string()).collect();
                write!(f, "version mismatch: event needs {requested}, registered: {}", r.join(", "))
            }
            ReplayError::Invalid { event, msg } => write!(f, "event {event} invalid: {msg}"),
            ReplayError::Decode(m) => write!(f, "checkpoint decode failed: {m}"),
        }
    }
}

impl std::error::Error for ReplayError {}

#[derive(Clone, Debug)]
pub struct ReplayResult {
    pub state_id: StateId,
    pub state_hash: StateHash,
    /// Canonical state encoding.
    pub bytes: Arc<Vec<u8>>,
    pub summary: Summary,
    /// Skipped events with the reason, in replay order.
    pub orphans: Vec<(EventId, String)>,
    /// Number of checkpoints in the plan, and the one replay resumed from (None = from scratch).
    pub plan_checkpoints: usize,
    pub resumed_from: Option<usize>,
    /// Simulation steps the engine asked for (from the resume point).
    pub steps: u64,
}

enum Op {
    Advance(SimTime),
    Apply(usize),
    /// Store the state under this id; `applied` events attempted so far.
    Checkpoint(StateId),
}

/// `state_id = BLAKE3("stw.state/1" || target words || attempted event ids || T)`, T clamped to
/// the end of the last started process and quantized to the last step any process took.
/// No live dependencies yet: every registered simulation is hermetic.
pub fn state_id(target: &Target, ids: &[EventId], tq: SimTime) -> StateId {
    let mut h = blake3::Hasher::new();
    h.update(b"stw.state/1");
    for w in target.words() {
        h.update(&w.to_le_bytes());
    }
    h.update(&(ids.len() as u64).to_le_bytes());
    for id in ids {
        h.update(&id.0);
    }
    h.update(&tq.0.to_le_bytes());
    B3(*h.finalize().as_bytes())
}

pub struct Replayer<'a> {
    pub reg: &'a SimRegistry,
    pub cache: &'a Cache,
}

impl Replayer<'_> {
    /// State of `target` at world time `to` from its merged history (replay order).
    pub fn replay(&self, target: &Target, history: &[&Event], to: SimTime) -> Result<ReplayResult, ReplayError> {
        let events: Vec<&Event> = history.iter().copied().filter(|e| e.t <= to).collect();
        let first = events.first().ok_or(ReplayError::EmptyHistory)?;
        let sim = self.reg.resolve(&first.sim)?;
        for e in &events {
            // Every event must name a registered version: a missing one is reported, not orphaned.
            self.reg.resolve(&e.sim)?;
            // Also bounds every time difference below: all events lie between this one and `to`.
            if to.0.checked_sub(e.t.0).is_none() {
                return Err(ReplayError::Invalid { event: e.id, msg: format!("starts too long before the requested time {} for i64 ticks", to.0) });
            }
            if e.sim == first.sim {
                sim.validate(e).map_err(|msg| ReplayError::Invalid { event: e.id, msg })?;
            }
        }
        let step = sim.step_ticks();
        assert!(step > 0);
        let t0 = first.t.0;
        let q = |t: i64| SimTime(t0 + (t - t0).div_euclid(step) * step);
        let every = step * sim.checkpoint_every().max(1) as i64;
        // The time in a state id: the last step any process of the first `n` events took at or
        // before `t`. Each process steps on its own grid, so the first event's grid alone gave
        // two different states one id, and the cache returned whichever was viewed first.
        let last_step = |n: usize, t: i64| {
            let started = events[..n].iter().filter(|e| sim.process_end(e) > e.t);
            let grids = started.map(|e| e.t.0 + (t - e.t.0).div_euclid(step) * step);
            SimTime(grids.fold(q(t).0, i64::max))
        };
        let ids: Vec<EventId> = events.iter().map(|e| e.id).collect();

        // The plan. `horizon` is the end of every process started so far: past
        // it the state is frozen (a Sim contract), so checkpoints stop there
        // and state ids clamp their time to it (a tree grown to 80 has one
        // state id for every later view time).
        let mut ops = Vec::new();
        let mut cur = t0;
        let mut horizon = t0;
        let boundaries = |cur: i64, upto: i64, applied: usize, ops: &mut Vec<Op>| {
            let mut m = (cur - t0).div_euclid(every) + 1;
            while let Some(b) = m.checked_mul(every).and_then(|d| t0.checked_add(d)).filter(|b| *b <= upto) {
                ops.push(Op::Advance(SimTime(b)));
                ops.push(Op::Checkpoint(state_id(target, &ids[..applied], last_step(applied, b))));
                m += 1;
            }
        };
        for (n, e) in events.iter().enumerate() {
            boundaries(cur, e.t.0.min(horizon), n, &mut ops);
            cur = cur.max(e.t.0);
            ops.push(Op::Advance(SimTime(cur)));
            ops.push(Op::Apply(n));
            horizon = horizon.max(sim.process_end(e).0).max(cur);
            ops.push(Op::Checkpoint(state_id(target, &ids[..=n], last_step(n + 1, cur))));
        }
        boundaries(cur, to.0.min(horizon), events.len(), &mut ops);
        ops.push(Op::Advance(to));
        let final_id = state_id(target, &ids, last_step(ids.len(), to.0.min(horizon)));
        ops.push(Op::Checkpoint(final_id));
        let plan_checkpoints = ops.iter().filter(|o| matches!(o, Op::Checkpoint(_))).count();

        // Resume from the latest cached checkpoint.
        let mut start = 0;
        let mut resumed_from = None;
        let mut state = None;
        let mut orphans = Vec::new();
        let mut k = plan_checkpoints;
        for (pos, op) in ops.iter().enumerate().rev() {
            if let Op::Checkpoint(id) = op {
                k -= 1;
                if let Some(entry) = self.cache.get(id) {
                    if pos == ops.len() - 1 {
                        // The requested state itself is cached.
                        let s = sim.decode(target, &entry.bytes).map_err(ReplayError::Decode)?;
                        return Ok(ReplayResult {
                            state_id: final_id,
                            state_hash: entry.state_hash,
                            summary: sim.summary(&s),
                            bytes: entry.bytes.clone(),
                            orphans: entry.orphans.clone(),
                            plan_checkpoints,
                            resumed_from: Some(k),
                            steps: 0,
                        });
                    }
                    state = Some(sim.decode(target, &entry.bytes).map_err(ReplayError::Decode)?);
                    orphans = entry.orphans.clone();
                    start = pos + 1;
                    resumed_from = Some(k);
                    break;
                }
            }
        }
        let mut cur_t = if start == 0 { None } else { ops[..start].iter().rev().find_map(|o| if let Op::Advance(t) = o { Some(t.0) } else { None }) };
        let mut state = state.unwrap_or_else(|| sim.init(target));

        let mut steps = 0u64;
        let mut last = None;
        for op in &ops[start..] {
            match op {
                Op::Advance(t) => {
                    let from = q(cur_t.unwrap_or(t0)).0;
                    let to_q = q(t.0).0;
                    if to_q > from {
                        steps += ((to_q - from) / step) as u64;
                    }
                    sim.advance(&mut state, *t);
                    cur_t = Some(cur_t.map_or(t.0, |c| c.max(t.0)));
                }
                Op::Apply(n) => {
                    let e = events[*n];
                    let r = if e.sim == first.sim {
                        sim.apply(&mut state, e)
                    } else {
                        Err(Orphan(format!("{} events are not applied by {}", e.sim, first.sim)))
                    };
                    if let Err(Orphan(why)) = r {
                        orphans.push((e.id, why));
                    }
                }
                Op::Checkpoint(id) => {
                    let bytes = Arc::new(sim.encode(&state));
                    let hash = B3::of(&bytes);
                    self.cache.put(*id, Entry { state_hash: hash, sim: first.sim.to_string(), orphans: orphans.clone(), bytes: bytes.clone() });
                    last = Some((hash, bytes));
                }
            }
        }
        let (state_hash, bytes) = last.expect("plan ends with a checkpoint");
        Ok(ReplayResult {
            state_id: final_id,
            state_hash,
            bytes,
            summary: sim.summary(&state),
            orphans,
            plan_checkpoints,
            resumed_from,
            steps,
        })
    }
}
