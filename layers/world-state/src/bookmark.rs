//! Bookmarks (`stw.bookmark/1`, spec: Bookmarks): same file machinery as
//! logs, a separate stream, excluded from every state id. Resolving a pose
//! to ECEF needs `planet-shape` and is `flight-camera`'s job; this module
//! loads and validates.

use crate::event::{B3, SimTime, Target};
use crate::json::{self, Value, parse_dec_i64};
use std::path::Path;

pub const BOOKMARK_SCHEMA: &str = "stw.bookmark/1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pose {
    /// Only `"target-enu"` for now: offsets in the target anchor's local east-north-up frame.
    pub frame: String,
    pub offset_mm: [i64; 3],
    /// Binary angle units (2^32 = one turn).
    pub yaw: u32,
    pub pitch: u32,
    pub roll: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub name: String,
    pub target: Target,
    pub world: Option<B3>,
    pub t: Option<SimTime>,
    pub pose: Pose,
    pub author: String,
}

fn u32_of(v: Option<&Value>, what: &str) -> Result<u32, String> {
    v.and_then(Value::as_int).and_then(|n| u32::try_from(n).ok()).ok_or(format!("bookmark: {what} must be a u32"))
}

impl Bookmark {
    pub fn parse(line: &str) -> Result<Bookmark, String> {
        let v = json::parse(line).map_err(|e| e.to_string())?;
        let m = v.as_obj().ok_or("bookmark must be an object")?;
        for k in m.keys() {
            if !["schema", "name", "target", "world", "t", "pose", "author"].contains(&k.as_str()) {
                return Err(format!("bookmark: unknown field {k:?}"));
            }
        }
        let s = |k: &str| m.get(k).and_then(Value::as_str).ok_or(format!("bookmark: {k} must be a string"));
        if s("schema")? != BOOKMARK_SCHEMA {
            return Err(format!("bookmark schema must be {BOOKMARK_SCHEMA:?}"));
        }
        let p = m.get("pose").and_then(Value::as_obj).ok_or("bookmark: pose must be an object")?;
        let off = p.get("offset_mm").and_then(Value::as_arr).filter(|a| a.len() == 3).ok_or("bookmark: pose.offset_mm must be 3 decimal strings")?;
        let mut offset_mm = [0i64; 3];
        for (o, x) in offset_mm.iter_mut().zip(off) {
            *o = x.as_str().and_then(parse_dec_i64).ok_or("bookmark: offset_mm entries must be decimal i64 strings")?;
        }
        let frame = p.get("frame").and_then(Value::as_str).ok_or("bookmark: pose.frame")?.to_string();
        if frame != "target-enu" {
            return Err(format!("bookmark: unsupported pose frame {frame:?}"));
        }
        Ok(Bookmark {
            name: s("name")?.to_string(),
            target: Target::from_value(m.get("target").ok_or("bookmark: target missing")?)?,
            world: match m.get("world") {
                None => None,
                Some(w) => Some(w.as_str().and_then(B3::parse).ok_or("bookmark: world must be a b3 id")?),
            },
            t: match m.get("t") {
                None => None,
                Some(t) => Some(SimTime(t.as_str().and_then(parse_dec_i64).ok_or("bookmark: t must be a decimal i64 string")?)),
            },
            pose: Pose { frame, offset_mm, yaw: u32_of(p.get("yaw"), "yaw")?, pitch: u32_of(p.get("pitch"), "pitch")?, roll: u32_of(p.get("roll"), "roll")? },
            author: s("author")?.to_string(),
        })
    }

    pub fn canonical_json(&self) -> String {
        let mut pose = json::Map::new();
        pose.insert("frame".into(), Value::str(self.pose.frame.clone()));
        pose.insert("offset_mm".into(), Value::Arr(self.pose.offset_mm.iter().map(|o| Value::str(o.to_string())).collect()));
        pose.insert("yaw".into(), Value::Int(self.pose.yaw as i64));
        pose.insert("pitch".into(), Value::Int(self.pose.pitch as i64));
        pose.insert("roll".into(), Value::Int(self.pose.roll as i64));
        let mut m = json::Map::new();
        m.insert("schema".into(), Value::str(BOOKMARK_SCHEMA));
        m.insert("name".into(), Value::str(self.name.clone()));
        m.insert("target".into(), self.target.to_value());
        if let Some(w) = self.world {
            m.insert("world".into(), Value::str(w.to_string()));
        }
        if let Some(t) = self.t {
            m.insert("t".into(), Value::str(t.0.to_string()));
        }
        m.insert("pose".into(), Value::Obj(pose));
        m.insert("author".into(), Value::str(self.author.clone()));
        json::canonical(&Value::Obj(m))
    }
}

/// Load a `bookmarks.jsonl` file.
pub fn load(path: &Path) -> Result<Vec<Bookmark>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.split_terminator('\n').enumerate().map(|(n, l)| Bookmark::parse(l).map_err(|e| format!("line {}: {e}", n + 1))).collect()
}
