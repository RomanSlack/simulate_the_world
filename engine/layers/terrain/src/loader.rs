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
//! Order (terrain-0050): what the GPU asked for first, coarse levels before fine, then the
//! pages the planner expects (`plan`), highest rank first. A page nobody asked for in the
//! last [`STALE_FRAMES`] frames is dropped from the queue, or forgotten if it is loaded.
//!
//! Nothing here decides content: a page's words are the same whenever they arrive.

use std::collections::VecDeque;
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
/// Frames a load outlives the last request for it. The GPU asks every frame while a page is
/// missing (its requests are at most a readback ring, 8 frames, old), the planner every few.
pub const STALE_FRAMES: u64 = 16;

struct Job {
    /// Loads: highest first (see [`rank_asked`], [`rank_planned`]).
    rank: u64,
    key: PageKey,
    map: Arc<Mmap>,
    range: Range<usize>,
    t0: Instant,
}

/// Rank of a page the GPU asked for: before every planned page, coarse levels first, then
/// `n`, its place among this frame's requests.
pub fn rank_asked(level: u8, n: usize) -> u64 {
    1 << 63 | u64::from(255 - level) << 32 | u64::from(u32::MAX - n as u32)
}

/// Rank of a page the planner expects (`plan::Wanted::rank`, positive).
pub fn rank_planned(rank: f32) -> u64 {
    u64::from(rank.max(0.0).to_bits())
}

#[derive(Default)]
struct Queues {
    /// Sorted by rank, the next one last.
    load: Vec<Job>,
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
    /// Loads dropped since the last poll, queued or loaded: nobody asks for them any more.
    pub dropped: u32,
}

pub struct PageLoader {
    q: Shared,
    rx: Receiver<(PageKey, Vec<u32>, f32)>,
    /// Pages asked for and not handed over: the last frame that asked, and the rank.
    asked: FxHashMap<PageKey, (u64, u64)>,
    /// Loads asked for since the last `submit`.
    new: Vec<Job>,
    frame: u64,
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
        Self { q, rx, asked: FxHashMap::default(), new: Vec::new(), frame: 0, ready: FxHashMap::default(), warmed: FxHashSet::default(), stats: LoaderStats::default() }
    }

    /// Collects finished loads; call once per frame before `take`.
    pub fn poll(&mut self) -> LoaderStats {
        let mut st = LoaderStats::default();
        while let Ok((key, words, ms)) = self.rx.try_recv() {
            st.loaded += 1;
            st.max_ms = st.max_ms.max(ms);
            // a page dropped while a worker read it is not kept
            if self.asked.contains_key(&key) {
                self.ready.insert(key, words);
            } else {
                st.dropped += 1;
            }
        }
        self.frame += 1;
        st.pending = self.asked.len() as u32;
        self.stats = st;
        st
    }

    /// Hands this frame's requests to the workers in rank order and drops the loads nobody
    /// asked for lately; call once per frame after the last `take` and `want`.
    pub fn submit(&mut self) {
        let oldest = self.frame.saturating_sub(STALE_FRAMES);
        let n = self.asked.len();
        self.asked.retain(|_, a| a.0 >= oldest);
        self.stats.dropped += (n - self.asked.len()) as u32;
        let asked = &self.asked;
        self.ready.retain(|k, _| asked.contains_key(k));
        let (m, cv) = &*self.q;
        let mut g = m.lock().unwrap();
        g.load.append(&mut self.new);
        g.load.retain_mut(|j| asked.get(&j.key).is_some_and(|a| {
            j.rank = a.1;
            true
        }));
        g.load.sort_unstable_by_key(|j| j.rank);
        self.stats.warm_queued = g.warm.len() as u32;
        if !g.load.is_empty() {
            cv.notify_all();
        }
    }

    pub fn stats(&self) -> LoaderStats {
        self.stats
    }

    /// The GPU words of `key` if they have arrived (removes them), else `want`s it.
    pub fn take(&mut self, store: &PageStore, key: PageKey, rank: u64) -> Option<Vec<u32>> {
        if let Some(w) = self.ready.remove(&key) {
            self.asked.remove(&key);
            return Some(w);
        }
        self.want(store, key, rank);
        None
    }

    /// Asks for `key` this frame: queues a load, or keeps and re-ranks the one under way.
    pub fn want(&mut self, store: &PageStore, key: PageKey, rank: u64) {
        let frame = self.frame;
        if let Some(a) = self.asked.get_mut(&key) {
            // the first rank of a frame counts: the GPU's requests come before the plan's
            if a.0 != frame {
                *a = (frame, rank);
            }
        } else if let Some((map, range)) = store.page_range(key) {
            self.push(Job { rank, key, map, range, t0: Instant::now() });
        }
    }

    fn push(&mut self, job: Job) {
        self.asked.insert(job.key, (self.frame, job.rank));
        self.new.push(job);
    }

    /// Queues file-cache warming of `keys` (each key once per `reset_warm`).
    pub fn warm(&mut self, store: &PageStore, keys: impl IntoIterator<Item = PageKey>) {
        let mut jobs = Vec::new();
        for key in keys {
            if self.warmed.insert(key)
                && let Some((map, range)) = store.page_range(key)
            {
                jobs.push(Job { rank: 0, key, map, range, t0: Instant::now() });
            }
        }
        if !jobs.is_empty() {
            let (m, cv) = &*self.q;
            m.lock().unwrap().warm.extend(jobs);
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
                if let Some(j) = g.load.pop() {
                    break (j, true);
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

    /// A loader without workers: the test looks at the queue itself.
    fn idle() -> PageLoader {
        PageLoader::with_queue(Arc::new((Mutex::new(Queues::default()), Condvar::new())), channel().1)
    }

    fn job(level: u8, pi: u32, rank: u64) -> Job {
        let map = Arc::new(memmap2::MmapMut::map_anon(4).unwrap().make_read_only().unwrap());
        Job { rank, key: PageKey { level, face: 0, pi, pj: 0 }, map, range: 0..4, t0: Instant::now() }
    }

    /// Next load first.
    fn queued(l: &PageLoader) -> Vec<(u8, u32)> {
        l.q.0.lock().unwrap().load.iter().rev().map(|j| (j.key.level, j.key.pi)).collect()
    }

    #[test]
    fn asked_pages_load_before_planned_ones_and_coarse_before_fine() {
        let mut l = idle();
        l.push(job(12, 5, rank_planned(3.0)));
        l.push(job(21, 6, rank_planned(40.0)));
        for (n, (level, pi)) in [(20, 1), (12, 7), (20, 0), (9, 3)].into_iter().enumerate() {
            l.push(job(level, pi, rank_asked(level, n)));
        }
        l.submit();
        assert_eq!(queued(&l), [(9, 3), (12, 7), (20, 1), (20, 0), (21, 6), (12, 5)]);
    }

    /// Fast flight: loads nobody asks for any more leave the queue unread; one asked for again
    /// stays, with its newest rank.
    #[test]
    fn loads_left_behind_are_dropped() {
        let mut l = idle();
        for pi in 0..100 {
            l.push(job(18, pi, rank_planned(1.0 + pi as f32)));
        }
        let kept = [job(18, 42, 0).key, job(18, 7, 0).key];
        let mut dropped = 0;
        for _ in 0..STALE_FRAMES + 2 {
            l.poll();
            for (n, k) in kept.iter().enumerate() {
                l.asked.insert(*k, (l.frame, rank_asked(18, n)));
            }
            l.submit();
            dropped += l.stats().dropped;
        }
        assert_eq!(dropped, 98);
        assert_eq!(queued(&l), [(18, 42), (18, 7)]);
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
            left.retain(|&k| match l.take(&store, k, rank_asked(k.level, 0)) {
                Some(w) => {
                    assert_eq!(w, store.get(k).unwrap().words(), "{k:?}");
                    false
                }
                None => true,
            });
            l.submit();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
