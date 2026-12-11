//! Replay worker pool with priority tiers (spec: Event model section 9).
//!
//! Workers are their own OS threads; the caller (the render or main thread)
//! only enqueues with [`ReplayPool::request`] and drains with
//! [`ReplayPool::poll`], both a mutex and a vector push or swap. Order:
//! P0 (pinned, needed before the first frame), then P2 (approaching the
//! camera, front of the queue), then P1 (edited, background); FIFO within a
//! tier. The spec lists P2 as "front of the queue"; P0 still goes first
//! because world load blocks on it.

use crate::cache::Cache;
use crate::event::{SimTime, Target};
use crate::replay::{ReplayError, ReplayResult, SimRegistry};
use crate::world::World;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{JoinHandle, ThreadId};

/// Workers while flying: 2 of 16 logical cores (spec: Budgets).
pub const DEFAULT_WORKERS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tier {
    P0,
    P1,
    P2,
}

impl Tier {
    fn urgency(self) -> u8 {
        match self {
            Tier::P0 => 2,
            Tier::P2 => 1,
            Tier::P1 => 0,
        }
    }
}

struct Job {
    tier: Tier,
    seq: u64,
    target: Target,
    t: SimTime,
}

impl PartialEq for Job {
    fn eq(&self, o: &Job) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Job {}
impl PartialOrd for Job {
    fn partial_cmp(&self, o: &Job) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Job {
    fn cmp(&self, o: &Job) -> Ordering {
        // Max-heap: more urgent first, then lower sequence number first.
        self.tier.urgency().cmp(&o.tier.urgency()).then(o.seq.cmp(&self.seq))
    }
}

/// A finished replay.
#[derive(Debug)]
pub struct Ready {
    pub target: Target,
    pub t: SimTime,
    pub tier: Tier,
    pub result: Result<ReplayResult, ReplayError>,
    /// Thread that ran it (tests assert it is never the caller's).
    pub worker: ThreadId,
}

struct Queue {
    jobs: BinaryHeap<Job>,
    seq: u64,
    running: usize,
    shutdown: bool,
}

struct Shared {
    world: Arc<World>,
    reg: Arc<SimRegistry>,
    cache: Arc<Cache>,
    q: Mutex<Queue>,
    cv: Condvar,
    ready: Mutex<Vec<Ready>>,
    idle: Condvar,
}

pub struct ReplayPool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl ReplayPool {
    pub fn new(world: Arc<World>, reg: Arc<SimRegistry>, cache: Arc<Cache>, workers: usize) -> ReplayPool {
        let shared = Arc::new(Shared {
            world,
            reg,
            cache,
            q: Mutex::new(Queue { jobs: BinaryHeap::new(), seq: 0, running: 0, shutdown: false }),
            cv: Condvar::new(),
            ready: Mutex::new(Vec::new()),
            idle: Condvar::new(),
        });
        let threads = (0..workers.max(1))
            .map(|n| {
                let s = shared.clone();
                std::thread::Builder::new().name(format!("ws-replay-{n}")).spawn(move || worker(s)).expect("spawn replay worker")
            })
            .collect();
        ReplayPool { shared, threads }
    }

    pub fn workers(&self) -> usize {
        self.threads.len()
    }

    /// Enqueue a replay of `target` at world time `t`.
    pub fn request(&self, target: Target, t: SimTime, tier: Tier) {
        self.request_many([(target, t, tier)]);
    }

    /// Enqueue several replays under one lock (a frame's worth of newly
    /// visible targets), so workers pick them strictly by tier.
    pub fn request_many(&self, jobs: impl IntoIterator<Item = (Target, SimTime, Tier)>) {
        let mut q = self.shared.q.lock().unwrap();
        for (target, t, tier) in jobs {
            let seq = q.seq;
            q.seq += 1;
            q.jobs.push(Job { tier, seq, target, t });
        }
        drop(q);
        self.shared.cv.notify_all();
    }

    /// Take every finished replay (non-blocking).
    pub fn poll(&self) -> Vec<Ready> {
        std::mem::take(&mut *self.shared.ready.lock().unwrap())
    }

    /// Block until the queue is empty and no worker is busy.
    pub fn wait_idle(&self) {
        let mut q = self.shared.q.lock().unwrap();
        while !q.jobs.is_empty() || q.running > 0 {
            q = self.shared.idle.wait(q).unwrap();
        }
    }
}

impl Drop for ReplayPool {
    fn drop(&mut self) {
        self.shared.q.lock().unwrap().shutdown = true;
        self.shared.cv.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn worker(s: Arc<Shared>) {
    loop {
        let job = {
            let mut q = s.q.lock().unwrap();
            loop {
                if q.shutdown {
                    return;
                }
                if let Some(j) = q.jobs.pop() {
                    q.running += 1;
                    break j;
                }
                q = s.cv.wait(q).unwrap();
            }
        };
        let result = s.world.replay(&s.reg, &s.cache, &job.target, job.t);
        s.ready.lock().unwrap().push(Ready { target: job.target, t: job.t, tier: job.tier, result, worker: std::thread::current().id() });
        let mut q = s.q.lock().unwrap();
        q.running -= 1;
        if q.jobs.is_empty() && q.running == 0 {
            s.idle.notify_all();
        }
    }
}
