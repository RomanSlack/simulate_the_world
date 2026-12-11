//! `stw world check` (`world-state-0006`): conflicts, orphans, rejected
//! events (invalid or over the cost cap), env drift and simulations this
//! build cannot verify. A short summary for the terminal (at most about 20
//! lines) and every detail in a canonical JSON report.
//!
//! The report is a pure function of the world and the registered
//! simulations: no times, no thread count, sorted lists. Accounting
//! invariant (`accounted`): every distinct event is applied, conflicted,
//! orphaned (by the merge or at replay) or rejected.
//!
//! Env drift today means a log authored against another base build than
//! the world's: hermetic events keep the inputs they captured, live events
//! follow the current base. The geometric test from the spec (a base tree
//! now inside a grown crown) needs the owning layer's placement and is not
//! wired yet.

use crate::event::{Event, EventId, Target};
use crate::json::{self, Map, Value};
use crate::merge::Exclusion;
use crate::replay::{ReplayError, SimRegistry};
use crate::world::World;
use std::path::PathBuf;

pub const REPORT_SCHEMA: &str = "stw.world-check/1";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Merge,
    Replay,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrphanRow {
    pub event: EventId,
    pub stage: Stage,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct ReplaySection {
    pub targets: usize,
    pub replayed: usize,
    /// Groups not replayed because a simulation is not registered here.
    pub skipped: Vec<(Target, String)>,
    /// Any other replay error.
    pub failed: Vec<(Target, String)>,
}

#[derive(Debug)]
pub struct Report {
    pub json: Value,
    pub unique: usize,
    pub applied: usize,
    pub conflicted: usize,
    pub orphaned_merge: usize,
    pub orphaned_replay: usize,
    pub rejected: usize,
    pub accounted: bool,
    /// Summary lines (without the trailing "details:" line).
    pub lines: Vec<String>,
    /// Anything to act on (conflicts, orphans, rejections, drift, failed replays, differing duplicates).
    pub issues: bool,
}

fn short(id: &EventId) -> String {
    id.to_string()[..15].to_string()
}

fn target_str(t: &Target) -> String {
    json::canonical(&t.to_value())
}

fn clip(s: String, n: usize) -> String {
    if s.chars().count() <= n { s } else { s.chars().take(n - 3).collect::<String>() + "..." }
}

impl World {
    /// Check the world. `replay`: also replay every target at the present
    /// on an empty memory cache with `threads` threads, to find orphans
    /// whose precondition fails (the report does not depend on `threads`).
    pub fn check(&self, reg: &SimRegistry, replay: bool, threads: usize) -> Report {
        let m = &self.merge;
        let prec = |id: &EventId| m.precedence.get(id).copied().unwrap_or(0);
        let all: rustc_hash::FxHashMap<EventId, &Event> = self.events().iter().chain(m.excluded.iter().map(|(e, _)| e)).map(|e| (e.id, e)).collect();
        let find = |id: &EventId| -> &Event { all[id] };

        let mut orphans: Vec<OrphanRow> = Vec::new();
        let mut rejected: Vec<(EventId, String)> = Vec::new();
        let mut conflicted = 0;
        for (e, x) in &m.excluded {
            match x {
                Exclusion::Conflicted => conflicted += 1,
                Exclusion::Orphaned { missing } => {
                    orphans.push(OrphanRow { event: e.id, stage: Stage::Merge, reason: format!("ancestor {missing} is not in this world") })
                }
                Exclusion::Rejected(r) => rejected.push((e.id, r.clone())),
            }
        }
        let orphaned_merge = orphans.len();

        let mut rs = None;
        if replay {
            let results = if threads <= 1 {
                // No pool: a thread spawn per check dominates small worlds.
                let cache = crate::cache::Cache::memory();
                self.targets().iter().map(|t| (t.clone(), self.replay(reg, &cache, t, self.present))).collect()
            } else {
                crate::world::replay_clean(self, reg, self.targets(), threads)
            };
            let mut sec = ReplaySection { targets: results.len(), ..ReplaySection::default() };
            for (t, r) in results {
                match r {
                    Ok(res) => {
                        sec.replayed += 1;
                        for (id, why) in res.orphans {
                            orphans.push(OrphanRow { event: id, stage: Stage::Replay, reason: why });
                        }
                    }
                    Err(e @ (ReplayError::UnknownSim(_) | ReplayError::VersionMismatch { .. })) => sec.skipped.push((t, e.to_string())),
                    Err(ReplayError::EmptyHistory) => sec.replayed += 1, // every event is in the future
                    Err(e) => sec.failed.push((t, e.to_string())),
                }
            }
            rs = Some(sec);
        }
        orphans.sort();
        let orphaned_replay = orphans.len() - orphaned_merge;
        let applied = self.events().len() - orphaned_replay;
        let unique = self.events().len() + m.excluded.len();
        let accounted = unique == applied + conflicted + orphans.len() + rejected.len() && unique == m.lines_in - m.duplicates_collapsed;
        let future = self.events().iter().filter(|e| e.t > self.present).count();
        let drift: Vec<(usize, &crate::world::LogInfo)> =
            self.logs.iter().enumerate().filter(|(_, l)| l.header.base != self.manifest.base).collect();

        // ---------------------------------------------------------- JSON
        fn s(x: impl Into<String>) -> Value {
            Value::Str(x.into())
        }
        let int = |n: usize| Value::Int(n as i64);
        let mut j = Map::new();
        j.insert("schema".into(), s(REPORT_SCHEMA));
        j.insert("world_id".into(), s(self.id().to_string()));
        j.insert("name".into(), s(self.manifest.name.clone()));
        j.insert("base".into(), s(self.manifest.base.clone()));
        j.insert("present".into(), s(self.present.0.to_string()));
        j.insert("cost_cap_cpu_ms".into(), s(self.manifest.cost_cap_cpu_ms.to_string()));
        let logs: Vec<Value> = self
            .logs
            .iter()
            .enumerate()
            .map(|(p, l)| {
                let mut o = Map::new();
                o.insert("precedence".into(), int(p));
                o.insert("path".into(), s(l.path.clone()));
                o.insert("b3".into(), s(l.b3.to_string()));
                o.insert("log_id".into(), s(l.header.log_id.clone()));
                o.insert("author".into(), s(l.header.author.clone()));
                o.insert("base".into(), s(l.header.base.clone()));
                o.insert("lines".into(), int(l.lines));
                Value::Obj(o)
            })
            .collect();
        j.insert("logs".into(), Value::Arr(logs));
        let mut c = Map::new();
        for (k, v) in [
            ("lines_in", m.lines_in),
            ("duplicates_collapsed", m.duplicates_collapsed),
            ("unique", unique),
            ("applied", applied),
            ("conflicted", conflicted),
            ("orphaned_merge", orphaned_merge),
            ("orphaned_replay", orphaned_replay),
            ("rejected", rejected.len()),
            ("future", future),
            ("conflict_pairs", m.conflicts.len()),
        ] {
            c.insert(k.into(), int(v));
        }
        j.insert("counts".into(), Value::Obj(c));
        j.insert("accounted".into(), Value::Bool(accounted));
        let conflicts: Vec<Value> = m
            .conflicts
            .iter()
            .map(|cf| {
                let (w, l) = (find(&cf.winner), find(&cf.loser));
                let mut o = Map::new();
                o.insert("target".into(), cf.group.to_value());
                o.insert("winner".into(), s(cf.winner.to_string()));
                o.insert("loser".into(), s(cf.loser.to_string()));
                o.insert("winner_log".into(), int(prec(&cf.winner) as usize));
                o.insert("loser_log".into(), int(prec(&cf.loser) as usize));
                o.insert("winner_author".into(), s(w.author.clone()));
                o.insert("loser_author".into(), s(l.author.clone()));
                o.insert("winner_kind".into(), s(w.kind.name()));
                o.insert("loser_kind".into(), s(l.kind.name()));
                o.insert("rule".into(), s(cf.rule.name()));
                Value::Obj(o)
            })
            .collect();
        j.insert("conflicts".into(), Value::Arr(conflicts));
        let orph: Vec<Value> = orphans
            .iter()
            .map(|r| {
                let e = find(&r.event);
                let mut o = Map::new();
                o.insert("event".into(), s(r.event.to_string()));
                o.insert("target".into(), e.target.to_value());
                o.insert("log".into(), int(prec(&r.event) as usize));
                o.insert("author".into(), s(e.author.clone()));
                o.insert("stage".into(), s(if r.stage == Stage::Merge { "merge" } else { "replay" }));
                o.insert("reason".into(), s(r.reason.clone()));
                Value::Obj(o)
            })
            .collect();
        j.insert("orphans".into(), Value::Arr(orph));
        let rej: Vec<Value> = rejected
            .iter()
            .map(|(id, why)| {
                let e = find(id);
                let mut o = Map::new();
                o.insert("event".into(), s(id.to_string()));
                o.insert("target".into(), e.target.to_value());
                o.insert("log".into(), int(prec(id) as usize));
                o.insert("author".into(), s(e.author.clone()));
                o.insert("reason".into(), s(why.clone()));
                Value::Obj(o)
            })
            .collect();
        j.insert("rejected".into(), Value::Arr(rej));
        j.insert("duplicates_differing".into(), Value::Arr(m.duplicates_differing.iter().map(|id| s(id.to_string())).collect()));
        let unv: Vec<Value> = m
            .unverified
            .iter()
            .map(|u| {
                let mut o = Map::new();
                o.insert("sim".into(), s(u.sim.clone()));
                o.insert("events".into(), int(u.events));
                o.insert("reason".into(), s(u.reason.clone()));
                Value::Obj(o)
            })
            .collect();
        j.insert("unverified".into(), Value::Arr(unv));
        let dr: Vec<Value> = drift
            .iter()
            .map(|(p, l)| {
                let mut o = Map::new();
                o.insert("log".into(), int(*p));
                o.insert("log_base".into(), s(l.header.base.clone()));
                o.insert("world_base".into(), s(self.manifest.base.clone()));
                o.insert("hermetic".into(), int(l.hermetic));
                o.insert("live".into(), int(l.live));
                Value::Obj(o)
            })
            .collect();
        j.insert("env_drift".into(), Value::Arr(dr));
        j.insert(
            "replay".into(),
            match &rs {
                None => Value::Null,
                Some(r) => {
                    let pairs = |v: &[(Target, String)]| {
                        Value::Arr(
                            v.iter()
                                .map(|(t, e)| {
                                    let mut o = Map::new();
                                    o.insert("target".into(), t.to_value());
                                    o.insert("error".into(), s(e.clone()));
                                    Value::Obj(o)
                                })
                                .collect(),
                        )
                    };
                    let mut o = Map::new();
                    o.insert("targets".into(), int(r.targets));
                    o.insert("replayed".into(), int(r.replayed));
                    o.insert("skipped".into(), pairs(&r.skipped));
                    o.insert("failed".into(), pairs(&r.failed));
                    Value::Obj(o)
                }
            },
        );

        // ---------------------------------------------------------- summary
        // At most 3 + 3 * 3 + 1 + 1 + 3 = 17 lines, plus the caller's "details:" line.
        const SHOW: usize = 2;
        let mut lines = Vec::new();
        let name = if self.manifest.name.is_empty() { "(unnamed)" } else { &self.manifest.name };
        lines.push(format!("stw world check: {name}  world {}  base {}  present {}", short(&self.id()), self.manifest.base, self.present.0));
        lines.push(format!(
            "logs {}  lines {}  distinct events {}  duplicates collapsed {}{}",
            self.logs.len(),
            m.lines_in,
            unique,
            m.duplicates_collapsed,
            if m.duplicates_differing.is_empty() { String::new() } else { format!(" ({} with differing expect/sig)", m.duplicates_differing.len()) }
        ));
        lines.push(format!(
            "applied {applied}  conflicted {conflicted}  orphaned {} (merge {orphaned_merge}, replay {})  rejected {}  future {future}  accounted: {}",
            orphans.len(),
            if replay { orphaned_replay.to_string() } else { "not run".into() },
            rejected.len(),
            if accounted { "yes" } else { "NO" }
        ));
        if !m.conflicts.is_empty() {
            lines.push(format!("conflicts: {} pairs, {conflicted} events lose", m.conflicts.len()));
            for cf in m.conflicts.iter().take(SHOW) {
                let (w, l) = (find(&cf.winner), find(&cf.loser));
                lines.push(clip(
                    format!(
                        "  {} {} ({}, log {}) loses to {} {} ({}, log {}) by {} on {}",
                        l.kind.name(),
                        short(&cf.loser),
                        l.author,
                        prec(&cf.loser),
                        w.kind.name(),
                        short(&cf.winner),
                        w.author,
                        prec(&cf.winner),
                        cf.rule.name(),
                        target_str(&cf.group)
                    ),
                    200,
                ));
            }
        }
        if !orphans.is_empty() {
            lines.push(format!("orphans: {}", orphans.len()));
            for r in orphans.iter().take(SHOW) {
                lines.push(clip(format!("  {} ({}): {}", short(&r.event), if r.stage == Stage::Merge { "merge" } else { "replay" }, r.reason), 200));
            }
        }
        if !rejected.is_empty() {
            lines.push(format!("rejected: {} (cost cap {} ms)", rejected.len(), self.manifest.cost_cap_cpu_ms));
            for (id, why) in rejected.iter().take(SHOW) {
                lines.push(clip(format!("  {}: {why}", short(id)), 200));
            }
        }
        if let Some((p, l)) = drift.first() {
            let (h, lv) = drift.iter().fold((0, 0), |a, (_, l)| (a.0 + l.hermetic, a.1 + l.live));
            lines.push(clip(
                format!(
                    "env drift: {} logs on another base (first: log {p} on {:?}, world {:?}): {h} hermetic events keep captured inputs, {lv} live follow the current base",
                    drift.len(),
                    l.header.base,
                    self.manifest.base
                ),
                200,
            ));
        }
        if !m.unverified.is_empty() {
            let list: Vec<String> = m.unverified.iter().map(|u| format!("{} x{}", u.sim, u.events)).collect();
            lines.push(clip(format!("unverified (not registered in this build; merged conservatively, not validated or replayed): {}", list.join(", ")), 200));
        }
        if let Some(r) = &rs {
            lines.push(format!("replay: {} targets, {} replayed, {} skipped (simulation not registered), {} failed", r.targets, r.replayed, r.skipped.len(), r.failed.len()));
            for (t, e) in r.failed.iter().take(SHOW) {
                lines.push(clip(format!("  failed {}: {e}", target_str(t)), 200));
            }
        }
        let issues = !m.conflicts.is_empty()
            || !orphans.is_empty()
            || !rejected.is_empty()
            || !drift.is_empty()
            || !m.duplicates_differing.is_empty()
            || rs.as_ref().is_some_and(|r| !r.failed.is_empty())
            || !accounted;
        Report { json: Value::Obj(j), unique, applied, conflicted, orphaned_merge, orphaned_replay, rejected: rejected.len(), accounted, lines, issues }
    }
}

impl Report {
    /// Canonical JSON. `with_paths: false` drops log file paths (the
    /// merge-order property test renames files).
    pub fn to_json(&self, with_paths: bool) -> String {
        let mut v = self.json.clone();
        if !with_paths
            && let Value::Obj(m) = &mut v
                && let Some(Value::Arr(logs)) = m.get_mut("logs") {
                    for l in logs {
                        if let Value::Obj(o) = l {
                            o.remove("path");
                        }
                    }
                }
        json::canonical(&v)
    }
}

/// `stw world check <manifest> [--json PATH] [--threads N] [--no-replay]`.
/// Prints the summary, writes the JSON report (default
/// `$STW_DATA/reports/world-check/<name>-<world id 12 hex>.json`) and
/// returns the exit code: 0 clean, 1 issues reported, 2 the world could
/// not be opened. A front end passes the simulations it links in `reg`.
pub fn cli(args: &[String], reg: &SimRegistry) -> i32 {
    let mut manifest = None;
    let mut json_path = None;
    let mut threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let mut replay = true;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json_path = it.next().map(PathBuf::from),
            "--threads" => threads = it.next().and_then(|v| v.parse().ok()).unwrap_or(threads),
            "--no-replay" => replay = false,
            _ if manifest.is_none() => manifest = Some(PathBuf::from(a)),
            other => {
                eprintln!("unexpected argument {other:?}");
                return 2;
            }
        }
    }
    let Some(manifest) = manifest else {
        eprintln!("usage: check <manifest.toml> [--json PATH] [--threads N] [--no-replay]");
        return 2;
    };
    let world = match World::open_with(&manifest, reg) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("stw world check: {e}");
            return 2;
        }
    };
    let t0 = std::time::Instant::now();
    let report = world.check(reg, replay, threads);
    let path = json_path.unwrap_or_else(|| {
        let root = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/data/stw"));
        let name = if world.manifest.name.is_empty() { "world".to_string() } else { world.manifest.name.clone() };
        root.join("reports/world-check").join(format!("{name}-{}.json", &world.id().hex()[..12]))
    });
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = report.to_json(true);
    text.push('\n');
    if let Err(e) = std::fs::write(&path, text) {
        eprintln!("stw world check: cannot write {}: {e}", path.display());
        return 2;
    }
    for l in &report.lines {
        println!("{l}");
    }
    println!("details: {} (checked in {:.2} s, {threads} threads)", path.display(), t0.elapsed().as_secs_f64());
    if report.issues { 1 } else { 0 }
}
