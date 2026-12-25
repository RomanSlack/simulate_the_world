//! Page reads off the render thread (terrain-0021).
//!
//! Page samples are memory-mapped (terrain-0021a), so the first touch of a cold page
//! reads the disk on whichever thread touches it. The render thread never touches a page
//! it has not been handed: it asks the loader for the GPU words of a page (`load`) and
//! uploads them a frame or more later, when they are ready. `warm` touches pages around
//! the eye and ahead of its motion so the file cache holds them before anyone asks (the
//! loads then cost a copy, and the CPU height queries of the camera, grass and horizon
//! find them warm too). Loads go before warms; two persistent workers (a thread spawned
//! per job stalled the render thread 57 to 64 ms on the loaded pod, journal 2026-12-11).
//!
//! Order (terrain-0048): the coarsest wanted page first, then the oldest request, and a
//! page nobody asked for in the last `STALE_FRAMES` frames is dropped before it is read.
//! The queue was first in first out and never forgot: in fast flight the workers read
//! ground already behind the camera while the ground ahead waited its turn. Warming is
//! newest batch first, at most `WARM_CAP` pages, for the same reason.
//!
//! Nothing here decides content: a page's words are the same whenever they arrive.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use memmap2::Mmap;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::pages::{PageKey, PageStore};

const WORKERS: usize = 2;
/// OS page stride for warming (touch one byte per 4 KiB).
const STRIDE: usize = 4096;
/// Loaded pages kept for a later upload (about 37 MB).
const READY_CAP: usize = 4096;
/// A load not asked for again within this many frames is dropped. The GPU asks every frame
/// while a page is missing; its requests arrive at most a readback ring (8 frames) late.
const STALE_FRAMES: u64 = 16;
/// Warm jobs kept (one standing view enumerates about 11,000).
const WARM_CAP: usize = 16_384;

struct Job {
    key: PageKey,
    map: Arc<Mmap>,
    range: Range<usize>,
    t0: Instant,
}

/// Heap order of a load: coarse levels first, then first asked first.
struct Load {
    rank: Reverse<(u8, u64)>,
    job: Job,
}
impl PartialEq for Load {
    fn eq(&self, o: &Self) -> bool {
        self.rank == o.rank
    }
}
impl Eq for Load {}
impl PartialOrd for Load {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Load {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.rank.cmp(&o.rank)
    }
}

#[derive(Default)]
struct Queues {
    load: BinaryHeap<Load>,
    warm: VecDeque<Job>,
    stop: bool,
}

type Shared = Arc<(Mutex<Queues>, Condvar)>;

/// Per-frame loader counters.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoaderStats {
    /// Loads finished since the last poll.
    pub loaded: u32,
    /// Loads requested and not yet uploaded.
    pub pending: u32,
    /// Warm jobs queued.
    pub warm_queued: u32,
    /// Slowest load finished since the last poll, request to ready, ms.
    pub max_ms: f32,
    /// Queued loads dropped since the last poll: the view no longer asks for them.
    pub dropped: u32,
}

pub struct PageLoader {
    q: Shared,
    rx: Receiver<(PageKey, Vec<u32>, f32)>,
    /// Pages asked for and not yet handed over, with the last frame that asked.
    asked: FxHashMap<PageKey, u64>,
    frame: u64,
    seq: u64,
    ready: FxHashMap<PageKey, Vec<u32>>,
    warmed: FxHashSet<PageKey>,
    stats: LoaderStats,
}

impl PageLoader {
    pub fn new() -> Self {
        let q: Shared = Arc::new((Mutex::new(Queues::default()), Condvar::new()));
        let (tx, rx) = channel();
        for n in 0..WORKERS {
            let (q, tx) = (q.clone(), tx.clone());
            std::thread::Builder::new().name(format!("stw-terrain-pages-{n}")).spawn(move || worker(q, tx)).expect("page loader thread");
        }
        Self::with_queue(q, rx)
    }

    fn with_queue(q: Shared, rx: Receiver<(PageKey, Vec<u32>, f32)>) -> Self {
        Self { q, rx, asked: FxHashMap::default(), frame: 0, seq: 0, ready: FxHashMap::default(), warmed: FxHashSet::default(), stats: LoaderStats::default() }
    }

    /// Collects finished loads; call once per frame before `take`.
    pub fn poll(&mut self) -> LoaderStats {
        let mut st = LoaderStats::default();
        while let Ok((key, words, ms)) = self.rx.try_recv() {
            st.loaded += 1;
            st.max_ms = st.max_ms.max(ms);
            self.ready.insert(key, words);
        }
        self.frame += 1;
        let (asked, oldest) = (&mut self.asked, self.frame.saturating_sub(STALE_FRAMES));
        let mut wanted = |k: &PageKey| {
            let keep = asked.get(k).is_some_and(|&f| f >= oldest);
            if !keep {
                asked.remove(k);
            }
            keep
        };
        // pages loaded but not asked for again (the view moved on): forget them
        if self.ready.len() > READY_CAP {
            self.ready.retain(|k, _| wanted(k));
        }
        {
            let mut q = self.q.0.lock().unwrap();
            let n = q.load.len();
            q.load.retain(|l| wanted(&l.job.key));
            st.dropped = (n - q.load.len()) as u32;
            st.warm_queued = q.warm.len() as u32;
        }
        st.pending = self.asked.len() as u32;
        self.stats = st;
        st
    }

    pub fn stats(&self) -> LoaderStats {
        self.stats
    }

    /// The GPU words of `key` if they have arrived (removes them), else queues a load
    /// (once) and returns None.
    pub fn take(&mut self, store: &PageStore, key: PageKey) -> Option<Vec<u32>> {
        if let Some(w) = self.ready.remove(&key) {
            self.asked.remove(&key);
            return Some(w);
        }
        self.want(store, key);
        None
    }

    /// Asks for `key` without taking it: queues a load, or keeps the queued one alive.
    pub fn want(&mut self, store: &PageStore, key: PageKey) {
        if let Some(f) = self.asked.get_mut(&key) {
            *f = self.frame;
        } else if let Some((map, range)) = store.page_range(key) {
            self.push(Job { key, map, range, t0: Instant::now() });
        }
    }

    fn push(&mut self, job: Job) {
        self.asked.insert(job.key, self.frame);
        self.seq += 1;
        let rank = Reverse((job.key.level, self.seq));
        let (m, cv) = &*self.q;
        m.lock().unwrap().load.push(Load { rank, job });
        cv.notify_one();
    }

    /// Queues file-cache warming of `keys` (each key once per `reset_warm`).
    pub fn warm(&mut self, store: &PageStore, keys: impl IntoIterator<Item = PageKey>) {
        let mut jobs = Vec::new();
        for key in keys {
            if self.warmed.insert(key)
                && let Some((map, range)) = store.page_range(key)
            {
                jobs.push(Job { key, map, range, t0: Instant::now() });
            }
        }
        if !jobs.is_empty() {
            let (m, cv) = &*self.q;
            let mut g = m.lock().unwrap();
            for j in jobs.into_iter().rev() {
                g.warm.push_front(j);
            }
            while g.warm.len() > WARM_CAP {
                self.warmed.remove(&g.warm.pop_back().unwrap().key);
            }
            drop(g);
            cv.notify_all();
        }
    }

    /// Forgets which pages were warmed (the file cache may have dropped them since).
    pub fn reset_warm(&mut self) {
        self.warmed.clear();
    }

    pub fn warmed(&self) -> usize {
        self.warmed.len()
    }
}

impl Default for PageLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PageLoader {
    fn drop(&mut self) {
        let (m, cv) = &*self.q;
        m.lock().unwrap().stop = true;
        cv.notify_all();
    }
}

fn worker(q: Shared, tx: Sender<(PageKey, Vec<u32>, f32)>) {
    let (m, cv) = &*q;
    loop {
        let (job, load) = {
            let mut g = m.lock().unwrap();
            loop {
                if g.stop {
                    return;
                }
                if let Some(l) = g.load.pop() {
                    break (l.job, true);
                }
                if let Some(j) = g.warm.pop_front() {
                    break (j, false);
                }
                g = cv.wait(g).unwrap();
            }
        };
        let bytes = &job.map[job.range.clone()];
        if load {
            // two little-endian u16 per u32 is the GPU layout (`PageRef::words`); pages
            // start 4-byte aligned in the map (header 20 + 28 n, pages 9,248 bytes)
            let words: Vec<u32> = bytemuck::cast_slice(bytes).to_vec();
            if tx.send((job.key, words, job.t0.elapsed().as_secs_f32() * 1e3)).is_err() {
                return;
            }
        } else {
            let mut s = 0u8;
            for o in (0..bytes.len()).step_by(STRIDE).chain([bytes.len() - 1]) {
                s = s.wrapping_add(bytes[o]);
            }
            std::hint::black_box(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loader without workers: the test takes jobs off the queue itself.
    fn idle() -> PageLoader {
        PageLoader::with_queue(Arc::new((Mutex::new(Queues::default()), Condvar::new())), channel().1)
    }

    fn job(level: u8, pi: u32) -> Job {
        let map = Arc::new(memmap2::MmapMut::map_anon(4).unwrap().make_read_only().unwrap());
        Job { key: PageKey { level, face: 0, pi, pj: 0 }, map, range: 0..4, t0: Instant::now() }
    }

    fn order(l: &PageLoader) -> Vec<(u8, u32)> {
        let mut g = l.q.0.lock().unwrap();
        std::iter::from_fn(|| g.load.pop().map(|l| (l.job.key.level, l.job.key.pi))).collect()
    }

    #[test]
    fn coarse_pages_load_first_then_in_request_order() {
        let mut l = idle();
        for (level, pi) in [(20, 1), (12, 7), (20, 0), (9, 3), (12, 2)] {
            l.push(job(level, pi));
        }
        assert_eq!(order(&l), [(9, 3), (12, 7), (12, 2), (20, 1), (20, 0)]);
    }

    /// Fast flight: pages asked for once and left behind are not read; the page still asked
    /// for every frame is, and a dropped page can be asked for again.
    #[test]
    fn loads_left_behind_are_dropped() {
        let mut l = idle();
        for pi in 0..100 {
            l.push(job(18, pi));
        }
        let kept = job(18, 42).key;
        let mut dropped = 0;
        for _ in 0..STALE_FRAMES + 2 {
            dropped += l.poll().dropped;
            *l.asked.get_mut(&kept).unwrap() = l.frame;
        }
        assert_eq!(dropped, 99);
        assert_eq!(l.asked.len(), 1);
        assert_eq!(order(&l), [(18, 42)]);
        l.push(job(18, 7));
        assert_eq!(order(&l), [(18, 7)]);
    }

    /// Loaded words equal `PageRef::words` (the synchronous upload's), for pages of every level.
    #[test]
    fn loaded_words_match_page_words() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let keys: Vec<PageKey> = store
            .levels
            .iter()
            .map(|(&level, lp)| {
                let d = lp.dir[lp.dir.len() / 2];
                PageKey { level, face: d.face, pi: d.pi, pj: d.pj }
            })
            .collect();
        let mut l = PageLoader::new();
        l.warm(&store, keys.iter().copied());
        let mut left = keys.clone();
        let t0 = Instant::now();
        while !left.is_empty() {
            assert!(t0.elapsed().as_secs() < 30, "loader timed out");
            l.poll();
            left.retain(|&k| match l.take(&store, k) {
                Some(w) => {
                    assert_eq!(w, store.get(k).unwrap().words(), "{k:?}");
                    false
                }
                None => true,
            });
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
