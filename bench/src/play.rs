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
use stw_render_core::{FrameGraph, FrameTimings, GpuContext, ResourceId, register_pass, vis};

use crate::cond::Sampler;
use crate::standin::{Standin, Terrain};
use crate::stats::{pct, round4, summary};

/// Pass that keeps the GPU busy between frames on a loaded machine (see README
/// "Keeping the GPU busy"). Excluded from `gpu_ms`, included in `gpu_busy_frac`.
pub const BALLAST_PASS: &str = "bench.ballast";
const BALLAST_BUF: ResourceId = ResourceId::Shared("bench.ballast_buf");
static BALLAST_WRITES: [ResourceId; 1] = [BALLAST_BUF];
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
        let mut graph = FrameGraph::new(gpu, 8);
        graph.max_frames_in_flight = frames_in_flight;
        vis::add_visibility(&mut graph, gpu, width, height);
        let standin = Standin::add(&mut graph, gpu, terrain, width, height, 1 << 16);
        if ballast_ms > 0.0 {
            let iterations = (ballast_ms / BALLAST_MS_PER_1024_ITER * 1024.0).round().max(1.0) as u32;
            BusyPass::import_buffer(&mut graph, gpu, BALLAST_BUF, 1 << 20);
            register_pass(&mut graph, Box::new(BusyPass::new(gpu, BALLAST_PASS, BALLAST_BUF, &[], &BALLAST_WRITES, 1 << 20, iterations)));
        }
        Scene { graph, standin, width, height }
    }

    /// Camera for frame `n`, parameters uploaded; returns the state and the CPU ms spent.
    pub fn prepare(&mut self, gpu: &GpuContext, path: &PathFile, n: u64) -> CameraState {
        let cam = evaluate_path_with(path, n, &self.standin.terrain);
        let setup = self.standin.prepare(gpu, &cam);
        vis::write_uniforms(&self.graph, gpu, setup.view_proj, self.width, self.height, n as u32);
        cam
    }

    /// Renders frame `n` once and reads back the visibility buffer (blocking; not timed).
    pub fn render_and_read(&mut self, gpu: &GpuContext, path: &PathFile, n: u64) -> (Vec<u64>, u32, u32) {
        self.prepare(gpu, path, n);
        self.graph.run_frame(gpu).expect("frame");
        let (drawn, dropped) = self.standin.read_counts(&mut self.graph, gpu);
        let buf = vis::read_vis_buffer(&mut self.graph, gpu);
        self.graph.drain_timings();
        (buf, drawn, dropped)
    }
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
    d_m: f64,
    v_over_d: f64,
    t_submit_s: f64,
}

struct Pending {
    graph_frame: u64,
    meta: Option<Meta>,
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

/// Plays `warm` frames (cycled) until the clocks have been warm for 1 s (rule 3), then
/// every block back to back. `starve_ms` sleeps the CPU that long per measured frame
/// (the idle-detection test). Records go to `out` as they arrive.
#[allow(clippy::too_many_arguments)]
pub fn play(
    scene: &mut Scene,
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
    let mut guard_violations = 0;
    let names: Vec<String> = path.segments.iter().map(|s| s.name.clone()).collect();

    let collect = |scene: &mut Scene, pending: &mut VecDeque<Pending>, frames: &mut Vec<FrameRec>, out: &mut FramesWriter| {
        for t in scene.graph.drain_timings() {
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
    };

    // Warm-up (unscored).
    let t_warm = Instant::now();
    let mut warm_ok = false;
    let mut i = 0usize;
    while t_warm.elapsed() < Duration::from_secs_f64(WARM_TIMEOUT_S) {
        let n = warm[i % warm.len()];
        scene.prepare(gpu, path, n);
        let r = scene.graph.run_frame(gpu).expect("frame");
        pending.push_back(Pending { graph_frame: r.frame_index, meta: None });
        collect(scene, &mut pending, &mut frames, out);
        i += 1;
        if i >= warm.len() && sampler.warm_for_1s() {
            warm_ok = true;
            break;
        }
    }
    let warm_s = t_warm.elapsed().as_secs_f64();

    let mut windows = Vec::new();
    for (b, block) in blocks.iter().enumerate() {
        let t0 = sampler.now();
        for &n in &block.frames {
            let t = Instant::now();
            let cam = scene.prepare(gpu, path, n);
            if starve_ms > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(starve_ms * 1e-3));
            }
            let update = t.elapsed().as_secs_f64() * 1e3;
            let r = scene.graph.run_frame(gpu).expect("frame");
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
                    d_m: cam.d_raw_m,
                    v_over_d: cam.v_over_d,
                    t_submit_s: sampler.now(),
                }),
            });
            collect(scene, &mut pending, &mut frames, out);
        }
        windows.push((t0, sampler.now()));
    }
    scene.graph.finish(gpu);
    collect(scene, &mut pending, &mut frames, out);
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
        warm_ok,
        warm_s,
        dropped_timings: scene.graph.dropped_timings(),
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

/// Per-pass `{p50, p99}` over `recs`.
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
        m.insert(name.to_string(), json!({"p50": round4(pct(&v, 0.5)), "p99": round4(pct(&v, 0.99))}));
    }
    Value::Object(m)
}
