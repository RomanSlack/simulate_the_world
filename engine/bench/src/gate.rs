//! `bench gate`: the frame gate in one command. The three paths of `bench/paths/engine.toml`,
//! each with default flags and with its full picture (`dive::Flags::full_picture`), one after
//! the other, then one table against the gates.
//!
//! Every run is a `bench full` of its own under `tools/gpu-lock` and `timeout`, so that no lock
//! hold reaches 5 minutes; long paths are split into parts (`--part K/N`) and their frames
//! pooled. Each run leaves `<id>.json` (its scorecard) in a results folder named after everything
//! that changes the numbers: commit, this binary, graphics card, `STW_*` switches. A second
//! start skips the runs that are there. A run that reaches its cap is killed and leaves
//! `<id>.failed.json`; the next run starts only once none of its processes is left.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cond;
use crate::dive::{Flags, load_manifest};
use crate::manifest::{bench_dir, segment_frames};
use crate::stats::pct;

/// Seconds one run may hold the lock, loading included.
pub const CAP_S: u64 = 280;
/// A run with the full picture is split so that no part has more scored frames than this.
const PART_FRAMES: usize = 1800;
/// `--quick`: this part of 12 of every path, once.
const QUICK_PART: (usize, usize) = (6, 12);

#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub quick: bool,
    /// Under the shared lock: proves that the command works, gives no result.
    pub shared: bool,
    pub list: bool,
    /// Parent of the results folder (default `out/gate`).
    pub out: Option<PathBuf>,
    pub cap_s: u64,
}

/// One path with one picture.
#[derive(Clone, Debug)]
struct Row {
    path: String,
    full: bool,
    flags: Flags,
    /// What the number is judged as.
    role: &'static str,
    gate_ms: f64,
    frames: usize,
    parts: Vec<(usize, usize)>,
}

impl Row {
    fn picture(&self) -> &'static str {
        if self.full { "full picture" } else { "default flags" }
    }
    fn id(&self, part: (usize, usize)) -> String {
        format!("{}.{}.{}of{}", self.path, if self.full { "full" } else { "default" }, part.0, part.1)
    }
}

fn plan(quick: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    for e in load_manifest().path {
        let p = e.load_path();
        let frames: usize = p.segments.iter().filter(|s| s.name != e.warm_segment).map(|s| segment_frames(&p, &s.name).len()).sum();
        for full in [false, true] {
            let n = if full { frames.div_ceil(PART_FRAMES) } else { 1 };
            rows.push(Row {
                path: e.name.clone(),
                full,
                flags: if full { Flags::full_picture(e.profile == "valley-view") } else { Flags::default() },
                role: match (e.profile.as_str(), full) {
                    ("valley-view", false) => "comparison (not the Valley View picture)",
                    ("valley-view", true) => "gate (ADR 0019)",
                    (_, false) => "gate (ADR 0005)",
                    (_, true) => "target, every layer on",
                },
                gate_ms: e.gate_ms,
                frames,
                parts: if quick { vec![QUICK_PART] } else { (1..=n).map(|k| (k, n)).collect() },
            });
        }
    }
    rows
}

/// Writes `text` to `path` so that a reader sees all of it or nothing.
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Marks a run's processes: they inherit this variable.
const RUN_ENV: &str = "STW_GATE_RUN";
const PID_ENV: &str = "STW_GATE_PID";

/// Processes that carry `mark` (zombies have no environment any more).
fn leftovers(mark: &str) -> Vec<u32> {
    let want = format!("{RUN_ENV}={mark}");
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| d.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|e| e.split(|&b| b == 0).any(|v| v == want.as_bytes())))
        .collect()
}

/// In a run started by `bench gate`: stop drawing when the gate itself is gone.
pub fn stop_with_parent() {
    let Ok(pid) = std::env::var(PID_ENV) else { return };
    std::thread::spawn(move || {
        loop {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                eprintln!("bench: `bench gate` (pid {pid}) is gone, stopping");
                std::process::abort(); // no exit handlers: the driver's may wait for the GPU
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// How a run ended.
#[derive(Debug, PartialEq)]
enum End {
    Exit(Option<i32>),
    /// Stopped at its cap.
    Cap,
    /// Killed outright.
    Killed,
}

/// Runs `cmd` (which must kill itself through `timeout`, exit 124 or 137) to its end. `Err`
/// when some of its processes are still there 20 s later: nothing may be timed beside them.
fn run_marked(cmd: &mut Command, mark: &str) -> Result<End, String> {
    let status = cmd.env(RUN_ENV, mark).env(PID_ENV, std::process::id().to_string()).status().map_err(|e| format!("cannot start: {e}"))?;
    let t = Instant::now();
    loop {
        let left = leftovers(mark);
        if left.is_empty() {
            break;
        }
        if t.elapsed() > Duration::from_secs(20) {
            return Err(format!("processes {left:?} of this run are still alive"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(match status.code() {
        Some(124) => End::Cap,
        Some(137) => End::Killed,
        c => End::Exit(c),
    })
}

/// The scorecard of a finished run, if it has frames.
fn read_card(dir: &Path, id: &str, path: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()?;
    (v["perf"]["paths"][path]["frames"].as_u64()? > 0).then_some(v)
}

/// The frames of a finished run, from its `frames.jsonl`.
fn read_frames(card: &Value) -> Result<Frames, String> {
    let f = bench_dir().join("..").join(card["artifacts"]["dir"].as_str().unwrap_or("")).join("frames.jsonl");
    let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    text.lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).map_err(|e| format!("{}: {e}", f.display()))?;
            v["gpu_ms"].as_f64().zip(v["cpu_ms"].as_f64()).ok_or_else(|| format!("{}: a frame without times", f.display()))
        })
        .collect()
}

/// `(gpu_ms, cpu_ms)` of every scored frame of a run.
type Frames = Vec<(f64, f64)>;

/// One table line. `runs`: per part the scorecard with its frames, or why there is none.
fn table_line(row: &Row, runs: &[Result<(Value, Frames), String>]) -> String {
    let head = format!("| {} | {} | {} |", row.path, row.picture(), row.role);
    let missing: Vec<String> = runs.iter().zip(&row.parts).filter_map(|(r, p)| r.as_ref().err().map(|e| format!("part {}/{}: {e}", p.0, p.1))).collect();
    if !missing.is_empty() {
        return format!("{head} | | | | | {} | **FAILED** | | {} |", row.gate_ms, missing.join("; "));
    }
    let ok: Vec<&(Value, Frames)> = runs.iter().flatten().collect();
    let all: Vec<(f64, f64)> = ok.iter().flat_map(|r| r.1.iter().copied()).collect();
    let (gpu, cpu): (Vec<f64>, Vec<f64>) = all.iter().copied().unzip();
    let frame: Vec<f64> = all.iter().map(|f| f.0.max(f.1)).collect();
    let (g99, c99, f99) = (pct(&gpu, 0.99), pct(&cpu, 0.99), pct(&frame, 0.99));
    let cpu_valid = ok.iter().all(|r| r.0["conditions"]["cpu_valid"] == json!(true));
    let mut over = Vec::new();
    if g99 > row.gate_ms {
        over.push("GPU");
    }
    if cpu_valid && c99 > row.gate_ms {
        over.push("CPU");
    }
    if cpu_valid && over.is_empty() && f99 > row.gate_ms {
        over.push("GPU and CPU together");
    }
    let valid = ok.iter().all(|r| r.0["invalid_reasons"] == json!([]));
    let verdict = match (over.is_empty(), cpu_valid) {
        _ if !valid => "not valid".into(),
        (false, _) => format!("**OVER** ({})", over.join(", ")),
        (true, true) => "pass".into(),
        (true, false) => "GPU pass, CPU not judged".into(),
    };
    let mut notes: Vec<String> = Vec::new();
    let mut clocks = Vec::new();
    for (c, _) in &ok {
        for k in ["invalid_reasons", "warnings"] {
            for r in c[k].as_array().into_iter().flatten().filter_map(|r| r.as_str()) {
                if !notes.iter().any(|n| n == r) {
                    notes.push(r.to_string());
                }
            }
        }
        let k = &c["conditions"]["clock"];
        clocks.push(format!("{} {}..{}", k["pstates_seen"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect::<Vec<_>>().join("+"), k["gr_clock_mhz"]["min"], k["gr_clock_mhz"]["max"]));
    }
    clocks.dedup();
    let vram = ok.iter().filter_map(|r| r.0["perf"]["paths"][&row.path]["vram_mb"]["reserved"].as_u64()).max();
    format!(
        "{head} {} | {:.2} / {g99:.2} | {:.2} / {c99:.2} | {f99:.2} | {} | {} | {verdict} | {} | {} |",
        all.len(),
        pct(&gpu, 0.5),
        pct(&cpu, 0.5),
        vram.map_or("?".into(), |v| v.to_string()),
        row.gate_ms,
        clocks.join("; "),
        if notes.is_empty() { "ok".into() } else { notes.join(", ") },
    )
}

const TABLE_HEAD: &str = "| Path | Picture | Judged as | Frames | GPU p50 / p99 ms | CPU p50 / p99 ms | Larger half p99 ms | VRAM MB | Gate ms | Verdict | State and clock MHz | Conditions |\n|---|---|---|---|---|---|---|---|---|---|---|---|";

fn hash8(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:08x}", h >> 32)
}

/// The `STW_*` variables that can change a run, sorted: all but the ones the lock, the commit
/// label and this command use.
fn switches(vars: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let mut v: Vec<String> = vars
        .filter(|(k, _)| k.starts_with("STW_") && k != "STW_COMMIT" && !k.starts_with("STW_GATE_") && !k.starts_with("STW_GPU_"))
        .map(|(k, x)| format!("{k}={x}"))
        .collect();
    v.sort();
    v
}

/// Name of the results folder: two measurements share one only if nothing that changes the
/// numbers differs between them.
fn folder(commit: &str, binary: &[u8], card: &str, switches: &[String], kind: &str) -> String {
    let card: String = card.trim().trim_start_matches("NVIDIA ").trim_start_matches("GeForce ").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{commit}-{}-{card}-env{}-{kind}", hash8(binary), hash8(switches.join("\n").as_bytes()))
}

/// Why part `id` has no scorecard: its failure note, or that it never ran.
fn why_missing(dir: &Path, id: &str) -> String {
    std::fs::read_to_string(dir.join(format!("{id}.failed.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["reason"].as_str().map(String::from))
        .unwrap_or_else(|| "not run".into())
}

/// Exit codes as `bench full`: 0 every gate row passes, 1 over a gate, 2 a run failed or its
/// conditions do not count.
pub fn cmd(o: &Opts) -> i32 {
    if o.cap_s == 0 || o.cap_s > CAP_S {
        eprintln!("bench gate: --cap-s 1 to {CAP_S} (a lock hold stays under 5 minutes)");
        return 2;
    }
    let rows = plan(o.quick);
    if o.list {
        for r in &rows {
            println!("{} | {} | {} | gate {} ms | {} scored frames in {} run(s)", r.path, r.picture(), r.role, r.gate_ms, r.frames, r.parts.len());
        }
        return 0;
    }
    if !o.shared && std::env::var("STW_GPU_LOCK_HELD").is_ok() {
        eprintln!("bench gate: start it without tools/gpu-lock: it takes the lock for each run, never for all");
        return 2;
    }
    let exe = std::env::current_exe().expect("own path");
    let git = cond::git_info();
    let commit = git["commit"].as_str().map(String::from).or_else(|| std::env::var("STW_COMMIT").ok()).unwrap_or_else(|| "nogit".into());
    let kind = format!("{}{}", if o.quick { "quick" } else { "full" }, if o.shared { "-shared" } else { "" });
    let root = bench_dir().join("..");
    // The card as nvidia-smi names it, before any run: results of two cards never mix.
    let smi = Command::new("nvidia-smi").args(["--query-gpu=name", "--format=csv,noheader"]).output().map(|x| String::from_utf8_lossy(&x.stdout).into_owned()).unwrap_or_default();
    let sw = switches(std::env::vars());
    let label = format!("{commit}{}", if git["dirty"] == json!(true) { "-dirty" } else { "" });
    let name = folder(&label, &std::fs::read(&exe).expect("own binary"), smi.lines().next().unwrap_or("nocard"), &sw, &kind);
    let dir = o.out.clone().unwrap_or_else(|| root.join("out/gate")).join(name);
    std::fs::create_dir_all(&dir).expect("output folder");
    let dir = dir.canonicalize().expect("output folder");
    println!("bench gate: results in {}", dir.display());

    let total: usize = rows.iter().map(|r| r.parts.len()).sum();
    let mut n = 0;
    'runs: for r in &rows {
        for &part in &r.parts {
            n += 1;
            let id = r.id(part);
            if read_card(&dir, &id, &r.path).is_some() {
                println!("[{n}/{total}] {id}: there already");
                continue;
            }
            println!("[{n}/{total}] {id} ...");
            let mut c = Command::new(root.join("tools/gpu-lock"));
            if o.shared {
                c.arg("--shared");
            }
            c.args(["timeout", "-k", "10", &o.cap_s.to_string()]).arg(&exe).args(["full", "--path", &r.path, "--part", &format!("{}/{}", part.0, part.1)]);
            c.arg("--card-out").arg(dir.join(format!("{id}.json")));
            if r.full {
                c.arg("--full-picture");
            }
            if o.shared {
                c.arg("--indicative");
            }
            let log_path = dir.join(format!("{id}.log"));
            let log = std::fs::File::create(&log_path).expect("run log");
            c.current_dir(&root).env("STW_COMMIT", &commit).stdout(log.try_clone().expect("run log")).stderr(log);
            let t = Instant::now();
            let end = run_marked(&mut c, &format!("{}-{id}", std::process::id()));
            let reason = match &end {
                Err(e) => Some(e.clone()),
                Ok(End::Cap) => Some(format!("stopped at its {} s cap", o.cap_s)),
                Ok(End::Killed) => Some("killed, possibly out of memory (or deaf to the stop at its cap)".into()),
                Ok(End::Exit(_)) if read_card(&dir, &id, &r.path).is_some() => None,
                Ok(End::Exit(c)) => Some(format!("no frames, exit code {}", c.map_or("none (killed)".into(), |c| c.to_string()))),
            };
            let secs = t.elapsed().as_secs_f64();
            let Some(reason) = reason else {
                println!("[{n}/{total}] {id}: done in {secs:.0} s");
                continue;
            };
            println!("[{n}/{total}] {id}: FAILED after {secs:.0} s: {reason} ({})", log_path.display());
            let note = json!({"id": id, "path": r.path, "picture": r.picture(), "engine": r.flags.json(), "reason": reason, "log": log_path, "commit": commit,
                              "utc": cond::utc_now(), "seconds_with_lock_wait": secs});
            write_whole(&dir.join(format!("{id}.failed.json")), &serde_json::to_string_pretty(&note).unwrap()).expect("failure note");
            if end.is_err() {
                eprintln!("bench gate: stopping here: {reason}");
                break 'runs;
            }
        }
    }

    let mut gpu_name = Value::Null;
    let (mut failed, mut invalid, mut over) = (false, false, false);
    let mut lines = Vec::new();
    for r in &rows {
        let runs: Vec<Result<(Value, Frames), String>> = r
            .parts
            .iter()
            .map(|&p| {
                let card = read_card(&dir, &r.id(p), &r.path).ok_or_else(|| why_missing(&dir, &r.id(p)))?;
                gpu_name = card["machine"]["gpu"].clone();
                let frames = read_frames(&card)?;
                Ok((card, frames))
            })
            .collect();
        let line = table_line(r, &runs);
        if r.role.starts_with("gate") {
            failed |= runs.iter().any(|x| x.is_err());
            invalid |= runs.iter().flatten().any(|x| x.0["invalid_reasons"] != json!([]) || x.0["conditions"]["cpu_valid"] != json!(true));
            over |= line.contains("**OVER**");
        }
        lines.push(line);
    }
    let note = match (o.shared, o.quick) {
        (false, false) => "Exclusive lock, whole paths.",
        (true, _) => "SHARED LOCK: these numbers only prove that the command works. They are not results.",
        (false, true) => "QUICK: one twelfth of every path. Indicative, not a gate result.",
    };
    let table = format!("Frame gate, commit {commit}, {}, 1920x1080, {}. {note}\n\nSwitches in the environment: {}\n\n{TABLE_HEAD}\n{}\n", gpu_name.as_str().unwrap_or("no card seen"), cond::utc_now(), sw.join(" "), lines.join("\n"));
    write_whole(&dir.join("table.md"), &table).expect("table.md");
    println!("\n{table}\nSaved as {}", dir.join("table.md").display());
    if failed || invalid || o.shared || o.quick {
        2
    } else {
        i32::from(over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_has_every_path_twice_and_parts_that_cover_it() {
        let rows = plan(false);
        for p in ["dive-orbit-to-summit", "stress-1000mph-100m-glo30", "valley-walk"] {
            let r: Vec<&Row> = rows.iter().filter(|r| r.path == p).collect();
            assert_eq!(r.iter().map(|r| r.full).collect::<Vec<_>>(), [false, true], "{p}");
            let n = r[1].parts.len();
            assert_eq!(r[1].parts, (1..=n).map(|k| (k, n)).collect::<Vec<_>>());
            assert!(r[1].frames.div_ceil(n) <= PART_FRAMES, "{p}");
            assert_eq!(r[0].gate_ms, if p == "valley-walk" { 41.7 } else { 10.0 });
        }
        assert!(plan(true).iter().all(|r| r.parts == [QUICK_PART]));
    }

    #[test]
    fn switches_and_card_get_their_own_results_folder() {
        let env = |v: &[(&str, &str)]| switches(v.iter().map(|(k, x)| (k.to_string(), x.to_string())));
        let name = |v: &[(&str, &str)], card| folder("abc1234", b"bin", card, &env(v), "full");
        let base = name(&[("STW_DATA", "/d"), ("STW_TREE_AIR", "1")], "NVIDIA GeForce RTX 4070 SUPER");
        assert!(base.starts_with("abc1234-") && base.contains("-RTX_4070_SUPER-") && base.ends_with("-full"), "{base}");
        assert_ne!(base, name(&[("STW_DATA", "/d"), ("STW_TREE_AIR", "0")], "NVIDIA GeForce RTX 4070 SUPER"));
        assert_ne!(base, name(&[("STW_DATA", "/d")], "NVIDIA GeForce RTX 4070 SUPER"));
        assert_ne!(base, name(&[("STW_DATA", "/d"), ("STW_TREE_AIR", "1")], "NVIDIA GeForce RTX 4090"));
        // Order, the lock's variables and other programs' variables change nothing.
        let more = [("STW_TREE_AIR", "1"), ("STW_GPU_SLOTS", "6"), ("STW_COMMIT", "x"), ("HOME", "/h"), ("STW_DATA", "/d")];
        assert_eq!(base, name(&more, "NVIDIA GeForce RTX 4070 SUPER"));
    }

    #[test]
    fn a_run_at_its_cap_is_stopped_and_marked() {
        let t = Instant::now();
        assert_eq!(run_marked(Command::new("timeout").args(["-k", "1", "1", "sleep", "30"]), "test-cap"), Ok(End::Cap));
        assert!(t.elapsed() < Duration::from_secs(10));
        assert!(leftovers("test-cap").is_empty());
        assert_eq!(run_marked(Command::new("bash").args(["-c", "exit 1"]), "test-exit"), Ok(End::Exit(Some(1))));
        assert_eq!(run_marked(Command::new("bash").args(["-c", "exit 137"]), "test-kill"), Ok(End::Killed));
    }

    #[test]
    fn a_process_that_outlives_its_run_is_waited_for() {
        let t = Instant::now();
        assert_eq!(run_marked(Command::new("bash").args(["-c", "setsid sleep 2 > /dev/null 2>&1 &"]), "test-left"), Ok(End::Exit(Some(0))));
        assert!(t.elapsed() > Duration::from_millis(1500), "{:?}", t.elapsed());
    }

    fn row() -> Row {
        Row { path: "p".into(), full: true, flags: Flags::default(), role: "gate", gate_ms: 10.0, frames: 200, parts: vec![(1, 2), (2, 2)] }
    }

    fn card(cpu_valid: bool) -> Value {
        json!({"invalid_reasons": [], "warnings": [], "conditions": {"cpu_valid": cpu_valid, "clock": {"pstates_seen": ["P0"], "gr_clock_mhz": {"min": 2700.0, "max": 2800.0}}},
               "perf": {"paths": {"p": {"vram_mb": {"reserved": 7000}}}}})
    }

    #[test]
    fn parts_are_pooled_and_judged_against_the_gate() {
        // 100 frames of 5 ms and 100 of 9: the pooled p99 is 9, the mean of the parts' would be 7.
        let runs = |b: f64, cpu: f64, ok: bool| [Ok((card(ok), vec![(5.0, 1.0); 100])), Ok((card(ok), vec![(b, cpu); 100]))];
        let l = table_line(&row(), &runs(9.0, 1.0, true));
        assert!(l.contains("        assert_eq!(l.matches('|').count(), TABLE_HEAD.lines().next().unwrap().matches('|').count());
| 200 | 5.00 / 9.00 | 1.00 / 1.00 | 9.00 | 7000 | 10 | pass |"), "{l}");
        assert!(table_line(&row(), &runs(11.0, 1.0, true)).contains("**OVER** (GPU)"));
        assert!(table_line(&row(), &runs(9.0, 12.0, true)).contains("**OVER** (CPU)"));
        assert!(table_line(&row(), &runs(9.0, 12.0, false)).contains("CPU not judged"));
        let mut bad = runs(9.0, 1.0, true);
        bad[1].as_mut().unwrap().0["invalid_reasons"] = json!(["clock_not_ok"]);
        let l = table_line(&row(), &bad);
        assert!(l.contains("| not valid |") && l.contains("clock_not_ok") && !l.contains("pass"), "{l}");
    }

    #[test]
    fn a_missing_part_gives_no_number() {
        let l = table_line(&row(), &[Ok((card(true), vec![(5.0, 1.0); 100])), Err("stopped at its 280 s cap".into())]);
        assert!(l.contains("**FAILED**") && l.contains("part 2/2: stopped at its 280 s cap") && !l.contains("5.00"), "{l}");
        assert_eq!(l.matches('|').count(), TABLE_HEAD.lines().next().unwrap().matches('|').count());
    }
}
