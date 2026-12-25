//! Work counters per pass, for machines whose timings cannot be trusted (shared GPUs).
//!
//! Off unless `STW_COUNTERS=FILE.json` is set (or [`crate::FrameGraph::enable_counters`] is
//! called). Off, every hook here is one relaxed load of a false flag, no query exists and the
//! device is created without the feature. On, each pass gets a pipeline statistics query, every
//! pass is timed on its own, and `FrameGraph::finish` writes one table over the last
//! [`WINDOW`] frames.
//!
//! What is counted: Vulkan pipeline statistics (vertex, fragment and compute shader
//! invocations, triangles into and out of the clipper), draws, dispatches, bytes uploaded
//! through [`Queue`], bytes copied and cleared through [`Encoder`], attachment bytes.
//! What is not: work on an encoder a layer creates and submits itself (`other_submits` says
//! how many), passes opened on the raw encoder (`raw_encoder` marks the pass), buffers filled
//! at creation, texture and buffer reads (Vulkan has no counter for them).

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed, Ordering::SeqCst};

use serde_json::{Value, json};

use crate::{FrameTimings, GpuContext};

/// Frames the table covers: the last ones before `finish`.
pub const WINDOW: usize = 64;
/// Statistics queries per frame (passes, nested ones included); later passes read `null`.
const MAX_QUERIES: u32 = 512;
/// Bit order is the order the results arrive in.
const STATS: usize = 5;
const FIELDS: [&str; 13] = [
    "vertex_invocations",
    "clip_triangles_in",
    "clip_triangles_out",
    "fragment_invocations",
    "compute_invocations",
    "draws",
    "dispatches",
    "upload_bytes",
    "copy_bytes",
    "clear_bytes",
    "attachment_bytes",
    "attachment_load_bytes",
    "target_pixels",
];
const DRAWS: usize = 5;
const DISPATCHES: usize = 6;
const UPLOAD: usize = 7;
const COPY: usize = 8;
const CLEAR: usize = 9;
const ATTACH: usize = 10;
const ATTACH_LOAD: usize = 11;
const PIXELS: usize = 12;

static ON: AtomicBool = AtomicBool::new(false);
static UPLOADED: AtomicU64 = AtomicU64::new(0);
static SUBMITS: AtomicU64 = AtomicU64::new(0);
/// Frames behind the file this process wrote last: a small helper graph must not replace it.
static WRITTEN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Default)]
struct PassCounts {
    name: &'static str,
    v: [u64; FIELDS.len()],
    /// Queries of this pass.
    queries: std::ops::Range<u32>,
    no_query: bool,
    raw_encoder: bool,
}

struct Frame {
    index: u64,
    passes: Vec<PassCounts>,
    upload: u64,
    other_submits: u64,
}

struct Recording {
    set: Option<wgpu::QuerySet>,
    next: u32,
    passes: Vec<PassCounts>,
}

thread_local! {
    /// The frame this thread is recording.
    static REC: RefCell<Option<Recording>> = const { RefCell::new(None) };
}

fn pass(f: impl FnOnce(&mut PassCounts)) {
    if ON.load(Relaxed) {
        REC.with_borrow_mut(|r| r.as_mut().and_then(|r| r.passes.last_mut()).map(f));
    }
}

pub(crate) fn env_path() -> Option<PathBuf> {
    std::env::var_os("STW_COUNTERS").filter(|p| !p.is_empty()).map(PathBuf::from)
}

pub(crate) fn begin_pass(name: &'static str) {
    if ON.load(Relaxed) {
        REC.with_borrow_mut(|r| {
            if let Some(r) = r {
                r.passes.push(PassCounts { name, queries: r.next..r.next, ..Default::default() });
            }
        });
    }
}

pub(crate) fn end_pass(dispatches: u32, draws: u32) {
    pass(|p| {
        p.v[DISPATCHES] += dispatches as u64;
        p.v[DRAWS] += draws as u64;
    });
}

/// Gives `begin` the next query; true if it was called (the caller must then end the query).
pub(crate) fn begin_query(begin: impl FnOnce(&wgpu::QuerySet, u32)) -> bool {
    if !ON.load(Relaxed) {
        return false;
    }
    REC.with_borrow_mut(|r| {
        let Some(r) = r else { return false };
        let Some(p) = r.passes.last_mut() else { return false };
        match &r.set {
            Some(set) if r.next < MAX_QUERIES => {
                begin(set, r.next);
                r.next += 1;
                p.queries.end = r.next;
                true
            }
            _ => {
                p.no_query = true;
                false
            }
        }
    })
}

fn texel_bytes(f: wgpu::TextureFormat) -> u64 {
    f.block_copy_size(None).or(f.block_copy_size(Some(wgpu::TextureAspect::DepthOnly))).unwrap_or(4) as u64
}

fn copy_size(f: wgpu::TextureFormat, e: wgpu::Extent3d) -> u64 {
    let (w, h) = f.block_dimensions();
    e.width.div_ceil(w) as u64 * e.height.div_ceil(h) as u64 * e.depth_or_array_layers as u64 * texel_bytes(f)
}

/// One attachment: a single layer, counted at mip 0 (a view does not tell its mip).
pub(crate) fn attachment(view: &wgpu::TextureView, load: bool) {
    pass(|p| {
        let t = view.texture();
        let px = t.width() as u64 * t.height() as u64;
        let b = px * texel_bytes(t.format());
        p.v[ATTACH] += b;
        p.v[ATTACH_LOAD] += if load { b } else { 0 };
        p.v[PIXELS] = p.v[PIXELS].max(px);
    });
}

/// `wgpu::Queue` that counts the bytes written through it.
#[derive(Clone, Debug)]
pub struct Queue(pub(crate) wgpu::Queue);

impl Deref for Queue {
    type Target = wgpu::Queue;
    fn deref(&self) -> &wgpu::Queue {
        &self.0
    }
}

fn uploaded(bytes: u64) {
    if ON.load(Relaxed) {
        UPLOADED.fetch_add(bytes, Relaxed);
        pass(|p| p.v[UPLOAD] += bytes);
    }
}

impl Queue {
    pub fn write_buffer(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]) {
        uploaded(data.len() as u64);
        self.0.write_buffer(buffer, offset, data);
    }
    pub fn write_buffer_with(&self, buffer: &wgpu::Buffer, offset: u64, size: wgpu::BufferSize) -> Option<wgpu::QueueWriteBufferView> {
        uploaded(size.get());
        self.0.write_buffer_with(buffer, offset, size)
    }
    pub fn write_texture(&self, texture: wgpu::TexelCopyTextureInfo<'_>, data: &[u8], layout: wgpu::TexelCopyBufferLayout, size: wgpu::Extent3d) {
        uploaded(data.len() as u64);
        self.0.write_texture(texture, data, layout, size);
    }
    pub fn submit<I: IntoIterator<Item = wgpu::CommandBuffer>>(&self, buffers: I) -> Option<wgpu::SubmissionIndex> {
        if ON.load(Relaxed) {
            SUBMITS.fetch_add(1, Relaxed);
        }
        self.0.submit(buffers)
    }
}

/// The command encoder of a copy pass. Copies and passes made through it are counted; code
/// that takes a `&mut wgpu::CommandEncoder` still accepts it, and marks the pass `raw_encoder`.
pub struct Encoder<'a>(pub(crate) &'a mut wgpu::CommandEncoder);

impl Deref for Encoder<'_> {
    type Target = wgpu::CommandEncoder;
    fn deref(&self) -> &wgpu::CommandEncoder {
        self.0
    }
}

impl DerefMut for Encoder<'_> {
    fn deref_mut(&mut self) -> &mut wgpu::CommandEncoder {
        pass(|p| p.raw_encoder = true);
        self.0
    }
}

impl Encoder<'_> {
    pub fn copy_buffer_to_buffer(&mut self, src: &wgpu::Buffer, src_offset: u64, dst: &wgpu::Buffer, dst_offset: u64, size: impl Into<Option<u64>>) {
        let size = size.into();
        pass(|p| p.v[COPY] += size.unwrap_or(src.size() - src_offset));
        self.0.copy_buffer_to_buffer(src, src_offset, dst, dst_offset, size);
    }
    pub fn copy_texture_to_texture(&mut self, src: wgpu::TexelCopyTextureInfo<'_>, dst: wgpu::TexelCopyTextureInfo<'_>, size: wgpu::Extent3d) {
        pass(|p| p.v[COPY] += copy_size(src.texture.format(), size));
        self.0.copy_texture_to_texture(src, dst, size);
    }
    pub fn copy_texture_to_buffer(&mut self, src: wgpu::TexelCopyTextureInfo<'_>, dst: wgpu::TexelCopyBufferInfo<'_>, size: wgpu::Extent3d) {
        pass(|p| p.v[COPY] += copy_size(src.texture.format(), size));
        self.0.copy_texture_to_buffer(src, dst, size);
    }
    pub fn copy_buffer_to_texture(&mut self, src: wgpu::TexelCopyBufferInfo<'_>, dst: wgpu::TexelCopyTextureInfo<'_>, size: wgpu::Extent3d) {
        pass(|p| p.v[COPY] += copy_size(dst.texture.format(), size));
        self.0.copy_buffer_to_texture(src, dst, size);
    }
    pub fn clear_buffer(&mut self, buffer: &wgpu::Buffer, offset: u64, size: Option<u64>) {
        pass(|p| p.v[CLEAR] += size.unwrap_or(buffer.size() - offset));
        self.0.clear_buffer(buffer, offset, size);
    }
    pub fn begin_render_pass(&mut self, desc: &wgpu::RenderPassDescriptor<'_>) -> RenderPass<'_> {
        for c in desc.color_attachments.iter().flatten() {
            attachment(c.view, matches!(c.ops.load, wgpu::LoadOp::Load));
        }
        if let Some(d) = &desc.depth_stencil_attachment {
            attachment(d.view, d.depth_ops.is_some_and(|o| matches!(o.load, wgpu::LoadOp::Load)));
        }
        let mut pass = self.0.begin_render_pass(desc);
        let query = begin_query(|s, k| pass.begin_pipeline_statistics_query(s, k));
        RenderPass { pass, query }
    }
    pub fn begin_compute_pass(&mut self, desc: &wgpu::ComputePassDescriptor<'_>) -> ComputePass<'_> {
        let mut pass = self.0.begin_compute_pass(desc);
        let query = begin_query(|s, k| pass.begin_pipeline_statistics_query(s, k));
        ComputePass { pass, query }
    }
}

/// A render pass opened inside a copy pass.
pub struct RenderPass<'e> {
    pass: wgpu::RenderPass<'e>,
    query: bool,
}

impl<'e> Deref for RenderPass<'e> {
    type Target = wgpu::RenderPass<'e>;
    fn deref(&self) -> &Self::Target {
        &self.pass
    }
}

impl DerefMut for RenderPass<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pass
    }
}

impl RenderPass<'_> {
    pub fn draw(&mut self, vertices: std::ops::Range<u32>, instances: std::ops::Range<u32>) {
        pass(|p| p.v[DRAWS] += 1);
        self.pass.draw(vertices, instances);
    }
    pub fn draw_indexed(&mut self, indices: std::ops::Range<u32>, base_vertex: i32, instances: std::ops::Range<u32>) {
        pass(|p| p.v[DRAWS] += 1);
        self.pass.draw_indexed(indices, base_vertex, instances);
    }
    pub fn draw_indexed_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        pass(|p| p.v[DRAWS] += 1);
        self.pass.draw_indexed_indirect(buf, offset);
    }
    pub fn draw_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        pass(|p| p.v[DRAWS] += 1);
        self.pass.draw_indirect(buf, offset);
    }
}

impl Drop for RenderPass<'_> {
    fn drop(&mut self) {
        if self.query {
            self.pass.end_pipeline_statistics_query();
        }
    }
}

/// A compute pass opened inside a copy pass.
pub struct ComputePass<'e> {
    pass: wgpu::ComputePass<'e>,
    query: bool,
}

impl<'e> Deref for ComputePass<'e> {
    type Target = wgpu::ComputePass<'e>;
    fn deref(&self) -> &Self::Target {
        &self.pass
    }
}

impl DerefMut for ComputePass<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pass
    }
}

impl ComputePass<'_> {
    pub fn dispatch_workgroups_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        pass(|p| p.v[DISPATCHES] += 1);
        self.pass.dispatch_workgroups_indirect(buf, offset);
    }
    pub fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
        pass(|p| p.v[DISPATCHES] += 1);
        self.pass.dispatch_workgroups(x, y, z);
    }
}

impl Drop for ComputePass<'_> {
    fn drop(&mut self) {
        if self.query {
            self.pass.end_pipeline_statistics_query();
        }
    }
}

struct Pending {
    frame: Frame,
    /// Readback buffer and its map state: 0 waiting, 1 mapped, 2 failed.
    read: Option<(wgpu::Buffer, Arc<AtomicU8>)>,
}

/// The counters of one frame graph.
pub(crate) struct Counters {
    path: Option<PathBuf>,
    set: Option<wgpu::QuerySet>,
    resolve: Option<wgpu::Buffer>,
    pending: VecDeque<Pending>,
    done: VecDeque<Frame>,
    ms: BTreeMap<u64, Vec<(&'static str, f64)>>,
    frames: u64,
    adapter: String,
}

impl Counters {
    pub fn new(gpu: &GpuContext, path: Option<PathBuf>) -> Self {
        let have = gpu.features.contains(wgpu::Features::PIPELINE_STATISTICS_QUERY);
        ON.store(true, SeqCst);
        Self {
            path,
            set: have.then(|| {
                gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("stw.counters"),
                    ty: wgpu::QueryType::PipelineStatistics(wgpu::PipelineStatisticsTypes::all()),
                    count: MAX_QUERIES,
                })
            }),
            resolve: have.then(|| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("stw.counters.resolve"),
                    size: MAX_QUERIES as u64 * STATS as u64 * 8,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            }),
            pending: VecDeque::new(),
            done: VecDeque::new(),
            ms: BTreeMap::new(),
            frames: 0,
            adapter: format!("{} ({})", gpu.adapter_info.name, gpu.adapter_info.driver_info),
        }
    }

    pub fn begin_frame(&mut self) {
        self.collect();
        REC.set(Some(Recording { set: self.set.clone(), next: 0, passes: Vec::new() }));
    }

    /// After the last pass, before `encoder.finish()`.
    pub fn end_frame(&mut self, gpu: &GpuContext, encoder: &mut wgpu::CommandEncoder, index: u64) {
        let Some(rec) = REC.take() else { return };
        let read = match (&self.set, &self.resolve) {
            (Some(set), Some(resolve)) if rec.next > 0 => {
                let size = rec.next as u64 * STATS as u64 * 8;
                let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("stw.counters.read"),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                encoder.resolve_query_set(set, 0..rec.next, resolve, 0);
                encoder.copy_buffer_to_buffer(resolve, 0, &read, 0, size);
                Some((read, Arc::new(AtomicU8::new(0))))
            }
            _ => None,
        };
        // Uploads and submits since the last frame's end, this frame's own submit not included.
        let frame = Frame { index, passes: rec.passes, upload: UPLOADED.swap(0, Relaxed), other_submits: SUBMITS.swap(0, Relaxed) };
        self.pending.push_back(Pending { frame, read });
        self.frames += 1;
    }

    pub fn after_submit(&mut self) {
        SUBMITS.fetch_sub(1, Relaxed);
        if let Some((buf, state)) = self.pending.back().and_then(|p| p.read.as_ref()) {
            let state = state.clone();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |r| state.store(if r.is_ok() { 1 } else { 2 }, SeqCst));
        }
    }

    fn collect(&mut self) {
        while self.pending.front().is_some_and(|p| p.read.as_ref().is_none_or(|r| r.1.load(SeqCst) != 0)) {
            let Pending { mut frame, read } = self.pending.pop_front().unwrap();
            let v: Vec<u64> = match &read {
                Some((buf, state)) if state.load(SeqCst) == 1 => {
                    bytemuck::cast_slice(&buf.slice(..).get_mapped_range().expect("mapped range")).to_vec()
                }
                _ => Vec::new(),
            };
            for p in &mut frame.passes {
                for q in p.queries.clone() {
                    match v.get(q as usize * STATS..(q as usize + 1) * STATS) {
                        Some(s) => (0..STATS).for_each(|k| p.v[k] += s[k]),
                        None => p.no_query = true,
                    }
                }
            }
            self.done.push_back(frame);
            if self.done.len() > WINDOW {
                self.done.pop_front();
            }
        }
    }

    pub fn times<'t>(&mut self, timings: impl IntoIterator<Item = &'t FrameTimings>) {
        for t in timings {
            self.ms.insert(t.frame_index, t.passes.clone());
            if self.ms.len() > 2 * WINDOW {
                self.ms.pop_first();
            }
        }
    }

    /// The table of the last frames. A pass is one row; `null` is "not known", never zero.
    pub fn table(&mut self) -> Value {
        self.collect();
        let have = self.set.is_some();
        let mut names: Vec<&'static str> = Vec::new();
        for p in self.done.iter().flat_map(|f| &f.passes) {
            if !names.contains(&p.name) {
                names.push(p.name);
            }
        }
        let rows: Vec<Value> = names
            .iter()
            .map(|&n| {
                let of: Vec<&PassCounts> = self.done.iter().flat_map(|f| f.passes.iter().filter(|p| p.name == n)).collect();
                let unknown = |k: usize| k < STATS && (!have || of.iter().any(|p| p.no_query));
                let mut row = serde_json::Map::new();
                row.insert("pass".into(), json!(n));
                row.insert("frames".into(), json!(of.len()));
                let ms: Vec<f64> = self.done.iter().filter_map(|f| self.ms.get(&f.index)?.iter().find(|m| m.0 == n).map(|m| m.1)).collect();
                row.insert("gpu_ms_p50".into(), if ms.is_empty() { Value::Null } else { json!(p50(ms)) });
                row.insert("raw_encoder".into(), json!(of.iter().any(|p| p.raw_encoder)));
                for (k, f) in FIELDS.iter().enumerate() {
                    row.insert((*f).into(), if unknown(k) { Value::Null } else { spread(of.iter().map(|p| p.v[k]).collect()) });
                }
                Value::Object(row)
            })
            .collect();
        let mut frame = serde_json::Map::new();
        for (k, f) in FIELDS.iter().enumerate().filter(|f| f.0 != PIXELS) {
            let unknown = k < STATS && (!have || self.done.iter().any(|f| f.passes.iter().any(|p| p.no_query)));
            let total = |f: &Frame| if k == UPLOAD { f.upload } else { f.passes.iter().map(|p| p.v[k]).sum() };
            frame.insert((*f).into(), if unknown { Value::Null } else { spread(self.done.iter().map(total).collect()) });
        }
        let outside = |f: &Frame| f.upload.saturating_sub(f.passes.iter().map(|p| p.v[UPLOAD]).sum());
        frame.insert("upload_bytes_outside_passes".into(), spread(self.done.iter().map(outside).collect()));
        frame.insert("other_submits".into(), spread(self.done.iter().map(|f| f.other_submits).collect()));
        json!({
            "gpu": self.adapter,
            "frames": self.done.len(),
            "last_frame": self.done.back().map(|f| f.index),
            "pipeline_statistics": have,
            "not_counted": "texture and buffer reads (no Vulkan counter); work on encoders a layer submits itself (frame.other_submits); passes opened on the raw encoder (raw_encoder: true); buffers filled at creation; attachments are counted at mip 0",
            "frame": frame,
            "passes": rows,
        })
    }

    pub fn write(&mut self) {
        let Some(path) = self.path.clone() else { return };
        if self.frames < WRITTEN.load(SeqCst) {
            return;
        }
        WRITTEN.store(self.frames, SeqCst);
        let t = self.table();
        match std::fs::write(&path, serde_json::to_string_pretty(&t).unwrap()) {
            Ok(()) => eprintln!("stw: counters of {} frames in {}", t["frames"], path.display()),
            Err(e) => eprintln!("stw: counters not written to {}: {e}", path.display()),
        }
    }
}

fn p50(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn spread(mut v: Vec<u64>) -> Value {
    v.sort_unstable();
    if v.is_empty() {
        return Value::Null;
    }
    json!({ "p50": v[v.len() / 2], "mean": v.iter().sum::<u64>() as f64 / v.len() as f64, "max": v[v.len() - 1] })
}
