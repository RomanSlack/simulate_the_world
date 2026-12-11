//! A world: base build plus an ordered list of logs (`stw.world/1`), merged
//! per target, indexed by address, replayed on demand.
//!
//! Merging here is the minimum Two Trees needs: the union of all logs with
//! duplicate ids collapsed. Conflict resolution between concurrent branches
//! by log precedence is `world-state-0006`; until then [`World::open`]
//! refuses a world with two genesis events (`grow`, `grow-stand`, `spawn`)
//! on one target instead of guessing.

use crate::cache::Cache;
use crate::event::{B3, Event, EventId, Kind, SimTime, StateHash, StateId, Target};
use crate::index::{AddressIndex, AnyKey, NodeFlags};
use crate::json::{self, Map, Value, parse_dec_i64};
use crate::log::Log;
use crate::replay::{ReplayError, ReplayResult, Replayer, SimRegistry, Summary};
use rustc_hash::FxHashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use stw_procgen_core::CellKey;

pub const WORLD_SCHEMA: &str = "stw.world/1";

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
    /// part keys, on the placement cell and its ancestors), coarsest first.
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
}

/// The replay group of a target: parts replay with their object.
pub fn replay_key(t: &Target) -> Target {
    match t {
        Target::Part(p) => Target::Object(p.object),
        t => t.clone(),
    }
}

fn is_genesis(k: Kind) -> bool {
    matches!(k, Kind::Grow | Kind::GrowStand | Kind::Spawn)
}

impl World {
    /// A world from events (duplicates collapse), viewed at `present`.
    pub fn from_events(events: Vec<Event>, present: SimTime, id: B3) -> Result<World, String> {
        let mut seen = rustc_hash::FxHashSet::default();
        let mut uniq = Vec::with_capacity(events.len());
        let mut dups = 0;
        for e in events {
            if seen.insert(e.id) {
                uniq.push(e);
            } else {
                dups += 1;
            }
        }
        // Deterministic arena order regardless of file order: by id.
        uniq.sort_by(|a, b| a.id.cmp(&b.id));
        let index = AddressIndex::build(&uniq);
        let mut groups: FxHashMap<Target, Vec<u32>> = FxHashMap::default();
        for (n, e) in uniq.iter().enumerate() {
            groups.entry(replay_key(&e.target)).or_default().push(n as u32);
        }
        for (t, h) in groups.iter_mut() {
            sort_replay_order(&uniq, h);
            let genesis = h.iter().filter(|&&n| is_genesis(uniq[n as usize].kind)).count();
            if genesis > 1 {
                return Err(format!("{genesis} genesis events on {t:?}: conflict resolution is world-state-0006"));
            }
        }
        let mut targets: Vec<Target> = groups.keys().cloned().collect();
        targets.sort();
        Ok(World { events: uniq, index, histories: groups, targets, present, id, dir: None, duplicates_collapsed: dups })
    }

    /// Load a `stw.world/1` manifest (TOML): `schema`, `name`, `base`,
    /// `present` (decimal i64 ticks), and `[[logs]]` with `path` and `b3`
    /// (BLAKE3 of the file bytes), lowest precedence first.
    pub fn open(manifest: &Path) -> Result<World, String> {
        let text = std::fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let doc: toml::Table = text.parse().map_err(|e| format!("{}: {e}", manifest.display()))?;
        let s = |k: &str| doc.get(k).and_then(|v| v.as_str()).ok_or(format!("manifest: {k} must be a string"));
        if s("schema")? != WORLD_SCHEMA {
            return Err(format!("manifest schema must be {WORLD_SCHEMA:?}"));
        }
        let present = SimTime(parse_dec_i64(s("present")?).ok_or("manifest: present must be a decimal i64 string")?);
        let dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut logs_v = Vec::new();
        let mut events = Vec::new();
        for l in doc.get("logs").and_then(|v| v.as_array()).ok_or("manifest: [[logs]] missing")? {
            let path = l.get("path").and_then(|v| v.as_str()).ok_or("manifest: logs.path")?;
            let want = l.get("b3").and_then(|v| v.as_str()).and_then(B3::parse).ok_or("manifest: logs.b3")?;
            let bytes = std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))?;
            if B3::of(&bytes) != want {
                return Err(format!("{path}: content hash {} differs from the manifest's {want}", B3::of(&bytes)));
            }
            let log = Log::parse(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?).map_err(|e| format!("{path}: {e}"))?;
            events.extend(log.events);
            let mut m = Map::new();
            m.insert("path".into(), Value::str(path));
            m.insert("b3".into(), Value::str(want.to_string()));
            logs_v.push(Value::Obj(m));
        }
        // world_id: BLAKE3 of the canonical JSON of the manifest's meaning.
        let mut m = Map::new();
        m.insert("schema".into(), Value::str(WORLD_SCHEMA));
        m.insert("base".into(), Value::str(s("base")?));
        m.insert("present".into(), Value::str(present.0.to_string()));
        m.insert("logs".into(), Value::Arr(logs_v));
        let id = B3::of(json::canonical(&Value::Obj(m)).as_bytes());
        let mut w = World::from_events(events, present, id)?;
        w.dir = Some(dir);
        Ok(w)
    }

    pub fn id(&self) -> B3 {
        self.id
    }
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
        let pick = |hs: &[u32]| -> Vec<&Event> {
            let mut v: Vec<&Event> = hs.iter().map(|&n| &self.events[n as usize]).filter(|e| e.t <= t).collect();
            v.sort_by(|a, b| (a.t, a.id).cmp(&(b.t, b.id)));
            v
        };
        let own = pick(self.index.own(&key));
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

/// Sort handles by (t, topological rank in the `after` graph, id).
fn sort_replay_order(events: &[Event], h: &mut [u32]) {
    let pos: FxHashMap<EventId, u32> = h.iter().map(|&n| (events[n as usize].id, n)).collect();
    let mut rank: FxHashMap<u32, u32> = FxHashMap::default();
    fn rank_of(n: u32, events: &[Event], pos: &FxHashMap<EventId, u32>, rank: &mut FxHashMap<u32, u32>, depth: usize) -> u32 {
        if let Some(&r) = rank.get(&n) {
            return r;
        }
        // Ids are content hashes, so the after graph cannot have a cycle; the depth cap is a guard.
        let mut r = 0;
        if depth < 100_000 {
            for p in &events[n as usize].after {
                if let Some(&pn) = pos.get(p) {
                    r = r.max(rank_of(pn, events, pos, rank, depth + 1) + 1);
                }
            }
        }
        rank.insert(n, r);
        r
    }
    for &n in h.iter() {
        rank_of(n, events, &pos, &mut rank, 0);
    }
    h.sort_by(|&a, &b| {
        let (ea, eb) = (&events[a as usize], &events[b as usize]);
        (ea.t, rank[&a], ea.id).cmp(&(eb.t, rank[&b], eb.id))
    });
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
