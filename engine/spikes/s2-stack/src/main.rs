//! Spike S2: stack questions for ADR 0001 (see tasks/spikes/s2-stack-slang-vulkan.md).
//!
//! Throwaway code. Usage: s2-stack [probe|rayquery|mesh|terrain|cpu|all]
//! Output: ../../out/s2/*.json and PNGs.

mod cpu;
mod mesh;
mod probe;
mod rayquery;
mod terrain;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub errors: Arc<Mutex<Vec<String>>>,
}

impl Gpu {
    /// Drain errors reported through the uncaptured-error handler.
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.errors.lock().unwrap())
    }

    pub fn wait(&self) {
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    }

    /// Copy `size` bytes of `src` (needs COPY_SRC) to a staging buffer and read them back.
    pub fn read_buffer(&self, src: &wgpu::Buffer, size: u64) -> Vec<u8> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        staging.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.wait();
        let data = staging.slice(..).get_mapped_range().unwrap().to_vec();
        staging.unmap();
        data
    }

    pub fn ts_period_ns(&self) -> f64 {
        self.queue.get_timestamp_period() as f64
    }
}

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

pub fn adapter(instance: &wgpu::Instance) -> wgpu::Adapter {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("no Vulkan adapter")
}

/// Create a device with `features`, adapter limits, and experimental features
/// enabled. Errors are collected rather than panicking.
pub fn gpu(adapter: wgpu::Adapter, features: wgpu::Features) -> Result<Gpu, String> {
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s2"),
        required_features: features,
        required_limits: adapter.limits(),
        // SAFETY: spike code; we accept experimental-feature bugs and report them.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    }))
    .map_err(|e| format!("{e}"))?;
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = errors.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        sink.lock().unwrap().push(format!("{e}"));
    }));
    Ok(Gpu { adapter, device, queue, errors })
}

/// Samples `nvidia-smi` pstate and graphics clock every ~100 ms in a background
/// thread, so reported timings carry the clock state they were taken at.
pub struct ClockSampler {
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: std::thread::JoinHandle<Vec<(String, f64)>>,
}

impl ClockSampler {
    pub fn start() -> Self {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut samples = Vec::new();
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi")
                    .args(["--query-gpu=pstate,clocks.gr", "--format=csv,noheader,nounits"])
                    .output()
                {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let mut it = s.trim().split(", ");
                    if let (Some(p), Some(c)) = (it.next(), it.next().and_then(|c| c.parse::<f64>().ok())) {
                        samples.push((p.to_string(), c));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            samples
        });
        ClockSampler { stop, handle }
    }

    pub fn stop(self) -> serde_json::Value {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let s = self.handle.join().unwrap();
        if s.is_empty() {
            return serde_json::json!({"samples": 0});
        }
        let mut pstates = std::collections::BTreeMap::new();
        for (p, _) in &s {
            *pstates.entry(p.clone()).or_insert(0u32) += 1;
        }
        let clocks: Vec<f64> = s.iter().map(|(_, c)| *c).collect();
        serde_json::json!({"samples": s.len(), "pstates": pstates, "graphics_clock_mhz": stats(&clocks)})
    }
}

pub fn out_dir() -> PathBuf {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s2");
    std::fs::create_dir_all(&out).unwrap();
    out
}

pub fn write_json(name: &str, v: &serde_json::Value) {
    let p = out_dir().join(name);
    std::fs::write(&p, serde_json::to_string_pretty(v).unwrap()).unwrap();
    eprintln!("wrote {}", p.display());
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i]
}

pub fn stats(v: &[f64]) -> serde_json::Value {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    serde_json::json!({
        "n": s.len(),
        "p50": percentile(&s, 0.5),
        "p95": percentile(&s, 0.95),
        "min": s[0],
        "max": s[s.len() - 1],
        "mean": s.iter().sum::<f64>() / s.len() as f64,
    })
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "all".into());
    let inst = instance();
    let info = adapter(&inst).get_info();
    eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
    let run = |m: &str| mode == "all" || mode == m;
    if run("probe") {
        probe::run(&inst);
    }
    if run("rayquery") {
        rayquery::run(&inst);
    }
    if run("mesh") {
        mesh::run(&inst);
    }
    if run("terrain") {
        terrain::run(&inst);
    }
    if run("cpu") {
        cpu::run(&inst);
    }
}
