//! Measurement conditions (bench README rules 1, 2, 3, 5, 6, 7): the GPU lock, the
//! power-state sampler, load average, other GPU users, machine and git identity.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{Value, json};

use crate::stats::{pct, round4};

pub const LOCK_PATH: &str = "/tmp/stw-gpu.lock";
/// Queue of `tools/gpu-lock`: a shared run passes it before it takes the lock, so whoever
/// waits for the lock while holding it keeps new shared runs out.
const GATE_PATH: &str = "/tmp/stw-gpu.gate";
/// Rule 3: warm means P0 and at least this graphics clock.
pub const WARM_MHZ: f64 = 2500.0;
/// Rule 6: CPU timings count only at or below this 1-minute load average.
pub const MAX_LOAD: f64 = 8.0;

// ---- GPU lock (rule 1) --------------------------------------------------------------

/// How this process relates to the exclusive GPU lock.
pub enum Lock {
    /// We hold `/tmp/stw-gpu.lock` exclusively (the file stays open until drop).
    Held { _file: File, wait_s: f64 },
    /// An ancestor (`tools/gpu-lock <cmd>`) holds it exclusively for us.
    HeldByParent,
    /// No exclusive lock: timings are not trustworthy.
    NotHeld(String),
}

impl Lock {
    pub fn held(&self) -> bool {
        !matches!(self, Lock::NotHeld(_))
    }
    pub fn wait_s(&self) -> f64 {
        if let Lock::Held { wait_s, .. } = self { *wait_s } else { 0.0 }
    }
    pub fn describe(&self) -> String {
        match self {
            Lock::Held { .. } => "held".into(),
            Lock::HeldByParent => "held_by_parent".into(),
            Lock::NotHeld(why) => format!("not_held: {why}"),
        }
    }
}

fn parent_of(pid: u32) -> u32 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    stat.rsplit(')').next().and_then(|r| r.split_whitespace().nth(1)).and_then(|p| p.parse().ok()).unwrap_or(0)
}

/// True if `pid` is an ancestor of this process.
fn is_ancestor(pid: u32) -> bool {
    let mut p = parent_of(std::process::id());
    while p > 1 {
        if p == pid {
            return true;
        }
        p = parent_of(p);
    }
    false
}

fn lock_owner() -> String {
    std::fs::read_to_string(format!("{LOCK_PATH}.owner")).unwrap_or_else(|_| "unknown".into()).trim().to_string()
}

/// Waits for the exclusive lock at the gate, as `tools/gpu-lock` does. Without the gate a
/// steady stream of shared runs always overlaps and the lock never comes free.
fn wait_exclusive(lock: &File, gate: &Path) -> std::io::Result<()> {
    let gate = std::fs::OpenOptions::new().create(true).append(true).open(gate)?;
    gate.lock()?;
    lock.lock()
}

/// Takes the exclusive GPU lock, waiting if needed (the same flocks as `tools/gpu-lock`).
/// If an ancestor already holds it exclusively (run under `tools/gpu-lock`), uses that.
/// Under `tools/gpu-lock --shared` the lock cannot be upgraded, so timings are refused.
pub fn acquire_lock(skip: bool, what: &str) -> Lock {
    if skip {
        return Lock::NotHeld("--no-lock".into());
    }
    let file = match std::fs::OpenOptions::new().create(true).append(true).open(LOCK_PATH) {
        Ok(f) => f,
        Err(e) => return Lock::NotHeld(format!("cannot open {LOCK_PATH}: {e}")),
    };
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            let owner_pid: Option<u32> = lock_owner().split_whitespace().next().and_then(|p| p.parse().ok());
            if owner_pid.is_some_and(is_ancestor) {
                return Lock::HeldByParent;
            }
            // An inherited descriptor on the lock file (other than the one we just opened)
            // means an ancestor holds it; not exclusively, or the owner check above matched.
            let own = std::os::fd::AsRawFd::as_raw_fd(&file).to_string();
            let inherited = std::fs::read_dir("/proc/self/fd").into_iter().flatten().flatten().any(|e| {
                e.file_name().to_string_lossy() != own.as_str()
                    && std::fs::read_link(e.path()).is_ok_and(|l| l == Path::new(LOCK_PATH))
            });
            if inherited {
                return Lock::NotHeld("started under tools/gpu-lock --shared; cannot upgrade to exclusive".into());
            }
            eprintln!("bench: waiting for the GPU lock (holder: {})", lock_owner());
            let t = Instant::now();
            if let Err(e) = wait_exclusive(&file, Path::new(GATE_PATH)) {
                return Lock::NotHeld(format!("lock failed: {e}"));
            }
            let wait_s = t.elapsed().as_secs_f64();
            write_owner(what);
            return Lock::Held { _file: file, wait_s };
        }
        Err(std::fs::TryLockError::Error(e)) => return Lock::NotHeld(format!("lock failed: {e}")),
    }
    write_owner(what);
    Lock::Held { _file: file, wait_s: 0.0 }
}

fn write_owner(what: &str) {
    let _ = std::fs::write(format!("{LOCK_PATH}.owner"), format!("{} {} bench {what}\n", std::process::id(), utc_now()));
}

// ---- power-state sampler (rules 3 and 5) ------------------------------------------

#[derive(Clone, Debug)]
pub struct Sample {
    /// Seconds since the sampler started.
    pub t: f64,
    pub pstate: String,
    pub gr_mhz: f64,
    pub mem_mhz: f64,
    pub temp_c: f64,
    pub power_w: f64,
    pub util_pct: f64,
}

impl Sample {
    pub fn warm(&self) -> bool {
        self.pstate == "P0" && self.gr_mhz >= WARM_MHZ
    }
}

/// `nvidia-smi -lms 100` as a child process; every line is timestamped on arrival and
/// appended (flushed) to `gpu_samples.jsonl`.
pub struct Sampler {
    samples: Arc<Mutex<Vec<Sample>>>,
    child: Option<Child>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    t0: Instant,
}

impl Sampler {
    pub fn start(log: &Path) -> Sampler {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let t0 = Instant::now();
        let child = Command::new("nvidia-smi")
            .args([
                "--query-gpu=pstate,clocks.gr,clocks.mem,temperature.gpu,power.draw,utilization.gpu",
                "--format=csv,noheader,nounits",
                "-lms",
                "100",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        let mut child = child;
        let handle = child.as_mut().and_then(|c| c.stdout.take()).map(|out| {
            let (s, f) = (samples.clone(), stop.clone());
            let mut w = File::create(log).ok();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if f.load(Ordering::Relaxed) {
                        break;
                    }
                    let t = t0.elapsed().as_secs_f64();
                    let v: Vec<&str> = line.split(", ").map(str::trim).collect();
                    if v.len() < 6 {
                        continue;
                    }
                    let num = |i: usize| v[i].parse::<f64>().unwrap_or(f64::NAN);
                    let smp = Sample {
                        t,
                        pstate: v[0].to_string(),
                        gr_mhz: num(1),
                        mem_mhz: num(2),
                        temp_c: num(3),
                        power_w: num(4),
                        util_pct: num(5),
                    };
                    if let Some(w) = w.as_mut() {
                        let _ = writeln!(
                            w,
                            "{}",
                            json!({"t": round4(t), "pstate": smp.pstate, "gr_mhz": smp.gr_mhz, "mem_mhz": smp.mem_mhz,
                                   "temp_c": smp.temp_c, "power_w": smp.power_w, "util_pct": smp.util_pct})
                        );
                        let _ = w.flush();
                    }
                    s.lock().unwrap().push(smp);
                }
            })
        });
        Sampler { samples, child, stop, handle, t0 }
    }

    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    /// The instant sample times are measured from.
    pub fn t0(&self) -> Instant {
        self.t0
    }

    /// Rule 3: every sample in the last second is P0 at >= 2,500 MHz (and there are
    /// at least 5 of them, so a stalled sampler never counts as warm).
    pub fn warm_for_1s(&self) -> bool {
        let s = self.samples.lock().unwrap();
        let now = self.now();
        let recent: Vec<&Sample> = s.iter().filter(|x| x.t > now - 1.0).collect();
        recent.len() >= 5 && recent.iter().all(|x| x.warm())
    }

    /// Samples whose timestamp falls in any of the windows `[a, b]`.
    pub fn in_windows(&self, windows: &[(f64, f64)]) -> Vec<Sample> {
        let s = self.samples.lock().unwrap();
        s.iter().filter(|x| windows.iter().any(|&(a, b)| x.t >= a && x.t <= b)).cloned().collect()
    }

    pub fn all(&self) -> Vec<Sample> {
        self.samples.lock().unwrap().clone()
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Scorecard fields from the samples of the measured windows (rule 5).
pub struct ClockSummary {
    pub clock_ok: bool,
    pub json: Value,
}

pub fn clock_summary(samples: &[Sample], window_s: f64) -> ClockSummary {
    let mut pstates: Vec<String> = samples.iter().map(|s| s.pstate.clone()).collect();
    pstates.sort();
    pstates.dedup();
    let gr: Vec<f64> = samples.iter().map(|s| s.gr_mhz).collect();
    let cold = samples.iter().filter(|s| !s.warm()).count();
    // A sampler that delivers far fewer than 10 samples per second cannot vouch for the clocks.
    let enough = samples.len() as f64 >= (window_s * 10.0 * 0.5).max(3.0);
    let clock_ok = enough && cold == 0;
    let max = |f: fn(&Sample) -> f64| samples.iter().map(f).fold(f64::NAN, f64::max);
    ClockSummary {
        clock_ok,
        json: json!({
            "clock_ok": clock_ok,
            "samples": samples.len(),
            "samples_below_full_clock": cold,
            "pstates_seen": pstates,
            "gr_clock_mhz": {"min": pct(&gr, 0.0), "p50": pct(&gr, 0.5), "max": pct(&gr, 1.0)},
            "temp_c_max": max(|s| s.temp_c),
            "power_w_max": max(|s| s.power_w),
            "util_pct_p50": pct(&samples.iter().map(|s| s.util_pct).collect::<Vec<_>>(), 0.5),
        }),
    }
}

// ---- machine load (rule 6) ---------------------------------------------------------

pub fn loadavg_1m() -> f64 {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|x| x.parse().ok()))
        .unwrap_or(f64::NAN)
}

pub fn governor() -> String {
    std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".into())
}

// ---- other GPU users (rule 2) ------------------------------------------------------

/// One poll that saw other compute processes: (seconds since the sampler start, processes).
type Sighting = (f64, Vec<String>);

/// Background watcher of GPU compute processes (`nvidia-smi --query-compute-apps`
/// every 500 ms), so the measuring loop never pauses for the query: a pause of a few
/// hundred ms idles the GPU, and its clock then needs seconds to come back (bench-0006:
/// querying between A/B pairs left the first block of every pair at 1,900 to 2,500 MHz).
pub struct ProcWatch {
    seen: Arc<Mutex<Vec<Sighting>>>,
    exclude: Arc<Mutex<Vec<u32>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ProcWatch {
    /// `now` must be the same clock the caller uses for windows (e.g. `Sampler::now`).
    pub fn start(t0: Instant) -> ProcWatch {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let exclude = Arc::new(Mutex::new(vec![std::process::id()]));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, x, f) = (seen.clone(), exclude.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                let t = t0.elapsed().as_secs_f64();
                let out = Command::new("nvidia-smi")
                    .args(["--query-compute-apps=pid,process_name", "--format=csv,noheader"])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                    .unwrap_or_default();
                let ex = x.lock().unwrap().clone();
                let others: Vec<String> = out
                    .lines()
                    .filter_map(|l| {
                        let (pid, name) = l.split_once(',')?;
                        let pid: u32 = pid.trim().parse().ok()?;
                        let base = name.trim().rsplit('/').next().unwrap_or("").to_string();
                        (!ex.contains(&pid)).then(|| format!("{pid} {base}"))
                    })
                    .collect();
                s.lock().unwrap().push((t, others));
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
        ProcWatch { seen, exclude, stop, handle: Some(handle) }
    }

    /// Processes of ours (A/B arms) that are not intruders.
    pub fn exclude(&self, pid: u32) {
        self.exclude.lock().unwrap().push(pid);
    }

    /// Other compute processes seen by polls in `[a, b]` (plus the last poll before `a`).
    pub fn seen_in(&self, a: f64, b: f64) -> Vec<String> {
        let s = self.seen.lock().unwrap();
        let ex: Vec<String> = self.exclude.lock().unwrap().iter().map(|p| format!("{p} ")).collect();
        let first = s.iter().rposition(|(t, _)| *t < a).unwrap_or(0);
        let mut v: Vec<String> = s[first..]
            .iter()
            .filter(|(t, _)| *t <= b)
            .flat_map(|(_, o)| o.iter().cloned())
            .filter(|o| !ex.iter().any(|e| o.starts_with(e.as_str())))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

impl Drop for ProcWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// `(compute processes other than us, graphics clients)` from `nvidia-smi`'s process table.
/// wgpu processes show as type `C+G`; both `C` and `C+G` count as compute.
pub fn gpu_processes() -> (Vec<String>, Vec<String>) {
    let me = std::process::id();
    let out = Command::new("nvidia-smi").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let mut compute = Vec::new();
    let mut graphics = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.trim_matches('|').split_whitespace().collect();
        // GPU GI CI PID Type Name... Memory
        if f.len() < 7 || f[0].parse::<u32>().is_err() {
            continue;
        }
        let Ok(pid) = f[3].parse::<u32>() else { continue };
        let ty = f[4];
        let name = f[5..f.len() - 1].join(" ");
        let base = name.rsplit('/').next().unwrap_or(&name).to_string();
        if ty.contains('C') {
            if pid != me {
                compute.push(format!("{pid} {base}"));
            }
        } else if ty == "G" {
            graphics.push(base);
        }
    }
    graphics.sort();
    graphics.dedup();
    (compute, graphics)
}

// ---- identity ----------------------------------------------------------------------

fn cmd(args: &[&str]) -> Option<String> {
    let o = Command::new(args[0]).args(&args[1..]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

pub fn git_info() -> Value {
    let commit = cmd(&["git", "rev-parse", "--short=7", "HEAD"]);
    let base = cmd(&["git", "merge-base", "HEAD", "main"]).map(|s| s.chars().take(7).collect::<String>());
    let dirty = cmd(&["git", "status", "--porcelain", "--untracked-files=no"]).map(|s| !s.is_empty());
    json!({"commit": commit, "base": base, "dirty": dirty})
}

pub fn machine_info(adapter: &wgpu::AdapterInfo) -> Value {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("model name")).map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string()));
    json!({
        "gpu": adapter.name,
        "driver": adapter.driver_info,
        "wgpu": env!("STW_WGPU_VERSION"),
        "backend": format!("{:?}", adapter.backend),
        "cpu": cpu,
        "threads": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "kernel": cmd(&["uname", "-r"]),
    })
}

/// `YYYY-MM-DDTHH:MM:SSZ` from the system clock (scorecard metadata only; nothing
/// generated depends on it).
pub fn utc_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// While the bench waits for its turn, a new shared run must queue behind it.
    #[test]
    fn a_waiting_bench_blocks_new_shared_runs() {
        let dir = std::env::temp_dir().join(format!("stw-bench-gate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = |n: &str| std::fs::OpenOptions::new().create(true).append(true).open(dir.join(n)).unwrap();
        let running = open("lock");
        running.lock_shared().unwrap();
        let (lock, gate) = (open("lock"), dir.join("gate"));
        let bench = std::thread::spawn(move || wait_exclusive(&lock, &gate).map(|()| lock));
        let newcomer = open("gate");
        let mut blocked = false;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            blocked = newcomer.try_lock().is_err();
            if blocked {
                break;
            }
            newcomer.unlock().unwrap();
        }
        drop(running);
        assert!(blocked, "a new shared run could overtake the waiting bench");
        let held = bench.join().unwrap().unwrap();
        assert!(open("lock").try_lock_shared().is_err());
        drop(held);
        newcomer.lock().unwrap(); // the gate is free again
    }
}
