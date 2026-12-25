//! Where the time from launch to the first picture goes, for the log.
//!
//! The main thread calls [`mark`] at the end of each step; [`report`] prints the steps that
//! took [`MIN_MS`] or more, once per load.

use std::sync::Mutex;
use std::time::Instant;

/// Shorter steps are summed into one line.
pub const MIN_MS: f64 = 15.0;

/// Longer steps are also logged when they end.
pub const SLOW_MS: f64 = 1000.0;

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
        let ms = (now - s.last).as_secs_f64() * 1e3;
        if ms >= SLOW_MS {
            eprintln!("stw: start: {step} took {ms:.0} ms, {:.0} ms after launch", (now - s.begin).as_secs_f64() * 1e3);
        }
        s.done.push((step.to_string(), ms));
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

/// Work whose result is needed later in the load. It starts now on its own thread, or, with
/// `STW_AHEAD=0`, runs when it is asked for, as before.
pub enum Ahead<T> {
    Started(std::thread::JoinHandle<T>),
    Later(Box<dyn FnOnce() -> T + Send>),
}

pub fn ahead_on() -> bool {
    std::env::var("STW_AHEAD").as_deref() != Ok("0")
}

impl<T: Send + 'static> Ahead<T> {
    pub fn start(f: impl FnOnce() -> T + Send + 'static) -> Self {
        if ahead_on() { Ahead::Started(std::thread::spawn(f)) } else { Ahead::Later(Box::new(f)) }
    }

    /// The result, waiting for it if it is not done.
    pub fn get(self) -> T {
        match self {
            Ahead::Started(t) => t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
            Ahead::Later(f) => f(),
        }
    }
}

/// Runs `a` on another thread while `b` runs here (one after the other with `STW_AHEAD=0`). For
/// pipelines: the driver compiles each on the thread that asks for it.
pub fn join<A: Send, B>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    if !ahead_on() {
        return (a(), b());
    }
    std::thread::scope(|s| {
        let a = s.spawn(a);
        let b = b();
        (a.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), b)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn short_steps_are_summed() {
        let d = [("a", 20.0), ("b", 3.0), ("c", 4.0), ("d", 15.0)].map(|(n, t)| (n.to_string(), t));
        assert_eq!(super::line(&d), "a 20, d 15, the rest 7");
    }

    #[test]
    fn work_ahead_gives_its_result_or_its_panic() {
        assert_eq!(super::Ahead::start(|| 7).get(), 7);
        let e = std::panic::catch_unwind(|| super::Ahead::start(|| -> u32 { panic!("no such file") }).get());
        assert_eq!(e.unwrap_err().downcast_ref::<&str>(), Some(&"no such file"));
    }

    #[test]
    fn join_keeps_the_order_of_its_results() {
        assert_eq!(super::join(|| 1, || "b"), (1, "b"));
    }
}
