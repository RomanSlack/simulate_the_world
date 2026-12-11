//! Schema `stw.event/1` (spec: Event model sections 1 and 2).

use crate::json::{self, Map, Value, parse_dec_i64, parse_dec_u64};
use crate::layers::{layer_id, layer_name};
use std::fmt;
use stw_procgen_core::{CellKey, ObjectKey, PartKey};

pub const EVENT_SCHEMA: &str = "stw.event/1";

// ------------------------------------------------------------- hashes

/// A BLAKE3-256 digest, written `"b3:" + 64 lowercase hex`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct B3(pub [u8; 32]);

/// Content address of an event: BLAKE3 of its canonical JSON without `id`, `sig`, `expect`.
pub type EventId = B3;
/// Address of a replay input set (target, replayed event ids, time, live dependencies).
pub type StateId = B3;
/// BLAKE3 of a simulation's canonical state encoding.
pub type StateHash = B3;

impl B3 {
    pub fn of(bytes: &[u8]) -> B3 {
        B3(*blake3::hash(bytes).as_bytes())
    }
    pub fn hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in self.0 {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }
    pub fn parse(s: &str) -> Option<B3> {
        let h = s.strip_prefix("b3:")?;
        if h.len() != 64 || !h.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        let mut out = [0u8; 32];
        for (k, o) in out.iter_mut().enumerate() {
            *o = u8::from_str_radix(&h[2 * k..2 * k + 2], 16).ok()?;
        }
        Some(B3(out))
    }
}

impl fmt::Display for B3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b3:{}", self.hex())
    }
}

impl fmt::Debug for B3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b3:{}..", &self.hex()[..12])
    }
}

// ------------------------------------------------------------- time

/// World time in ticks: microseconds since J2000.0 TT. Stand-in for
/// `core-coords`' `SimTime` (core-coords-0006) with the same meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SimTime(pub i64);

/// One Julian year (365.25 days) in ticks.
pub const TICKS_PER_YEAR: i64 = 31_557_600_000_000;

// ------------------------------------------------------------- kinds and sims

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Grow,
    GrowStand,
    BreakLimb,
    Fell,
    Remove,
    Spawn,
    Erode,
    Snapshot,
}

impl Kind {
    pub const ALL: [Kind; 8] =
        [Kind::Grow, Kind::GrowStand, Kind::BreakLimb, Kind::Fell, Kind::Remove, Kind::Spawn, Kind::Erode, Kind::Snapshot];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Grow => "grow",
            Kind::GrowStand => "grow-stand",
            Kind::BreakLimb => "break-limb",
            Kind::Fell => "fell",
            Kind::Remove => "remove",
            Kind::Spawn => "spawn",
            Kind::Erode => "erode",
            Kind::Snapshot => "snapshot",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// `"<layer>/<name>@<N>"`, N >= 1.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SimId {
    pub layer: String,
    pub name: String,
    pub version: u32,
}

impl SimId {
    pub fn new(layer: &str, name: &str, version: u32) -> SimId {
        SimId { layer: layer.into(), name: name.into(), version }
    }
    pub fn parse(s: &str) -> Option<SimId> {
        let (path, ver) = s.rsplit_once('@')?;
        let (layer, name) = path.split_once('/')?;
        let ok = |p: &str| !p.is_empty() && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
        if !ok(layer) || !ok(name) {
            return None;
        }
        let version = parse_dec_u64(ver)?;
        if version == 0 || version > u32::MAX as u64 {
            return None;
        }
        Some(SimId { layer: layer.into(), name: name.into(), version: version as u32 })
    }
    /// Same simulation, any version.
    pub fn family(&self) -> String {
        format!("{}/{}", self.layer, self.name)
    }
}

impl fmt::Display for SimId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}@{}", self.layer, self.name, self.version)
    }
}

// ------------------------------------------------------------- targets

/// Address of an event (ADR 0006).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    Cell(CellKey),
    Region(Vec<CellKey>),
    Object(ObjectKey),
    Objects(Vec<ObjectKey>),
    Part(PartKey),
}

impl Target {
    /// Words for hashing (`state_id`): a tag, then each key's words.
    pub fn words(&self) -> Vec<u32> {
        let mut w = Vec::new();
        match self {
            Target::Cell(k) => {
                w.push(1);
                w.extend(k.words());
            }
            Target::Region(ks) => {
                w.push(2);
                w.push(ks.len() as u32);
                ks.iter().for_each(|k| w.extend(k.words()));
            }
            Target::Object(o) => {
                w.push(3);
                w.extend(o.words());
            }
            Target::Objects(os) => {
                w.push(4);
                w.push(os.len() as u32);
                os.iter().for_each(|o| w.extend(o.words()));
            }
            Target::Part(p) => {
                w.push(5);
                w.extend(p.words());
            }
        }
        w
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        match self {
            Target::Cell(k) => m.insert("cell".into(), cell_value(k)),
            Target::Region(ks) => {
                let mut r = Map::new();
                r.insert("cells".into(), Value::Arr(ks.iter().map(cell_value).collect()));
                m.insert("region".into(), Value::Obj(r))
            }
            Target::Object(o) => m.insert("object".into(), object_value(o)),
            Target::Objects(os) => m.insert("objects".into(), Value::Arr(os.iter().map(object_value).collect())),
            Target::Part(p) => {
                let mut pm = Map::new();
                pm.insert("object".into(), object_value(&p.object));
                pm.insert("path".into(), Value::str(p.path.to_string()));
                pm.insert("surf_level".into(), Value::Int(p.surf_level as i64));
                pm.insert("u".into(), Value::Int(p.u as i64));
                pm.insert("v".into(), Value::Int(p.v as i64));
                m.insert("part".into(), Value::Obj(pm))
            }
        };
        Value::Obj(m)
    }

    pub fn from_value(v: &Value) -> Result<Target, String> {
        let m = v.as_obj().ok_or("target must be an object")?;
        if m.len() != 1 {
            return Err("target must have exactly one of cell, region, object, objects, part".into());
        }
        let (k, x) = m.iter().next().unwrap();
        Ok(match k.as_str() {
            "cell" => Target::Cell(cell_from(x)?),
            "region" => {
                let r = x.as_obj().ok_or("region must be an object")?;
                only_keys(r, &["cells"], "region")?;
                let cells = r.get("cells").and_then(Value::as_arr).ok_or("region.cells must be an array")?;
                if cells.is_empty() {
                    return Err("region.cells is empty".into());
                }
                Target::Region(cells.iter().map(cell_from).collect::<Result<_, _>>()?)
            }
            "object" => Target::Object(object_from(x)?),
            "objects" => {
                let a = x.as_arr().ok_or("objects must be an array")?;
                if a.is_empty() {
                    return Err("objects is empty".into());
                }
                Target::Objects(a.iter().map(object_from).collect::<Result<_, _>>()?)
            }
            "part" => {
                let p = x.as_obj().ok_or("part must be an object")?;
                only_keys(p, &["object", "path", "surf_level", "u", "v"], "part")?;
                let get = |n: &str| p.get(n).ok_or(format!("part.{n} missing"));
                Target::Part(PartKey {
                    object: object_from(get("object")?)?,
                    path: get("path")?.as_str().and_then(parse_dec_u64).ok_or("part.path must be a decimal u64 string")?,
                    surf_level: u8_from(get("surf_level")?, "part.surf_level")?,
                    u: u32_from(get("u")?, "part.u")?,
                    v: u32_from(get("v")?, "part.v")?,
                })
            }
            other => return Err(format!("unknown target kind {other:?}")),
        })
    }

    /// The single object a target names, if any (object, or a part's object).
    pub fn object(&self) -> Option<&ObjectKey> {
        match self {
            Target::Object(o) => Some(o),
            Target::Part(p) => Some(&p.object),
            _ => None,
        }
    }
}

fn cell_value(k: &CellKey) -> Value {
    Value::Arr(vec![Value::Int(k.face as i64), Value::Int(k.level as i64), Value::Int(k.i as i64), Value::Int(k.j as i64)])
}

fn object_value(o: &ObjectKey) -> Value {
    let mut m = Map::new();
    m.insert("cell".into(), cell_value(&o.cell));
    m.insert("layer".into(), Value::str(layer_name(o.layer).expect("ObjectKey layer not in the layer table")));
    m.insert("index".into(), Value::Int(o.index as i64));
    Value::Obj(m)
}

fn u32_from(v: &Value, what: &str) -> Result<u32, String> {
    v.as_int().and_then(|n| u32::try_from(n).ok()).ok_or(format!("{what} must be an integer in 0..2^32"))
}

fn u8_from(v: &Value, what: &str) -> Result<u8, String> {
    v.as_int().and_then(|n| u8::try_from(n).ok()).ok_or(format!("{what} must be an integer in 0..256"))
}

fn cell_from(v: &Value) -> Result<CellKey, String> {
    let a = v.as_arr().filter(|a| a.len() == 4).ok_or("cell key must be [face, level, i, j]")?;
    let k = CellKey {
        face: u8_from(&a[0], "face")?,
        level: u8_from(&a[1], "level")?,
        i: u32_from(&a[2], "i")?,
        j: u32_from(&a[3], "j")?,
    };
    if !k.is_valid() {
        return Err(format!("invalid cell key {k:?} (face < 6, level <= 32, i and j < 2^level)"));
    }
    Ok(k)
}

fn object_from(v: &Value) -> Result<ObjectKey, String> {
    let m = v.as_obj().ok_or("object key must be an object")?;
    only_keys(m, &["cell", "layer", "index"], "object")?;
    let name = m.get("layer").and_then(Value::as_str).ok_or("object.layer must be a layer name")?;
    Ok(ObjectKey {
        cell: cell_from(m.get("cell").ok_or("object.cell missing")?)?,
        layer: layer_id(name).ok_or(format!("unknown layer {name:?}"))?,
        index: u32_from(m.get("index").ok_or("object.index missing")?, "object.index")?,
    })
}

fn only_keys(m: &Map, allowed: &[&str], what: &str) -> Result<(), String> {
    for k in m.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(format!("unknown field {what}.{k}"));
        }
    }
    Ok(())
}

// ------------------------------------------------------------- inputs

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputMode {
    Hermetic,
    Live,
}

/// `inputs`: the mode, and every other captured field as given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inputs {
    pub mode: InputMode,
    pub fields: Map,
}

/// Finest-unit anchor `(face, I, J)` of a self-anchored object (Event model section 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Anchor {
    pub face: u8,
    pub i: u32,
    pub j: u32,
}

impl Inputs {
    pub fn hermetic() -> Inputs {
        Inputs { mode: InputMode::Hermetic, fields: Map::new() }
    }

    pub fn to_value(&self) -> Value {
        let mut m = self.fields.clone();
        m.insert("mode".into(), Value::str(if self.mode == InputMode::Hermetic { "hermetic" } else { "live" }));
        Value::Obj(m)
    }

    fn from_value(v: &Value) -> Result<Inputs, String> {
        let mut m = v.as_obj().ok_or("inputs must be an object")?.clone();
        let mode = match m.remove("mode").as_ref().and_then(Value::as_str) {
            Some("hermetic") => InputMode::Hermetic,
            Some("live") => InputMode::Live,
            _ => return Err("inputs.mode must be \"hermetic\" or \"live\"".into()),
        };
        let inputs = Inputs { mode, fields: m };
        if mode == InputMode::Live {
            let reads = inputs.fields.get("reads").and_then(Value::as_arr).ok_or("live inputs need reads: [layer names]")?;
            for r in reads {
                let n = r.as_str().ok_or("inputs.reads entries must be layer names")?;
                layer_id(n).ok_or(format!("inputs.reads: unknown layer {n:?}"))?;
            }
            u32_from(inputs.fields.get("halo_cells").ok_or("live inputs need halo_cells")?, "inputs.halo_cells")?;
        }
        inputs.anchor()?;
        Ok(inputs)
    }

    /// `anchor: [face, "I", "J"]`, if present.
    pub fn anchor(&self) -> Result<Option<Anchor>, String> {
        let Some(a) = self.fields.get("anchor") else { return Ok(None) };
        let a = a.as_arr().filter(|a| a.len() == 3).ok_or("inputs.anchor must be [face, \"I\", \"J\"]")?;
        let face = u8_from(&a[0], "anchor face")?;
        let unit = |v: &Value| {
            v.as_str().and_then(parse_dec_u64).filter(|&x| x < 1 << 32).map(|x| x as u32).ok_or("anchor I and J must be decimal strings < 2^32")
        };
        if face > 5 {
            return Err("anchor face must be 0..=5".into());
        }
        Ok(Some(Anchor { face, i: unit(&a[1])?, j: unit(&a[2])? }))
    }
}

// ------------------------------------------------------------- events

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: EventId,
    pub target: Target,
    pub t: SimTime,
    pub kind: Kind,
    pub sim: SimId,
    pub params: Map,
    pub inputs: Inputs,
    pub after: Vec<EventId>,
    pub author: String,
    /// `{"state": "b3:...", "summary": {...}}`, non-authoritative.
    pub expect: Option<Map>,
    pub sig: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    Json(json::JsonError),
    Schema(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Json(e) => write!(f, "{e}"),
            Error::Schema(s) => write!(f, "stw.event/1: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<json::JsonError> for Error {
    fn from(e: json::JsonError) -> Error {
        Error::Json(e)
    }
}

const FIELDS: &[&str] = &["schema", "id", "target", "t", "kind", "sim", "params", "inputs", "after", "author", "expect", "sig"];

impl Event {
    /// Build an event and compute its id.
    #[allow(clippy::too_many_arguments)]
    pub fn new(target: Target, t: SimTime, kind: Kind, sim: SimId, params: Map, inputs: Inputs, after: Vec<EventId>, author: &str) -> Event {
        let mut e = Event { id: B3::default(), target, t, kind, sim, params, inputs, after, author: author.into(), expect: None, sig: None };
        e.id = e.compute_id();
        e
    }

    /// Recompute the id after editing fields (`expect` and `sig` do not enter it).
    pub fn reseal(&mut self) {
        self.id = self.compute_id();
    }

    fn value(&self, with_id_expect_sig: bool) -> Value {
        let mut m = Map::new();
        m.insert("schema".into(), Value::str(EVENT_SCHEMA));
        m.insert("target".into(), self.target.to_value());
        m.insert("t".into(), Value::str(self.t.0.to_string()));
        m.insert("kind".into(), Value::str(self.kind.name()));
        m.insert("sim".into(), Value::str(self.sim.to_string()));
        m.insert("params".into(), Value::Obj(self.params.clone()));
        m.insert("inputs".into(), self.inputs.to_value());
        m.insert("after".into(), Value::Arr(self.after.iter().map(|a| Value::str(a.to_string())).collect()));
        m.insert("author".into(), Value::str(self.author.clone()));
        if with_id_expect_sig {
            m.insert("id".into(), Value::str(self.id.to_string()));
            if let Some(x) = &self.expect {
                m.insert("expect".into(), Value::Obj(x.clone()));
            }
            if let Some(s) = &self.sig {
                m.insert("sig".into(), Value::str(s.clone()));
            }
        }
        Value::Obj(m)
    }

    pub fn to_value(&self) -> Value {
        self.value(true)
    }

    /// RFC 8785 canonical JSON of the whole event (one log line, no newline).
    pub fn canonical_json(&self) -> String {
        json::canonical(&self.value(true))
    }

    /// BLAKE3-256 of the canonical JSON without `id`, `sig` and `expect`.
    pub fn compute_id(&self) -> EventId {
        B3::of(json::canonical(&self.value(false)).as_bytes())
    }

    /// Parse one event (any JSON layout) and verify its id.
    pub fn parse(s: &str) -> Result<Event, Error> {
        Event::from_value(&json::parse(s)?)
    }

    pub fn from_value(v: &Value) -> Result<Event, Error> {
        let e = Event::from_value_unchecked(v).map_err(Error::Schema)?;
        let want = e.compute_id();
        if e.id != want {
            return Err(Error::Schema(format!("id {} does not match content (computed {want})", e.id)));
        }
        Ok(e)
    }

    /// Authoring helper: parse an event whose `id` is missing or stale and seal it.
    pub fn parse_unsealed(s: &str) -> Result<Event, Error> {
        let mut v = json::parse(s)?;
        if let Value::Obj(m) = &mut v {
            m.insert("id".into(), Value::str(B3::default().to_string()));
        }
        let mut e = Event::from_value_unchecked(&v).map_err(Error::Schema)?;
        e.reseal();
        Ok(e)
    }

    fn from_value_unchecked(v: &Value) -> Result<Event, String> {
        let m = v.as_obj().ok_or("event must be a JSON object")?;
        for k in m.keys() {
            if !FIELDS.contains(&k.as_str()) {
                return Err(format!("unknown field {k:?}"));
            }
        }
        let get = |k: &str| m.get(k).ok_or(format!("missing field {k:?}"));
        let s = |k: &str| get(k).and_then(|v| v.as_str().ok_or(format!("{k} must be a string")));
        if s("schema")? != EVENT_SCHEMA {
            return Err(format!("schema must be {EVENT_SCHEMA:?}"));
        }
        let id = B3::parse(s("id")?).ok_or("id must be \"b3:\" + 64 lowercase hex")?;
        let target = Target::from_value(get("target")?)?;
        let t = SimTime(parse_dec_i64(s("t")?).ok_or("t must be a canonical decimal i64 string")?);
        let kind = Kind::parse(s("kind")?).ok_or("unknown kind")?;
        let sim = SimId::parse(s("sim")?).ok_or("sim must be \"<layer>/<name>@<N>\"")?;
        let params = get("params")?.as_obj().ok_or("params must be an object")?.clone();
        let inputs = Inputs::from_value(get("inputs")?)?;
        let after = get("after")?
            .as_arr()
            .ok_or("after must be an array")?
            .iter()
            .map(|a| a.as_str().and_then(B3::parse).ok_or("after entries must be event ids"))
            .collect::<Result<Vec<_>, _>>()?;
        let author = s("author")?.to_string();
        let expect = match m.get("expect") {
            None => None,
            Some(x) => {
                let x = x.as_obj().ok_or("expect must be an object")?;
                only_keys(x, &["state", "summary"], "expect")?;
                if let Some(st) = x.get("state") {
                    st.as_str().and_then(B3::parse).ok_or("expect.state must be a b3 hash")?;
                }
                Some(x.clone())
            }
        };
        let sig = match m.get("sig") {
            None => None,
            Some(x) => Some(x.as_str().ok_or("sig must be a string")?.to_string()),
        };
        let e = Event { id, target, t, kind, sim, params, inputs, after, author, expect, sig };
        e.check_anchor()?;
        Ok(e)
    }

    /// A self-anchored object must lie inside its placement cell, so the
    /// address index finds it from every ancestor of that cell.
    fn check_anchor(&self) -> Result<(), String> {
        let (Some(o), Some(a)) = (self.target.object(), self.inputs.anchor()?) else { return Ok(()) };
        let (face, i0, j0, size) = o.cell.footprint();
        let inside = a.face == face && (a.i as u64) >= i0 && (a.i as u64) < i0 + size && (a.j as u64) >= j0 && (a.j as u64) < j0 + size;
        if !inside {
            return Err(format!("inputs.anchor {a:?} lies outside the target's cell {:?}", o.cell));
        }
        Ok(())
    }

    /// `expect.state`, if given.
    pub fn expect_state(&self) -> Option<StateHash> {
        self.expect.as_ref()?.get("state")?.as_str().and_then(B3::parse)
    }

    /// Integer parameter helper.
    pub fn param_int(&self, k: &str) -> Option<i64> {
        self.params.get(k)?.as_int()
    }
}
