//! `world-state/toy-walk@1`: a deterministic integer random walk used to
//! test replay, checkpoints, orphans and the worker pool without waiting
//! for a real simulation. Not a world feature.
//!
//! * `grow` (process): params `{years, salt}`; the walk takes one step per
//!   year from the event's `t`.
//! * `break-limb` (instant): params `{limb}`; halves the position. Orphan
//!   if the walk has not started or has taken fewer than `limb + 1` steps
//!   ("limb n exists after n steps").

use crate::event::{Event, Kind, SimId, SimTime, TICKS_PER_YEAR, Target};
use crate::replay::{CostEstimate, Orphan, Sim, State, Summary};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Walk {
    key: u64,
    t0: i64,
    years: u32,
    done: u32,
    pos: i64,
    breaks: u32,
}

/// The toy simulation. `steps` counts simulated steps (measurement only,
/// never read by the simulation).
#[derive(Default)]
pub struct ToyWalk {
    pub steps: AtomicU64,
}

pub fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn key_of(target: &Target, salt: u64) -> u64 {
    target.words().iter().fold(mix64(salt ^ 0x0074_6f79), |h, &w| mix64(h ^ w as u64))
}

const KINDS: [Kind; 2] = [Kind::Grow, Kind::BreakLimb];

impl ToyWalk {
    pub fn sim_id() -> SimId {
        SimId::new("world-state", "toy-walk", 1)
    }
}

impl Sim for ToyWalk {
    fn id(&self) -> SimId {
        ToyWalk::sim_id()
    }
    fn kinds(&self) -> &[Kind] {
        &KINDS
    }
    fn step_ticks(&self) -> i64 {
        TICKS_PER_YEAR
    }
    /// Two grows conflict; two breaks commute unless they break the same
    /// limb; a break commutes with a grow (it applies to whichever walk the
    /// merged history grows, and replay checks that the limb exists: the
    /// spec's "break-limb valid on any tree with that node" declaration).
    fn commutes(&self, a: &Event, b: &Event) -> bool {
        match (a.kind, b.kind) {
            (Kind::BreakLimb, Kind::BreakLimb) => a.param_int("limb") != b.param_int("limb"),
            (Kind::BreakLimb, Kind::Grow) | (Kind::Grow, Kind::BreakLimb) => true,
            _ => false,
        }
    }
    fn validate(&self, ev: &Event) -> Result<CostEstimate, String> {
        match ev.kind {
            Kind::Grow => {
                let y = ev.param_int("years").filter(|y| (1..=10_000).contains(y)).ok_or("years must be 1..=10000")?;
                ev.param_int("salt").filter(|s| *s >= 0).ok_or("salt must be >= 0")?;
                Ok(CostEstimate { cpu_ms: y as u64 / 1000 + 1 })
            }
            Kind::BreakLimb => {
                ev.param_int("limb").filter(|l| *l >= 0).ok_or("limb must be >= 0")?;
                Ok(CostEstimate { cpu_ms: 1 })
            }
            k => Err(format!("{} does not accept {}", self.id(), k.name())),
        }
    }
    fn process_end(&self, ev: &Event) -> SimTime {
        match ev.kind {
            Kind::Grow => SimTime(ev.t.0.saturating_add(ev.param_int("years").unwrap_or(0).saturating_mul(TICKS_PER_YEAR))),
            _ => ev.t,
        }
    }
    fn init(&self, _target: &Target) -> State {
        Box::new(None::<Walk>)
    }
    fn advance(&self, s: &mut State, to: SimTime) {
        let Some(w) = s.downcast_mut::<Option<Walk>>().unwrap() else { return };
        let target = ((to.0 - w.t0).div_euclid(TICKS_PER_YEAR)).clamp(0, w.years as i64) as u32;
        while w.done < target {
            w.pos += (mix64(w.key ^ w.done as u64) % 7) as i64 - 3;
            w.done += 1;
            self.steps.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan> {
        let st = s.downcast_mut::<Option<Walk>>().unwrap();
        match ev.kind {
            Kind::Grow => {
                if st.is_some() {
                    return Err(Orphan("already growing".into()));
                }
                *st = Some(Walk {
                    key: key_of(&ev.target, ev.param_int("salt").unwrap_or(0) as u64),
                    t0: ev.t.0,
                    years: ev.param_int("years").unwrap_or(0) as u32,
                    ..Walk::default()
                });
                Ok(())
            }
            Kind::BreakLimb => {
                let limb = ev.param_int("limb").unwrap_or(0);
                match st {
                    Some(w) if (w.done as i64) > limb => {
                        w.pos /= 2;
                        w.breaks += 1;
                        Ok(())
                    }
                    Some(_) => Err(Orphan(format!("limb {limb} does not exist yet"))),
                    None => Err(Orphan("nothing to break".into())),
                }
            }
            k => Err(Orphan(format!("kind {} not handled", k.name()))),
        }
    }
    fn encode(&self, s: &State) -> Vec<u8> {
        let mut v = Vec::with_capacity(37);
        match s.downcast_ref::<Option<Walk>>().unwrap() {
            None => v.push(0),
            Some(w) => {
                v.push(1);
                v.extend_from_slice(&w.key.to_le_bytes());
                v.extend_from_slice(&w.t0.to_le_bytes());
                v.extend_from_slice(&w.years.to_le_bytes());
                v.extend_from_slice(&w.done.to_le_bytes());
                v.extend_from_slice(&w.pos.to_le_bytes());
                v.extend_from_slice(&w.breaks.to_le_bytes());
            }
        }
        v
    }
    fn decode(&self, _target: &Target, b: &[u8]) -> Result<State, String> {
        match b.first() {
            Some(0) if b.len() == 1 => Ok(Box::new(None::<Walk>)),
            Some(1) if b.len() == 37 => {
                let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
                let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
                Ok(Box::new(Some(Walk {
                    key: u64_at(1),
                    t0: u64_at(9) as i64,
                    years: u32_at(17),
                    done: u32_at(21),
                    pos: u64_at(25) as i64,
                    breaks: u32_at(33),
                })))
            }
            _ => Err("bad toy-walk encoding".into()),
        }
    }
    fn summary(&self, s: &State) -> Summary {
        let w = s.downcast_ref::<Option<Walk>>().unwrap().clone().unwrap_or_default();
        Summary { height_mm: w.pos, crown_radius_mm: w.done as i64, ..Summary::default() }
    }
}

/// A deterministic toy log: `n` objects, each with one `grow` of 20 to 200
/// years and 0 to 3 `break-limb` events (some before the grow or on limbs
/// that do not exist yet, so some are orphans).
pub fn toy_events(n: usize, seed: u64) -> Vec<Event> {
    use crate::event::Inputs;
    use crate::json::{Map, Value};
    use stw_procgen_core::{CellKey, ObjectKey};
    let mut s = seed;
    let mut rnd = move || {
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix64(s)
    };
    let sim = ToyWalk::sim_id();
    let mut out = Vec::new();
    for k in 0..n {
        let cell = CellKey::new((rnd() % 6) as u8, 22, (rnd() >> 42) as u32, (rnd() >> 42) as u32);
        let target = Target::Object(ObjectKey { cell, layer: 7, index: k as u32 });
        let t0 = (rnd() % 1000) as i64 * TICKS_PER_YEAR;
        let years = 20 + (rnd() % 181) as i64;
        let mut p = Map::new();
        p.insert("years".into(), Value::Int(years));
        p.insert("salt".into(), Value::Int((rnd() % 4) as i64));
        let grow = Event::new(target.clone(), SimTime(t0), Kind::Grow, sim.clone(), p, Inputs::hermetic(), vec![], "toy");
        for _ in 0..rnd() % 4 {
            let mut p = Map::new();
            p.insert("limb".into(), Value::Int((rnd() % 150) as i64));
            let t = t0 + ((rnd() % 220) as i64 - 10) * TICKS_PER_YEAR + (rnd() % 1000) as i64;
            out.push(Event::new(target.clone(), SimTime(t), Kind::BreakLimb, sim.clone(), p, Inputs::hermetic(), vec![grow.id], "toy"));
        }
        out.push(grow);
    }
    out
}
