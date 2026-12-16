//! world-state-0004: replay in world time, checkpoints, orphans, disk cache, worker pool.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_world_state::json::{Map, Value};
use stw_world_state::toy::{ToyWalk, toy_events};
use stw_world_state::{B3, Cache, Event, Inputs, Kind, ReplayError, ReplayPool, SimId, SimRegistry, SimTime, TICKS_PER_YEAR, Target, Tier, World};

fn toy_run(workers: usize) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ws-toy-replay")).args(["--workers", &workers.to_string()]).output().expect("run ws-toy-replay");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn toy_log_identical_on_1_and_16_workers_in_two_processes() {
    let a = toy_run(1);
    let b = toy_run(16);
    assert_eq!(a.lines().count(), 400);
    assert_eq!(a, b, "state hashes differ between 1 and 16 workers");
    let orphans: usize = a.lines().map(|l| l.rsplit(' ').next().unwrap().parse::<usize>().unwrap()).sum();
    println!("400 toy targets identical on 1 and 16 workers; {orphans} orphans reported in each");
    assert!(orphans > 0, "the toy log exercises orphans");
}

fn reg_with(toy: ToyWalk) -> (SimRegistry, Arc<ToyWalk>) {
    // The registry owns a box; keep a second handle for the step counter.
    let toy = Arc::new(toy);
    struct Shared(Arc<ToyWalk>);
    impl stw_world_state::Sim for Shared {
        fn id(&self) -> SimId {
            self.0.id()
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
        fn validate(&self, ev: &Event) -> Result<stw_world_state::replay::CostEstimate, String> {
            self.0.validate(ev)
        }
        fn process_end(&self, ev: &Event) -> SimTime {
            self.0.process_end(ev)
        }
        fn init(&self, t: &Target) -> stw_world_state::State {
            self.0.init(t)
        }
        fn advance(&self, s: &mut stw_world_state::State, to: SimTime) {
            self.0.advance(s, to)
        }
        fn apply(&self, s: &mut stw_world_state::State, ev: &Event) -> Result<(), stw_world_state::Orphan> {
            self.0.apply(s, ev)
        }
        fn encode(&self, s: &stw_world_state::State) -> Vec<u8> {
            self.0.encode(s)
        }
        fn decode(&self, t: &Target, b: &[u8]) -> Result<stw_world_state::State, String> {
            self.0.decode(t, b)
        }
        fn summary(&self, s: &stw_world_state::State) -> stw_world_state::Summary {
            self.0.summary(s)
        }
    }
    let mut reg = SimRegistry::new();
    reg.register(Box::new(Shared(toy.clone())));
    (reg, toy)
}



fn target() -> Target {
    Target::Object(ObjectKey { cell: CellKey::new(4, 22, 123_456, 1_086_000), layer: 7, index: 3 })
}

fn grow(years: i64, salt: i64) -> Event {
    let mut p = Map::new();
    p.insert("years".into(), Value::Int(years));
    p.insert("salt".into(), Value::Int(salt));
    Event::new(target(), SimTime(0), Kind::Grow, ToyWalk::sim_id(), p, Inputs::hermetic(), vec![], "t")
}

fn brk(year_ticks: i64, limb: i64, after: &Event) -> Event {
    let mut p = Map::new();
    p.insert("limb".into(), Value::Int(limb));
    Event::new(target(), SimTime(year_ticks), Kind::BreakLimb, ToyWalk::sim_id(), p, Inputs::hermetic(), vec![after.id], "t")
}

#[test]
fn inserting_an_earlier_event_replays_from_the_nearest_checkpoint() {
    let (reg, toy) = reg_with(ToyWalk::default());
    let cache = Cache::memory();
    let g = grow(80, 0);
    let present = SimTime(80 * TICKS_PER_YEAR);
    let w1 = World::from_events(vec![g.clone()], present, B3::default()).unwrap();
    let r1 = w1.replay(&reg, &cache, &target(), present).unwrap();
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 80);
    assert_eq!(r1.resumed_from, None);

    // A break at year 52.5, recorded after the tree was grown to 80.
    let b = brk(52 * TICKS_PER_YEAR + TICKS_PER_YEAR / 2, 30, &g);
    let w2 = World::from_events(vec![g.clone(), b.clone()], present, B3::default()).unwrap();
    let r2 = w2.replay(&reg, &cache, &target(), present).unwrap();
    // Nearest checkpoint at or before year 52 is the 10-year boundary at year 50.
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 30, "2 steps to year 52, then 28 to 80");
    assert!(r2.resumed_from.is_some());
    assert_ne!(r2.state_hash, r1.state_hash);

    // Same result as a replay from scratch.
    let fresh = Cache::memory();
    let r3 = w2.replay(&reg, &fresh, &target(), present).unwrap();
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 80);
    assert_eq!(r3.state_hash, r2.state_hash);
    assert_eq!(r3.state_id, r2.state_id);

    // Asking again costs nothing; appending a later event replays only the new segment.
    let r4 = w2.replay(&reg, &cache, &target(), present).unwrap();
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 0);
    assert_eq!(r4.state_hash, r2.state_hash);
    let later = SimTime(120 * TICKS_PER_YEAR);
    let g2 = grow(120, 0);
    let w5 = World::from_events(vec![g2.clone()], later, B3::default()).unwrap();
    w5.replay(&reg, &cache, &target(), SimTime(100 * TICKS_PER_YEAR)).unwrap();
    toy.steps.swap(0, Ordering::SeqCst);
    w5.replay(&reg, &cache, &target(), later).unwrap();
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 20, "100 -> 120 from the year-100 checkpoint");
}

#[test]
fn orphans_are_skipped_and_reported() {
    let (reg, _) = reg_with(ToyWalk::default());
    let g = grow(40, 1);
    let early = brk(-TICKS_PER_YEAR, 0, &g); // before the walk exists
    let missing = brk(10 * TICKS_PER_YEAR, 25, &g); // limb 25 does not exist at year 10
    let ok = brk(30 * TICKS_PER_YEAR, 5, &g);
    let present = SimTime(40 * TICKS_PER_YEAR);
    let w = World::from_events_with(vec![ok.clone(), missing.clone(), g.clone(), early.clone()], present, B3::default(), &reg).unwrap();
    let r = w.replay(&reg, &Cache::memory(), &target(), present).unwrap();
    let ids: Vec<B3> = r.orphans.iter().map(|o| o.0).collect();
    assert_eq!(ids, vec![early.id, missing.id]);
    println!("orphans: {:?}", r.orphans.iter().map(|o| &o.1).collect::<Vec<_>>());
    // The orphan-free history without them gives a different state (the valid break applied).
    let w2 = World::from_events(vec![g.clone()], present, B3::default()).unwrap();
    assert_ne!(w2.replay(&reg, &Cache::memory(), &target(), present).unwrap().state_hash, r.state_hash);
}

#[test]
fn version_mismatch_and_unknown_sim_are_errors_not_hashes() {
    let (reg, _) = reg_with(ToyWalk::default());
    let mut g = grow(10, 0);
    g.sim = SimId::new("world-state", "toy-walk", 2);
    g.reseal();
    let w = World::from_events(vec![g], SimTime(i64::MAX / 2), B3::default()).unwrap();
    match w.replay(&reg, &Cache::memory(), &target(), w.present) {
        Err(ReplayError::VersionMismatch { requested, registered }) => {
            assert_eq!(requested.version, 2);
            assert_eq!(registered, vec![ToyWalk::sim_id()]);
        }
        other => panic!("expected a version mismatch, got {other:?}"),
    }
    let mut g = grow(10, 0);
    g.sim = SimId::new("terrain", "erosion", 1);
    g.reseal();
    let w = World::from_events(vec![g], SimTime(i64::MAX / 2), B3::default()).unwrap();
    assert!(matches!(w.replay(&reg, &Cache::memory(), &target(), w.present), Err(ReplayError::UnknownSim(_))));
}

#[test]
fn disk_cache_round_trip_and_corruption() {
    let dir = std::env::temp_dir().join(format!("stw-ws-cache-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (reg, toy) = reg_with(ToyWalk::default());
    let g = grow(60, 2);
    let present = SimTime(60 * TICKS_PER_YEAR);
    let w = World::from_events(vec![g], present, B3::default()).unwrap();
    let r1 = w.replay(&reg, &Cache::at(&dir), &target(), present).unwrap();
    toy.steps.swap(0, Ordering::SeqCst);
    // A new process would have an empty memory tier: load from disk, no steps.
    let c2 = Cache::at(&dir);
    let r2 = w.replay(&reg, &c2, &target(), present).unwrap();
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 0);
    assert_eq!(r2.state_hash, r1.state_hash);
    assert_eq!(c2.hits_disk.load(Ordering::SeqCst), 1);
    // Corrupt the final file: it is a miss, and replay resumes from the year-50 checkpoint.
    let p = Cache::path_of(&dir, &r1.state_id);
    let mut b = std::fs::read(&p).unwrap();
    let n = b.len();
    b[n - 3] ^= 0xff;
    std::fs::write(&p, b).unwrap();
    let r3 = w.replay(&reg, &Cache::at(&dir), &target(), present).unwrap();
    assert_eq!(r3.state_hash, r1.state_hash);
    assert_eq!(toy.steps.swap(0, Ordering::SeqCst), 10);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pool_runs_off_the_calling_thread_in_priority_order() {
    let mut reg = SimRegistry::new();
    reg.register(Box::new(ToyWalk::default()));
    let world = Arc::new(World::from_events_with(toy_events(60, 9), SimTime(i64::MAX / 2), B3::default(), &reg).unwrap());
    let reg = Arc::new(reg);
    let jobs = || world.targets().iter().enumerate().map(|(k, t)| (t.clone(), world.present, [Tier::P1, Tier::P2, Tier::P0][k % 3]));
    let me = std::thread::current().id();

    // Default pool: 2 workers, never the calling thread.
    let pool = ReplayPool::new(world.clone(), reg.clone(), Arc::new(Cache::memory()), stw_world_state::pool::DEFAULT_WORKERS);
    assert_eq!(pool.workers(), 2);
    pool.request_many(jobs());
    pool.wait_idle();
    let ready = pool.poll();
    assert_eq!(ready.len(), 60);
    assert!(ready.iter().all(|r| r.worker != me && r.result.is_ok()));
    assert!(pool.poll().is_empty());

    // Priority: with one worker and one batch, completion order is pop order,
    // P0 then P2 then P1. (With 2 workers, completion order also depends on
    // job length, and enqueuing one by one let workers drain the queue as it
    // filled: both made an order check flaky at load average 50.)
    let pool = ReplayPool::new(world.clone(), reg, Arc::new(Cache::memory()), 1);
    pool.request_many(jobs());
    pool.wait_idle();
    let tiers: Vec<Tier> = pool.poll().iter().map(|r| r.tier).collect();
    let expect: Vec<Tier> = [Tier::P0, Tier::P2, Tier::P1].iter().flat_map(|&t| std::iter::repeat_n(t, 20)).collect();
    assert_eq!(tiers, expect);
}
