//! `snow_ice.cover`: one compute pass after the terrain bridge (reads `vis.depth`) that
//! writes `snow_ice.surface` (Rgba16Float, render size): rgb = cover x snow albedo x
//! terrain's Lambert weights (terrain shade units, no sun visibility), a = cover. The
//! material resolve mixes it over terrain's shade and applies `light.sun_vis` to both.

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::field::SnowField;
use crate::{INTERCEPT_DAYS, RELIEF_A_M, RELIEF_H, RELIEF_LATTICE_OFFSET, RELIEF_W_MAX, ALBEDO_AGED, ALBEDO_FRESH, AGE_TAU_DAYS, GNOISE3_RMS, NORMAL_SPAN_PX, Octaves, SHED, SLOPE_FULL_DEG, SLOPE_START_DEG, THRESHOLD_HALF_WIDTH};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/snow.spv"));
pub const PASS_NAME: &str = "snow_ice.cover";
/// Published output (README "Outputs").
pub const SURFACE: ResourceId = ResourceId::Shared("snow_ice.surface");
/// ADR 0038: per-pixel snow albedo inputs for the stand and grass (r ground cover before
/// canopy hiding, g snow albedo green, b depth / 4 m, a fresh-interception share).
pub const GROUND: ResourceId = ResourceId::Shared("snow_ice.ground");
pub const MAX_OCT: usize = 12;
/// Blend from the IMS global field into the region field over this many degrees inside the box.
pub const EDGE_DEG: f32 = 0.1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SnowFrame {
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    cam_units: [i32; 4],
    cam_frac: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    region: [f32; 4],
    region_size: [f32; 4],
    global: [f32; 4],
    alb_fresh: [f32; 4],
    alb_aged: [f32; 4],
    shape: [f32; 4],
    misc: [f32; 4],
    oct: [[u32; 4]; MAX_OCT],
    off: [[u32; 4]; MAX_OCT],
    relief: [f32; 4],
    relief_off: [i32; 4],
}

/// Per-frame inputs (all from the app's existing per-frame state).
#[derive(Clone, Copy, Debug)]
pub struct SnowFrameInput {
    pub camera_ecef: DVec3,
    /// Camera-relative clip to position (the resolve's matrix).
    pub inv_view_proj: Mat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights (the resolve's `sun_w`, `sky_w`).
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Sub-data cover detail (false: the measured field only, for A/B).
    pub detail: bool,
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    region: wgpu::TextureView,
    global: wgpu::TextureView,
    sampler: wgpu::Sampler,
    width: u32,
    height: u32,
}

pub struct SnowIce {
    shared: Rc<Shared>,
    pub field: SnowField,
    octaves: Octaves,
}

/// Area-mean mip chain of an image with `ch` u8 channels, wgpu sizes (max(1, w >> k));
/// on odd sizes the last texel of a row or column also averages the third child, so every
/// source texel is counted once.
fn mips(w: usize, h: usize, ch: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let span = |i: usize, n: usize, pn: usize| {
            let lo = (2 * i).min(pn - 1);
            let hi = if i + 1 == n { pn } else { (2 * i + 2).min(pn) };
            lo..hi
        };
        let mut v = vec![0u8; nw * nh * ch];
        for j in 0..nh {
            for i in 0..nw {
                for c in 0..ch {
                    let (mut s, mut n) = (0u32, 0u32);
                    for y in span(j, nh, ph) {
                        for x in span(i, nw, pw) {
                            s += p[(y * pw + x) * ch + c] as u32;
                            n += 1;
                        }
                    }
                    v[(j * nw + i) * ch + c] = ((s + n / 2) / n) as u8;
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

fn upload(gpu: &GpuContext, label: &str, format: wgpu::TextureFormat, ch: usize, levels: &[(usize, usize, Vec<u8>)]) -> wgpu::TextureView {
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: levels[0].0 as u32, height: levels[0].1 as u32, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (mip, (w, h, data)) in levels.iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * ch) as u32), rows_per_image: Some(*h as u32) },
            wgpu::Extent3d { width: *w as u32, height: *h as u32, depth_or_array_layers: 1 },
        );
    }
    t.create_view(&Default::default())
}

impl SnowIce {
    /// Uploads the field (region RGBA8 and global R8 with area-mean mips, about 18 MB),
    /// imports `snow_ice.surface` and adds the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: SnowField) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("snow_ice", SPIRV);
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            module: &module,
            entry_point: Some("snow_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("snow_ice.frame"),
            size: std::mem::size_of::<SnowFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let flat: Vec<u8> = field.region.iter().flatten().copied().collect();
        let region = upload(gpu, "snow_ice.region", wgpu::TextureFormat::Rgba8Unorm, 4, &mips(field.width, field.height, 4, &flat));
        let global = upload(gpu, "snow_ice.global", wgpu::TextureFormat::R8Unorm, 1, &mips(SnowField::GLOBAL_W, SnowField::GLOBAL_H, 1, &field.global));
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("snow_ice.linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let out = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(SURFACE.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(SURFACE, out);
        let ground = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(GROUND.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(GROUND, ground);
        let shared = Rc::new(Shared { pipeline, uniforms, region, global, sampler, width, height });
        graph.add_pass(Box::new(SnowPass { shared: shared.clone(), bind: None }));
        SnowIce { shared, field, octaves: Octaves::new() }
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &SnowFrameInput) {
        let mut u = SnowFrame::zeroed();
        u.inv_view_proj = f.inv_view_proj.to_cols_array_2d();
        let c = f.camera_ecef;
        u.camera = [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32];
        let units = c * 256.0;
        let fl = units.floor();
        u.cam_units = [fl.x as i32, fl.y as i32, fl.z as i32, 0];
        let fr = units - fl;
        u.cam_frac = [fr.x as f32, fr.y as f32, fr.z as f32, f.detail as u32 as f32];
        u.sun = [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, 0.0];
        u.sun_w = [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0];
        u.sky_w = [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0];
        let [s, n, w, e] = self.field.box_deg;
        u.region = [n as f32, w as f32, (1.0 / self.field.res_deg) as f32, EDGE_DEG];
        u.region_size = [self.field.width as f32, self.field.height as f32, s as f32, e as f32];
        u.global = [90.0, -180.0, 20.0, 0.0];
        u.alb_fresh = [ALBEDO_FRESH[0], ALBEDO_FRESH[1], ALBEDO_FRESH[2], AGE_TAU_DAYS];
        u.alb_aged = [ALBEDO_AGED[0], ALBEDO_AGED[1], ALBEDO_AGED[2], 1.0 / GNOISE3_RMS];
        u.shape = [THRESHOLD_HALF_WIDTH, SHED, SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos()];
        let o = &self.octaves;
        let cell_m = (self.field.res_deg * 111_195.0) as f32;
        u.misc = [NORMAL_SPAN_PX, cell_m, 0.05 * 111_195.0, o.w.len().min(MAX_OCT) as f32];
        for i in 0..o.w.len().min(MAX_OCT) {
            let sd = &o.seed[i];
            u.oct[i] = [sd.s[0], sd.s[1], sd.s[2], o.w[i]];
            u.off[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], o.amp[i].to_bits()];
        }
        // STW_SNOW_RELIEF scales the micro-relief amplitude (A/B; 0 turns it off).
        let k = std::env::var("STW_SNOW_RELIEF").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
        u.relief = [RELIEF_A_M * k, RELIEF_H, RELIEF_W_MAX as f32, INTERCEPT_DAYS];
        u.relief_off = RELIEF_LATTICE_OFFSET;
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
    }
}

struct SnowPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for SnowPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[VIS_DEPTH], writes: &[SURFACE, GROUND], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sh.region) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&sh.global) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(r.view(SURFACE)) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(r.view(GROUND)) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips_keep_the_mean() {
        let (w, h) = (5usize, 3usize);
        let base: Vec<u8> = (0..w * h).map(|i| (i * 17 % 256) as u8).collect();
        let m = mips(w, h, 1, &base);
        assert_eq!(m.len(), 3); // 5x3, 2x1, 1x1 (wgpu: floor(log2 5) + 1)
        assert_eq!((m[1].0, m[1].1), (2, 1));
        // A uniform image stays uniform at every level (no edge texel dropped or doubled).
        for (_, _, v) in mips(7, 5, 2, &[77u8; 70]) {
            assert!(v.iter().all(|&x| x == 77));
        }
        assert_eq!(mips(540, 480, 4, &vec![0; 540 * 480 * 4]).len(), 10);
        assert_eq!(mips(7200, 1800, 1, &vec![0; 7200 * 1800]).len(), 13);
    }
}
