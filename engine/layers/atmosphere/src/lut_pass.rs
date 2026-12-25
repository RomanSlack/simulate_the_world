//! Pass `atmosphere.lut`: transmittance (512 x 128) and multiple-scattering (64 x 32 x 2) LUTs,
//! registered in render-core's frame graph. Recomputed only when the parameters change
//! (or the LUT textures are re-imported); on other frames the pass records nothing.

use std::sync::{Arc, Mutex};

use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::model::Lut2;
use crate::params::{AtmosphereGpu, AtmosphereParams, MIE_PHASE_TABLE_SIZE};

pub const PASS_NAME: &str = "atmosphere.lut";
/// Budget line when the LUTs are recomputed (spec, Budgets); 0 ms on other frames.
pub const BUDGET_MS_RECOMPUTE: f64 = 0.05;

pub const TRANSMITTANCE_LUT: ResourceId = ResourceId::Shared("atmosphere.transmittance_lut");
pub const MULTISCATTER_LUT: ResourceId = ResourceId::Shared("atmosphere.multiscatter_lut");
/// Aerosol phase function, `MIE_PHASE_TABLE_SIZE` x 1 `Rgba16Float`, rgb in 1/sr
/// (atmosphere-0004). Uploaded from `AtmosphereParams` when they change; no dispatch.
pub const MIE_PHASE_LUT: ResourceId = ResourceId::Shared("atmosphere.mie_phase_lut");
/// 512 x 128 rather than the spec's first guess of 256 x 64: needed for the 0.5% max
/// transmittance error (experiments.jsonl, atmosphere-0003).
pub const TRANSMITTANCE_SIZE: [u32; 2] = [512, 128];
/// (cos sun zenith, height). 64 texels on a quadratic cos-sun-zenith axis (atmosphere-0009):
/// within 1% of a 512-texel table at sun -4 deg; 32 linear texels made it 35% too bright.
pub const MULTISCATTER_SIZE: [u32; 2] = [64, 32];
/// Layer 0: psi at ground albedo 0; layer 1: d psi / d albedo (ADR 0016).
pub const MULTISCATTER_LAYERS: u32 = 2;
/// ln(optical depth) per channel; f16 cannot hold ln(tau) finely enough (3% error).
pub const TRANSMITTANCE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
pub const MULTISCATTER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The stored values are this many times the factor (`MULTISCATTER_SCALE` in atmosphere.slang).
/// Unscaled, a sun 11 deg down left 2 to 4 steps of a half float (6e-8) and a violet sky.
pub const MULTISCATTER_SCALE: f32 = 8192.0;
/// Simpson intervals along each ray (even). 200 is where the CPU sweep stops improving
/// (experiments.jsonl); 500 trapezoid steps cost 2.5x as much for the same error. Used
/// for paths of at least the ground horizon length; shorter paths scale down (min 32).
pub const TRANSMITTANCE_STEPS: u32 = 200;
/// Midpoint samples per multiple-scattering ray (Hillaire 2020 uses 20).
pub const MULTISCATTER_STEPS: u32 = 40;
/// Directions per side of the multiple-scattering quadrature (`MS_DIRS` in lut.slang): 16 x 16
/// over half the sphere, crowded at the horizon (skylight reference, 2026-12-24).
pub const MULTISCATTER_DIRS: u32 = 16;
/// Passes after Hillaire's closed form that follow the higher orders along the rays and let
/// the ground reflect skylight. A third changes no reference ray by 0.2%.
pub const MULTISCATTER_REFINES: u32 = 2;

/// The multiple-scattering table is built for the planet radius rounded to this step (m): the
/// radius under the camera changes every 100 to 200 km of flight, and three passes over the
/// table on those frames were a hitch for a change of 1.6e-4 in the geometry.
pub const MULTISCATTER_RADIUS_STEP_M: f32 = 8_000.0;

/// The parameters the multiple-scattering table is built with.
pub fn multiscatter_params(p: &AtmosphereParams) -> AtmosphereParams {
    AtmosphereParams { bottom_radius_m: (p.bottom_radius_m / MULTISCATTER_RADIUS_STEP_M).round() * MULTISCATTER_RADIUS_STEP_M, ..*p }
}

const WRITES: &[ResourceId] = &[TRANSMITTANCE_LUT, MULTISCATTER_LUT, MIE_PHASE_LUT];

/// SPIR-V compiled from shaders/*.slang by build.rs.
pub mod spirv {
    pub const LUT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lut.spv"));
    pub const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/probe.spv"));
}

/// Parameters shared between the application and the pass inside the graph.
#[derive(Debug)]
pub struct LutState {
    pub params: AtmosphereParams,
    /// Recompute on the next frame even if nothing changed (benches).
    pub force: bool,
    /// Rebuild the multiple-scattering LUT one pass per frame, so that new air does not put
    /// 63 million samples into one frame. The old table serves until the last pass; the finished
    /// table is the same. Off: all in one frame, as the first build always is.
    pub spread: bool,
    /// Number of frames that changed a LUT.
    pub recomputes: u64,
}

pub type SharedLutState = Arc<Mutex<LutState>>;

pub fn shared_state(params: AtmosphereParams) -> SharedLutState {
    Arc::new(Mutex::new(LutState { params, force: false, spread: false, recomputes: 0 }))
}

/// Creates the LUT textures (transmittance, multiple scattering, aerosol phase) and
/// imports them into the graph.
pub fn import_luts(graph: &mut FrameGraph, gpu: &GpuContext) {
    let phase = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(MIE_PHASE_LUT.name()),
        size: wgpu::Extent3d { width: MIE_PHASE_TABLE_SIZE as u32, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    graph.import_texture(MIE_PHASE_LUT, phase);
    for (id, size, layers, format) in [
        (TRANSMITTANCE_LUT, TRANSMITTANCE_SIZE, 1, TRANSMITTANCE_FORMAT),
        (MULTISCATTER_LUT, MULTISCATTER_SIZE, MULTISCATTER_LAYERS, MULTISCATTER_FORMAT),
    ] {
        let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(id.name()),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: layers },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(id, t);
    }
}

/// A 2D-array view of a layered LUT (`atmosphere.multiscatter_lut`, `atmosphere.sky_view_lut`).
pub fn array_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

/// Bilinear clamp-to-edge sampler for the LUTs (what consuming passes use).
pub fn lut_sampler(gpu: &GpuContext) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("atmosphere.lut_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

fn compute_pipeline(gpu: &GpuContext, module: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub struct LutPass {
    state: SharedLutState,
    uniform: wgpu::Buffer,
    multiscatter_uniform: wgpu::Buffer,
    transmittance: wgpu::ComputePipeline,
    multiscatter: wgpu::ComputePipeline,
    sampler: wgpu::Sampler,
    /// (first, last) flags of each multiple-scattering pass.
    pass_flags: [wgpu::Buffer; 1 + MULTISCATTER_REFINES as usize],
    /// Outputs of all passes but the last, in turn: psi, d psi / d albedo and the sky's
    /// irradiance, times 8192.
    scratch: [wgpu::TextureView; 2],
    bind: Option<(u64, wgpu::BindGroup, Vec<wgpu::BindGroup>)>,
    built: Option<(u64, u64)>, // (params hash, graph generation)
    multiscatter_built: Option<(u64, u64)>,
    /// Next multiple-scattering pass of a rebuild spread over frames.
    next_pass: Option<usize>,
}

impl LutPass {
    pub fn new(gpu: &GpuContext, state: SharedLutState) -> Self {
        let module = gpu.shader_module("atmosphere.lut", spirv::LUT);
        let pass_flags = std::array::from_fn(|i| {
            wgpu::util::DeviceExt::create_buffer_init(&gpu.device, &wgpu::util::BufferInitDescriptor {
                label: Some("atmosphere.lut.pass_flags"),
                contents: bytemuck::cast_slice(&[(i == 0) as u32, (i == MULTISCATTER_REFINES as usize) as u32, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        let scratch = std::array::from_fn(|_| {
            let [width, height] = MULTISCATTER_SIZE;
            array_view(&gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("atmosphere.lut.multiscatter_scratch"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 3 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MULTISCATTER_FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }))
        });
        let uniform = |label| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<AtmosphereGpu>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            state,
            uniform: uniform("atmosphere.params"),
            multiscatter_uniform: uniform("atmosphere.lut.multiscatter_params"),
            transmittance: compute_pipeline(gpu, &module, "transmittance_main"),
            multiscatter: compute_pipeline(gpu, &module, "multiscatter_main"),
            sampler: lut_sampler(gpu),
            bind: None,
            pass_flags,
            scratch,
            built: None,
            multiscatter_built: None,
            next_pass: None,
        }
    }
}

impl Pass for LutPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[], writes: WRITES, max_dispatches: 2 + MULTISCATTER_REFINES }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let mut st = self.state.lock().unwrap();
        let started = self.multiscatter_built.is_some_and(|b| b.1 == ctx.generation);
        if let Some(i) = self.next_pass.take()
            && started
            && !st.force
        {
            // Newer air waits until this table is done.
            if i + 1 < self.pass_flags.len() {
                self.next_pass = Some(i + 1);
            } else {
                st.recomputes += 1;
            }
            drop(st);
            let mut c = ctx.compute();
            c.set_pipeline(&self.multiscatter);
            c.set_bind_group(0, &self.bind.as_ref().unwrap().2[i], &[]);
            c.dispatch_workgroups(MULTISCATTER_SIZE[0], MULTISCATTER_SIZE[1], 1);
            return;
        }
        let key = (st.params.hash(), ctx.generation);
        if self.built == Some(key) && !st.force {
            return;
        }
        let ms_params = multiscatter_params(&st.params);
        let ms_key = (ms_params.hash(), ctx.generation);
        let ms_stale = self.multiscatter_built != Some(ms_key) || st.force;
        let spread = st.spread && started && !st.force;
        st.force = false;
        st.recomputes += 1;
        let gpu_params = AtmosphereGpu::new(&st.params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS);
        let phase_values = st.params.mie_phase_values();
        drop(st);
        ctx.gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&gpu_params));
        let ms_gpu = AtmosphereGpu::new(&ms_params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS);
        ctx.gpu.queue.write_buffer(&self.multiscatter_uniform, 0, bytemuck::bytes_of(&ms_gpu));
        let phase: Vec<u16> =
            phase_values.iter().flat_map(|v| [v[0], v[1], v[2], 1.0]).map(f32_to_f16).collect();
        ctx.gpu.queue.write_texture(
            ctx.resources.texture(MIE_PHASE_LUT).as_image_copy(),
            bytemuck::cast_slice(&phase),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MIE_PHASE_TABLE_SIZE as u32 * 8), rows_per_image: None },
            wgpu::Extent3d { width: MIE_PHASE_TABLE_SIZE as u32, height: 1, depth_or_array_layers: 1 },
        );
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let dev = &ctx.gpu.device;
            let ms_view = array_view(ctx.resources.texture(MULTISCATTER_LUT));
            let t = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere.lut.transmittance"),
                layout: &self.transmittance.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(ctx.resources.view(TRANSMITTANCE_LUT)),
                    },
                ],
            });
            let m = (0..self.pass_flags.len())
                .map(|i| {
                    let out = if i + 1 == self.pass_flags.len() { &ms_view } else { &self.scratch[i % 2] };
                    dev.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("atmosphere.lut.multiscatter"),
                        layout: &self.multiscatter.get_bind_group_layout(0),
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: self.multiscatter_uniform.as_entire_binding() },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(ctx.resources.view(TRANSMITTANCE_LUT)),
                            },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(out) },
                            // The aerosol phase for the first scattering (atmosphere-0009), uploaded
                            // above in this same recompute.
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: wgpu::BindingResource::TextureView(ctx.resources.view(MIE_PHASE_LUT)),
                            },
                            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.scratch[(i + 1) % 2]) },
                            wgpu::BindGroupEntry { binding: 7, resource: self.pass_flags[i].as_entire_binding() },
                        ],
                    })
                })
                .collect();
            self.bind = Some((ctx.generation, t, m));
        }
        let (_, bt, bm) = self.bind.as_ref().unwrap();
        let mut c = ctx.compute();
        c.set_pipeline(&self.transmittance);
        c.set_bind_group(0, bt, &[]);
        c.dispatch_workgroups(TRANSMITTANCE_SIZE[0].div_ceil(8), TRANSMITTANCE_SIZE[1].div_ceil(8), 1);
        if ms_stale {
            c.set_pipeline(&self.multiscatter);
            for b in &bm[..if spread { 1 } else { bm.len() }] {
                c.set_bind_group(0, b, &[]);
                c.dispatch_workgroups(MULTISCATTER_SIZE[0], MULTISCATTER_SIZE[1], 1);
            }
            self.next_pass = spread.then_some(1);
        }
        self.built = Some(key);
        self.multiscatter_built = Some(ms_key);
    }
}

// ---------------------------------------------------------------- test and bench helpers

/// f32 to IEEE 754 half, round to nearest even (normal and subnormal range; overflow to
/// infinity).
pub fn f32_to_f16(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let a = f32::from_bits(b & 0x7fff_ffff);
    if a.is_nan() {
        return sign | 0x7e00;
    }
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    if a < 6.103_515_6e-5 {
        // Subnormal: quantum 2^-24.
        return sign | (a * 16_777_216.0).round_ties_even() as u16;
    }
    let m = b & 0x7fff_ffff;
    let rounded = m + 0x0fff + ((m >> 13) & 1);
    sign | (((rounded >> 13) - (112 << 10)) as u16)
}

/// IEEE 754 half to f32.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match exp {
        0 if man == 0 => sign,
        0 => {
            // Subnormal: value = man * 2^-24.
            let v = man as f32 * (1.0 / 16_777_216.0);
            return if sign != 0 { -v } else { v };
        }
        31 => sign | 0x7f80_0000 | (man << 13),
        _ => sign | ((exp + 112) << 23) | (man << 13),
    };
    f32::from_bits(bits)
}

/// Reads layer 0 of an `Rgba16Float` or `Rgba32Float` texture back to the CPU (blocks).
/// Values are returned as stored (the transmittance LUT holds ln(optical depth)).
pub fn read_lut(gpu: &GpuContext, texture: &wgpu::Texture) -> Lut2 {
    read_lut_layer(gpu, texture, 0)
}

/// Like [`read_lut`], for one layer of an array texture.
pub fn read_lut_layer(gpu: &GpuContext, texture: &wgpu::Texture, layer: u32) -> Lut2 {
    let (w, h) = (texture.width(), texture.height());
    let texel = match texture.format() {
        wgpu::TextureFormat::Rgba16Float => 8,
        wgpu::TextureFormat::Rgba32Float => 16,
        f => panic!("read_lut: unsupported format {f:?}"),
    };
    let row = (w * texel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("atmosphere.lut.readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, ..texture.as_image_copy() },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let bytes = buf.slice(..).get_mapped_range().unwrap().to_vec();
    let mut data = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let o = (y * row + x * texel) as usize;
            let c = |k: usize| {
                if texel == 8 {
                    f16_to_f32(u16::from_le_bytes([bytes[o + 2 * k], bytes[o + 2 * k + 1]]))
                } else {
                    f32::from_le_bytes(bytes[o + 4 * k..o + 4 * k + 4].try_into().unwrap())
                }
            };
            data.push([c(0), c(1), c(2), c(3)]);
        }
    }
    Lut2 { width: w as usize, height: h as usize, data }
}

/// One layer of `atmosphere.multiscatter_lut` as the factor itself (blocks).
pub fn read_multiscatter(gpu: &GpuContext, texture: &wgpu::Texture, layer: u32) -> Lut2 {
    let mut lut = read_lut_layer(gpu, texture, layer);
    for t in &mut lut.data {
        *t = [t[0] / MULTISCATTER_SCALE, t[1] / MULTISCATTER_SCALE, t[2] / MULTISCATTER_SCALE, t[3]];
    }
    lut
}

/// Samples the transmittance LUT on the GPU with the shared shader function at
/// `queries` = (height above the ground in km, mu), as a consuming pass would (blocks).
pub fn probe_transmittance(gpu: &GpuContext, lut: &wgpu::Texture, params: &AtmosphereParams, queries: &[[f32; 2]]) -> Vec<[f32; 4]> {
    use wgpu::util::DeviceExt;
    let dev = &gpu.device;
    let module = gpu.shader_module("atmosphere.probe", spirv::PROBE);
    let pipe = compute_pipeline(gpu, &module, "probe_transmittance_main");
    let uni = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(&AtmosphereGpu::new(params, TRANSMITTANCE_STEPS, MULTISCATTER_STEPS)),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let q = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(queries),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = (queries.len() * 16) as u64;
    let out = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let view = lut.create_view(&Default::default());
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uni.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 3, resource: q.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups((queries.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    dev.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let v: Vec<[f32; 4]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
    v
}
