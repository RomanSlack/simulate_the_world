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

    /// The order after one sort, and the instances drawn per bucket.
    fn sort<const N: usize>(gpu: &GpuContext, lists: &[Vec<[f32; N]>; 4]) -> (Vec<u32>, Vec<u32>) {
        let stride = N as u64 * 4;
        let buf = |size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let clumps = buf(BUCKETS * CAPACITY * stride, wgpu::BufferUsages::STORAGE);
        let args = buf(BUCKETS * 36, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        for (b, c) in (0u64..).zip(lists) {
            gpu.queue.write_buffer(&clumps, b * CAPACITY * stride, bytemuck::cast_slice(c.as_flattened()));
            gpu.queue.write_buffer(&args, b * 16, bytemuck::cast_slice(&[6u32, c.len() as u32, 0, 0]));
        }
        let mut g = FrameGraph::new(gpu, 2);
        let order = ClumpOrder::new(gpu, 1);
        let out = order.order.clone();
        g.add_pass(Box::new(Sort { order, clumps, args: args.clone() }));
        g.run_frame(gpu).unwrap();
        let read = |from: &wgpu::Buffer| -> Vec<u32> {
            let to = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: from.size(), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(from, 0, &to, 0, from.size());
            gpu.queue.submit([enc.finish()]);
            to.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            bytemuck::cast_slice(&to.slice(..).get_mapped_range().expect("mapped")).to_vec()
        };
        let drawn = read(&args)[BUCKETS as usize * 4..].iter().skip(1).step_by(5).copied().collect();
        (read(&out), drawn)
    }

    /// With more groups of blades than places the farthest go, never the blades at the camera.
    #[test]
    fn a_full_list_keeps_the_nearest() {
        if std::env::var_os("STW_SKIP_GPU").is_some() {
            return;
        }
        let gpu = GpuContext::headless().unwrap();
        // clump k stands at 1 + k / 100 m and has 16 groups: 320,000 for 262,144 places
        let c = (0..20_000).map(|k| [1.0 + 0.01 * k as f32, 0.0, 0.0, 5.0, f32::from_bits(128 << 8), 0.0, 0.0, 0.0]).collect();
        let (all, drawn) = sort(&gpu, &[c, vec![], vec![], vec![]]);
        assert_eq!(drawn, [CAPACITY as u32, 0, 0, 0]);
        let mut groups = vec![0; 20_000];
        for i in &all[..CAPACITY as usize] {
            groups[(i & 0x3ffff) as usize] += 1;
        }
        // room for 16,384 clumps; clumps in the bin at the limit (0.35 %, 60 clumps) share it
        assert!(groups[..16_300].iter().all(|&n| n == 16), "near clumps lost blades");
        assert!(groups[16_470..].iter().all(|&n| n == 0), "far clumps took their places");
        assert!(gpu.take_errors().is_empty());
    }

    /// Every group of blades of every clump is drawn exactly once, and never one more than a bin (0.35%) farther after a nearer.
    #[test]
    fn clumps_are_drawn_far_to_near() {
        if std::env::var_os("STW_SKIP_GPU").is_some() {
            return;
        }
        let gpu = GpuContext::headless().unwrap();
        let counts = [700u32, 0, 5000, 60_001];
        let mut lists: [Vec<[f32; 8]>; 4] = Default::default();
        let mut dist = vec![Vec::new(); 4];
        let mut want = vec![Vec::new(); 4]; // every (clump, group of 8 blades)
        for b in 0..4u32 {
            let c: Vec<[f32; 8]> = (0..counts[b as usize])
                .map(|k| {
                    let h = (k ^ 0x5bd1).wrapping_mul(0x9e37_79b1).wrapping_add(b * 77);
                    let d = 0.3 * 900f32.powf((h >> 8) as f32 / 16_777_216.0); // 0.3 to 270 m
                    dist[b as usize].push(d);
                    let blades = 1 + (h >> 4) % if b == 3 { 6 } else { 40 };
                    want[b as usize].extend((0..blades.min([128, 64, 16, 6][b as usize]).div_ceil(8)).map(|g| k | g << 18));
                    [0.6 * d, -0.8 * d, 0.0, 5.0, f32::from_bits(blades << 8), 0.0, 0.0, 0.0]
                })
                .collect();
            lists[b as usize] = c;
        }
        let (all, drawn) = sort(&gpu, &lists);
        for b in 0..4 {
            assert_eq!(drawn[b] as usize, want[b].len(), "bucket {b}: instances drawn");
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
