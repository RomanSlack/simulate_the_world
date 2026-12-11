//! world-state-0005: Two Trees slice 1, the bench replay-determinism test
//! (`world-state.replay_determinism_pass`) and its negative controls.

use std::path::{Path, PathBuf};
use std::process::Command;
use stw_trees_conifer::GrowthSim;
use stw_world_state::json::Value;
use stw_world_state::toy::ToyWalk;
use stw_world_state::world::replay_clean;
use stw_world_state::{Cache, Event, Inputs, Kind, ReplayError, SimId, SimRegistry, Target, World, bookmark};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/worlds/two-trees")
}

fn reg() -> SimRegistry {
    let mut r = SimRegistry::new();
    r.register(Box::new(GrowthSim));
    r
}

/// (event id, state hash) per target from one `two-trees replay` process.
fn replay_process(threads: usize) -> Vec<(String, String)> {
    let out = Command::new(env!("CARGO_BIN_EXE_two-trees")).args(["replay", "--threads", &threads.to_string()]).output().expect("run two-trees");
    let stdout = String::from_utf8(out.stdout).unwrap();
    eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "replay on {threads} threads failed (hash differs from expect, or error):\n{stdout}");
    stdout
        .lines()
        .map(|l| {
            let v = stw_world_state::json::parse(l).unwrap();
            let m = v.as_obj().unwrap();
            assert_eq!(m["expect_match"], Value::Bool(true));
            (m["event"].as_str().unwrap().to_string(), m["state_hash"].as_str().unwrap().to_string())
        })
        .collect()
}

#[test]
fn replay_determinism_pass() {
    let all = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let one = replay_process(1);
    let many = replay_process(all);
    assert_eq!(one.len(), 2, "two trees");
    assert_eq!(one, many, "state hashes differ between 1 and {all} threads");
    println!("world-state.replay_determinism_pass = 100% (2/2 targets, 1 and {all} threads, two processes, equal to expect)");
}

#[test]
fn negative_controls() {
    let world = World::open(&dir().join("manifest.toml")).unwrap();
    let mut events: Vec<Event> = world.events().to_vec();
    let base = events[0].clone();
    let expect = base.expect_state().unwrap();
    let r = reg();

    // 1. One unit of a parameter changes the hash (salt; years). The expect is
    //    the author's and stays, so the bench would report a mismatch.
    for (k, v) in [("salt", 1), ("years", base.param_int("years").unwrap() - 1)] {
        let mut e = base.clone();
        e.params.insert(k.into(), Value::Int(v));
        e.reseal();
        let w = World::from_events(vec![e.clone()], world.present, world.id()).unwrap();
        let got = w.replay(&r, &Cache::memory(), &e.target, world.present).unwrap().state_hash;
        assert_ne!(got, expect, "{k} changed by one unit must change the state hash");
    }

    // 2. A changed sim version is a version mismatch, not a hash mismatch.
    let mut e = base.clone();
    e.sim = SimId::new("trees-conifer", "growth", 2);
    e.reseal();
    let w = World::from_events(vec![e.clone()], world.present, world.id()).unwrap();
    match replay_clean(&w, &r, w.targets(), 2).pop().unwrap().1 {
        Err(ReplayError::VersionMismatch { requested, registered }) => {
            assert_eq!(requested.version, 2);
            assert_eq!(registered, vec![GrowthSim::sim_id()]);
        }
        other => panic!("expected a version mismatch, got {other:?}"),
    }

    // 3. An orphan is reported and replay still succeeds with the same tree:
    //    a registered event of another simulation on a grown tree.
    let mut r2 = reg();
    r2.register(Box::new(ToyWalk::default()));
    let mut p = stw_world_state::json::Map::new();
    p.insert("limb".into(), Value::Int(17));
    let orphan = Event::new(base.target.clone(), base.t, Kind::BreakLimb, ToyWalk::sim_id(), p, Inputs::hermetic(), vec![base.id], "test");
    events.push(orphan.clone());
    let w = World::from_events(events, world.present, world.id()).unwrap();
    let res = w.replay(&r2, &Cache::memory(), &base.target, world.present).unwrap();
    assert_eq!(res.orphans.len(), 1);
    assert_eq!(res.orphans[0].0, orphan.id);
    assert_eq!(res.state_hash, expect, "the orphan is skipped, the tree is unchanged");
    // 4. Two genesis events on one target conflict (world-state-0006): within one log the
    //    earlier t, then the smaller id, wins; the loser is reported, not applied.
    let mut g2 = base.clone();
    g2.params.insert("salt".into(), Value::Int(7));
    g2.reseal();
    let w = World::from_events(vec![base.clone(), g2.clone()], world.present, world.id()).unwrap();
    assert_eq!((w.events().len(), w.merge.conflicts.len()), (1, 1));
    assert_eq!(w.merge.conflicts[0].winner, base.id.min(g2.id));
}

#[test]
fn world_directory_is_small_and_consistent() {
    let mut bytes = 0;
    for e in std::fs::read_dir(dir()).unwrap() {
        bytes += e.unwrap().metadata().unwrap().len();
    }
    println!("bench/worlds/two-trees: {bytes} B");
    assert!(bytes < 64 * 1024, "world directory {bytes} B exceeds 64 KB");
    let world = World::open(&dir().join("manifest.toml")).unwrap();
    let marks = bookmark::load(&dir().join("bookmarks.jsonl")).unwrap();
    assert_eq!(marks.len(), 2);
    for b in &marks {
        assert_eq!(b.world, Some(world.id()));
        assert!(world.targets().contains(&b.target), "bookmark {} targets a grown tree", b.name);
    }
    for e in world.events() {
        assert!(matches!(e.target, Target::Object(_)));
        assert!(e.canonical_json().len() <= 1024, "hermetic grow <= 1 KB canonical");
        let end = GrowthSim::sim_id();
        assert_eq!(e.sim, end);
    }
    assert_ne!(marks[0].target, marks[1].target);
}
