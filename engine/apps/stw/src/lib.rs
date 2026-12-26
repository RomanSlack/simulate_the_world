//! The Dive engine as a library, so the bench drives the same frame graph the window
//! shows (bench-0012). The `stw` binary (`src/main.rs`) is the window and headless
//! front end over these modules.

pub mod alpine;
mod blocks;
mod deadwood;
mod duff;
pub mod camera;
pub mod clock;
mod data;
pub mod engine;
pub mod glue;
pub mod horizon;
pub mod overlay;
mod plant_snow;
pub mod record;
mod runoff;
pub mod snowfall;
pub mod script;
pub mod surface;

/// Background workers of a live run. More make it worse: the Dive's CPU p99 was 23 ms with 4,
/// 52 with 8 and 48 with 12 on the reference machine (8 cores), and the trees came no sooner.
const LIVE_WORKERS: usize = 4;

/// Starts this program again with [`LIVE_WORKERS`] unless `RAYON_NUM_THREADS` says otherwise.
/// Call it first thing in a live run: the variable reaches rayon's pool and the layers' own threads.
pub fn limit_workers() {
    const VAR: &str = "RAYON_NUM_THREADS";
    if std::env::var_os(VAR).is_some() {
        return;
    }
    let n = std::thread::available_parallelism().map_or(LIVE_WORKERS, |n| n.get().min(LIVE_WORKERS));
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(std::env::current_exe().expect("exe")).args(std::env::args_os().skip(1)).env(VAR, n.to_string()).exec();
    panic!("re-run with {n} workers: {err}");
}
