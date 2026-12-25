//! Page streaming of a flight, counted on the CPU (terrain-0050): no GPU, no picture.
//!
//! `page_flight PATH [--frames A..B] [--order DIR]`
//!
//! 1. The pages every frame needs, from the selection's CPU twin (`eval_node`) with every
//!    page at hand: what the GPU asks for and stamps.
//! 2. The frame loop replayed over those sets with a model of the loader: request readback
//!    `LAG` frames late, two workers, a file cache that starts empty, a read cost per disk
//!    access, 256 uploads per frame, a pool of 16,384 pages with the 510 coarsest pinned.
//!
//! `PATH` is a file of `bench/paths` (stw.path/1) by name, or `front`: 1,000 mph south along
//! the mountain front inside the lidar, 100 m above the ground.

use std::collections::VecDeque;

use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use stw_core_coords::CameraState;
use stw_procgen_core::CellKey;
use stw_terrain::pages::{PageKey, PageStore, SIDE};
use stw_terrain::plan::{Wanted, page_distance, predict, wanted_pages};
use stw_terrain::select::{Fate, SelectParams, View, eval_node, roots};
use stw_terrain::view::{Pose, camera_heading, dive_cameras};
use stw_terrain::Terrain;

const FRAME_MS: f64 = 10.0;
/// Frames from a selection to its requests on the CPU.
const LAG: usize = 3;
/// Frames left out of the counts of late pages: the start loads everything at once.
const START: usize = 30;
const POOL: usize = 16_384;
const PINNED: u8 = 9;
const PAGE_BYTES: usize = (SIDE * SIDE * 2) as usize;
/// Linux maps read 128 KB around a first touch (measured on the reference disk).
const AROUND: usize = 32;

/// Pages frame `cam` needs: (page, level of the page that must be resident before the GPU
/// asks for it: its parent's for a data page, the cluster's data level for a shading page).
fn needed(t: &Terrain, cam: &CameraState, p: &SelectParams) -> Vec<(PageKey, u8)> {
    let view = View::new(cam);
    let mut out: FxHashMap<PageKey, u8> = FxHashMap::default();
    let mut stack: Vec<CellKey> = roots().collect();
    let mut put = |k: PageKey, after: u8| {
        if k.level > PINNED {
            let e = out.entry(k).or_insert(after);
            *e = (*e).min(after);
        }
    };
    while let Some(k) = stack.pop() {
        let ev = eval_node(t, &view, k, p.target_px);
        let v = k.level + 3;
        put(ev.page, 0);
        let Fate::Visible { ratio } = ev.fate else { continue };
        if ratio > 1.0 && k.level < p.max_level {
            if ev.page.level == v {
                stack.extend(k.children());
            }
        } else if ev.fine_px > 1.0 && ev.page.level == v {
            let (face, i0, j0, size) = k.footprint();
            for l in v + 1..=v + 2 {
                let f = PageStore::key_at(l, face, i0 + size / 2, j0 + size / 2);
                if t.store.dir_of(f).is_none() {
                    break;
                }
                put(f, v);
            }
        }
    }
    let mut v: Vec<_> = out.into_iter().collect();
    // a data page's parents: the GPU walks the chain, so each is needed too
    for n in 0..v.len() {
        let (mut k, a) = v[n];
        while a == 0 && k.level > PINNED + 1 {
            k = PageKey { level: k.level - 1, face: k.face, pi: k.pi / 2, pj: k.pj / 2 };
            v.push((k, 0));
        }
    }
    v.sort_unstable();
    v.dedup_by_key(|e| e.0);
    v
}

#[derive(Clone, Copy)]
struct Policy {
    name: &'static str,
    /// Warm 17 x 17 pages of every level around the eye and the eye in 1 s (terrain-0021).
    warm: bool,
    /// Highest rank first and requests older than 16 frames dropped; else first in first out.
    ranked: bool,
    /// Load what the camera will need in this many seconds, planned every so many frames.
    plan: Option<(f64, usize)>,
    /// One read of exactly the page instead of the map's read-around.
    exact: bool,
}

#[derive(Default)]
struct Count {
    need_events: usize,
    late: Vec<u32>,
    gone: usize,
    need_frames: usize,
    miss_frames: usize,
    loads: usize,
    loaded: FxHashSet<PageKey>,
    warms: usize,
    reads: FxHashMap<PageKey, u32>,
    ios: usize,
    disk: usize,
    uploads: usize,
    max_uploads: usize,
    evicted: usize,
    dropped: usize,
    order: Vec<PageKey>,
}

struct Disk {
    cache: FxHashSet<(u8, u32)>,
    /// Page number in its level file, and the byte offset of the first one.
    at: FxHashMap<PageKey, usize>,
    exact: bool,
    ms: f64,
}

impl Disk {
    /// Time to read page `k`, ms.
    fn read(&mut self, k: PageKey, c: &mut Count) -> f64 {
        *c.reads.entry(k).or_default() += 1;
        c.order.push(k);
        let o = self.at[&k];
        let (b0, b1) = ((o / 4096) as u32, ((o + PAGE_BYTES - 1) / 4096) as u32);
        let mut ms = 0.02;
        for b in b0..=b1 {
            if self.cache.contains(&(k.level, b)) {
                continue;
            }
            let (lo, hi) = if self.exact { (b0, b1) } else { (b.saturating_sub(AROUND as u32 / 2), b + AROUND as u32 / 2 - 1) };
            for x in lo..=hi {
                if self.cache.insert((k.level, x)) {
                    c.disk += 4096;
                }
            }
            c.ios += 1;
            ms += self.ms;
        }
        ms
    }
}

struct Job {
    key: PageKey,
    rank: f64,
    asked: usize,
}

fn run(t: &Terrain, cams: &[CameraState], need: &[Vec<(PageKey, u8)>], plans: &FxHashMap<usize, Vec<Wanted>>, pol: Policy, disk_ms: f64) -> Count {
    let mut c = Count::default();
    let mut disk = Disk { cache: FxHashSet::default(), at: index(&t.store), exact: pol.exact, ms: disk_ms };
    let mut resident: FxHashMap<PageKey, usize> = FxHashMap::default();
    let mut queue: Vec<Job> = Vec::new();
    let mut warm: VecDeque<PageKey> = VecDeque::new();
    let mut warmed: FxHashSet<PageKey> = FxHashSet::default();
    let mut centre: FxHashMap<(u8, u8), (u8, i64, i64)> = FxHashMap::default();
    let mut inflight: FxHashSet<PageKey> = FxHashSet::default();
    let mut ready: FxHashSet<PageKey> = FxHashSet::default();
    let mut done: Vec<(f64, PageKey)> = Vec::new();
    let mut busy = [0.0f64; 2];
    let mut asks: VecDeque<Vec<PageKey>> = VecDeque::new();
    let mut open: FxHashMap<PageKey, usize> = FxHashMap::default();
    let mut before: FxHashSet<PageKey> = FxHashSet::default();
    let mut planned: &[Wanted] = &[];
    let pool = POOL - 510; // levels 6 to 9 are pinned
    for n in 0..cams.len() {
        let now = n as f64 * FRAME_MS;
        done.retain(|&(at, k)| if at <= now { ready.insert(k); false } else { true });
        // requests of frame n - LAG, coarse first along each chain
        let mut ask = if asks.len() >= LAG { asks.pop_front().unwrap() } else { Vec::new() };
        if pol.ranked {
            ask.sort_by_cached_key(|&k| (k.level, page_distance(&t.store, k, cams[n].pos) as u64));
        }
        if let Some((_, every)) = pol.plan
            && n >= 1
            && (n - 1) % every == 0
        {
            // the plan of the frame before, made on its own thread
            planned = &plans[&(n - 1)];
        }
        let mut uploads = 0;
        let list = ask.iter().map(|&k| (k, f64::MAX)).chain(planned.iter().map(|w| (w.key, w.rank as f64)));
        for (k, rank) in list {
            if let Some(u) = resident.get_mut(&k) {
                *u = n;
                continue;
            }
            let parent = PageKey { level: k.level - 1, face: k.face, pi: k.pi / 2, pj: k.pj / 2 };
            if ready.contains(&k) && uploads < 256 && (parent.level <= PINNED || resident.contains_key(&parent)) {
                if resident.len() >= pool {
                    let (&old, &used) = resident.iter().min_by_key(|e| *e.1).unwrap();
                    if used + 13 > n {
                        continue;
                    }
                    resident.remove(&old);
                    c.evicted += 1;
                }
                ready.remove(&k);
                inflight.remove(&k);
                resident.insert(k, n);
                uploads += 1;
            } else if inflight.insert(k) {
                queue.push(Job { key: k, rank, asked: n });
            } else if pol.ranked
                && let Some(j) = queue.iter_mut().find(|j| j.key == k)
            {
                j.asked = n;
                j.rank = j.rank.max(rank);
            }
        }
        c.uploads += uploads;
        c.max_uploads = c.max_uploads.max(uploads);
        if pol.warm {
            let vel = if n > 0 { (cams[n].pos - cams[n - 1].pos) * (1000.0 / FRAME_MS) } else { glam::DVec3::ZERO };
            for (pt, p) in [(0u8, cams[n].pos), (1, cams[n].pos + vel)] {
                let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
                let k = stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32).0;
                for &level in t.store.levels.keys() {
                    let sh = 38 - level as u32;
                    let (ci, cj) = ((k.i as u64 >> sh) as i64, (k.j as u64 >> sh) as i64);
                    if centre.insert((pt, level), (k.face, ci, cj)) == Some((k.face, ci, cj)) {
                        continue;
                    }
                    for dj in -8..=8 {
                        for di in -8..=8 {
                            let (i, j) = (ci + di, cj + dj);
                            if i < 0 || j < 0 {
                                continue;
                            }
                            let key = PageKey { level, face: k.face, pi: i as u32, pj: j as u32 };
                            if disk.at.contains_key(&key) && warmed.insert(key) {
                                warm.push_back(key);
                            }
                        }
                    }
                }
            }
        }
        if pol.ranked {
            let q0 = queue.len();
            queue.retain(|j| {
                let keep = j.asked + 16 >= n;
                if !keep {
                    inflight.remove(&j.key);
                }
                keep
            });
            c.dropped += q0 - queue.len();
            queue.sort_by(|a, b| a.rank.total_cmp(&b.rank)); // taken from the end
            // the GPU's own requests keep their coarse first order (they have no rank)
            let own = queue.partition_point(|j| j.rank < f64::MAX);
            queue[own..].reverse();
        }
        // the workers until the next frame
        for w in 0..2 {
            busy[w] = busy[w].max(now);
        }
        loop {
            let w = if busy[0] <= busy[1] { 0 } else { 1 };
            if busy[w] >= now + FRAME_MS {
                break;
            }
            let job = if queue.is_empty() { None } else if pol.ranked { queue.pop() } else { Some(queue.remove(0)) };
            if let Some(j) = job {
                c.loads += 1;
                c.loaded.insert(j.key);
                busy[w] += disk.read(j.key, &mut c);
                done.push((busy[w], j.key));
            } else if let Some(k) = warm.pop_front() {
                c.warms += 1;
                busy[w] += disk.read(k, &mut c);
            } else {
                break;
            }
        }
        // what frame n draws with
        let mut ask = Vec::new();
        let mut cur = FxHashSet::default();
        for &(k, after) in &need[n] {
            c.need_frames += usize::from(n >= START);
            cur.insert(k);
            let have = resident.contains_key(&k);
            if !before.contains(&k) {
                c.need_events += 1;
                if have {
                    if n >= START { c.late.push(0) }
                } else {
                    open.insert(k, n);
                }
            } else if have && let Some(n0) = open.remove(&k) {
                if n0 >= START { c.late.push((n - n0) as u32) };
            }
            if have {
                *resident.get_mut(&k).unwrap() = n;
            } else {
                c.miss_frames += usize::from(n >= START);
                let data = PageKey { level: after.max(PINNED), face: k.face, pi: k.pi >> (k.level - after.max(PINNED)), pj: k.pj >> (k.level - after.max(PINNED)) };
                if after == 0 || data.level <= PINNED || resident.contains_key(&data) {
                    ask.push(k);
                }
            }
        }
        let gone = open.len();
        open.retain(|k, _| cur.contains(k));
        c.gone += gone - open.len();
        before = cur;
        asks.push_back(ask);
    }
    c
}

fn index(store: &PageStore) -> FxHashMap<PageKey, usize> {
    let mut m = FxHashMap::default();
    for (&level, lp) in &store.levels {
        for (n, d) in lp.dir.iter().enumerate() {
            m.insert(PageKey { level, face: d.face, pi: d.pi, pj: d.pj }, 20 + lp.dir.len() * 28 + n * PAGE_BYTES);
        }
    }
    m
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let val = |k: &str| args.iter().position(|a| a == k).map(|n| args[n + 1].clone());
    let name = args.get(1).expect("page_flight PATH").clone();
    let t = Terrain::open_default().expect("terrain pages");
    let p = SelectParams::default();
    let mut cams = if name == "front" {
        (0..1000)
            .map(|n| {
                let (lat, lon) = (40.70 - n as f64 * 4.4704 / 111_050.0, -111.80);
                camera_heading(&Pose { lat, lon, alt: t.height_at(lat, lon, 16).0 + 100.0, pitch: -15.0 }, 180.0, 100.0, 1920, 1080)
            })
            .collect()
    } else {
        dive_cameras(&t, &name, 1920, 1080)
    };
    if let Some(r) = val("--frames") {
        let (a, b) = r.split_once("..").unwrap();
        cams = cams[a.parse().unwrap()..b.parse::<usize>().unwrap().min(cams.len())].to_vec();
    }
    let t0 = std::time::Instant::now();
    let need: Vec<_> = cams.par_iter().map(|c| needed(&t, c, &p)).collect();
    let secs = cams.len() as f64 * FRAME_MS / 1e3;
    let all: FxHashSet<PageKey> = need.iter().flatten().map(|e| e.0).collect();
    let per: Vec<usize> = need.iter().map(|v| v.len()).collect();
    println!("{name}: {} frames, {secs:.1} s of flight; needed pages: {} different, {:.0} a frame, at most {} ({:.1} s to count)",
        cams.len(), all.len(), per.iter().sum::<usize>() as f64 / per.len() as f64, per.iter().max().unwrap(), t0.elapsed().as_secs_f64());
    let mut by = std::collections::BTreeMap::<u8, usize>::new();
    all.iter().for_each(|k| *by.entry(k.level).or_default() += 1);
    println!("  by level {by:?}");

    const AHEAD: [f64; 3] = [0.15, 0.3, 0.5];
    let mut plans = Vec::new();
    for s in AHEAD {
        let m: FxHashMap<usize, Vec<Wanted>> = (0..cams.len()).into_par_iter().step_by(4).map(|n| {
            let mut v = Vec::new();
            wanted_pages(&t.store, &predict(&cams[n.saturating_sub(1)], &cams[n], s * 100.0), &p, PINNED, 8_192, &mut v);
            (n, v)
        }).collect();
        // against what is really needed then
        let (mut hit, mut want, mut have) = (0, 0, 0);
        for (&n, v) in &m {
            let Some(r) = need.get(n + (s * 100.0) as usize) else { continue };
            let set: FxHashSet<PageKey> = v.iter().map(|w| w.key).collect();
            hit += r.iter().filter(|e| set.contains(&e.0)).count();
            want += r.len();
            have += v.len();
        }
        let t1 = std::time::Instant::now();
        let mut v = Vec::new();
        for n in (0..cams.len()).step_by(16) {
            wanted_pages(&t.store, &cams[n], &p, PINNED, 8_192, &mut v);
        }
        println!("  plan {s} s ahead: finds {:.1} % of the needed pages, lists {:.2} times as many, {:.2} ms each", 100.0 * hit as f64 / want.max(1) as f64,
            have as f64 / want.max(1) as f64, t1.elapsed().as_secs_f64() * 1e3 / cams.len().div_ceil(16) as f64);
        plans.push(m);
    }

    let base = Policy { name: "now", warm: true, ranked: false, plan: None, exact: false };
    let pols = [
        (base, 0),
        (Policy { name: "now, exact reads", exact: true, ..base }, 0),
        (Policy { name: "ranked", ranked: true, ..base }, 0),
        (Policy { name: "no warming", warm: false, ..base }, 0),
        (Policy { name: "plan 0.15 s", warm: false, ranked: true, plan: Some((AHEAD[0], 4)), ..base }, 0),
        (Policy { name: "plan 0.3 s", warm: false, ranked: true, plan: Some((AHEAD[1], 4)), ..base }, 1),
        (Policy { name: "plan 0.5 s", warm: false, ranked: true, plan: Some((AHEAD[2], 4)), ..base }, 2),
        (Policy { name: "plan 0.3 s + warming", warm: true, ranked: true, plan: Some((AHEAD[1], 4)), ..base }, 1),
    ];
    for disk_ms in [0.0, 0.1, 1.0, 5.0] {
        println!("disk {disk_ms} ms a read | missing page-frames % | late frames mean p50 p99 | never came | read | unused % | twice | disk MB/s | reads/s | uploads (max a frame)");
        let rows: Vec<_> = pols.par_iter().map(|&(pol, s)| (pol, run(&t, &cams, &need, &plans[s], pol, disk_ms))).collect();
        for (pol, mut c) in rows {
            c.late.sort_unstable();
            let q = |f: f64| c.late.get(((c.late.len() as f64 - 1.0) * f) as usize).copied().unwrap_or(0);
            let unused = c.reads.keys().filter(|k| !all.contains(k)).count();
            println!("  {:<22} {:6.2} | {:6.2} {} {} | {} | {} | {:.0} | {} | {:.1} | {:.0} | {} ({}) evicted {} dropped {}",
                pol.name, 100.0 * c.miss_frames as f64 / c.need_frames.max(1) as f64,
                c.late.iter().sum::<u32>() as f64 / c.late.len().max(1) as f64, q(0.5), q(0.99), c.gone, c.reads.len(),
                100.0 * unused as f64 / c.reads.len().max(1) as f64, c.loads - c.loaded.len(), c.disk as f64 / 1e6 / secs, c.ios as f64 / secs, c.uploads, c.max_uploads, c.evicted, c.dropped);
            if disk_ms == 0.1 && let Some(dir) = val("--order") {
                let s: String = c.order.iter().map(|k| format!("{} {}\n", k.level, index_of(&t.store, *k))).collect();
                std::fs::write(format!("{dir}/{name}-{}.txt", pol.name.replace([' ', ','], "_")), s).unwrap();
            }
        }
    }
}

fn index_of(store: &PageStore, k: PageKey) -> usize {
    let (_, r) = store.page_range(k).unwrap();
    r.start
}
