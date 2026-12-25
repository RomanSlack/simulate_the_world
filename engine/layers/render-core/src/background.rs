//! Worker threads for long work no frame waits for (tree placement).
//!
//! rayon runs a parallel iterator on the pool its caller belongs to, and any other thread
//! uses the one global pool. A tree placement of 1 to 5 seconds started there keeps every
//! worker inside pieces of itself that last tenths of a second, and a worker takes work from
//! outside the pool only once it has nothing of its own left. The render thread's small
//! parallel loops (terrain's job setup, each frame) then wait for such a piece to end: one
//! frame of hundreds of milliseconds, in flight, whenever a new area is placed. Background
//! work therefore has its own few threads and the global pool belongs to the frame.
//! Measured (L40S pod, 8 threads, 600 m/s along the mountain front, 170 frames): terrain CPU
//! time p90 71 ms with placement on the global pool, 1.4 ms with it here.
//!
//! Only for jobs that may finish late: a short job a frame waits for would queue behind a
//! placement here. Grass windows did (up to 7.7 s in a deterministic run), so they stay on
//! the global pool.

use std::sync::OnceLock;

/// The background pool: half of the global pool's threads, 1 to 4. Use it as
/// `background().install(|| ...)` on the thread that owns the job; parallel iterators
/// inside then stay on it. Never `install` from the render thread.
pub fn background() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads((rayon::current_num_threads() / 2).clamp(1, 4))
            .thread_name(|n| format!("stw-background-{n}"))
            .build()
            .expect("background threads")
    })
}

#[cfg(test)]
mod tests {
    use rayon::prelude::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// The render thread's parallel loop finishes while background work holds every
    /// background thread. (Run on the global pool instead, the same job would hold all of
    /// its workers and the loop below would never return.)
    #[test]
    fn a_frame_loop_runs_while_the_background_is_full() {
        let n = super::background().current_num_threads();
        let (started, on) = channel();
        let (off, release) = channel::<()>();
        let release = std::sync::Mutex::new(release);
        let job = std::thread::spawn(move || {
            super::background().install(|| {
                (0..n).into_par_iter().with_max_len(1).for_each_with(started, |s, _| {
                    s.send(()).unwrap();
                    // blocks this worker until the test drops `off`
                    let _ = release.lock().unwrap().recv();
                });
            });
        });
        for _ in 0..n {
            on.recv_timeout(Duration::from_secs(30)).expect("background job started");
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send((0..10_000u64).into_par_iter().sum::<u64>()));
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).expect("frame loop starved"), 49_995_000);
        drop(off);
        job.join().unwrap();
    }
}
