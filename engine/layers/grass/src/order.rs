//! Far-to-near drawing order of the clumps (`shaders/order.slang`): four small dispatches after
//! `grass.place`, a counting sort by distance. `STW_GRASS_ORDER=0` keeps the placement's append
//! order (which differs from frame to frame), `2` draws near first (the worst case, for measuring).

use crate::{BUCKETS, CAPACITY};
use stw_render_core::{ComputeEncoder, GpuContext};

/// Distance bins per bucket.
const BINS: u64 = 2048;
/// Dispatches [`ClumpOrder::record`] makes.
pub const DISPATCHES: u32 = 4;

pub struct ClumpOrder {
    pipes: [wgpu::ComputePipeline; 4],
    /// Clump index and group of blades (<< 18) per drawn instance, `CAPACITY` per bucket.
    pub order: wgpu::Buffer,
    bins: wgpu::Buffer,
    groups: wgpu::Buffer,
    mode: wgpu::Buffer,
}

impl ClumpOrder {
    pub fn new(gpu: &GpuContext, mode: u32) -> Self {
        let m = gpu.shader_module("grass.order", include_bytes!(concat!(env!("OUT_DIR"), "/order.spv")));
        let buf = |label, size, extra| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::STORAGE | extra, mapped_at_creation: false })
        };
        let none = wgpu::BufferUsages::empty();
        let mode_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grass.order.mode"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&mode_buf, 0, bytemuck::cast_slice(&[mode, 0, 0, 0]));
        Self {
            pipes: ["order_start_cs", "order_count_cs", "order_scan_cs", "order_place_cs"].map(|e| crate::compute(gpu, &m, e)),
            order: buf("grass.order", BUCKETS * CAPACITY * 4, wgpu::BufferUsages::COPY_SRC),
            bins: buf("grass.order.bins", BUCKETS * BINS * 4, none),
            groups: buf("grass.order.groups", 16, wgpu::BufferUsages::INDIRECT),
            mode: mode_buf,
        }
    }

    pub fn bind(&self, gpu: &GpuContext, clumps: &wgpu::Buffer, args: &wgpu::Buffer) -> [wgpu::BindGroup; 4] {
        let all = [clumps, args, &self.order, &self.bins, &self.groups, &self.mode];
        let used: [&[usize]; 4] = [&[1, 3, 4], &[0, 1, 3, 5], &[1, 3], &[0, 1, 2, 3, 5]];
        std::array::from_fn(|i| {
            let entries: Vec<_> = used[i].iter().map(|&b| wgpu::BindGroupEntry { binding: b as u32, resource: all[b].as_entire_binding() }).collect();
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("grass.order"), layout: &self.pipes[i].get_bind_group_layout(0), entries: &entries })
        })
    }

    pub fn record(&self, e: &mut ComputeEncoder, bind: &[wgpu::BindGroup; 4]) {
        for (i, (p, b)) in self.pipes.iter().zip(bind).enumerate() {
            e.set_pipeline(p);
            e.set_bind_group(0, b, &[]);
            match i {
                0 => e.dispatch_workgroups((BUCKETS * BINS / 256) as u32, 1, 1),
                2 => e.dispatch_workgroups(BUCKETS as u32, 1, 1),
                _ => e.dispatch_workgroups_indirect(&self.groups, 0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_render_core::{FrameGraph, Pass, PassContext, PassDesc, PassKind};

    struct Sort {
        order: ClumpOrder,
        clumps: wgpu::Buffer,
        args: wgpu::Buffer,
    }
    impl Pass for Sort {
        fn desc(&self) -> PassDesc {
            PassDesc { name: "test.order", kind: PassKind::Compute, reads: &[], writes: &[], max_dispatches: DISPATCHES }
        }
        fn record(&mut self, ctx: &mut PassContext) {
            let b = self.order.bind(ctx.gpu, &self.clumps, &self.args);
            self.order.record(&mut ctx.compute(), &b);
        }
    }

    /// naga takes both modules (slangc alone does not show it: 16 bit integers stopped the app here).
    #[test]
    fn shaders_load() {
        if std::env::var_os("STW_SKIP_GPU").is_some() {
            return;
        }
        let gpu = GpuContext::headless().unwrap();
        gpu.shader_module("stw-grass", crate::SPIRV);
        gpu.shader_module("grass.order", include_bytes!(concat!(env!("OUT_DIR"), "/order.spv")));
    }

    /// Every group of blades of every clump is drawn exactly once, and never one more than a bin (0.35%) farther after a nearer.
    #[test]
    fn clumps_are_drawn_far_to_near() {
        if std::env::var_os("STW_SKIP_GPU").is_some() {
            return;
        }
        let gpu = GpuContext::headless().unwrap();
        let counts = [700u32, 0, 5000, 60_001];
        let buf = |size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let clumps = buf(BUCKETS * CAPACITY * crate::CLUMP_BYTES, wgpu::BufferUsages::STORAGE);
        let args = buf(BUCKETS * 36, wgpu::BufferUsages::STORAGE);
        let mut dist = vec![Vec::new(); 4];
        let mut want = vec![Vec::new(); 4]; // every (clump, group of 8 blades)
        for b in 0..4u32 {
            let c: Vec<[f32; 12]> = (0..counts[b as usize])
                .map(|k| {
                    let h = (k ^ 0x5bd1).wrapping_mul(0x9e37_79b1).wrapping_add(b * 77);
                    let d = 0.3 * 900f32.powf((h >> 8) as f32 / 16_777_216.0); // 0.3 to 270 m
                    dist[b as usize].push(d);
                    let blades = 1 + (h >> 4) % if b == 3 { 6 } else { 40 };
                    want[b as usize].extend((0..blades.min([128, 64, 16, 6][b as usize]).div_ceil(8)).map(|g| k | g << 18));
                    [0.6 * d, -0.8 * d, 0.0, 5.0, f32::from_bits(blades << 8), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
                })
                .collect();
            gpu.queue.write_buffer(&clumps, u64::from(b) * CAPACITY * crate::CLUMP_BYTES, bytemuck::cast_slice(&c));
            gpu.queue.write_buffer(&args, u64::from(b) * 16, bytemuck::cast_slice(&[6u32, counts[b as usize], 0, 0]));
        }
        let mut g = FrameGraph::new(&gpu, 2);
        let order = ClumpOrder::new(&gpu, 1);
        let out = order.order.clone();
        g.add_pass(Box::new(Sort { order, clumps, args }));
        g.run_frame(&gpu).unwrap();
        let read = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out.size(), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&out, 0, &read, 0, out.size());
        gpu.queue.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let all: Vec<u32> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec();
        for b in 0..4 {
            let list = &all[b * CAPACITY as usize..][..want[b].len()];
            let mut seen = list.to_vec();
            seen.sort_unstable();
            want[b].sort_unstable();
            assert!(seen == want[b], "bucket {b}: not a permutation");
            let d = |i: u32| dist[b][(i & 0x3ffff) as usize];
            assert!(list.windows(2).all(|w| d(w[1]) < d(w[0]) * 1.004), "bucket {b}: near before far");
        }
        assert!(gpu.take_errors().is_empty());
    }
}
