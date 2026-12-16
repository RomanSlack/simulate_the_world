//! world-state-0006: manifests, overlay merge, conflicts, orphans, `stw world check`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_world_state::check::Report;
use stw_world_state::json::{Map, Value};
use stw_world_state::toy::{ToyWalk, mix64};
use stw_world_state::{
    Cache, Event, EventId, Exclusion, Inputs, Kind, Log, LogHeader, Manifest, ManifestLog, Rule, SimRegistry, SimTime, TICKS_PER_YEAR, Target,
    World,
};

const Y: i64 = TICKS_PER_YEAR;

fn toy_reg() -> SimRegistry {
    let mut r = SimRegistry::new();
    r.register(Box::new(ToyWalk::default()));
    r
}

fn obj(index: u32) -> Target {
    Target::Object(ObjectKey { cell: CellKey::new(4, 20, 30930, 271673), layer: 7, index })
}

fn grow(target: &Target, t: i64, years: i64, salt: i64, after: Vec<EventId>, author: &str) -> Event {
    let mut p = Map::new();
    p.insert("years".into(), Value::Int(years));
    p.insert("salt".into(), Value::Int(salt));
    Event::new(target.clone(), SimTime(t), Kind::Grow, ToyWalk::sim_id(), p, Inputs::hermetic(), after, author)
}

fn brk(target: &Target, t: i64, limb: i64, after: Vec<EventId>, author: &str) -> Event {
    let mut p = Map::new();
    p.insert("limb".into(), Value::Int(limb));
    Event::new(target.clone(), SimTime(t), Kind::BreakLimb, ToyWalk::sim_id(), p, Inputs::hermetic(), after, author)
}

fn log_text(log_id: &str, author: &str, base: &str, lines: &[String]) -> String {
    let mut s = LogHeader { log_id: log_id.into(), author: author.into(), base: base.into() }.canonical_json();
    s.push('\n');
    for l in lines {
        s.push_str(l);
        s.push('\n');
    }
    s
}

fn manifest(n: usize, present: i64, cap: u64) -> Manifest {
    Manifest {
        name: "test".into(),
        base: "NP-1991-2020@test".into(),
        present: SimTime(present),
        cost_cap_cpu_ms: cap,
        logs: (0..n).map(|k| ManifestLog { path: format!("{k}.jsonl"), b3: None }).collect(),
    }
}

fn ids(evs: &[Event]) -> BTreeSet<EventId> {
    evs.iter().map(|e| e.id).collect()
}

fn excluded_with(w: &World, f: impl Fn(&Exclusion) -> bool) -> BTreeSet<EventId> {
    w.merge.excluded.iter().filter(|(_, x)| f(x)).map(|(e, _)| e.id).collect()
}

// ------------------------------------------------------------------ Ana and Ben

/// The spec's example: Ana grows fir 37 (A); Ben grows it with another salt
/// (B) and breaks limb 17 at year 52 (C, after B).
fn ana_ben(limb: i64) -> (Event, Event, Event, String, String) {
    let t0 = -60 * Y;
    let fir = obj(37);
    let a = grow(&fir, t0, 80, 0, vec![], "ana");
    let b = grow(&fir, t0, 80, 1, vec![], "ben");
    let c = brk(&fir, t0 + 52 * Y, limb, vec![b.id], "ben");
    let ana = log_text("ana-1", "ana", "NP-1991-2020@test", &[a.canonical_json()]);
    let ben = log_text("ben-1", "ben", "NP-1991-2020@test", &[b.canonical_json(), c.canonical_json()]);
    (a, b, c, ana, ben)
}

#[test]
fn ana_and_ben() {
    let reg = toy_reg();
    let present = 40 * Y;
    let (a, b, c, ana, ben) = ana_ben(17);
    // Ana's log above Ben's (lowest precedence first).
    let w = World::build(manifest(2, present, 60_000), &[ben.clone(), ana.clone()], &reg).unwrap();
    assert_eq!(ids(w.events()), BTreeSet::from([a.id, c.id]), "A wins, C applies to A's tree");
    assert_eq!(excluded_with(&w, |x| *x == Exclusion::Conflicted), BTreeSet::from([b.id]));
    assert_eq!(w.merge.conflicts.len(), 1);
    assert_eq!((w.merge.conflicts[0].winner, w.merge.conflicts[0].loser, w.merge.conflicts[0].rule), (a.id, b.id, Rule::Precedence));
    let r = w.check(&reg, true, 1);
    assert!(r.accounted && r.orphaned_replay == 0 && r.conflicted == 1 && r.applied == 2, "{:?}", r.lines);
    // The merged tree is exactly A then C.
    let c_on_a = brk(&a.target, c.t.0, 17, vec![a.id], "ben"); // C rebased onto A
    let only = World::from_events(vec![a.clone(), c_on_a], SimTime(present), w.id()).unwrap();
    let cache = Cache::memory();
    let s1 = w.replay(&reg, &cache, &a.target, w.present).unwrap();
    let s2 = only.replay(&reg, &Cache::memory(), &a.target, only.present).unwrap();
    assert_eq!(s1.state_hash, s2.state_hash);

    // Limb 60 does not exist at year 52: C is an orphan at replay, reported.
    let (a6, _, c6, ana6, ben6) = ana_ben(60);
    let w6 = World::build(manifest(2, present, 60_000), &[ben6.clone(), ana6.clone()], &reg).unwrap();
    let r6 = w6.check(&reg, true, 1);
    assert_eq!((r6.orphaned_replay, r6.applied, r6.conflicted), (1, 1, 1), "{:?}", r6.lines);
    assert!(r6.to_json(false).contains(&c6.id.to_string()));
    assert!(w6.events().iter().any(|e| e.id == a6.id));

    // Swapping the logs swaps the winner.
    let ws = World::build(manifest(2, present, 60_000), &[ana.clone(), ben.clone()], &reg).unwrap();
    assert_eq!(ids(ws.events()), BTreeSet::from([b.id, c.id]));
    assert_eq!(excluded_with(&ws, |x| *x == Exclusion::Conflicted), BTreeSet::from([a.id]));

    // Without the toy simulation registered nothing commutes: C (concurrent
    // with A) conflicts with it too.
    let wc = World::build(manifest(2, present, 60_000), &[ben, ana], &SimRegistry::new()).unwrap();
    assert_eq!(ids(wc.events()), BTreeSet::from([a.id]));
    assert_eq!(excluded_with(&wc, |x| *x == Exclusion::Conflicted), BTreeSet::from([b.id, c.id]));
    println!("Ana above Ben: applied A, C; Ben above Ana: applied B, C; limb 60: C orphaned at replay; no registry: B and C lose");
}

#[test]
fn duplicates_collapse_and_the_higher_log_copy_is_kept() {
    let reg = toy_reg();
    let a = grow(&obj(1), 0, 10, 0, vec![], "ana");
    let mut a2 = a.clone();
    let mut x = Map::new();
    x.insert("summary".into(), Value::Obj(Map::from([("height_mm".to_string(), Value::Int(5))])));
    a2.expect = Some(x);
    assert_eq!(a.id, a2.id, "expect does not enter the id");
    let lo = log_text("lo", "lo", "NP-1991-2020@test", &[a.canonical_json(), a.canonical_json()]);
    let hi = log_text("hi", "hi", "NP-1991-2020@test", &[a2.canonical_json()]);
    let w = World::build(manifest(2, 20 * Y, 60_000), &[lo.clone(), hi.clone()], &reg).unwrap();
    assert_eq!(w.events().len(), 1);
    assert_eq!(w.events()[0].expect, a2.expect, "the higher-precedence copy");
    assert_eq!((w.merge.lines_in, w.merge.duplicates_collapsed, w.merge.duplicates_differing.clone()), (3, 2, vec![a.id]));
    let w2 = World::build(manifest(2, 20 * Y, 60_000), &[hi, lo], &reg).unwrap();
    assert_eq!(w2.events()[0].expect, None);
}

#[test]
fn content_hash_ignores_line_order_and_manifest_round_trips() {
    let evs: Vec<Event> = (0..5).map(|k| grow(&obj(k), 0, 10, 0, vec![], "x")).collect();
    let lines: Vec<String> = evs.iter().map(Event::canonical_json).collect();
    let mut rev = lines.clone();
    rev.reverse();
    rev.push(lines[2].clone());
    let a = Log::parse(&log_text("l", "x", "b", &lines)).unwrap();
    let b = Log::parse(&log_text("l", "x", "b", &rev)).unwrap();
    assert_eq!(a.content_hash(), b.content_hash());
    let mut c = b.clone();
    c.events.pop();
    c.events.pop();
    assert_ne!(a.content_hash(), c.content_hash());
    let mut m = manifest(2, 7, 1234);
    m.logs[0].b3 = Some(a.content_hash());
    m.logs[1].b3 = Some(c.content_hash());
    assert_eq!(Manifest::parse(&m.to_toml()).unwrap(), m);
}

// ------------------------------------------------------------------ random worlds

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix64(self.0)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for k in (1..v.len()).rev() {
            v.swap(k, self.below(k as u64 + 1) as usize);
        }
    }
}

/// A random multi-log world: forks (siblings with one parent), concurrent
/// roots, cross-target parents, withheld events (their descendants are
/// orphans), duplicates in one or two logs, duplicates with a differing
/// `expect`, invalid and over-cap events, logs on another base.
struct Gen {
    manifest: Manifest,
    headers: Vec<LogHeader>,
    lines: Vec<Vec<String>>,
}

const CAP_MS: u64 = 5;

fn random_world(seed: u64) -> Gen {
    let mut r = Rng(seed);
    let n_logs = 2 + r.below(3) as usize;
    let base = "NP-1991-2020@test";
    let headers: Vec<LogHeader> = (0..n_logs)
        .map(|k| LogHeader {
            log_id: format!("log-{seed}-{k}"),
            author: format!("author-{k}"),
            base: if r.chance(5) { "NP-1991-2020@old".into() } else { base.into() },
        })
        .collect();
    let mut all: Vec<Event> = Vec::new();
    for tg in 0..1 + r.below(3) {
        let cell = CellKey::new(r.below(6) as u8, 20, r.below(1 << 20) as u32, r.below(1 << 20) as u32);
        let target = Target::Object(ObjectKey { cell, layer: 7, index: tg as u32 });
        let mut mine: Vec<Event> = Vec::new();
        for _ in 0..1 + r.below(7) {
            let mut after = Vec::new();
            if !mine.is_empty() {
                for _ in 0..r.below(3) {
                    let p = mine[r.below(mine.len() as u64) as usize].id;
                    if !after.contains(&p) {
                        after.push(p);
                    }
                }
            }
            if !all.is_empty() && r.chance(3) {
                after.push(all[r.below(all.len() as u64) as usize].id);
            }
            let t = r.below(300) as i64 * Y + r.below(1000) as i64;
            let author = format!("a{}", r.below(3));
            let e = if r.chance(40) {
                let years = match r.below(25) {
                    0 => 0,    // invalid
                    1 => 5000, // over the cost cap
                    _ => 1 + r.below(200) as i64,
                };
                grow(&target, t, years, r.below(4) as i64, after, &author)
            } else {
                brk(&target, t, r.below(150) as i64, after, &author)
            };
            mine.push(e);
        }
        all.extend(mine);
    }
    let mut lines = vec![Vec::new(); n_logs];
    for e in &all {
        if r.chance(8) {
            continue; // withheld
        }
        let line = e.canonical_json();
        lines[r.below(n_logs as u64) as usize].push(line.clone());
        if r.chance(15) {
            lines[r.below(n_logs as u64) as usize].push(line);
        }
        if r.chance(4) {
            let mut e2 = e.clone();
            let mut x = Map::new();
            x.insert("summary".into(), Value::Obj(Map::from([("height_mm".to_string(), Value::Int(r.below(1000) as i64))])));
            e2.expect = Some(x);
            lines[r.below(n_logs as u64) as usize].push(e2.canonical_json());
        }
    }
    let mut m = manifest(n_logs, r.below(400) as i64 * Y, CAP_MS);
    m.name = format!("prop-{seed}");
    Gen { manifest: m, headers, lines }
}

impl Gen {
    fn texts(&self) -> Vec<String> {
        self.headers.iter().zip(&self.lines).map(|(h, l)| log_text(&h.log_id, &h.author, &h.base, l)).collect()
    }
    /// Same world with every log's lines shuffled and the files renamed.
    fn permuted(&self, r: &mut Rng) -> Gen {
        let mut g = Gen { manifest: self.manifest.clone(), headers: self.headers.clone(), lines: self.lines.clone() };
        for l in &mut g.lines {
            r.shuffle(l);
        }
        for l in &mut g.manifest.logs {
            l.path = format!("renamed-{:016x}.jsonl", r.next());
        }
        g
    }
    /// Swap the precedence of logs `i` and `i + 1`.
    fn swapped(&self, i: usize) -> Gen {
        let mut g = Gen { manifest: self.manifest.clone(), headers: self.headers.clone(), lines: self.lines.clone() };
        g.manifest.logs.swap(i, i + 1);
        g.headers.swap(i, i + 1);
        g.lines.swap(i, i + 1);
        g
    }
    fn world(&self, reg: &SimRegistry) -> World {
        World::build(self.manifest.clone(), &self.texts(), reg).unwrap()
    }
}

/// Everything that must not depend on file order: world id, merged
/// histories in replay order, and the report without file paths.
fn signature(w: &World, r: &Report) -> (String, Vec<(Target, Vec<EventId>)>, String) {
    let h = w.targets().iter().map(|t| (t.clone(), w.history(t).iter().map(|e| e.id).collect())).collect();
    (w.id().to_string(), h, r.to_json(false))
}

#[derive(Default, Debug)]
struct Tally {
    worlds: usize,
    lines: usize,
    unique: usize,
    applied: usize,
    conflicted: usize,
    conflict_pairs: usize,
    orphaned_merge: usize,
    orphaned_replay: usize,
    rejected: usize,
    duplicates: usize,
    differing: usize,
    drift_worlds: usize,
    swap_flips: usize,
    swap_ties: usize,
}

impl Tally {
    fn plus(self, o: Tally) -> Tally {
        Tally {
            worlds: self.worlds + o.worlds,
            lines: self.lines + o.lines,
            unique: self.unique + o.unique,
            applied: self.applied + o.applied,
            conflicted: self.conflicted + o.conflicted,
            conflict_pairs: self.conflict_pairs + o.conflict_pairs,
            orphaned_merge: self.orphaned_merge + o.orphaned_merge,
            orphaned_replay: self.orphaned_replay + o.orphaned_replay,
            rejected: self.rejected + o.rejected,
            duplicates: self.duplicates + o.duplicates,
            differing: self.differing + o.differing,
            drift_worlds: self.drift_worlds + o.drift_worlds,
            swap_flips: self.swap_flips + o.swap_flips,
            swap_ties: self.swap_ties + o.swap_ties,
        }
    }
}

fn check_accounting(w: &World, r: &Report) {
    assert!(r.accounted, "{:?}", r.lines);
    assert_eq!(r.unique, r.applied + r.conflicted + r.orphaned_merge + r.orphaned_replay + r.rejected);
    assert_eq!(w.merge.lines_in, r.unique + w.merge.duplicates_collapsed);
}

fn prop_world(seed: u64, reg: &SimRegistry, tally: &mut Tally) {
    let g = random_world(seed);
    let w = g.world(reg);
    let r = w.check(reg, true, 1);
    check_accounting(&w, &r);
    let sig = signature(&w, &r);

    // 1. Line order within logs and file names do not matter.
    let mut rng = Rng(seed ^ 0x5eed);
    let gp = g.permuted(&mut rng);
    let wp = gp.world(reg);
    let rp = wp.check(reg, true, 1);
    assert_eq!(signature(&wp, &rp), sig, "seed {seed}: permuted files differ");

    // 2. Swapping two adjacent logs swaps the winners of the conflicts
    //    between them and nothing else.
    let n = g.manifest.logs.len();
    let i = rng.below(n as u64 - 1) as usize;
    let gs = g.swapped(i);
    let ws = gs.world(reg);
    let rs = ws.check(reg, true, 1);
    check_accounting(&ws, &rs);
    let orph = |w: &World| excluded_with(w, |x| matches!(x, Exclusion::Orphaned { .. }));
    let rej = |w: &World| excluded_with(w, |x| matches!(x, Exclusion::Rejected(_)));
    let eligible = |w: &World| {
        let mut s = ids(w.events());
        s.extend(excluded_with(w, |x| *x == Exclusion::Conflicted));
        s
    };
    assert_eq!(orph(&ws), orph(&w), "seed {seed}");
    assert_eq!(rej(&ws), rej(&w), "seed {seed}");
    assert_eq!(eligible(&ws), eligible(&w), "seed {seed}");
    let pairs = |w: &World| -> BTreeSet<(EventId, EventId, EventId)> {
        w.merge.conflicts.iter().map(|c| (c.winner.min(c.loser), c.winner.max(c.loser), c.winner)).collect()
    };
    let (p0, p1) = (pairs(&w), pairs(&ws));
    let unordered = |p: &BTreeSet<(EventId, EventId, EventId)>| p.iter().map(|x| (x.0, x.1)).collect::<BTreeSet<_>>();
    assert_eq!(unordered(&p0), unordered(&p1), "seed {seed}: the same pairs conflict");
    // An event's precedence is the highest log holding it; the swap moves
    // only events whose highest log is i or i + 1.
    let (pr0, pr1) = (|id: &EventId| w.merge.precedence[id], |id: &EventId| ws.merge.precedence[id]);
    for (x, y, win0) in &p0 {
        let win1 = p1.iter().find(|q| q.0 == *x && q.1 == *y).unwrap().2;
        for e in [x, y] {
            if pr0(e) != pr1(e) {
                assert!([i, i + 1].contains(&(pr0(e) as usize)) && [i, i + 1].contains(&(pr1(e) as usize)), "seed {seed}");
            }
        }
        let (o0, o1) = (pr0(x).cmp(&pr0(y)), pr1(x).cmp(&pr1(y)));
        if o0 == o1 {
            assert_eq!(win1, *win0, "seed {seed}: same precedence order, same winner");
        } else if o0 == o1.reverse() {
            assert_ne!(win1, *win0, "seed {seed}: reversed precedence order, swapped winner");
            tally.swap_flips += 1;
        } else {
            tally.swap_ties += 1; // one event is in both swapped logs: decided by (t, id)
        }
    }
    // Conflicted = beaten in some pair, in both worlds.
    for (wd, p) in [(&w, &p0), (&ws, &p1)] {
        let losers: BTreeSet<EventId> = p.iter().map(|q| if q.2 == q.0 { q.1 } else { q.0 }).collect();
        assert_eq!(excluded_with(wd, |x| *x == Exclusion::Conflicted), losers);
    }

    tally.worlds += 1;
    tally.lines += w.merge.lines_in;
    tally.unique += r.unique;
    tally.applied += r.applied;
    tally.conflicted += r.conflicted;
    tally.conflict_pairs += w.merge.conflicts.len();
    tally.orphaned_merge += r.orphaned_merge;
    tally.orphaned_replay += r.orphaned_replay;
    tally.rejected += r.rejected;
    tally.duplicates += w.merge.duplicates_collapsed;
    tally.differing += w.merge.duplicates_differing.len();
    tally.drift_worlds += w.logs.iter().any(|l| l.header.base != w.manifest.base) as usize;
}

#[test]
fn merge_order_independence_10k_random_worlds() {
    let reg = toy_reg();
    let t0 = std::time::Instant::now();
    // Worlds are independent; each is checked single-threaded.
    use rayon::prelude::*;
    let tally = (0..10_000u64)
        .into_par_iter()
        .map(|seed| {
            let mut t = Tally::default();
            prop_world(seed, &reg, &mut t);
            t
        })
        .reduce(Tally::default, Tally::plus);
    println!("{tally:?} in {:.1} s", t0.elapsed().as_secs_f64());
    assert_eq!(tally.worlds, 10_000);
    assert_eq!(tally.unique, tally.applied + tally.conflicted + tally.orphaned_merge + tally.orphaned_replay + tally.rejected);
    for (name, v) in [
        ("conflicts", tally.conflict_pairs),
        ("merge orphans", tally.orphaned_merge),
        ("replay orphans", tally.orphaned_replay),
        ("rejected", tally.rejected),
        ("duplicates", tally.duplicates),
        ("differing duplicates", tally.differing),
        ("drift", tally.drift_worlds),
        ("swap flips", tally.swap_flips),
    ] {
        assert!(v > 100, "the generator exercises {name} ({v})");
    }
}

// ------------------------------------------------------------------ files on disk

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ws-merge-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Write `g` as a manifest plus log files, creating the files in a random order.
fn write_world(g: &Gen, dir: &Path, r: &mut Rng) -> PathBuf {
    let texts = g.texts();
    let mut m = g.manifest.clone();
    let mut order: Vec<usize> = (0..texts.len()).collect();
    r.shuffle(&mut order);
    for k in order {
        std::fs::write(dir.join(&m.logs[k].path), &texts[k]).unwrap();
        m.logs[k].b3 = Some(Log::parse(&texts[k]).unwrap().content_hash());
    }
    let p = dir.join("manifest.toml");
    std::fs::write(&p, m.to_toml()).unwrap();
    p
}

#[test]
fn worlds_on_disk_match_in_memory_and_ignore_file_order() {
    let reg = toy_reg();
    let dir = tmp("disk");
    let mut r = Rng(99);
    for seed in 20_000..20_200u64 {
        let g = random_world(seed);
        let w = g.world(&reg);
        let rep = w.check(&reg, true, 1);
        let d1 = dir.join(format!("{seed}-a"));
        let d2 = dir.join(format!("{seed}-b"));
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        let w1 = World::open_with(&write_world(&g, &d1, &mut r), &reg).unwrap();
        let w2 = World::open_with(&write_world(&g.permuted(&mut r), &d2, &mut r), &reg).unwrap();
        let sig = signature(&w, &rep);
        assert_eq!(signature(&w1, &w1.check(&reg, true, 1)), sig);
        assert_eq!(signature(&w2, &w2.check(&reg, true, 1)), sig);
    }
    // A wrong pin is refused.
    let g = random_world(7);
    let d = dir.join("pin");
    std::fs::create_dir_all(&d).unwrap();
    let p = write_world(&g, &d, &mut r);
    let path0 = d.join(&g.manifest.logs[0].path);
    let mut text = std::fs::read_to_string(&path0).unwrap();
    text.push_str(&grow(&obj(999), 0, 5, 0, vec![], "intruder").canonical_json());
    text.push('\n');
    std::fs::write(&path0, text).unwrap();
    assert!(World::open_with(&p, &reg).err().unwrap().contains("differs from the manifest"));
    std::fs::remove_dir_all(&dir).unwrap();
}

// ------------------------------------------------------------------ stw world check

fn run_check(manifest: &Path, json: &Path, threads: usize) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_stw-world"))
        .args(["check", manifest.to_str().unwrap(), "--json", json.to_str().unwrap(), "--threads", &threads.to_string()])
        .output()
        .expect("run stw-world");
    (out.status.code().unwrap_or(-1), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn check_cli_is_short_and_identical_on_1_and_16_threads() {
    let reg = toy_reg();
    // A world with every kind of finding: several random worlds' logs
    // stacked into one manifest (their targets are distinct).
    let mut big = random_world(1);
    for seed in 2..40u64 {
        let g = random_world(seed);
        for (k, (h, l)) in g.headers.into_iter().zip(g.lines).enumerate() {
            if k < big.lines.len() {
                big.lines[k].extend(l);
            } else {
                big.headers.push(h);
                big.lines.push(l);
                big.manifest.logs.push(ManifestLog { path: format!("{k}.jsonl"), b3: None });
            }
        }
    }
    big.manifest.present = SimTime(400 * Y);
    big.headers[1].base = "NP-1991-2020@old".into();
    let w = big.world(&reg);
    let rep = w.check(&reg, true, 1);
    assert!(rep.accounted);
    assert!(rep.conflicted > 0 && rep.orphaned_merge > 0 && rep.orphaned_replay > 0 && rep.rejected > 0, "{:?}", rep.lines);
    let dir = tmp("cli");
    let manifest = write_world(&big, &dir, &mut Rng(5));
    let (c1, out1) = run_check(&manifest, &dir.join("r1.json"), 1);
    let (c16, out16) = run_check(&manifest, &dir.join("r16.json"), 16);
    let (j1, j16) = (std::fs::read_to_string(dir.join("r1.json")).unwrap(), std::fs::read_to_string(dir.join("r16.json")).unwrap());
    print!("{out1}");
    println!("report {} B, {} distinct events", j1.len(), rep.unique);
    assert_eq!(j1, j16, "report differs between 1 and 16 threads");
    assert_eq!(j1.trim_end(), rep.to_json(true), "in-process report equals the binary's");
    assert_eq!((c1, c16), (1, 1), "issues reported");
    assert!(out1.lines().count() <= 20, "{} lines", out1.lines().count());
    assert_eq!(out1.lines().count(), out16.lines().count());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_two_trees_world() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/worlds/two-trees/manifest.toml");
    let dir = tmp("two-trees");
    let (code, out) = run_check(&manifest, &dir.join("r.json"), 2);
    print!("{out}");
    // growth@1 is not linked into stw-world: its events are merged
    // conservatively and reported as unverified, nothing else.
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("applied 2  conflicted 0  orphaned 0"));
    assert!(out.contains("unverified") && out.contains("trees-conifer/growth@1 x2"));
    std::fs::remove_dir_all(&dir).unwrap();
}
