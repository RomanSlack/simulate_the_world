//! What one `queue.write_texture` / `write_buffer` costs the calling thread, by size.
//! `tools/gpu-lock --shared cargo-target/release/examples/write_cost`

use stw_render_core::GpuContext;

fn main() {
    let gpu = GpuContext::headless().expect("device");
    eprintln!("{}", gpu.adapter_info.name);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16 << 20, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
    let data = vec![7u8; 16 << 20];
    let row = |name: String, f: &mut dyn FnMut()| {
        let mut ms: Vec<f64> = (0..60)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                let ms = t.elapsed().as_secs_f64() * 1e3;
                gpu.queue.submit([]);
                gpu.device.poll(wgpu::PollType::Poll).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
                ms
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        eprintln!("{name:32} p50 {:7.3} ms  p90 {:7.3} ms  worst {:7.3} ms", ms[30], ms[54], ms[59]);
    };
    for kb in [4u64, 64, 256, 1024, 4096, 16384] {
        row(format!("write_buffer {kb} KiB"), &mut || gpu.queue.write_buffer(&buf, 0, &data[..(kb << 10) as usize]));
    }
    for (n, layers) in [(128u32, 1u32), (256, 1), (512, 1)] {
        let size = wgpu::Extent3d { width: n, height: n, depth_or_array_layers: layers };
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) };
        row(format!("write_texture {n} x {n} x 4 B"), &mut || gpu.queue.write_texture(tex.as_image_copy(), &data[..(n * n * 4) as usize], layout, size));
    }
    // Frames that stage `mb` MiB in 1 MiB writes, two frames in flight, as a busy frame does;
    // then again with a few staging buffers held, so that no staging block is ever empty.
    for hold in [false, true] {
        if hold {
            gpu.hold_staging();
        }
        for mb in [2usize, 8, 24, 48] {
            let (mut sum, mut worst) = (Vec::new(), Vec::new());
            let mut last: Option<wgpu::SubmissionIndex> = None;
            for _ in 0..60 {
                let ms: Vec<f64> = (0..mb)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        gpu.queue.write_buffer(&buf, 0, &data[..1 << 20]);
                        t.elapsed().as_secs_f64() * 1e3
                    })
                    .collect();
                sum.push(ms.iter().sum::<f64>());
                worst.push(ms.iter().fold(0f64, |a, &b| a.max(b)));
                let before = std::mem::replace(&mut last, gpu.queue.submit([]));
                if before.is_some() {
                    gpu.device.poll(wgpu::PollType::Wait { submission_index: before, timeout: None }).unwrap();
                }
            }
            sum.sort_by(f64::total_cmp);
            worst.sort_by(f64::total_cmp);
            eprintln!("held {hold:5}, {mb:2} MiB a frame: writes p50 {:7.3} p90 {:7.3} ms, slowest one p50 {:7.3} p90 {:7.3} ms", sum[30], sum[54], worst[30], worst[54]);
        }
    }
}
