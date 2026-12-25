//! `weather.map`, `weather.air` and `weather.air_composite` (ADR 0110).
use std::ce        for (k, l) in column.layers[..2].iter().enumerate().filter(|(_, l)| l.cover > 0.01 && l.top_m > l.base_m) {
            // This layer alone: the two overlap.
            let mut one = column;
            for other in (0..3).filter(|o| *o != k) {
                (one.layers[other].cover, one.layers[other].cover_lod0) = (0., 0.);
            }
            let mut t = 0.;l::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::{DMat4, DVec3};
use stw_atmosphere::sky_pass;
use stw_clouds::field::CloudField;
use stw_clouds::pass::SharedCloudState;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};
use stw_terrain::Terrain;

use crate::day::Now;

const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
const AIR: ResourceId = ResourceId::Shared("weather.air");
/// Ground samples per side and their spacing. The map covers 102 km.
const N: usize = 512;
const TEXEL_M: f64 = 200.;
/// Cloud and shade columns per side.
const SKY_N: u32 = 256;
/// The map follows the camera in steps of this many degrees.
const ANCHOR_DEG: f64 = 0.125;
const NOISE_N: usize = 64;
/// Metres per noise volume. The volume holds four cells of its broadest octave.
const PERIOD_M: [f64; 3] = [9600., 2700., 760.];
/// Drift of each noise period, east and north, m/s. Constant, so the pattern is
/// a function of the world clock alone.
/// It runs along fixed Earth axes (east and north at the Wasatch front): axes
/// that turned with the anchor would, times 1e9 s, give every anchor its own
/// pattern. Far from there the drift is not quite level, which only makes the
/// pattern change shape slowly.
const DRIFT_MS: [[f64; 2]; 3] = [[1.1, 0.5], [1.5, 0.6], [1.9, 0.9]];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct AirGpu {
    inv_view_proj: [[f32; 4]; 4],
    east: [f32; 4],
    north: [f32; 4],
    up: [f32; 4],
    grid: [f32; 4],
    size: [f32; 4],
    sun: [f32; 4],
    beam: [f32; 4],
    sky: [f32; 4],
    fog: [f32; 4],
    haze: [f32; 4],
    wind: [f32; 4],
    phase: [[f32; 4]; 3],
    band: [f32; 4],
}

/// What the app knows about the frame.
pub struct Frame {
    pub now: Now,
    pub camera: DVec3,
    pub view_proj: DMat4,
    pub sun: DVec3,
    /// Pre-exposed irradiance: the beam on a facing card, the sky on level ground.
    pub beam: [f32; 3],
    pub sky: [f32; 3],
    /// Wind of the rain's source cloud, east and north, m/s.
    pub wind: [f64; 2],
    pub world_s: f64,
    /// Greatest optical depth a cloud near here can have.
    pub cloud_tau: f32,
}

/// Greatest optical depth of a low or middle cloud within 40 km. Rain needs one.
pub fn cloud_tau_near(camera: DVec3, snapshot: &stw_clouds::Snapshot, params: &stw_clouds::CloudParams) -> f32 {
    let (lat, lon, _) = ecef_to_geodetic(camera);
    let (east, north, _) = local_axes(lat.to_degrees(), lon.to_degrees());
    let mut best = 0f64;
    for i in -1..=1 {
        for j in -1..=1 {
            let c = stw_clouds::cloud_column(camera + (east * f64::from(i) + north * f64::from(j)) * 40_000., snapshot);
            for l in &c.layers[..2] {
                if l.cover > 0.01 {
                    best = best.max(stw_clouds::density::layer_tau(l, c.land, params));
                }
            }
        }
    }
    best as f32
}

/// Way from a drop back to where it left the cloud, per metre a second of the cloud's
/// wind, after `fallen` metres: the lean of the shafts in air.slang.
pub fn rain_lean_s(fallen: f64) -> f64 {
    0.05 * fallen * (0.35 + 0.65 * (fallen / 1600.).clamp(0., 1.))
}

/// Rain at the eye in mm/h: the cloud this rain fell from, upwind along the lean of the
/// drawn shafts, through the threshold `weather.map` applies.
pub fn rain_mm_h(camera: DVec3, cloud_s: f64, now: &Now, snapshot: &stw_clouds::Snapshot, params: &stw_clouds::CloudParams, noise: &stw_clouds::CloudNoise) -> f32 {
    let (lat, lon, h) = ecef_to_geodetic(camera);
    let (east, north, up) = local_axes(lat.to_degrees(), lon.to_degrees());
    let mut column = stw_clouds::cloud_column(camera, snapshot);
    // The storm's cloud amount, as the shader scales its columns.
    let deck = f64::from(now.deck.unwrap_or(1.));
    for l in &mut column.layers {
        l.cover *= deck;
        l.cover_lod0 *= deck;
        l.water_path_g_m2 *= deck;
    }
    // Optical depth and mean base of the low and middle cloud over a point at the eye's height.
    let over = |foot: DVec3| {
        // Bases weighted by depth, in clear air evenly, as weather.map does.
        let (mut tau, mut base, mut weight) = (0., 0., 0.);
        for (i, l) in column.layers[..2].iter().enumerate().filter(|(_, l)| l.cover > 0.01 && l.top_m > l.base_m) {
            // This layer alone: the two overlap.
            let mut one = column;
            for o in (0..3).filter(|o| *o != i) {
                (one.layers[o].cover, one.layers[o].cover_lod0) = (0., 0.);
            }
            let dz = (l.top_m - l.base_m) / 8.;
            let mut t = 0.;
            for k in 0..8 {
                let z = l.base_m + (f64::from(k) + 0.5) * dz;
                let s = stw_clouds::density::density_at(foot + up * (z - h), lat, lon, z, &one, cloud_s, 150., params, noise);
                t += dz * f64::from(s.sigma_t_per_m);
            }
            tau += t;
            base += (t + 0.001) * l.base_m;
            weight += t + 0.001;
        }
        (tau, base / weight)
    };
    let fallen = over(camera).1 - h;
    if fallen.is_nan() || fallen < 0. {
        return 0.;
    }
    let low = &column.layers[0];
    let tau = over(camera - (east * low.wind_u + north * low.wind_v) * rain_lean_s(fallen)).0;
    let t = ((tau as f32 / now.threshold - 1.) / 1.6).clamp(0., 1.);
    12. * now.rain * t * t * (3. - 2. * t)
}

struct Ground {
    lat: f64,
    lon: f64,
    texels: Vec<[f32; 4]>,
    lowest: f32,
    /// 0 on open plains and sea, 1 where mountains can hold cold air.
    relief: f32,
}

struct Shared {
    uniform: wgpu::Buffer,
    ground: wgpu::Texture,
    sky: wgpu::Texture,
    noise: wgpu::Texture,
    linear: wgpu::Sampler,
    wrap: wgpu::Sampler,
    air: wgpu::Texture,
    dist: wgpu::Texture,
    size: (u32, u32),
    active: bool,
    frame: u32,
}

pub struct LocalAir {
    s: Rc<RefCell<Shared>>,
    terrain: Arc<Terrain>,
    ground: Option<Ground>,
    pending: Option<((f64, f64), mpsc::Receiver<Ground>)>,
}

fn local_axes(lat: f64, lon: f64) -> (DVec3, DVec3, DVec3) {
    let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let east = DVec3::Z.cross(up).normalize();
    (east, up.cross(east), up)
}

// Where in noise period `k` a point of the Earth lies at an instant.
fn phase(p: DVec3, k: usize, world_s: f64) -> DVec3 {
    let (east, north, _) = local_axes(40.65, -111.75);
    let carried = (east * DRIFT_MS[k][0] + north * DRIFT_MS[k][1]) * world_s;
    ((p - carried) / PERIOD_M[k]).map(|x| x.rem_euclid(1.))
}

// Square erosions (false) and means (true), separable, `r` texels each way.
fn filtered(h: &[f32], r: usize, steps: &[bool]) -> Vec<f32> {
    let pass = |src: &[f32], stride: usize, step: usize, mean: bool| -> Vec<f32> {
        let mut out = vec![0f32; N * N];
        for line in 0..N {
            for i in 0..N {
                let (a, b) = (i.saturating_sub(r), (i + r).min(N - 1));
                let v = (a..=b).map(|k| src[line * step + k * stride]);
                out[line * step + i * stride] = if mean { v.sum::<f32>() / (b - a + 1) as f32 } else { v.fold(f32::MAX, f32::min) };
            }
        }
        out
    };
    let mut v = h.to_vec();
    for &mean in steps {
        v = pass(&v, 1, N, mean);
        v = pass(&v, N, 1, mean);
    }
    v
}

fn survey(terrain: &Terrain, lat: f64, lon: f64) -> Ground {
    let t0 = std::time::Instant::now();
    let (east, north, _) = local_axes(lat, lon);
    let origin = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.);
    let mut h = vec![0f32; N * N];
    for j in 0..N {
        for i in 0..N {
            let q = |k: usize| (k as f64 + 0.5 - 0.5 * N as f64) * TEXEL_M;
            let (a, b, _) = ecef_to_geodetic(origin + east * q(i) + north * q(j));
            h[j * N + i] = terrain.height_at(a.to_degrees(), b.to_degrees(), 15).0 as f32;
        }
    }
    let basin = filtered(&h, 15, &[false, true]);
    let hollow = filtered(&h, 4, &[false, true]);
    // Mean height above the basin floor: large among mountains, small on plains.
    let around = filtered(&h, 8, &[true]);
    // Lowest ground near the anchor sets the inversion lid.
    let lowest = basin.iter().skip(N / 4 * N).take(N / 2 * N).copied().fold(f32::MAX, f32::min);
    let texels = (0..N * N).map(|k| [h[k], basin[k], hollow[k], around[k] - basin[k]]).collect();
    let mean = h.iter().sum::<f32>() / h.len() as f32;
    let relief = ((mean - lowest - 60.) / 240.).clamp(0., 1.);
    eprintln!("stw: weather ground {lat} {lon} surveyed in {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    Ground { lat, lon, texels, lowest, relief }
}

// Two channels of tiling gradient noise, three octaves of 4, 8 and 16 cells.
fn noise_volume() -> Vec<[u8; 2]> {
    let key = |x: usize, y: usize, z: usize, s: usize| -> u32 {
        let mut n = (x + y * 57 + z * 3251 + s * 184_649) as u32;
        n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
        n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
        n ^ (n >> 16)
    };
    let octave = |p: [f32; 3], cells: usize, seed: usize| -> f32 {
        let c = p.map(|x| x * cells as f32);
        let i = c.map(|x| x.floor() as usize);
        let f: [f32; 3] = std::array::from_fn(|k| c[k] - i[k] as f32);
        let w = f.map(|t| t * t * t * (t * (t * 6. - 15.) + 10.));
        let mut v = 0.;
        for k in 0..8usize {
            let o = [k & 1, k >> 1 & 1, k >> 2];
            let g = key((i[0] + o[0]) % cells, (i[1] + o[1]) % cells, (i[2] + o[2]) % cells, seed);
            let mut dot = 0.;
            let mut weight = 1.;
            for a in 0..3 {
                let grad = ((g >> (a * 10)) & 1023) as f32 / 511.5 - 1.;
                dot += grad * (f[a] - o[a] as f32);
                weight *= if o[a] == 1 { w[a] } else { 1. - w[a] };
            }
            v += dot * weight;
        }
        v
    };
    let mut out = Vec::with_capacity(NOISE_N.pow(3));
    for z in 0..NOISE_N {
        for y in 0..NOISE_N {
            for x in 0..NOISE_N {
                let p = [x, y, z].map(|v| (v as f32 + 0.5) / NOISE_N as f32);
                out.push([0, 7].map(|s| {
                    let v = octave(p, 4, s) + 0.5 * octave(p, 8, s + 1) + 0.25 * octave(p, 16, s + 2);
                    ((v * 0.72 + 0.5).clamp(0., 1.) * 255.).round() as u8
                }));
            }
        }
    }
    out
}

fn upload<T: bytemuck::Pod>(gpu: &GpuContext, t: &wgpu::Texture, data: &[T]) {
    let s = t.size();
    gpu.queue.write_texture(
        t.as_image_copy(),
        bytemuck::cast_slice(data),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s.width * size_of::<T>() as u32), rows_per_image: Some(s.height) },
        s,
    );
}

impl LocalAir {
    /// Add the passes after the clouds are composited and before temporal AA.
    pub fn register(gpu: &GpuContext, graph: &mut FrameGraph, clouds: SharedCloudState, terrain: Arc<Terrain>, w: u32, h: u32) -> Self {
        let d = &gpu.device;
        let tex = |label, size: [u32; 3], format, extra| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
                mip_level_count: 1,
                sample_count: 1,
                dimension: if size[2] > 1 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | extra,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        use wgpu::{TextureFormat as F, TextureUsages as U};
        let n = NOISE_N as u32;
        let noise = tex("weather.noise", [n, n, n], F::Rg8Snorm, U::COPY_DST);
        let volume: Vec<[i8; 2]> = noise_volume().into_iter().map(|v| v.map(|b| (i32::from(b) - 128).clamp(-127, 127) as i8)).collect();
        upload(gpu, &noise, &volume);
        let (mw, mh) = (w.div_ceil(2), h.div_ceil(2));
        let sampler = |mode| {
            d.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                address_mode_w: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            })
        };
        let shared = Shared {
            uniform: d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("weather.air"),
                size: size_of::<AirGpu>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            ground: tex("weather.ground", [N as u32, N as u32, 1], F::Rgba16Float, U::COPY_DST),
            sky: tex("weather.sky", [SKY_N, SKY_N, 1], F::Rgba16Float, U::STORAGE_BINDING),
            noise,
            linear: sampler(wgpu::AddressMode::ClampToEdge),
            wrap: sampler(wgpu::AddressMode::Repeat),
            air: tex("weather.air", [mw, mh, 1], F::Rgba16Float, U::STORAGE_BINDING),
            dist: tex("weather.dist", [mw, mh, 1], F::R32Float, U::STORAGE_BINDING),
            size: (w, h),
            active: false,
            frame: 0,
        };
        graph.import_texture(AIR, shared.air.clone());
        let s = Rc::new(RefCell::new(shared));

        let cs = wgpu::ShaderStages::COMPUTE;
        let fs = wgpu::ShaderStages::FRAGMENT;
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let sampled = |filterable, view_dimension| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension, multisampled: false };
        // Slang declares the depth buffer as a plain float texture.
        let depth = sampled(false, wgpu::TextureViewDimension::D2);
        let storage = |format| wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 };
        let filter = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let (d2, d3) = (wgpu::TextureViewDimension::D2, wgpu::TextureViewDimension::D3);
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries });
        let pipe_layout = |label, groups: &[&wgpu::BindGroupLayout]| {
            let groups: Vec<_> = groups.iter().map(|g| Some(*g)).collect();
            d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &groups, immediate_size: 0 })
        };
        let compute = |label, pl: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, entry| {
            d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(label), layout: Some(pl), module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };

        let map_module = gpu.shader_module("weather.map", include_bytes!(concat!(env!("OUT_DIR"), "/air_map.spv")));
        let map_layout = layout("weather.map", &[entry(0, cs, uniform), entry(1, cs, sampled(true, d2)), entry(2, cs, filter), entry(3, cs, storage(F::Rgba16Float))]);
        let cloud_layout = layout("weather.map clouds", &CloudField::layout_entries(cs));
        graph.add_pass(Box::new(MapPass {
            pipeline: compute("weather.map", &pipe_layout("weather.map", &[&map_layout, &cloud_layout]), &map_module, "map_main"),
            layout: map_layout,
            cloud_layout,
            clouds,
            s: s.clone(),
        }));

        let module = gpu.shader_module("weather.air", include_bytes!(concat!(env!("OUT_DIR"), "/air.spv")));
        let air_layout = layout("weather.air", &[
            entry(0, cs, uniform),
            entry(1, cs, sampled(true, d2)),
            entry(2, cs, filter),
            entry(3, cs, sampled(true, d2)),
            entry(4, cs, sampled(true, d3)),
            entry(5, cs, filter),
            entry(6, cs, depth),
            entry(7, cs, storage(F::Rgba16Float)),
            entry(8, cs, storage(F::R32Float)),
        ]);
        let atmo_layout = sky_pass::consumer_layout(d);
        graph.add_pass(Box::new(AirPass {
            pipeline: compute("weather.air", &pipe_layout("weather.air", &[&air_layout, &atmo_layout]), &module, "air_main"),
            layout: air_layout,
            atmo_layout,
            s: s.clone(),
            bind: None,
        }));

        let over_layout = layout("weather.air_composite", &[entry(0, fs, uniform), entry(6, fs, depth), entry(9, fs, sampled(false, d2)), entry(10, fs, sampled(false, d2))]);
        let over = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add };
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("weather.air_composite"),
            layout: Some(&pipe_layout("weather.air_composite", &[&over_layout])),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("air_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("air_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: F::Rgba16Float, blend: Some(wgpu::BlendState { color: over, alpha: over }), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        graph.add_pass(Box::new(OverPass { pipeline, layout: over_layout, s: s.clone(), bind: None }));
        for p in ["weather.map", "weather.air", "weather.air_composite"] {
            graph.set_timing_group(p, "weather.air");
        }
        LocalAir { s, terrain, ground: None, pending: None }
    }

    pub fn set_frame(&mut self, gpu: &GpuContext, f: &Frame) {
        let mut s = self.s.borrow_mut();
        s.frame = s.frame.wrapping_add(1);
        let (lat, lon, h) = ecef_to_geodetic(f.camera);
        let snap = |x: f64| (x.to_degrees() / ANCHOR_DEG).round() * ANCHOR_DEG;
        let want = (snap(lat), snap(lon));
        let n = f.now;
        let rain = if f.cloud_tau > n.threshold { n.rain } else { 0. };
        s.active = h < 30_000. && (n.fog > 0. || n.haze > 0. || n.mist > 0. || rain > 0.);
        if !s.active {
            return;
        }
        // Survey on a worker. Only the first view waits for its ground.
        // Keep the old anchor until the camera is well past the halfway line.
        let left = |g: &Ground| (g.lat - lat.to_degrees()).abs().max((g.lon - lon.to_degrees()).abs()) > 0.65 * ANCHOR_DEG;
        if self.ground.as_ref().is_none_or(left) && self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            let terrain = self.terrain.clone();
            std::thread::spawn(move || tx.send(survey(&terrain, want.0, want.1)));
            self.pending = Some((want, rx));
        }
        let ready = match self.pending.as_ref().map(|(_, rx)| if self.ground.is_none() { rx.recv().map_err(|_| mpsc::TryRecvError::Disconnected) } else { rx.try_recv() }) {
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.pending = None;
                None
            }
            r => r.and_then(Result::ok),
        };
        if let Some(g) = ready {
            self.pending = None;
            let half: Vec<[u16; 4]> = g.texels.iter().map(|t| t.map(stw_clouds::field::f16_bits)).collect();
            upload(gpu, &s.ground, &half);
            self.ground = Some(g);
        }
        let Some(g) = &self.ground else { return };
        let (east, north, up) = local_axes(g.lat, g.lon);
        let origin = geodetic_to_ecef(g.lat.to_radians(), g.lon.to_radians(), 0.);
        let rel = f.camera - origin;
        let v = |d: DVec3, w: f64| d.as_vec3().extend(w as f32).to_array();
        let (e, m) = (rel.dot(east), rel.dot(north));
        // The tangent plane drops away from the ellipsoid by d^2 / 2R.
        let altitude = rel.dot(up) + (e * e + m * m) / (2. * 6_371_000.);
        let phase = std::array::from_fn(|k| v(phase(origin, k, f.world_s), PERIOD_M[k]));
        let pool = n.fog * g.relief;
        let u = AirGpu {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            east: v(east, e),
            north: v(north, m),
            up: v(up, altitude),
            grid: [(0.5 * N as f64 * TEXEL_M) as f32, TEXEL_M as f32, (N as f64 * TEXEL_M / f64::from(SKY_N)) as f32, (s.frame % 4096) as f32],
            size: [s.size.0 as f32, s.size.1 as f32, s.size.0.div_ceil(2) as f32, s.size.1.div_ceil(2) as f32],
            sun: v(f.sun, f.sun.dot(up)),
            beam: [f.beam[0], f.beam[1], f.beam[2], 0.],
            sky: [f.sky[0], f.sky[1], f.sky[2], 0.],
            fog: [0.0052 * pool.powf(1.4), 24. + 95. * pool, 0.62 * pool, 0.0042 * n.mist],
            haze: [0.00011 * n.haze * g.relief, 330., rain, n.threshold],
            wind: [0., 0., (0.05 * f.wind[0]) as f32, (0.05 * f.wind[1]) as f32],
            phase,
            band: [g.lowest, 0., 0., 0.],
        };
        gpu.queue.write_buffer(&s.uniform, 0, bytemuck::bytes_of(&u));
    }
}

fn bind(gpu: &GpuContext, layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]) -> wgpu::BindGroup {
    let entries: Vec<_> = entries.iter().map(|(binding, resource)| wgpu::BindGroupEntry { binding: *binding, resource: resource.clone() }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("weather"), layout, entries: &entries })
}

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}

fn depth_view(ctx: &PassContext) -> wgpu::TextureView {
    ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

use wgpu::BindingResource::{Sampler, TextureView};

struct MapPass {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    cloud_layout: wgpu::BindGroupLayout,
    clouds: SharedCloudState,
    s: Rc<RefCell<Shared>>,
}

impl Pass for MapPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "weather.map", kind: PassKind::Compute, reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.s.borrow();
        if !s.active {
            return;
        }
        let own = bind(ctx.gpu, &self.layout, &[(0, s.uniform.as_entire_binding()), (1, TextureView(&view(&s.ground))), (2, Sampler(&s.linear)), (3, TextureView(&view(&s.sky)))]);
        // The cloud field can be swapped by a clock jump, so bind the current one.
        let clouds = {
            let st = self.clouds.lock().unwrap();
            ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("weather.map clouds"), layout: &self.cloud_layout, entries: &st.field.bind_entries() })
        };
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &own, &[]);
        c.set_bind_group(1, &clouds, &[]);
        c.dispatch_workgroups(SKY_N / 8, SKY_N / 8, 1);
    }
}

struct AirPass {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    s: Rc<RefCell<Shared>>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Pass for AirPass {
    fn desc(&self) -> PassDesc {
        static READS: std::sync::OnceLock<Vec<ResourceId>> = std::sync::OnceLock::new();
        let reads = READS.get_or_init(|| sky_pass::CONSUMER_READS.iter().copied().chain([VIS_DEPTH]).collect());
        PassDesc { name: "weather.air", kind: PassKind::Compute, reads, writes: &[AIR], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.s.borrow();
        if !s.active {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let own = bind(ctx.gpu, &self.layout, &[
                (0, s.uniform.as_entire_binding()),
                (1, TextureView(&view(&s.ground))),
                (2, Sampler(&s.linear)),
                (3, TextureView(&view(&s.sky))),
                (4, TextureView(&view(&s.noise))),
                (5, Sampler(&s.wrap)),
                (6, TextureView(&depth_view(ctx))),
                (7, TextureView(&view(&s.air))),
                (8, TextureView(&view(&s.dist))),
            ]);
            let atmo = sky_pass::consumer_bind_group(ctx.gpu, ctx.resources, &self.atmo_layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, own, &[]);
        c.set_bind_group(1, atmo, &[]);
        c.dispatch_workgroups(s.size.0.div_ceil(16), s.size.1.div_ceil(16), 1);
    }
}

struct OverPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    s: Rc<RefCell<Shared>>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for OverPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "weather.air_composite",
            kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }),
            reads: &[AIR, VIS_DEPTH],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.s.borrow();
        if !s.active {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let g = bind(ctx.gpu, &self.layout, &[(0, s.uniform.as_entire_binding()), (6, TextureView(&depth_view(ctx))), (9, TextureView(&view(&s.air))), (10, TextureView(&view(&s.dist)))]);
            self.bind = Some((ctx.generation, g));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_anchors_see_one_pattern() {
        let t = 1.3e9;
        let at = |lon: f64| geodetic_to_ecef(40.625f64.to_radians(), lon.to_radians(), 1400.);
        let (a, b) = (at(-111.875), at(-111.75));
        for (k, period) in PERIOD_M.into_iter().enumerate() {
            // The step between anchors must equal their true offset, modulo the period.
            let miss = phase(b, k, t) - phase(a, k, t) - (b - a) / period;
            let miss = miss.map(|x| x - x.round()) * period;
            assert!(miss.length() < 1., "{k}: {miss}");
        }
    }

    #[test]
    fn noise_is_centred_and_tiles() {
        let v = noise_volume();
        let mean = v.iter().map(|x| f64::from(x[0])).sum::<f64>() / v.len() as f64;
        assert!((mean - 127.5).abs() < 4., "{mean}");
        // Opposite faces differ no more than neighbouring slices do.
        let row = |z: usize| &v[z * NOISE_N * NOISE_N..(z + 1) * NOISE_N * NOISE_N];
        let gap = |a: usize, b: usize| row(a).iter().zip(row(b)).map(|(p, q)| (i32::from(p[0]) - i32::from(q[0])).abs()).max().unwrap();
        assert!(gap(NOISE_N - 1, 0) <= gap(30, 31).max(gap(31, 32)) * 2);
    }

    #[test]
    fn floors_stay_below_the_ground_they_describe() {
        // A V-shaped valley: the floor follows its bottom.
        let h: Vec<f32> = (0..N * N).map(|k| (k % N).abs_diff(N / 2) as f32 * 40.).collect();
        let f = filtered(&h, 4, &[false, true]);
        assert!(f[N / 2 * N + N / 2] < 60.);
        assert!(f[N / 2 * N + N / 2 + 40] < h[N / 2 * N + N / 2 + 40]);
    }
}
