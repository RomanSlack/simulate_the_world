//! One brush in its three forms (leaves, crowns of the walk, far mean) keeps its cover and its
//! light from one to the next (hard rule 4). Runs the shaders on the CPU through
//! `tools/agree/run.sh`; table and method: docs/research/agree-oak-2026-12-25.md.
use std::process::Command;

struct Row {
    form: String,
    cell: String,
    sun: String,
    dist: f32,
    y: f32,
    cover: f32,
}

/// The table for the given lights (0 to 5 closed, 6 to 11 open; sun 20, 45, 65 degrees, behind then in front).
fn table(what: &str, seeds: u32, lights: &str) -> Vec<Row> {
    let run = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/agree/run.sh");
    let out = std::env::temp_dir().join(format!("stw-agree-{what}-{}", std::process::id()));
    let r = Command::new("bash").args([run, "8", "15", what, &seeds.to_string()]).env("AGREE_OUT", &out).env("LIGHTS", lights).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let text = String::from_utf8(r.stdout).unwrap();
    let rows = text.lines().map(|l| l.split(',').collect::<Vec<_>>()).filter(|c| c[0] != "form");
    rows.map(|c| Row { form: c[0].into(), cell: c[1].into(), sun: format!("{} {}", c[2], c[3]), dist: c[4].parse().unwrap(), y: c[8].parse().unwrap(), cover: c[11].parse().unwrap() }).collect()
}
