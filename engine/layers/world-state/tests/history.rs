//! The state at a date must not depend on which dates were asked for before, on which log line
//! came first, or on a hash's sort order (found by audit-worldstate, 2026-12-24).

use stw_procgen_core::{CellKey, ObjectKey};
use stw_world_state::json::{self, Map, Value};
use stw_world_state::replay::CostEstimate;
use stw_world_state::toy::ToyWalk;
use stw_world_state::{
    AnyKey, B3, Cache, Event, EventId, Inputs, Kind, Orphan, ReplayError, Sim, SimId, SimRegistry, SimTime, State, Summary, TICKS_PER_YEAR, Target, World,
};

const Y: i64 = TICKS_PER_YEAR;

fn reg() -> SimRegistry {
    let mut r = SimRegistry::new();
    r.register(Box::new(ToyWalk::default()));
    r
}

fn obj(index: u32) -> Target {
    Target::Object(ObjectKey { cell: CellKey::new(4, 22, 123_456, 1_086_000), layer: 7, index })
}

fn event(target: &Target, t: i64, kind: Kind, p: &[(&str, i64)], after: Vec<EventId>) -> Event {
    let p: Map = p.iter().map(|(k, v)| (k.to_string(), Value::Int(*v))).collect();
    Event::new(target.clone(), SimTime(t), kind, ToyWalk::sim_id(), p, Inputs::hermetic(), after, "t")
}

fn grow(target: &Target, t: i64, years: i64, salt: i64, after: Vec<EventId>) -> Event {
    event(target, t, Kind::Grow, &[("years", years), ("salt", salt)], after)
}

fn world(events: Vec<Event>, reg: &SimRegistry) -> World {
    World::from_events_with(events, SimTime(0), B3::default(), reg).unwrap()
}

/// A walk counts its years from its own `grow`; an event half a year before it (here a break
/// with nothing to break) must not make two different ages share one cached state.
#[test]
fn a_date_gives_one_state_forwards_backwards_and_by_a_jump() {
    let reg = reg();
    let g = grow(&obj(1), 0, 30, 0, vec![]);
    let early = event(&obj(1), -Y / 2, Kind::BreakLimb, &[("limb", 0)], vec![]);
    let w = world(vec![g, early], &reg);
    let dates: Vec<SimTime> = (0..140).map(|k| SimTime(k * Y / 4 + 7)).collect();
    let jump: Vec<B3> = dates.iter().map(|&t| w.replay(&reg, &Cache::memory(), &obj(1), t).unwrap().state_hash).collect();
    let (fwd, back) = (Cache::memory(), Cache::memory());
    for (k, &t) in dates.iter().enumerate() {
        assert_eq!(w.replay(&reg, &fwd, &obj(1), t).unwrap().state_hash, jump[k], "forwards, quarter {k}");
    }
    for (k, &t) in dates.iter().enumerate().rev() {
        assert_eq!(w.replay(&reg, &back, &obj(1), t).unwrap().state_hash, jump[k], "backwards, quarter {k}");
    }
}

/// At one instant, cause comes before effect, also when the link between them runs through an
/// event on another object.
#[test]
fn cause_replays_before_effect_at_one_instant() {
    let reg = reg();
    for salt in 0..16 {
        let a = grow(&obj(1), 0, 30, salt, vec![]);
        let other = grow(&obj(2), 0, 30, salt, vec![a.id]);
        let b = grow(&obj(1), 0, 40, salt, vec![other.id]);
        let w = world(vec![a.clone(), other, b.clone()], &reg);
        let ids: Vec<EventId> = w.history(&obj(1)).iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![a.id, b.id], "salt {salt}");
        let key = AnyKey::Object(*obj(1).object().unwrap());
        let own: Vec<EventId> = w.view(key, SimTime(0)).own.iter().map(|e| e.id).collect();
        assert_eq!(own, ids, "the generator's view, salt {salt}");
    }
}

/// Two events on one cell reach the generator in world time order, not in the order of their ids.
#[test]
fn inherited_events_come_in_time_order() {
    let reg = SimRegistry::new();
    let cell = CellKey::new(4, 13, 241, 2122);
    for n in 0..16 {
        let ev = |t: i64, after| Event::new(Target::Cell(cell), SimTime(t), Kind::Erode, SimId::new("terrain", "erosion", 1), Map::from([("n".to_string(), Value::Int(n))]), Inputs::hermetic(), after, "t");
        let first = ev(0, vec![]);
        let second = ev(Y, vec![first.id]);
        let w = world(vec![first.clone(), second.clone()], &reg);
        let below = AnyKey::Cell(CellKey::new(4, 14, 482, 4244));
        let ids: Vec<EventId> = w.view(below, SimTime(2 * Y)).inherited.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![first.id, second.id], "n {n}");
    }
}

/// `toy-walk` under another version number: same family, different simulation.
struct Toy2(ToyWalk);
impl Sim for Toy2 {
    fn id(&self) -> SimId {
        SimId::new("world-state", "toy-walk", 2)
    }
    fn kinds(&self) -> &[Kind] {
        self.0.kinds()
    }
    fn step_ticks(&self) -> i64 {
        self.0.step_ticks()
    }
    fn commutes(&self, a: &Event, b: &Event) -> bool {
        self.0.commutes(a, b)
    }
    fn validate(&self, ev: &Event) -> Result<CostEstimate, String> {
        self.0.validate(ev)
    }
    fn init(&self, t: &Target) -> State {
        self.0.init(t)
    }
    fn advance(&self, s: &mut State, to: SimTime) {
        self.0.advance(s, to)
    }
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan> {
        self.0.apply(s, ev)
    }
    fn encode(&self, s: &State) -> Vec<u8> {
        self.0.encode(s)
    }
    fn decode(&self, t: &Target, b: &[u8]) -> Result<State, String> {
        self.0.decode(t, b)
    }
    fn summary(&self, s: &State) -> Summary {
        self.0.summary(s)
    }
}

/// A limb number means another limb under another version, so an event of `@2` is reported, not
/// applied to a tree grown by `@1`.
#[test]
fn an_event_of_another_version_is_an_orphan() {
    let mut reg = reg();
    reg.register(Box::new(Toy2(ToyWalk::default())));
    let g = grow(&obj(1), 0, 30, 0, vec![]);
    let mut b = event(&obj(1), 10 * Y, Kind::BreakLimb, &[("limb", 3)], vec![g.id]);
    b.sim.version = 2;
    b.reseal();
    let w = world(vec![g, b.clone()], &reg);
    let r = w.replay(&reg, &Cache::memory(), &obj(1), SimTime(30 * Y)).unwrap();
    assert_eq!(r.orphans.iter().map(|o| o.0).collect::<Vec<_>>(), vec![b.id]);
}

/// World time is any i64, so a log can hold an event further back than i64 ticks can span.
#[test]
fn an_event_out_of_reach_of_the_date_is_an_error_not_an_overflow() {
    let reg = reg();
    let far = grow(&obj(1), i64::MIN, 30, 0, vec![]);
    let r = world(vec![far.clone()], &reg).replay(&reg, &Cache::memory(), &obj(1), SimTime(0));
    assert!(matches!(&r, Err(ReplayError::Invalid { event, .. }) if *event == far.id), "{r:?}");
    let last = grow(&obj(1), i64::MAX - 5 * Y, 30, 0, vec![]);
    world(vec![last], &reg).replay(&reg, &Cache::memory(), &obj(1), SimTime(i64::MAX)).unwrap();
}

/// `\u` takes four hex digits; Rust's number parser would also take a sign.
#[test]
fn unicode_escapes_are_four_hex_digits() {
    assert_eq!(json::parse("\"\\u0041\"").unwrap(), Value::str("A"));
    assert!(json::parse("\"\\u+041\"").is_err());
}
