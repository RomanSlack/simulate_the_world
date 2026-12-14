//! Windowed recording (valley-view-0002): copies the presented swapchain image (what the
//! window shows) into a ring of readback buffers without waiting, and a writer thread
//! pipes the frames to ffmpeg as a constant-rate screen recording: each output tick shows
//! the latest frame presented before it, so a hitch shows as a frozen picture, as it did
//! on screen. Costs a copy per captured frame and a memcpy on the render thread, so
//! timing runs leave it off.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;

use stw_render_core::GpuContext;

const FREE: u8 = 0;
const MAPPING: u8 = 1;
const READY: u8 = 2;

pub struct Recorder {
    out: std::path::PathBuf,
    format: wgpu::TextureFormat,
    out_w: u32,
    started: bool,
    fps: f64,
    next_capture: f64,
    ring: Vec<(wgpu::Buffer, Arc<AtomicU8>, f64)>,
    order: std::collections::VecDeque<usize>,
    row: u32,
    w: u32,
    h: u32,
    tx: Option<mpsc::SyncSender<(f64, Vec<u8>)>>,
    writer: Option<std::thread::JoinHandle<bool>>,
    pub dropped: u64,
}

impl Recorder {
    /// `format`: the swapchain format (BGRA or RGBA, 8 bits); `out_w`: output width (the
    /// height keeps the aspect). The video takes the size of the first captured image (the
    /// window manager may resize the window); images of another size are skipped.
    pub fn new(out: &Path, format: wgpu::TextureFormat, fps: u32, out_w: u32) -> Recorder {
        Recorder {
            out: out.to_path_buf(),
            format,
            out_w,
            started: false,
            fps: fps as f64,
            next_capture: 0.0,
            ring: Vec::new(),
            order: Default::default(),
            row: 0,
            w: 0,
            h: 0,
            tx: None,
            writer: None,
            dropped: 0,
        }
    }

    fn start(&mut self, gpu: &GpuContext, w: u32, h: u32) {
        let (out, format, fps, out_w) = (self.out.clone(), self.format, self.fps as u32, self.out_w);
        let pix = match format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => "bgra",
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => "rgba",
            f => panic!("--record: swapchain format {f:?} not supported"),
        };
        let row = (w * 4).div_ceil(256) * 256;
        let ring = (0..4)
            .map(|_| {
                let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("app.record"),
                    size: row as u64 * h as u64,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (b, Arc::new(AtomicU8::new(FREE)), 0.0)
            })
            .collect();
        let mut ff = std::process::Command::new("nice")
            .args(["-n", "19", "ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", pix, "-s"])
            .arg(format!("{w}x{h}"))
            .args(["-r", &fps.to_string(), "-i", "-", "-vf", &format!("scale={out_w}:-2:flags=area"), "-c:v", "libx264", "-preset", "veryfast", "-crf", &std::env::var("STW_RECORD_CRF").unwrap_or_else(|_| "26".into())])
            .args(["-pix_fmt", "yuv420p", "-threads", "4", "-movflags", "+faststart"])
            .arg(&out)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg");
        let (tx, rx) = mpsc::sync_channel::<(f64, Vec<u8>)>(6);
        let step = 1.0 / fps as f64;
        let writer = std::thread::spawn(move || {
            let mut stdin = ff.stdin.take().unwrap();
            let mut prev: Option<(f64, Vec<u8>)> = None;
            let mut tick = 0.0;
            for (t, px) in rx {
                if let Some((_, p)) = &prev {
                    while tick + step <= t {
                        if stdin.write_all(p).is_err() {
                            let _ = ff.wait();
                            return false;
                        }
                        tick += step;
                    }
                } else {
                    tick = t;
                }
                prev = Some((t, px));
            }
            if let Some((_, p)) = prev {
                let _ = stdin.write_all(&p);
            }
            drop(stdin);
            ff.wait().is_ok_and(|status| status.success())
        });
        eprintln!("stw: recording {w}x{h} to {} at {fps} fps", out.display());
        (self.ring, self.row, self.w, self.h, self.tx, self.writer, self.started) = (ring, row, w, h, Some(tx), Some(writer), true);
    }

    /// Call after rendering into `tex` and before presenting it; `t`: wall seconds.
    pub fn capture(&mut self, gpu: &GpuContext, tex: &wgpu::Texture, t: f64) {
        if !self.started {
            self.start(gpu, tex.width(), tex.height());
        }
        self.drain(gpu);
        if t < self.next_capture || tex.width() != self.w || tex.height() != self.h {
            return;
        }
        let Some(k) = self.ring.iter().position(|(_, s, _)| s.load(Ordering::SeqCst) == FREE) else {
            self.dropped += 1;
            return;
        };
        self.next_capture = (self.next_capture + 1.0 / self.fps).max(t);
        let (buf, state, time) = &mut self.ring[k];
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.row), rows_per_image: Some(self.h) } },
            wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([enc.finish()]);
        state.store(MAPPING, Ordering::SeqCst);
        let st = state.clone();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { FREE }, Ordering::SeqCst));
        *time = t;
        self.order.push_back(k);
    }

    /// Hands mapped frames to the writer, oldest first.
    fn drain(&mut self, gpu: &GpuContext) {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        while let Some(&k) = self.order.front() {
            let (buf, state, t) = &self.ring[k];
            if state.load(Ordering::SeqCst) != READY {
                break;
            }
            let mut px = vec![0u8; (self.w * self.h * 4) as usize];
            {
                let data = buf.slice(..).get_mapped_range().expect("mapped");
                let (w4, row) = (self.w as usize * 4, self.row as usize);
                for y in 0..self.h as usize {
                    px[y * w4..(y + 1) * w4].copy_from_slice(&data[y * row..y * row + w4]);
                }
            }
            buf.unmap();
            state.store(FREE, Ordering::SeqCst);
            if let Some(tx) = &self.tx {
                // Bound raw frames in memory if the encoder falls behind.
                if tx.try_send((*t, px)).is_err() {
                    self.dropped += 1;
                }
            }
            self.order.pop_front();
        }
    }

    /// Waits for the frames in flight and closes the video.
    pub fn finish(&mut self, gpu: &GpuContext) -> bool {
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        self.drain(gpu);
        drop(self.tx.take());
        self.writer.take().is_some_and(|w| w.join().unwrap_or(false))
    }
}
