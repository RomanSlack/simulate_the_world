//! `STW_SPIKES=1` (or a threshold in ms): one stderr line per section of the main thread that
//! took longer than the threshold, 1 ms by default. Off, a section costs one branch.
//!
//! `cpu` beside `wall` tells work from waiting: a section that waited for a lock, the GPU or
//! a CPU slot has little of it. Nested sections print both, the inner one first.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static FRAME: AtomicU64 = AtomicU64::new(0);

fn threshold() -> Option<f64> {
    static T: OnceLock<Option<f64>> = OnceLock::new();
    *T.get_or_init(|| std::env::var("STW_SPIKES").ok().and_then(|v| v.parse::<f64>().ok()).filter(|&t| t > 0.0))
}

/// CPU time of this thread in ms (Linux: `/proc/thread-self/schedstat`; NaN elsewhere).
fn cpu_ms() -> f64 {
    let ns = std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok());
    ns.map_or(f64::NAN, |v| v as f64 * 1e-6)
}

/// The frame number printed with every section from here on.
pub fn frame(n: u64) {
    FRAME.store(n, Ordering::Relaxed);
}

/// Times from here to the end of the returned value's scope.
#[must_use]
pub struct Section(Option<(&'static str, Instant, f64)>);

pub fn section(name: &'static str) -> Section {
    Section(threshold().map(|_| (name, Instant::now(), cpu_ms())))
}

impl Drop for Section {
    fn drop(&mut self) {
        let (Some((name, t, cpu)), Some(limit)) = (self.0, threshold()) else { return };
        let wall = t.elapsed().as_secs_f64() * 1e3;
        if wall >= limit {
            eprintln!("spike: frame {} {name} wall {wall:.2} cpu {:.2} ms", FRAME.load(Ordering::Relaxed), cpu_ms() - cpu);
        }
    }
}

/// `STW_FRAME_WAITS=1`: live frames wait for background work again, as before 2026-12-25 (A/B).
pub fn frame_waits() -> bool {
    std::env::var("STW_FRAME_WAITS").as_deref() == Ok("1")
}

/// Runs `f` as a section.
pub fn time<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    let _s = section(name);
    f()
}
