//! Per-pass GPU timestamps, read back a few frames late through a ring of query
//! buffers. Nothing here ever waits on the GPU.
//!
//! Query layout per frame slot: `[0]` frame begin and `[1]` frame end (written on the
//! encoder, so they bracket everything in the command buffer), then `[2 + 2i]` and
//! `[3 + 2i]` around pass `i`. `gpu_ms_total` is the bracket, so work that is not
//! inside a timed pass shows up as `timer_coverage < 1`.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::GpuContext;

/// GPU and CPU cost of one frame, as handed to the bench.
#[derive(Clone, Debug, Default)]
pub struct FrameTimings {
    pub frame_index: u64,
    /// Main-thread wall time from the start of the previous frame to the start of this one.
    pub cpu_ms_frame: f64,
    /// Main-thread time to record and submit this frame's command buffer.
    pub cpu_ms_record: f64,
    /// First to last timestamp of the frame's command buffer. NaN without timestamp support.
    pub gpu_ms_total: f64,
    /// `(pass name, GPU ms)` in execution order. Empty when pass timestamps are off.
    pub passes: Vec<(&'static str, f64)>,
    pub dispatches: u32,
    pub draws: u32,
}

impl FrameTimings {
    /// `render.timer_coverage`: sum of pass times over the GPU frame time.
    pub fn timer_coverage(&self) -> f64 {
        self.passes.iter().map(|p| p.1).sum::<f64>() / self.gpu_ms_total
    }
}

const FREE: u8 = 0;
const PENDING: u8 = 1;
const MAPPED: u8 = 2;
const FAILED: u8 = 3;

struct Slot {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    state: Arc<AtomicU8>,
    used: u32,
    pending: FrameTimings,
}

/// Ring of timestamp query sets. Owned by the frame graph; usable on its own.
pub struct GpuTimer {
    slots: Vec<Slot>,
    max_passes: u32,
    period_ns: f64,
    current: Option<usize>,
    next: usize,
    order: VecDeque<usize>,
    ready: VecDeque<FrameTimings>,
    enabled: bool,
    /// Frames whose timings were skipped because every slot was still in flight.
    pub dropped_frames: u64,
}

/// Timestamp indices for one pass.
#[derive(Clone, Copy)]
pub struct PassQueries<'a> {
    pub set: &'a wgpu::QuerySet,
    pub begin: u32,
    pub end: u32,
}

impl GpuTimer {
    /// `slots` frames can be in flight before timings are dropped; `max_passes` per frame.
    pub fn new(gpu: &GpuContext, slots: usize, max_passes: u32) -> Self {
        let enabled = gpu.has_timestamps();
        let count = 2 + 2 * max_passes;
        let slots = if enabled {
            (0..slots)
                .map(|_| Slot {
                    queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("stw.timer"),
                        ty: wgpu::QueryType::Timestamp,
                        count,
                    }),
                    resolve: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("stw.timer.resolve"),
                        size: count as u64 * 8,
                        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                        mapped_at_creation: false,
                    }),
                    readback: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("stw.timer.readback"),
                        size: count as u64 * 8,
                        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                    state: Arc::new(AtomicU8::new(FREE)),
                    used: 0,
                    pending: FrameTimings::default(),
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            slots,
            max_passes,
            period_ns: gpu.queue.get_timestamp_period() as f64,
            current: None,
            next: 0,
            order: VecDeque::new(),
            ready: VecDeque::new(),
            enabled,
            dropped_frames: 0,
        }
    }

    /// Starts a frame: writes the frame-begin timestamp if a slot is free.
    pub fn begin_frame(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.current = None;
        if !self.enabled {
            return;
        }
        let i = self.next;
        if self.slots[i].state.load(Ordering::Acquire) != FREE {
            self.dropped_frames += 1;
            return;
        }
        self.next = (i + 1) % self.slots.len();
        let s = &mut self.slots[i];
        s.used = 2;
        s.pending = FrameTimings::default();
        encoder.write_timestamp(&s.queries, 0);
        self.current = Some(i);
    }

    /// Reserves the begin/end timestamp pair for the next pass. `None` when this frame
    /// is untimed (no free slot, no timestamp support, or more than `max_passes`).
    pub fn pass(&mut self, name: &'static str) -> Option<PassQueries<'_>> {
        let s = &mut self.slots[self.current?];
        if s.used >= 2 + 2 * self.max_passes {
            return None;
        }
        let begin = s.used;
        s.used += 2;
        s.pending.passes.push((name, 0.0));
        Some(PassQueries { set: &s.queries, begin, end: begin + 1 })
    }

    /// Like [`GpuTimer::pass`] but returns only the indices, so a span of several passes
    /// (a timing group) can write its begin and end on different passes. Get the query
    /// set with [`GpuTimer::query_set`].
    pub fn reserve(&mut self, name: &'static str) -> Option<(u32, u32)> {
        self.pass(name).map(|q| (q.begin, q.end))
    }

    /// The query set of the frame being recorded, if it is timed.
    pub fn query_set(&self) -> Option<&wgpu::QuerySet> {
        self.current.map(|i| &self.slots[i].queries)
    }

    /// Ends the frame: writes the frame-end timestamp and resolves into the readback buffer.
    pub fn end_frame(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(i) = self.current else { return };
        let s = &self.slots[i];
        encoder.write_timestamp(&s.queries, 1);
        encoder.resolve_query_set(&s.queries, 0..s.used, &s.resolve, 0);
        encoder.copy_buffer_to_buffer(&s.resolve, 0, &s.readback, 0, s.used as u64 * 8);
    }

    /// Call right after `queue.submit`: requests the asynchronous map of this frame's
    /// results. `info` carries the CPU-side fields, delivered with the GPU numbers.
    /// Without timestamp support the frame is delivered at once with NaN GPU times.
    pub fn after_submit(&mut self, info: FrameTimings) {
        let Some(i) = self.current.take() else {
            if !self.enabled {
                self.ready.push_back(FrameTimings { gpu_ms_total: f64::NAN, ..info });
            }
            return;
        };
        let s = &mut self.slots[i];
        let names = std::mem::take(&mut s.pending.passes);
        s.pending = FrameTimings { passes: names, ..info };
        s.state.store(PENDING, Ordering::Release);
        let state = s.state.clone();
        s.readback.slice(..s.used as u64 * 8).map_async(wgpu::MapMode::Read, move |r| {
            state.store(if r.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
        });
        self.order.push_back(i);
    }

    /// Collects every finished frame (in order) without blocking. Map callbacks fire
    /// during `device.poll`, which the frame graph calls with `PollType::Poll`.
    pub fn collect(&mut self) {
        while let Some(&i) = self.order.front() {
            let s = &mut self.slots[i];
            match s.state.load(Ordering::Acquire) {
                MAPPED => {
                    let n = s.used as usize;
                    let ticks: Vec<u64> = {
                        let view = s.readback.slice(..n as u64 * 8).get_mapped_range().expect("mapped range");
                        bytemuck::cast_slice::<u8, u64>(&view).to_vec()
                    };
                    s.readback.unmap();
                    let ms = |a: u64, b: u64| b.wrapping_sub(a) as f64 * self.period_ns * 1e-6;
                    let mut t = std::mem::take(&mut s.pending);
                    t.gpu_ms_total = ms(ticks[0], ticks[1]);
                    for (k, p) in t.passes.iter_mut().enumerate() {
                        p.1 = ms(ticks[2 + 2 * k], ticks[3 + 2 * k]);
                    }
                    // A timing group split by other passes reports the sum of its spans.
                    let mut merged: Vec<(&'static str, f64)> = Vec::with_capacity(t.passes.len());
                    for p in t.passes.drain(..) {
                        match merged.iter_mut().find(|m| m.0 == p.0) {
                            Some(m) => m.1 += p.1,
                            None => merged.push(p),
                        }
                    }
                    t.passes = merged;
                    self.ready.push_back(t);
                }
                FAILED => {
                    self.dropped_frames += 1;
                }
                _ => break,
            }
            s.state.store(FREE, Ordering::Release);
            self.order.pop_front();
        }
    }

    /// Delivered timings that nobody has taken yet.
    pub(crate) fn ready(&self) -> impl Iterator<Item = &FrameTimings> {
        self.ready.iter()
    }

    /// Takes all delivered timings, oldest first.
    pub fn drain(&mut self) -> impl Iterator<Item = FrameTimings> + '_ {
        self.ready.drain(..)
    }
}
