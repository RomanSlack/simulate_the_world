//! Spike S9: one cloud density function and one footprint-limited ray marcher
//! from 10,000 km orbit to inside a cumulus and to the ground looking up.
//!
//! Modes (output under ../../out/s9):
//!   bench [--quick] [--tag t] [--reps n]   per-frame GPU timings along the path (run under tools/gpu-lock)
//!   video                                  full path, stills for the contact sheet, mp4 (every 2nd frame)
//!   flicker                                temporal vs converged vs no-reuse along the cloud segments
//!   slab                                   CPU Monte Carlo slab vs the marcher's lighting model
//!   coverage                               cloud fraction per 0.25 deg cell vs the snapshot cover
//!   at <frame>                             one still of the path
//! Options: --nfar N (64) --nnear N (24) --light N (6) --half (march at half res, default) --quarter
mod noise;
mod slab;

use glam::DVec3;
use noise::{Field, R_EARTH};
use std::io::Write;
use std::path::PathBuf;

const FOV_Y_DEG: f64 = 60.0;
const DT: f64 = 0.01;
const SEED: u32 = 0x5339;
const TARGET: (f64, f64) = (40.6, -111.7);
pub const SEGS: [&str; 6] = ["A orbit dive 10,000->400 km", "B limb at 400 km", "C descent k=0.46 400 km->3 km", "D in cloud 447 m/s", "E in cloud 13.4 km/s", "F ground looking up"];
pub const BUDGET: [f64; 6] = [1.5, 1.5, 1.5, 1.5, 1.5, 0.6];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uni {
    right: [f32; 4],
    up: [f32; 4],
    fwd: [f32; 4],
    pright: [f32; 4],
    pup: [f32; 4],
    pfwd: [f32; 4],
    cam: [f32; 4],
    zen: [f32; 4],
    sun: [f32; 4],
    pdelta: [f32; 4],
    view: [f32; 4],
    ctl: [f32; 4],
    res: [f32; 4],
    misc: [f32; 4],
    ms: [f32; 4],
    off: [[f32; 4]; 5],
    rot: [[f32; 4]; 15],
    thr: [[f32; 4]; 48],
    means: [f32; 4],
}

// ---- camera path ----------------------------------------------------------------

#[derive(Clone, Copy)]
struct Cam {
    pos: DVec3,
    right: DVec3,
    up: DVec3,
    fwd: DVec3,
    speed: f64,
    seg: usize,
    cut: bool,
}

fn enu(u: DVec3) -> (DVec3, DVec3) {
    let east = DVec3::Z.cross(u).normalize();
    let north = u.cross(east);
    (east, north)
}

fn orient(pos: DVec3, heading_deg: f64, pitch_deg: f64) -> (DVec3, DVec3, DVec3) {
    let up = pos.normalize();
    let (e, n) = enu(up);
    let (h, p) = (heading_deg.to_radians(), pitch_deg.to_radians());
    let fwd = (p.cos() * (h.cos() * n + h.sin() * e) + p.sin() * up).normalize();
    let right = (h.cos() * e - h.sin() * n).normalize();
    let cup = right.cross(fwd);
    (right, cup, fwd)
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Move along the great circle from unit u in local direction heading by arc s (m at radius r).
fn travel(u: DVec3, heading_deg: f64, s: f64, r: f64) -> DVec3 {
    let (e, n) = enu(u);
    let h = heading_deg.to_radians();
    let d = h.cos() * n + h.sin() * e;
    let a = s / r;
    (u * a.cos() + d * a.sin()).normalize()
}

struct Path {
    cams: Vec<Cam>,
    target: DVec3,
    heading: f64,
}

fn build_path(field: &Field) -> Path {
    let (target, heading) = pick_target(field);
    let mut cams = Vec::new();
    let mk = |pos: DVec3, hd: f64, pitch: f64, speed: f64, seg: usize, cut: bool| {
        let (right, up, fwd) = orient(pos, hd, pitch);
        Cam { pos, right, up, fwd, speed, seg, cut }
    };
    let h_orbit = 280.0;
    // A: k = 0.46 /s from 10,000 km to 400 km, nadir over the cumulus field
    let na = (25f64.ln() / 0.46 / DT).round() as usize;
    for i in 0..na {
        let alt = 1e7 * (-0.46 * i as f64 * DT).exp();
        cams.push(mk(target * (R_EARTH + alt), h_orbit, -90.0, 0.46 * alt, 0, i == 0));
    }
    // B: hover at 400 km, pitch up from nadir to the limb (limb dip is 19.8 deg)
    for i in 0..400 {
        let p = -90.0 + 78.0 * smooth(0.0, 300.0, i as f64);
        cams.push(mk(target * (R_EARTH + 400e3), h_orbit, p, 0.0, 1, false));
    }
    // C: k = 0.46 /s from 400 km down the target column to 3 km (inside the cumulus)
    let nc = ((400e3f64 / 3e3).ln() / 0.46 / DT).round() as usize;
    for i in 0..=nc {
        let alt = 400e3 * (-0.46 * i as f64 * DT).exp();
        let p = -90.0 + 85.0 * smooth(30e3f64.ln(), 3e3f64.ln(), alt.ln());
        cams.push(mk(target * (R_EARTH + alt), heading, p, 0.46 * alt, 2, i == 0));
    }
    // D: 3 s level at 3 km, 447 m/s; E: 1 s at 13.4 km/s (R_max 4.47 /s at 3 km)
    let r = R_EARTH + 3000.0;
    let mut s = 0.0;
    for i in 0..400 {
        let (v, seg) = if i < 300 { (447.0, 3) } else { (13410.0, 4) };
        let u = travel(target, heading, s, r);
        // heading drifts on a great circle; recompute from the start direction
        cams.push(mk(u * r, heading, -5.0, v, seg, false));
        s += v * DT;
    }
    // F: valley floor (flat ground), 1.7 m, looking up and panning towards the sun
    for i in 0..300 {
        let hd = 200.0 + 60.0 * i as f64 / 299.0;
        cams.push(mk(target * (R_EARTH + 1.7), hd, 30.0, 0.0, 5, i == 0));
    }
    Path { cams, target, heading }
}

/// Pick the column near 40.6 N 111.7 W with the densest cloud at 3 km and the
/// heading with the most cloud along the 447 m/s leg (CPU density, full detail).
fn pick_target(field: &Field) -> (DVec3, f64) {
    let mut best = (f64::MIN, DVec3::ZERO);
    for a in -25..=25 {
        for b in -25..=25 {
            let u = noise::unit_from_latlon(TARGET.0 + a as f64 * 0.004, TARGET.1 + b as f64 * 0.005);
            let d3 = field.density(u * (R_EARTH + 3000.0)).0;
            if d3 < 0.3 {
                continue;
            }
            let tau: f64 = (0..30).map(|k| field.density(u * (R_EARTH + 2400.0 + k as f64 * 100.0)).0).sum();
            if tau > best.0 {
                best = (tau, u);
            }
        }
    }
    let u = best.1;
    let mut bh = (f64::MIN, 0.0);
    for k in 0..24 {
        let hd = k as f64 * 15.0;
        let m: f64 = (0..27).map(|i| field.density(travel(u, hd, i as f64 * 50.0, R_EARTH + 3000.0) * (R_EARTH + 3000.0)).0).sum();
        if m > bh.0 {
            bh = (m, hd);
        }
    }
    let lat = u.z.asin().to_degrees();
    let lon = u.y.atan2(u.x).to_degrees();
    eprintln!("target column {lat:.4} N {lon:.4} E, column sum {:.1}, heading {} (mean density on leg {:.2})", best.0, bh.1, bh.0 / 27.0);
    (u, bh.1)
}

// ---- GPU ------------------------------------------------------------------------------

struct Opts {
    nfar: f32,
    nnear: f32,
    light: f32,
    ms: [f32; 4],
    exposure: f32,
    alpha: f32,
    march_div: u32,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    w: u32,
    h: u32,
    mw: u32,
    mh: u32,
    ts_period: f64,
    ubuf: wgpu::Buffer,
    p_bg: wgpu::ComputePipeline,
    p_march: wgpu::ComputePipeline,
    p_recon: wgpu::ComputePipeline,
    p_comp: wgpu::ComputePipeline,
    bg_bg: wgpu::BindGroup,
    bg_march: wgpu::BindGroup,
    bg_recon: Vec<wgpu::BindGroup>, // index = write slot (0..4), reads the pair partner
    bg_comp: wgpu::BindGroup,
    out_tex: wgpu::Texture,
    qs: wgpu::QuerySet,
    ts_resolve: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    px_read: wgpu::Buffer,
    max_reps: u32,
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    heat_ub: wgpu::Buffer,
    heat_iters: std::cell::Cell<u32>,
    heat_ms: f64,
}

const HEAT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> b: array<f32>;
@group(0) @binding(1) var<uniform> it: vec4<u32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = b[id.x];
    for (var i = 0u; i < it.x; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    b[id.x] = x;
}
"#;

fn pass_src(name: &str) -> String {
    let all = include_str!("passes.wgsl");
    let mut out = String::from(include_str!("common.wgsl"));
    for part in all.split("//@pass ").skip(1) {
        let (head, body) = part.split_once('\n').unwrap();
        if head.trim() == name {
            out.push_str(body);
        }
    }
    out
}

/// Transmittance LUT of the clear-air stand-in: 256 (sqrt height) x 128 (mu), RGBA32F.
fn transmittance_lut() -> Vec<f32> {
    let (w, h) = (256usize, 128usize);
    let br = [5.802e-6, 13.558e-6, 33.1e-6];
    let mut out = vec![0f32; w * h * 4];
    for j in 0..h {
        for i in 0..w {
            let x = (i as f64 + 0.5) / w as f64;
            let alt = x * x * 100e3;
            let mu = ((j as f64 + 0.5) / h as f64) * 2.0 - 1.0;
            let r0 = R_EARTH + alt;
            // ground hit?
            let b = r0 * mu;
            let disc_g = b * b - (r0 * r0 - R_EARTH * R_EARTH);
            let o = 4 * (i + w * j);
            if mu < 0.0 && disc_g > 0.0 {
                continue;
            }
            let rt = R_EARTH + 100e3;
            let len = -b + (b * b - (r0 * r0 - rt * rt)).max(0.0).sqrt();
            let n = 400;
            let ds = len / n as f64;
            let mut tau = [0.0f64; 3];
            for k in 0..n {
                let s = (k as f64 + 0.5) * ds;
                let r = (r0 * r0 + 2.0 * r0 * mu * s + s * s).sqrt();
                let z = r - R_EARTH;
                for c in 0..3 {
                    tau[c] += (br[c] * (-z / 8000.0).exp() + 4.44e-6 * (-z / 1200.0).exp()) * ds;
                }
            }
            for c in 0..3 {
                out[o + c] = (-tau[c]).exp() as f32;
            }
            out[o + 3] = 1.0;
        }
    }
    out
}

impl Gpu {
    fn new(w: u32, h: u32, march_div: u32, field: &Field, max_reps: u32) -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        let info = adapter.get_info();
        eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("s9"),
            required_features: wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::FLOAT32_FILTERABLE,
            ..Default::default()
        }))
        .expect("device");
        let ts_period = queue.get_timestamp_period() as f64;
        let (mw, mh) = (w / march_div, h / march_div);

        let tex = |label: &str, dim: wgpu::TextureDimension, size: (u32, u32, u32), fmt: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: size.2 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: dim,
                format: fmt,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        use wgpu::TextureDimension::{D2, D3};
        use wgpu::TextureFormat as F;
        let tu = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let st = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING;
        let upload = |t: &wgpu::Texture, data: &[u8], bpr: u32, rows: u32, size: (u32, u32, u32)| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(rows) },
                wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: size.2 },
            );
        };
        let sn = field.shape.n as u32;
        let shape = tex("shape", D3, (sn, sn, sn), F::Rgba8Unorm, tu);
        upload(&shape, &field.shape.data, sn * 4, sn, (sn, sn, sn));
        let dn = field.detail.n as u32;
        let detail = tex("detail", D3, (dn, dn, dn), F::Rgba8Unorm, tu);
        upload(&detail, &field.detail.data, dn * 4, dn, (dn, dn, dn));
        let (ww, wh) = (noise::WX_W as u32, noise::WX_H as u32);
        let wx = tex("weather", D2, (ww, wh, 1), F::Rgba8Unorm, tu);
        upload(&wx, &field.wx, ww * 4, wh, (ww, wh, 1));
        let lut = tex("transmittance", D2, (256, 128, 1), F::Rgba32Float, tu);
        upload(&lut, bytemuck::cast_slice(&transmittance_lut()), 256 * 16, 128, (256, 128, 1));
        let far = tex("far", D2, (mw, mh, 1), F::Rgba16Float, st);
        let near = tex("near", D2, (mw, mh, 1), F::Rgba16Float, st);
        let dep = tex("depth", D2, (mw, mh, 1), F::Rg32Float, st);
        let hist: Vec<_> = (0..4).map(|_| tex("hist", D2, (mw, mh, 1), F::Rgba16Float, st)).collect();
        let rad = tex("radiance", D2, (mw, mh, 1), F::Rgba16Float, st);
        let bgt = tex("bg", D2, (w, h, 1), F::Rgba16Float, st);
        let out_tex = tex("out", D2, (w, h, 1), F::Rgba8Unorm, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let v = |t: &wgpu::Texture| t.create_view(&Default::default());
        let s_rep = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let s_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uni"),
            size: std::mem::size_of::<Uni>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        fn e(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource }
        }
        let pipe = |name: &str| {
            let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(pass_src(name).into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &sm,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let p_bg = pipe("bg");
        let p_march = pipe("march");
        let p_recon = pipe("reconstruct");
        let p_comp = pipe("composite");
        use wgpu::BindingResource as BR;
        let ub = || ubuf.as_entire_binding();
        let (shape_v, detail_v, wx_v, lut_v) = (v(&shape), v(&detail), v(&wx), v(&lut));
        let (far_v, near_v, dep_v, rad_v, bg_v, out_v) = (v(&far), v(&near), v(&dep), v(&rad), v(&bgt), v(&out_tex));
        let hist_v: Vec<_> = hist.iter().map(v).collect();
        let bg_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p_bg.get_bind_group_layout(0),
            entries: &[e(0, ub()), e(4, BR::TextureView(&lut_v)), e(6, BR::Sampler(&s_clamp)), e(10, BR::TextureView(&bg_v))],
        });
        let bg_march = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p_march.get_bind_group_layout(0),
            entries: &[
                e(0, ub()),
                e(1, BR::TextureView(&shape_v)),
                e(2, BR::TextureView(&detail_v)),
                e(3, BR::TextureView(&wx_v)),
                e(4, BR::TextureView(&lut_v)),
                e(5, BR::Sampler(&s_rep)),
                e(6, BR::Sampler(&s_clamp)),
                e(7, BR::TextureView(&far_v)),
                e(8, BR::TextureView(&near_v)),
                e(9, BR::TextureView(&dep_v)),
            ],
        });
        let bg_recon = (0..4)
            .map(|wi: usize| {
                let ri = wi ^ 1;
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &p_recon.get_bind_group_layout(0),
                    entries: &[
                        e(0, ub()),
                        e(4, BR::TextureView(&lut_v)),
                        e(6, BR::Sampler(&s_clamp)),
                        e(7, BR::TextureView(&far_v)),
                        e(8, BR::TextureView(&near_v)),
                        e(9, BR::TextureView(&dep_v)),
                        e(11, BR::TextureView(&hist_v[ri])),
                        e(12, BR::TextureView(&hist_v[wi])),
                        e(13, BR::TextureView(&rad_v)),
                    ],
                })
            })
            .collect();
        let bg_comp = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p_comp.get_bind_group_layout(0),
            entries: &[e(0, ub()), e(6, BR::Sampler(&s_clamp)), e(7, BR::TextureView(&rad_v)), e(8, BR::TextureView(&bg_v)), e(9, BR::TextureView(&out_v))],
        });
        let nq = 8 * max_reps + 2;
        let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("ts"), ty: wgpu::QueryType::Timestamp, count: nq });
        let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8 * nq as u64,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8 * nq as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let px_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (w * 4 * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heat_sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("heat"), source: wgpu::ShaderSource::Wgsl(HEAT_WGSL.into()) });
        let heat = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("heat"),
            layout: None,
            module: &heat_sm,
            entry_point: Some("heat"),
            compilation_options: Default::default(),
            cache: None,
        });
        let heat_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 65536 * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let heat_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &heat.get_bind_group_layout(0),
            entries: &[e(0, heat_buf.as_entire_binding()), e(1, heat_ub.as_entire_binding())],
        });
        Gpu {
            device,
            queue,
            w,
            h,
            mw,
            mh,
            ts_period,
            ubuf,
            p_bg,
            p_march,
            p_recon,
            p_comp,
            bg_bg,
            bg_march,
            bg_recon,
            bg_comp,
            out_tex,
            qs,
            ts_resolve,
            ts_read,
            px_read,
            max_reps,
            heat,
            heat_bg,
            heat_ub,
            heat_iters: std::cell::Cell::new(2000),
            heat_ms: 3.0,
        }
    }

    /// One frame: (heater) + reps x [bg, march, reconstruct, composite]. Every
    /// rep reads the same history slot and writes the same output slot, so
    /// repeating is side-effect free. Returns per-rep ms [bg, march, recon, comp].
    fn frame(&self, u: &Uni, write_slot: usize, reps: u32, capture: bool, heat: bool) -> (Vec<[f64; 4]>, Option<Vec<u8>>) {
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let reps = reps.min(self.max_reps);
        let hq = 8 * self.max_reps;
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters.get(), 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if heat {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(hq), end_of_pass_write_index: Some(hq + 1) }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        let (fx, fy) = (self.w.div_ceil(8), self.h.div_ceil(8));
        let (mx, my) = (self.mw.div_ceil(8), self.mh.div_ceil(8));
        for r in 0..reps {
            let passes: [(&wgpu::ComputePipeline, &wgpu::BindGroup, u32, u32, &str); 4] = [
                (&self.p_bg, &self.bg_bg, fx, fy, "bg"),
                (&self.p_march, &self.bg_march, mx, my, "clouds.march"),
                (&self.p_recon, &self.bg_recon[write_slot], mx, my, "clouds.reconstruct"),
                (&self.p_comp, &self.bg_comp, fx, fy, "clouds.composite"),
            ];
            for (k, (p, bg, x, y, label)) in passes.into_iter().enumerate() {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                        query_set: &self.qs,
                        beginning_of_pass_write_index: Some(8 * r + 2 * k as u32),
                        end_of_pass_write_index: Some(8 * r + 2 * k as u32 + 1),
                    }),
                });
                cp.set_pipeline(p);
                cp.set_bind_group(0, bg, &[]);
                cp.dispatch_workgroups(x, y, 1);
            }
        }
        let nq = 8 * self.max_reps + 2;
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &self.out_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.px_read,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 4), rows_per_image: None },
                },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            self.px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let ticks: Vec<u64> = {
            let m = self.ts_read.slice(..).get_mapped_range().unwrap();
            bytemuck::cast_slice::<u8, u64>(&m).to_vec()
        };
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        if heat && self.heat_ms > 0.0 {
            let hm = ms(ticks[hq as usize], ticks[hq as usize + 1]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        let times = (0..reps as usize)
            .map(|r| {
                let b = 8 * r;
                [ms(ticks[b], ticks[b + 1]), ms(ticks[b + 2], ticks[b + 3]), ms(ticks[b + 4], ticks[b + 5]), ms(ticks[b + 6], ticks[b + 7])]
            })
            .collect();
        let img = capture.then(|| {
            let d = self.px_read.slice(..).get_mapped_range().unwrap().to_vec();
            self.px_read.unmap();
            d
        });
        (times, img)
    }
}

// ---- uniforms ----------------------------------------------------------------------------

struct Ctx {
    field: Field,
    sun: DVec3,
    o: Opts,
}

fn v4(v: DVec3, w: f64) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, w as f32]
}

impl Ctx {
    /// mode 0 temporal, 1 accumulate (reference), 2 no history.
    fn uni(&self, gpu: &Gpu, cam: &Cam, prev: Option<&Cam>, frame: f64, mode: u32, accum: u32, dnear: f64, nfar: f32) -> Uni {
        let p = prev.unwrap_or(cam);
        let alt = cam.pos.length() - R_EARTH;
        let tanh = (FOV_Y_DEG.to_radians() * 0.5).tan();
        let mut off = [[0f32; 4]; 5];
        let mut rot = [[0f32; 4]; 15];
        for k in 0..5 {
            let r = noise::octave_rot(k);
            let q = r * cam.pos / noise::PERIODS[k];
            off[k] = [q.x.rem_euclid(1.0) as f32, q.y.rem_euclid(1.0) as f32, q.z.rem_euclid(1.0) as f32, noise::PERIODS[k] as f32];
            let rt = r.transpose(); // rows of r = columns of r^T
            for row in 0..3 {
                rot[3 * k + row] = v4(rt.col(row), 0.0);
            }
        }
        let mut thr = [[0f32; 4]; 48];
        for s in 0..3 {
            for i in 0..64 {
                let j = s * 64 + i;
                thr[j / 4][j % 4] = self.field.thr[s][i] as f32;
            }
        }
        let m = &self.field.means;
        Uni {
            right: v4(cam.right, 0.0),
            up: v4(cam.up, 0.0),
            fwd: v4(cam.fwd, 0.0),
            pright: v4(p.right, 0.0),
            pup: v4(p.up, 0.0),
            pfwd: v4(p.fwd, 0.0),
            cam: v4(cam.pos, cam.pos.length()),
            zen: v4(cam.pos.normalize(), alt),
            sun: v4(self.sun, 1.0),
            pdelta: v4(cam.pos - p.pos, if prev.is_some() { 1.0 } else { 0.0 }),
            view: [tanh as f32, gpu.w as f32 / gpu.h as f32, dnear as f32, frame as f32],
            ctl: [self.o.alpha, mode as f32, nfar, self.o.nnear],
            res: [gpu.mw as f32, gpu.mh as f32, gpu.w as f32, gpu.h as f32],
            misc: [self.o.exposure, accum as f32, (2.0 * tanh / gpu.mh as f64) as f32, self.o.light],
            ms: self.o.ms,
            off,
            rot,
            thr,
            means: [m[0] as f32, m[3] as f32, m[4] as f32, 0.0],
        }
    }
}

fn d_near(cam: &Cam) -> f64 {
    (50.0 * cam.speed * DT).clamp(0.0, 5000.0)
}

fn sun_dir(target: DVec3) -> DVec3 {
    // afternoon sun at the target: elevation 35 deg, azimuth 240 deg (WSW)
    let (e, n) = enu(target);
    let (el, az) = (35f64.to_radians(), 240f64.to_radians());
    (el.cos() * (az.cos() * n + az.sin() * e) + el.sin() * target).normalize()
}

// ---- helpers ------------------------------------------------------------------------------

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((s.len() - 1) as f64 * p).round() as usize]
}

fn save_png(path: &PathBuf, w: u32, h: u32, data: Vec<u8>) {
    image::save_buffer(path, &data, w, h, image::ExtendedColorType::Rgba8).unwrap();
}

fn luma(img: &[u8]) -> Vec<f32> {
    img.chunks_exact(4).map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).collect()
}

fn mad(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs() as f64).sum::<f64>() / a.len() as f64
}

fn load_field() -> Field {
    let t = now_ms();
    let f = Field::new(SEED);
    eprintln!("noise volumes + snapshot + thresholds: {:.1} s", (now_ms() - t) / 1e3);
    f
}

// ---- modes ----------------------------------------------------------------------------------

fn mode_bench(gpu: &Gpu, ctx: &Ctx, path: &Path, out: &PathBuf, tag: &str, reps: u32, stride: usize) {
    let mut jsonl = std::fs::File::create(out.join(format!("bench-{tag}.jsonl"))).unwrap();
    let mut slot = 0usize;
    let mut prev: Option<Cam> = None;
    let mut per_seg: Vec<Vec<f64>> = vec![Vec::new(); 6];
    // untimed warm-up on the first frame
    for _ in 0..30 {
        let u = ctx.uni(gpu, &path.cams[0], None, 0.0, 0, 0, 0.0, ctx.o.nfar);
        gpu.frame(&u, 0, 1, false, true);
    }
    for (i, cam) in path.cams.iter().enumerate().step_by(stride) {
        let pv = if cam.cut || stride > 1 { None } else { prev.as_ref() };
        let u = ctx.uni(gpu, cam, pv, i as f64, 0, 0, d_near(cam), ctx.o.nfar);
        let (times, _) = gpu.frame(&u, slot, reps, false, true);
        slot ^= 1;
        prev = Some(*cam);
        let col = |k: usize| {
            let v: Vec<f64> = times.iter().map(|t| t[k]).collect();
            pct(&v, 0.5)
        };
        let clouds_reps: Vec<f64> = times.iter().map(|t| t[1] + t[2] + t[3]).collect();
        let clouds = pct(&clouds_reps, 0.5);
        per_seg[cam.seg].push(clouds);
        let alt = cam.pos.length() - R_EARTH;
        let rec = serde_json::json!({
            "frame": i, "seg": cam.seg, "alt_m": alt, "speed": cam.speed, "d_near": d_near(cam),
            "bg_ms": col(0), "march_ms": col(1), "recon_ms": col(2), "comp_ms": col(3),
            "clouds_ms": clouds, "clouds_ms_rep0": clouds_reps[0], "clouds_ms_min": clouds_reps.iter().cloned().fold(f64::INFINITY, f64::min),
            "wall_ms": now_ms(),
        });
        writeln!(jsonl, "{rec}").unwrap();
        if i % (200 * stride) == 0 {
            eprintln!("frame {i:5} seg {} alt {alt:10.0} m  march {:.3} recon {:.3} comp {:.3}  clouds {clouds:.3} ms", cam.seg, col(1), col(2), col(3));
        }
    }
    for s in 0..6 {
        let v = &per_seg[s];
        eprintln!(
            "{tag} {:32} n {:4}  clouds p50 {:.3} p95 {:.3} p99 {:.3} max {:.3} ms  (budget {})",
            SEGS[s],
            v.len(),
            pct(v, 0.5),
            pct(v, 0.95),
            pct(v, 0.99),
            pct(v, 1.0),
            BUDGET[s]
        );
    }
}

fn still_frames(path: &Path) -> Vec<(usize, String)> {
    let first = |seg: usize| path.cams.iter().position(|c| c.seg == seg).unwrap();
    let last = |seg: usize| path.cams.iter().rposition(|c| c.seg == seg).unwrap();
    let at_alt = |a: f64| path.cams.iter().position(|c| c.seg == 2 && c.pos.length() - R_EARTH < a).unwrap();
    vec![
        (first(0), "10,000 km: whole disc".into()),
        (last(0), "400 km nadir".into()),
        (last(1), "400 km limb".into()),
        (at_alt(20e3), "descent 20 km".into()),
        (at_alt(6.5e3), "descent 6.5 km, cloud tops".into()),
        (last(2), "3 km inside cumulus".into()),
        ((first(3) + last(3)) / 2, "in cloud, 447 m/s".into()),
        ((first(4) + last(4)) / 2, "in cloud, 13.4 km/s".into()),
        ((first(5) + last(5)) / 2, "valley floor looking up".into()),
    ]
}

fn mode_video(gpu: &Gpu, ctx: &Ctx, path: &Path, out: &PathBuf) {
    let stills = still_frames(path);
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{}x{}", gpu.w, gpu.h))
        .args(["-r", "50", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "24", "-preset", "fast"])
        .arg(out.join("flight.mp4"))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut slot = 0;
    let mut prev: Option<Cam> = None;
    let mut meta = Vec::new();
    for (i, cam) in path.cams.iter().enumerate() {
        let pv = if cam.cut { None } else { prev.as_ref() };
        let u = ctx.uni(gpu, cam, pv, i as f64, 0, 0, d_near(cam), ctx.o.nfar);
        let still = stills.iter().position(|s| s.0 == i);
        let cap = i % 2 == 0 || still.is_some();
        let (_, img) = gpu.frame(&u, slot, 1, cap, false);
        slot ^= 1;
        prev = Some(*cam);
        if let Some(img) = img {
            if i % 2 == 0 {
                ff.stdin.as_mut().unwrap().write_all(&img).unwrap();
            }
            if let Some(k) = still {
                save_png(&out.join(format!("still_{k:02}.png")), gpu.w, gpu.h, img);
                meta.push(serde_json::json!({"k": k, "frame": i, "label": stills[k].1, "alt_m": cam.pos.length() - R_EARTH}));
            }
        }
        if i % 500 == 0 {
            eprintln!("video frame {i}/{}", path.cams.len());
        }
    }
    drop(ff.stdin.take());
    ff.wait().unwrap();
    std::fs::write(out.join("stills.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();
}

/// Temporal output vs a converged history-free reference (n_ref jittered
/// marches of the whole ray accumulated in one frame) vs no reuse (1 march).
fn mode_flicker(gpu: &Gpu, ctx: &Ctx, path: &Path, out: &PathBuf, n_ref: u32) {
    let mut jsonl = std::fs::File::create(out.join("flicker.jsonl")).unwrap();
    let mut slot = 0;
    let mut prev: Option<Cam> = None;
    let (mut pt, mut pr, mut pn): (Option<Vec<f32>>, Option<Vec<f32>>, Option<Vec<f32>>) = (None, None, None);
    let mut strip = 0;
    for (i, cam) in path.cams.iter().enumerate() {
        let alt = cam.pos.length() - R_EARTH;
        let in_scope = (cam.seg == 2 && alt < 12e3) || cam.seg >= 3;
        let pv = if cam.cut { None } else { prev.as_ref() };
        let u = ctx.uni(gpu, cam, pv, i as f64, 0, 0, d_near(cam), ctx.o.nfar);
        let (_, img_t) = gpu.frame(&u, slot, 1, in_scope, false);
        slot ^= 1;
        prev = Some(*cam);
        if !in_scope {
            continue;
        }
        let yt = luma(&img_t.clone().unwrap());
        // reference: whole ray in one segment, n_far + n_near steps, accumulated n_ref times
        let mut img_r = None;
        for s in 0..n_ref {
            let u = ctx.uni(gpu, cam, None, (i * 64 + s as usize) as f64, 1, s, 0.0, ctx.o.nfar + ctx.o.nnear);
            let ws = 2 + ((s as usize) & 1);
            img_r = gpu.frame(&u, ws, 1, s + 1 == n_ref, false).1;
        }
        let img_r = img_r.unwrap();
        let yr = luma(&img_r);
        let un = ctx.uni(gpu, cam, None, i as f64, 2, 0, d_near(cam), ctx.o.nfar);
        let (_, img_n) = gpu.frame(&un, 2, 1, true, false);
        let img_n = img_n.unwrap();
        let yn = luma(&img_n);
        let mut rec = serde_json::json!({
            "frame": i, "seg": cam.seg, "alt_m": alt, "d_near": d_near(cam),
            "err_temporal": mad(&yt, &yr), "err_noreuse": mad(&yn, &yr),
            "mean_luma_ref": yr.iter().map(|&x| x as f64).sum::<f64>() / yr.len() as f64,
        });
        if let (Some(a), Some(b), Some(c)) = (&pt, &pr, &pn) {
            if !cam.cut {
                rec["flick_temporal"] = serde_json::json!(mad(&yt, a));
                rec["flick_ref"] = serde_json::json!(mad(&yr, b));
                rec["flick_noreuse"] = serde_json::json!(mad(&yn, c));
            }
        }
        // short in-cloud strips for the gallery: 4 consecutive frames at both speeds
        let first_d = path.cams.iter().position(|c| c.seg == 3).unwrap() + 150;
        let first_e = path.cams.iter().position(|c| c.seg == 4).unwrap() + 50;
        if (first_d..first_d + 4).contains(&i) || (first_e..first_e + 4).contains(&i) {
            let tag = if i < first_e { "d" } else { "e" };
            let k = if tag == "d" { i - first_d } else { i - first_e };
            save_png(&out.join(format!("strip_{tag}{k}_t.png")), gpu.w, gpu.h, img_t.unwrap());
            save_png(&out.join(format!("strip_{tag}{k}_r.png")), gpu.w, gpu.h, img_r);
            save_png(&out.join(format!("strip_{tag}{k}_n.png")), gpu.w, gpu.h, img_n);
            strip += 1;
        }
        writeln!(jsonl, "{rec}").unwrap();
        pt = Some(yt);
        pr = Some(yr);
        pn = Some(yn);
        if i % 100 == 0 {
            eprintln!("flicker frame {i} seg {} {rec}", cam.seg);
        }
    }
    eprintln!("flicker: {strip} strip frames saved");
}

fn mode_coverage(field: &Field, out: &PathBuf) {
    // 0.25 deg cells over two regions: the cumulus field and the Pacific deck/front.
    // Per cell: 24 x 24 columns on a regular grid (about 1 km), indicator at
    // the layer's mid height (what the threshold controls), and "any cloud
    // in the column" over 12 heights (what a satellite calls cloud fraction).
    let mut rows = Vec::new();
    let regions = [("cumulus field", 38.0, 43.0, -114.5, -109.0), ("pacific", 25.0, 50.0, -150.0, -118.0)];
    for (name, la0, la1, lo0, lo1) in regions {
        let step = if name == "pacific" { 1.0 } else { 0.25 };
        let mut la = la0;
        while la < la1 {
            let mut lo = lo0;
            while lo < lo1 {
                let c = noise::column(&field.wx, noise::unit_from_latlon(la + 0.125, lo + 0.125));
                let (mut mid, mut colf, mut dens) = (0usize, 0usize, 0usize);
                let n = 24;
                for a in 0..n {
                    for b in 0..n {
                        let u = noise::unit_from_latlon(la + (a as f64 + 0.5) * 0.25 / n as f64, lo + (b as f64 + 0.5) * 0.25 / n as f64);
                        let cc = noise::column(&field.wx, u);
                        let zm = cc.base + 0.5 * cc.thick;
                        if field.coverage(u * (R_EARTH + zm)).0 > 0.0 {
                            mid += 1;
                        }
                        let mut any = false;
                        let mut anyd = false;
                        for k in 0..12 {
                            let z = cc.base + (k as f64 + 0.5) / 12.0 * cc.thick;
                            let x = u * (R_EARTH + z);
                            if field.coverage(x).0 > 0.0 {
                                any = true;
                            }
                            if field.density(x).0 > 0.0 {
                                anyd = true;
                            }
                        }
                        colf += any as usize;
                        dens += anyd as usize;
                    }
                }
                let nn = (n * n) as f64;
                rows.push((name, la, lo, c.cover, mid as f64 / nn, colf as f64 / nn, dens as f64 / nn));
                lo += step;
            }
            la += step;
        }
    }
    let mut summary = serde_json::Map::new();
    for name in ["cumulus field", "pacific"] {
        let r: Vec<_> = rows.iter().filter(|r| r.0 == name).collect();
        let stat = |f: &dyn Fn(&&(&str, f64, f64, f64, f64, f64, f64)) -> f64| {
            let e: Vec<f64> = r.iter().map(f).collect();
            let mean = e.iter().map(|x| x.abs()).sum::<f64>() / e.len() as f64;
            let bias = e.iter().sum::<f64>() / e.len() as f64;
            let max = e.iter().map(|x| x.abs()).fold(0.0, f64::max);
            serde_json::json!({"mae": mean, "bias": bias, "max_abs": max})
        };
        summary.insert(
            name.into(),
            serde_json::json!({
                "cells": r.len(),
                "mid_height_fraction_vs_cover": stat(&|x| x.4 - x.3),
                "column_any_threshold_vs_cover": stat(&|x| x.5 - x.3),
                "column_any_density_vs_cover": stat(&|x| x.6 - x.3),
            }),
        );
    }
    let s = serde_json::Value::Object(summary);
    println!("{}", serde_json::to_string_pretty(&s).unwrap());
    std::fs::write(out.join("coverage.json"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
    let mut csv = std::fs::File::create(out.join("coverage.csv")).unwrap();
    writeln!(csv, "region,lat,lon,cover,mid,column_thr,column_density").unwrap();
    for r in rows {
        writeln!(csv, "{},{},{},{:.4},{:.4},{:.4},{:.4}", r.0, r.1, r.2, r.3, r.4, r.5, r.6).unwrap();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_else(|| "bench".into());
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s9");
    std::fs::create_dir_all(&out).unwrap();
    eprintln!("{mode}: load {}", std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim());
    if mode == "slab" {
        slab::run(&out);
        return;
    }
    let field = load_field();
    if mode == "coverage" {
        mode_coverage(&field, &out);
        return;
    }
    let path = build_path(&field);
    let o = Opts {
        nfar: val("--nfar").and_then(|s| s.parse().ok()).unwrap_or(64.0),
        nnear: val("--nnear").and_then(|s| s.parse().ok()).unwrap_or(24.0),
        light: val("--light").and_then(|s| s.parse().ok()).unwrap_or(6.0),
        // Wrenninge (a, b, c): default is the unconstrained slab fit (see slab.txt); --ms 0.5,0.5,0.5 for the textbook default
        ms: {
            let v: Vec<f32> = val("--ms").unwrap_or_else(|| "0.8,0.1,0.4".into()).split(',').filter_map(|x| x.parse().ok()).collect();
            [v[0], v[1], v[2], 3.0]
        },
        exposure: val("--exposure").and_then(|s| s.parse().ok()).unwrap_or(2.5),
        alpha: val("--alpha").and_then(|s| s.parse().ok()).unwrap_or(0.1),
        march_div: if has("--quarter") { 4 } else { 2 },
    };
    let quick = has("--quick");
    let (w, h) = (1920, 1080);
    let gpu = Gpu::new(w, h, o.march_div, &field, 4);
    let ctx = Ctx { sun: sun_dir(path.target), field, o };
    eprintln!("path: {} frames, heading {}", path.cams.len(), path.heading);
    let tag = val("--tag").unwrap_or_else(|| "base".into());
    match mode.as_str() {
        "bench" => {
            let reps = val("--reps").and_then(|s| s.parse().ok()).unwrap_or(3);
            mode_bench(&gpu, &ctx, &path, &out, &tag, reps, if quick { 4 } else { 1 })
        }
        "video" => mode_video(&gpu, &ctx, &path, &out),
        "flicker" => mode_flicker(&gpu, &ctx, &path, &out, val("--nref").and_then(|s| s.parse().ok()).unwrap_or(32)),
        "at" => {
            // at f1,f2,...: 24 frames of history up to each f so the temporal state is warm
            let list: Vec<usize> = args.get(2).map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
            for f in list {
                let mut slot = 0;
                let mut img = None;
                let s0 = f.saturating_sub(24);
                for i in s0..=f {
                    let cam = &path.cams[i];
                    let pv = if i == s0 || cam.cut { None } else { Some(&path.cams[i - 1]) };
                    let u = ctx.uni(&gpu, cam, pv, i as f64, 0, 0, d_near(cam), ctx.o.nfar);
                    let (t, im) = gpu.frame(&u, slot, 2, i == f, false);
                    slot ^= 1;
                    if i == f {
                        eprintln!("frame {f}: seg {} alt {:.0} m, ms [bg, march, recon, comp] {:.3?}", cam.seg, cam.pos.length() - R_EARTH, t[1]);
                        img = im;
                    }
                }
                let suffix = if tag == "base" { String::new() } else { format!("_{tag}") };
                save_png(&out.join(format!("at_{f}{suffix}.png")), w, h, img.unwrap());
            }
        }
        m => panic!("unknown mode {m}"),
    }
}
