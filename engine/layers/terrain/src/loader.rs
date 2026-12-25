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
/// Loaded pages kept for a later upload (about 37 MB).
const READY_CAP: usize = 4096;

struct Job {
    key: PageKey,
    map: Arc<Mmap>,
    range: Range<usize>,
    t0: Instant,
}

#[derive(Default)]
struct Queues {
    load: VecDeque<Job>,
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
}

pub struct PageLoader {
    q: Shared,
    rx: Receiver<(PageKey, Vec<u32>, f32)>,
    inflight: FxHashSet<PageKey>,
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
        Self { q, rx, inflight: FxHashSet::default(), ready: FxHashMap::default(), warmed: FxHashSet::default(), stats: LoaderStats::default() }
    }

    /// Collects finished loads; call once per frame before `take`.
    pub fn poll(&mut self) -> LoaderStats {
        let mut st = LoaderStats::default();
        while let Ok((key, words, ms)) = self.rx.try_recv() {
            st.loaded += 1;
            st.max_ms = st.max_ms.max(ms);
            self.ready.insert(key, words);
        }
        // pages loaded but never asked for again (the view moved on): forget them
        if self.ready.len() > READY_CAP {
            for k in self.ready.drain().map(|(k, _)| k) {
                self.inflight.remove(&k);
            }
        }
        st.pending = self.inflight.len() as u32;
        st.warm_queued = self.q.0.lock().unwrap().warm.len() as u32;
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
            self.inflight.remove(&key);
            return Some(w);
        }
        if self.inflight.insert(key)
            && let Some((map, range)) = store.page_range(key)
        {
            let (m, cv) = &*self.q;
            m.lock().unwrap().load.push_back(Job { key, map, range, t0: Instant::now() });
            cv.notify_one();
        }
        None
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
                if let Some(j) = g.load.pop_front() {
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
