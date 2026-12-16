//! Fill the ids of the spec's three worked examples (tests/golden/exampleN.json,
//! placeholders "ID1".."ID3") and write their canonical lines to
//! tests/golden/examples.jsonl. Run once when an example changes:
//! `cargo run -p stw-world-state --example mint_golden`.

use std::path::Path;
use stw_world_state::Event;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut ids: Vec<(String, String)> = Vec::new();
    let mut lines = String::new();
    for n in 1..=3 {
        let p = dir.join(format!("example{n}.json"));
        let mut text = std::fs::read_to_string(&p).unwrap();
        for (ph, id) in &ids {
            text = text.replace(&format!("\"{ph}\""), &format!("\"{id}\""));
        }
        let e = Event::parse_unsealed(&text).unwrap();
        let id = e.id.to_string();
        // Replace whatever id the file had (placeholder or stale) with the real one.
        let start = text.find("\"id\":\"").unwrap() + 6;
        let end = start + text[start..].find('"').unwrap();
        text.replace_range(start..end, &id);
        std::fs::write(&p, &text).unwrap();
        ids.push((format!("ID{n}"), id.clone()));
        lines.push_str(&e.canonical_json());
        lines.push('\n');
        println!("example{n}: {id}, {} B canonical", e.canonical_json().len());
    }
    std::fs::write(dir.join("examples.jsonl"), lines).unwrap();
}
