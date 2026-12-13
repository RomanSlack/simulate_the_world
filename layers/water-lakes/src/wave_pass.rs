//! `water.waves`: the explicit lake wave slopes on the GPU (shaders/waves.slang), three
//! 256^2 cascades of the CPU reference field ([`crate::waves`]) for one active body (the
//! nearest within [`WAVES_RANGE_M`]). Skipped (no dispatch) when no body is in range.

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use stw_render_core::{GpuContext, Pass, PassContext, PassDesc, PassKind};

use crate::waves::{N, WaveField, WaveTime};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/waves.spv"));
pub const PASS_NAME: &str = "water.waves";
/// Explicit waves are generated only for a body within this distance of the camera
/// (ocean README budget note: "only when explicit-wave water is within about 17 km").
pub const WAVES_RANGE_M: f64 = 17_000.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct WaveFrame {
    tile: [f32; 4],
    time: [u32; 4],
    frac: [f32; 4],
}

pub struct WaveGpu {
    tex: wgpu::Texture,
    rows: wgpu::ComputePipeline,
    cols: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    modes: wgpu::Buffer,
    pub slopes: wgpu::TextureView,
    /// Body id whose field is in `modes` (0: none, the pass is skipped).
    pub active: Cell<u32>,
}

impl WaveGpu {
    pub fn new(gpu: &GpuContext) -> WaveGpu {
        let dev = &gpu.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let buf = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: cs, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS_NAME),
            entries: &[
                buf(0, wgpu::BufferBindingType::Uniform),
                buf(1, wgpu::BufferBindingType::Storage { read_only: true }),
                buf(2, wgpu::BufferBindingType::Storage { read_only: false }),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: cs,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2Array },
                    count: None,
                },
            ],
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(PASS_NAME), bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let module = gpu.shader_module(PASS_NAME, SPIRV);
        let pipe = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(PASS_NAME), layout: Some(&pl), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };
        let (rows, cols) = (pipe("cs_rows"), pipe("cs_cols"));
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("water.waves.frame"), size: std::mem::size_of::<WaveFrame>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let modes = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("water.waves.modes"), size: (3 * N * N * 16) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let scratch = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("water.waves.scratch"), size: (6 * N * N * 8) as u64, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water.cascades"),
            size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS_NAME),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: modes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: scratch.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        WaveGpu { tex, rows, cols, bind, uniforms, modes, slopes: view, active: Cell::new(0) }
    }

    /// Uploads a body's field (when its wind, fetch or the active body changed).
    pub fn upload(&self, gpu: &GpuContext, field: &WaveField) {
        self.upload_modes(gpu, &field.gpu_modes());
    }

    /// Uploads a mode table built elsewhere (`WaveField::gpu_modes`, e.g. on a worker).
    pub fn upload_modes(&self, gpu: &GpuContext, modes: &[[u32; 4]]) {
        gpu.queue.write_buffer(&self.modes, 0, bytemuck::cast_slice(modes));
    }

    /// Per-frame time and tile lengths.
    pub fn set_frame(&self, gpu: &GpuContext, field: &WaveField, t: WaveTime) {
        let l = |c: usize| field.cascades[c].l as f32;
        let u = WaveFrame { tile: [l(0), l(1), l(2), 0.0], time: [t.secs, 0, 0, 0], frac: [t.frac as f32, 0.0, 0.0, 0.0] };
        gpu.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
    }
}

impl WaveGpu {
    /// Runs both dispatches outside the frame graph and reads the slopes back, (sx, sy)
    /// per texel, cascade-major, followed by paired elevations and two filtered slope fields.
    pub fn run_readback(&self, gpu: &GpuContext) -> Vec<[f32; 2]> {
        let dev = &gpu.device;
        let row = N as u64 * 8;
        let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("water.waves.readback"), size: row * (6 * N) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut c = enc.begin_compute_pass(&Default::default());
            c.set_bind_group(0, &self.bind, &[]);
            c.set_pipeline(&self.rows);
            c.dispatch_workgroups(N as u32, 6, 1);
            c.set_pipeline(&self.cols);
            c.dispatch_workgroups(N as u32, 6, 1);
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &rb, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(N as u32) } },
            wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 6 },
        );
        gpu.queue.submit([enc.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        dev.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let data = rb.slice(..).get_mapped_range().expect("mapped");
        let h: &[u16] = bytemuck::cast_slice(&data);
        h.chunks(4).map(|t| [f16_to_f32(t[0]), f16_to_f32(t[1])]).collect()
    }
}

fn f16_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    s * match e {
        0 => m * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    }
}

pub struct WavesPass {
    pub gpu: Rc<WaveGpu>,
}

impl Pass for WavesPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[], writes: &[], max_dispatches: 2 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let w = &self.gpu;
        if w.active.get() == 0 {
            return;
        }
        let mut c = ctx.compute();
        c.set_bind_group(0, &w.bind, &[]);
        c.set_pipeline(&w.rows);
        c.dispatch_workgroups(N as u32, 6, 1);
        c.set_pipeline(&w.cols);
        c.dispatch_workgroups(N as u32, 6, 1);
    }
}
