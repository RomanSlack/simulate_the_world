//! world-state.index_query_ns_p99: `subtree_flags` at 10^6 events.
//! `cargo run --release -p stw-world-state --example index_bench [-- --quick]`
//!
//! Events: 99% object targets anchored at random points on all six faces,
//! 1% region cells at levels 8 to 19. Queries: random keys at levels 0 to 32
//! (half derived from event anchors, so about half hit). Each query is timed
//! alone with `Instant`; the timer's own cost (measured on empty pairs) is
//! reported separately and NOT subtracted, so the percentiles are an upper bound.

use std::time::Instant;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_world_state::json::{Map, Value};
use stw_world_state::{AddressIndex, Event, Inputs, Kind, SimId, SimTime, Target};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn pct(v: &mut [u64], p: f64) -> u64 {
    v.sort_unstable();
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    // Spec: region events are few. Default 1% of events (10^4 regions on 12
    // levels) is a stress case; --region-per-mille 0 measures points only.
    let args: Vec<String> = std::env::args().collect();
    let region_pm: u64 = args.iter().position(|a| a == "--region-per-mille").and_then(|p| args.get(p + 1)).and_then(|v| v.parse().ok()).unwrap_or(10);
    let n_events = 1_000_000;
    let n_queries = if quick { 200_000 } else { 2_000_000 };
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut rng = Rng(42);
    let sim = SimId::new("world-state", "toy-walk", 1);
    let t0 = Instant::now();
    let mut leaves = Vec::with_capacity(n_events);
    let events: Vec<Event> = (0..n_events)
        .map(|_| {
            let face = (rng.next() % 6) as u8;
            if rng.next() % 1000 < region_pm {
                let l = 8 + (rng.next() % 12) as u8;
                let m = (1u64 << l) - 1;
                let c = CellKey::new(face, l, (rng.next() & m) as u32, (rng.next() & m) as u32);
                return Event::new(Target::Region(vec![c]), SimTime(0), Kind::Erode, sim.clone(), Map::new(), Inputs::hermetic(), vec![], "b");
            }
            let (i, j) = (rng.next() as u32, rng.next() as u32);
            leaves.push(CellKey::new(face, 32, i, j));
            let cell = CellKey::new(face, 22, i >> 10, j >> 10);
            let mut inputs = Inputs::hermetic();
            inputs.fields.insert("anchor".into(), Value::Arr(vec![Value::Int(face as i64), Value::str(i.to_string()), Value::str(j.to_string())]));
            Event::new(Target::Object(ObjectKey { cell, layer: 27, index: 0 }), SimTime(0), Kind::Grow, sim.clone(), Map::new(), inputs, vec![], "b")
        })
        .collect();
    let t_events = t0.elapsed();
    let t1 = Instant::now();
    let ix = AddressIndex::build(&events);
    let t_build = t1.elapsed();
    drop(events);

    let queries: Vec<CellKey> = (0..n_queries)
        .map(|k| {
            let l = (rng.next() % 33) as u8;
            if k % 2 == 0 {
                let leaf = leaves[(rng.next() % leaves.len() as u64) as usize];
                let sh = 32 - l as u32;
                CellKey::new(leaf.face, l, leaf.i.checked_shr(sh).unwrap_or(0), leaf.j.checked_shr(sh).unwrap_or(0))
            } else {
                let m = (1u64 << l) - 1;
                CellKey::new((rng.next() % 6) as u8, l, (rng.next() & m) as u32, (rng.next() & m) as u32)
            }
        })
        .collect();

    // Warm up, then time each query alone.
    for q in queries.iter().take(100_000) {
        std::hint::black_box(ix.subtree_flags(*q));
    }
    let mut ns = Vec::with_capacity(n_queries);
    let mut empty = Vec::with_capacity(n_queries);
    let mut hits = 0u64;
    for q in &queries {
        let a = Instant::now();
        let f = ix.subtree_flags(std::hint::black_box(*q));
        let d = a.elapsed();
        hits += !f.is_empty() as u64;
        ns.push(d.as_nanos() as u64);
        let a = Instant::now();
        let d = std::hint::black_box(a).elapsed();
        empty.push(d.as_nanos() as u64);
    }
    let tb = Instant::now();
    for q in &queries {
        std::hint::black_box(ix.subtree_flags(std::hint::black_box(*q)));
    }
    let mean_batch = tb.elapsed().as_nanos() as f64 / n_queries as f64;
    let (p50, p99, p999) = (pct(&mut ns, 0.5), pct(&mut ns, 0.99), pct(&mut ns, 0.999));
    let timer_p50 = pct(&mut empty, 0.5);
    println!("region events: {region_pm} per mille");
    println!("events {n_events} (made in {:.1} s), index build {:.0} ms", t_events.as_secs_f64(), t_build.as_secs_f64() * 1e3);
    println!("queries {n_queries}, hits {:.1}%", 100.0 * hits as f64 / n_queries as f64);
    println!("per-query ns (timer included): p50 {p50}, p99 {p99}, p99.9 {p999}; timer alone p50 {timer_p50} ns; untimed batch mean {mean_batch:.1} ns");
    println!("loadavg: {}", load.trim());
    println!(
        "{{\"metric\":\"world-state.index_query_ns_p99\",\"value\":{p99},\"p50\":{p50},\"batch_mean_ns\":{mean_batch:.1},\"timer_ns\":{timer_p50},\"events\":{n_events},\"region_per_mille\":{region_pm},\"loadavg\":\"{}\"}}",
        load.split_whitespace().take(3).collect::<Vec<_>>().join(" ")
    );
}
