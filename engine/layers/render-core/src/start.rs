//! Where the time from launch to the first picture goes, for the log.
//!
//! The main thread calls [`mark`] at the end of each step; [`report`] prints the steps that
//! took [`MIN_MS`] or more, once per load.

use std::sync::Mutex;
use std::time::Instant;

/// Shorter steps are summed into one line.
pub const MIN_MS: f64 = 15.0;

struct Steps {
    begin: Instant,
    last: Instant,
    done: Vec<(String, f64)>,
}

static STEPS: Mutex<Option<Steps>> = Mutex::new(None);

/// Starts the clock (again), at launch and at a reload.
pub fn begin() {
    let now = Instant::now();
    *STEPS.lock().unwrap() = Some(Steps { begin: now, last: now, done: Vec::new() });
}

/// The step that just ended. Does nothing before [`begin`] and after [`report`].
pub fn mark(step: &str) {
    if let Some(s) = STEPS.lock().unwrap().as_mut() {
        let now = Instant::now();
        s.done.push((step.to_string(), (now - s.last).as_secs_f64() * 1e3));
        s.last = now;
    }
}

/// Prints the steps and stops the clock.
pub fn report(what: &str) {
    if let Some(s) = STEPS.lock().unwrap().take() {
        eprintln!("stw: {what} after {:.0} ms: {}", (s.last - s.begin).as_secs_f64() * 1e3, line(&s.done));
    }
}

fn line(done: &[(String, f64)]) -> String {
    let short: f64 = done.iter().filter(|d| d.1 < MIN_MS).map(|d| d.1).sum();
    let mut out: Vec<String> = done.iter().filter(|d| d.1 >= MIN_MS).map(|(n, ms)| format!("{n} {ms:.0}")).collect();
    out.push(format!("the rest {short:.0}"));
    out.join(", ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn short_steps_are_summed() {
        let d = [("a", 20.0), ("b", 3.0), ("c", 4.0), ("d", 15.0)].map(|(n, t)| (n.to_string(), t));
        assert_eq!(super::line(&d), "a 20, d 15, the rest 7");
    }
}
