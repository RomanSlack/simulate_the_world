//! ADR 0015: a layer's own `LAYER_ID` is its row of the table in `src/layers.rs`, whether it is
//! looked up or written as a number. Reads the sibling crates' sources.

use std::path::Path;

use stw_procgen_core::layer_id;

#[test]
fn layer_constants_match_the_table() {
    let layers = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let (mut seen, mut wrong) = (0, Vec::new());
    for dir in std::fs::read_dir(&layers).unwrap() {
        let dir = dir.unwrap();
        let name = dir.file_name().into_string().unwrap();
        for lib in ["src/lib.rs", "stand/src/lib.rs"] {
            let Ok(text) = std::fs::read_to_string(dir.path().join(lib)) else {
                continue;
            };
            let id = text.lines().find_map(|l| {
                let n = l.strip_prefix("pub const LAYER_ID: u16 = ")?;
                n.trim_end_matches(';').parse::<u16>().ok()
            });
            if let Some(id) = id {
                seen += 1;
                if layer_id(&name) != Some(id) {
                    wrong.push(format!("{name}: {id}, table {:?}", layer_id(&name)));
                }
            }
        }
    }
    assert!(seen > 0);
    assert!(wrong.is_empty(), "{wrong:?}");
}
