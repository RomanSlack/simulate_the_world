//! GPU generator of horizon pages (`cs_horizon` in `shaders/horizon.slang`; algorithm and
//! f64 twin in [`crate::horizon`]).
//!
//! **Stand-in inputs.** `terrain.height_pages` is not a shared frame resource yet (request
//! in the spec's Inputs), so this module keeps its own page pool and hash table, filled
//! from any [`HeightPages`] source. When terrain publishes its pool and page table, the
//! kernel's `find_slot` / `page_q` read those instead and the upload path disappears.
//!
//! **Residency need.** A horizon page of level L reads level L - n within K cells of
//! level L - n around the page for every n down to the level where K/2 cells exceed
//! `MAX_DIST_M` ([`needed_pages`]); missing pages fall back to coarser ones (lower
//! accuracy, never a hole). Which page lies where is kept by [`crate::horizon_pool`].

use bytemuck::{Pod, Zeroable};
use stw_planet_shape::WGS84;
use stw_planet_shape::offset::AnchorGpu;
use stw_render_core::GpuContext;

use crate::horizon::*;
use crate::horizon_pool::{Pool, runs};

/// u32 words of one data page in the pool (68 x 68 u16).
pub const PAGE_WORDS: usize = (PAGE_SIDE * PAGE_SIDE / 2) as usize;
/// Output words per horizon texel (16 sectors x u16).
pub const TEXEL_WORDS: usize = SECTORS / 2;
/// Bytes one data page sends: its words and its record in `dir`.
pub const PAGE_BYTES: usize = PAGE_WORDS * 4 + 16;
/// Data pages staged per frame at most (96 cost 2.0 to 2.4 ms of CPU at startup on the L40S and
/// 59 about 1.6 ms, lighting-gi-0011): 0.45 MB. What does not fit waits, nearest first.
pub const UPLOADS_PER_FRAME: usize = 48;

/// `HzJob` in the shader. 416 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct HzJob {
    pub anchor: AnchorGpu,
    pub page: [u32; 4],
    pub geo: [f32; 4],
    /// (output page slot, first sector pair, sector pairs, 0): a job computes sectors
    /// `2 out[1] .. 2 (out[1] + out[2])` of its page (see [`HzJob::slice`]).
    pub out: [u32; 4],
    /// Sweep geometry per sector ([`sector_geo`]): lattice direction, metres per cell
    /// along it, inverse Euler radius.
    pub sectors: [[f32; 4]; SECTORS],
}

impl HzJob {
    /// The same job restricted to sector pairs `first .. first + pairs` (of 8).
    pub fn slice(mut self, first: u32, pairs: u32) -> Self {
        assert!(first + pairs <= TEXEL_WORDS as u32 && pairs > 0);
        self.out[1] = first;
        self.out[2] = pairs;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct HzParams {
    counts: [u32; 4],
    kp: [f32; 4],
    kp2: [f32; 4],
    slice: [u32; 4],
    kp3: [f32; 4],
    misc: [u32; 4],
}

/// The job record of page frame `f`, writing output page slot `out_slot` (all sectors).
pub fn job(f: &PageFrame, out_slot: u32) -> HzJob {
    let n = f.anchor.normal();
    let lat = n.z.atan2(n.x.hypot(n.y));
    let w = 1.0 - WGS84.e2 * lat.sin().powi(2);
    let m = WGS84.a * (1.0 - WGS84.e2) / w.powf(1.5);
    let nn = WGS84.a / w.sqrt();
    HzJob {
        anchor: f.anchor.gpu(),
        page: [f.id.level as u32, f.id.face as u32, f.id.pi, f.id.pj],
        geo: [f.cell_m as f32, (1.0 / m) as f32, (1.0 / nn) as f32, 0.0],
        out: [out_slot, 0, TEXEL_WORDS as u32, 0],
        sectors: std::array::from_fn(|k| {
            let g = sector_geo(f, k);
            [g.delta.x as f32, g.delta.y as f32, g.m_c as f32, g.inv_r as f32]
        }),
    }
}

/// Sweep workgroups per sector (strip groups, 2 cells across) and the group index offset
/// (workgroup x covers group x - offset; |c| <= 31.5 sqrt(2) cells in a page).
pub fn strip_groups() -> (u32, u32) {
    let off = (44.55f64 / 2.0).ceil() as u32 + 1;
    (2 * off, off)
}

/// Pages a horizon page of `id` reads (see the module docs), each replaced by its deepest
/// existing ancestor when absent. `exists` answers whether the pyramid has a page.
pub fn needed_pages(id: PageId, cell_m: f64, kp: &KernelParams, exists: &dyn Fn(PageId) -> bool) -> Vec<PageId> {
    let mut out = Vec::new();
    let k = kp.band as i64;
    let mut n = 0u32;
    while id.level as i64 - n as i64 >= MIN_PAGE_LEVEL as i64 {
        if n > 0 && (k / 2) as f64 * cell_m * (1u64 << n) as f64 > MAX_DIST_M {
            break;
        }
        let l = id.level - n as u8;
        let lo = |p: u32| ((p as i64 * PAGE_CELLS as i64) >> n) - k - 8;
        let hi = |p: u32| (((p as i64 + 1) * PAGE_CELLS as i64) >> n) + k + 8;
        let m = (1i64 << (l - 6)) - 1;
        let (pi0, pi1) = ((lo(id.pi) >> 6).max(0), (hi(id.pi) >> 6).min(m));
        let (pj0, pj1) = ((lo(id.pj) >> 6).max(0), (hi(id.pj) >> 6).min(m));
        for pj in pj0..=pj1 {
            for pi in pi0..=pi1 {
                let mut p = PageId { level: l, face: id.face, pi: pi as u32, pj: pj as u32 };
                while !exists(p) && p.level > MIN_PAGE_LEVEL {
                    p = PageId { level: p.level - 1, face: p.face, pi: p.pi / 2, pj: p.pj / 2 };
                }
                out.push(p);
            }
        }
        n += 1;
    }
    out.sort();
    out.dedup();
    out
}

/// Pool, hash table, jobs and output of the horizon generator.
pub struct HorizonGpu {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    sweep_pipeline: wgpu::ComputePipeline,
    sweep_layout: wgpu::BindGroupLayout,
    /// Far horizons from `cs_sweep`, f32 per (job, texel, sector).
    far: wgpu::Buffer,
    pages: wgpu::Buffer,
    dir: wgpu::Buffer,
    table: wgpu::Buffer,
    jobs: wgpu::Buffer,
    items: wgpu::Buffer,
    pub out: wgpu::Buffer,
    params: wgpu::Buffer,
    pool: Pool,
    /// Pages staged for the next `flush`: slot, words, record.
    staged: Vec<(u32, Vec<u32>, [f32; 4])>,
    /// What `flush` writes once and copies from.
    arriving: wgpu::Buffer,
    pub page_slots: u32,
    table_len: u32,
    pub max_jobs: u32,
    pub max_items: u32,
    pub out_words: u64,
}

fn storage(gpu: &GpuContext, label: &str, size: u64, extra: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
        mapped_at_creation: false,
    })
}

fn arriving(gpu: &GpuContext, size: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lighting.horizon.arriving"),
        size: size as u64,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl HorizonGpu {
    /// `page_slots` data pages, up to `max_jobs` page jobs per dispatch, `max_items`
    /// (job, texel) items in item mode, `out_pages` horizon pages of output (page mode).
    pub fn new(gpu: &GpuContext, page_slots: u32, max_jobs: u32, max_items: u32, out_pages: u32) -> Self {
        let module = gpu.shader_module("lighting.horizon", crate::spirv::HORIZON);
        let buf = |b: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 6,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        // cs_horizon: inputs, items, output, params, far horizons (read).
        let mut entries: Vec<_> = (0..5).map(|b| buf(b, true)).collect();
        entries.extend([buf(5, false), uniform, buf(7, true)]);
        // cs_sweep: inputs, params, far horizons (written).
        let sweep_entries: Vec<_> = (0..4).map(|b| buf(b, true)).chain([uniform, buf(8, false)]).collect();
        let pipe = |label: &str, entries: &[wgpu::BindGroupLayoutEntry], entry: &str| {
            let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries });
            let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            });
            (pipeline, layout)
        };
        let (pipeline, layout) = pipe("lighting.horizon", &entries, "cs_horizon");
        let (sweep_pipeline, sweep_layout) = pipe("lighting.horizon.sweep", &sweep_entries, "cs_sweep");
        let table_len = (2 * page_slots).next_power_of_two();
        let out_words = (out_pages as u64 * 4096).max(max_items as u64) * TEXEL_WORDS as u64;
        HorizonGpu {
            pipeline,
            layout,
            sweep_pipeline,
            sweep_layout,
            far: storage(gpu, "lighting.horizon.far", max_jobs as u64 * 4096 * SECTORS as u64 * 4, wgpu::BufferUsages::COPY_SRC),
            pages: storage(gpu, "lighting.horizon.pages", page_slots as u64 * PAGE_WORDS as u64 * 4, wgpu::BufferUsages::empty()),
            dir: storage(gpu, "lighting.horizon.dir", page_slots as u64 * 16, wgpu::BufferUsages::empty()),
            table: storage(gpu, "lighting.horizon.table", table_len as u64 * 16, wgpu::BufferUsages::empty()),
            jobs: storage(gpu, "lighting.horizon.jobs", max_jobs as u64 * std::mem::size_of::<HzJob>() as u64, wgpu::BufferUsages::empty()),
            items: storage(gpu, "lighting.horizon.items", max_items as u64 * 8, wgpu::BufferUsages::empty()),
            out: storage(gpu, "light.horizon_pages (stand-in)", out_words * 4, wgpu::BufferUsages::COPY_SRC),
            params: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lighting.horizon.params"),
                size: std::mem::size_of::<HzParams>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            pool: Pool::new(page_slots),
            staged: Vec::new(),
            arriving: arriving(gpu, UPLOADS_PER_FRAME * PAGE_BYTES + 16 * 1024),
            page_slots,
            table_len,
            max_jobs,
            max_items,
            out_words,
        }
    }

    pub fn resident(&self) -> usize {
        self.pool.len()
    }

    pub fn has(&self, id: PageId) -> bool {
        self.pool.has(id)
    }

    /// Whether the page is resident; if so it stays for all of frame `now`.
    pub fn touch(&mut self, id: PageId, now: u64) -> bool {
        self.pool.touch(id, now)
    }

    /// Forgets every resident page (the buffers are overwritten by later uploads).
    pub fn clear_pages(&mut self) {
        self.pool.clear();
        self.staged.clear();
    }

    /// The data page pool as `lighting.sun`'s near-terrain march reads it: (pages, dir,
    /// hash table) and the table's index mask.
    pub fn pool(&self) -> (&wgpu::Buffer, &wgpu::Buffer, &wgpu::Buffer, u32) {
        (&self.pages, &self.dir, &self.table, self.table_len - 1)
    }

    /// Uploads the pages of `ids` that are not resident yet, then rewrites the hash
    /// table. Errors when the pool is full.
    pub fn upload(&mut self, gpu: &GpuContext, src: &impl HeightPages, ids: &[PageId]) -> Result<usize, String> {
        self.upload_at(gpu, src, ids, 0)
    }

    /// Stamp new pages with the one-based sun frame. Zero is fully resident
    /// for offline generators and history-free measurements.
    pub fn upload_at(&mut self, gpu: &GpuContext, src: &impl HeightPages, ids: &[PageId], born: u32) -> Result<usize, String> {
        let new = ids.iter().filter(|&&p| !self.has(p)).count();
        if self.resident() + new > self.page_slots as usize {
            return Err(format!("horizon page pool full ({} slots)", self.page_slots));
        }
        let n = self.stage(src, ids, born as u64)?;
        for (slot, words, dir) in self.staged.drain(..) {
            gpu.queue.write_buffer(&self.pages, slot as u64 * PAGE_WORDS as u64 * 4, bytemuck::cast_slice(&words));
            gpu.queue.write_buffer(&self.dir, slot as u64 * 16, bytemuck::cast_slice(&dir));
        }
        self.pool.take_changes();
        gpu.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(self.pool.table()));
        Ok(n)
    }

    /// Takes the new pages of `ids` into the pool, in order, for the next [`Self::flush`]. In a
    /// full pool the pages asked for longest ago give way, never one touched in frame `now`; what
    /// finds no room is left out. Returns how many came in.
    pub fn stage(&mut self, src: &impl HeightPages, ids: &[PageId], now: u64) -> Result<usize, String> {
        if let Some(id) = ids.iter().find(|&&p| src.page(p).is_none()) {
            return Err(format!("{id:?} missing"));
        }
        let new = self.pool.admit(ids, now);
        for &(id, slot) in &new {
            let p = src.page(id).unwrap();
            let words: Vec<u32> = p.q.chunks(2).map(|c| c[0] as u32 | ((c[1] as u32) << 16)).collect();
            // (offset, scale, max over every sample incl. the border, birth frame): the bilinear
            // surface inside the page never exceeds it (lighting.sun's near-terrain skip).
            let qmax = p.q.iter().copied().max().unwrap_or(0) as f32;
            self.staged.retain(|s| s.0 != slot); // staged in a frame that was not flushed
            self.staged.push((slot, words, [p.offset, p.scale, p.offset + p.scale * qmax, now as u32 as f32]));
        }
        Ok(new.len())
    }

    /// Records the staged pages and the changed table entries: one write into a buffer of their
    /// own (a `write_buffer` per page is a staging allocation each), then copies into place.
    pub fn flush(&mut self, gpu: &GpuContext, enc: &mut wgpu::CommandEncoder) {
        let changes = self.pool.take_changes();
        if changes.is_empty() {
            return;
        }
        self.staged.sort_unstable_by_key(|p| p.0);
        let slots = runs(self.staged.iter().map(|p| p.0));
        let entries: usize = changes.iter().map(|r| r.len()).sum();
        let size = (self.staged.len() * PAGE_BYTES + entries * 16) as u64;
        if self.arriving.size() < size {
            self.arriving = arriving(gpu, size.next_power_of_two() as usize);
        }
        let mut data = gpu.queue.write_buffer_with(&self.arriving, 0, wgpu::BufferSize::new(size).unwrap()).expect("horizon page staging");
        let (mut at, mut from) = (0usize, 0u64);
        let mut put = |b: &[u8]| {
            data.slice(at..at + b.len()).copy_from_slice(b);
            at += b.len();
        };
        self.staged.iter().for_each(|p| put(bytemuck::cast_slice(&p.1)));
        self.staged.iter().for_each(|p| put(bytemuck::cast_slice(&p.2)));
        changes.iter().for_each(|r| put(bytemuck::cast_slice(&self.pool.table()[r.start as usize..r.end as usize])));
        drop(data);
        for (list, buf, each) in [(&slots, &self.pages, PAGE_WORDS as u64 * 4), (&slots, &self.dir, 16), (&changes, &self.table, 16)] {
            for r in list {
                let len = r.len() as u64 * each;
                enc.copy_buffer_to_buffer(&self.arriving, from, buf, r.start as u64 * each, len);
                from += len;
            }
        }
        self.staged.clear();
    }

    fn params(&self, gpu: &GpuContext, jobs: u32, items: u32, mode: u32, levels: [u32; 2], kp: &KernelParams) {
        group_strips(kp.line_spacing); // asserts 2 / spacing is an integer from 2 to 4
        let beta = sweep_beta(kp);
        let nb = ((kp.band as f64).sqrt() - kp.near_cells.sqrt()) / beta;
        let p = HzParams {
            counts: [jobs, items, self.table_len - 1, mode],
            kp: [kp.band as f32, kp.fine_step as f32, kp.step_cells as f32, R_H_CELLS as f32],
            kp2: [kp.gc_from_m as f32, MAX_DIST_M as f32, (REFRACTION_K / (2.0 * R0)) as f32, (kp.fine_step * kp.fine_step / R_H_CELLS as f64) as f32],
            slice: [levels[0], levels[1], 0, 0],
            kp3: [kp.near_cells as f32, kp.step_at(kp.near_cells) as f32, beta as f32, kp.line_spacing as f32],
            misc: [
                if kp.near_cells > 0.0 { kp.sweep_min_level as u32 } else { u32::MAX },
                sweep_per_segment(kp) as u32,
                strip_groups().1,
                (nb + 1e-6).floor() as u32 + 1,
            ],
        };
        gpu.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
    }

    fn bind(&self, gpu: &GpuContext) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting.horizon"),
            layout: &self.layout,
            entries: &[e(0, &self.pages), e(1, &self.dir), e(2, &self.table), e(3, &self.jobs), e(4, &self.items), e(5, &self.out), e(6, &self.params), e(7, &self.far)],
        })
    }

    fn bind_sweep(&self, gpu: &GpuContext) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting.horizon.sweep"),
            layout: &self.sweep_layout,
            entries: &[e(0, &self.pages), e(1, &self.dir), e(2, &self.table), e(3, &self.jobs), e(6, &self.params), e(8, &self.far)],
        })
    }

    /// Records `cs_sweep` for `jobs` when the kernel sweeps (before `cs_horizon` in the
    /// same pass; wgpu orders the far-buffer write before the read).
    fn record_sweep(&self, gpu: &GpuContext, pass: &mut wgpu::ComputePass<'_>, jobs: &[HzJob], kp: &KernelParams) {
        if jobs.is_empty() || !jobs.iter().any(|j| kp.sweeps(j.page[0] as u8)) {
            return;
        }
        let pairs = jobs.iter().map(|j| j.out[2]).max().unwrap();
        let bg = self.bind_sweep(gpu);
        pass.set_pipeline(&self.sweep_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(strip_groups().0, 2 * pairs, jobs.len() as u32);
    }

    /// Records page generation for `jobs` (each writes its `out` slot, the sector pairs
    /// of its slice). The job and parameter uploads go through the queue, so one call
    /// per submit.
    pub fn dispatch_pages(&self, gpu: &GpuContext, enc: &mut wgpu::CommandEncoder, jobs: &[HzJob], kp: &KernelParams, ts: Option<wgpu::ComputePassTimestampWrites>) {
        assert!(jobs.len() as u32 <= self.max_jobs);
        gpu.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(jobs));
        self.dispatch_page_levels(gpu, enc, jobs, 0, 0, kp, ts);
    }

    /// Records march levels `n0 .. n1` (`n1` 0: to the end) of every page in `jobs`, on top
    /// of the horizons earlier levels stored (`n0` > 0): a page job split over frames
    /// (lighting-gi-0010). The result after the last level equals a whole-page dispatch
    /// (max of quantized horizons). Splitting by texel rows did not help: one dispatch is
    /// latency-bound (each thread marches serially), so a quarter of the rows cost three
    /// quarters of the time.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_page_levels(
        &self,
        gpu: &GpuContext,
        enc: &mut wgpu::CommandEncoder,
        jobs: &[HzJob],
        n0: u32,
        n1: u32,
        kp: &KernelParams,
        ts: Option<wgpu::ComputePassTimestampWrites>,
    ) {
        assert!(jobs.len() as u32 <= self.max_jobs);
        gpu.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(jobs));
        self.params(gpu, jobs.len() as u32, 0, 0, [n0, n1], kp);
        let bg = self.bind(gpu);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("lighting.horizon"), timestamp_writes: ts });
        self.record_sweep(gpu, &mut pass, jobs, kp);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        if !jobs.is_empty() {
            let pairs = jobs.iter().map(|j| j.out[2]).max().unwrap();
            pass.dispatch_workgroups(64, pairs, jobs.len() as u32);
        }
    }

    /// Records generation of single texels: `items` are (job index, texel = ty * 64 + tx);
    /// item i writes words `i * 8 .. i * 8 + 8` of the output. Sweeping jobs run the
    /// whole sweep of their page first (all sectors; slices are ignored here).
    pub fn dispatch_items(&self, gpu: &GpuContext, enc: &mut wgpu::CommandEncoder, jobs: &[HzJob], items: &[[u32; 2]], kp: &KernelParams) {
        assert!(jobs.len() as u32 <= self.max_jobs && items.len() as u32 <= self.max_items);
        let full: Vec<HzJob> = jobs.iter().map(|j| j.slice(0, TEXEL_WORDS as u32)).collect();
        gpu.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&full));
        gpu.queue.write_buffer(&self.items, 0, bytemuck::cast_slice(items));
        self.params(gpu, jobs.len() as u32, items.len() as u32, 1, [0, 0], kp);
        let bg = self.bind(gpu);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("lighting.horizon items"), timestamp_writes: None });
        self.record_sweep(gpu, &mut pass, &full, kp);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups((items.len() as u32).div_ceil(64), TEXEL_WORDS as u32, 1);
    }

    /// Reads back `words` output words from word `first` (blocking).
    pub fn read_out(&self, gpu: &GpuContext, first: u64, words: u64) -> Vec<u32> {
        self.read(gpu, &self.out, first, words)
    }

    /// Reads back `n` far horizons (f32 radians, index (job x 4096 + texel) x 16 + sector)
    /// from index `first` (blocking; a debugging aid).
    pub fn read_far(&self, gpu: &GpuContext, first: u64, n: u64) -> Vec<f32> {
        self.read(gpu, &self.far, first, n).into_iter().map(f32::from_bits).collect()
    }

    fn read(&self, gpu: &GpuContext, buf: &wgpu::Buffer, first: u64, words: u64) -> Vec<u32> {
        let size = words * 4;
        let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting.horizon.readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(buf, first * 4, &rb, 0, size);
        gpu.queue.submit([enc.finish()]);
        let slice = rb.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let v = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        rb.unmap();
        v
    }
}

/// Unpacks one texel's 8 output words into 16 elevations (radians).
pub fn unpack_texel(words: &[u32]) -> [f64; SECTORS] {
    std::array::from_fn(|k| crate::horizon_angle(((words[k / 2] >> (16 * (k % 2))) & 0xffff) as u16) as f64)
}

fn e(b: u32, buf: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding: b, resource: buf.as_entire_binding() }
}
