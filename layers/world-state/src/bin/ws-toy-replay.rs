//! Replay the toy log on N pool workers and print one line per target:
//! `<target words hex> <state_hash> <orphans>`, sorted. The determinism test
//! runs this binary twice (1 and 16 workers) and compares the output.
//! `ws-toy-replay [--workers N] [--targets N]`

use std::sync::Arc;
use stw_world_state::toy::{ToyWalk, toy_events};
use stw_world_state::{B3, Cache, ReplayPool, SimRegistry, SimTime, Tier, World};

fn arg(name: &str, default: usize) -> usize {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|p| a.get(p + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() {
    let workers = arg("--workers", 2);
    let n = arg("--targets", 400);
    let mut reg = SimRegistry::new();
    reg.register(Box::new(ToyWalk::default()));
    let world = Arc::new(World::from_events_with(toy_events(n, 0x70a5), SimTime(i64::MAX / 2), B3::default(), &reg).unwrap());
    let pool = ReplayPool::new(world.clone(), Arc::new(reg), Arc::new(Cache::memory()), workers);
    for t in world.targets() {
        pool.request(t.clone(), world.present, Tier::P1);
    }
    pool.wait_idle();
    let mut lines: Vec<String> = pool
        .poll()
        .into_iter()
        .map(|r| {
            let words: String = r.target.words().iter().map(|w| format!("{w:08x}")).collect();
            let res = r.result.expect("toy replay");
            format!("{words} {} {}", res.state_hash, res.orphans.len())
        })
        .collect();
    lines.sort();
    assert_eq!(lines.len(), world.targets().len());
    for l in lines {
        println!("{l}");
    }
}
