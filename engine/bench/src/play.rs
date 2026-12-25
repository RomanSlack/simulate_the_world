//! Golden-path playback through the real frame graph (bench README rules 3, 4, 8, 11).
//!
//! Frames run back to back, uncapped and headless; GPU timings arrive a few frames
//! late from render-core's query ring and are matched to the sim frame that produced
//! them. Each frame's record is streamed to `frames.jsonl` as soon as its timings land.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use stw_flight_camera::{Band, CameraMode, CameraState, PathFile, evaluate_path_with};
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, FrameReport, FrameTimings, GpuContext, ResourceId, register_pass, vis};

use crate::cond::Sampler;
use crate::standin::{NodeId, Standin, Terrain};
use crate::stats::{pct, round4, summary};

/// Pass that keeps the GPU busy between frames on a loaded machine (see README
/// "Keeping the GPU busy"). Excluded from `gpu_ms`, included in `gpu_busy_frac`.
pub const BALLAST_PASS: &str = "bench.ballast";
const BALLAST_BUF: ResourceId = ResourceId::Shared("bench.ballast_buf");
static BALLAST_WRITES: [ResourceId; 1] = [BALLAST_BUF];
/// Injected regression for the A/B self-test (bench-0006): a busy pass that is part of
/// `gpu_ms`, standing in for "a build that adds a 0.3 ms pass".
pub const INJECT_PASS: &str = "bench.inject";
const INJECT_BUF: ResourceId = ResourceId::Shared("bench.inject_buf");
static INJECT_WRITES: [ResourceId; 1] = [INJECT_BUF];
/// render-core measured 0.525 ms for a 1 M element, 1,024 iteration busy pass at full clock.
const BALLAST_MS_PER_1024_ITER: f64 = 0.525;
/// Rule 3: give up warming after this long.
pub const WARM_TIMEOUT_S: f64 = 10.0;

/// The stand-in scene: render-core visibility passes over the stand-in terrain.
pub struct Scene {
    pub graph: FrameGraph,
    pub standin: Standin,
    pub width: u32,
    pub height: u32,
}

impl Scene {
    pub fn new(gpu: &GpuContext, terrain: Terrain, width: u32, height: u32, ballast_ms: f64, frames_in_flight: usize) -> Scene {
        Scene::new_with(gpu, terrain, width, height, ballast_ms, frames_in_flight, 0.0)
    }

    /// As [`Scene::new`], plus an injected busy pass of about `inject_ms` that counts in
    /// `gpu_ms` (A/B self-test only; 0 adds nothing).
    pub fn new_with(gpu: &GpuContext, terrain: Terrain, width: u32, height: u32, ballast_ms: f64, frames_in_flight: usize, inject_ms: f64) -> Scene {
        let mut graph = FrameGraph::new(gpu, 8);
        graph.max_frames_in_flight = frames_in_flight;
        vis::add_visibility(&mut graph, gpu, width, height);
        let standin = Standin::add(&mut graph, gpu, terrain, width, height, 1 << 16);
        if inject_ms > 0.0 {
            let iterations = (inject_ms / BALLAST_MS_PER_1024_ITER * 1024.0).round().max(1.0) as u32;
            BusyPass::import_buffer(&mut graph, gpu, INJECT_BUF, 1 << 20);
            register_pass(&mut graph, Box::new(BusyPass::new(gpu, INJECT_PASS, INJECT_BUF, &[], &INJECT_WRITES, 1 << 20, iterations)));
        }
        add_ballast(&mut graph, gpu, ballast_ms);
        Scene { graph, standin, width, height }
    }

    /// Camera for frame `n`, parameters uploaded; returns the state and the CPU ms spent.
    pub fn prepare(&mut self, gpu: &GpuContext, path: &PathFile, n: u64) -> CameraState {
        let cam = evaluate_path_with(path, n, &self.standin.terrain);
        let setup = self.standin.prepare(gpu, &cam);
        vis::write_uniforms(&self.graph, gpu, setup.view_proj, self.width, self.height, n as u32);
        cam
    }

    /// Renders frame `n` once and reads back the visibility buffer and the stable node
    /// identity of every drawn pool slot (blocking; not timed).
    pub fn render_and_read(&mut self, gpu: &GpuContext, path: &PathFile, n: u64) -> Readback {
        self.prepare(gpu, path, n);
        self.graph.run_frame(gpu).expect("frame");
        let (drawn, dropped) = self.standin.read_counts(&mut self.graph, gpu);
        let ids = self.standin.read_node_ids(&mut self.graph, gpu, drawn);
        let vis = vis::read_vis_buffer(&mut self.graph, gpu);
        self.graph.drain_timings();
        Readback { vis, ids, drawn, dropped }
    }
}

/// Adds the ballast pass (rule 4) of about `ballast_ms` to `graph`; 0 adds nothing.
pub fn add_ballast(graph: &mut FrameGraph, gpu: &GpuContext, ballast_ms: f64) {
    if ballast_ms > 0.0 {
        let iterations = (ballast_ms / BALLAST_MS_PER_1024_ITER * 1024.0).round().max(1.0) as u32;
        BusyPass::import_buffer(graph, gpu, BALLAST_BUF, 1 << 20);
        register_pass(graph, Box::new(BusyPass::new(gpu, BALLAST_PASS, BALLAST_BUF, &[], &BALLAST_WRITES, 1 << 20, iterations)));
    }
}

/// What `play` drives: a frame graph and how to submit one frame of a path. The
/// stand-in [`Scene`] and the Dive engine (`crate::dive::DiveScene`) implement it.
pub trait Player {
    /// Evaluates the camera for path frame `n`, does the frame's CPU work (sleeping
    /// `starve_ms` in it, the idle-detection test) and submits the frame. Returns the
    /// camera, render-core's report, and the CPU ms of the frame outside render-core's
    /// record (rule 8: path evaluation, layer updates, uniform writes; no pacing wait).
    fn submit(&mut self, gpu: &GpuContext, path: &PathFile, n: u64, starve_ms: f64) -> (CameraState, FrameReport, f64);
    fn graph(&mut self) -> &mut FrameGraph;
    /// Where the last `submit`'s CPU time went, by part (ms; recorded, not gated).
    fn cpu_detail(&self) -> Vec<(&'static str, f64)> {
        Vec::new()
    }
}

/// The calling thread's total run-queue wait so far (ns), from
/// `/proc/thread-self/schedstat` (Linux). On a loaded machine at nice 19 this is the
/// part of `cpu_ms` that is waiting for a core, not work.
pub fn sched_wait_ns() -> Option<u64> {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().nth(1)?.parse().ok()
}

impl Player for Scene {
    fn submit(&mut self, gpu: &GpuContext, path: &PathFile, n: u64, starve_ms: f64) -> (CameraState, FrameReport, f64) {
        let t = Instant::now();
        let cam = self.prepare(gpu, path, n);
        if starve_ms > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(starve_ms * 1e-3));
        }
        let update = t.elapsed().as_secs_f64() * 1e3;
        let r = self.graph.run_frame(gpu).expect("frame");
        (cam, r, update)
    }
    fn graph(&mut self) -> &mut FrameGraph {
        &mut self.graph
    }
}

/// One frame read back for determinism checks and images.
pub struct Readback {
    /// Visibility buffer: depth bits in the high word, `slot << 7 | triangle` in the low.
    pub vis: Vec<u64>,
    /// Stable identity of pool slots `0..drawn`.
    pub ids: Vec<NodeId>,
    pub drawn: u32,
    /// Visible clusters that did not fit in the pool.
    pub dropped: u32,
}

/// A run of consecutive measured frames (one repeat of one scored stretch).
pub struct Block {
    pub name: String,
    pub frames: Vec<u64>,
}

/// One measured frame.
#[derive(Clone, Debug)]
pub struct FrameRec {
    pub block: usize,
    pub n: u64,
    pub segment: String,
    pub band: Band,
    pub cpu_ms: f64,
    pub cpu_update_ms: f64,
    pub cpu_record_ms: f64,
    /// Run-queue wait of the main thread during submit (ms; part of `cpu_ms`).
    pub sched_wait_ms: f64,
    pub cpu_detail: Vec<(&'static str, f64)>,
    /// GPU frame time without the ballast pass (rule 8).
    pub gpu_ms: f64,
    pub gpu_total_ms: f64,
    pub ballast_ms: f64,
    pub passes: Vec<(&'static str, f64)>,
    pub d_m: f64,
    pub v_over_d: f64,
    /// Sampler time at submit, seconds (loop period = difference between frames).
    pub t_submit_s: f64,
}

impl FrameRec {
    /// ADR 0005: frame time is the larger of the CPU and GPU halves.
    pub fn frame_ms(&self) -> f64 {
        self.cpu_ms.max(self.gpu_ms)
    }
}

pub struct Played {
    pub frames: Vec<FrameRec>,
    /// Sampler-time windows `[first submit, last submit]` per block.
    pub windows: Vec<(f64, f64)>,
    /// GPU busy fraction per block (all GPU work including ballast over wall time).
    pub busy: Vec<f64>,
    pub warm_ok: bool,
    pub warm_s: f64,
    pub dropped_timings: u64,
    pub guard_violations: usize,
}

/// Streams frame records to `frames.jsonl`, flushed every 50 frames and at the end.
pub struct FramesWriter {
    w: BufWriter<File>,
    lines: usize,
}

impl FramesWriter {
    pub fn create(path: &Path) -> FramesWriter {
        FramesWriter { w: BufWriter::new(File::create(path).expect("frames.jsonl")), lines: 0 }
    }
    fn write(&mut self, path_name: &str, block: &str, r: &FrameRec) {
        let passes: serde_json::Map<String, Value> = r.passes.iter().map(|(k, v)| (k.to_string(), round4(*v))).collect();
        let line = json!({
            "path": path_name, "block": block, "n": r.n, "segment": r.segment, "band": format!("{:?}", r.band),
            "cpu_ms": round4(r.cpu_ms), "cpu_update_ms": round4(r.cpu_update_ms), "cpu_record_ms": round4(r.cpu_record_ms),
            "sched_wait_ms": round4(r.sched_wait_ms), "cpu_detail": r.cpu_detail.iter().map(|(k, v)| (k.to_string(), round4(*v))).collect::<serde_json::Map<String, Value>>(),
            "gpu_ms": round4(r.gpu_ms), "gpu_total_ms": round4(r.gpu_total_ms), "ballast_ms": round4(r.ballast_ms),
            "frame_ms": round4(r.frame_ms()), "passes": passes, "d_m": round4(r.d_m), "v_over_d": round4(r.v_over_d), "t_submit_s": round4(r.t_submit_s),
        });
        let _ = writeln!(self.w, "{line}");
        self.lines += 1;
        if self.lines.is_multiple_of(50) {
            let _ = self.w.flush();
        }
    }
    pub fn flush(&mut self) {
        let _ = self.w.flush();
    }
}

/// What the CPU knows about a submitted frame until its GPU timings arrive.
struct Meta {
    block: usize,
    n: u64,
    segment: String,
    band: Band,
    update_ms: f64,
    sched_wait_ms: f64,
    cpu_detail: Vec<(&'static str, f64)>,
    d_m: f64,
    v_over_d: f64,
    t_submit_s: f64,
}

struct Pending {
    graph_frame: u64,
    meta: Option<Meta>,
}

/// Matches arrived GPU timings to submitted frames and streams their records.
fn collect_timings(scene: &mut dyn Player, pending: &mut VecDeque<Pending>, frames: &mut Vec<FrameRec>, out: &mut FramesWriter, path: &PathFile, blocks: &[Block]) {
    for t in scene.graph().drain_timings() {
        while pending.front().is_some_and(|p| p.graph_frame < t.frame_index) {
            pending.pop_front(); // timings dropped for this frame (no free query slot)
        }
        if let Some(p) = pending.front()
            && p.graph_frame == t.frame_index
        {
            let p = pending.pop_front().unwrap();
            if let Some(meta) = p.meta {
                let r = to_rec(&t, &meta);
                out.write(&path.name, &blocks[r.block].name, &r);
                frames.push(r);
            }
        }
    }
}

fn to_rec(t: &FrameTimings, m: &Meta) -> FrameRec {
    let (block, n, band, update, d, vod, ts) = (m.block, m.n, m.band, m.update_ms, m.d_m, m.v_over_d, m.t_submit_s);
    let segment = &m.segment;
    let ballast = t.passes.iter().find(|p| p.0 == BALLAST_PASS).map_or(0.0, |p| p.1);
    FrameRec {
        block,
        n,
        segment: segment.clone(),
        band,
        cpu_ms: update + t.cpu_ms_record,
        cpu_update_ms: update,
        sched_wait_ms: m.sched_wait_ms,
        cpu_detail: m.cpu_detail.clone(),
        cpu_record_ms: t.cpu_ms_record,
        gpu_ms: t.gpu_ms_total - ballast,
        gpu_total_ms: t.gpu_ms_total,
        ballast_ms: ballast,
        passes: t.passes.iter().filter(|p| p.0 != BALLAST_PASS).copied().collect(),
        d_m: d,
        v_over_d: vod,
        t_submit_s: ts,
    }
}

/// Rule 3: warm-up ends only after a whole pass over the `len` warm frames, as soon as the
/// clocks are warm (`Some(true)`) or, cold, after the timeout (`Some(false)`). Ending inside a
/// pass would start scoring far from the last lead frame (a jump, with its streaming burst), and
/// a pass that alone outlasts the timeout is not a cold clock.
fn warm_end(played: usize, len: usize, elapsed_s: f64, warm: impl FnOnce() -> bool) -> Option<bool> {
    if !played.is_multiple_of(len) {
        return None;
    }
    let w = warm();
    (w || elapsed_s >= WARM_TIMEOUT_S).then_some(w)
}

/// Plays `warm` frames (whole passes) until the clocks have been warm for 1 s (rule 3), then
/// every block back to back. `starve_ms` sleeps the CPU that long per measured frame
/// (the idle-detection test). Records go to `out` as they arrive.
#[allow(clippy::too_many_arguments)]
pub fn play(
    scene: &mut dyn Player,
    gpu: &GpuContext,
    path: &PathFile,
    sampler: &Sampler,
    warm: &[u64],
    blocks: &[Block],
    starve_ms: f64,
    out: &mut FramesWriter,
) -> Played {
    let mut pending: VecDeque<Pending> = VecDeque::new();
    let mut frames = Vec::new();
    let guard_violations = 0;

    // Warm-up (unscored).
    let t_warm = Instant::now();
    let mut i = 0usize;
    let warm_ok = loop {
        let n = warm[i % warm.len()];
        let (_, r, _) = scene.submit(gpu, path, n, 0.0);
        pending.push_back(Pending { graph_frame: r.frame_index, meta: None });
        collect_timings(scene, &mut pending, &mut frames, out, path, blocks);
        i += 1;
        if let Some(ok) = warm_end(i, warm.len(), t_warm.elapsed().as_secs_f64(), || sampler.warm_for_1s()) {
            break ok;
        }
    };
    let warm_s = t_warm.elapsed().as_secs_f64();

    let now = || sampler.now();
    let mut played = play_blocks(scene, gpu, path, &now, blocks, starve_ms, out, pending, frames, guard_violations);
    played.warm_ok = warm_ok;
    played.warm_s = warm_s;
    played
}

/// Plays every block back to back with no warm-up (the caller warms the GPU) and
/// returns the records; `now` is the clock for submit times and block windows.
pub fn play_blocks_cold(scene: &mut dyn Player, gpu: &GpuContext, path: &PathFile, now: &dyn Fn() -> f64, blocks: &[Block], out: &mut FramesWriter) -> Played {
    play_blocks(scene, gpu, path, now, blocks, 0.0, out, VecDeque::new(), Vec::new(), 0)
}

#[allow(clippy::too_many_arguments)]
fn play_blocks(
    scene: &mut dyn Player,
    gpu: &GpuContext,
    path: &PathFile,
    now: &dyn Fn() -> f64,
    blocks: &[Block],
    starve_ms: f64,
    out: &mut FramesWriter,
    mut pending: VecDeque<Pending>,
    mut frames: Vec<FrameRec>,
    mut guard_violations: usize,
) -> Played {
    let names: Vec<String> = path.segments.iter().map(|s| s.name.clone()).collect();
    let mut windows = Vec::new();
    for (b, block) in blocks.iter().enumerate() {
        let t0 = now();
        for &n in &block.frames {
            let w0 = sched_wait_ns();
            let (cam, r, update) = scene.submit(gpu, path, n, starve_ms);
            let sched_wait_ms = w0.zip(sched_wait_ns()).map_or(f64::NAN, |(a, b)| b.saturating_sub(a) as f64 * 1e-6);
            let cpu_detail = scene.cpu_detail();
            guard_violations += r.guard_violations.len();
            let seg = match &cam.mode {
                CameraMode::Playback { segment, .. } => names[*segment as usize].clone(),
                CameraMode::Interactive => String::new(),
            };
            pending.push_back(Pending {
                graph_frame: r.frame_index,
                meta: Some(Meta {
                    block: b,
                    n,
                    segment: seg,
                    band: cam.band,
                    update_ms: update,
                    sched_wait_ms,
                    cpu_detail,
                    d_m: cam.d_raw_m,
                    v_over_d: cam.v_over_d,
                    t_submit_s: now(),
                }),
            });
            collect_timings(scene, &mut pending, &mut frames, out, path, blocks);
        }
        windows.push((t0, now()));
    }
    scene.graph().finish(gpu);
    collect_timings(scene, &mut pending, &mut frames, out, path, blocks);
    out.flush();

    let busy = (0..blocks.len())
        .map(|b| {
            let g: Vec<f64> = frames.iter().filter(|r| r.block == b).map(|r| r.gpu_total_ms).collect();
            let mean = g.iter().sum::<f64>() / g.len().max(1) as f64;
            let wall_ms = (windows[b].1 - windows[b].0) * 1e3;
            mean * blocks[b].frames.len() as f64 / wall_ms
        })
        .collect();
    Played {
        frames,
        windows,
        busy,
        warm_ok: true,
        warm_s: 0.0,
        dropped_timings: scene.graph().dropped_timings(),
        guard_violations,
    }
}

/// `{frames, gpu_ms, cpu_ms, frame_ms}` summary over `recs`.
pub fn group_stats(recs: &[&FrameRec]) -> Value {
    let g: Vec<f64> = recs.iter().map(|r| r.gpu_ms).collect();
    let c: Vec<f64> = recs.iter().map(|r| r.cpu_ms).collect();
    let f: Vec<f64> = recs.iter().map(|r| r.frame_ms()).collect();
    json!({ "frames": recs.len(), "gpu_ms": summary(&g), "cpu_ms": summary(&c), "frame_ms": summary(&f) })
}

/// Per-pass `{p50, p95, p99}` over `recs`.
pub fn pass_stats(recs: &[&FrameRec]) -> Value {
    let mut names: Vec<&'static str> = Vec::new();
    for r in recs {
        for p in &r.passes {
            if !names.contains(&p.0) {
                names.push(p.0);
            }
        }
    }
    let mut m = serde_json::Map::new();
    for name in names {
        let v: Vec<f64> = recs.iter().filter_map(|r| r.passes.iter().find(|p| p.0 == name).map(|p| p.1)).collect();
        m.insert(name.to_string(), json!({"p50": round4(pct(&v, 0.5)), "p95": round4(pct(&v, 0.95)), "p99": round4(pct(&v, 0.99))}));
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first scored frame follows the last lead frame, however slow the scene is.
    #[test]
    fn warm_up_ends_after_a_whole_pass() {
        // Clocks warm since frame 50: the 1,300 warm and lead frames are still played out.
        let end = |ms: f64, warm: bool| (1..).find_map(|i| warm_end(i, 1300, i as f64 * ms * 1e-3, || warm).map(|w| (i, w))).unwrap();
        assert_eq!(end(5.0, true), (1300, true));
        // 11 ms per frame: one pass takes 14.3 s, longer than the timeout. Warm all the same.
        assert_eq!(end(11.0, true), (1300, true));
        // Warm only during the second pass, and never.
        assert_eq!((1..).find_map(|i| warm_end(i, 1300, 0.0, || i > 1400).map(|w| (i, w))), Some((2600, true)));
        assert_eq!(end(5.0, false), (2600, false));
    }
}
