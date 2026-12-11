//! `stw.log/1`: one contributor's append-only JSONL file. Line 1 is the
//! header `{schema, log_id, author, base}`, every further line one event in
//! canonical JSON.

use crate::event::{B3, Error, Event};
use crate::json::{self, Map, Value};
use std::path::Path;

pub const LOG_SCHEMA: &str = "stw.log/1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogHeader {
    pub log_id: String,
    pub author: String,
    /// Base world build, e.g. `"NP-1991-2020@<build>"`.
    pub base: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    pub header: LogHeader,
    pub events: Vec<Event>,
}

impl LogHeader {
    pub fn canonical_json(&self) -> String {
        let mut m = Map::new();
        m.insert("schema".into(), Value::str(LOG_SCHEMA));
        m.insert("log_id".into(), Value::str(self.log_id.clone()));
        m.insert("author".into(), Value::str(self.author.clone()));
        m.insert("base".into(), Value::str(self.base.clone()));
        json::canonical(&Value::Obj(m))
    }

    fn parse(s: &str) -> Result<LogHeader, Error> {
        let v = json::parse(s)?;
        let m = v.as_obj().ok_or_else(|| Error::Schema("log header must be an object".into()))?;
        let get = |k: &str| {
            m.get(k).and_then(Value::as_str).map(str::to_string).ok_or_else(|| Error::Schema(format!("log header: {k} must be a string")))
        };
        if get("schema")? != LOG_SCHEMA {
            return Err(Error::Schema(format!("log header schema must be {LOG_SCHEMA:?}")));
        }
        if m.len() != 4 {
            return Err(Error::Schema("log header has unknown fields".into()));
        }
        Ok(LogHeader { log_id: get("log_id")?, author: get("author")?, base: get("base")? })
    }
}

impl Log {
    /// Parse JSONL text. Blank lines are not allowed (an append-only file
    /// with holes is a corrupted file).
    pub fn parse(text: &str) -> Result<Log, Error> {
        let mut lines = text.split_terminator('\n');
        let header = LogHeader::parse(lines.next().ok_or_else(|| Error::Schema("empty log".into()))?)?;
        let mut events = Vec::new();
        for (n, line) in lines.enumerate() {
            events.push(Event::parse(line).map_err(|e| Error::Schema(format!("log line {}: {e}", n + 2)))?);
        }
        Ok(Log { header, events })
    }

    pub fn read(path: &Path) -> Result<Log, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::Schema(format!("{}: {e}", path.display())))?;
        Log::parse(&text)
    }

    /// The log's content hash, the pin a world manifest stores
    /// (`world-state-0006`): BLAKE3 of [`Log::canonical_jsonl`]. Line order,
    /// JSON layout and repeated identical lines do not change it; any change
    /// to a record (an `expect` included) does.
    pub fn content_hash(&self) -> B3 {
        B3::of(self.canonical_jsonl().as_bytes())
    }

    /// The log's canonical form: canonical header line, then the distinct
    /// canonical event lines sorted by (event id, line bytes), each with a
    /// trailing newline. A log written this way has a file hash equal to its
    /// content hash.
    pub fn canonical_jsonl(&self) -> String {
        let mut lines: Vec<(B3, String)> = self.events.iter().map(|e| (e.id, e.canonical_json())).collect();
        lines.sort_unstable();
        lines.dedup();
        let mut s = self.header.canonical_json();
        s.push('\n');
        for (_, l) in lines {
            s.push_str(&l);
            s.push('\n');
        }
        s
    }

    /// Canonical JSONL, one line per record in the log's own order, trailing newline.
    pub fn to_jsonl(&self) -> String {
        let mut s = self.header.canonical_json();
        s.push('\n');
        for e in &self.events {
            s.push_str(&e.canonical_json());
            s.push('\n');
        }
        s
    }
}
