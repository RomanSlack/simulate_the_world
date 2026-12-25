//! A world: base build plus an ordered list of logs (`stw.world/1`), merged
//! per target ([`crate::merge`]), indexed by address, replayed on demand.

use crate::cache::Cache;
use crate::event::{B3, Event, EventId, InputMode, SimTime, StateHash, StateId, Target};
use crate::index::{AddressIndex, AnyKey, NodeFlags};
use crate::json::{self, Map, Value, parse_dec_i64};
use crate::log::{Log, LogHeader};
use crate::merge::{self, Merged};
use crate::replay::{ReplayError, ReplayResult, Replayer, SimRegistry, Summary};
use rustc_hash::FxHashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use stw_procgen_core::CellKey;

pub const WORLD_SCHEMA: &str = "stw.world/1";

/// Default per-event cost cap (spec: 60 CPU seconds on the reference machine).
pub const DEFAULT_COST_CAP_CPU_MS: u64 = 60_000;

/// One `[[logs]]` entry of a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestLog {
    /// Relative to the manifest's directory.
    pub path: String,
    /// The log's content hash ([`Log::content_hash`]); `None` only for
    /// in-memory worlds built by tools and tests.
    pub b3: Option<B3>,
}

/// A parsed `stw.world/1` manifest (TOML).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    /// Base world build, e.g. `"NP-1991-2020@<build>"`.
    pub base: String,
    /// World time the world is viewed at.
    pub present: SimTime,
    /// Events whose simulation estimates more than this are rejected.
    pub cost_cap_cpu_ms: u64,
    /// Lowest precedence first.
    pub logs: Vec<ManifestLog>,
}

impl Manifest {
    /// Keys: `schema`, `name`, `base`, `present` (decimal i64 ticks),
    /// optional `cost_cap_cpu_ms` (integer, default 60000), and `[[logs]]`
    /// with `path` and `b3`, lowest precedence first.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let doc: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
        for k in doc.keys() {
            if !["schema", "name", "base", "present", "cost_cap_cpu_ms", "logs"].contains(&k.as_str()) {
                return Err(format!("manifest: unknown key {k:?}"));
            }
        }
        let s = |k: &str| doc.get(k).and_then(|v| v.as_str()).ok_or(format!("manifest: {k} must be a string"));
        if s("schema")? != WORLD_SCHEMA {
            return Err(format!("manifest schema must be {WORLD_SCHEMA:?}"));
        }
        let present = SimTime(parse_dec_i64(s("present")?).ok_or("manifest: present must be a decimal i64 string")?);
        let cost_cap_cpu_ms = match doc.get("cost_cap_cpu_ms") {
            None => DEFAULT_COST_CAP_CPU_MS,
            Some(v) => v.as_integer().and_then(|n| u64::try_from(n).ok()).ok_or("manifest: cost_cap_cpu_ms must be a non-negative integer")?,
        };
        let mut logs = Vec::new();
        for l in doc.get("logs").and_then(|v| v.as_array()).ok_or("manifest: [[logs]] missing")? {
            let path = l.get("path").and_then(|v| v.as_str()).ok_or("manifest: logs.path must be a string")?;
            let b3 = l.get("b3").and_then(|v| v.as_str()).and_then(B3::parse).ok_or("manifest: logs.b3 must be a b3 hash")?;
            logs.push(ManifestLog { path: path.into(), b3: Some(b3) });
        }
        Ok(Manifest { name: s("name")?.into(), base: s("base")?.into(), present, cost_cap_cpu_ms, logs })
    }

    /// TOML that [`Manifest::parse`] reads back (an unpinned log is written without `b3`, which `parse` refuses).
    pub fn to_toml(&self) -> String {
        let q = |s: &str| toml::Value::String(s.into()).to_string();
        let mut t = format!(
            "schema = {}\nname = {}\nbase = {}\npresent = {}\ncost_cap_cpu_ms = {}\n",
            q(WORLD_SCHEMA),
            q(&self.name),
            q(&self.base),
            q(&self.present.0.to_string()),
            self.cost_cap_cpu_ms
        );
        for l in &self.logs {
            t.push_str(&format!("\n[[logs]]\npath = {}\n", q(&l.path)));
            if let Some(b) = l.b3 {
                t.push_str(&format!("b3 = {}\n", q(&b.to_string())));
            }
        }
        t
    }
}

/// What the world knows about one of its logs.
#[derive(Clone, Debug)]
pub struct LogInfo {
    pub path: String,
    pub header: LogHeader,
    /// Content hash, as pinned.
    pub b3: B3,
    /// Event lines in the file.
    pub lines: usize,
    /// Distinct events in this log by input mode.
    pub hermetic: usize,
    pub live: usize,
}

/// Materialized state handed to generators.
#[derive(Clone, Debug)]
pub struct StateRef {
    pub state_id: StateId,
    pub state_hash: StateHash,
    pub bytes: Arc<Vec<u8>>,
}

/// What a generator sees for one key (spec: How events reach generators).
#[derive(Debug, Default)]
pub struct EventView<'a> {
    /// Events whose target is exactly this key (an object of an `objects` target included), replay order.
    pub own: Vec<&'a Event>,
    /// `cell`/`region` events on this cell's ancestors (or, for object and
    /// part keys, on the placement cell and its ancestors), coarsest first, one cell's in
    /// replay order.
    pub inherited: Vec<&'a Event>,
    /// Not wired yet (needs streaming's state pool); generators fall back to `own`.
    pub state: Option<StateRef>,
    /// Not wired yet (descendant summaries folded up the hierarchy).
    pub summaries: Vec<Summary>,
}

impl EventView<'_> {
    /// Empty view = pure base world.
    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.inherited.is_empty() && self.state.is_none() && self.summaries.is_empty()
    }
}

pub struct World {
    /// Applied events (the merged history), sorted by id.
    events: Vec<Event>,
    index: AddressIndex,
    /// Replay groups (a part's events replay with its object), handles in replay order.
    histories: FxHashMap<Target, Vec<u32>>,
    targets: Vec<Target>,
    /// World time the manifest is viewed at.
    pub present: SimTime,
    id: B3,
    pub dir: Option<PathBuf>,
    pub duplicates_collapsed: usize,
    pub manifest: Manifest,
    /// Logs in precedence order (lowest first).
    pub logs: Vec<LogInfo>,
    /// Everything the merge decided besides the applied events (`merge.applied` is moved out and empty).
    pub merge: Merged,
}

/// The replay group of a target: parts replay with their object.
pub fn replay_key(t: &Target) -> Target {
    match t {
        Target::Part(p) => Target::Object(p.object),
        t => t.clone(),
    }
}

impl World {
    /// A world from loose events treated as one log, viewed at `present`,
    /// merged without registered simulations: nothing commutes and nothing
    /// is validated (see [`crate::merge`]), so of two concurrent events on
    /// one target the earlier `t`, then the smaller id, is applied.
    pub fn from_events(events: Vec<Event>, present: SimTime, id: B3) -> Result<World, String> {
        World::from_events_with(events, present, id, &SimRegistry::new())
    }

    /// [`World::from_events`] merged with the simulations of `reg` (their
    /// commute declarations and validation; no cost cap).
    pub fn from_events_with(events: Vec<Event>, present: SimTime, id: B3, reg: &SimRegistry) -> Result<World, String> {
        let header = LogHeader { log_id: "events".into(), author: String::new(), base: String::new() };
        let lines = events.len();
        let manifest = Manifest {
            name: String::new(),
            base: String::new(),
            present,
            cost_cap_cpu_ms: u64::MAX,
            logs: vec![ManifestLog { path: String::new(), b3: None }],
        };
        let mut w = World::assemble(manifest, vec![(Log { header, events }, lines)], reg)?;
        w.id = id;
        Ok(w)
    }

    /// Load a manifest without registered simulations (the conservative
    /// merge of [`World::from_events`]). Use [`World::open_with`] when the
    /// world's simulations are registered.
    pub fn open(manifest: &Path) -> Result<World, String> {
        World::open_with(manifest, &SimRegistry::new())
    }

    /// Load a `stw.world/1` manifest, verify every log's content hash, and
    /// merge with the commute declarations, validation and cost estimates
    /// of the simulations registered in `reg`.
    pub fn open_with(manifest: &Path, reg: &SimRegistry) -> Result<World, String> {
        let text = std::fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut texts = Vec::new();
        for l in &m.logs {
            texts.push(std::fs::read_to_string(dir.join(&l.path)).map_err(|e| format!("{}: {e}", l.path))?);
        }
        let mut w = World::build(m, &texts, reg)?;
        w.dir = Some(dir);
        Ok(w)
    }

    /// A world from a manifest and the text of each of its logs (same order).
    pub fn build(manifest: Manifest, texts: &[String], reg: &SimRegistry) -> Result<World, String> {
        if texts.len() != manifest.logs.len() {
            return Err(format!("{} log texts for {} manifest logs", texts.len(), manifest.logs.len()));
        }
        let mut logs = Vec::new();
        for (l, text) in manifest.logs.iter().zip(texts) {
            let log = Log::parse(text).map_err(|e| format!("{}: {e}", l.path))?;
            let lines = log.events.len();
            logs.push((log, lines));
        }
        World::assemble(manifest, logs, reg)
    }

    fn assemble(manifest: Manifest, logs: Vec<(Log, usize)>, reg: &SimRegistry) -> Result<World, String> {
        let mut infos = Vec::new();
        for ((log, lines), ml) in logs.iter().zip(&manifest.logs) {
            let b3 = log.content_hash();
            if let Some(want) = ml.b3
                && want != b3 {
                    return Err(format!("{}: content hash {b3} differs from the manifest's {want}", ml.path));
                }
            let mut ids: Vec<(EventId, bool)> = log.events.iter().map(|e| (e.id, e.inputs.mode == InputMode::Live)).collect();
            ids.sort();
            ids.dedup();
            let live = ids.iter().filter(|x| x.1).count();
            infos.push(LogInfo { path: ml.path.clone(), header: log.header.clone(), b3, lines: *lines, hermetic: ids.len() - live, live });
        }
        // world_id: BLAKE3 of the canonical JSON of the manifest's meaning.
        // File names are not part of it (a renamed log is the same world);
        // log content hashes are, in precedence order.
        let mut m = Map::new();
        m.insert("schema".into(), Value::str(WORLD_SCHEMA));
        m.insert("base".into(), Value::str(manifest.base.clone()));
        m.insert("present".into(), Value::str(manifest.present.0.to_string()));
        m.insert("cost_cap_cpu_ms".into(), Value::str(manifest.cost_cap_cpu_ms.to_string()));
        m.insert("logs".into(), Value::Arr(infos.iter().map(|i| Value::str(i.b3.to_string())).collect()));
        let id = B3::of(json::canonical(&Value::Obj(m)).as_bytes());

        let logs: Vec<Log> = logs.into_iter().map(|(l, _)| l).collect();
        let mut merged = merge::merge(&logs, reg, manifest.cost_cap_cpu_ms);
        let events = std::mem::take(&mut merged.applied);
        let rank = causal_ranks(events.iter().chain(merged.excluded.iter().map(|(e, _)| e)));
        let replay_order = |n: u32| {
            let e = &events[n as usize];
            (e.t, rank[&e.id], e.id)
        };
        let mut index = AddressIndex::build(&events);
        index.sort_events_by_key(replay_order);
        let mut groups: FxHashMap<Target, Vec<u32>> = FxHashMap::default();
        for (n, e) in events.iter().enumerate() {
            groups.entry(replay_key(&e.target)).or_default().push(n as u32);
        }
        for h in groups.values_mut() {
            h.sort_by_key(|&n| replay_order(n));
        }
        let mut targets: Vec<Target> = groups.keys().cloned().collect();
        targets.sort();
        Ok(World {
            events,
            index,
            histories: groups,
            targets,
            present: manifest.present,
            id,
            dir: None,
            duplicates_collapsed: merged.duplicates_collapsed,
            manifest,
            logs: infos,
            merge: merged,
        })
    }

    pub fn id(&self) -> B3 {
        self.id
    }
    /// The merged history's events, sorted by id.
    pub fn events(&self) -> &[Event] {
        &self.events
    }
    pub fn event(&self, id: &EventId) -> Option<&Event> {
        self.events.binary_search_by(|e| e.id.cmp(id)).ok().map(|n| &self.events[n])
    }
    /// Replay groups, sorted.
    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    /// Merged history of a replay group in replay order.
    pub fn history(&self, target: &Target) -> Vec<&Event> {
        self.histories.get(&replay_key(target)).map(|h| h.iter().map(|&n| &self.events[n as usize]).collect()).unwrap_or_default()
    }

    /// Flags for a newly allocated node.
    pub fn subtree_has_events(&self, key: CellKey) -> NodeFlags {
        self.index.subtree_flags(key)
    }

    pub fn index(&self) -> &AddressIndex {
        &self.index
    }

    /// The generator's view of `key` at world time `t`.
    pub fn view(&self, key: AnyKey, t: SimTime) -> EventView<'_> {
        let own = self.index.own(&key).iter().map(|&n| &self.events[n as usize]).filter(|e| e.t <= t).collect();
        let cell = match key {
            AnyKey::Cell(c) => c,
            AnyKey::Object(o) => o.cell,
            AnyKey::Part(p) => p.object.cell,
        };
        let mut inherited: Vec<&Event> = self
            .index
            .inherited(cell)
            .into_iter()
            .map(|n| &self.events[n as usize])
            .filter(|e| e.t <= t && !(matches!(key, AnyKey::Cell(_)) && e.target == Target::Cell(cell)))
            .collect();
        let mut seen = rustc_hash::FxHashSet::default();
        inherited.retain(|e| seen.insert(e.id)); // a region listing two ancestors of this cell
        EventView { own, inherited, state: None, summaries: Vec::new() }
    }

    /// Replay one group at `t`.
    pub fn replay(&self, reg: &SimRegistry, cache: &Cache, target: &Target, t: SimTime) -> Result<ReplayResult, ReplayError> {
        Replayer { reg, cache }.replay(&replay_key(target), &self.history(target), t)
    }
}

/// Topological rank of every event in the world's `after` graph: 0 without known parents, else
/// one more than the highest parent. Replay order is (t, rank, id), so at one instant a cause
/// comes before its effect also when the link runs through another object or an excluded event.
/// Iterative: a long linear history must not overflow the stack.
fn causal_ranks<'a>(events: impl Iterator<Item = &'a Event>) -> FxHashMap<EventId, u32> {
    let after: FxHashMap<EventId, &[EventId]> = events.map(|e| (e.id, e.after.as_slice())).collect();
    let mut rank: FxHashMap<EventId, u32> = FxHashMap::default();
    for &root in after.keys() {
        let mut stack = vec![root];
        while let Some(&id) = stack.last() {
            let parents = after[&id].iter().filter(|p| after.contains_key(p));
            // Ids are content hashes, so the graph has no cycle and every parent gets a rank.
            let open: Vec<EventId> = parents.clone().filter(|p| !rank.contains_key(p)).copied().collect();
            if open.is_empty() {
                rank.insert(id, parents.map(|p| rank[p] + 1).max().unwrap_or(0));
                stack.pop();
            } else {
                stack.extend(open);
            }
        }
    }
    rank
}

/// Bench entry point: rebuild `targets` at the world's present time on an
/// empty memory-only cache with a `threads`-thread pool (replays of
/// different targets run in parallel, and the simulation's own parallel
/// work runs in the same pool).
pub fn replay_clean(world: &World, reg: &SimRegistry, targets: &[Target], threads: usize) -> Vec<(Target, Result<ReplayResult, ReplayError>)> {
    use rayon::prelude::*;
    let cache = Cache::memory();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("thread pool");
    pool.install(|| targets.par_iter().map(|t| (t.clone(), world.replay(reg, &cache, t, world.present))).collect())
}
