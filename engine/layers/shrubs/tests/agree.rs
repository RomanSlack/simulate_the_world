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

/// Sun at 45 degrees, in front (closed cell) and behind (open cell). About a CPU minute. Before the fix the leaves were 2.8 times as bright as the crowns against the
/// sun (the crowns had no light through the leaves, the leaves too much), and the walk drew 0.73
/// cover on an open slope where the leaves drew 0.34 (patch noise extrapolated from the pixel).
#[test]
fn forms_of_the_brush_agree() {
    if Command::new("g++").arg("--version").output().is_err() {
        eprintln!("skipped: no g++");
        return;
    }
    let rows = table("test", 1, "3 8");
    let mut bad = Vec::new();
    for (fine, coarse, dist, light, cover) in [("near", "walk", 120.0, 1.35, 0.20), ("walk", "mean", 1290.0, 1.35, 0.25)] {
        for a in rows.iter().filter(|r| r.form == fine && r.dist == dist) {
            let b = rows.iter().find(|r| r.form == coarse && r.dist == dist && r.cell == a.cell && r.sun == a.sun).unwrap();
            let (ratio, step) = (a.y / b.y, b.cover - a.cover);
            eprintln!("{fine} to {coarse} at {dist} m, {} cell, sun {}: light x{ratio:.2}, cover {:.2} to {:.2}", a.cell, a.sun, a.cover, b.cover);
            if ratio.max(1.0 / ratio) > light || step.abs() > cover {
                bad.push(format!("{fine} to {coarse}, {} {}", a.cell, a.sun));
            }
        }
    }
    assert!(!rows.is_empty() && bad.is_empty(), "steps between forms: {bad:?}");
}
