//! `stw-bench`: the referee. Headless runner that plays golden camera paths through
//! render-core's frame graph, measures under controlled conditions (GPU lock, warm and
//! verified clocks, load average), and appends one `stw.scorecard/1` line per run.
//!
//! Spec: `bench/README.md`. Binary: `target/release/bench` (see `src/main.rs`).

pub mod compare;
pub mod cond;
pub mod det;
pub mod dive;
pub mod gate;
pub mod manifest;
pub mod play;
pub mod standin;
pub mod stats;
