//! `weather.map`, `weather.air` and `weather.air_composite` (ADR 0110).
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use stw_atmosphere::sky_pass;
use stw_clouds::field::CloudField;
use stw_clouds::pass::SharedCloudState;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::later::Later;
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
/// Inversion lid over the lowest valley floor, m.
const LID_M: f32 = 330.;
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

/// Rain at the eye in mm/h: the cloud column overhead through the threshold
/// `weather.map` applies.
pub fn rain_mm_h(camera: DVec3, cloud_s: f64, now: &Now, snapshot: &stw_clouds::Snapshot, params: &stw_clouds::CloudParams, noise: &stw_clouds::CloudNoise) -> f32 {
    let (lat, lon, h) = ecef_to_geodetic(camera);
    let up = normal_from_geodetic(lat, lon);
    let column = stw_clouds::cloud_column(camera, snapshot);
    let mut tau = 0f64;
    let mut base = f64::MAX;
    for l in column.layers[..2].iter().filter(|l| l.cover > 0.01 && l.top_m > l.base_m) {
        base = base.min(l.base_m);
        let dz = (l.top_m - l.base_m) / 8.;
        for k in 0..8 {
            let p = camera + up * (l.base_m + (f64::from(k) + 0.5) * dz - h);
            tau += dz * f64::from(stw_clouds::cloud_density(p, cloud_s, 150., params, snapshot, noise).sigma_t_per_m);
        }
    }
    if h > base {
        return 0.;
    }
    let t = ((tau as f32 / now.threshold - 1.) / 1.6).clamp(0., 1.);
    12. * now.rain * t * t * (3. - 2. * t)
}

struct Ground {
    lat: f64,
    lon: f64,
    /// Height, basin floor, hollow floor and height above the basin (m), as half floats.
    texels: Vec<[u16; 4]>,
    lowest: f32,
    /// Highest basin floor and hollow floor of the map, m.
    highest: [f32; 2],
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
    map: GroundMap,
    /// Live runs take a map when it is ready and never wait for one after the first frame.
    pub live: bool,
}

/// Ground height (m) at a latitude and longitude in degrees.
type Height = Arc<dyn Fn(f64, f64) -> f32 + Send + Sync>;
/// A fixed run changes to a new map this many frames after it left the old one.
const FIXED_FRAMES: u32 = 64;
/// Live runs survey from this height down, twice as high as any weather is drawn.
const ASK_M: f64 = 60_000.;

/// The ground map in use, and the next one while a worker surveys it.
struct GroundMap {
    height: Height,
    now: Option<Ground>,
    next: Option<Later<Ground>>,
}

impl GroundMap {
    fn new(height: Height) -> Self {
        GroundMap { height, now: None, next: None }
    }

    fn restart(&mut self) {
        (self.now, self.next) = (None, None);
    }

    /// Keeps the map round `lat`, `lon` (degrees); true in the frame a new one takes over.
    /// Until then the old one stays. `fixed`: take it at a fixed frame and wait if it is late
    /// (at once if there is no old one), so the pictures do not depend on the worker's speed.
    fn follow(&mut self, lat: f64, lon: f64, fixed: bool) -> bool {
        // Keep the old anchor until the camera is well past the halfway line.
        let left = |g: &Ground| (g.lat - lat).abs().max((g.lon - lon).abs()) > 0.65 * ANCHOR_DEG;
        if self.next.is_none() && self.now.as_ref().is_none_or(left) {
            let [a, b] = [lat, lon].map(|x| (x / ANCHOR_DEG).round() * ANCHOR_DEG);
            let first = self.now.is_none();
            // More threads only while the frame waits: in flight they would take cores from it.
            let threads = if fixed && first { 4 } else { 1 };
            let height = self.height.clone();
            self.next = Some(Later::start(if first { 0 } else { FIXED_FRAMES }, move || survey(&*height, a, b, threads)));
        }
        match self.next.as_mut().map(|n| n.take(!fixed)) {
            None | Some(Ok(None)) => false,
            Some(Ok(map)) => {
                (self.now, self.next) = (map, None);
                true
            }
            Some(Err(_)) => {
                self.next = None; // the worker died: ask again
                false
            }
        }
    }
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

// A pure function of the anchor: `threads` changes only the time it takes.
fn survey(height: &(dyn Fn(f64, f64) -> f32 + Send + Sync), lat: f64, lon: f64, threads: usize) -> Ground {
    let t0 = std::time::Instant::now();
    let (east, north, _) = local_axes(lat, lon);
    let origin = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.);
    let mut h = vec![0f32; N * N];
    let rows = N.div_ceil(threads);
    std::thread::scope(|s| {
        for (k, part) in h.chunks_mut(rows * N).enumerate() {
            s.spawn(move || {
                for (n, h) in part.iter_mut().enumerate() {
                    let (i, j) = (n % N, k * rows + n / N);
                    let q = |k: usize| (k as f64 + 0.5 - 0.5 * N as f64) * TEXEL_M;
                    let (a, b, _) = ecef_to_geodetic(origin + east * q(i) + north * q(j));
                    *h = height(a.to_degrees(), b.to_degrees());
                }
            });
        }
    });
    let basin = filtered(&h, 15, &[false, true]);
    let hollow = filtered(&h, 4, &[false, true]);
    // Mean height above the basin floor: large among mountains, small on plains.
    let around = filtered(&h, 8, &[true]);
    // Lowest ground near the anchor sets the inversion lid.
    let lowest = basin.iter().skip(N / 4 * N).take(N / 2 * N).copied().fold(f32::MAX, f32::min);
    let texels = (0..N * N).map(|k| [h[k], basin[k], hollow[k], around[k] - basin[k]].map(stw_clouds::field::f16_bits)).collect();
    let mean = h.iter().sum::<f32>() / h.len() as f32;
    let relief = ((mean - lowest - 60.) / 240.).clamp(0., 1.);
    let top = |v: &[f32]| v.iter().copied().fold(f32::MIN, f32::max);
    let highest = [top(&basin), top(&hollow)];
    eprintln!("stw: weather ground {lat} {lon} surveyed in {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    Ground { lat, lon, texels, lowest, highest, relief }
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
        let height = move |lat, lon| terrain.height_at(lat, lon, 15).0 as f32;
        LocalAir { s, map: GroundMap::new(Arc::new(height)), live: false }
    }

    /// Forgets the ground map, so a still of a list waits for its own ground as if it were alone.
    pub fn restart(&mut self) {
        self.map.restart();
    }

    /// Takes the ground map of the engine this one replaces (a new season has the same heights).
    pub fn carry_on(&mut self, old: &mut Self) {
        if let Some(g) = old.map.now.take() {
            self.map.next = Some(Later::ready(g));
        }
    }

    pub fn set_frame(&mut self, gpu: &GpuContext, f: &Frame) {
        let mut s = self.s.borrow_mut();
        s.frame = s.frame.wrapping_add(1);
        let (lat, lon, h) = ecef_to_geodetic(f.camera);
        let n = f.now;
        let rain = if f.cloud_tau > n.threshold { n.rain } else { 0. };
        s.active = h < 30_000. && (n.fog > 0. || n.haze > 0. || n.mist > 0. || rain > 0.);
        // The first picture waits for its ground. Later a live run asks early, weather or not,
        // so a descent finds the map in place.
        let fixed = !self.live || s.frame == 1;
        if (s.active || (!fixed && h < ASK_M)) && self.map.follow(lat.to_degrees(), lon.to_degrees(), fixed)
            && let Some(g) = &self.map.now
        {
            upload(gpu, &s.ground, &g.texels);
        }
        if !s.active {
            return;
        }
        let Some(g) = &self.map.now else {
            s.active = false;
            return;
        };
        let (east, north, up) = local_axes(g.lat, g.lon);
        let origin = geodetic_to_ecef(g.lat.to_radians(), g.lon.to_radians(), 0.);
        let rel = f.camera - origin;
        let v = |d: DVec3, w: f64| d.as_vec3().extend(w as f32).to_array();
        let (e, m) = (rel.dot(east), rel.dot(north));
        // The tangent plane drops away from the ellipsoid by d^2 / 2R.
        let altitude = rel.dot(up) + (e * e + m * m) / (2. * 6_371_000.);
        let phase = std::array::from_fn(|k| v(phase(origin, k, f.world_s), PERIOD_M[k]));
        let pool = n.fog * g.relief;
        let depth = 24. + 95. * pool;
        // No weather above this altitude, so the march spends its steps below it.
        // The factors are the lids of air.slang at their noisiest.
        let ceiling = [
            (n.haze > 0., g.lowest + 1.3 * LID_M),
            (n.fog > 0., g.highest[0] + 2.8 * depth),
            (n.mist > 0., g.highest[1] + 640.),
            (rain > 0., 5200.),
        ];
        let ceiling = ceiling.iter().filter(|c| c.0).map(|c| c.1).fold(0., f32::max);
        // Drops fall at 5 to 9 m/s through air that outruns the ground wind, so a
        // shaft leans by more than a tenth per m/s. It never lies down.
        let lean = 0.12 / (1. + 0.1 * f.wind[0].hypot(f.wind[1]));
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
            fog: [0.0052 * pool.powf(1.4), depth, 0.62 * pool, 0.0042 * n.mist],
            haze: [0.00011 * n.haze * g.relief, LID_M, rain, n.threshold],
            wind: [0., 0., (lean * f.wind[0]) as f32, (lean * f.wind[1]) as f32],
            phase,
            band: [g.lowest, ceiling, 0., 0.],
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
    // Its output, weather.sky, stays inside this layer: registration order puts it
    // before weather.air, the only reader.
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

    fn hills(lat: f64, lon: f64) -> f32 {
        (1500. + 900. * (lat * 40.).sin() * (lon * 31.).cos()) as f32
    }

    fn same(a: &Ground, b: &Ground) -> bool {
        let all = |g: &Ground| [g.lat, g.lon, f64::from(g.lowest), f64::from(g.highest[0]), f64::from(g.highest[1]), f64::from(g.relief)].map(f64::to_bits);
        all(a) == all(b) && a.texels == b.texels
    }

    #[test]
    fn a_live_frame_never_waits_and_gets_the_direct_survey() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        // No survey can end before the gate opens: a frame that waited for one would hang here.
        let gate = Arc::new(AtomicBool::new(true));
        let g = gate.clone();
        let mut map = GroundMap::new(Arc::new(move |a, b| {
            while !g.load(SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            hills(a, b)
        }));
        let (lat, lon) = (40.625, -111.75);
        let mut ms = Vec::new();
        let mut frame = |map: &mut GroundMap, lon: f64, fixed: bool| {
            let t = std::time::Instant::now();
            let new = map.follow(lat, lon, fixed);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
            new
        };
        for (at, had) in [(lon, None), (lon + ANCHOR_DEG, Some(lon))] {
            gate.store(false, SeqCst);
            for _ in 0..500 {
                assert!(!frame(&mut map, at, false));
                assert_eq!(map.now.as_ref().map(|g| g.lon), had, "the old map stays until the new one is there");
            }
            gate.store(true, SeqCst);
            while !frame(&mut map, at, false) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(same(map.now.as_ref().unwrap(), &survey(&hills, lat, at, 1)));
        }
        ms.sort_by(f64::total_cmp);
        eprintln!("live frame: median {:.4} ms, p99 {:.4} ms, longest {:.4} ms", ms[ms.len() / 2], ms[ms.len() * 99 / 100], ms[ms.len() - 1]);
        assert!(ms[ms.len() * 99 / 100] < 1.);
    }

    #[test]
    fn the_number_of_threads_does_not_change_a_map() {
        let one = survey(&hills, 40.625, -111.75, 1);
        for threads in [2, 3, 4, 7] {
            assert!(same(&one, &survey(&hills, 40.625, -111.75, threads)), "{threads}");
        }
    }

    /// The real ground: `STW_DATA` pages, same bits, and what the first picture waits for.
    #[test]
    #[ignore = "needs the terrain pages; prints times"]
    fn real_ground_is_the_same_on_four_threads() {
        let terrain = Terrain::open_default().expect("terrain pages");
        let height = |a: f64, b: f64| terrain.height_at(a, b, 15).0 as f32;
        let maps = [1, 4, 1, 4].map(|threads| survey(&height, 40.625, -111.75, threads));
        assert!(maps.iter().all(|m| same(m, &maps[0])));
    }

    #[test]
    fn a_still_after_a_jump_has_its_own_ground() {
        let mut map = GroundMap::new(Arc::new(hills));
        assert!(map.follow(40.625, -111.75, true));
        // once with the old map in place, once while the next one is on its way
        for (lat, lon) in [(40.75, -112.5), (41., -111.)] {
            map.restart();
            assert!(map.follow(lat, lon, true));
            assert!(same(map.now.as_ref().unwrap(), &survey(&hills, lat, lon, 1)));
            assert!(!map.follow(lat + 1., lon, true));
        }
    }

    #[test]
    fn a_fixed_run_changes_maps_at_a_fixed_frame() {
        // Two speeds of the worker, one picture sequence.
        for pause in [0, 300] {
            let mut map = GroundMap::new(Arc::new(move |a, b| {
                if pause > 0 && a.to_bits() % 65_521 == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(pause));
                }
                hills(a, b)
            }));
            assert!(map.follow(40.625, -111.75, true), "the first frame has its map");
            let turned: Vec<u32> = (0..200).filter(|_| map.follow(40.625, -111.75 + ANCHOR_DEG, true)).collect();
            assert_eq!(turned, [FIXED_FRAMES]);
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
