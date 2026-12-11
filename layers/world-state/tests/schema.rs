//! world-state-0002: stw.event/1 golden examples, integer-only rules,
//! round-trip property test, event sizes.

use std::path::Path;
use stw_procgen_core::{CellKey, ObjectKey, PartKey};
use stw_world_state::json::{Map, Value};
use stw_world_state::layers::layer_id;
use stw_world_state::{B3, Event, InputMode, Inputs, Kind, Log, LogHeader, SimId, SimTime, Target};

fn golden(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name)).unwrap()
}

const IDS: [&str; 3] = [
    "b3:ba88d3a6e04dd4b259bf3fa38422353b22da198b12d29b7f960834754061edf8",
    "b3:2af254e45e3542329c15d859b7e9166063ef5a4b0445c728146e8e3130f5a632",
    "b3:bfdd5f211bf6b34057c6a6e9277ab65b73c73e87970ef4094032c5f910c3d790",
];

#[test]
fn worked_examples_are_golden() {
    let canon = golden("examples.jsonl");
    let lines: Vec<&str> = canon.lines().collect();
    assert_eq!(lines.len(), 3);
    for n in 0..3 {
        let e = Event::parse(&golden(&format!("example{}.json", n + 1))).expect("spec layout parses");
        assert_eq!(e.id.to_string(), IDS[n], "example {} id is stable", n + 1);
        assert_eq!(e.compute_id(), e.id);
        assert_eq!(e.canonical_json(), lines[n], "example {} canonical form is byte-identical", n + 1);
        let back = Event::parse(lines[n]).unwrap();
        assert_eq!(back, e);
        assert_eq!(back.canonical_json(), lines[n]);
        println!("world-state.event_bytes example{} = {} B canonical", n + 1, lines[n].len());
    }
    // Spec target: a hermetic grow with captured neighbours <= 1 KB canonical.
    assert!(lines[0].len() <= 1024);
}

#[test]
fn ids_cover_content_but_not_expect_or_sig() {
    let mut e = Event::parse(&golden("example1.json")).unwrap();
    let id = e.id;
    let mut x = Map::new();
    x.insert("state".into(), Value::str(B3::of(b"x").to_string()));
    e.expect = Some(x);
    e.sig = Some("ed25519:later".into());
    assert_eq!(e.compute_id(), id);
    e.params.insert("salt".into(), Value::Int(1));
    assert_ne!(e.compute_id(), id);
}

#[test]
fn floats_and_unsafe_integers_are_rejected() {
    let base = golden("example1.json");
    for (from, to) in [
        ("\"salt\":0", "\"salt\":0.0"),
        ("\"years\":80", "\"years\":8e1"),
        ("\"index\":37", "\"index\":37.5"),
        ("[2500,-1200,9800", "[2500.25,-1200,9800"),
        ("\"elev_mm\":3100000", "\"elev_mm\":3.1E6"),
    ] {
        let bad = base.replacen(from, to, 1);
        assert_ne!(bad, base);
        let err = Event::parse(&bad).unwrap_err().to_string();
        assert!(err.contains("floating-point"), "{to}: {err}");
    }
    // u64 above 2^53 written as a JSON number.
    let bad = base.replacen("\"clear_mm\":4000", "\"clear_mm\":9007199254740993", 1);
    let err = Event::parse(&bad).unwrap_err().to_string();
    assert!(err.contains("decimal string"), "{err}");
    // A u64 field that must be a string, given as a number.
    let bad = golden("example2.json").replacen("\"path\":\"17\"", "\"path\":17", 1);
    assert!(Event::parse(&bad).is_err());
    // Non-canonical decimal strings.
    let bad = base.replacen("\"t\":\"-1893499200000000\"", "\"t\":\"-01893499200000000\"", 1);
    assert!(Event::parse(&bad).is_err());
}

#[test]
fn schema_errors_are_reported() {
    let base = golden("example1.json");
    for (from, to, what) in [
        ("\"kind\":\"grow\"", "\"kind\":\"grow\",\"extra\":1", "unknown field"),
        ("\"index\":37", "\"index\":37,\"x\":1", "unknown field"),
        ("[4,20,30930,271673]", "[4,20,3093000000,271673]", "invalid cell key"),
        ("\"126691024\"", "\"1\"", "outside the target's cell"),
        ("trees-conifer/growth@1", "trees-conifer/growth@0", "sim must be"),
        ("\"layer\":\"trees-conifer\"", "\"layer\":\"nope\"", "unknown layer"),
    ] {
        let bad = base.replacen(from, to, 1);
        let err = Event::parse(&bad).unwrap_err().to_string();
        assert!(err.contains(what), "{to}: {err}");
    }
    // Tampered content: id no longer matches.
    let bad = base.replacen("\"salt\":0", "\"salt\":1", 1);
    assert!(Event::parse(&bad).unwrap_err().to_string().contains("does not match"));
}

#[test]
fn log_round_trip() {
    let events: Vec<Event> = (1..=3).map(|n| Event::parse(&golden(&format!("example{n}.json"))).unwrap()).collect();
    let log = Log { header: LogHeader { log_id: "golden".into(), author: "roman".into(), base: "NP-1991-2020@placeholder".into() }, events };
    let text = log.to_jsonl();
    let back = Log::parse(&text).unwrap();
    assert_eq!(back, log);
    assert_eq!(back.to_jsonl(), text);
    assert!(Log::parse(&format!("{text}\n")).is_err(), "blank line rejected");
}

// ------------------------------------------------------------- property test

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn cell(&mut self) -> CellKey {
        let level = self.below(33) as u8;
        let max = (1u64 << level) - 1;
        let mut c = || match self.below(4) {
            0 => 0,
            1 => max,
            _ => self.next() & max,
        };
        let (i, j) = (c() as u32, c() as u32);
        CellKey::new(self.below(6) as u8, level, i, j)
    }
    fn object(&mut self) -> ObjectKey {
        ObjectKey { cell: self.cell(), layer: 1 + self.below(29) as u16, index: self.next() as u32 }
    }
    fn string(&mut self) -> String {
        const POOL: &[char] = &['a', 'z', '"', '\\', '/', '\n', '\u{1}', '\u{1f}', '\u{7f}', '\u{e9}', '\u{2028}', '\u{fb01}', '\u{1f332}', ' ', '-'];
        (0..self.below(12)).map(|_| POOL[self.below(POOL.len() as u64) as usize]).collect()
    }
    fn value(&mut self, depth: u32) -> Value {
        match self.below(if depth > 2 { 4 } else { 6 }) {
            0 => Value::Null,
            1 => Value::Bool(self.below(2) == 1),
            2 => Value::Int((self.next() as i64) % ((1i64 << 53) - 1)),
            3 => Value::Str(self.string()),
            4 => Value::Arr((0..self.below(4)).map(|_| self.value(depth + 1)).collect()),
            _ => Value::Obj((0..self.below(4)).map(|_| (self.string(), self.value(depth + 1))).collect()),
        }
    }
    fn map(&mut self) -> Map {
        (0..self.below(5)).map(|_| (self.string(), self.value(0))).filter(|(k, _)| k != "mode").collect()
    }
    fn event(&mut self) -> Event {
        let target = match self.below(5) {
            0 => Target::Cell(self.cell()),
            1 => Target::Region((0..1 + self.below(3)).map(|_| self.cell()).collect()),
            2 => Target::Object(self.object()),
            3 => Target::Objects((0..1 + self.below(3)).map(|_| self.object()).collect()),
            _ => Target::Part(PartKey { object: self.object(), path: self.next(), surf_level: self.below(256) as u8, u: self.next() as u32, v: self.next() as u32 }),
        };
        let inputs = if self.below(2) == 0 {
            Inputs { mode: InputMode::Hermetic, fields: self.map() }
        } else {
            let mut f = self.map();
            f.insert("reads".into(), Value::Arr(vec![Value::str("terrain"), Value::str("soil")]));
            f.insert("halo_cells".into(), Value::Int(self.below(4) as i64));
            Inputs { mode: InputMode::Live, fields: f }
        };
        let after = (0..self.below(3)).map(|_| B3::of(&self.next().to_le_bytes())).collect();
        let sim = SimId::new(["trees-conifer", "terrain", "world-state"][self.below(3) as usize], "growth", 1 + self.below(1000) as u32);
        let mut e = Event::new(target, SimTime(self.next() as i64), Kind::ALL[self.below(8) as usize], sim, self.map(), inputs, after, &self.string());
        if self.below(2) == 0 {
            let mut x = Map::new();
            x.insert("state".into(), Value::str(B3::of(&self.next().to_le_bytes()).to_string()));
            x.insert("summary".into(), Value::Obj(self.map()));
            e.expect = Some(x);
        }
        e
    }
}

#[test]
fn random_events_round_trip() {
    assert_eq!(layer_id("trees-conifer"), Some(27));
    let n = 100_000;
    let mut rng = Rng(0x5eed);
    let mut bytes = 0usize;
    for k in 0..n {
        let e = rng.event();
        let c = e.canonical_json();
        bytes += c.len();
        let back = Event::parse(&c).unwrap_or_else(|err| panic!("event {k}: {err}\n{c}"));
        assert_eq!(back, e, "event {k}");
        assert_eq!(back.id, e.compute_id());
        assert_eq!(back.canonical_json(), c);
    }
    println!("{n} random events round-tripped, mean {} B canonical", bytes / n);
}
