//! World state is a function of the world date (ADR 0020, 0039): no layer looks at the clock on
//! the wall. `Instant` is for timings that are reported, never for a decision.
use std::path::{Path, PathBuf};

/// Lines that may compare real time, with the reason.
const ALLOWED: [(&str, &str, &str); 5] = [
    ("terrain/src/loader.rs", "tx.send(", "reports how long a page took"),
    ("stw/src/main.rs", "season_settled(", "waits for the keys to rest; headless runs do not wait"),
    ("stw/src/main.rs", "max_seconds", "ends a run"),
    ("stw/src/main.rs", "esc_at", "second Esc quits"),
    ("terrain/src/gpu_select.rs", "(pos - p) / (now - t)", "which pages to read into the file cache early; what is drawn does not depend on it"),
];
/// The date, or numbers nobody can repeat.
const NEVER: [&str; 8] = ["SystemTime", "UNIX_EPOCH", "chrono::", "Utc::now", "Local::now", "thread_rng", "rand::random", "from_entropy"];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let (p, name) = (e.path(), e.file_name());
        if p.is_dir() {
            if !["target", "examples", "tests", "bin", "tools", "docs"].contains(&name.to_str().unwrap()) {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Code of a line, without its comment; the file's unit tests are left out.
fn code(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let text = &text[..text.find("#[cfg(test)]").unwrap_or(text.len())];
    text.lines().enumerate().map(|(i, l)| (i + 1, l.split("//").next().unwrap()))
}

/// A line that lets elapsed real time decide something. Printing it decides nothing.
fn decides(l: &str) -> bool {
    let reads = ["elapsed()", "duration_since(", "as_secs", "as_millis("].iter().any(|k| l.contains(k));
    let prints = l.contains("println!(");
    reads && !prints && ["if ", "while ", "&& ", "|| ", " < ", " > ", ".min(", ".max(", ".clamp("].iter().any(|k| l.contains(k))
}

#[test]
fn no_layer_reads_the_wall_clock() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["layers", "apps"] {
        sources(&root.join(d), &mut files);
    }
    assert!(files.len() > 100, "only {} source files found", files.len());
    let mut bad = Vec::new();
    let mut days = Vec::new();
    for p in &files {
        let text = std::fs::read_to_string(p).unwrap();
        let name = p.strip_prefix(&root).unwrap().display().to_string();
        let lines: Vec<_> = code(&text).collect();
        for (k, &(n, l)) in lines.iter().enumerate() {
            // "if it was slow, say so"
            let says_so = lines.get(k + 1).is_some_and(|(_, next)| next.contains("println!("));
            if let Some(k) = NEVER.iter().find(|k| l.contains(**k)) {
                bad.push(format!("{name}:{n}: {k}"));
            }
            if decides(l) && !says_so && !ALLOWED.iter().any(|(f, s, _)| name.ends_with(f) && l.contains(s)) {
                bad.push(format!("{name}:{n}: {}", l.trim()));
            }
            if l.contains("fn day_of_year(") {
                days.push(name.clone());
            }
        }
    }
    assert!(bad.is_empty(), "real time decides something here:\n{}", bad.join("\n"));
    assert_eq!(days, ["apps/stw/src/clock.rs"], "one day of the year for all layers");
}

#[test]
fn the_scan_finds_what_it_looks_for() {
    assert!(decides("if t0.elapsed().as_secs_f64() > 2.0 {") && decides("let v = d / (now - t).as_secs_f64().max(1e-3);"));
    assert!(!decides("info.cpu_ms = t0.elapsed().as_secs_f64() * 1e3;"));
    assert!(!decides("eprintln!(\"{} {}\", if a { 1 } else { 2 }, t0.elapsed().as_secs_f64());"));
}
