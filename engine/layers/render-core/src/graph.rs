//! Frame graph v0: layers register passes that declare what they read and write;
//! the graph orders them, gives each its own wgpu pass with GPU timestamps,
//! allocates transient resources (aliasing those whose lifetimes do not overlap),
//! and enforces each pass's declared dispatch budget.
//!
//! # Ordering rule
//! For every resource, the passes that touch it run in three phases:
//! 1. passes that write it without reading it (clears, full overwrites),
//! 2. passes that read and write it (accumulation, atomics),
//! 3. passes that only read it.
//!
//! Passes in the same phase of a resource get no edge between them: they keep
//! registration order unless another resource forces otherwise. All ties are broken
//! by registration order, so the result is stable.
//! Raster targets count as writes; a target that is loaded (no clear) also counts
//! as a read. A cycle is an error.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::time::Instant;

use crate::timer::{FrameTimings, GpuTimer};
use crate::GpuContext;

/// Names a GPU resource in pass declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ResourceId {
    /// Lives across frames, created by its owner and imported into the graph
    /// (the spec's shared frame resources such as `vis.buffer`).
    Shared(&'static str),
    /// Exists only within a frame, allocated by the graph from its pool.
    /// Contents are undefined when the first pass that uses it starts.
    Transient(&'static str),
}

impl ResourceId {
    pub fn name(&self) -> &'static str {
        match self {
            ResourceId::Shared(n) | ResourceId::Transient(n) => n,
        }
    }
}

/// A color attachment of a raster pass.
#[derive(Clone, Copy, Debug)]
pub struct ColorTarget {
    pub id: ResourceId,
    /// `Some` clears at pass start, `None` loads the previous contents.
    pub clear: Option<wgpu::Color>,
}

/// The depth attachment of a raster pass.
#[derive(Clone, Copy, Debug)]
pub struct DepthTarget {
    pub id: ResourceId,
    /// `Some` clears at pass start (reversed Z: 0.0 is infinitely far), `None` loads.
    pub clear: Option<f32>,
}

/// Attachments of a raster pass. At least one is required (wgpu rule).
#[derive(Clone, Copy, Debug)]
pub struct RasterTargets {
    pub color: &'static [ColorTarget],
    pub depth: Option<DepthTarget>,
}

#[derive(Clone, Copy, Debug)]
pub enum PassKind {
    /// A compute pass.
    Compute,
    /// A render pass with the given attachments.
    Raster(RasterTargets),
    /// Encoder-level copies and clears (no wgpu pass is opened).
    Copy,
}

/// What a pass declares about itself. Read once, at registration.
#[derive(Clone, Copy, Debug)]
pub struct PassDesc {
    /// `"<layer>.<pass>"`; equals the pass's key in `bench/budgets.toml`.
    pub name: &'static str,
    pub kind: PassKind,
    pub reads: &'static [ResourceId],
    pub writes: &'static [ResourceId],
    /// Upper bound on dispatches plus draws this pass records per frame (S2: each
    /// costs 0.5 to 2.9 us of CPU, and many on one buffer in one pass cost barriers).
    pub max_dispatches: u32,
}

/// Default for [`PassDesc::max_dispatches`].
pub const DEFAULT_MAX_DISPATCHES: u32 = 8;

/// A unit of GPU work a layer contributes to the frame.
pub trait Pass {
    fn desc(&self) -> PassDesc;
    /// Encode this frame's work into the pass the graph opened.
    fn record(&mut self, ctx: &mut PassContext);
    /// True when `record` would encode nothing this frame. Asked of every pass before the first
    /// `record` of the frame, so what it looks at must be filled before `run_frame`: a list filled
    /// inside a `record` would never be drawn. The graph then leaves the pass out:
    /// no barriers, no attachment load and store, no timestamps. A raster pass that clears a
    /// target is opened all the same, because the clear is work a later pass relies on.
    fn idle(&self) -> bool {
        false
    }
}

/// Registers a pass. Order of registration only breaks ties (see module docs).
pub fn register_pass(graph: &mut FrameGraph, pass: Box<dyn Pass>) {
    graph.add_pass(pass);
}

/// Description of a transient resource.
#[derive(Clone, Debug, PartialEq)]
pub enum TransientDesc {
    Buffer { size: u64, usage: wgpu::BufferUsages },
    Texture { size: wgpu::Extent3d, format: wgpu::TextureFormat, usage: wgpu::TextureUsages },
}

/// How the graph spends timestamps (render-core spec "Timings for the bench").
///
/// Each timestamp costs about 2 us of GPU time on the reference machine
/// (render-core-0002), so normal frames time pass groups and full per-pass timing is a
/// profiling mode (lead decision, 2026-12-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingMode {
    /// Passes assigned to a group with [`FrameGraph::set_timing_group`] that run
    /// back to back share one begin/end pair, reported under the group name. Passes
    /// without a group are timed on their own, as before. The default.
    Groups,
    /// Every pass gets its own pair (profiling).
    PerPass,
}

/// What to do when a pass records more than `max_dispatches`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardMode {
    /// Panic after the pass records (default in debug builds).
    Panic,
    /// Keep going and list the pass in [`FrameReport::guard_violations`] (default in release).
    Report,
}

/// Returned by [`FrameGraph::run_frame`] at once; GPU timings arrive later.
#[derive(Clone, Debug, Default)]
pub struct FrameReport {
    pub frame_index: u64,
    pub cpu_ms_record: f64,
    pub dispatches: u32,
    pub draws: u32,
    /// `(pass, dispatches + draws)` for passes over their `max_dispatches`.
    pub guard_violations: Vec<(&'static str, u32)>,
    /// `(pass, resource)` for resources a pass took from [`Resources`] without declaring them:
    /// nothing orders it against the passes that write them. Passes look resources up when they
    /// build bind groups, so this shows on the first frame after a change of generation.
    pub undeclared: Vec<(&'static str, ResourceId)>,
}

enum Physical {
    Buffer(wgpu::Buffer),
    Texture(wgpu::Texture, wgpu::TextureView),
}

/// Resource storage, readable by passes through [`PassContext`].
#[derive(Default)]
pub struct Resources {
    shared: HashMap<ResourceId, Physical>,
    pool: Vec<Physical>,
    assigned: HashMap<ResourceId, (usize, Option<u64>)>,
    /// Resources looked up since the current pass began recording.
    looked_up: RefCell<Vec<ResourceId>>,
}

impl Resources {
    fn get(&self, id: ResourceId) -> &Physical {
        self.looked_up.borrow_mut().push(id);
        match id {
            ResourceId::Shared(_) => self.shared.get(&id),
            ResourceId::Transient(_) => self.assigned.get(&id).map(|a| &self.pool[a.0]),
        }
        .unwrap_or_else(|| panic!("resource {id:?} is not imported or declared"))
    }
    /// The buffer behind `id`. Transient buffers may be larger than declared (aliasing);
    /// bind them with [`Resources::binding`].
    pub fn buffer(&self, id: ResourceId) -> &wgpu::Buffer {
        match self.get(id) {
            Physical::Buffer(b) => b,
            Physical::Texture(..) => panic!("{id:?} is a texture"),
        }
    }
    /// Binding covering exactly the declared size of `id`.
    pub fn binding(&self, id: ResourceId) -> wgpu::BindingResource<'_> {
        let size = self.assigned.get(&id).and_then(|a| a.1);
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: self.buffer(id),
            offset: 0,
            size: size.and_then(wgpu::BufferSize::new),
        })
    }
    pub fn texture(&self, id: ResourceId) -> &wgpu::Texture {
        match self.get(id) {
            Physical::Texture(t, _) => t,
            Physical::Buffer(_) => panic!("{id:?} is a buffer"),
        }
    }
    /// Default view of the texture behind `id`.
    pub fn view(&self, id: ResourceId) -> &wgpu::TextureView {
        match self.get(id) {
            Physical::Texture(_, v) => v,
            Physical::Buffer(_) => panic!("{id:?} is a buffer"),
        }
    }
    /// Index of the pooled allocation backing a transient (equal indices share memory).
    pub fn pool_slot(&self, id: ResourceId) -> Option<usize> {
        self.assigned.get(&id).map(|a| a.0)
    }
}

enum Enc<'a, 'e> {
    Compute(&'a mut wgpu::ComputePass<'e>),
    Raster(&'a mut wgpu::RenderPass<'e>),
    Copy(&'a mut wgpu::CommandEncoder),
}

/// Handed to [`Pass::record`]: resources plus the open pass.
pub struct PassContext<'a, 'e> {
    pub gpu: &'a GpuContext,
    pub frame_index: u64,
    /// Changes whenever a resource is imported or transients are reallocated; rebuild
    /// cached bind groups when it differs from the value they were built with.
    pub generation: u64,
    pub resources: &'a Resources,
    enc: Enc<'a, 'e>,
    dispatches: u32,
    draws: u32,
}

impl<'a, 'e> PassContext<'a, 'e> {
    /// The open compute pass. Panics if this is not a compute pass.
    pub fn compute(&mut self) -> ComputeEncoder<'_, 'e> {
        match &mut self.enc {
            Enc::Compute(p) => ComputeEncoder { pass: p, count: &mut self.dispatches },
            _ => panic!("compute() called in a non-compute pass"),
        }
    }
    /// The open render pass. Panics if this is not a raster pass.
    pub fn raster(&mut self) -> RasterEncoder<'_, 'e> {
        match &mut self.enc {
            Enc::Raster(p) => RasterEncoder { pass: p, count: &mut self.draws },
            _ => panic!("raster() called in a non-raster pass"),
        }
    }
    /// The command encoder, for copies and clears. Panics if this is not a copy pass.
    pub fn encoder(&mut self) -> &mut wgpu::CommandEncoder {
        match &mut self.enc {
            Enc::Copy(e) => e,
            _ => panic!("encoder() called in a non-copy pass"),
        }
    }
}

/// Compute pass wrapper that counts dispatches for the `max_dispatches` guard.
pub struct ComputeEncoder<'p, 'e> {
    pass: &'p mut wgpu::ComputePass<'e>,
    count: &'p mut u32,
}

impl ComputeEncoder<'_, '_> {
    pub fn set_pipeline(&mut self, p: &wgpu::ComputePipeline) {
        self.pass.set_pipeline(p);
    }
    pub fn set_bind_group(&mut self, index: u32, bg: &wgpu::BindGroup, offsets: &[u32]) {
        self.pass.set_bind_group(index, bg, offsets);
    }
    pub fn set_immediates(&mut self, offset: u32, data: &[u8]) {
        self.pass.set_immediates(offset, data);
    }
    pub fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
        *self.count += 1;
        self.pass.dispatch_workgroups(x, y, z);
    }
    pub fn dispatch_workgroups_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        *self.count += 1;
        self.pass.dispatch_workgroups_indirect(buf, offset);
    }
}

/// Render pass wrapper that counts draws for the `max_dispatches` guard.
pub struct RasterEncoder<'p, 'e> {
    pass: &'p mut wgpu::RenderPass<'e>,
    count: &'p mut u32,
}

impl RasterEncoder<'_, '_> {
    pub fn set_pipeline(&mut self, p: &wgpu::RenderPipeline) {
        self.pass.set_pipeline(p);
    }
    pub fn set_bind_group(&mut self, index: u32, bg: &wgpu::BindGroup, offsets: &[u32]) {
        self.pass.set_bind_group(index, bg, offsets);
    }
    pub fn set_immediates(&mut self, offset: u32, data: &[u8]) {
        self.pass.set_immediates(offset, data);
    }
    pub fn set_vertex_buffer(&mut self, slot: u32, buf: wgpu::BufferSlice<'_>) {
        self.pass.set_vertex_buffer(slot, buf);
    }
    pub fn set_index_buffer(&mut self, buf: wgpu::BufferSlice<'_>, format: wgpu::IndexFormat) {
        self.pass.set_index_buffer(buf, format);
    }
    pub fn draw(&mut self, vertices: std::ops::Range<u32>, instances: std::ops::Range<u32>) {
        *self.count += 1;
        self.pass.draw(vertices, instances);
    }
    pub fn draw_indexed(&mut self, indices: std::ops::Range<u32>, base_vertex: i32, instances: std::ops::Range<u32>) {
        *self.count += 1;
        self.pass.draw_indexed(indices, base_vertex, instances);
    }
    pub fn draw_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        *self.count += 1;
        self.pass.draw_indirect(buf, offset);
    }
    pub fn draw_indexed_indirect(&mut self, buf: &wgpu::Buffer, offset: u64) {
        *self.count += 1;
        self.pass.draw_indexed_indirect(buf, offset);
    }
    pub fn multi_draw_indexed_indirect_count(
        &mut self,
        buf: &wgpu::Buffer,
        offset: u64,
        count_buf: &wgpu::Buffer,
        count_offset: u64,
        max_count: u32,
    ) {
        *self.count += 1;
        self.pass.multi_draw_indexed_indirect_count(buf, offset, count_buf, count_offset, max_count);
    }
}

struct Entry {
    pass: Box<dyn Pass>,
    desc: PassDesc,
}

/// The per-frame pass scheduler. One per renderer.
pub struct FrameGraph {
    entries: Vec<Entry>,
    order: Vec<usize>,
    dirty: bool,
    transients: Vec<(ResourceId, TransientDesc)>,
    res: Resources,
    generation: u64,
    timer: GpuTimer,
    in_flight: VecDeque<wgpu::SubmissionIndex>,
    frame_index: u64,
    last_start: Option<Instant>,
    /// Behaviour of the dispatch guard; defaults to `Panic` in debug, `Report` in release.
    pub guard: GuardMode,
    /// Per-pass timestamps (the frame bracket is always timed). Off only to measure overhead.
    pub pass_timestamps: bool,
    /// Groups (default) or every pass; see [`TimingMode`].
    pub timing: TimingMode,
    groups: HashMap<&'static str, &'static str>,
    /// Leave out passes that are [`Pass::idle`] (`STW_SKIP_IDLE=0` opens them all).
    pub skip_idle: bool,
    /// Frame pacing: before recording frame N, wait until frame N - this has finished on
    /// the GPU (what a swapchain does). Never waits on the previous frame unless set to 1.
    /// Default 3; at most `TIMER_SLOTS - 1` keeps every frame timed.
    pub max_frames_in_flight: usize,
}

/// Timestamp query slots in the timer ring.
pub const TIMER_SLOTS: usize = 8;

impl FrameGraph {
    /// Up to `max_passes` timed passes per frame.
    pub fn new(gpu: &GpuContext, max_passes: u32) -> Self {
        let max_frames_in_flight = 3;
        Self {
            entries: Vec::new(),
            order: Vec::new(),
            dirty: true,
            transients: Vec::new(),
            res: Resources::default(),
            generation: 0,
            timer: GpuTimer::new(gpu, TIMER_SLOTS, max_passes),
            in_flight: VecDeque::new(),
            frame_index: 0,
            last_start: None,
            guard: if cfg!(debug_assertions) { GuardMode::Panic } else { GuardMode::Report },
            pass_timestamps: true,
            timing: TimingMode::Groups,
            groups: HashMap::new(),
            skip_idle: std::env::var("STW_SKIP_IDLE").as_deref() != Ok("0"),
            max_frames_in_flight,
        }
    }

    pub fn add_pass(&mut self, pass: Box<dyn Pass>) {
        let desc = pass.desc();
        self.entries.push(Entry { pass, desc });
        self.dirty = true;
    }

    /// Times `pass` as part of `group` in [`TimingMode::Groups`]. A run of passes with the
    /// same group that are adjacent in execution order is one timed span named `group`
    /// (if the group is split by other passes, its spans are summed). Name groups like
    /// budget lines, e.g. `render.cull_visbuffer`.
    pub fn set_timing_group(&mut self, pass: &'static str, group: &'static str) {
        self.groups.insert(pass, group);
    }

    /// Makes a long-lived buffer visible to passes under `id` (a `ResourceId::Shared`).
    pub fn import_buffer(&mut self, id: ResourceId, buffer: wgpu::Buffer) {
        assert!(matches!(id, ResourceId::Shared(_)), "import {id:?}: only Shared resources are imported");
        self.res.shared.insert(id, Physical::Buffer(buffer));
        self.generation += 1;
    }

    /// Makes a long-lived texture visible to passes under `id` (a `ResourceId::Shared`).
    pub fn import_texture(&mut self, id: ResourceId, texture: wgpu::Texture) {
        assert!(matches!(id, ResourceId::Shared(_)), "import {id:?}: only Shared resources are imported");
        let view = texture.create_view(&Default::default());
        self.res.shared.insert(id, Physical::Texture(texture, view));
        self.generation += 1;
    }

    /// Declares a per-frame resource the graph allocates (and may alias).
    pub fn declare_transient(&mut self, id: ResourceId, desc: TransientDesc) {
        assert!(matches!(id, ResourceId::Transient(_)), "declare {id:?}: must be ResourceId::Transient");
        self.transients.retain(|t| t.0 != id);
        self.transients.push((id, desc));
        self.dirty = true;
    }

    pub fn resources(&self) -> &Resources {
        &self.res
    }

    /// Pass names in execution order (compiles if needed).
    pub fn execution_order(&mut self, gpu: &GpuContext) -> Result<Vec<&'static str>, String> {
        self.compile(gpu)?;
        Ok(self.order.iter().map(|&i| self.entries[i].desc.name).collect())
    }

    /// The compiled frame as text, one line per pass in execution order: kind, name, reads,
    /// writes, then the attachments with format, load operation and size. Transients show the
    /// pool entry they live in (equal numbers share memory). For `STW_GRAPH_DUMP`.
    pub fn describe(&mut self, gpu: &GpuContext) -> Result<String, String> {
        use std::fmt::Write;
        self.compile(gpu)?;
        let name = |id: &ResourceId| match self.res.pool_slot(*id) {
            Some(k) => format!("{}@{k}", id.name()),
            None => id.name().to_string(),
        };
        let list = |ids: &[ResourceId]| ids.iter().map(name).collect::<Vec<_>>().join(" ");
        let target = |id: &ResourceId, clear: bool| {
            let t = self.res.texture(*id);
            format!("{}[{:?} {}x{} {}]", name(id), t.format(), t.width(), t.height(), if clear { "clear" } else { "load" })
        };
        let mut out = String::new();
        for (k, &i) in self.order.iter().enumerate() {
            let d = &self.entries[i].desc;
            let (kind, targets) = match d.kind {
                PassKind::Compute => ("compute", String::new()),
                PassKind::Copy => ("encoder", String::new()),
                PassKind::Raster(t) => {
                    let mut v: Vec<String> = t.color.iter().map(|c| target(&c.id, c.clear.is_some())).collect();
                    v.extend(t.depth.map(|z| target(&z.id, z.clear.is_some())));
                    ("raster", v.join(" "))
                }
            };
            let _ = writeln!(out, "{:2} {kind:7} {}\n     reads  {}\n     writes {}\n     targets {targets}", k + 1, d.name, list(d.reads), list(d.writes));
        }
        Ok(out)
    }

    /// Timings delivered since the last call, oldest first.
    pub fn drain_timings(&mut self) -> Vec<FrameTimings> {
        self.timer.collect();
        self.timer.drain().collect()
    }

    /// Frames whose GPU timings were dropped (all timer slots in flight).
    pub fn dropped_timings(&self) -> u64 {
        self.timer.dropped_frames
    }

    /// Sorts passes and (re)allocates transients. Called by `run_frame` when needed.
    pub fn compile(&mut self, gpu: &GpuContext) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        self.order = sort_passes(&self.entries.iter().map(|e| e.desc).collect::<Vec<_>>())?;
        self.allocate_transients(gpu);
        self.generation += 1;
        self.dirty = false;
        Ok(())
    }

    fn allocate_transients(&mut self, gpu: &GpuContext) {
        // Lifetime of each transient: first and last position in execution order.
        let mut life: HashMap<ResourceId, (usize, usize)> = HashMap::new();
        for (pos, &i) in self.order.iter().enumerate() {
            for id in touched(&self.entries[i].desc) {
                if matches!(id, ResourceId::Transient(_)) {
                    let e = life.entry(id).or_insert((pos, pos));
                    e.1 = pos;
                }
            }
        }
        let mut items: Vec<(ResourceId, TransientDesc, (usize, usize))> = self
            .transients
            .iter()
            .filter_map(|(id, d)| life.get(id).map(|l| (*id, d.clone(), *l)))
            .collect();
        items.sort_by_key(|t| t.2.0);
        // Greedy interval assignment: reuse a pool entry whose last user ended earlier.
        struct Group {
            desc: TransientDesc,
            busy_until: usize,
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut assigned = HashMap::new();
        for (id, desc, (first, last)) in items {
            let slot = groups.iter().position(|g| g.busy_until < first && compatible(&g.desc, &desc));
            let slot = match slot {
                Some(s) => {
                    groups[s].desc = merge(&groups[s].desc, &desc);
                    groups[s].busy_until = last;
                    s
                }
                None => {
                    groups.push(Group { desc: desc.clone(), busy_until: last });
                    groups.len() - 1
                }
            };
            let size = match desc {
                TransientDesc::Buffer { size, .. } => Some(size),
                TransientDesc::Texture { .. } => None,
            };
            assigned.insert(id, (slot, size));
        }
        self.res.pool = groups
            .iter()
            .enumerate()
            .map(|(k, g)| match &g.desc {
                TransientDesc::Buffer { size, usage } => Physical::Buffer(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("stw.transient.buffer{k}")),
                    size: *size,
                    usage: *usage,
                    mapped_at_creation: false,
                })),
                TransientDesc::Texture { size, format, usage } => {
                    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(&format!("stw.transient.texture{k}")),
                        size: *size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: *format,
                        usage: *usage,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let v = t.create_view(&Default::default());
                    Physical::Texture(t, v)
                }
            })
            .collect();
        self.res.assigned = assigned;
    }

    /// Records every pass into one command buffer and submits it. Never waits for this
    /// or the previous frame; see `max_frames_in_flight` for pacing.
    pub fn run_frame(&mut self, gpu: &GpuContext) -> Result<FrameReport, String> {
        let start = Instant::now();
        let cpu_ms_frame = self.last_start.map_or(0.0, |t| (start - t).as_secs_f64() * 1e3);
        self.last_start = Some(start);
        self.compile(gpu)?;

        let _ = gpu.device.poll(wgpu::PollType::Poll);
        while self.in_flight.len() >= self.max_frames_in_flight.max(1) {
            let idx = self.in_flight.pop_front().unwrap();
            let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(idx), timeout: None });
        }
        self.timer.collect();

        let rec = Instant::now();
        let mut report = FrameReport { frame_index: self.frame_index, ..Default::default() };
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("stw.frame") });
        self.timer.begin_frame(&mut encoder);
        let Self { entries, order, res, timer, generation, pass_timestamps, guard, timing, groups, skip_idle, .. } = self;
        // Timed spans: label of each pass's span, and whether it opens or closes one.
        let label = |i: usize| match timing {
            TimingMode::PerPass => entries[i].desc.name,
            TimingMode::Groups => groups.get(entries[i].desc.name).copied().unwrap_or(entries[i].desc.name),
        };
        let order: Vec<usize> = order.iter().copied().filter(|&i| !(*skip_idle && entries[i].pass.idle() && !clears(&entries[i].desc))).collect();
        let labels: Vec<&'static str> = order.iter().map(|&i| label(i)).collect();
        let mut span: Option<(u32, u32)> = None;
        for (pos, &i) in order.iter().enumerate() {
            let entry = &mut entries[i];
            let desc = entry.desc;
            let opens = pos == 0 || labels[pos - 1] != labels[pos];
            let closes = pos + 1 == labels.len() || labels[pos + 1] != labels[pos];
            if opens {
                span = if *pass_timestamps { timer.reserve(labels[pos]) } else { None };
            }
            let q = span.and_then(|(b, e)| {
                timer.query_set().map(|set| crate::timer::PassQueries {
                    set,
                    begin: if opens { b } else { u32::MAX },
                    end: if closes { e } else { u32::MAX },
                })
            });
            let w = |k: u32| (k != u32::MAX).then_some(k);
            let (dispatches, draws) = match desc.kind {
                PassKind::Compute => {
                    let tw = q.filter(|_| opens || closes).map(|q| wgpu::ComputePassTimestampWrites {
                        query_set: q.set,
                        beginning_of_pass_write_index: w(q.begin),
                        end_of_pass_write_index: w(q.end),
                    });
                    let mut pass = encoder
                        .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(desc.name), timestamp_writes: tw });
                    let mut ctx = PassContext {
                        gpu,
                        frame_index: report.frame_index,
                        generation: *generation,
                        resources: res,
                        enc: Enc::Compute(&mut pass),
                        dispatches: 0,
                        draws: 0,
                    };
                    res.looked_up.borrow_mut().clear();
                    entry.pass.record(&mut ctx);
                    (ctx.dispatches, ctx.draws)
                }
                PassKind::Raster(targets) => {
                    let colors: Vec<Option<wgpu::RenderPassColorAttachment>> = targets
                        .color
                        .iter()
                        .map(|c| {
                            Some(wgpu::RenderPassColorAttachment {
                                view: res.view(c.id),
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: c.clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                                    store: wgpu::StoreOp::Store,
                                },
                            })
                        })
                        .collect();
                    let depth = targets.depth.map(|d| wgpu::RenderPassDepthStencilAttachment {
                        view: res.view(d.id),
                        depth_ops: Some(wgpu::Operations {
                            load: d.clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    });
                    let tw = q.filter(|_| opens || closes).map(|q| wgpu::RenderPassTimestampWrites {
                        query_set: q.set,
                        beginning_of_pass_write_index: w(q.begin),
                        end_of_pass_write_index: w(q.end),
                    });
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some(desc.name),
                        color_attachments: &colors,
                        depth_stencil_attachment: depth,
                        timestamp_writes: tw,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    let mut ctx = PassContext {
                        gpu,
                        frame_index: report.frame_index,
                        generation: *generation,
                        resources: res,
                        enc: Enc::Raster(&mut pass),
                        dispatches: 0,
                        draws: 0,
                    };
                    res.looked_up.borrow_mut().clear();
                    entry.pass.record(&mut ctx);
                    (ctx.dispatches, ctx.draws)
                }
                PassKind::Copy => {
                    if let Some(k) = q.and_then(|q| w(q.begin)) {
                        encoder.write_timestamp(timer.query_set().unwrap(), k);
                    }
                    let mut ctx = PassContext {
                        gpu,
                        frame_index: report.frame_index,
                        generation: *generation,
                        resources: res,
                        enc: Enc::Copy(&mut encoder),
                        dispatches: 0,
                        draws: 0,
                    };
                    res.looked_up.borrow_mut().clear();
                    entry.pass.record(&mut ctx);
                    let counts = (ctx.dispatches, ctx.draws);
                    if let Some(k) = q.and_then(|q| w(q.end)) {
                        encoder.write_timestamp(timer.query_set().unwrap(), k);
                    }
                    counts
                }
            };
            for id in res.looked_up.borrow_mut().drain(..) {
                if !declares(&desc, id) && !report.undeclared.contains(&(desc.name, id)) {
                    report.undeclared.push((desc.name, id));
                }
            }
            report.dispatches += dispatches;
            report.draws += draws;
            let n = dispatches + draws;
            if n > desc.max_dispatches {
                match *guard {
                    GuardMode::Panic => panic!(
                        "pass {} recorded {n} dispatches/draws, over its max_dispatches = {} (S2: split into passes or use indirect dispatch)",
                        desc.name, desc.max_dispatches
                    ),
                    GuardMode::Report => report.guard_violations.push((desc.name, n)),
                }
            }
        }
        self.timer.end_frame(&mut encoder);
        let idx = gpu.queue.submit([encoder.finish()]);
        report.cpu_ms_record = rec.elapsed().as_secs_f64() * 1e3;
        self.timer.after_submit(FrameTimings {
            frame_index: report.frame_index,
            cpu_ms_frame,
            cpu_ms_record: report.cpu_ms_record,
            dispatches: report.dispatches,
            draws: report.draws,
            ..Default::default()
        });
        if let Some(idx) = idx {
            self.in_flight.push_back(idx);
        }
        self.frame_index += 1;
        Ok(report)
    }

    /// Blocks until all submitted frames are done and their timings collected.
    /// For tests and shutdown, never inside a frame loop.
    pub fn finish(&mut self, gpu: &GpuContext) {
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        self.in_flight.clear();
        self.timer.collect();
    }
}

fn touched(d: &PassDesc) -> Vec<ResourceId> {
    let mut v: Vec<ResourceId> = d.reads.iter().chain(d.writes.iter()).copied().collect();
    if let PassKind::Raster(t) = d.kind {
        v.extend(t.color.iter().map(|c| c.id));
        v.extend(t.depth.map(|d| d.id));
    }
    v
}

fn declares(d: &PassDesc, id: ResourceId) -> bool {
    d.reads.contains(&id)
        || d.writes.contains(&id)
        || matches!(d.kind, PassKind::Raster(t) if t.color.iter().any(|c| c.id == id) || t.depth.is_some_and(|d| d.id == id))
}

/// True if the pass clears one of its attachments.
fn clears(d: &PassDesc) -> bool {
    matches!(d.kind, PassKind::Raster(t) if t.color.iter().any(|c| c.clear.is_some()) || t.depth.is_some_and(|z| z.clear.is_some()))
}

/// (reads, writes) of a pass including raster attachments.
fn access(d: &PassDesc) -> (Vec<ResourceId>, Vec<ResourceId>) {
    let mut r = d.reads.to_vec();
    let mut w = d.writes.to_vec();
    if let PassKind::Raster(t) = d.kind {
        for c in t.color {
            w.push(c.id);
            if c.clear.is_none() {
                r.push(c.id);
            }
        }
        if let Some(dt) = t.depth {
            w.push(dt.id);
            if dt.clear.is_none() {
                r.push(dt.id);
            }
        }
    }
    (r, w)
}

/// Stable topological order by the three-phase rule in the module docs.
pub(crate) fn sort_passes(descs: &[PassDesc]) -> Result<Vec<usize>, String> {
    let n = descs.len();
    // phase per (resource, pass): 0 pure write, 1 read-write, 2 pure read
    let mut users: HashMap<ResourceId, Vec<(usize, u8)>> = HashMap::new();
    for (i, d) in descs.iter().enumerate() {
        let (r, w) = access(d);
        let mut ids: Vec<ResourceId> = r.iter().chain(w.iter()).copied().collect();
        ids.sort();
        ids.dedup();
        for id in ids {
            let phase = match (r.contains(&id), w.contains(&id)) {
                (false, true) => 0,
                (true, true) => 1,
                _ => 2,
            };
            users.entry(id).or_default().push((i, phase));
        }
    }
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    let mut edge = |a: usize, b: usize, succ: &mut Vec<Vec<usize>>| {
        if a != b && !succ[a].contains(&b) {
            succ[a].push(b);
            indeg[b] += 1;
        }
    };
    for list in users.values() {
        for &(a, pa) in list {
            for &(b, pb) in list {
                // Lower phase first. Same phase: no edge; the heap keeps registration order
                // unless another resource's dependency says otherwise.
                if pa < pb {
                    edge(a, b, &mut succ);
                }
            }
        }
    }
    let mut heap: BinaryHeap<Reverse<usize>> = (0..n).filter(|&i| indeg[i] == 0).map(Reverse).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(Reverse(i)) = heap.pop() {
        order.push(i);
        for &j in &succ[i] {
            indeg[j] -= 1;
            if indeg[j] == 0 {
                heap.push(Reverse(j));
            }
        }
    }
    if order.len() != n {
        let stuck: Vec<&str> = (0..n).filter(|i| !order.contains(i)).map(|i| descs[i].name).collect();
        return Err(format!("frame graph has a dependency cycle among passes {stuck:?}"));
    }
    Ok(order)
}

fn compatible(a: &TransientDesc, b: &TransientDesc) -> bool {
    match (a, b) {
        (TransientDesc::Buffer { .. }, TransientDesc::Buffer { .. }) => true,
        // Different textures cannot share memory without wgpu-hal; same shape can share the texture.
        (TransientDesc::Texture { size: s1, format: f1, .. }, TransientDesc::Texture { size: s2, format: f2, .. }) => {
            s1 == s2 && f1 == f2
        }
        _ => false,
    }
}

fn merge(a: &TransientDesc, b: &TransientDesc) -> TransientDesc {
    match (a, b) {
        (TransientDesc::Buffer { size: s1, usage: u1 }, TransientDesc::Buffer { size: s2, usage: u2 }) => {
            TransientDesc::Buffer { size: (*s1).max(*s2), usage: *u1 | *u2 }
        }
        (TransientDesc::Texture { size, format, usage: u1 }, TransientDesc::Texture { usage: u2, .. }) => {
            TransientDesc::Texture { size: *size, format: *format, usage: *u1 | *u2 }
        }
        _ => unreachable!("merge of incompatible transients"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: ResourceId = ResourceId::Shared("x");
    const Y: ResourceId = ResourceId::Transient("y");

    fn p(name: &'static str, reads: &'static [ResourceId], writes: &'static [ResourceId]) -> PassDesc {
        PassDesc { name, kind: PassKind::Compute, reads, writes, max_dispatches: DEFAULT_MAX_DISPATCHES }
    }

    fn names(d: &[PassDesc]) -> Vec<&'static str> {
        sort_passes(d).unwrap().into_iter().map(|i| d[i].name).collect()
    }

    #[test]
    fn three_phases_regardless_of_registration() {
        // Registered in the worst order: reader, accumulator, clear.
        let d = [p("read", &[X], &[]), p("accumulate", &[X], &[X]), p("clear", &[], &[X])];
        assert_eq!(names(&d), ["clear", "accumulate", "read"]);
    }

    #[test]
    fn chain_through_two_resources() {
        let d = [p("c", &[Y], &[]), p("b", &[X], &[Y]), p("a", &[], &[X])];
        assert_eq!(names(&d), ["a", "b", "c"]);
    }

    #[test]
    fn independent_passes_keep_registration_order() {
        let d = [p("one", &[], &[X]), p("two", &[], &[Y]), p("three", &[], &[])];
        assert_eq!(names(&d), ["one", "two", "three"]);
    }

    #[test]
    fn raster_targets_count_as_writes() {
        static T: [ColorTarget; 1] = [ColorTarget { id: X, clear: None }];
        let raster = PassDesc {
            name: "draw",
            kind: PassKind::Raster(RasterTargets { color: &T, depth: None }),
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        };
        // Loading the target makes the raster pass read-write: after the clear, before the read.
        let d = [p("post", &[X], &[]), raster, p("clear", &[], &[X])];
        assert_eq!(names(&d), ["clear", "draw", "post"]);
    }

    #[test]
    fn only_a_clear_keeps_an_idle_pass() {
        static LOAD: [ColorTarget; 1] = [ColorTarget { id: X, clear: None }];
        static CLEAR: [ColorTarget; 1] = [ColorTarget { id: X, clear: Some(wgpu::Color::BLACK) }];
        let raster = |color, depth| PassDesc { kind: PassKind::Raster(RasterTargets { color, depth }), ..p("draw", &[], &[]) };
        assert!(!clears(&raster(&LOAD, Some(DepthTarget { id: Y, clear: None }))));
        assert!(clears(&raster(&LOAD, Some(DepthTarget { id: Y, clear: Some(0.0) }))));
        assert!(clears(&raster(&CLEAR, None)));
        assert!(!clears(&p("compute", &[], &[X])));
    }

    #[test]
    fn cycle_is_an_error() {
        // a writes Y and reads X; b writes X and reads Y. Each must run before the other.
        let d = [p("a", &[X], &[Y]), p("b", &[Y], &[X])];
        assert!(sort_passes(&d).unwrap_err().contains("cycle"));
    }
}
