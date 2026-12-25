//! One result that a worker thread computes while frames go on.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// A value on its way. The frame that asked keeps what it has until [`Later::take`] gives it.
/// The value must be a pure function of what the closure holds: then a live run gets the same
/// value as any other run, only at another frame.
pub struct Later<T> {
    rx: Receiver<T>,
    due: u32,
}

/// The worker panicked: no value will come.
#[derive(Debug, PartialEq)]
pub struct Lost;

impl<T: Send + 'static> Later<T> {
    /// Runs `f` on its own thread. A fixed run takes the result after `frames` calls of `take`.
    pub fn start(frames: u32, f: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(f()));
        Later { rx, due: frames }
    }

    /// A value that is there already.
    pub fn ready(v: T) -> Self {
        let (tx, rx) = channel();
        tx.send(v).ok();
        Later { rx, due: 0 }
    }

    /// The value once it is there, `None` before; drop the `Later` after `Some` or `Lost`.
    /// Live runs never wait. A fixed run (stills, recordings) takes it at a fixed call and
    /// waits if it is late, so its pictures do not depend on the worker's speed.
    pub fn take(&mut self, live: bool) -> Result<Option<T>, Lost> {
        if live {
            return match self.rx.try_recv() {
                Ok(v) => Ok(Some(v)),
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(Lost),
            };
        }
        if self.due > 0 {
            self.due -= 1;
            return Ok(None);
        }
        self.rx.recv().map(Some).map_err(|_| Lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_live_frame_never_waits() {
        // The worker cannot finish before the gate opens: a frame that waited would hang here.
        let (open, gate) = channel::<()>();
        let mut l = Later::start(0, move || gate.recv().map(|()| 7).unwrap());
        let mut ms: Vec<f64> = (0..10_000)
            .map(|_| {
                let t = Instant::now();
                assert_eq!(l.take(true), Ok(None));
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        eprintln!("take in a live frame: median {:.5} ms, p99 {:.5} ms, longest {:.5} ms", ms[5_000], ms[9_900], ms[9_999]);
        assert!(ms[9_900] < 0.1);
        open.send(()).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while l.take(true) != Ok(Some(7)) {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_fixed_run_takes_it_at_one_frame_however_slow_the_worker() {
        for pause in [0, 100] {
            let mut l = Later::start(5, move || std::thread::sleep(Duration::from_millis(pause)));
            assert_eq!((0..5).filter(|_| l.take(false) != Ok(None)).count(), 0);
            assert_eq!(l.take(false), Ok(Some(())));
        }
    }

    #[test]
    fn a_dead_worker_is_reported() {
        let mut l = Later::<u32>::start(0, || panic!("on purpose"));
        assert_eq!(l.take(false), Err(Lost));
        assert_eq!(l.take(true), Err(Lost));
        assert_eq!(Later::ready(3).take(false), Ok(Some(3)));
    }
}
