//! Materialization cache: memory, plus an optional content-addressed disk
//! store at `$STW_DATA/cache/world-state/<2 hex>/<state_id hex>.zst`.
//!
//! Disk file: `b"STWS"`, u32 LE format version (1), u32 LE header length,
//! the header as canonical JSON `{encoding, orphans, sim, state_hash,
//! state_id}`, then the state encoding as one zstd frame. A load re-hashes
//! the decoded bytes and treats a mismatch as a miss (a corrupted file never
//! becomes state).
//!
//! Memory eviction is FIFO by insertion under a byte cap (default 512 MB,
//! the spec's hot-state RAM budget). Pinning and disk LRU are not done yet.

use crate::event::{B3, EventId, StateHash, StateId};
use crate::json::{self, Map, Value};
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MAGIC: &[u8; 4] = b"STWS";
const FORMAT: u32 = 1;
/// zstd level for checkpoints: 3 is the library default and keeps write cost
/// well under the replay cost; the cache is a cache, not an archive.
pub const ZSTD_LEVEL: i32 = 3;

#[derive(Clone, Debug)]
pub struct Entry {
    pub state_hash: StateHash,
    pub sim: String,
    pub orphans: Vec<(EventId, String)>,
    pub bytes: Arc<Vec<u8>>,
}

#[derive(Default)]
struct Mem {
    map: FxHashMap<StateId, Arc<Entry>>,
    order: VecDeque<StateId>,
    bytes: usize,
}

pub struct Cache {
    dir: Option<PathBuf>,
    mem: Mutex<Mem>,
    cap_bytes: usize,
    pub hits_mem: AtomicU64,
    pub hits_disk: AtomicU64,
    pub misses: AtomicU64,
    pub writes: AtomicU64,
}

impl Cache {
    /// Memory only.
    pub fn memory() -> Cache {
        Cache::new(None)
    }

    /// Memory plus a disk store rooted at `dir`.
    pub fn at(dir: &Path) -> Cache {
        Cache::new(Some(dir.to_path_buf()))
    }

    fn new(dir: Option<PathBuf>) -> Cache {
        Cache {
            dir,
            mem: Mutex::new(Mem::default()),
            cap_bytes: 512 << 20,
            hits_mem: AtomicU64::new(0),
            hits_disk: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            writes: AtomicU64::new(0),
        }
    }

    /// `$STW_DATA/cache/world-state` (default `/data/stw/cache/world-state`).
    pub fn default_dir() -> PathBuf {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/data/stw"));
        data.join("cache").join("world-state")
    }

    pub fn with_cap(mut self, bytes: usize) -> Cache {
        self.cap_bytes = bytes;
        self
    }

    pub fn path_of(dir: &Path, id: &StateId) -> PathBuf {
        let h = id.hex();
        dir.join(&h[..2]).join(format!("{h}.zst"))
    }

    pub fn get(&self, id: &StateId) -> Option<Arc<Entry>> {
        if let Some(e) = self.mem.lock().unwrap().map.get(id) {
            self.hits_mem.fetch_add(1, Ordering::Relaxed);
            return Some(e.clone());
        }
        if let Some(dir) = &self.dir
            && let Some(e) = read_file(&Cache::path_of(dir, id), id)
        {
            self.hits_disk.fetch_add(1, Ordering::Relaxed);
            let e = Arc::new(e);
            self.insert_mem(*id, e.clone());
            return Some(e);
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        None
    }

    pub fn put(&self, id: StateId, e: Entry) {
        self.writes.fetch_add(1, Ordering::Relaxed);
        if let Some(dir) = &self.dir {
            // A failed disk write only costs a future replay; never fail the replay for it.
            let _ = write_file(&Cache::path_of(dir, &id), &id, &e);
        }
        self.insert_mem(id, Arc::new(e));
    }

    fn insert_mem(&self, id: StateId, e: Arc<Entry>) {
        let mut m = self.mem.lock().unwrap();
        let n = e.bytes.len();
        if m.map.insert(id, e).is_none() {
            m.order.push_back(id);
            m.bytes += n;
        }
        while m.bytes > self.cap_bytes && m.order.len() > 1 {
            let old = m.order.pop_front().unwrap();
            if let Some(x) = m.map.remove(&old) {
                m.bytes -= x.bytes.len();
            }
        }
    }

    /// Drop the memory tier (the disk store stays).
    pub fn clear_memory(&self) {
        *self.mem.lock().unwrap() = Mem::default();
    }
}

fn header_json(id: &StateId, e: &Entry) -> String {
    let mut m = Map::new();
    m.insert("state_id".into(), Value::str(id.to_string()));
    m.insert("state_hash".into(), Value::str(e.state_hash.to_string()));
    m.insert("sim".into(), Value::str(e.sim.clone()));
    m.insert("encoding".into(), Value::Int(1));
    m.insert(
        "orphans".into(),
        Value::Arr(e.orphans.iter().map(|(i, w)| Value::Arr(vec![Value::str(i.to_string()), Value::str(w.clone())])).collect()),
    );
    json::canonical(&Value::Obj(m))
}

pub fn write_file(path: &Path, id: &StateId, e: &Entry) -> std::io::Result<()> {
    let header = header_json(id, e);
    let body = zstd::bulk::compress(&e.bytes, ZSTD_LEVEL)?;
    let mut out = Vec::with_capacity(12 + header.len() + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT.to_le_bytes());
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    // Write then rename, so a reader never sees a half-written file.
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, &out)?;
    std::fs::rename(&tmp, path)
}

pub fn read_file(path: &Path, id: &StateId) -> Option<Entry> {
    let b = std::fs::read(path).ok()?;
    decode_file(&b, id)
}

/// Parse and verify a cache file's bytes.
pub fn decode_file(b: &[u8], id: &StateId) -> Option<Entry> {
    if b.len() < 12 || &b[..4] != MAGIC || u32::from_le_bytes(b[4..8].try_into().ok()?) != FORMAT {
        return None;
    }
    let hl = u32::from_le_bytes(b[8..12].try_into().ok()?) as usize;
    let header = json::parse(std::str::from_utf8(b.get(12..12 + hl)?).ok()?).ok()?;
    let h = header.as_obj()?;
    if B3::parse(h.get("state_id")?.as_str()?)? != *id {
        return None;
    }
    let state_hash = B3::parse(h.get("state_hash")?.as_str()?)?;
    let sim = h.get("sim")?.as_str()?.to_string();
    let mut orphans = Vec::new();
    for o in h.get("orphans")?.as_arr()? {
        let o = o.as_arr()?;
        orphans.push((B3::parse(o.first()?.as_str()?)?, o.get(1)?.as_str()?.to_string()));
    }
    let bytes = zstd::stream::decode_all(&b[12 + hl..]).ok()?;
    if B3::of(&bytes) != state_hash {
        return None;
    }
    Some(Entry { state_hash, sim, orphans, bytes: Arc::new(bytes) })
}
