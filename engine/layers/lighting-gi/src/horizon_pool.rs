//! Which data page lies in which slot of the horizon page pool, and the hash table the shaders
//! look pages up in. A full pool gives up the pages asked for longest ago; the table changes
//! only where a page came or went, so a frame sends a few hundred bytes of it, not all of it.

use std::collections::HashMap;
use std::ops::Range;

use crate::horizon::PageId;

pub const EMPTY: u32 = u32::MAX;

pub struct Pool {
    slots: HashMap<PageId, u32>,
    /// Per used slot: its page and the frame it was last asked for.
    owner: Vec<(PageId, u64)>,
    cap: usize,
    /// Open addressing with linear probing, as `find_slot` in horizon.slang reads it:
    /// (key0, key1, slot, 0).
    table: Vec<[u32; 4]>,
    dirty: Vec<u32>,
}

fn key(id: PageId) -> [u32; 2] {
    [id.pi | ((id.face as u32) << 24) | ((id.level as u32) << 27), id.pj]
}

fn hash2(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

impl Pool {
    pub fn new(cap: u32) -> Self {
        let table = vec![[EMPTY, 0, 0, 0]; (2 * cap).next_power_of_two() as usize];
        // all of it goes out once: the shaders would read the zeros of a new buffer as entries
        let dirty = (0..table.len() as u32).collect();
        Self { slots: HashMap::new(), owner: Vec::new(), cap: cap as usize, table, dirty }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn has(&self, id: PageId) -> bool {
        self.slots.contains_key(&id)
    }

    /// Whether the page is resident; if so it is kept for all of frame `now`.
    pub fn touch(&mut self, id: PageId, now: u64) -> bool {
        self.slots.get(&id).map(|&s| self.owner[s as usize].1 = now).is_some()
    }

    pub fn table(&self) -> &[[u32; 4]] {
        &self.table
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.owner.clear();
        self.table.fill([EMPTY, 0, 0, 0]);
        self.dirty = (0..self.table.len() as u32).collect();
    }

    /// Gives slots to the new pages of `ids`, in order, while there is room: unused slots first,
    /// then those of the pages asked for longest ago, never one asked for in frame `now`.
    pub fn admit(&mut self, ids: &[PageId], now: u64) -> Vec<(PageId, u32)> {
        let mut out = Vec::with_capacity(ids.len());
        let fresh = self.cap - self.owner.len();
        let mut old: Vec<(u64, u32)> = Vec::new();
        if ids.len() > fresh {
            old = self.owner.iter().enumerate().filter(|(_, o)| o.1 < now).map(|(s, o)| (o.1, s as u32)).collect();
            old.sort_unstable();
        }
        let mut old = old.into_iter();
        for &id in ids {
            if self.has(id) {
                continue;
            }
            let slot = if self.owner.len() < self.cap {
                self.owner.push((id, now));
                self.owner.len() as u32 - 1
            } else {
                let Some((_, slot)) = old.next() else { break };
                let gone = std::mem::replace(&mut self.owner[slot as usize], (id, now)).0;
                self.slots.remove(&gone);
                self.remove(gone);
                slot
            };
            self.slots.insert(id, slot);
            self.insert(id, slot);
            out.push((id, slot));
        }
        out
    }

    fn set(&mut self, i: u32, e: [u32; 4]) {
        self.table[i as usize] = e;
        self.dirty.push(i);
    }

    fn insert(&mut self, id: PageId, slot: u32) {
        let (k, mask) = (key(id), self.table.len() as u32 - 1);
        let mut i = hash2(k[0], k[1]) & mask;
        while self.table[i as usize][0] != EMPTY {
            i = (i + 1) & mask;
        }
        self.set(i, [k[0], k[1], slot, 0]);
    }

    /// Takes an entry out and closes the gap, so no lookup stops short at it.
    fn remove(&mut self, id: PageId) {
        let (k, mask) = (key(id), self.table.len() as u32 - 1);
        let mut gap = hash2(k[0], k[1]) & mask;
        while self.table[gap as usize][..2] != k {
            gap = (gap + 1) & mask;
        }
        let mut i = gap;
        loop {
            i = (i + 1) & mask;
            let e = self.table[i as usize];
            if e[0] == EMPTY {
                break;
            }
            // an entry may move back only as far as its own first place
            let home = hash2(e[0], e[1]) & mask;
            if i.wrapping_sub(home) & mask >= i.wrapping_sub(gap) & mask {
                self.set(gap, e);
                gap = i;
            }
        }
        self.set(gap, [EMPTY, 0, 0, 0]);
    }

    /// Runs of table entries changed since the last call.
    pub fn take_changes(&mut self) -> Vec<Range<u32>> {
        let mut d = std::mem::take(&mut self.dirty);
        d.sort_unstable();
        d.dedup();
        runs(d)
    }
}

/// Ascending numbers as runs of neighbours.
pub fn runs(sorted: impl IntoIterator<Item = u32>) -> Vec<Range<u32>> {
    let mut out: Vec<Range<u32>> = Vec::new();
    for i in sorted {
        match out.last_mut() {
            Some(r) if r.end == i => r.end += 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horizon_gpu::{PAGE_BYTES, UPLOADS_PER_FRAME};

    fn id(level: u8, pi: u32, pj: u32) -> PageId {
        PageId { level, face: 2, pi, pj }
    }

    /// `find_slot` of horizon.slang.
    fn find(table: &[[u32; 4]], p: PageId) -> Option<u32> {
        let (k, mask) = (key(p), table.len() as u32 - 1);
        let mut i = hash2(k[0], k[1]) & mask;
        for _ in 0..=mask {
            let e = table[i as usize];
            if e[..2] == k {
                return Some(e[2]);
            }
            if e[0] == EMPTY {
                return None;
            }
            i = (i + 1) & mask;
        }
        None
    }

    /// 60 s at 1000 mph (4.47 m a frame at 100 fps) over level 20 pages (610 m), 40 x 20 pages
    /// wanted, then a jump: through many times the pool's size, the table the GPU has built
    /// from the changes alone finds every resident page and nothing else.
    #[test]
    fn a_flight_stays_under_the_cap_and_nothing_wanted_waits_forever() {
        const CAP: u32 = 1024;
        let mut pool = Pool::new(CAP);
        let mut gpu = vec![[0; 4]; pool.table().len()]; // a new buffer
        let mut seen = std::collections::HashSet::new();
        let (mut waiting, mut longest, mut most, mut first) = (0, 0, 0, 0);
        for f in 1..=6_000u64 {
            let x = (f as f64 * 4.47 / 610.0) as u32 + if f > 5_000 { 100_000 } else { 1_000 };
            let wanted: Vec<PageId> = (0..800).map(|k| id(20, x + k / 20, 700 + k % 20)).collect();
            let missing: Vec<PageId> = wanted.iter().copied().filter(|&p| !pool.touch(p, f)).collect();
            let before: Vec<PageId> = wanted.iter().copied().filter(|&p| pool.has(p)).collect();
            let got = pool.admit(&missing[..missing.len().min(UPLOADS_PER_FRAME)], f);
            assert_eq!(got.len(), missing.len().min(UPLOADS_PER_FRAME), "room for all that is wanted");
            assert!(before.iter().all(|&p| pool.has(p)), "frame {f}: a page in use was given away");
            let changes = pool.take_changes();
            let entries: usize = changes.iter().map(|r| r.len()).sum();
            for r in changes {
                let r = r.start as usize..r.end as usize;
                gpu[r.clone()].copy_from_slice(&pool.table()[r]);
            }
            let bytes = got.len() * PAGE_BYTES + entries * 16;
            if f == 1 {
                first = bytes; // with the whole table, once
            } else {
                most = most.max(bytes);
            }
            seen.extend(got.iter().map(|g| g.0));
            waiting = if missing.len() > got.len() { waiting + 1 } else { 0 };
            longest = longest.max(waiting);
            if f % 50 == 0 || f > 5_000 && f < 5_040 {
                for &p in &seen {
                    assert_eq!(find(&gpu, p), pool.slots.get(&p).copied(), "frame {f} {p:?}");
                }
            }
        }
        assert!(seen.len() > 2 * CAP as usize);
        assert!(most <= UPLOADS_PER_FRAME * PAGE_BYTES + 8 * 1024, "{most} bytes in one frame");
        assert!(first <= UPLOADS_PER_FRAME * PAGE_BYTES + pool.table().len() * 16, "{first} bytes in the first frame");
        assert!(longest <= 800 / UPLOADS_PER_FRAME, "{longest} frames");
    }

    #[test]
    fn a_page_in_use_is_never_given_away() {
        let mut pool = Pool::new(4);
        let p: Vec<PageId> = (0..8).map(|k| id(12, k, 0)).collect();
        assert_eq!(pool.admit(&p[..4], 1).len(), 4);
        assert!(pool.touch(p[1], 2) && pool.touch(p[3], 2));
        // two may go, the oldest slot first; the third has to wait
        assert_eq!(pool.admit(&p[4..7], 2), vec![(p[4], 0), (p[5], 2)]);
        assert!(pool.has(p[1]) && pool.has(p[3]) && !pool.has(p[6]));
        assert_eq!(pool.admit(&p[6..7], 3).len(), 1);
    }
}
