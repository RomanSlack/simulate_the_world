//! Demo HDR scene for the observer pair images: a sky gradient, Sun and Moon discs,
//! stars and a Lambertian ground, in absolute units, at eight moments from afternoon
//! to a moonless night. This is a stand-in until `atmosphere` and `celestial` run on
//! the GPU; its luminances are order-of-magnitude values built from twilight
//! illuminance tables (Schlyter, "Radiometry and photometry in astronomy": 759 lx at
//! sunset, 3.41 lx at -6 deg, 0.008 lx at -12 deg, 0.00065 lx at -18 deg, 0.267 lx
//! full Moon overhead, 0.002 lx starlight plus airglow) and the celestial README.

use std::sync::Arc;

use stw_render_core::{GpuContext, Pass, PassContext, PassDesc, PassKind};

use crate::pass::{COLOR_HDR, GlareSource, ViewParams};
use crate::photometry::{KM_PHOTOPIC, luminance, planck, rec709, spectrum};

/// SPIR-V of `shaders/demo_sky.slang`.
pub const DEMO_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/demo_sky.spv"));

/// One moment of the day, all luminances in cd/m^2.
#[derive(Clone, Debug)]
pub struct Moment {
    pub label: &'static str,
    pub sun_el_deg: f64,
    /// Sun disc luminance as seen through the air (0 when below the horizon).
    pub sun_disc: f64,
    pub sun_cct: f64,
    pub moon_el_deg: f64,
    pub moon_disc: f64,
    pub zenith: f64,
    pub horizon: f64,
    /// Extra horizon luminance towards the Sun.
    pub glow: f64,
    pub glow_cct: f64,
    /// Horizontal illuminance on the ground, lux.
    pub ground_lux: f64,
    pub stars: bool,
}

/// Ground reflectance (dry grass and soil, grey-brown).
pub const GROUND_ALBEDO: [f64; 3] = [0.17, 0.15, 0.11];
/// Sun and Moon angular radius, rad (0.267 and 0.259 deg).
pub const SUN_RADIUS: f64 = 0.004_66;
pub const MOON_RADIUS: f64 = 0.004_52;

pub fn moments() -> Vec<Moment> {
    let m = |label, sun_el_deg, sun_disc, sun_cct, zenith, horizon, glow, glow_cct, ground_lux| Moment {
        label,
        sun_el_deg,
        sun_disc,
        sun_cct,
        moon_el_deg: -30.0,
        moon_disc: 0.0,
        zenith,
        horizon,
        glow,
        glow_cct,
        ground_lux,
        stars: true,
    };
    vec![
        m("sun +30 deg", 30.0, 1.2e9, 5300.0, 4000.0, 9000.0, 2000.0, 5500.0, 70_000.0),
        m("sun +5 deg", 5.0, 1.5e8, 3500.0, 1500.0, 3000.0, 6000.0, 3500.0, 8_000.0),
        m("sunset 0 deg", 0.0, 3e6, 2300.0, 250.0, 300.0, 1500.0, 2400.0, 760.0),
        m("civil twilight -4 deg", -4.0, 0.0, 0.0, 12.0, 15.0, 50.0, 2300.0, 25.0),
        m("nautical twilight -9 deg", -9.0, 0.0, 0.0, 0.06, 0.08, 0.2, 2500.0, 0.15),
        m("astronomical twilight -15 deg", -15.0, 0.0, 0.0, 6e-4, 9e-4, 1.2e-3, 3000.0, 0.002),
        Moment { moon_el_deg: 25.0, moon_disc: 2500.0, ..m("night, full Moon at 25 deg", -30.0, 0.0, 0.0, 4e-3, 6e-3, 0.0, 4000.0, 0.11) },
        m("moonless night", -30.0, 0.0, 0.0, 1.7e-4, 3e-4, 0.0, 4000.0, 0.002),
    ]
}

/// Linear Rec.709 radiance (W m^-2 sr^-1) of luminance `l` with the colour of a
/// blackbody at `cct` (or of Rayleigh-scattered sunlight when `cct` is 0).
pub fn radiance(l: f64, cct: f64) -> [f64; 3] {
    let s = if cct > 0.0 { spectrum(|x| planck(cct, x)) } else { spectrum(|x| planck(5778.0, x) * (550.0 / x).powi(4)) };
    let c = rec709(&s);
    let k = l / luminance(c);
    [c[0] * k, c[1] * k, c[2] * k]
}

fn dir(az_deg: f64, el_deg: f64) -> [f64; 3] {
    let (a, e) = (az_deg.to_radians(), el_deg.to_radians());
    [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
}

/// Sun azimuth used by the demo (local frame, x east, y north): due west.
pub const SUN_AZ: f64 = 180.0;

/// Camera looking 15 deg left of the Sun's azimuth, pitched up 12 deg, 45 deg vertical FOV.
pub fn demo_view(m: &Moment) -> ViewParams {
    let az = if m.moon_disc > 0.0 { SUN_AZ - 150.0 } else { SUN_AZ - 15.0 };
    let pitch: f64 = 12.0;
    let fwd = dir(az, pitch);
    let right = {
        let a = (az - 90.0).to_radians();
        [a.cos(), a.sin(), 0.0]
    };
    // up = right x fwd
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];
    ViewParams { forward: fwd, right, up, fov_y_deg: 45.0 }
}

pub fn sun_dir(m: &Moment) -> [f64; 3] {
    dir(SUN_AZ, m.sun_el_deg)
}
pub fn moon_dir(m: &Moment) -> [f64; 3] {
    dir(SUN_AZ - 160.0, m.moon_el_deg)
}

/// Glare sources (Sun and Moon discs above the horizon) for the eye observer.
pub fn glare_sources(m: &Moment) -> Vec<GlareSource> {
    let mut v = Vec::new();
    let omega = |r: f64| std::f64::consts::PI * r * r;
    if m.sun_disc > 0.0 && m.sun_el_deg > -0.3 {
        let frac = if m.sun_el_deg < 0.27 { 0.5 } else { 1.0 };
        let c = radiance(1.0, m.sun_cct);
        v.push(GlareSource { dir: sun_dir(m), illuminance_lux: m.sun_disc * omega(SUN_RADIUS) * frac, rgb: c });
    }
    if m.moon_disc > 0.0 && m.moon_el_deg > 0.0 {
        v.push(GlareSource { dir: moon_dir(m), illuminance_lux: m.moon_disc * omega(MOON_RADIUS), rgb: radiance(1.0, 4100.0) });
    }
    v
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct DemoParams {
    dims: [u32; 4],
    view: [f32; 4],
    fwd: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    sun_dir: [f32; 4],
    sun_rad: [f32; 4],
    moon_dir: [f32; 4],
    moon_rad: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    glow: [f32; 4],
    aureole: [f32; 4],
    ground: [f32; 4],
    stars: [f32; 4],
}

fn v4(v: [f64; 3], w: f64) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, w as f32]
}

/// Compute pass `demo.sky` writing `color.hdr`.
pub struct DemoSkyPass {
    pipeline: wgpu::ComputePipeline,
    uniforms: Arc<wgpu::Buffer>,
    bind: Option<(u64, wgpu::BindGroup)>,
    width: u32,
    height: u32,
}

impl DemoSkyPass {
    pub fn new(gpu: &GpuContext, width: u32, height: u32) -> (Self, Arc<wgpu::Buffer>) {
        let m = gpu.shader_module("demo_sky", DEMO_SPV);
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("demo.sky"),
            layout: None,
            module: &m,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = Arc::new(gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("demo.sky.params"),
            size: std::mem::size_of::<DemoParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        (Self { pipeline, uniforms: uniforms.clone(), bind: None, width, height }, uniforms)
    }

    /// Writes the scene parameters for moment `m` with the frame's `pre_exposure`.
    pub fn write(gpu: &GpuContext, buf: &wgpu::Buffer, m: &Moment, view: &ViewParams, pre_exposure: f64, w: u32, h: u32) {
        let tan_half = (0.5 * view.fov_y_deg.to_radians()).tan();
        let px_rad = view.fov_y_deg.to_radians() / h as f64;
        let omega_px = px_rad * px_rad;
        let ground: [f64; 3] = std::array::from_fn(|k| GROUND_ALBEDO[k] * m.ground_lux / std::f64::consts::PI / KM_PHOTOPIC);
        let p = DemoParams {
            dims: [w, h, 0, 0],
            view: [tan_half as f32, (w as f64 / h as f64) as f32, pre_exposure as f32, 0.0],
            fwd: v4(view.forward, 0.0),
            right: v4(view.right, 0.0),
            up: v4(view.up, 0.0),
            sun_dir: v4(sun_dir(m), SUN_RADIUS),
            sun_rad: v4(if m.sun_disc > 0.0 { radiance(m.sun_disc, m.sun_cct) } else { [0.0; 3] }, 0.0),
            moon_dir: v4(moon_dir(m), MOON_RADIUS),
            moon_rad: v4(if m.moon_disc > 0.0 { radiance(m.moon_disc, 4100.0) } else { [0.0; 3] }, 0.0),
            zenith: v4(radiance(m.zenith, 0.0), 0.0),
            horizon: v4(radiance(m.horizon, 9000.0), 0.0),
            glow: v4(if m.glow > 0.0 { radiance(m.glow, m.glow_cct) } else { [0.0; 3] }, 0.6),
            aureole: v4(if m.sun_disc > 0.0 { radiance(m.zenith * 2.0, 6000.0) } else { [0.0; 3] }, 0.08),
            ground: v4(ground, 0.0),
            // Radiance per channel of a V = 0 star (2.54e-6 lx) spread over one pixel.
            stars: [if m.stars { (2.54e-6 / omega_px / KM_PHOTOPIC) as f32 } else { 0.0 }, omega_px as f32, 0.0, 0.0],
        };
        gpu.queue.write_buffer(buf, 0, bytemuck::bytes_of(&p));
    }
}

impl Pass for DemoSkyPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "demo.sky", kind: PassKind::Compute, reads: &[], writes: &[COLOR_HDR], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("demo.sky"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(ctx.resources.view(COLOR_HDR)) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(self.width.div_ceil(8), self.height.div_ceil(8), 1);
    }
}

/// Creates `color.hdr` (`Rgba16Float`) for standalone use (tests and the demo; in the
/// engine render-core owns it).
pub fn create_color_hdr(gpu: &GpuContext, w: u32, h: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(COLOR_HDR.name()),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Reads `color.display` back as tightly packed RGBA8 rows (tools and tests only).
pub fn read_display(gpu: &GpuContext, tex: &wgpu::Texture) -> Vec<u8> {
    let (w, h) = (tex.width(), tex.height());
    let row = (w * 4).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("display readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        tex.size(),
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let s = (y * row) as usize;
        out.extend_from_slice(&data[s..s + (w * 4) as usize]);
    }
    out
}
